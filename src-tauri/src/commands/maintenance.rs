//! 数据与维护命令（P3-007-A）。
//!
//! - `get_maintenance_state`：数据目录、配置版本列表与当前配置摘要（只读）；
//! - `create_config_backup`：创建一份本地配置备份版本（手动创建，保留最近 10 份）；
//! - `export_config_backup`：导出指定本地版本内容与下载名（只读，不修改磁盘）；
//! - `delete_config_backup`：删除指定本地版本（包与元数据，返回最新状态）；
//! - `export_diagnostics`：只读收集状态并生成脱敏诊断文本（不落盘）。
//!
//! 命令层只做参数整理与数据目录解析；备份 / 版本 / 诊断逻辑分别位于 `maintenance` 各子模块。
//! 返回值不包含凭据、Secret、配置 / 规则原文或注册表原始代理地址。

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::maintenance::diagnostics;
use crate::maintenance::service;
use crate::maintenance::MaintenancePaths;
use crate::models::maintenance::{
    ConfigBackupCreateResult, ConfigBackupExport, DiagnosticsExport, ConfigVersionEntry,
    MaintenanceState,
};

fn maintenance_paths(app: &AppHandle) -> AppResult<MaintenancePaths> {
    let data_dir: PathBuf = app
        .path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))?;
    Ok(MaintenancePaths::new(data_dir))
}

/// 查询数据与维护状态（只读）。
#[tauri::command]
pub fn get_maintenance_state(
    app: AppHandle,
    db: State<'_, Database>,
) -> AppResult<MaintenanceState> {
    let paths = maintenance_paths(&app)?;
    service::get_state(&paths, &db)
}

/// 创建一份本地配置备份版本，并返回新版本与最新状态。
#[tauri::command]
pub fn create_config_backup(
    app: AppHandle,
    db: State<'_, Database>,
) -> AppResult<ConfigBackupCreateResult> {
    let paths = maintenance_paths(&app)?;
    let version: ConfigVersionEntry = service::create_backup(&paths, &db)?;
    let state = service::get_state(&paths, &db)?;
    Ok(ConfigBackupCreateResult { version, state })
}

/// 导出指定本地版本（只读，不修改版本文件、不新增版本）。
#[tauri::command]
pub fn export_config_backup(
    app: AppHandle,
    file_name: String,
) -> AppResult<ConfigBackupExport> {
    let paths = maintenance_paths(&app)?;
    service::export_version(&paths, &file_name)
}

/// 删除指定本地版本（备份包与元数据），返回最新状态。
#[tauri::command]
pub fn delete_config_backup(
    app: AppHandle,
    db: State<'_, Database>,
    file_name: String,
) -> AppResult<MaintenanceState> {
    let paths = maintenance_paths(&app)?;
    service::delete_version(&paths, &file_name)?;
    service::get_state(&paths, &db)
}

/// 生成脱敏诊断信息文本（只读、不落盘）。
#[tauri::command]
pub async fn export_diagnostics(app: AppHandle) -> AppResult<DiagnosticsExport> {
    diagnostics::export_diagnostics(&app).await
}
