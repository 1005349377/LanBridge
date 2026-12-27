//! 流量统计模块（P4-005）。
//!
//! - `service`：实时速率 / 本次核心累计来自运行中 Mihomo Controller `GET /traffic` 流，
//!   按分钟与本地自然日聚合写入 SQLite `traffic_stats`，供顶栏与仪表盘查询。

pub mod service;
