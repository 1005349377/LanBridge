//! Windows DPAPI 凭据保存（当前用户范围，禁止 UI 提示）。
//!
//! 约定（P2-002，见 `.agent/decisions.md` D-024、`.agent/issues.md` I-013）：
//! - 密文文件：`<app_data_dir>/secrets/<引用名>.bin`，由 `CryptProtectData` 以当前 Windows 用户
//!   范围加密，仅同一用户可解密；禁止弹出任何系统 UI（`CRYPTPROTECT_UI_FORBIDDEN`）；
//! - 引用名只允许字母、数字、下划线、连字符（1–64 字符），数据库仅存引用名（`credential_ref`），
//!   不存明文凭据；
//! - 明文长度上限 [`MAX_SECRET_BYTES`]；密文文件尺寸上限 [`MAX_CIPHERTEXT_BYTES`]；
//! - 任何错误信息不包含明文或密文内容。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 存放密文文件的子目录名（位于应用数据目录下）
pub const SECRETS_DIR_NAME: &str = "secrets";
/// 明文凭据最大字节数
pub const MAX_SECRET_BYTES: usize = 8 * 1024;
/// 密文文件最大字节数（DPAPI 头部开销远小于该值）
const MAX_CIPHERTEXT_BYTES: usize = 64 * 1024;
/// 引用名最大字符数
const MAX_REFERENCE_CHARS: usize = 64;

/// 凭据存取错误（不包含明文内容）。
#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
    #[error("凭据引用名无效（仅允许字母、数字、下划线与连字符，最长 {max} 个字符）")]
    InvalidReference { max: usize },

    #[error("凭据内容为空或超过上限（最大 {MAX_SECRET_BYTES} 字节）")]
    ContentSize,

    #[error("凭据文件读写失败：{0}")]
    Io(#[from] io::Error),

    #[error("DPAPI 加密失败（Windows 错误码 {0}）")]
    ProtectFailed(u32),

    #[error("DPAPI 解密失败（数据损坏或不属于当前 Windows 用户）")]
    UnprotectFailed,

    #[error("凭据文件内容无效")]
    InvalidFile,

    #[cfg(not(windows))]
    #[error("当前平台不支持 DPAPI 凭据保存")]
    UnsupportedPlatform,
}

/// 校验凭据引用名：非空、仅 `[A-Za-z0-9_-]`、长度不超过上限。
pub fn validate_reference(reference: &str) -> Result<(), CredentialError> {
    let valid_len = !reference.is_empty() && reference.len() <= MAX_REFERENCE_CHARS;
    let valid_chars = reference
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if valid_len && valid_chars {
        Ok(())
    } else {
        Err(CredentialError::InvalidReference {
            max: MAX_REFERENCE_CHARS,
        })
    }
}

/// 计算引用名对应的密文文件路径（不创建文件）。
pub fn secret_path(app_data_dir: &Path, reference: &str) -> Result<PathBuf, CredentialError> {
    validate_reference(reference)?;
    Ok(app_data_dir
        .join(SECRETS_DIR_NAME)
        .join(format!("{reference}.bin")))
}

/// 判断引用名对应的密文文件是否存在（引用名无效时返回 false）。
#[allow(dead_code)] // 供后续凭据管理界面 / 清理逻辑复用
pub fn exists(app_data_dir: &Path, reference: &str) -> bool {
    secret_path(app_data_dir, reference)
        .map(|path| path.is_file())
        .unwrap_or(false)
}

/// 将明文凭据用 DPAPI 加密后原子写入 `<app_data_dir>/secrets/<reference>.bin`。
pub fn protect_to_file(
    app_data_dir: &Path,
    reference: &str,
    plaintext: &[u8],
) -> Result<(), CredentialError> {
    if plaintext.is_empty() || plaintext.len() > MAX_SECRET_BYTES {
        return Err(CredentialError::ContentSize);
    }
    let path = secret_path(app_data_dir, reference)?;
    let ciphertext = dpapi_protect(plaintext)?;
    write_atomic(&path, &ciphertext)?;
    Ok(())
}

/// 读取并解密 `<app_data_dir>/secrets/<reference>.bin`，返回明文字节。
pub fn unprotect_from_file(app_data_dir: &Path, reference: &str) -> Result<Vec<u8>, CredentialError> {
    let path = secret_path(app_data_dir, reference)?;
    let ciphertext = fs::read(&path)?;
    if ciphertext.is_empty() || ciphertext.len() > MAX_CIPHERTEXT_BYTES {
        return Err(CredentialError::InvalidFile);
    }
    let plaintext = dpapi_unprotect(&ciphertext)?;
    if plaintext.is_empty() || plaintext.len() > MAX_SECRET_BYTES {
        return Err(CredentialError::InvalidFile);
    }
    Ok(plaintext)
}

/// 删除引用名对应的密文文件；文件不存在视为成功。
pub fn remove(app_data_dir: &Path, reference: &str) -> Result<(), CredentialError> {
    let path = secret_path(app_data_dir, reference)?;
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(CredentialError::Io(err)),
    }
}

/// 原子写入：先写同目录临时文件，再 rename 替换目标。
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("bin.tmp");
    fs::write(&tmp, bytes)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

#[cfg(windows)]
fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, CredentialError> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let len = u32::try_from(plaintext.len()).map_err(|_| CredentialError::ContentSize)?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: 输入切片在调用期间有效；output 由 DPAPI 分配，调用后用 LocalFree 释放。
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(CredentialError::ProtectFailed(last_os_error()));
    }
    let result = blob_to_vec(&output);
    // SAFETY: output.pbData 为 DPAPI 分配的内存（或为空）。
    unsafe {
        if !output.pbData.is_null() {
            LocalFree(output.pbData as _);
        }
    }
    result.ok_or(CredentialError::ProtectFailed(0))
}

#[cfg(windows)]
fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, CredentialError> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let len = u32::try_from(ciphertext.len()).map_err(|_| CredentialError::InvalidFile)?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: 输入切片在调用期间有效；output 由 DPAPI 分配，调用后用 LocalFree 释放。
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(CredentialError::UnprotectFailed);
    }
    let result = blob_to_vec(&output);
    // SAFETY: output.pbData 为 DPAPI 分配的内存（或为空）。
    unsafe {
        if !output.pbData.is_null() {
            LocalFree(output.pbData as _);
        }
    }
    result.ok_or(CredentialError::UnprotectFailed)
}

#[cfg(windows)]
fn blob_to_vec(blob: &windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB) -> Option<Vec<u8>> {
    if blob.pbData.is_null() || blob.cbData == 0 {
        return None;
    }
    // SAFETY: 调用方保证 pbData 指向 cbData 字节的有效内存。
    Some(unsafe { std::slice::from_raw_parts(blob.pbData, blob.cbData as usize) }.to_vec())
}

#[cfg(windows)]
fn last_os_error() -> u32 {
    std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(0) as u32
}

#[cfg(not(windows))]
fn dpapi_protect(_plaintext: &[u8]) -> Result<Vec<u8>, CredentialError> {
    Err(CredentialError::UnsupportedPlatform)
}

#[cfg(not(windows))]
fn dpapi_unprotect(_ciphertext: &[u8]) -> Result<Vec<u8>, CredentialError> {
    Err(CredentialError::UnsupportedPlatform)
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
            "lanbridge-cred-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn protects_and_unprotects_round_trip_without_plaintext_on_disk() {
        let dir = temp_dir("roundtrip");
        let secret = b"https://sub.example.com/api/v1/subscribe?token=super-secret-token-123";

        protect_to_file(&dir, "profile-abc", secret).expect("protect");
        let path = secret_path(&dir, "profile-abc").expect("path");
        assert!(path.is_file());
        let raw = fs::read(&path).expect("read ciphertext");
        assert_ne!(raw, secret, "密文不得与明文相同");
        let raw_text = String::from_utf8_lossy(&raw);
        assert!(!raw_text.contains("super-secret-token-123"));
        assert!(!raw_text.contains("sub.example.com"));
        assert!(exists(&dir, "profile-abc"));

        let plain = unprotect_from_file(&dir, "profile-abc").expect("unprotect");
        assert_eq!(plain, secret);

        // 再次写入覆盖旧密文
        protect_to_file(&dir, "profile-abc", b"new value").expect("re-protect");
        assert_eq!(unprotect_from_file(&dir, "profile-abc").unwrap(), b"new value");

        remove(&dir, "profile-abc").expect("remove");
        assert!(!exists(&dir, "profile-abc"));
        assert!(remove(&dir, "profile-abc").is_ok(), "重复删除应幂等");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_references_and_sizes() {
        let dir = temp_dir("validate");
        for bad in ["", "a/b", "..", "has space", &"x".repeat(65)] {
            assert!(
                matches!(
                    protect_to_file(&dir, bad, b"secret"),
                    Err(CredentialError::InvalidReference { .. })
                ),
                "应拒绝无效引用名 {bad:?}"
            );
        }
        assert!(matches!(
            protect_to_file(&dir, "ok-ref", b""),
            Err(CredentialError::ContentSize)
        ));
        let too_long = vec![b'x'; MAX_SECRET_BYTES + 1];
        assert!(matches!(
            protect_to_file(&dir, "ok-ref", &too_long),
            Err(CredentialError::ContentSize)
        ));

        let boundary = vec![b'x'; MAX_SECRET_BYTES];
        protect_to_file(&dir, "ok-ref", &boundary).expect("boundary size allowed");
        assert_eq!(unprotect_from_file(&dir, "ok-ref").unwrap().len(), MAX_SECRET_BYTES);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fails_readably_for_missing_or_corrupt_ciphertext() {
        let dir = temp_dir("corrupt");
        assert!(matches!(
            unprotect_from_file(&dir, "missing"),
            Err(CredentialError::Io(_))
        ));

        let path = secret_path(&dir, "corrupt").unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"not a dpapi blob").unwrap();
        assert!(matches!(
            unprotect_from_file(&dir, "corrupt"),
            Err(CredentialError::UnprotectFailed) | Err(CredentialError::InvalidFile)
        ));

        fs::write(&path, b"").unwrap();
        assert!(matches!(
            unprotect_from_file(&dir, "corrupt"),
            Err(CredentialError::InvalidFile)
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
