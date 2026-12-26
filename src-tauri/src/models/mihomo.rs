//! Mihomo 核心相关数据模型。

use serde::{Deserialize, Serialize};

/// 核心二进制检测状态（对应 `get_mihomo_core_info` 返回值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MihomoCoreStatus {
    /// 文件存在，SHA-256 与预期一致，版本探测通过
    Ready,
    /// 未找到二进制文件
    Missing,
    /// 文件存在但 SHA-256 与预期不一致（出于安全考虑不会执行该文件）
    ChecksumMismatch,
    /// 完整性校验通过，但版本与项目固定的预期版本不一致
    VersionMismatch,
    /// 无法执行 `-v` 版本探测（进程启动失败、非零退出或输出无法解析）
    ProbeFailed,
}

/// Mihomo 核心二进制信息。只描述二进制是否就绪，不包含任何运行状态。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoCoreInfo {
    pub status: MihomoCoreStatus,
    /// 二进制是否通过校验并可用于后续启动流程
    pub available: bool,
    /// 项目固定的预期版本（如 `v1.19.35`）
    pub expected_version: String,
    /// 实际探测到的版本号
    pub version: Option<String>,
    /// `mihomo -v` 输出的第一行完整文本
    pub version_line: Option<String>,
    /// 二进制构建标签（`Use tags: ...`）
    pub tags: Option<String>,
    /// 解析到的二进制绝对路径
    pub path: Option<String>,
    pub binary_size_bytes: Option<u64>,
    /// 实际计算得到的 SHA-256（小写十六进制）
    pub sha256: Option<String>,
    pub checksum_ok: bool,
    /// 固定的官方发布来源
    pub source_url: String,
    /// 面向用户的错误说明（仅在非 Ready 时出现）
    pub message: Option<String>,
}

/// Mihomo 端口配置（默认值来自 PROJECT_SPEC.md 第 3 节建议端口）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoPorts {
    /// HTTP 代理端口
    pub http: u16,
    /// SOCKS 代理端口
    pub socks: u16,
    /// 混合代理端口
    pub mixed: u16,
    /// Controller API 端口（仅绑定 127.0.0.1）
    pub controller: u16,
}

impl Default for MihomoPorts {
    fn default() -> Self {
        Self {
            http: 7890,
            socks: 7891,
            mixed: 7893,
            controller: 9090,
        }
    }
}

impl MihomoPorts {
    /// 按固定顺序返回 (端口角色, 端口号)，用于端口检查与后续配置生成。
    pub fn entries(&self) -> [PortRole; 4] {
        [
            PortRole::Http,
            PortRole::Socks,
            PortRole::Mixed,
            PortRole::Controller,
        ]
    }

    pub fn port_of(&self, role: PortRole) -> u16 {
        match role {
            PortRole::Http => self.http,
            PortRole::Socks => self.socks,
            PortRole::Mixed => self.mixed,
            PortRole::Controller => self.controller,
        }
    }
}

/// 端口角色（与 `MihomoPorts` 字段一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortRole {
    Http,
    Socks,
    Mixed,
    Controller,
}

/// 单个端口的检查结果。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortCheckItem {
    pub role: PortRole,
    pub port: u16,
    pub available: bool,
    /// 不可用时的可读原因；可用时为 None
    pub message: Option<String>,
}

/// 端口检查报告（真实对 `127.0.0.1:port` 执行 bind 探测）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortCheckReport {
    pub all_available: bool,
    pub items: Vec<PortCheckItem>,
}

/// `prepare_mihomo_config` 的返回结构。注意：不包含 Controller Secret。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoConfigInfo {
    /// 生成的运行配置路径
    pub config_path: String,
    /// Mihomo 工作目录（`-d` 参数）
    pub working_dir: String,
    /// 本次调用是否写入/更新了配置文件
    pub generated: bool,
    /// 配置已写入且全部端口可用，可供 P1-003 启动核心使用
    pub ready: bool,
    pub ports: MihomoPorts,
    /// Controller 实际监听地址，固定为 `127.0.0.1:<port>`
    pub controller_listen: String,
    pub mode: String,
    pub log_level: String,
    pub port_check: PortCheckReport,
    /// 未就绪时的可读说明
    pub message: Option<String>,
}

/// 最近一次 Mihomo 进程退出的记录（不含 Secret）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoExitInfo {
    /// 退出被记录的时间（Unix 毫秒）
    pub timestamp_ms: u64,
    /// 进程退出码；被系统强制终止且无退出码时为 None
    pub exit_code: Option<i32>,
    /// true = 非用户停止导致的退出（崩溃、被杀等）；false = 用户通过 stop 停止
    pub unexpected: bool,
    /// 面向用户的可读说明（已脱敏）
    pub message: String,
    /// 退出前后若干条脱敏日志片段（最多 8 条）
    pub recent_logs: Vec<String>,
}

/// Mihomo 进程当前状态（`get_mihomo_status` 返回值）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoStatus {
    /// 进程当前是否存活
    pub running: bool,
    /// 当前进程 PID（仅在运行时存在）
    pub pid: Option<u32>,
    /// 本次启动时间（Unix 毫秒，仅在运行时存在）
    pub started_at_ms: Option<u64>,
    /// 已运行秒数（仅在运行时存在）
    pub uptime_secs: Option<u64>,
    /// 运行工作目录（`-d` 参数）；启动过至少一次后保留
    pub working_dir: Option<String>,
    /// 运行配置文件路径（`-f` 参数）；启动过至少一次后保留
    pub config_path: Option<String>,
    /// Controller 监听地址（固定回环）
    pub controller_listen: String,
    /// 最近一次退出记录；从未退出过为 None
    pub last_exit: Option<MihomoExitInfo>,
}

/// Controller `GET /version` 的响应（字段与 Mihomo 返回一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerVersion {
    /// 是否为 Meta 内核（Mihomo 固定返回 true）
    #[serde(default)]
    pub meta: bool,
    /// 核心版本号，例如 `v1.19.35`
    pub version: String,
}

/// Controller `GET /configs` 的关键运行设置白名单子集（**不包含 Secret**）。
///
/// 只挑选应用关心的字段：即便核心将来在响应中加入敏感字段，也不会被读取或转发给前端。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoRuntimeConfig {
    pub port: u16,
    pub socks_port: u16,
    pub mixed_port: u16,
    pub allow_lan: bool,
    pub bind_address: String,
    pub mode: String,
    pub log_level: String,
    pub ipv6: bool,
}

/// 结合进程状态与 Controller API 的真实运行状态（`get_mihomo_runtime_status` 返回值）。
///
/// 不包含 Secret；`ready` 仅在进程存活且 `/version`、`/configs` 均成功时为 true。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoRuntimeStatus {
    /// 进程是否存活（来自进程管理器）
    pub process_running: bool,
    /// 核心是否真实就绪（进程存活 + Controller 可认证访问 + 版本与运行配置读取成功）
    pub ready: bool,
    /// 本次查询是否成功访问 Controller API（`/version` 成功即视为可达）
    pub controller_reachable: bool,
    pub pid: Option<u32>,
    pub uptime_secs: Option<u64>,
    /// Controller 监听地址（固定回环）
    pub controller_listen: String,
    /// Controller 报告的版本号
    pub version: Option<String>,
    /// 是否为 Meta 内核
    pub meta: Option<bool>,
    /// Controller 报告版本是否与项目固定版本（`EXPECTED_VERSION`）一致
    pub version_matches_expected: Option<bool>,
    /// Controller 返回的运行配置子集
    pub config: Option<MihomoRuntimeConfig>,
    /// 本次查询时间（Unix 毫秒）
    pub checked_at_ms: u64,
    /// 未就绪 / 失败时的可读说明（已脱敏）
    pub message: Option<String>,
}

/// 核心日志来源流。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MihomoLogStream {
    Stdout,
    Stderr,
}

/// 单条核心日志（已脱敏；时间戳为 Rust 侧采集时间）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoLogEntry {
    /// 本次核心运行内的递增序号（从 1 开始，重启核心后重新计数）
    pub seq: u64,
    /// 采集时间（Unix 毫秒）
    pub timestamp_ms: u64,
    /// 输出来源（stdout / stderr）
    pub stream: MihomoLogStream,
    /// 已脱敏、去除 ANSI 后的单行文本
    pub message: String,
}

/// `get_mihomo_logs` 的返回结构：当前会话内存缓冲中的最近日志与落盘信息（均不含 Secret）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoLogsReport {
    /// 最近 `limit` 条日志（按时间从旧到新）
    pub entries: Vec<MihomoLogEntry>,
    /// 当前内存缓冲的总条数（最大 500）
    pub total_buffered: usize,
    /// 本次查询实际生效的条数上限
    pub limit: u32,
    /// 落盘日志文件路径（核心启动过至少一次后存在）
    pub log_file_path: Option<String>,
    /// 落盘日志文件当前大小（字节）
    pub log_file_size_bytes: Option<u64>,
    /// 落盘 / 轮转失败时的可读说明（失败不影响内存缓冲采集）
    pub log_file_error: Option<String>,
    /// 本次查询时间（Unix 毫秒）
    pub captured_at_ms: u64,
}

/// 单个代理组（`get_mihomo_proxies` 返回值中的组，来自 Controller `/proxies`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyGroupView {
    pub name: String,
    /// Mihomo 代理组类型（`Selector` / `URLTest` / `Fallback` / `LoadBalance` / `Relay` 等）
    #[serde(rename = "type")]
    pub kind: String,
    /// 当前选择的成员（Selector 为手动选择，自动组为核心自动选择结果）
    pub now: Option<String>,
    /// 可选成员名列表
    pub all: Vec<String>,
    /// 是否支持通过 `PUT /proxies/{name}` 手动切换（仅实测可切换的 `Selector` 类型为 true）
    pub selectable: bool,
}

/// 节点基础信息（`get_mihomo_proxies` 返回值中的节点；不含任何凭据字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyNodeView {
    pub name: String,
    /// 节点协议类型（Mihomo 返回的 `type`，如 `Http` / `Shadowsocks` / `Vmess` 等）
    #[serde(rename = "type")]
    pub kind: String,
    /// 运行配置静态 `proxies` 中的服务器地址；来自 `proxy-providers` 或无静态配置时为 None
    pub server: Option<String>,
    /// 运行配置静态 `proxies` 中的端口；同上
    pub port: Option<u16>,
    /// 最近一次成功延迟（毫秒）；未测试或最近一次测试失败为 None（不伪造 0）
    pub delay_ms: Option<u32>,
    /// 核心报告的可用状态；核心未提供时为 None
    pub alive: Option<bool>,
    /// 是否支持 UDP（核心报告）
    pub udp: Option<bool>,
}

/// `get_mihomo_proxies` 返回值：运行中核心的真实代理组与节点。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoProxiesView {
    /// 进程是否存活
    pub running: bool,
    /// 是否已成功读取真实代理数据（未运行 / 不可达 / 未就绪时为 false，且不返回任何条目）
    pub ready: bool,
    /// 核心运行模式（来自 Controller `/configs`，未就绪时为 None）
    pub mode: Option<String>,
    pub groups: Vec<ProxyGroupView>,
    pub nodes: Vec<ProxyNodeView>,
    /// 本次查询时间（Unix 毫秒）
    pub updated_at_ms: u64,
    /// 未就绪 / 失败时的可读说明（已脱敏，不含 Secret）
    pub message: Option<String>,
}

/// 单节点延迟测试结果（`test_proxy_delay` 返回值 / 批量测速的逐项结果）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyDelayResult {
    pub name: String,
    /// 测试是否成功（由核心返回正延迟毫秒数为准）
    pub ok: bool,
    /// 成功时为核心实测毫秒数；失败时为 None
    pub delay_ms: Option<u32>,
    /// 失败时的可读原因（已脱敏，不含 Secret 或原始响应体）
    pub error: Option<String>,
    pub tested_at_ms: u64,
    /// 本次测速使用的目标 URL
    pub url: String,
}

/// 批量延迟测试结果（`test_proxies_delay` 返回值）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyDelayBatchResult {
    /// 与请求的节点顺序一致
    pub results: Vec<ProxyDelayResult>,
    /// 本次测速使用的目标 URL
    pub url: String,
    /// 本次测速使用的超时（毫秒）
    pub timeout_ms: u32,
    /// 批量测速结束时间（Unix 毫秒）
    pub tested_at_ms: u64,
}

/// `ControllerClient::query_dns` 的解析结果：仅 DNS 状态码与答案文本（不含原始响应体）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsQueryOutcome {
    /// DNS 响应状态码（0 表示成功；3 为 NXDOMAIN 等）
    pub status: i64,
    /// `Answer[].data` 白名单文本（如 A 记录的 IP 文本）
    pub answers: Vec<String>,
}

/// `ControllerClient::query_dns_records` 的单条答案（`Answer[]` 白名单字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsQueryRecord {
    pub name: String,
    /// DNS 记录类型数值（1 = A、28 = AAAA、5 = CNAME、16 = TXT、15 = MX、2 = NS…）
    pub record_type: u32,
    pub ttl: Option<u32>,
    pub data: String,
}

/// `ControllerClient::query_dns_records` 的解析结果：DNS 状态码与答案记录（不含原始响应体）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsQueryReply {
    /// DNS 响应状态码（0 表示成功；3 为 NXDOMAIN 等；-1 表示响应缺少 Status）
    pub status: i64,
    pub answers: Vec<DnsQueryRecord>,
}
