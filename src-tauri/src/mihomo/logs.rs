//! 核心日志的内存缓冲与落盘。
//!
//! 设计要点：
//! - 核心 stdout / stderr 经 `security::redact::sanitize_log_line` 脱敏后才进入本模块；
//! - 内存环形缓冲最多 [`MAX_BUFFER_LINES`] 条，带递增序号、采集时间与来源流；
//! - 落盘位置：`<working_dir>/logs/core.log`（追加写入），超过 [`MAX_LOG_FILE_BYTES`]
//!   时轮转为 `core.log.1`（只保留 1 份历史文件），避免日志无限增长；
//! - 落盘失败不阻断内存采集：错误写入 `file_error`，由查询结果透出；
//! - 每次启动核心时清空内存缓冲并重新打开日志文件，历史文件继续保留。

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::core::time::now_ms;
use crate::models::mihomo::{MihomoLogEntry, MihomoLogStream, MihomoLogsReport};

/// 日志子目录名（位于 Mihomo 工作目录下）
pub const LOGS_DIR_NAME: &str = "logs";
/// 当前日志文件名
pub const CORE_LOG_FILE: &str = "core.log";
/// 轮转后的日志文件名
pub const ROTATED_LOG_FILE: &str = "core.log.1";
/// 内存环形缓冲容量（条）
pub const MAX_BUFFER_LINES: usize = 500;
/// 单个日志文件最大字节数（约 2 MiB）
pub const MAX_LOG_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// 默认查询条数
pub const DEFAULT_QUERY_LIMIT: u32 = 200;
/// 单次查询最大条数（等于缓冲容量）
pub const MAX_QUERY_LIMIT: u32 = MAX_BUFFER_LINES as u32;

struct LogFile {
    file: File,
    bytes: u64,
}

/// 核心日志存储：内存环形缓冲 + 追加文件。
pub struct LogStore {
    buffer: VecDeque<MihomoLogEntry>,
    next_seq: u64,
    max_buffer_lines: usize,
    max_file_bytes: u64,
    file: Option<LogFile>,
    file_path: Option<PathBuf>,
    file_error: Option<String>,
}

impl LogStore {
    pub fn new(max_buffer_lines: usize, max_file_bytes: u64) -> Self {
        Self {
            buffer: VecDeque::new(),
            next_seq: 0,
            max_buffer_lines,
            max_file_bytes,
            file: None,
            file_path: None,
            file_error: None,
        }
    }

    /// 准备一次新的核心运行：清空内存缓冲、重置序号，并打开（或创建）追加日志文件。
    ///
    /// 日志目录 / 文件创建失败不会阻止核心启动，失败原因记录在 `file_error` 中。
    pub fn prepare_for_run(&mut self, working_dir: &Path) {
        self.buffer.clear();
        self.next_seq = 0;
        self.file = None;
        self.file_error = None;

        let logs_dir = working_dir.join(LOGS_DIR_NAME);
        let path = logs_dir.join(CORE_LOG_FILE);
        self.file_path = Some(path.clone());

        if let Err(err) = fs::create_dir_all(&logs_dir) {
            self.file_error = Some(format!("创建核心日志目录失败：{err}"));
            return;
        }

        match open_append(&path) {
            Ok(file) => {
                let bytes = file.metadata().map(|meta| meta.len()).unwrap_or(0);
                self.file = Some(LogFile { file, bytes });
            }
            Err(err) => self.file_error = Some(format!("打开核心日志文件失败：{err}")),
        }
    }

    /// 清空内存缓冲与序号，并释放日志文件句柄（不删除磁盘日志文件）。
    ///
    /// 供 P3-007-B 重置全部应用数据时在删除 `logs/` 目录前调用（Windows 下打开中的文件无法删除）。
    pub fn clear(&mut self) {
        self.buffer.clear();
        self.next_seq = 0;
        self.file = None;
        self.file_path = None;
        self.file_error = None;
    }

    /// 记录一条已脱敏日志：先尝试落盘，再写入内存缓冲（缓冲满时淘汰最旧条目）。
    pub fn record(&mut self, stream: MihomoLogStream, message: String) {
        if message.is_empty() {
            return;
        }
        self.next_seq += 1;
        let entry = MihomoLogEntry {
            seq: self.next_seq,
            timestamp_ms: now_ms(),
            stream,
            message,
        };

        self.write_line(&entry.message);

        if self.buffer.len() >= self.max_buffer_lines {
            self.buffer.pop_front();
        }
        self.buffer.push_back(entry);
    }

    /// 返回最近 `limit` 条日志（从旧到新）。`limit = 0` 使用默认值，超出上限则截断。
    pub fn report(&self, limit: u32) -> MihomoLogsReport {
        let limit = if limit == 0 {
            DEFAULT_QUERY_LIMIT
        } else {
            limit.min(MAX_QUERY_LIMIT)
        };
        let skip = self.buffer.len().saturating_sub(limit as usize);
        let entries = self.buffer.iter().skip(skip).cloned().collect();
        let log_file_size_bytes = self
            .file_path
            .as_ref()
            .and_then(|path| fs::metadata(path).ok())
            .map(|meta| meta.len());

        MihomoLogsReport {
            entries,
            total_buffered: self.buffer.len(),
            limit,
            log_file_path: self.file_path.as_ref().map(|path| path.display().to_string()),
            log_file_size_bytes,
            log_file_error: self.file_error.clone(),
            captured_at_ms: now_ms(),
        }
    }

    /// 最近 `limit` 条日志的文本（供退出记录的 `recentLogs` 复用）。
    pub fn tail_texts(&self, limit: usize) -> Vec<String> {
        let skip = self.buffer.len().saturating_sub(limit);
        self.buffer
            .iter()
            .skip(skip)
            .map(|entry| entry.message.clone())
            .collect()
    }

    fn write_line(&mut self, line: &str) {
        let line_len = line.len() as u64 + 1; // 含换行符
        let current_bytes = match self.file.as_ref() {
            Some(file) => file.bytes,
            None => return,
        };

        if self.max_file_bytes > 0
            && current_bytes > 0
            && current_bytes + line_len > self.max_file_bytes
        {
            if let Err(err) = self.rotate_file() {
                // 轮转失败时持续记录错误，并尽量继续写原文件（不丢日志）
                self.file_error = Some(format!("核心日志轮转失败：{err}"));
            }
        }

        let Some(file) = self.file.as_mut() else {
            return;
        };
        let result = file
            .file
            .write_all(line.as_bytes())
            .and_then(|_| file.file.write_all(b"\n"));
        match result {
            Ok(()) => file.bytes += line_len,
            Err(err) => {
                self.file_error = Some(format!("写入核心日志文件失败：{err}"));
                self.file = None;
            }
        }
    }

    /// 将当前日志文件轮转为 `core.log.1` 并重新打开新的 `core.log`。
    ///
    /// 任一步骤失败时尽量重新打开原路径继续追加；错误由调用方记录到 `file_error`。
    fn rotate_file(&mut self) -> io::Result<()> {
        let Some(path) = self.file_path.clone() else {
            return Ok(());
        };
        let rotated = path.with_file_name(ROTATED_LOG_FILE);

        // 先关闭当前句柄：Windows 下占用中的文件无法重命名
        self.file = None;

        let result = (|| -> io::Result<()> {
            if rotated.exists() {
                fs::remove_file(&rotated)?;
            }
            fs::rename(&path, &rotated)?;
            let file = open_append(&path)?;
            self.file = Some(LogFile { file, bytes: 0 });
            Ok(())
        })();

        if result.is_err() {
            if let Ok(file) = open_append(&path) {
                let bytes = file.metadata().map(|meta| meta.len()).unwrap_or(0);
                self.file = Some(LogFile { file, bytes });
            }
        }
        result
    }
}

impl Default for LogStore {
    fn default() -> Self {
        Self::new(MAX_BUFFER_LINES, MAX_LOG_FILE_BYTES)
    }
}

fn open_append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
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
            "lanbridge-logs-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn persists_entries_rotates_and_limits_report() {
        let dir = unique_temp_dir("persist");
        // 缓冲 3 条、文件上限 40 字节（每条 "line-N-xxxxxxxx" 为 14 字节 + 换行 = 15 字节）
        let mut store = LogStore::new(3, 40);
        store.prepare_for_run(&dir);

        store.record(MihomoLogStream::Stdout, "line-1-aaaaaaaa".to_string());
        store.record(MihomoLogStream::Stderr, "line-2-bbbbbbbb".to_string());
        // 30 + 15 = 45 > 40，写入前触发轮转
        store.record(MihomoLogStream::Stdout, "line-3-cccccccc".to_string());
        store.record(MihomoLogStream::Stderr, "line-4-dddddddd".to_string());

        let logs_dir = dir.join(LOGS_DIR_NAME);
        let current = fs::read_to_string(logs_dir.join(CORE_LOG_FILE)).unwrap();
        let rotated = fs::read_to_string(logs_dir.join(ROTATED_LOG_FILE)).unwrap();
        assert_eq!(rotated, "line-1-aaaaaaaa\nline-2-bbbbbbbb\n");
        assert_eq!(current, "line-3-cccccccc\nline-4-dddddddd\n");

        // 缓冲最多 3 条：序号 1 被淘汰
        let report = store.report(10);
        assert_eq!(report.total_buffered, 3);
        assert_eq!(report.limit, 10);
        assert_eq!(report.entries.len(), 3);
        assert_eq!(
            report.entries.iter().map(|e| e.seq).collect::<Vec<_>>(),
            vec![2, 3, 4]
        );
        assert_eq!(report.entries[0].stream, MihomoLogStream::Stderr);
        assert_eq!(report.entries[1].message, "line-3-cccccccc");
        assert!(report.entries.iter().all(|e| e.timestamp_ms > 0));
        assert_eq!(report.log_file_size_bytes, Some(current.len() as u64));
        assert!(report
            .log_file_path
            .as_deref()
            .unwrap()
            .replace('\\', "/")
            .ends_with("logs/core.log"));
        assert!(report.log_file_error.is_none());

        // limit = 0 使用默认值；超过上限截断
        assert_eq!(store.report(0).limit, DEFAULT_QUERY_LIMIT);
        assert_eq!(store.report(u32::MAX).limit, MAX_QUERY_LIMIT);
        assert_eq!(store.report(2).entries.len(), 2);
        assert_eq!(store.tail_texts(1), vec!["line-4-dddddddd".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prepare_for_run_clears_memory_but_keeps_existing_file() {
        let dir = unique_temp_dir("rerun");
        let mut store = LogStore::new(10, 1024);
        store.prepare_for_run(&dir);
        store.record(MihomoLogStream::Stdout, "first-run-line".to_string());

        store.prepare_for_run(&dir);
        let report = store.report(10);
        assert!(report.entries.is_empty(), "新一次运行应清空内存缓冲");
        let content = fs::read_to_string(dir.join(LOGS_DIR_NAME).join(CORE_LOG_FILE)).unwrap();
        assert!(
            content.contains("first-run-line"),
            "历史日志文件应保留并继续追加: {content}"
        );

        store.record(MihomoLogStream::Stdout, "second-run-line".to_string());
        assert_eq!(store.report(10).entries[0].seq, 1);
        let content = fs::read_to_string(dir.join(LOGS_DIR_NAME).join(CORE_LOG_FILE)).unwrap();
        assert!(content.contains("first-run-line"));
        assert!(content.contains("second-run-line"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_persistence_failure_but_keeps_memory_buffer() {
        let dir = unique_temp_dir("fail");
        // 用普通文件占住 logs 目录路径，使 create_dir_all 失败
        let blocker = dir.join("blocked");
        fs::write(&blocker, b"x").unwrap();

        let mut store = LogStore::new(10, 1024);
        store.prepare_for_run(&blocker);
        store.record(MihomoLogStream::Stdout, "still-in-memory".to_string());

        let report = store.report(10);
        assert_eq!(report.entries.len(), 1);
        assert_eq!(report.entries[0].message, "still-in-memory");
        assert!(report.log_file_error.is_some(), "应记录落盘失败原因");
        assert!(report.log_file_size_bytes.is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
