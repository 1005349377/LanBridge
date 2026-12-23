//! Windows 系统代理状态模型（P2-004）。
//!
//! 返回值只包含面向界面的状态与可展示地址，不包含 `AutoConfigURL` 原文（可能含凭据）
//! 或任何凭据字段；`currentProxyServer` 读取注册表原值并在 Rust 侧截断、脱敏。

/// 系统代理当前状态（`get_system_proxy_status` 等命令返回值）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemProxyStatus {
    /// 当前平台是否支持系统代理管理（Windows 为 true）
    pub platform_supported: bool,
    /// 是否存在本应用写入的接管状态文件（含冲突 / 损坏状态文件）
    pub managed_by_app: bool,
    /// 当前注册表 `ProxyEnable` 是否启用（非 0）
    pub enabled: bool,
    /// 当前注册表是否仍等于本应用上次写入的接管值（仅在由本应用开启且未被外部修改时为 true）
    pub applied_active: bool,
    /// 当前注册表 `ProxyServer` 原值（已截断、脱敏；不会包含 AutoConfigURL 或 Secret）
    pub current_proxy_server: Option<String>,
    /// 本应用上次应用的地址（`127.0.0.1:<mixed>`）；未接管时为 None
    pub applied_address: Option<String>,
    /// 上次启用系统代理的时间（Unix 毫秒）
    pub applied_at_ms: Option<u64>,
    /// 原始设置快照的采集时间（Unix 毫秒）
    pub snapshot_at_ms: Option<u64>,
    /// 检测到外部修改或状态文件损坏（此时不自动覆盖当前系统设置）
    pub conflict: bool,
    /// 当前注册表是否存在 `AutoConfigURL`（PAC）；不返回其原文
    pub has_auto_config_url: bool,
    /// 原始设置中存在 PAC，且在应用接管期间被临时清空（关闭 / 退出时恢复）
    pub disabled_auto_config: bool,
    /// 核心 Controller 是否已就绪（进程存活且 `/version`、`/configs` 成功）
    pub core_ready: bool,
    /// 核心进程是否存活
    pub core_running: bool,
    /// 当前是否可执行「启用系统代理」
    pub can_enable: bool,
    /// 当前是否可执行「关闭系统代理」
    pub can_disable: bool,
    /// 状态说明或冲突 / 警告提示（已脱敏）
    pub message: Option<String>,
}
