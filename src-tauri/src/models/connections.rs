//! 实时连接监控数据模型（P4-004）。
//!
//! 全部字段来自运行中 Mihomo `GET /connections` 的白名单投影：
//! 字符串在返回前已单行化、脱敏并截断；不包含 Secret、凭据或白名单外的响应字段。
//! 实时连接仅在查询响应中存在，不写入 SQLite，也不落盘。

use serde::Serialize;

/// 单条活跃连接（面向界面的白名单投影）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionView {
    /// 核心连接 ID（用于关闭指定连接）
    pub id: String,
    /// 传输层网络（`tcp` / `udp` 等）
    pub network: String,
    /// 连接类型（`HTTP` / `Socks5` / `Tun` 等，来自 `metadata.type`）
    pub kind: String,
    /// 目标主机名（`metadata.host`；IP 连接时可能为空）
    pub host: String,
    /// 嗅探到的域名（`metadata.sniffHost`，非空时提供）
    pub sniff_host: Option<String>,
    /// 目标 IP
    pub destination_ip: String,
    /// 目标端口（无法解析时为 0）
    pub destination_port: u16,
    /// 来源 IP
    pub source_ip: String,
    /// 来源端口（无法解析时为 0）
    pub source_port: u16,
    /// 核心提供的进程名（`metadata.process`；未提供时为 None）
    pub process: Option<String>,
    /// 核心提供的进程映像路径（`metadata.processPath`；未提供时为 None）
    pub process_path: Option<String>,
    /// 命中规则类型（`rule`，如 `Domain` / `IPCIDR` / `Match`）
    pub rule: String,
    /// 命中规则的匹配内容（`rulePayload`）
    pub rule_payload: String,
    /// 代理链路（Mihomo 原始顺序：末端节点 → … → 命中策略组；直连为 `["DIRECT"]`）
    pub chains: Vec<String>,
    /// 上行字节数
    pub upload_bytes: u64,
    /// 下行字节数
    pub download_bytes: u64,
    /// 连接开始时间（`start` 解析为 Unix 毫秒；解析失败为 None）
    pub started_at_ms: Option<u64>,
    /// 连接开始时间原文（已单行化 / 截断；解析失败时仍可用于展示）
    pub started_at_text: String,
}

/// 连接页完整状态：核心就绪情况、活跃连接与累计流量。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionsState {
    /// 核心进程是否运行
    pub running: bool,
    /// 是否成功读取到核心 `/connections`（false 时 `connections` 恒为空）
    pub ready: bool,
    /// 当前活跃连接（按核心返回顺序，最多 `MAX_CONNECTIONS` 条）
    pub connections: Vec<ConnectionView>,
    /// 核心自启动以来的累计上行字节数（`uploadTotal`）
    pub total_upload_bytes: u64,
    /// 核心自启动以来的累计下行字节数（`downloadTotal`）
    pub total_download_bytes: u64,
    /// 本次查询时间（Unix 毫秒）
    pub updated_at_ms: u64,
    /// 不可用 / 截断等可读说明
    pub message: Option<String>,
}
