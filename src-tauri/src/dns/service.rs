//! DNS 与 Fake-IP 覆写服务（P3-002）。
//!
//! 关键约束：
//! - DNS 覆写保存在 `custom/override.yaml` 的 `dns` 段，与规则 `rules` 段及其它顶层键共存；
//!   写入前与规则共用 `profiles::service::override_lock()` 串行，避免并发读改写互相覆盖；
//! - 仅当新设置经真实 `mihomo -t` 校验通过后，才写入 `override.yaml` 并备份替换 `config.yaml`；
//!   校验或写入失败回滚覆写文件、清理候选，旧运行配置保持不变；
//! - 物化 `dns` 段固定写入 `fallback-filter.geoip: false`，避免核心在校验 / 启动时擅自联网下载
//!   `geoip.metadb`；`listen` 仅允许回环地址（见 `validate`）；
//! - 关闭覆写时仅移除 `dns` 段：`override.yaml` 仍有规则或其它键时保留，否则删除文件。

use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_yaml_ng::{Mapping, Value};

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::Database;
use crate::mihomo::config;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::dns::{DnsPolicyEntry, DnsSaveResult, DnsSettings, DnsState};
use crate::profiles::compose::{parse_top_mapping, validate_structure};
use crate::profiles::service as profile_service;
use crate::profiles::{self, ProfilePaths};

use super::validate;

const DNS_KEY: &str = "dns";

/// 由表单管理的 `dns` 子键；其余子键（如 `respect-rules` / `proxy-server-nameserver`）在
/// 保存时原样保留。
const MANAGED_DNS_KEYS: [&str; 11] = [
    "enable",
    "listen",
    "ipv6",
    "enhanced-mode",
    "fake-ip-range",
    "fake-ip-filter",
    "default-nameserver",
    "nameserver",
    "fallback",
    "nameserver-policy",
    "fallback-filter",
];

fn dns_err(message: impl Into<String>) -> AppError {
    AppError::Dns(message.into())
}

fn map_profile_err(err: AppError) -> AppError {
    match err {
        AppError::Profile(message) => AppError::Dns(message),
        other => other,
    }
}

fn read_override_raw(paths: &ProfilePaths) -> AppResult<Option<String>> {
    let text = profiles::read_optional_text(&paths.override_path())
        .map_err(|err| dns_err(format!("读取用户覆写配置失败：{err}")))?;
    Ok(text.filter(|value| !value.trim().is_empty()))
}

fn write_optional_file(path: &Path, content: Option<&str>) -> io::Result<()> {
    match content {
        Some(text) => profiles::write_text_atomic(path, text),
        None => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        },
    }
}

pub(crate) fn config_modified_after_start(working_dir: &Path, started_at_ms: Option<u64>) -> bool {
    let modified_ms = fs::metadata(working_dir.join(config::RUNTIME_CONFIG_FILE))
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64);
    match (modified_ms, started_at_ms) {
        (Some(modified), Some(started)) => modified > started,
        _ => false,
    }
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

fn list_from_value(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Sequence(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![trimmed.to_string()]
            }
        }
        _ => Vec::new(),
    }
}

fn string_sequence(items: &[String]) -> Value {
    Value::Sequence(items.iter().map(|item| Value::from(item.clone())).collect())
}

fn policy_from_value(value: Option<&Value>) -> Vec<DnsPolicyEntry> {
    let Some(Value::Mapping(map)) = value else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for (key, item) in map {
        let Some(domain) = key.as_str() else {
            continue;
        };
        let servers = match item {
            Value::String(text) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    Vec::new()
                } else {
                    vec![trimmed.to_string()]
                }
            }
            Value::Sequence(_) => list_from_value(Some(item)),
            _ => Vec::new(),
        };
        entries.push(DnsPolicyEntry {
            domain: domain.to_string(),
            servers,
        });
    }
    entries
}

/// 从 `override.yaml` `dns` 映射解析表单字段（缺失字段回退到标准默认值）。
fn settings_from_mapping(map: &Mapping) -> DnsSettings {
    let default = DnsSettings::default();
    let text_field = |key: &str, fallback: &str| {
        mapping_get_ci(map, key)
            .and_then(Value::as_str)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| fallback.to_string())
    };
    DnsSettings {
        enhanced_mode: text_field("enhanced-mode", &default.enhanced_mode).to_ascii_lowercase(),
        listen: text_field("listen", &default.listen),
        ipv6: mapping_get_ci(map, "ipv6")
            .and_then(Value::as_bool)
            .unwrap_or(default.ipv6),
        default_nameserver: list_from_value(mapping_get_ci(map, "default-nameserver")),
        nameserver: list_from_value(mapping_get_ci(map, "nameserver")),
        fallback: list_from_value(mapping_get_ci(map, "fallback")),
        fake_ip_range: text_field("fake-ip-range", &default.fake_ip_range),
        fake_ip_filter: list_from_value(mapping_get_ci(map, "fake-ip-filter")),
        nameserver_policy: policy_from_value(mapping_get_ci(map, "nameserver-policy")),
    }
}

/// 从覆写文本解析当前 DNS 覆写状态（`dns` 段不存在或 `enable: false` 视为未启用）。
fn parse_dns_from_override(override_text: Option<&str>) -> AppResult<(bool, DnsSettings)> {
    let Some(text) = override_text.filter(|text| !text.trim().is_empty()) else {
        return Ok((false, DnsSettings::default()));
    };
    let map = parse_top_mapping(text, "用户覆写配置").map_err(|err| dns_err(err.to_string()))?;
    let Some(value) = mapping_get_ci(&map, DNS_KEY) else {
        return Ok((false, DnsSettings::default()));
    };
    let Some(dns_map) = value.as_mapping() else {
        return Ok((false, DnsSettings::default()));
    };
    let enabled = mapping_get_ci(dns_map, "enable")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if !enabled {
        return Ok((false, DnsSettings::default()));
    }
    Ok((true, settings_from_mapping(dns_map)))
}

/// 构造物化后的 `dns` 映射：写入受管字段与 `fallback-filter.geoip: false`，保留未知子键。
fn dns_value(settings: &DnsSettings, existing: Option<&Mapping>) -> Value {
    let mut out = Mapping::new();
    out.insert(Value::from("enable"), Value::Bool(true));
    out.insert(Value::from("listen"), Value::from(settings.listen.clone()));
    out.insert(Value::from("ipv6"), Value::Bool(settings.ipv6));
    out.insert(
        Value::from("enhanced-mode"),
        Value::from(settings.enhanced_mode.clone()),
    );
    out.insert(
        Value::from("fake-ip-range"),
        Value::from(settings.fake_ip_range.clone()),
    );
    if !settings.fake_ip_filter.is_empty() {
        out.insert(
            Value::from("fake-ip-filter"),
            string_sequence(&settings.fake_ip_filter),
        );
    }
    if !settings.default_nameserver.is_empty() {
        out.insert(
            Value::from("default-nameserver"),
            string_sequence(&settings.default_nameserver),
        );
    }
    out.insert(
        Value::from("nameserver"),
        string_sequence(&settings.nameserver),
    );
    if !settings.fallback.is_empty() {
        out.insert(Value::from("fallback"), string_sequence(&settings.fallback));
    }
    if !settings.nameserver_policy.is_empty() {
        let mut policy = Mapping::new();
        for entry in &settings.nameserver_policy {
            policy.insert(
                Value::from(entry.domain.clone()),
                string_sequence(&entry.servers),
            );
        }
        out.insert(Value::from("nameserver-policy"), Value::Mapping(policy));
    }

    // 保留已有 fallback-filter 的其它子键，但强制关闭 geoip，避免校验 / 启动时联网下载 geodata
    let mut fallback_filter = Mapping::new();
    if let Some(existing) = existing {
        if let Some(Value::Mapping(previous)) = mapping_get_ci(existing, "fallback-filter") {
            for (key, value) in previous {
                let is_geoip = key
                    .as_str()
                    .map(|name| name.eq_ignore_ascii_case("geoip"))
                    .unwrap_or(false);
                if !is_geoip {
                    fallback_filter.insert(key.clone(), value.clone());
                }
            }
        }
    }
    fallback_filter.insert(Value::from("geoip"), Value::Bool(false));
    out.insert(Value::from("fallback-filter"), Value::Mapping(fallback_filter));

    // 保留已有 dns 段中不由表单管理的未知子键
    if let Some(existing) = existing {
        for (key, value) in existing {
            let Some(name) = key.as_str() else {
                continue;
            };
            if MANAGED_DNS_KEYS
                .iter()
                .any(|managed| name.eq_ignore_ascii_case(managed))
            {
                continue;
            }
            out.insert(key.clone(), value.clone());
        }
    }
    Value::Mapping(out)
}

/// 生成新的 `override.yaml` 文本（保留 `rules` 与其它顶层键；`settings = None` 时移除 `dns` 段）。
fn render_override_text(
    old_override_raw: Option<&str>,
    settings: Option<&DnsSettings>,
) -> AppResult<Option<String>> {
    let mut map = match old_override_raw.filter(|text| !text.trim().is_empty()) {
        Some(text) => {
            parse_top_mapping(text, "用户覆写配置").map_err(|err| dns_err(err.to_string()))?
        }
        None => Mapping::new(),
    };
    let existing_dns = take_key_ci(&mut map, DNS_KEY).and_then(|value| value.as_mapping().cloned());
    validate_structure(&map, "用户覆写配置").map_err(|err| dns_err(err.to_string()))?;
    if let Some(settings) = settings {
        map.insert(
            Value::from(DNS_KEY),
            dns_value(settings, existing_dns.as_ref()),
        );
    }
    if map.is_empty() {
        return Ok(None);
    }
    let yaml = serde_yaml_ng::to_string(&Value::Mapping(map))
        .map_err(|err| dns_err(format!("序列化用户覆写配置失败：{err}")))?;
    Ok(Some(yaml))
}

struct ActiveProfile {
    name: Option<String>,
    source: Option<String>,
    subscription_dns_present: bool,
}

fn source_has_dns(text: &str) -> bool {
    serde_yaml_ng::from_str::<Value>(text)
        .ok()
        .and_then(|value| value.as_mapping().cloned())
        .map(|map| {
            map.keys().any(|key| {
                key.as_str()
                    .map(|name| name.eq_ignore_ascii_case(DNS_KEY))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// 读取当前启用配置（名称 + 源文件文本 + 源文件是否自带 `dns` 键）。
fn load_active_profile(paths: &ProfilePaths, db: &Database) -> AppResult<ActiveProfile> {
    let Some(record) = db
        .list_profiles()
        .map_err(AppError::from)?
        .into_iter()
        .find(|record| record.enabled)
    else {
        return Ok(ActiveProfile {
            name: None,
            source: None,
            subscription_dns_present: false,
        });
    };
    if !profiles::is_safe_profile_id(&record.id) {
        return Err(dns_err("当前启用配置的标识无效"));
    }
    let source = match profiles::read_optional_text(&paths.source_path(&record.id)) {
        Ok(Some(text)) => text,
        Ok(None) => {
            return Err(dns_err(
                "当前启用配置缺少源配置文件，请重新导入或更新该配置",
            ))
        }
        Err(err) => return Err(dns_err(format!("读取启用配置源文件失败：{err}"))),
    };
    let subscription_dns_present = source_has_dns(&source);
    Ok(ActiveProfile {
        name: Some(record.name),
        source: Some(source),
        subscription_dns_present,
    })
}

/// DNS 诊断读取的配置快照（只读；不写 `override.yaml` / `config.yaml` / 数据库）。
#[derive(Debug, Clone)]
pub(crate) struct DnsConfigSnapshot {
    /// `override.yaml` 是否启用了 `dns` 覆写段
    pub override_enabled: bool,
    /// 按当前启用配置 + 覆写 + 链式代理合成的候选运行配置文本（最新保存的设置）
    pub candidate_config: String,
    /// 当前磁盘上的运行配置文本（`mihomo/config.yaml`；不存在时为 None）
    pub runtime_config: Option<String>,
}

/// 在 `override_lock()` 内读取 DNS 诊断所需的配置快照，读取完成即释放锁。
pub(crate) fn snapshot_config(
    paths: &ProfilePaths,
    db: &Database,
) -> AppResult<DnsConfigSnapshot> {
    let _guard = profile_service::override_lock();
    let working_dir = paths.working_dir();
    let active = load_active_profile(paths, db)?;
    let override_raw = read_override_raw(paths)?;
    let (override_enabled, _settings) = parse_dns_from_override(override_raw.as_deref())?;
    let secret = profile_service::current_or_new_secret(&working_dir);
    let candidate_config = crate::chain::service::compose_candidate_with_chains(
        db,
        active.source.as_deref(),
        override_raw.as_deref(),
        &secret,
    )
    .map_err(map_profile_err)?;
    let runtime_config =
        profile_service::read_current_config(&working_dir).map_err(map_profile_err)?;
    Ok(DnsConfigSnapshot {
        override_enabled,
        candidate_config,
        runtime_config,
    })
}

/// 读取 DNS 设置与当前运行状态（是否启用覆写、来源、核心运行 / 是否需重启）。
pub fn get_dns_state(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
) -> AppResult<DnsState> {
    let _guard = profile_service::override_lock();
    let working_dir = paths.working_dir();
    let active = load_active_profile(paths, db)?;
    let override_raw = read_override_raw(paths)?;
    let (override_enabled, settings) = parse_dns_from_override(override_raw.as_deref())?;

    let secret = profile_service::current_or_new_secret(&working_dir);
    let candidate = crate::chain::service::compose_candidate_with_chains(
        db,
        active.source.as_deref(),
        override_raw.as_deref(),
        &secret,
    )
    .map_err(map_profile_err)?;
    let existing_config = profile_service::read_current_config(&working_dir).map_err(map_profile_err)?;
    let status = manager.status();
    let core_running = status.running;
    let differs = existing_config.as_deref() != Some(candidate.as_str());
    let restart_required = core_running
        && (differs || config_modified_after_start(&working_dir, status.started_at_ms));

    Ok(DnsState {
        override_enabled,
        settings,
        active_profile_name: active.name,
        subscription_dns_present: active.subscription_dns_present,
        core_running,
        restart_required,
        updated_at_ms: now_ms(),
    })
}

/// 保存（`new_settings = Some`）或关闭（`None`）DNS 覆写的统一提交路径。
fn commit_dns(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    new_settings: Option<&DnsSettings>,
) -> AppResult<DnsSaveResult> {
    let _guard = profile_service::override_lock();
    let old_override_raw = read_override_raw(paths)?;
    let normalized = match new_settings {
        Some(settings) => Some(validate::normalize_dns_settings(settings).map_err(dns_err)?),
        None => None,
    };
    let new_override_text = render_override_text(old_override_raw.as_deref(), normalized.as_ref())?;

    let working_dir = paths.working_dir();
    let active = load_active_profile(paths, db)?;
    let secret = profile_service::current_or_new_secret(&working_dir);
    let candidate = crate::chain::service::compose_candidate_with_chains(
        db,
        active.source.as_deref(),
        new_override_text.as_deref(),
        &secret,
    )
    .map_err(map_profile_err)?;
    let existing_config = profile_service::read_current_config(&working_dir).map_err(map_profile_err)?;

    // 仅当运行配置内容变化时才做真实 mihomo -t 校验与替换
    let candidate_path = if existing_config.as_deref() != Some(candidate.as_str()) {
        Some(
            profile_service::prepare_validated_candidate(&working_dir, &candidate)
                .map_err(map_profile_err)?,
        )
    } else {
        None
    };

    let override_changed = old_override_raw != new_override_text;
    if override_changed {
        if let Err(err) = write_optional_file(&paths.override_path(), new_override_text.as_deref())
        {
            if let Some(path) = &candidate_path {
                let _ = fs::remove_file(path);
            }
            return Err(dns_err(format!("保存用户覆写配置失败：{err}")));
        }
    }

    let mut runtime_config_changed = false;
    if let Some(path) = candidate_path.as_deref() {
        match profile_service::install_validated_candidate(
            &working_dir,
            path,
            &candidate,
            existing_config.as_deref(),
        ) {
            Ok(changed) => runtime_config_changed = changed,
            Err(err) => {
                if override_changed {
                    let _ = write_optional_file(&paths.override_path(), old_override_raw.as_deref());
                }
                let _ = fs::remove_file(path);
                return Err(map_profile_err(err));
            }
        }
    }

    let status = manager.status();
    let core_running = status.running;
    let restart_required = core_running
        && (runtime_config_changed
            || config_modified_after_start(&working_dir, status.started_at_ms));
    let state = DnsState {
        override_enabled: normalized.is_some(),
        settings: normalized.unwrap_or_default(),
        active_profile_name: active.name,
        subscription_dns_present: active.subscription_dns_present,
        core_running,
        restart_required,
        updated_at_ms: now_ms(),
    };
    Ok(DnsSaveResult {
        state,
        runtime_config_changed,
        restart_required,
    })
}

/// 保存 DNS 覆写设置（先经格式校验与真实 `mihomo -t`，通过后写入覆写层与运行配置）。
pub fn save_dns_settings(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    settings: &DnsSettings,
) -> AppResult<DnsSaveResult> {
    commit_dns(paths, db, manager, Some(settings))
}

/// 关闭 DNS 覆写：移除 `override.yaml` 的 `dns` 段（保留规则等其它键），恢复订阅 / 内核默认 DNS。
pub fn clear_dns_override(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
) -> AppResult<DnsSaveResult> {
    commit_dns(paths, db, manager, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;
    use crate::profiles::service as profile_svc;
    use crate::rules::service as rules_svc;
    use std::path::PathBuf;

    const SOURCE: &str = r#"
proxies:
  - name: "Node A"
    type: http
    server: 127.0.0.1
    port: 9
proxy-groups:
  - name: "My Group"
    type: select
    proxies:
      - "Node A"
      - DIRECT
rules:
  - DOMAIN-SUFFIX,sub.example,DIRECT
  - MATCH,DIRECT
"#;

    struct TestEnv {
        dir: PathBuf,
        db: Database,
        paths: ProfilePaths,
        manager: MihomoProcessManager,
    }

    impl TestEnv {
        fn new(tag: &str) -> Self {
            let dir = unique_temp_dir(&format!("dns-svc-{tag}"));
            let db = Database::open(&dir).expect("open temp db");
            let paths = ProfilePaths::new(&dir);
            Self {
                dir,
                db,
                paths,
                manager: MihomoProcessManager::new(),
            }
        }

        fn with_enabled_profile(tag: &str) -> Self {
            let env = Self::new(tag);
            let summary = profile_svc::import_local_profile(&env.paths, &env.db, "测试配置", SOURCE)
                .expect("import local profile");
            profile_svc::enable_profile(&env.paths, &env.db, &summary.id, false)
                .expect("enable profile");
            env
        }

        fn runtime_config(&self) -> String {
            fs::read_to_string(self.paths.runtime_config_path()).unwrap_or_default()
        }

        fn override_text(&self) -> Option<String> {
            fs::read_to_string(self.paths.override_path()).ok()
        }

        fn state(&self) -> DnsState {
            get_dns_state(&self.paths, &self.db, &self.manager).expect("dns state")
        }

        fn set_override(&self, text: &str) {
            profiles::write_text_atomic(&self.paths.override_path(), text).expect("write override");
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn redir_settings() -> DnsSettings {
        DnsSettings {
            enhanced_mode: "redir-host".to_string(),
            listen: "127.0.0.1:1053".to_string(),
            ipv6: false,
            default_nameserver: vec!["223.5.5.5".to_string()],
            nameserver: vec!["127.0.0.1:15353".to_string()],
            fallback: vec!["127.0.0.1:15354".to_string()],
            fake_ip_range: "198.18.0.1/16".to_string(),
            fake_ip_filter: vec!["*.lan".to_string()],
            nameserver_policy: vec![DnsPolicyEntry {
                domain: "+.example.com".to_string(),
                servers: vec!["127.0.0.1:15354".to_string()],
            }],
        }
    }

    fn config_yaml(env: &TestEnv) -> Value {
        serde_yaml_ng::from_str(&env.runtime_config()).expect("runtime config yaml")
    }

    fn override_yaml(env: &TestEnv) -> Value {
        serde_yaml_ng::from_str(&env.override_text().expect("override exists")).expect("override yaml")
    }

    #[test]
    fn save_materializes_dns_next_to_rules_and_clear_keeps_rules() {
        let env = TestEnv::with_enabled_profile("coexist");
        let created = rules_svc::create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN-SUFFIX",
            "user.example",
            "DIRECT",
            true,
            false,
        )
        .expect("create rule");
        assert!(created.runtime_config_changed);
        let backups_before = profile_svc::list_config_backups(&env.paths).len();

        let saved = save_dns_settings(&env.paths, &env.db, &env.manager, &redir_settings())
            .expect("save dns");
        assert!(saved.runtime_config_changed);
        assert!(!saved.restart_required, "核心未运行不需要重启");
        assert!(saved.state.override_enabled);
        assert_eq!(saved.state.active_profile_name.as_deref(), Some("测试配置"));
        assert!(!saved.state.subscription_dns_present);
        assert_eq!(saved.state.settings.enhanced_mode, "redir-host");
        assert_eq!(
            saved.state.settings.nameserver_policy[0].domain,
            "+.example.com"
        );

        let override_doc = override_yaml(&env);
        let override_map = override_doc.as_mapping().unwrap();
        assert!(
            override_map.contains_key(Value::from("rules")),
            "保存 DNS 不得丢失用户规则段"
        );
        let dns = override_map
            .get(Value::from("dns"))
            .and_then(Value::as_mapping)
            .expect("override dns mapping");
        assert_eq!(dns.get(Value::from("enable")).and_then(Value::as_bool), Some(true));
        assert_eq!(
            dns.get(Value::from("listen")).and_then(Value::as_str),
            Some("127.0.0.1:1053")
        );
        assert_eq!(
            dns.get(Value::from("enhanced-mode")).and_then(Value::as_str),
            Some("redir-host")
        );
        let filter = dns
            .get(Value::from("fallback-filter"))
            .and_then(Value::as_mapping)
            .expect("fallback-filter");
        assert_eq!(
            filter.get(Value::from("geoip")).and_then(Value::as_bool),
            Some(false),
            "必须显式关闭 fallback-filter.geoip 以避免联网下载 geodata"
        );
        assert_eq!(
            dns.get(Value::from("nameserver-policy"))
                .and_then(Value::as_mapping)
                .and_then(|policy| policy.get(Value::from("+.example.com")))
                .and_then(Value::as_sequence)
                .and_then(|items| items.first())
                .and_then(Value::as_str),
            Some("127.0.0.1:15354")
        );

        let config = config_yaml(&env);
        let config_map = config.as_mapping().unwrap();
        assert!(config_map.get(Value::from("dns")).is_some());
        assert_eq!(
            config_map
                .get(Value::from("rules"))
                .and_then(Value::as_sequence)
                .map(|items| items.len()),
            Some(3),
            "配置仍包含 1 条用户规则 + 2 条订阅规则"
        );
        assert!(
            profile_svc::list_config_backups(&env.paths).len() > backups_before,
            "替换运行配置前应自动备份"
        );

        // 保存 DNS 后再改规则：dns 段不应被规则写入覆盖
        let created_second = rules_svc::create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN",
            "second.example",
            "DIRECT",
            true,
            false,
        )
        .expect("create second rule");
        assert!(created_second.runtime_config_changed);
        let override_after_rule = override_yaml(&env);
        assert!(override_after_rule
            .as_mapping()
            .unwrap()
            .get(Value::from("dns"))
            .is_some());
        let state_after_rule = env.state();
        assert!(state_after_rule.override_enabled);
        assert_eq!(state_after_rule.settings.nameserver, vec!["127.0.0.1:15353"]);

        // 关闭覆写：仅移除 dns 段，规则保留
        let cleared = clear_dns_override(&env.paths, &env.db, &env.manager).expect("clear dns");
        assert!(cleared.runtime_config_changed);
        assert!(!cleared.state.override_enabled);
        assert_eq!(cleared.state.settings, DnsSettings::default());
        let override_after_clear = override_yaml(&env);
        assert!(override_after_clear
            .as_mapping()
            .unwrap()
            .get(Value::from("dns"))
            .is_none());
        assert!(override_after_clear
            .as_mapping()
            .unwrap()
            .get(Value::from("rules"))
            .is_some());
        assert!(config_yaml(&env)
            .as_mapping()
            .unwrap()
            .get(Value::from("dns"))
            .is_none());
    }

    #[test]
    fn clearing_last_override_key_removes_file_and_invalid_input_keeps_files() {
        let env = TestEnv::with_enabled_profile("clear");
        save_dns_settings(&env.paths, &env.db, &env.manager, &redir_settings()).expect("save dns");
        let override_before = env.override_text();
        let config_before = env.runtime_config();

        let mut invalid = redir_settings();
        invalid.listen = "0.0.0.0:1053".to_string();
        let err = save_dns_settings(&env.paths, &env.db, &env.manager, &invalid)
            .expect_err("lan listen must be rejected");
        assert!(matches!(err, AppError::Dns(_)));
        assert!(err.to_string().contains("仅允许回环地址 127.0.0.1"), "{err}");
        assert_eq!(env.override_text(), override_before);
        assert_eq!(env.runtime_config(), config_before);

        let mut empty_ns = redir_settings();
        empty_ns.nameserver = vec![];
        let err = save_dns_settings(&env.paths, &env.db, &env.manager, &empty_ns)
            .expect_err("empty nameserver must be rejected");
        assert!(err.to_string().contains("至少需要 1 个 DNS 服务器"), "{err}");

        clear_dns_override(&env.paths, &env.db, &env.manager).expect("clear dns");
        assert!(
            env.override_text().is_none(),
            "既无规则又无其它覆写键时应删除 override.yaml"
        );
    }

    #[test]
    fn real_mihomo_failure_rolls_back_override_and_keeps_runtime_config() {
        let env = TestEnv::with_enabled_profile("rollback");
        // 手工写入引用不存在策略的规则：格式与 DNS 校验都能通过，但真实 mihomo -t 会拒绝
        env.set_override("rules:\n  - MATCH,GhostPolicy\n");
        let override_before = env.override_text();
        let config_before = env.runtime_config();

        let err = save_dns_settings(&env.paths, &env.db, &env.manager, &redir_settings())
            .expect_err("mihomo -t should reject unknown policy");
        assert!(matches!(err, AppError::Dns(_)));
        let text = err.to_string();
        assert!(
            text.contains("GhostPolicy") || text.contains("校验"),
            "错误应包含真实校验原因：{text}"
        );
        assert_eq!(
            env.override_text(),
            override_before,
            "校验失败不得修改 override.yaml"
        );
        assert_eq!(
            env.runtime_config(),
            config_before,
            "校验失败不得替换 config.yaml"
        );
        assert!(
            !env.paths.working_dir().join("config.yaml.candidate").exists(),
            "失败后应清理候选文件"
        );
    }

    #[test]
    fn dns_without_enabled_profile_applies_and_preserves_unknown_keys() {
        let env = TestEnv::new("no-profile");
        let initial = env.state();
        assert!(!initial.override_enabled);
        assert_eq!(initial.active_profile_name, None);
        assert_eq!(initial.settings, DnsSettings::default());

        let saved = save_dns_settings(&env.paths, &env.db, &env.manager, &redir_settings())
            .expect("save dns without profile");
        assert!(saved.runtime_config_changed);
        assert!(saved.state.override_enabled);
        assert_eq!(saved.state.active_profile_name, None);
        let config = config_yaml(&env);
        assert!(config.as_mapping().unwrap().get(Value::from("dns")).is_some());
        assert!(env.override_text().unwrap().contains("nameserver"));

        // 手工在 dns 段添加未知键 / fallback-filter 其它键：再次保存应保留
        env.set_override(
            "dns:\n  enable: true\n  nameserver:\n    - 1.1.1.1\n  respect-rules: true\n  proxy-server-nameserver:\n    - 223.5.5.5\n  fallback-filter:\n    geoip: true\n    ipcidr:\n      - 240.0.0.0/4\n",
        );
        let mut updated = redir_settings();
        updated.enhanced_mode = "fake-ip".to_string();
        let saved_again = save_dns_settings(&env.paths, &env.db, &env.manager, &updated)
            .expect("save with unknown keys");
        assert_eq!(saved_again.state.settings.enhanced_mode, "fake-ip");
        let override_doc = override_yaml(&env);
        let dns = override_doc
            .as_mapping()
            .unwrap()
            .get(Value::from("dns"))
            .and_then(Value::as_mapping)
            .unwrap();
        assert_eq!(
            dns.get(Value::from("respect-rules")).and_then(Value::as_bool),
            Some(true),
            "未知 dns 子键应保留"
        );
        let filter = dns
            .get(Value::from("fallback-filter"))
            .and_then(Value::as_mapping)
            .unwrap();
        assert_eq!(filter.get(Value::from("geoip")).and_then(Value::as_bool), Some(false));
        assert!(filter.get(Value::from("ipcidr")).is_some(), "其它 fallback-filter 键应保留");
    }

    #[test]
    fn subscription_dns_is_reported_and_only_present_when_source_has_dns() {
        let env = TestEnv::with_enabled_profile("sub-dns");
        assert!(!env.state().subscription_dns_present);
        let with_dns = format!("{SOURCE}\ndns:\n  enable: true\n  nameserver:\n    - 223.5.5.5\n");
        let summary = profile_svc::import_local_profile(&env.paths, &env.db, "含 DNS 订阅", &with_dns)
            .expect("import profile with dns");
        profile_svc::enable_profile(&env.paths, &env.db, &summary.id, false)
            .expect("enable profile with dns");
        let state = env.state();
        assert!(state.subscription_dns_present);
        assert_eq!(state.active_profile_name.as_deref(), Some("含 DNS 订阅"));
        assert!(!state.override_enabled);
    }
}
