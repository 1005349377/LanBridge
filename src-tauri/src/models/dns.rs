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
    fn default_settings_use_loopback_listen_and_fake_ip_defaults() {
        let defaults = DnsSettings::default();
        assert_eq!(defaults.enhanced_mode, "fake-ip");
        assert_eq!(defaults.listen, "127.0.0.1:1053");
        assert_eq!(defaults.fake_ip_range, "198.18.0.1/16");
        assert!(defaults.nameserver.is_empty());
        assert!(!defaults.ipv6);
    }
}
