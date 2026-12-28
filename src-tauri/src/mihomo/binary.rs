//! Mihomo 核心二进制定位、完整性校验与版本探测。
//!
//! 设计要点：
//! - 版本与 SHA-256 在代码中固定，升级核心必须同步更新下方常量与 `.agent` 文档；
//! - 校验不通过的二进制绝不执行（避免运行被篡改的核心）；
//! - 探测结果在进程生命周期内缓存（二进制不会在运行时替换；后续核心更新任务需提供缓存失效入口）。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

use crate::models::mihomo::{MihomoCoreInfo, MihomoCoreStatus};

/// 项目固定的 Mihomo 版本。
pub const EXPECTED_VERSION: &str = "v1.19.35";
/// 固定的二进制 SHA-256（对应 `mihomo-windows-amd64-v1.19.35.zip` 内的 `mihomo-windows-amd64.exe`）。
pub const EXPECTED_SHA256: &str = "ae3ac5ffb692123e0ab06a0a2620a73381d945a5222ed9c3a843038e0c203db0";
/// 官方发布页（记录来源，便于后续更新时复核）。
pub const RELEASE_URL: &str =
    "https://github.com/MetaCubeX/mihomo/releases/download/v1.19.35/mihomo-windows-amd64-v1.19.35.zip";
/// 开发/构建目录中的 Sidecar 文件名（Tauri externalBin 要求带 target triple 后缀）。
pub const SIDECAR_FILE_NAME: &str = "mihomo-x86_64-pc-windows-msvc.exe";
/// 打包后 Windows 侧 Tauri 会将 externalBin 重命名为不带 triple 的名称并与主程序同目录。
pub const BUNDLED_FILE_NAME: &str = "mihomo.exe";

static CORE_INFO: OnceLock<MihomoCoreInfo> = OnceLock::new();

/// 返回核心信息（进程内缓存）。
pub fn inspect_core() -> MihomoCoreInfo {
    CORE_INFO.get_or_init(inspect_core_inner).clone()
}

/// 按优先级定位 Sidecar 二进制：
/// 1. 当前可执行文件同目录下的 `mihomo.exe`（Tauri 打包后的 externalBin 位置，安装版必须自带核心）；
/// 2. 当前可执行文件同目录下带 triple 的文件名（开发二进制被直接拷贝的场景）；
/// 3. 源码目录 `src-tauri/binaries/mihomo-<target>.exe`（`cargo test` / 未打包的 `cargo run` 回退）。
///
/// 注意：必须让「当前可执行文件同目录」优先于编译期源码目录。否则在构建机上安装后的应用
/// 会优先加载源码目录里的核心，而不是安装目录随包附带的核心（核心进程路径与安装目录不一致，
/// 卸载/清理钩子按安装目录查找核心进程也会落空）。
pub fn resolve_binary_path() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    resolve_binary_path_in(exe_dir.as_deref())
}

/// 候选路径顺序：可执行文件同目录（安装版 = 安装目录 / 开发版 = 目标目录）优先，源码目录兜底。
fn candidate_binary_paths(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = exe_dir {
        candidates.push(dir.join(BUNDLED_FILE_NAME));
        candidates.push(dir.join(SIDECAR_FILE_NAME));
    }
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(SIDECAR_FILE_NAME),
    );
    candidates
}

/// 在给定可执行文件目录下解析核心路径（拆出便于单测验证优先级）。
fn resolve_binary_path_in(exe_dir: Option<&Path>) -> Option<PathBuf> {
    candidate_binary_paths(exe_dir)
        .into_iter()
        .find(|path| path.is_file())
}

/// 构造以隐藏控制台窗口方式运行核心进程的 `Command`。
pub(crate) fn hidden_command<S: AsRef<OsStr>>(program: S, args: &[&str]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW：避免从 GUI 进程启动控制台子进程时闪现黑窗
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn inspect_core_inner() -> MihomoCoreInfo {
    let base = || MihomoCoreInfo {
        status: MihomoCoreStatus::Missing,
        available: false,
        expected_version: EXPECTED_VERSION.to_string(),
        version: None,
        version_line: None,
        tags: None,
        path: None,
        binary_size_bytes: None,
        sha256: None,
        checksum_ok: false,
        source_url: RELEASE_URL.to_string(),
        message: None,
    };

    let Some(path) = resolve_binary_path() else {
        return MihomoCoreInfo {
            message: Some(format!(
                "未找到 Mihomo 核心文件，预期位于 src-tauri/binaries/{SIDECAR_FILE_NAME}"
            )),
            ..base()
        };
    };

    let path_display = path.display().to_string();

    let (sha256, size) = match sha256_file(&path) {
        Ok(value) => value,
        Err(err) => {
            return MihomoCoreInfo {
                status: MihomoCoreStatus::ProbeFailed,
                path: Some(path_display.clone()),
                message: Some(format!("无法读取核心文件：{err}")),
                ..base()
            };
        }
    };

    let checksum_ok = sha256.eq_ignore_ascii_case(EXPECTED_SHA256);
    if !checksum_ok {
        return MihomoCoreInfo {
            status: MihomoCoreStatus::ChecksumMismatch,
            path: Some(path_display),
            binary_size_bytes: Some(size),
            sha256: Some(sha256),
            message: Some(
                "核心文件 SHA-256 与项目固定值不一致，出于安全考虑未执行该文件；请重新获取官方二进制".into(),
            ),
            ..base()
        };
    }

    let output = match hidden_command(&path, &["-v"])
        .stderr(Stdio::piped())
        .output()
    {
        Ok(output) => output,
        Err(err) => {
            return MihomoCoreInfo {
                status: MihomoCoreStatus::ProbeFailed,
                path: Some(path_display),
                binary_size_bytes: Some(size),
                sha256: Some(sha256),
                checksum_ok: true,
                message: Some(format!("无法执行版本探测：{err}")),
                ..base()
            };
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !output.status.success() {
        let detail = first_non_empty_line(&stderr)
            .or_else(|| first_non_empty_line(&stdout))
            .unwrap_or_else(|| "无输出".to_string());
        return MihomoCoreInfo {
            status: MihomoCoreStatus::ProbeFailed,
            path: Some(path_display),
            binary_size_bytes: Some(size),
            sha256: Some(sha256),
            checksum_ok: true,
            message: Some(format!(
                "版本探测失败（退出码 {}）：{detail}",
                output.status.code().map_or_else(|| "未知".into(), |c| c.to_string())
            )),
            ..base()
        };
    }

    let parsed = parse_version_output(&stdout).or_else(|| parse_version_output(&stderr));

    let Some(parsed) = parsed else {
        return MihomoCoreInfo {
            status: MihomoCoreStatus::ProbeFailed,
            path: Some(path_display),
            binary_size_bytes: Some(size),
            sha256: Some(sha256),
            checksum_ok: true,
            message: Some("无法从 `mihomo -v` 输出中解析版本号".into()),
            ..base()
        };
    };

    if parsed.version != EXPECTED_VERSION {
        return MihomoCoreInfo {
            status: MihomoCoreStatus::VersionMismatch,
            path: Some(path_display),
            binary_size_bytes: Some(size),
            sha256: Some(sha256),
            checksum_ok: true,
            version: Some(parsed.version),
            version_line: Some(parsed.version_line),
            tags: parsed.tags,
            message: Some(format!(
                "核心版本与项目固定版本不一致（预期 {EXPECTED_VERSION}）"
            )),
            ..base()
        };
    }

    MihomoCoreInfo {
        status: MihomoCoreStatus::Ready,
        available: true,
        path: Some(path_display),
        binary_size_bytes: Some(size),
        sha256: Some(sha256),
        checksum_ok: true,
        version: Some(parsed.version),
        version_line: Some(parsed.version_line),
        tags: parsed.tags,
        message: None,
        ..base()
    }
}

struct ParsedVersion {
    version: String,
    version_line: String,
    tags: Option<String>,
}

/// 解析 `mihomo -v` 输出，例如：
/// ```text
/// Mihomo Meta v1.19.35 windows amd64 with go1.26.12 Sat Dec 12 09:33:00 UTC 2026
/// Use tags: with_gvisor
/// ```
fn parse_version_output(raw: &str) -> Option<ParsedVersion> {
    let mut lines = raw.lines().map(str::trim).filter(|line| !line.is_empty());

    let first_line = lines.next()?.to_string();
    let version = first_line
        .split_whitespace()
        .find(|token| {
            token.starts_with('v')
                && token.len() > 1
                && token.as_bytes()[1].is_ascii_digit()
        })?
        .to_string();

    let tags = lines
        .find_map(|line| line.strip_prefix("Use tags:"))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    Some(ParsedVersion {
        version,
        version_line: first_line,
        tags,
    })
}

fn first_non_empty_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

/// 流式计算文件 SHA-256 并返回（十六进制摘要, 字节数）。
fn sha256_file(path: &Path) -> std::io::Result<(String, u64)> {
    use std::io::Read;

    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;

    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }

    Ok((format!("{:x}", hasher.finalize()), total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_mihomo_version_output() {
        let raw = "Mihomo Meta v1.19.35 windows amd64 with go1.26.12 Sat Dec 12 09:33:00 UTC 2026\nUse tags: with_gvisor\n";
        let parsed = parse_version_output(raw).expect("应解析成功");
        assert_eq!(parsed.version, "v1.19.35");
        assert_eq!(parsed.tags.as_deref(), Some("with_gvisor"));
        assert!(parsed.version_line.starts_with("Mihomo Meta v1.19.35"));
    }

    #[test]
    fn rejects_output_without_version() {
        assert!(parse_version_output("panic: something went wrong").is_none());
        assert!(parse_version_output("").is_none());
    }

    #[test]
    fn sha256_of_known_bytes() {
        let path = std::env::temp_dir().join("lanbridge-sha256-test.bin");
        std::fs::write(&path, b"lanbridge").expect("写入临时文件失败");
        let (digest, size) = sha256_file(&path).expect("计算摘要失败");
        let _ = std::fs::remove_file(&path);
        assert_eq!(size, 9);
        assert_eq!(
            digest,
            "9cc115993a0342748f1b888fe07d61bc2064c5a82dffddbefc48582cb0aec89a"
        );
    }

    #[test]
    fn executable_directory_takes_priority_over_source_tree() {
        let dir = std::env::temp_dir().join(format!("lanbridge-binary-priority-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时目录失败");
        let bundled = dir.join(BUNDLED_FILE_NAME);
        std::fs::write(&bundled, b"fake-core").expect("写入临时核心失败");
        let resolved = resolve_binary_path_in(Some(&dir)).expect("应命中可执行文件同目录");
        assert_eq!(resolved, bundled, "安装目录的核心必须优先于源码目录");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn falls_back_to_source_tree_when_executable_directory_has_no_core() {
        let dir = std::env::temp_dir().join(format!("lanbridge-binary-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时目录失败");
        let resolved = resolve_binary_path_in(Some(&dir)).expect("应回退到源码目录 sidecar");
        assert!(
            resolved.ends_with(Path::new("binaries").join(SIDECAR_FILE_NAME)),
            "回退路径异常: {}",
            resolved.display()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundled_sidecar_is_ready() {
        let info = inspect_core();
        assert_eq!(
            info.status,
            MihomoCoreStatus::Ready,
            "核心未就绪: {:?}",
            info.message
        );
        assert!(info.available);
        assert_eq!(info.version.as_deref(), Some(EXPECTED_VERSION));
        assert!(info.checksum_ok);
        assert!(info.path.is_some());
    }
}
