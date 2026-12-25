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

/// 从数据库读取基础设置；记录缺失或内容损坏时回退默认值。
pub fn load_settings(db: &Database) -> BasicSettings {
    match settings_db::get_setting(db, BASIC_SETTINGS_KEY) {
        Ok(Some(raw)) => match serde_json::from_str::<BasicSettings>(&raw) {
            Ok(settings) => settings,
            Err(_) => {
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
pub fn get_state(
    manager: &BasicSettingsManager,
    backend: &dyn AutostartBackend,
    exe: &Path,
) -> BasicSettingsState {
    let autostart = autostart::status(backend, exe);
    let message = if !autostart.supported {
        Some("当前平台不支持开机启动设置（仅支持 Windows 当前用户注册表）。".to_string())
    } else if autostart.stale {
        Some(
            "检测到开机启动项指向其他程序路径（程序可能已移动或升级），可点击「修复开机启动」写入当前路径。"
                .to_string(),
        )
    } else {
        None
    };

    BasicSettingsState {
        close_behavior: manager.close_behavior(),
        autostart,
        launch: manager.launch_info(),
        startup_args: launch::supported_args(),
        // 系统托盘（P3-006）尚未接入，当前不提供「最小化到托盘」
        tray_available: false,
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
        fail_write: bool,
    }

    impl FakeBackend {
        fn new(value: Option<&str>) -> Self {
            Self {
                value: Mutex::new(value.map(str::to_string)),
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
        let state = get_state(&manager, &backend, &exe());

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
            get_state(&reloaded, &FakeBackend::new(None), &exe()).close_behavior,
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
    fn corrupt_or_unknown_stored_settings_fall_back_to_exit() {
        for raw in [
            "not json",
            r#"{"closeBehavior":"tray"}"#,
            r#"{"closeBehavior":"minimize","unexpected":1}"#,
            "[]",
        ] {
            let (dir, db) = temp_db("basic-corrupt");
            settings_db::set_setting(&db, BASIC_SETTINGS_KEY, raw).expect("seed corrupt");
            let manager = BasicSettingsManager::load(&db, LaunchOptions::default());
            assert_eq!(
                manager.close_behavior(),
                CloseBehavior::Exit,
                "损坏内容应回退默认 exit：{raw}"
            );
            drop(manager);
            drop(db);
            let _ = std::fs::remove_dir_all(&dir);
        }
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
        let stale_state = get_state(&manager, &backend, &exe());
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
        let state = get_state(&manager, &backend, &exe());
        assert!(state.message.is_none());
        assert!(state.autostart.enabled && state.autostart.matches_current);

        let disabled = set_autostart(&backend, &exe(), false).expect("disable");
        assert!(!disabled.enabled);
        assert!(backend.current().is_none());

        // 写入失败返回可读错误且保留原值
        let failing = FakeBackend {
            value: Mutex::new(Some("\"C:\\Old\\lanbridge.exe\" --autostart".to_string())),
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
}
