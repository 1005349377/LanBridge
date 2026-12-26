//! 链式代理（Chains）命令（P4-001 / P4-002）。
//!
//! 所有命令只做参数整理与应用数据目录解析；校验、物化、真实 `mihomo -t`、数据库与文件提交
//! 均位于 `chain::service`。返回值不包含 Secret、节点凭据或节点原始定义。

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::chain::{diagnose, service};
use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::chain::{ChainChangeResult, ChainDiagnosis, ChainState, ExitIpReport};
use crate::profiles::ProfilePaths;

fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))
}

/// 读取链式代理页完整状态（链路列表、可选节点、核心 / 重启提示）。
#[tauri::command]
pub fn get_chains_state(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
) -> AppResult<ChainState> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::get_chains_state(&paths, &db, &manager)
}

/// 新增链路（先经真实 `mihomo -t` 校验后写入数据库、替换运行配置）。
#[tauri::command]
pub fn create_chain(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    name: String,
    hops: Vec<String>,
    exit_node: String,
    enabled: Option<bool>,
) -> AppResult<ChainChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::create_chain(
        &paths,
        &db,
        &manager,
        &name,
        &hops,
        &exit_node,
        enabled.unwrap_or(true),
    )
}

/// 编辑链路（名称、上游顺序、出口节点、启用状态；校验通过后才提交）。
#[tauri::command]
pub fn update_chain(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
    name: String,
    hops: Vec<String>,
    exit_node: String,
    enabled: Option<bool>,
) -> AppResult<ChainChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::update_chain(
        &paths,
        &db,
        &manager,
        &id,
        &name,
        &hops,
        &exit_node,
        enabled.unwrap_or(true),
    )
}

/// 删除链路。
#[tauri::command]
pub fn delete_chain(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
) -> AppResult<ChainChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::delete_chain(&paths, &db, &manager, &id)
}

/// 启用 / 停用链路（启用时校验引用节点；停用不因引用失效而阻止）。
#[tauri::command]
pub fn set_chain_enabled(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    id: String,
    enabled: bool,
) -> AppResult<ChainChangeResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::set_chain_enabled(&paths, &db, &manager, &id, enabled)
}

/// 对指定链路执行真实诊断：逐跳 TCP、前缀 HTTP、DNS、TLS 与出口 IP（经链 vs 直连）。
#[tauri::command]
pub async fn diagnose_chain(
    app: AppHandle,
    db: State<'_, Database>,
    chain_id: String,
) -> AppResult<ChainDiagnosis> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    diagnose::diagnose_chain(&paths, &db, &chain_id).await
}

/// 检测仪表盘「当前出口 IP」：核心就绪时经核心混合端口，否则直连并标注。
#[tauri::command]
pub async fn detect_exit_ip(app: AppHandle) -> ExitIpReport {
    let manager = app.state::<MihomoProcessManager>();
    diagnose::detect_exit_ip_with_manager(&manager).await
}
