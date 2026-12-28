//! 崩溃与稳定性记录（P5-004）。
//!
//! 设计要点：
//! - 存储：`<app_data>/logs/crash.log`，JSON Lines（一行一条 [`CrashRecord`]）；超过
//!   [`MAX_CRASH_LOG_BYTES`]（512 KiB）时轮转为 `crash.log.1`，只保留 [`MAX_CRASH_BACKUPS`]（1）份备份；
//! - 脱敏：所有文本在写入前经 `security::redact::sanitize_log_line`（ANSI / 凭据键值 / URL 凭据）
//!   并截断，读取后再次规范化（防御手工修改或旧文件）；单条记录序列化后不超过
//!   [`MAX_CRASH_RECORD_BYTES`]；
//! - 来源：Rust panic hook（`rust_panic`）、启动失败（`startup_failure`）、核心异常退出
//!   （`core_unexpected_exit`，在 `mihomo::process` 意外退出收尾时记录）、WebView 前端未捕获错误
//!   （`frontend_error` / `frontend_rejection` / `frontend_render_error` / `frontend_bootstrap_error`）；
//! - 前端上报限流：同一签名 [`FRONTEND_DUPLICATE_WINDOW_MS`]（10 秒）内只记一次，单次进程会话最多
//!   [`FRONTEND_MAX_RECORDS_PER_SESSION`]（20）条，避免错误循环刷满日志；
//! - 读取 / 清空只影响上述两个文件；诊断导出通过 [`read_report`] 获取摘要，不落盘。

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once, OnceLock, TryLockError};

use crate::core::paths::default_app_data_dir;
use crate::core::time::now_ms;
use crate::models::crash::{
    CrashLogReport, CrashRecord, FrontendCrashAck, FrontendCrashReport, FRONTEND_API_KIND_BOOTSTRAP_ERROR,
    FRONTEND_API_KIND_ERROR, FRONTEND_API_KIND_REJECTION, FRONTEND_API_KIND_RENDER_ERROR,
};
use crate::models::mihomo::MihomoExitInfo;
use crate::security::redact;

/// 崩溃日志目录名（位于应用数据目录下）
pub const CRASH_DIR_NAME: &str = "logs";
/// 崩溃日志文件名
pub const CRASH_FILE_NAME: &str = "crash.log";
/// 轮转备份文件名（仅保留 1 份）
pub const CRASH_BACKUP_FILE_NAME: &str = "crash.log.1";
/// 当前日志文件大小上限（字节）：超过后轮转
pub const MAX_CRASH_LOG_BYTES: u64 = 512 * 1024;
/// 保留的轮转备份份数
pub const MAX_CRASH_BACKUPS: u32 = 1;
/// 单条记录序列化后的字节上限
pub const MAX_CRASH_RECORD_BYTES: usize = 32 * 1024;
/// 摘要最大字符数
pub const MAX_SUMMARY_CHARS: usize = 400;
/// 位置最大字符数
pub const MAX_LOCATION_CHARS: usize = 240;
/// 详情最大字符数
pub const MAX_DETAIL_CHARS: usize = 3000;
/// 报告默认返回条数
pub const DEFAULT_REPORT_LIMIT: u32 = 50;
/// 报告最大返回条数
pub const MAX_REPORT_LIMIT: u32 = 200;
/// 读取时允许的最大文件字节数（防御异常大文件）
const MAX_READ_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// 前端错误单次会话最多记录条数
pub const FRONTEND_MAX_RECORDS_PER_SESSION: usize = 20;
/// 前端相同错误去重窗口（毫秒）
pub const FRONTEND_DUPLICATE_WINDOW_MS: u64 = 10_000;

/// 记录类型常量
pub const KIND_RUST_PANIC: &str = "rust_panic";
pub const KIND_STARTUP_FAILURE: &str = "startup_failure";
pub const KIND_CORE_UNEXPECTED_EXIT: &str = "core_unexpected_exit";
pub const KIND_FRONTEND_ERROR: &str = "frontend_error";
pub const KIND_FRONTEND_REJECTION: &str = "frontend_rejection";
pub const KIND_FRONTEND_RENDER_ERROR: &str = "frontend_render_error";
pub const KIND_FRONTEND_BOOTSTRAP_ERROR: &str = "frontend_bootstrap_error";

/// 运行期应用数据目录（`setup` 中登记；供 panic hook 与核心退出收尾定位崩溃日志）。
static RUNTIME_BASE: OnceLock<PathBuf> = OnceLock::new();
/// 串行化崩溃日志写入 / 轮转（panic hook 使用非阻塞获取，避免死锁）。
static WRITE_LOCK: Mutex<()> = Mutex::new(());
/// panic hook 重入保护（记录过程本身 panic 时不递归）。
static PANIC_RECORDING: AtomicBool = AtomicBool::new(false);
/// 生产 panic hook 只安装一次。
static PANIC_HOOK_INSTALLED: Once = Once::new();
/// 前端上报限流器（进程级）。
static FRONTEND_LIMITER: OnceLock<Mutex<FrontendRateLimiter>> = OnceLock::new();

/// 登记运行期应用数据目录（`lib.rs` setup 中调用）。
pub fn set_runtime_base_dir(path: PathBuf) {
    let _ = RUNTIME_BASE.set(path);
}

/// 运行期应用数据目录（未登记时为 None）。
pub fn runtime_base_dir() -> Option<PathBuf> {
    RUNTIME_BASE.get().cloned()
}

/// 崩溃日志当前文件路径：`<base>/logs/crash.log`。
pub fn crash_log_path(base: &Path) -> PathBuf {
    base.join(CRASH_DIR_NAME).join(CRASH_FILE_NAME)
}

/// 轮转备份路径：`<base>/logs/crash.log.1`。
pub fn crash_backup_path(base: &Path) -> PathBuf {
    base.join(CRASH_DIR_NAME).join(CRASH_BACKUP_FILE_NAME)
}

/// 将文本折叠为单行并脱敏、截断（折叠换行 / 回车 / 制表符为空格）。
fn clean_single_line(raw: &str, max_chars: usize) -> String {
    let flattened: String = raw
        .chars()
        .map(|ch| match ch {
            '\r' | '\n' | '\t' => ' ',
            _ => ch,
        })
        .collect();
    let sanitized = redact::sanitize_log_line(&flattened, &[]);
    redact::truncate_chars(sanitized.trim(), max_chars)
}

/// 将多行文本逐行脱敏后合并（用于异常栈 / 退出前日志），再按字符数截断。
fn clean_multiline(raw: &str, max_chars: usize) -> String {
    let lines: Vec<String> = raw
        .lines()
        .map(|line| clean_single_line(line, redact::MAX_LOG_LINE_CHARS))
        .filter(|line| !line.trim().is_empty())
        .collect();
    let joined = lines.join("\n");
    redact::truncate_chars(joined.trim(), max_chars)
}

/// 规范化标识类字段（仅保留 ASCII 字母数字、`_`、`-`）。
fn clean_token(raw: &str, fallback: &str, max_chars: usize) -> String {
    let filtered: String = raw
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
        .take(max_chars)
        .collect();
    if filtered.is_empty() {
        fallback.to_string()
    } else {
        filtered
    }
}

fn opt_clean_single(raw: Option<&str>, max_chars: usize) -> Option<String> {
    raw.map(|value| clean_single_line(value, max_chars))
        .filter(|value| !value.is_empty())
}

fn opt_clean_multi(raw: Option<&str>, max_chars: usize) -> Option<String> {
    raw.map(|value| clean_multiline(value, max_chars))
        .filter(|value| !value.is_empty())
}

/// 对一条记录执行完整的脱敏与截断（幂等）。
pub fn normalize_record(record: CrashRecord) -> CrashRecord {
    let mut normalized = CrashRecord {
        timestamp_ms: record.timestamp_ms,
        app_version: {
            let version = clean_single_line(&record.app_version, 40);
            if version.is_empty() {
                "unknown".to_string()
            } else {
                version
            }
        },
        kind: clean_token(&record.kind, "unknown", 48),
        source: clean_token(&record.source, "unknown", 32),
        summary: {
            let summary = clean_single_line(&record.summary, MAX_SUMMARY_CHARS);
            if summary.is_empty() {
                "（无摘要）".to_string()
            } else {
                summary
            }
        },
        location: opt_clean_single(record.location.as_deref(), MAX_LOCATION_CHARS),
        detail: opt_clean_multi(record.detail.as_deref(), MAX_DETAIL_CHARS),
    };

    // 保证单条序列化后不超过上限（极端多字节 / 转义字符场景）
    if serialized_len(&normalized) > MAX_CRASH_RECORD_BYTES {
        normalized.detail = normalized
            .detail
            .take()
            .map(|detail| redact::truncate_chars(&detail, 1200));
    }
    if serialized_len(&normalized) > MAX_CRASH_RECORD_BYTES {
        normalized.detail = None;
        normalized.summary = redact::truncate_chars(&normalized.summary, 200);
    }
    normalized
}

fn serialized_len(record: &CrashRecord) -> usize {
    serde_json::to_string(record)
        .map(|line| line.len())
        .unwrap_or(usize::MAX)
}

/// 生成 Rust panic 记录（时间由调用方 / 当前时间确定）。
pub fn panic_record(message: &str, location: Option<&str>, thread: Option<&str>) -> CrashRecord {
    let summary = if message.trim().is_empty() {
        "Rust panic（无消息）".to_string()
    } else {
        message.to_string()
    };
    normalize_record(CrashRecord {
        timestamp_ms: now_ms(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        kind: KIND_RUST_PANIC.to_string(),
        source: "rust".to_string(),
        summary,
        location: location.map(|value| value.to_string()),
        detail: thread
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(|value| format!("线程：{value}")),
    })
}

/// 生成启动失败记录（`stage` 为失败阶段标识，如 `open_database`）。
pub fn startup_failure_record(stage: &str, message: &str) -> CrashRecord {
    let summary = if message.trim().is_empty() {
        "应用启动失败".to_string()
    } else {
        message.to_string()
    };
    normalize_record(CrashRecord {
        timestamp_ms: now_ms(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        kind: KIND_STARTUP_FAILURE.to_string(),
        source: "rust".to_string(),
        summary,
        location: Some(format!("启动阶段：{stage}")),
        detail: None,
    })
}

/// 生成核心异常退出记录（使用核心退出信息中的时间、退出码与退出前日志片段）。
pub fn core_exit_record(info: &MihomoExitInfo) -> CrashRecord {
    let summary = if info.message.trim().is_empty() {
        "Mihomo 核心意外退出".to_string()
    } else {
        info.message.clone()
    };
    let mut detail = format!(
        "退出码：{}",
        info.exit_code
            .map(|code| code.to_string())
            .unwrap_or_else(|| "无（被强制终止）".to_string())
    );
    if !info.recent_logs.is_empty() {
        detail.push_str("\n退出前最近日志：");
        for line in &info.recent_logs {
            detail.push_str("\n- ");
            detail.push_str(line);
        }
    }
    normalize_record(CrashRecord {
        timestamp_ms: info.timestamp_ms,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        kind: KIND_CORE_UNEXPECTED_EXIT.to_string(),
        source: "core".to_string(),
        summary,
        location: None,
        detail: Some(detail),
    })
}

/// 前端上报类型 → 内部记录类型。
fn frontend_record_kind(api_kind: &str) -> Option<&'static str> {
    match api_kind {
        FRONTEND_API_KIND_ERROR => Some(KIND_FRONTEND_ERROR),
        FRONTEND_API_KIND_REJECTION => Some(KIND_FRONTEND_REJECTION),
        FRONTEND_API_KIND_RENDER_ERROR => Some(KIND_FRONTEND_RENDER_ERROR),
        FRONTEND_API_KIND_BOOTSTRAP_ERROR => Some(KIND_FRONTEND_BOOTSTRAP_ERROR),
        _ => None,
    }
}

/// 由前端上报构造记录；非法类型 / 空消息返回可读原因。
fn frontend_record(report: &FrontendCrashReport, timestamp_ms: u64) -> Result<CrashRecord, &'static str> {
    let kind = frontend_record_kind(report.kind.trim()).ok_or("不支持的前端错误类型")?;
    if report.message.trim().is_empty() {
        return Err("错误消息为空");
    }
    let location = report
        .source
        .as_deref()
        .map(str::trim)
        .filter(|source| !source.is_empty())
        .map(|source| match (report.line, report.column) {
            (Some(line), Some(column)) => format!("{source}:{line}:{column}"),
            (Some(line), None) => format!("{source}:{line}"),
            _ => source.to_string(),
        });
    Ok(normalize_record(CrashRecord {
        timestamp_ms,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        kind: kind.to_string(),
        source: "webview".to_string(),
        summary: report.message.clone(),
        location,
        detail: report.stack.clone(),
    }))
}

/// 前端错误上报限流器（纯逻辑，可单测）。
#[derive(Debug, Default)]
pub struct FrontendRateLimiter {
    recorded: usize,
    last_by_signature: HashMap<String, u64>,
}

impl FrontendRateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// 已放行的记录数（单测使用）。
    #[cfg(test)]
    pub fn recorded(&self) -> usize {
        self.recorded
    }

    /// 是否允许记录：同签名窗口内去重；会话总量超过上限拒绝。
    pub fn allow(&mut self, signature: &str, now_ms: u64) -> Result<(), &'static str> {
        if self.recorded >= FRONTEND_MAX_RECORDS_PER_SESSION {
            return Err("本次会话前端错误记录已达上限（20 条），已忽略后续上报");
        }
        if let Some(last) = self.last_by_signature.get(signature) {
            if now_ms.saturating_sub(*last) < FRONTEND_DUPLICATE_WINDOW_MS {
                return Err("相同错误在短时间内重复出现，已忽略");
            }
        }
        if self.last_by_signature.len() >= 128 {
            self.last_by_signature
                .retain(|_, timestamp| now_ms.saturating_sub(*timestamp) < FRONTEND_DUPLICATE_WINDOW_MS);
            if self.last_by_signature.len() >= 128 {
                self.last_by_signature.clear();
            }
        }
        self.last_by_signature.insert(signature.to_string(), now_ms);
        self.recorded += 1;
        Ok(())
    }
}

fn frontend_limiter() -> &'static Mutex<FrontendRateLimiter> {
    FRONTEND_LIMITER.get_or_init(|| Mutex::new(FrontendRateLimiter::new()))
}

fn reset_frontend_limiter() {
    let mut limiter = frontend_limiter()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *limiter = FrontendRateLimiter::new();
}

/// 使用指定限流器记录一条前端上报（便于单测隔离全局状态）。
fn record_frontend_error_with_limiter(
    base: &Path,
    report: &FrontendCrashReport,
    timestamp_ms: u64,
    limiter: &mut FrontendRateLimiter,
) -> Result<FrontendCrashAck, String> {
    let record = match frontend_record(report, timestamp_ms) {
        Ok(record) => record,
        Err(reason) => {
            return Ok(FrontendCrashAck {
                recorded: false,
                reason: Some(reason.to_string()),
            })
        }
    };
    let signature = format!("{}|{}", record.kind, record.summary);
    if let Err(reason) = limiter.allow(&signature, timestamp_ms) {
        return Ok(FrontendCrashAck {
            recorded: false,
            reason: Some(reason.to_string()),
        });
    }
    append_record(base, &record).map_err(|err| format!("写入崩溃日志失败：{err}"))?;
    Ok(FrontendCrashAck {
        recorded: true,
        reason: None,
    })
}

/// 记录一条前端上报（经进程级限流）。
pub fn record_frontend_error(
    base: &Path,
    report: &FrontendCrashReport,
    timestamp_ms: u64,
) -> Result<FrontendCrashAck, String> {
    let mut limiter = frontend_limiter()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    record_frontend_error_with_limiter(base, report, timestamp_ms, &mut limiter)
}

/// 追加一条记录（默认上限与备份数；阻塞获取写锁）。
pub fn append_record(base: &Path, record: &CrashRecord) -> io::Result<()> {
    append_record_with(base, record, MAX_CRASH_LOG_BYTES, MAX_CRASH_BACKUPS, true)
}

fn append_record_with(
    base: &Path,
    record: &CrashRecord,
    max_bytes: u64,
    max_backups: u32,
    blocking: bool,
) -> io::Result<()> {
    // 先用非阻塞 try_lock 处理 panic hook，避免持锁期间 panic 再次进入导致死锁
    let _guard = if blocking {
        Some(
            WRITE_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    } else {
        match WRITE_LOCK.try_lock() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => return Ok(()),
        }
    };

    let normalized = normalize_record(record.clone());
    let line = serde_json::to_string(&normalized).map_err(io::Error::other)?;
    let log_path = crash_log_path(base);
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let current_len = fs::metadata(&log_path)
        .map(|meta| if meta.is_file() { meta.len() } else { 0 })
        .unwrap_or(0);
    let append_len = line.len() as u64 + 1;
    if max_bytes > 0 && current_len > 0 && current_len.saturating_add(append_len) > max_bytes {
        rotate_logs(&log_path, max_bytes, max_backups)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(&log_path)?;
    file.write_all(line.as_bytes())?;
    file.write_all(b"\n")?;
    file.flush()?;
    Ok(())
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// 将当前日志轮转为 `crash.log.1`（`max_backups = 0` 时直接删除当前日志）。
fn rotate_logs(log_path: &Path, max_bytes: u64, max_backups: u32) -> io::Result<()> {
    if max_bytes > 0 && !log_path.exists() {
        return Ok(());
    }
    if max_backups == 0 {
        return remove_if_exists(log_path);
    }
    let backup = log_path.with_file_name(CRASH_BACKUP_FILE_NAME);
    remove_if_exists(&backup)?;
    fs::rename(log_path, &backup)?;
    Ok(())
}

fn read_text_file(path: &Path) -> io::Result<Option<String>> {
    match fs::metadata(path) {
        Ok(meta) => {
            if !meta.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "路径不是普通文件",
                ));
            }
            if meta.len() > MAX_READ_FILE_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "崩溃日志文件异常过大，已跳过读取",
                ));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    }
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn parse_entries(text: &str, parsed: &mut Vec<CrashRecord>, invalid_lines: &mut usize) {
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<CrashRecord>(line) {
            Ok(record) => parsed.push(normalize_record(record)),
            Err(_) => *invalid_lines += 1,
        }
    }
}

/// 只读解析崩溃日志与轮转备份，返回最近 `limit` 条（按时间倒序，最多 [`MAX_REPORT_LIMIT`]）。
pub fn read_report(base: &Path, limit: u32) -> CrashLogReport {
    let limit = if limit == 0 {
        DEFAULT_REPORT_LIMIT
    } else {
        limit.min(MAX_REPORT_LIMIT)
    } as usize;
    let log_path = crash_log_path(base);
    let backup_path = crash_backup_path(base);
    let file_size = |path: &Path| -> u64 {
        fs::metadata(path)
            .map(|meta| if meta.is_file() { meta.len() } else { 0 })
            .unwrap_or(0)
    };
    let file_size_bytes = file_size(&log_path);
    let backup_size_bytes = file_size(&backup_path);

    let mut read_errors: Vec<String> = Vec::new();
    let mut parsed: Vec<CrashRecord> = Vec::new();
    let mut invalid_lines = 0usize;
    for (label, path) in [("轮转备份", &backup_path), ("当前日志", &log_path)] {
        match read_text_file(path) {
            Ok(Some(text)) => parse_entries(&text, &mut parsed, &mut invalid_lines),
            Ok(None) => {}
            Err(err) => read_errors.push(format!("读取{label}失败：{err}")),
        }
    }

    let total_entries = parsed.len();
    let truncated = total_entries > limit;
    let skip = total_entries.saturating_sub(limit);
    let mut entries = parsed.split_off(skip);
    entries.reverse();

    CrashLogReport {
        file_path: log_path.to_string_lossy().into_owned(),
        file_size_bytes,
        backup_size_bytes,
        max_file_bytes: MAX_CRASH_LOG_BYTES,
        max_backups: MAX_CRASH_BACKUPS,
        total_entries,
        entries,
        truncated,
        invalid_lines,
        read_error: if read_errors.is_empty() {
            None
        } else {
            Some(read_errors.join("；"))
        },
        updated_at_ms: now_ms(),
    }
}

/// 清空当前日志与轮转备份，并重置前端上报限流（手动清空后允许继续记录）。
pub fn clear_logs(base: &Path) -> io::Result<()> {
    let _guard = WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    remove_if_exists(&crash_log_path(base))?;
    remove_if_exists(&crash_backup_path(base))?;
    reset_frontend_limiter();
    Ok(())
}

/// 记录启动失败（写入失败仅输出到 stderr，不阻断启动错误返回）。
pub fn record_startup_failure(base: &Path, stage: &str, message: &str) {
    let record = startup_failure_record(stage, message);
    if let Err(err) = append_record(base, &record) {
        eprintln!("[lanbridge] 写入启动失败记录失败：{err}");
    }
}

/// 未解析到数据目录时回退默认目录记录启动失败。
pub fn record_startup_failure_default(stage: &str, message: &str) {
    if let Some(base) = runtime_base_dir().or_else(default_app_data_dir) {
        record_startup_failure(&base, stage, message);
    }
}

/// 记录核心异常退出（仅在运行期数据目录已登记时写入；单测环境不写入）。
pub fn record_core_unexpected_exit(info: &MihomoExitInfo) {
    let Some(base) = runtime_base_dir() else {
        return;
    };
    let record = core_exit_record(info);
    if let Err(err) = append_record(&base, &record) {
        eprintln!("[lanbridge] 写入核心异常退出记录失败：{err}");
    }
}

type PanicHookFn = dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send + 'static;

fn panic_payload_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "（非字符串 panic 信息）".to_string()
    }
}

fn build_panic_hook<F>(resolve_base: F, previous: Box<PanicHookFn>) -> Box<PanicHookFn>
where
    F: Fn() -> Option<PathBuf> + Send + Sync + 'static,
{
    Box::new(move |info| {
        // 重入保护：记录过程中再次 panic 时不再递归写日志
        if !PANIC_RECORDING.swap(true, Ordering::SeqCst) {
            if let Some(base) = resolve_base() {
                let message = panic_payload_message(info);
                let location = info.location().map(|loc| {
                    format!("{}:{}:{}", loc.file(), loc.line(), loc.column())
                });
                let thread = std::thread::current().name().map(|name| name.to_string());
                let record = panic_record(&message, location.as_deref(), thread.as_deref());
                // panic hook 中不阻塞等待写锁（持锁期间 panic 的场景直接跳过，避免死锁）
                if let Err(err) = append_record_with(
                    &base,
                    &record,
                    MAX_CRASH_LOG_BYTES,
                    MAX_CRASH_BACKUPS,
                    false,
                ) {
                    eprintln!("[lanbridge] 写入 Rust panic 崩溃记录失败：{err}");
                }
            }
            PANIC_RECORDING.store(false, Ordering::SeqCst);
        }
        previous(info);
    })
}

/// 安装 Rust panic hook（应用启动时调用一次）：先写入脱敏崩溃记录，再交回原 hook 输出。
pub fn install_panic_hook() {
    PANIC_HOOK_INSTALLED.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(build_panic_hook(
            || runtime_base_dir().or_else(default_app_data_dir),
            previous,
        ));
    });
}

#[cfg(test)]
fn install_panic_hook_for_base(base: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(build_panic_hook(move || Some(base.clone()), previous));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-crash-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_record(ts: u64, message: &str) -> CrashRecord {
        CrashRecord {
            timestamp_ms: ts,
            app_version: "0.1.0".to_string(),
            kind: KIND_RUST_PANIC.to_string(),
            source: "rust".to_string(),
            summary: message.to_string(),
            location: None,
            detail: None,
        }
    }

    #[test]
    fn append_and_read_report_sanitizes_fields_and_writes_under_logs_dir() {
        let base = unique_temp_dir("roundtrip");
        let record = CrashRecord {
            timestamp_ms: 1_700_000_000_000,
            app_version: "0.1.0".to_string(),
            kind: KIND_RUST_PANIC.to_string(),
            source: "rust".to_string(),
            summary: "boom token=abc123 password: \"hunter2\"\nsecond line".to_string(),
            location: Some(
                "C:\\Users\\Alice\\proj\\src\\main.rs:10:5 token=locsecret".to_string(),
            ),
            detail: Some(
                "stack line 1 api_key=stacksecret\u{1b}[31m\n\nstack line 2 secret=detailsecret"
                    .to_string(),
            ),
        };
        append_record(&base, &record).expect("append");
        let path = crash_log_path(&base);
        assert_eq!(path, base.join("logs").join("crash.log"));
        let raw = fs::read_to_string(&path).expect("read raw");
        assert_eq!(raw.lines().count(), 1, "JSON Lines 一行一条");
        for secret in ["abc123", "hunter2", "locsecret", "stacksecret", "detailsecret"] {
            assert!(!raw.contains(secret), "原始文件不应包含敏感内容：{secret}");
        }
        assert!(!raw.contains('\u{1b}'));

        let report = read_report(&base, 10);
        assert_eq!(report.file_path, path.to_string_lossy());
        assert!(report.file_size_bytes > 0);
        assert_eq!(report.backup_size_bytes, 0);
        assert_eq!(report.max_file_bytes, MAX_CRASH_LOG_BYTES);
        assert_eq!(report.max_backups, MAX_CRASH_BACKUPS);
        assert_eq!(report.total_entries, 1);
        assert!(!report.truncated);
        assert_eq!(report.invalid_lines, 0);
        assert!(report.read_error.is_none());
        let entry = &report.entries[0];
        assert_eq!(entry.timestamp_ms, 1_700_000_000_000);
        assert_eq!(entry.kind, KIND_RUST_PANIC);
        assert_eq!(entry.source, "rust");
        assert!(entry.summary.contains("token=***"), "{}", entry.summary);
        assert!(entry.summary.contains("password: \"***\""), "{}", entry.summary);
        assert!(!entry.summary.contains('\n'), "摘要必须是单行");
        let detail = entry.detail.as_deref().unwrap_or("");
        assert!(detail.contains("stack line 1"), "{detail}");
        assert!(detail.contains("stack line 2"), "{detail}");
        assert!(detail.contains("api_key=***"), "{detail}");
        assert!(detail.contains("secret=***"), "{detail}");
        assert!(!detail.contains('\u{1b}'));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn rotates_log_at_size_limit_and_keeps_single_backup() {
        let base = unique_temp_dir("rotate");
        // 先写一条记录以测量单行大小（含换行），再用 2 行容量验证轮转；
        // 各条摘要等长（record-N），保证序列化后每行字节数一致，便于精确断言文件大小。
        let first = sample_record(1, "record-1");
        append_record_with(&base, &first, 0, MAX_CRASH_BACKUPS, true).expect("seed record");
        let path = crash_log_path(&base);
        let line_len = fs::metadata(&path).unwrap().len();
        // 容量 = 2 行：两条时刚好不超限，第三条起触发轮转
        let limit = line_len * 2;

        let second = sample_record(2, "record-2");
        append_record_with(&base, &second, limit, MAX_CRASH_BACKUPS, true).expect("second");
        assert_eq!(fs::metadata(&path).unwrap().len(), line_len * 2);
        assert!(!crash_backup_path(&base).exists(), "未超限不应轮转");

        let third = sample_record(3, "record-3");
        append_record_with(&base, &third, limit, MAX_CRASH_BACKUPS, true).expect("third");
        let backup = crash_backup_path(&base);
        assert!(backup.exists(), "超限后应生成 crash.log.1");
        let backup_text = fs::read_to_string(&backup).unwrap();
        assert_eq!(backup_text.lines().count(), 2);
        assert!(backup_text.contains("record-1") && backup_text.contains("record-2"));
        let current_text = fs::read_to_string(&path).unwrap();
        assert_eq!(current_text.lines().count(), 1);
        assert!(current_text.contains("record-3"));

        // 第四条：当前 1 行 + 新行 = 2 行，刚好不超限，不轮转
        let fourth = sample_record(4, "record-4");
        append_record_with(&base, &fourth, limit, MAX_CRASH_BACKUPS, true).expect("fourth");
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 2);
        assert!(fs::read_to_string(&backup).unwrap().contains("record-1"));

        // 第五条：再次超限，只保留最近一份备份（旧的 record-1 / record-2 被淘汰）
        let fifth = sample_record(5, "record-5");
        append_record_with(&base, &fifth, limit, MAX_CRASH_BACKUPS, true).expect("fifth");
        let backup_text = fs::read_to_string(&backup).unwrap();
        assert!(!backup_text.contains("record-1"));
        assert!(backup_text.contains("record-3") && backup_text.contains("record-4"));
        let current_text = fs::read_to_string(&path).unwrap();
        assert_eq!(current_text.lines().count(), 1);
        assert!(current_text.contains("record-5"));

        let report = read_report(&base, 10);
        assert_eq!(report.total_entries, 3, "备份 2 条 + 当前 1 条");
        assert_eq!(report.entries.len(), 3);
        assert_eq!(
            report
                .entries
                .iter()
                .map(|record| record.timestamp_ms)
                .collect::<Vec<_>>(),
            vec![5, 4, 3],
            "按时间倒序返回"
        );
        assert!(report.backup_size_bytes > 0);
        assert!(!report.truncated);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn report_limits_entries_and_marks_truncated_and_handles_corruption() {
        let base = unique_temp_dir("limit");
        for index in 1..=6u64 {
            append_record(&base, &sample_record(index, &format!("entry-{index}")))
                .expect("append");
        }
        // 插入无法解析的行到当前日志
        let path = crash_log_path(&base);
        let mut raw = fs::read_to_string(&path).unwrap();
        raw.push_str("not-json-line\n\n");
        fs::write(&path, raw).unwrap();

        let report = read_report(&base, 2);
        assert_eq!(report.total_entries, 6);
        assert_eq!(report.entries.len(), 2);
        assert!(report.truncated);
        assert_eq!(report.entries[0].summary, "entry-6");
        assert_eq!(report.entries[1].summary, "entry-5");
        assert_eq!(report.invalid_lines, 1);

        // 缺失目录 / 文件时返回空报告
        let missing = base.join("missing");
        let empty = read_report(&missing, 10);
        assert_eq!(empty.total_entries, 0);
        assert!(empty.entries.is_empty());
        assert_eq!(empty.file_size_bytes, 0);
        assert!(empty.read_error.is_none());

        // limit 0 / 超过上限时使用默认值与上限
        assert_eq!(read_report(&base, 0).entries.len(), 6);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn frontend_record_rate_limiter_dedupes_and_caps_session() {
        let mut limiter = FrontendRateLimiter::new();
        assert!(limiter.allow("error|boom", 1_000).is_ok());
        assert!(limiter.allow("error|boom", 2_000).is_err(), "窗口内重复应拒绝");
        assert!(limiter.allow("error|boom", 11_000).is_ok(), "窗口外允许");
        assert!(limiter.allow("error|other", 11_001).is_ok());
        assert_eq!(limiter.recorded(), 3);
        for index in 0..(FRONTEND_MAX_RECORDS_PER_SESSION - 3) {
            assert!(limiter
                .allow(&format!("error|unique-{index}"), 20_000 + index as u64)
                .is_ok());
        }
        assert_eq!(limiter.recorded(), FRONTEND_MAX_RECORDS_PER_SESSION);
        let rejected = limiter.allow("error|over-limit", 100_000);
        assert!(rejected.is_err());
        assert!(rejected.unwrap_err().contains("上限"));
    }

    #[test]
    fn frontend_record_validates_kind_and_message_and_sanitizes_report() {
        let base = unique_temp_dir("frontend");
        let mut limiter = FrontendRateLimiter::new();

        let bad_kind = FrontendCrashReport {
            kind: "unknown_kind".to_string(),
            message: "boom".to_string(),
            stack: None,
            source: None,
            line: None,
            column: None,
        };
        let ack = record_frontend_error_with_limiter(&base, &bad_kind, 1_000, &mut limiter)
            .expect("no io error");
        assert!(!ack.recorded);
        assert_eq!(ack.reason.as_deref(), Some("不支持的前端错误类型"));

        let empty = FrontendCrashReport {
            kind: "error".to_string(),
            message: "   ".to_string(),
            stack: None,
            source: None,
            line: None,
            column: None,
        };
        let ack = record_frontend_error_with_limiter(&base, &empty, 1_000, &mut limiter)
            .expect("no io error");
        assert!(!ack.recorded);
        assert_eq!(ack.reason.as_deref(), Some("错误消息为空"));
        assert!(!crash_log_path(&base).exists(), "被拒的上报不应写文件");

        let report = FrontendCrashReport {
            kind: "error".to_string(),
            message: "Uncaught TypeError token=frontsecret".to_string(),
            stack: Some("TypeError: bad\n    at render (token=stacksecret)".to_string()),
            source: Some("C:\\Users\\Alice\\app\\main.tsx".to_string()),
            line: Some(12),
            column: Some(34),
        };
        let ack = record_frontend_error_with_limiter(&base, &report, 5_000, &mut limiter)
            .expect("record");
        assert!(ack.recorded);
        assert!(ack.reason.is_none());
        // 相同签名在窗口内被限流
        let duplicate = record_frontend_error_with_limiter(&base, &report, 6_000, &mut limiter)
            .expect("duplicate");
        assert!(!duplicate.recorded);
        assert!(duplicate.reason.unwrap_or_default().contains("重复"));

        let read = read_report(&base, 10);
        assert_eq!(read.total_entries, 1);
        let entry = &read.entries[0];
        assert_eq!(entry.kind, KIND_FRONTEND_ERROR);
        assert_eq!(entry.source, "webview");
        assert!(entry.summary.contains("token=***"), "{}", entry.summary);
        assert!(!entry.summary.contains("frontsecret"));
        let detail = entry.detail.as_deref().unwrap_or("");
        assert!(!detail.contains("stacksecret"));
        assert!(detail.contains("token=***"));
        assert_eq!(
            entry.location.as_deref(),
            Some("C:\\Users\\Alice\\app\\main.tsx:12:34")
        );

        // 其余前端类型映射
        for (api_kind, expected) in [
            ("unhandled_rejection", KIND_FRONTEND_REJECTION),
            ("render_error", KIND_FRONTEND_RENDER_ERROR),
            ("bootstrap_error", KIND_FRONTEND_BOOTSTRAP_ERROR),
        ] {
            let report = FrontendCrashReport {
                kind: api_kind.to_string(),
                message: format!("msg-{api_kind}"),
                stack: None,
                source: None,
                line: None,
                column: None,
            };
            let ack = record_frontend_error_with_limiter(&base, &report, 8_000, &mut limiter)
                .expect("record");
            assert!(ack.recorded);
            let read = read_report(&base, 10);
            assert_eq!(read.entries[0].kind, expected);
            assert_eq!(read.entries[0].source, "webview");
        }
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn clear_logs_removes_current_and_backup_files() {
        let base = unique_temp_dir("clear");
        append_record(&base, &sample_record(1, "one")).expect("one");
        let path = crash_log_path(&base);
        fs::write(&path, format!("{}\n{}\n", fs::read_to_string(&path).unwrap(), "raw")).unwrap();
        // 手工制造一个轮转备份
        fs::copy(&path, crash_backup_path(&base)).unwrap();
        assert!(read_report(&base, 10).total_entries >= 1);

        clear_logs(&base).expect("clear");
        assert!(!path.exists());
        assert!(!crash_backup_path(&base).exists());
        let report = read_report(&base, 10);
        assert_eq!(report.total_entries, 0);
        assert!(report.entries.is_empty());
        assert_eq!(report.file_size_bytes, 0);
        assert_eq!(report.backup_size_bytes, 0);

        // 再清空幂等
        clear_logs(&base).expect("clear again");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn builders_build_redacted_records_for_panic_startup_and_core_exit() {
        let panic = panic_record(
            "index out of bounds token=panicsecret\nsecond",
            Some("C:\\Users\\Alice\\src\\lib.rs:42:9"),
            Some("main"),
        );
        assert_eq!(panic.kind, KIND_RUST_PANIC);
        assert_eq!(panic.source, "rust");
        assert_eq!(panic.app_version, env!("CARGO_PKG_VERSION"));
        assert!(!panic.summary.contains("panicsecret"));
        assert!(panic.summary.contains("token=***"));
        assert_eq!(
            panic.location.as_deref(),
            Some("C:\\Users\\Alice\\src\\lib.rs:42:9")
        );
        assert_eq!(panic.detail.as_deref(), Some("线程：main"));

        let startup = startup_failure_record("open_database", "数据库打开失败 password=dbsecret");
        assert_eq!(startup.kind, KIND_STARTUP_FAILURE);
        assert_eq!(startup.source, "rust");
        assert!(startup.summary.contains("password=***"));
        assert_eq!(
            startup.location.as_deref(),
            Some("启动阶段：open_database")
        );

        let exit = MihomoExitInfo {
            timestamp_ms: 1_700_000_000_123,
            exit_code: Some(1),
            unexpected: true,
            message: "Mihomo 进程意外退出（退出码 1）token=coresecret".to_string(),
            recent_logs: vec![
                "level=error token=linesec1 secret=linesec2".to_string(),
                "另一行".to_string(),
            ],
        };
        let core = core_exit_record(&exit);
        assert_eq!(core.kind, KIND_CORE_UNEXPECTED_EXIT);
        assert_eq!(core.source, "core");
        assert_eq!(core.timestamp_ms, 1_700_000_000_123);
        assert!(core.summary.contains("意外退出"));
        assert!(!core.summary.contains("coresecret"));
        let detail = core.detail.as_deref().unwrap_or("");
        assert!(detail.contains("退出码：1"), "{detail}");
        assert!(detail.contains("退出前最近日志"), "{detail}");
        assert!(!detail.contains("linesec1") && !detail.contains("linesec2"));
        assert!(detail.contains("另一行"), "{detail}");
    }

    #[test]
    fn normalize_record_caps_oversized_fields_and_enforces_record_size_limit() {
        let huge = "x".repeat(MAX_DETAIL_CHARS * 2);
        let record = CrashRecord {
            timestamp_ms: 1,
            app_version: "0.1.0".to_string(),
            kind: "weird kind !!!".to_string(),
            source: "source with spaces".to_string(),
            summary: "s".repeat(MAX_SUMMARY_CHARS * 2),
            location: Some("l".repeat(MAX_LOCATION_CHARS * 2)),
            detail: Some(huge),
        };
        let normalized = normalize_record(record);
        assert_eq!(normalized.kind, "weirdkind");
        assert_eq!(normalized.source, "sourcewithspaces");
        assert!(normalized.summary.chars().count() <= MAX_SUMMARY_CHARS + 1);
        assert!(
            normalized
                .location
                .as_deref()
                .unwrap()
                .chars()
                .count()
                <= MAX_LOCATION_CHARS + 1
        );
        let serialized = serde_json::to_string(&normalized).unwrap();
        assert!(serialized.len() <= MAX_CRASH_RECORD_BYTES);

        let empty_kind = normalize_record(CrashRecord {
            timestamp_ms: 0,
            app_version: String::new(),
            kind: "!!!".to_string(),
            source: "".to_string(),
            summary: "  ".to_string(),
            location: Some("   ".to_string()),
            detail: Some("\n\n".to_string()),
        });
        assert_eq!(empty_kind.kind, "unknown");
        assert_eq!(empty_kind.source, "unknown");
        assert_eq!(empty_kind.app_version, "unknown");
        assert_eq!(empty_kind.summary, "（无摘要）");
        assert!(empty_kind.location.is_none());
        assert!(empty_kind.detail.is_none());
    }

    #[test]
    fn installed_panic_hook_records_a_sanitized_panic() {
        let base = unique_temp_dir("panic-hook");
        let previous = std::panic::take_hook();
        install_panic_hook_for_base(base.clone());
        let result = std::panic::catch_unwind(|| {
            panic!("hook boom token=hooksecret\nsecond line");
        });
        std::panic::set_hook(previous);
        assert!(result.is_err(), "catch_unwind 应捕获取消展开的 panic");

        let report = read_report(&base, 10);
        assert_eq!(report.total_entries, 1);
        let record = &report.entries[0];
        assert_eq!(record.kind, KIND_RUST_PANIC);
        assert_eq!(record.source, "rust");
        assert!(
            record.summary.contains("hook boom token=***"),
            "summary={}",
            record.summary
        );
        assert!(!record.summary.contains("hooksecret"));
        assert!(!record.summary.contains('\n'));
        let location = record.location.as_deref().unwrap_or("");
        assert!(location.contains("crash"), "location 应含源文件与行号：{location}");
        assert!(record.detail.as_deref().unwrap_or("").starts_with("线程："));
        let _ = fs::remove_dir_all(base);
    }
}
