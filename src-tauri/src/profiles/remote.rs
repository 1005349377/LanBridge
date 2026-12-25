//! 远程订阅下载（P2-002，2026-12-25 增强）。
//!
//! 约束：
//! - 仅允许 `http://` / `https://` 且必须包含主机名；拒绝空白 / 控制字符，长度上限 [`MAX_URL_CHARS`]；
//! - 下载大小上限：[`MAX_SUBSCRIPTION_BYTES`]，先检查 `Content-Length`，再流式累计计数
//!   （gzip / deflate 响应在解压时同样限制解压后大小）；
//! - 重定向次数上限 [`MAX_REDIRECTS`]，连接 / 总超时见 [`CONNECT_TIMEOUT`] / [`TOTAL_TIMEOUT`]；
//! - 非 2xx 状态返回带原因说明的可读错误且不保存任何内容；
//! - 错误信息不包含完整 URL、查询参数或凭据（`reqwest::Error::without_url` + 脱敏）；
//! - 先用默认客户端（读取系统代理 / 环境代理，用户常需经现有代理拉取订阅；请求头声明可接受 gzip /
//!   deflate 并手动限制解压大小），仅当网络连接阶段失败（代理不可用 / 连接超时）时用直连客户端重试
//!   一次，避免系统代理残留或指向不可用地址时完全无法导入；不关闭 TLS 证书校验；
//! - User-Agent 附带 `clash.meta; mihomo` 兼容标识，让按 UA 区分输出格式的订阅服务返回 Clash YAML。

use std::fmt;
use std::io::{Cursor, Read};
use std::time::Duration;

use base64::Engine as _;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use reqwest::header::{ACCEPT, ACCEPT_ENCODING, CONTENT_ENCODING};
use reqwest::redirect::Policy;
use reqwest::Client;

use crate::security::redact;

/// 订阅 URL 最大字符数
pub const MAX_URL_CHARS: usize = 2048;
/// 订阅内容最大字节数（5 MiB）
pub const MAX_SUBSCRIPTION_BYTES: usize = 5 * 1024 * 1024;
/// 最大重定向次数
pub const MAX_REDIRECTS: usize = 5;
/// 连接超时
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// 单次下载总超时
pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(40);
/// User-Agent：保留应用标识，并附带 Clash.Meta / Mihomo 兼容标识以让服务端返回 Clash 配置
pub const USER_AGENT: &str = concat!(
    "LanBridge/",
    env!("CARGO_PKG_VERSION"),
    " (clash.meta; mihomo)"
);

/// 下载错误（消息不含完整 URL 或凭据）。
#[derive(Debug)]
pub enum DownloadError {
    InvalidUrl(&'static str),
    UrlTooLong { max: usize },
    ConnectTimeout,
    Timeout,
    TooManyRedirects,
    /// 连接阶段失败（DNS / TCP / TLS / 代理连接等）
    Connect(String),
    /// 已建立连接但发送请求失败
    Request(String),
    /// 读取响应体失败
    Body(String),
    /// 系统代理方式与直连方式均失败
    Fallback { proxied: String, direct: String },
    Status(u16),
    TooLarge { max_bytes: usize },
    InvalidEncoding,
    /// 响应使用了不支持的压缩编码
    UnsupportedEncoding(String),
    /// 压缩响应解压失败
    CorruptEncoding(&'static str),
    Empty,
}

impl fmt::Display for DownloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(reason) => write!(formatter, "订阅 URL 无效：{reason}"),
            Self::UrlTooLong { max } => write!(formatter, "订阅 URL 过长（最大 {max} 个字符）"),
            Self::ConnectTimeout => write!(formatter, "连接订阅服务器超时"),
            Self::Timeout => write!(
                formatter,
                "订阅下载超时（超过 {} 秒）",
                TOTAL_TIMEOUT.as_secs()
            ),
            Self::TooManyRedirects => write!(
                formatter,
                "重定向次数超过上限（最多 {MAX_REDIRECTS} 次）"
            ),
            Self::Connect(detail) => write!(formatter, "无法连接到订阅服务器（{detail}）"),
            Self::Request(detail) => write!(formatter, "请求失败（{detail}）"),
            Self::Body(detail) => write!(formatter, "读取订阅响应失败（{detail}）"),
            Self::Fallback { proxied, direct } => write!(
                formatter,
                "订阅下载失败：经系统代理 / 环境代理无法连接（{proxied}）；改用直连重试仍失败（{direct}）"
            ),
            Self::Status(code) => write!(formatter, "{}", describe_http_status(*code)),
            Self::TooLarge { max_bytes } => write!(
                formatter,
                "订阅内容过大（超过 {max_bytes} 字节上限）"
            ),
            Self::InvalidEncoding => write!(formatter, "订阅内容不是有效的 UTF-8 文本"),
            Self::UnsupportedEncoding(encoding) => write!(
                formatter,
                "订阅内容使用了不支持的压缩格式（{encoding}）"
            ),
            Self::CorruptEncoding(tag) => write!(
                formatter,
                "订阅内容解压失败（{tag}）：响应内容可能已损坏"
            ),
            Self::Empty => write!(formatter, "订阅服务器返回空内容"),
        }
    }
}

impl std::error::Error for DownloadError {}

fn describe_http_status(code: u16) -> String {
    match code {
        400 => "订阅请求无效（HTTP 400）：请检查订阅地址是否完整".to_string(),
        401 => "订阅认证失败（HTTP 401）：订阅地址可能已过期，请在服务商处重新获取".to_string(),
        403 => "订阅被服务器拒绝访问（HTTP 403）：订阅地址可能已过期、被禁用或达到设备限制，请在服务商处检查".to_string(),
        404 => "订阅地址不存在（HTTP 404）：请检查链接是否完整或已失效".to_string(),
        408 => "订阅服务器处理超时（HTTP 408）：请稍后重试".to_string(),
        429 => "订阅请求过于频繁（HTTP 429）：请稍后重试".to_string(),
        500..=599 => format!("订阅服务器暂时不可用（HTTP {code}）：请稍后重试"),
        _ => format!("订阅服务器返回错误状态：HTTP {code}"),
    }
}

/// 校验订阅 URL：仅 http / https、无空白 / 控制字符、必须有主机名、长度受限。
pub fn validate_url(raw: &str) -> Result<(), DownloadError> {
    let url = raw.trim();
    if url.is_empty() {
        return Err(DownloadError::InvalidUrl(
            "不能为空，请粘贴完整的订阅链接（以 http:// 或 https:// 开头）",
        ));
    }
    if url.chars().count() > MAX_URL_CHARS {
        return Err(DownloadError::UrlTooLong {
            max: MAX_URL_CHARS,
        });
    }
    if url.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err(DownloadError::InvalidUrl(
            "地址中包含空格、换行或不可见字符，请重新复制完整链接",
        ));
    }
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("https://") && !lower.starts_with("http://") {
        return Err(DownloadError::InvalidUrl(
            "仅支持以 http:// 或 https:// 开头的订阅地址",
        ));
    }
    let parsed = reqwest::Url::parse(url).map_err(|_| {
        DownloadError::InvalidUrl("地址格式不正确（示例：https://example.com/subscribe?token=...）")
    })?;
    // `Url::parse("http:///path")` 会把路径段当作主机名，这里显式要求 `scheme://` 后
    // 紧跟非空 authority，避免缺少主机的地址被误当成有效 URL。
    let after_scheme = if lower.starts_with("https://") {
        &url["https://".len()..]
    } else {
        &url["http://".len()..]
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let has_host = parsed.host_str().map(|host| !host.is_empty()).unwrap_or(false);
    if authority.is_empty() || !has_host {
        return Err(DownloadError::InvalidUrl(
            "缺少主机名（域名或 IP 地址）",
        ));
    }
    Ok(())
}

fn client_builder() -> reqwest::ClientBuilder {
    Client::builder()
        .redirect(Policy::limited(MAX_REDIRECTS))
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(TOTAL_TIMEOUT)
        .user_agent(USER_AGENT)
}

/// 构造默认下载客户端：限制重定向次数与超时，使用系统代理 / 环境代理，不关闭证书校验。
pub fn build_client() -> Result<Client, DownloadError> {
    client_builder().build().map_err(map_build_error)
}

/// 构造直连下载客户端（忽略系统代理与环境代理），用于代理连接失败后的回退重试。
pub fn build_direct_client() -> Result<Client, DownloadError> {
    client_builder()
        .no_proxy()
        .build()
        .map_err(map_build_error)
}

/// 下载订阅文本（UTF-8，去除 BOM）。
///
/// 先使用系统代理 / 环境代理；仅在连接阶段失败时尝试直连一次。
pub async fn download_text(url: &str) -> Result<String, DownloadError> {
    validate_url(url)?;
    let url = url.trim();
    let proxied = build_client()?;
    let direct = build_direct_client()?;
    download_with_fallback(&proxied, &direct, url, MAX_SUBSCRIPTION_BYTES).await
}

/// 按「默认客户端 → 直连客户端」顺序下载：仅在连接阶段失败（代理不可用 / 连接超时）时回退。
pub async fn download_with_fallback(
    primary: &Client,
    fallback: &Client,
    url: &str,
    max_bytes: usize,
) -> Result<String, DownloadError> {
    match download_text_with_client(primary, url, max_bytes).await {
        Ok(text) => Ok(text),
        Err(err @ (DownloadError::Connect(_) | DownloadError::ConnectTimeout)) => {
            match download_text_with_client(fallback, url, max_bytes).await {
                Ok(text) => Ok(text),
                Err(direct_err) => Err(DownloadError::Fallback {
                    proxied: err.to_string(),
                    direct: direct_err.to_string(),
                }),
            }
        }
        Err(err) => Err(err),
    }
}

/// 使用调用方提供的客户端下载订阅文本（便于测试自定义限制）。
pub async fn download_text_with_client(
    client: &Client,
    url: &str,
    max_bytes: usize,
) -> Result<String, DownloadError> {
    let mut response = client
        .get(url)
        .header(ACCEPT, "application/yaml, text/yaml, text/plain, */*")
        .header(ACCEPT_ENCODING, "gzip, deflate")
        .send()
        .await
        .map_err(map_send_error)?;

    let status = response.status();
    if !status.is_success() {
        return Err(DownloadError::Status(status.as_u16()));
    }
    if let Some(length) = response.content_length() {
        if length > max_bytes as u64 {
            return Err(DownloadError::TooLarge { max_bytes });
        }
    }

    let encoding = response
        .headers()
        .get(CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        encoding.as_str(),
        "" | "identity" | "gzip" | "x-gzip" | "deflate"
    ) {
        return Err(DownloadError::UnsupportedEncoding(encoding));
    }

    let mut raw: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(map_body_error)? {
        if raw.len().saturating_add(chunk.len()) > max_bytes {
            return Err(DownloadError::TooLarge { max_bytes });
        }
        raw.extend_from_slice(&chunk);
    }

    let body = match encoding.as_str() {
        "gzip" | "x-gzip" => decompress_gzip(&raw, max_bytes)?,
        "deflate" => decompress_deflate(&raw, max_bytes)?,
        _ => raw,
    };

    if body.is_empty() {
        return Err(DownloadError::Empty);
    }
    let text = String::from_utf8(body).map_err(|_| DownloadError::InvalidEncoding)?;
    Ok(text
        .strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .to_string())
}

fn read_limited<R: Read>(
    reader: R,
    max_bytes: usize,
    tag: &'static str,
) -> Result<Vec<u8>, DownloadError> {
    let mut out = Vec::new();
    let mut limited = reader.take(max_bytes as u64 + 1);
    limited
        .read_to_end(&mut out)
        .map_err(|_| DownloadError::CorruptEncoding(tag))?;
    if out.len() > max_bytes {
        return Err(DownloadError::TooLarge { max_bytes });
    }
    Ok(out)
}

fn decompress_gzip(raw: &[u8], max_bytes: usize) -> Result<Vec<u8>, DownloadError> {
    read_limited(GzDecoder::new(Cursor::new(raw)), max_bytes, "gzip")
}

fn decompress_deflate(raw: &[u8], max_bytes: usize) -> Result<Vec<u8>, DownloadError> {
    // HTTP `deflate` 规范为 zlib 包装；部分服务端直接发送原始 deflate 流，失败时再尝试原始格式。
    match read_limited(
        ZlibDecoder::new(Cursor::new(raw)),
        max_bytes,
        "deflate",
    ) {
        Ok(out) => Ok(out),
        Err(err @ DownloadError::TooLarge { .. }) => Err(err),
        Err(_) => read_limited(DeflateDecoder::new(Cursor::new(raw)), max_bytes, "deflate"),
    }
}

fn sanitized_reqwest_text(err: reqwest::Error) -> String {
    let raw = err.without_url().to_string();
    redact::truncate_chars(&redact::sanitize_log_line(&raw, &[]), 200)
}

fn map_build_error(err: reqwest::Error) -> DownloadError {
    DownloadError::Request(sanitized_reqwest_text(err))
}

fn map_send_error(err: reqwest::Error) -> DownloadError {
    if err.is_timeout() {
        return if err.is_connect() {
            DownloadError::ConnectTimeout
        } else {
            DownloadError::Timeout
        };
    }
    if err.is_redirect() {
        return DownloadError::TooManyRedirects;
    }
    let is_connect = err.is_connect();
    let detail = sanitized_reqwest_text(err);
    if is_connect {
        DownloadError::Connect(detail)
    } else {
        DownloadError::Request(detail)
    }
}

fn map_body_error(err: reqwest::Error) -> DownloadError {
    if err.is_timeout() {
        return DownloadError::Timeout;
    }
    DownloadError::Body(sanitized_reqwest_text(err))
}

/// 将剥离空白后的 Base64 文本解码为 UTF-8（供「Base64 节点列表」识别复用）。
pub fn decode_base64_text(text: &str) -> Option<String> {
    let compact: String = text.chars().filter(|ch| !ch.is_ascii_whitespace()).collect();
    if compact.len() < 24 {
        return None;
    }
    let bytes = if compact.ends_with('=') {
        base64::engine::general_purpose::STANDARD
            .decode(compact.as_bytes())
            .ok()?
    } else {
        base64::engine::general_purpose::STANDARD_NO_PAD
            .decode(compact.as_bytes())
            .ok()?
    };
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
pub(crate) mod stub {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    pub(crate) struct StubResponse {
        status: &'static str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        omit_content_length: bool,
    }

    impl StubResponse {
        pub(crate) fn ok(body: impl Into<Vec<u8>>) -> Self {
            Self {
                status: "200 OK",
                headers: vec![("Content-Type".to_string(), "text/yaml".to_string())],
                body: body.into(),
                omit_content_length: false,
            }
        }

        pub(crate) fn ok_streaming(body: impl Into<Vec<u8>>) -> Self {
            Self {
                omit_content_length: true,
                ..Self::ok(body)
            }
        }

        pub(crate) fn not_found() -> Self {
            Self {
                status: "404 Not Found",
                headers: Vec::new(),
                body: Vec::new(),
                omit_content_length: false,
            }
        }

        pub(crate) fn redirect(location: &str) -> Self {
            Self {
                status: "302 Found",
                headers: vec![("Location".to_string(), location.to_string())],
                body: Vec::new(),
                omit_content_length: false,
            }
        }

        pub(crate) fn with_header(mut self, key: &str, value: &str) -> Self {
            self.headers.push((key.to_string(), value.to_string()));
            self
        }

        pub(crate) fn ok_gzip(body: &[u8]) -> Self {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(body).expect("gzip encode");
            let compressed = encoder.finish().expect("gzip finish");
            Self::ok(compressed).with_header("Content-Encoding", "gzip")
        }

        pub(crate) fn ok_deflate(body: &[u8], zlib_wrapped: bool) -> Self {
            let compressed = if zlib_wrapped {
                let mut encoder =
                    flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(body).expect("zlib encode");
                encoder.finish().expect("zlib finish")
            } else {
                let mut encoder =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(body).expect("deflate encode");
                encoder.finish().expect("deflate finish")
            };
            Self::ok(compressed).with_header("Content-Encoding", "deflate")
        }

        fn to_bytes(&self) -> Vec<u8> {
            let mut head = format!("HTTP/1.1 {}\r\nConnection: close\r\n", self.status);
            if !self.omit_content_length {
                head.push_str(&format!("Content-Length: {}\r\n", self.body.len()));
            }
            for (key, value) in &self.headers {
                head.push_str(&format!("{key}: {value}\r\n"));
            }
            head.push_str("\r\n");
            let mut out = head.into_bytes();
            out.extend_from_slice(&self.body);
            out
        }
    }

    pub(crate) struct StubServer {
        pub(crate) addr: SocketAddr,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl StubServer {
        pub(crate) fn start<F>(handler: F) -> Self
        where
            F: Fn(&str) -> StubResponse + Send + Sync + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub server");
            let addr = listener.local_addr().expect("stub addr");
            listener.set_nonblocking(true).expect("nonblocking");
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stop);
            let handler = Arc::new(handler);
            let handle = thread::spawn(move || {
                while !stop_flag.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut buffer = [0u8; 4096];
                            let read = stream.read(&mut buffer).unwrap_or(0);
                            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                            let path = request
                                .lines()
                                .next()
                                .and_then(|line| line.split_whitespace().nth(1))
                                .unwrap_or("/")
                                .to_string();
                            let response = handler(&path);
                            let _ = stream.write_all(&response.to_bytes());
                            let _ = stream.flush();
                            // 仅关闭写方向，确保响应数据发送完毕后正常 FIN（直接 shutdown(Both) 在 Windows 上可能 RST 丢数据）
                            let _ = stream.shutdown(std::net::Shutdown::Write);
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                addr,
                stop,
                handle: Some(handle),
            }
        }

        pub(crate) fn url(&self, path: &str) -> String {
            format!("http://{}{}", self.addr, path)
        }
    }

    impl Drop for StubServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    pub(crate) fn test_client(timeout_ms: u64, redirects: usize) -> Client {
        Client::builder()
            .no_proxy()
            .redirect(Policy::limited(redirects))
            .connect_timeout(Duration::from_millis(timeout_ms.max(500)))
            .timeout(Duration::from_millis(timeout_ms))
            .build()
            .expect("build test client")
    }
}

#[cfg(test)]
mod tests {
    use super::stub::*;
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn validates_only_http_urls_with_host() {
        for ok in [
            "https://sub.example.com/api/v1/subscribe?token=abc",
            "http://127.0.0.1:8080/config.yaml",
            "HTTPS://Example.COM/sub",
            "  https://s.example.com/link/token123?clash=1  ",
            "https://例子.example.com/sub",
        ] {
            assert!(validate_url(ok).is_ok(), "应接受 {ok}");
        }
        for bad in [
            "",
            "   ",
            "ftp://example.com/sub",
            "example.com/sub",
            "https://",
            "http:///path",
            "https://:8080/path",
            "https://user@/path",
            "https://example.com/sub with space",
            "https://example.com/sub\nX: y",
        ] {
            assert!(
                matches!(validate_url(bad), Err(DownloadError::InvalidUrl(_))),
                "应拒绝 {bad:?}"
            );
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_CHARS));
        assert!(matches!(
            validate_url(&long),
            Err(DownloadError::UrlTooLong { .. })
        ));
    }

    #[test]
    fn invalid_url_messages_are_actionable_and_never_echo_credentials() {
        let err = validate_url("sub.example.com/link/secret-token-123").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("http:// 或 https://"), "message: {message}");
        assert!(!message.contains("secret-token-123"), "message: {message}");

        let err = validate_url("https://example.com/sub?token=secret-abc\nX: 1").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("空格、换行或不可见字符"), "message: {message}");
        assert!(!message.contains("secret-abc"), "message: {message}");
    }

    #[test]
    fn http_status_messages_explain_likely_causes() {
        assert!(describe_http_status(403).contains("HTTP 403"));
        assert!(describe_http_status(403).contains("过期"));
        assert!(describe_http_status(404).contains("HTTP 404"));
        assert!(describe_http_status(429).contains("HTTP 429"));
        assert!(describe_http_status(502).contains("HTTP 502"));
        assert!(describe_http_status(418).contains("HTTP 418"));
    }

    #[tokio::test]
    async fn downloads_text_and_strips_bom() {
        let server = StubServer::start(|path| match path {
            "/sub" => StubResponse::ok(b"\xEF\xBB\xBFproxies: []\nrules: []\n".to_vec()),
            _ => StubResponse::not_found(),
        });
        let client = test_client(5000, 5);
        let text = download_text_with_client(&client, &server.url("/sub"), MAX_SUBSCRIPTION_BYTES)
            .await
            .expect("download");
        assert_eq!(text, "proxies: []\nrules: []\n");
    }

    #[tokio::test]
    async fn decompresses_gzip_and_deflate_responses() {
        let body = b"proxies:\n  - name: demo\n    type: direct\nrules:\n  - MATCH,DIRECT\n".to_vec();
        let server = StubServer::start({
            let gz_body = body.clone();
            move |path| match path {
                "/gzip" => StubResponse::ok_gzip(&gz_body),
                "/zlib" => StubResponse::ok_deflate(&gz_body, true),
                "/raw-deflate" => StubResponse::ok_deflate(&gz_body, false),
                "/br" => StubResponse::ok("unused").with_header("Content-Encoding", "br"),
                "/corrupt" => {
                    StubResponse::ok(b"not-really-gzip".to_vec()).with_header("Content-Encoding", "gzip")
                }
                _ => StubResponse::not_found(),
            }
        });
        let client = test_client(5000, 5);

        for path in ["/gzip", "/zlib", "/raw-deflate"] {
            let text = download_text_with_client(&client, &server.url(path), MAX_SUBSCRIPTION_BYTES)
                .await
                .unwrap_or_else(|err| panic!("{path} 应能解压: {err}"));
            assert_eq!(text.as_bytes(), body.as_slice(), "{path}");
        }

        let err = download_text_with_client(&client, &server.url("/br"), 1024)
            .await
            .expect_err("br 不支持");
        assert!(matches!(err, DownloadError::UnsupportedEncoding(ref tag) if tag == "br"));
        assert!(err.to_string().contains("不支持的压缩格式"));

        let err = download_text_with_client(&client, &server.url("/corrupt"), 1024)
            .await
            .expect_err("损坏 gzip 应失败");
        assert!(matches!(err, DownloadError::CorruptEncoding("gzip")), "实际: {err:?}");
    }

    #[tokio::test]
    async fn enforces_size_limit_after_decompression() {
        // 高压缩比内容：压缩后很小，但解压后超过 max_bytes
        let payload = vec![b'a'; 4096];
        let server = StubServer::start(move |path| match path {
            "/gzip" => StubResponse::ok_gzip(&payload),
            _ => StubResponse::not_found(),
        });
        let client = test_client(5000, 5);
        let err = download_text_with_client(&client, &server.url("/gzip"), 1024)
            .await
            .expect_err("解压后超限应失败");
        assert!(matches!(err, DownloadError::TooLarge { max_bytes: 1024 }), "实际: {err:?}");
    }

    #[tokio::test]
    async fn falls_back_to_direct_when_proxy_connect_fails() {
        let server = StubServer::start(|path| match path {
            "/sub" => StubResponse::ok("proxies: []\n"),
            _ => StubResponse::not_found(),
        });
        // 指向一个未监听的回环端口作为不可用的代理
        let closed_port = {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            listener.local_addr().expect("addr").port()
        };
        let broken_proxy = Client::builder()
            .proxy(reqwest::Proxy::http(format!("http://127.0.0.1:{closed_port}")).expect("proxy"))
            .no_proxy()
            .connect_timeout(Duration::from_millis(400))
            .timeout(Duration::from_millis(3000))
            .build()
            .expect("proxy client");
        let direct = test_client(3000, 5);

        let text = download_with_fallback(&broken_proxy, &direct, &server.url("/sub"), 1024)
            .await
            .expect("代理不可用时应回退直连");
        assert_eq!(text, "proxies: []\n");
    }

    #[tokio::test]
    async fn reports_both_failures_when_fallback_also_fails() {
        let closed_port = {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            listener.local_addr().expect("addr").port()
        };
        let broken_proxy = Client::builder()
            .proxy(reqwest::Proxy::http(format!("http://127.0.0.1:{closed_port}")).expect("proxy"))
            .no_proxy()
            .connect_timeout(Duration::from_millis(400))
            .timeout(Duration::from_millis(3000))
            .build()
            .expect("proxy client");
        // 直连也指向未监听端口
        let dead_origin = {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            listener.local_addr().expect("addr").port()
        };
        let direct = Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_millis(400))
            .timeout(Duration::from_millis(3000))
            .build()
            .expect("direct client");
        let url = format!("http://127.0.0.1:{dead_origin}/sub?token=super-secret-token");

        let err = download_with_fallback(&broken_proxy, &direct, &url, 1024)
            .await
            .expect_err("两种方式都失败");
        let message = err.to_string();
        assert!(matches!(err, DownloadError::Fallback { .. }), "实际: {err:?}");
        assert!(message.contains("系统代理") && message.contains("直连"), "message: {message}");
        assert!(!message.contains("super-secret-token"), "message: {message}");
        assert!(!message.contains(&dead_origin.to_string()), "message: {message}");
    }

    #[tokio::test]
    async fn follows_redirects_and_stops_at_limit() {
        let server = StubServer::start(|path| match path {
            "/start" => StubResponse::redirect("/final"),
            "/final" => StubResponse::ok("final-content"),
            "/loop" => StubResponse::redirect("/loop"),
            _ => StubResponse::not_found(),
        });
        let client = test_client(5000, 5);

        // 正常一次跳转
        let ok = download_text_with_client(&client, &server.url("/start"), 1024)
            .await
            .expect("redirect works");
        assert_eq!(ok, "final-content");

        // 无限跳转超过限制
        let limited = test_client(5000, 2);
        let err = download_text_with_client(&limited, &server.url("/loop"), 1024)
            .await
            .expect_err("redirect loop must fail");
        assert!(matches!(err, DownloadError::TooManyRedirects), "实际: {err:?}");
    }

    #[tokio::test]
    async fn reports_non_success_and_empty_body() {
        let server = StubServer::start(|path| match path {
            "/empty" => StubResponse::ok(Vec::new()),
            _ => StubResponse::not_found(),
        });
        let client = test_client(5000, 5);

        let err = download_text_with_client(&client, &server.url("/missing"), 1024)
            .await
            .expect_err("404 must fail");
        assert!(matches!(err, DownloadError::Status(404)), "实际: {err:?}");
        let message = err.to_string();
        assert!(message.contains("HTTP 404") && message.contains("不存在"), "message: {message}");

        let err = download_text_with_client(&client, &server.url("/empty"), 1024)
            .await
            .expect_err("empty must fail");
        assert!(matches!(err, DownloadError::Empty), "实际: {err:?}");
    }

    #[tokio::test]
    async fn rejects_oversized_content_by_header_and_streaming() {
        let payload = vec![b'x'; 4096];
        let server = StubServer::start(move |path| match path {
            "/declared" => StubResponse::ok(payload.clone()),
            "/streamed" => StubResponse::ok_streaming(payload.clone()),
            _ => StubResponse::not_found(),
        });
        let client = test_client(5000, 5);

        for path in ["/declared", "/streamed"] {
            let err = download_text_with_client(&client, &server.url(path), 1024)
                .await
                .expect_err("oversized body must fail");
            assert!(
                matches!(err, DownloadError::TooLarge { max_bytes: 1024 }),
                "{path} 实际: {err:?}"
            );
        }
    }

    #[tokio::test]
    async fn times_out_when_server_is_slow() {
        let server = StubServer::start(|_| {
            thread::sleep(Duration::from_millis(900));
            StubResponse::ok("late")
        });
        let client = test_client(250, 5);
        let err = download_text_with_client(&client, &server.url("/slow"), 1024)
            .await
            .expect_err("slow server must time out");
        assert!(matches!(err, DownloadError::Timeout), "实际: {err:?}");
    }

    #[tokio::test]
    async fn errors_never_include_url_or_token() {
        let server = StubServer::start(|_| StubResponse::not_found());
        let client = test_client(5000, 5);
        let url = format!("{}/sub?token=super-secret-token-123", server.url(""));
        let err = download_text_with_client(&client, &url, 1024)
            .await
            .expect_err("404 must fail");
        let message = err.to_string();
        assert!(!message.contains("super-secret-token-123"));
        assert!(!message.contains("127.0.0.1"));

        // 连接被拒绝（端口已释放）
        let addr = {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind temp");
            listener.local_addr().expect("addr")
        };
        let dead_url = format!("http://{addr}/sub?token=super-secret-token-456");
        let err = download_text_with_client(&client, &dead_url, 1024)
            .await
            .expect_err("closed port must fail");
        let message = err.to_string();
        assert!(matches!(err, DownloadError::Connect(_)), "实际: {err:?}");
        assert!(!message.contains("super-secret-token-456"), "message: {message}");
        assert!(!message.contains(&addr.to_string()), "message: {message}");
    }

    #[tokio::test]
    async fn rejects_invalid_scheme_before_network() {
        let err = download_text("ftp://example.com/sub").await.unwrap_err();
        assert!(matches!(err, DownloadError::InvalidUrl(_)));
    }

    #[test]
    fn base64_decoder_handles_padding_and_whitespace() {
        let raw = "dm1lc3M6Ly9vbmU6Ly9leGFtcGxlLmNvbTox\nMjM=\n";
        let decoded = decode_base64_text(raw).expect("decode");
        assert!(decoded.starts_with("vmess://"));
        assert!(decode_base64_text("short").is_none());
        assert!(decode_base64_text("not base64 !!!").is_none());
    }
}
