//! 链式代理（Chain Proxy，P4-001）数据模型。
//!
//! - 一条链路由「有序上游节点（至少 1 个）」+「出口节点」组成，按顺序经 Mihomo `dialer-proxy` 串接；
//! - 持久化定义 `ChainDefinition` 存于 `chain_configs.config_json`；运行配置中的派生节点与链代理组
//!   由 `chain::materialize` 纯函数生成，不落库；
//! - IPC 返回的 `ChainState` / `ChainView` 不包含任何节点凭据或原始节点定义。

use serde::{Deserialize, Serialize};

/// 链路定义格式版本（写入 `config_json`）。
pub const CHAIN_DEFINITION_VERSION: u32 = 1;

/// 单条链路最多上游节点数。
pub const MAX_CHAIN_HOPS: usize = 8;

/// 最多链路条数。
pub const MAX_CHAINS: usize = 32;

/// 链路名称最大字符数。
pub const MAX_CHAIN_NAME_CHARS: usize = 60;

/// 节点名称最大字符数（与规则策略 / 代理名限制保持一致）。
pub const MAX_CHAIN_NODE_NAME_CHARS: usize = 120;

fn default_version() -> u32 {
    CHAIN_DEFINITION_VERSION
}

/// 链路定义（`chain_configs.config_json` 的 JSON 结构）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChainDefinition {
    #[serde(default = "default_version")]
    pub version: u32,
    /// 上游节点名称（按从近到远的顺序；第 1 跳直接连接，后续跳经前一跳拨号）
    pub hops: Vec<String>,
    /// 出口节点名称（经最后一个上游节点拨号）
    pub exit_node: String,
}

/// 数据库中的一条链路记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainConfig {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub definition: ChainDefinition,
    pub created_at: u64,
    pub updated_at: u64,
}

/// 可供链路选择的节点（来自当前合成配置 `proxies`，仅名称与协议类型）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainProxyOption {
    pub name: String,
    pub kind: String,
}

/// 链路的只读视图（含派生名称与生效状态）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainView {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// 上游节点（从近到远）
    pub hops: Vec<String>,
    pub exit_node: String,
    /// 该链路对应的代理组名称（`链式代理 · <名称>`）
    pub group_name: String,
    /// 当前是否真实写入运行配置（启用、引用完整且无名称冲突）
    pub effective: bool,
    /// 启用但被跳过时的原因；正常生效或已停用时为 `None`
    pub warning: Option<String>,
    /// 当前缺失的引用节点名称（用于界面提示）
    pub missing_refs: Vec<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

/// 当前版本无法解析、已跳过并保留原数据的链路（P5-005 兼容层：由更新版本写入或定义版本不受支持）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsupportedChainView {
    pub id: String,
    pub name: String,
    /// 原始 `config_json` 中声明的定义版本（无法读取时为 None）
    pub version: Option<u32>,
    /// 面向界面的说明（不含原始 JSON 或节点名称）
    pub reason: String,
}

/// 链式代理页完整状态。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainState {
    pub chains: Vec<ChainView>,
    /// 当前版本无法解析、已跳过并保留原数据的链路（P5-005；正常为空列表）
    pub unsupported_chains: Vec<UnsupportedChainView>,
    /// 当前启用配置中可选的节点（`proxies` 名称 + 协议类型）
    pub available_proxies: Vec<ChainProxyOption>,
    pub active_profile_name: Option<String>,
    pub core_running: bool,
    /// 核心运行中且运行配置与期望不一致 / 配置在启动后变化：需重启核心生效
    pub restart_required: bool,
    pub chain_limit: u32,
    pub max_hops: u32,
    pub updated_at_ms: u64,
}

/// 链路写操作（创建 / 编辑 / 启停 / 删除）结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainChangeResult {
    pub state: ChainState,
    /// 本次操作是否已替换 `mihomo/config.yaml`（通过真实 `mihomo -t` 校验并备份旧配置）
    pub runtime_config_changed: bool,
    pub restart_required: bool,
}

/* ------------------------- 链路诊断与出口 IP（P4-002） ------------------------- */

/// 诊断步骤结果（TCP 直连 / 前缀路径 HTTP 探测等单步）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainDiagStep {
    pub ok: bool,
    /// 成功或得到响应时的耗时（毫秒）
    pub latency_ms: Option<u64>,
    /// 得到 HTTP 响应时的状态码
    pub status: Option<u16>,
    /// 失败原因（可读、已脱敏）；成功时为 None
    pub error: Option<String>,
}

/// 逐跳诊断中的节点角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainDiagHopRole {
    /// 上游节点（按从近到远排序）
    Upstream,
    /// 出口节点（链路最后一跳）
    Exit,
}

/// 单跳诊断：直连 TCP 可达性 + 经此前缀的真实 HTTP 探测。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainDiagHop {
    /// 从 1 开始的跳序号（出口为 `hops.len() + 1`）
    pub index: u32,
    pub role: ChainDiagHopRole,
    /// 原始节点名称
    pub node: String,
    /// 运行配置中对应的派生节点名称
    pub derived_name: String,
    /// 节点协议类型（如 `http` / `socks5` / `trojan` 等）
    pub kind: Option<String>,
    pub server: Option<String>,
    pub port: Option<u16>,
    /// 从本机直连节点 `server:port` 的 TCP 探测结果
    pub tcp: ChainDiagStep,
    /// 经「本机 → 第 1 跳 → … → 本跳」前缀访问测试地址的真实 HTTP 探测结果
    pub path: ChainDiagStep,
}

/// 链路诊断中的 DNS 检测结果（临时诊断核心 `/dns/query`）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainDiagDns {
    pub ok: bool,
    pub query: String,
    pub record_type: String,
    pub latency_ms: Option<u64>,
    pub answers: Vec<String>,
    pub error: Option<String>,
}

/// 链路诊断中的 TLS 检测结果（经整条链路访问 HTTPS 测试地址）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainDiagTls {
    pub ok: bool,
    pub target: String,
    pub status: Option<u16>,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

/// 出口 IP 探测结果（经链或直连）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainDiagIpProbe {
    pub ok: bool,
    pub ip: Option<String>,
    pub latency_ms: Option<u64>,
    /// 成功返回 IP 的回显端点（协议 + 主机，不含查询参数）
    pub target: Option<String>,
    pub error: Option<String>,
}

/// 链路出口 IP 对照结果：经链 vs 直连。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainDiagExitIp {
    pub via_chain: ChainDiagIpProbe,
    pub direct: ChainDiagIpProbe,
    /// 两者均成功且 IP 不同（说明流量确实从链路出口离开）
    pub differs: bool,
}

/// 诊断日志级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainDiagLogLevel {
    Info,
    Warn,
    Error,
}

/// 单条诊断日志（已脱敏，不含节点凭据 / Secret）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainDiagLogEntry {
    pub time_ms: u64,
    pub level: ChainDiagLogLevel,
    pub message: String,
}

/// 链路诊断完整结果（`diagnose_chain` 返回值）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainDiagnosis {
    pub chain_id: String,
    pub chain_name: String,
    pub group_name: String,
    pub checked_at_ms: u64,
    pub duration_ms: u64,
    /// 整体是否通过（逐跳 TCP + 前缀路径 + DNS + TLS + 经链出口 IP）
    pub ok: bool,
    /// 总体结论（可读摘要）
    pub summary: String,
    pub hops: Vec<ChainDiagHop>,
    pub dns: ChainDiagDns,
    pub tls: ChainDiagTls,
    pub exit_ip: ChainDiagExitIp,
    pub logs: Vec<ChainDiagLogEntry>,
}

/// 仪表盘「当前出口 IP」检测结果（`detect_exit_ip` 返回值）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitIpReport {
    pub ip: Option<String>,
    /// `"core"`：经运行中核心混合端口；`"direct"`：核心未运行 / 未就绪，直连检测
    pub source: String,
    pub target: Option<String>,
    pub latency_ms: Option<u64>,
    pub checked_at_ms: u64,
    /// 失败原因或说明（如核心未运行时提示当前为直连出口 IP）
    pub message: Option<String>,
}
