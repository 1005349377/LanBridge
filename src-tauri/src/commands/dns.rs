//! DNS 与 Fake-IP 设置命令（P3-002）与 DNS 诊断命令（P4-003）。
//!
//! 所有命令只做参数整理与应用数据目录解析，校验、物化、真实 `mihomo -t` 与文件提交
//! 位于 `dns::service`，DNS 诊断编排位于 `dns::diagnose`。返回值不包含 Secret、配置原文或凭据。

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::dns::diagnose::{self, DnsDiagnosisStore};
use crate::dns::service;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::dns::{DnsDiagnosisReport, DnsSaveResult, DnsSettings, DnsState};
use crate::profiles::ProfilePaths;

fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))
}

/// 读取 DNS 设置状态（覆写来源、表单值、核心运行 / 是否需要重启）。
#[tauri::command]
pub fn get_dns_state(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
) -> AppResult<DnsState> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::get_dns_state(&paths, &db, &manager)
}

/// 保存 DNS 覆写设置（先经真实 `mihomo -t` 校验，再写入覆写层与运行配置）。
#[tauri::command]
pub fn save_dns_settings(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    settings: DnsSettings,
) -> AppResult<DnsSaveResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::save_dns_settings(&paths, &db, &manager, &settings)
}

/// 关闭 DNS 覆写（移除 `dns` 段，恢复订阅 / 内核默认 DNS）。
#[tauri::command]
pub fn clear_dns_override(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
) -> AppResult<DnsSaveResult> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    service::clear_dns_override(&paths, &db, &manager)
}

/// 执行 DNS 诊断（经核心 DNS 解析域名；主核心未运行时使用独立临时诊断核心）。
///
/// 最近一次结果保存在会话内 `DnsDiagnosisStore`，供诊断导出读取。
#[tauri::command]
pub async fn diagnose_dns(
    app: AppHandle,
    db: State<'_, Database>,
    manager: State<'_, MihomoProcessManager>,
    store: State<'_, DnsDiagnosisStore>,
    domain: String,
    record_type: Option<String>,
) -> AppResult<DnsDiagnosisReport> {
    let paths = ProfilePaths::new(app_data_dir(&app)?);
    let report =
        diagnose::diagnose_dns(&paths, &db, &manager, &domain, record_type.as_deref()).await?;
    store.set(report.clone());
    Ok(report)
}
