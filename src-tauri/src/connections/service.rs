//! 实时连接监控服务（P4-004）。
//!
//! 数据来源与约束：
//! - 活跃连接与累计流量全部来自运行中 Mihomo Controller API `GET /connections`（仅白名单字段，
//!   见 `mihomo::controller::ConnectionEntry`）；
//! - 进程未运行 / 未就绪 / Controller 不可达时不返回任何连接条目，只返回 `running` / `ready=false`
//!   与可读原因；失败后复查一次进程状态，避免核心刚好退出时给出误导性提示；
//! - 所有文本在返回前单行化、脱敏并截断；端口字段解析为 `u16`（非法为 0）；
//!   `start`（RFC3339，含 7 位小数与时区偏移）解析为 Unix 毫秒，解析失败保留原文供展示；
//! - 关闭指定连接只发送 `DELETE /connections/{id}`（实测核心对不存在 / 非法 id 也返回 204），
//!   不会批量关闭其他连接，也不影响核心进程或配置；
//! - 本模块不访问数据库、不写文件；实时连接不进入 SQLite。

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::mihomo::controller::{ConnectionEntry, ConnectionsSnapshot};
use crate::mihomo::process::MihomoProcessManager;
use crate::models::connections::{ConnectionView, ConnectionsState};
use crate::security::redact::{sanitize_log_line, truncate_chars};

/// 单次返回的最大连接条数（超出时在 `message` 中说明，避免超大载荷与界面卡顿）。
pub const MAX_CONNECTIONS: usize = 2000;
/// 单条连接最多保留的链路节点数。
pub const MAX_CHAINS: usize = 8;
/// 关闭连接时允许的连接 ID 最大字符数。
pub const MAX_CONNECTION_ID_CHARS: usize = 128;

const MAX_HOST_CHARS: usize = 253;
const MAX_IP_CHARS: usize = 64;
const MAX_ID_CHARS: usize = 128;
const MAX_NETWORK_CHARS: usize = 16;
const MAX_KIND_CHARS: usize = 32;
const MAX_PROCESS_CHARS: usize = 128;
const MAX_PROCESS_PATH_CHARS: usize = 512;
const MAX_RULE_CHARS: usize = 48;
const MAX_RULE_PAYLOAD_CHARS: usize = 256;
const MAX_CHAIN_CHARS: usize = 128;
const MAX_START_CHARS: usize = 48;

/// 单行化、脱敏并截断文本（制表符转为空格，去掉控制字符）。
fn clean_text(raw: &str, max_chars: usize) -> String {
    let sanitized = sanitize_log_line(raw, &[]);
    let single_line = sanitized.replace('\t', " ");
    truncate_chars(single_line.trim(), max_chars)
}

/// 可空文本：清理后为空返回 None。
fn optional_text(raw: &str, max_chars: usize) -> Option<String> {
    let text = clean_text(raw, max_chars);
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// 端口字段解析：核心返回字符串（或数字被控制器转为字符串），非法 / 越界为 0。
fn parse_port(raw: &str) -> u16 {
    raw.trim().parse::<u16>().unwrap_or(0)
}

/// 把控制器白名单条目投影为界面连接条目。
pub fn connection_view(entry: ConnectionEntry) -> ConnectionView {
    let started_at_text = clean_text(&entry.start, MAX_START_CHARS);
    let started_at_ms = parse_rfc3339_ms(&entry.start);
    let chains = entry
        .chains
        .into_iter()
        .take(MAX_CHAINS)
        .map(|chain| clean_text(&chain, MAX_CHAIN_CHARS))
        .filter(|chain| !chain.is_empty())
        .collect();
    ConnectionView {
        id: clean_text(&entry.id, MAX_ID_CHARS),
        network: clean_text(&entry.network, MAX_NETWORK_CHARS).to_ascii_lowercase(),
        kind: clean_text(&entry.kind, MAX_KIND_CHARS),
        host: clean_text(&entry.host, MAX_HOST_CHARS),
        sniff_host: optional_text(&entry.sniff_host, MAX_HOST_CHARS),
        destination_ip: clean_text(&entry.destination_ip, MAX_IP_CHARS),
        destination_port: parse_port(&entry.destination_port),
        source_ip: clean_text(&entry.source_ip, MAX_IP_CHARS),
        source_port: parse_port(&entry.source_port),
        process: optional_text(&entry.process, MAX_PROCESS_CHARS),
        process_path: optional_text(&entry.process_path, MAX_PROCESS_PATH_CHARS),
        rule: clean_text(&entry.rule, MAX_RULE_CHARS),
        rule_payload: clean_text(&entry.rule_payload, MAX_RULE_PAYLOAD_CHARS),
        chains,
        upload_bytes: entry.upload,
        download_bytes: entry.download,
        started_at_ms,
        started_at_text,
    }
}

/// 构造「不可用」状态：不携带任何连接，只描述运行状态与原因。
fn unavailable_state(manager: &MihomoProcessManager, message: String) -> ConnectionsState {
    ConnectionsState {
        running: manager.status().running,
        ready: false,
        connections: Vec::new(),
        total_upload_bytes: 0,
        total_download_bytes: 0,
        updated_at_ms: now_ms(),
        message: Some(message),
    }
}

/// 将 `GET /connections` 快照转换为界面状态（最多保留 `MAX_CONNECTIONS` 条）。
pub fn build_state(snapshot: ConnectionsSnapshot, updated_at_ms: u64) -> ConnectionsState {
    let total = snapshot.connections.len();
    let connections: Vec<ConnectionView> = snapshot
        .connections
        .into_iter()
        .take(MAX_CONNECTIONS)
        .map(connection_view)
        .collect();
    let message = if total > MAX_CONNECTIONS {
        Some(format!(
            "活跃连接较多，仅显示前 {MAX_CONNECTIONS} 条（当前共 {total} 条）"
        ))
    } else {
        None
    };
    ConnectionsState {
        running: true,
        ready: true,
        connections,
        total_upload_bytes: snapshot.upload_total,
        total_download_bytes: snapshot.download_total,
        updated_at_ms,
        message,
    }
}

/// 查询运行中 Mihomo 的实时连接（`get_connections_state` 命令实现）。
///
/// - 进程未运行：不发起任何 HTTP 请求，返回 `running=false, ready=false` 与原因；
/// - 核心运行但凭据缺失 / Controller 不可达 / 响应异常：返回 `ready=false` 与原因，不带任何连接；
/// - 就绪：返回白名单投影后的活跃连接、累计流量与本次查询时间。
pub async fn get_connections_state(manager: &MihomoProcessManager) -> ConnectionsState {
    if !manager.status().running {
        return unavailable_state(manager, "Mihomo 核心未运行".to_string());
    }
    let client = match crate::mihomo::proxies::resolve_client(manager) {
        Ok(client) => client,
        Err(message) => return unavailable_state(manager, message),
    };
    match client.get_connections().await {
        Ok(snapshot) => {
            let mut state = build_state(snapshot, now_ms());
            state.running = manager.status().running;
            state
        }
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
            unavailable_state(manager, message)
        }
    }
}

/// 校验要关闭的连接 ID：去除首尾空白后非空、不超过 128 字符、不含控制字符或空白。
pub fn validate_connection_id(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Connection("连接 ID 不能为空".to_string()));
    }
    if trimmed.chars().count() > MAX_CONNECTION_ID_CHARS {
        return Err(AppError::Connection(format!(
            "连接 ID 过长（最多 {MAX_CONNECTION_ID_CHARS} 字符）"
        )));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(AppError::Connection(
            "连接 ID 含非法字符（不允许空白或控制字符）".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// 关闭指定活跃连接（`close_connection` 命令实现）。
///
/// 仅发送 `DELETE /connections/{id}`；失败返回可读的 `AppError::Connection`（不含 Secret）。
pub async fn close_connection(manager: &MihomoProcessManager, id: &str) -> AppResult<()> {
    let id = validate_connection_id(id)?;
    if !manager.status().running {
        return Err(AppError::Connection(
            "Mihomo 核心未运行，无法关闭连接".to_string(),
        ));
    }
    let client =
        crate::mihomo::proxies::resolve_client(manager).map_err(AppError::Connection)?;
    client
        .close_connection(&id)
        .await
        .map_err(|err| AppError::Connection(format!("关闭连接失败：{err}")))?;
    Ok(())
}

/// 解析 RFC3339 时间戳（`YYYY-MM-DDTHH:MM:SS(.fraction)?(Z|±HH:MM)`）为 Unix 毫秒。
///
/// 仅接受带时区的完整时间（Mihomo `/connections` 的 `start` 实测形如
/// `2026-12-27T18:37:46.3310061+08:00`）；非法日期、无时区或其它格式返回 `None`。
pub fn parse_rfc3339_ms(raw: &str) -> Option<u64> {
    let text = raw.trim();
    let bytes = text.as_bytes();
    if bytes.len() < 20 {
        return None;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    for (start, end) in [(0, 4), (5, 7), (8, 10), (11, 13), (14, 16), (17, 19)] {
        if !bytes[start..end].iter().all(u8::is_ascii_digit) {
            return None;
        }
    }
    let year: i64 = text[0..4].parse().ok()?;
    let month: u32 = text[5..7].parse().ok()?;
    let day: u32 = text[8..10].parse().ok()?;
    let hour: u32 = text[11..13].parse().ok()?;
    let minute: u32 = text[14..16].parse().ok()?;
    let second: u32 = text[17..19].parse().ok()?;
    if !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    if day == 0 || day > days_in_month(year, month)? {
        return None;
    }

    let mut index = 19;
    let mut millis: u64 = 0;
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == start {
            return None;
        }
        let mut scale = 100u32;
        for ch in text[start..index].chars().take(3) {
            millis += u64::from(ch.to_digit(10)?) * u64::from(scale);
            scale /= 10;
        }
    }
    if index >= bytes.len() {
        return None;
    }
    let offset_secs: i64 = match bytes[index] {
        b'Z' | b'z' => {
            if index + 1 != bytes.len() {
                return None;
            }
            0
        }
        sign @ (b'+' | b'-') => {
            if bytes.len() != index + 6 || bytes[index + 3] != b':' {
                return None;
            }
            if !bytes[index + 1..index + 3]
                .iter()
                .chain(bytes[index + 4..index + 6].iter())
                .all(u8::is_ascii_digit)
            {
                return None;
            }
            let offset_hour: i64 = text[index + 1..index + 3].parse().ok()?;
            let offset_minute: i64 = text[index + 4..index + 6].parse().ok()?;
            if offset_hour > 23 || offset_minute > 59 {
                return None;
            }
            let magnitude = offset_hour * 3600 + offset_minute * 60;
            if sign == b'+' {
                magnitude
            } else {
                -magnitude
            }
        }
        _ => return None,
    };

    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400
        + i64::from(hour) * 3600
        + i64::from(minute) * 60
        + i64::from(second)
        - offset_secs;
    if seconds < 0 {
        return None;
    }
    Some(seconds as u64 * 1000 + millis)
}

/// 公历月份天数（含闰年规则；格里高利历）。
fn days_in_month(year: i64, month: u32) -> Option<u32> {
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap {
                29
            } else {
                28
            }
        }
        _ => return None,
    };
    Some(days)
}

/// 公历日期到 1970-01-01 的天数（Howard Hinnant `days_from_civil` 算法，支持闰年）。
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let year_of_era = y - era * 400;
    let month_prime = if month > 2 {
        i64::from(month) - 3
    } else {
        i64::from(month) + 9
    };
    let day_of_year = (153 * month_prime + 2) / 5 + i64::from(day) - 1;
    let day_of_era =
        year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mihomo::controller::ConnectionEntry;

    fn sample_entry() -> ConnectionEntry {
        ConnectionEntry {
            id: "11111111-2222-3333-4444-555555555555".to_string(),
            network: "TCP".to_string(),
            kind: "HTTP".to_string(),
            host: "slow.test".to_string(),
            sniff_host: String::new(),
            destination_ip: "127.0.0.1".to_string(),
            destination_port: " 19100 ".to_string(),
            source_ip: "127.0.0.1".to_string(),
            source_port: "49683".to_string(),
            process: "curl.exe".to_string(),
            process_path: "C:\\Windows\\System32\\curl.exe".to_string(),
            rule: "Domain".to_string(),
            rule_payload: "slow.test".to_string(),
            chains: vec!["TEST-NODE".to_string(), "PROXY".to_string()],
            upload: 120,
            download: 340,
            start: "2026-12-27T18:37:46.3310061+08:00".to_string(),
        }
    }

    #[test]
    fn parses_rfc3339_timestamps_with_fraction_and_offset() {
        let utc = parse_rfc3339_ms("2026-12-27T10:37:46.331Z").expect("UTC 毫秒");
        let offset = parse_rfc3339_ms("2026-12-27T18:37:46.3310061+08:00").expect("带偏移毫秒");
        assert_eq!(utc, offset, "同一时刻不同时区应解析为相同 Unix 毫秒");
        assert_eq!(utc, 1_798_367_866_331);
        assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_ms("2026-12-27T18:37:46+08:00"),
            parse_rfc3339_ms("2026-12-27T10:37:46Z")
        );
        // 小数超过 3 位仅保留毫秒精度
        assert_eq!(
            parse_rfc3339_ms("2026-12-27T10:37:46.9Z"),
            Some(1_798_367_866_900)
        );
        // 负时区偏移（-05:30 应加 5 小时 30 分）
        assert_eq!(
            parse_rfc3339_ms("2026-12-27T05:07:46Z"),
            parse_rfc3339_ms("2026-12-27T05:07:46+00:00")
        );
        assert_eq!(
            parse_rfc3339_ms("2026-12-27T05:07:46Z"),
            parse_rfc3339_ms("2026-12-27T00:37:46-04:30")
        );

        // 闰年 2024-02-29 合法；2023-02-29 / 2026-13-01 / 非法时间 / 缺少时区 / 垃圾文本均拒绝
        assert!(parse_rfc3339_ms("2024-02-29T12:00:00Z").is_some());
        assert!(parse_rfc3339_ms("2023-02-29T12:00:00Z").is_none());
        assert!(parse_rfc3339_ms("2026-13-01T12:00:00Z").is_none());
        assert!(parse_rfc3339_ms("2026-12-27T24:00:00Z").is_none());
        assert!(parse_rfc3339_ms("2026-12-27T10:37:46").is_none());
        assert!(parse_rfc3339_ms("2026-12-27T10:37:46.123").is_none());
        assert!(parse_rfc3339_ms("2026-12-27T10:37:46+0800").is_none());
        assert!(parse_rfc3339_ms("2026-12-27T10:37:46+08:00extra").is_none());
        assert!(parse_rfc3339_ms("2026-12-27T10:37:46.Z").is_none());
        assert!(parse_rfc3339_ms("not-a-date-at-all!!").is_none());
        assert!(parse_rfc3339_ms("2026-12-27 10:37:46Z").is_none());
        assert!(parse_rfc3339_ms("2026-12-27T10:37:46.123中文").is_none());
        assert!(parse_rfc3339_ms("").is_none());
    }

    #[test]
    fn connection_view_sanitizes_truncates_and_normalizes_fields() {
        let mut entry = sample_entry();
        entry.host = "evil.test\r\nInjected\tLine".to_string();
        entry.sniff_host = "  \r\n ".to_string();
        entry.process = "\t ".to_string();
        entry.process_path = format!("C:\\Program Files\\{}\nnext", "a".repeat(600));
        entry.source_port = "not-a-port".to_string();
        entry.destination_port = "70000".to_string();
        entry.chains = (0..12)
            .map(|index| {
                if index == 3 {
                    "  ".to_string()
                } else {
                    format!("chain-{index}")
                }
            })
            .collect();
        entry.rule_payload = "x".repeat(400);
        entry.start = format!("2026-12-27T10:37:46Z {}", "y".repeat(200));

        let view = connection_view(entry);
        assert_eq!(view.id, "11111111-2222-3333-4444-555555555555");
        assert_eq!(view.network, "tcp", "网络类型应小写");
        assert_eq!(view.kind, "HTTP");
        assert_eq!(view.host, "evil.testInjected Line", "控制字符应移除且不引入换行");
        assert!(!view.host.contains('\n') && !view.host.contains('\r'));
        assert_eq!(view.sniff_host, None);
        assert_eq!(view.process, None);
        let process_path = view.process_path.expect("路径应保留并截断");
        assert!(process_path.chars().count() <= MAX_PROCESS_PATH_CHARS + 1);
        assert!(!process_path.contains('\n'));
        assert_eq!(view.source_port, 0, "非法端口解析为 0");
        assert_eq!(view.destination_port, 0, "越界端口解析为 0");
        assert_eq!(
            view.chains,
            vec!["chain-0", "chain-1", "chain-2", "chain-4", "chain-5", "chain-6", "chain-7"],
            "链路先截取前 8 项再过滤空白项"
        );
        assert!(view.rule_payload.chars().count() <= MAX_RULE_PAYLOAD_CHARS + 1);
        assert_eq!(view.started_at_ms, None, "原文含多余文本应解析失败");
        assert!(view.started_at_text.chars().count() <= MAX_START_CHARS + 1);
        assert_eq!(view.upload_bytes, 120);
        assert_eq!(view.download_bytes, 340);

        // 正常条目
        let normal = connection_view(sample_entry());
        assert_eq!(normal.destination_port, 19100, "端口字符串应去空白解析");
        assert_eq!(normal.source_port, 49683);
        assert_eq!(normal.process.as_deref(), Some("curl.exe"));
        assert_eq!(normal.process_path.as_deref(), Some("C:\\Windows\\System32\\curl.exe"));
        assert_eq!(normal.sniff_host, None);
        assert_eq!(normal.chains, vec!["TEST-NODE", "PROXY"]);
        assert_eq!(normal.started_at_ms, Some(1_798_367_866_331));
        assert_eq!(normal.started_at_text, "2026-12-27T18:37:46.3310061+08:00");

        // IPv6 目标与嗅探域名
        let mut ipv6 = sample_entry();
        ipv6.host = String::new();
        ipv6.sniff_host = "sniffed.example.test".to_string();
        ipv6.destination_ip = "2001:db8::1".to_string();
        ipv6.chains = vec!["DIRECT".to_string()];
        ipv6.start = String::new();
        let view = connection_view(ipv6);
        assert_eq!(view.host, "");
        assert_eq!(view.sniff_host.as_deref(), Some("sniffed.example.test"));
        assert_eq!(view.destination_ip, "2001:db8::1");
        assert_eq!(view.chains, vec!["DIRECT"]);
        assert_eq!(view.started_at_ms, None);
        assert_eq!(view.started_at_text, "");
    }

    #[test]
    fn build_state_caps_connections_and_reports_truncation() {
        let snapshot = ConnectionsSnapshot {
            upload_total: 500,
            download_total: 900,
            connections: (0..(MAX_CONNECTIONS + 2))
                .map(|index| {
                    let mut entry = sample_entry();
                    entry.id = format!("id-{index}");
                    entry
                })
                .collect(),
        };
        let state = build_state(snapshot, 123);
        assert!(state.running && state.ready);
        assert_eq!(state.connections.len(), MAX_CONNECTIONS);
        assert_eq!(state.total_upload_bytes, 500);
        assert_eq!(state.total_download_bytes, 900);
        assert_eq!(state.updated_at_ms, 123);
        let message = state.message.expect("超限时应有说明");
        assert!(message.contains("2000"), "{message}");
        assert!(message.contains(&(MAX_CONNECTIONS + 2).to_string()), "{message}");

        let small = build_state(
            ConnectionsSnapshot {
                upload_total: 0,
                download_total: 0,
                connections: vec![sample_entry()],
            },
            456,
        );
        assert_eq!(small.connections.len(), 1);
        assert!(small.message.is_none());
    }

    #[test]
    fn validate_connection_id_accepts_uuid_and_rejects_bad_input() {
        let uuid = "11111111-2222-3333-4444-555555555555";
        assert_eq!(validate_connection_id(uuid).unwrap(), uuid);
        assert_eq!(
            validate_connection_id("  trimmed-id  ").unwrap(),
            "trimmed-id"
        );

        for raw in ["", "   "] {
            let err = validate_connection_id(raw).expect_err("空 ID 应拒绝").to_string();
            assert!(err.contains("不能为空"), "{raw:?} → {err}");
        }
        for raw in ["bad\nid", "bad\tid", "bad id", "bad\r\nmid"] {
            let err = validate_connection_id(raw).expect_err("含空白字符应拒绝").to_string();
            assert!(err.contains("非法字符"), "{raw:?} → {err}");
        }

        let too_long = "a".repeat(MAX_CONNECTION_ID_CHARS + 1);
        let err = validate_connection_id(&too_long).expect_err("超长应拒绝").to_string();
        assert!(err.contains("过长"), "{err}");
        let at_limit = "a".repeat(MAX_CONNECTION_ID_CHARS);
        assert!(validate_connection_id(&at_limit).is_ok());
    }

    #[tokio::test]
    async fn unavailable_state_and_close_fail_cleanly_without_running_core() {
        let manager = MihomoProcessManager::new();
        let state = get_connections_state(&manager).await;
        assert!(!state.running);
        assert!(!state.ready);
        assert!(state.connections.is_empty());
        assert_eq!(state.total_upload_bytes, 0);
        assert_eq!(state.total_download_bytes, 0);
        let message = state.message.clone().expect("应说明未运行");
        assert!(message.contains("未运行"), "{message}");

        let err = close_connection(&manager, "11111111-2222-3333-4444-555555555555")
            .await
            .expect_err("核心未运行时应失败");
        assert!(err.to_string().contains("未运行"), "{err}");
        assert!(matches!(err, AppError::Connection(_)), "{err:?}");

        let invalid = close_connection(&manager, "  ").await.expect_err("空 ID 应失败");
        assert!(invalid.to_string().contains("不能为空"), "{invalid}");
    }
}
