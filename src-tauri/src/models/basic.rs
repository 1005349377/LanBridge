//! 基础设置模型（P3-005 / P3-006）：开机启动、关闭行为与启动参数。
//!
//! - `AutostartStatus` 来自当前用户 Run 注册表的真实读取结果与当前程序路径对比；
//! - `BasicSettingsState` 为 `get_basic_settings_state` / 保存 / 切换开机启动命令的共同返回视图；
//! - 返回值只包含可展示的路径、注册表位置与命令，不包含凭据或敏感信息。

use serde::{Deserialize, Serialize};

/// 关闭主窗口时的行为。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    /// 退出应用（默认）：关闭主窗口即退出并执行系统代理 / TUN / 核心清理
    #[default]
    Exit,
    /// 最小化主窗口保持后台运行（核心与系统代理 / TUN 继续工作）
    Minimize,
    /// 最小化到系统托盘（隐藏主窗口，P3-006）：托盘不可用时回退为 `Minimize`
    MinimizeToTray,
}

/// 持久化到 `app_settings`（key `basic_settings`）的基础设置。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BasicSettings {
    /// 关闭主窗口时的行为
    pub close_behavior: CloseBehavior,
}

/// 当前用户 Run 注册表开机启动状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartStatus {
    /// 当前平台是否支持开机启动（仅 Windows 为 true）
    pub supported: bool,
    /// 注册表中是否存在本应用的开机启动值
    pub enabled: bool,
    /// 注册表值是否与「当前程序路径 + `--autostart`」一致
    pub matches_current: bool,
    /// 存在开机启动值但指向其他路径 / 参数（需要修复）
    pub stale: bool,
    /// 任务管理器「启动应用」（`StartupApproved\Run`）是否已禁用本启动项
    pub startup_approved_disabled: bool,
    /// 写入的注册表值名称
    pub value_name: String,
    /// 注册表位置（面向界面的展示文本）
    pub registry_key: String,
    /// 注册表中当前值（不存在时为 None）
    pub entry_command: Option<String>,
    /// 期望写入的启动命令（`"<exe>" --autostart`）
    pub expected_command: String,
    /// 当前运行程序完整路径
    pub current_exe: String,
    /// 开机启动参数
    pub startup_arg: String,
    /// 读取注册表失败时的可读错误（不包含凭据）
    pub error: Option<String>,
}

/// 支持的启动参数说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupArgInfo {
    /// 参数名（例如 `--autostart`）
    pub flag: String,
    /// 说明
    pub description: String,
}

/// 本次进程启动信息（由真实命令行业务参数解析得到）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchInfo {
    /// 是否由开机启动拉起（命令行包含 `--autostart`）
    pub launched_via_autostart: bool,
    /// 启动时是否最小化主窗口（`--autostart` 或 `--minimized`）
    pub started_minimized: bool,
    /// 本次识别到的业务启动参数（按出现顺序去重）
    pub launch_flags: Vec<String>,
}

/// 基础设置状态（`get_basic_settings_state` / 保存 / 切换开机启动的共同返回值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BasicSettingsState {
    /// 当前关闭行为
    pub close_behavior: CloseBehavior,
    /// 开机启动真实状态
    pub autostart: AutostartStatus,
    /// 本次启动信息
    pub launch: LaunchInfo,
    /// 支持的启动参数说明
    pub startup_args: Vec<StartupArgInfo>,
    /// 系统托盘是否已就绪（Windows 且托盘图标创建成功；P3-006）
    pub tray_available: bool,
    /// 状态说明 / 警告（已脱敏）
    pub message: Option<String>,
    /// 本次查询时间（Unix 毫秒）
    pub updated_at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_behavior_serializes_to_stable_values() {
        assert_eq!(
            serde_json::to_string(&CloseBehavior::Exit).unwrap(),
            "\"exit\""
        );
        assert_eq!(
            serde_json::to_string(&CloseBehavior::Minimize).unwrap(),
            "\"minimize\""
        );
        assert_eq!(
            serde_json::to_string(&CloseBehavior::MinimizeToTray).unwrap(),
            "\"minimize_to_tray\""
        );
        let parsed: CloseBehavior = serde_json::from_str("\"minimize\"").unwrap();
        assert_eq!(parsed, CloseBehavior::Minimize);
        let parsed_tray: CloseBehavior = serde_json::from_str("\"minimize_to_tray\"").unwrap();
        assert_eq!(parsed_tray, CloseBehavior::MinimizeToTray);
        // 旧的未知值仍视为非法（实际枚举值为 minimize_to_tray）
        assert!(serde_json::from_str::<CloseBehavior>("\"tray\"").is_err());
        assert_eq!(CloseBehavior::default(), CloseBehavior::Exit);
    }

    #[test]
    fn basic_settings_round_trip_camel_case() {
        let settings = BasicSettings {
            close_behavior: CloseBehavior::MinimizeToTray,
        };
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["closeBehavior"], "minimize_to_tray");
        let back: BasicSettings = serde_json::from_value(value).unwrap();
        assert_eq!(back, settings);
        assert_eq!(BasicSettings::default().close_behavior, CloseBehavior::Exit);
    }

    #[test]
    fn state_serializes_camel_case_fields() {
        let state = BasicSettingsState {
            close_behavior: CloseBehavior::Exit,
            autostart: AutostartStatus {
                supported: true,
                enabled: false,
                matches_current: false,
                stale: false,
                startup_approved_disabled: false,
                value_name: "LanBridge".to_string(),
                registry_key: "HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"
                    .to_string(),
                entry_command: None,
                expected_command: "\"C:\\LanBridge\\lanbridge.exe\" --autostart".to_string(),
                current_exe: "C:\\LanBridge\\lanbridge.exe".to_string(),
                startup_arg: "--autostart".to_string(),
                error: None,
            },
            launch: LaunchInfo {
                launched_via_autostart: false,
                started_minimized: false,
                launch_flags: vec![],
            },
            startup_args: vec![StartupArgInfo {
                flag: "--autostart".to_string(),
                description: "开机启动".to_string(),
            }],
            tray_available: false,
            message: None,
            updated_at_ms: 1,
        };
        let value = serde_json::to_value(&state).unwrap();
        let obj = value.as_object().unwrap();
        for key in [
            "closeBehavior",
            "autostart",
            "launch",
            "startupArgs",
            "trayAvailable",
            "message",
            "updatedAtMs",
        ] {
            assert!(obj.contains_key(key), "缺少字段 {key}");
        }
        for key in [
            "supported",
            "enabled",
            "matchesCurrent",
            "stale",
            "startupApprovedDisabled",
            "valueName",
            "registryKey",
            "entryCommand",
            "expectedCommand",
            "currentExe",
            "startupArg",
            "error",
        ] {
            assert!(
                value["autostart"].as_object().unwrap().contains_key(key),
                "autostart 缺少字段 {key}"
            );
        }
        for key in ["launchedViaAutostart", "startedMinimized", "launchFlags"] {
            assert!(
                value["launch"].as_object().unwrap().contains_key(key),
                "launch 缺少字段 {key}"
            );
        }
    }
}
