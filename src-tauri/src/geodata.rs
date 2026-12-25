//! 内置 GeoIP / GeoSite 数据（修复 I-015）。
//!
//! 订阅配置常包含 `GEOIP` / `GEOSITE` 规则，或启用 DNS `fallback-filter.geoip`。Mihomo 在
//! `-t` 校验与启动时若工作目录缺少 geodata，会尝试联网从 GitHub 下载（离线 / 网络受限时
//! 约 20 秒后失败，并可能在目录中留下不完整的 `geoip.metadb`）。
//!
//! 本模块把随应用构建的官方 MetaCubeX `meta-rules-dat` 数据（`geoip.metadb`、`geosite.dat`）
//! 编译进二进制，并在校验与启动核心前按需写入 Mihomo 工作目录，使含 `GEOIP` / `GEOSITE`
//! 的配置无需联网即可通过 `mihomo -t` 并正常启动。工作目录中已存在且大小一致的文件不会重写
//! （异常退出 / 超时中止时留下的不完整文件会因大小不一致而被覆盖修复）。

use std::fs;
use std::io;
use std::path::Path;

/// GeoIP 数据库文件名（Mihomo 默认 geodata 模式下使用）
pub const GEOIP_METADB_FILE: &str = "geoip.metadb";
/// GeoSite 数据库文件名
pub const GEOSITE_DAT_FILE: &str = "geosite.dat";

/// 内置 GeoIP 数据库（`MetaCubeX/meta-rules-dat` release 分支）
const GEOIP_METADB: &[u8] = include_bytes!("../resources/geodata/geoip.metadb");
/// 内置 GeoSite 数据库（`MetaCubeX/meta-rules-dat` release 分支）
const GEOSITE_DAT: &[u8] = include_bytes!("../resources/geodata/geosite.dat");

/// 内置 geodata 准备失败原因。
#[derive(Debug)]
pub enum GeodataError {
    CreateDir(io::Error),
    Write { file: &'static str, source: io::Error },
}

impl std::fmt::Display for GeodataError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CreateDir(err) => write!(
                formatter,
                "无法创建工作目录（{}）：{err}",
                crate::mihomo::config::WORKING_DIR_NAME
            ),
            Self::Write { file, source } => write!(formatter, "写入 {file} 失败：{source}"),
        }
    }
}

impl std::error::Error for GeodataError {}

/// 内置文件描述：`(文件名, 字节内容)`。
fn bundled_files() -> [(&'static str, &'static [u8]); 2] {
    [
        (GEOIP_METADB_FILE, GEOIP_METADB),
        (GEOSITE_DAT_FILE, GEOSITE_DAT),
    ]
}

/// 内置 geodata 文件与大小（供诊断 / 测试）。
#[cfg(test)]
pub fn bundled_summary() -> Vec<(&'static str, usize)> {
    bundled_files()
        .into_iter()
        .map(|(name, bytes)| (name, bytes.len()))
        .collect()
}

/// 确保工作目录存在并包含与内置版本一致的 `geoip.metadb` / `geosite.dat`。
///
/// - 目标文件存在且大小与内置文件一致时跳过（幂等，不反复写盘）；
/// - 缺失或大小不一致（例如上次启动 / 校验被中止留下的不完整下载）时原子覆盖；
/// - 失败返回可读错误（不包含敏感信息）。
pub fn ensure_installed(working_dir: &Path) -> Result<(), GeodataError> {
    fs::create_dir_all(working_dir).map_err(GeodataError::CreateDir)?;
    for (file, bytes) in bundled_files() {
        let path = working_dir.join(file);
        if is_current(&path, bytes) {
            continue;
        }
        crate::profiles::write_bytes_atomic(&path, bytes)
            .map_err(|source| GeodataError::Write { file, source })?;
    }
    Ok(())
}

fn is_current(path: &Path, bytes: &[u8]) -> bool {
    match fs::metadata(path) {
        Ok(metadata) => metadata.is_file() && metadata.len() == bytes.len() as u64,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-geodata-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn bundled_data_is_present_and_non_trivial() {
        let summary = bundled_summary();
        assert_eq!(summary.len(), 2);
        for (name, size) in summary {
            assert!(name.ends_with(".metadb") || name.ends_with(".dat"));
            assert!(size > 1_000_000, "内置 {name} 大小异常：{size}");
        }
    }

    #[test]
    fn ensure_installed_writes_and_repairs_truncated_files() {
        let dir = temp_dir("install");
        ensure_installed(&dir).expect("install geodata");

        for (file, bytes) in bundled_files() {
            let path = dir.join(file);
            let metadata = fs::metadata(&path).expect("installed file");
            assert_eq!(metadata.len(), bytes.len() as u64);
            assert_eq!(
                fs::read(&path).expect("read installed").len(),
                bytes.len(),
                "{file} 内容长度应一致"
            );
        }

        // 模拟上次下载被中止留下的不完整文件：应被完整内容覆盖
        let truncated = dir.join(GEOIP_METADB_FILE);
        fs::write(&truncated, b"partial").expect("truncate");
        ensure_installed(&dir).expect("repair geodata");
        assert_eq!(
            fs::metadata(&truncated).expect("repaired").len(),
            GEOIP_METADB.len() as u64
        );

        // 再次调用保持幂等（不改变文件内容）
        let before = fs::read(&truncated).expect("read before");
        ensure_installed(&dir).expect("idempotent");
        assert_eq!(fs::read(&truncated).expect("read after"), before);

        let _ = fs::remove_dir_all(&dir);
    }
}
