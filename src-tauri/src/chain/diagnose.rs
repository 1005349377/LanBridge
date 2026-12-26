//! 链路诊断与出口 IP 检测（P4-002）。
//!
//! 关键约束：
//! - 诊断完全基于真实能力：真实临时 Mihomo 进程（独立 `-d` 目录 / 端口 / Secret）按当前链路定义
//!   物化派生节点与链组，经每跳前缀的独立 `listeners[]` 与混合端口发起真实 HTTP / TLS / DNS 请求；
//!   逐跳 TCP 与出口 IP（直连）由本机真实发起；
//! - 诊断只读运行配置源与数据库链路定义，不写 `config.yaml` / `override.yaml` / 数据库，
//!   不要求主核心运行，也不影响运行中的主核心；
//! - 日志与错误信息不包含节点凭据、Controller Secret 或完整配置；临时目录在结束后删除。
//!
//! 真实 Mihomo v1.19.35 前置实验（`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-experiment/`）：
//! - `listeners[]` 支持 `type: mixed` + `proxy: <派生节点名>`，可按「上游 1 前缀 / 上游 2 前缀 /
//!   出口前缀」分别路由并验证逐跳转发顺序；
//! - `GET /dns/query?name=...&type=A` 在 `dns.enable: true` 时返回 DNS JSON（`Answer[].data`）；
//! - 临时工作目录必须包含内置 geodata（`geodata::ensure_installed`），否则核心启动失败；
//! - 复制运行配置 `dns` 段时必须移除 `listen`，否则与主核心的 DNS 监听端口冲突。

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use serde_yaml_ng::{Mapping, Value};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::Database;
use crate::geodata;
use crate::mihomo::binary;
use crate::mihomo::config as mihomo_config;
use crate::mihomo::controller::ControllerClient;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::chain::{
    ChainConfig, ChainDiagDns, ChainDiagExitIp, ChainDiagHop, ChainDiagHopRole, ChainDiagIpProbe,
    ChainDiagLogEntry, ChainDiagLogLevel, ChainDiagStep, ChainDiagTls, ChainDiagnosis, ExitIpReport,
};
use crate::profiles::service as profile_service;
use crate::profiles::ProfilePaths;
use crate::security::redact;

use super::materialize::plan_chains;
use super::service;
use super::validate::derived_names;

/// 逐跳前缀 / 连通性探测使用的 HTTP 测试地址（与默认延迟测试地址一致）
pub const DIAG_CONNECTIVITY_URL: &str = "http://www.gstatic.com/generate_204";
/// TLS 检测使用的 HTTPS 测试地址（真实 TCP + TLS 握手 + HTTP）
pub const DIAG_TLS_URL: &str = "https://www.gstatic.com/generate_204";
/// 诊断 DNS 检测查询的域名与记录类型
pub const DIAG_DNS_NAME: &str = "www.gstatic.com";
pub const DIAG_DNS_TYPE: &str = "A";

/// 逐跳直连 TCP 探测总超时
const TCP_CONNECT_TIMEOUT: Duration = Duration::from_millis(3000);
/// 前缀路径 HTTP 探测超时
const PATH_PROBE_TIMEOUT: Duration = Duration::from_millis(8000);
/// TLS 检测超时
const TLS_PROBE_TIMEOUT: Duration = Duration::from_millis(8000);
/// 单个出口 IP 回显端点超时
const IP_PROBE_TIMEOUT: Duration = Duration::from_millis(6000);
/// 临时诊断核心就绪等待上限
const DIAG_READY_TIMEOUT: Duration = Duration::from_millis(6000);
/// 出口 IP 回显响应体大小上限
const IP_ECHO_MAX_BYTES: usize = 2048;

/// 出口 IP 回显端点（按顺序尝试；HTTPS 优先，纯 HTTP JSON 作为兼容回退）。
#[derive(Debug, Clone, Copy)]
pub struct IpEchoEndpoint {
    pub url: &'static str,
    pub host: &'static str,
}

/// 实测（2026-12-26）：`ipinfo.io` 纯文本、`ip-api.com` JSON `query` 可用；
/// `api.ipify.org` 在当前网络被重置，保留作最后回退。
pub const IP_ECHO_ENDPOINTS: &[IpEchoEndpoint] = &[
    IpEchoEndpoint {
        url: "https://ipinfo.io/ip",
        host: "ipinfo.io",
    },
    IpEchoEndpoint {
        url: "http://ip-api.com/json/?fields=query",
        host: "ip-api.com",
    },
    IpEchoEndpoint {
        url: "https://api.ipify.org/?format=json",
        host: "api.ipify.org",
    },
];

fn chain_err(message: impl Into<String>) -> AppError {
    AppError::Chain(message.into())
}

fn log_entry(logs: &mut Vec<ChainDiagLogEntry>, level: ChainDiagLogLevel, message: impl Into<String>) {
    logs.push(ChainDiagLogEntry {
        time_ms: now_ms(),
        level,
        message: redact::truncate_chars(&message.into(), 400),
    });
}

fn step_ok(latency_ms: u64, status: Option<u16>) -> ChainDiagStep {
    ChainDiagStep {
        ok: true,
        latency_ms: Some(latency_ms),
        status,
        error: None,
    }
}

fn step_err(error: impl Into<String>) -> ChainDiagStep {
    ChainDiagStep {
        ok: false,
        latency_ms: None,
        status: None,
        error: Some(redact::truncate_chars(&error.into(), 240)),
    }
}

fn failed_probe(error: impl Into<String>) -> ChainDiagIpProbe {
    ChainDiagIpProbe {
        ok: false,
        ip: None,
        latency_ms: None,
        target: None,
        error: Some(redact::truncate_chars(&error.into(), 300)),
    }
}

/* --------------------------------- 纯函数：解析 / 配置生成 --------------------------------- */

fn mapping_get<'a>(map: &'a Mapping, key: &str) -> Option<&'a Value> {
    map.iter()
        .find(|(name, _)| {
            name.as_str()
                .map(|text| text.eq_ignore_ascii_case(key))
                .unwrap_or(false)
        })
        .map(|(_, value)| value)
}

fn strip_key_ci(map: &mut Mapping, key: &str) {
    let found = map
        .keys()
        .filter_map(Value::as_str)
        .find(|name| name.eq_ignore_ascii_case(key))
        .map(str::to_string);
    if let Some(found) = found {
        map.remove(Value::from(found));
    }
}

fn yaml_port(value: &Value) -> Option<u16> {
    let number = value
        .as_u64()
        .or_else(|| value.as_str()?.trim().parse::<u64>().ok())?;
    u16::try_from(number).ok().filter(|port| *port != 0)
}

fn parse_base_value(base_candidate: &str) -> Result<Value, String> {
    serde_yaml_ng::from_str::<Value>(base_candidate).map_err(|err| {
        format!(
            "解析当前基础配置失败：{}",
            redact::truncate_chars(&err.to_string(), 160)
        )
    })
}

#[derive(Debug, Clone)]
struct NodeDef {
    kind: Option<String>,
    server: Option<String>,
    port: Option<u16>,
}

fn node_defs(base_value: &Value) -> HashMap<String, NodeDef> {
    let mut out = HashMap::new();
    let Some(root) = base_value.as_mapping() else {
        return out;
    };
    let Some(proxies) = mapping_get(root, "proxies").and_then(Value::as_sequence) else {
        return out;
    };
    for item in proxies {
        let Some(entry) = item.as_mapping() else {
            continue;
        };
        let Some(name) = mapping_get(entry, "name").and_then(Value::as_str) else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        out.insert(
            name.to_string(),
            NodeDef {
                kind: mapping_get(entry, "type")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_string),
                server: mapping_get(entry, "server")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_string),
                port: mapping_get(entry, "port").and_then(yaml_port),
            },
        );
    }
    out
}

/// 诊断配置的 `dns` 段：复制基础配置的 DNS（强制启用、移除 `listen` 避免与主核心冲突）；
/// 基础配置没有 `dns` 时使用最小可用配置（公网 DNS + Fake-IP）。
fn diag_dns_value(base_value: &Value) -> Value {
    let existing = base_value
        .as_mapping()
        .and_then(|root| mapping_get(root, "dns"))
        .and_then(Value::as_mapping);
    if let Some(existing) = existing {
        let mut copy = existing.clone();
        strip_key_ci(&mut copy, "listen");
        copy.insert(Value::from("enable"), Value::Bool(true));
        return Value::Mapping(copy);
    }
    let mut map = Mapping::new();
    map.insert(Value::from("enable"), Value::Bool(true));
    map.insert(Value::from("enhanced-mode"), Value::from("fake-ip"));
    map.insert(Value::from("fake-ip-range"), Value::from("198.18.0.1/16"));
    map.insert(
        Value::from("default-nameserver"),
        Value::Sequence(vec![Value::from("223.5.5.5")]),
    );
    map.insert(
        Value::from("nameserver"),
        Value::Sequence(vec![Value::from("223.5.5.5"), Value::from("119.29.29.29")]),
    );
    Value::Mapping(map)
}

/// 生成临时诊断配置（仅包含该链路的派生节点与链代理组 + 每跳前缀监听 + 独立端口 / Secret）。
fn build_diag_config(
    derived_proxies: Vec<Value>,
    group_value: Value,
    group_name: &str,
    dns: Value,
    listeners: &[(String, u16)],
    mixed_port: u16,
    controller_port: u16,
    secret: &str,
) -> Result<String, String> {
    let mut root = Mapping::new();
    root.insert(Value::from("mixed-port"), Value::from(mixed_port));
    root.insert(Value::from("allow-lan"), Value::Bool(false));
    root.insert(Value::from("bind-address"), Value::from("127.0.0.1"));
    root.insert(Value::from("mode"), Value::from("rule"));
    root.insert(Value::from("log-level"), Value::from("warning"));
    root.insert(Value::from("ipv6"), Value::Bool(false));
    root.insert(
        Value::from("external-controller"),
        Value::from(format!("127.0.0.1:{controller_port}")),
    );
    root.insert(Value::from("secret"), Value::from(secret));
    let mut profile = Mapping::new();
    profile.insert(Value::from("store-selected"), Value::Bool(false));
    root.insert(Value::from("profile"), Value::Mapping(profile));

    let listener_values = listeners
        .iter()
        .enumerate()
        .map(|(index, (proxy_name, port))| {
            let mut item = Mapping::new();
            item.insert(Value::from("name"), Value::from(format!("diag-hop-{}", index + 1)));
            item.insert(Value::from("type"), Value::from("mixed"));
            item.insert(Value::from("port"), Value::from(*port));
            item.insert(Value::from("listen"), Value::from("127.0.0.1"));
            item.insert(Value::from("proxy"), Value::from(proxy_name.clone()));
            Value::Mapping(item)
        })
        .collect::<Vec<_>>();
    root.insert(Value::from("listeners"), Value::Sequence(listener_values));
    root.insert(Value::from("dns"), dns);
    root.insert(Value::from("proxies"), Value::Sequence(derived_proxies));
    root.insert(
        Value::from("proxy-groups"),
        Value::Sequence(vec![group_value]),
    );
    root.insert(
        Value::from("rules"),
        Value::Sequence(vec![Value::from(format!("MATCH,{group_name}"))]),
    );
    serde_yaml_ng::to_string(&Value::Mapping(root))
        .map_err(|err| format!("生成临时诊断配置失败：{err}"))
}

/// 从链路物化结果中仅提取该链路的派生节点定义与链代理组。
fn extract_derived(
    plan_yaml: &str,
    derived_names_list: &[String],
    group_name: &str,
) -> Result<(Vec<Value>, Value), String> {
    let value: Value = serde_yaml_ng::from_str(plan_yaml)
        .map_err(|err| format!("解析链路物化结果失败：{err}"))?;
    let root = value
        .as_mapping()
        .ok_or_else(|| "链路物化结果格式无效".to_string())?;
    let wanted: HashSet<&str> = derived_names_list.iter().map(String::as_str).collect();
    let proxies = mapping_get(root, "proxies")
        .and_then(Value::as_sequence)
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item.as_mapping()
                        .and_then(|entry| mapping_get(entry, "name"))
                        .and_then(Value::as_str)
                        .map(|name| wanted.contains(name))
                        .unwrap_or(false)
                })
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if proxies.len() != derived_names_list.len() {
        return Err("链路物化结果缺少派生节点，无法生成诊断配置".to_string());
    }
    let group = mapping_get(root, "proxy-groups")
        .and_then(Value::as_sequence)
        .and_then(|items| {
            items
                .iter()
                .find(|item| {
                    item.as_mapping()
                        .and_then(|entry| mapping_get(entry, "name"))
                        .and_then(Value::as_str)
                        == Some(group_name)
                })
                .cloned()
        })
        .ok_or_else(|| "链路物化结果缺少链代理组，无法生成诊断配置".to_string())?;
    Ok((proxies, group))
}

fn allocate_ports(count: usize) -> Result<Vec<u16>, String> {
    let mut ports: Vec<u16> = Vec::with_capacity(count);
    for _ in 0..count {
        let mut chosen = None;
        for _ in 0..16 {
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0))
                .map_err(|err| format!("分配临时诊断端口失败：{err}"))?;
            let port = listener
                .local_addr()
                .map_err(|err| format!("读取临时诊断端口失败：{err}"))?
                .port();
            if port != 0 && !ports.contains(&port) {
                chosen = Some(port);
                break;
            }
        }
        ports.push(chosen.ok_or_else(|| "无法分配不重复的临时诊断端口".to_string())?);
    }
    Ok(ports)
}

/// 解析出口 IP 回显响应：纯文本 IP，或 JSON 的 `ip` / `query`（ipify / ipinfo / ip-api）。
fn parse_ip_echo(body: &str) -> Option<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Some(ip.to_string());
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        for key in ["ip", "query", "origin", "address"] {
            if let Some(text) = value.get(key).and_then(|item| item.as_str()) {
                if let Ok(ip) = text.trim().parse::<IpAddr>() {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

/* --------------------------------- 网络探测（真实请求） --------------------------------- */

fn describe_transport_error(err: reqwest::Error) -> String {
    let timeout = err.is_timeout();
    let connect = err.is_connect();
    let clean = err.without_url();
    let text = if timeout {
        "请求超时".to_string()
    } else if connect {
        format!("连接失败：{clean}")
    } else {
        format!("请求失败：{clean}")
    };
    redact::truncate_chars(&text, 160)
}

/// 构造经本机回环端口的 HTTP 客户端。
///
/// 说明：reqwest 0.12 中 `ClientBuilder::proxy()` 会关闭系统代理自动探测（`auto_sys_proxy = false`），
/// 因此不能在其后再调用 `no_proxy()`（会清空已添加的显式代理）。
fn build_proxy_client(port: u16) -> Result<reqwest::Client, String> {
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}"))
        .map_err(|err| format!("无法配置本地代理 127.0.0.1:{port}：{}", err.without_url()))?;
    reqwest::Client::builder()
        .proxy(proxy)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .build()
        .map_err(|err| format!("无法创建诊断 HTTP 客户端：{}", err.without_url()))
}

fn build_direct_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(4))
        .build()
        .map_err(|err| format!("无法创建直连 HTTP 客户端：{}", err.without_url()))
}

async fn read_body_limited(mut response: reqwest::Response, max: usize) -> Result<String, String> {
    let mut body: Vec<u8> = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if body.len() + chunk.len() > max {
                    return Err(format!("响应体超过 {max} 字节上限"));
                }
                body.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(err) => return Err(describe_transport_error(err)),
        }
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

async fn probe_http(client: &reqwest::Client, url: &str, timeout: Duration) -> ChainDiagStep {
    let start = Instant::now();
    match client.get(url).timeout(timeout).send().await {
        Ok(response) => {
            let status = response.status().as_u16();
            let latency = start.elapsed().as_millis() as u64;
            if (200..400).contains(&status) {
                step_ok(latency, Some(status))
            } else {
                ChainDiagStep {
                    ok: false,
                    latency_ms: Some(latency),
                    status: Some(status),
                    error: Some(format!("HTTP 状态异常：{status}")),
                }
            }
        }
        Err(err) => step_err(describe_transport_error(err)),
    }
}

/// 经指定客户端依次尝试出口 IP 回显端点；返回结果与日志。
async fn probe_exit_ip(
    client: &reqwest::Client,
    label: &str,
) -> (ChainDiagIpProbe, Vec<ChainDiagLogEntry>) {
    let mut logs = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for endpoint in IP_ECHO_ENDPOINTS {
        let start = Instant::now();
        match client.get(endpoint.url).timeout(IP_PROBE_TIMEOUT).send().await {
            Ok(response) => {
                let status = response.status();
                if !status.is_success() {
                    let message = format!("{} 返回 HTTP {}", endpoint.host, status.as_u16());
                    log_entry(&mut logs, ChainDiagLogLevel::Warn, format!("{label}：{message}"));
                    errors.push(message);
                    continue;
                }
                match read_body_limited(response, IP_ECHO_MAX_BYTES).await {
                    Ok(body) => match parse_ip_echo(&body) {
                        Some(ip) => {
                            let latency = start.elapsed().as_millis() as u64;
                            log_entry(
                                &mut logs,
                                ChainDiagLogLevel::Info,
                                format!(
                                    "{label}：经 {} 检测到出口 IP {ip}（{latency} ms）",
                                    endpoint.host
                                ),
                            );
                            return (
                                ChainDiagIpProbe {
                                    ok: true,
                                    ip: Some(ip),
                                    latency_ms: Some(latency),
                                    target: Some(endpoint.host.to_string()),
                                    error: None,
                                },
                                logs,
                            );
                        }
                        None => {
                            let message = format!("{} 响应中没有合法 IP", endpoint.host);
                            log_entry(
                                &mut logs,
                                ChainDiagLogLevel::Warn,
                                format!("{label}：{message}"),
                            );
                            errors.push(message);
                        }
                    },
                    Err(err) => {
                        let message = format!("{} 响应读取失败：{err}", endpoint.host);
                        log_entry(
                            &mut logs,
                            ChainDiagLogLevel::Warn,
                            format!("{label}：{message}"),
                        );
                        errors.push(message);
                    }
                }
            }
            Err(err) => {
                let message = format!(
                    "{} 请求失败：{}",
                    endpoint.host,
                    describe_transport_error(err)
                );
                log_entry(
                    &mut logs,
                    ChainDiagLogLevel::Warn,
                    format!("{label}：{message}"),
                );
                errors.push(message);
            }
        }
    }
    let error = if errors.is_empty() {
        "没有可用的出口 IP 检测端点".to_string()
    } else {
        errors.join("；")
    };
    log_entry(
        &mut logs,
        ChainDiagLogLevel::Error,
        format!("{label}：全部端点失败：{error}"),
    );
    (failed_probe(error), logs)
}

fn tcp_probe(server: Option<&str>, port: Option<u16>) -> ChainDiagStep {
    let (Some(server), Some(port)) = (
        server.map(str::trim).filter(|text| !text.is_empty()),
        port.filter(|value| *value != 0),
    ) else {
        return step_err("节点定义缺少有效的 server / port，无法执行直连 TCP 探测");
    };
    let start = Instant::now();
    let addrs: Vec<SocketAddr> = match (server, port).to_socket_addrs() {
        Ok(iter) => iter.collect(),
        Err(err) => {
            return step_err(format!(
                "无法解析节点服务器「{server}」：{}",
                redact::truncate_chars(&err.to_string(), 120)
            ));
        }
    };
    if addrs.is_empty() {
        return step_err(format!("节点服务器「{server}」未解析到地址"));
    }
    let deadline = Instant::now() + TCP_CONNECT_TIMEOUT;
    let mut last_error: Option<String> = None;
    for addr in addrs {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match TcpStream::connect_timeout(&addr, remaining) {
            Ok(stream) => {
                drop(stream);
                let latency = start.elapsed().as_millis() as u64;
                return step_ok(latency, None);
            }
            Err(err) => {
                let message = match err.kind() {
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => format!(
                        "TCP 连接超时（{} 毫秒）",
                        TCP_CONNECT_TIMEOUT.as_millis()
                    ),
                    io::ErrorKind::ConnectionRefused => {
                        format!("TCP 连接被拒绝（{server}:{port} 未监听）")
                    }
                    _ => format!(
                        "TCP 连接失败：{}",
                        redact::truncate_chars(&err.to_string(), 120)
                    ),
                };
                last_error = Some(message);
                if matches!(err.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) {
                    break;
                }
            }
        }
    }
    step_err(last_error.unwrap_or_else(|| "TCP 连接失败".to_string()))
}

async fn probe_all_tcp(targets: Vec<(Option<String>, Option<u16>)>) -> Vec<ChainDiagStep> {
    let handles: Vec<_> = targets
        .into_iter()
        .map(|(server, port)| {
            tokio::task::spawn_blocking(move || tcp_probe(server.as_deref(), port))
        })
        .collect();
    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        results.push(
            handle
                .await
                .unwrap_or_else(|_| step_err("TCP 探测任务异常终止")),
        );
    }
    results
}

/* --------------------------------- 临时诊断核心生命周期 --------------------------------- */

struct DiagCore {
    child: Option<Child>,
    dir: PathBuf,
    log_path: PathBuf,
}

impl DiagCore {
    fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    fn log_tail(&self, secret: &str) -> String {
        let Ok(text) = fs::read_to_string(&self.log_path) else {
            return String::new();
        };
        let lines: Vec<String> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .rev()
            .take(3)
            .map(|line| {
                redact::truncate_chars(
                    &redact::sanitize_log_line(line, &[secret]),
                    160,
                )
            })
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        lines.join(" / ")
    }

    fn stop(&mut self) -> Result<(), String> {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        match fs::remove_dir_all(&self.dir) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("删除临时诊断目录失败：{err}")),
        }
    }
}

impl Drop for DiagCore {
    fn drop(&mut self) {
        if self.child.is_some() || self.dir.exists() {
            let _ = self.stop();
        }
    }
}

fn describe_exit_status(status: std::process::ExitStatus) -> String {
    status
        .code()
        .map(|code| format!("退出码 {code}"))
        .unwrap_or_else(|| "被终止".to_string())
}

/// 写入临时诊断配置并在独立目录启动真实 `mihomo.exe`；等待回环 Controller `/version` 就绪。
async fn spawn_diag_core(
    dir: &Path,
    config_text: &str,
    secret: &str,
    controller_port: u16,
) -> AppResult<(DiagCore, ControllerClient)> {
    let exe = binary::resolve_binary_path()
        .ok_or_else(|| chain_err("未找到 Mihomo 核心二进制，无法执行链路诊断"))?;
    fs::create_dir_all(dir)
        .map_err(|err| chain_err(format!("创建临时诊断目录失败：{err}")))?;
    let config_path = dir.join("config.yaml");
    fs::write(&config_path, config_text)
        .map_err(|err| chain_err(format!("写入临时诊断配置失败：{err}")))?;
    geodata::ensure_installed(dir)
        .map_err(|err| chain_err(format!("准备诊断核心 GeoIP / GeoSite 数据失败：{err}")))?;

    let log_path = dir.join("diag.log");
    let log_file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)
        .map_err(|err| chain_err(format!("创建诊断日志文件失败：{err}")))?;
    let stderr_file = log_file
        .try_clone()
        .map_err(|err| chain_err(format!("创建诊断日志文件失败：{err}")))?;

    let dir_arg = dir.to_string_lossy().into_owned();
    let config_arg = config_path.to_string_lossy().into_owned();
    let mut command = binary::hidden_command(
        &exe,
        &["-d", dir_arg.as_str(), "-f", config_arg.as_str()],
    );
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(stderr_file));
    let child = command
        .spawn()
        .map_err(|err| chain_err(format!("启动临时诊断核心失败：{err}")))?;
    let mut core = DiagCore {
        child: Some(child),
        dir: dir.to_path_buf(),
        log_path,
    };

    let client = ControllerClient::new(controller_port, secret.to_string())
        .map_err(|err| chain_err(format!("初始化临时诊断核心客户端失败：{err}")))?;
    let deadline = Instant::now() + DIAG_READY_TIMEOUT;
    loop {
        if let Some(child) = core.child.as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                let tail = core.log_tail(secret);
                return Err(chain_err(if tail.is_empty() {
                    format!("临时诊断核心提前退出（{}）", describe_exit_status(status))
                } else {
                    format!(
                        "临时诊断核心提前退出（{}）：{tail}",
                        describe_exit_status(status)
                    )
                }));
            }
        }
        if client.get_version().await.is_ok() {
            return Ok((core, client));
        }
        if Instant::now() >= deadline {
            let tail = core.log_tail(secret);
            return Err(chain_err(if tail.is_empty() {
                format!(
                    "临时诊断核心未能在 {} 秒内就绪",
                    DIAG_READY_TIMEOUT.as_secs()
                )
            } else {
                format!(
                    "临时诊断核心未能在 {} 秒内就绪：{tail}",
                    DIAG_READY_TIMEOUT.as_secs()
                )
            }));
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
}

/* --------------------------------- 诊断计划与结果拼装 --------------------------------- */

struct PlannedHop {
    index: u32,
    role: ChainDiagHopRole,
    node: String,
    derived_name: String,
}

fn plan_hops(chain: &ChainConfig, derived: &super::validate::DerivedNames) -> Vec<PlannedHop> {
    let mut hops = Vec::with_capacity(chain.definition.hops.len() + 1);
    for (index, node) in chain.definition.hops.iter().enumerate() {
        hops.push(PlannedHop {
            index: (index + 1) as u32,
            role: ChainDiagHopRole::Upstream,
            node: node.clone(),
            derived_name: derived.hops[index].clone(),
        });
    }
    hops.push(PlannedHop {
        index: (chain.definition.hops.len() + 1) as u32,
        role: ChainDiagHopRole::Exit,
        node: chain.definition.exit_node.clone(),
        derived_name: derived.exit.clone(),
    });
    hops
}

fn role_label(role: ChainDiagHopRole, index: u32) -> String {
    match role {
        ChainDiagHopRole::Upstream => format!("上游 {index}"),
        ChainDiagHopRole::Exit => "出口".to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn inactive_diagnosis(
    chain: &ChainConfig,
    group_name: String,
    warning: String,
    missing_refs: &[String],
    hops: Vec<PlannedHop>,
    defs: &HashMap<String, NodeDef>,
    mut logs: Vec<ChainDiagLogEntry>,
    checked_at_ms: u64,
    duration_ms: u64,
) -> ChainDiagnosis {
    let hops: Vec<ChainDiagHop> = hops
        .into_iter()
        .map(|hop| {
            let def = defs.get(&hop.node);
            let missing = missing_refs.iter().any(|name| name == &hop.node);
            let reason = if missing {
                "当前启用配置中不存在该节点（引用缺失）".to_string()
            } else {
                "链路在当前配置中未生效，未执行探测".to_string()
            };
            ChainDiagHop {
                index: hop.index,
                role: hop.role,
                node: hop.node,
                derived_name: hop.derived_name,
                kind: def.and_then(|item| item.kind.clone()),
                server: def.and_then(|item| item.server.clone()),
                port: def.and_then(|item| item.port),
                tcp: step_err(reason.clone()),
                path: step_err(reason),
            }
        })
        .collect();
    let reason = format!("链路未生效：{warning}");
    log_entry(
        &mut logs,
        ChainDiagLogLevel::Warn,
        "链路在当前配置中未生效，未启动临时诊断核心，也未执行网络探测",
    );
    ChainDiagnosis {
        chain_id: chain.id.clone(),
        chain_name: chain.name.clone(),
        group_name,
        checked_at_ms,
        duration_ms,
        ok: false,
        summary: redact::truncate_chars(&format!("诊断未通过：{reason}"), 400),
        hops,
        dns: ChainDiagDns {
            ok: false,
            query: DIAG_DNS_NAME.to_string(),
            record_type: DIAG_DNS_TYPE.to_string(),
            latency_ms: None,
            answers: Vec::new(),
            error: Some(reason.clone()),
        },
        tls: ChainDiagTls {
            ok: false,
            target: DIAG_TLS_URL.to_string(),
            status: None,
            latency_ms: None,
            error: Some(reason.clone()),
        },
        exit_ip: ChainDiagExitIp {
            via_chain: failed_probe(reason.clone()),
            direct: failed_probe(reason),
            differs: false,
        },
        logs,
    }
}

/// 对指定链路执行真实诊断（见模块文档；只读配置与数据库，不修改运行配置）。
pub async fn diagnose_chain(
    paths: &ProfilePaths,
    db: &Database,
    chain_id: &str,
) -> AppResult<ChainDiagnosis> {
    let started = Instant::now();
    let checked_at_ms = now_ms();
    let mut logs: Vec<ChainDiagLogEntry> = Vec::new();

    // 1. 读取链路与基础候选（不含链），随后立即释放锁；耗时网络探测不在锁内执行
    let (chain, base) = {
        let _guard = profile_service::override_lock();
        let chains = db.list_chain_configs().map_err(AppError::from)?;
        let chain = chains
            .into_iter()
            .find(|item| item.id == chain_id)
            .ok_or_else(|| chain_err("未找到要诊断的链路，请刷新后重试"))?;
        let base = service::load_base(paths, db)?;
        (chain, base)
    };

    let hop_count = chain.definition.hops.len();
    let derived = derived_names(&chain.name, hop_count);
    let base_value = parse_base_value(&base.base_candidate).map_err(chain_err)?;
    let defs = node_defs(&base_value);
    let planned = plan_hops(&chain, &derived);

    // 2. 用强制启用副本物化（已停用的链路也可诊断；缺失引用 / 名称冲突会得到跳过原因）
    let mut materialized_chain = chain.clone();
    materialized_chain.enabled = true;
    let plan = plan_chains(
        &base.base_candidate,
        std::slice::from_ref(&materialized_chain),
    )
    .map_err(chain_err)?;
    let status = plan
        .statuses
        .into_iter()
        .next()
        .ok_or_else(|| chain_err("生成链路诊断计划失败"))?;

    log_entry(
        &mut logs,
        ChainDiagLogLevel::Info,
        format!(
            "开始诊断链路「{}」：上游 {} 跳 → 出口「{}」；代理组 {}",
            chain.name,
            hop_count,
            chain.definition.exit_node,
            status.group_name
        ),
    );

    if !status.effective {
        let warning = status
            .warning
            .unwrap_or_else(|| "链路未在当前配置中生效".to_string());
        log_entry(&mut logs, ChainDiagLogLevel::Warn, warning.clone());
        logs.sort_by_key(|entry| entry.time_ms);
        return Ok(inactive_diagnosis(
            &chain,
            status.group_name.clone(),
            warning,
            &status.missing_refs,
            planned,
            &defs,
            logs,
            checked_at_ms,
            started.elapsed().as_millis() as u64,
        ));
    }

    // 3. 逐跳直连 TCP 探测（并行；真实连接节点 server:port）
    let tcp_targets: Vec<(Option<String>, Option<u16>)> = planned
        .iter()
        .map(|hop| {
            let def = defs.get(&hop.node);
            (
                def.and_then(|item| item.server.clone()),
                def.and_then(|item| item.port),
            )
        })
        .collect();
    let tcp_steps = probe_all_tcp(tcp_targets).await;
    for (hop, step) in planned.iter().zip(tcp_steps.iter()) {
        let label = role_label(hop.role, hop.index);
        let def = defs.get(&hop.node);
        let endpoint = match (
            def.and_then(|item| item.server.clone()),
            def.and_then(|item| item.port),
        ) {
            (Some(server), Some(port)) => format!("{server}:{port}"),
            _ => "（缺少 server / port）".to_string(),
        };
        if step.ok {
            log_entry(
                &mut logs,
                ChainDiagLogLevel::Info,
                format!(
                    "直连 TCP {label}「{}」{endpoint} 可达（{} ms）",
                    hop.node,
                    step.latency_ms.unwrap_or(0)
                ),
            );
        } else {
            log_entry(
                &mut logs,
                ChainDiagLogLevel::Warn,
                format!(
                    "直连 TCP {label}「{}」{endpoint} 失败：{}",
                    hop.node,
                    step.error.clone().unwrap_or_default()
                ),
            );
        }
    }

    // 4. 生成临时诊断配置并启动真实 Mihomo（独立目录 / 端口 / Secret）
    let derived_list: Vec<String> = derived
        .hops
        .iter()
        .cloned()
        .chain(std::iter::once(derived.exit.clone()))
        .collect();
    let (derived_proxies, group_value) =
        extract_derived(&plan.yaml, &derived_list, &derived.group).map_err(chain_err)?;
    let dns = diag_dns_value(&base_value);
    let round_ports = allocate_ports(2 + hop_count).map_err(chain_err)?;
    let mixed_port = round_ports[0];
    let controller_port = round_ports[1];
    let listener_ports: Vec<u16> = round_ports[2..].to_vec();
    let listeners: Vec<(String, u16)> = derived
        .hops
        .iter()
        .cloned()
        .zip(listener_ports.iter().copied())
        .collect();
    let secret = mihomo_config::generate_secret();
    let config_text = build_diag_config(
        derived_proxies,
        group_value,
        &derived.group,
        dns,
        &listeners,
        mixed_port,
        controller_port,
        &secret,
    )
    .map_err(chain_err)?;

    let diag_dir = paths
        .working_dir()
        .join("diag")
        .join(Uuid::new_v4().simple().to_string());
    let (mut core, controller) =
        spawn_diag_core(&diag_dir, &config_text, &secret, controller_port).await?;
    log_entry(
        &mut logs,
        ChainDiagLogLevel::Info,
        format!(
            "临时诊断核心已就绪（PID {}）：混合端口 {}，逐跳诊断端口 {}",
            core.pid().unwrap_or(0),
            mixed_port,
            listener_ports
                .iter()
                .map(|port| port.to_string())
                .collect::<Vec<_>>()
                .join(" / ")
        ),
    );

    // 5. 并行探测每跳前缀：上游 i 经第 i 个 listeners 端口；出口经混合端口 + MATCH 链组
    let mut path_handles = Vec::with_capacity(planned.len());
    for (position, hop) in planned.iter().enumerate() {
        let port = if position < hop_count {
            listener_ports[position]
        } else {
            mixed_port
        };
        let node = hop.node.clone();
        let hop_index = hop.index;
        let is_exit = position == hop_count;
        path_handles.push(tokio::spawn(async move {
            let mut task_logs: Vec<ChainDiagLogEntry> = Vec::new();
            let step = match build_proxy_client(port) {
                Ok(client) => {
                    let step = probe_http(&client, DIAG_CONNECTIVITY_URL, PATH_PROBE_TIMEOUT).await;
                    if step.ok {
                        log_entry(
                            &mut task_logs,
                            ChainDiagLogLevel::Info,
                            format!(
                                "第 {hop_index} 跳前缀（{}「{}」）HTTP 探测成功：HTTP {}，{} ms",
                                if is_exit { "出口" } else { "上游" },
                                node,
                                step.status.unwrap_or(0),
                                step.latency_ms.unwrap_or(0)
                            ),
                        );
                    } else {
                        log_entry(
                            &mut task_logs,
                            ChainDiagLogLevel::Warn,
                            format!(
                                "第 {hop_index} 跳前缀（{}「{}」）HTTP 探测失败：{}",
                                if is_exit { "出口" } else { "上游" },
                                node,
                                step.error.clone().unwrap_or_default()
                            ),
                        );
                    }
                    step
                }
                Err(err) => {
                    log_entry(
                        &mut task_logs,
                        ChainDiagLogLevel::Error,
                        format!("第 {hop_index} 跳前缀探测客户端创建失败：{err}"),
                    );
                    step_err(err)
                }
            };
            (step, task_logs)
        }));
    }
    let mut path_steps: Vec<ChainDiagStep> = Vec::with_capacity(planned.len());
    for (position, handle) in path_handles.into_iter().enumerate() {
        match handle.await {
            Ok((step, task_logs)) => {
                path_steps.push(step);
                logs.extend(task_logs);
            }
            Err(_) => {
                let hop = &planned[position];
                log_entry(
                    &mut logs,
                    ChainDiagLogLevel::Error,
                    format!(
                        "第 {} 跳前缀探测任务异常终止（{}「{}」）",
                        hop.index,
                        if hop.role == ChainDiagHopRole::Exit {
                            "出口"
                        } else {
                            "上游"
                        },
                        hop.node
                    ),
                );
                path_steps.push(step_err("路径探测任务异常终止"));
            }
        }
    }

    // 6. DNS 检测：经临时诊断核心的 DNS 查询（要求 dns.enable: true）
    let dns_start = Instant::now();
    let dns = match controller.query_dns(DIAG_DNS_NAME, DIAG_DNS_TYPE).await {
        Ok(outcome) => {
            let latency = dns_start.elapsed().as_millis() as u64;
            if outcome.status != 0 {
                let error = format!("DNS 返回状态码 {}（未成功解析）", outcome.status);
                log_entry(
                    &mut logs,
                    ChainDiagLogLevel::Warn,
                    format!("DNS 检测失败：{error}"),
                );
                ChainDiagDns {
                    ok: false,
                    query: DIAG_DNS_NAME.to_string(),
                    record_type: DIAG_DNS_TYPE.to_string(),
                    latency_ms: Some(latency),
                    answers: outcome.answers,
                    error: Some(error),
                }
            } else if outcome.answers.is_empty() {
                let error = format!("DNS 未返回 {DIAG_DNS_TYPE} 记录");
                log_entry(
                    &mut logs,
                    ChainDiagLogLevel::Warn,
                    format!("DNS 检测失败：{error}"),
                );
                ChainDiagDns {
                    ok: false,
                    query: DIAG_DNS_NAME.to_string(),
                    record_type: DIAG_DNS_TYPE.to_string(),
                    latency_ms: Some(latency),
                    answers: Vec::new(),
                    error: Some(error),
                }
            } else {
                log_entry(
                    &mut logs,
                    ChainDiagLogLevel::Info,
                    format!(
                        "DNS 检测成功：{DIAG_DNS_NAME} {DIAG_DNS_TYPE} → {}（{latency} ms）",
                        outcome.answers.join("、")
                    ),
                );
                ChainDiagDns {
                    ok: true,
                    query: DIAG_DNS_NAME.to_string(),
                    record_type: DIAG_DNS_TYPE.to_string(),
                    latency_ms: Some(latency),
                    answers: outcome.answers,
                    error: None,
                }
            }
        }
        Err(err) => {
            let message = err.to_string();
            log_entry(
                &mut logs,
                ChainDiagLogLevel::Warn,
                format!("DNS 检测失败：{message}"),
            );
            ChainDiagDns {
                ok: false,
                query: DIAG_DNS_NAME.to_string(),
                record_type: DIAG_DNS_TYPE.to_string(),
                latency_ms: None,
                answers: Vec::new(),
                error: Some(redact::truncate_chars(&message, 240)),
            }
        }
    };

    // 7. TLS 检测与出口 IP 检测（经整条链路混合端口）
    let exit_client = build_proxy_client(mixed_port).map_err(chain_err)?;
    let tls_step = probe_http(&exit_client, DIAG_TLS_URL, TLS_PROBE_TIMEOUT).await;
    let tls = ChainDiagTls {
        ok: tls_step.ok,
        target: DIAG_TLS_URL.to_string(),
        status: tls_step.status,
        latency_ms: tls_step.latency_ms,
        error: tls_step.error.clone(),
    };
    if tls.ok {
        log_entry(
            &mut logs,
            ChainDiagLogLevel::Info,
            format!(
                "TLS 检测成功：经链路访问 {DIAG_TLS_URL} 返回 HTTP {}（{} ms）",
                tls.status.unwrap_or(0),
                tls.latency_ms.unwrap_or(0)
            ),
        );
    } else {
        log_entry(
            &mut logs,
            ChainDiagLogLevel::Warn,
            format!(
                "TLS 检测失败：{}",
                tls.error.clone().unwrap_or_default()
            ),
        );
    }

    let direct_client = build_direct_client().map_err(chain_err)?;
    let ((via_chain, via_logs), (direct, direct_logs)) = tokio::join!(
        probe_exit_ip(&exit_client, "经链出口 IP"),
        probe_exit_ip(&direct_client, "直连出口 IP")
    );
    logs.extend(via_logs);
    logs.extend(direct_logs);
    let differs = match (via_chain.ip.as_deref(), direct.ip.as_deref()) {
        (Some(via), Some(now)) => via != now,
        _ => false,
    };
    if via_chain.ok && direct.ok {
        log_entry(
            &mut logs,
            if differs {
                ChainDiagLogLevel::Info
            } else {
                ChainDiagLogLevel::Warn
            },
            if differs {
                format!(
                    "出口 IP 对照：经链 {} 与直连 {} 不同，链路出口已生效",
                    via_chain.ip.clone().unwrap_or_default(),
                    direct.ip.clone().unwrap_or_default()
                )
            } else {
                format!(
                    "出口 IP 对照：经链 {} 与直连 {} 相同",
                    via_chain.ip.clone().unwrap_or_default(),
                    direct.ip.clone().unwrap_or_default()
                )
            },
        );
    }
    let exit_ip = ChainDiagExitIp {
        via_chain,
        direct,
        differs,
    };

    // 8. 停止临时诊断核心并清理临时目录
    match core.stop() {
        Ok(()) => log_entry(
            &mut logs,
            ChainDiagLogLevel::Info,
            "已停止临时诊断核心并清理临时目录",
        ),
        Err(err) => log_entry(
            &mut logs,
            ChainDiagLogLevel::Warn,
            format!("临时诊断核心清理提示：{err}"),
        ),
    }
    drop(core);

    // 9. 拼装逐跳结果与总体结论
    let hops: Vec<ChainDiagHop> = planned
        .into_iter()
        .enumerate()
        .map(|(position, hop)| {
            let def = defs.get(&hop.node);
            ChainDiagHop {
                index: hop.index,
                role: hop.role,
                node: hop.node,
                derived_name: hop.derived_name,
                kind: def.and_then(|item| item.kind.clone()),
                server: def.and_then(|item| item.server.clone()),
                port: def.and_then(|item| item.port),
                tcp: tcp_steps
                    .get(position)
                    .cloned()
                    .unwrap_or_else(|| step_err("TCP 探测结果缺失")),
                path: path_steps
                    .get(position)
                    .cloned()
                    .unwrap_or_else(|| step_err("路径探测结果缺失")),
            }
        })
        .collect();

    let mut failed: Vec<String> = Vec::new();
    for hop in &hops {
        let label = role_label(hop.role, hop.index);
        if !hop.tcp.ok {
            failed.push(format!(
                "{label}「{}」TCP 不可达：{}",
                hop.node,
                hop.tcp.error.clone().unwrap_or_default()
            ));
        }
        if !hop.path.ok {
            failed.push(format!(
                "{label}「{}」路径探测失败：{}",
                hop.node,
                hop.path.error.clone().unwrap_or_default()
            ));
        }
    }
    if !dns.ok {
        failed.push(format!(
            "DNS 检测失败：{}",
            dns.error.clone().unwrap_or_default()
        ));
    }
    if !tls.ok {
        failed.push(format!(
            "TLS 检测失败：{}",
            tls.error.clone().unwrap_or_default()
        ));
    }
    if !exit_ip.via_chain.ok {
        failed.push(format!(
            "经链出口 IP 检测失败：{}",
            exit_ip.via_chain.error.clone().unwrap_or_default()
        ));
    }
    let ok = failed.is_empty();
    let summary = if ok {
        let exit_part = match (exit_ip.via_chain.ip.as_deref(), exit_ip.direct.ip.as_deref()) {
            (Some(via), Some(direct)) if differs => {
                format!("经链出口 IP {via} 与直连 {direct} 不同")
            }
            (Some(via), Some(direct)) => format!("经链出口 IP {via}（与直连 {direct} 相同）"),
            (Some(via), None) => format!("经链出口 IP {via}（直连出口检测失败）"),
            _ => "出口 IP 检测完成".to_string(),
        };
        format!(
            "诊断通过：{} 跳全部可达，DNS / TLS / 出口 IP 检测成功；{exit_part}。",
            hops.len()
        )
    } else {
        format!("诊断未通过：{}", failed.join("；"))
    };
    let summary = redact::truncate_chars(&summary, 400);
    log_entry(
        &mut logs,
        if ok {
            ChainDiagLogLevel::Info
        } else {
            ChainDiagLogLevel::Warn
        },
        summary.clone(),
    );

    logs.sort_by_key(|entry| entry.time_ms);
    Ok(ChainDiagnosis {
        chain_id: chain.id.clone(),
        chain_name: chain.name.clone(),
        group_name: derived.group,
        checked_at_ms,
        duration_ms: started.elapsed().as_millis() as u64,
        ok,
        summary,
        hops,
        dns,
        tls,
        exit_ip,
        logs,
    })
}

/// 仪表盘「当前出口 IP」：核心就绪时经实际 Mixed 端口（遵循当前规则 / 所选节点），
/// 否则直连（并在 `message` 中明确说明）。
pub async fn detect_exit_ip(mixed_port: Option<u16>, core_running: bool) -> ExitIpReport {
    let started = now_ms();
    let (source, client, note) = match mixed_port.filter(|port| *port != 0) {
        Some(port) => match build_proxy_client(port) {
            Ok(client) => ("core", client, None),
            Err(err) => {
                return ExitIpReport {
                    ip: None,
                    source: "core".to_string(),
                    target: None,
                    latency_ms: None,
                    checked_at_ms: started,
                    message: Some(err),
                };
            }
        },
        None => {
            let note = Some(
                if core_running {
                    "核心未就绪，当前显示直连出口 IP"
                } else {
                    "核心未运行，当前显示直连出口 IP"
                }
                .to_string(),
            );
            match build_direct_client() {
                Ok(client) => ("direct", client, note),
                Err(err) => {
                    return ExitIpReport {
                        ip: None,
                        source: "direct".to_string(),
                        target: None,
                        latency_ms: None,
                        checked_at_ms: started,
                        message: Some(err),
                    };
                }
            }
        }
    };
    let (probe, _logs) = probe_exit_ip(&client, "当前出口 IP").await;
    let message = if probe.ok {
        note
    } else {
        Some(
            probe
                .error
                .clone()
                .unwrap_or_else(|| "出口 IP 检测失败".to_string()),
        )
    };
    ExitIpReport {
        ip: probe.ip,
        source: source.to_string(),
        target: probe.target,
        latency_ms: probe.latency_ms,
        checked_at_ms: now_ms(),
        message,
    }
}

/// 供命令层查询核心运行态后调用（保持命令层只做编排）。
pub async fn detect_exit_ip_with_manager(manager: &MihomoProcessManager) -> ExitIpReport {
    let runtime = crate::mihomo::runtime::query_runtime(manager).await;
    let mixed_port = runtime
        .config
        .as_ref()
        .map(|config| config.mixed_port)
        .filter(|port| *port != 0);
    detect_exit_ip(mixed_port, runtime.process_running).await
}

/* ------------------------------------------- 测试 ------------------------------------------- */

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::service::BaseContext;
    use crate::models::chain::ChainDefinition;

    fn proxy(name: &str, port: u16) -> Value {
        let mut map = Mapping::new();
        map.insert(Value::from("name"), Value::from(name));
        map.insert(Value::from("type"), Value::from("http"));
        map.insert(Value::from("server"), Value::from("127.0.0.1"));
        map.insert(Value::from("port"), Value::from(port));
        Value::Mapping(map)
    }

    #[test]
    fn parses_ip_echo_text_and_json_and_rejects_garbage() {
        assert_eq!(parse_ip_echo("198.51.100.7\n"), Some("198.51.100.7".to_string()));
        assert_eq!(
            parse_ip_echo("{\"ip\":\"203.0.113.9\"}"),
            Some("203.0.113.9".to_string())
        );
        assert_eq!(
            parse_ip_echo("{\"query\":\"203.0.113.10\",\"country\":\"CN\"}"),
            Some("203.0.113.10".to_string())
        );
        assert_eq!(
            parse_ip_echo("{\"origin\":\"2001:db8::1\"}"),
            Some("2001:db8::1".to_string())
        );
        assert_eq!(parse_ip_echo(""), None);
        assert_eq!(parse_ip_echo("not-an-ip"), None);
        assert_eq!(parse_ip_echo("{\"ip\":\"999.1.1.1\"}"), None);
        assert_eq!(parse_ip_echo("<html>captive portal</html>"), None);
    }

    #[test]
    fn diag_dns_forces_enable_and_strips_listen() {
        let base: Value = serde_yaml_ng::from_str(
            "dns:\n  enable: false\n  listen: 127.0.0.1:1053\n  enhanced-mode: fake-ip\n  nameserver:\n    - 223.5.5.5\n  fallback:\n    - https://dns.alidns.com/dns-query\n",
        )
        .unwrap();
        let dns = diag_dns_value(&base);
        let map = dns.as_mapping().unwrap();
        assert_eq!(mapping_get(map, "enable"), Some(&Value::Bool(true)));
        assert!(mapping_get(map, "listen").is_none(), "必须移除 listen 避免与主核心端口冲突");
        assert_eq!(
            mapping_get(map, "nameserver"),
            Some(&Value::Sequence(vec![Value::from("223.5.5.5")]))
        );
        assert!(mapping_get(map, "fallback").is_some(), "其余 DNS 配置应保留");

        let default_dns = diag_dns_value(&Value::Mapping(Mapping::new()));
        let default_map = default_dns.as_mapping().unwrap();
        assert_eq!(mapping_get(default_map, "enable"), Some(&Value::Bool(true)));
        assert!(mapping_get(default_map, "listen").is_none());
        assert!(mapping_get(default_map, "nameserver").is_some());
    }

    #[test]
    fn build_diag_config_contains_only_derived_nodes_listeners_and_chain_rule() {
        let proxies = vec![
            proxy("公司链路 · 上游1", 19101),
            proxy("公司链路 · 上游2", 19102),
            proxy("公司链路 · 出口", 19103),
        ];
        let mut group = Mapping::new();
        group.insert(Value::from("name"), Value::from("链式代理 · 公司链路"));
        group.insert(Value::from("type"), Value::from("select"));
        group.insert(
            Value::from("proxies"),
            Value::Sequence(vec![Value::from("公司链路 · 出口")]),
        );
        let dns: Value = serde_yaml_ng::from_str("enable: true\nnameserver:\n  - 223.5.5.5\n").unwrap();
        let listeners = vec![
            ("公司链路 · 上游1".to_string(), 28101),
            ("公司链路 · 上游2".to_string(), 28102),
        ];
        let text = build_diag_config(
            proxies,
            Value::Mapping(group),
            "链式代理 · 公司链路",
            dns,
            &listeners,
            28100,
            28103,
            "0123456789abcdef0123456789abcdef",
        )
        .expect("build diag config");
        let parsed: Value = serde_yaml_ng::from_str(&text).unwrap();
        let root = parsed.as_mapping().unwrap();

        assert_eq!(mapping_get(root, "mixed-port").and_then(Value::as_u64), Some(28100));
        assert_eq!(mapping_get(root, "mode").and_then(Value::as_str), Some("rule"));
        assert_eq!(mapping_get(root, "allow-lan"), Some(&Value::Bool(false)));
        assert_eq!(mapping_get(root, "bind-address").and_then(Value::as_str), Some("127.0.0.1"));
        assert_eq!(mapping_get(root, "ipv6"), Some(&Value::Bool(false)));
        assert_eq!(
            mapping_get(root, "external-controller").and_then(Value::as_str),
            Some("127.0.0.1:28103")
        );
        assert_eq!(
            mapping_get(root, "secret").and_then(Value::as_str),
            Some("0123456789abcdef0123456789abcdef")
        );

        let listener_items = mapping_get(root, "listeners").and_then(Value::as_sequence).unwrap();
        assert_eq!(listener_items.len(), 2);
        let first = listener_items[0].as_mapping().unwrap();
        assert_eq!(mapping_get(first, "name").and_then(Value::as_str), Some("diag-hop-1"));
        assert_eq!(mapping_get(first, "type").and_then(Value::as_str), Some("mixed"));
        assert_eq!(mapping_get(first, "port").and_then(Value::as_u64), Some(28101));
        assert_eq!(mapping_get(first, "listen").and_then(Value::as_str), Some("127.0.0.1"));
        assert_eq!(
            mapping_get(first, "proxy").and_then(Value::as_str),
            Some("公司链路 · 上游1")
        );
        let second = listener_items[1].as_mapping().unwrap();
        assert_eq!(
            mapping_get(second, "proxy").and_then(Value::as_str),
            Some("公司链路 · 上游2")
        );

        let proxy_items = mapping_get(root, "proxies").and_then(Value::as_sequence).unwrap();
        assert_eq!(proxy_items.len(), 3);
        let group_items = mapping_get(root, "proxy-groups").and_then(Value::as_sequence).unwrap();
        assert_eq!(group_items.len(), 1);
        let rules = mapping_get(root, "rules").and_then(Value::as_sequence).unwrap();
        assert_eq!(rules, &vec![Value::from("MATCH,链式代理 · 公司链路")]);
    }

    #[test]
    fn extract_derived_keeps_only_chain_nodes_and_group() {
        let plan_yaml = r#"
proxies:
  - name: 原始A
    type: http
    server: 127.0.0.1
    port: 1
  - name: 链 · 上游1
    type: http
    server: 127.0.0.1
    port: 2
  - name: 链 · 出口
    type: http
    server: 127.0.0.1
    port: 3
    dialer-proxy: 链 · 上游1
proxy-groups:
  - name: PROXY
    type: select
    proxies: [DIRECT]
  - name: 链式代理 · 链
    type: select
    proxies: [链 · 出口]
rules:
  - MATCH,PROXY
"#;
        let (proxies, group) = extract_derived(
            plan_yaml,
            &["链 · 上游1".to_string(), "链 · 出口".to_string()],
            "链式代理 · 链",
        )
        .unwrap();
        assert_eq!(proxies.len(), 2);
        for item in &proxies {
            let name = mapping_get(item.as_mapping().unwrap(), "name")
                .and_then(Value::as_str)
                .unwrap();
            assert!(name.starts_with("链 · "), "不应包含原始节点: {name}");
        }
        let group_name = mapping_get(group.as_mapping().unwrap(), "name")
            .and_then(Value::as_str)
            .unwrap();
        assert_eq!(group_name, "链式代理 · 链");

        assert!(extract_derived(plan_yaml, &["链 · 不存在的节点".to_string()], "链式代理 · 链").is_err());
        assert!(extract_derived(plan_yaml, &["链 · 上游1".to_string(), "链 · 出口".to_string()], "链式代理 · 缺失").is_err());
    }

    #[test]
    fn inactive_diagnosis_marks_missing_refs_and_skips_all_probes() {
        let chain = ChainConfig {
            id: "chain-1".to_string(),
            name: "缺失链路".to_string(),
            enabled: true,
            definition: ChainDefinition {
                version: 1,
                hops: vec!["现节点".to_string(), "缺失节点".to_string()],
                exit_node: "出口".to_string(),
            },
            created_at: 1,
            updated_at: 2,
        };
        let derived = derived_names(&chain.name, 2);
        let hops = plan_hops(&chain, &derived);
        let mut defs = HashMap::new();
        defs.insert(
            "现节点".to_string(),
            NodeDef {
                kind: Some("http".to_string()),
                server: Some("127.0.0.1".to_string()),
                port: Some(1080),
            },
        );
        defs.insert(
            "出口".to_string(),
            NodeDef {
                kind: Some("socks5".to_string()),
                server: Some("127.0.0.2".to_string()),
                port: Some(1081),
            },
        );
        let mut logs = Vec::new();
        log_entry(&mut logs, ChainDiagLogLevel::Warn, "开始诊断");
        let diagnosis = inactive_diagnosis(
            &chain,
            "链式代理 · 缺失链路".to_string(),
            "引用的节点不存在：缺失节点".to_string(),
            &["缺失节点".to_string()],
            hops,
            &defs,
            logs,
            1000,
            5,
        );

        assert!(!diagnosis.ok);
        assert!(diagnosis.summary.contains("引用的节点不存在：缺失节点"));
        assert_eq!(diagnosis.hops.len(), 3);
        assert_eq!(diagnosis.hops[1].node, "缺失节点");
        let missing = &diagnosis.hops[1];
        assert!(!missing.tcp.ok);
        assert!(missing.tcp.error.as_deref().unwrap().contains("引用缺失"));
        assert!(!missing.path.ok);
        assert!(missing.kind.is_none());
        // 存在但链路未生效的节点同样不伪造探测结果
        assert_eq!(diagnosis.hops[0].kind.as_deref(), Some("http"));
        assert_eq!(diagnosis.hops[0].port, Some(1080));
        assert!(!diagnosis.hops[0].tcp.ok);
        assert!(!diagnosis.dns.ok);
        assert!(!diagnosis.tls.ok);
        assert!(!diagnosis.exit_ip.via_chain.ok);
        assert!(!diagnosis.exit_ip.direct.ok);
        assert!(!diagnosis.exit_ip.differs);
        assert_eq!(diagnosis.checked_at_ms, 1000);
        assert_eq!(diagnosis.duration_ms, 5);
        assert!(!diagnosis.logs.is_empty());
        assert!(diagnosis.logs.iter().any(|entry| entry.message.contains("未启动临时诊断核心")));
    }

    #[test]
    fn unused_base_context_compiles_fields() {
        // 仅确保诊断模块依赖的 BaseContext 字段可访问（防止可见性回退）
        let base = BaseContext {
            active_profile_name: None,
            base_candidate: String::new(),
            proxies: Vec::new(),
            proxy_names: HashSet::new(),
            group_names: HashSet::new(),
        };
        assert!(base.base_candidate.is_empty());
    }
}
