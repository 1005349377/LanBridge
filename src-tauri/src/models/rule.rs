//! 分流规则（Rules）数据模型（P3-001）。
//!
//! - 规则保存在 SQLite `routing_rules` 表，由 `rules::service` 物化到 `custom/override.yaml`；
//! - `RulesState` 为 `get_rules_state` 与规则变更命令的返回视图（不含 Secret 或配置原文）；
//! - 规则类型字符串与 Mihomo 规则语法一致（`DOMAIN`、`DOMAIN-SUFFIX`、…、`MATCH`）。

use serde::{Serialize, Serializer};

use crate::models::process::ProcessRule;

/// 支持的 Mihomo 规则类型（PROCESS-PATH 以 Mihomo 实际支持情况为准，本机 v1.19.35 已实测）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleType {
    Domain,
    DomainSuffix,
    DomainKeyword,
    IpCidr,
    IpCidr6,
    GeoIp,
    ProcessName,
    ProcessPath,
    Match,
}

impl RuleType {
    /// 全部受支持类型（用于文档、测试与解析校验）。
    pub const ALL: [RuleType; 9] = [
        RuleType::Domain,
        RuleType::DomainSuffix,
        RuleType::DomainKeyword,
        RuleType::IpCidr,
        RuleType::IpCidr6,
        RuleType::GeoIp,
        RuleType::ProcessName,
        RuleType::ProcessPath,
        RuleType::Match,
    ];

    /// Mihomo 规则类型关键字。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Domain => "DOMAIN",
            Self::DomainSuffix => "DOMAIN-SUFFIX",
            Self::DomainKeyword => "DOMAIN-KEYWORD",
            Self::IpCidr => "IP-CIDR",
            Self::IpCidr6 => "IP-CIDR6",
            Self::GeoIp => "GEOIP",
            Self::ProcessName => "PROCESS-NAME",
            Self::ProcessPath => "PROCESS-PATH",
            Self::Match => "MATCH",
        }
    }

    /// 解析规则类型（大小写不敏感，忽略首尾空白）。
    pub fn parse(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_uppercase();
        Self::ALL.into_iter().find(|kind| kind.as_str() == normalized)
    }

    /// 是否支持 `no-resolve` 选项。
    pub fn supports_no_resolve(self) -> bool {
        matches!(self, Self::IpCidr | Self::IpCidr6 | Self::GeoIp)
    }

    /// 是否为 `MATCH` 兜底规则。
    pub fn is_match(self) -> bool {
        matches!(self, Self::Match)
    }
}

impl Serialize for RuleType {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

/// 用户路由规则（`routing_rules` 表的一条记录；不含进程规则，进程规则见 [`ProcessRule`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingRule {
    pub id: String,
    pub rule_type: RuleType,
    pub payload: String,
    pub policy: String,
    pub enabled: bool,
    /// 是否追加 `no-resolve`（仅 IP-CIDR / IP-CIDR6 / GEOIP 可为 true）
    pub no_resolve: bool,
    pub sort_order: u32,
    pub created_at: u64,
    pub updated_at: u64,
}

/// `get_rules_state` 返回值：用户规则、进程规则、订阅规则、策略建议与生效状态。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesState {
    /// 全部用户普通规则（已按生效顺序排序：普通规则在前，MATCH 兜底在最后）
    pub rules: Vec<RoutingRule>,
    /// 全部进程规则（在用户普通规则之前生效，顺序为 sort_order）
    pub process_rules: Vec<ProcessRule>,
    /// 当前启用配置中的订阅规则（只读；来自 `source.yaml` 的 `rules` 列表）
    pub subscription_rules: Vec<String>,
    /// 策略建议：运行配置中的代理组 / 节点名称 + 内置策略（真实存在，不含任何凭据）
    pub policy_options: Vec<String>,
    /// 当前启用配置名称；无启用配置时为 None
    pub active_profile_name: Option<String>,
    /// 核心进程当前是否存活
    pub core_running: bool,
    /// 核心运行中且当前运行配置尚未加载（配置在核心启动后变更或与期望不一致）：需要重启核心
    pub restart_required: bool,
    /// 合并后运行配置中的 `find-process-mode`（缺省按 Mihomo 默认 `strict`；`off` 时进程规则不生效）
    pub process_find_mode: String,
    /// 进程规则数量上限（含禁用规则）
    pub process_rule_limit: u32,
    /// 本次查询时间（Unix 毫秒）
    pub updated_at_ms: u64,
}

/// 规则写操作（新增 / 编辑 / 删除 / 启停 / 排序）的返回结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleChangeResult {
    pub state: RulesState,
    /// 本次操作是否替换了 `mihomo/config.yaml`（已通过真实 `mihomo -t` 校验并备份旧配置）
    pub runtime_config_changed: bool,
    /// 运行配置已变更且核心正在运行：需要重启核心后生效（不自动重启）
    pub restart_required: bool,
}

/// 规则导入结果（在 [`RuleChangeResult`] 基础上返回导入 / 跳过数量）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleImportResult {
    pub state: RulesState,
    pub runtime_config_changed: bool,
    pub restart_required: bool,
    /// 新增的有效规则数量
    pub imported: u32,
    /// 因完全重复或已有 MATCH 兜底而跳过的规则数量
    pub skipped: u32,
}

/// 规则导出结果（仅包含已启用规则，按生效顺序，可直接重新导入）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleExportResult {
    pub content: String,
    pub rule_count: u32,
    pub exported_at_ms: u64,
}

/// 真实 `mihomo -t` 配置校验结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleValidationResult {
    pub valid: bool,
    /// 失败时的可读原因（已脱敏，不含 Secret）；成功时为 None
    pub message: Option<String>,
    pub checked_at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_type_round_trips_through_mihomo_keywords() {
        for kind in RuleType::ALL {
            assert_eq!(RuleType::parse(kind.as_str()), Some(kind));
            assert_eq!(
                RuleType::parse(&format!("  {}  ", kind.as_str().to_ascii_lowercase())),
                Some(kind),
                "解析应忽略大小写与首尾空白"
            );
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.as_str());
        }
        assert_eq!(RuleType::parse("DOMAIN-WILDCARD"), None);
        assert_eq!(RuleType::parse(""), None);
    }

    #[test]
    fn only_ip_and_geo_rules_support_no_resolve() {
        for kind in RuleType::ALL {
            let expected = matches!(
                kind,
                RuleType::IpCidr | RuleType::IpCidr6 | RuleType::GeoIp
            );
            assert_eq!(kind.supports_no_resolve(), expected, "{}", kind.as_str());
            assert_eq!(kind.is_match(), kind == RuleType::Match);
        }
    }

    #[test]
    fn rule_state_serializes_camel_case_without_sensitive_fields() {
        let state = RulesState {
            rules: vec![RoutingRule {
                id: "r1".to_string(),
                rule_type: RuleType::DomainSuffix,
                payload: "example.com".to_string(),
                policy: "PROXY".to_string(),
                enabled: true,
                no_resolve: false,
                sort_order: 0,
                created_at: 1,
                updated_at: 2,
            }],
            process_rules: vec![ProcessRule {
                id: "p1".to_string(),
                rule_type: RuleType::ProcessName,
                process_name: "node.exe".to_string(),
                process_path: r"C:\Program Files\nodejs\node.exe".to_string(),
                policy: "REJECT".to_string(),
                enabled: true,
                sort_order: 0,
                created_at: 1,
                updated_at: 2,
            }],
            subscription_rules: vec!["MATCH,DIRECT".to_string()],
            policy_options: vec!["DIRECT".to_string()],
            active_profile_name: Some("demo".to_string()),
            core_running: false,
            restart_required: false,
            process_find_mode: "strict".to_string(),
            process_rule_limit: 200,
            updated_at_ms: 3,
        };
        let value = serde_json::to_value(&state).unwrap();
        let object = value.as_object().unwrap();
        for key in [
            "rules",
            "processRules",
            "subscriptionRules",
            "policyOptions",
            "activeProfileName",
            "coreRunning",
            "restartRequired",
            "processFindMode",
            "processRuleLimit",
            "updatedAtMs",
        ] {
            assert!(object.contains_key(key), "缺少字段 {key}");
        }
        assert_eq!(value["rules"][0]["ruleType"], "DOMAIN-SUFFIX");
        assert_eq!(value["rules"][0]["noResolve"], false);
        assert_eq!(value["processRules"][0]["ruleType"], "PROCESS-NAME");
        assert_eq!(value["processRules"][0]["processName"], "node.exe");
        assert_eq!(value["processFindMode"], "strict");
        assert_eq!(value["processRuleLimit"], 200);
    }
}
