//! DNS 诊断（P4-003）。
//!
//! 关键约束：
//! - 诊断只读配置源与数据库，不写 `config.yaml` / `override.yaml` / 数据库；
//! - 主核心运行且就绪时经运行中核心的 Controller `GET /dns/query` 查询（真实运行配置）；
//!   主核心未运行时以当前保存配置的 `dns` 段启动独立临时 Mihomo 诊断核心（独立 `-d` 目录 /
//!   回环随机端口 / 随机 Secret），`Drop` 守卫保证终止进程并删除临时目录；
//! - 命中策略按生效 `dns.nameserver-policy` 的域名模式静态匹配（与 Mihomo 实测语义一致：
//!   精确 / `+.` 自身与所有子域 / `*.` 仅单层子域），无法静态匹配的模式（`geosite:` 等）明确说明；
//! - Fake-IP 判定结合生效的 `enhanced-mode` / `fake-ip-range` / `fake-ip-filter`，并向回环 DNS
//!   监听发送一次真实 UDP A 查询观察实际返回（`/dns/query` 返回真实解析结果，不走 Fake-IP）；
//! - 返回值 / 错误不含 Secret、凭据或完整配置；临时核心日志尾部经脱敏截断。
//!
//! 真实 Mihomo v1.19.35 前置实验（`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-experiment/`）：
//! - `/dns/query` 返回 `Status` 与 `Answer[]{name,type,TTL,data}`，不返回 Fake-IP，遵循 `nameserver-policy`；
//! - `nameserver-policy` 模式：精确仅匹配自身；`+.x` 匹配 x 与所有子域；`*.x` 仅匹配单层子域；
//! - 核心 DNS 监听（`dns.listen` UDP）在 fake-ip 模式下 A 查询返回 `198.18.x.x`；命中
//!   `fake-ip-filter` 返回真实地址；AAAA 返回空答案。

use std::fs::{self, OpenOptions};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket as StdUdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_yaml_ng::{Mapping, Value};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::Database;
use crate::geodata;
use crate::mihomo::binary;
use crate::mihomo::config as mihomo_config;
use crate::mihomo::controller::{ControllerClient, ControllerError};
use crate::mihomo::process::MihomoProcessManager;
use crate::mihomo::runtime::parse_loopback_port;
use crate::profiles::ProfilePaths;
use crate::models::dns::{
    DnsAnswerRecord, DnsDiagSource, DnsDiagnosisContext, DnsDiagnosisReport, DnsFakeIpInfo,
    DnsPolicyEntry, DnsPolicyHit,
};
use crate::security::redact;

use super::service;
use super::validate;

/// 经核心 DNS 监听实测 A 记录的等待上限
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
/// 临时诊断核心 `/version` 就绪等待上限
const DIAG_READY_TIMEOUT: Duration = Duration::from_millis(6000);
/// 单条答案文本最大长度（TXT 记录可能较长）
const MAX_ANSWER_DATA_CHARS: usize = 512;
/// Fake-IP 默认网段（与 Mihomo 默认一致）
const DEFAULT_FAKE_IP_RANGE: &str = "198.18.0.1/16";
/// 默认增强模式（与 Mihomo 默认一致）
const DEFAULT_ENHANCED_MODE: &str = "redir-host";

/// 会话内最近一次 DNS 诊断结果（供诊断导出读取；不持久化到磁盘）。
#[derive(Default)]
pub struct DnsDiagnosisStore {
    latest: Mutex<Option<DnsDiagnosisReport>>,
}

impl DnsDiagnosisStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<DnsDiagnosisReport>> {
        self.latest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn set(&self, report: DnsDiagnosisReport) {
        *self.lock() = Some(report);
    }

    pub fn latest(&self) -> Option<DnsDiagnosisReport> {
        self.lock().clone()
    }
}

/* --------------------------------- 生效 DNS 配置解析 --------------------------------- */

/// 从生效运行配置（YAML 文本）解析出的 DNS 关键设置（仅诊断所需字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EffectiveDns {
    /// 配置中是否存在 `dns` 段
    pub has_section: bool,
    /// `dns.enable`（缺省按 true 处理）
    pub enabled: bool,
    pub enhanced_mode: String,
    /// 回环 `dns.listen`（规范化 `127.0.0.1:<port>`；非回环 / 未配置为 None）
    pub listen: Option<String>,
    pub fake_ip_range: String,
    pub fake_ip_filter: Vec<String>,
    pub nameserver_policy: Vec<DnsPolicyEntry>,
}

impl Default for EffectiveDns {
    fn default() -> Self {
        Self {
            has_section: false,
            enabled: false,
            enhanced_mode: DEFAULT_ENHANCED_MODE.to_string(),
            listen: None,
            fake_ip_range: DEFAULT_FAKE_IP_RANGE.to_string(),
            fake_ip_filter: Vec::new(),
            nameserver_policy: Vec::new(),
        }
    }
}

impl EffectiveDns {
    /// 界面 / 上下文展示用的模式文本（未配置 dns 段时为「未配置」，DNS 未启用时带标注）。
    pub fn mode_label(&self) -> String {
        if !self.has_section {
            "未配置".to_string()
        } else if !self.enabled {
            format!("{}（未启用）", self.enhanced_mode)
        } else {
            self.enhanced_mode.clone()
        }
    }
}

fn mapping_get_ci<'a>(map: &'a Mapping, name: &str) -> Option<&'a Value> {
    map.iter()
        .find(|(key, _)| {
            key.as_str()
                .map(|key_name| key_name.eq_ignore_ascii_case(name))
                .unwrap_or(false)
        })
        .map(|(_, value)| value)
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Sequence(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![trimmed.to_string()]
            }
        }
        _ => Vec::new(),
    }
}

/// 解析仅允许回环的 `127.0.0.1:<端口>` 监听地址（端口非 0）。
fn parse_loopback_socket(raw: &str) -> Option<SocketAddr> {
    let (host, port) = raw.trim().rsplit_once(':')?;
    if host != "127.0.0.1" {
        return None;
    }
    let port: u16 = port.parse().ok().filter(|port| *port != 0)?;
    Some(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
}

/// 从运行配置文本解析生效的 DNS 设置（解析失败 / 无 `dns` 段返回默认值，`has_section=false`）。
pub(crate) fn parse_effective_dns(config_text: &str) -> EffectiveDns {
    let Ok(value) = serde_yaml_ng::from_str::<Value>(config_text) else {
        return EffectiveDns::default();
    };
    let Some(root) = value.as_mapping() else {
        return EffectiveDns::default();
    };
    let Some(dns) = mapping_get_ci(root, "dns").and_then(Value::as_mapping) else {
        return EffectiveDns::default();
    };
    let enabled = mapping_get_ci(dns, "enable")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let enhanced_mode = mapping_get_ci(dns, "enhanced-mode")
        .and_then(Value::as_str)
        .map(|text| text.trim().to_ascii_lowercase())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| DEFAULT_ENHANCED_MODE.to_string());
    let listen = mapping_get_ci(dns, "listen")
        .and_then(Value::as_str)
        .and_then(parse_loopback_socket)
        .map(|addr| addr.to_string());
    let fake_ip_range = mapping_get_ci(dns, "fake-ip-range")
        .and_then(Value::as_str)
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| DEFAULT_FAKE_IP_RANGE.to_string());
    let fake_ip_filter = string_list(mapping_get_ci(dns, "fake-ip-filter"));
    let nameserver_policy = mapping_get_ci(dns, "nameserver-policy")
        .and_then(Value::as_mapping)
        .map(|policy| {
            policy
                .iter()
                .filter_map(|(key, value)| {
                    let domain = key.as_str()?.trim().to_string();
                    if domain.is_empty() {
                        return None;
                    }
                    let servers = string_list(Some(value));
                    Some(DnsPolicyEntry { domain, servers })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    EffectiveDns {
        has_section: true,
        enabled,
        enhanced_mode,
        listen,
        fake_ip_range,
        fake_ip_filter,
        nameserver_policy,
    }
}

/// 提取配置文本中的原始 `dns` 映射（供临时诊断核心完整复制未知子键）。
fn dns_section_mapping(config_text: &str) -> Option<Mapping> {
    let value: Value = serde_yaml_ng::from_str(config_text).ok()?;
    value
        .as_mapping()
        .and_then(|root| mapping_get_ci(root, "dns"))
        .and_then(Value::as_mapping)
        .cloned()
}

/* --------------------------------- 域名模式匹配 --------------------------------- */

fn normalize_domain(domain: &str) -> String {
    domain.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn ends_with_label_suffix(domain: &str, suffix: &str) -> bool {
    domain.len() > suffix.len()
        && domain.ends_with(suffix)
        && domain.as_bytes()[domain.len() - suffix.len() - 1] == b'.'
}

/// Mihomo 域名模式匹配（实测语义）：
/// - 精确模式（无前缀）仅匹配域名自身；
/// - `+.example.com` 匹配 `example.com` 与所有层级子域；
/// - `*.example.com` 仅匹配单层子域（`a.example.com`，不匹配 `example.com` / `a.b.example.com`）；
/// - 前导 `.` 视作后缀模式（自身与所有子域）；
/// - `geosite:` / `rule-set:` 等带 `:` 的模式无法静态匹配，返回 `None`。
pub(crate) fn pattern_matches(domain: &str, pattern: &str) -> Option<bool> {
    let domain = normalize_domain(domain);
    let raw = pattern.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return Some(false);
    }
    if raw.contains(':') {
        return None;
    }
    let pattern = raw.trim_end_matches('.');
    if pattern == "*" {
        return Some(true);
    }
    if let Some(rest) = pattern.strip_prefix("+.") {
        let suffix = rest.trim_start_matches('.');
        if suffix.is_empty() {
            return Some(false);
        }
        return Some(domain == suffix || ends_with_label_suffix(&domain, suffix));
    }
    if let Some(rest) = pattern.strip_prefix("*.") {
        let suffix = rest.trim_start_matches('.');
        if suffix.is_empty() || !ends_with_label_suffix(&domain, suffix) {
            return Some(false);
        }
        let prefix = &domain[..domain.len() - suffix.len() - 1];
        return Some(!prefix.is_empty() && !prefix.contains('.'));
    }
    if let Some(rest) = pattern.strip_prefix('.') {
        let suffix = rest.trim_start_matches('.');
        if suffix.is_empty() {
            return Some(false);
        }
        return Some(domain == suffix || ends_with_label_suffix(&domain, suffix));
    }
    Some(domain == pattern)
}

/// 模式的匹配具体度（用于多条策略同时命中时的确定性选择）：精确 > `*.` > `+.` / 后缀，
/// 同类按后缀长度更长者优先；不匹配返回 None。
fn pattern_specificity(domain: &str, pattern: &str) -> Option<(u8, usize)> {
    if pattern_matches(domain, pattern)? != true {
        return None;
    }
    let lower = pattern.trim().to_ascii_lowercase();
    let trimmed = lower.trim_end_matches('.');
    let (class, suffix) = if let Some(rest) = trimmed.strip_prefix("+.") {
        (1u8, rest)
    } else if let Some(rest) = trimmed.strip_prefix("*.") {
        (2u8, rest)
    } else if let Some(rest) = trimmed.strip_prefix('.') {
        (1u8, rest)
    } else {
        (3u8, trimmed)
    };
    Some((class, suffix.len()))
}

/// 在 `nameserver-policy` 中查找命中条目；同时返回是否存在无法静态匹配的模式。
pub(crate) fn match_policy(
    policies: &[DnsPolicyEntry],
    domain: &str,
) -> (Option<DnsPolicyHit>, bool) {
    let mut best: Option<((u8, usize), &DnsPolicyEntry)> = None;
    let mut unsupported = false;
    for entry in policies {
        if pattern_matches(domain, &entry.domain).is_none() {
            unsupported = true;
            continue;
        }
        if let Some(score) = pattern_specificity(domain, &entry.domain) {
            if best.as_ref().map(|(current, _)| score > *current).unwrap_or(true) {
                best = Some((score, entry));
            }
        }
    }
    (
        best.map(|(_, entry)| DnsPolicyHit {
            pattern: entry.domain.clone(),
            servers: entry.servers.clone(),
        }),
        unsupported,
    )
}

fn policy_note(hit: &Option<DnsPolicyHit>, unsupported: bool) -> String {
    if let Some(hit) = hit {
        return format!("命中 nameserver-policy：{}", hit.pattern);
    }
    if unsupported {
        "未命中可静态匹配的 nameserver-policy；配置中存在 geosite: / rule-set: 等模式，实际上游以解析结果为准"
            .to_string()
    } else {
        "未命中 nameserver-policy，按 nameserver / fallback 解析".to_string()
    }
}

/* --------------------------------- Fake-IP 判定 --------------------------------- */

/// 静态 Fake-IP 判定结果（不含实测）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FakeIpBase {
    /// 生效模式是否为 `fake-ip`（且 DNS 已启用）
    pub mode_enabled: bool,
    /// 本次记录类型查询是否会被 Fake-IP 接管（A 记录且未命中 fake-ip-filter）
    pub applies_to_query: bool,
    pub filter_pattern: Option<String>,
    /// fake-ip-filter 中存在无法静态匹配的条目（如 geosite:）
    pub unsupported_filter: bool,
}

fn match_filter(filters: &[String], domain: &str) -> (Option<String>, bool) {
    let mut unsupported = false;
    for pattern in filters {
        match pattern_matches(domain, pattern) {
            Some(true) => return (Some(pattern.clone()), false),
            None => unsupported = true,
            _ => {}
        }
    }
    (None, unsupported)
}

/// 按生效配置判定本次查询的 Fake-IP 行为。
pub(crate) fn evaluate_fake_ip(
    effective: &EffectiveDns,
    domain: &str,
    record_type: &str,
) -> FakeIpBase {
    let mode_enabled = effective.has_section
        && effective.enabled
        && effective.enhanced_mode.eq_ignore_ascii_case("fake-ip");
    if !mode_enabled {
        return FakeIpBase {
            mode_enabled: false,
            applies_to_query: false,
            filter_pattern: None,
            unsupported_filter: false,
        };
    }
    let (filter_pattern, unsupported_filter) = match_filter(&effective.fake_ip_filter, domain);
    let applies_to_query = filter_pattern.is_none() && record_type == "A";
    FakeIpBase {
        mode_enabled,
        applies_to_query,
        filter_pattern,
        unsupported_filter,
    }
}

/// 判断 IPv4 地址文本是否落在 `addr/prefix` CIDR 内（解析失败返回 false）。
pub(crate) fn ipv4_in_cidr(ip: &str, cidr: &str) -> bool {
    let Ok(ip) = ip.trim().parse::<Ipv4Addr>() else {
        return false;
    };
    let Some((addr_raw, prefix_raw)) = cidr.trim().split_once('/') else {
        return false;
    };
    let Ok(addr) = addr_raw.trim().parse::<Ipv4Addr>() else {
        return false;
    };
    let Ok(prefix) = prefix_raw.trim().parse::<u32>() else {
        return false;
    };
    if prefix > 32 {
        return false;
    }
    let mask: u32 = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    (u32::from(ip) & mask) == (u32::from(addr) & mask)
}

/// 经核心 DNS 监听（UDP A 查询）的实测结果。
#[derive(Debug, Clone, Default)]
struct ProbeOutcome {
    checked: bool,
    observed_ip: Option<String>,
    in_range: bool,
    error: Option<String>,
}

fn build_fake_ip_note(
    effective: &EffectiveDns,
    base: &FakeIpBase,
    record_type: &str,
    probe: &ProbeOutcome,
) -> String {
    let observed_part = if probe.checked {
        match (&probe.observed_ip, probe.error.as_deref()) {
            (Some(ip), _) => {
                if probe.in_range {
                    format!("（经核心 DNS 监听实测 A 查询返回 {ip}，命中 Fake-IP 网段）")
                } else {
                    format!("（经核心 DNS 监听实测 A 查询返回 {ip}，不在 Fake-IP 网段）")
                }
            }
            (None, Some(err)) => format!("（实测未获得 A 记录：{err}）"),
            (None, None) => "（实测未获得 A 记录）".to_string(),
        }
    } else {
        match probe.error.as_deref() {
            Some(reason) => format!("（未执行实测：{reason}）"),
            None => String::new(),
        }
    };

    if !base.mode_enabled {
        let mode_text = if !effective.has_section {
            "未配置".to_string()
        } else if !effective.enabled {
            format!("{}（DNS 未启用）", effective.enhanced_mode)
        } else {
            effective.enhanced_mode.clone()
        };
        return format!(
            "当前生效模式为 {mode_text}，不启用 Fake-IP；A 查询返回真实解析结果{observed_part}"
        );
    }
    if let Some(pattern) = &base.filter_pattern {
        return format!(
            "命中 fake-ip-filter 模式「{pattern}」：该域名不走 Fake-IP，返回真实解析结果{observed_part}"
        );
    }
    if record_type != "A" {
        return format!(
            "Fake-IP 仅接管 A 记录查询；{record_type} 查询返回真实解析结果{observed_part}"
        );
    }
    let mut note = format!(
        "Fake-IP 模式：该域名的 A 查询将被 Fake-IP 接管，客户端经核心 DNS 监听将得到 {} 网段内的伪地址",
        effective.fake_ip_range
    );
    if base.unsupported_filter {
        note.push_str("（fake-ip-filter 含 geosite: 等无法静态匹配的条目，以实测为准）");
    }
    note.push_str(&observed_part);
    note
}

/* --------------------------------- DNS 报文编解码（UDP A 探测） --------------------------------- */

/// 构造标准查询报文（RD=1，QTYPE=A，QCLASS=IN）。
fn build_dns_a_query(id: u16, domain: &str) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::with_capacity(64);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[0x01, 0x00]);
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    for label in domain.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err("域名标签长度无效，无法构造 DNS 查询".to_string());
        }
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    Ok(out)
}

fn read_u16_at(buf: &[u8], offset: usize) -> Result<u16, String> {
    buf.get(offset..offset + 2)
        .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
        .ok_or_else(|| "DNS 响应报文被截断".to_string())
}

/// 解码（支持名称压缩指针的）域名，返回 (域名, 原报文流中该名称之后的偏移)。
fn decode_dns_name(buf: &[u8], start: usize) -> Result<(String, usize), String> {
    let mut labels: Vec<String> = Vec::new();
    let mut offset = start;
    let mut next_offset: Option<usize> = None;
    let mut jumps = 0usize;
    loop {
        let Some(&len) = buf.get(offset) else {
            return Err("DNS 响应报文被截断".to_string());
        };
        if len == 0 {
            let end = next_offset.unwrap_or(offset + 1);
            return Ok((labels.join("."), end));
        }
        if len & 0xC0 == 0xC0 {
            let Some(&low) = buf.get(offset + 1) else {
                return Err("DNS 响应名称指针不完整".to_string());
            };
            let pointer = (((len & 0x3F) as usize) << 8) | low as usize;
            if next_offset.is_none() {
                next_offset = Some(offset + 2);
            }
            jumps += 1;
            if jumps > 16 || pointer >= buf.len() {
                return Err("DNS 响应名称指针无效".to_string());
            }
            offset = pointer;
            continue;
        }
        if len & 0xC0 != 0 {
            return Err("DNS 响应名称标签类型无效".to_string());
        }
        let label_start = offset + 1;
        let label_end = label_start + len as usize;
        let Some(label) = buf.get(label_start..label_end) else {
            return Err("DNS 响应名称标签被截断".to_string());
        };
        labels.push(String::from_utf8_lossy(label).to_string());
        if labels.len() > 128 {
            return Err("DNS 响应名称过长".to_string());
        }
        offset = label_end;
    }
}

struct ParsedUdpReply {
    status: u16,
    a_records: Vec<String>,
}

/// 解析 UDP DNS 响应：校验 ID / QR 位，返回状态码与 A 记录地址（忽略其它记录类型）。
fn parse_dns_udp_reply(buf: &[u8], expected_id: u16) -> Result<ParsedUdpReply, String> {
    if buf.len() < 12 {
        return Err("DNS 响应报文过短".to_string());
    }
    if read_u16_at(buf, 0)? != expected_id {
        return Err("DNS 响应 ID 不匹配".to_string());
    }
    let flags = read_u16_at(buf, 2)?;
    if flags & 0x8000 == 0 {
        return Err("DNS 报文不是响应（QR=0）".to_string());
    }
    let status = flags & 0x000F;
    let qdcount = read_u16_at(buf, 4)? as usize;
    let ancount = read_u16_at(buf, 6)? as usize;
    let mut offset = 12usize;
    for _ in 0..qdcount {
        let (_, next) = decode_dns_name(buf, offset)?;
        offset = next
            .checked_add(4)
            .ok_or_else(|| "DNS 响应报文被截断".to_string())?;
        if offset > buf.len() {
            return Err("DNS 响应报文被截断".to_string());
        }
    }
    let mut a_records: Vec<String> = Vec::new();
    for _ in 0..ancount {
        let (_, next) = decode_dns_name(buf, offset)?;
        offset = next;
        let rtype = read_u16_at(buf, offset)?;
        let rclass = read_u16_at(buf, offset + 2)?;
        let rdlen = read_u16_at(buf, offset + 8)? as usize;
        let rdata_start = offset + 10;
        let rdata_end = rdata_start
            .checked_add(rdlen)
            .ok_or_else(|| "DNS 响应报文被截断".to_string())?;
        if rdata_end > buf.len() {
            return Err("DNS 响应报文被截断".to_string());
        }
        if rtype == 1 && rclass == 1 && rdlen == 4 {
            let ip = Ipv4Addr::new(
                buf[rdata_start],
                buf[rdata_start + 1],
                buf[rdata_start + 2],
                buf[rdata_start + 3],
            );
            a_records.push(ip.to_string());
        }
        offset = rdata_end;
    }
    Ok(ParsedUdpReply { status, a_records })
}

fn next_dns_query_id() -> u16 {
    static COUNTER: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0x5a3c);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    seq.wrapping_mul(26543).wrapping_add((now_ms() as u16).rotate_left(3)) | 1
}

/// 向回环 DNS 监听发送一次真实 UDP A 查询；返回 A 记录地址列表（无 A 记录返回空）。
async fn probe_listener_a(addr: SocketAddr, domain: &str) -> Result<Vec<String>, String> {
    let socket = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|err| format!("无法创建本地 UDP 套接字：{err}"))?;
    socket
        .connect(addr)
        .await
        .map_err(|err| format!("无法连接核心 DNS 监听 {addr}：{err}"))?;
    let id = next_dns_query_id();
    let query = build_dns_a_query(id, domain)?;
    socket
        .send(&query)
        .await
        .map_err(|err| format!("向核心 DNS 监听 {addr} 发送查询失败：{err}"))?;
    let mut buf = [0u8; 2048];
    let received = tokio::time::timeout(PROBE_TIMEOUT, socket.recv(&mut buf))
        .await
        .map_err(|_| format!("等待核心 DNS 监听 {addr} 响应超时（{} 秒）", PROBE_TIMEOUT.as_secs()))?
        .map_err(|err| format!("读取核心 DNS 监听 {addr} 响应失败：{err}"))?;
    let reply = parse_dns_udp_reply(&buf[..received], id)?;
    if reply.status != 0 {
        return Err(format!(
            "核心 DNS 监听返回异常状态：{}",
            status_error(reply.status as i64)
        ));
    }
    Ok(reply.a_records)
}

/* --------------------------------- 状态 / 类型文本 --------------------------------- */

/// DNS RCODE 可读文本（RFC 1035 / 扩展）。
pub(crate) fn dns_status_text(status: i64) -> &'static str {
    match status {
        0 => "NOERROR",
        1 => "FORMERR",
        2 => "SERVFAIL",
        3 => "NXDOMAIN",
        4 => "NOTIMP",
        5 => "REFUSED",
        6 => "YXDOMAIN",
        7 => "YXRRSET",
        8 => "NXRRSET",
        9 => "NOTAUTH",
        10 => "NOTZONE",
        _ => "未知状态",
    }
}

/// DNS 记录类型数值 → 文本（未知类型返回 `TYPE<code>`）。
pub(crate) fn record_type_name(code: u32) -> String {
    match code {
        1 => "A".to_string(),
        2 => "NS".to_string(),
        5 => "CNAME".to_string(),
        6 => "SOA".to_string(),
        12 => "PTR".to_string(),
        15 => "MX".to_string(),
        16 => "TXT".to_string(),
        28 => "AAAA".to_string(),
        33 => "SRV".to_string(),
        41 => "OPT".to_string(),
        48 => "DNSKEY".to_string(),
        65 => "HTTPS".to_string(),
        255 => "ANY".to_string(),
        other => format!("TYPE{other}"),
    }
}

fn status_error(status: i64) -> String {
    match status {
        0 => "解析成功".to_string(),
        3 => "域名不存在（NXDOMAIN）".to_string(),
        2 => "上游 DNS 服务器返回服务器失败（SERVFAIL）".to_string(),
        5 => "上游 DNS 服务器拒绝查询（REFUSED）".to_string(),
        1 => "DNS 查询格式错误（FORMERR）".to_string(),
        4 => "上游 DNS 服务器不支持该查询类型（NOTIMP）".to_string(),
        other => format!("DNS 返回状态码 {other}（{}）", dns_status_text(other)),
    }
}

/// 将 `/dns/query` 失败的 Controller 错误转为可读中文（脱敏截断）。
fn describe_dns_query_error(err: &ControllerError) -> String {
    let text = err.to_string();
    if text.contains("DNS section is disabled") {
        return "核心 DNS 未启用（dns 未配置或 enable=false），无法经核心解析".to_string();
    }
    redact::truncate_chars(&text, 240)
}

/* --------------------------------- 临时诊断核心 --------------------------------- */

fn allocate_tcp_ports(count: usize) -> Result<Vec<u16>, String> {
    let mut ports: Vec<u16> = Vec::with_capacity(count);
    for _ in 0..count {
        let mut chosen = None;
        for _ in 0..16 {
            let listener = TcpListener::bind(("127.0.0.1", 0))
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

fn allocate_udp_port(exclude: &[u16]) -> Result<u16, String> {
    for _ in 0..16 {
        let socket = StdUdpSocket::bind(("127.0.0.1", 0))
            .map_err(|err| format!("分配临时 DNS 监听端口失败：{err}"))?;
        let port = socket
            .local_addr()
            .map_err(|err| format!("读取临时 DNS 监听端口失败：{err}"))?
            .port();
        if port != 0 && !exclude.contains(&port) {
            return Ok(port);
        }
    }
    Err("无法分配可用的临时 DNS 监听端口".to_string())
}

/// 生成临时 DNS 诊断配置：仅最小运行字段 + 复制的 `dns` 段（强制 enable、回环随机 listen）。
fn build_dns_temp_config(
    dns_section: &Mapping,
    mixed_port: u16,
    controller_port: u16,
    dns_listen_port: u16,
    secret: &str,
) -> Result<String, String> {
    let mut dns = dns_section.clone();
    strip_key_ci(&mut dns, "listen");
    dns.insert(Value::from("enable"), Value::Bool(true));
    dns.insert(
        Value::from("listen"),
        Value::from(format!("127.0.0.1:{dns_listen_port}")),
    );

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
    root.insert(Value::from("dns"), Value::Mapping(dns));
    root.insert(
        Value::from("rules"),
        Value::Sequence(vec![Value::from("MATCH,DIRECT")]),
    );
    serde_yaml_ng::to_string(&Value::Mapping(root))
        .map_err(|err| format!("生成临时 DNS 诊断配置失败：{err}"))
}

fn strip_key_ci(map: &mut Mapping, name: &str) {
    if let Some(key) = map.keys().find(|key| {
        key.as_str()
            .map(|key_name| key_name.eq_ignore_ascii_case(name))
            .unwrap_or(false)
    }) {
        let key = key.clone();
        map.remove(&key);
    }
}

struct DnsTempCore {
    child: Option<Child>,
    dir: PathBuf,
    log_path: PathBuf,
}

impl DnsTempCore {
    /// 读取临时核心日志尾部若干行（脱敏截断，不含 Secret）。
    fn log_tail(&self, secret: &str) -> String {
        let Ok(text) = fs::read_to_string(&self.log_path) else {
            return String::new();
        };
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .rev()
            .take(3)
            .map(|line| {
                redact::truncate_chars(&redact::sanitize_log_line(line, &[secret]), 160)
            })
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" / ")
    }

    fn stop(&mut self) -> Result<(), String> {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        match fs::remove_dir_all(&self.dir) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("删除临时 DNS 诊断目录失败：{err}")),
        }
    }
}

impl Drop for DnsTempCore {
    fn drop(&mut self) {
        if self.child.is_some() || self.dir.exists() {
            let _ = self.stop();
        }
    }
}

fn remove_dir_quietly(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

/// 在独立目录写入临时配置并启动隐藏窗口的真实 `mihomo.exe`，等待回环 Controller `/version` 就绪。
async fn spawn_dns_temp_core(
    dir: &Path,
    config_text: &str,
    secret: &str,
    controller_port: u16,
) -> Result<(DnsTempCore, ControllerClient), String> {
    let exe = binary::resolve_binary_path()
        .ok_or_else(|| "未找到 Mihomo 核心二进制，无法启动临时 DNS 诊断核心".to_string())?;
    if let Err(err) = fs::create_dir_all(dir) {
        return Err(format!("创建临时 DNS 诊断目录失败：{err}"));
    }
    let config_path = dir.join("config.yaml");
    if let Err(err) = fs::write(&config_path, config_text) {
        remove_dir_quietly(dir);
        return Err(format!("写入临时 DNS 诊断配置失败：{err}"));
    }
    if let Err(err) = geodata::ensure_installed(dir) {
        remove_dir_quietly(dir);
        return Err(format!(
            "准备临时 DNS 诊断核心 GeoIP / GeoSite 数据失败：{err}"
        ));
    }

    let log_path = dir.join("diag.log");
    let log_file = match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)
    {
        Ok(file) => file,
        Err(err) => {
            remove_dir_quietly(dir);
            return Err(format!("创建临时 DNS 诊断日志文件失败：{err}"));
        }
    };
    let stderr_file = match log_file.try_clone() {
        Ok(file) => file,
        Err(err) => {
            remove_dir_quietly(dir);
            return Err(format!("创建临时 DNS 诊断日志文件失败：{err}"));
        }
    };

    let dir_arg = dir.to_string_lossy().into_owned();
    let config_arg = config_path.to_string_lossy().into_owned();
    let mut command = binary::hidden_command(&exe, &["-d", dir_arg.as_str(), "-f", config_arg.as_str()]);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(stderr_file));
    let child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            remove_dir_quietly(dir);
            return Err(format!("启动临时 DNS 诊断核心失败：{err}"));
        }
    };
    let mut core = DnsTempCore {
        child: Some(child),
        dir: dir.to_path_buf(),
        log_path,
    };
    let client = ControllerClient::new(controller_port, secret.to_string())
        .map_err(|err| format!("初始化临时 DNS 诊断核心客户端失败：{err}"))?;

    let deadline = Instant::now() + DIAG_READY_TIMEOUT;
    loop {
        if let Some(child) = core.child.as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                let tail = core.log_tail(secret);
                let code = status
                    .code()
                    .map(|code| format!("退出码 {code}"))
                    .unwrap_or_else(|| "被终止".to_string());
                return Err(if tail.is_empty() {
                    format!("临时 DNS 诊断核心提前退出（{code}）")
                } else {
                    format!("临时 DNS 诊断核心提前退出（{code}）：{tail}")
                });
            }
        }
        if client.get_version().await.is_ok() {
            return Ok((core, client));
        }
        if Instant::now() >= deadline {
            let tail = core.log_tail(secret);
            let seconds = DIAG_READY_TIMEOUT.as_secs();
            return Err(if tail.is_empty() {
                format!("临时 DNS 诊断核心未能在 {seconds} 秒内就绪")
            } else {
                format!("临时 DNS 诊断核心未能在 {seconds} 秒内就绪：{tail}")
            });
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
}

/* --------------------------------- 执行器准备 --------------------------------- */

struct Prepared {
    context_note: String,
    client: ControllerClient,
    probe_addr: Option<SocketAddr>,
    probe_skip: Option<String>,
    temp_core: Option<DnsTempCore>,
    context_listen: Option<String>,
}

/// 主核心运行中：校验 Controller 凭据并确认就绪，返回查询客户端与实测监听地址。
async fn prepare_running_core(
    manager: &MihomoProcessManager,
    effective: &EffectiveDns,
    restart_required: bool,
) -> Result<Prepared, String> {
    let (listen, secret) = manager.controller_credentials();
    let Some(secret) = secret else {
        return Err(
            "Mihomo 核心运行中，但缺少 Controller 访问凭据；请停止后重新启动核心".to_string(),
        );
    };
    let Some(port) = parse_loopback_port(&listen) else {
        return Err(format!(
            "Controller 监听地址无效（仅允许 127.0.0.1 回环地址）：{listen}"
        ));
    };
    let client = ControllerClient::new(port, secret)
        .map_err(|err| format!("初始化核心 Controller 客户端失败：{err}"))?;
    if let Err(err) = client.get_version().await {
        return Err(format!("运行中的核心 Controller 尚未就绪：{err}"));
    }
    let probe_addr = if effective.enabled {
        effective.listen.as_deref().and_then(parse_loopback_socket)
    } else {
        None
    };
    let probe_skip = if probe_addr.is_some() {
        None
    } else if !effective.enabled {
        Some("当前运行配置未启用核心 DNS（dns.enable=false），无法实测核心 DNS 监听".to_string())
    } else {
        Some(
            "运行配置未启用回环 dns.listen（例如订阅 DNS 未设置 listen），无法实测核心 DNS 监听返回"
                .to_string(),
        )
    };
    let context_note = if restart_required {
        "经运行中的核心诊断：核心尚未加载最新保存的 DNS 覆写 / 配置，本次结果基于当前运行配置；重启核心后将以最新设置诊断。".to_string()
    } else {
        "经运行中的核心诊断：使用当前运行配置（已与最新保存的 DNS 设置一致）。".to_string()
    };
    Ok(Prepared {
        context_note,
        client,
        probe_addr,
        probe_skip,
        temp_core: None,
        context_listen: effective.listen.clone(),
    })
}

/// 主核心未运行时：以当前保存配置的 `dns` 段启动独立临时诊断核心。
async fn prepare_temp_core(
    paths: &ProfilePaths,
    effective_text: &str,
    effective: &EffectiveDns,
) -> Result<Prepared, String> {
    if !effective.has_section {
        return Err(
            "当前配置未启用核心 DNS（未设置 DNS 覆写，订阅也未提供 dns 段）：请在上方 DNS 设置中启用 DNS 覆写并保存后重试".to_string(),
        );
    }
    if !effective.enabled {
        return Err(
            "当前配置的 dns.enable 为 false（核心 DNS 未启用）：请在上方 DNS 设置中启用 DNS 覆写并保存后重试".to_string(),
        );
    }
    let dns_mapping = dns_section_mapping(effective_text)
        .ok_or_else(|| "当前运行配置的 dns 段无法解析，无法启动临时 DNS 诊断核心".to_string())?;
    let tcp_ports = allocate_tcp_ports(2)?;
    let mixed_port = tcp_ports[0];
    let controller_port = tcp_ports[1];
    let dns_port = allocate_udp_port(&tcp_ports)?;
    let secret = mihomo_config::generate_secret();
    let config_text =
        build_dns_temp_config(&dns_mapping, mixed_port, controller_port, dns_port, &secret)?;
    let diag_dir = paths
        .working_dir()
        .join("diag")
        .join(format!("dns-{}", Uuid::new_v4().simple()));
    let (core, client) = spawn_dns_temp_core(&diag_dir, &config_text, &secret, controller_port).await?;
    Ok(Prepared {
        context_note: "主核心未运行：已用当前保存的 DNS 配置启动独立临时诊断核心执行查询（不修改运行配置，结束后自动停止并清理临时目录）。".to_string(),
        client,
        probe_addr: Some(SocketAddr::from((Ipv4Addr::LOCALHOST, dns_port))),
        probe_skip: None,
        temp_core: Some(core),
        context_listen: Some(format!("127.0.0.1:{dns_port}")),
    })
}

/* --------------------------------- 汇总结论 --------------------------------- */

fn source_label(source: DnsDiagSource) -> &'static str {
    match source {
        DnsDiagSource::RunningCore => "运行中的核心",
        DnsDiagSource::TempCore => "独立临时诊断核心",
    }
}

#[allow(clippy::too_many_arguments)]
fn compose_summary(
    domain: &str,
    record_type: &str,
    ok: bool,
    dns_status_text: &str,
    query_latency_ms: Option<u64>,
    answers: &[DnsAnswerRecord],
    error: Option<&str>,
    fake_ip: &DnsFakeIpInfo,
    policy: Option<&DnsPolicyHit>,
    source: DnsDiagSource,
) -> String {
    if !ok {
        let reason = error.unwrap_or("未知原因");
        return match query_latency_ms {
            Some(latency) => format!("解析未通过：{reason}（{latency} ms）"),
            None => format!("解析未通过：{reason}"),
        };
    }
    let answer_text = answers
        .iter()
        .map(|answer| answer.data.as_str())
        .collect::<Vec<_>>()
        .join("、");
    let mut summary = format!(
        "解析成功：{domain} {record_type} → {answer_text}（{dns_status_text}，{} ms，{}）",
        query_latency_ms.unwrap_or(0),
        source_label(source)
    );
    if let Some(hit) = policy {
        summary.push_str(&format!("；命中策略 {}", hit.pattern));
    }
    if fake_ip.applies_to_query {
        match &fake_ip.observed_ip {
            Some(ip) if fake_ip.observed_in_range => {
                summary.push_str(&format!("；Fake-IP 实测返回 {ip}"));
            }
            Some(ip) => summary.push_str(&format!("；Fake-IP 判定生效（实测返回 {ip}）")),
            None => summary.push_str("；Fake-IP 判定生效"),
        }
    }
    summary
}

/* --------------------------------- 运行配置恢复 --------------------------------- */

/// 启动后被改写的 `config.yaml` 已不是运行中核心加载的内容。此时取「启动时刻之后最早的一份
/// 运行配置备份」（即第一次改写前的内容），它才是运行中核心实际加载的配置；找不到时回退当前文件。
fn select_running_backup(backups: &[(u64, String)], started_at_ms: u64) -> Option<String> {
    backups
        .iter()
        .filter(|(created_at, _)| *created_at >= started_at_ms)
        .min_by_key(|(created_at, _)| *created_at)
        .map(|(_, file_name)| file_name.clone())
}

fn read_running_config_text(
    paths: &ProfilePaths,
    started_at_ms: Option<u64>,
    runtime_config: Option<&str>,
) -> String {
    if let Some(started) = started_at_ms {
        let working = paths.working_dir();
        let backups: Vec<(u64, String)> = crate::profiles::backup::list_backups(&working)
            .into_iter()
            .map(|entry| (entry.created_at_ms, entry.file_name))
            .collect();
        if let Some(file_name) = select_running_backup(&backups, started) {
            if let Ok(path) = crate::profiles::backup::backup_path(&working, &file_name) {
                if let Ok(text) = fs::read_to_string(path) {
                    return text;
                }
            }
        }
    }
    runtime_config.unwrap_or_default().to_string()
}

/* --------------------------------- 诊断入口 --------------------------------- */

/// 对指定域名与记录类型执行真实 DNS 诊断（经核心 DNS；只读配置与数据库）。
pub async fn diagnose_dns(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    domain_input: &str,
    record_type_input: Option<&str>,
) -> AppResult<DnsDiagnosisReport> {
    let started = Instant::now();
    let (domain, record_type) = validate::normalize_diagnosis_input(domain_input, record_type_input)
        .map_err(AppError::Dns)?;
    let checked_at_ms = now_ms();

    let status = manager.status();
    let core_running = status.running;
    let snapshot = service::snapshot_config(paths, db)?;
    let differs = snapshot.runtime_config.as_deref() != Some(snapshot.candidate_config.as_str());
    let config_modified_after_start =
        service::config_modified_after_start(&paths.working_dir(), status.started_at_ms);
    let restart_required = core_running && (differs || config_modified_after_start);
    // 运行中核心尚未重新加载配置时（config.yaml 在启动后被改写为最新候选），静态判定必须基于
    // 核心实际加载的旧配置（最早一份启动后备份），否则会与 `/dns/query` 的真实应答不一致。
    let effective_text = if core_running {
        if config_modified_after_start {
            read_running_config_text(paths, status.started_at_ms, snapshot.runtime_config.as_deref())
        } else {
            snapshot.runtime_config.clone().unwrap_or_default()
        }
    } else {
        snapshot.candidate_config.clone()
    };
    let effective = parse_effective_dns(&effective_text);

    let (matched_policy, unsupported_policy) = match_policy(&effective.nameserver_policy, &domain);
    let policy_note = policy_note(&matched_policy, unsupported_policy);
    let fake_base = evaluate_fake_ip(&effective, &domain, &record_type);
    let source = if core_running {
        DnsDiagSource::RunningCore
    } else {
        DnsDiagSource::TempCore
    };

    let prepared = if core_running {
        prepare_running_core(manager, &effective, restart_required).await
    } else {
        prepare_temp_core(paths, &effective_text, &effective).await
    };

    let mut answers: Vec<DnsAnswerRecord> = Vec::new();
    let mut dns_status: Option<i64> = None;
    let mut dns_status_label = "查询失败".to_string();
    let mut query_latency_ms: Option<u64> = None;
    let mut error: Option<String> = None;
    let mut observed = ProbeOutcome::default();
    let mut context_listen = effective.listen.clone();
    let context_note;

    match prepared {
        Ok(mut prep) => {
            context_listen = prep.context_listen.clone();
            context_note = prep.context_note.clone();
            let query_started = Instant::now();
            let result = prep.client.query_dns_records(&domain, &record_type).await;
            query_latency_ms = Some(query_started.elapsed().as_millis() as u64);
            match result {
                Ok(reply) => {
                    dns_status = Some(reply.status);
                    dns_status_label = dns_status_text(reply.status).to_string();
                    answers = reply
                        .answers
                        .into_iter()
                        .map(|record| DnsAnswerRecord {
                            name: record.name,
                            record_type: record_type_name(record.record_type),
                            ttl: record.ttl,
                            data: redact::truncate_chars(&record.data, MAX_ANSWER_DATA_CHARS),
                        })
                        .collect();
                    if reply.status != 0 {
                        error = Some(format!("DNS 解析失败：{}", status_error(reply.status)));
                    } else if answers.is_empty() {
                        error = Some(format!(
                            "DNS 返回 NOERROR 但没有任何 {record_type} 记录（NODATA）"
                        ));
                    }
                }
                Err(err) => {
                    error = Some(describe_dns_query_error(&err));
                }
            }

            // Fake-IP 实测：向核心 DNS 监听发送一次真实 UDP A 查询
            match prep.probe_addr {
                Some(addr) => {
                    observed.checked = true;
                    match probe_listener_a(addr, &domain).await {
                        Ok(records) => {
                            if let Some(ip) = records.first() {
                                observed.in_range = ipv4_in_cidr(ip, &effective.fake_ip_range);
                                observed.observed_ip = Some(ip.clone());
                            } else {
                                observed.error = Some("核心 DNS 监听未返回 A 记录".to_string());
                            }
                        }
                        Err(message) => observed.error = Some(message),
                    }
                }
                None => {
                    observed.error = prep.probe_skip.clone();
                }
            }

            // 临时诊断核心：立即停止并清理目录
            if let Some(mut core) = prep.temp_core.take() {
                let _ = core.stop();
            }
        }
        Err(message) => {
            context_note = if core_running {
                "未执行查询：运行中的核心 Controller 不可用。".to_string()
            } else if !effective.has_section || !effective.enabled {
                "主核心未运行且当前配置未启用核心 DNS：未启动临时诊断核心，也未执行查询。".to_string()
            } else {
                "主核心未运行：临时 DNS 诊断核心准备失败，未执行查询。".to_string()
            };
            error = Some(message);
        }
    }

    let fake_ip = DnsFakeIpInfo {
        mode_enabled: fake_base.mode_enabled,
        applies_to_query: fake_base.applies_to_query,
        range: effective.fake_ip_range.clone(),
        filter_pattern: fake_base.filter_pattern.clone(),
        observed_ip: observed.observed_ip.clone(),
        observed_in_range: observed.in_range,
        probe_checked: observed.checked,
        probe_error: observed.error.clone(),
        note: build_fake_ip_note(&effective, &fake_base, &record_type, &observed),
    };
    let ok = error.is_none();
    let duration_ms = started.elapsed().as_millis() as u64;
    let summary = compose_summary(
        &domain,
        &record_type,
        ok,
        &dns_status_label,
        query_latency_ms,
        &answers,
        error.as_deref(),
        &fake_ip,
        matched_policy.as_ref(),
        source,
    );
    let context = DnsDiagnosisContext {
        source,
        override_enabled: snapshot.override_enabled,
        enhanced_mode: effective.mode_label(),
        listen: context_listen,
        fake_ip_range: effective.fake_ip_range.clone(),
        core_running,
        restart_required,
        note: context_note,
    };
    Ok(DnsDiagnosisReport {
        domain,
        record_type,
        ok,
        checked_at_ms,
        duration_ms,
        query_latency_ms,
        dns_status,
        dns_status_text: dns_status_label,
        answers,
        matched_policy,
        policy_note,
        fake_ip,
        context,
        error,
        summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_config_backup_prefers_earliest_backup_after_start() {
        let backups = vec![
            (1000u64, "config-1000.yaml".to_string()),
            (1500, "config-1500.yaml".to_string()),
            (1700, "config-1700.yaml".to_string()),
        ];
        // 启动时刻 1400：应取启动后最早一份（1500）——即第一次改写前、运行中核心加载的内容
        assert_eq!(select_running_backup(&backups, 1400).as_deref(), Some("config-1500.yaml"));
        // 启动时刻等于备份时刻也视为启动后产生的备份
        assert_eq!(select_running_backup(&backups, 1500).as_deref(), Some("config-1500.yaml"));
        // 启动之前的所有备份都忽略
        assert_eq!(select_running_backup(&backups, 1600).as_deref(), Some("config-1700.yaml"));
        assert_eq!(select_running_backup(&backups, 1800), None);
        assert_eq!(select_running_backup(&[], 1000), None);
    }

    fn sample_config() -> &'static str {
        r#"
mixed-port: 7893
external-controller: 127.0.0.1:9090
dns:
  enable: true
  listen: 127.0.0.1:10539
  enhanced-mode: fake-ip
  fake-ip-range: 198.18.0.1/16
  fake-ip-filter:
    - "+.filtered.test"
    - "geosite:cn"
  default-nameserver:
    - 223.5.5.5
  nameserver:
    - 127.0.0.1:15353
  nameserver-policy:
    "+.policy.test":
      - 127.0.0.1:15354
    "exact.policy.test":
      - 127.0.0.1:15355
    "*.star.test": 127.0.0.1:15356
rules:
  - MATCH,DIRECT
"#
    }

    #[test]
    fn parses_effective_dns_from_config_yaml() {
        let effective = parse_effective_dns(sample_config());
        assert!(effective.has_section);
        assert!(effective.enabled);
        assert_eq!(effective.enhanced_mode, "fake-ip");
        assert_eq!(effective.listen.as_deref(), Some("127.0.0.1:10539"));
        assert_eq!(effective.fake_ip_range, "198.18.0.1/16");
        assert_eq!(
            effective.fake_ip_filter,
            vec!["+.filtered.test".to_string(), "geosite:cn".to_string()]
        );
        assert_eq!(effective.nameserver_policy.len(), 3);
        assert_eq!(effective.nameserver_policy[0].domain, "+.policy.test");
        assert_eq!(
            effective.nameserver_policy[0].servers,
            vec!["127.0.0.1:15354".to_string()]
        );
        assert_eq!(
            effective.nameserver_policy[2].servers,
            vec!["127.0.0.1:15356".to_string()]
        );
    }

    #[test]
    fn effective_dns_defaults_and_non_loopback_listen() {
        let empty = parse_effective_dns("rules:\n  - MATCH,DIRECT\n");
        assert!(!empty.has_section);
        assert!(!empty.enabled);
        assert_eq!(empty.mode_label(), "未配置");
        assert_eq!(empty.fake_ip_range, "198.18.0.1/16");

        let lan = parse_effective_dns(
            "dns:\n  enable: false\n  listen: 0.0.0.0:1053\n  enhanced-mode: REDIR-HOST\n",
        );
        assert!(lan.has_section);
        assert!(!lan.enabled);
        assert_eq!(lan.listen, None, "非回环监听不得用于实测");
        assert_eq!(lan.enhanced_mode, "redir-host");
        assert_eq!(lan.mode_label(), "redir-host（未启用）");

        let missing_enable = parse_effective_dns("dns:\n  nameserver:\n    - 1.1.1.1\n");
        assert!(missing_enable.enabled, "dns 段存在但未写 enable 时按启用处理");

        let broken = parse_effective_dns("dns: [unclosed");
        assert!(!broken.has_section);
    }

    #[test]
    fn pattern_matches_follows_mihomo_semantics() {
        // 精确匹配仅自身
        assert_eq!(pattern_matches("exact.test", "exact.test"), Some(true));
        assert_eq!(pattern_matches("a.exact.test", "exact.test"), Some(false));
        assert_eq!(pattern_matches("EXACT.Test.", "exact.test"), Some(true));
        // +. 匹配自身与所有层级子域
        for domain in ["plus.test", "a.plus.test", "a.b.plus.test"] {
            assert_eq!(pattern_matches(domain, "+.plus.test"), Some(true), "{domain}");
        }
        assert_eq!(pattern_matches("notplus.test", "+.plus.test"), Some(false));
        assert_eq!(pattern_matches("x.plus.test.evil", "+.plus.test"), Some(false));
        // *. 仅匹配单层子域
        assert_eq!(pattern_matches("star.test", "*.star.test"), Some(false));
        assert_eq!(pattern_matches("a.star.test", "*.star.test"), Some(true));
        assert_eq!(pattern_matches("a.b.star.test", "*.star.test"), Some(false));
        // 前导点视作后缀
        assert_eq!(pattern_matches("example.test", ".example.test"), Some(true));
        assert_eq!(pattern_matches("a.example.test", ".example.test"), Some(true));
        // 通配 / 无法静态匹配
        assert_eq!(pattern_matches("anything.test", "*"), Some(true));
        assert_eq!(pattern_matches("a.test", "geosite:cn"), None);
        assert_eq!(pattern_matches("a.test", "rule-set:cn"), None);
        assert_eq!(pattern_matches("a.test", "  "), Some(false));
    }

    #[test]
    fn match_policy_prefers_most_specific_pattern_and_reports_unsupported() {
        let policies = vec![
            DnsPolicyEntry {
                domain: "+.policy.test".to_string(),
                servers: vec!["127.0.0.1:15354".to_string()],
            },
            DnsPolicyEntry {
                domain: "exact.policy.test".to_string(),
                servers: vec!["127.0.0.1:15355".to_string()],
            },
            DnsPolicyEntry {
                domain: "a.deep.policy.test".to_string(),
                servers: vec!["127.0.0.1:15357".to_string()],
            },
        ];
        let (hit, unsupported) = match_policy(&policies, "a.policy.test");
        assert!(!unsupported);
        assert_eq!(hit.as_ref().unwrap().pattern, "+.policy.test");
        assert_eq!(hit.unwrap().servers, vec!["127.0.0.1:15354".to_string()]);

        let (hit, _) = match_policy(&policies, "exact.policy.test");
        assert_eq!(
            hit.unwrap().pattern,
            "exact.policy.test",
            "精确模式应优先于 +. 后缀"
        );
        let (hit, _) = match_policy(&policies, "a.deep.policy.test");
        assert_eq!(hit.unwrap().pattern, "a.deep.policy.test");

        let (hit, unsupported) = match_policy(&policies, "other.test");
        assert!(hit.is_none());
        assert!(!unsupported);
        assert_eq!(
            policy_note(&None, false),
            "未命中 nameserver-policy，按 nameserver / fallback 解析"
        );

        let with_geo = vec![
            DnsPolicyEntry {
                domain: "geosite:cn".to_string(),
                servers: vec!["223.5.5.5".to_string()],
            },
            DnsPolicyEntry {
                domain: "*.star.test".to_string(),
                servers: vec!["127.0.0.1:15356".to_string()],
            },
        ];
        let (hit, unsupported) = match_policy(&with_geo, "a.star.test");
        assert_eq!(hit.unwrap().pattern, "*.star.test");
        assert!(unsupported, "存在无法静态匹配的模式应被标注");
        let (hit, unsupported) = match_policy(&with_geo, "other.test");
        assert!(hit.is_none());
        assert!(unsupported);
        assert!(policy_note(&hit, unsupported).contains("geosite:"));
    }

    #[test]
    fn ipv4_cidr_membership() {
        assert!(ipv4_in_cidr("198.18.0.4", "198.18.0.1/16"));
        assert!(ipv4_in_cidr("198.18.255.255", "198.18.0.1/16"));
        assert!(!ipv4_in_cidr("198.19.0.1", "198.18.0.1/16"));
        assert!(ipv4_in_cidr("10.0.0.9", "10.0.0.0/24"));
        assert!(!ipv4_in_cidr("10.0.1.9", "10.0.0.0/24"));
        assert!(ipv4_in_cidr("1.2.3.4", "1.2.3.4/32"));
        assert!(!ipv4_in_cidr("1.2.3.5", "1.2.3.4/32"));
        assert!(ipv4_in_cidr("200.1.1.1", "0.0.0.0/0"));
        assert!(!ipv4_in_cidr("not-an-ip", "198.18.0.1/16"));
        assert!(!ipv4_in_cidr("198.18.0.4", "bad-cidr"));
        assert!(!ipv4_in_cidr("198.18.0.4", "198.18.0.1/33"));
        assert!(!ipv4_in_cidr("::1", "198.18.0.1/16"));
    }

    #[test]
    fn fake_ip_evaluation_covers_modes_filters_and_record_types() {
        let effective = parse_effective_dns(sample_config());
        let a = evaluate_fake_ip(&effective, "www.example.test", "A");
        assert!(a.mode_enabled);
        assert!(a.applies_to_query);
        assert_eq!(a.filter_pattern, None);

        let filtered = evaluate_fake_ip(&effective, "x.filtered.test", "A");
        assert!(filtered.mode_enabled);
        assert!(!filtered.applies_to_query);
        assert_eq!(filtered.filter_pattern.as_deref(), Some("+.filtered.test"));

        let aaaa = evaluate_fake_ip(&effective, "www.example.test", "AAAA");
        assert!(aaaa.mode_enabled);
        assert!(!aaaa.applies_to_query, "Fake-IP 仅接管 A 记录");

        let geo_filtered = evaluate_fake_ip(&effective, "www.example.test", "A");
        assert!(
            geo_filtered.unsupported_filter,
            "fake-ip-filter 中存在 geosite: 条目时应标注无法静态匹配"
        );

        let geo = evaluate_fake_ip(&effective, "site.test", "A");
        assert!(geo.unsupported_filter);

        let mut redir = effective.clone();
        redir.enhanced_mode = "redir-host".to_string();
        let base = evaluate_fake_ip(&redir, "www.example.test", "A");
        assert!(!base.mode_enabled);
        assert!(!base.applies_to_query);

        let mut disabled = effective.clone();
        disabled.enabled = false;
        assert!(!evaluate_fake_ip(&disabled, "www.example.test", "A").mode_enabled);

        let empty = EffectiveDns::default();
        assert!(!evaluate_fake_ip(&empty, "www.example.test", "A").mode_enabled);
    }

    #[test]
    fn fake_ip_note_explains_mode_filter_observation() {
        let effective = parse_effective_dns(sample_config());
        let base = evaluate_fake_ip(&effective, "www.example.test", "A");
        let probe = ProbeOutcome {
            checked: true,
            observed_ip: Some("198.18.0.4".to_string()),
            in_range: true,
            error: None,
        };
        let note = build_fake_ip_note(&effective, &base, "A", &probe);
        assert!(note.contains("Fake-IP 模式"), "{note}");
        assert!(note.contains("198.18.0.1/16"), "{note}");
        assert!(note.contains("198.18.0.4"), "{note}");
        assert!(note.contains("命中 Fake-IP 网段"), "{note}");

        let filtered_base = evaluate_fake_ip(&effective, "x.filtered.test", "A");
        let filtered_probe = ProbeOutcome {
            checked: true,
            observed_ip: Some("10.0.0.1".to_string()),
            in_range: false,
            error: None,
        };
        let filtered_note = build_fake_ip_note(&effective, &filtered_base, "A", &filtered_probe);
        assert!(filtered_note.contains("fake-ip-filter"), "{filtered_note}");
        assert!(filtered_note.contains("+.filtered.test"), "{filtered_note}");
        assert!(filtered_note.contains("不在 Fake-IP 网段"), "{filtered_note}");

        let mut redir = effective.clone();
        redir.enhanced_mode = "redir-host".to_string();
        let redir_base = evaluate_fake_ip(&redir, "www.example.test", "A");
        let no_probe = ProbeOutcome {
            checked: false,
            error: Some("未启用回环 dns.listen".to_string()),
            ..ProbeOutcome::default()
        };
        let redir_note = build_fake_ip_note(&redir, &redir_base, "A", &no_probe);
        assert!(redir_note.contains("redir-host"), "{redir_note}");
        assert!(redir_note.contains("未执行实测"), "{redir_note}");
    }

    #[test]
    fn dns_query_packet_is_well_formed_and_parses_compressed_reply() {
        let query = build_dns_a_query(0x1234, "www.example.test").expect("构造查询报文");
        assert_eq!(&query[0..2], &[0x12, 0x34]);
        assert_eq!(&query[2..4], &[0x01, 0x00]);
        assert_eq!(&query[4..6], &[0x00, 0x01]);
        assert!(query.len() > 12);
        // 问题段：3www7example4test0 + QTYPE(1) + QCLASS(1)
        let expected_tail = [
            3u8, b'w', b'w', b'w', 7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 4, b't', b'e',
            b's', b't', 0, 0, 1, 0, 1,
        ];
        assert_eq!(&query[12..], &expected_tail);

        // 构造带压缩指针的响应：1 个问题 + 1 个 A 答案 198.18.0.5
        let mut resp: Vec<u8> = vec![0x12, 0x34, 0x81, 0x80, 0x00, 0x01, 0x00, 0x01, 0, 0, 0, 0];
        resp.extend_from_slice(&query[12..]);
        resp.extend_from_slice(&[
            0xc0, 0x0c, // 名称指针 → 问题域名
            0x00, 0x01, 0x00, 0x01, // TYPE A, CLASS IN
            0x00, 0x00, 0x00, 0x1e, // TTL 30
            0x00, 0x04, 198, 18, 0, 5,
        ]);
        let parsed = parse_dns_udp_reply(&resp, 0x1234).expect("解析响应");
        assert_eq!(parsed.status, 0);
        assert_eq!(parsed.a_records, vec!["198.18.0.5".to_string()]);

        // NXDOMAIN + 无答案（响应回显问题段）
        let mut nx: Vec<u8> = vec![0x00, 0x07, 0x81, 0x83, 0x00, 0x01, 0x00, 0x00, 0, 0, 0, 0];
        nx.extend_from_slice(&query[12..]);
        let parsed = parse_dns_udp_reply(&nx, 0x0007).expect("解析 NXDOMAIN");
        assert_eq!(parsed.status, 3);
        assert!(parsed.a_records.is_empty());

        // 异常输入不 panic
        assert!(parse_dns_udp_reply(&resp[..8], 0x1234).is_err());
        assert!(parse_dns_udp_reply(&resp, 0x9999).is_err());
        assert!(parse_dns_udp_reply(&resp[..resp.len() - 2], 0x1234).is_err());
        let truncated_header = [0x12, 0x34, 0x81, 0x80, 0x00, 0x01, 0x00, 0x02, 0, 0, 0, 0];
        assert!(parse_dns_udp_reply(&truncated_header, 0x1234).is_err());
        let mut not_response = resp.clone();
        not_response[2] = 0x01;
        assert!(parse_dns_udp_reply(&not_response, 0x1234).is_err());
        // 指针自指环不应死循环
        let looped: Vec<u8> = vec![0x00, 0x01, 0x81, 0x80, 0x00, 0x01, 0x00, 0x00, 0, 0, 0, 0, 0xc0, 0x0c];
        assert!(parse_dns_udp_reply(&looped, 0x0001).is_err());
    }

    #[test]
    fn temp_dns_config_copies_dns_and_overrides_listen() {
        let dns_mapping = dns_section_mapping(sample_config()).expect("dns section");
        let text = build_dns_temp_config(&dns_mapping, 17999, 19099, 10599, "secret-token")
            .expect("生成临时配置");
        let root: Value = serde_yaml_ng::from_str(&text).expect("临时配置为合法 YAML");
        let root = root.as_mapping().unwrap();
        assert_eq!(root.get(Value::from("mixed-port")).and_then(Value::as_u64), Some(17999));
        assert_eq!(
            root.get(Value::from("external-controller")).and_then(Value::as_str),
            Some("127.0.0.1:19099")
        );
        assert_eq!(root.get(Value::from("secret")).and_then(Value::as_str), Some("secret-token"));
        assert_eq!(root.get(Value::from("allow-lan")).and_then(Value::as_bool), Some(false));
        assert_eq!(root.get(Value::from("bind-address")).and_then(Value::as_str), Some("127.0.0.1"));
        let rules = root.get(Value::from("rules")).and_then(Value::as_sequence).unwrap();
        assert_eq!(rules, &vec![Value::from("MATCH,DIRECT")]);
        let dns = root.get(Value::from("dns")).and_then(Value::as_mapping).unwrap();
        assert_eq!(dns.get(Value::from("enable")).and_then(Value::as_bool), Some(true));
        assert_eq!(
            dns.get(Value::from("listen")).and_then(Value::as_str),
            Some("127.0.0.1:10599")
        );
        assert_eq!(dns.get(Value::from("enhanced-mode")).and_then(Value::as_str), Some("fake-ip"));
        assert!(dns.get(Value::from("nameserver-policy")).is_some(), "策略应完整复制");
        let listen_count = dns
            .keys()
            .filter(|key| key.as_str().map(|name| name.eq_ignore_ascii_case("listen")).unwrap_or(false))
            .count();
        assert_eq!(listen_count, 1, "只应存在一个 listen 键");

        // 原配置未启用 / enable: false 时临时配置仍强制启用
        let disabled = dns_section_mapping("dns:\n  enable: false\n  nameserver:\n    - 1.1.1.1\n").unwrap();
        let text = build_dns_temp_config(&disabled, 1, 2, 3, "s").unwrap();
        let root: Value = serde_yaml_ng::from_str(&text).unwrap();
        let dns = root.as_mapping().unwrap().get(Value::from("dns")).unwrap().as_mapping().unwrap();
        assert_eq!(dns.get(Value::from("enable")).and_then(Value::as_bool), Some(true));
    }

    #[test]
    fn status_and_record_type_names_are_readable() {
        assert_eq!(dns_status_text(0), "NOERROR");
        assert_eq!(dns_status_text(3), "NXDOMAIN");
        assert_eq!(dns_status_text(2), "SERVFAIL");
        assert_eq!(dns_status_text(99), "未知状态");
        assert!(status_error(3).contains("域名不存在"));
        assert!(status_error(2).contains("SERVFAIL"));
        assert_eq!(record_type_name(1), "A");
        assert_eq!(record_type_name(28), "AAAA");
        assert_eq!(record_type_name(5), "CNAME");
        assert_eq!(record_type_name(16), "TXT");
        assert_eq!(record_type_name(15), "MX");
        assert_eq!(record_type_name(2), "NS");
        assert_eq!(record_type_name(999), "TYPE999");
        assert!(describe_dns_query_error(&ControllerError::DnsQueryFailed(
            "context deadline exceeded（HTTP 500）".to_string()
        ))
        .contains("context deadline exceeded"));
        assert!(describe_dns_query_error(&ControllerError::DnsQueryFailed(
            "DNS section is disabled（HTTP 500）".to_string()
        ))
        .contains("核心 DNS 未启用"));
    }

    #[test]
    fn summary_reflects_success_failure_policy_and_fake_ip() {
        let answer = DnsAnswerRecord {
            name: "www.example.test.".to_string(),
            record_type: "A".to_string(),
            ttl: Some(30),
            data: "10.0.0.1".to_string(),
        };
        let fake = DnsFakeIpInfo {
            mode_enabled: true,
            applies_to_query: true,
            range: "198.18.0.1/16".to_string(),
            filter_pattern: None,
            observed_ip: Some("198.18.0.4".to_string()),
            observed_in_range: true,
            probe_checked: true,
            probe_error: None,
            note: String::new(),
        };
        let policy = DnsPolicyHit {
            pattern: "+.example.test".to_string(),
            servers: vec!["127.0.0.1:15354".to_string()],
        };
        let ok = compose_summary(
            "www.example.test",
            "A",
            true,
            "NOERROR",
            Some(12),
            &[answer],
            None,
            &fake,
            Some(&policy),
            DnsDiagSource::RunningCore,
        );
        assert!(ok.contains("解析成功：www.example.test A → 10.0.0.1"), "{ok}");
        assert!(ok.contains("NOERROR，12 ms，运行中的核心"), "{ok}");
        assert!(ok.contains("命中策略 +.example.test"), "{ok}");
        assert!(ok.contains("Fake-IP 实测返回 198.18.0.4"), "{ok}");

        let failed = compose_summary(
            "nx.example.test",
            "A",
            false,
            "NXDOMAIN",
            Some(8),
            &[],
            Some("DNS 解析失败：域名不存在（NXDOMAIN）"),
            &fake,
            None,
            DnsDiagSource::TempCore,
        );
        assert!(failed.contains("解析未通过：DNS 解析失败：域名不存在"), "{failed}");
        assert!(failed.contains("8 ms"), "{failed}");
        assert!(!failed.contains("解析成功"), "{failed}");

        let no_latency = compose_summary(
            "x.example.test",
            "A",
            false,
            "查询失败",
            None,
            &[],
            Some("未启用 DNS"),
            &fake,
            None,
            DnsDiagSource::TempCore,
        );
        assert_eq!(no_latency, "解析未通过：未启用 DNS");
    }
}
