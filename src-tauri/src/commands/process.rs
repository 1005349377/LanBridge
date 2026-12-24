//! 进程分流命令（P3-003）。
//!
//! 所有命令只做参数整理与应用数据目录解析；本机进程枚举、校验、物化、真实 `mihomo -t`
//! 与数据库 / 文件提交位于 `process::service` / `process::enumerate`。返回值不包含 Secret、
//! 配置原文或凭据。

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::process::LocalProcessList;
use crate::models::rule::RuleChangeResult;
use crate::process::service;
use crate::profiles::ProfilePaths;

fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))
}

/// 枚举本机当前运行进程（去重排序；受保护进程无法读取完整路径时 path 为 null）。
#[tauri::command]
pub fn list_local_processes() -> AppResult<LocalProcessList> {
    service::list_local_processes()
}

/// 新增进程规则（先经真实 `mihomo -t` 校验，成功后写入数据库、override.yaml 与运行配置）。
#[tauri::command]
pub fn create_process_rule(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    rule_type: String,
    process_name: String,
    process_path: String,
    policy: String,
    enabled: Option<bool>,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::create_process_rule(
        &paths,
        &db,
        &manager,
        &rule_type,
        &process_name,
        &process_path,
        &policy,
        enabled.unwrap_or(true),
    )
}

/// 编辑进程规则（可修改匹配方式、进程信息、策略与启用状态）。
#[tauri::command]
pub fn update_process_rule(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
    rule_type: String,
    process_name: String,
    process_path: String,
    policy: String,
    enabled: Option<bool>,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::update_process_rule(
        &paths,
        &db,
        &manager,
        &id,
        &rule_type,
        &process_name,
        &process_path,
        &policy,
        enabled.unwrap_or(true),
    )
}

/// 删除进程规则。
#[tauri::command]
pub fn delete_process_rule(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::delete_process_rule(&paths, &db, &manager, &id)
}

/// 启用 / 停用进程规则。
#[tauri::command]
pub fn set_process_rule_enabled(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
    enabled: bool,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::set_process_rule_enabled(&paths, &db, &manager, &id, enabled)
}

/// 调整进程规则顺序（需传入当前全部进程规则 id）。
#[tauri::command]
pub fn reorder_process_rules(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    ids: Vec<String>,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::reorder_process_rules(&paths, &db, &manager, &ids)
}
