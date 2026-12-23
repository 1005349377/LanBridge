//! 远程订阅下载（P2-002）。
//!
//! 约束：
//! - 仅允许 `http://` / `https://` 且必须包含主机名；拒绝空白 / 控制字符，长度上限 [`MAX_URL_CHARS`]；
//! - 下载大小上限：[`MAX_SUBSCRIPTION_BYTES`]，先检查 `Content-Length`，再流式累计计数；
//! - 重定向次数上限 [`MAX_REDIRECTS`]，连接 / 总超时见 [`CONNECT_TIMEOUT`] / [`TOTAL_TIMEOUT`]；
//! - 非 2xx 状态返回可读错误且不保存任何内容；
//! - 错误信息不包含完整 URL、查询参数或凭据（`reqwest::Error::without_url` + 脱敏）；
//! - 默认启用 reqwest `system-proxy`（读取系统 / 环境代理设置，用户常需经现有代理拉取订阅）；
//!   不关闭 TLS 证书校验。

use std::time::Duration;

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

/// 下载错误（消息不含完整 URL 或凭据）。
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("订阅 URL 无效：仅支持 http / https 且需包含主机名")]
    InvalidUrl,

    #[error("订阅 URL 过长（最大 {max} 个字符）")]
    UrlTooLong { max: usize },

    #[error("连接订阅服务器超时")]
    ConnectTimeout,

    #[error("订阅下载超时（超过 {} 秒）", TOTAL_TIMEOUT.as_secs())]
    Timeout,

    #[error("重定向次数超过上限（最多 {MAX_REDIRECTS} 次）")]
    TooManyRedirects,

    #[error("订阅下载失败：{0}")]
    Transport(String),

    #[error("订阅服务器返回错误状态：HTTP {0}")]
    Status(u16),

    #[error("订阅内容过大（超过 {max_bytes} 字节上限）")]
    TooLarge { max_bytes: usize },

    #[error("订阅内容不是有效的 UTF-8 文本")]
    InvalidEncoding,

    #[error("订阅服务器返回空内容")]
    Empty,
}

/// 校验订阅 URL：仅 http / https、无空白 / 控制字符、必须有主机名、长度受限。
pub fn validate_url(raw: &str) -> Result<(), DownloadError> {
    let url = raw.trim();
    if url.is_empty() || url.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err(DownloadError::InvalidUrl);
    }
    if url.chars().count() > MAX_URL_CHARS {
        return Err(DownloadError::UrlTooLong { max: MAX_URL_CHARS });
    }
    let head: String = url.chars().take(8).collect::<String>().to_ascii_lowercase();
    let rest = if head.starts_with("https://") {
        &url[8..]
    } else if head.starts_with("http://") {
        &url[7..]
    } else {
        return Err(DownloadError::InvalidUrl);
    };
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    if host_port.is_empty() || host_port.starts_with(':') {
        return Err(DownloadError::InvalidUrl);
    }
    Ok(())
}

/// 构造下载用 HTTP 客户端：限制重定向次数与超时，使用系统代理（默认），不关闭证书校验。
pub fn build_client() -> Result<Client, DownloadError> {
    Client::builder()
        .redirect(Policy::limited(MAX_REDIRECTS))
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(TOTAL_TIMEOUT)
        .user_agent(format!("LanBridge/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|err| map_send_error(err))
}

/// 下载订阅文本（UTF-8，去除 BOM）。
pub async fn download_text(url: &str) -> Result<String, DownloadError> {
    validate_url(url)?;
    let client = build_client()?;
    download_text_with_client(&client, url.trim(), MAX_SUBSCRIPTION_BYTES).await
}

/// 使用调用方提供的客户端下载订阅文本（便于测试自定义限制）。
pub async fn download_text_with_client(
    client: &Client,
    url: &str,
    max_bytes: usize,
) -> Result<String, DownloadError> {
    let mut response = client.get(url).send().await.map_err(map_send_error)?;

    let status = response.status();
    if !status.is_success() {
        return Err(DownloadError::Status(status.as_u16()));
    }
    if let Some(length) = response.content_length() {
        if length > max_bytes as u64 {
            return Err(DownloadError::TooLarge { max_bytes });
        }
    }

    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(map_body_error)? {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(DownloadError::TooLarge { max_bytes });
        }
        body.extend_from_slice(&chunk);
    }

    if body.is_empty() {
        return Err(DownloadError::Empty);
    }
    let text = String::from_utf8(body).map_err(|_| DownloadError::InvalidEncoding)?;
    Ok(text
        .strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .to_string())
}

fn sanitized_reqwest_text(err: reqwest::Error) -> String {
    let raw = err.without_url().to_string();
    redact::truncate_chars(&redact::sanitize_log_line(&raw, &[]), 200)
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
        DownloadError::Transport(format!("无法连接到订阅服务器（{detail}）"))
    } else {
        DownloadError::Transport(format!("请求失败（{detail}）"))
    }
}

fn map_body_error(err: reqwest::Error) -> DownloadError {
    if err.is_timeout() {
        return DownloadError::Timeout;
    }
    DownloadError::Transport(format!("读取订阅响应失败（{}）", sanitized_reqwest_text(err)))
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
                matches!(validate_url(bad), Err(DownloadError::InvalidUrl)),
                "应拒绝 {bad:?}"
            );
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_CHARS));
        assert!(matches!(
            validate_url(&long),
            Err(DownloadError::UrlTooLong { .. })
        ));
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
        assert!(matches!(err, DownloadError::Transport(_)), "实际: {err:?}");
        assert!(!message.contains("super-secret-token-456"), "message: {message}");
        assert!(!message.contains(&addr.to_string()), "message: {message}");
    }

    #[tokio::test]
    async fn rejects_invalid_scheme_before_network() {
        let err = download_text("ftp://example.com/sub").await.unwrap_err();
        assert!(matches!(err, DownloadError::InvalidUrl));
    }
}
