//! 运行配置三层合并器（纯函数，便于单测）。
//!
//! 优先级（高 → 低）：
//! 1. 应用托管运行参数（端口 / Controller / Secret / 模式 / 日志等级 / `allow-lan` / `bind-address` / `profile`）；
//! 2. 用户覆写 `custom/override.yaml`（全局一层，独立于订阅原文，更新订阅不会覆盖）；
//! 3. 当前启用配置的 `source.yaml` 非托管键。
//!
//! 约束：
//! - 托管键始终取应用值，订阅与覆写都不能改写它们；
//! - P3 之前剥离订阅中的 `tun` 与 `listeners`（避免未经授权启用 TUN / 入站监听）；
//! - `rules` 合并：覆写规则在前（用户规则优先）+ 订阅规则在后；
//! - 用户 `MATCH` 兜底规则恒置于最终（所有订阅规则之后）；存在用户 `MATCH` 时忽略订阅中的
//!   `MATCH`，保证用户显式配置的未知流量最终策略真实生效（未配置时不添加任何默认兜底规则）；
//! - 其它顶层键：覆写覆盖同名订阅键，其余按确定性顺序输出；
//! - 输出包含 `profile.store-selected: true`（P2-003 节点选择持久化依赖）。

use serde_yaml_ng::{Mapping, Value};

use crate::models::mihomo::MihomoPorts;
use crate::security::redact;

/// 托管键（小写）：这些键在合并结果中始终取应用值。
const MANAGED_KEYS: &[&str] = &[
    "port",
    "socks-port",
    "mixed-port",
    "allow-lan",
    "bind-address",
    "external-controller",
    "external-controller-tls",
    "external-controller-unix",
    "external-controller-pipe",
    "external-controller-cors",
    "secret",
    "mode",
    "log-level",
    "profile",
];

/// 从订阅原文中剥离的键（小写）：P3 之前不允许订阅启用 TUN 或入站监听。
const STRIPPED_SOURCE_KEYS: &[&str] = &["tun", "listeners"];

const RULES_KEY: &str = "rules";

pub(crate) const CONFIG_HEADER: &str = "# 由 LanBridge（岚桥）自动生成，请勿手工编辑。\n\
# 合并顺序：应用托管运行参数（最高）→ 用户覆写 custom/override.yaml → 当前启用配置的原始内容；用户规则优先于订阅规则。\n";

/// 应用托管的运行参数（来自应用自身，不来自订阅或用户覆写）。
#[derive(Debug, Clone)]
pub struct ManagedRuntime {
    pub ports: MihomoPorts,
    pub secret: String,
    pub mode: String,
    pub log_level: String,
    pub allow_lan: bool,
    pub bind_address: String,
    pub ipv6: bool,
    pub store_selected: bool,
}

impl ManagedRuntime {
    /// 以 P1 约定默认值构造：`rule` 模式、`info` 日志、仅回环监听、关闭 IPv6、持久化节点选择。
    pub fn new(ports: MihomoPorts, secret: impl Into<String>) -> Self {
        Self {
            ports,
            secret: secret.into(),
            mode: "rule".to_string(),
            log_level: "info".to_string(),
            allow_lan: false,
            bind_address: "127.0.0.1".to_string(),
            ipv6: false,
            store_selected: true,
        }
    }
}

/// 合并 / 解析错误（消息已脱敏，不包含订阅原文或凭据）。
#[derive(Debug, thiserror::Error)]
pub enum ComposeError {
    #[error("{label}解析失败{at}：{message}")]
    Parse {
        label: &'static str,
        at: String,
        message: String,
    },

    #[error("YAML 结构无效（{label}）：{message}")]
    Structure { label: &'static str, message: String },
}

/// 是否为托管键（大小写不敏感；`external-controller*` 整体视为托管）。
pub fn is_managed_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    MANAGED_KEYS.contains(&lower.as_str()) || lower.starts_with("external-controller")
}

/// 是否为从订阅中剥离的键。
pub fn is_stripped_source_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    STRIPPED_SOURCE_KEYS.contains(&lower.as_str())
}

/// 解析顶层 YAML 映射；格式错误给出可读位置，结构错误给出原因。
pub fn parse_top_mapping(text: &str, label: &'static str) -> Result<Mapping, ComposeError> {
    if text.trim().is_empty() {
        return Err(ComposeError::Structure {
            label,
            message: "内容为空".to_string(),
        });
    }
    let value: Value = serde_yaml_ng::from_str(text).map_err(|err| {
        let raw = redact::sanitize_log_line(&err.to_string(), &[]);
        let at = match err.location() {
            Some(loc) if !raw.contains("line ") => {
                format!("（第 {} 行第 {} 列）", loc.line(), loc.column())
            }
            _ => String::new(),
        };
        ComposeError::Parse {
            label,
            at,
            message: raw,
        }
    })?;

    match value {
        Value::Mapping(map) => Ok(map),
        Value::Null => Err(ComposeError::Structure {
            label,
            message: "内容为空".to_string(),
        }),
        other => Err(ComposeError::Structure {
            label,
            message: format!("顶层必须是映射（键值表），实际为{}", describe_value(&other)),
        }),
    }
}

fn describe_value(value: &Value) -> &'static str {
    match value {
        Value::Null => "空值",
        Value::Bool(_) => "布尔值",
        Value::Number(_) => "数字",
        Value::String(_) => "字符串",
        Value::Sequence(_) => "列表",
        Value::Mapping(_) => "映射",
        _ => "其他类型",
    }
}

/// 校验顶层映射结构与关键键类型（`rules` 必须是字符串列表等）。
pub fn validate_structure(map: &Mapping, label: &'static str) -> Result<(), ComposeError> {
    let structure = |message: String| ComposeError::Structure { label, message };

    for key in map.keys() {
        if key.as_str().is_none() {
            return Err(structure("顶层键必须为字符串".to_string()));
        }
    }

    for (key, value) in map {
        let Some(name) = key.as_str() else { continue };
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "rules" => {
                if value.is_null() {
                    continue;
                }
                let Some(items) = value.as_sequence() else {
                    return Err(structure("rules 必须为字符串列表".to_string()));
                };
                for item in items {
                    let valid = item
                        .as_str()
                        .map(|text| !text.trim().is_empty())
                        .unwrap_or(false);
                    if !valid {
                        return Err(structure(
                            "rules 列表项必须为非空字符串".to_string(),
                        ));
                    }
                }
            }
            "proxies" => {
                if value.is_null() {
                    continue;
                }
                let Some(items) = value.as_sequence() else {
                    return Err(structure("proxies 必须为列表".to_string()));
                };
                for item in items {
                    ensure_named_mapping(item, "proxies", label)?;
                }
            }
            "proxy-groups" => {
                if value.is_null() {
                    continue;
                }
                let Some(items) = value.as_sequence() else {
                    return Err(structure("proxy-groups 必须为列表".to_string()));
                };
                for item in items {
                    ensure_named_mapping(item, "proxy-groups", label)?;
                }
            }
            "proxy-providers" | "dns" | "hosts" | "tun" | "sniffer" => {
                if !value.is_null() && value.as_mapping().is_none() {
                    return Err(structure(format!("{lower} 必须为映射")));
                }
            }
            "listeners" => {
                if !value.is_null() && value.as_sequence().is_none() {
                    return Err(structure("listeners 必须为列表".to_string()));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn ensure_named_mapping(item: &Value, key: &str, label: &'static str) -> Result<(), ComposeError> {
    let structure = |message: String| ComposeError::Structure { label, message };
    let Some(mapping) = item.as_mapping() else {
        return Err(structure(format!("{key} 列表项必须为映射")));
    };
    let named = mapping
        .get("name")
        .and_then(Value::as_str)
        .map(|name| !name.trim().is_empty())
        .unwrap_or(false);
    if !named {
        return Err(structure(format!(
            "{key} 列表项缺少非空字符串 name"
        )));
    }
    Ok(())
}

/// 判断规则列表项是否为 `MATCH`（仅看第一段，大小写不敏感）。
fn is_match_rule(value: &Value) -> bool {
    value
        .as_str()
        .and_then(|text| text.split(',').next())
        .map(|head| head.trim().eq_ignore_ascii_case("MATCH"))
        .unwrap_or(false)
}

/// 生成运行配置 YAML 文本（纯函数，不读写文件）。
///
/// - `source`：当前启用配置的原文（`None` 表示无启用配置 → P1 最小托管配置）；
/// - `override_yaml`：用户覆写文本（`None` 表示无覆写）；
/// - `managed`：应用托管运行参数。
pub fn compose_runtime_config(
    source: Option<&str>,
    override_yaml: Option<&str>,
    managed: &ManagedRuntime,
) -> Result<String, ComposeError> {
    let source_map = match source {
        Some(text) => {
            let map = parse_top_mapping(text, "订阅配置")?;
            validate_structure(&map, "订阅配置")?;
            Some(map)
        }
        None => None,
    };
    let override_map = match override_yaml {
        Some(text) => {
            let map = parse_top_mapping(text, "用户覆写配置")?;
            validate_structure(&map, "用户覆写配置")?;
            Some(map)
        }
        None => None,
    };

    let mut source_body: Vec<(Value, Value)> = Vec::new();
    let mut source_rules: Vec<Value> = Vec::new();
    if let Some(map) = &source_map {
        for (key, value) in map {
            let Some(name) = key.as_str() else { continue };
            let lower = name.to_ascii_lowercase();
            if lower == RULES_KEY {
                if let Some(items) = value.as_sequence() {
                    source_rules = items.to_vec();
                }
                continue;
            }
            if is_managed_key(name) || is_stripped_source_key(name) {
                continue;
            }
            source_body.push((key.clone(), value.clone()));
        }
    }

    let mut override_entries: Vec<(Value, Value)> = Vec::new();
    let mut override_rules: Vec<Value> = Vec::new();
    if let Some(map) = &override_map {
        for (key, value) in map {
            let Some(name) = key.as_str() else { continue };
            let lower = name.to_ascii_lowercase();
            if lower == RULES_KEY {
                if let Some(items) = value.as_sequence() {
                    override_rules = items.to_vec();
                }
                continue;
            }
            if is_managed_key(name) {
                continue;
            }
            override_entries.push((key.clone(), value.clone()));
        }
    }

    // 合并非托管键：订阅顺序为基础，覆写覆盖同名键，其余覆写键追加
    let mut merged = Mapping::new();
    for (key, value) in &source_body {
        merged.insert(key.clone(), value.clone());
    }
    for (key, value) in &override_entries {
        let lower = key.as_str().unwrap_or_default().to_ascii_lowercase();
        let existing = merged
            .keys()
            .filter_map(Value::as_str)
            .find(|name| name.to_ascii_lowercase() == lower)
            .map(str::to_string);
        if let Some(existing) = existing {
            if existing != key.as_str().unwrap_or_default() {
                merged.remove(existing.as_str());
            }
        }
        merged.insert(key.clone(), value.clone());
    }

    // 组装输出：托管块 → 合并层（显式 ipv6 存在时保留合并值）→ rules
    let mut out = Mapping::new();
    out.insert(Value::from("port"), Value::from(managed.ports.http));
    out.insert(Value::from("socks-port"), Value::from(managed.ports.socks));
    out.insert(Value::from("mixed-port"), Value::from(managed.ports.mixed));
    out.insert(Value::from("allow-lan"), Value::Bool(managed.allow_lan));
    out.insert(
        Value::from("bind-address"),
        Value::from(managed.bind_address.clone()),
    );
    out.insert(Value::from("mode"), Value::from(managed.mode.clone()));
    out.insert(
        Value::from("log-level"),
        Value::from(managed.log_level.clone()),
    );
    let merged_has_ipv6 = merged
        .keys()
        .filter_map(Value::as_str)
        .any(|name| name.eq_ignore_ascii_case("ipv6"));
    if !merged_has_ipv6 {
        out.insert(Value::from("ipv6"), Value::Bool(managed.ipv6));
    }
    out.insert(
        Value::from("external-controller"),
        Value::from(format!("127.0.0.1:{}", managed.ports.controller)),
    );
    out.insert(Value::from("secret"), Value::from(managed.secret.clone()));
    let mut profile = Mapping::new();
    profile.insert(
        Value::from("store-selected"),
        Value::Bool(managed.store_selected),
    );
    out.insert(Value::from("profile"), Value::Mapping(profile));

    for (key, value) in merged {
        if out.contains_key(&key) {
            continue;
        }
        out.insert(key, value);
    }

    let mut rules = Vec::new();
    let mut user_regular_rules = Vec::new();
    let mut user_match_rules = Vec::new();
    for item in override_rules {
        if is_match_rule(&item) {
            user_match_rules.push(item);
        } else {
            user_regular_rules.push(item);
        }
    }
    rules.extend(user_regular_rules);
    if user_match_rules.is_empty() {
        rules.extend(source_rules);
    } else {
        // 用户显式配置了 MATCH：置于所有规则之后，并忽略订阅中的 MATCH（否则用户兜底永远不可达）
        rules.extend(source_rules.into_iter().filter(|item| !is_match_rule(item)));
        rules.extend(user_match_rules);
    }
    if !rules.is_empty() {
        out.insert(Value::from(RULES_KEY), Value::Sequence(rules));
    }

    let yaml = serde_yaml_ng::to_string(&Value::Mapping(out)).map_err(|err| ComposeError::Structure {
        label: "运行配置",
        message: format!("序列化失败：{}", redact::sanitize_log_line(&err.to_string(), &[])),
    })?;

    Ok(format!("{CONFIG_HEADER}{yaml}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    fn managed() -> ManagedRuntime {
        ManagedRuntime::new(MihomoPorts::default(), SECRET)
    }

    fn compose_ok(source: Option<&str>, override_yaml: Option<&str>) -> Value {
        let text = compose_runtime_config(source, override_yaml, &managed()).expect("compose");
        serde_yaml_ng::from_str(&text).expect("merged output must be valid YAML")
    }

    #[test]
    fn minimal_config_contains_only_managed_settings() {
        let yaml = compose_runtime_config(None, None, &managed()).expect("compose");
        assert!(yaml.contains("port: 7890\n"));
        assert!(yaml.contains("socks-port: 7891\n"));
        assert!(yaml.contains("mixed-port: 7893\n"));
        assert!(yaml.contains("allow-lan: false\n"));
        assert!(yaml.contains("bind-address: 127.0.0.1\n"));
        assert!(yaml.contains("mode: rule\n"));
        assert!(yaml.contains("log-level: info\n"));
        assert!(yaml.contains("ipv6: false\n"));
        assert!(yaml.contains("external-controller: 127.0.0.1:9090\n"));
        assert!(yaml.contains(&format!("secret: '{SECRET}'\n")) || yaml.contains(&format!("secret: {SECRET}\n")));
        assert!(yaml.contains("profile:\n  store-selected: true\n"));

        let value: Value = serde_yaml_ng::from_str(&yaml).unwrap();
        let map = value.as_mapping().unwrap();
        assert_eq!(map.get("rules"), None, "无规则时不应输出 rules 键");
    }

    #[test]
    fn subscription_cannot_override_managed_keys_or_enable_tun() {
        let source = r#"
port: 9999
socks-port: 9998
mixed-port: 9997
allow-lan: true
bind-address: 0.0.0.0
mode: global
log-level: debug
external-controller: 0.0.0.0:9090
external-controller-tls: 0.0.0.0:9443
external-controller-cors:
  allow-origins: ["*"]
secret: evil-secret
profile:
  store-selected: false
ipv6: true
tun:
  enable: true
  stack: system
listeners:
  - name: in
    port: 1080
proxy-providers:
  sub:
    url: https://example.com/sub
    type: http
"#;
        let value = compose_ok(Some(source), None);
        let map = value.as_mapping().unwrap();
        assert_eq!(map.get("port").and_then(Value::as_i64), Some(7890));
        assert_eq!(map.get("socks-port").and_then(Value::as_i64), Some(7891));
        assert_eq!(map.get("mixed-port").and_then(Value::as_i64), Some(7893));
        assert_eq!(map.get("allow-lan").and_then(Value::as_bool), Some(false));
        assert_eq!(map.get("bind-address").and_then(Value::as_str), Some("127.0.0.1"));
        assert_eq!(map.get("mode").and_then(Value::as_str), Some("rule"));
        assert_eq!(map.get("log-level").and_then(Value::as_str), Some("info"));
        assert_eq!(
            map.get("external-controller").and_then(Value::as_str),
            Some("127.0.0.1:9090")
        );
        assert_eq!(map.get("secret").and_then(Value::as_str), Some(SECRET));
        assert_eq!(
            map.get("profile")
                .and_then(|p| p.as_mapping())
                .and_then(|p| p.get("store-selected"))
                .and_then(Value::as_bool),
            Some(true)
        );
        // 订阅中的 tun / listeners / 其它 external-controller* 被剥离或覆盖
        assert!(map.get("tun").is_none(), "订阅 tun 应被剥离");
        assert!(map.get("listeners").is_none(), "订阅 listeners 应被剥离");
        assert!(map.get("external-controller-tls").is_none());
        assert!(map.get("external-controller-cors").is_none());
        // 非托管键保留
        assert!(map.get("proxy-providers").is_some());

        let rendered = serde_yaml_ng::to_string(&value).unwrap();
        assert!(!rendered.contains("evil-secret"));
        assert!(!rendered.contains("9999"));
        assert!(!rendered.contains("0.0.0.0"));
    }

    #[test]
    fn override_takes_priority_for_other_keys_and_prepends_rules() {
        let source = r#"
dns:
  enable: false
mode: global
rules:
  - DOMAIN-SUFFIX,sub.example,DIRECT
"#;
        let override_text = r#"
port: 12345
allow-lan: true
dns:
  enable: true
  nameserver:
    - 223.5.5.5
rules:
  - DOMAIN-SUFFIX,user.example,REJECT
custom-key: user-value
"#;
        let value = compose_ok(Some(source), Some(override_text));
        let map = value.as_mapping().unwrap();

        // 托管键仍取应用值
        assert_eq!(map.get("port").and_then(Value::as_i64), Some(7890));
        assert_eq!(map.get("allow-lan").and_then(Value::as_bool), Some(false));

        // 覆写覆盖订阅的非托管键
        let dns = map.get("dns").and_then(Value::as_mapping).unwrap();
        assert_eq!(dns.get("enable").and_then(Value::as_bool), Some(true));

        // 覆写新增键进入结果
        assert_eq!(map.get("custom-key").and_then(Value::as_str), Some("user-value"));

        // 用户规则在前，订阅规则在后
        let rules: Vec<&str> = map
            .get("rules")
            .and_then(Value::as_sequence)
            .unwrap()
            .iter()
            .map(|item| item.as_str().unwrap())
            .collect();
        assert_eq!(
            rules,
            vec!["DOMAIN-SUFFIX,user.example,REJECT", "DOMAIN-SUFFIX,sub.example,DIRECT"]
        );
    }

    #[test]
    fn updating_source_keeps_override_layers() {
        let override_yaml = "dns:\n  enable: true\nrules:\n  - DOMAIN,user.example,DIRECT\n";
        let source_v1 = "proxies:\n  - name: a\n    type: ss\nrules:\n  - DOMAIN,old.example,DIRECT\n";
        let source_v2 = "proxies:\n  - name: b\n    type: ss\nrules:\n  - DOMAIN,new.example,DIRECT\n";

        let v1 = compose_runtime_config(Some(source_v1), Some(override_yaml), &managed()).unwrap();
        let v2 = compose_runtime_config(Some(source_v2), Some(override_yaml), &managed()).unwrap();

        for rendered in [&v1, &v2] {
            let value: Value = serde_yaml_ng::from_str(rendered).unwrap();
            let map = value.as_mapping().unwrap();
            assert_eq!(
                map.get("dns").and_then(|d| d.as_mapping()).and_then(|d| d.get("enable")).and_then(Value::as_bool),
                Some(true),
                "订阅更新后用户覆写应保留"
            );
            let rules = map.get("rules").and_then(Value::as_sequence).unwrap();
            assert_eq!(rules.first().and_then(Value::as_str), Some("DOMAIN,user.example,DIRECT"));
        }
        assert!(v1.contains("old.example"));
        assert!(!v1.contains("new.example"));
        assert!(v2.contains("new.example"));
        assert!(!v2.contains("old.example"));
    }

    #[test]
    fn user_match_rule_is_last_and_replaces_subscription_match() {
        let source = r#"
rules:
  - DOMAIN-SUFFIX,sub.example,DIRECT
  - MATCH,DIRECT
"#;
        // 即使用户 MATCH 在覆写里写在前面，合并后也必须位于所有订阅规则之后
        let override_text = r#"
rules:
  - MATCH,REJECT
  - DOMAIN-SUFFIX,user.example,PROXY
  - MATCH-LIKE,not-a-match,DIRECT
"#;
        let value = compose_ok(Some(source), Some(override_text));
        let rules: Vec<String> = value
            .as_mapping()
            .unwrap()
            .get("rules")
            .and_then(Value::as_sequence)
            .unwrap()
            .iter()
            .map(|item| item.as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            rules,
            vec![
                "DOMAIN-SUFFIX,user.example,PROXY",
                "MATCH-LIKE,not-a-match,DIRECT",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,REJECT",
            ]
        );
    }

    #[test]
    fn without_user_match_subscription_match_is_preserved_in_order() {
        let source = r#"
rules:
  - DOMAIN-SUFFIX,sub.example,DIRECT
  - MATCH,DIRECT
"#;
        let override_text = "rules:\n  - DOMAIN-SUFFIX,user.example,REJECT\n";
        let value = compose_ok(Some(source), Some(override_text));
        let rules: Vec<&str> = value
            .as_mapping()
            .unwrap()
            .get("rules")
            .and_then(Value::as_sequence)
            .unwrap()
            .iter()
            .map(|item| item.as_str().unwrap())
            .collect();
        assert_eq!(
            rules,
            vec![
                "DOMAIN-SUFFIX,user.example,REJECT",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,DIRECT",
            ]
        );
    }

    #[test]
    fn reports_readable_parse_and_structure_errors() {
        let parse_err = compose_runtime_config(Some("port: [unclosed"), None, &managed()).unwrap_err();
        let message = parse_err.to_string();
        assert!(message.contains("订阅配置解析失败"), "message: {message}");
        assert!(message.contains("行") || message.contains("line"), "message: {message}");

        let rules_err = compose_runtime_config(Some("rules: not-a-list"), None, &managed()).unwrap_err();
        assert!(rules_err.to_string().contains("rules 必须为字符串列表"), "message: {rules_err}");

        let item_err =
            compose_runtime_config(Some("rules:\n  - 123\n"), None, &managed()).unwrap_err();
        assert!(item_err.to_string().contains("rules 列表项必须为非空字符串"));

        let top_err = compose_runtime_config(Some("- just\n- a list\n"), None, &managed()).unwrap_err();
        assert!(top_err.to_string().contains("顶层必须是映射"), "message: {top_err}");

        let key_err =
            compose_runtime_config(Some("123: value\n"), None, &managed()).unwrap_err();
        assert!(key_err.to_string().contains("顶层键必须为字符串"));

        let proxy_err = compose_runtime_config(
            Some("proxies:\n  - type: ss\n"),
            None,
            &managed(),
        )
        .unwrap_err();
        assert!(proxy_err.to_string().contains("proxies 列表项缺少非空字符串 name"));

        let override_err = compose_runtime_config(
            None,
            Some("dns: [1, 2]\n"),
            &managed(),
        )
        .unwrap_err();
        assert!(override_err.to_string().contains("用户覆写配置"));
        assert!(override_err.to_string().contains("dns 必须为映射"));

        let empty_err = compose_runtime_config(Some("   \n"), None, &managed()).unwrap_err();
        assert!(empty_err.to_string().contains("内容为空"));
    }

    #[test]
    fn preserves_non_managed_key_order_and_explicit_ipv6() {
        let source = r#"
proxies:
  - name: a
    type: ss
dns:
  enable: true
ipv6: true
rules:
  - DOMAIN,example.com,DIRECT
"#;
        let value = compose_ok(Some(source), None);
        let map = value.as_mapping().unwrap();
        assert_eq!(map.get("ipv6").and_then(Value::as_bool), Some(true));

        let rendered = serde_yaml_ng::to_string(&value).unwrap();
        let proxies_at = rendered.find("proxies:").unwrap();
        let dns_at = rendered.find("dns:").unwrap();
        assert!(proxies_at < dns_at, "非托管键应保持订阅中的相对顺序");
    }

    #[test]
    fn managed_key_helper_matches_expected_names() {
        for key in [
            "port",
            "socks-port",
            "mixed-port",
            "allow-lan",
            "bind-address",
            "external-controller",
            "external-controller-tls",
            "external-controller-pipe",
            "Secret",
            "mode",
            "log-level",
            "profile",
        ] {
            assert!(is_managed_key(key), "{key} 应为托管键");
        }
        for key in ["dns", "proxies", "rules", "proxy-groups", "ipv6"] {
            assert!(!is_managed_key(key), "{key} 不应为托管键");
        }
        assert!(is_stripped_source_key("tun"));
        assert!(is_stripped_source_key("Listeners"));
        assert!(!is_stripped_source_key("dns"));
    }
}
