//! DNS 与 Fake-IP 覆写模型（P3-002）。
//!
//! - 设置保存在 `custom/override.yaml` 的 `dns` 段（与规则 `rules` 段共用覆写层，互不覆盖）；
//! - `DnsState` 为 `get_dns_state` 与保存 / 关闭命令的返回视图（不含 Secret 或配置原文）；
//! - 未配置覆写时表单展示标准默认值，由前端明确提示「未启用覆写」，不表示当前生效配置。

use serde::{Deserialize, Serialize};

/// `nameserver-policy` 的单条策略：域名模式 → DNS 服务器列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsPolicyEntry {
    pub domain: String,
    pub servers: Vec<String>,
}

/// DNS 覆写表单 / `override.yaml` `dns` 段（已知字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsSettings {
    /// `fake-ip` / `redir-host` / `normal`
    pub enhanced_mode: String,
    /// 仅允许回环监听 `127.0.0.1:<port>`
    pub listen: String,
    pub ipv6: bool,
    pub default_nameserver: Vec<String>,
    pub nameserver: Vec<String>,
    pub fallback: Vec<String>,
    pub fake_ip_range: String,
    pub fake_ip_filter: Vec<String>,
    pub nameserver_policy: Vec<DnsPolicyEntry>,
}

impl Default for DnsSettings {
    /// 表单默认值（标准 Mihomo 默认语义，不代表已生效；`nameserver` 为空需用户填写）。
    fn default() -> Self {
        Self {
            enhanced_mode: "fake-ip".to_string(),
            listen: "127.0.0.1:1053".to_string(),
            ipv6: false,
            default_nameserver: Vec::new(),
            nameserver: Vec::new(),
            fallback: Vec::new(),
            fake_ip_range: "198.18.0.1/16".to_string(),
            fake_ip_filter: Vec::new(),
            nameserver_policy: Vec::new(),
        }
    }
}

/// `get_dns_state` 返回值：当前 DNS 覆写状态与来源。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsState {
    /// `override.yaml` 是否启用了 `dns` 覆写段
    pub override_enabled: bool,
    /// 当前覆写设置（未启用覆写时为默认表单值）
    pub settings: DnsSettings,
    /// 当前启用配置名称；无启用配置时为 None
    pub active_profile_name: Option<String>,
    /// 当前启用配置的订阅原文是否自带 `dns` 键（关闭覆写后将使用它或内核默认）
    pub subscription_dns_present: bool,
    /// 核心进程当前是否存活
    pub core_running: bool,
    /// 核心运行中且当前运行配置尚未加载最新设置：需要重启核心
    pub restart_required: bool,
    pub updated_at_ms: u64,
}

/// 保存 / 关闭 DNS 覆写后的返回结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsSaveResult {
    pub state: DnsState,
    /// 本次操作是否替换了 `mihomo/config.yaml`
    pub runtime_config_changed: bool,
    /// 运行配置已变更且核心正在运行：需要重启核心后生效
    pub restart_required: bool,
}

/* ------------------------------ DNS 诊断（P4-003） ------------------------------ */

/// DNS 诊断的执行方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DnsDiagSource {
    /// 经运行中的主核心（Controller `/dns/query`）
    RunningCore,
    /// 经独立临时诊断核心（主核心未运行时以当前保存配置启动）
    TempCore,
}

/// 单条 DNS 答案（由核心 `/dns/query` 的 `Answer[]` 解析，数据已截断）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsAnswerRecord {
    pub name: String,
    /// 记录类型文本（A / AAAA / CNAME / TXT / MX / NS / SOA / … / TYPE<code>）
    pub record_type: String,
    pub ttl: Option<u32>,
    pub data: String,
}

/// 命中的 `nameserver-policy` 条目（模式与服务器列表）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsPolicyHit {
    pub pattern: String,
    pub servers: Vec<String>,
}

/// Fake-IP 判定与经核心 DNS 监听的实测结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsFakeIpInfo {
    /// 生效增强模式是否为 `fake-ip`
    pub mode_enabled: bool,
    /// 本次查询（A 记录且未命中 `fake-ip-filter`）是否会被 Fake-IP 接管
    pub applies_to_query: bool,
    /// 生效的 Fake-IP 网段（默认 `198.18.0.1/16`）
    pub range: String,
    /// 命中的 `fake-ip-filter` 模式
    pub filter_pattern: Option<String>,
    /// 经核心 DNS 监听 A 查询实测得到的首个 A 地址
    pub observed_ip: Option<String>,
    /// 实测地址是否落在 Fake-IP 网段内
    pub observed_in_range: bool,
    /// 是否实际执行了监听探测
    pub probe_checked: bool,
    /// 未实测 / 实测失败原因（可读，不含敏感信息）
    pub probe_error: Option<String>,
    /// 人类可读的判定说明
    pub note: String,
}

/// 本次诊断所依据的配置上下文快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsDiagnosisContext {
    pub source: DnsDiagSource,
    /// 诊断时的 `override.yaml` 是否启用了 `dns` 覆写
    pub override_enabled: bool,
    /// 生效的 DNS 增强模式（未配置 dns 段时为「未配置」）
    pub enhanced_mode: String,
    /// 生效（或临时诊断核心实际使用）的回环 DNS 监听地址
    pub listen: Option<String>,
    pub fake_ip_range: String,
    pub core_running: bool,
    /// 核心运行中且尚未加载最新保存的 DNS 设置（诊断基于运行配置）
    pub restart_required: bool,
    /// 执行方式与配置上下文说明
    pub note: String,
}

/// DNS 诊断结果（`diagnose_dns` 返回值；不含 Secret、凭据或完整配置）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsDiagnosisReport {
    pub domain: String,
    pub record_type: String,
    /// 查询成功（DNS Status = 0 且至少返回 1 条答案）
    pub ok: bool,
    pub checked_at_ms: u64,
    /// 诊断总耗时（含临时诊断核心启动，毫秒）
    pub duration_ms: u64,
    /// 核心 DNS 查询耗时（毫秒；未执行查询时为 None）
    pub query_latency_ms: Option<u64>,
    /// `/dns/query` 返回的 DNS 状态码（0 = NOERROR；未获得响应时为 None）
    pub dns_status: Option<i64>,
    /// DNS 状态码可读文本（NOERROR / NXDOMAIN / SERVFAIL / 查询失败…）
    pub dns_status_text: String,
    pub answers: Vec<DnsAnswerRecord>,
    /// 命中的 `nameserver-policy` 条目（无命中 / 无法静态匹配时为 None）
    pub matched_policy: Option<DnsPolicyHit>,
    /// 命中策略说明（未命中 / 存在无法静态匹配的模式等）
    pub policy_note: String,
    pub fake_ip: DnsFakeIpInfo,
    pub context: DnsDiagnosisContext,
    /// 失败原因（成功时为 None）
    pub error: Option<String>,
    /// 人类可读的一句话结论（供界面 / 诊断导出使用）
    pub summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_serialize_camel_case_and_round_trip() {
        let mut settings = DnsSettings::default();
        settings.nameserver = vec!["127.0.0.1:15353".to_string()];
        settings.nameserver_policy = vec![DnsPolicyEntry {
            domain: "+.example.com".to_string(),
            servers: vec!["127.0.0.1:15354".to_string()],
        }];
        let value = serde_json::to_value(&settings).unwrap();
        let obj = value.as_object().unwrap();
        for key in [
            "enhancedMode",
            "listen",
            "ipv6",
            "defaultNameserver",
            "nameserver",
            "fallback",
            "fakeIpRange",
            "fakeIpFilter",
            "nameserverPolicy",
        ] {
            assert!(obj.contains_key(key), "缺少字段 {key}");
        }
        assert_eq!(obj["nameserverPolicy"][0]["domain"], "+.example.com");
        assert_eq!(obj["nameserverPolicy"][0]["servers"][0], "127.0.0.1:15354");

        let back: DnsSettings = serde_json::from_value(value).unwrap();
        assert_eq!(back, settings);
    }

    #[test]
    fn diagnosis_report_serializes_camel_case_fields() {
        let report = DnsDiagnosisReport {
            domain: "www.example.test".to_string(),
            record_type: "A".to_string(),
            ok: true,
            checked_at_ms: 1_700_000_000_000,
            duration_ms: 120,
            query_latency_ms: Some(15),
            dns_status: Some(0),
            dns_status_text: "NOERROR".to_string(),
            answers: vec![DnsAnswerRecord {
                name: "www.example.test.".to_string(),
                record_type: "A".to_string(),
                ttl: Some(30),
                data: "10.0.0.1".to_string(),
            }],
            matched_policy: Some(DnsPolicyHit {
                pattern: "+.example.test".to_string(),
                servers: vec!["127.0.0.1:15354".to_string()],
            }),
            policy_note: "命中 nameserver-policy：+.example.test".to_string(),
            fake_ip: DnsFakeIpInfo {
                mode_enabled: true,
                applies_to_query: true,
                range: "198.18.0.1/16".to_string(),
                filter_pattern: None,
                observed_ip: Some("198.18.0.4".to_string()),
                observed_in_range: true,
                probe_checked: true,
                probe_error: None,
                note: "Fake-IP 模式".to_string(),
            },
            context: DnsDiagnosisContext {
                source: DnsDiagSource::TempCore,
                override_enabled: true,
                enhanced_mode: "fake-ip".to_string(),
                listen: Some("127.0.0.1:10539".to_string()),
                fake_ip_range: "198.18.0.1/16".to_string(),
                core_running: false,
                restart_required: false,
                note: "主核心未运行".to_string(),
            },
            error: None,
            summary: "解析成功".to_string(),
        };
        let value = serde_json::to_value(&report).unwrap();
        let obj = value.as_object().unwrap();
        for key in [
            "domain",
            "recordType",
            "ok",
            "checkedAtMs",
            "durationMs",
            "queryLatencyMs",
            "dnsStatus",
            "dnsStatusText",
            "answers",
            "matchedPolicy",
            "policyNote",
            "fakeIp",
            "context",
            "error",
            "summary",
        ] {
            assert!(obj.contains_key(key), "缺少字段 {key}");
        }
        assert_eq!(obj["context"]["source"], "tempCore");
        assert_eq!(obj["matchedPolicy"]["pattern"], "+.example.test");
        for key in [
            "modeEnabled",
            "appliesToQuery",
            "range",
            "filterPattern",
            "observedIp",
            "observedInRange",
            "probeChecked",
            "probeError",
            "note",
        ] {
            assert!(
                obj["fakeIp"].as_object().unwrap().contains_key(key),
                "fakeIp 缺少字段 {key}"
            );
        }
        for key in [
            "source",
            "overrideEnabled",
            "enhancedMode",
            "listen",
            "fakeIpRange",
            "coreRunning",
            "restartRequired",
            "note",
        ] {
            assert!(
                obj["context"].as_object().unwrap().contains_key(key),
                "context 缺少字段 {key}"
            );
        }
        assert_eq!(obj["answers"][0]["recordType"], "A");
    }

    #[test]
    fn default_settings_use_loopback_listen_and_fake_ip_defaults() {
        let defaults = DnsSettings::default();
        assert_eq!(defaults.enhanced_mode, "fake-ip");
        assert_eq!(defaults.listen, "127.0.0.1:1053");
        assert_eq!(defaults.fake_ip_range, "198.18.0.1/16");
        assert!(defaults.nameserver.is_empty());
        assert!(!defaults.ipv6);
    }
}
