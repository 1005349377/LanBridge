//! TUN 模式模型（P3-004）。
//!
//! - TUN 配置物化在 `custom/override.yaml` 的 `tun` 段（固定安全默认值，不暴露自定义设备名 / stack 表单）；
//! - `TunState` 为 `get_tun_state` 与启停命令的共同返回视图：同时描述配置意向与系统真实状态
//!   （适配器 / 默认路由 / 核心后端），不包含 Secret、配置原文或凭据。

use serde::Serialize;

/// Wintun 依赖检查结果（核心内置 Wintun，只需检查系统驱动文件与核心是否就绪）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WintunStatus {
    /// 是否检测到系统驱动文件 `System32\drivers\wintun.sys`
    pub driver_installed: bool,
    /// 驱动文件路径（平台不支持或未检测到时为 None）
    pub driver_path: Option<String>,
    /// 面向用户的说明（已脱敏）
    pub message: String,
}

/// TUN 模式状态（`get_tun_state` / `enable_tun` / `disable_tun` 返回值）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunState {
    /// 当前平台是否支持 TUN（仅 Windows x64 构建为 true）
    pub platform_supported: bool,
    /// `custom/override.yaml` 是否存在启用的 `tun` 段（用户开关意向）
    pub configured: bool,
    /// TUN 是否真实生效：核心运行于提权后端 + 适配器存在 + 默认路由指向该适配器
    pub active: bool,
    /// 核心进程是否存活
    pub core_running: bool,
    /// 核心是否由提权 helper 托管（仅 TUN 会话）
    pub core_elevated: bool,
    /// 是否检测到 TUN 适配器（别名 `LanBridge`）
    pub adapter_present: bool,
    /// 适配器当前接口索引（存在时）
    pub adapter_if_index: Option<u32>,
    /// 是否存在指向 TUN 适配器的 IPv4 默认路由
    pub route_active: bool,
    /// 检测到残留的 TUN 适配器 / 默认路由（核心未运行或未启用 TUN 时）
    pub residual_detected: bool,
    /// 当前 UI 进程是否具备管理员权限
    pub ui_elevated: bool,
    /// 是否可通过明确授权（UAC）请求提权启动 TUN 核心
    pub can_request_elevation: bool,
    /// 当前使用的适配器别名
    pub device_name: String,
    /// 当前使用的 TUN 协议栈
    pub stack: String,
    /// 当前 DNS 劫持配置
    pub dns_hijack: Vec<String>,
    /// 核心二进制可用性（来自核心检测）
    pub core_available: bool,
    /// Wintun 依赖检查结果
    pub wintun: WintunStatus,
    /// 启动时清理上次异常退出遗留 TUN 配置的恢复提示（本次会话内展示）
    pub recovery_notice: Option<String>,
    /// 状态说明、警告或修复指引（已脱敏）
    pub message: Option<String>,
    /// 本次查询时间（Unix 毫秒）
    pub updated_at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_serializes_camel_case_without_secrets() {
        let state = TunState {
            platform_supported: true,
            configured: true,
            active: true,
            core_running: true,
            core_elevated: true,
            adapter_present: true,
            adapter_if_index: Some(26),
            route_active: true,
            residual_detected: false,
            ui_elevated: false,
            can_request_elevation: true,
            device_name: "LanBridge".to_string(),
            stack: "system".to_string(),
            dns_hijack: vec!["any:53".to_string(), "tcp://any:53".to_string()],
            core_available: true,
            wintun: WintunStatus {
                driver_installed: true,
                driver_path: Some("C:\\Windows\\System32\\drivers\\wintun.sys".to_string()),
                message: "ok".to_string(),
            },
            recovery_notice: None,
            message: None,
            updated_at_ms: 1,
        };
        let value = serde_json::to_value(&state).unwrap();
        let obj = value.as_object().unwrap();
        for key in [
            "platformSupported",
            "configured",
            "active",
            "coreRunning",
            "coreElevated",
            "adapterPresent",
            "adapterIfIndex",
            "routeActive",
            "residualDetected",
            "uiElevated",
            "canRequestElevation",
            "deviceName",
            "stack",
            "dnsHijack",
            "coreAvailable",
            "wintun",
            "recoveryNotice",
            "message",
            "updatedAtMs",
        ] {
            assert!(obj.contains_key(key), "缺少字段 {key}");
        }
        assert_eq!(obj["wintun"]["driverInstalled"], true);
        assert!(!value.to_string().contains("secret"));
    }
}
