//! DNS 覆写纯函数校验（P3-002）。
//!
//! 只做结构 / 格式 / 范围与安全约束校验（监听必须回环、禁止控制字符等）；语义最终由真实
//! `mihomo -t` 校验把关。所有错误消息为可读中文，不包含配置原文或凭据。

use std::collections::HashSet;
use std::net::{Ipv4Addr, Ipv6Addr};

use crate::models::dns::{DnsPolicyEntry, DnsSettings};

pub const ENHANCED_MODES: [&str; 3] = ["fake-ip", "redir-host", "normal"];
pub const MAX_NAMESERVER_ITEMS: usize = 32;
pub const MAX_DEFAULT_NAMESERVER_ITEMS: usize = 16;
pub const MAX_FALLBACK_ITEMS: usize = 32;
pub const MAX_FAKE_IP_FILTER_ITEMS: usize = 200;
pub const MAX_POLICY_ITEMS: usize = 200;
pub const MAX_POLICY_SERVERS: usize = 8;
pub const MAX_SERVER_CHARS: usize = 256;
pub const MAX_ENTRY_CHARS: usize = 256;
pub const MAX_LISTEN_CHARS: usize = 64;
pub const MAX_RANGE_CHARS: usize = 64;
/// DNS 诊断支持的记录类型（顺序即界面选项顺序）
pub const DNS_DIAG_RECORD_TYPES: [&str; 6] = ["A", "AAAA", "CNAME", "TXT", "MX", "NS"];
/// DNS 诊断域名最大长度（RFC 1035）
pub const MAX_DIAG_DOMAIN_CHARS: usize = 253;

const ALLOWED_SCHEMES: [&str; 8] = [
    "udp", "tcp", "tls", "https", "quic", "system", "dhcp", "rcode",
];

fn preview(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(60)
        .collect();
    if text.chars().count() > 60 {
        format!("{cleaned}…")
    } else {
        cleaned
    }
}

/// 规范化并校验 DNS 覆写设置（启用覆写时调用）。
pub fn normalize_dns_settings(input: &DnsSettings) -> Result<DnsSettings, String> {
    let enhanced_mode = normalize_enhanced_mode(&input.enhanced_mode)?;
    let listen = normalize_listen(&input.listen)?;
    let fake_ip_range = normalize_fake_ip_range(&input.fake_ip_range)?;
    let default_nameserver = normalize_server_list(
        &input.default_nameserver,
        "默认 DNS（default-nameserver）",
        0,
        MAX_DEFAULT_NAMESERVER_ITEMS,
        false,
    )?;
    let nameserver = normalize_server_list(
        &input.nameserver,
        "Nameserver",
        1,
        MAX_NAMESERVER_ITEMS,
        true,
    )?;
    let fallback = normalize_server_list(
        &input.fallback,
        "Fallback DNS",
        0,
        MAX_FALLBACK_ITEMS,
        true,
    )?;
    let fake_ip_filter = normalize_filter_list(&input.fake_ip_filter)?;
    let nameserver_policy = normalize_policy(&input.nameserver_policy)?;

    Ok(DnsSettings {
        enhanced_mode,
        listen,
        ipv6: input.ipv6,
        default_nameserver,
        nameserver,
        fallback,
        fake_ip_range,
        fake_ip_filter,
        nameserver_policy,
    })
}

fn normalize_enhanced_mode(raw: &str) -> Result<String, String> {
    let mode = raw.trim().to_ascii_lowercase();
    if !ENHANCED_MODES.contains(&mode.as_str()) {
        return Err(format!(
            "DNS 模式无效：{}（支持 fake-ip / redir-host / normal）",
            preview(raw.trim())
        ));
    }
    Ok(mode)
}

fn parse_port(raw: &str) -> Option<u16> {
    if raw.is_empty() || !raw.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let port: u32 = raw.parse().ok()?;
    if (1..=65535).contains(&port) {
        Some(port as u16)
    } else {
        None
    }
}

fn normalize_listen(raw: &str) -> Result<String, String> {
    let listen = raw.trim();
    if listen.is_empty() {
        return Err("DNS 监听地址不能为空（需为 127.0.0.1:<端口>）".to_string());
    }
    if listen.chars().count() > MAX_LISTEN_CHARS {
        return Err(format!("DNS 监听地址过长（上限 {MAX_LISTEN_CHARS} 字符）"));
    }
    if listen.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(format!("DNS 监听地址包含非法字符：{}", preview(listen)));
    }
    let Some((host, port)) = listen.rsplit_once(':') else {
        return Err(format!(
            "DNS 监听地址格式无效：{}（需为 127.0.0.1:<端口>）",
            preview(listen)
        ));
    };
    if host != "127.0.0.1" {
        return Err(format!(
            "DNS 监听地址仅允许回环地址 127.0.0.1（当前：{}），避免向局域网暴露 DNS 服务",
            preview(listen)
        ));
    }
    let Some(port) = parse_port(port) else {
        return Err("DNS 监听端口无效：需为 1–65535".to_string());
    };
    Ok(format!("127.0.0.1:{port}"))
}

fn normalize_fake_ip_range(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("Fake-IP 网段不能为空（IPv4 CIDR，例如 198.18.0.1/16）".to_string());
    }
    if value.chars().count() > MAX_RANGE_CHARS {
        return Err(format!("Fake-IP 网段过长（上限 {MAX_RANGE_CHARS} 字符）"));
    }
    let Some((addr, prefix)) = value.split_once('/') else {
        return Err(format!(
            "Fake-IP 网段格式无效：{}（需为 IPv4 CIDR，例如 198.18.0.1/16）",
            preview(value)
        ));
    };
    let addr: Ipv4Addr = addr.trim().parse().map_err(|_| {
        format!(
            "Fake-IP 网段不是合法 IPv4 地址：{}",
            preview(addr.trim())
        )
    })?;
    let prefix_text = prefix.trim();
    if prefix_text.is_empty() || !prefix_text.chars().all(|c| c.is_ascii_digit()) {
        return Err("Fake-IP 网段前缀长度无效：需为 1–32 的整数".to_string());
    }
    let prefix: u32 = prefix_text
        .parse()
        .map_err(|_| "Fake-IP 网段前缀长度无效：需为 1–32 的整数".to_string())?;
    if !(1..=32).contains(&prefix) {
        return Err("Fake-IP 网段前缀长度无效：需为 1–32 的整数".to_string());
    }
    Ok(format!("{addr}/{prefix}"))
}

fn normalize_server_list(
    items: &[String],
    label: &str,
    min: usize,
    max: usize,
    allow_scheme: bool,
) -> Result<Vec<String>, String> {
    let mut servers = Vec::new();
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        servers.push(normalize_server(trimmed, label, allow_scheme)?);
    }
    if servers.len() < min {
        return Err(format!("{label} 至少需要 {min} 个 DNS 服务器"));
    }
    if servers.len() > max {
        return Err(format!("{label} 最多允许 {max} 个 DNS 服务器"));
    }
    Ok(servers)
}

fn normalize_server(raw: &str, label: &str, allow_scheme: bool) -> Result<String, String> {
    let item = raw.trim();
    if item.is_empty() {
        return Err(format!("{label} 存在空服务器项"));
    }
    if item.chars().count() > MAX_SERVER_CHARS {
        return Err(format!("{label} 的服务器过长（上限 {MAX_SERVER_CHARS} 字符）"));
    }
    if item
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, ',' | '"' | '\''))
    {
        return Err(format!(
            "{label} 的服务器包含非法字符：{}",
            preview(item)
        ));
    }
    // 允许 `#提示` 尾部（如 `8.8.8.8#PROXY`）
    let (base, hint) = match item.split_once('#') {
        Some((head, tail)) => (head, Some(tail)),
        None => (item, None),
    };
    if let Some(hint) = hint {
        if hint.trim().is_empty() || hint.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!(
                "{label} 的服务器提示（# 之后）无效：{}",
                preview(item)
            ));
        }
    }
    if base.is_empty() {
        return Err(format!("{label} 的服务器地址为空：{}", preview(item)));
    }

    if let Some((scheme, rest)) = base.split_once("://") {
        if !allow_scheme {
            return Err(format!(
                "{label} 仅支持 IP[:端口]（不支持 {scheme}://）：{}",
                preview(item)
            ));
        }
        let scheme_lower = scheme.to_ascii_lowercase();
        if !ALLOWED_SCHEMES.contains(&scheme_lower.as_str()) {
            return Err(format!(
                "{label} 的服务器协议不受支持：{}（支持 udp / tcp / tls / https / quic / system / dhcp / rcode）",
                preview(item)
            ));
        }
        if rest.trim().is_empty() && scheme_lower != "system" {
            return Err(format!(
                "{label} 的服务器地址不完整：{}",
                preview(item)
            ));
        }
        return Ok(item.to_string());
    }

    if !allow_scheme {
        validate_plain_host(base, label)?;
        return Ok(item.to_string());
    }
    if base.eq_ignore_ascii_case("system") {
        return Ok(item.to_string());
    }
    validate_plain_host(base, label)?;
    Ok(item.to_string())
}

fn validate_plain_host(base: &str, label: &str) -> Result<(), String> {
    let invalid = || {
        format!(
            "{label} 的服务器格式无效：{}（支持 IP[:端口]、[IPv6][:端口] 或 udp:// / tcp:// / tls:// / https:// / quic:// / system / dhcp:// / rcode://）",
            preview(base)
        )
    };
    if let Some(rest) = base.strip_prefix('[') {
        let Some(end) = rest.find(']') else {
            return Err(invalid());
        };
        let host = &rest[..end];
        if host.parse::<Ipv6Addr>().is_err() {
            return Err(invalid());
        }
        let tail = &rest[end + 1..];
        if tail.is_empty() {
            return Ok(());
        }
        let Some(port) = tail.strip_prefix(':') else {
            return Err(invalid());
        };
        if parse_port(port).is_none() {
            return Err(invalid());
        }
        return Ok(());
    }
    if base.parse::<Ipv4Addr>().is_ok() || base.parse::<Ipv6Addr>().is_ok() {
        return Ok(());
    }
    if let Some((host, port)) = base.rsplit_once(':') {
        if !host.contains(':')
            && host.parse::<Ipv4Addr>().is_ok()
            && parse_port(port).is_some()
        {
            return Ok(());
        }
    }
    Err(invalid())
}

fn normalize_filter_list(items: &[String]) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > MAX_ENTRY_CHARS {
            return Err(format!(
                "Fake-IP 过滤条目过长（上限 {MAX_ENTRY_CHARS} 字符）：{}",
                preview(trimmed)
            ));
        }
        if trimmed
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, ',' | '"' | '\''))
        {
            return Err(format!(
                "Fake-IP 过滤条目包含非法字符：{}",
                preview(trimmed)
            ));
        }
        if result.len() >= MAX_FAKE_IP_FILTER_ITEMS {
            return Err(format!(
                "Fake-IP 过滤最多允许 {MAX_FAKE_IP_FILTER_ITEMS} 项"
            ));
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            result.push(trimmed.to_string());
        }
    }
    Ok(result)
}

fn normalize_policy(entries: &[DnsPolicyEntry]) -> Result<Vec<DnsPolicyEntry>, String> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        let domain_raw = entry.domain.trim();
        let servers: Vec<&str> = entry
            .servers
            .iter()
            .map(|server| server.trim())
            .filter(|server| !server.is_empty())
            .collect();
        // 完全空白的动态行视为未填写并跳过
        if domain_raw.is_empty() && servers.is_empty() {
            continue;
        }
        if domain_raw.is_empty() {
            return Err("Nameserver 策略缺少域名".to_string());
        }
        let domain = normalize_policy_domain(domain_raw)?;
        if servers.is_empty() {
            return Err(format!(
                "Nameserver 策略 {domain} 至少需要一个 DNS 服务器"
            ));
        }
        if servers.len() > MAX_POLICY_SERVERS {
            return Err(format!(
                "Nameserver 策略 {domain} 最多允许 {MAX_POLICY_SERVERS} 个 DNS 服务器"
            ));
        }
        if result.len() >= MAX_POLICY_ITEMS {
            return Err(format!(
                "Nameserver 策略最多允许 {MAX_POLICY_ITEMS} 条"
            ));
        }
        if !seen.insert(domain.to_ascii_lowercase()) {
            return Err(format!("Nameserver 策略域名重复：{domain}"));
        }
        let mut normalized_servers = Vec::with_capacity(servers.len());
        for server in servers {
            normalized_servers.push(normalize_server(server, "Nameserver 策略", true)?);
        }
        result.push(DnsPolicyEntry {
            domain,
            servers: normalized_servers,
        });
    }
    Ok(result)
}

fn normalize_policy_domain(raw: &str) -> Result<String, String> {
    if raw.chars().count() > MAX_ENTRY_CHARS {
        return Err(format!(
            "Nameserver 策略域名过长（上限 {MAX_ENTRY_CHARS} 字符）：{}",
            preview(raw)
        ));
    }
    if raw
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, ',' | '"' | '\''))
    {
        return Err(format!(
            "Nameserver 策略域名包含非法字符：{}",
            preview(raw)
        ));
    }
    if raw.contains(':') {
        return Err(format!(
            "Nameserver 策略暂不支持 geosite / rule-set 等形式：{}（仅支持域名模式，例如 example.com、+.example.com、*.example.com）",
            preview(raw)
        ));
    }
    let body = raw
        .strip_prefix("+.")
        .or_else(|| raw.strip_prefix("*."))
        .unwrap_or(raw)
        .trim_start_matches('.');
    if body.is_empty() || !body.chars().any(|c| c.is_ascii_alphanumeric()) {
        return Err(format!(
            "Nameserver 策略域名无效：{}（仅支持域名模式，例如 example.com、+.example.com、*.example.com）",
            preview(raw)
        ));
    }
    if body
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
    {
        return Err(format!(
            "Nameserver 策略域名包含不支持的字符：{}（仅支持域名模式，例如 example.com、+.example.com、*.example.com）",
            preview(raw)
        ));
    }
    if body.starts_with('.') || body.ends_with('.') || body.contains("..") {
        return Err(format!(
            "Nameserver 策略域名格式无效：{}",
            preview(raw)
        ));
    }
    Ok(raw.to_ascii_lowercase())
}

/// 规范化并校验 DNS 诊断输入：返回 `(规范化域名, 大写记录类型)`。
///
/// - 域名：去首尾空白、转小写、去除单个末尾 `.`；仅支持 ASCII 字母 / 数字 / `-` / `_` / `.`，
///   标签 1–63 字符且不以 `-` 开头结尾，总长 ≤ 253；拒绝协议 / 端口 / 路径 / 通配符 / 空白 / 控制字符 /
///   非 ASCII（提示使用 Punycode）；不接受 IP 字面量以外的特殊输入（IP 字面量按普通标签形式校验）。
/// - 记录类型：缺省 `A`，仅允许 [`DNS_DIAG_RECORD_TYPES`]。
pub fn normalize_diagnosis_input(
    domain_raw: &str,
    record_type_raw: Option<&str>,
) -> Result<(String, String), String> {
    let record_type = match record_type_raw.map(str::trim).filter(|raw| !raw.is_empty()) {
        Some(raw) => raw.to_ascii_uppercase(),
        None => "A".to_string(),
    };
    if !DNS_DIAG_RECORD_TYPES.contains(&record_type.as_str()) {
        return Err(format!(
            "不支持的记录类型：{}（支持 {}）",
            preview(record_type_raw.unwrap_or("").trim()),
            DNS_DIAG_RECORD_TYPES.join(" / ")
        ));
    }
    let domain = normalize_diag_domain(domain_raw)?;
    Ok((domain, record_type))
}

fn normalize_diag_domain(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请输入要诊断的域名（例如 www.example.com）".to_string());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(format!("域名包含空白或控制字符：{}", preview(trimmed)));
    }
    if trimmed.chars().count() > MAX_DIAG_DOMAIN_CHARS + 1 {
        return Err(format!("域名过长（上限 {MAX_DIAG_DOMAIN_CHARS} 字符）"));
    }
    if trimmed.contains("://")
        || trimmed.contains('/')
        || trimmed.contains(':')
        || trimmed.contains('?')
        || trimmed.contains('#')
    {
        return Err(format!(
            "域名格式无效：{}（仅输入纯域名，不要包含协议、端口或路径）",
            preview(trimmed)
        ));
    }
    if trimmed.contains('*') {
        return Err(format!(
            "域名格式无效：{}（不支持通配符，请输入具体域名）",
            preview(trimmed)
        ));
    }
    if !trimmed.is_ascii() {
        return Err(format!(
            "仅支持 ASCII 域名：{}（中文等国际化域名请使用 Punycode / xn-- 形式）",
            preview(trimmed)
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    let domain = lower.strip_suffix('.').unwrap_or(&lower);
    if domain.is_empty() {
        return Err("域名格式无效：不能为空".to_string());
    }
    if domain.len() > MAX_DIAG_DOMAIN_CHARS {
        return Err(format!("域名过长（上限 {MAX_DIAG_DOMAIN_CHARS} 字符）"));
    }
    for label in domain.split('.') {
        if label.is_empty() {
            return Err(format!(
                "域名格式无效：{}（存在空的标签）",
                preview(&lower)
            ));
        }
        if label.len() > 63 {
            return Err(format!(
                "域名格式无效：{}（单个标签不能超过 63 字符）",
                preview(&lower)
            ));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(format!(
                "域名格式无效：{}（标签不能以 - 开头或结尾）",
                preview(&lower)
            ));
        }
        if label
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        {
            return Err(format!(
                "域名包含不支持的字符：{}（仅支持字母、数字、-、_ 与 .）",
                preview(&lower)
            ));
        }
    }
    Ok(domain.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnosis_input_normalizes_domain_and_record_type() {
        assert_eq!(
            normalize_diagnosis_input("  WWW.Example.COM. ", None).unwrap(),
            ("www.example.com".to_string(), "A".to_string())
        );
        assert_eq!(
            normalize_diagnosis_input("a.policy.test", Some("aaaa")).unwrap(),
            ("a.policy.test".to_string(), "AAAA".to_string())
        );
        assert_eq!(
            normalize_diagnosis_input("_dmarc.example.test", Some(" txt ")).unwrap(),
            ("_dmarc.example.test".to_string(), "TXT".to_string())
        );
        assert_eq!(
            normalize_diagnosis_input("example.test", Some("")).unwrap().1,
            "A"
        );
    }

    #[test]
    fn diagnosis_input_rejects_invalid_domains_and_record_types() {
        let cases: Vec<(&str, Option<&str>, &str)> = vec![
            ("", None, "请输入要诊断的域名"),
            ("   ", None, "请输入要诊断的域名"),
            ("https://example.com/path", None, "仅输入纯域名"),
            ("example.com:8080", None, "仅输入纯域名"),
            ("*.example.com", None, "不支持通配符"),
            ("exa mple.com", None, "空白或控制字符"),
            ("例え.test", None, "仅支持 ASCII 域名"),
            ("a..b.test", None, "空的标签"),
            ("-bad.test", None, "不能以 - 开头或结尾"),
            ("bad-.test", None, "不能以 - 开头或结尾"),
            ("bad$name.test", None, "不支持的字符"),
            ("example.test", Some("SOA2"), "不支持的记录类型"),
        ];
        for (domain, record_type, expected) in cases {
            let err = normalize_diagnosis_input(domain, record_type).expect_err(domain);
            assert!(
                err.contains(expected),
                "domain {domain:?}: expected {expected:?}, got {err:?}"
            );
        }

        let long_label = format!("{}.test", "a".repeat(64));
        let err = normalize_diagnosis_input(&long_label, None).expect_err("label too long");
        assert!(err.contains("63"), "{err}");
        let long_domain = format!("{}.test", vec!["abcdefgh"; 32].join("."));
        let err = normalize_diagnosis_input(&long_domain, None).expect_err("domain too long");
        assert!(err.contains("过长"), "{err}");
    }

    fn sample() -> DnsSettings {
        DnsSettings {
            enhanced_mode: "REDIR-HOST".to_string(),
            listen: " 127.0.0.1:1053 ".to_string(),
            ipv6: true,
            default_nameserver: vec![
                " 223.5.5.5 ".to_string(),
                "".to_string(),
                "1.1.1.1:53".to_string(),
            ],
            nameserver: vec![
                " 127.0.0.1:15353 ".to_string(),
                "".to_string(),
                "tls://dns.example:853".to_string(),
                "https://dns.alidns.com/dns-query".to_string(),
                "system".to_string(),
            ],
            fallback: vec!["udp://127.0.0.1:15354".to_string()],
            fake_ip_range: "198.18.0.1/16".to_string(),
            fake_ip_filter: vec![
                "*.lan".to_string(),
                " ".to_string(),
                "*.lan".to_string(),
                "localhost.ptlogin2.qq.com".to_string(),
            ],
            nameserver_policy: vec![
                DnsPolicyEntry {
                    domain: " +.Example.com ".to_string(),
                    servers: vec![" 127.0.0.1:15354 ".to_string(), "".to_string()],
                },
                DnsPolicyEntry {
                    domain: "".to_string(),
                    servers: vec![String::new()],
                },
            ],
        }
    }

    #[test]
    fn normalizes_valid_settings_and_drops_blank_entries() {
        let normalized = normalize_dns_settings(&sample()).expect("valid settings");
        assert_eq!(normalized.enhanced_mode, "redir-host");
        assert_eq!(normalized.listen, "127.0.0.1:1053");
        assert_eq!(normalized.default_nameserver, vec!["223.5.5.5", "1.1.1.1:53"]);
        assert_eq!(normalized.nameserver.len(), 4);
        assert_eq!(normalized.fallback, vec!["udp://127.0.0.1:15354"]);
        assert_eq!(
            normalized.fake_ip_filter,
            vec!["*.lan", "localhost.ptlogin2.qq.com"]
        );
        assert_eq!(normalized.nameserver_policy.len(), 1);
        assert_eq!(normalized.nameserver_policy[0].domain, "+.example.com");
        assert_eq!(
            normalized.nameserver_policy[0].servers,
            vec!["127.0.0.1:15354"]
        );
    }

    #[test]
    fn accepts_all_documented_server_forms() {
        for server in [
            "223.5.5.5",
            "223.5.5.5:5353",
            "2001:4860:4860::8888",
            "[2001:4860:4860::8888]",
            "[2001:4860:4860::8888]:5353",
            "udp://127.0.0.1:15353",
            "tcp://127.0.0.1:15353",
            "tls://1.1.1.1:853",
            "https://dns.alidns.com/dns-query",
            "quic://dns.example:853",
            "system",
            "system://",
            "dhcp://en0",
            "rcode://success",
            "8.8.8.8#PROXY",
        ] {
            let mut settings = sample();
            settings.nameserver = vec![server.to_string()];
            settings.nameserver_policy = vec![];
            settings.default_nameserver = vec![];
            assert!(
                normalize_dns_settings(&settings).is_ok(),
                "server form should be accepted: {server}"
            );
        }
    }

    #[test]
    fn rejects_invalid_fields_with_readable_messages() {
        let cases: Vec<(&str, Box<dyn Fn(&mut DnsSettings)>, &str)> = vec![
            (
                "unsupported mode",
                Box::new(|s| s.enhanced_mode = "unknown".to_string()),
                "DNS 模式无效",
            ),
            (
                "lan listen",
                Box::new(|s| s.listen = "0.0.0.0:1053".to_string()),
                "仅允许回环地址 127.0.0.1",
            ),
            (
                "bad listen port",
                Box::new(|s| s.listen = "127.0.0.1:0".to_string()),
                "监听端口无效",
            ),
            (
                "missing nameserver",
                Box::new(|s| s.nameserver = vec![String::new()]),
                "至少需要 1 个 DNS 服务器",
            ),
            (
                "bad server scheme",
                Box::new(|s| s.nameserver = vec!["bogus://x".to_string()]),
                "协议不受支持",
            ),
            (
                "url in default nameserver",
                Box::new(|s| s.default_nameserver = vec!["tls://1.1.1.1".to_string()]),
                "仅支持 IP[:端口]",
            ),
            (
                "bad fake ip range",
                Box::new(|s| s.fake_ip_range = "not-a-cidr".to_string()),
                "Fake-IP 网段格式无效",
            ),
            (
                "fake ip prefix out of range",
                Box::new(|s| s.fake_ip_range = "198.18.0.1/33".to_string()),
                "前缀长度无效",
            ),
            (
                "too many nameservers",
                Box::new(|s| {
                    s.nameserver = (0..(MAX_NAMESERVER_ITEMS + 1))
                        .map(|i| format!("10.0.0.{}", (i % 250) + 1))
                        .collect()
                }),
                "最多允许 32 个",
            ),
            (
                "geosite policy key",
                Box::new(|s| {
                    s.nameserver_policy = vec![DnsPolicyEntry {
                        domain: "geosite:cn".to_string(),
                        servers: vec!["1.1.1.1".to_string()],
                    }]
                }),
                "暂不支持 geosite / rule-set",
            ),
            (
                "empty policy domain with servers",
                Box::new(|s| {
                    s.nameserver_policy = vec![DnsPolicyEntry {
                        domain: " ".to_string(),
                        servers: vec!["1.1.1.1".to_string()],
                    }]
                }),
                "缺少域名",
            ),
            (
                "policy without servers",
                Box::new(|s| {
                    s.nameserver_policy = vec![DnsPolicyEntry {
                        domain: "+.example.com".to_string(),
                        servers: vec![String::new()],
                    }]
                }),
                "至少需要一个 DNS 服务器",
            ),
            (
                "duplicate policy domain",
                Box::new(|s| {
                    s.nameserver_policy = vec![
                        DnsPolicyEntry {
                            domain: "+.Example.com".to_string(),
                            servers: vec!["1.1.1.1".to_string()],
                        },
                        DnsPolicyEntry {
                            domain: "+.example.com".to_string(),
                            servers: vec!["8.8.8.8".to_string()],
                        },
                    ]
                }),
                "域名重复",
            ),
            (
                "bad policy server",
                Box::new(|s| {
                    s.nameserver_policy = vec![DnsPolicyEntry {
                        domain: "example.com".to_string(),
                        servers: vec!["not a server".to_string()],
                    }]
                }),
                "包含非法字符",
            ),
            (
                "control char in filter",
                Box::new(|s| s.fake_ip_filter = vec!["bad\nline".to_string()]),
                "包含非法字符",
            ),
            (
                "whitespace in nameserver",
                Box::new(|s| s.nameserver = vec!["1.1.1.1 2.2.2.2".to_string()]),
                "包含非法字符",
            ),
        ];
        for (name, mutate, expected) in cases {
            let mut settings = sample();
            mutate(&mut settings);
            let err = normalize_dns_settings(&settings).expect_err(name);
            assert!(
                err.contains(expected),
                "case {name}: expected message containing {expected:?}, got {err:?}"
            );
        }
    }

    #[test]
    fn rejects_empty_and_overlong_filter_entries() {
        let mut settings = sample();
        settings.nameserver = vec!["1.1.1.1".to_string()];
        settings.fake_ip_filter = (0..=MAX_FAKE_IP_FILTER_ITEMS)
            .map(|i| format!("host{i}.test"))
            .collect();
        let err = normalize_dns_settings(&settings).expect_err("too many filters");
        assert!(err.contains("最多允许 200 项"), "{err}");

        let mut settings = sample();
        settings.fake_ip_filter = vec!["a".repeat(MAX_ENTRY_CHARS + 1)];
        let err = normalize_dns_settings(&settings).expect_err("long filter");
        assert!(err.contains("过长"), "{err}");
    }
}
