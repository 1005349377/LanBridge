//! 崩溃与稳定性记录模型（P5-004）。
//!
//! - [`CrashRecord`]：写入 `logs/crash.log` 的单条记录（JSON Lines，一行一条）；
//! - [`CrashLogReport`]：供日志页 / 设置页与诊断导出展示的只读报告（按时间倒序）；
//! - [`FrontendCrashReport`] / [`FrontendCrashAck`]：WebView 前端未捕获错误上报协议。
//!
//! 所有文本字段在写入前与读取后都会再次脱敏与截断；不包含凭据、Secret 或完整堆栈转储。

use serde::{Deserialize, Serialize};

/// 前端上报的错误类型（`FrontendCrashReport.kind`）
pub const FRONTEND_API_KIND_ERROR: &str = "error";
/// 未处理的 Promise 拒绝
pub const FRONTEND_API_KIND_REJECTION: &str = "unhandled_rejection";
/// React 渲染错误（ErrorBoundary）
pub const FRONTEND_API_KIND_RENDER_ERROR: &str = "render_error";
/// 前端启动失败（挂载节点缺失 / 初始渲染抛错）
pub const FRONTEND_API_KIND_BOOTSTRAP_ERROR: &str = "bootstrap_error";

/// 单条崩溃 / 稳定性记录（`logs/crash.log` 的一行）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashRecord {
    /// 记录时间（Unix 毫秒）
    pub timestamp_ms: u64,
    /// 应用版本（`CARGO_PKG_VERSION`）
    pub app_version: String,
    /// 类型：`rust_panic` / `startup_failure` / `core_unexpected_exit` / `frontend_error` /
    /// `frontend_rejection` / `frontend_render_error` / `frontend_bootstrap_error`
    pub kind: String,
    /// 来源：`rust` / `core` / `webview`
    pub source: String,
    /// 单行脱敏摘要
    pub summary: String,
    /// 可选位置（源码位置或 WebView 脚本来源:行:列）
    #[serde(default)]
    pub location: Option<String>,
    /// 可选脱敏详情（异常栈 / 退出前日志片段，多行）
    #[serde(default)]
    pub detail: Option<String>,
}

/// 崩溃日志只读报告（`get_crash_log_report` / `clear_crash_log` 返回值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashLogReport {
    /// 崩溃日志文件路径（`<app_data>/logs/crash.log`）
    pub file_path: String,
    /// 当前日志文件字节数
    pub file_size_bytes: u64,
    /// 轮转备份（`crash.log.1`）字节数
    pub backup_size_bytes: u64,
    /// 单文件大小上限（字节）
    pub max_file_bytes: u64,
    /// 保留的轮转备份份数（当前为 1）
    pub max_backups: u32,
    /// 两个文件中解析出的记录总数
    pub total_entries: usize,
    /// 最近记录（按时间倒序，最多 `limit` 条）
    pub entries: Vec<CrashRecord>,
    /// 是否还有更早记录未包含在 `entries` 中
    pub truncated: bool,
    /// 无法解析的损坏行数
    pub invalid_lines: usize,
    /// 读取错误（无错误时为 None）
    pub read_error: Option<String>,
    /// 本次读取时间（Unix 毫秒）
    pub updated_at_ms: u64,
}

/// WebView 前端上报的未捕获错误（`report_frontend_crash` 入参）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FrontendCrashReport {
    /// `error` / `unhandled_rejection` / `render_error` / `bootstrap_error`
    pub kind: String,
    /// 错误消息（必填，非空白）
    pub message: String,
    /// 异常栈（可选，脱敏截断）
    #[serde(default)]
    pub stack: Option<String>,
    /// 脚本来源（可选）
    #[serde(default)]
    pub source: Option<String>,
    /// 行号（可选）
    #[serde(default)]
    pub line: Option<u32>,
    /// 列号（可选）
    #[serde(default)]
    pub column: Option<u32>,
}

/// 前端错误上报回执（`report_frontend_crash` 返回值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendCrashAck {
    /// 是否已写入崩溃日志（重复 / 超限 / 空消息时为 false）
    pub recorded: bool,
    /// 未写入时的原因（已写入时为 None）
    pub reason: Option<String>,
}
