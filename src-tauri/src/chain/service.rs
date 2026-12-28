//! 链式代理服务（P4-001）：校验、物化、真实 `mihomo -t` 校验、原子提交与状态查询。
//!
//! 关键约束：
//! - `chain_configs` 是链路定义的唯一来源；链路在运行配置合成阶段（三层合并之后）物化为派生节点
//!   （`dialer-proxy` 串接）与 `select` 链代理组，不写入 `custom/override.yaml`；
//! - 所有写操作先合成候选运行配置并执行真实 `mihomo -t`，失败时不改数据库、不替换 `config.yaml`；
//! - 校验通过后：单事务整表替换 `chain_configs` → 备份并原子替换 `config.yaml`；文件替换失败回滚数据库；
//! - 其余运行配置合成路径（配置启用 / 更新 / 规则 / DNS / TUN / 恢复）通过
//!   [`compose_candidate_with_chains`] 统一带上已启用的链路；
//! - 引用缺失或派生名冲突的链路在合成时跳过并在状态中给出原因，不阻断配置更新。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde_yaml_ng::Value;
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::chains::UnsupportedChain;
use crate::database::Database;
use crate::mihomo::config;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::chain::{
    ChainChangeResult, ChainConfig, ChainDefinition, ChainProxyOption, ChainState, ChainView,
    UnsupportedChainView, CHAIN_DEFINITION_VERSION, MAX_CHAIN_HOPS, MAX_CHAINS,
};
use crate::profiles::service as profile_service;
use crate::profiles::{self, ProfilePaths};

use super::materialize::{plan_chains, ChainStatus};
use super::validate::{derived_names, normalize_structure};

fn chain_err(message: impl Into<String>) -> AppError {
    AppError::Chain(message.into())
}

fn map_profile_err(err: AppError) -> AppError {
    match err {
        AppError::Profile(message) => AppError::Chain(message),
        other => other,
    }
}

/// 合成运行配置并叠加当前启用的链式代理（供所有运行配置合成路径共用）。
///
/// `base` 为三层合并结果；未配置任何链路时原样返回（不重写 YAML）。
pub(crate) fn compose_candidate_with_chains(
    db: &Database,
    source: Option<&str>,
    override_text: Option<&str>,
    secret: &str,
) -> AppResult<String> {
    let base = profile_service::compose_candidate(source, override_text, secret)?;
    let chains = db.list_chain_configs().map_err(AppError::from)?;
    if chains.is_empty() {
        return Ok(base);
    }
    let plan = plan_chains(&base, &chains).map_err(chain_err)?;
    Ok(plan.yaml)
}

pub(crate) struct BaseContext {
    pub(crate) active_profile_name: Option<String>,
    pub(crate) base_candidate: String,
    pub(crate) proxies: Vec<ChainProxyOption>,
    pub(crate) proxy_names: HashSet<String>,
    pub(crate) group_names: HashSet<String>,
}

fn load_active_source(paths: &ProfilePaths, db: &Database) -> AppResult<(Option<String>, Option<String>)> {
    let Some(record) = db
        .list_profiles()
        .map_err(AppError::from)?
        .into_iter()
        .find(|record| record.enabled)
    else {
        return Ok((None, None));
    };
    if !profiles::is_safe_profile_id(&record.id) {
        return Err(chain_err("当前启用配置的标识无效"));
    }
    match profiles::read_optional_text(&paths.source_path(&record.id)) {
        Ok(Some(text)) => Ok((Some(record.name), Some(text))),
        Ok(None) => Err(chain_err(
            "当前启用配置缺少源配置文件，请重新导入或更新该配置",
        )),
        Err(err) => Err(chain_err(format!("读取启用配置源文件失败：{err}"))),
    }
}

fn config_inventory(
    candidate: &str,
) -> AppResult<(Vec<ChainProxyOption>, HashSet<String>, HashSet<String>)> {
    let value: Value = serde_yaml_ng::from_str(candidate)
        .map_err(|err| chain_err(format!("解析当前运行配置失败：{err}")))?;
    let map = value
        .as_mapping()
        .ok_or_else(|| chain_err("当前运行配置格式无效，无法读取可选节点"))?;

    let sequence_of = |key: &str| -> Vec<Value> {
        map.iter()
            .find(|(name, _)| {
                name.as_str()
                    .map(|text| text.eq_ignore_ascii_case(key))
                    .unwrap_or(false)
            })
            .and_then(|(_, value)| value.as_sequence())
            .cloned()
            .unwrap_or_default()
    };

    let mut proxies = Vec::new();
    let mut proxy_names = HashSet::new();
    for item in sequence_of("proxies") {
        let Some(entry) = item.as_mapping() else { continue };
        let Some(name) = entry.get("name").and_then(Value::as_str) else { continue };
        let trimmed = name.trim();
        if trimmed.is_empty() || !proxy_names.insert(trimmed.to_string()) {
            continue;
        }
        let kind = entry
            .get("type")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or("unknown")
            .to_string();
        proxies.push(ChainProxyOption {
            name: trimmed.to_string(),
            kind,
        });
    }

    let mut group_names = HashSet::new();
    for item in sequence_of("proxy-groups") {
        if let Some(name) = item
            .as_mapping()
            .and_then(|entry| entry.get("name"))
            .and_then(Value::as_str)
        {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                group_names.insert(trimmed.to_string());
            }
        }
    }

    Ok((proxies, proxy_names, group_names))
}

pub(crate) fn load_base(paths: &ProfilePaths, db: &Database) -> AppResult<BaseContext> {
    let (active_profile_name, source) = load_active_source(paths, db)?;
    let override_text = profile_service::read_override_text(paths).map_err(map_profile_err)?;
    let secret = profile_service::current_or_new_secret(&paths.working_dir());
    let base_candidate =
        profile_service::compose_candidate(source.as_deref(), override_text.as_deref(), &secret)
            .map_err(map_profile_err)?;
    let (proxies, proxy_names, group_names) = config_inventory(&base_candidate)?;
    Ok(BaseContext {
        active_profile_name,
        base_candidate,
        proxies,
        proxy_names,
        group_names,
    })
}

fn config_modified_after_start(working_dir: &Path, started_at_ms: Option<u64>) -> bool {
    let modified_ms = fs::metadata(working_dir.join(config::RUNTIME_CONFIG_FILE))
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64);
    match (modified_ms, started_at_ms) {
        (Some(modified), Some(started)) => modified > started,
        _ => false,
    }
}

fn build_state(
    chains: &[ChainConfig],
    base: &BaseContext,
    statuses: &[ChainStatus],
    core_running: bool,
    restart_required: bool,
    unsupported: &[UnsupportedChain],
) -> ChainState {
    let by_id: HashMap<&str, &ChainStatus> =
        statuses.iter().map(|status| (status.id.as_str(), status)).collect();
    let views = chains
        .iter()
        .map(|chain| {
            let derived = derived_names(&chain.name, chain.definition.hops.len());
            let status = by_id.get(chain.id.as_str()).copied();
            ChainView {
                id: chain.id.clone(),
                name: chain.name.clone(),
                enabled: chain.enabled,
                hops: chain.definition.hops.clone(),
                exit_node: chain.definition.exit_node.clone(),
                group_name: status
                    .map(|item| item.group_name.clone())
                    .unwrap_or(derived.group),
                effective: status.map(|item| item.effective).unwrap_or(false),
                warning: status.and_then(|item| item.warning.clone()),
                missing_refs: status
                    .map(|item| item.missing_refs.clone())
                    .unwrap_or_default(),
                created_at: chain.created_at,
                updated_at: chain.updated_at,
            }
        })
        .collect();
    ChainState {
        chains: views,
        unsupported_chains: unsupported
            .iter()
            .map(|item| UnsupportedChainView {
                id: item.id.clone(),
                name: item.name.clone(),
                version: item.version,
                reason: item.reason.clone(),
            })
            .collect(),
        available_proxies: base.proxies.clone(),
        active_profile_name: base.active_profile_name.clone(),
        core_running,
        restart_required,
        chain_limit: MAX_CHAINS as u32,
        max_hops: MAX_CHAIN_HOPS as u32,
        updated_at_ms: now_ms(),
    }
}

/// 读取链式代理页完整状态（只读；不修改任何文件）。
pub fn get_chains_state(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
) -> AppResult<ChainState> {
    let _guard = profile_service::override_lock();
    let (chains, unsupported) = db
        .list_chain_configs_with_unsupported()
        .map_err(AppError::from)?;
    let base = load_base(paths, db)?;
    let plan = plan_chains(&base.base_candidate, &chains).map_err(chain_err)?;
    let working_dir = paths.working_dir();
    let status = manager.status();
    let core_running = status.running;
    let differs = profile_service::read_current_config(&working_dir)
        .map_err(map_profile_err)?
        .as_deref()
        != Some(plan.yaml.as_str());
    let restart_required = core_running
        && (differs || config_modified_after_start(&working_dir, status.started_at_ms));
    Ok(build_state(
        &chains,
        &base,
        &plan.statuses,
        core_running,
        restart_required,
        &unsupported,
    ))
}

/// 规范化全部链路结构并校验链路名称唯一、派生名称互不冲突；对 `strict_ids` 中启用的链路额外
/// 校验引用节点存在且派生名称不与当前配置冲突。
fn normalize_and_validate(
    chains: &mut [ChainConfig],
    base: &BaseContext,
    strict_ids: &HashSet<String>,
) -> AppResult<()> {
    if chains.len() > MAX_CHAINS {
        return Err(chain_err(format!(
            "链式代理数量不能超过 {MAX_CHAINS} 条"
        )));
    }

    let mut names: HashSet<String> = HashSet::new();
    for chain in chains.iter_mut() {
        let (name, hops, exit_node) =
            normalize_structure(&chain.name, &chain.definition.hops, &chain.definition.exit_node)
                .map_err(chain_err)?;
        chain.name = name;
        chain.definition.version = CHAIN_DEFINITION_VERSION;
        chain.definition.hops = hops;
        chain.definition.exit_node = exit_node;
        if !names.insert(chain.name.to_lowercase()) {
            return Err(chain_err(format!(
                "已存在同名链路「{}」，链路名称不能重复",
                chain.name
            )));
        }
    }

    let mut derived_owner: HashMap<String, String> = HashMap::new();
    for chain in chains.iter() {
        let derived = derived_names(&chain.name, chain.definition.hops.len());
        for name in std::iter::once(&derived.group)
            .chain(derived.hops.iter())
            .chain(std::iter::once(&derived.exit))
        {
            if let Some(owner) = derived_owner.insert(name.clone(), chain.id.clone()) {
                if owner != chain.id {
                    return Err(chain_err(format!(
                        "链路「{}」的派生名称「{name}」与其它链路的派生名称冲突，请调整链路名称",
                        chain.name
                    )));
                }
            }
        }
    }

    for chain in chains.iter() {
        if !chain.enabled || !strict_ids.contains(&chain.id) {
            continue;
        }
        let derived = derived_names(&chain.name, chain.definition.hops.len());
        let mut missing: Vec<String> = Vec::new();
        for node in chain
            .definition
            .hops
            .iter()
            .chain(std::iter::once(&chain.definition.exit_node))
        {
            if !base.proxy_names.contains(node) && !missing.contains(node) {
                missing.push(node.clone());
            }
        }
        if !missing.is_empty() {
            return Err(chain_err(format!(
                "链路「{}」引用的节点不存在：{}（请从当前启用配置的节点中选择，或先启用包含这些节点的配置）",
                chain.name,
                missing.join("、")
            )));
        }
        let conflict = std::iter::once(&derived.group)
            .chain(derived.hops.iter())
            .chain(std::iter::once(&derived.exit))
            .find(|name| base.proxy_names.contains(*name) || base.group_names.contains(*name))
            .cloned();
        if let Some(name) = conflict {
            return Err(chain_err(format!(
                "链路「{}」的派生名称「{name}」与当前配置中的代理 / 代理组重名，请修改链路名称",
                chain.name
            )));
        }
    }
    Ok(())
}

/// 链路写操作统一提交入口：内存修改 → 规范化 / 校验 → 合成候选（含链）→
/// 仅当运行配置变化时真实 `mihomo -t` → 单事务替换链条 → 备份替换运行配置；失败回滚。
fn commit_chains<F>(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    mutate: F,
) -> AppResult<ChainChangeResult>
where
    F: FnOnce(&mut Vec<ChainConfig>) -> AppResult<HashSet<String>>,
{
    let _guard = profile_service::override_lock();
    let (old_chains, unsupported) = db
        .list_chain_configs_with_unsupported()
        .map_err(AppError::from)?;
    let base = load_base(paths, db)?;

    let mut chains = old_chains.clone();
    let strict_ids = mutate(&mut chains)?;
    normalize_and_validate(&mut chains, &base, &strict_ids)?;

    let plan = plan_chains(&base.base_candidate, &chains).map_err(chain_err)?;
    let working_dir = paths.working_dir();
    let existing_config =
        profile_service::read_current_config(&working_dir).map_err(map_profile_err)?;
    let candidate_path = if existing_config.as_deref() != Some(plan.yaml.as_str()) {
        Some(
            profile_service::prepare_validated_candidate(&working_dir, &plan.yaml)
                .map_err(map_profile_err)?,
        )
    } else {
        None
    };

    if let Err(err) = db.replace_chain_configs(&chains) {
        if let Some(path) = &candidate_path {
            let _ = fs::remove_file(path);
        }
        return Err(err.into());
    }

    let mut runtime_config_changed = false;
    if let Some(path) = candidate_path.as_deref() {
        match profile_service::install_validated_candidate(
            &working_dir,
            path,
            &plan.yaml,
            existing_config.as_deref(),
        ) {
            Ok(changed) => runtime_config_changed = changed,
            Err(err) => {
                let _ = db.replace_chain_configs(&old_chains);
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
    let state = build_state(
        &chains,
        &base,
        &plan.statuses,
        core_running,
        restart_required,
        &unsupported,
    );
    Ok(ChainChangeResult {
        state,
        runtime_config_changed,
        restart_required,
    })
}

/// 新增链路（追加到列表末尾）。
pub fn create_chain(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    name: &str,
    hops: &[String],
    exit_node: &str,
    enabled: bool,
) -> AppResult<ChainChangeResult> {
    let now = now_ms();
    let id = Uuid::new_v4().to_string();
    commit_chains(paths, db, manager, |chains| {
        chains.push(ChainConfig {
            id: id.clone(),
            name: name.to_string(),
            enabled,
            definition: ChainDefinition {
                version: CHAIN_DEFINITION_VERSION,
                hops: hops.to_vec(),
                exit_node: exit_node.to_string(),
            },
            created_at: now,
            updated_at: now,
        });
        let mut strict = HashSet::new();
        if enabled {
            strict.insert(id.clone());
        }
        Ok(strict)
    })
}

/// 编辑链路（名称、上游顺序、出口节点、启用状态）。
pub fn update_chain(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
    name: &str,
    hops: &[String],
    exit_node: &str,
    enabled: bool,
) -> AppResult<ChainChangeResult> {
    commit_chains(paths, db, manager, |chains| {
        let chain = chains
            .iter_mut()
            .find(|chain| chain.id == id)
            .ok_or_else(|| chain_err("未找到要编辑的链路，请刷新后重试"))?;
        chain.name = name.to_string();
        chain.enabled = enabled;
        chain.definition.hops = hops.to_vec();
        chain.definition.exit_node = exit_node.to_string();
        chain.updated_at = now_ms();
        let mut strict = HashSet::new();
        if enabled {
            strict.insert(id.to_string());
        }
        Ok(strict)
    })
}

/// 删除链路。
pub fn delete_chain(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
) -> AppResult<ChainChangeResult> {
    commit_chains(paths, db, manager, |chains| {
        let before = chains.len();
        chains.retain(|chain| chain.id != id);
        if chains.len() == before {
            return Err(chain_err("未找到要删除的链路，请刷新后重试"));
        }
        Ok(HashSet::new())
    })
}

/// 启用 / 停用链路；启用时校验引用节点与派生名称（停用不因引用失效而阻止）。
pub fn set_chain_enabled(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
    enabled: bool,
) -> AppResult<ChainChangeResult> {
    commit_chains(paths, db, manager, |chains| {
        let chain = chains
            .iter_mut()
            .find(|chain| chain.id == id)
            .ok_or_else(|| chain_err("未找到该链路，请刷新后重试"))?;
        if chain.enabled != enabled {
            chain.enabled = enabled;
            chain.updated_at = now_ms();
        }
        let mut strict = HashSet::new();
        if enabled {
            strict.insert(id.to_string());
        }
        Ok(strict)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;
    use crate::models::chain::ChainProxyOption;
    use crate::rules::service as rules_service;
    use std::path::PathBuf;

    const SOURCE: &str = r#"
proxies:
  - name: "节点 A"
    type: http
    server: 127.0.0.1
    port: 1080
  - name: "节点 B"
    type: http
    server: 127.0.0.1
    port: 1081
  - name: "节点 C"
    type: http
    server: 127.0.0.1
    port: 1082
proxy-groups:
  - name: "PROXY"
    type: select
    proxies:
      - "节点 A"
      - "节点 B"
      - "节点 C"
  - name: "链式代理 · 冲突链路"
    type: select
    proxies:
      - "节点 A"
rules:
  - MATCH,PROXY
"#;

    const OTHER_SOURCE: &str = r#"
proxies:
  - name: "其它节点 X"
    type: http
    server: 127.0.0.1
    port: 2080
proxy-groups:
  - name: "PROXY"
    type: select
    proxies:
      - "其它节点 X"
rules:
  - MATCH,PROXY
"#;

    struct TestEnv {
        dir: PathBuf,
        db: Database,
        paths: ProfilePaths,
        manager: MihomoProcessManager,
    }

    impl TestEnv {
        fn new(tag: &str) -> Self {
            let dir = unique_temp_dir(&format!("chain-svc-{tag}"));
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
            let summary =
                profile_service::import_local_profile(&env.paths, &env.db, "测试配置", SOURCE)
                    .expect("import local profile");
            profile_service::enable_profile(&env.paths, &env.db, &summary.id, false)
                .expect("enable profile");
            env
        }

        fn runtime_config(&self) -> String {
            fs::read_to_string(self.paths.runtime_config_path()).unwrap_or_default()
        }

        fn state(&self) -> ChainState {
            get_chains_state(&self.paths, &self.db, &self.manager).expect("state")
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn hops(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn runtime_yaml(env: &TestEnv) -> Value {
        serde_yaml_ng::from_str(&env.runtime_config()).expect("runtime yaml")
    }

    fn proxy_names(yaml: &Value) -> Vec<String> {
        yaml.get("proxies")
            .and_then(Value::as_sequence)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get("name").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn proxy_dialer<'a>(yaml: &'a Value, name: &str) -> Option<&'a str> {
        yaml.get("proxies")
            .and_then(Value::as_sequence)?
            .iter()
            .find(|item| item.get("name").and_then(Value::as_str) == Some(name))?
            .get("dialer-proxy")
            .and_then(Value::as_str)
    }

    #[test]
    fn create_chain_materializes_dialer_chain_and_exposes_policy() {
        let env = TestEnv::with_enabled_profile("create");
        let initial = env.state();
        assert!(initial.chains.is_empty());
        assert_eq!(initial.available_proxies.len(), 3);
        assert_eq!(
            initial.available_proxies[0],
            ChainProxyOption {
                name: "节点 A".to_string(),
                kind: "http".to_string()
            }
        );
        assert_eq!(initial.active_profile_name.as_deref(), Some("测试配置"));
        assert_eq!(initial.chain_limit, MAX_CHAINS as u32);
        assert_eq!(initial.max_hops, MAX_CHAIN_HOPS as u32);
        assert!(!initial.core_running && !initial.restart_required);

        let created = create_chain(
            &env.paths,
            &env.db,
            &env.manager,
            "公司链路",
            &hops(&["节点 A", "节点 B"]),
            "节点 C",
            true,
        )
        .expect("create chain");
        assert!(created.runtime_config_changed);
        assert!(!created.restart_required);
        assert_eq!(created.state.chains.len(), 1);
        let view = &created.state.chains[0];
        assert_eq!(view.name, "公司链路");
        assert!(view.enabled && view.effective);
        assert_eq!(view.group_name, "链式代理 · 公司链路");
        assert_eq!(view.hops, vec!["节点 A", "节点 B"]);
        assert_eq!(view.exit_node, "节点 C");
        assert!(view.warning.is_none() && view.missing_refs.is_empty());

        let yaml = runtime_yaml(&env);
        let names = proxy_names(&yaml);
        assert_eq!(names.len(), 6);
        assert!(names.contains(&"公司链路 · 上游1".to_string()));
        assert!(proxy_dialer(&yaml, "公司链路 · 上游1").is_none());
        assert_eq!(
            proxy_dialer(&yaml, "公司链路 · 上游2"),
            Some("公司链路 · 上游1")
        );
        assert_eq!(
            proxy_dialer(&yaml, "公司链路 · 出口"),
            Some("公司链路 · 上游2")
        );
        assert!(proxy_dialer(&yaml, "节点 A").is_none());

        let groups = yaml
            .get("proxy-groups")
            .and_then(Value::as_sequence)
            .expect("groups");
        let chain_group = groups
            .iter()
            .find(|item| item.get("name").and_then(Value::as_str) == Some("链式代理 · 公司链路"))
            .expect("chain group exists");
        assert_eq!(chain_group.get("type").and_then(Value::as_str), Some("select"));
        let members: Vec<&str> = chain_group
            .get("proxies")
            .and_then(Value::as_sequence)
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(members, vec!["公司链路 · 出口"]);

        // 规则页策略建议包含链代理组；将规则策略设为链组后运行配置保留派生节点
        let rules = rules_service::get_rules_state(&env.paths, &env.db, &env.manager)
            .expect("rules state");
        assert!(rules
            .policy_options
            .iter()
            .any(|name| name == "链式代理 · 公司链路"));
        let created_rule = rules_service::create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN-SUFFIX",
            "chained.example",
            "链式代理 · 公司链路",
            true,
            false,
        )
        .expect("create rule targeting chain");
        assert!(created_rule.runtime_config_changed);
        let yaml_after_rule = runtime_yaml(&env);
        assert!(proxy_names(&yaml_after_rule).contains(&"公司链路 · 出口".to_string()));
        let rules_list: Vec<String> = yaml_after_rule
            .get("rules")
            .and_then(Value::as_sequence)
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        assert_eq!(rules_list[0], "DOMAIN-SUFFIX,chained.example,链式代理 · 公司链路");
    }

    #[test]
    fn update_chain_reorders_and_validates_inputs_without_side_effects() {
        let env = TestEnv::with_enabled_profile("update");
        let created = create_chain(
            &env.paths,
            &env.db,
            &env.manager,
            "公司链路",
            &hops(&["节点 A", "节点 B"]),
            "节点 C",
            true,
        )
        .expect("create chain");
        let id = created.state.chains[0].id.clone();

        // 调整上游顺序与名称
        let updated = update_chain(
            &env.paths,
            &env.db,
            &env.manager,
            &id,
            "公司链路 2",
            &hops(&["节点 B", "节点 A"]),
            "节点 C",
            true,
        )
        .expect("update chain");
        assert!(updated.runtime_config_changed);
        let view = &updated.state.chains[0];
        assert_eq!(view.name, "公司链路 2");
        assert_eq!(view.hops, vec!["节点 B", "节点 A"]);
        assert_eq!(view.group_name, "链式代理 · 公司链路 2");
        let yaml = runtime_yaml(&env);
        assert_eq!(
            proxy_dialer(&yaml, "公司链路 2 · 上游2"),
            Some("公司链路 2 · 上游1")
        );
        assert_eq!(
            proxy_dialer(&yaml, "公司链路 2 · 出口"),
            Some("公司链路 2 · 上游2")
        );
        let names = proxy_names(&yaml);
        assert!(!names.iter().any(|name| name.starts_with("公司链路 ·")));
        assert_eq!(
            yaml.get("proxies")
                .and_then(Value::as_sequence)
                .unwrap()
                .iter()
                .find(|item| item.get("name").and_then(Value::as_str) == Some("公司链路 2 · 上游1"))
                .and_then(|item| item.get("port"))
                .and_then(Value::as_i64),
            Some(1081),
            "上游 1 应复制节点 B 的端口"
        );

        // 空上游
        let err = update_chain(&env.paths, &env.db, &env.manager, &id, "公司链路 2", &[], "节点 C", true)
            .unwrap_err();
        assert!(err.to_string().contains("至少需要 1 个上游节点"), "err: {err}");

        // 重复节点
        let err = update_chain(
            &env.paths,
            &env.db,
            &env.manager,
            &id,
            "公司链路 2",
            &hops(&["节点 A"]),
            "节点 A",
            true,
        )
        .unwrap_err();
        assert!(err.to_string().contains("重复出现"), "err: {err}");

        // 引用不存在的节点
        let err = update_chain(
            &env.paths,
            &env.db,
            &env.manager,
            &id,
            "公司链路 2",
            &hops(&["不存在的节点"]),
            "节点 C",
            true,
        )
        .unwrap_err();
        assert!(err.to_string().contains("引用的节点不存在"), "err: {err}");

        // 名称与其它链路重复
        create_chain(
            &env.paths,
            &env.db,
            &env.manager,
            "第二条链路",
            &hops(&["节点 A"]),
            "节点 C",
            false,
        )
        .expect("create second chain");
        let snapshot_config = env.runtime_config();
        let snapshot_chains = env.db.list_chain_configs().unwrap();
        let err = update_chain(
            &env.paths,
            &env.db,
            &env.manager,
            &id,
            "第二条链路",
            &hops(&["节点 A"]),
            "节点 C",
            true,
        )
        .unwrap_err();
        assert!(err.to_string().contains("同名链路"), "err: {err}");

        // 派生名称与现有代理组冲突（SOURCE 含「链式代理 · 冲突链路」组）
        let err = create_chain(
            &env.paths,
            &env.db,
            &env.manager,
            "冲突链路",
            &hops(&["节点 A"]),
            "节点 C",
            true,
        )
        .unwrap_err();
        assert!(err.to_string().contains("重名"), "err: {err}");

        // 所有失败操作零副作用
        assert_eq!(env.runtime_config(), snapshot_config);
        assert_eq!(env.db.list_chain_configs().unwrap(), snapshot_chains);
    }

    #[test]
    fn toggle_delete_and_unresolved_chain_handling() {
        let env = TestEnv::with_enabled_profile("toggle");
        let created = create_chain(
            &env.paths,
            &env.db,
            &env.manager,
            "公司链路",
            &hops(&["节点 A", "节点 B"]),
            "节点 C",
            true,
        )
        .expect("create chain");
        let id = created.state.chains[0].id.clone();
        assert!(proxy_names(&runtime_yaml(&env)).contains(&"公司链路 · 出口".to_string()));

        // 停用：派生节点与链组移除，但链路记录保留
        let disabled = set_chain_enabled(&env.paths, &env.db, &env.manager, &id, false)
            .expect("disable chain");
        assert!(disabled.runtime_config_changed);
        assert!(!disabled.state.chains[0].enabled);
        assert!(!disabled.state.chains[0].effective);
        assert!(disabled.state.chains[0].warning.is_none());
        let names = proxy_names(&runtime_yaml(&env));
        assert_eq!(names.len(), 3);
        assert!(!names.iter().any(|name| name.starts_with("公司链路")));

        // 再次启用恢复
        let enabled = set_chain_enabled(&env.paths, &env.db, &env.manager, &id, true)
            .expect("enable chain");
        assert!(enabled.runtime_config_changed);
        assert!(enabled.state.chains[0].effective);
        assert_eq!(proxy_names(&runtime_yaml(&env)).len(), 6);

        // 切换到不含引用节点的配置：链被跳过并提示缺失，不阻断配置启用
        let other = profile_service::import_local_profile(&env.paths, &env.db, "其它配置", OTHER_SOURCE)
            .expect("import other");
        let switched =
            profile_service::enable_profile(&env.paths, &env.db, &other.id, false).expect("switch");
        assert!(switched.runtime_config_changed);
        assert_eq!(proxy_names(&runtime_yaml(&env)), vec!["其它节点 X"]);
        let state = env.state();
        assert!(state.chains[0].enabled);
        assert!(!state.chains[0].effective);
        let warning = state.chains[0].warning.as_deref().unwrap();
        assert!(warning.contains("引用的节点不存在"), "warning: {warning}");
        assert_eq!(state.chains[0].missing_refs.len(), 3);

        // 缺失引用时启用操作也应拒绝；停用允许
        let err = set_chain_enabled(&env.paths, &env.db, &env.manager, &id, true).unwrap_err();
        assert!(err.to_string().contains("引用的节点不存在"), "err: {err}");
        let disabled_again = set_chain_enabled(&env.paths, &env.db, &env.manager, &id, false)
            .expect("disable stale chain");
        assert!(!disabled_again.state.chains[0].enabled);

        // 切回原配置并启用后恢复生效；随后删除
        let profiles = env.db.list_profiles().unwrap();
        let first = profiles
            .iter()
            .find(|profile| profile.name == "测试配置")
            .unwrap();
        profile_service::enable_profile(&env.paths, &env.db, &first.id, false).expect("switch back");
        set_chain_enabled(&env.paths, &env.db, &env.manager, &id, true).expect("re-enable");
        assert!(env.state().chains[0].effective);
        let deleted = delete_chain(&env.paths, &env.db, &env.manager, &id).expect("delete");
        assert!(deleted.runtime_config_changed);
        assert!(deleted.state.chains.is_empty());
        assert_eq!(proxy_names(&runtime_yaml(&env)).len(), 3);
    }

    #[test]
    fn chain_selection_survives_rules_and_reset_clears_chains() {
        let env = TestEnv::with_enabled_profile("coexist");
        create_chain(
            &env.paths,
            &env.db,
            &env.manager,
            "并存链路",
            &hops(&["节点 A"]),
            "节点 B",
            true,
        )
        .expect("create chain");
        // 规则与覆写更新时保留链式派生内容
        rules_service::create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN",
            "keep.example",
            "PROXY",
            true,
            false,
        )
        .expect("create rule");
        let yaml = runtime_yaml(&env);
        assert!(proxy_names(&yaml).contains(&"并存链路 · 出口".to_string()));
        assert!(yaml.get("rules").and_then(Value::as_sequence).is_some());

        // 清空配置数据（config 重置底层）后链路配置一并清空
        env.db.clear_data_for_reset(false).expect("clear config data");
        assert!(env.db.list_chain_configs().unwrap().is_empty());
        assert!(env.db.list_profiles().unwrap().is_empty());
    }
}
