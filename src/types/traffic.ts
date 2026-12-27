/**
 * 流量统计类型（P4-005），与 Rust `models/traffic.rs` 的序列化结构一一对应。
 * 实时速率 / 本次核心累计来自运行中 Mihomo `GET /traffic` 推送；
 * 今日累计与最近 30 分钟桶来自本地 SQLite `traffic_stats`（仅聚合字节数）。
 */

export interface TrafficBucket {
  /** 分钟桶起点（Unix 毫秒，整分钟对齐） */
  periodStartMs: number;
  uploadBytes: number;
  downloadBytes: number;
}

export interface TrafficState {
  /** 核心进程是否运行 */
  running: boolean;
  /** `/traffic` 流是否已连接并收到有效数据（false 时实时速率为 0） */
  ready: boolean;
  /** 当前实时上行速率（字节/秒，核心最近一次 tick 的 `up`） */
  uploadRateBytesPerSec: number;
  /** 当前实时下行速率（字节/秒，核心最近一次 tick 的 `down`） */
  downloadRateBytesPerSec: number;
  /** 本次核心运行累计上行字节数（`upTotal`） */
  sessionUploadBytes: number;
  /** 本次核心运行累计下行字节数（`downTotal`） */
  sessionDownloadBytes: number;
  /** 本地自然日累计上行字节数（`traffic_stats` 日桶） */
  todayUploadBytes: number;
  /** 本地自然日累计下行字节数 */
  todayDownloadBytes: number;
  /** 最近 30 个分钟桶（含当前分钟，升序，无数据补 0） */
  recentMinutes: TrafficBucket[];
  /** 最近一次收到核心 tick 的时间（Unix 毫秒；尚未收到为 null） */
  lastSampleAtMs: number | null;
  /** 本次查询时间（Unix 毫秒） */
  updatedAtMs: number;
  /** 不可用 / 采样异常 / 写库失败等可读说明 */
  message: string | null;
}
