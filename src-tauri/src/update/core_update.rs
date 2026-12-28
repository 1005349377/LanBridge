//! 核心文件替换、回滚与清理的原子步骤（P5-003）。
//!
//! 所有中间文件都与目标核心文件位于同一目录（保证重命名原子性）：
//! - 候选文件先复制为 `<target>.p5-003.new`，旧核心重命名为 `<target>.p5-003.bak`，再替换为目标文件；
//! - 任何一步失败都尽量恢复原状；替换后若完整性 / 可用性校验失败，调用 `rollback` 回滚；
//! - 更新成功后调用 `finalize` 删除备份与临时残留。

use std::fs;
use std::path::{Path, PathBuf};

fn sibling_with_suffix(target: &Path, suffix: &str) -> PathBuf {
    let mut name = target.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(suffix);
    target.with_file_name(name)
}

/// 旧核心备份路径：`<core>.p5-003.bak`。
pub fn backup_path(target: &Path) -> PathBuf {
    sibling_with_suffix(target, ".p5-003.bak")
}

/// 候选核心落位临时路径：`<core>.p5-003.new`。
pub fn staging_path(target: &Path) -> PathBuf {
    sibling_with_suffix(target, ".p5-003.new")
}

/// 将候选核心应用到目标路径：复制候选到目标同目录 → 备份旧核心 → 替换。
///
/// 失败时恢复原状（删除临时文件；若已备份则还原旧核心）并返回错误。
pub fn apply_candidate(target: &Path, candidate: &Path) -> Result<(), String> {
    let backup = backup_path(target);
    let staging = staging_path(target);
    let _ = fs::remove_file(&staging);
    let _ = fs::remove_file(&backup);

    fs::copy(candidate, &staging).map_err(|err| format!("无法写入新核心文件：{err}"))?;

    let had_old = target.exists();
    if had_old {
        if let Err(err) = fs::rename(target, &backup) {
            let _ = fs::remove_file(&staging);
            return Err(format!("无法备份原核心文件：{err}"));
        }
    }

    if let Err(err) = fs::rename(&staging, target) {
        if had_old {
            let _ = fs::remove_file(target);
            let _ = fs::rename(&backup, target);
        }
        let _ = fs::remove_file(&staging);
        return Err(format!("无法替换核心文件：{err}"));
    }

    Ok(())
}

/// 回滚：删除新核心并恢复备份；原本没有核心文件时仅删除新文件。
pub fn rollback(target: &Path) -> Result<(), String> {
    let backup = backup_path(target);
    let _ = fs::remove_file(target);
    if backup.exists() {
        fs::rename(&backup, target).map_err(|err| format!("回滚原核心文件失败：{err}"))?;
    }
    Ok(())
}

/// 更新成功：清理备份与临时残留。
pub fn finalize(target: &Path) {
    let _ = fs::remove_file(backup_path(target));
    let _ = fs::remove_file(staging_path(target));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-core-swap-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("创建临时目录失败");
        dir
    }

    #[test]
    fn apply_then_finalize_replaces_core_and_removes_backup() {
        let dir = temp_dir("finalize");
        let target = dir.join("mihomo.exe");
        let candidate = dir.join("candidate.exe");
        fs::write(&target, b"old-core").expect("写入旧核心失败");
        fs::write(&candidate, b"new-core").expect("写入候选核心失败");

        apply_candidate(&target, &candidate).expect("应用候选核心失败");
        assert_eq!(fs::read(&target).expect("读取新核心失败"), b"new-core");
        assert!(backup_path(&target).exists(), "替换后应保留旧核心备份");
        assert!(!staging_path(&target).exists(), "临时文件应已改名");
        assert!(candidate.exists(), "候选源文件由调用方清理，不应被删除");

        finalize(&target);
        assert!(!backup_path(&target).exists(), "成功后应删除备份");
        assert_eq!(fs::read(&target).expect("读取新核心失败"), b"new-core");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rollback_restores_previous_core() {
        let dir = temp_dir("rollback");
        let target = dir.join("mihomo.exe");
        let candidate = dir.join("candidate.exe");
        fs::write(&target, b"old-core").expect("写入旧核心失败");
        fs::write(&candidate, b"broken-new-core").expect("写入候选核心失败");

        apply_candidate(&target, &candidate).expect("应用候选核心失败");
        assert_eq!(fs::read(&target).expect("读取失败"), b"broken-new-core");

        rollback(&target).expect("回滚失败");
        assert_eq!(fs::read(&target).expect("读取失败"), b"old-core");
        assert!(!backup_path(&target).exists(), "回滚后备份应已恢复为目标文件");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_failure_leaves_existing_core_untouched() {
        let dir = temp_dir("missing-candidate");
        let target = dir.join("mihomo.exe");
        fs::write(&target, b"old-core").expect("写入旧核心失败");
        let missing = dir.join("does-not-exist.exe");

        assert!(apply_candidate(&target, &missing).is_err());
        assert_eq!(fs::read(&target).expect("原核心应保持完整"), b"old-core");
        assert!(!backup_path(&target).exists());
        assert!(!staging_path(&target).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
