//! 应用级命令：应用信息、后端健康检查。

use crate::core::error::AppResult;
use crate::models::app_info::{AppInfo, BackendHealth};

/// 返回编译期注入的应用元数据，用于前端展示后端连接是否真实可用。
#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo::current()
}

/// 返回后端进程的运行时长等健康信息。
#[tauri::command]
pub fn get_backend_health() -> AppResult<BackendHealth> {
    Ok(BackendHealth::current())
}
