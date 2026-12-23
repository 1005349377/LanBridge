//! 配置（profile）元数据命令（P2-001）。
//!
//! 当前仅提供元数据管理：列表、重命名、启用 / 停用、删除。
//! 订阅导入、配置合并、自动更新与配置页在 P2-002 接入。
//! 所有返回值均为 `ProfileSummary`（不含凭据引用实体值）。

use tauri::State;

use crate::core::error::AppResult;
use crate::database::Database;
use crate::models::profile::{DeletedProfile, ProfileSummary};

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

/// 启用 / 停用配置；启用时事务内自动停用其余配置，保证全表最多 1 个启用。
#[tauri::command]
pub fn set_enabled_profile(
    db: State<'_, Database>,
    id: String,
    enabled: bool,
) -> AppResult<ProfileSummary> {
    let record = db.set_profile_enabled(&id, enabled)?;
    Ok(ProfileSummary::from(&record))
}

/// 删除配置元数据并返回其源文件路径（供后续清理磁盘文件；本任务不删除文件）。
#[tauri::command]
pub fn delete_profile(db: State<'_, Database>, id: String) -> AppResult<DeletedProfile> {
    let file_path = db.delete_profile(&id)?;
    Ok(DeletedProfile { id, file_path })
}
