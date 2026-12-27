//! 代理组 / 节点查询、真实延迟测试与 Selector 切换（P2-003）。
//!
//! 数据来源与约束：
//! - 代理组、节点、延迟与可用状态全部来自运行中的 Mihomo Controller API
//!   （`GET /proxies`、`GET /proxies/{name}/delay`、`PUT /proxies/{name}`）；
//! - 运行配置静态 `proxies` 列表只用于补充节点的 `server` / `port`（只读取这两个字段与名称，
//!   `password`、`uuid`、私钥、`sni`、`ws-opts` 等不会被反序列化或返回）；来自 `proxy-providers`
//!   的节点没有静态配置可查，`server` / `port` 保持 None；
//! - 进程未运行 / Controller 不可达 / 未就绪时不返回任何条目，只返回 `running` / `ready=false` 与原因；
//! - 延迟测试由核心发起真实 HTTP 请求（实测 Mihomo v1.19.35：`/proxies/{name}/delay` 对节点与组
//!   均返回 `{"delay": 毫秒}`；超时 504、不可达 503、不存在 404、参数无效 400）；失败返回 `ok=false`
//!   与可读原因，不伪造 0；
//! - 仅实测支持 `PUT /proxies/{name}` 的 `Selector` 组允许手动切换；切换后重新读取 `/proxies`
//!   确认 `now` 与目标一致；选择持久化由 Mihomo 自身处理（合并配置启用 `profile.store-selected: true`）。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::mihomo::config;
use crate::mihomo::controller::{ControllerClient, ProxyEntry};
use crate::mihomo::process::MihomoProcessManager;
use crate::mihomo::runtime::parse_loopback_port;
use crate::models::mihomo::{
    MihomoProxiesView, ProxyDelayBatchResult, ProxyDelayResult, ProxyGroupView, ProxyNodeView,
};

/// 默认延迟测试目标（与 Mihomo / Clash 客户端惯例一致，返回 204 的轻量地址）。
pub const DEFAULT_DELAY_TEST_URL: &str = "http://www.gstatic.com/generate_204";
/// 延迟测试超时下限（毫秒）。
pub const MIN_DELAY_TIMEOUT_MS: u32 = 1000;
/// 延迟测试超时上限（毫秒）。
pub const MAX_DELAY_TIMEOUT_MS: u32 = 10_000;
/// 延迟测试默认超时（毫秒）。
pub const DEFAULT_DELAY_TIMEOUT_MS: u32 = 5000;
/// 批量延迟测试单次节点数量上限。
pub const MAX_BATCH_TEST_NAMES: usize = 200;
/// 批量延迟测试并发上限（Rust 侧限制，避免同时向核心发起过多测速请求）。
pub const BATCH_CONCURRENCY: usize = 4;

/// 测速目标 URL 长度上限。
const MAX_TEST_URL_CHARS: usize = 2048;
/// 代理组 / 节点名称长度上限。
const MAX_NAME_CHARS: usize = 256;

/// 仅从运行配置静态 `proxies` 读取的补充信息（`server` / `port`，不含任何凭据）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticEndpoint {
    pub server: Option<String>,
    pub port: Option<u16>,
}

/// 从运行配置（`<working_dir>/config.yaml`）的静态 `proxies` 列表读取 `name` / `server` / `port`。
///
/// 只反序列化这三个字段，其余字段（密码、UUID、私钥等）被 serde 忽略、不进入内存结构；
/// 文件缺失或解析失败时返回空映射（不阻断代理列表展示，节点 `server` / `port` 保持未知）。
pub fn load_static_endpoints(working_dir: &Path) -> HashMap<String, StaticEndpoint> {
    let path = working_dir.join(config::RUNTIME_CONFIG_FILE);
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(doc) = serde_yaml_ng::from_str::<StaticProxiesDoc>(&text) else {
        return HashMap::new();
    };
    let mut endpoints = HashMap::new();
    for entry in doc.proxies.unwrap_or_default() {
        let Some(name) = entry.name.filter(|name| !name.is_empty()) else {
            continue;
        };
        let server = entry
            .server
            .map(|server| server.trim().to_string())
            .filter(|server| !server.is_empty());
        if server.is_some() || entry.port.is_some() {
            endpoints.insert(
                name,
                StaticEndpoint {
                    server,
                    port: entry.port,
                },
            );
        }
    }
    endpoints
}

#[derive(Debug, Deserialize)]
struct StaticProxiesDoc {
    #[serde(default)]
    proxies: Option<Vec<StaticProxyEntry>>,
}

/// 运行配置静态节点条目：只声明白名单字段。
#[derive(Debug, Deserialize)]
struct StaticProxyEntry {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    server: Option<String>,
    #[serde(default)]
    port: Option<u16>,
}

fn is_group_type(kind: &str) -> bool {
    matches!(
        kind.to_ascii_lowercase().as_str(),
        "selector" | "urltest" | "fallback" | "loadbalance" | "relay" | "smart"
    )
}

fn is_builtin_node_type(kind: &str) -> bool {
    matches!(
        kind.to_ascii_lowercase().as_str(),
        "direct" | "reject" | "rejectdrop" | "pass" | "passrule" | "compatible"
    )
}

/// 内置 `GLOBAL` 组在规则模式下不参与分流，不作为业务代理组展示。
fn is_builtin_group_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("GLOBAL")
}

/// 仅实测 `Selector` 支持 `PUT /proxies/{name}` 手动切换。
fn is_selectable_type(kind: &str) -> bool {
    kind.eq_ignore_ascii_case("selector")
}

/// 把 `/proxies` 条目分类为面向界面的代理组与节点（按名称排序，结果稳定）。
fn classify_entries(
    entries: &[ProxyEntry],
    endpoints: &HashMap<String, StaticEndpoint>,
) -> (Vec<ProxyGroupView>, Vec<ProxyNodeView>) {
    let mut groups = Vec::new();
    let mut nodes = Vec::new();

    for entry in entries {
        if is_builtin_group_name(&entry.name) {
            continue;
        }
        let kind = entry.kind.as_str();
        if is_group_type(kind) || !entry.all.is_empty() {
            groups.push(ProxyGroupView {
                name: entry.name.clone(),
                kind: entry.kind.clone(),
                now: entry.now.clone(),
                all: entry.all.clone(),
                selectable: is_selectable_type(kind),
            });
            continue;
        }
        if is_builtin_node_type(kind) {
            continue;
        }
        let endpoint = endpoints.get(&entry.name);
        nodes.push(ProxyNodeView {
            name: entry.name.clone(),
            kind: entry.kind.clone(),
            server: endpoint.and_then(|endpoint| endpoint.server.clone()),
            port: endpoint.and_then(|endpoint| endpoint.port),
            // history 最后一项为 0 表示最近一次失败，不视为有效延迟
            delay_ms: entry.last_delay_ms.filter(|delay| *delay > 0),
            alive: entry.alive,
            udp: entry.udp,
        });
    }

    groups.sort_by(|a, b| a.name.cmp(&b.name));
    nodes.sort_by(|a, b| a.name.cmp(&b.name));
    (groups, nodes)
}

fn build_ready_view(
    mode: Option<String>,
    entries: &[ProxyEntry],
    endpoints: &HashMap<String, StaticEndpoint>,
    updated_at_ms: u64,
) -> MihomoProxiesView {
    let (groups, nodes) = classify_entries(entries, endpoints);
    MihomoProxiesView {
        running: true,
        ready: true,
        mode,
        groups,
        nodes,
        updated_at_ms,
        message: None,
    }
}

/// 构造「不可用」视图：不携带任何代理条目，只描述运行状态与原因。
pub fn unavailable_view(manager: &MihomoProcessManager, message: String) -> MihomoProxiesView {
    let status = manager.status();
    MihomoProxiesView {
        running: status.running,
        ready: false,
        mode: None,
        groups: Vec::new(),
        nodes: Vec::new(),
        updated_at_ms: now_ms(),
        message: Some(message),
    }
}

/// 从进程管理器解析 Controller 客户端（仅内部使用，Secret 不出本函数）。
///
/// 错误为可直接展示的中文说明（不含 Secret）。
pub(crate) fn resolve_client(manager: &MihomoProcessManager) -> Result<ControllerClient, String> {
    let status = manager.status();
    if !status.running {
        return Err("Mihomo 核心未运行，请先启动核心".to_string());
    }
    let (listen, secret) = manager.controller_credentials();
    let Some(secret) = secret else {
        return Err("Mihomo 核心运行中，但缺少 Controller 访问凭据；请停止后重新启动核心".to_string());
    };
    let Some(port) = parse_loopback_port(&listen) else {
        return Err(format!(
            "Controller 监听地址无效（仅允许 127.0.0.1 回环地址）：{listen}"
        ));
    };
    ControllerClient::new(port, secret).map_err(|err| err.to_string())
}

/// 查询运行中 Mihomo 的真实代理组与节点（`get_mihomo_proxies` 后端实现）。
///
/// - 进程未运行：不发起任何 HTTP 请求，返回 `running=false, ready=false` 与原因；
/// - 核心运行但凭据缺失 / Controller 不可达 / 响应异常：返回 `ready=false` 与原因，不带任何条目；
/// - 就绪：返回真实组与节点，并用运行配置静态 `proxies` 补充 `server` / `port`。
pub async fn query_proxies(
    manager: &MihomoProcessManager,
    working_dir: &Path,
) -> MihomoProxiesView {
    if !manager.status().running {
        return unavailable_view(manager, "Mihomo 核心未运行".to_string());
    }
    let client = match resolve_client(manager) {
        Ok(client) => client,
        Err(message) => return unavailable_view(manager, message),
    };

    // `/configs` 仅用于获取运行模式，失败不影响代理列表就绪判定
    let (proxies_result, configs_result) =
        tokio::join!(client.get_proxies(), client.get_configs());
    let entries = match proxies_result {
        Ok(entries) => entries,
        Err(err) => {
            // 复查进程状态，核心可能刚好退出
            let latest = manager.status();
            let message = if !latest.running {
                match latest.last_exit {
                    Some(exit) => format!("Mihomo 核心未运行：{}", exit.message),
                    None => "Mihomo 核心未运行".to_string(),
                }
            } else {
                err.to_string()
            };
            return unavailable_view(manager, message);
        }
    };
    let endpoints = load_static_endpoints(working_dir);
    let mode = configs_result.ok().map(|config| config.mode);
    build_ready_view(mode, &entries, &endpoints, now_ms())
}

fn validate_name(raw: &str, label: &str) -> AppResult<String> {
    if raw.trim().is_empty() {
        return Err(AppError::Proxy(format!("{label}不能为空")));
    }
    if raw.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::Proxy(format!(
            "{label}过长（最多 {MAX_NAME_CHARS} 字符）"
        )));
    }
    if raw.chars().any(char::is_control) {
        return Err(AppError::Proxy(format!("{label}包含控制字符")));
    }
    Ok(raw.to_string())
}

/// 规范化并校验延迟测试目标 URL：仅允许 http / https，不允许内嵌用户名密码。
pub fn normalize_test_url(input: Option<&str>) -> AppResult<String> {
    let raw = input
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_DELAY_TEST_URL);
    if raw.chars().count() > MAX_TEST_URL_CHARS {
        return Err(AppError::Proxy(format!(
            "测速地址过长（最多 {MAX_TEST_URL_CHARS} 字符）"
        )));
    }
    if raw.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err(AppError::Proxy(
            "测速地址不能包含空白或控制字符".to_string(),
        ));
    }
    let parsed = reqwest::Url::parse(raw)
        .map_err(|_| AppError::Proxy("测速地址不是合法的 URL".to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::Proxy(format!(
                "测速地址仅支持 http / https（当前：{other}）"
            )))
        }
    }
    if parsed.host_str().map(str::is_empty).unwrap_or(true) {
        return Err(AppError::Proxy("测速地址缺少主机名".to_string()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::Proxy(
            "测速地址不支持内嵌用户名或密码".to_string(),
        ));
    }
    Ok(parsed.to_string())
}

/// 校验延迟测试超时（毫秒）：省略时取默认 5000，越界拒绝。
pub fn normalize_timeout_ms(input: Option<u32>) -> AppResult<u32> {
    match input {
        None => Ok(DEFAULT_DELAY_TIMEOUT_MS),
        Some(value) if (MIN_DELAY_TIMEOUT_MS..=MAX_DELAY_TIMEOUT_MS).contains(&value) => Ok(value),
        Some(value) => Err(AppError::Proxy(format!(
            "延迟测试超时需在 {MIN_DELAY_TIMEOUT_MS}–{MAX_DELAY_TIMEOUT_MS} 毫秒之间（当前：{value}）"
        ))),
    }
}

/// 对单个节点 / 代理组发起核心侧真实延迟测试（`test_proxy_delay` 后端实现）。
///
/// 参数非法或核心未运行 / 未就绪时返回 `Err`（可读原因）；
/// 测速本身超时 / 失败时返回 `ok=false` 的结果对象，不伪造延迟。
pub async fn test_delay(
    manager: &MihomoProcessManager,
    name: &str,
    url: Option<&str>,
    timeout_ms: Option<u32>,
) -> AppResult<ProxyDelayResult> {
    let name = validate_name(name, "节点名称")?;
    let url = normalize_test_url(url)?;
    let timeout_ms = normalize_timeout_ms(timeout_ms)?;
    let client = resolve_client(manager).map_err(AppError::Proxy)?;
    Ok(run_single(&client, &name, &url, timeout_ms).await)
}

async fn run_single(
    client: &ControllerClient,
    name: &str,
    url: &str,
    timeout_ms: u32,
) -> ProxyDelayResult {
    let outcome = client.get_delay(name, url, timeout_ms).await;
    let tested_at_ms = now_ms();
    match outcome {
        Ok(delay_ms) => ProxyDelayResult {
            name: name.to_string(),
            ok: true,
            delay_ms: Some(delay_ms),
            error: None,
            tested_at_ms,
            url: url.to_string(),
        },
        Err(err) => ProxyDelayResult {
            name: name.to_string(),
            ok: false,
            delay_ms: None,
            // ControllerError 文本已按状态码分类，不含 Secret、节点凭据或原始响应体
            error: Some(err.to_string()),
            tested_at_ms,
            url: url.to_string(),
        },
    }
}

/// 批量延迟测试（`test_proxies_delay` 后端实现）。
///
/// 校验名称数量（1–200）、目标 URL 与超时后，将每个节点作为独立请求并发发起，
/// Rust 侧并发上限 `BATCH_CONCURRENCY`；单项超时 / 失败不影响其余项，结果顺序与输入一致。
pub async fn test_batch_delays(
    manager: &MihomoProcessManager,
    names: &[String],
    url: Option<&str>,
    timeout_ms: Option<u32>,
) -> AppResult<ProxyDelayBatchResult> {
    if names.is_empty() {
        return Err(AppError::Proxy("至少提供一个节点名称".to_string()));
    }
    if names.len() > MAX_BATCH_TEST_NAMES {
        return Err(AppError::Proxy(format!(
            "单次最多测试 {MAX_BATCH_TEST_NAMES} 个节点（当前：{}）",
            names.len()
        )));
    }
    let validated_names: Vec<String> = names
        .iter()
        .map(|name| validate_name(name, "节点名称"))
        .collect::<AppResult<_>>()?;
    let url = normalize_test_url(url)?;
    let timeout_ms = normalize_timeout_ms(timeout_ms)?;
    let client = resolve_client(manager).map_err(AppError::Proxy)?;
    Ok(run_batch(&client, &validated_names, &url, timeout_ms).await)
}

async fn run_batch(
    client: &ControllerClient,
    names: &[String],
    url: &str,
    timeout_ms: u32,
) -> ProxyDelayBatchResult {
    let semaphore = Arc::new(Semaphore::new(BATCH_CONCURRENCY));
    let mut tasks = JoinSet::new();
    for (index, name) in names.iter().enumerate() {
        let client = client.clone();
        let semaphore = Arc::clone(&semaphore);
        let name = name.clone();
        let url = url.to_string();
        tasks.spawn(async move {
            let permit = semaphore.acquire_owned().await.ok();
            let result = run_single(&client, &name, &url, timeout_ms).await;
            drop(permit);
            (index, result)
        });
    }

    let mut ordered: Vec<Option<ProxyDelayResult>> = (0..names.len()).map(|_| None).collect();
    while let Some(joined) = tasks.join_next().await {
        if let Ok((index, result)) = joined {
            ordered[index] = Some(result);
        }
    }

    let tested_at_ms = now_ms();
    let results = ordered
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            item.unwrap_or_else(|| ProxyDelayResult {
                name: names[index].clone(),
                ok: false,
                delay_ms: None,
                error: Some("测速任务异常终止，请重试".to_string()),
                tested_at_ms,
                url: url.to_string(),
            })
        })
        .collect();

    ProxyDelayBatchResult {
        results,
        url: url.to_string(),
        timeout_ms,
        tested_at_ms,
    }
}

/// 切换 `Selector` 组当前节点（`select_proxy` 后端实现）。
///
/// 步骤：读取 `/proxies` 确认组存在、组为 `Selector`、目标在该组 `all` 列表中 →
/// 若当前不是目标则 `PUT /proxies/{group}` → 重新读取 `/proxies` 确认 `now` 已变为目标 →
/// 返回包含最新数据的完整视图。非 Selector 组、目标不在可选列表、核心拒绝均返回可读错误。
pub async fn select_proxy(
    manager: &MihomoProcessManager,
    working_dir: &Path,
    group: &str,
    target: &str,
) -> AppResult<MihomoProxiesView> {
    let group = validate_name(group, "代理组名称")?;
    let target = validate_name(target, "目标节点名称")?;
    let client = resolve_client(manager).map_err(AppError::Proxy)?;

    let entries = client.get_proxies().await.map_err(AppError::from)?;
    let group_entry = entries
        .iter()
        .find(|entry| {
            entry.name == group && (is_group_type(&entry.kind) || !entry.all.is_empty())
        })
        .ok_or_else(|| AppError::Proxy(format!("未找到代理组「{group}」")))?;
    if !is_selectable_type(&group_entry.kind) {
        return Err(AppError::Proxy(format!(
            "代理组「{group}」不支持手动切换（类型：{}，由核心自动选择）",
            group_entry.kind
        )));
    }
    if !group_entry.all.iter().any(|member| member == &target) {
        return Err(AppError::Proxy(format!(
            "目标「{target}」不在代理组「{group}」的可选列表中"
        )));
    }

    if group_entry.now.as_deref() != Some(target.as_str()) {
        client
            .update_selector(&group, &target)
            .await
            .map_err(AppError::from)?;
    }

    let view = query_proxies(manager, working_dir).await;
    if !view.ready {
        return Err(AppError::Controller(view.message.unwrap_or_else(|| {
            "核心未就绪，无法确认切换结果".to_string()
        })));
    }
    let selected = view
        .groups
        .iter()
        .find(|item| item.name == group)
        .and_then(|item| item.now.clone());
    if selected.as_deref() == Some(target.as_str()) {
        Ok(view)
    } else {
        Err(AppError::Proxy(format!(
            "切换请求已提交，但核心当前选择为「{}」，请重试",
            selected.unwrap_or_else(|| "未知".to_string())
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;
    use crate::models::mihomo::MihomoPorts;
    use std::io::{ErrorKind, Read, Write};
    use std::net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, TcpStream};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Mutex, MutexGuard};
    use std::thread;
    use std::time::{Duration, Instant};

    const TEST_SECRET: &str = "0123456789abcdef0123456789abcdef";

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // ---------------- 纯逻辑 / 配置解析 ----------------

    fn sample_entry(
        name: &str,
        kind: &str,
        now: Option<&str>,
        all: &[&str],
        alive: Option<bool>,
        udp: Option<bool>,
        last_delay_ms: Option<u32>,
    ) -> ProxyEntry {
        ProxyEntry {
            name: name.to_string(),
            kind: kind.to_string(),
            now: now.map(str::to_string),
            all: all.iter().map(|item| item.to_string()).collect(),
            alive,
            udp,
            last_delay_ms,
        }
    }

    #[test]
    fn classifies_view_and_never_exposes_credentials() {
        let entries = vec![
            sample_entry("GLOBAL", "Selector", Some("DIRECT"), &["DIRECT"], Some(true), Some(true), None),
            sample_entry("PROXY", "Selector", Some("节点 A"), &["节点 A", "DIRECT", "REJECT"], Some(true), None, Some(55)),
            sample_entry("AUTO", "URLTest", Some("节点 A"), &["节点 A"], Some(true), None, Some(21)),
            sample_entry("FALLBACK", "Fallback", Some("节点 A"), &["节点 A"], None, None, None),
            sample_entry("DIRECT", "Direct", None, &[], Some(true), Some(true), None),
            sample_entry("REJECT", "Reject", None, &[], Some(false), Some(true), None),
            sample_entry("COMPATIBLE", "Compatible", None, &[], Some(true), Some(true), None),
            sample_entry("节点 A", "Shadowsocks", None, &[], Some(true), Some(true), Some(120)),
            sample_entry("拒绝节点", "Http", None, &[], Some(false), Some(false), Some(0)),
            sample_entry("提供方节点", "Vmess", None, &[], None, None, None),
        ];
        let mut endpoints = HashMap::new();
        endpoints.insert(
            "节点 A".to_string(),
            StaticEndpoint {
                server: Some("example.com".to_string()),
                port: Some(443),
            },
        );
        endpoints.insert(
            "拒绝节点".to_string(),
            StaticEndpoint {
                server: Some("127.0.0.1".to_string()),
                port: Some(18080),
            },
        );

        let view = build_ready_view(Some("rule".to_string()), &entries, &endpoints, 1234);
        assert!(view.running && view.ready);
        assert_eq!(view.mode.as_deref(), Some("rule"));
        assert_eq!(view.updated_at_ms, 1234);
        assert_eq!(view.message, None);

        let group_names: Vec<&str> = view.groups.iter().map(|group| group.name.as_str()).collect();
        assert_eq!(group_names, vec!["AUTO", "FALLBACK", "PROXY"], "应排除内置 GLOBAL 组并按名称排序");
        let proxy = view.groups.iter().find(|group| group.name == "PROXY").unwrap();
        assert!(proxy.selectable);
        assert_eq!(proxy.kind, "Selector");
        assert_eq!(proxy.now.as_deref(), Some("节点 A"));
        assert_eq!(proxy.all, vec!["节点 A", "DIRECT", "REJECT"]);
        let auto = view.groups.iter().find(|group| group.name == "AUTO").unwrap();
        assert!(!auto.selectable, "URLTest 组由核心自动选择");
        let fallback = view
            .groups
            .iter()
            .find(|group| group.name == "FALLBACK")
            .unwrap();
        assert!(!fallback.selectable, "Fallback 组由核心自动选择");
        assert_eq!(fallback.now.as_deref(), Some("节点 A"), "自动组仍展示核心当前选择");

        let node_names: Vec<&str> = view.nodes.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(
            node_names,
            vec!["拒绝节点", "提供方节点", "节点 A"],
            "应排除内置项并按名称排序"
        );
        assert!(view.nodes.iter().all(|node| !matches!(
            node.name.as_str(),
            "DIRECT" | "REJECT" | "COMPATIBLE" | "GLOBAL" | "PROXY" | "AUTO"
        )));

        let node_a = view.nodes.iter().find(|node| node.name == "节点 A").unwrap();
        assert_eq!(node_a.kind, "Shadowsocks");
        assert_eq!(node_a.server.as_deref(), Some("example.com"));
        assert_eq!(node_a.port, Some(443));
        assert_eq!(node_a.delay_ms, Some(120));
        assert_eq!(node_a.alive, Some(true));
        assert_eq!(node_a.udp, Some(true));

        let refused = view.nodes.iter().find(|node| node.name == "拒绝节点").unwrap();
        assert_eq!(refused.delay_ms, None, "history 末项为 0 表示失败，不得当作有效延迟");
        assert_eq!(refused.alive, Some(false));

        let provider = view.nodes.iter().find(|node| node.name == "提供方节点").unwrap();
        assert_eq!(provider.server, None, "无静态配置的节点保持未知，不伪造");
        assert_eq!(provider.port, None);
        assert_eq!(provider.delay_ms, None);
        assert_eq!(provider.alive, None);

        let json = serde_json::to_string(&view).unwrap();
        assert!(json.contains("\"delayMs\":120"));
        assert!(json.contains("\"selectable\":true"));
        assert!(!json.contains("GLOBAL"));
        for forbidden in ["password", "username", "uuid", "private-key", "ws-opts"] {
            assert!(!json.contains(forbidden), "视图 JSON 不应包含敏感字段名 {forbidden}: {json}");
        }
    }

    #[test]
    fn load_static_endpoints_reads_only_server_and_port() {
        let dir = unique_temp_dir("proxy-static");
        let text = r#"
mixed-port: 7890
proxies:
  - name: "节点 A"
    type: ss
    server: 203.0.113.10
    port: 8388
    cipher: aes-128-gcm
    password: "plain-password-secret"
    udp: true
  - name: "节点 B"
    type: vmess
    server: "b.example.com"
    port: 443
    uuid: "11111111-2222-3333-4444-555555555555"
    ws-opts:
      path: "/ws-secret"
      headers:
        Host: "ws.example.com"
  - name: "无端口节点"
    type: tuic
    server: "c.example.com"
    sni: "sni-secret-value"
  - name: "无地址条目"
    type: direct
proxy-groups: []
"#;
        std::fs::write(dir.join(config::RUNTIME_CONFIG_FILE), text).unwrap();
        let endpoints = load_static_endpoints(&dir);
        assert_eq!(endpoints.len(), 3);
        assert_eq!(
            endpoints["节点 A"],
            StaticEndpoint {
                server: Some("203.0.113.10".to_string()),
                port: Some(8388),
            }
        );
        assert_eq!(
            endpoints["节点 B"],
            StaticEndpoint {
                server: Some("b.example.com".to_string()),
                port: Some(443),
            }
        );
        assert_eq!(
            endpoints["无端口节点"],
            StaticEndpoint {
                server: Some("c.example.com".to_string()),
                port: None,
            }
        );
        assert!(!endpoints.contains_key("无地址条目"));

        let debug = format!("{endpoints:?}");
        for forbidden in [
            "plain-password-secret",
            "11111111-2222-3333-4444-555555555555",
            "ws-secret",
            "sni-secret-value",
            "aes-128-gcm",
        ] {
            assert!(!debug.contains(forbidden), "静态端点解析不应保留 {forbidden}: {debug}");
        }

        // 非法 YAML / 缺失文件：不阻断展示，返回空映射
        std::fs::write(dir.join(config::RUNTIME_CONFIG_FILE), "proxies: [unclosed").unwrap();
        assert!(load_static_endpoints(&dir).is_empty());
        std::fs::remove_file(dir.join(config::RUNTIME_CONFIG_FILE)).unwrap();
        assert!(load_static_endpoints(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validates_delay_urls_timeouts_and_names() {
        assert_eq!(normalize_test_url(None).unwrap(), DEFAULT_DELAY_TEST_URL);
        assert_eq!(normalize_test_url(Some("   ")).unwrap(), DEFAULT_DELAY_TEST_URL);
        assert_eq!(
            normalize_test_url(Some(" https://example.com/204 ")).unwrap(),
            "https://example.com/204"
        );
        assert_eq!(
            normalize_test_url(Some("http://127.0.0.1:8080/generate_204")).unwrap(),
            "http://127.0.0.1:8080/generate_204"
        );

        for bad in [
            "ftp://example.com/x",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "not a url",
            "http://",
            "http://exa mple.com/x",
            "http://user:pass@example.com/x",
            "http://user@example.com/x",
            "http://example.com:99999/x",
        ] {
            let err = normalize_test_url(Some(bad)).unwrap_err();
            assert!(err.to_string().starts_with("代理错误："), "{bad} -> {err}");
        }
        let err = normalize_test_url(Some("ftp://user:top-secret@example.com/x"))
            .unwrap_err()
            .to_string();
        assert!(!err.contains("top-secret"), "错误文本不得回显输入中的凭据：{err}");

        let too_long = format!("http://example.com/{}", "a".repeat(MAX_TEST_URL_CHARS));
        assert!(normalize_test_url(Some(&too_long))
            .unwrap_err()
            .to_string()
            .contains("过长"));

        assert_eq!(normalize_timeout_ms(None).unwrap(), DEFAULT_DELAY_TIMEOUT_MS);
        assert_eq!(normalize_timeout_ms(Some(1000)).unwrap(), 1000);
        assert_eq!(normalize_timeout_ms(Some(10_000)).unwrap(), 10_000);
        for bad in [0, 999, 10_001, u32::MAX] {
            let err = normalize_timeout_ms(Some(bad)).unwrap_err().to_string();
            assert!(err.contains("1000–10000"), "{bad} -> {err}");
        }

        assert!(validate_name("   ", "节点名称")
            .unwrap_err()
            .to_string()
            .contains("不能为空"));
        assert!(validate_name("bad\u{0007}name", "节点名称")
            .unwrap_err()
            .to_string()
            .contains("控制字符"));
        assert!(validate_name(&"n".repeat(MAX_NAME_CHARS + 1), "节点名称")
            .unwrap_err()
            .to_string()
            .contains("过长"));
        assert_eq!(validate_name(" 节点 A ", "节点名称").unwrap(), " 节点 A ");
    }

    #[tokio::test]
    async fn batch_and_single_reject_invalid_inputs_and_report_stopped_core() {
        let manager = MihomoProcessManager::new();
        let err = test_batch_delays(&manager, &[], None, None).await.unwrap_err();
        assert!(err.to_string().contains("至少提供一个节点"), "{err}");
        let oversize = vec!["节点".to_string(); MAX_BATCH_TEST_NAMES + 1];
        let err = test_batch_delays(&manager, &oversize, None, None).await.unwrap_err();
        assert!(err.to_string().contains("最多测试 200"), "{err}");
        let err = test_batch_delays(&manager, &["节点".to_string()], Some("ftp://x"), None)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("http / https"), "{err}");
        let err = test_batch_delays(&manager, &["节点".to_string()], None, Some(50))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("1000"), "{err}");
        let err = test_batch_delays(&manager, &["节点".to_string()], None, None)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("未运行"), "{err}");
        let err = test_delay(&manager, "节点", None, None).await.unwrap_err();
        assert!(err.to_string().contains("未运行"), "{err}");

        let view = query_proxies(&manager, Path::new(".")).await;
        assert!(!view.running && !view.ready);
        assert!(view.groups.is_empty() && view.nodes.is_empty());
        assert!(view.message.unwrap_or_default().contains("未运行"));
    }

    // ---------------- Stub Controller（协议与并发） ----------------

    struct MockServer {
        port: u16,
        stop: Arc<AtomicBool>,
        accept_handle: Option<thread::JoinHandle<()>>,
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl MockServer {
        fn start<F>(handler: F) -> Self
        where
            F: Fn(&str) -> (u16, String) + Send + Sync + 'static,
        {
            let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
                .expect("绑定桩端口失败");
            listener.set_nonblocking(true).expect("设置非阻塞失败");
            let port = listener.local_addr().unwrap().port();
            let stop = Arc::new(AtomicBool::new(false));
            let requests = Arc::new(Mutex::new(Vec::new()));
            let handler = Arc::new(handler);
            let stop_flag = Arc::clone(&stop);
            let request_log = Arc::clone(&requests);

            let accept_handle = thread::spawn(move || {
                let mut workers: Vec<thread::JoinHandle<()>> = Vec::new();
                while !stop_flag.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let handler = Arc::clone(&handler);
                            let request_log = Arc::clone(&request_log);
                            workers.push(thread::spawn(move || {
                                let mut stream = stream;
                                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                                let mut raw = Vec::new();
                                let mut buf = [0u8; 1024];
                                loop {
                                    match stream.read(&mut buf) {
                                        Ok(0) => break,
                                        Ok(read) => {
                                            raw.extend_from_slice(&buf[..read]);
                                            if raw.windows(4).any(|window| window == b"\r\n\r\n") {
                                                break;
                                            }
                                        }
                                        Err(_) => break,
                                    }
                                }
                                let text = String::from_utf8_lossy(&raw).into_owned();
                                lock(&request_log).push(text.clone());
                                let (status, body) = handler(&text);
                                let reason = match status {
                                    200 => "OK",
                                    204 => "No Content",
                                    400 => "Bad Request",
                                    401 => "Unauthorized",
                                    404 => "Not Found",
                                    503 => "Service Unavailable",
                                    504 => "Gateway Timeout",
                                    _ => "Stub",
                                };
                                let response = format!(
                                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                    body.len()
                                );
                                let _ = stream.write_all(response.as_bytes());
                                let _ = stream.flush();
                                let _ = stream.shutdown(Shutdown::Write);
                            }));
                        }
                        Err(err) if err.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(3));
                        }
                        Err(_) => break,
                    }
                }
                for worker in workers {
                    let _ = worker.join();
                }
            });

            Self {
                port,
                stop,
                accept_handle: Some(accept_handle),
                requests,
            }
        }

        fn client(&self, secret: &str) -> ControllerClient {
            ControllerClient::new(self.port, secret.to_string()).expect("创建 Controller 客户端失败")
        }

        fn requests(&self) -> Vec<String> {
            lock(&self.requests).clone()
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.accept_handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn request_path(request: &str) -> &str {
        request
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn stub_batch_limits_concurrency_and_isolates_failures() {
        let in_flight = Arc::new(AtomicUsize::new(0));
        let peak_in_flight = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&in_flight);
        let peak = Arc::clone(&peak_in_flight);
        let server = MockServer::start(move |request| {
            let path = request_path(request);
            if path.contains("/proxies/slow-") {
                let current = counter.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(current, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(150));
                counter.fetch_sub(1, Ordering::SeqCst);
                return (200, r#"{"delay":42}"#.to_string());
            }
            if path.contains("/proxies/timeout-") {
                return (504, r#"{"message":"Timeout"}"#.to_string());
            }
            if path.contains("/proxies/fail-") {
                return (
                    503,
                    r#"{"message":"An error occurred in the delay test"}"#.to_string(),
                );
            }
            if path.contains("/proxies/missing-") {
                return (404, r#"{"message":"Resource not found"}"#.to_string());
            }
            (200, r#"{"delay":17}"#.to_string())
        });
        let client = server.client(TEST_SECRET);
        let url = "http://example.com/generate_204";

        // 并发上限：9 个各耗时 150 ms 的请求应分波执行（约 2 波），峰值不超过 4
        let names: Vec<String> = (0..9).map(|index| format!("slow-{index}")).collect();
        let started = Instant::now();
        let batch = run_batch(&client, &names, url, 3000).await;
        let elapsed = started.elapsed();
        assert_eq!(batch.results.len(), 9);
        for (index, result) in batch.results.iter().enumerate() {
            assert_eq!(result.name, format!("slow-{index}"));
            assert!(result.ok, "{result:?}");
            assert_eq!(result.delay_ms, Some(42));
            assert_eq!(result.error, None);
            assert_eq!(result.url, url);
        }
        assert_eq!(batch.url, url);
        assert_eq!(batch.timeout_ms, 3000);
        let peak = peak_in_flight.load(Ordering::SeqCst);
        assert!(
            peak <= BATCH_CONCURRENCY,
            "并发不得超过上限 {BATCH_CONCURRENCY}，实际峰值 {peak}"
        );
        assert!(peak >= 2, "请求应真实并发，实际峰值 {peak}");
        assert!(elapsed >= Duration::from_millis(280), "应分波执行：{elapsed:?}");
        assert!(elapsed < Duration::from_millis(1200), "不应串行执行：{elapsed:?}");

        let requests = server.requests();
        assert_eq!(requests.len(), 9);
        assert!(requests.iter().all(|request| {
            request.contains("url=http%3A%2F%2Fexample.com%2Fgenerate_204")
                && request.contains("timeout=3000")
                && request.to_ascii_lowercase().contains("authorization: bearer")
        }));

        // 单项失败隔离 + 顺序与输入一致
        let names: Vec<String> = ["ok-1", "timeout-1", "fail-1", "missing-1"]
            .iter()
            .map(|name| name.to_string())
            .collect();
        let batch = run_batch(&client, &names, url, 1500).await;
        assert_eq!(batch.results.len(), 4);
        assert!(batch.results[0].ok && batch.results[0].delay_ms == Some(17));

        let timed_out = &batch.results[1];
        assert_eq!(timed_out.name, "timeout-1");
        assert!(!timed_out.ok);
        assert_eq!(timed_out.delay_ms, None, "超时不得伪造延迟");
        let timeout_error = timed_out.error.clone().unwrap_or_default();
        assert!(timeout_error.contains("超时"), "{timeout_error}");

        let failed = &batch.results[2];
        assert!(!failed.ok && failed.delay_ms.is_none());
        let failure_error = failed.error.clone().unwrap_or_default();
        assert!(failure_error.contains("失败"), "{failure_error}");

        let missing = &batch.results[3];
        assert!(!missing.ok && missing.delay_ms.is_none());
        assert!(missing
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("未找到"));

        let json = serde_json::to_string(&batch).unwrap();
        for forbidden in ["An error occurred", "Resource not found", "\"message\"", "Timeout\""] {
            assert!(!json.contains(forbidden), "结果不得包含原始响应体片段 {forbidden}: {json}");
        }

        // 单节点失败同样以 ok=false + 可读错误返回
        let single = run_single(&client, "fail-9", url, 1500).await;
        assert!(!single.ok);
        assert_eq!(single.delay_ms, None);
        assert!(single.error.unwrap_or_default().contains("失败"));
    }

    // ---------------- 真实 Mihomo 端到端 ----------------

    /// 测试用 HTTP 代理桩：接受 CONNECT 并真实转发到目标地址（用于延迟测试）。
    struct ProxyTunnelStub {
        port: u16,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl ProxyTunnelStub {
        fn start() -> Self {
            let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
                .expect("绑定代理桩失败");
            listener.set_nonblocking(true).expect("设置非阻塞失败");
            let port = listener.local_addr().unwrap().port();
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stop);
            let handle = thread::spawn(move || {
                let mut workers: Vec<thread::JoinHandle<()>> = Vec::new();
                while !stop_flag.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            workers.push(thread::spawn(move || {
                                handle_http_proxy_conn(stream);
                            }));
                        }
                        Err(err) if err.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
                for worker in workers {
                    let _ = worker.join();
                }
            });
            Self {
                port,
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for ProxyTunnelStub {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn read_until_headers(stream: &mut TcpStream) -> Option<Vec<u8>> {
        let mut raw = Vec::new();
        let mut buf = [0u8; 2048];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => return None,
                Ok(read) => {
                    raw.extend_from_slice(&buf[..read]);
                    if raw.windows(4).any(|window| window == b"\r\n\r\n") {
                        return Some(raw);
                    }
                    if raw.len() > 16 * 1024 {
                        return None;
                    }
                }
            }
        }
    }

    fn handle_http_proxy_conn(mut stream: TcpStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let Some(head) = read_until_headers(&mut stream) else {
            return;
        };
        let text = String::from_utf8_lossy(&head);
        let first_line = text.lines().next().unwrap_or("").to_string();
        if let Some(target) = first_line.strip_prefix("CONNECT ") {
            let target_addr = target.split_whitespace().next().unwrap_or("");
            let Ok(upstream) = TcpStream::connect(target_addr) else {
                let _ = stream.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n");
                return;
            };
            let _ = upstream.set_read_timeout(Some(Duration::from_secs(5)));
            if stream
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .is_err()
            {
                return;
            }
            let _ = stream.flush();
            let Ok(mut client_reader) = stream.try_clone() else {
                return;
            };
            let Ok(mut upstream_writer) = upstream.try_clone() else {
                return;
            };
            let forward = thread::spawn(move || {
                let _ = std::io::copy(&mut client_reader, &mut upstream_writer);
                let _ = upstream_writer.shutdown(Shutdown::Write);
            });
            let mut upstream_reader = upstream;
            let _ = std::io::copy(&mut upstream_reader, &mut stream);
            let _ = stream.shutdown(Shutdown::Write);
            let _ = forward.join();
        } else {
            // 非 CONNECT 的普通请求（如 DIRECT）：仍返回 204，保证测试确定性
            let _ = stream.write_all(
                b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            let _ = stream.flush();
            let _ = stream.shutdown(Shutdown::Write);
        }
    }

    /// 挂起桩：接受连接但永不响应，用于制造真实的延迟测试超时。
    struct StallServer {
        port: u16,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
        held: Arc<Mutex<Vec<TcpStream>>>,
    }

    impl StallServer {
        fn start() -> Self {
            let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
                .expect("绑定挂起桩失败");
            listener.set_nonblocking(true).expect("设置非阻塞失败");
            let port = listener.local_addr().unwrap().port();
            let stop = Arc::new(AtomicBool::new(false));
            let held = Arc::new(Mutex::new(Vec::new()));
            let stop_flag = Arc::clone(&stop);
            let held_flag = Arc::clone(&held);
            let handle = thread::spawn(move || {
                while !stop_flag.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            lock(&held_flag).push(stream);
                        }
                        Err(err) if err.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                port,
                stop,
                handle: Some(handle),
                held,
            }
        }
    }

    impl Drop for StallServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
            lock(&self.held).clear();
        }
    }

    fn closed_port() -> u16 {
        let listener =
            TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).expect("绑定临时端口失败");
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        port
    }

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

    struct RealEnv {
        dir: PathBuf,
        proxy_stub: ProxyTunnelStub,
        target_server: MockServer,
        stall: StallServer,
        closed_port: u16,
        ports: MihomoPorts,
        secret: String,
        manager: MihomoProcessManager,
    }

    impl RealEnv {
        fn new(tag: &str) -> Self {
            let dir = unique_temp_dir(&format!("proxy-e2e-{tag}"));
            let proxy_stub = ProxyTunnelStub::start();
            let target_server = MockServer::start(|request| {
                if request.starts_with("HEAD ") || request.starts_with("GET ") {
                    (204, String::new())
                } else {
                    (400, String::new())
                }
            });
            let stall = StallServer::start();
            let closed_port = closed_port();
            let ports = free_ports();
            let secret = TEST_SECRET.to_string();
            let target_url = format!("http://127.0.0.1:{}/generate_204", target_server.port);
            let config_text = format!(
                "port: {}\nsocks-port: {}\nmixed-port: {}\nallow-lan: false\nbind-address: 127.0.0.1\nmode: rule\nlog-level: info\nexternal-controller: 127.0.0.1:{}\nsecret: {secret}\nprofile:\n  store-selected: true\nproxies:\n  - name: \"本地HTTP节点\"\n    type: http\n    server: 127.0.0.1\n    port: {}\n    username: \"node-user-secret\"\n    password: \"node-pass-secret\"\n  - name: \"挂起节点\"\n    type: http\n    server: 127.0.0.1\n    port: {}\n  - name: \"拒绝节点\"\n    type: http\n    server: 127.0.0.1\n    port: {}\nproxy-groups:\n  - name: \"PROXY\"\n    type: select\n    proxies:\n      - \"本地HTTP节点\"\n      - \"挂起节点\"\n      - \"拒绝节点\"\n      - DIRECT\n  - name: \"测试 组/一\"\n    type: select\n    proxies:\n      - \"本地HTTP节点\"\n      - \"拒绝节点\"\n  - name: \"AUTO\"\n    type: url-test\n    proxies:\n      - \"本地HTTP节点\"\n      - \"拒绝节点\"\n    url: \"{target_url}\"\n    interval: 300\nrules:\n  - MATCH,PROXY\n",
                ports.http,
                ports.socks,
                ports.mixed,
                ports.controller,
                proxy_stub.port,
                stall.port,
                closed_port,
            );
            std::fs::write(dir.join(config::RUNTIME_CONFIG_FILE), config_text)
                .expect("写入测试运行配置失败");

            let manager = MihomoProcessManager::new();
            manager
                .start(dir.clone(), &ports)
                .expect("启动真实 Mihomo 失败");
            Self {
                dir,
                proxy_stub,
                target_server,
                stall,
                closed_port,
                ports,
                secret,
                manager,
            }
        }

        fn target_url(&self) -> String {
            format!("http://127.0.0.1:{}/generate_204", self.target_server.port)
        }

        async fn wait_ready(&self) -> MihomoProxiesView {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let view = query_proxies(&self.manager, &self.dir).await;
                if view.ready {
                    return view;
                }
                if Instant::now() >= deadline {
                    panic!("核心在预期时间内未就绪：{:?}", view.message);
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }

    impl Drop for RealEnv {
        fn drop(&mut self) {
            let _ = self.manager.stop();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    async fn poll_view<F>(
        manager: &MihomoProcessManager,
        dir: &Path,
        predicate: F,
    ) -> MihomoProxiesView
    where
        F: Fn(&MihomoProxiesView) -> bool,
    {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let view = query_proxies(manager, dir).await;
            if predicate(&view) {
                return view;
            }
            if Instant::now() >= deadline {
                panic!("等待代理视图状态超时：{view:?}");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn real_mihomo_proxies_delay_switch_and_persistence() {
        let env = RealEnv::new("full");
        let view = env.wait_ready().await;

        // 1. 视图结构：真实代理组与节点，内置项不混入
        assert!(view.running && view.ready);
        assert_eq!(view.mode.as_deref(), Some("rule"));
        assert_eq!(view.message, None);
        let group_names: Vec<&str> = view.groups.iter().map(|group| group.name.as_str()).collect();
        assert!(group_names.contains(&"PROXY"), "{group_names:?}");
        assert!(group_names.contains(&"AUTO"), "{group_names:?}");
        assert!(group_names.contains(&"测试 组/一"), "{group_names:?}");
        assert!(!group_names.contains(&"GLOBAL"), "内置 GLOBAL 组不应展示：{group_names:?}");

        let proxy = view.groups.iter().find(|group| group.name == "PROXY").unwrap();
        assert_eq!(proxy.kind, "Selector");
        assert!(proxy.selectable);
        assert_eq!(
            proxy.all,
            vec!["本地HTTP节点", "挂起节点", "拒绝节点", "DIRECT"]
        );
        assert_eq!(proxy.now.as_deref(), Some("本地HTTP节点"));
        let auto = view.groups.iter().find(|group| group.name == "AUTO").unwrap();
        assert_eq!(auto.kind, "URLTest");
        assert!(!auto.selectable, "URLTest 组由核心自动选择，不允许手动切换");

        let local = view.nodes.iter().find(|node| node.name == "本地HTTP节点").unwrap();
        assert_eq!(local.kind, "Http");
        assert_eq!(local.server.as_deref(), Some("127.0.0.1"));
        assert_eq!(local.port, Some(env.proxy_stub.port));
        let stalled = view.nodes.iter().find(|node| node.name == "挂起节点").unwrap();
        assert_eq!(stalled.server.as_deref(), Some("127.0.0.1"));
        assert_eq!(stalled.port, Some(env.stall.port));
        let refused = view.nodes.iter().find(|node| node.name == "拒绝节点").unwrap();
        assert_eq!(refused.port, Some(env.closed_port));
        assert!(
            !view
                .nodes
                .iter()
                .any(|node| matches!(node.name.as_str(), "DIRECT" | "REJECT" | "COMPATIBLE")),
            "内置代理不应作为节点展示"
        );

        let view_json = serde_json::to_string(&view).unwrap();
        for forbidden in [
            "node-user-secret",
            "node-pass-secret",
            env.secret.as_str(),
            "password",
            "username",
        ] {
            assert!(
                !view_json.contains(forbidden),
                "代理视图不得包含凭据字段 {forbidden}: {view_json}"
            );
        }

        let url = env.target_url();

        // 2. 单节点真实延迟：成功返回核心实测毫秒数
        let ok = test_delay(&env.manager, "本地HTTP节点", Some(&url), Some(3000))
            .await
            .expect("单节点测速调用失败");
        assert!(ok.ok, "{ok:?}");
        let delay = ok.delay_ms.expect("成功测速应返回真实毫秒数");
        assert!(delay > 0 && delay <= 3000, "延迟异常：{delay}");
        assert_eq!(ok.error, None);
        assert_eq!(ok.name, "本地HTTP节点");
        assert_eq!(ok.url, url);

        // 3. 超时：等待核心自己的超时并返回 ok=false + 可读错误
        let started = Instant::now();
        let timed_out = test_delay(&env.manager, "挂起节点", Some(&url), Some(1000))
            .await
            .expect("超时测速调用失败");
        let elapsed = started.elapsed();
        assert!(!timed_out.ok);
        assert_eq!(timed_out.delay_ms, None, "超时不得伪造延迟");
        let timeout_error = timed_out.error.unwrap_or_default();
        assert!(timeout_error.contains("超时"), "超时错误应可读：{timeout_error}");
        assert!(elapsed >= Duration::from_millis(850), "应等待至核心超时：{elapsed:?}");
        assert!(elapsed < Duration::from_secs(5), "超时后应及时返回：{elapsed:?}");

        // 4. 连接被拒绝 / 未知节点：ok=false + 可读错误
        let failed = test_delay(&env.manager, "拒绝节点", Some(&url), Some(2000))
            .await
            .expect("失败测速调用失败");
        assert!(!failed.ok);
        assert_eq!(failed.delay_ms, None);
        let failed_error = failed.error.clone().unwrap_or_default();
        assert!(failed_error.contains("失败"), "{failed:?}");

        let missing = test_delay(&env.manager, "不存在节点", Some(&url), Some(1000))
            .await
            .expect("未知节点应返回结果对象");
        assert!(!missing.ok);
        assert_eq!(missing.delay_ms, None);
        let missing_error = missing.error.clone().unwrap_or_default();
        assert!(missing_error.contains("未找到"), "{missing:?}");

        // 5. 批量：顺序一致、单项失败隔离
        let names: Vec<String> = ["本地HTTP节点", "挂起节点", "拒绝节点", "不存在节点"]
            .iter()
            .map(|name| name.to_string())
            .collect();
        let batch = test_batch_delays(&env.manager, &names, Some(&url), Some(1000))
            .await
            .expect("批量测速调用失败");
        assert_eq!(batch.results.len(), 4);
        assert_eq!(batch.url, url);
        assert_eq!(batch.timeout_ms, 1000);
        assert_eq!(batch.results[0].name, "本地HTTP节点");
        assert!(batch.results[0].ok && batch.results[0].delay_ms.unwrap_or(0) > 0);
        assert!(!batch.results[1].ok
            && batch.results[1].error.as_deref().unwrap_or("").contains("超时"));
        assert!(!batch.results[2].ok
            && batch.results[2].error.as_deref().unwrap_or("").contains("失败"));
        assert!(!batch.results[3].ok
            && batch.results[3].error.as_deref().unwrap_or("").contains("未找到"));
        let batch_json = serde_json::to_string(&batch).unwrap();
        assert!(!batch_json.contains("An error occurred"), "{batch_json}");
        assert!(!batch_json.contains("\"Timeout\""), "{batch_json}");
        assert!(!batch_json.contains("node-pass-secret"), "{batch_json}");

        // 6. 测速后视图：成功节点有真实延迟，失败节点没有伪造延迟
        let refreshed = poll_view(&env.manager, &env.dir, |view| {
            view.nodes
                .iter()
                .find(|node| node.name == "本地HTTP节点")
                .and_then(|node| node.delay_ms)
                .is_some()
                && view
                    .nodes
                    .iter()
                    .find(|node| node.name == "拒绝节点")
                    .map(|node| node.alive)
                    == Some(Some(false))
        })
        .await;
        assert!(refreshed
            .nodes
            .iter()
            .find(|node| node.name == "本地HTTP节点")
            .and_then(|node| node.delay_ms)
            .is_some());
        assert_eq!(
            refreshed
                .nodes
                .iter()
                .find(|node| node.name == "拒绝节点")
                .and_then(|node| node.delay_ms),
            None
        );
        assert_eq!(
            refreshed
                .nodes
                .iter()
                .find(|node| node.name == "挂起节点")
                .and_then(|node| node.delay_ms),
            None
        );

        // 7. Selector 切换：now 变化 + 返回最新视图
        let switched = select_proxy(&env.manager, &env.dir, "PROXY", "挂起节点")
            .await
            .expect("切换 PROXY 应成功");
        assert_eq!(
            switched
                .groups
                .iter()
                .find(|group| group.name == "PROXY")
                .and_then(|group| group.now.as_deref()),
            Some("挂起节点")
        );
        assert!(!serde_json::to_string(&switched).unwrap().contains("node-pass-secret"));

        // 目标不在可选列表 / 非 Selector 组 / 不存在的组：可读错误且不改变现状
        let err = select_proxy(&env.manager, &env.dir, "PROXY", "不存在节点")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("不在代理组"), "{err}");
        let err = select_proxy(&env.manager, &env.dir, "AUTO", "本地HTTP节点")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("不支持手动切换"), "{err}");
        let err = select_proxy(&env.manager, &env.dir, "不存在组", "本地HTTP节点")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("未找到代理组"), "{err}");
        let unchanged = query_proxies(&env.manager, &env.dir).await;
        assert_eq!(
            unchanged
                .groups
                .iter()
                .find(|group| group.name == "PROXY")
                .and_then(|group| group.now.as_deref()),
            Some("挂起节点")
        );

        // 8. 含空格 / 中文 / 斜杠的 Selector 组切换（路径编码端到端）
        let switched = select_proxy(&env.manager, &env.dir, "测试 组/一", "拒绝节点")
            .await
            .expect("特殊字符组切换应成功");
        assert_eq!(
            switched
                .groups
                .iter()
                .find(|group| group.name == "测试 组/一")
                .and_then(|group| group.now.as_deref()),
            Some("拒绝节点")
        );

        // 9. 重启核心后选择保持（profile.store-selected: true 由核心处理）
        env.manager.stop().expect("停止核心失败");
        env.manager
            .start(env.dir.clone(), &env.ports)
            .expect("重启核心失败");
        let after_restart = env.wait_ready().await;
        assert_eq!(
            after_restart
                .groups
                .iter()
                .find(|group| group.name == "PROXY")
                .and_then(|group| group.now.as_deref()),
            Some("挂起节点"),
            "重启后 PROXY 的选择应保持"
        );
        assert_eq!(
            after_restart
                .groups
                .iter()
                .find(|group| group.name == "测试 组/一")
                .and_then(|group| group.now.as_deref()),
            Some("拒绝节点"),
            "重启后特殊字符组的选择应保持"
        );

        // 10. 停止核心：未运行 / 未就绪、不返回条目、测速给出可读错误
        env.manager.stop().expect("停止核心失败");
        let stopped = query_proxies(&env.manager, &env.dir).await;
        assert!(!stopped.running && !stopped.ready);
        assert!(stopped.groups.is_empty() && stopped.nodes.is_empty());
        assert!(stopped.message.unwrap_or_default().contains("未运行"));
        let err = test_delay(&env.manager, "本地HTTP节点", Some(&url), None)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("未运行"), "{err}");
    }

    #[tokio::test]
    async fn real_mihomo_minimal_config_has_no_groups_or_nodes() {
        let dir = unique_temp_dir("proxy-e2e-minimal");
        let ports = free_ports();
        let manager = MihomoProcessManager::new();
        manager
            .start(dir.clone(), &ports)
            .expect("启动最小配置核心失败");

        let deadline = Instant::now() + Duration::from_secs(10);
        let view = loop {
            let view = query_proxies(&manager, &dir).await;
            if view.ready {
                break view;
            }
            if Instant::now() >= deadline {
                let _ = manager.stop();
                let _ = std::fs::remove_dir_all(&dir);
                panic!("最小配置核心未就绪：{:?}", view.message);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };

        assert!(view.running && view.ready);
        assert_eq!(view.mode.as_deref(), Some("rule"));
        assert!(view.groups.is_empty(), "最小配置不应有代理组：{:?}", view.groups);
        assert!(view.nodes.is_empty(), "最小配置不应有节点：{:?}", view.nodes);

        manager.stop().expect("停止核心失败");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
