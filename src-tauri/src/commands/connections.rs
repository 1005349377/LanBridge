//! 实时连接监控命令（P4-004）。
//!
//! 只做参数整理；查询与关闭逻辑、白名单投影、输入校验均位于 `connections::service`。
//! 命令不访问数据库、不写文件；返回的实时连接仅存在于查询响应与内存中。

use tauri::State;

use crate::connections::service;
use crate::core::error::AppResult;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::connections::ConnectionsState;

/// 读取运行中核心的活跃连接列表与累计流量（只读；核心未运行 / 未就绪时返回可读状态）。
#[tauri::command]
pub async fn get_connections_state(
    manager: State<'_, MihomoProcessManager>,
) -> AppResult<ConnectionsState> {
    Ok(service::get_connections_state(&manager).await)
}

/// 关闭指定活跃连接（经核心 `DELETE /connections/{id}`，仅关闭该连接，不影响核心与其他连接）。
#[tauri::command]
pub async fn close_connection(
    manager: State<'_, MihomoProcessManager>,
    id: String,
) -> AppResult<()> {
    service::close_connection(&manager, &id).await
}
