//! 配置（profile）管理与导入、更新、启用、备份恢复命令（P2-001 + P2-002）。
//!
//! - 元数据：列表、重命名、删除（删除会清理源文件、DPAPI 密文，并在删除启用配置时回退运行配置）；
//! - 导入：本地 YAML 文本（前端文件选择读取）、远程订阅 URL（完整 URL 经 DPAPI 保存，`source_url` 仅存脱敏值）；
//! - 运行：启用 / 停用（三层合并 + 真实 `mihomo -t` 校验 + 备份替换）、立即更新（远程订阅）；
//! - 备份：列出与恢复运行配置备份。
//!
//! 所有返回值均为 `ProfileSummary` / 结果结构，不含 `credential_ref`、完整订阅 URL 或凭据。

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::profile::{
    ConfigBackupEntry, ConfigRestoreResult, DeletedProfile, ProfileMutationResult, ProfileSummary,
};
use crate::profiles::service;
use crate::profiles::ProfilePaths;

fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))
}

fn core_running(manager: &MihomoProcessManager) -> bool {
    manager.status().running
}

/// 列出全部配置（按创建时间升序）。
#[tauri::command]
pub fn list_profiles(db: State<'_, Database>) -> AppResult<Vec<ProfileSummary>> {
    let records = db.list_profiles()?;
    Ok(records.iter().map(ProfileSummary::from).collect())
}

/// 重命名配置（名称去首尾空白后非空且不超过 120 个字符）。
#[tauri::command]
pub fn rename_profile(
    db: State<'_, Database>,
    id: String,
    name: String,
) -> AppResult<ProfileSummary> {
    let record = db.rename_profile(&id, &name)?;
    Ok(ProfileSummary::from(&record))
}

/// 删除配置：启用中的配置先回退运行配置，再清理数据库记录、`profiles/<id>/` 与 DPAPI 密文。
#[tauri::command]
pub fn delete_profile(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
) -> AppResult<DeletedProfile> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::delete_profile_with_files(&paths, &db, &id, core_running(&manager))
}

/// 导入本地 YAML 配置（内容为前端读取的文件文本；大小与格式在 Rust 侧校验）。
#[tauri::command]
pub fn import_local_profile(
    app: AppHandle,
    db: State<'_, Database>,
    name: String,
    content: String,
) -> AppResult<ProfileSummary> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::import_local_profile(&paths, &db, &name, &content)
}

/// 导入远程订阅：下载并校验后保存原文、脱敏 URL 与 DPAPI 密文凭据。
#[tauri::command]
pub async fn import_remote_profile(
    app: AppHandle,
    name: String,
    url: String,
    auto_update_interval: Option<u64>,
) -> AppResult<ProfileSummary> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    let db = app.state::<Database>();
    service::import_remote_profile(
        &paths,
        &db,
        &name,
        &url,
        auto_update_interval.unwrap_or(0),
    )
    .await
}

/// 启用配置：合并（订阅 + 用户覆写 + 托管参数）→ `mihomo -t` 校验 → 备份替换运行配置 → 更新启用状态。
#[tauri::command]
pub fn enable_profile(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
) -> AppResult<ProfileMutationResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::enable_profile(&paths, &db, &id, core_running(&manager))
}

/// 停用配置：若为当前启用配置，则把运行配置回退为无启用配置时的最小托管配置。
#[tauri::command]
pub fn disable_profile(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
) -> AppResult<ProfileMutationResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::disable_profile(&paths, &db, &id, core_running(&manager))
}

/// 立即更新远程订阅（与后台自动更新共用逻辑，同一配置单飞）。
#[tauri::command]
pub async fn refresh_profile(app: AppHandle, id: String) -> AppResult<ProfileMutationResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    let running = core_running(&app.state::<MihomoProcessManager>());
    let db = app.state::<Database>();
    service::refresh_profile(&paths, &db, &id, running).await
}

/// 列出运行配置备份（最新在前，最多 5 份）。
#[tauri::command]
pub fn list_config_backups(app: AppHandle) -> AppResult<Vec<ConfigBackupEntry>> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    Ok(service::list_config_backups(&paths))
}

/// 恢复指定运行配置备份：先用 `mihomo -t` 校验备份文件，再备份当前配置并替换。
#[tauri::command]
pub fn restore_config_backup(
    app: AppHandle,
    manager: State<'_, MihomoProcessManager>,
    file_name: String,
) -> AppResult<ConfigRestoreResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::restore_config_backup(&paths, &file_name, core_running(&manager))
}
