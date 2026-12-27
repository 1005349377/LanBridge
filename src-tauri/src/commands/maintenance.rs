//! 数据与维护命令（P3-007-A / P3-007-B）。
//!
//! - `get_maintenance_state`：数据目录、配置版本列表与当前配置摘要（只读）；
//! - `create_config_backup`：创建一份本地配置备份版本（手动创建，保留最近 10 份）；
//! - `export_config_backup`：导出指定本地版本内容与下载名（只读，不修改磁盘）；
//! - `delete_config_backup`：删除指定本地版本（包与元数据，返回最新状态）；
//! - `export_diagnostics`：只读收集状态并生成脱敏诊断文本（不落盘）；
//! - `restore_config_from_backup`：从本地版本或备份文件恢复逻辑配置（整体替换 / 合并）；
//! - `reset_app_data`：分级清空配置数据或全部应用数据（先停止核心并恢复系统代理）。
//!
//! 命令层只做参数整理与数据目录解析；备份 / 版本 / 诊断 / 恢复 / 重置逻辑分别位于
//! `maintenance` 各子模块。返回值不包含凭据、Secret、配置 / 规则原文或注册表原始代理地址。

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::basic::service::{self as basic_service, BasicSettingsManager};
use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::maintenance::diagnostics;
use crate::maintenance::reset::{self, ResetScope};
use crate::maintenance::restore;
use crate::maintenance::service;
use crate::maintenance::MaintenancePaths;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::maintenance::{
    AppResetResult, ConfigBackupCreateResult, ConfigBackupExport, ConfigRestoreOutcome,
    ConfigVersionEntry, DiagnosticsExport, MaintenanceState, RestoreConfigRequest,
};
use crate::system::proxy::SystemProxyManager;
use crate::traffic::service as traffic_service;
use crate::traffic::service::TrafficManager;
use crate::tun::service::TunNoticeState;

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

/// 从本地版本或备份文件恢复配置（整体替换 / 合并）；成功后同步内存中的关闭行为。
#[tauri::command]
pub fn restore_config_from_backup(
    app: AppHandle,
    db: State<'_, Database>,
    basic: State<'_, BasicSettingsManager>,
    request: RestoreConfigRequest,
) -> AppResult<ConfigRestoreOutcome> {
    let paths = maintenance_paths(&app)?;
    let manager = app.state::<MihomoProcessManager>();
    let outcome = restore::restore_config(&paths, &db, &manager, &request)?;
    basic.set_close_behavior(basic_service::load_settings(&db).close_behavior);
    Ok(outcome)
}

/// 分级重置应用数据（`config` 清空配置数据并保留流量统计 / `all` 清空全部应用数据含流量统计）；
/// 先停止核心并恢复系统代理，成功后同步内存中的关闭行为与（`all`）流量采样内存态。
#[tauri::command]
pub fn reset_app_data(
    app: AppHandle,
    db: State<'_, Database>,
    basic: State<'_, BasicSettingsManager>,
    scope: String,
) -> AppResult<AppResetResult> {
    let paths = maintenance_paths(&app)?;
    let parsed = ResetScope::parse(&scope)
        .ok_or_else(|| AppError::Maintenance("重置范围无效（仅支持 config / all）".to_string()))?;
    let manager = app.state::<MihomoProcessManager>();
    let proxy = app.state::<SystemProxyManager>();
    let notice = app.state::<TunNoticeState>();
    let result = reset::reset_app_data(&paths, &db, &manager, &proxy, &notice, parsed)?;
    if parsed == ResetScope::All {
        // 全部数据重置：清空流量统计内存采样态（数据库 traffic_stats 已在 reset 内清空）
        let traffic = app.state::<TrafficManager>();
        traffic_service::reset_runtime(&traffic);
    }
    basic.set_close_behavior(basic_service::load_settings(&db).close_behavior);
    Ok(result)
}
