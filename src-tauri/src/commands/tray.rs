//! 系统托盘命令（P3-006）。
//!
//! - `get_tray_state`：实时计算托盘状态快照（托盘可用性、tooltip、菜单项文案 / 可用性、
//!   最近一次托盘操作错误），只读、不修改托盘、不包含凭据或敏感信息；用于诊断与端到端验证。

use tauri::AppHandle;

use crate::models::tray::TraySnapshot;
use crate::system::tray;

/// 查询托盘当前状态快照（只读）。
#[tauri::command]
pub async fn get_tray_state(app: AppHandle) -> TraySnapshot {
    tray::read_snapshot(&app).await
}
