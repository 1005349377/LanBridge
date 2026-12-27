//! Mihomo Controller API 客户端（仅 Rust 侧使用）。
//!
//! 设计要点（见 PROJECT_SPEC.md 第 2.1 / 3 / 11 节）：
//! - 前端不得直接访问 Controller，所有请求统一由 Rust 发起；
//! - 基址固定为 `http://127.0.0.1:<port>`，不接受任意主机，确保不把 Secret 发往非回环地址；
//! - Secret 通过 `Authorization: Bearer` 请求头传递，不拼进 URL / 查询参数，避免出现在 URL 日志中；
//! - 显式 `no_proxy()`，防止回环请求被系统代理或环境变量代理劫持；
//! - 不跟随重定向；非 2xx 响应不读取响应体；
//! - 响应体有大小上限；错误信息不回显响应体，不包含 Secret；
//! - `/configs` 只反序列化白名单字段，即使核心将来返回敏感字段也不会被读取或转发给前端；
//! - `/proxies` 只反序列化白名单字段（`name` / `type` / `now` / `all` / `history` 最后一项的 `delay` / `alive` / `udp`），
//!   节点凭据等其余字段不会被读取或转发；
//! - 代理名按 URL path segment 规则编码（支持中文、空格、`/` 等），不直接拼接路径；
//! - `PUT /proxies/{name}` 与 `GET /proxies/{name}/delay` 按实测状态码分类错误（400 / 404 / 503 / 504 / 401）；
//! - `/connections` 只反序列化白名单字段（连接 id、metadata 的目标 / 来源 / 进程字段、`chains`、`rule`、
//!   `rulePayload`、`upload`、`download`、`start` 与累计流量），其余字段（`providerChains`、GeoIP、`uid` 等）不读取；
//!   端口字段兼容字符串与数字；`connections: null` 视为空列表；响应体上限 4 MiB；
//! - `DELETE /connections/{id}` 关闭指定连接（实测 v1.19.35 恒返回 204，即使 id 不存在），路径段同样编码。
//! - `GET /traffic` 为每秒推送的 chunked JSON 流（`{"up","down","upTotal","downTotal"}`，P4-005）：
//!   由独立无总超时的流式客户端打开（`open_traffic_stream`），只校验状态码，不读取 / 缓存整段响应；
//!   逐行解析与白名单字段读取由 `traffic::service` 完成，空闲超时由调用方控制。

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::models::mihomo::{
    ControllerVersion, DnsQueryOutcome, DnsQueryRecord, DnsQueryReply, MihomoRuntimeConfig,
};

/// Controller 连接超时（回环地址；核心未就绪时应尽快失败）。
const CONNECT_TIMEOUT: Duration = Duration::from_millis(800);
/// 单次请求总超时。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
/// Controller 响应体上限（`/configs` 实际约数 KB，1 MiB 已非常宽裕）。
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
/// `/connections` 响应体上限（连接较多时 JSON 较大；仅白名单字段进入内存）。
const MAX_CONNECTIONS_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
/// 延迟测试请求的本地超时余量：在核心的 `timeout` 之外额外等待，确保优先收到核心自己的 504 响应。
const DELAY_REQUEST_TIMEOUT_MARGIN_MS: u64 = 3000;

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

    /// 代理 / 代理组不存在（HTTP 404）
    #[error("未找到代理或代理组「{0}」")]
    ProxyNotFound(String),

    /// 切换请求被核心拒绝（HTTP 400：目标不可选或该组不支持手动切换）
    #[error("核心拒绝代理切换请求（目标不在可选列表或该组不支持手动切换）")]
    SwitchRejected,

    /// 延迟测试超时（HTTP 504）
    #[error("延迟测试超时（超过 {0} 毫秒）")]
    DelayTimeout(u32),

    /// 延迟测试失败（HTTP 503：节点不可达、连接被拒绝或测试地址无效）
    #[error("延迟测试失败（节点不可达、连接被拒绝或测试地址无效）")]
    DelayFailed,

    /// 延迟测试参数被核心拒绝（HTTP 400）
    #[error("延迟测试参数被核心拒绝")]
    DelayRejected,

    /// 经核心 DNS 查询失败（核心返回非 200 / 未启用 DNS 等；消息已脱敏）
    #[error("经核心 DNS 查询失败：{0}")]
    DnsQueryFailed(String),
}

/// `/proxies` 白名单解析后的单个代理条目（节点或代理组；不含任何凭据字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyEntry {
    pub name: String,
    /// 节点协议或代理组类型（`type` 字段）
    pub kind: String,
    /// 代理组当前选择；节点为 None
    pub now: Option<String>,
    /// 代理组成员列表；节点为空
    pub all: Vec<String>,
    pub alive: Option<bool>,
    pub udp: Option<bool>,
    /// `history` 最后一项的延迟（`0` 表示最近一次测试失败）；无历史记录时为 None
    pub last_delay_ms: Option<u32>,
}

/// `/connections` 白名单投影后的单条活跃连接（不含白名单外的任何响应字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionEntry {
    pub id: String,
    pub network: String,
    pub kind: String,
    pub host: String,
    pub sniff_host: String,
    pub destination_ip: String,
    pub destination_port: String,
    pub source_ip: String,
    pub source_port: String,
    pub process: String,
    pub process_path: String,
    pub rule: String,
    pub rule_payload: String,
    pub chains: Vec<String>,
    pub upload: u64,
    pub download: u64,
    pub start: String,
}

/// `GET /connections` 的白名单投影：累计流量与活跃连接列表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionsSnapshot {
    pub upload_total: u64,
    pub download_total: u64,
    pub connections: Vec<ConnectionEntry>,
}

/// Mihomo Controller 客户端。仅支持回环地址，Secret 只存放在内存中，不实现 `Debug`。
#[derive(Clone)]
pub struct ControllerClient {
    http: reqwest::Client,
    /// 长连接流专用客户端：无总超时（`/traffic` 每秒推送），其余约束与 `http` 相同
    stream_http: reqwest::Client,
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
        let stream_http = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(|err| ControllerError::ClientBuild(err.without_url().to_string()))?;

        Ok(Self {
            http,
            stream_http,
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

    /// `GET /proxies`：读取代理组与节点（只反序列化白名单字段，节点凭据等其余字段不读取）。
    ///
    /// 返回条目顺序按名称排序，保证跨请求稳定（核心返回的 JSON 对象顺序不保证）。
    pub async fn get_proxies(&self) -> Result<Vec<ProxyEntry>, ControllerError> {
        let raw: RawProxiesResponse = self.get_json("/proxies").await?;
        let mut entries: Vec<ProxyEntry> = raw
            .proxies
            .into_iter()
            .map(|(key, proxy)| {
                let last_delay_ms = proxy
                    .history
                    .as_deref()
                    .and_then(|history| history.last())
                    .and_then(|item| item.delay);
                ProxyEntry {
                    // 以映射键为规范名称（Controller 路径参数按它寻址）；值内 name 仅作兜底
                    name: if key.is_empty() {
                        proxy.name.unwrap_or_default()
                    } else {
                        key
                    },
                    kind: proxy.kind.unwrap_or_default(),
                    now: proxy.now,
                    all: proxy.all.unwrap_or_default(),
                    alive: proxy.alive,
                    udp: proxy.udp,
                    last_delay_ms,
                }
            })
            .collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    /// `GET /proxies/{name}/delay?timeout=<ms>&url=<encoded>`：由核心发起真实延迟测试。
    ///
    /// 实测（Mihomo v1.19.35）：成功返回 `200 {"delay": 毫秒}`；超时 `504 {"message":"Timeout"}`；
    /// 节点不可达 / 连接被拒绝 `503`；代理不存在 `404`；参数无效 `400`。
    /// 错误只按状态码分类，不读取或回显响应体。
    pub async fn get_delay(
        &self,
        name: &str,
        url: &str,
        timeout_ms: u32,
    ) -> Result<u32, ControllerError> {
        let mut endpoint = self.proxy_url(&["proxies", name, "delay"])?;
        endpoint
            .query_pairs_mut()
            .append_pair("timeout", &timeout_ms.to_string())
            .append_pair("url", url);

        let response = self
            .http
            .get(endpoint)
            .bearer_auth(&self.secret)
            .timeout(Duration::from_millis(
                u64::from(timeout_ms) + DELAY_REQUEST_TIMEOUT_MARGIN_MS,
            ))
            .send()
            .await
            .map_err(map_transport_error)?;

        let status = response.status();
        if status.is_success() {
            let body = read_limited_body(response, MAX_RESPONSE_BYTES).await?;
            let raw: RawDelayResponse = serde_json::from_slice(&body).map_err(|_| {
                ControllerError::InvalidResponse("延迟响应缺少有效毫秒数".to_string())
            })?;
            return match raw.delay {
                Some(delay) if delay > 0 => Ok(delay),
                _ => Err(ControllerError::InvalidResponse(
                    "延迟响应缺少有效毫秒数".to_string(),
                )),
            };
        }

        Err(match status.as_u16() {
            400 => ControllerError::DelayRejected,
            401 | 403 => ControllerError::Unauthorized(status.as_u16()),
            404 => ControllerError::ProxyNotFound(name.to_string()),
            503 => ControllerError::DelayFailed,
            504 => ControllerError::DelayTimeout(timeout_ms),
            other => ControllerError::HttpStatus(other),
        })
    }

    /// `PUT /proxies/{group}`，请求体 `{"name":"<target>"}`：切换 Selector 组当前节点。
    ///
    /// 实测成功返回 `204 No Content`；目标不可选 / 非 Selector 返回 `400`；组不存在返回 `404`。
    pub async fn update_selector(&self, group: &str, target: &str) -> Result<(), ControllerError> {
        let endpoint = self.proxy_url(&["proxies", group])?;
        let response = self
            .http
            .put(endpoint)
            .bearer_auth(&self.secret)
            .json(&serde_json::json!({ "name": target }))
            .send()
            .await
            .map_err(map_transport_error)?;

        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        Err(match status.as_u16() {
            400 => ControllerError::SwitchRejected,
            401 | 403 => ControllerError::Unauthorized(status.as_u16()),
            404 => ControllerError::ProxyNotFound(group.to_string()),
            other => ControllerError::HttpStatus(other),
        })
    }

    /// `GET /dns/query?name=<域名>&type=<记录类型>`：经核心 DNS 查询（要求运行配置启用 `dns`）。
    ///
    /// 实测（Mihomo v1.19.35）：成功 `200` 返回 DNS JSON（`Status` 与 `Answer[].data`）；
    /// DNS 未启用 / 解析超时返回 `500 {"message":"..."}`。
    /// 只提取状态码与答案文本；错误消息受限读取并脱敏、截断后返回，不转发原始响应体。
    pub async fn query_dns(
        &self,
        name: &str,
        record_type: &str,
    ) -> Result<DnsQueryOutcome, ControllerError> {
        let raw = self.fetch_dns_json(name, record_type).await?;
        let reply = parse_dns_reply(&raw);
        Ok(DnsQueryOutcome {
            status: reply.status,
            answers: reply
                .answers
                .into_iter()
                .map(|record| crate::security::redact::truncate_chars(&record.data, 120))
                .filter(|text| !text.is_empty())
                .collect(),
        })
    }

    /// 与 [`Self::query_dns`] 相同的请求与错误分类，返回逐条答案（名称 / 类型 / TTL / 数据）。
    pub async fn query_dns_records(
        &self,
        name: &str,
        record_type: &str,
    ) -> Result<DnsQueryReply, ControllerError> {
        let raw = self.fetch_dns_json(name, record_type).await?;
        Ok(parse_dns_reply(&raw))
    }

    /// `GET /connections`：读取当前活跃连接（白名单字段）与核心累计流量。
    ///
    /// 实测（Mihomo v1.19.35）：需要 Bearer；成功 `200`
    /// `{"downloadTotal":…,"uploadTotal":…,"connections":[…],"memory":0}`；
    /// 无连接时 `connections` 为 `null`；`metadata.sourcePort` / `destinationPort` 为字符串。
    pub async fn get_connections(&self) -> Result<ConnectionsSnapshot, ControllerError> {
        let url = format!("{}/connections", self.base_url);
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

        let body = read_limited_body(response, MAX_CONNECTIONS_RESPONSE_BYTES).await?;
        let raw: RawConnectionsResponse = serde_json::from_slice(&body).map_err(|_| {
            ControllerError::InvalidResponse("连接列表响应无法解析".to_string())
        })?;
        let connections = raw
            .connections
            .unwrap_or_default()
            .into_iter()
            .map(|item| {
                let meta = item.metadata.unwrap_or_default();
                ConnectionEntry {
                    id: item.id,
                    network: meta.network,
                    kind: meta.kind,
                    host: meta.host,
                    sniff_host: meta.sniff_host,
                    destination_ip: meta.destination_ip,
                    destination_port: meta.destination_port,
                    source_ip: meta.source_ip,
                    source_port: meta.source_port,
                    process: meta.process,
                    process_path: meta.process_path,
                    rule: item.rule,
                    rule_payload: item.rule_payload,
                    chains: item.chains,
                    upload: item.upload,
                    download: item.download,
                    start: item.start,
                }
            })
            .collect();
        Ok(ConnectionsSnapshot {
            upload_total: raw.upload_total,
            download_total: raw.download_total,
            connections,
        })
    }

    /// `DELETE /connections/{id}`：关闭指定活跃连接。
    ///
    /// 实测（Mihomo v1.19.35）：存在 / 不存在 / 非 UUID / 超长 id 均返回 `204`（不存在也视为成功）；
    /// 关闭后连接立即从 `/connections` 消失。`401 / 403` 归类为鉴权失败，其余非 2xx 归类为 `HttpStatus`。
    pub async fn close_connection(&self, id: &str) -> Result<(), ControllerError> {
        let endpoint = self.proxy_url(&["connections", id])?;
        let response = self
            .http
            .delete(endpoint)
            .bearer_auth(&self.secret)
            .send()
            .await
            .map_err(map_transport_error)?;

        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        Err(match status.as_u16() {
            401 | 403 => ControllerError::Unauthorized(status.as_u16()),
            other => ControllerError::HttpStatus(other),
        })
    }

    /// `GET /traffic`：打开核心的实时流量推送流（chunked JSON 行，每秒一条）。
    ///
    /// 实测（Mihomo v1.19.35）：需要 Bearer（未授权 `401`）；成功 `200 application/json`、
    /// `Transfer-Encoding: chunked`，持续推送 `{"up":…,"down":…,"upTotal":…,"downTotal":…}`。
    /// 本方法只建立连接并检查状态码；不读取错误响应体，流的逐行解析与空闲超时由调用方负责。
    pub async fn open_traffic_stream(&self) -> Result<reqwest::Response, ControllerError> {
        let response = self
            .stream_http
            .get(format!("{}/traffic", self.base_url))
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
        Ok(response)
    }

    /// 发起 `/dns/query` 请求并做状态码分类 / 错误脱敏，返回 200 响应的 JSON。
    async fn fetch_dns_json(
        &self,
        name: &str,
        record_type: &str,
    ) -> Result<serde_json::Value, ControllerError> {
        let mut url = reqwest::Url::parse(&self.base_url).map_err(|err| {
            ControllerError::ClientBuild(format!("Controller 地址无效：{err}"))
        })?;
        url.set_path("/dns/query");
        url.query_pairs_mut()
            .append_pair("name", name)
            .append_pair("type", record_type);

        let response = self
            .http
            .get(url)
            .bearer_auth(&self.secret)
            // DNS 首次解析可能较慢（DoH / 回退），在客户端基础超时之外单独放宽
            .timeout(Duration::from_secs(8))
            .send()
            .await
            .map_err(map_transport_error)?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(ControllerError::Unauthorized(status.as_u16()));
        }
        if !status.is_success() {
            let message = match read_limited_body(response, MAX_RESPONSE_BYTES).await {
                Ok(body) => {
                    let text = String::from_utf8_lossy(&body);
                    let parsed = serde_json::from_str::<serde_json::Value>(&text)
                        .ok()
                        .and_then(|value| {
                            value
                                .get("message")
                                .and_then(|inner| inner.as_str())
                                .map(str::to_string)
                        })
                        .unwrap_or_else(|| text.trim().to_string());
                    let redacted = crate::security::redact::sanitize_log_line(
                        &parsed,
                        &[self.secret.as_str()],
                    );
                    crate::security::redact::truncate_chars(&redacted, 160)
                }
                Err(_) => String::new(),
            };
            return Err(ControllerError::DnsQueryFailed(if message.is_empty() {
                format!("HTTP {}", status.as_u16())
            } else {
                format!("{message}（HTTP {}）", status.as_u16())
            }));
        }

        let body = read_limited_body(response, MAX_RESPONSE_BYTES).await?;
        serde_json::from_slice(&body).map_err(|_| {
            ControllerError::InvalidResponse("DNS 查询响应无法解析".to_string())
        })
    }

    /// 构造 `/proxies/...` 回环地址：路径段按 URL segment 规则编码（含 `/`、空格、中文）。
    fn proxy_url(&self, segments: &[&str]) -> Result<reqwest::Url, ControllerError> {
        let mut url = reqwest::Url::parse(&self.base_url).map_err(|err| {
            ControllerError::ClientBuild(format!("Controller 地址无效：{err}"))
        })?;
        {
            let mut path = url.path_segments_mut().map_err(|_| {
                ControllerError::ClientBuild("Controller 地址无法作为路径基址".to_string())
            })?;
            path.pop_if_empty();
            for segment in segments {
                path.push(segment);
            }
        }
        Ok(url)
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

        let body = read_limited_body(response, MAX_RESPONSE_BYTES).await?;
        serde_json::from_slice(&body)
            .map_err(|err| ControllerError::InvalidResponse(err.to_string()))
    }
}

/// 解析 `/dns/query` 的 DNS JSON（仅白名单字段）：`Status` 与 `Answer[]` 的
/// `name` / `type` / `TTL` / `data`。答案文本经单行化脱敏并截断（上限 512 字符）。
fn parse_dns_reply(raw: &serde_json::Value) -> DnsQueryReply {
    let status = raw
        .get("Status")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(-1);
    let answers = raw
        .get("Answer")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let data_raw = item
                        .get("data")
                        .and_then(serde_json::Value::as_str)?
                        .trim();
                    if data_raw.is_empty() {
                        return None;
                    }
                    let name_raw = item
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    let record_type = item
                        .get("type")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0)
                        .min(u32::MAX as u64) as u32;
                    let ttl = item
                        .get("TTL")
                        .and_then(serde_json::Value::as_u64)
                        .map(|value| value.min(u32::MAX as u64) as u32);
                    let name = crate::security::redact::truncate_chars(
                        &crate::security::redact::sanitize_log_line(name_raw.trim(), &[]),
                        255,
                    );
                    let data = crate::security::redact::truncate_chars(
                        &crate::security::redact::sanitize_log_line(data_raw, &[]),
                        512,
                    );
                    Some(DnsQueryRecord {
                        name,
                        record_type,
                        ttl,
                        data,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    DnsQueryReply { status, answers }
}

/// `/connections` 原始响应结构：只声明白名单字段，其余字段（`providerChains`、GeoIP、`uid` 等）由 serde 忽略。
#[derive(Debug, Deserialize)]
struct RawConnectionsResponse {
    #[serde(default, rename = "uploadTotal")]
    upload_total: u64,
    #[serde(default, rename = "downloadTotal")]
    download_total: u64,
    #[serde(default)]
    connections: Option<Vec<RawConnection>>,
}

#[derive(Debug, Deserialize)]
struct RawConnection {
    #[serde(default)]
    id: String,
    #[serde(default)]
    metadata: Option<RawConnectionMetadata>,
    #[serde(default)]
    upload: u64,
    #[serde(default)]
    download: u64,
    #[serde(default)]
    start: String,
    #[serde(default)]
    chains: Vec<String>,
    #[serde(default)]
    rule: String,
    #[serde(default, rename = "rulePayload")]
    rule_payload: String,
}

/// 连接 `metadata` 的白名单字段（目标 / 来源 / 进程）；其余字段不反序列化。
#[derive(Debug, Default, Deserialize)]
struct RawConnectionMetadata {
    #[serde(default)]
    network: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default, rename = "sourceIP")]
    source_ip: String,
    #[serde(default, rename = "sourcePort", deserialize_with = "de_text")]
    source_port: String,
    #[serde(default, rename = "destinationIP")]
    destination_ip: String,
    #[serde(default, rename = "destinationPort", deserialize_with = "de_text")]
    destination_port: String,
    #[serde(default)]
    host: String,
    #[serde(default, rename = "sniffHost")]
    sniff_host: String,
    #[serde(default)]
    process: String,
    #[serde(default, rename = "processPath")]
    process_path: String,
}

/// 将 JSON 字符串 / 数字 / null 统一转为字符串。
/// Mihomo 的端口字段在不同版本可能为字符串（v1.19.35 实测为 `"49683"`）或数字。
fn de_text<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::String(text) => text,
        serde_json::Value::Number(number) => number.to_string(),
        _ => String::new(),
    })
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

/// `/proxies` 的原始响应结构。只声明白名单字段，其余字段（凭据、配置细节等）由 serde 忽略，
/// 不会被读取、保存或转发。
#[derive(Debug, Deserialize)]
struct RawProxiesResponse {
    #[serde(default)]
    proxies: std::collections::BTreeMap<String, RawProxy>,
}

#[derive(Debug, Deserialize)]
struct RawProxy {
    #[serde(default)]
    name: Option<String>,
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    now: Option<String>,
    #[serde(default)]
    all: Option<Vec<String>>,
    #[serde(default)]
    history: Option<Vec<RawHistoryItem>>,
    #[serde(default)]
    alive: Option<bool>,
    #[serde(default)]
    udp: Option<bool>,
}

/// `history` 数组项：仅读取白名单字段 `delay`（毫秒，0 表示失败）。
#[derive(Debug, Deserialize)]
struct RawHistoryItem {
    #[serde(default)]
    delay: Option<u32>,
}

/// `GET /proxies/{name}/delay` 成功响应（`{"delay": 毫秒}`）。
#[derive(Debug, Deserialize)]
struct RawDelayResponse {
    #[serde(default)]
    delay: Option<u32>,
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

async fn read_limited_body(
    mut response: reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, ControllerError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(map_transport_error)? {
        if body.len() + chunk.len() > limit {
            return Err(ControllerError::InvalidResponse(format!(
                "响应体超过 {limit} 字节上限"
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
                let mut header_end: Option<usize> = None;
                loop {
                    let read = stream.read(&mut buf).unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buf[..read]);
                    if header_end.is_none() {
                        header_end = request
                            .windows(4)
                            .position(|window| window == b"\r\n\r\n")
                            .map(|pos| pos + 4);
                    }
                    if let Some(end) = header_end {
                        let head = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                        let content_length = head
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .and_then(|value| value.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if request.len() >= end + content_length {
                            break;
                        }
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

    #[tokio::test]
    async fn reads_proxies_whitelist_and_ignores_credential_fields() {
        let secret = "0123456789abcdef0123456789abcdef";
        let stub = spawn_stub(vec![
            (
                200,
                r#"{"proxies":{
                    "PROXY":{"name":"PROXY","type":"Selector","now":"节点 A","all":["节点 A","DIRECT"],"alive":true,"udp":false},
                    "节点 A":{"name":"节点 A","type":"Shadowsocks","alive":false,"udp":true,
                        "history":[{"time":"t1","delay":40},{"time":"t2","delay":93}],
                        "password":"pw-secret","uuid":"uuid-secret","private-key":"pk-secret","ws-opts":{"headers":{"Host":"h"}},"sni":"sni-secret"},
                    "失败节点":{"name":"失败节点","type":"Http","alive":false,"history":[{"time":"t3","delay":0}]},
                    "DIRECT":{"name":"DIRECT","type":"Direct","alive":true,"udp":true,"history":[]}
                }}"#,
            ),
        ]);
        let client =
            ControllerClient::new(stub.port, secret.to_string()).expect("创建客户端失败");

        let entries = client.get_proxies().await.expect("应解析 /proxies");
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["DIRECT", "PROXY", "失败节点", "节点 A"]);

        let proxy = entries.iter().find(|entry| entry.name == "PROXY").unwrap();
        assert_eq!(proxy.kind, "Selector");
        assert_eq!(proxy.now.as_deref(), Some("节点 A"));
        assert_eq!(proxy.all, vec!["节点 A", "DIRECT"]);
        assert_eq!(proxy.alive, Some(true));
        assert_eq!(proxy.last_delay_ms, None);

        let node = entries.iter().find(|entry| entry.name == "节点 A").unwrap();
        assert_eq!(node.kind, "Shadowsocks");
        assert_eq!(node.now, None);
        assert!(node.all.is_empty());
        assert_eq!(node.alive, Some(false));
        assert_eq!(node.udp, Some(true));
        assert_eq!(node.last_delay_ms, Some(93), "应取 history 最后一项");

        let failed = entries.iter().find(|entry| entry.name == "失败节点").unwrap();
        assert_eq!(failed.last_delay_ms, Some(0), "失败记录以 0 表示");

        let captured = stub.handle.join().expect("桩服务线程异常");
        assert!(captured[0].starts_with("GET /proxies HTTP/1.1\r\n"));
        assert!(captured[0]
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {secret}")));

        // 额外敏感字段不会被解析进结构（Debug 输出也不应出现）
        let debug = format!("{entries:?}");
        for forbidden in ["pw-secret", "uuid-secret", "pk-secret", "sni-secret"] {
            assert!(!debug.contains(forbidden), "Debug 输出泄露了 {forbidden}: {debug}");
        }
    }

    #[tokio::test]
    async fn delay_reports_real_milliseconds_and_classifies_failures() {
        let secret = "0123456789abcdef0123456789abcdef";
        let stub = spawn_stub(vec![
            (200, r#"{"delay":128}"#),
            (504, r#"{"message":"Timeout"}"#),
            (503, r#"{"message":"An error occurred in the delay test"}"#),
            (404, r#"{"message":"Resource not found"}"#),
            (400, r#"{"message":"Body invalid"}"#),
            (401, r#"{"message":"Unauthorized"}"#),
            (200, r#"{"delay":0}"#),
        ]);
        let client =
            ControllerClient::new(stub.port, secret.to_string()).expect("创建客户端失败");
        let url = "http://example.com/generate_204";

        assert_eq!(
            client.get_delay("测试 节点/一", url, 1500).await.unwrap(),
            128
        );

        let timeout = client.get_delay("超时节点", url, 1500).await.unwrap_err();
        assert_eq!(timeout, ControllerError::DelayTimeout(1500));
        assert!(timeout.to_string().contains("超时"), "{timeout}");

        let failed = client.get_delay("拒绝节点", url, 1500).await.unwrap_err();
        assert_eq!(failed, ControllerError::DelayFailed);
        let failed_text = failed.to_string();
        assert!(
            !failed_text.contains("An error occurred"),
            "不得回显原始响应体：{failed_text}"
        );

        let missing = client.get_delay("不存在", url, 1500).await.unwrap_err();
        assert_eq!(missing, ControllerError::ProxyNotFound("不存在".to_string()));

        let rejected = client.get_delay("节点", url, 1500).await.unwrap_err();
        assert_eq!(rejected, ControllerError::DelayRejected);

        let unauthorized = client.get_delay("节点", url, 1500).await.unwrap_err();
        assert_eq!(unauthorized, ControllerError::Unauthorized(401));

        match client.get_delay("节点", url, 1500).await {
            Err(ControllerError::InvalidResponse(message)) => {
                assert!(message.contains("有效毫秒"), "{message}");
            }
            other => panic!("delay=0 应视为无效响应，实际：{other:?}"),
        }

        let captured = stub.handle.join().expect("桩服务线程异常");
        assert_eq!(captured.len(), 7);
        let first_line = captured[0].lines().next().unwrap_or("");
        assert!(
            first_line.starts_with(
                "GET /proxies/%E6%B5%8B%E8%AF%95%20%E8%8A%82%E7%82%B9%2F%E4%B8%80/delay?"
            ),
            "名称应按路径段编码：{first_line}"
        );
        assert!(first_line.contains("timeout=1500"), "{first_line}");
        assert!(
            first_line.contains("url=http%3A%2F%2Fexample.com%2Fgenerate_204"),
            "测速地址应作为查询参数编码：{first_line}"
        );
        for request in &captured {
            let lower = request.to_ascii_lowercase();
            assert!(
                lower.contains(&format!("authorization: bearer {secret}")),
                "缺少 Bearer 头：{request}"
            );
            assert!(
                !request.contains(&format!("{secret}=")) && !request.contains(&format!("/{secret}")),
                "Secret 不得出现在路径或查询参数中：{request}"
            );
            // 错误分类不读取响应体，自然也不会出现响应体或 Secret
        }
        let first = captured[0].clone();
        assert!(first.contains("host: 127.0.0.1:") || first.contains("Host: 127.0.0.1:"));
    }

    #[tokio::test]
    async fn selector_switch_sends_encoded_path_utf8_body_and_classifies_errors() {
        let secret = "0123456789abcdef0123456789abcdef";
        let stub = spawn_stub(vec![
            (204, ""),
            (400, r#"{"message":"Selector update error: proxy not exist"}"#),
            (400, r#"{"message":"Must be a Selector"}"#),
            (404, r#"{"message":"Resource not found"}"#),
            (401, r#"{"message":"Unauthorized"}"#),
        ]);
        let client =
            ControllerClient::new(stub.port, secret.to_string()).expect("创建客户端失败");

        client
            .update_selector("测试 组/一", "节点 / 甲")
            .await
            .expect("204 应视为切换成功");

        assert_eq!(
            client.update_selector("PROXY", "不存在").await.unwrap_err(),
            ControllerError::SwitchRejected
        );
        assert_eq!(
            client.update_selector("AUTO", "节点").await.unwrap_err(),
            ControllerError::SwitchRejected
        );
        assert_eq!(
            client.update_selector("缺失组", "节点").await.unwrap_err(),
            ControllerError::ProxyNotFound("缺失组".to_string())
        );
        assert_eq!(
            client.update_selector("PROXY", "节点").await.unwrap_err(),
            ControllerError::Unauthorized(401)
        );

        let captured = stub.handle.join().expect("桩服务线程异常");
        let first = &captured[0];
        let (head, body) = first.split_once("\r\n\r\n").expect("应捕获请求体");
        assert!(
            head.starts_with(
                "PUT /proxies/%E6%B5%8B%E8%AF%95%20%E7%BB%84%2F%E4%B8%80 HTTP/1.1\r\n"
            ),
            "组名应按路径段编码：{head}"
        );
        let lower = head.to_ascii_lowercase();
        assert!(lower.contains(&format!("authorization: bearer {secret}")));
        assert!(lower.contains("content-type: application/json"));
        let parsed: serde_json::Value = serde_json::from_str(body).expect("请求体应为 JSON");
        assert_eq!(parsed, serde_json::json!({ "name": "节点 / 甲" }), "请求体：{body}");
    }

    #[test]
    fn parse_dns_reply_extracts_status_and_answer_records() {
        let raw = serde_json::json!({
            "Status": 0,
            "Answer": [
                { "name": "www.example.test.", "type": 1, "TTL": 30, "data": "10.0.0.1" },
                { "name": "www.example.test.", "type": 5, "TTL": 60, "data": "alias.example.test." },
                { "name": "bad", "type": 16, "data": "  " },
                { "name": "txt.example.test.", "type": 16, "data": "v=spf1\n-all" }
            ]
        });
        let reply = parse_dns_reply(&raw);
        assert_eq!(reply.status, 0);
        assert_eq!(reply.answers.len(), 3, "空白 data 应被忽略");
        assert_eq!(reply.answers[0].record_type, 1);
        assert_eq!(reply.answers[0].ttl, Some(30));
        assert_eq!(reply.answers[0].data, "10.0.0.1");
        assert_eq!(reply.answers[1].record_type, 5);
        assert_eq!(reply.answers[1].data, "alias.example.test.");
        assert!(!reply.answers[2].data.contains('\n'), "答案文本应单行化");

        let empty = parse_dns_reply(&serde_json::json!({ "Status": 3 }));
        assert_eq!(empty.status, 3);
        assert!(empty.answers.is_empty());
        let missing = parse_dns_reply(&serde_json::json!({}));
        assert_eq!(missing.status, -1);
    }

    #[tokio::test]
    async fn query_dns_records_returns_answers_and_redacts_error_messages() {
        let secret = "0123456789abcdef0123456789abcdef";
        let stub = spawn_stub(vec![
            (
                200,
                r#"{"Status":0,"Answer":[{"name":"a.example.test.","type":1,"TTL":30,"data":"10.0.0.9"}]}"#,
            ),
            (
                500,
                r#"{"message":"all DNS requests failed: token 0123456789abcdef0123456789abcdef rejected"}"#,
            ),
        ]);
        let client =
            ControllerClient::new(stub.port, secret.to_string()).expect("创建客户端失败");

        let reply = client
            .query_dns_records("a.example.test", "A")
            .await
            .expect("应解析 DNS 答案");
        assert_eq!(reply.status, 0);
        assert_eq!(reply.answers.len(), 1);
        assert_eq!(reply.answers[0].name, "a.example.test.");
        assert_eq!(reply.answers[0].record_type, 1);
        assert_eq!(reply.answers[0].ttl, Some(30));
        assert_eq!(reply.answers[0].data, "10.0.0.9");

        let err = client
            .query_dns_records("down.example.test", "AAAA")
            .await
            .expect_err("HTTP 500 应归类为 DnsQueryFailed");
        assert!(matches!(err, ControllerError::DnsQueryFailed(_)), "{err:?}");
        let text = err.to_string();
        assert!(text.contains("all DNS requests failed"), "{text}");
        assert!(text.contains("HTTP 500"), "{text}");
        assert!(!text.contains(secret), "错误信息不得包含 Secret：{text}");

        // 原有 query_dns 行为保持：纯文本答案列表
        let captured = stub.handle.join().expect("桩服务线程异常");
        assert_eq!(captured.len(), 2);
        assert!(captured[0].starts_with("GET /dns/query?name=a.example.test&type=A HTTP/1.1"));
        assert!(captured[1].starts_with("GET /dns/query?name=down.example.test&type=AAAA HTTP/1.1"));
        assert!(captured
            .iter()
            .all(|request| request.to_ascii_lowercase().contains(&format!("authorization: bearer {secret}"))));
    }

    #[tokio::test]
    async fn reads_connections_whitelist_and_tolerates_null_ports_and_totals() {
        let secret = "0123456789abcdef0123456789abcdef";
        let stub = spawn_stub(vec![
            (
                200,
                r#"{"downloadTotal":8192,"uploadTotal":4096,"memory":0,"connections":[
                    {"id":"11111111-2222-3333-4444-555555555555",
                     "metadata":{"network":"tcp","type":"HTTP","sourceIP":"127.0.0.1","sourcePort":"49683",
                        "destinationIP":"127.0.0.1","destinationPort":"19100","host":"slow.test",
                        "dnsMode":"hosts","process":"curl.exe","processPath":"C://Windows//System32//curl.exe",
                        "sniffHost":"sniff.test","uid":0,"specialProxy":"socks-secret-proxy","inboundUser":"user-secret"},
                     "upload":120,"download":340,"start":"2026-12-27T18:37:46.3310061+08:00",
                     "chains":["TEST-NODE","PROXY"],"providerChains":["provider-secret"],
                     "rule":"Domain","rulePayload":"slow.test"},
                    {"id":"22222222-3333-4444-5555-666666666666",
                     "metadata":{"network":"udp","type":"Socks5","sourceIP":"::1","sourcePort":55555,
                        "destinationIP":"8.8.8.8","destinationPort":53,"host":"","process":"node.exe",
                        "processPath":"D://app//node.exe"},
                     "upload":10,"download":20,"start":"2026-12-27T10:37:46Z",
                     "chains":["DIRECT"],"rule":"Match","rulePayload":""},
                    {"id":"33333333-4444-5555-6666-777777777777","upload":1,"download":2}
                ]}"#,
            ),
            (
                200,
                r#"{"downloadTotal":100,"uploadTotal":50,"connections":null,"memory":0}"#,
            ),
        ]);
        let client =
            ControllerClient::new(stub.port, secret.to_string()).expect("创建客户端失败");

        let snapshot = client.get_connections().await.expect("应解析连接列表");
        assert_eq!(snapshot.upload_total, 4096);
        assert_eq!(snapshot.download_total, 8192);
        assert_eq!(snapshot.connections.len(), 3, "应保留核心返回顺序");

        let first = &snapshot.connections[0];
        assert_eq!(first.id, "11111111-2222-3333-4444-555555555555");
        assert_eq!(first.network, "tcp");
        assert_eq!(first.kind, "HTTP");
        assert_eq!(first.host, "slow.test");
        assert_eq!(first.sniff_host, "sniff.test");
        assert_eq!(first.destination_ip, "127.0.0.1");
        assert_eq!(first.destination_port, "19100");
        assert_eq!(first.source_ip, "127.0.0.1");
        assert_eq!(first.source_port, "49683");
        assert_eq!(first.process, "curl.exe");
        assert_eq!(first.process_path, "C://Windows//System32//curl.exe");
        assert_eq!(first.rule, "Domain");
        assert_eq!(first.rule_payload, "slow.test");
        assert_eq!(first.chains, vec!["TEST-NODE", "PROXY"]);
        assert_eq!(first.upload, 120);
        assert_eq!(first.download, 340);
        assert_eq!(first.start, "2026-12-27T18:37:46.3310061+08:00");

        let second = &snapshot.connections[1];
        assert_eq!(second.source_port, "55555", "数字端口应转为字符串");
        assert_eq!(second.destination_port, "53", "数字端口应转为字符串");
        assert_eq!(second.source_ip, "::1");

        let third = &snapshot.connections[2];
        assert!(third.host.is_empty(), "缺失 metadata 时字段应为空");
        assert!(third.chains.is_empty());
        assert_eq!(third.upload, 1);

        let debug = format!("{snapshot:?}");
        for forbidden in ["socks-secret-proxy", "user-secret", "provider-secret", "dnsMode"] {
            assert!(!debug.contains(forbidden), "白名单外字段不应进入结构：{forbidden}");
        }

        let empty = client.get_connections().await.expect("connections=null 应视为空列表");
        assert!(empty.connections.is_empty());
        assert_eq!(empty.upload_total, 50);
        assert_eq!(empty.download_total, 100);

        let captured = stub.handle.join().expect("桩服务线程异常");
        assert_eq!(captured.len(), 2);
        for request in &captured {
            assert!(
                request.starts_with("GET /connections HTTP/1.1\r\n"),
                "请求行异常：{request}"
            );
            let lower = request.to_ascii_lowercase();
            assert!(lower.contains(&format!("authorization: bearer {secret}")));
            assert!(!lower.contains("token="), "Secret 不得出现在查询参数：{request}");
        }
    }

    #[tokio::test]
    async fn close_connection_sends_delete_encoded_path_and_classifies_errors() {
        let secret = "0123456789abcdef0123456789abcdef";
        let stub = spawn_stub(vec![
            (204, ""),
            (204, ""),
            (401, r#"{"message":"Unauthorized"}"#),
            (500, r#"{"message":"boom"}"#),
        ]);
        let client =
            ControllerClient::new(stub.port, secret.to_string()).expect("创建客户端失败");

        client
            .close_connection("11111111-2222-3333-4444-555555555555")
            .await
            .expect("204 应视为关闭成功");
        client
            .close_connection("id/含 空格")
            .await
            .expect("路径段应被编码并成功关闭");

        assert_eq!(
            client.close_connection("任意").await.unwrap_err(),
            ControllerError::Unauthorized(401)
        );
        match client.close_connection("任意").await {
            Err(ControllerError::HttpStatus(500)) => {}
            other => panic!("HTTP 500 应归类为 HttpStatus(500)，实际：{other:?}"),
        }

        let captured = stub.handle.join().expect("桩服务线程异常");
        assert_eq!(captured.len(), 4);
        assert!(
            captured[0].starts_with("DELETE /connections/11111111-2222-3333-4444-555555555555 HTTP/1.1\r\n"),
            "请求行异常：{}",
            captured[0]
        );
        assert!(
            captured[1].starts_with("DELETE /connections/id%2F%E5%90%AB%20%E7%A9%BA%E6%A0%BC HTTP/1.1\r\n"),
            "连接 ID 应按路径段编码：{}",
            captured[1]
        );
        for request in &captured {
            let lower = request.to_ascii_lowercase();
            assert!(lower.contains(&format!("authorization: bearer {secret}")));
            assert!(
                !request.contains(&format!("{secret}=")) && !request.contains(&format!("/{secret}")),
                "Secret 不得出现在路径或查询参数中：{request}"
            );
        }
    }
}
