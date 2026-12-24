//! TUN 模式命令（P3-004）。
//!
//! - `get_tun_state`：读取 TUN 配置意向、核心 / 提权状态、适配器与默认路由、Wintun 检查与恢复提示；
//! - `enable_tun`：请求管理员授权（UAC），以提权 helper 启动 TUN 核心并校验就绪；
//! - `disable_tun`：关闭 TUN 并恢复普通核心（回收管理员权限）。
//!
//! 命令层只做参数整理与数据目录解析；业务逻辑位于 `tun::service`。
//! 返回值不包含 Secret、配置原文或凭据。

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::tun::TunState;
use crate::profiles::ProfilePaths;
use crate::tun::service::{self, TunNoticeState};

fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))
}

/// 查询 TUN 模式状态（只读）。
#[tauri::command]
pub async fn get_tun_state(
    app: AppHandle,
    manager: State<'_, MihomoProcessManager>,
    notice: State<'_, TunNoticeState>,
) -> AppResult<TunState> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::get_tun_state(&paths, &manager, &notice)
}

/// 启用 TUN 模式（明确授权的最小权限提权启动；失败回滚并返回修复指引）。
#[tauri::command]
pub async fn enable_tun(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    notice: State<'_, TunNoticeState>,
) -> AppResult<TunState> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::enable_tun(&paths, &db, &manager, &notice)
}

/// 关闭 TUN 模式（移除配置、停止提权核心并恢复普通核心）。
#[tauri::command]
pub async fn disable_tun(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    notice: State<'_, TunNoticeState>,
) -> AppResult<TunState> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::disable_tun(&paths, &db, &manager, &notice)
}
