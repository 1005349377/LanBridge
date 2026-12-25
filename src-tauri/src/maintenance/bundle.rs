//! 配置备份包（格式 v1）：结构、模型映射、摘要与序列化。
//!
//! 包内只包含逻辑配置：白名单设置、配置元数据与原文、用户路由规则、进程规则与
//! `custom/override.yaml` 原文。凭据引用名（`credential_ref`）、完整订阅 URL、
//! DPAPI 密文、Controller Secret、运行配置与缓存永远不进入本结构。

use serde::{Deserialize, Serialize};

use crate::core::error::{AppError, AppResult};
use crate::models::maintenance::ConfigSummary;
use crate::models::process::ProcessRule;
use crate::models::profile::ProfileRecord;
use crate::models::rule::RoutingRule;
use crate::profiles::{is_safe_profile_id, ProfilePaths};

use super::{BUNDLE_FORMAT, BUNDLE_FORMAT_VERSION};

/// 备份包中的一条白名单设置（`app_settings`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackupSetting {
    pub key: String,
    /// 设置项 JSON 文本原文
    pub value_json: String,
    pub updated_at_ms: u64,
}

/// 备份包中的配置（profile）元数据与原文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackupProfile {
    pub id: String,
    pub name: String,
    /// `local` / `remote` / `merge`
    pub source_type: String,
    /// 可展示的脱敏订阅 URL（完整 URL 不在备份中）
    pub source_url: Option<String>,
    /// 配置原文相对路径 `profiles/<id>/source.yaml`
    pub file_path: String,
    pub enabled: bool,
    pub auto_update_interval: u64,
    pub last_updated_at: Option<u64>,
    pub last_error: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    /// 是否存在已保存的凭据引用（引用名与密文不进入备份）
    pub has_credential: bool,
    /// `source.yaml` 原文；文件缺失 / 不可读时为 None
    pub source_yaml: Option<String>,
}

/// 备份包中的用户路由规则（`ruleType` 保存稳定的 Mihomo 规则类型字符串）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRoutingRule {
    pub id: String,
    pub rule_type: String,
    pub payload: String,
    pub policy: String,
    pub enabled: bool,
    pub no_resolve: bool,
    pub sort_order: u32,
    pub created_at: u64,
    pub updated_at: u64,
}

/// 备份包中的进程分流规则。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupProcessRule {
    pub id: String,
    pub rule_type: String,
    pub process_name: String,
    pub process_path: String,
    pub policy: String,
    pub enabled: bool,
    pub sort_order: u32,
    pub created_at: u64,
    pub updated_at: u64,
}

/// 配置备份包（格式 v1，单文件 JSON）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackupBundle {
    /// 固定为 `lanbridge-config-backup`
    pub format: String,
    /// 固定为 `1`
    pub format_version: u32,
    /// 创建时的应用版本
    pub app_version: String,
    /// 创建时间（Unix 毫秒）
    pub created_at_ms: u64,
    /// 创建来源（本轮恒为 `manual`）
    pub source: String,
    /// 白名单设置（仅 [`super::EXPORTED_SETTING_KEYS`]）
    pub settings: Vec<ConfigBackupSetting>,
    /// 全部配置元数据与原文
    pub profiles: Vec<ConfigBackupProfile>,
    /// 全部用户路由规则
    pub routing_rules: Vec<BackupRoutingRule>,
    /// 全部进程规则
    pub process_rules: Vec<BackupProcessRule>,
    /// `custom/override.yaml` 原文；不存在或不可读时为 None
    pub override_yaml: Option<String>,
}

impl From<&RoutingRule> for BackupRoutingRule {
    fn from(rule: &RoutingRule) -> Self {
        Self {
            id: rule.id.clone(),
            rule_type: rule.rule_type.as_str().to_string(),
            payload: rule.payload.clone(),
            policy: rule.policy.clone(),
            enabled: rule.enabled,
            no_resolve: rule.no_resolve,
            sort_order: rule.sort_order,
            created_at: rule.created_at,
            updated_at: rule.updated_at,
        }
    }
}

impl From<&ProcessRule> for BackupProcessRule {
    fn from(rule: &ProcessRule) -> Self {
        Self {
            id: rule.id.clone(),
            rule_type: rule.rule_type.as_str().to_string(),
            process_name: rule.process_name.clone(),
            process_path: rule.process_path.clone(),
            policy: rule.policy.clone(),
            enabled: rule.enabled,
            sort_order: rule.sort_order,
            created_at: rule.created_at,
            updated_at: rule.updated_at,
        }
    }
}

impl ConfigBackupProfile {
    /// 由配置记录与已读取的原文构建；`credential_ref` 不进入备份，仅保留 `has_credential` 布尔值。
    pub fn from_record(record: &ProfileRecord, source_yaml: Option<String>) -> Self {
        let file_path = if is_safe_profile_id(&record.id) {
            ProfilePaths::relative_source_path(&record.id)
        } else {
            "profiles/<invalid>/source.yaml".to_string()
        };
        Self {
            id: record.id.clone(),
            name: record.name.clone(),
            source_type: record.source_type.as_str().to_string(),
            source_url: record.source_url.clone(),
            file_path,
            enabled: record.enabled,
            auto_update_interval: record.auto_update_interval,
            last_updated_at: record.last_updated_at,
            last_error: record.last_error.clone(),
            created_at: record.created_at,
            updated_at: record.updated_at,
            has_credential: record
                .credential_ref
                .as_deref()
                .map(|value| !value.trim().is_empty())
                .unwrap_or(false),
            source_yaml,
        }
    }
}

/// 组装备份包（纯函数；时间、来源与各段内容由调用方提供）。
#[allow(clippy::too_many_arguments)]
pub fn build_bundle(
    app_version: &str,
    created_at_ms: u64,
    source: &str,
    settings: Vec<ConfigBackupSetting>,
    profiles: Vec<ConfigBackupProfile>,
    routing_rules: Vec<BackupRoutingRule>,
    process_rules: Vec<BackupProcessRule>,
    override_yaml: Option<String>,
) -> ConfigBackupBundle {
    ConfigBackupBundle {
        format: BUNDLE_FORMAT.to_string(),
        format_version: BUNDLE_FORMAT_VERSION,
        app_version: app_version.to_string(),
        created_at_ms,
        source: source.to_string(),
        settings,
        profiles,
        routing_rules,
        process_rules,
        override_yaml,
    }
}

/// 计算备份包摘要：计数、`override.yaml` 是否存在与原文缺失的配置数量。
pub fn summarize(bundle: &ConfigBackupBundle) -> ConfigSummary {
    ConfigSummary {
        profile_count: bundle.profiles.len() as u32,
        routing_rule_count: bundle.routing_rules.len() as u32,
        process_rule_count: bundle.process_rules.len() as u32,
        override_present: bundle
            .override_yaml
            .as_deref()
            .map(|text| !text.trim().is_empty())
            .unwrap_or(false),
        missing_source_count: bundle
            .profiles
            .iter()
            .filter(|profile| profile.source_yaml.is_none())
            .count() as u32,
    }
}

/// 将备份包序列化为格式化 JSON 文本。
pub fn serialize_bundle(bundle: &ConfigBackupBundle) -> AppResult<String> {
    serde_json::to_string_pretty(bundle)
        .map_err(|err| AppError::Maintenance(format!("序列化配置备份失败：{err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::profile::ProfileSourceType;
    use crate::models::rule::RuleType;

    fn sample_record() -> ProfileRecord {
        ProfileRecord {
            id: "11111111-1111-4111-8111-111111111111".to_string(),
            name: "测试配置".to_string(),
            source_type: ProfileSourceType::Remote,
            source_url: Some("https://sub.example.com/api?token=***".to_string()),
            credential_ref: Some("sub-SECRET-REF-SENTINEL".to_string()),
            file_path: Some("profiles/11111111-1111-4111-8111-111111111111/source.yaml".to_string()),
            enabled: true,
            auto_update_interval: 3600,
            last_updated_at: Some(1_700_000_000_000),
            last_error: None,
            created_at: 1_699_000_000_000,
            updated_at: 1_700_000_000_100,
        }
    }

    fn sample_routing_rule() -> RoutingRule {
        RoutingRule {
            id: "rule-1".to_string(),
            rule_type: RuleType::DomainSuffix,
            payload: "example.com".to_string(),
            policy: "Proxy".to_string(),
            enabled: true,
            no_resolve: false,
            sort_order: 3,
            created_at: 10,
            updated_at: 20,
        }
    }

    fn sample_process_rule() -> ProcessRule {
        ProcessRule {
            id: "proc-1".to_string(),
            rule_type: RuleType::ProcessName,
            process_name: "chrome.exe".to_string(),
            process_path: String::new(),
            policy: "Proxy".to_string(),
            enabled: false,
            sort_order: 1,
            created_at: 30,
            updated_at: 40,
        }
    }

    #[test]
    fn maps_rules_and_profiles_with_all_fields() {
        let routing: BackupRoutingRule = (&sample_routing_rule()).into();
        assert_eq!(
            routing,
            BackupRoutingRule {
                id: "rule-1".to_string(),
                rule_type: "DOMAIN-SUFFIX".to_string(),
                payload: "example.com".to_string(),
                policy: "Proxy".to_string(),
                enabled: true,
                no_resolve: false,
                sort_order: 3,
                created_at: 10,
                updated_at: 20,
            }
        );

        let process: BackupProcessRule = (&sample_process_rule()).into();
        assert_eq!(
            process,
            BackupProcessRule {
                id: "proc-1".to_string(),
                rule_type: "PROCESS-NAME".to_string(),
                process_name: "chrome.exe".to_string(),
                process_path: String::new(),
                policy: "Proxy".to_string(),
                enabled: false,
                sort_order: 1,
                created_at: 30,
                updated_at: 40,
            }
        );

        let profile = ConfigBackupProfile::from_record(&sample_record(), Some("mixed-port: 7890\n".into()));
        assert_eq!(profile.id, sample_record().id);
        assert_eq!(profile.source_type, "remote");
        assert_eq!(profile.file_path, format!("profiles/{}/source.yaml", sample_record().id));
        assert!(profile.has_credential);
        assert_eq!(profile.source_yaml.as_deref(), Some("mixed-port: 7890\n"));
    }

    #[test]
    fn summary_counts_items_and_missing_sources() {
        let bundle = build_bundle(
            "0.1.0",
            1_700_000_000_000,
            "manual",
            vec![],
            vec![
                ConfigBackupProfile::from_record(&sample_record(), Some("a: 1".into())),
                ConfigBackupProfile {
                    id: "second".to_string(),
                    name: "缺失原文".to_string(),
                    source_type: "local".to_string(),
                    source_url: None,
                    file_path: "profiles/second/source.yaml".to_string(),
                    enabled: false,
                    auto_update_interval: 0,
                    last_updated_at: None,
                    last_error: None,
                    created_at: 0,
                    updated_at: 0,
                    has_credential: false,
                    source_yaml: None,
                },
            ],
            vec![(&sample_routing_rule()).into()],
            vec![(&sample_process_rule()).into()],
            Some("rules:\n  - MATCH,DIRECT\n".to_string()),
        );
        let summary = summarize(&bundle);
        assert_eq!(
            summary,
            ConfigSummary {
                profile_count: 2,
                routing_rule_count: 1,
                process_rule_count: 1,
                override_present: true,
                missing_source_count: 1,
            }
        );

        let mut without_override = bundle.clone();
        without_override.override_yaml = None;
        assert!(!summarize(&without_override).override_present);
        without_override.override_yaml = Some("   \n".to_string());
        assert!(!summarize(&without_override).override_present);
    }

    #[test]
    fn serializes_camel_case_structure_round_trips_and_excludes_secret_fields() {
        let bundle = build_bundle(
            "0.1.0",
            1_700_000_000_000,
            "manual",
            vec![ConfigBackupSetting {
                key: "basic_settings".to_string(),
                value_json: r#"{"closeBehavior":"exit"}"#.to_string(),
                updated_at_ms: 5,
            }],
            vec![ConfigBackupProfile::from_record(&sample_record(), Some("proxies: []\n".into()))],
            vec![(&sample_routing_rule()).into()],
            vec![(&sample_process_rule()).into()],
            Some("rules: []\n".to_string()),
        );
        let content = serialize_bundle(&bundle).expect("serialize");
        let value: serde_json::Value = serde_json::from_str(&content).expect("parse json");
        assert_eq!(value["format"], "lanbridge-config-backup");
        assert_eq!(value["formatVersion"], 1);
        assert_eq!(value["appVersion"], "0.1.0");
        assert_eq!(value["createdAtMs"], 1_700_000_000_000u64);
        assert_eq!(value["source"], "manual");
        assert_eq!(value["settings"][0]["key"], "basic_settings");
        assert_eq!(value["profiles"][0]["sourceType"], "remote");
        assert!(value["profiles"][0].get("credentialRef").is_none());
        assert!(value["profiles"][0].get("credential_ref").is_none());
        assert_eq!(value["routingRules"][0]["ruleType"], "DOMAIN-SUFFIX");
        assert_eq!(value["processRules"][0]["ruleType"], "PROCESS-NAME");
        assert_eq!(value["overrideYaml"], "rules: []\n");

        assert!(!content.contains("SECRET-REF-SENTINEL"), "不得包含凭据引用名或密文");
        assert!(!content.contains("credentialRef"));
        assert!(!content.contains("credential_ref"));

        let back: ConfigBackupBundle = serde_json::from_str(&content).expect("deserialize");
        assert_eq!(back, bundle, "序列化往返应一致");
    }
}
