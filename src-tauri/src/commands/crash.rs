//! 崩溃与稳定性命令（P5-004）。
//!
//! - `get_crash_log_report`：只读解析 `logs/crash.log` 与轮转备份，返回最近记录；
//! - `report_frontend_crash`：WebView 前端未捕获错误上报（脱敏 + 去重 + 会话上限后写入）；
//! - `clear_crash_log`：清空当前日志与轮转备份并返回最新报告。

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::crash;
use crate::models::crash::{CrashLogReport, FrontendCrashAck, FrontendCrashReport};

fn crash_base_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))
}

/// 读取崩溃日志报告（只读；`limit` 默认 50，上限 200）。
#[tauri::command]
pub fn get_crash_log_report(app: AppHandle, limit: Option<u32>) -> AppResult<CrashLogReport> {
    let base = crash_base_dir(&app)?;
    Ok(crash::read_report(
        &base,
        limit.unwrap_or(crash::DEFAULT_REPORT_LIMIT),
    ))
}

/// 上报 WebView 前端未捕获错误 / 未处理 Promise 拒绝 / 渲染错误 / 启动失败。
#[tauri::command]
pub fn report_frontend_crash(
    app: AppHandle,
    report: FrontendCrashReport,
) -> AppResult<FrontendCrashAck> {
    let base = crash_base_dir(&app)?;
    crash::record_frontend_error(&base, &report, now_ms()).map_err(AppError::Internal)
}

/// 清空崩溃日志（当前文件与轮转备份），返回清空后的报告。
#[tauri::command]
pub fn clear_crash_log(app: AppHandle) -> AppResult<CrashLogReport> {
    let base = crash_base_dir(&app)?;
    crash::clear_logs(&base)
        .map_err(|err| AppError::Internal(format!("清空崩溃日志失败：{err}")))?;
    Ok(crash::read_report(&base, crash::DEFAULT_REPORT_LIMIT))
}
