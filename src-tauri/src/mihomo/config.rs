//! Mihomo 运行配置生成与原子写入。
//!
//! 约定（见 PROJECT_SPEC.md 第 3 节）：
//! - 配置文件由应用生成和管理，不直接破坏用户导入的原始订阅配置；
//! - Controller 仅监听 `127.0.0.1`，Secret 为随机值；
//! - Secret 不进入 IPC 返回值与日志；仅存在于本机配置文件中；
//! - 无启用配置时本模块生成 P1 最小托管配置；存在启用配置时由 `profiles::compose`
//!   三层合并后写入同一路径（`mihomo/config.yaml`），并通过 `mihomo -t` 校验（P2-002）。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::models::mihomo::MihomoPorts;
use crate::profiles::compose::{compose_runtime_config, ManagedRuntime};

/// 运行配置文件名（位于应用数据目录的 `mihomo/` 子目录）。
pub const RUNTIME_CONFIG_FILE: &str = "config.yaml";

/// 运行配置的工作目录名。
pub const WORKING_DIR_NAME: &str = "mihomo";

/// 一次配置写入的结果（不包含 Secret）。
#[derive(Debug, Clone)]
pub struct ConfigWriteOutcome {
    pub path: PathBuf,
    /// 本次调用是否写入了文件（内容未变化时为 false）
    pub changed: bool,
}

/// 生成随机 Secret（16 字节 → 32 位小写十六进制），使用操作系统 CSPRNG。
pub fn generate_secret() -> String {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).expect("操作系统随机数生成器不可用");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 生成 Mihomo 最小托管运行配置的 YAML 文本（无启用配置时使用）。
///
/// 与 `profiles::compose` 的合并输出保持同一来源：托管键固定取应用值，
/// 显式启用 `profile.store-selected: true` 以持久化节点选择。
pub fn render_config(ports: &MihomoPorts, secret: &str) -> String {
    let managed = ManagedRuntime::new(*ports, secret);
    compose_runtime_config(None, None, &managed).expect("无订阅的最小运行配置生成不应失败")
}

/// 确保工作目录存在并返回路径。
pub fn ensure_working_dir(working_dir: &Path) -> io::Result<()> {
    fs::create_dir_all(working_dir)
}

/// 写入（或更新）运行配置。
///
/// - 如果已有配置文件中的 `secret` 合法（32 位十六进制），则复用，避免每次准备配置都轮换 Secret；
/// - 内容无变化时不重写文件；
/// - 采用「写临时文件 → 原子替换」避免写入中断导致配置损坏。
pub fn write_runtime_config(working_dir: &Path, ports: &MihomoPorts) -> io::Result<ConfigWriteOutcome> {
    ensure_working_dir(working_dir)?;

    let path = working_dir.join(RUNTIME_CONFIG_FILE);
    let existing = fs::read_to_string(&path).ok();

    let secret = existing
        .as_deref()
        .and_then(extract_secret)
        .unwrap_or_else(generate_secret);

    let content = render_config(ports, &secret);

    if existing.as_deref() == Some(content.as_str()) {
        return Ok(ConfigWriteOutcome {
            path,
            changed: false,
        });
    }

    let temp_path = working_dir.join(format!("{RUNTIME_CONFIG_FILE}.tmp"));
    fs::write(&temp_path, content.as_bytes())?;

    if let Err(err) = fs::rename(&temp_path, &path) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    Ok(ConfigWriteOutcome {
        path,
        changed: true,
    })
}

/// 确保运行配置存在且可读：已有合法 Secret 的配置（例如启用配置合并后的结果）原样保留，
/// 仅在文件缺失或 Secret 非法时写入 P1 最小托管配置。
///
/// 供 `start_mihomo` / `prepare_mihomo_config` 使用，避免启动核心时覆盖已合并的节点配置。
pub fn ensure_runtime_config(
    working_dir: &Path,
    ports: &MihomoPorts,
) -> io::Result<ConfigWriteOutcome> {
    let path = working_dir.join(RUNTIME_CONFIG_FILE);
    if let Ok(content) = fs::read_to_string(&path) {
        if extract_secret(&content).is_some() {
            return Ok(ConfigWriteOutcome {
                path,
                changed: false,
            });
        }
    }
    write_runtime_config(working_dir, ports)
}

/// 从已有配置文本中提取合法的 `secret`（32 位十六进制），不合法时返回 None。
fn extract_secret(content: &str) -> Option<String> {
    let value = content
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("secret:"))?
        .trim()
        .trim_matches(['\'', '"'].as_ref());

    if value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(value.to_string())
    } else {
        None
    }
}

/// 读取已有配置中的 Secret（供 P1-003 之后连接 Controller 使用）。
#[allow(dead_code)]
pub fn read_secret(working_dir: &Path) -> Option<String> {
    fs::read_to_string(working_dir.join(RUNTIME_CONFIG_FILE))
        .ok()
        .and_then(|content| extract_secret(&content))
}

/// 判断配置文本是否启用了 TUN（`tun.enable: true`，键名大小写不敏感）。
///
/// 用于进程启动前决定是否需要提权启动，避免非管理员直接启动带 TUN 的配置导致
/// 核心存活但 TUN 创建失败（`Start TUN listening error: Access is denied`）。
pub fn yaml_tun_enabled(content: &str) -> bool {
    let Ok(value) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(content) else {
        return false;
    };
    let Some(map) = value.as_mapping() else {
        return false;
    };
    let tun = map
        .iter()
        .find(|(key, _)| {
            key.as_str()
                .map(|name| name.eq_ignore_ascii_case("tun"))
                .unwrap_or(false)
        })
        .and_then(|(_, value)| value.as_mapping());
    let Some(tun) = tun else {
        return false;
    };
    tun.iter()
        .find(|(key, _)| {
            key.as_str()
                .map(|name| name.eq_ignore_ascii_case("enable"))
                .unwrap_or(false)
        })
        .and_then(|(_, value)| value.as_bool())
        .unwrap_or(false)
}

/// 当前运行配置（`mihomo/config.yaml`）是否启用 TUN；文件不存在或无法解析时返回 false。
pub fn runtime_tun_enabled(working_dir: &Path) -> bool {
    fs::read_to_string(working_dir.join(RUNTIME_CONFIG_FILE))
        .map(|content| yaml_tun_enabled(&content))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mihomo::binary::{hidden_command, resolve_binary_path};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_work_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("lanbridge-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn renders_expected_runtime_config() {
        let ports = MihomoPorts::default();
        let secret = "0123456789abcdef0123456789abcdef";
        let yaml = render_config(&ports, secret);

        assert!(yaml.contains("port: 7890\n"));
        assert!(yaml.contains("socks-port: 7891\n"));
        assert!(yaml.contains("mixed-port: 7893\n"));
        assert!(yaml.contains("allow-lan: false\n"));
        assert!(yaml.contains("bind-address: 127.0.0.1\n"));
        assert!(yaml.contains("external-controller: 127.0.0.1:9090\n"));
        assert!(yaml.contains(&format!("secret: {secret}\n")), "yaml:\n{yaml}");
        // 不得暴露到非回环地址
        assert!(!yaml.contains("0.0.0.0"));
    }

    #[test]
    fn generated_secret_is_32_hex_chars() {
        let secret = generate_secret();
        assert_eq!(secret.len(), 32);
        assert!(secret.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(secret, generate_secret());
    }

    #[test]
    fn preserves_secret_and_skips_unchanged_write() {
        let dir = temp_work_dir("cfg-reuse");
        let ports = MihomoPorts::default();

        let first = write_runtime_config(&dir, &ports).unwrap();
        assert!(first.changed);
        assert_eq!(first.path.file_name().unwrap(), RUNTIME_CONFIG_FILE);

        let secret_1 = read_secret(&dir).expect("应能读到 Secret");
        assert_eq!(secret_1.len(), 32);

        let second = write_runtime_config(&dir, &ports).unwrap();
        assert!(!second.changed, "内容未变化时不应重写");
        assert_eq!(read_secret(&dir).as_deref(), Some(secret_1.as_str()));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rewrites_when_ports_change_but_keeps_secret() {
        let dir = temp_work_dir("cfg-ports");
        let mut ports = MihomoPorts::default();
        write_runtime_config(&dir, &ports).unwrap();
        let secret_before = read_secret(&dir).unwrap();

        ports.mixed = 17893;
        let second = write_runtime_config(&dir, &ports).unwrap();
        assert!(second.changed);

        let content = fs::read_to_string(&second.path).unwrap();
        assert!(content.contains("mixed-port: 17893\n"));
        assert_eq!(read_secret(&dir).as_deref(), Some(secret_before.as_str()));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replaces_corrupt_secret_with_a_valid_one() {
        let dir = temp_work_dir("cfg-corrupt");
        fs::write(dir.join(RUNTIME_CONFIG_FILE), "secret: not-valid\n").unwrap();

        let outcome = write_runtime_config(&dir, &MihomoPorts::default()).unwrap();
        assert!(outcome.changed);

        let secret = read_secret(&dir).expect("应生成新的合法 Secret");
        assert_eq!(secret.len(), 32);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn yaml_tun_enabled_detects_case_insensitive_enable_true() {
        assert!(yaml_tun_enabled("tun:\n  enable: true\n  device: LanBridge\n"));
        assert!(yaml_tun_enabled("TUN:\n  ENABLE: true\n"));
        assert!(!yaml_tun_enabled("tun:\n  enable: false\n"));
        assert!(!yaml_tun_enabled("tun:\n  device: LanBridge\n"));
        assert!(!yaml_tun_enabled("rules:\n  - MATCH,DIRECT\n"));
        assert!(!yaml_tun_enabled("tun: [broken"));
        assert!(!yaml_tun_enabled(""));
    }

    #[test]
    fn generated_config_passes_real_mihomo_config_test() {
        let bin = resolve_binary_path().expect("未找到 Mihomo 二进制");
        let dir = temp_work_dir("cfg-mihomo-test");
        let ports = MihomoPorts::default();
        let outcome = write_runtime_config(&dir, &ports).unwrap();

        let output = hidden_command(
            &bin,
            &[
                "-t",
                "-d",
                &dir.to_string_lossy(),
                "-f",
                &outcome.path.to_string_lossy(),
            ],
        )
        .output()
        .expect("执行 mihomo -t 失败");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "mihomo -t 校验失败（退出码 {:?}）\nstdout: {stdout}\nstderr: {stderr}",
            output.status.code()
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
