//! 基础设置命令（P3-005 / P3-006）。
//!
//! - `get_basic_settings_state`：关闭行为、当前用户 Run 开机启动真实状态、本次启动信息、支持的启动参数与真实托盘可用性；
//! - `save_basic_settings`：保存关闭行为（SQLite `app_settings` 持久化并即时生效）；
//! - `set_autostart_enabled`：启用 / 修复 / 关闭当前用户开机启动（写入或删除 Run 注册表值并回读校验）。
//!
//! 命令层只做参数整理与当前程序路径解析；业务逻辑位于 `basic::service` 与 `system::autostart`。
//! 返回值不包含凭据或敏感信息。

use std::path::PathBuf;

use tauri::State;

use crate::basic::service::{self, BasicSettingsManager};
use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::models::basic::{BasicSettings, BasicSettingsState};
use crate::system::autostart;
use crate::system::tray::TrayState;

fn current_exe() -> AppResult<PathBuf> {
    std::env::current_exe()
        .map_err(|err| AppError::Basic(format!("无法解析当前程序路径：{err}")))
}

/// 查询基础设置状态（只读）。
#[tauri::command]
pub fn get_basic_settings_state(
    manager: State<'_, BasicSettingsManager>,
    tray: State<'_, TrayState>,
) -> AppResult<BasicSettingsState> {
    let exe = current_exe()?;
    let backend = autostart::system_backend();
    Ok(service::get_state(
        &manager,
        backend.as_ref(),
        &exe,
        tray.is_available(),
    ))
}

/// 保存基础设置（关闭行为）；写入数据库成功后即时更新窗口关闭行为。
#[tauri::command]
pub fn save_basic_settings(
    db: State<'_, Database>,
    manager: State<'_, BasicSettingsManager>,
    tray: State<'_, TrayState>,
    settings: BasicSettings,
) -> AppResult<BasicSettingsState> {
    service::save_settings(&db, &manager, &settings)?;
    let exe = current_exe()?;
    let backend = autostart::system_backend();
    Ok(service::get_state(
        &manager,
        backend.as_ref(),
        &exe,
        tray.is_available(),
    ))
}

/// 启用 / 修复 / 关闭当前用户开机启动。
#[tauri::command]
pub fn set_autostart_enabled(
    manager: State<'_, BasicSettingsManager>,
    tray: State<'_, TrayState>,
    enabled: bool,
) -> AppResult<BasicSettingsState> {
    let exe = current_exe()?;
    let backend = autostart::system_backend();
    service::set_autostart(backend.as_ref(), &exe, enabled)?;
    Ok(service::get_state(
        &manager,
        backend.as_ref(),
        &exe,
        tray.is_available(),
    ))
}
