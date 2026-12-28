//! 更新签名校验（Minisign，兼容 Tauri signer 密钥与 `.sig` 产物；P5-003）。
//!
//! 签名与公钥格式：
//! - 仓库内 `src-tauri/keys/updater.pubkey` 为 Minisign 标准公钥文本（两行：注释 + Base64 公钥）；
//!   私钥不入库，由发布流程离线保管；
//! - 签名文件为 Tauri signer 生成的 `.sig`（Base64 包裹的 Minisign 签名文本），
//!   同时接受标准 Minisign 四行签名文本，便于兼容其它签名工具。

use base64::Engine;
use minisign_verify::{PublicKey, Signature};

/// 项目更新公钥（Minisign 标准格式；编译期嵌入二进制）。
pub const UPDATER_PUBKEY: &str = include_str!("../../keys/updater.pubkey");

/// 解码公钥文本：支持标准 Minisign 公钥（两行）与 Tauri `.key.pub`（整文件 Base64）。
pub fn decode_public_key(text: &str) -> Result<PublicKey, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("更新公钥为空".to_string());
    }
    if trimmed.starts_with("untrusted comment:") {
        return PublicKey::decode(trimmed).map_err(|_| "更新公钥格式无效".to_string());
    }
    // Tauri `.key.pub`：Base64(Minisign 公钥文本)
    let decoded = decode_base64_text(trimmed)?;
    let decoded = decoded.trim();
    if decoded.contains('\n') {
        PublicKey::decode(decoded).map_err(|_| "更新公钥格式无效".to_string())
    } else {
        PublicKey::from_base64(decoded).map_err(|_| "更新公钥格式无效".to_string())
    }
}

fn decode_base64_text(text: &str) -> Result<String, String> {
    let cleaned: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned)
        .map_err(|_| "签名内容不是有效的 Base64".to_string())?;
    String::from_utf8(bytes).map_err(|_| "签名内容不是有效的 UTF-8 文本".to_string())
}

/// 解码签名文本：支持 Tauri `.sig`（Base64 包裹）与标准 Minisign 签名文本。
pub fn decode_signature(text: &str) -> Result<Signature, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("签名为空".to_string());
    }
    if trimmed.starts_with("untrusted comment:") {
        return Signature::decode(trimmed).map_err(|_| "签名格式无效".to_string());
    }
    let decoded = decode_base64_text(trimmed)?;
    Signature::decode(decoded.trim()).map_err(|_| "签名格式无效".to_string())
}

/// 使用给定公钥验证数据签名；`Ok(())` 表示签名有效。
pub fn verify_bytes(pubkey_text: &str, data: &[u8], signature_text: &str) -> Result<(), String> {
    let public_key = decode_public_key(pubkey_text)?;
    let signature = decode_signature(signature_text)?;
    public_key
        .verify(data, &signature, false)
        .map_err(|_| "签名校验失败".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_PUBKEY: &str = include_str!("../../tests/fixtures/update/test.pubkey");
    const FIXTURE_MANIFEST: &[u8] = include_bytes!("../../tests/fixtures/update/manifest.json");
    const FIXTURE_MANIFEST_SIG: &str =
        include_str!("../../tests/fixtures/update/manifest.json.sig");
    const FIXTURE_PAYLOAD: &[u8] = include_bytes!("../../tests/fixtures/update/payload.bin");
    const FIXTURE_PAYLOAD_SIG: &str = include_str!("../../tests/fixtures/update/payload.bin.sig");

    #[test]
    fn embedded_updater_pubkey_decodes() {
        // 仅验证公钥格式有效（对应私钥不在仓库内）
        let key = decode_public_key(UPDATER_PUBKEY).expect("内置更新公钥应可解码");
        let _ = key;
    }

    #[test]
    fn verifies_signed_manifest_fixture() {
        verify_bytes(TEST_PUBKEY, FIXTURE_MANIFEST, FIXTURE_MANIFEST_SIG)
            .expect("签名夹具应通过校验");
    }

    #[test]
    fn rejects_tampered_manifest() {
        let mut tampered = FIXTURE_MANIFEST.to_vec();
        tampered.extend_from_slice(b" ");
        assert!(
            verify_bytes(TEST_PUBKEY, &tampered, FIXTURE_MANIFEST_SIG).is_err(),
            "篡改后的清单必须被拒绝"
        );
        // 错误公钥同样必须失败
        let other = decode_public_key(UPDATER_PUBKEY).expect("内置公钥可解码");
        let signature = decode_signature(FIXTURE_MANIFEST_SIG).expect("签名可解码");
        assert!(other.verify(FIXTURE_MANIFEST, &signature, false).is_err());
    }

    #[test]
    fn verifies_signed_payload_fixture() {
        verify_bytes(TEST_PUBKEY, FIXTURE_PAYLOAD, FIXTURE_PAYLOAD_SIG)
            .expect("签名载荷应通过校验");
        let mut payload = FIXTURE_PAYLOAD.to_vec();
        payload[0] ^= 0xff;
        assert!(verify_bytes(TEST_PUBKEY, &payload, FIXTURE_PAYLOAD_SIG).is_err());
    }

    #[test]
    fn rejects_malformed_signature_text() {
        assert!(decode_signature("").is_err());
        assert!(decode_signature("!!!not-base64!!!").is_err());
        let empty = base64::engine::general_purpose::STANDARD.encode("");
        assert!(decode_signature(&empty).is_err());
        assert!(verify_bytes("", FIXTURE_PAYLOAD, FIXTURE_PAYLOAD_SIG).is_err());
    }
}
