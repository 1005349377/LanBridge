//! 日志脱敏与清理（在 Rust 侧统一完成，再进入内存缓冲、落盘或 IPC）。
//!
//! 规则（见 PROJECT_SPEC.md 第 4.7 / 11 节）：
//! - 去除 ANSI 转义序列（CSI / OSC）与控制字符，仅保留普通文本与制表符；
//! - 精确替换调用方提供的已知秘密（如 Controller Secret，长度 >= 4）；
//! - 脱敏 URL 中的用户信息：`scheme://user:pass@host` → `scheme://***@host`；
//! - 脱敏敏感键值：`token` / `secret` / `password` / `api_key` / `authorization` 等，
//!   覆盖 `key=value`、`key: value`、`key: "value"`、JSON `"key":"value"` 以及 URL 查询参数；
//! - 脱敏 `Authorization: Bearer <token>`（保留方案名）与独立的 `Bearer <token>`；
//! - 单行截断到 [`MAX_LOG_LINE_CHARS`] 个字符，避免超长行占用内存/日志文件。

/// 单行日志最大字符数（超出截断并追加省略号）
pub const MAX_LOG_LINE_CHARS: usize = 2000;

/// 已知秘密参与精确替换的最小长度，过短的字符串可能误伤正常日志
const MIN_KNOWN_SECRET_LEN: usize = 4;

/// 敏感键（去除 `_` / `-` 并转小写后比较）
const SENSITIVE_KEYS: &[&str] = &[
    "token",
    "accesstoken",
    "refreshtoken",
    "idtoken",
    "authtoken",
    "auth",
    "proxyauth",
    "authorization",
    "proxyauthorization",
    "key",
    "apikey",
    "secret",
    "clientsecret",
    "appsecret",
    "password",
    "passwd",
    "pwd",
    "pass",
    "sign",
    "signature",
    "credential",
    "credentials",
    "session",
    "sessionid",
    "cookie",
    "setcookie",
];

/// 携带认证方案前缀的键（值可能形如 `Bearer xxx` / `Basic xxx`）
const AUTH_KEYS: &[&str] = &["auth", "proxyauth", "authorization", "proxyauthorization"];

/// 认证方案名（小写）
const AUTH_SCHEMES: &[&str] = &["bearer", "basic", "token", "digest", "negotiate"];

/// 对单行日志进行完整脱敏与清理，返回可安全写入缓冲、落盘与展示的文本。
pub fn sanitize_log_line(raw: &str, known_secrets: &[&str]) -> String {
    let mut line = strip_ansi(raw);
    line = line.trim_end().to_string();

    for secret in known_secrets {
        let secret = secret.trim();
        if secret.len() >= MIN_KNOWN_SECRET_LEN && line.contains(secret) {
            line = line.replace(secret, "***");
        }
    }

    let redacted = redact_sensitive(&line);
    truncate_chars(&redacted, MAX_LOG_LINE_CHARS)
}

/// 去除 ANSI 转义序列（CSI / OSC）与多余控制字符，保留普通文本与制表符。
fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    // CSI：参数字节 0x30-0x3F、中间字节 0x20-0x2F，最终字节 0x40-0x7E
                    for next in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // OSC：以 BEL 或 ESC \ 结束
                    while let Some(next) = chars.next() {
                        if next == '\u{07}' {
                            break;
                        }
                        if next == '\u{1b}' {
                            if chars.peek() == Some(&'\\') {
                                chars.next();
                            }
                            break;
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        if ch.is_control() && ch != '\t' {
            continue;
        }
        output.push(ch);
    }
    output
}

/// 对单个 URL 做脱敏，用于 `source_url` 展示字段与错误信息：
/// - `scheme://user:pass@host` → `scheme://***@host`；
/// - 敏感查询参数 / fragment 参数（`token` / `password` / `key` 等，复用日志脱敏键集合）的值替换为 `***`；
/// - 其余部分（scheme、主机、端口、路径、非敏感参数、fragment 其余文本）保持原样；
/// - 非 URL 文本按普通敏感键值规则脱敏。
///
/// 完整 URL 仅通过 DPAPI 密文保存与取回，本函数只用于可展示的脱敏副本。
pub fn sanitize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return truncate_chars(&redact_sensitive(trimmed), MAX_LOG_LINE_CHARS);
    };
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    {
        return truncate_chars(&redact_sensitive(trimmed), MAX_LOG_LINE_CHARS);
    }

    // authority 到第一个 '/'、'?' 或 '#' 为止
    let auth_end = rest
        .find(|ch: char| matches!(ch, '/' | '?' | '#'))
        .unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let tail = &rest[auth_end..];

    let mut out = String::with_capacity(trimmed.len());
    out.push_str(scheme);
    out.push_str("://");
    match authority.rfind('@') {
        Some(at) => {
            out.push_str("***");
            out.push_str(&authority[at..]);
        }
        None => out.push_str(authority),
    }

    let (before_fragment, fragment) = match tail.split_once('#') {
        Some((left, frag)) => (left, Some(frag)),
        None => (tail, None),
    };
    let (path, query) = match before_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (before_fragment, None),
    };
    out.push_str(path);
    if let Some(query) = query {
        out.push('?');
        out.push_str(&redact_url_params(query));
    }
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(&redact_url_params(fragment));
    }
    truncate_chars(&out, MAX_LOG_LINE_CHARS)
}

/// 脱敏 `key=value&key2=value2`（或 fragment 中的同类参数）里的敏感值。
fn redact_url_params(params: &str) -> String {
    params
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, _)) if key_is_sensitive(key) => format!("{key}=***"),
            _ => pair.to_string(),
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn key_is_sensitive(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(|ch| *ch != '_' && *ch != '-')
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    is_sensitive_key(&normalized)
}

/// 按字符数截断（超出时追加省略号）。
pub fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn is_key_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
}

/// 可以出现在敏感键之前的字符（保证不会把普通单词的中间部分误判为键）。
fn is_boundary(ch: char) -> bool {
    matches!(
        ch,
        '?' | '&'
            | ';'
            | ','
            | ':'
            | '='
            | '('
            | '['
            | '{'
            | '<'
            | '>'
            | '|'
            | '"'
            | '\''
            | ' '
            | '\t'
            // 中文全角标点后紧跟敏感键（如「失败：token=...」「错误，password: ...」）也视为边界
            | '：'
            | '；'
            | '，'
            | '。'
            | '、'
            | '（'
            | '）'
            | '【'
            | '】'
            | '「'
            | '」'
            | '『'
            | '』'
            | '“'
            | '”'
            | '‘'
            | '’'
    )
}

/// URL authority 的结束字符。
fn is_authority_end(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '/' | '?' | '#' | '"' | '\'' | ')' | ']' | '}' | ',' | ';' | '<' | '>'
        )
}

/// 未加引号的键值 / 令牌的结束字符。
fn is_value_delimiter(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '"' | '\''
                | '&'
                | ','
                | ';'
                | ')'
                | ']'
                | '}'
                | '<'
                | '>'
                // 中文全角标点作为值结束符，避免脱敏吞掉后续说明文本
                | '，'
                | '；'
                | '。'
                | '、'
                | '：'
                | '）'
                | '】'
                | '」'
                | '』'
                | '”'
                | '’'
        )
}

fn normalize_key(key: &[char]) -> String {
    key.iter()
        .filter(|ch| **ch != '_' && **ch != '-')
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

fn is_sensitive_key(normalized: &str) -> bool {
    SENSITIVE_KEYS.contains(&normalized)
}

fn is_auth_key(normalized: &str) -> bool {
    AUTH_KEYS.contains(&normalized)
}

/// 对已去除控制字符的文本执行结构化脱敏（URL 用户信息、敏感键值、Bearer 令牌）。
fn redact_sensitive(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < n {
        // URL：scheme://user:pass@host → scheme://***@host
        if chars[i] == ':' && i + 2 < n && chars[i + 1] == '/' && chars[i + 2] == '/' {
            out.push_str("://");
            let auth_start = i + 3;
            let mut end = auth_start;
            while end < n && !is_authority_end(chars[end]) {
                end += 1;
            }
            let authority = &chars[auth_start..end];
            match authority.iter().rposition(|ch| *ch == '@') {
                Some(at) if at > 0 => {
                    out.push_str("***");
                    for ch in &chars[auth_start + at..end] {
                        out.push(*ch);
                    }
                }
                _ => {
                    for ch in authority {
                        out.push(*ch);
                    }
                }
            }
            i = end;
            continue;
        }

        if i == 0 || is_boundary(chars[i - 1]) {
            if let Some((end, replacement)) = try_redact_kv(&chars, i) {
                out.push_str(&replacement);
                i = end;
                continue;
            }
            if let Some((end, replacement)) = try_redact_bearer(&chars, i) {
                out.push_str(&replacement);
                i = end;
                continue;
            }
        }

        out.push(chars[i]);
        i += 1;
    }

    out
}

/// 尝试在 `start` 处解析敏感键值并返回 `(结束下标, 替换文本)`。
///
/// 支持：
/// - `token=abc` / `password: abc` / `secret = abc`
/// - `password="abc"` / `"password":"abc"`（保留原有引号与空白）
/// - `Authorization: Bearer abc` / `proxy-authorization: Basic abc`（保留方案名）
/// - URL 查询参数 `?access_token=abc&next=1`（值在 `&` 处结束）
fn try_redact_kv(chars: &[char], start: usize) -> Option<(usize, String)> {
    let n = chars.len();
    let mut i = start;
    let has_open_quote = chars.get(i) == Some(&'"');
    if has_open_quote {
        i += 1;
    }

    let key_start = i;
    while i < n && is_key_char(chars[i]) {
        i += 1;
    }
    if i == key_start {
        return None;
    }
    let normalized = normalize_key(&chars[key_start..i]);
    if !is_sensitive_key(&normalized) {
        return None;
    }

    let mut j = i;
    if has_open_quote {
        if chars.get(j) != Some(&'"') {
            return None;
        }
        j += 1;
    }
    while j < n && chars[j] == ' ' {
        j += 1;
    }
    match chars.get(j) {
        Some('=') | Some(':') => j += 1,
        _ => return None,
    }
    while j < n && chars[j] == ' ' {
        j += 1;
    }

    let value_start = j;
    if value_start >= n {
        return None;
    }
    let prefix: String = chars[start..value_start].iter().collect();

    // 引号包裹的值：保留引号，仅替换内部内容
    if let Some(&quote) = chars
        .get(value_start)
        .filter(|ch| **ch == '"' || **ch == '\'')
    {
        let mut k = value_start + 1;
        while k < n && chars[k] != quote {
            k += 1;
        }
        if k >= n {
            // 引号未闭合：保守替换到行尾
            return Some((n, format!("{prefix}{quote}***")));
        }
        return Some((k + 1, format!("{prefix}{quote}***{quote}")));
    }

    // 认证类键：可能带 "Bearer xxx" / "Basic xxx" 方案前缀
    if is_auth_key(&normalized) {
        let scheme_end = {
            let mut k = value_start;
            while k < n && chars[k].is_ascii_alphabetic() {
                k += 1;
            }
            k
        };
        let scheme: String = chars[value_start..scheme_end]
            .iter()
            .map(|ch| ch.to_ascii_lowercase())
            .collect();
        if AUTH_SCHEMES.contains(&scheme.as_str()) {
            let mut k = scheme_end;
            while k < n && chars[k] == ' ' {
                k += 1;
            }
            let token_start = k;
            while k < n && !is_value_delimiter(chars[k]) {
                k += 1;
            }
            if k > token_start {
                let scheme_and_ws: String = chars[value_start..token_start].iter().collect();
                return Some((k, format!("{prefix}{scheme_and_ws}***")));
            }
        }
    }

    let mut end = value_start;
    while end < n && !is_value_delimiter(chars[end]) {
        end += 1;
    }
    if end == value_start {
        return None;
    }
    Some((end, format!("{prefix}***")))
}

/// 尝试匹配独立的 `Bearer <token>` 形式（键值形式由 [`try_redact_kv`] 处理）。
fn try_redact_bearer(chars: &[char], start: usize) -> Option<(usize, String)> {
    let n = chars.len();
    if start + 6 > n {
        return None;
    }
    let word: String = chars[start..start + 6].iter().collect();
    if !word.eq_ignore_ascii_case("bearer") {
        return None;
    }
    if !chars
        .get(start + 6)
        .map(|ch| ch.is_whitespace())
        .unwrap_or(false)
    {
        return None;
    }
    let mut k = start + 6;
    while k < n && chars[k].is_whitespace() {
        k += 1;
    }
    let token_start = k;
    while k < n && !is_value_delimiter(chars[k]) {
        k += 1;
    }
    if k == token_start {
        return None;
    }
    let mut replacement = word;
    replacement.extend(chars[start + 6..token_start].iter());
    replacement.push_str("***");
    Some((k, replacement))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_ansi_and_known_secret() {
        let secret = "0123456789abcdef0123456789abcdef";
        let raw = format!("\u{1b}[32mtime=2026-12-22 level=info secret={secret}\u{1b}[0m\r\n");
        let clean = sanitize_log_line(&raw, &[secret]);
        assert_eq!(clean, "time=2026-12-22 level=info secret=***");
        assert!(!clean.contains('\u{1b}'));
        assert!(!clean.contains(secret));
    }

    #[test]
    fn redacts_url_credentials_and_query_parameters() {
        let line = "GET https://alice:s3cret@example.com/sub?token=abc123&name=ok&password=p%40ss&api_key=k1 HTTP/1.1";
        let clean = sanitize_log_line(line, &[]);
        assert_eq!(
            clean,
            "GET https://***@example.com/sub?token=***&name=ok&password=***&api_key=*** HTTP/1.1"
        );
        assert!(!clean.contains("s3cret"));
        assert!(!clean.contains("abc123"));
        assert!(!clean.contains("p%40ss"));
        assert!(!clean.contains("k1"));
        assert!(clean.contains("name=ok"), "非敏感参数应保留: {clean}");
    }

    #[test]
    fn redacts_authorization_headers_and_bearer_tokens() {
        let line = "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig next=1";
        let clean = sanitize_log_line(line, &[]);
        assert_eq!(clean, "Authorization: Bearer *** next=1");

        let basic = "proxy-authorization: Basic dXNlcjpwYXNz";
        assert_eq!(
            sanitize_log_line(basic, &[]),
            "proxy-authorization: Basic ***"
        );

        let standalone = "raw header Bearer abc.def-ghi sent";
        assert_eq!(
            sanitize_log_line(standalone, &[]),
            "raw header Bearer *** sent"
        );
    }

    #[test]
    fn redacts_key_value_and_json_forms() {
        assert_eq!(
            sanitize_log_line("password: \"hunter 2\" user=bob", &[]),
            "password: \"***\" user=bob"
        );
        assert_eq!(
            sanitize_log_line("secret = abc123, next=ok", &[]),
            "secret = ***, next=ok"
        );
        assert_eq!(
            sanitize_log_line("{\"user\":\"bob\",\"password\":\"p@ss\",\"ok\":true}", &[]),
            "{\"user\":\"bob\",\"password\":\"***\",\"ok\":true}"
        );
        assert_eq!(
            sanitize_log_line("access-token=xyz; session_id=abc", &[]),
            "access-token=***; session_id=***"
        );
    }

    #[test]
    fn redacts_sensitive_keys_after_fullwidth_punctuation() {
        assert_eq!(
            sanitize_log_line("写入错误：token=abc123 next=ok", &[]),
            "写入错误：token=*** next=ok"
        );
        assert_eq!(
            sanitize_log_line("失败：「password: hunter2」", &[]),
            "失败：「password: ***」"
        );
        assert_eq!(
            sanitize_log_line("请求失败，api_key=zzz；重试中", &[]),
            "请求失败，api_key=***；重试中"
        );
    }

    #[test]
    fn keeps_normal_core_log_lines_intact() {
        let samples = [
            "time=\"2026-12-23T00:00:00.000000000+08:00\" level=info msg=\"Start initial configuration in progress\"",
            "time=\"2026-12-23T00:00:00.000000000+08:00\" level=info msg=\"RESTful API listening at: 127.0.0.1:9090\"",
            "dial tcp 1.2.3.4:443: connect: connection refused",
            "level=warning msg=\"Proxy provider is not loaded\" mathematical=1",
        ];
        for sample in samples {
            assert_eq!(sanitize_log_line(sample, &[]), sample, "正常日志被改写: {sample}");
        }
    }

    #[test]
    fn ignores_unknown_or_very_short_secrets() {
        let clean = sanitize_log_line("hello a world", &["a", "not-present"]);
        assert_eq!(clean, "hello a world");
    }

    #[test]
    fn truncates_overlong_lines() {
        let raw = "x".repeat(MAX_LOG_LINE_CHARS + 50);
        let clean = sanitize_log_line(&raw, &[]);
        assert_eq!(clean.chars().count(), MAX_LOG_LINE_CHARS + 1);
        assert!(clean.ends_with('…'));
    }

    #[test]
    fn sanitize_url_redacts_token_query_parameters() {
        let clean = sanitize_url(
            "  https://sub.example.com/api/v1/client/subscribe?token=abc123&flag=1&access_token=zzz  ",
        );
        assert_eq!(
            clean,
            "https://sub.example.com/api/v1/client/subscribe?token=***&flag=1&access_token=***"
        );
        assert!(!clean.contains("abc123"));
        assert!(!clean.contains("zzz"));
    }

    #[test]
    fn sanitize_url_redacts_userinfo_and_fragment() {
        assert_eq!(
            sanitize_url("https://alice:s3cret@example.com:8443/sub?name=ok#access_token=zz9"),
            "https://***@example.com:8443/sub?name=ok#access_token=***"
        );
    }

    #[test]
    fn sanitize_url_keeps_plain_urls_intact() {
        for url in [
            "https://example.com/sub/abc123",
            "http://127.0.0.1:8080/config.yaml",
            "https://example.com/sub?name=ok&group=default",
        ] {
            assert_eq!(sanitize_url(url), url, "普通 URL 不应被改写: {url}");
        }
    }

    #[test]
    fn sanitize_url_handles_non_url_text() {
        assert_eq!(sanitize_url("plain text token=abc"), "plain text token=***");
        assert_eq!(sanitize_url("   "), "");
    }
}
