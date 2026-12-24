//! TUN 覆写层纯函数校验与 YAML 读写辅助（P3-004）。
//!
//! 约定：
//! - TUN 段由应用统一生成，固定安全默认值，不接受用户自定义 `stack` / `device` 等字段；
//! - 读写 `custom/override.yaml` 时保留 `rules`、`dns` 等其它顶层键，删除时仅移除 `tun`；
//! - 所有错误信息不包含配置文件原文或凭据。

use serde_yaml_ng::{Mapping, Value};

use crate::core::error::{AppError, AppResult};
use crate::profiles::compose::{parse_top_mapping, validate_structure};

/// 覆写层中的 TUN 段键名。
pub const TUN_KEY: &str = "tun";
/// 适配器别名（与系统探测 `system::tun::TUN_DEVICE_NAME` 保持一致）。
pub const TUN_DEVICE: &str = crate::system::tun::TUN_DEVICE_NAME;
/// TUN 协议栈（实测 system 栈稳定，不暴露为可配置项）。
pub const TUN_STACK: &str = "system";
/// DNS 劫持目标（UDP + TCP 53）。
pub const DNS_HIJACK: [&str; 2] = ["any:53", "tcp://any:53"];

fn tun_err(message: impl Into<String>) -> AppError {
    AppError::Tun(message.into())
}

/// 生成应用托管的 `tun` 段（固定字段，顺序确定）。
pub fn tun_section() -> Value {
    let mut tun = Mapping::new();
    tun.insert(Value::from("enable"), Value::Bool(true));
    tun.insert(Value::from("stack"), Value::from(TUN_STACK));
    tun.insert(Value::from("device"), Value::from(TUN_DEVICE));
    tun.insert(Value::from("auto-route"), Value::Bool(true));
    tun.insert(Value::from("auto-detect-interface"), Value::Bool(true));
    tun.insert(
        Value::from("dns-hijack"),
        Value::Sequence(DNS_HIJACK.iter().map(|item| Value::from(*item)).collect()),
    );
    Value::Mapping(tun)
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

fn take_key_ci(map: &mut Mapping, name: &str) -> Option<Value> {
    let key = map
        .keys()
        .find(|key| {
            key.as_str()
                .map(|key_name| key_name.eq_ignore_ascii_case(name))
                .unwrap_or(false)
        })
        .cloned()?;
    map.remove(&key)
}

/// 覆写文本中是否存在启用的 TUN 段（`tun.enable: true`，键名大小写不敏感）。
/// 文本为空 / 无法解析时返回 false。
pub fn has_enabled_tun(override_text: Option<&str>) -> bool {
    let Some(text) = override_text.filter(|text| !text.trim().is_empty()) else {
        return false;
    };
    let Ok(value) = serde_yaml_ng::from_str::<Value>(text) else {
        return false;
    };
    let Some(map) = value.as_mapping() else {
        return false;
    };
    mapping_get_ci(map, TUN_KEY)
        .and_then(Value::as_mapping)
        .and_then(|tun| mapping_get_ci(tun, "enable"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// 覆写文本中是否存在 `tun` 顶层键（无论 enable 值）。
pub fn has_tun_key(override_text: Option<&str>) -> bool {
    let Some(text) = override_text.filter(|text| !text.trim().is_empty()) else {
        return false;
    };
    let Ok(value) = serde_yaml_ng::from_str::<Value>(text) else {
        return false;
    };
    value
        .as_mapping()
        .and_then(|map| mapping_get_ci(map, TUN_KEY))
        .is_some()
}

/// 生成新的 `override.yaml` 文本：
/// - `enabled = true`：写入（或替换）应用托管 `tun` 段，保留其它顶层键；
/// - `enabled = false`：仅移除 `tun` 段，其它键全部保留；无剩余键时返回 None（删除文件）。
pub fn render_override(old_text: Option<&str>, enabled: bool) -> AppResult<Option<String>> {
    let mut map = match old_text.filter(|text| !text.trim().is_empty()) {
        Some(text) => {
            parse_top_mapping(text, "用户覆写配置").map_err(|err| tun_err(err.to_string()))?
        }
        None => Mapping::new(),
    };
    take_key_ci(&mut map, TUN_KEY);
    validate_structure(&map, "用户覆写配置").map_err(|err| tun_err(err.to_string()))?;

    if enabled {
        map.insert(Value::from(TUN_KEY), tun_section());
    }
    if map.is_empty() {
        return Ok(None);
    }
    let yaml = serde_yaml_ng::to_string(&Value::Mapping(map))
        .map_err(|err| tun_err(format!("序列化用户覆写配置失败：{err}")))?;
    Ok(Some(yaml))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tun_section_uses_fixed_safe_defaults() {
        let value = tun_section();
        let map = value.as_mapping().unwrap();
        assert_eq!(map.get("enable"), Some(&Value::Bool(true)));
        assert_eq!(map.get("stack"), Some(&Value::from("system")));
        assert_eq!(map.get("device"), Some(&Value::from("LanBridge")));
        assert_eq!(map.get("auto-route"), Some(&Value::Bool(true)));
        assert_eq!(
            map.get("auto-detect-interface"),
            Some(&Value::Bool(true))
        );
        let hijack = map.get("dns-hijack").unwrap().as_sequence().unwrap();
        assert_eq!(hijack.len(), 2);
        assert_eq!(hijack[0], Value::from("any:53"));
        assert_eq!(hijack[1], Value::from("tcp://any:53"));
    }

    #[test]
    fn render_enable_preserves_rules_dns_and_other_keys() {
        let old = r#"
rules:
  - DOMAIN,example.com,DIRECT
dns:
  enable: true
  enhanced-mode: fake-ip
custom-key: keep-me
"#;
        let text = render_override(Some(old), true).unwrap().unwrap();
        let value: Value = serde_yaml_ng::from_str(&text).unwrap();
        let map = value.as_mapping().unwrap();
        assert!(map.contains_key("rules"));
        assert!(map.contains_key("dns"));
        assert_eq!(map.get("custom-key"), Some(&Value::from("keep-me")));
        let tun = map.get("tun").unwrap().as_mapping().unwrap();
        assert_eq!(tun.get("enable"), Some(&Value::Bool(true)));
        assert_eq!(tun.get("device"), Some(&Value::from("LanBridge")));
        assert!(has_enabled_tun(Some(&text)));
        assert!(has_tun_key(Some(&text)));
    }

    #[test]
    fn render_enable_replaces_existing_tun_section_entirely() {
        let old = r#"
rules:
  - MATCH,DIRECT
tun:
  enable: false
  stack: gvisor
  device: Evil
  extra: 1
"#;
        let text = render_override(Some(old), true).unwrap().unwrap();
        let value: Value = serde_yaml_ng::from_str(&text).unwrap();
        let tun = value.as_mapping().unwrap().get("tun").unwrap().as_mapping().unwrap();
        assert_eq!(tun.get("stack"), Some(&Value::from("system")));
        assert_eq!(tun.get("device"), Some(&Value::from("LanBridge")));
        assert!(tun.get("extra").is_none());
    }

    #[test]
    fn render_disable_removes_only_tun_and_deletes_empty_override() {
        let old = r#"
rules:
  - MATCH,DIRECT
tun:
  enable: true
  device: LanBridge
"#;
        let text = render_override(Some(old), false).unwrap().unwrap();
        let value: Value = serde_yaml_ng::from_str(&text).unwrap();
        let map = value.as_mapping().unwrap();
        assert!(!map.contains_key("tun"));
        assert!(map.contains_key("rules"));
        assert!(!has_enabled_tun(Some(&text)));

        let only_tun = "tun:\n  enable: true\n  device: LanBridge\n";
        let cleared = render_override(Some(only_tun), false).unwrap();
        assert_eq!(cleared, None);
        assert!(!has_enabled_tun(cleared.as_deref()));
        assert_eq!(render_override(None, false).unwrap(), None);
    }

    #[test]
    fn invalid_override_returns_readable_error() {
        let err = render_override(Some("rules: [unclosed"), true).unwrap_err();
        assert!(matches!(err, AppError::Tun(_)));
        assert!(err.to_string().contains("解析失败"));
        // 损坏文本中的假 TUN 段不会被当作已启用
        assert!(!has_enabled_tun(Some("tun: [broken")));
        assert!(has_enabled_tun(Some("TUN:\n  ENABLE: true\n")));
        assert!(!has_enabled_tun(Some("tun:\n  enable: false\n")));
        assert!(!has_enabled_tun(None));
        assert!(!has_enabled_tun(Some("")));
    }
}
