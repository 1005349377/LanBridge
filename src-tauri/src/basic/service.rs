//! 基础设置服务（P3-005）：关闭行为持久化、开机启动状态与启动参数视图。
//!
//! - 关闭行为保存到 SQLite `app_settings`（key [`BASIC_SETTINGS_KEY`]），同时更新进程内
//!   [`BasicSettingsManager`]，供窗口关闭事件实时读取；
//! - 开机启动状态每次查询都读取当前用户 Run 注册表并与当前程序路径比对；
//! - 读取存储失败或 JSON 损坏时回退默认值 `exit`（失败安全，不阻断启动）。

use std::path::Path;
use std::sync::RwLock;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::{settings as settings_db, Database};
use crate::models::basic::{
    AutostartStatus, BasicSettings, BasicSettingsState, CloseBehavior, LaunchInfo,
};
use crate::system::autostart::{self, AutostartBackend};

use super::launch::{self, LaunchOptions};

/// `app_settings` 中基础设置的键名。
pub const BASIC_SETTINGS_KEY: &str = "basic_settings";

/// 主窗口收到关闭请求时的最终动作（P3-006）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    /// 放行关闭，退出应用并执行既有清理
    Exit,
    /// 最小化到任务栏保持后台运行
    Minimize,
    /// 隐藏到系统托盘保持后台运行
    HideToTray,
}

/// 解析关闭行为：显式退出优先放行；`MinimizeToTray` 在托盘不可用时回退 `Minimize`（不困住用户）。
pub fn resolve_close_action(
    close_behavior: CloseBehavior,
    tray_available: bool,
    explicit_exit: bool,
) -> CloseAction {
    if explicit_exit {
        return CloseAction::Exit;
    }
    match close_behavior {
        CloseBehavior::Exit => CloseAction::Exit,
        CloseBehavior::Minimize => CloseAction::Minimize,
        CloseBehavior::MinimizeToTray if tray_available => CloseAction::HideToTray,
        CloseBehavior::MinimizeToTray => CloseAction::Minimize,
    }
}

/// 进程内关闭行为状态与本次启动信息（Tauri managed state）。
pub struct BasicSettingsManager {
    close_behavior: RwLock<CloseBehavior>,
    launch: LaunchOptions,
}

impl BasicSettingsManager {
    /// 启动时从数据库加载关闭行为；缺失 / 解析失败时回退默认 `exit`。
    pub fn load(db: &Database, launch: LaunchOptions) -> Self {
        let settings = load_settings(db);
        Self {
            close_behavior: RwLock::new(settings.close_behavior),
            launch,
        }
    }

    /// 当前生效的关闭行为（窗口关闭事件读取）。
    pub fn close_behavior(&self) -> CloseBehavior {
        *self
            .close_behavior
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 更新内存中的关闭行为（持久化成功后调用）。
    pub fn set_close_behavior(&self, value: CloseBehavior) {
        *self
            .close_behavior
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = value;
    }

    /// 启动时是否需要最小化主窗口。
    pub fn minimized_on_launch(&self) -> bool {
        self.launch.minimized_on_launch()
    }

    /// 本次启动信息视图。
    pub fn launch_info(&self) -> LaunchInfo {
        self.launch.launch_info()
    }
}

/// 宽容解析持久化的基础设置（P5-005 兼容层）。
///
/// - 忽略未知字段：更高版本写入的新字段不会导致旧版本整套回退默认值（也不改写原始记录）；
/// - 缺失字段使用默认值（`closeBehavior` 缺失 → `exit`）；
/// - 顶层不是对象，或 `closeBehavior` 存在但取值非法时返回 `None`（调用方回退默认并记录提示）。
pub fn parse_stored_settings(raw: &str) -> Option<BasicSettings> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let object = value.as_object()?;
    let close_behavior = match object.get("closeBehavior") {
        None | Some(serde_json::Value::Null) => CloseBehavior::default(),
        Some(value) => serde_json::from_value::<CloseBehavior>(value.clone()).ok()?,
    };
    Some(BasicSettings { close_behavior })
}

/// 从数据库读取基础设置；记录缺失或内容损坏时回退默认值。
pub fn load_settings(db: &Database) -> BasicSettings {
    match settings_db::get_setting(db, BASIC_SETTINGS_KEY) {
        Ok(Some(raw)) => match parse_stored_settings(&raw) {
            Some(settings) => settings,
            None => {
                eprintln!("[lanbridge] 基础设置存储内容无效，已回退默认关闭行为（退出应用）");
                BasicSettings::default()
            }
        },
        Ok(None) => BasicSettings::default(),
        Err(err) => {
            eprintln!("[lanbridge] 读取基础设置失败，已回退默认关闭行为（退出应用）：{err}");
            BasicSettings::default()
        }
    }
}

/// 组合界面所需的基础设置状态（关闭行为 + 真实开机启动状态 + 本次启动信息）。
///
/// `tray_available` 来自真实托盘状态（P3-006）；当关闭行为为 `minimize_to_tray` 而托盘
/// 不可用时，在 `message` 中提示实际按最小化主窗口处理。
pub fn get_state(
    manager: &BasicSettingsManager,
    backend: &dyn AutostartBackend,
    exe: &Path,
    tray_available: bool,
) -> BasicSettingsState {
    let autostart = autostart::status(backend, exe);
    let mut messages: Vec<String> = Vec::new();
    if !autostart.supported {
        messages.push("当前平台不支持开机启动设置（仅支持 Windows 当前用户注册表）。".to_string());
    } else if autostart.stale {
        messages.push(
            "检测到开机启动项指向其他程序路径（程序可能已移动或升级），可点击「修复开机启动」写入当前路径。"
                .to_string(),
        );
    } else if autostart.enabled && autostart.startup_approved_disabled {
        messages.push(
            "检测到开机启动项已被 Windows「启动应用」（任务管理器）禁用，登录时不会自动启动；可点击「重新启用开机启动」恢复。"
                .to_string(),
        );
    }
    if manager.close_behavior() == CloseBehavior::MinimizeToTray && !tray_available {
        messages.push(
            "系统托盘当前不可用，关闭主窗口时按「最小化主窗口」处理（保持后台运行，可从任务栏恢复）。"
                .to_string(),
        );
    }
    let message = if messages.is_empty() {
        None
    } else {
        Some(messages.join(" "))
    };

    BasicSettingsState {
        close_behavior: manager.close_behavior(),
        autostart,
        launch: manager.launch_info(),
        startup_args: launch::supported_args(),
        tray_available,
        message,
        updated_at_ms: now_ms(),
    }
}

/// 保存关闭行为：先写数据库，成功后再更新进程内状态。
pub fn save_settings(
    db: &Database,
    manager: &BasicSettingsManager,
    settings: &BasicSettings,
) -> AppResult<BasicSettings> {
    let value_json = serde_json::to_string(settings)
        .map_err(|err| AppError::Basic(format!("序列化基础设置失败：{err}")))?;
    settings_db::set_setting(db, BASIC_SETTINGS_KEY, &value_json)
        .map_err(|err| AppError::Basic(format!("保存基础设置失败：{err}")))?;
    manager.set_close_behavior(settings.close_behavior);
    Ok(settings.clone())
}

/// 启用 / 关闭开机启动（真实写删当前用户 Run 注册表值）。
pub fn set_autostart(
    backend: &dyn AutostartBackend,
    exe: &Path,
    enabled: bool,
) -> AppResult<AutostartStatus> {
    autostart::set_enabled(backend, exe, enabled)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::*;

    struct FakeBackend {
        value: Mutex<Option<String>>,
        approved: Mutex<Option<Vec<u8>>>,
        fail_write: bool,
    }

    impl FakeBackend {
        fn new(value: Option<&str>) -> Self {
            Self {
                value: Mutex::new(value.map(str::to_string)),
                approved: Mutex::new(None),
                fail_write: false,
            }
        }

        fn current(&self) -> Option<String> {
            self.value.lock().unwrap().clone()
        }
    }

    impl AutostartBackend for FakeBackend {
        fn read_value(&self, _name: &str) -> Result<Option<String>, String> {
            Ok(self.current())
        }

        fn write_value(&self, _name: &str, value: &str) -> Result<(), String> {
            if self.fail_write {
                return Err("模拟写入失败".to_string());
            }
            *self.value.lock().unwrap() = Some(value.to_string());
            Ok(())
        }

        fn delete_value(&self, _name: &str) -> Result<(), String> {
            *self.value.lock().unwrap() = None;
            Ok(())
        }

        fn read_approved_state(&self, _name: &str) -> Result<Option<Vec<u8>>, String> {
            Ok(self.approved.lock().unwrap().clone())
        }

        fn write_approved_state(&self, _name: &str, state: &[u8]) -> Result<(), String> {
            *self.approved.lock().unwrap() = Some(state.to_vec());
            Ok(())
        }
    }

    fn exe() -> PathBuf {
        PathBuf::from(r"C:\Program Files\LanBridge\lanbridge.exe")
    }

    fn temp_db(tag: &str) -> (std::path::PathBuf, Database) {
        let dir = crate::database::unique_temp_dir(tag);
        let db = Database::open(&dir).expect("open temp db");
        (dir, db)
    }

    #[test]
    fn defaults_to_exit_with_disabled_autostart_and_launch_info() {
        let (dir, db) = temp_db("basic-default");
        let launch = LaunchOptions::default();
        let manager = BasicSettingsManager::load(&db, launch);
        let backend = FakeBackend::new(None);
        let state = get_state(&manager, &backend, &exe(), false);

        assert_eq!(state.close_behavior, CloseBehavior::Exit);
        assert_eq!(state.autostart.enabled, false);
        assert_eq!(state.autostart.stale, false);
        assert_eq!(
            state.autostart.expected_command,
            "\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart"
        );
        assert!(!state.launch.launched_via_autostart);
        assert!(!state.launch.started_minimized);
        assert_eq!(state.startup_args.len(), 2);
        assert!(!state.tray_available);
        assert!(state.message.is_none());
        assert!(state.updated_at_ms > 0);

        drop(manager);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_close_behavior_persists_and_updates_manager() {
        let (dir, db) = temp_db("basic-save");
        let manager = BasicSettingsManager::load(&db, LaunchOptions::default());
        assert_eq!(manager.close_behavior(), CloseBehavior::Exit);

        let saved = save_settings(
            &db,
            &manager,
            &BasicSettings {
                close_behavior: CloseBehavior::Minimize,
            },
        )
        .expect("save minimize");
        assert_eq!(saved.close_behavior, CloseBehavior::Minimize);
        assert_eq!(manager.close_behavior(), CloseBehavior::Minimize);

        // 数据库存储内容为 camelCase JSON
        let raw = settings_db::get_setting(&db, BASIC_SETTINGS_KEY)
            .expect("read raw")
            .expect("row present");
        assert_eq!(raw, r#"{"closeBehavior":"minimize"}"#);

        // 重新加载（模拟应用重启）后保持选择
        let reloaded = BasicSettingsManager::load(&db, LaunchOptions::default());
        assert_eq!(reloaded.close_behavior(), CloseBehavior::Minimize);
        assert_eq!(
            get_state(&reloaded, &FakeBackend::new(None), &exe(), true).close_behavior,
            CloseBehavior::Minimize
        );

        // 保存回 exit
        save_settings(
            &db,
            &reloaded,
            &BasicSettings {
                close_behavior: CloseBehavior::Exit,
            },
        )
        .expect("save exit");
        let reloaded_again = BasicSettingsManager::load(&db, LaunchOptions::default());
        assert_eq!(reloaded_again.close_behavior(), CloseBehavior::Exit);

        drop(reloaded);
        drop(reloaded_again);
        drop(manager);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_stored_settings_fall_back_to_exit() {
        for raw in [
            "not json",
            r#"{"closeBehavior":"tray"}"#,
            r#"{"closeBehavior":123}"#,
            r#"[]"#,
        ] {
            let (dir, db) = temp_db("basic-corrupt");
            settings_db::set_setting(&db, BASIC_SETTINGS_KEY, raw).expect("seed corrupt");
            let manager = BasicSettingsManager::load(&db, LaunchOptions::default());
            assert_eq!(
                manager.close_behavior(),
                CloseBehavior::Exit,
                "损坏内容应回退默认 exit：{raw}"
            );
            assert!(parse_stored_settings(raw).is_none(), "应判定为无效：{raw}");
            drop(manager);
            drop(db);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn compatible_reader_ignores_unknown_fields_and_fills_missing_with_defaults() {
        // 未知字段（更高版本写入）被忽略：有效取值保留，不因字段增加回退默认（P5-005）
        let parsed = parse_stored_settings(
            r#"{"closeBehavior":"minimize_to_tray","futureSetting":true,"nested":{"a":1}}"#,
        )
        .expect("unknown fields must be ignored");
        assert_eq!(parsed.close_behavior, CloseBehavior::MinimizeToTray);

        // 缺失 closeBehavior 使用默认 exit；null 同样按默认处理
        assert_eq!(
            parse_stored_settings(r#"{"futureSetting":true}"#)
                .expect("missing field uses default")
                .close_behavior,
            CloseBehavior::Exit
        );
        assert_eq!(
            parse_stored_settings(r#"{"closeBehavior":null}"#)
                .expect("null uses default")
                .close_behavior,
            CloseBehavior::Exit
        );
        // 未知字段 + 非法取值仍判无效（不能把非法值当作默认）
        assert!(parse_stored_settings(r#"{"closeBehavior":"tray","futureSetting":true}"#).is_none());

        // 通过数据库读取：未知字段与缺失字段都按兼容规则处理，且不主动改写原始记录
        let (dir, db) = temp_db("basic-compat");
        let raw = r#"{"closeBehavior":"minimize","futureSetting":"x"}"#;
        settings_db::set_setting(&db, BASIC_SETTINGS_KEY, raw).expect("seed future");
        let manager = BasicSettingsManager::load(&db, LaunchOptions::default());
        assert_eq!(manager.close_behavior(), CloseBehavior::Minimize);
        assert_eq!(
            settings_db::get_setting(&db, BASIC_SETTINGS_KEY)
                .expect("read raw")
                .as_deref(),
            Some(raw),
            "读取不应改写更高版本写入的原始记录"
        );
        drop(manager);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn autostart_state_and_stale_message_reflect_registry_backend() {
        let (dir, db) = temp_db("basic-autostart");
        let launch = LaunchOptions::from_args(vec![
            std::ffi::OsString::from(r"C:\LanBridge\lanbridge.exe"),
            std::ffi::OsString::from("--autostart"),
        ]);
        let manager = BasicSettingsManager::load(&db, launch);

        let backend = FakeBackend::new(Some("\"C:\\Old\\lanbridge.exe\" --autostart"));
        let stale_state = get_state(&manager, &backend, &exe(), false);
        assert!(stale_state.autostart.enabled);
        assert!(stale_state.autostart.stale);
        assert!(stale_state.message.as_deref().unwrap().contains("修复开机启动"));
        assert!(stale_state.launch.launched_via_autostart);
        assert!(stale_state.launch.started_minimized);
        assert_eq!(
            stale_state.launch.launch_flags,
            vec!["--autostart".to_string()]
        );

        // 通过服务启用 / 修复 → 状态一致；再次关闭 → 移除
        let repaired = set_autostart(&backend, &exe(), true).expect("repair");
        assert!(repaired.enabled && repaired.matches_current && !repaired.stale);
        let state = get_state(&manager, &backend, &exe(), false);
        assert!(state.message.is_none());
        assert!(state.autostart.enabled && state.autostart.matches_current);

        let disabled = set_autostart(&backend, &exe(), false).expect("disable");
        assert!(!disabled.enabled);
        assert!(backend.current().is_none());

        // 写入失败返回可读错误且保留原值
        let failing = FakeBackend {
            value: Mutex::new(Some("\"C:\\Old\\lanbridge.exe\" --autostart".to_string())),
            approved: Mutex::new(None),
            fail_write: true,
        };
        let err = set_autostart(&failing, &exe(), true).expect_err("write should fail");
        assert!(err.to_string().contains("基础设置错误"));
        assert!(err.to_string().contains("写入开机启动项失败"));
        assert_eq!(
            failing.current().as_deref(),
            Some("\"C:\\Old\\lanbridge.exe\" --autostart")
        );

        drop(manager);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_approved_disabled_surfaces_message_and_enable_clears_it() {
        let (dir, db) = temp_db("basic-approved");
        let manager = BasicSettingsManager::load(&db, LaunchOptions::default());
        let backend = FakeBackend::new(Some(
            "\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart",
        ));
        *backend.approved.lock().unwrap() =
            Some(vec![0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

        let state = get_state(&manager, &backend, &exe(), false);
        assert!(state.autostart.enabled && state.autostart.matches_current);
        assert!(state.autostart.startup_approved_disabled);
        let message = state.message.expect("disabled message");
        assert!(message.contains("启动应用"), "{message}");
        assert!(message.contains("重新启用开机启动"), "{message}");

        // 重新启用（Run 值已一致）→ 写回启动应用启用状态并清除提示
        let fixed = set_autostart(&backend, &exe(), true).expect("re-enable");
        assert!(!fixed.startup_approved_disabled);
        let after = get_state(&manager, &backend, &exe(), false);
        assert!(!after.autostart.startup_approved_disabled);
        assert!(after.message.is_none());

        drop(manager);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_close_action_covers_all_combinations() {
        use CloseAction::{Exit, HideToTray, Minimize};

        // 显式退出优先于任何关闭行为与托盘可用性
        for behavior in [
            CloseBehavior::Exit,
            CloseBehavior::Minimize,
            CloseBehavior::MinimizeToTray,
        ] {
            for tray in [false, true] {
                assert_eq!(
                    resolve_close_action(behavior, tray, true),
                    Exit,
                    "显式退出应放行：{behavior:?} tray={tray}"
                );
            }
        }

        assert_eq!(resolve_close_action(CloseBehavior::Exit, false, false), Exit);
        assert_eq!(resolve_close_action(CloseBehavior::Exit, true, false), Exit);
        assert_eq!(
            resolve_close_action(CloseBehavior::Minimize, false, false),
            Minimize
        );
        assert_eq!(
            resolve_close_action(CloseBehavior::Minimize, true, false),
            Minimize
        );
        assert_eq!(
            resolve_close_action(CloseBehavior::MinimizeToTray, true, false),
            HideToTray
        );
        // 托盘不可用时回退最小化到任务栏，不困住用户
        assert_eq!(
            resolve_close_action(CloseBehavior::MinimizeToTray, false, false),
            Minimize
        );
    }

    #[test]
    fn minimize_to_tray_persists_and_reports_tray_unavailable_fallback() {
        let (dir, db) = temp_db("basic-tray");
        let manager = BasicSettingsManager::load(&db, LaunchOptions::default());
        let backend = FakeBackend::new(None);

        save_settings(
            &db,
            &manager,
            &BasicSettings {
                close_behavior: CloseBehavior::MinimizeToTray,
            },
        )
        .expect("save minimize_to_tray");
        assert_eq!(manager.close_behavior(), CloseBehavior::MinimizeToTray);

        let raw = settings_db::get_setting(&db, BASIC_SETTINGS_KEY)
            .expect("read raw")
            .expect("row present");
        assert_eq!(raw, r#"{"closeBehavior":"minimize_to_tray"}"#);

        // 重启加载后保持
        let reloaded = BasicSettingsManager::load(&db, LaunchOptions::default());
        assert_eq!(reloaded.close_behavior(), CloseBehavior::MinimizeToTray);

        // 托盘可用：无回退提示
        let with_tray = get_state(&reloaded, &backend, &exe(), true);
        assert_eq!(with_tray.close_behavior, CloseBehavior::MinimizeToTray);
        assert!(with_tray.tray_available);
        assert!(with_tray.message.is_none());

        // 托盘不可用：提示实际按最小化主窗口处理
        let without_tray = get_state(&reloaded, &backend, &exe(), false);
        assert!(!without_tray.tray_available);
        let message = without_tray.message.expect("应提示托盘不可用回退");
        assert!(message.contains("系统托盘当前不可用"));
        assert!(message.contains("最小化主窗口"));

        drop(reloaded);
        drop(manager);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
