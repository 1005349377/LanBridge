//! 规则服务（P3-001）：持久化、物化、真实校验与原子提交。
//!
//! 关键约束：
//! - SQLite `routing_rules` 是用户规则的唯一来源；每次变更都把「已启用规则」物化到
//!   `custom/override.yaml` 的 `rules` 段（保留该文件其它顶层键，供后续 DNS / TUN 等设置共用）；
//! - 任意变更先按新规则合成候选运行配置并执行真实 `mihomo -t`；校验失败时不改数据库、
//!   不改 `override.yaml`、不替换 `config.yaml`，保留旧配置与备份；
//! - 校验通过后：数据库事务写入 → 原子写 `override.yaml` → 备份并原子替换 `config.yaml`
//!   （任一步文件失败时尽力回滚数据库与覆写文件，保持三层状态一致）；
//! - 规则始终按「普通用户规则 → 订阅规则 → 用户 MATCH 兜底」生效顺序合并
//!   （见 `profiles::compose`），MATCH 若存在恒为最后一条；不添加任何默认兜底策略；
//! - 规则写操作通过进程内互斥串行，避免并发读改写互相覆盖。

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_yaml_ng::{Mapping, Value};
use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::Database;
use crate::mihomo::config;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::mihomo::MihomoPorts;
use crate::models::process::ProcessRule;
use crate::models::rule::{
    RoutingRule, RuleChangeResult, RuleExportResult, RuleImportResult, RuleType, RuleValidationResult,
    RulesState,
};
use crate::profiles::compose::{
    compose_runtime_config, parse_top_mapping, validate_structure, ManagedRuntime,
};
use crate::profiles::service as profile_service;
use crate::profiles::{self, validate, ProfilePaths};

use crate::process::validate as process_validate;

use super::validate as rule_validate;

/// 规则提交快照：`routing_rules`（普通规则 + MATCH）与 `process_rules`（进程规则）。
pub(crate) struct RuleTables {
    pub routing: Vec<RoutingRule>,
    pub process: Vec<ProcessRule>,
}

const BUILT_IN_POLICIES: [&str; 5] = ["DIRECT", "REJECT", "REJECT-DROP", "PASS", "COMPATIBLE"];

fn rule_err(message: impl Into<String>) -> AppError {
    AppError::Rule(message.into())
}

/// 配置层（`AppError::Profile`）错误在规则命令中统一呈现为「规则错误」。
fn map_profile_err(err: AppError) -> AppError {
    match err {
        AppError::Profile(message) => AppError::Rule(message),
        other => other,
    }
}


/// 已合成好的候选运行配置与相关视图数据。
struct ComposedSelection {
    active_profile_name: Option<String>,
    subscription_rules: Vec<String>,
    policy_options: Vec<String>,
    candidate: String,
}

/// 读取当前启用配置（名称 + 源文件文本）；无启用配置时返回 `(None, None)`。
fn load_active_source(
    paths: &ProfilePaths,
    db: &Database,
) -> AppResult<(Option<String>, Option<String>)> {
    let Some(record) = db
        .list_profiles()
        .map_err(AppError::from)?
        .into_iter()
        .find(|record| record.enabled)
    else {
        return Ok((None, None));
    };
    if !profiles::is_safe_profile_id(&record.id) {
        return Err(rule_err("当前启用配置的标识无效"));
    }
    match profiles::read_optional_text(&paths.source_path(&record.id)) {
        Ok(Some(text)) => Ok((Some(record.name), Some(text))),
        Ok(None) => Err(rule_err(
            "当前启用配置缺少源配置文件，请重新导入或更新该配置",
        )),
        Err(err) => Err(rule_err(format!("读取启用配置源文件失败：{err}"))),
    }
}

/// 从订阅原文提取 `rules` 列表文本（只读展示用）。
fn extract_subscription_rules(source: Option<&str>) -> AppResult<Vec<String>> {
    let Some(text) = source else {
        return Ok(Vec::new());
    };
    let map = parse_top_mapping(text, "订阅配置").map_err(|err| rule_err(err.to_string()))?;
    validate_structure(&map, "订阅配置").map_err(|err| rule_err(err.to_string()))?;
    for (key, value) in &map {
        let is_rules = key
            .as_str()
            .map(|name| name.eq_ignore_ascii_case("rules"))
            .unwrap_or(false);
        if is_rules {
            return Ok(value
                .as_sequence()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|item| item.trim().to_string())
                        .filter(|item| !item.is_empty())
                        .collect()
                })
                .unwrap_or_default());
        }
    }
    Ok(Vec::new())
}

/// 解析运行配置中真实存在的策略名（代理组 → 节点 → 内置策略，去重保序）。
fn policy_options_from_candidate(candidate: &str) -> Vec<String> {
    let mut options: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |name: &str| {
        let trimmed = name.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            options.push(trimmed.to_string());
        }
    };

    if let Ok(Value::Mapping(map)) = serde_yaml_ng::from_str::<Value>(candidate) {
        for key in ["proxy-groups", "proxies"] {
            if let Some(items) = map.get(key).and_then(Value::as_sequence) {
                for item in items {
                    if let Some(name) = item
                        .as_mapping()
                        .and_then(|mapping| mapping.get("name"))
                        .and_then(Value::as_str)
                    {
                        push(name);
                    }
                }
            }
        }
    }
    for built_in in BUILT_IN_POLICIES {
        push(built_in);
    }
    options
}

/// 合成候选运行配置（不读写覆写文件，`override_text` 由调用方提供）。
fn build_selection(
    paths: &ProfilePaths,
    db: &Database,
    override_text: Option<&str>,
) -> AppResult<ComposedSelection> {
    let working_dir = paths.working_dir();
    let secret = profile_service::current_or_new_secret(&working_dir);
    let (active_profile_name, source) = load_active_source(paths, db)?;
    let subscription_rules = extract_subscription_rules(source.as_deref())?;
    let managed = ManagedRuntime::new(MihomoPorts::default(), &secret);
    let candidate = compose_runtime_config(source.as_deref(), override_text, &managed)
        .map_err(|err| rule_err(err.to_string()))?;
    let policy_options = policy_options_from_candidate(&candidate);
    Ok(ComposedSelection {
        active_profile_name,
        subscription_rules,
        policy_options,
        candidate,
    })
}

/// 读取当前期望状态（DB 规则 + `override.yaml` 原文 + 启用配置）。
fn build_desired(paths: &ProfilePaths, db: &Database) -> AppResult<ComposedSelection> {
    let override_text = profile_service::read_override_text(paths)?;
    build_selection(paths, db, override_text.as_deref())
}

/// 根据两张规则表生成 `override.yaml` 文本（保留其它顶层键，仅替换 `rules` 段）。
///
/// 生效顺序：启用的进程规则（表内顺序）→ 启用的普通用户规则 → `MATCH` 兜底。
/// 返回 `None` 表示没有剩余键且没有启用规则（调用方应删除覆写文件）。
fn render_override_text(paths: &ProfilePaths, tables: &RuleTables) -> AppResult<Option<String>> {
    let existing = profiles::read_optional_text(&paths.override_path())
        .map_err(|err| rule_err(format!("读取用户覆写配置失败：{err}")))?;
    render_override_from_existing(existing.as_deref(), tables)
}

/// 根据给定的现有覆写文本与规则表生成新的 `override.yaml` 文本（纯函数，不读写文件）。
///
/// 保留现有覆写中的其它顶层键，仅替换 `rules` 段并校验剩余键结构；
/// 供规则提交路径与 P3-007-B 配置恢复流程共用。
pub(crate) fn render_override_from_existing(
    existing: Option<&str>,
    tables: &RuleTables,
) -> AppResult<Option<String>> {
    let mut map = match existing.filter(|text| !text.trim().is_empty()) {
        Some(text) => parse_top_mapping(text, "用户覆写配置").map_err(|err| rule_err(err.to_string()))?,
        None => Mapping::new(),
    };
    // 先移除旧的 rules 段，再校验剩余键结构（即便旧规则段损坏也允许通过规则页修复）
    let rule_keys: Vec<Value> = map
        .keys()
        .filter(|key| {
            key.as_str()
                .map(|name| name.eq_ignore_ascii_case("rules"))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    for key in rule_keys {
        map.remove(&key);
    }
    validate_structure(&map, "用户覆写配置").map_err(|err| rule_err(err.to_string()))?;

    let mut rendered_rules = Vec::new();
    let mut match_rules = Vec::new();

    // 进程规则：始终排在普通规则之前
    for rule in tables.process.iter().filter(|rule| rule.enabled) {
        let rendered = process_validate::render_process_rule(rule).map_err(rule_err)?;
        rendered_rules.push(Value::from(rendered));
    }

    for rule in tables.routing.iter().filter(|rule| rule.enabled) {
        let normalized =
            rule_validate::normalize_rule(rule.rule_type, &rule.payload, &rule.policy, rule.no_resolve)
                .map_err(rule_err)?;
        let rendered = rule_validate::render_rule(&normalized);
        if rule.rule_type.is_match() {
            match_rules.push(Value::from(rendered));
        } else {
            rendered_rules.push(Value::from(rendered));
        }
    }
    rendered_rules.extend(match_rules);
    if !rendered_rules.is_empty() {
        map.insert(Value::from("rules"), Value::Sequence(rendered_rules));
    }

    if map.is_empty() {
        return Ok(None);
    }
    let yaml = serde_yaml_ng::to_string(&Value::Mapping(map))
        .map_err(|err| rule_err(format!("序列化用户覆写配置失败：{err}")))?;
    Ok(Some(yaml))
}

/// 写入 / 删除可选覆写文件（`None` 表示删除；文件不存在视为成功）。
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

/// 规范化规则顺序：普通规则保持相对顺序在前，`MATCH` 兜底移到末尾；重写 `sort_order`。
fn normalize_order(rules: &mut Vec<RoutingRule>) {
    let mut regular = Vec::with_capacity(rules.len());
    let mut matches = Vec::new();
    for rule in rules.drain(..) {
        if rule.rule_type.is_match() {
            matches.push(rule);
        } else {
            regular.push(rule);
        }
    }
    regular.extend(matches);
    for (index, rule) in regular.iter_mut().enumerate() {
        rule.sort_order = index as u32;
    }
    *rules = regular;
}

/// 进程规则保持相对顺序并重写 `sort_order`。
fn normalize_process_order(rules: &mut [ProcessRule]) {
    for (index, rule) in rules.iter_mut().enumerate() {
        rule.sort_order = index as u32;
    }
}

/// 校验路由规则集合：禁止进程类型（应由进程分流管理）、字段合法性、单一 MATCH、无完全重复项。
fn validate_collection(rules: &[RoutingRule]) -> AppResult<()> {
    let mut match_count = 0usize;
    let mut seen: HashSet<(RuleType, String, String, bool)> = HashSet::new();
    for rule in rules {
        if matches!(rule.rule_type, RuleType::ProcessName | RuleType::ProcessPath) {
            return Err(rule_err(
                "PROCESS-NAME / PROCESS-PATH 规则请通过规则页「进程分流」管理",
            ));
        }
        let normalized =
            rule_validate::normalize_rule(rule.rule_type, &rule.payload, &rule.policy, rule.no_resolve)
                .map_err(rule_err)?;
        if rule.rule_type.is_match() {
            match_count += 1;
        }
        let key = (
            normalized.rule_type,
            normalized.payload.clone(),
            normalized.policy.clone(),
            normalized.no_resolve,
        );
        if !seen.insert(key) {
            return Err(rule_err(format!(
                "存在重复规则：{}",
                rule_validate::render_rule(&normalized)
            )));
        }
    }
    if match_count > 1 {
        return Err(rule_err("仅允许一条 MATCH 兜底规则"));
    }
    Ok(())
}

/// 校验进程规则集合：数量上限、字段合法性、无重复项（同类型 + 同匹配内容 + 同策略）。
fn validate_process_collection(rules: &[ProcessRule]) -> AppResult<()> {
    if rules.len() > process_validate::MAX_PROCESS_RULES {
        return Err(rule_err(format!(
            "进程规则数量不能超过 {} 条",
            process_validate::MAX_PROCESS_RULES
        )));
    }
    let mut seen: HashSet<(RuleType, String, String)> = HashSet::new();
    for rule in rules {
        let normalized = process_validate::normalize_process_rule(
            rule.rule_type,
            &rule.process_name,
            &rule.process_path,
            &rule.policy,
        )
        .map_err(rule_err)?;
        let key = (
            normalized.rule_type,
            normalized.payload().to_string(),
            normalized.policy.clone(),
        );
        if !seen.insert(key) {
            return Err(rule_err(format!(
                "存在重复进程规则：{}",
                normalized.render()
            )));
        }
    }
    Ok(())
}

/// 校验两张规则表：用户规则总数上限（含进程规则）+ 各自校验。
fn validate_tables(tables: &RuleTables) -> AppResult<()> {
    let total = tables.routing.len() + tables.process.len();
    if total > rule_validate::MAX_RULES {
        return Err(rule_err(format!(
            "用户规则数量不能超过 {} 条（含进程规则）",
            rule_validate::MAX_RULES
        )));
    }
    validate_collection(&tables.routing)?;
    validate_process_collection(&tables.process)
}

/// 规范化并校验外部来源（如 P3-007-B 备份恢复 / 合并）的规则表：
/// 普通规则按「非 MATCH 在前、MATCH 置末尾」重排 `sort_order`，进程规则按切片顺序重排，
/// 再执行与规则提交相同的业务校验（类型 / 字段 / 单 MATCH / 去重 / 数量上限）。
pub(crate) fn validate_rule_tables(
    mut routing: Vec<RoutingRule>,
    mut process: Vec<ProcessRule>,
) -> AppResult<RuleTables> {
    normalize_order(&mut routing);
    normalize_process_order(&mut process);
    let tables = RuleTables { routing, process };
    validate_tables(&tables)?;
    Ok(tables)
}

fn is_duplicate(rules: &[RoutingRule], normalized: &rule_validate::NormalizedRule, exclude_id: Option<&str>) -> bool {
    rules.iter().any(|rule| {
        Some(rule.id.as_str()) != exclude_id
            && rule.rule_type == normalized.rule_type
            && rule.payload == normalized.payload
            && rule.policy == normalized.policy
            && rule.no_resolve == normalized.no_resolve
    })
}

fn parse_input(
    rule_type: &str,
    payload: &str,
    policy: &str,
    no_resolve: bool,
) -> AppResult<rule_validate::NormalizedRule> {
    let kind = RuleType::parse(rule_type).ok_or_else(|| {
        rule_err(format!(
            "不支持的规则类型：{}（支持 DOMAIN / DOMAIN-SUFFIX / DOMAIN-KEYWORD / IP-CIDR / IP-CIDR6 / GEOIP / MATCH；PROCESS-NAME / PROCESS-PATH 请通过进程分流管理）",
            rule_type.trim()
        ))
    })?;
    if matches!(kind, RuleType::ProcessName | RuleType::ProcessPath) {
        return Err(rule_err(
            "PROCESS-NAME / PROCESS-PATH 规则请通过规则页「进程分流」管理",
        ));
    }
    rule_validate::normalize_rule(kind, payload, policy, no_resolve).map_err(rule_err)
}

/// 解析合并后运行配置中的 `find-process-mode`（缺省按 Mihomo 默认 `strict`）。
fn process_find_mode_from_candidate(candidate: &str) -> String {
    if let Ok(Value::Mapping(map)) = serde_yaml_ng::from_str::<Value>(candidate) {
        for (key, value) in &map {
            let is_mode = key
                .as_str()
                .map(|name| name.eq_ignore_ascii_case("find-process-mode"))
                .unwrap_or(false);
            if is_mode {
                if let Some(text) = value.as_str() {
                    let trimmed = text.trim().to_ascii_lowercase();
                    if !trimmed.is_empty() {
                        return trimmed;
                    }
                }
                break;
            }
        }
    }
    "strict".to_string()
}

fn config_modified_after_start(working_dir: &Path, started_at_ms: Option<u64>) -> bool {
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

/// 回滚辅助：恢复旧两张规则表、旧覆写文件并清理候选文件（尽力而为）。
fn rollback(
    paths: &ProfilePaths,
    db: &Database,
    old_tables: &RuleTables,
    old_override_raw: Option<&str>,
    candidate_path: Option<&Path>,
) {
    let _ = db.replace_rule_tables(&old_tables.routing, &old_tables.process);
    let _ = write_optional_file(&paths.override_path(), old_override_raw);
    if let Some(path) = candidate_path {
        let _ = fs::remove_file(path);
    }
}

/// 规则变更的统一提交入口（普通规则与进程规则共用）：
/// 内存修改 → 规范化 → 校验 → 物化覆写 → 合成候选 → 真实 `mihomo -t`（运行配置变化时）→
/// 单事务替换两张规则表 → 写覆写 → 备份替换运行配置；失败回滚。
pub(crate) fn commit_rule_tables(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    mutate: impl FnOnce(&mut RuleTables) -> AppResult<()>,
) -> AppResult<RuleChangeResult> {
    let _guard = profile_service::override_lock();
    let old_tables = RuleTables {
        routing: db.list_routing_rules().map_err(AppError::from)?,
        process: db.list_process_rules().map_err(AppError::from)?,
    };
    let old_override_raw = profiles::read_optional_text(&paths.override_path())
        .map_err(|err| rule_err(format!("读取用户覆写配置失败：{err}")))?;

    let mut tables = RuleTables {
        routing: old_tables.routing.clone(),
        process: old_tables.process.clone(),
    };
    mutate(&mut tables)?;
    normalize_order(&mut tables.routing);
    normalize_process_order(&mut tables.process);
    validate_tables(&tables)?;

    let new_override_text = render_override_text(paths, &tables)?;
    let selection = build_selection(paths, db, new_override_text.as_deref())?;
    let working_dir = paths.working_dir();
    let existing_config =
        profile_service::read_current_config(&working_dir).map_err(map_profile_err)?;

    // 运行配置内容变化时才需要真实校验与替换（仅调整禁用规则顺序等不触碰运行配置）
    let candidate_path = if existing_config.as_deref() != Some(selection.candidate.as_str()) {
        Some(
            profile_service::prepare_validated_candidate(&working_dir, &selection.candidate)
                .map_err(map_profile_err)?,
        )
    } else {
        None
    };

    if let Err(err) = db.replace_rule_tables(&tables.routing, &tables.process) {
        if let Some(path) = &candidate_path {
            let _ = fs::remove_file(path);
        }
        return Err(err.into());
    }

    if old_override_raw != new_override_text {
        if let Err(err) = write_optional_file(&paths.override_path(), new_override_text.as_deref()) {
            rollback(
                paths,
                db,
                &old_tables,
                old_override_raw.as_deref(),
                candidate_path.as_deref(),
            );
            return Err(rule_err(format!("保存用户覆写配置失败：{err}")));
        }
    }

    let mut runtime_config_changed = false;
    if let Some(path) = candidate_path.as_deref() {
        match profile_service::install_validated_candidate(
            &working_dir,
            path,
            &selection.candidate,
            existing_config.as_deref(),
        ) {
            Ok(changed) => runtime_config_changed = changed,
            Err(err) => {
                rollback(
                    paths,
                    db,
                    &old_tables,
                    old_override_raw.as_deref(),
                    Some(path),
                );
                return Err(map_profile_err(err));
            }
        }
    }

    let status = manager.status();
    let core_running = status.running;
    let restart_required = core_running
        && (runtime_config_changed
            || config_modified_after_start(&working_dir, status.started_at_ms));
    let state = RulesState {
        rules: tables.routing,
        process_rules: tables.process,
        subscription_rules: selection.subscription_rules,
        policy_options: selection.policy_options,
        active_profile_name: selection.active_profile_name,
        core_running,
        restart_required,
        process_find_mode: process_find_mode_from_candidate(&selection.candidate),
        process_rule_limit: process_validate::MAX_PROCESS_RULES as u32,
        updated_at_ms: now_ms(),
    };
    Ok(RuleChangeResult {
        state,
        runtime_config_changed,
        restart_required,
    })
}

/// 普通规则变更入口（委托统一提交）。
fn commit_rules(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    mutate: impl FnOnce(&mut Vec<RoutingRule>) -> AppResult<()>,
) -> AppResult<RuleChangeResult> {
    commit_rule_tables(paths, db, manager, |tables| mutate(&mut tables.routing))
}

/// 读取规则页完整状态（用户规则、进程规则、订阅规则、策略建议、是否需重启核心）。
pub fn get_rules_state(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
) -> AppResult<RulesState> {
    let _guard = profile_service::override_lock();
    let rules = db.list_routing_rules().map_err(AppError::from)?;
    let process_rules = db.list_process_rules().map_err(AppError::from)?;
    let selection = build_desired(paths, db)?;
    let status = manager.status();
    let core_running = status.running;
    let working_dir = paths.working_dir();
    let differs = profile_service::read_current_config(&working_dir)
        .map_err(map_profile_err)?
        .as_deref()
        != Some(selection.candidate.as_str());
    let restart_required = core_running
        && (differs
            || config_modified_after_start(&working_dir, status.started_at_ms));
    Ok(RulesState {
        rules,
        process_rules,
        subscription_rules: selection.subscription_rules,
        policy_options: selection.policy_options,
        active_profile_name: selection.active_profile_name,
        core_running,
        restart_required,
        process_find_mode: process_find_mode_from_candidate(&selection.candidate),
        process_rule_limit: process_validate::MAX_PROCESS_RULES as u32,
        updated_at_ms: now_ms(),
    })
}

/// 新增规则（追加到普通规则末尾；MATCH 恒置于末尾）。
pub fn create_routing_rule(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    rule_type: &str,
    payload: &str,
    policy: &str,
    enabled: bool,
    no_resolve: bool,
) -> AppResult<RuleChangeResult> {
    let normalized = parse_input(rule_type, payload, policy, no_resolve)?;
    commit_rules(paths, db, manager, |rules| {
        if is_duplicate(rules, &normalized, None) {
            return Err(rule_err(format!(
                "已存在相同规则：{}",
                rule_validate::render_rule(&normalized)
            )));
        }
        if normalized.rule_type.is_match() && rules.iter().any(|rule| rule.rule_type.is_match()) {
            return Err(rule_err("已存在 MATCH 兜底规则，请直接编辑现有规则"));
        }
        let now = now_ms();
        rules.push(RoutingRule {
            id: Uuid::new_v4().to_string(),
            rule_type: normalized.rule_type,
            payload: normalized.payload.clone(),
            policy: normalized.policy.clone(),
            enabled,
            no_resolve: normalized.no_resolve,
            sort_order: 0,
            created_at: now,
            updated_at: now,
        });
        Ok(())
    })
}

/// 编辑规则（可修改类型、匹配内容、策略、启用状态与 `no-resolve`）。
pub fn update_routing_rule(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
    rule_type: &str,
    payload: &str,
    policy: &str,
    enabled: bool,
    no_resolve: bool,
) -> AppResult<RuleChangeResult> {
    let normalized = parse_input(rule_type, payload, policy, no_resolve)?;
    commit_rules(paths, db, manager, |rules| {
        let index = rules
            .iter()
            .position(|rule| rule.id == id)
            .ok_or_else(|| rule_err("未找到要编辑的规则，请刷新后重试"))?;
        if is_duplicate(rules, &normalized, Some(id)) {
            return Err(rule_err(format!(
                "已存在相同规则：{}",
                rule_validate::render_rule(&normalized)
            )));
        }
        if normalized.rule_type.is_match()
            && rules
                .iter()
                .enumerate()
                .any(|(other_index, rule)| other_index != index && rule.rule_type.is_match())
        {
            return Err(rule_err("已存在 MATCH 兜底规则，仅允许一条"));
        }
        let rule = &mut rules[index];
        rule.rule_type = normalized.rule_type;
        rule.payload = normalized.payload;
        rule.policy = normalized.policy;
        rule.no_resolve = normalized.no_resolve;
        rule.enabled = enabled;
        rule.updated_at = now_ms();
        Ok(())
    })
}

/// 删除规则。
pub fn delete_routing_rule(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
) -> AppResult<RuleChangeResult> {
    commit_rules(paths, db, manager, |rules| {
        let before = rules.len();
        rules.retain(|rule| rule.id != id);
        if rules.len() == before {
            return Err(rule_err("未找到要删除的规则，请刷新后重试"));
        }
        Ok(())
    })
}

/// 启用 / 停用规则。
pub fn set_routing_rule_enabled(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
    enabled: bool,
) -> AppResult<RuleChangeResult> {
    commit_rules(paths, db, manager, |rules| {
        let rule = rules
            .iter_mut()
            .find(|rule| rule.id == id)
            .ok_or_else(|| rule_err("未找到该规则，请刷新后重试"))?;
        rule.enabled = enabled;
        rule.updated_at = now_ms();
        Ok(())
    })
}

/// 调整规则顺序（必须提交当前全部规则 id；MATCH 仍会规范化到末尾）。
pub fn reorder_routing_rules(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    ids: &[String],
) -> AppResult<RuleChangeResult> {
    commit_rules(paths, db, manager, |rules| {
        let unique: HashSet<&str> = ids.iter().map(String::as_str).collect();
        if ids.len() != rules.len()
            || unique.len() != ids.len()
            || !rules.iter().all(|rule| unique.contains(rule.id.as_str()))
        {
            return Err(rule_err("排序列表与当前规则不一致，请刷新后重试"));
        }
        let mut ordered = Vec::with_capacity(rules.len());
        for id in ids {
            if let Some(rule) = rules.iter().find(|rule| &rule.id == id) {
                ordered.push(rule.clone());
            }
        }
        *rules = ordered;
        Ok(())
    })
}

/// 批量导入规则（追加到现有规则；进程类型写入 process_rules，其余写入 routing_rules；
/// 完全重复项与多余 MATCH 跳过并计数）。
pub fn import_routing_rules(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    content: &str,
) -> AppResult<RuleImportResult> {
    let parsed = rule_validate::parse_import_text(content).map_err(rule_err)?;
    if parsed.is_empty() {
        return Err(rule_err("导入内容中没有有效规则行"));
    }
    let mut imported: u32 = 0;
    let mut skipped: u32 = 0;
    let result = commit_rule_tables(paths, db, manager, |tables| {
        for normalized in &parsed {
            match normalized.rule_type {
                RuleType::ProcessName | RuleType::ProcessPath => {
                    let (process_name, process_path) = match normalized.rule_type {
                        RuleType::ProcessPath => ("", normalized.payload.as_str()),
                        _ => (normalized.payload.as_str(), ""),
                    };
                    let process_normalized = process_validate::normalize_process_rule(
                        normalized.rule_type,
                        process_name,
                        process_path,
                        &normalized.policy,
                    )
                    .map_err(rule_err)?;
                    let duplicate = tables.process.iter().any(|rule| {
                        rule.rule_type == process_normalized.rule_type
                            && rule.payload() == process_normalized.payload()
                            && rule.policy == process_normalized.policy
                    });
                    if duplicate {
                        skipped += 1;
                        continue;
                    }
                    if tables.process.len() >= process_validate::MAX_PROCESS_RULES {
                        return Err(rule_err(format!(
                            "进程规则数量不能超过 {} 条",
                            process_validate::MAX_PROCESS_RULES
                        )));
                    }
                    if tables.routing.len() + tables.process.len() >= rule_validate::MAX_RULES {
                        return Err(rule_err(format!(
                            "用户规则数量不能超过 {} 条（含进程规则）",
                            rule_validate::MAX_RULES
                        )));
                    }
                    let now = now_ms();
                    tables.process.push(ProcessRule {
                        id: Uuid::new_v4().to_string(),
                        rule_type: process_normalized.rule_type,
                        process_name: process_normalized.process_name,
                        process_path: process_normalized.process_path,
                        policy: process_normalized.policy,
                        enabled: true,
                        sort_order: 0,
                        created_at: now,
                        updated_at: now,
                    });
                    imported += 1;
                }
                _ => {
                    let rules = &mut tables.routing;
                    let duplicate = is_duplicate(rules, normalized, None);
                    let extra_match = normalized.rule_type.is_match()
                        && rules.iter().any(|rule| rule.rule_type.is_match());
                    if duplicate || extra_match {
                        skipped += 1;
                        continue;
                    }
                    if rules.len() + tables.process.len() >= rule_validate::MAX_RULES {
                        return Err(rule_err(format!(
                            "用户规则数量不能超过 {} 条（含进程规则）",
                            rule_validate::MAX_RULES
                        )));
                    }
                    let now = now_ms();
                    rules.push(RoutingRule {
                        id: Uuid::new_v4().to_string(),
                        rule_type: normalized.rule_type,
                        payload: normalized.payload.clone(),
                        policy: normalized.policy.clone(),
                        enabled: true,
                        no_resolve: normalized.no_resolve,
                        sort_order: 0,
                        created_at: now,
                        updated_at: now,
                    });
                    imported += 1;
                }
            }
        }
        Ok(())
    })?;
    Ok(RuleImportResult {
        state: result.state,
        runtime_config_changed: result.runtime_config_changed,
        restart_required: result.restart_required,
        imported,
        skipped,
    })
}

/// 导出已启用规则（按生效顺序：进程规则在前，其次普通规则，MATCH 最后；
/// YAML 风格 `- 规则行` 文本，可直接重新导入）。
pub fn export_routing_rules(db: &Database) -> AppResult<RuleExportResult> {
    let _guard = profile_service::override_lock();
    let process_rules = db.list_process_rules().map_err(AppError::from)?;
    let rules = db.list_routing_rules().map_err(AppError::from)?;
    let mut lines: Vec<String> = Vec::new();
    let mut match_lines: Vec<String> = Vec::new();
    for rule in process_rules.iter().filter(|rule| rule.enabled) {
        let rendered = process_validate::render_process_rule(rule).map_err(rule_err)?;
        lines.push(rendered);
    }
    for rule in rules.iter().filter(|rule| rule.enabled) {
        let normalized =
            rule_validate::normalize_rule(rule.rule_type, &rule.payload, &rule.policy, rule.no_resolve)
                .map_err(rule_err)?;
        let rendered = rule_validate::render_rule(&normalized);
        if rule.rule_type.is_match() {
            match_lines.push(rendered);
        } else {
            lines.push(rendered);
        }
    }
    lines.extend(match_lines);
    let exported_at_ms = now_ms();
    let rule_count = lines.len();
    let mut content = format!(
        "# LanBridge 用户规则导出（已启用 {rule_count} 条，按生效顺序：进程规则在前；可直接在规则页重新导入）\n"
    );
    for line in &lines {
        content.push_str("- ");
        content.push_str(line);
        content.push('\n');
    }
    Ok(RuleExportResult {
        content,
        rule_count: rule_count as u32,
        exported_at_ms,
    })
}

/// 使用真实 `mihomo -t` 校验按当前 DB 两张规则表合成的运行配置（不写数据库、不替换运行配置）。
pub fn validate_rules_config(
    paths: &ProfilePaths,
    db: &Database,
) -> AppResult<RuleValidationResult> {
    let _guard = profile_service::override_lock();
    let tables = RuleTables {
        routing: db.list_routing_rules().map_err(AppError::from)?,
        process: db.list_process_rules().map_err(AppError::from)?,
    };
    let checked_at_ms = now_ms();
    let outcome = (|| -> Result<(), String> {
        validate_tables(&tables).map_err(|err| err.to_string())?;
        let override_text = render_override_text(paths, &tables).map_err(|err| err.to_string())?;
        let selection = build_selection(paths, db, override_text.as_deref())
            .map_err(|err| err.to_string())?;
        let working_dir = paths.working_dir();
        fs::create_dir_all(&working_dir).map_err(|err| format!("创建运行目录失败：{err}"))?;
        let candidate_path: PathBuf = working_dir.join("config.validate.yaml");
        profiles::write_text_atomic(&candidate_path, &selection.candidate)
            .map_err(|err| format!("写入校验候选配置失败：{err}"))?;
        let validation = validate::validate_with_mihomo(&working_dir, &candidate_path);
        let _ = fs::remove_file(&candidate_path);
        validation.map_err(|err| err.to_string())
    })();
    match outcome {
        Ok(()) => Ok(RuleValidationResult {
            valid: true,
            message: None,
            checked_at_ms,
        }),
        Err(message) => Ok(RuleValidationResult {
            valid: false,
            message: Some(message),
            checked_at_ms,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::time::now_ms;
    use crate::database::unique_temp_dir;
    use crate::profiles::service as profile_svc;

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
            let dir = unique_temp_dir(&format!("rules-svc-{tag}"));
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

        fn state(&self) -> RulesState {
            get_rules_state(&self.paths, &self.db, &self.manager).expect("state")
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn rule_types_in_config(config: &str) -> Vec<String> {
        let value: Value = serde_yaml_ng::from_str(config).expect("config yaml");
        value
            .as_mapping()
            .and_then(|map| map.get("rules"))
            .and_then(Value::as_sequence)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn create_rules_validates_materializes_and_orders_match_last() {
        let env = TestEnv::with_enabled_profile("create");
        let initial = env.state();
        assert_eq!(initial.rules.len(), 0);
        assert_eq!(
            initial.subscription_rules,
            vec!["DOMAIN-SUFFIX,sub.example,DIRECT", "MATCH,DIRECT"]
        );
        assert_eq!(initial.active_profile_name.as_deref(), Some("测试配置"));
        assert!(initial.policy_options.iter().any(|name| name == "My Group"));
        assert!(initial.policy_options.iter().any(|name| name == "Node A"));
        assert!(initial.policy_options.iter().any(|name| name == "DIRECT"));
        assert!(!initial.core_running);
        assert!(!initial.restart_required);

        let created = create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "domain-suffix",
            " user.example ",
            "My Group",
            true,
            false,
        )
        .expect("create regular rule");
        assert!(created.runtime_config_changed);
        assert!(!created.restart_required, "核心未运行不需要重启");
        assert_eq!(created.state.rules.len(), 1);
        assert_eq!(created.state.rules[0].rule_type, RuleType::DomainSuffix);
        assert_eq!(created.state.rules[0].payload, "user.example");

        // 用户规则优先于订阅规则；无用户 MATCH 时保留订阅 MATCH
        assert_eq!(
            rule_types_in_config(&env.runtime_config()),
            vec![
                "DOMAIN-SUFFIX,user.example,My Group",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,DIRECT",
            ]
        );
        let override_text = env.override_text().expect("override written");
        assert!(override_text.contains("DOMAIN-SUFFIX,user.example,My Group"));
        assert!(!override_text.contains("sub.example"));
        assert!(!override_text.contains("MATCH"));

        // 新增 MATCH 兜底：恒为最后一条，并忽略订阅 MATCH
        let created_match = create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "MATCH",
            "ignored-payload-should-error?",
            "REJECT",
            true,
            false,
        );
        assert!(created_match.is_err(), "MATCH 带 payload 应被拒绝");

        let created_match = create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "match",
            "",
            "REJECT",
            true,
            false,
        )
        .expect("create MATCH rule");
        let ids: Vec<&str> = created_match
            .state
            .rules
            .iter()
            .map(|rule| rule.rule_type.as_str())
            .collect();
        assert_eq!(ids, vec!["DOMAIN-SUFFIX", "MATCH"]);
        assert_eq!(
            rule_types_in_config(&env.runtime_config()),
            vec![
                "DOMAIN-SUFFIX,user.example,My Group",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,REJECT",
            ]
        );

        // 再新增第二条 MATCH 被拒绝
        let second_match = create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "MATCH",
            "",
            "DIRECT",
            true,
            false,
        );
        assert!(second_match.unwrap_err().to_string().contains("MATCH"));
    }

    #[test]
    fn invalid_or_unvalidated_rule_rolls_back_without_touching_runtime_config() {
        let env = TestEnv::with_enabled_profile("rollback");
        let baseline_config = env.runtime_config();
        assert!(env.override_text().is_none());

        // 字段格式错误
        let invalid = create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "IP-CIDR",
            "not-a-cidr",
            "DIRECT",
            true,
            false,
        );
        assert!(invalid.unwrap_err().to_string().contains("CIDR"));
        // 策略不存在：由真实 mihomo -t 拒绝
        let missing_policy = create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN",
            "bad.example",
            "NoSuchGroup",
            true,
            false,
        );
        let message = missing_policy.unwrap_err().to_string();
        assert!(
            message.contains("NoSuchGroup") || message.contains("校验"),
            "错误应说明校验失败：{message}"
        );
        assert!(env.state().rules.is_empty(), "失败后不应写入数据库规则");
        assert_eq!(env.runtime_config(), baseline_config, "运行配置应保持不变");
        assert!(env.override_text().is_none(), "失败后不应留下覆盖文件");

        // 成功写入一条规则，再制造失败，确认旧规则与旧配置都保留
        let ok = create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN",
            "ok.example",
            "DIRECT",
            true,
            false,
        )
        .expect("valid rule");
        let rule_id = ok.state.rules[0].id.clone();
        let config_with_rule = env.runtime_config();
        let override_with_rule = env.override_text().expect("override exists");

        let bad_update = update_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            &rule_id,
            "DOMAIN",
            "ok.example",
            "GhostPolicy",
            true,
            false,
        );
        assert!(bad_update.is_err());
        assert_eq!(env.state().rules.len(), 1);
        assert_eq!(env.state().rules[0].policy, "DIRECT");
        assert_eq!(env.runtime_config(), config_with_rule);
        assert_eq!(env.override_text(), Some(override_with_rule));
    }

    #[test]
    fn enable_disable_edit_delete_and_reorder_rules() {
        let env = TestEnv::new("crud");
        let a = create_routing_rule(
            &env.paths, &env.db, &env.manager, "DOMAIN", "a.example", "DIRECT", true, false,
        )
        .expect("create a");
        let a_id = a.state.rules[0].id.clone();
        let b = create_routing_rule(
            &env.paths, &env.db, &env.manager, "DOMAIN", "b.example", "REJECT", true, false,
        )
        .expect("create b");
        let b_id = b.state.rules[1].id.clone();
        let m = create_routing_rule(
            &env.paths, &env.db, &env.manager, "MATCH", "", "DIRECT", true, false,
        )
        .expect("create match");
        let m_id = m.state.rules[2].id.clone();

        // 重排：MATCH 提交在前面也规范化到最后
        let reordered = reorder_routing_rules(
            &env.paths,
            &env.db,
            &env.manager,
            &[m_id.clone(), b_id.clone(), a_id.clone()],
        )
        .expect("reorder");
        let order: Vec<&str> = reordered
            .state
            .rules
            .iter()
            .map(|rule| rule.payload.as_str())
            .collect();
        assert_eq!(order, vec!["b.example", "a.example", ""]);
        assert_eq!(reordered.state.rules[2].rule_type, RuleType::Match);

        // 非法排序列表被拒绝且不改变状态
        assert!(reorder_routing_rules(
            &env.paths,
            &env.db,
            &env.manager,
            &[m_id.clone(), a_id.clone()],
        )
        .is_err());
        assert!(reorder_routing_rules(
            &env.paths,
            &env.db,
            &env.manager,
            &[a_id.clone(), a_id.clone(), m_id.clone()],
        )
        .is_err());

        // 停用 MATCH：运行配置退回订阅（无匹配）策略——这里没有启用配置，因此仅剩普通规则
        let disabled = set_routing_rule_enabled(
            &env.paths, &env.db, &env.manager, &m_id, false,
        )
        .expect("disable match");
        assert!(!disabled.state.rules.iter().find(|r| r.id == m_id).unwrap().enabled);
        assert_eq!(
            rule_types_in_config(&env.runtime_config()),
            vec!["DOMAIN,b.example,REJECT", "DOMAIN,a.example,DIRECT"]
        );

        // 编辑规则内容与策略；改为 IP-CIDR 并开启 no-resolve
        let edited = update_routing_rule(
            &env.paths, &env.db, &env.manager, &a_id, "ip-cidr", "10.0.0.0/8", "REJECT", true, true,
        )
        .expect("edit rule");
        assert_eq!(edited.state.rules[1].rule_type, RuleType::IpCidr);
        assert!(edited.state.rules[1].no_resolve);
        assert!(env.override_text().unwrap().contains("IP-CIDR,10.0.0.0/8,REJECT,no-resolve"));

        // 重复规则被拒绝
        let duplicate = create_routing_rule(
            &env.paths, &env.db, &env.manager, "DOMAIN", "b.example", "REJECT", true, false,
        );
        assert!(duplicate.unwrap_err().to_string().contains("已存在相同规则"));

        // 删除规则；不存在的 id 被拒绝
        let after_delete = delete_routing_rule(&env.paths, &env.db, &env.manager, &b_id)
            .expect("delete rule");
        assert_eq!(after_delete.state.rules.len(), 2);
        assert!(delete_routing_rule(&env.paths, &env.db, &env.manager, &b_id).is_err());

        // 停用剩余普通规则 + 删除 MATCH：无启用规则且无其它覆写键 → 覆写文件被移除
        set_routing_rule_enabled(&env.paths, &env.db, &env.manager, &a_id, false).unwrap();
        let no_match = delete_routing_rule(&env.paths, &env.db, &env.manager, &m_id)
            .expect("delete MATCH rule");
        assert_eq!(no_match.state.rules.len(), 1);
        assert!(!no_match.state.rules[0].enabled);
        assert!(env.override_text().is_none(), "无启用规则时应移除 override.yaml");
        assert!(rule_types_in_config(&env.runtime_config()).is_empty());
        let empty = delete_routing_rule(&env.paths, &env.db, &env.manager, &a_id)
            .expect("delete last disabled rule");
        assert!(empty.state.rules.is_empty());
        assert!(env.override_text().is_none());
    }

    #[test]
    fn override_preserves_other_keys_when_materializing_rules() {
        let env = TestEnv::new("preserve-override");
        profiles::write_text_atomic(
            &env.paths.override_path(),
            "dns:\n  enable: true\n  nameserver:\n    - 223.5.5.5\nrules:\n  - DOMAIN,old.example,DIRECT\n",
        )
        .expect("seed override");

        create_routing_rule(
            &env.paths, &env.db, &env.manager, "DOMAIN", "new.example", "DIRECT", true, false,
        )
        .expect("create rule");
        let text = env.override_text().expect("override");
        assert!(text.contains("dns:"), "其它覆写键应保留：{text}");
        assert!(text.contains("223.5.5.5"));
        assert!(!text.contains("old.example"), "旧 rules 段应被替换：{text}");
        assert!(text.contains("DOMAIN,new.example,DIRECT"));
        assert!(env.runtime_config().contains("223.5.5.5"));
    }

    #[test]
    fn import_and_export_round_trip_with_dedup_and_skipped_count() {
        let env = TestEnv::with_enabled_profile("import-export");
        let content = "# 我的规则\nrules:\n  - DOMAIN-SUFFIX,user.example,My Group\n  - IP-CIDR,10.0.0.0/8,DIRECT,no-resolve\n  - DOMAIN-SUFFIX,user.example,My Group\n  - MATCH,REJECT\n  - MATCH,DIRECT\n";
        let imported = import_routing_rules(&env.paths, &env.db, &env.manager, content)
            .expect("import rules");
        assert_eq!(imported.imported, 3);
        assert_eq!(imported.skipped, 2);
        assert_eq!(imported.state.rules.len(), 3);
        assert_eq!(imported.state.rules[2].rule_type, RuleType::Match);

        let exported = export_routing_rules(&env.db).expect("export");
        assert_eq!(exported.rule_count, 3);
        assert!(exported.content.contains("- DOMAIN-SUFFIX,user.example,My Group\n"));
        assert!(exported.content.contains("- IP-CIDR,10.0.0.0/8,DIRECT,no-resolve\n"));
        assert!(exported.content.contains("- MATCH,REJECT\n"));
        assert!(!exported.content.contains("sub.example"));

        // 导出的内容可原样重新导入（全部被识别为重复而跳过）
        let reimport =
            import_routing_rules(&env.paths, &env.db, &env.manager, &exported.content)
                .expect("reimport");
        assert_eq!(reimport.imported, 0);
        assert_eq!(reimport.skipped, 3);
        assert_eq!(reimport.state.rules.len(), 3);

        // 非法行整批拒绝且不改变现有规则
        let before = env.state().rules;
        let bad = import_routing_rules(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN,ok.example,DIRECT\nBAD-TYPE,a,b\n",
        );
        assert!(bad.unwrap_err().to_string().contains("第 2 行"));
        assert_eq!(env.state().rules, before);

        // 空内容 / 仅注释内容报错
        assert!(import_routing_rules(&env.paths, &env.db, &env.manager, "  \n# comment\n").is_err());
    }

    #[test]
    fn rules_apply_without_profile_and_survive_profile_disable() {
        let env = TestEnv::new("no-profile");
        // 无启用配置时只允许内置策略（Mihomo 内置 DIRECT/REJECT 等）
        let created = create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN",
            "intranet.example",
            "DIRECT",
            true,
            false,
        )
        .expect("rule with builtin policy");
        assert!(created.state.active_profile_name.is_none());
        assert_eq!(
            rule_types_in_config(&env.runtime_config()),
            vec!["DOMAIN,intranet.example,DIRECT"]
        );

        // 启用配置后规则仍保留并位于订阅规则之前
        let summary = profile_svc::import_local_profile(&env.paths, &env.db, "配置", SOURCE)
            .expect("import profile");
        profile_svc::enable_profile(&env.paths, &env.db, &summary.id, false).expect("enable");
        assert_eq!(
            rule_types_in_config(&env.runtime_config()),
            vec![
                "DOMAIN,intranet.example,DIRECT",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,DIRECT",
            ]
        );

        // 停用配置：订阅规则移除，但用户规则与覆写层保留
        let disabled = profile_svc::disable_profile(&env.paths, &env.db, &summary.id, false)
            .expect("disable profile");
        assert!(disabled.runtime_config_changed);
        assert_eq!(
            rule_types_in_config(&env.runtime_config()),
            vec!["DOMAIN,intranet.example,DIRECT"]
        );
        assert!(env.override_text().is_some());

        // 删除配置同样保留用户规则
        let deleted = profile_svc::delete_profile_with_files(&env.paths, &env.db, &summary.id, false)
            .expect("delete profile");
        assert!(!deleted.restart_required);
        assert_eq!(
            rule_types_in_config(&env.runtime_config()),
            vec!["DOMAIN,intranet.example,DIRECT"]
        );
    }

    #[test]
    fn validate_config_reports_real_mihomo_failure_for_bypassed_db_state() {
        let env = TestEnv::with_enabled_profile("validate");
        create_routing_rule(
            &env.paths, &env.db, &env.manager, "DOMAIN", "ok.example", "DIRECT", true, false,
        )
        .expect("valid rule");
        let result = validate_rules_config(&env.paths, &env.db).expect("validate command");
        assert!(result.valid, "message: {:?}", result.message);

        // 直接绕过服务写入不存在的策略：validate_rules_config 必须返回真实失败原因
        let now = now_ms();
        env.db
            .replace_routing_rules(&[RoutingRule {
                id: "ghost".to_string(),
                rule_type: RuleType::Domain,
                payload: "ghost.example".to_string(),
                policy: "GhostPolicy".to_string(),
                enabled: true,
                no_resolve: false,
                sort_order: 0,
                created_at: now,
                updated_at: now,
            }])
            .expect("bypass db write");
        let failed = validate_rules_config(&env.paths, &env.db).expect("validate result");
        assert!(!failed.valid);
        let message = failed.message.unwrap_or_default();
        assert!(message.contains("GhostPolicy"), "message: {message}");
        // 校验不修改运行配置
        assert!(env.runtime_config().contains("DOMAIN,ok.example,DIRECT"));
    }
}
