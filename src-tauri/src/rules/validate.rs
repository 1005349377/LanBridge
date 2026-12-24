//! 规则校验、规范化与文本解析 / 渲染（纯函数，便于单测）。
//!
//! 语法对齐 Mihomo 规则格式（本机 v1.19.35 实测）：
//! - `TYPE,payload,policy`，可选第 4 段 `no-resolve`（仅 IP-CIDR / IP-CIDR6 / GEOIP）；
//! - `MATCH,policy`（无 payload，不区分大小写地只接受 MATCH 类型）；
//! - 规则行不得包含逗号 / 换行 / 控制字符（规则语法以逗号分段）；
//! - 校验通过后仍会由 `mihomo -t` 做真实策略存在性与语义校验（例如策略必须存在于运行配置中）。

use std::net::IpAddr;

use crate::models::rule::RuleType;

/// 用户规则条数上限（含禁用规则）。
pub const MAX_RULES: usize = 2000;
/// 单条规则匹配内容最大字符数。
pub const MAX_PAYLOAD_CHARS: usize = 512;
/// 策略名最大字符数。
pub const MAX_POLICY_CHARS: usize = 120;
/// 导入文本大小上限（字节）。
pub const MAX_IMPORT_BYTES: usize = 512 * 1024;
/// 导入规则行数上限。
pub const MAX_IMPORT_LINES: usize = 5000;

/// 规范化后的规则字段（尚未分配 id / 时间戳 / 启用状态）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedRule {
    pub rule_type: RuleType,
    pub payload: String,
    pub policy: String,
    pub no_resolve: bool,
}

/// 校验并规范化单条规则字段；返回面向用户的中文错误（不含敏感信息）。
pub fn normalize_rule(
    rule_type: RuleType,
    payload: &str,
    policy: &str,
    no_resolve: bool,
) -> Result<NormalizedRule, String> {
    let mut payload = payload.trim().to_string();
    let policy = policy.trim().to_string();

    if policy.is_empty() {
        return Err("策略不能为空（可填写代理组名或 DIRECT / REJECT）".to_string());
    }
    if policy.chars().count() > MAX_POLICY_CHARS {
        return Err(format!("策略名不能超过 {MAX_POLICY_CHARS} 个字符"));
    }
    if policy.contains(',') {
        return Err("策略名不能包含逗号".to_string());
    }
    if has_control(&policy) {
        return Err("策略名不能包含换行或控制字符".to_string());
    }

    if rule_type.is_match() {
        if !payload.is_empty() {
            return Err("MATCH 规则不需要填写匹配内容".to_string());
        }
        if no_resolve {
            return Err("MATCH 规则不支持 no-resolve".to_string());
        }
        return Ok(NormalizedRule {
            rule_type,
            payload,
            policy,
            no_resolve: false,
        });
    }

    if payload.is_empty() {
        return Err(format!("{} 规则必须填写匹配内容", rule_type.as_str()));
    }
    if payload.chars().count() > MAX_PAYLOAD_CHARS {
        return Err(format!(
            "{} 规则的匹配内容不能超过 {MAX_PAYLOAD_CHARS} 个字符",
            rule_type.as_str()
        ));
    }
    if payload.contains(',') {
        return Err("匹配内容不能包含逗号".to_string());
    }
    if has_control(&payload) {
        return Err("匹配内容不能包含换行或控制字符".to_string());
    }
    if no_resolve && !rule_type.supports_no_resolve() {
        return Err(format!(
            "{} 规则不支持 no-resolve（仅 IP-CIDR / IP-CIDR6 / GEOIP 支持）",
            rule_type.as_str()
        ));
    }

    match rule_type {
        RuleType::Domain => validate_domain(&payload, false)?,
        RuleType::DomainSuffix => validate_domain(&payload, true)?,
        RuleType::DomainKeyword => {
            if payload.chars().any(char::is_whitespace) {
                return Err("DOMAIN-KEYWORD 的匹配内容不能包含空白字符".to_string());
            }
            if payload.contains(['/', ':', '\\']) {
                return Err("DOMAIN-KEYWORD 仅填写域名关键词（不能包含 / : \\）".to_string());
            }
        }
        RuleType::IpCidr => validate_cidr(&payload, false)?,
        RuleType::IpCidr6 => validate_cidr(&payload, true)?,
        RuleType::GeoIp => {
            payload = payload.to_ascii_uppercase();
            let chars = payload.chars().count();
            if !(2..=16).contains(&chars)
                || !payload
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                return Err("GEOIP 的匹配内容应为国家 / 地区代码（如 CN、US、LAN）".to_string());
            }
        }
        RuleType::ProcessName => {
            if payload.chars().count() > 260 {
                return Err("PROCESS-NAME 的进程名不能超过 260 个字符".to_string());
            }
            if payload.contains(['/', '\\']) {
                return Err(
                    "PROCESS-NAME 仅填写进程名（如 chrome.exe）；完整路径请使用 PROCESS-PATH"
                        .to_string(),
                );
            }
        }
        RuleType::ProcessPath => {
            if payload.contains('/') {
                return Err(
                    "PROCESS-PATH 需使用 Windows 路径（反斜杠 \\），例如 C:\\Program Files\\App\\app.exe"
                        .to_string(),
                );
            }
            if !payload.contains('\\') {
                return Err(
                    "PROCESS-PATH 需填写进程完整路径（如 C:\\Program Files\\App\\app.exe）"
                        .to_string(),
                );
            }
        }
        RuleType::Match => unreachable!("MATCH 已在上方单独处理"),
    }

    Ok(NormalizedRule {
        rule_type,
        payload,
        policy,
        no_resolve,
    })
}

fn has_control(value: &str) -> bool {
    value.chars().any(char::is_control)
}

fn validate_domain(payload: &str, suffix: bool) -> Result<(), String> {
    let label = if suffix { "DOMAIN-SUFFIX" } else { "DOMAIN" };
    if payload.chars().any(char::is_whitespace) {
        return Err(format!("{label} 的匹配内容不能包含空白字符"));
    }
    if payload.contains(['/', ':', '\\', '?', '#', '@']) {
        return Err(format!("{label} 的匹配内容应为域名，不能包含 / : \\ ? # @"));
    }
    if !suffix && payload.starts_with('.') {
        return Err("DOMAIN 匹配内容不能以点开头；后缀匹配请使用 DOMAIN-SUFFIX".to_string());
    }
    if payload.trim_matches('.').is_empty() {
        return Err(format!("{label} 的匹配内容不能只有点"));
    }
    Ok(())
}

fn validate_cidr(payload: &str, ipv6: bool) -> Result<(), String> {
    let label = if ipv6 { "IP-CIDR6" } else { "IP-CIDR" };
    if payload.chars().any(char::is_whitespace) {
        return Err(format!("{label} 的匹配内容不能包含空白字符"));
    }
    let (addr_text, prefix_text) = payload.split_once('/').ok_or_else(|| {
        format!(
            "{label} 需为 CIDR 格式，例如 {}",
            if ipv6 { "2001:db8::/32" } else { "192.168.0.0/16" }
        )
    })?;
    let addr: IpAddr = addr_text
        .parse()
        .map_err(|_| format!("{label} 的 IP 地址无效：{addr_text}"))?;
    match (addr, ipv6) {
        (IpAddr::V4(_), false) | (IpAddr::V6(_), true) => {}
        (IpAddr::V4(_), true) => return Err("IP-CIDR6 需要 IPv6 地址".to_string()),
        (IpAddr::V6(_), false) => return Err("IP-CIDR 需要 IPv4 地址".to_string()),
    }
    let prefix: u8 = prefix_text
        .parse()
        .map_err(|_| format!("{label} 的前缀长度无效：{prefix_text}"))?;
    let max = if ipv6 { 128 } else { 32 };
    if prefix > max {
        return Err(format!("{label} 的前缀长度不能超过 {max}"));
    }
    Ok(())
}

/// 将规范化规则渲染为 Mihomo 规则行。
pub fn render_rule(rule: &NormalizedRule) -> String {
    if rule.rule_type.is_match() {
        return format!("MATCH,{}", rule.policy);
    }
    let mut line = format!(
        "{},{},{}",
        rule.rule_type.as_str(),
        rule.payload,
        rule.policy
    );
    if rule.no_resolve {
        line.push_str(",no-resolve");
    }
    line
}

/// 解析单条规则行（`TYPE,payload,policy[,no-resolve]` 或 `MATCH,policy`）。
pub fn parse_rule_line(raw: &str) -> Result<NormalizedRule, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("规则行为空".to_string());
    }
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    let type_raw = parts[0];
    let rule_type = RuleType::parse(type_raw).ok_or_else(|| {
        format!(
            "不支持的规则类型：{type_raw}（支持 DOMAIN / DOMAIN-SUFFIX / DOMAIN-KEYWORD / IP-CIDR / IP-CIDR6 / GEOIP / PROCESS-NAME / PROCESS-PATH / MATCH）"
        )
    })?;

    if rule_type.is_match() {
        if parts.len() != 2 {
            return Err(format!(
                "MATCH 规则格式应为 MATCH,策略（实际为 {} 段）",
                parts.len()
            ));
        }
        return normalize_rule(rule_type, "", parts[1], false);
    }

    if parts.len() != 3 && parts.len() != 4 {
        return Err(format!(
            "{} 规则格式应为 类型,匹配内容,策略[,no-resolve]（实际为 {} 段）",
            rule_type.as_str(),
            parts.len()
        ));
    }
    let mut no_resolve = false;
    if parts.len() == 4 {
        if !parts[3].eq_ignore_ascii_case("no-resolve") {
            return Err(format!("第 4 段仅支持 no-resolve，实际为：{}", parts[3]));
        }
        no_resolve = true;
    }
    normalize_rule(rule_type, parts[1], parts[2], no_resolve)
}

/// 解析导入文本：支持 Clash 规则行列表（可带 `- ` 前缀、`rules:` 头、`#` 注释）与 YAML 字符串列表。
pub fn parse_import_text(content: &str) -> Result<Vec<NormalizedRule>, String> {
    if content.len() > MAX_IMPORT_BYTES {
        return Err(format!(
            "导入内容过大（{} 字节，上限 {} 字节）",
            content.len(),
            MAX_IMPORT_BYTES
        ));
    }
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);

    let mut rules = Vec::new();
    for (index, raw_line) in content.lines().enumerate() {
        let line_no = index + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // 允许直接粘贴 YAML 片段中的 `rules:` 标题行
        if trimmed.eq_ignore_ascii_case("rules:") {
            continue;
        }
        let mut line = trimmed;
        if let Some(rest) = line.strip_prefix('-') {
            let next_is_space = rest.chars().next().map(char::is_whitespace).unwrap_or(true);
            if next_is_space {
                line = rest.trim_start();
            }
        }
        if line.is_empty() {
            continue;
        }
        line = strip_matching_quotes(line);
        let rule = parse_rule_line(line).map_err(|err| format!("第 {line_no} 行：{err}"))?;
        if rules.len() >= MAX_IMPORT_LINES {
            return Err(format!("导入规则行数超过上限（{MAX_IMPORT_LINES} 行）"));
        }
        rules.push(rule);
    }
    Ok(rules)
}

fn strip_matching_quotes(line: &str) -> &str {
    let bytes = line.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
    {
        &line[1..line.len() - 1]
    } else {
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(rule_type: RuleType, payload: &str, policy: &str, no_resolve: bool) -> NormalizedRule {
        normalize_rule(rule_type, payload, policy, no_resolve).expect("should be valid")
    }

    fn err(rule_type: RuleType, payload: &str, policy: &str, no_resolve: bool) -> String {
        normalize_rule(rule_type, payload, policy, no_resolve).expect_err("should be invalid")
    }

    #[test]
    fn accepts_all_supported_rule_types_and_renders_syntax() {
        let cases = [
            (RuleType::Domain, "example.com", "PROXY", false, "DOMAIN,example.com,PROXY"),
            (
                RuleType::DomainSuffix,
                "example.com",
                "我的 代理组",
                false,
                "DOMAIN-SUFFIX,example.com,我的 代理组",
            ),
            (
                RuleType::DomainKeyword,
                "openai",
                "DIRECT",
                false,
                "DOMAIN-KEYWORD,openai,DIRECT",
            ),
            (
                RuleType::IpCidr,
                "192.168.0.0/16",
                "DIRECT",
                true,
                "IP-CIDR,192.168.0.0/16,DIRECT,no-resolve",
            ),
            (
                RuleType::IpCidr6,
                "2001:db8::/32",
                "REJECT",
                true,
                "IP-CIDR6,2001:db8::/32,REJECT,no-resolve",
            ),
            (
                RuleType::GeoIp,
                "cn",
                "DIRECT",
                true,
                "GEOIP,CN,DIRECT,no-resolve",
            ),
            (
                RuleType::ProcessName,
                "Google Chrome.exe",
                "PROXY",
                false,
                "PROCESS-NAME,Google Chrome.exe,PROXY",
            ),
            (
                RuleType::ProcessPath,
                r"C:\Program Files\App\app.exe",
                "DIRECT",
                false,
                r"PROCESS-PATH,C:\Program Files\App\app.exe,DIRECT",
            ),
            (RuleType::Match, "", "REJECT", false, "MATCH,REJECT"),
        ];
        for (kind, payload, policy, no_resolve, expected) in cases {
            let normalized = ok(kind, payload, policy, no_resolve);
            assert_eq!(render_rule(&normalized), expected);
            let parsed = parse_rule_line(expected).expect("rendered rule should parse");
            assert_eq!(parsed, normalized, "round trip failed for {expected}");
        }
    }

    #[test]
    fn rejects_invalid_fields_with_readable_messages() {
        assert!(err(RuleType::Domain, "", "DIRECT", false).contains("必须填写匹配内容"));
        assert!(err(RuleType::Domain, "a.com", " ", false).contains("策略不能为空"));
        assert!(err(RuleType::Domain, "a.com", "A,B", false).contains("策略名不能包含逗号"));
        assert!(err(RuleType::Domain, "a.com", "x".repeat(121).as_str(), false).contains("不能超过 120"));
        assert!(err(RuleType::Domain, "bad\nname.com", "DIRECT", false).contains("控制字符"));
        assert!(err(RuleType::Domain, "bad domain", "DIRECT", false).contains("空白"));
        assert!(err(RuleType::Domain, ".example.com", "DIRECT", false).contains("不能以点开头"));
        assert!(err(RuleType::DomainSuffix, "example.com/path", "DIRECT", false).contains("应为域名"));
        assert!(err(RuleType::DomainKeyword, "open ai", "DIRECT", false).contains("空白"));
        assert!(err(RuleType::Match, "x", "DIRECT", false).contains("不需要填写匹配内容"));
        assert!(err(RuleType::Match, "", "DIRECT", true).contains("不支持 no-resolve"));
        assert!(err(RuleType::Domain, "a.com", "DIRECT", true).contains("不支持 no-resolve"));
        assert!(err(RuleType::ProcessName, r"C:\chrome.exe", "DIRECT", false).contains("PROCESS-PATH"));
        assert!(err(RuleType::ProcessName, "C:/chrome.exe", "DIRECT", false).contains("PROCESS-PATH"));
        assert!(err(RuleType::ProcessPath, "chrome.exe", "DIRECT", false).contains("完整路径"));
        assert!(err(RuleType::ProcessPath, "C:/Program Files/App/app.exe", "DIRECT", false).contains("反斜杠"));
    }

    #[test]
    fn validates_cidr_and_geoip_payloads() {
        assert!(ok(RuleType::IpCidr, " 10.0.0.0/8 ", "DIRECT", false)
            .payload
            .eq("10.0.0.0/8"));
        assert!(ok(RuleType::IpCidr, "192.168.1.10/24", "DIRECT", false).payload.eq("192.168.1.10/24"));

        assert!(err(RuleType::IpCidr, "192.168.0.0", "DIRECT", false).contains("CIDR"));
        assert!(err(RuleType::IpCidr, "999.1.1.1/24", "DIRECT", false).contains("IP 地址无效"));
        assert!(err(RuleType::IpCidr, "192.168.0.0/33", "DIRECT", false).contains("前缀长度"));
        assert!(err(RuleType::IpCidr, "2001:db8::/32", "DIRECT", false).contains("需要 IPv4"));
        assert!(err(RuleType::IpCidr6, "192.168.0.0/24", "DIRECT", false).contains("需要 IPv6"));
        assert!(err(RuleType::IpCidr6, "2001:db8::/129", "DIRECT", false).contains("前缀长度"));
        assert_eq!(ok(RuleType::GeoIp, " us ", "DIRECT", false).payload, "US");
        assert!(err(RuleType::GeoIp, "U", "DIRECT", false).contains("国家"));
        assert!(err(RuleType::GeoIp, "C-N", "DIRECT", false).contains("国家"));
    }

    #[test]
    fn parses_rule_lines_and_import_text() {
        assert_eq!(
            parse_rule_line(" domain-suffix , Example.com , PROXY ").unwrap(),
            ok(RuleType::DomainSuffix, "Example.com", "PROXY", false)
        );
        assert!(parse_rule_line("DOMAIN,a.com").unwrap_err().contains("实际为 2 段"));
        assert!(parse_rule_line("DOMAIN,a.com,DIRECT,foo").unwrap_err().contains("no-resolve"));
        assert!(parse_rule_line("MATCH,DIRECT,extra").unwrap_err().contains("MATCH,策略"));
        assert!(parse_rule_line("UNKNOWN,a,DIRECT").unwrap_err().contains("不支持的规则类型"));

        let text = "\u{feff}# 规则注释\nrules:\n  - DOMAIN-SUFFIX,example.com,PROXY\n\n- IP-CIDR,10.0.0.0/8,DIRECT,no-resolve\nPROCESS-NAME,chrome.exe,DIRECT\n\"DOMAIN,quoted.example,REJECT\"\n";
        let parsed = parse_import_text(text).expect("import text should parse");
        assert_eq!(parsed.len(), 4);
        assert_eq!(render_rule(&parsed[0]), "DOMAIN-SUFFIX,example.com,PROXY");
        assert_eq!(render_rule(&parsed[1]), "IP-CIDR,10.0.0.0/8,DIRECT,no-resolve");
        assert_eq!(render_rule(&parsed[2]), "PROCESS-NAME,chrome.exe,DIRECT");
        assert_eq!(render_rule(&parsed[3]), "DOMAIN,quoted.example,REJECT");

        let error = parse_import_text("# ok\nDOMAIN,ok.example,DIRECT\nBAD,a,b\n").unwrap_err();
        assert!(error.contains("第 3 行"), "error: {error}");
        assert!(error.contains("不支持的规则类型"), "error: {error}");

        assert!(parse_import_text("   \n# only comment\n").unwrap().is_empty());
    }

    #[test]
    fn rejects_oversized_import_and_payload_limits() {
        let big = "a".repeat(MAX_IMPORT_BYTES + 1);
        assert!(parse_import_text(&big).unwrap_err().contains("导入内容过大"));
        let long_payload = "a".repeat(MAX_PAYLOAD_CHARS + 1);
        assert!(err(RuleType::DomainKeyword, &long_payload, "DIRECT", false).contains("512"));
    }
}
