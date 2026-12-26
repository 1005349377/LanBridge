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

/// 链式代理页完整状态。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainState {
    pub chains: Vec<ChainView>,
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
