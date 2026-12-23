//! 使用真实 `mihomo -t` 校验候选运行配置。
//!
//! - 校验前先确认核心二进制完整（`binary::inspect_core`），校验不通过绝不执行；
//! - 输出经统一脱敏并截断，错误信息不包含配置原文或 Secret；
//! - 超时（[`VALIDATE_TIMEOUT`]）强制结束子进程并返回可读错误。

use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use crate::mihomo::binary::{hidden_command, inspect_core, resolve_binary_path};
use crate::security::redact;

/// 单次 `mihomo -t` 校验超时。
///
/// Mihomo 在配置含 `GEOIP` / `GEOSITE` 等规则且本地缺少 geodata 时，会在
/// `-t` 阶段尝试联网下载（其自身连接超时约 20 秒）；这里留出余量，让这类
/// 失败能返回 Mihomo 的真实错误行而不是笼统的“校验超时”。
pub const VALIDATE_TIMEOUT: Duration = Duration::from_secs(40);
/// 错误摘要最多保留的行数
const MAX_ERROR_LINES: usize = 5;
/// 单行错误摘要最大字符数
const MAX_ERROR_LINE_CHARS: usize = 300;

/// 配置校验失败原因（已脱敏）。
#[derive(Debug, thiserror::Error)]
pub enum ValidateError {
    #[error("未找到 Mihomo 核心二进制，无法校验配置")]
    BinaryMissing,

    #[error("Mihomo 核心未就绪，无法校验配置：{0}")]
    BinaryNotReady(String),

    #[error("无法执行 mihomo -t 校验：{0}")]
    Spawn(String),

    #[error("mihomo -t 校验超时（超过 {} 秒）", VALIDATE_TIMEOUT.as_secs())]
    Timeout,

    #[error("配置校验未通过：{0}")]
    Rejected(String),
}

/// 以真实 `mihomo -t -d <working_dir> -f <candidate_path>` 校验候选配置。
pub fn validate_with_mihomo(working_dir: &Path, candidate_path: &Path) -> Result<(), ValidateError> {
    let binary_path = resolve_binary_path().ok_or(ValidateError::BinaryMissing)?;
    let core = inspect_core();
    if !core.available {
        return Err(ValidateError::BinaryNotReady(
            core.message
                .unwrap_or_else(|| "核心二进制不可用".to_string()),
        ));
    }

    let dir_arg = working_dir.to_string_lossy().into_owned();
    let file_arg = candidate_path.to_string_lossy().into_owned();
    let mut child = hidden_command(
        &binary_path,
        &["-t", "-d", dir_arg.as_str(), "-f", file_arg.as_str()],
    )
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|err| ValidateError::Spawn(err.to_string()))?;

    // 并发排空 stdout / stderr，避免子进程输出较多时写满管道阻塞
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buffer);
        }
        buffer
    });
    let stderr_reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buffer);
        }
        buffer
    });

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= VALIDATE_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(ValidateError::Timeout);
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(ValidateError::Spawn(err.to_string()));
            }
        }
    };

    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();

    if status.success() {
        return Ok(());
    }

    let detail = summarize_failure(
        &String::from_utf8_lossy(&stdout),
        &String::from_utf8_lossy(&stderr),
        status.code(),
    );
    Err(ValidateError::Rejected(detail))
}

/// 从 `mihomo -t` 输出中提取关键错误行（脱敏、截断、去重）。
fn summarize_failure(stdout: &str, stderr: &str, exit_code: Option<i32>) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw in stderr.lines().chain(stdout.lines()) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let clean = redact::truncate_chars(
            &redact::sanitize_log_line(trimmed, &[]),
            MAX_ERROR_LINE_CHARS,
        );
        if clean.is_empty() || lines.contains(&clean) {
            continue;
        }
        lines.push(clean);
    }

    let is_error_like = |line: &str| {
        let lower = line.to_ascii_lowercase();
        lower.contains("level=error")
            || lower.contains("error")
            || lower.contains("fatal")
            || lower.contains("parse")
            || lower.contains("failed")
            || lower.contains("invalid")
    };
    let mut selected: Vec<String> = lines
        .iter()
        .filter(|line| is_error_like(line))
        .take(MAX_ERROR_LINES)
        .cloned()
        .collect();
    if selected.is_empty() {
        selected = lines.into_iter().take(MAX_ERROR_LINES).collect();
    }

    if selected.is_empty() {
        let code = exit_code
            .map(|value| value.to_string())
            .unwrap_or_else(|| "未知".to_string());
        return format!("mihomo -t 退出码（{code}），无错误输出");
    }
    selected.join("；")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::mihomo::MihomoPorts;
    use crate::profiles::compose::{compose_runtime_config, ManagedRuntime};
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-validate-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write_candidate(dir: &Path, source: Option<&str>) -> PathBuf {
        let secret = "0123456789abcdef0123456789abcdef";
        let managed = ManagedRuntime::new(MihomoPorts::default(), secret);
        let yaml = compose_runtime_config(source, None, &managed).expect("compose");
        let path = dir.join("config.yaml.candidate");
        fs::write(&path, yaml).expect("write candidate");
        path
    }

    #[test]
    fn accepts_valid_managed_config() {
        let dir = temp_dir("valid");
        let candidate = write_candidate(&dir, None);
        validate_with_mihomo(&dir, &candidate).expect("最小托管配置应通过 mihomo -t");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn accepts_valid_nodes_and_rules() {
        let dir = temp_dir("valid-nodes");
        let source = r#"
proxies:
  - name: demo
    type: direct
    udp: true
rules:
  - DOMAIN-SUFFIX,example.com,DIRECT
  - MATCH,DIRECT
"#;
        let candidate = write_candidate(&dir, Some(source));
        validate_with_mihomo(&dir, &candidate).expect("含节点与规则的配置应通过校验");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_config_with_readable_error() {
        let dir = temp_dir("invalid");
        // 结构上 name 存在（compose 通过），但缺少 server/port，mihomo -t 应拒绝
        let source = "proxies:\n  - name: broken\n    type: ss\n";
        let candidate = write_candidate(&dir, Some(source));
        let err = validate_with_mihomo(&dir, &candidate).expect_err("残缺节点应校验失败");
        let message = err.to_string();
        assert!(message.contains("配置校验未通过"), "message: {message}");
        assert!(message.len() < 800, "错误摘要应被截断: {}", message.len());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_rule_referencing_unknown_proxy() {
        let dir = temp_dir("unknown-proxy");
        let source = "rules:\n  - DOMAIN,example.com,MissingProxy\n";
        let candidate = write_candidate(&dir, Some(source));
        let err = validate_with_mihomo(&dir, &candidate).expect_err("引用不存在的代理应校验失败");
        assert!(err.to_string().contains("配置校验未通过"));
        let _ = fs::remove_dir_all(&dir);
    }
}
