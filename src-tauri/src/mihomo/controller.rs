//! Mihomo Controller API 客户端（仅 Rust 侧使用）。
//!
//! 设计要点（见 PROJECT_SPEC.md 第 2.1 / 3 / 11 节）：
//! - 前端不得直接访问 Controller，所有请求统一由 Rust 发起；
//! - 基址固定为 `http://127.0.0.1:<port>`，不接受任意主机，确保不把 Secret 发往非回环地址；
//! - Secret 通过 `Authorization: Bearer` 请求头传递，不拼进 URL / 查询参数，避免出现在 URL 日志中；
//! - 显式 `no_proxy()`，防止回环请求被系统代理或环境变量代理劫持；
//! - 不跟随重定向；非 2xx 响应不读取响应体；
//! - 响应体有大小上限；错误信息不回显响应体，不包含 Secret；
//! - `/configs` 只反序列化白名单字段，即使核心将来返回敏感字段也不会被读取或转发给前端。

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::models::mihomo::{ControllerVersion, MihomoRuntimeConfig};

/// Controller 连接超时（回环地址；核心未就绪时应尽快失败）。
const CONNECT_TIMEOUT: Duration = Duration::from_millis(800);
/// 单次请求总超时。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
/// Controller 响应体上限（`/configs` 实际约数 KB，1 MiB 已非常宽裕）。
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// Controller 请求错误分类（消息已脱敏，不包含 Secret）。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ControllerError {
    /// 无法建立连接、超时或读取响应失败
    #[error("Controller 请求失败：{0}")]
    Unreachable(String),

    /// 鉴权失败（HTTP 401 / 403），通常表示 Secret 与运行中核心不一致
    #[error("Controller 鉴权失败（HTTP {0}），请确认运行配置中的 Secret 与核心一致")]
    Unauthorized(u16),

    /// 其他非 2xx 状态（不读取响应体）
    #[error("Controller 返回异常状态（HTTP {0}）")]
    HttpStatus(u16),

    /// 响应体不是预期的 JSON 结构、超出大小上限等
    #[error("Controller 响应无法解析：{0}")]
    InvalidResponse(String),

    /// HTTP 客户端初始化失败（参数无效等）
    #[error("无法初始化 Controller 客户端：{0}")]
    ClientBuild(String),
}

/// Mihomo Controller 客户端。仅支持回环地址，Secret 只存放在内存中，不实现 `Debug`。
pub struct ControllerClient {
    http: reqwest::Client,
    base_url: String,
    secret: String,
}

impl ControllerClient {
    /// 创建指向 `http://127.0.0.1:<controller_port>` 的客户端。
    pub fn new(controller_port: u16, secret: String) -> Result<Self, ControllerError> {
        if controller_port == 0 {
            return Err(ControllerError::ClientBuild(
                "Controller 端口无效（0）".to_string(),
            ));
        }
        let http = reqwest::Client::builder()
            // 回环请求绝不经过系统代理 / 环境变量代理
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|err| ControllerError::ClientBuild(err.without_url().to_string()))?;

        Ok(Self {
            http,
            base_url: format!("http://127.0.0.1:{controller_port}"),
            secret,
        })
    }

    /// `GET /version`：返回核心版本信息。
    pub async fn get_version(&self) -> Result<ControllerVersion, ControllerError> {
        self.get_json("/version").await
    }

    /// `GET /configs`：返回运行配置的关键字段子集（不含 Secret）。
    pub async fn get_configs(&self) -> Result<MihomoRuntimeConfig, ControllerError> {
        let raw: RawConfig = self.get_json("/configs").await?;
        Ok(raw.into())
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, ControllerError> {
        let url = format!("{}{}", self.base_url, path);
        let response = self
            .http
            .get(&url)
            .bearer_auth(&self.secret)
            .send()
            .await
            .map_err(map_transport_error)?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(ControllerError::Unauthorized(status.as_u16()));
        }
        if !status.is_success() {
            return Err(ControllerError::HttpStatus(status.as_u16()));
        }

        let body = read_limited_body(response).await?;
        serde_json::from_slice(&body)
            .map_err(|err| ControllerError::InvalidResponse(err.to_string()))
    }
}

/// `/configs` 的原始响应结构（Mihomo 使用 kebab-case 字段名）。
/// 只声明白名单字段，其余字段（如 tun、dns、sniffer 等）由 serde 忽略。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct RawConfig {
    #[serde(default)]
    port: u16,
    #[serde(default)]
    socks_port: u16,
    #[serde(default)]
    mixed_port: u16,
    #[serde(default)]
    allow_lan: bool,
    #[serde(default)]
    bind_address: Option<String>,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    log_level: String,
    #[serde(default)]
    ipv6: bool,
}

impl From<RawConfig> for MihomoRuntimeConfig {
    fn from(raw: RawConfig) -> Self {
        Self {
            port: raw.port,
            socks_port: raw.socks_port,
            mixed_port: raw.mixed_port,
            allow_lan: raw.allow_lan,
            bind_address: raw.bind_address.unwrap_or_default(),
            mode: raw.mode,
            log_level: raw.log_level,
            ipv6: raw.ipv6,
        }
    }
}

fn map_transport_error(err: reqwest::Error) -> ControllerError {
    if err.is_timeout() {
        return ControllerError::Unreachable("请求超时".to_string());
    }
    if err.is_connect() {
        return ControllerError::Unreachable(
            "无法建立连接（端口未监听或核心尚未就绪）".to_string(),
        );
    }
    ControllerError::Unreachable(err.without_url().to_string())
}

async fn read_limited_body(mut response: reqwest::Response) -> Result<Vec<u8>, ControllerError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(map_transport_error)? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(ControllerError::InvalidResponse(format!(
                "响应体超过 {MAX_RESPONSE_BYTES} 字节上限"
            )));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mihomo::binary::EXPECTED_VERSION;
    use crate::mihomo::process::MihomoProcessManager;
    use crate::mihomo::runtime::query_runtime;
    use crate::models::mihomo::MihomoPorts;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-controller-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 申请 4 个当前空闲的本地端口并释放。
    fn free_ports() -> MihomoPorts {
        let mut listeners = Vec::new();
        let mut chosen = Vec::new();
        for _ in 0..4 {
            let listener =
                TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).expect("申请临时端口失败");
            chosen.push(listener.local_addr().unwrap().port());
            listeners.push(listener);
        }
        drop(listeners);
        MihomoPorts {
            http: chosen[0],
            socks: chosen[1],
            mixed: chosen[2],
            controller: chosen[3],
        }
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    /// 极简 HTTP 桩服务：按顺序为每个连接返回预设响应，并记录收到的原始请求文本。
    struct StubServer {
        port: u16,
        handle: thread::JoinHandle<Vec<String>>,
    }

    fn spawn_stub(responses: Vec<(u16, &'static str)>) -> StubServer {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
            .expect("桩服务绑定失败");
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            let mut captured = Vec::new();
            for (code, body) in responses {
                let (mut stream, _) = listener.accept().expect("桩服务 accept 失败");
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .ok();
                let mut request = Vec::new();
                let mut buf = [0u8; 1024];
                loop {
                    let read = stream.read(&mut buf).unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buf[..read]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                captured.push(String::from_utf8_lossy(&request).into_owned());
                let response = format!(
                    "HTTP/1.1 {code} Stub\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
            captured
        });
        StubServer { port, handle }
    }

    #[tokio::test]
    async fn enforces_bearer_header_and_classifies_errors() {
        let secret = "0123456789abcdef0123456789abcdef";
        let stub = spawn_stub(vec![
            (200, r#"{"meta":true,"version":"v1.19.35"}"#),
            (500, r#"{"message":"boom"}"#),
            (200, "not-json"),
            (401, r#"{"message":"Unauthorized"}"#),
        ]);
        let client =
            ControllerClient::new(stub.port, secret.to_string()).expect("创建客户端失败");

        let version = client.get_version().await.expect("应解析版本响应");
        assert!(version.meta);
        assert_eq!(version.version, "v1.19.35");

        match client.get_version().await {
            Err(ControllerError::HttpStatus(500)) => {}
            other => panic!("HTTP 500 应归类为 HttpStatus(500)，实际：{other:?}"),
        }

        match client.get_configs().await {
            Err(ControllerError::InvalidResponse(_)) => {}
            other => panic!("非法 JSON 应归类为 InvalidResponse，实际：{other:?}"),
        }

        match client.get_version().await {
            Err(err @ ControllerError::Unauthorized(401)) => {
                assert!(!err.to_string().contains(secret));
            }
            other => panic!("HTTP 401 应归类为 Unauthorized(401)，实际：{other:?}"),
        }

        let captured = stub.handle.join().expect("桩服务线程异常");
        assert_eq!(captured.len(), 4);
        let expected_paths = ["/version", "/version", "/configs", "/version"];
        for (request, path) in captured.iter().zip(expected_paths) {
            let lower = request.to_ascii_lowercase();
            assert!(
                lower.starts_with(&format!("get {path} http/1.1\r\n")),
                "请求行异常：{request}"
            );
            assert!(
                lower.contains(&format!("authorization: bearer {secret}")),
                "缺少 Bearer 鉴权头：{request}"
            );
            assert!(
                !lower.contains("token="),
                "Secret 不应出现在 URL 查询参数中：{request}"
            );
        }
    }

    #[tokio::test]
    async fn real_mihomo_controller_reports_version_configs_and_runtime_status() {
        let dir = unique_temp_dir("e2e");
        let ports = free_ports();
        let manager = MihomoProcessManager::new();
        manager
            .start(dir.clone(), &ports)
            .expect("启动真实 Mihomo 失败");

        let (listen, secret) = manager.controller_credentials();
        assert_eq!(listen, format!("127.0.0.1:{}", ports.controller));
        let secret = secret.expect("运行中应持有 Controller Secret");
        let client = ControllerClient::new(ports.controller, secret.clone()).expect("创建客户端失败");

        // Controller API 可能比 TCP 监听略晚就绪，短暂重试
        let deadline = Instant::now() + Duration::from_secs(8);
        let version = loop {
            match client.get_version().await {
                Ok(version) => break version,
                Err(err) => {
                    if Instant::now() >= deadline {
                        manager.stop().ok();
                        cleanup(&dir);
                        panic!("Controller /version 在预期时间内未就绪：{err}");
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        };
        assert!(version.meta, "Mihomo 应返回 meta=true");
        assert_eq!(version.version, EXPECTED_VERSION);

        let config = client.get_configs().await.expect("读取 /configs 失败");
        assert_eq!(config.port, ports.http);
        assert_eq!(config.socks_port, ports.socks);
        assert_eq!(config.mixed_port, ports.mixed);
        assert!(!config.allow_lan);
        assert_eq!(config.bind_address, "127.0.0.1");
        assert_eq!(config.mode, "rule");
        assert_eq!(config.log_level, "info");
        assert!(!config.ipv6);

        let runtime = query_runtime(&manager).await;
        assert!(runtime.process_running);
        assert!(runtime.ready);
        assert!(runtime.controller_reachable);
        assert!(runtime.pid.is_some());
        assert!(runtime.uptime_secs.is_some());
        assert_eq!(
            runtime.controller_listen,
            format!("127.0.0.1:{}", ports.controller)
        );
        assert_eq!(runtime.version.as_deref(), Some(EXPECTED_VERSION));
        assert_eq!(runtime.meta, Some(true));
        assert_eq!(runtime.version_matches_expected, Some(true));
        assert!(runtime.config.is_some());
        assert!(runtime.message.is_none(), "message: {:?}", runtime.message);

        let serialized = serde_json::to_string(&runtime).expect("运行状态应可序列化");
        assert!(
            !serialized.contains(&secret),
            "运行状态 JSON 不得包含 Controller Secret"
        );

        // 错误 Secret → 401 鉴权失败；错误文本不包含任何 Secret
        let wrong_secret = "ffffffffffffffffffffffffffffffff".to_string();
        let bad_client =
            ControllerClient::new(ports.controller, wrong_secret.clone()).expect("创建客户端失败");
        let err = bad_client
            .get_version()
            .await
            .expect_err("错误 Secret 应被拒绝");
        assert!(
            matches!(err, ControllerError::Unauthorized(401)),
            "应归类为鉴权失败，实际：{err:?}"
        );
        let text = err.to_string();
        assert!(!text.contains(&secret), "错误文本泄露了真实 Secret：{text}");
        assert!(
            !text.contains(&wrong_secret),
            "错误文本回显了错误 Secret：{text}"
        );
        assert!(
            !format!("{err:?}").contains(&secret),
            "调试输出不得包含 Secret"
        );

        // 停止后运行状态应回到未运行，且不含 Controller 数据
        manager.stop().expect("停止 Mihomo 失败");
        let stopped = query_runtime(&manager).await;
        assert!(!stopped.process_running);
        assert!(!stopped.ready);
        assert!(!stopped.controller_reachable);
        assert!(stopped.version.is_none());
        assert!(stopped.config.is_none());
        assert!(
            stopped.message.as_deref().unwrap_or("").contains("未运行"),
            "message: {:?}",
            stopped.message
        );

        cleanup(&dir);
    }

    #[tokio::test]
    async fn unreachable_controller_and_idle_manager_are_reported_safely() {
        // 未启动核心：不发起任何请求，直接返回未运行
        let manager = MihomoProcessManager::new();
        let idle = query_runtime(&manager).await;
        assert!(!idle.process_running);
        assert!(!idle.ready);
        assert!(!idle.controller_reachable);
        assert!(idle.pid.is_none());
        assert!(idle.version.is_none());
        assert!(idle.config.is_none());
        assert!(
            idle.message.as_deref().unwrap_or("").contains("未运行"),
            "message: {:?}",
            idle.message
        );

        // 端口无监听：连接被拒绝，错误脱敏且不包含 Secret
        let listener =
            TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).expect("绑定临时端口失败");
        let closed_port = listener.local_addr().unwrap().port();
        drop(listener);

        let secret = "0123456789abcdef0123456789abcdef".to_string();
        let client = ControllerClient::new(closed_port, secret.clone()).expect("创建客户端失败");
        let err = client.get_version().await.expect_err("无监听端口应失败");
        assert!(
            matches!(err, ControllerError::Unreachable(_)),
            "应归类为不可达，实际：{err:?}"
        );
        let text = err.to_string();
        assert!(text.contains("Controller"), "错误信息应说明来源：{text}");
        assert!(!text.contains(&secret), "错误文本不得包含 Secret：{text}");
    }

    #[test]
    fn rejects_invalid_controller_port() {
        assert!(matches!(
            ControllerClient::new(0, "secret".to_string()),
            Err(ControllerError::ClientBuild(_))
        ));
    }
}
