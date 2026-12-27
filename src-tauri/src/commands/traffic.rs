//! 流量统计命令（P4-005）。
//!
//! 只做参数整理；实时采样、聚合与查询逻辑位于 `traffic::service` 与 `database::traffic`。
//! 命令只读，不修改配置、不启停核心、不写文件。

use tauri::State;

use crate::core::error::AppResult;
use crate::core::time::now_ms;
use crate::database::Database;
use crate::models::traffic::TrafficState;
use crate::traffic::service::{self, TrafficManager};

/// 读取流量统计状态：实时上行 / 下行速率与本次核心累计来自运行中核心 `/traffic`，
/// 今日累计与最近 30 分钟汇总来自本地 `traffic_stats`（核心未运行时仍返回今日与历史）。
#[tauri::command]
pub fn get_traffic_state(
    manager: State<'_, TrafficManager>,
    db: State<'_, Database>,
) -> AppResult<TrafficState> {
    service::get_state(&manager, &db, now_ms())
}
