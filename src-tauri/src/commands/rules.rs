//! 分流规则（Rules）命令（P3-001）。
//!
//! 所有命令只做参数整理与应用数据目录解析，校验、合并、真实 `mihomo -t`、数据库与文件
//! 提交均位于 `rules::service`。返回值不包含 Secret、配置原文或凭据。

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::rule::{
    RuleChangeResult, RuleExportResult, RuleImportResult, RuleValidationResult, RulesState,
};
use crate::profiles::ProfilePaths;
use crate::rules::service;

fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))
}

/// 读取规则页完整状态（用户规则、订阅规则、策略建议、核心是否需重启）。
#[tauri::command]
pub fn get_rules_state(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
) -> AppResult<RulesState> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::get_rules_state(&paths, &db, &manager)
}

/// 新增规则（先经真实 `mihomo -t` 校验后写入数据库、`custom/override.yaml` 与运行配置）。
#[tauri::command]
pub fn create_routing_rule(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    rule_type: String,
    payload: String,
    policy: String,
    enabled: Option<bool>,
    no_resolve: Option<bool>,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::create_routing_rule(
        &paths,
        &db,
        &manager,
        &rule_type,
        &payload,
        &policy,
        enabled.unwrap_or(true),
        no_resolve.unwrap_or(false),
    )
}

/// 编辑规则（字段同新增；校验通过后才提交）。
#[tauri::command]
pub fn update_routing_rule(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
    rule_type: String,
    payload: String,
    policy: String,
    enabled: Option<bool>,
    no_resolve: Option<bool>,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::update_routing_rule(
        &paths,
        &db,
        &manager,
        &id,
        &rule_type,
        &payload,
        &policy,
        enabled.unwrap_or(true),
        no_resolve.unwrap_or(false),
    )
}

/// 删除规则。
#[tauri::command]
pub fn delete_routing_rule(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::delete_routing_rule(&paths, &db, &manager, &id)
}

/// 启用 / 停用规则。
#[tauri::command]
pub fn set_routing_rule_enabled(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
    enabled: bool,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::set_routing_rule_enabled(&paths, &db, &manager, &id, enabled)
}

/// 调整规则顺序（需传入全部规则 id；MATCH 仍固定末尾）。
#[tauri::command]
pub fn reorder_routing_rules(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    ids: Vec<String>,
) -> AppResult<RuleChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::reorder_routing_rules(&paths, &db, &manager, &ids)
}

/// 批量导入规则（YAML 列表或 Clash 规则行文本；逐行校验，整批校验通过后提交）。
#[tauri::command]
pub fn import_routing_rules(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    content: String,
) -> AppResult<RuleImportResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::import_routing_rules(&paths, &db, &manager, &content)
}

/// 导出已启用规则（按生效顺序生成可重新导入的文本）。
#[tauri::command]
pub fn export_routing_rules(db: State<'_, Database>) -> AppResult<RuleExportResult> {
    service::export_routing_rules(&db)
}

/// 使用真实 `mihomo -t` 校验按当前规则合成的运行配置（不修改任何文件）。
#[tauri::command]
pub fn validate_rules_config(
    app: AppHandle,
    db: State<'_, Database>,
) -> AppResult<RuleValidationResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::validate_rules_config(&paths, &db)
}
