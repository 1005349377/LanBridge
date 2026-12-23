//! 运行配置备份：`<working_dir>/backups/config-<毫秒时间戳>.yaml`，最多保留 5 份。
//!
//! - 备份文件名严格限制为 `config-<数字>.yaml`，拒绝任何路径分隔或 `..`，防止越界读取；
//! - 创建备份后自动清理除最新 5 份以外的旧备份；
//! - 列表按创建时间倒序（最新在前）。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::core::time::now_ms;
use crate::models::profile::ConfigBackupEntry;

use super::write_bytes_atomic;

/// 备份子目录名（位于 Mihomo 工作目录下）
pub const BACKUPS_DIR_NAME: &str = "backups";
/// 最多保留的备份份数
pub const MAX_BACKUPS: usize = 5;

const BACKUP_PREFIX: &str = "config-";
const BACKUP_SUFFIX: &str = ".yaml";
const MAX_TIMESTAMP_DIGITS: usize = 20;

/// 备份操作错误（文件名仅含数字与固定前后缀，可安全展示）。
#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("备份文件名无效：{0}")]
    InvalidName(String),

    #[error("未找到配置备份：{0}")]
    NotFound(String),

    #[error("配置备份读写失败：{0}")]
    Io(#[from] io::Error),
}

/// 备份目录路径
pub fn backups_dir(working_dir: &Path) -> PathBuf {
    working_dir.join(BACKUPS_DIR_NAME)
}

/// 校验备份文件名：仅允许 `config-<数字>.yaml`。
pub fn is_valid_backup_name(file_name: &str) -> bool {
    let Some(digits) = file_name
        .strip_prefix(BACKUP_PREFIX)
        .and_then(|rest| rest.strip_suffix(BACKUP_SUFFIX))
    else {
        return false;
    };
    !digits.is_empty()
        && digits.len() <= MAX_TIMESTAMP_DIGITS
        && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// 解析备份文件名中的时间戳（毫秒）；文件名无效返回 `None`。
fn parse_backup_timestamp(file_name: &str) -> Option<u64> {
    if !is_valid_backup_name(file_name) {
        return None;
    }
    file_name
        .strip_prefix(BACKUP_PREFIX)?
        .strip_suffix(BACKUP_SUFFIX)?
        .parse::<u64>()
        .ok()
}

/// 返回备份文件的绝对路径（不检查是否存在）。
pub fn backup_path(working_dir: &Path, file_name: &str) -> Result<PathBuf, BackupError> {
    if !is_valid_backup_name(file_name) {
        return Err(BackupError::InvalidName(file_name.to_string()));
    }
    Ok(backups_dir(working_dir).join(file_name))
}

/// 列出全部备份（按创建时间倒序）。目录不存在时返回空列表。
pub fn list_backups(working_dir: &Path) -> Vec<ConfigBackupEntry> {
    let dir = backups_dir(working_dir);
    let Ok(read_dir) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut entries: Vec<ConfigBackupEntry> = Vec::new();
    for item in read_dir.flatten() {
        let file_name = item.file_name().to_string_lossy().into_owned();
        let Some(created_at_ms) = parse_backup_timestamp(&file_name) else {
            continue;
        };
        let Ok(metadata) = item.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        entries.push(ConfigBackupEntry {
            file_name,
            size_bytes: metadata.len(),
            created_at_ms,
        });
    }
    entries.sort_by(|a, b| {
        b.created_at_ms
            .cmp(&a.created_at_ms)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    entries
}

/// 保存一份运行配置备份，随后清理超出上限的旧备份，返回新备份路径。
pub fn create_backup(working_dir: &Path, content: &[u8]) -> Result<PathBuf, BackupError> {
    let dir = backups_dir(working_dir);
    fs::create_dir_all(&dir)?;

    let mut timestamp = now_ms();
    let mut path = dir.join(format!("{BACKUP_PREFIX}{timestamp}{BACKUP_SUFFIX}"));
    while path.exists() {
        timestamp = timestamp.saturating_add(1);
        path = dir.join(format!("{BACKUP_PREFIX}{timestamp}{BACKUP_SUFFIX}"));
    }

    write_bytes_atomic(&path, content)?;
    prune_backups(working_dir);
    Ok(path)
}

/// 删除超出 [`MAX_BACKUPS`] 的旧备份（保留最新）。
pub fn prune_backups(working_dir: &Path) {
    let entries = list_backups(working_dir);
    if entries.len() <= MAX_BACKUPS {
        return;
    }
    let dir = backups_dir(working_dir);
    for entry in entries.into_iter().skip(MAX_BACKUPS) {
        let _ = fs::remove_file(dir.join(&entry.file_name));
    }
}

/// 读取备份文本内容（UTF-8）。
pub fn read_backup_text(working_dir: &Path, file_name: &str) -> Result<String, BackupError> {
    let path = backup_path(working_dir, file_name)?;
    if !path.is_file() {
        return Err(BackupError::NotFound(file_name.to_string()));
    }
    let bytes = fs::read(&path)?;
    String::from_utf8(bytes).map_err(|_| BackupError::InvalidName(format!("{file_name}（非 UTF-8 文本）")))
}

/// 备份条目的绝对路径（供 `mihomo -t` 直接校验）。
pub fn existing_backup_path(working_dir: &Path, file_name: &str) -> Result<PathBuf, BackupError> {
    let path = backup_path(working_dir, file_name)?;
    if !path.is_file() {
        return Err(BackupError::NotFound(file_name.to_string()));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-backup-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn validates_backup_file_names() {
        assert!(is_valid_backup_name("config-1700000000000.yaml"));
        for bad in [
            "",
            "config-.yaml",
            "config-abc.yaml",
            "config-123.yaml.bak",
            "other.yaml",
            "../config-123.yaml",
            "config-123/../x.yaml",
            "config-123456789012345678901.yaml",
        ] {
            assert!(!is_valid_backup_name(bad), "应拒绝 {bad:?}");
            assert!(matches!(
                backup_path(Path::new("C:/tmp"), bad),
                Err(BackupError::InvalidName(_))
            ));
        }
    }

    #[test]
    fn keeps_only_five_most_recent_backups_and_lists_newest_first() {
        let dir = temp_dir("prune");
        let mut created = Vec::new();
        for index in 0..7 {
            let path = create_backup(&dir, format!("content-{index}\n").as_bytes()).expect("backup");
            created.push(path);
        }

        let entries = list_backups(&dir);
        assert_eq!(entries.len(), MAX_BACKUPS);
        assert!(
            entries.windows(2).all(|pair| pair[0].created_at_ms >= pair[1].created_at_ms),
            "列表应按时间倒序"
        );

        // 最早两份已被清理，最新 5 份保留且内容正确
        assert!(!created[0].exists() && !created[1].exists());
        for (index, path) in created.iter().enumerate().skip(2) {
            assert!(path.exists(), "应保留较新的备份 {:?}", path.file_name());
            let name = path.file_name().unwrap().to_str().unwrap();
            assert_eq!(read_backup_text(&dir, name).unwrap(), format!("content-{index}\n"));
        }

        let newest = &entries[0];
        assert_eq!(newest.size_bytes, "content-6\n".len() as u64);
        assert!(newest.file_name.ends_with(".yaml"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_reports_missing_and_rejects_traversal() {
        let dir = temp_dir("read");
        assert!(list_backups(&dir).is_empty(), "空目录应返回空列表");
        assert!(matches!(
            read_backup_text(&dir, "config-123.yaml"),
            Err(BackupError::NotFound(_))
        ));
        assert!(matches!(
            existing_backup_path(&dir, "../evil.yaml"),
            Err(BackupError::InvalidName(_))
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
