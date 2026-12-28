//! 更新清单解析、地址校验与版本比较（P5-003）。
//!
//! 更新清单（`latest.json`）由发布方使用 Tauri signer 私钥签名（`latest.json.sig`）。
//! 应用仅使用「签名校验通过」的清单内容；清单中声明安装包 / 核心的下载地址与 SHA-256，
//! 下载完成后仍会再次校验哈希与签名（见 `update::mod` 与 `update::verify`）。

use std::collections::BTreeMap;
use std::time::Duration;

use reqwest::redirect::Policy;
use reqwest::Url;
use serde::Deserialize;

/// 当前平台在清单 `platforms` 中的键名。
pub const PLATFORM_KEY: &str = "windows-x86_64";
/// 清单签名地址后缀（清单地址后追加 `.sig`）。
pub const SIGNATURE_SUFFIX: &str = ".sig";
/// 最大重定向次数。
const MAX_REDIRECTS: usize = 5;
/// 连接超时（秒）。
const CONNECT_TIMEOUT_SECS: u64 = 15;

/// 更新清单根结构。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateManifest {
    /// 发布版本号（如 `0.1.1`）
    pub version: String,
    /// 版本说明（纯文本，可选）
    #[serde(default)]
    pub notes: Option<String>,
    /// 发布时间（ISO 8601 字符串，可选）
    #[serde(default)]
    pub pub_date: Option<String>,
    /// 各平台安装包信息
    #[serde(default)]
    pub platforms: BTreeMap<String, PlatformAsset>,
    /// 核心更新信息（可选）
    #[serde(default)]
    pub core: Option<CoreRelease>,
}

/// 单个平台的应用安装包信息。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformAsset {
    /// 安装包下载地址（HTTPS；本机回环地址允许 HTTP）
    pub url: String,
    /// 安装包 Minisign 签名（Tauri signer `.sig` 文件内容或标准 minisign 签名文本）
    pub signature: String,
    /// 安装包 SHA-256（必填，十六进制）
    #[serde(default)]
    pub sha256: Option<String>,
    /// 安装包字节数（可选；提供时下载后严格比对）
    #[serde(default)]
    pub size: Option<u64>,
}

/// 核心更新信息。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreRelease {
    /// 目标核心版本（如 `v1.19.36`）
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    /// 镜像地址列表（按顺序回退尝试）
    #[serde(default)]
    pub urls: Vec<String>,
    /// 核心文件 SHA-256（必填）
    pub sha256: String,
    /// 核心文件字节数（可选；提供时下载后严格比对）
    #[serde(default)]
    pub size: Option<u64>,
}

impl UpdateManifest {
    /// 返回 Windows x64 平台安装包信息并校验必要字段。
    pub fn windows_asset(&self) -> Result<&PlatformAsset, String> {
        let asset = self
            .platforms
            .get(PLATFORM_KEY)
            .ok_or_else(|| format!("更新清单缺少 {PLATFORM_KEY} 平台安装包信息"))?;
        if asset.url.trim().is_empty() {
            return Err("更新清单中的安装包地址为空".to_string());
        }
        if asset.signature.trim().is_empty() {
            return Err("更新清单中的安装包缺少签名".to_string());
        }
        match asset.sha256.as_deref() {
            Some(sha) if is_sha256_hex(sha) => {}
            Some(_) => return Err("更新清单中的安装包 SHA-256 格式无效".to_string()),
            None => return Err("更新清单中的安装包缺少 SHA-256".to_string()),
        }
        if asset.size == Some(0) {
            return Err("更新清单中的安装包大小无效".to_string());
        }
        Ok(asset)
    }
}

impl CoreRelease {
    /// 校验核心更新字段（版本号、哈希、镜像列表）。
    pub fn validate(&self) -> Result<(), String> {
        if self.version.trim().is_empty() || self.version.chars().any(char::is_whitespace) {
            return Err("核心版本号无效".to_string());
        }
        if !is_safe_version_text(&self.version) {
            return Err("核心版本号包含不支持的字符或过长".to_string());
        }
        if !is_sha256_hex(&self.sha256) {
            return Err("核心更新 SHA-256 格式无效".to_string());
        }
        if self.urls.is_empty() {
            return Err("核心更新未提供任何下载地址".to_string());
        }
        if self.urls.iter().any(|url| url.trim().is_empty()) {
            return Err("核心更新下载地址存在空项".to_string());
        }
        if self.size == Some(0) {
            return Err("核心更新大小无效".to_string());
        }
        Ok(())
    }
}

/// 是否为 64 位十六进制 SHA-256 文本。
pub fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// 解析更新清单 JSON（不验证签名；调用方必须先完成签名校验）。
pub fn parse_manifest(raw: &[u8]) -> Result<UpdateManifest, String> {
    let manifest: UpdateManifest =
        serde_json::from_slice(raw).map_err(|err| format!("JSON 解析失败：{err}"))?;
    validate_version_string(&manifest.version)?;
    Ok(manifest)
}

/// 版本号文本白名单：仅允许 ASCII 字母、数字与 `.` / `-` / `+`，长度不超过 64。
///
/// 版本号会被用于更新暂存文件名与界面展示，白名单可避免清单中的异常字符（如路径分隔符）
/// 出现在本地路径中（纵深防御；清单本身已由 Minisign 签名校验）。
pub fn is_safe_version_text(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 64
        && trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+'))
}

/// 清单版本号必须是 `数字[.数字]*` 形式（允许可选的 `v` 前缀），且只能包含白名单字符。
fn validate_version_string(version: &str) -> Result<(), String> {
    let trimmed = version.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err("版本号为空或包含空白".to_string());
    }
    if !is_safe_version_text(trimmed) {
        return Err(format!("版本号包含不支持的字符或过长：{trimmed}"));
    }
    if parse_version(trimmed).is_none() {
        return Err(format!("版本号无法解析：{trimmed}"));
    }
    Ok(())
}

/// 解析 `major.minor.patch` 形式版本号（允许 `v` 前缀与 `-pre` / `+build` 后缀，后缀不参与比较）。
pub fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 候选版本是否高于当前版本；任一无法解析或相同 / 更低均返回 `false`（不提供降级）。
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

/// 是否为本机回环主机（仅这些主机允许使用 HTTP 更新地址，便于本地验收）。
pub fn is_loopback_host(url: &Url) -> bool {
    matches!(
        url.host_str(),
        Some("localhost") | Some("127.0.0.1") | Some("::1") | Some("[::1]")
    )
}

/// 校验可下载地址：允许 HTTPS 与本机回环 HTTP，拒绝其它协议 / 非回环 HTTP。
pub fn validate_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("更新地址为空".to_string());
    }
    let url = Url::parse(trimmed).map_err(|_| "更新地址格式无效".to_string())?;
    match url.scheme() {
        "https" => {}
        "http" if is_loopback_host(&url) => {}
        "http" => {
            return Err("更新地址必须使用 HTTPS（仅本机回环地址允许 HTTP）".to_string());
        }
        _ => return Err("更新地址仅支持 HTTPS".to_string()),
    }
    if url.host_str().map(str::is_empty).unwrap_or(true) {
        return Err("更新地址缺少主机名".to_string());
    }
    Ok(url)
}

/// 由清单地址推导签名地址：同路径追加 `.sig`，丢弃查询串。
pub fn signature_url(manifest_url: &Url) -> Result<Url, String> {
    let mut url = manifest_url.clone();
    let path = format!("{}{}", url.path(), SIGNATURE_SUFFIX);
    url.set_path(&path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// 从安装包地址推导安全的本地文件名；地址或文件名不合法时回退到约定文件名。
pub fn asset_file_name(raw_url: &str, version: &str) -> String {
    let candidate = Url::parse(raw_url.trim())
        .ok()
        .and_then(|url| url.path_segments().and_then(|mut segments| segments.next_back()).map(str::to_string))
        .unwrap_or_default();
    let candidate = candidate.as_str();
    let valid = !candidate.is_empty()
        && candidate.len() <= 120
        && !candidate.starts_with('.')
        && candidate
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if valid {
        candidate.to_string()
    } else {
        format!("LanBridge_{version}_x64-setup.exe")
    }
}

/// 校验更新重定向目标：仅允许 HTTPS，或本机回环 HTTP（便于自建 / 测试）；
/// 其它情况（HTTPS → 远程 HTTP 降级、file / ftp 等协议）一律拒绝（P5-006）。
pub fn validate_redirect_target(url: &Url) -> Result<(), String> {
    match url.scheme() {
        "https" => Ok(()),
        "http" if is_loopback_host(url) => Ok(()),
        "http" => Err("更新地址重定向到非 HTTPS 地址，已拒绝".to_string()),
        _ => Err("更新地址重定向到不支持的协议，已拒绝".to_string()),
    }
}

/// 更新请求重定向策略：最多 [`MAX_REDIRECTS`] 次，且每次重定向目标必须通过
/// [`validate_redirect_target`]（防止清单 / 安装包下载被重定向降级为明文 HTTP）。
fn redirect_policy() -> Policy {
    Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("重定向次数超过上限");
        }
        if let Err(message) = validate_redirect_target(attempt.url()) {
            return attempt.error(message);
        }
        attempt.follow()
    })
}

/// 构造更新请求客户端：限制重定向与超时；本机回环地址强制直连（绕过系统 / 环境代理），
/// 其它地址沿用系统代理设置，不关闭证书校验。
pub fn build_client(url: &Url, total_timeout: Duration) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .redirect(redirect_policy())
        .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
        .timeout(total_timeout)
        .user_agent(format!("LanBridge/{}", env!("CARGO_PKG_VERSION")));
    if is_loopback_host(url) {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|_| "无法创建更新下载客户端".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> Result<UpdateManifest, String> {
        parse_manifest(raw.as_bytes())
    }

    #[test]
    fn parses_manifest_with_platform_and_core() {
        let raw = r#"{
            "version": "0.1.1",
            "notes": "测试更新",
            "pubDate": "2026-12-28T12:00:00Z",
            "platforms": {
                "windows-x86_64": {
                    "url": "https://example.com/LanBridge_0.1.1_x64-setup.exe",
                    "signature": "c2ln",
                    "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "size": 123
                }
            },
            "core": {
                "version": "v1.19.36",
                "urls": ["https://example.com/core.exe", "https://mirror.example.com/core.exe"],
                "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
            }
        }"#;
        let manifest = parse(raw).expect("应解析成功");
        assert_eq!(manifest.version, "0.1.1");
        assert_eq!(manifest.notes.as_deref(), Some("测试更新"));
        let asset = manifest.windows_asset().expect("平台信息有效");
        assert_eq!(asset.size, Some(123));
        let core = manifest.core.as_ref().expect("应包含核心更新");
        core.validate().expect("核心信息有效");
        assert_eq!(core.urls.len(), 2);
    }

    #[test]
    fn rejects_invalid_manifest_fields() {
        assert!(parse("not-json").is_err());
        assert!(parse(r#"{"version":"","platforms":{}}"#).is_err());
        assert!(parse(r#"{"version":"0.1.x","platforms":{}}"#).is_err());

        let manifest = parse(r#"{"version":"0.1.1","platforms":{}}"#).expect("解析成功");
        assert!(manifest.windows_asset().is_err(), "缺少平台安装包应报错");

        let missing_sha = parse(
            r#"{"version":"0.1.1","platforms":{"windows-x86_64":{"url":"https://e/x.exe","signature":"sig"}}}"#,
        )
        .expect("解析成功");
        assert!(missing_sha.windows_asset().is_err(), "缺少 SHA-256 应报错");

        let bad_core = CoreRelease {
            version: "v1".into(),
            notes: None,
            urls: vec![],
            sha256: "c".repeat(64),
            size: None,
        };
        assert!(bad_core.validate().is_err(), "核心缺少镜像应报错");
    }

    #[test]
    fn version_comparison_never_offers_downgrade() {
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("0.1.1-rc.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
        assert_eq!(parse_version("v1.19.35"), Some((1, 19, 35)));
        assert_eq!(parse_version("0.1"), Some((0, 1, 0)));
    }

    #[test]
    fn endpoint_requires_https_except_loopback() {
        assert!(validate_url("https://example.com/latest.json").is_ok());
        assert!(validate_url("http://127.0.0.1:18080/latest.json").is_ok());
        assert!(validate_url("http://localhost:18080/latest.json").is_ok());
        assert!(validate_url("http://[::1]:18080/latest.json").is_ok());

        let remote_http = validate_url("http://example.com/latest.json").unwrap_err();
        assert!(remote_http.contains("HTTPS"), "应明确提示 HTTPS：{remote_http}");
        assert!(validate_url("ftp://example.com/latest.json").is_err());
        assert!(validate_url("file:///C:/latest.json").is_err());
        assert!(validate_url("").is_err());
        assert!(validate_url("not a url").is_err());
    }

    #[test]
    fn signature_url_appends_suffix_and_drops_query() {
        let url = validate_url("https://example.com/releases/latest.json?token=abc").expect("URL");
        let sig = signature_url(&url).expect("签名地址");
        assert_eq!(sig.as_str(), "https://example.com/releases/latest.json.sig");
    }

    #[test]
    fn asset_file_name_is_sanitized() {
        assert_eq!(
            asset_file_name("https://example.com/dl/LanBridge_0.1.1_x64-setup.exe?x=1", "0.1.1"),
            "LanBridge_0.1.1_x64-setup.exe"
        );
        assert_eq!(
            asset_file_name("https://example.com/dl/%2e%2e", "0.1.1"),
            "LanBridge_0.1.1_x64-setup.exe"
        );
        assert_eq!(
            asset_file_name("not a url", "0.1.1"),
            "LanBridge_0.1.1_x64-setup.exe"
        );
    }

    #[test]
    fn loopback_client_ignores_system_proxy() {
        // 仅验证客户端可构造；回环地址使用 no_proxy 分支
        let url = validate_url("http://127.0.0.1:9/latest.json").unwrap();
        assert!(build_client(&url, Duration::from_secs(5)).is_ok());
        let remote = validate_url("https://example.com/latest.json").unwrap();
        assert!(build_client(&remote, Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn rejects_version_tokens_with_path_or_unusual_characters() {
        // 正常版本号（含 v 前缀、预发布 / 构建后缀）仍可解析
        let ok = parse(
            r#"{"version":"v0.1.1-rc.1+build.7","platforms":{}}"#,
        )
        .expect("合法版本号应解析成功");
        assert_eq!(ok.version, "v0.1.1-rc.1+build.7");

        // 路径分隔符 / 冒号 / 空格 / 过长版本号必须被拒绝（避免进入暂存文件名）
        for bad in [
            "0.1.1-../../evil",
            "0.1.1\\\\..\\\\evil",
            "0.1.1:stream",
            "0.1.1 beta",
            &format!("0.1.1-{}", "a".repeat(80)),
        ] {
            let raw = format!(r#"{{"version":"{bad}","platforms":{{}}}}"#);
            assert!(
                parse(&raw).is_err(),
                "异常版本号应被拒绝：{bad}"
            );
        }

        // 核心版本号同样走白名单
        let core = CoreRelease {
            version: "v1.19.36/../x".into(),
            notes: None,
            urls: vec!["https://example.com/core.exe".into()],
            sha256: "c".repeat(64),
            size: None,
        };
        assert!(core.validate().is_err(), "异常核心版本号应被拒绝");
    }

    #[test]
    fn redirect_targets_must_stay_https_or_loopback() {
        assert!(validate_redirect_target(&Url::parse("https://github.com/x").unwrap()).is_ok());
        assert!(validate_redirect_target(&Url::parse("https://release-assets.example/x").unwrap()).is_ok());
        assert!(validate_redirect_target(&Url::parse("http://127.0.0.1:18080/x").unwrap()).is_ok());
        assert!(validate_redirect_target(&Url::parse("http://localhost:18080/x").unwrap()).is_ok());
        assert!(validate_redirect_target(&Url::parse("http://[::1]:18080/x").unwrap()).is_ok());

        let downgrade = validate_redirect_target(&Url::parse("http://example.com/x").unwrap()).unwrap_err();
        assert!(downgrade.contains("HTTPS"), "应说明拒绝原因：{downgrade}");
        assert!(validate_redirect_target(&Url::parse("ftp://example.com/x").unwrap()).is_err());
        assert!(validate_redirect_target(&Url::parse("file:///C:/x.exe").unwrap()).is_err());
        assert!(validate_redirect_target(&Url::parse("http://127.0.0.1.evil.com/x").unwrap()).is_err());
    }
}
