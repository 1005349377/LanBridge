//! 流量统计数据模型（P4-005）。
//!
//! 实时速率 / 本次核心累计来自运行中 Mihomo Controller `GET /traffic` 流；
//! 今日累计与最近 30 分钟明细来自本地 SQLite `traffic_stats` 的分钟 / 自然日聚合桶。
//! 仅包含聚合字节数与可读状态，不包含连接、域名、进程、凭据或 Secret。

use serde::Serialize;

/// 单个分钟桶的上下行字节数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrafficBucket {
    /// 分钟桶起点（Unix 毫秒，整分钟对齐）
    pub period_start_ms: u64,
    /// 该分钟内累计上行字节数
    pub upload_bytes: u64,
    /// 该分钟内累计下行字节数
    pub download_bytes: u64,
}

/// 流量统计页 / 仪表盘 / 顶栏完整状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrafficState {
    /// 核心进程是否运行
    pub running: bool,
    /// `/traffic` 流是否已连接并收到有效数据（false 时实时速率为 0）
    pub ready: bool,
    /// 当前实时上行速率（字节/秒，来自核心最近一次 tick 的 `up`）
    pub upload_rate_bytes_per_sec: u64,
    /// 当前实时下行速率（字节/秒，来自核心最近一次 tick 的 `down`）
    pub download_rate_bytes_per_sec: u64,
    /// 本次核心运行累计上行字节数（`upTotal`）
    pub session_upload_bytes: u64,
    /// 本次核心运行累计下行字节数（`downTotal`）
    pub session_download_bytes: u64,
    /// 本地自然日累计上行字节数（`traffic_stats.period_type = 'day'`）
    pub today_upload_bytes: u64,
    /// 本地自然日累计下行字节数
    pub today_download_bytes: u64,
    /// 最近 30 个分钟桶（含当前分钟，按时间升序；无数据的分钟补 0）
    pub recent_minutes: Vec<TrafficBucket>,
    /// 最近一次收到核心 tick 的时间（Unix 毫秒；尚未收到为 None）
    pub last_sample_at_ms: Option<u64>,
    /// 本次查询时间（Unix 毫秒）
    pub updated_at_ms: u64,
    /// 不可用 / 采样异常 / 写库失败等可读说明
    pub message: Option<String>,
}
