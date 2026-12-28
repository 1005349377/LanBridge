//! 配置恢复（P3-007-B）：从本地版本或备份文件恢复逻辑配置。
//!
//! 流程（持有维护标记与 `override_lock`）：
//! 1. 读取来源（严格版本文件名或上传文本），校验大小、JSON 结构、`format` / `formatVersion`、
//!    白名单设置、配置元数据与原文、规则表与 `override.yaml`；
//! 2. 按 `replace`（整体替换）或 `merge`（按 id / 顶层键合并）计算目标数据库状态与覆写文本，
//!    移除备份中的 `tun` 运行状态段，并依据目标规则表重新物化 `rules` 段；
//! 3. 以目标启用配置原文 + 覆写文本合成候选运行配置并执行真实 `mihomo -t`（失败不改动任何数据）；
//! 4. 自动创建恢复前快照（`pre_restore`，计入本地版本列表）；
//! 5. 单事务替换数据库（profiles / 规则 / 白名单设置）→ 原子写配置原文与 `override.yaml` →
//!    安装已校验的候选 `config.yaml`；任一步失败回滚数据库、原文、覆写与运行配置；
//! 6. 返回结果、警告（凭据不可恢复 / 原文缺失 / TUN 段移除）与是否需要重启核心。
//!
//! 凭据边界：备份包不包含订阅完整 URL 与 DPAPI 密文，替换模式下目标配置均无凭据；
//! 合并模式下同 id 的远程配置保留本机已有 `credential_ref`，新配置与替换模式均无凭据。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use serde_yaml_ng::{Mapping, Value};

use crate::core::error::AppResult;
use crate::core::time::now_ms;
use crate::database::profiles::{normalize_profile_name, MAX_PROFILE_NAME_CHARS};
use crate::database::restore::ConfigDbState;
use crate::database::settings::{self as settings_repo, SettingRow};
use crate::database::Database;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::maintenance::{ConfigRestoreOutcome, RestoreConfigRequest};
use crate::models::process::ProcessRule;
use crate::models::profile::{ProfileRecord, ProfileSourceType};
use crate::models::rule::{RoutingRule, RuleType};
use crate::process::validate as process_validate;
use crate::profiles::compose::parse_top_mapping;
use crate::profiles::service as profile_service;
use crate::profiles::{
    is_safe_profile_id, write_bytes_atomic, write_text_atomic, ProfilePaths,
    MAX_AUTO_UPDATE_INTERVAL_SECS, MIN_AUTO_UPDATE_INTERVAL_SECS,
};
use crate::rules::service as rules_service;
use crate::rules::validate as rule_validate;
use crate::security::credentials;
use crate::security::redact::{sanitize_log_line, truncate_chars};
use crate::tun::validate as tun_validate;

use super::bundle::{ConfigBackupBundle, ConfigBackupProfile};
use super::service;
use super::{
    error_message, maintenance_err, MaintenanceGuard, MaintenancePaths, BUNDLE_FORMAT,
    BUNDLE_FORMAT_VERSION, EXPORTED_SETTING_KEYS, MAX_CONFIG_BACKUP_BYTES, MAX_CONFIG_VERSIONS,
    MAX_RESTORE_OVERRIDE_BYTES, MAX_RESTORE_PROFILES, SNAPSHOT_SOURCE_PRE_RESTORE,
};

const RESTORE_MODE_REPLACE: &str = "replace";
const RESTORE_MODE_MERGE: &str = "merge";
const MAX_RULE_ID_CHARS: usize = 64;
const MAX_SOURCE_LABEL_CHARS: usize = 80;
const MAX_SETTING_VALUE_BYTES: usize = 64 * 1024;
const MAX_LAST_ERROR_CHARS: usize = 2000;
const MAX_SOURCE_URL_CHARS: usize = 2048;
const MAX_NAME_SUMMARY_ITEMS: usize = 5;

/// 恢复方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreMode {
    /// 整体替换：当前配置完全替换为备份内容
    Replace,
    /// 合并：保留当前项目，按 id / 顶层键合并备份内容
    Merge,
}

impl RestoreMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            RESTORE_MODE_REPLACE => Some(Self::Replace),
            RESTORE_MODE_MERGE => Some(Self::Merge),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Replace => RESTORE_MODE_REPLACE,
            Self::Merge => RESTORE_MODE_MERGE,
        }
    }
}

/// 单行化、脱敏并截断用于展示 / 错误消息的文本。
fn safe_label(raw: &str, max_chars: usize) -> String {
    let flattened: String = raw
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect();
    truncate_chars(&sanitize_log_line(&flattened, &[]), max_chars)
}

fn summarize_names(names: &[String]) -> String {
    if names.len() <= MAX_NAME_SUMMARY_ITEMS {
        names.join("、")
    } else {
        format!(
            "{} 等 {} 个",
            names[..MAX_NAME_SUMMARY_ITEMS].join("、"),
            names.len()
        )
    }
}

fn is_valid_rule_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_RULE_ID_CHARS
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn read_optional_bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// 读取恢复来源：返回 `(content, 展示用来源标签)`。
fn load_source(
    paths: &MaintenancePaths,
    request: &RestoreConfigRequest,
) -> AppResult<(String, String)> {
    match request.source_kind.trim() {
        "version" => {
            let file_name = request.file_name.as_deref().unwrap_or("").trim();
            if !service::is_valid_bundle_file_name(file_name) {
                return Err(service::invalid_name_error(file_name));
            }
            let path = paths.config_versions_dir().join(file_name);
            let metadata = match fs::metadata(&path) {
                Ok(meta) => meta,
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    return Err(maintenance_err(format!("未找到配置备份版本：{file_name}")));
                }
                Err(err) => {
                    return Err(maintenance_err(format!("读取配置备份版本失败：{err}")));
                }
            };
            if !metadata.is_file() {
                return Err(maintenance_err(format!("未找到配置备份版本：{file_name}")));
            }
            if metadata.len() > MAX_CONFIG_BACKUP_BYTES as u64 {
                return Err(maintenance_err(format!(
                    "备份文件过大（{} 字节，上限 {} 字节），未执行恢复",
                    metadata.len(),
                    MAX_CONFIG_BACKUP_BYTES
                )));
            }
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    return Err(maintenance_err(format!("未找到配置备份版本：{file_name}")));
                }
                Err(err) => {
                    return Err(maintenance_err(format!("读取配置备份版本失败：{err}")));
                }
            };
            let content = String::from_utf8(bytes).map_err(|_| {
                maintenance_err(format!("配置备份文件不是有效的 UTF-8 文本：{file_name}"))
            })?;
            Ok((content, file_name.to_string()))
        }
        "file" => {
            let content = request
                .content
                .clone()
                .ok_or_else(|| maintenance_err("未提供备份文件内容，未执行恢复"))?;
            let label = request
                .file_name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(|name| safe_label(name, MAX_SOURCE_LABEL_CHARS))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "上传的备份文件".to_string());
            Ok((content, label))
        }
        _ => Err(maintenance_err("恢复来源无效（仅支持 version / file）")),
    }
}

/// 校验备份包内容并规范化其中的规则表（全部校验先于任何写入 / 快照）。
fn validate_bundle_content(
    content: &str,
) -> AppResult<(ConfigBackupBundle, Vec<RoutingRule>, Vec<ProcessRule>)> {
    if content.len() > MAX_CONFIG_BACKUP_BYTES {
        return Err(maintenance_err(format!(
            "备份文件过大（{} 字节，上限 {} 字节），未执行恢复",
            content.len(),
            MAX_CONFIG_BACKUP_BYTES
        )));
    }
    let trimmed = content.trim_start_matches('\u{feff}');
    if trimmed.trim().is_empty() {
        return Err(maintenance_err("备份文件内容为空，未执行恢复"));
    }
    // 先按原始 JSON 检查 format / formatVersion，再按当前格式版本反序列化（P5-005 兼容层）：
    // 由更新版本写入的备份包（formatVersion 更高，或结构已变化导致当前结构解析失败）给出明确的
    // 「请升级应用」提示，而不是笼统的 JSON 格式错误。
    let raw_value: serde_json::Value = serde_json::from_str(trimmed).map_err(|err| {
        maintenance_err(format!(
            "备份文件格式无效：不是有效的配置备份 JSON（第 {} 行第 {} 列解析失败）",
            err.line(),
            err.column()
        ))
    })?;
    let raw_format = raw_value.get("format").and_then(|value| value.as_str());
    if raw_format != Some(BUNDLE_FORMAT) {
        let actual = raw_format
            .map(str::to_string)
            .unwrap_or_else(|| "缺失".to_string());
        return Err(maintenance_err(format!(
            "备份文件格式无效：format 应为 {BUNDLE_FORMAT}，实际为「{}」",
            safe_label(&actual, 40)
        )));
    }
    let raw_format_version = raw_value
        .get("formatVersion")
        .and_then(|value| value.as_u64());
    match raw_format_version {
        Some(version) if version == u64::from(BUNDLE_FORMAT_VERSION) => {}
        Some(version) if version > u64::from(BUNDLE_FORMAT_VERSION) => {
            return Err(maintenance_err(format!(
                "不支持的配置备份格式版本：{version}（由更新版本的 LanBridge 创建，请升级应用后再恢复；当前仅支持格式版本 {BUNDLE_FORMAT_VERSION}）"
            )));
        }
        Some(version) => {
            return Err(maintenance_err(format!(
                "不支持的配置备份格式版本：{version}（当前仅支持格式版本 {BUNDLE_FORMAT_VERSION}）"
            )));
        }
        None => {
            return Err(maintenance_err(
                "备份文件格式无效：缺少有效的格式版本（formatVersion）",
            ));
        }
    }
    let bundle: ConfigBackupBundle = serde_json::from_value(raw_value).map_err(|_| {
        maintenance_err(format!(
            "备份文件格式无效：内容结构与格式版本 {BUNDLE_FORMAT_VERSION} 不符"
        ))
    })?;
    if bundle.format != BUNDLE_FORMAT {
        return Err(maintenance_err(format!(
            "备份文件格式无效：format 应为 {BUNDLE_FORMAT}，实际为「{}」",
            safe_label(&bundle.format, 40)
        )));
    }
    if bundle.format_version != BUNDLE_FORMAT_VERSION {
        return Err(maintenance_err(format!(
            "不支持的配置备份格式版本：{}（当前仅支持格式版本 {BUNDLE_FORMAT_VERSION}）",
            bundle.format_version
        )));
    }
    if bundle.app_version.chars().count() > 64
        || bundle.app_version.chars().any(char::is_control)
    {
        return Err(maintenance_err("备份文件校验失败：应用版本字段无效"));
    }
    if bundle.source.is_empty()
        || bundle.source.len() > 40
        || !bundle
            .source
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err(maintenance_err("备份文件校验失败：来源字段无效"));
    }

    // 白名单设置
    let mut seen_settings: HashSet<&str> = HashSet::new();
    for setting in &bundle.settings {
        if !EXPORTED_SETTING_KEYS.contains(&setting.key.as_str()) {
            return Err(maintenance_err(format!(
                "备份文件校验失败：包含不支持的设置项「{}」",
                safe_label(&setting.key, 40)
            )));
        }
        if !seen_settings.insert(setting.key.as_str()) {
            return Err(maintenance_err(format!(
                "备份文件校验失败：设置项「{}」重复",
                setting.key
            )));
        }
        if setting.value_json.len() > MAX_SETTING_VALUE_BYTES {
            return Err(maintenance_err(format!(
                "备份文件校验失败：设置项「{}」内容过大（{} 字节，上限 {} 字节）",
                setting.key,
                setting.value_json.len(),
                MAX_SETTING_VALUE_BYTES
            )));
        }
        if setting.key == "basic_settings" {
            // 兼容层（P5-005）：与运行时读取相同的宽容解析（忽略未知字段、缺失用默认），
            // 避免更高版本写入的新字段导致旧版本拒绝恢复。
            if crate::basic::service::parse_stored_settings(&setting.value_json).is_none() {
                return Err(maintenance_err("备份文件校验失败：基础设置内容无效"));
            }
        } else {
            serde_json::from_str::<serde_json::Value>(&setting.value_json).map_err(|_| {
                maintenance_err(format!(
                    "备份文件校验失败：设置项「{}」内容不是有效 JSON",
                    setting.key
                ))
            })?;
        }
    }

    // 配置（profiles）
    if bundle.profiles.len() > MAX_RESTORE_PROFILES {
        return Err(maintenance_err(format!(
            "备份文件校验失败：配置数量 {} 超过上限 {}",
            bundle.profiles.len(),
            MAX_RESTORE_PROFILES
        )));
    }
    let mut seen_profile_ids: HashSet<&str> = HashSet::new();
    let mut enabled_count = 0usize;
    for profile in &bundle.profiles {
        let label = safe_label(&profile.name, 40);
        if !is_safe_profile_id(&profile.id) || !seen_profile_ids.insert(profile.id.as_str()) {
            return Err(maintenance_err(
                "备份文件校验失败：存在无效或重复的配置标识",
            ));
        }
        let trimmed_name = profile.name.trim();
        if trimmed_name.is_empty()
            || trimmed_name.chars().count() > MAX_PROFILE_NAME_CHARS
            || trimmed_name.chars().any(char::is_control)
        {
            return Err(maintenance_err(format!(
                "备份文件校验失败：配置「{label}」名称无效"
            )));
        }
        if ProfileSourceType::from_db_str(&profile.source_type).is_none() {
            return Err(maintenance_err(format!(
                "备份文件校验失败：配置「{label}」来源类型无效"
            )));
        }
        if let Some(url) = &profile.source_url {
            if url.chars().count() > MAX_SOURCE_URL_CHARS {
                return Err(maintenance_err(format!(
                    "备份文件校验失败：配置「{label}」的订阅地址展示值过长"
                )));
            }
        }
        if profile.file_path != ProfilePaths::relative_source_path(&profile.id) {
            return Err(maintenance_err(format!(
                "备份文件校验失败：配置「{label}」的原文路径无效"
            )));
        }
        if profile.auto_update_interval != 0
            && !(MIN_AUTO_UPDATE_INTERVAL_SECS..=MAX_AUTO_UPDATE_INTERVAL_SECS)
                .contains(&profile.auto_update_interval)
        {
            return Err(maintenance_err(format!(
                "备份文件校验失败：配置「{label}」自动更新间隔无效"
            )));
        }
        if let Some(error) = &profile.last_error {
            if error.chars().count() > MAX_LAST_ERROR_CHARS {
                return Err(maintenance_err(format!(
                    "备份文件校验失败：配置「{label}」的错误信息字段过长"
                )));
            }
        }
        if let Some(source) = &profile.source_yaml {
            profile_service::validate_import_content(source).map_err(|err| {
                maintenance_err(format!(
                    "备份文件校验失败：配置「{label}」原文无效（{}）",
                    safe_label(&error_message(&err), 160)
                ))
            })?;
        }
        if profile.enabled {
            if profile.source_yaml.is_none() {
                return Err(maintenance_err(format!(
                    "备份文件校验失败：启用的配置「{label}」缺少原文，无法恢复"
                )));
            }
            enabled_count += 1;
        }
    }
    if enabled_count > 1 {
        return Err(maintenance_err("备份文件校验失败：存在多个启用的配置"));
    }

    // 普通路由规则
    let mut routing: Vec<RoutingRule> = Vec::with_capacity(bundle.routing_rules.len());
    let mut seen_routing_ids: HashSet<&str> = HashSet::new();
    for raw in &bundle.routing_rules {
        if !is_valid_rule_id(&raw.id) || !seen_routing_ids.insert(raw.id.as_str()) {
            return Err(maintenance_err(
                "备份文件校验失败：存在无效或重复的路由规则标识",
            ));
        }
        let kind = RuleType::parse(&raw.rule_type).ok_or_else(|| {
            maintenance_err(format!(
                "备份文件校验失败：不支持的规则类型「{}」",
                safe_label(&raw.rule_type, 32)
            ))
        })?;
        if matches!(kind, RuleType::ProcessName | RuleType::ProcessPath) {
            return Err(maintenance_err(
                "备份文件校验失败：普通规则中包含进程规则类型（应位于进程规则）",
            ));
        }
        let normalized =
            rule_validate::normalize_rule(kind, &raw.payload, &raw.policy, raw.no_resolve)
                .map_err(|message| {
                    maintenance_err(format!(
                        "备份文件校验失败：路由规则无效（{}）",
                        safe_label(&message, 160)
                    ))
                })?;
        routing.push(RoutingRule {
            id: raw.id.clone(),
            rule_type: normalized.rule_type,
            payload: normalized.payload,
            policy: normalized.policy,
            enabled: raw.enabled,
            no_resolve: normalized.no_resolve,
            sort_order: raw.sort_order,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        });
    }

    // 进程规则
    let mut process: Vec<ProcessRule> = Vec::with_capacity(bundle.process_rules.len());
    let mut seen_process_ids: HashSet<&str> = HashSet::new();
    for raw in &bundle.process_rules {
        if !is_valid_rule_id(&raw.id) || !seen_process_ids.insert(raw.id.as_str()) {
            return Err(maintenance_err(
                "备份文件校验失败：存在无效或重复的进程规则标识",
            ));
        }
        let kind = RuleType::parse(&raw.rule_type).ok_or_else(|| {
            maintenance_err(format!(
                "备份文件校验失败：不支持的进程规则类型「{}」",
                safe_label(&raw.rule_type, 32)
            ))
        })?;
        if !matches!(kind, RuleType::ProcessName | RuleType::ProcessPath) {
            return Err(maintenance_err(
                "备份文件校验失败：进程规则类型仅支持 PROCESS-NAME / PROCESS-PATH",
            ));
        }
        let normalized = process_validate::normalize_process_rule(
            kind,
            &raw.process_name,
            &raw.process_path,
            &raw.policy,
        )
        .map_err(|message| {
            maintenance_err(format!(
                "备份文件校验失败：进程规则无效（{}）",
                safe_label(&message, 160)
            ))
        })?;
        process.push(ProcessRule {
            id: raw.id.clone(),
            rule_type: normalized.rule_type,
            process_name: normalized.process_name,
            process_path: normalized.process_path,
            policy: normalized.policy,
            enabled: raw.enabled,
            sort_order: raw.sort_order,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        });
    }

    if let Some(text) = &bundle.override_yaml {
        if text.len() > MAX_RESTORE_OVERRIDE_BYTES {
            return Err(maintenance_err(format!(
                "备份文件校验失败：override.yaml 过大（{} 字节，上限 {} 字节）",
                text.len(),
                MAX_RESTORE_OVERRIDE_BYTES
            )));
        }
    }

    // 规则表业务校验（单 MATCH / 去重 / 数量上限 / MATCH 置末尾）
    let tables = rules_service::validate_rule_tables(routing, process).map_err(|err| {
        maintenance_err(format!(
            "备份文件校验失败：{}",
            safe_label(&error_message(&err), 200)
        ))
    })?;
    Ok((bundle, tables.routing, tables.process))
}

fn profile_record_from_backup(
    backup: &ConfigBackupProfile,
    credential_ref: Option<String>,
) -> AppResult<ProfileRecord> {
    let source_type = ProfileSourceType::from_db_str(&backup.source_type)
        .ok_or_else(|| maintenance_err("备份文件校验失败：配置来源类型无效"))?;
    let name = normalize_profile_name(&backup.name)
        .map_err(|err| maintenance_err(format!("备份文件校验失败：配置名称无效（{err}）")))?;
    Ok(ProfileRecord {
        id: backup.id.clone(),
        name,
        source_type,
        source_url: backup.source_url.clone(),
        credential_ref,
        file_path: Some(ProfilePaths::relative_source_path(&backup.id)),
        enabled: backup.enabled,
        auto_update_interval: backup.auto_update_interval,
        last_updated_at: backup.last_updated_at,
        last_error: backup.last_error.clone(),
        created_at: backup.created_at,
        updated_at: backup.updated_at,
    })
}

type RoutingRuleKey = (RuleType, String, String, bool);

fn routing_rule_key(rule: &RoutingRule) -> AppResult<RoutingRuleKey> {
    let normalized = rule_validate::normalize_rule(
        rule.rule_type,
        &rule.payload,
        &rule.policy,
        rule.no_resolve,
    )
    .map_err(|message| maintenance_err(format!("当前规则数据无效，无法合并：{message}")))?;
    Ok((
        normalized.rule_type,
        normalized.payload,
        normalized.policy,
        normalized.no_resolve,
    ))
}

type ProcessRuleKey = (RuleType, String, String);

fn process_rule_key(rule: &ProcessRule) -> AppResult<ProcessRuleKey> {
    let normalized = process_validate::normalize_process_rule(
        rule.rule_type,
        &rule.process_name,
        &rule.process_path,
        &rule.policy,
    )
    .map_err(|message| maintenance_err(format!("当前进程规则数据无效，无法合并：{message}")))?;
    Ok((
        normalized.rule_type,
        normalized.payload().to_string(),
        normalized.policy,
    ))
}

/// 合并模式：当前规则表 + 备份规则表（按 id 覆盖、语义重复备份优先、备份 MATCH 生效、新 id 追加）。
fn merge_rule_tables(
    old_routing: Vec<RoutingRule>,
    old_process: Vec<ProcessRule>,
    bundle_routing: Vec<RoutingRule>,
    bundle_process: Vec<ProcessRule>,
) -> AppResult<(Vec<RoutingRule>, Vec<ProcessRule>)> {
    let mut bundle_routing_ids: HashSet<String> = HashSet::new();
    let mut bundle_routing_keys: HashSet<RoutingRuleKey> = HashSet::new();
    let mut bundle_has_match = false;
    for rule in &bundle_routing {
        bundle_routing_ids.insert(rule.id.clone());
        bundle_routing_keys.insert(routing_rule_key(rule)?);
        if rule.rule_type.is_match() {
            bundle_has_match = true;
        }
    }
    let mut routing: Vec<RoutingRule> = Vec::new();
    for rule in old_routing {
        if bundle_routing_ids.contains(&rule.id) {
            continue;
        }
        if bundle_has_match && rule.rule_type.is_match() {
            continue;
        }
        let key = routing_rule_key(&rule)?;
        if bundle_routing_keys.contains(&key) {
            continue;
        }
        routing.push(rule);
    }
    routing.extend(bundle_routing);

    let mut bundle_process_ids: HashSet<String> = HashSet::new();
    let mut bundle_process_keys: HashSet<ProcessRuleKey> = HashSet::new();
    for rule in &bundle_process {
        bundle_process_ids.insert(rule.id.clone());
        bundle_process_keys.insert(process_rule_key(rule)?);
    }
    let mut process: Vec<ProcessRule> = Vec::new();
    for rule in old_process {
        if bundle_process_ids.contains(&rule.id) {
            continue;
        }
        let key = process_rule_key(&rule)?;
        if bundle_process_keys.contains(&key) {
            continue;
        }
        process.push(rule);
    }
    process.extend(bundle_process);

    let tables = rules_service::validate_rule_tables(routing, process).map_err(|err| {
        maintenance_err(format!(
            "合并后的规则无效（{}）",
            safe_label(&error_message(&err), 200)
        ))
    })?;
    Ok((tables.routing, tables.process))
}

/// 合并模式：当前覆写顶层键 + 备份覆写顶层键（备份出现的键覆盖当前同名键，其它键保留）。
fn merge_override_text(current: Option<&str>, bundle: Option<&str>) -> AppResult<Option<String>> {
    let Some(bundle_text) = bundle.filter(|text| !text.trim().is_empty()) else {
        return Ok(current
            .filter(|text| !text.trim().is_empty())
            .map(str::to_string));
    };
    let mut base = match current.filter(|text| !text.trim().is_empty()) {
        Some(text) => parse_top_mapping(text, "用户覆写配置").map_err(|err| {
            maintenance_err(format!(
                "当前 override.yaml 无法解析，无法合并（{}）",
                safe_label(&err.to_string(), 140)
            ))
        })?,
        None => Mapping::new(),
    };
    let incoming = parse_top_mapping(bundle_text, "用户覆写配置").map_err(|err| {
        maintenance_err(format!(
            "恢复校验失败：{}",
            safe_label(&err.to_string(), 140)
        ))
    })?;
    let replace_keys = |base: &mut Mapping, incoming_key: &Value| {
        let incoming_name = incoming_key.as_str().map(str::to_string);
        let existing: Vec<Value> = base
            .keys()
            .filter(|key| match (key.as_str(), incoming_name.as_deref()) {
                (Some(current_name), Some(target_name)) => {
                    current_name.eq_ignore_ascii_case(target_name)
                }
                _ => *key == incoming_key,
            })
            .cloned()
            .collect();
        for key in existing {
            base.remove(&key);
        }
    };
    for (key, value) in incoming {
        replace_keys(&mut base, &key);
        base.insert(key, value);
    }
    if base.is_empty() {
        return Ok(None);
    }
    let yaml = serde_yaml_ng::to_string(&Value::Mapping(base))
        .map_err(|err| maintenance_err(format!("序列化 override.yaml 失败：{err}")))?;
    Ok(Some(yaml))
}

/// 应用失败时回滚数据库、配置原文与覆写文件（尽力而为）。
#[allow(clippy::too_many_arguments)]
fn rollback_restore(
    db: &Database,
    profile_paths: &ProfilePaths,
    old_profiles: &[ProfileRecord],
    old_sources: &HashMap<String, Option<Vec<u8>>>,
    old_routing: &[RoutingRule],
    old_process: &[ProcessRule],
    old_settings: &[SettingRow],
    old_override_bytes: Option<&[u8]>,
    target_profiles: &[ProfileRecord],
) {
    let old_keys: HashSet<&str> = old_settings.iter().map(|row| row.key.as_str()).collect();
    let settings_deletes: Vec<String> = EXPORTED_SETTING_KEYS
        .iter()
        .filter(|key| !old_keys.contains(**key))
        .map(|key| (*key).to_string())
        .collect();
    let state = ConfigDbState {
        profiles: old_profiles,
        routing: old_routing,
        process: old_process,
        settings_upserts: old_settings,
        settings_deletes: &settings_deletes,
    };
    let _ = db.apply_config_state(&state);

    let old_ids: HashSet<&str> = old_profiles.iter().map(|p| p.id.as_str()).collect();
    for profile in old_profiles {
        if !is_safe_profile_id(&profile.id) {
            continue;
        }
        match old_sources.get(&profile.id).and_then(|bytes| bytes.as_ref()) {
            Some(bytes) => {
                let _ = write_bytes_atomic(&profile_paths.source_path(&profile.id), bytes);
            }
            None => {
                let _ = fs::remove_dir_all(profile_paths.profile_dir(&profile.id));
            }
        }
    }
    for profile in target_profiles {
        if !old_ids.contains(profile.id.as_str()) && is_safe_profile_id(&profile.id) {
            let _ = fs::remove_dir_all(profile_paths.profile_dir(&profile.id));
        }
    }
    let override_path = profile_paths.override_path();
    match old_override_bytes {
        Some(bytes) => {
            let _ = write_bytes_atomic(&override_path, bytes);
        }
        None => {
            let _ = fs::remove_file(&override_path);
        }
    }
}

/// 从本地版本或备份文件恢复配置（整体替换 / 合并）。
pub fn restore_config(
    paths: &MaintenancePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    request: &RestoreConfigRequest,
) -> AppResult<ConfigRestoreOutcome> {
    let mode = RestoreMode::parse(&request.mode)
        .ok_or_else(|| maintenance_err("恢复方式无效（仅支持 replace / merge）"))?;
    let _maint = MaintenanceGuard::enter()?;
    let _guard = profile_service::override_lock();

    let (content, source_label) = load_source(paths, request)?;
    let (bundle, bundle_routing, bundle_process) = validate_bundle_content(&content)?;

    let profile_paths = ProfilePaths::new(paths.data_dir().to_path_buf());
    let working_dir = profile_paths.working_dir();

    // ---- 当前状态（用于合并计算与失败回滚）----
    let old_profiles = db.list_profiles()?;
    let old_routing = db.list_routing_rules()?;
    let old_process = db.list_process_rules()?;
    let old_settings = settings_repo::list_settings_by_keys(db, EXPORTED_SETTING_KEYS)?;
    let override_path = profile_paths.override_path();
    let old_override_bytes = read_optional_bytes(&override_path)
        .map_err(|err| maintenance_err(format!("读取当前用户覆写配置失败：{err}")))?;
    let old_override_text = old_override_bytes
        .as_ref()
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .map(str::to_string);

    let mut old_sources: HashMap<String, Option<Vec<u8>>> = HashMap::new();
    for profile in &old_profiles {
        if !is_safe_profile_id(&profile.id) {
            continue;
        }
        let bytes = read_optional_bytes(&profile_paths.source_path(&profile.id))
            .map_err(|err| maintenance_err(format!("读取当前配置原文失败：{err}")))?;
        old_sources.insert(profile.id.clone(), bytes);
    }

    // ---- 目标 profiles / 需要写入的原文 / 需要移除的旧目录 ----
    let mut target_profiles: Vec<ProfileRecord> = Vec::new();
    let mut write_sources: Vec<(String, String)> = Vec::new();
    let mut remove_dirs: Vec<String> = Vec::new();
    match mode {
        RestoreMode::Replace => {
            let mut target_ids: HashSet<&str> = HashSet::new();
            for backup in &bundle.profiles {
                target_profiles.push(profile_record_from_backup(backup, None)?);
                target_ids.insert(backup.id.as_str());
                match &backup.source_yaml {
                    Some(text) => write_sources.push((backup.id.clone(), text.clone())),
                    None => remove_dirs.push(backup.id.clone()),
                }
            }
            for old in &old_profiles {
                if is_safe_profile_id(&old.id) && !target_ids.contains(old.id.as_str()) {
                    remove_dirs.push(old.id.clone());
                }
            }
        }
        RestoreMode::Merge => {
            let mut merged = old_profiles.clone();
            let bundle_enabled_id = bundle
                .profiles
                .iter()
                .find(|profile| profile.enabled)
                .map(|profile| profile.id.clone());
            for backup in &bundle.profiles {
                let existing = merged.iter().find(|record| record.id == backup.id).cloned();
                let source_type = ProfileSourceType::from_db_str(&backup.source_type)
                    .ok_or_else(|| maintenance_err("备份文件校验失败：配置来源类型无效"))?;
                // 同 id 的远程配置保留本机凭据引用；其它情况不保留
                let credential_ref = if source_type == ProfileSourceType::Remote {
                    existing.as_ref().and_then(|record| record.credential_ref.clone())
                } else {
                    None
                };
                let record = profile_record_from_backup(backup, credential_ref)?;
                if let Some(text) = &backup.source_yaml {
                    write_sources.push((backup.id.clone(), text.clone()));
                }
                if let Some(position) = merged.iter().position(|item| item.id == backup.id) {
                    merged[position] = record;
                } else {
                    merged.push(record);
                }
            }
            if let Some(enabled_id) = bundle_enabled_id {
                for record in merged.iter_mut() {
                    record.enabled = record.id == enabled_id;
                }
            }
            target_profiles = merged;
        }
    }
    // 生效原文（用于候选运行配置与原文缺失提示；合并模式下备份未带原文时沿用当前磁盘原文）
    let bundle_sources: HashMap<&str, Option<&str>> = bundle
        .profiles
        .iter()
        .map(|profile| (profile.id.as_str(), profile.source_yaml.as_deref()))
        .collect();
    let mut effective_sources: HashMap<String, Option<String>> = HashMap::new();
    for profile in &target_profiles {
        let source = match bundle_sources.get(profile.id.as_str()) {
            Some(Some(text)) => Some((*text).to_string()),
            Some(None) => {
                if mode == RestoreMode::Merge {
                    old_sources
                        .get(&profile.id)
                        .and_then(|bytes| bytes.as_ref())
                        .and_then(|bytes| String::from_utf8(bytes.clone()).ok())
                } else {
                    None
                }
            }
            None => old_sources
                .get(&profile.id)
                .and_then(|bytes| bytes.as_ref())
                .and_then(|bytes| String::from_utf8(bytes.clone()).ok()),
        };
        effective_sources.insert(profile.id.clone(), source);
    }

    // ---- 目标规则表 ----
    let (target_routing, target_process) = match mode {
        RestoreMode::Replace => (bundle_routing, bundle_process),
        RestoreMode::Merge => {
            merge_rule_tables(old_routing.clone(), old_process.clone(), bundle_routing, bundle_process)?
        }
    };
    let target_tables = rules_service::RuleTables {
        routing: target_routing,
        process: target_process,
    };

    // ---- 目标白名单设置 ----
    let mut settings_upserts: Vec<SettingRow> = bundle
        .settings
        .iter()
        .map(|setting| SettingRow {
            key: setting.key.clone(),
            value_json: setting.value_json.clone(),
            updated_at_ms: setting.updated_at_ms,
        })
        .collect();
    settings_upserts.sort_by(|a, b| a.key.cmp(&b.key));
    let mut settings_deletes: Vec<String> = Vec::new();
    if mode == RestoreMode::Replace {
        let bundle_keys: HashSet<&str> = bundle.settings.iter().map(|s| s.key.as_str()).collect();
        for key in EXPORTED_SETTING_KEYS {
            if !bundle_keys.contains(*key) {
                settings_deletes.push((*key).to_string());
            }
        }
    }

    // ---- 目标 override.yaml：基底合并 → 移除 tun 段 → 按目标规则表物化 rules 段 ----
    let bundle_override = bundle
        .override_yaml
        .as_deref()
        .filter(|text| !text.trim().is_empty());
    let base_override = match mode {
        RestoreMode::Replace => bundle_override.map(str::to_string),
        RestoreMode::Merge => merge_override_text(old_override_text.as_deref(), bundle_override)?,
    };
    let tun_stripped = tun_validate::has_tun_key(base_override.as_deref());
    let stripped_override = tun_validate::render_override(base_override.as_deref(), false)
        .map_err(|err| {
            maintenance_err(format!(
                "恢复校验失败：override.yaml 无效（{}）",
                safe_label(&error_message(&err), 160)
            ))
        })?;
    let final_override = rules_service::render_override_from_existing(
        stripped_override.as_deref(),
        &target_tables,
    )
    .map_err(|err| {
        maintenance_err(format!(
            "恢复校验失败：{}",
            safe_label(&error_message(&err), 180)
        ))
    })?;

    // ---- 候选运行配置：合成 + 真实 mihomo -t（失败不改动任何数据）----
    let active_source: Option<String> = match target_profiles.iter().find(|profile| profile.enabled)
    {
        Some(profile) => match effective_sources.get(&profile.id).and_then(|s| s.clone()) {
            Some(text) => Some(text),
            None => {
                return Err(maintenance_err(format!(
                    "备份文件校验失败：启用的配置「{}」缺少原文，无法生成运行配置",
                    safe_label(&profile.name, 40)
                )));
            }
        },
        None => None,
    };
    let secret = profile_service::current_or_new_secret(&working_dir);
    let candidate = crate::chain::service::compose_candidate_with_chains(
        db,
        active_source.as_deref(),
        final_override.as_deref(),
        &secret,
    )
    .map_err(|err| {
        maintenance_err(format!(
            "恢复校验失败：运行配置无法合成（{}）",
            safe_label(&error_message(&err), 180)
        ))
    })?;
    let candidate_path = profile_service::prepare_validated_candidate(&working_dir, &candidate)
        .map_err(|err| {
            maintenance_err(format!(
                "运行配置校验未通过，未执行恢复：{}",
                safe_label(&error_message(&err), 300)
            ))
        })?;

    // ---- 恢复前自动快照（失败则中止且不改动任何数据）----
    let snapshot = match service::create_version_with_source(
        paths,
        db,
        env!("CARGO_PKG_VERSION"),
        now_ms(),
        MAX_CONFIG_BACKUP_BYTES,
        MAX_CONFIG_VERSIONS,
        SNAPSHOT_SOURCE_PRE_RESTORE,
    ) {
        Ok(entry) => entry,
        Err(err) => {
            let _ = fs::remove_file(&candidate_path);
            return Err(maintenance_err(format!(
                "创建恢复前快照失败，未执行恢复：{}",
                safe_label(&error_message(&err), 200)
            )));
        }
    };

    // ---- 数据库单事务替换 ----
    let db_state = ConfigDbState {
        profiles: &target_profiles,
        routing: &target_tables.routing,
        process: &target_tables.process,
        settings_upserts: &settings_upserts,
        settings_deletes: &settings_deletes,
    };
    if let Err(err) = db.apply_config_state(&db_state) {
        let _ = fs::remove_file(&candidate_path);
        return Err(maintenance_err(format!(
            "写入配置数据失败，未执行恢复：{err}"
        )));
    }

    // ---- 配置原文与 override.yaml ----
    let apply_files = (|| -> AppResult<()> {
        for (id, text) in &write_sources {
            if !is_safe_profile_id(id) {
                return Err(maintenance_err("配置标识无效，无法写入原文"));
            }
            write_text_atomic(&profile_paths.source_path(id), text)
                .map_err(|err| maintenance_err(format!("写入配置原文失败：{err}")))?;
        }
        for id in &remove_dirs {
            if !is_safe_profile_id(id) {
                continue;
            }
            let dir = profile_paths.profile_dir(id);
            if dir.exists() {
                fs::remove_dir_all(&dir)
                    .map_err(|err| maintenance_err(format!("清理旧配置原文失败：{err}")))?;
            }
        }
        match &final_override {
            Some(text) => write_text_atomic(&override_path, text)
                .map_err(|err| maintenance_err(format!("写入 override.yaml 失败：{err}")))?,
            None => match fs::remove_file(&override_path) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(maintenance_err(format!("删除 override.yaml 失败：{err}")));
                }
            },
        }
        Ok(())
    })();
    if let Err(err) = apply_files {
        let _ = fs::remove_file(&candidate_path);
        rollback_restore(
            db,
            &profile_paths,
            &old_profiles,
            &old_sources,
            &old_routing,
            &old_process,
            &old_settings,
            old_override_bytes.as_deref(),
            &target_profiles,
        );
        return Err(maintenance_err(format!("{}；已回滚本次恢复", error_message(&err))));
    }

    // ---- 安装已校验的候选运行配置（备份旧配置并替换；失败回滚）----
    let existing_config = match profile_service::read_current_config(&working_dir) {
        Ok(existing) => existing,
        Err(err) => {
            let _ = fs::remove_file(&candidate_path);
            rollback_restore(
                db,
                &profile_paths,
                &old_profiles,
                &old_sources,
                &old_routing,
                &old_process,
                &old_settings,
                old_override_bytes.as_deref(),
                &target_profiles,
            );
            return Err(err);
        }
    };
    let runtime_config_changed = match profile_service::install_validated_candidate(
        &working_dir,
        &candidate_path,
        &candidate,
        existing_config.as_deref(),
    ) {
        Ok(changed) => changed,
        Err(err) => {
            let _ = fs::remove_file(&candidate_path);
            rollback_restore(
                db,
                &profile_paths,
                &old_profiles,
                &old_sources,
                &old_routing,
                &old_process,
                &old_settings,
                old_override_bytes.as_deref(),
                &target_profiles,
            );
            return Err(maintenance_err(format!(
                "替换运行配置失败，已回滚本次恢复：{}",
                safe_label(&error_message(&err), 200)
            )));
        }
    };

    // ---- 替换模式：清理旧配置的凭据密文（尽力而为；目标配置不再引用它们）----
    if mode == RestoreMode::Replace {
        for profile in &old_profiles {
            if let Some(reference) = profile.credential_ref.as_deref() {
                if !reference.trim().is_empty() {
                    let _ = credentials::remove(paths.data_dir(), reference);
                }
            }
        }
    }

    // ---- 结果与警告 ----
    let mut warnings: Vec<String> = Vec::new();
    if tun_stripped {
        warnings.push(
            "备份中的 TUN 覆写段已移除（TUN 属运行状态）；恢复后请按需在 TUN 设置中重新启用。"
                .to_string(),
        );
    }
    let missing_source_names: Vec<String> = target_profiles
        .iter()
        .filter(|profile| {
            effective_sources
                .get(&profile.id)
                .map(|source| source.is_none())
                .unwrap_or(true)
        })
        .map(|profile| safe_label(&profile.name, 30))
        .collect();
    if !missing_source_names.is_empty() {
        warnings.push(format!(
            "{} 个配置原文缺失（备份中未包含原文），恢复后无法启用，请重新导入或更新：{}",
            missing_source_names.len(),
            summarize_names(&missing_source_names)
        ));
    }
    let credential_missing_names: Vec<String> = target_profiles
        .iter()
        .filter(|profile| {
            profile.source_type == ProfileSourceType::Remote && profile.credential_ref.is_none()
        })
        .map(|profile| safe_label(&profile.name, 30))
        .collect();
    if !credential_missing_names.is_empty() {
        warnings.push(format!(
            "{} 个远程订阅缺少订阅凭据（备份不包含订阅 URL 与凭据密文），无法更新订阅；请重新导入订阅 URL 以恢复凭据：{}",
            credential_missing_names.len(),
            summarize_names(&credential_missing_names)
        ));
    }

    let core_running = manager.status().running;
    let restart_required = core_running && runtime_config_changed;
    let state = service::get_state(paths, db)?;
    let summary = state.current_summary.clone();

    Ok(ConfigRestoreOutcome {
        source_label,
        mode: mode.as_str().to_string(),
        snapshot,
        summary,
        warnings,
        runtime_config_changed,
        restart_required,
        state,
        restored_at_ms: now_ms(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::profiles::NewProfile;
    use crate::database::settings as settings_store;
    use crate::maintenance::test_serial_lock;
    use crate::models::maintenance::ConfigVersionEntry;
    use crate::models::process::ProcessRule;
    use crate::models::profile::ProfileSourceType;
    use crate::models::rule::{RoutingRule, RuleType};
    use std::path::PathBuf;

    const SOURCE_A: &str = "proxies:\n  - name: node-a\n    type: direct\n";
    const SOURCE_REMOTE: &str = "proxies:\n  - name: node-remote\n    type: direct\n";
    const SOURCE_EXTRA: &str = "proxies:\n  - name: node-extra\n    type: direct\n";
    const OVERRIDE_INITIAL: &str = "dns:\n  enable: true\ntun:\n  enable: false\n";

    struct Seed {
        dir: PathBuf,
        db: Database,
        paths: MaintenancePaths,
        profile_paths: ProfilePaths,
        manager: MihomoProcessManager,
        local_id: String,
        remote_id: String,
    }

    impl Drop for Seed {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn temp_data_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-restore-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn seed(tag: &str) -> Seed {
        let dir = temp_data_dir(tag);
        let db = Database::open(&dir).expect("open db");
        let paths = MaintenancePaths::new(dir.clone());
        let profile_paths = ProfilePaths::new(dir.clone());

        let local = db
            .insert_profile(&NewProfile {
                name: "本地配置".to_string(),
                source_type: ProfileSourceType::Local,
                source_url: None,
                credential_ref: None,
                file_path: Some("profiles/placeholder/source.yaml".to_string()),
                auto_update_interval: 0,
            })
            .expect("insert local");
        write_text_atomic(&profile_paths.source_path(&local.id), SOURCE_A)
            .expect("write local source");
        db.update_profile_file_path(&local.id, Some(&ProfilePaths::relative_source_path(&local.id)))
            .expect("update local path");
        db.set_profile_enabled(&local.id, true)
            .expect("enable local");

        let remote = db
            .insert_profile(&NewProfile {
                name: "远程订阅".to_string(),
                source_type: ProfileSourceType::Remote,
                source_url: Some("https://sub.example.com/api?token=***".to_string()),
                credential_ref: Some("sub-cred-1".to_string()),
                file_path: Some("profiles/placeholder/source.yaml".to_string()),
                auto_update_interval: 3600,
            })
            .expect("insert remote");
        write_text_atomic(&profile_paths.source_path(&remote.id), SOURCE_REMOTE)
            .expect("write remote source");
        db.update_profile_file_path(
            &remote.id,
            Some(&ProfilePaths::relative_source_path(&remote.id)),
        )
        .expect("update remote path");
        write_bytes_atomic(&dir.join("secrets").join("sub-cred-1.bin"), b"DPAPI_CIPHER")
            .expect("write credential");

        db.replace_rule_tables(
            &[
                RoutingRule {
                    id: "rule-domain".to_string(),
                    rule_type: RuleType::DomainSuffix,
                    payload: "example.com".to_string(),
                    policy: "DIRECT".to_string(),
                    enabled: true,
                    no_resolve: false,
                    sort_order: 0,
                    created_at: 10,
                    updated_at: 20,
                },
                RoutingRule {
                    id: "rule-match".to_string(),
                    rule_type: RuleType::Match,
                    payload: String::new(),
                    policy: "DIRECT".to_string(),
                    enabled: true,
                    no_resolve: false,
                    sort_order: 1,
                    created_at: 10,
                    updated_at: 20,
                },
            ],
            &[ProcessRule {
                id: "proc-chrome".to_string(),
                rule_type: RuleType::ProcessName,
                process_name: "chrome.exe".to_string(),
                process_path: String::new(),
                policy: "DIRECT".to_string(),
                enabled: true,
                sort_order: 0,
                created_at: 10,
                updated_at: 20,
            }],
        )
        .expect("seed rules");

        settings_store::set_setting(&db, "basic_settings", r#"{"closeBehavior":"minimize_to_tray"}"#)
            .expect("set basic");
        settings_store::set_setting(&db, "other_setting", "\"KEEP\"").expect("set other");

        write_text_atomic(&profile_paths.override_path(), OVERRIDE_INITIAL)
            .expect("write override");

        Seed {
            dir,
            db,
            paths,
            profile_paths,
            manager: MihomoProcessManager::new(),
            local_id: local.id,
            remote_id: remote.id,
        }
    }

    fn create_version(seed: &Seed, ts: u64) -> ConfigVersionEntry {
        service::create_version_with_source(
            &seed.paths,
            &seed.db,
            "0.1.0",
            ts,
            MAX_CONFIG_BACKUP_BYTES,
            MAX_CONFIG_VERSIONS,
            "manual",
        )
        .expect("create version")
    }

    fn version_request(file_name: &str, mode: &str) -> RestoreConfigRequest {
        RestoreConfigRequest {
            source_kind: "version".to_string(),
            file_name: Some(file_name.to_string()),
            content: None,
            mode: mode.to_string(),
        }
    }

    fn file_request(name: &str, content: String, mode: &str) -> RestoreConfigRequest {
        RestoreConfigRequest {
            source_kind: "file".to_string(),
            file_name: Some(name.to_string()),
            content: Some(content),
            mode: mode.to_string(),
        }
    }

    fn bundle_json(seed: &Seed, file_name: &str) -> serde_json::Value {
        let text = fs::read_to_string(seed.paths.config_versions_dir().join(file_name))
            .expect("read bundle");
        serde_json::from_str(&text).expect("parse bundle json")
    }

    fn version_names(seed: &Seed) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(seed.paths.config_versions_dir())
            .map(|entries| {
                entries
                    .flatten()
                    .map(|item| item.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn fingerprint(seed: &Seed) -> String {
        let profiles: Vec<(String, String, bool, Option<String>)> = seed
            .db
            .list_profiles()
            .expect("profiles")
            .into_iter()
            .map(|p| (p.id, p.name, p.enabled, p.credential_ref))
            .collect();
        let routing: Vec<(String, String, String, bool)> = seed
            .db
            .list_routing_rules()
            .expect("routing")
            .into_iter()
            .map(|r| (r.id, r.rule_type.as_str().to_string(), r.payload, r.enabled))
            .collect();
        let process: Vec<(String, String, String, bool)> = seed
            .db
            .list_process_rules()
            .expect("process")
            .into_iter()
            .map(|r| (r.id, r.rule_type.as_str().to_string(), r.process_name, r.enabled))
            .collect();
        let basic = settings_store::get_setting(&seed.db, "basic_settings").expect("basic");
        let other = settings_store::get_setting(&seed.db, "other_setting").expect("other");
        let override_bytes = read_optional_bytes(&seed.profile_paths.override_path()).expect("ov");
        let config_bytes = fs::read(seed.profile_paths.runtime_config_path()).ok();
        format!(
            "profiles={profiles:?};routing={routing:?};process={process:?};basic={basic:?};other={other:?};override={override_bytes:?};config={config_bytes:?}"
        )
    }

    fn mutate_current(seed: &Seed) {
        // 新增一个当前独有的配置（连同原文）
        let extra = seed
            .db
            .insert_profile(&NewProfile {
                name: "当前独有".to_string(),
                source_type: ProfileSourceType::Local,
                source_url: None,
                credential_ref: None,
                file_path: Some("profiles/placeholder/source.yaml".to_string()),
                auto_update_interval: 0,
            })
            .expect("insert extra");
        write_text_atomic(&seed.profile_paths.source_path(&extra.id), SOURCE_EXTRA)
            .expect("write extra source");
        seed.db
            .update_profile_file_path(&extra.id, Some(&ProfilePaths::relative_source_path(&extra.id)))
            .expect("update extra path");
        // 修改当前规则、设置、覆写与运行配置
        seed.db
            .replace_rule_tables(
                &[RoutingRule {
                    id: "only-match".to_string(),
                    rule_type: RuleType::Match,
                    payload: String::new(),
                    policy: "REJECT".to_string(),
                    enabled: true,
                    no_resolve: false,
                    sort_order: 0,
                    created_at: 1,
                    updated_at: 1,
                }],
                &[],
            )
            .expect("replace rules");
        settings_store::set_setting(&seed.db, "basic_settings", r#"{"closeBehavior":"exit"}"#)
            .expect("set basic");
        write_text_atomic(&seed.profile_paths.override_path(), "# CURRENT_ONLY\n")
            .expect("write override");
        write_text_atomic(
            &seed.profile_paths.runtime_config_path(),
            "# old runtime config\nsecret: 'old-secret-value-0123456789abcdef'\n",
        )
        .expect("write config");
    }

    #[test]
    fn replace_restores_backup_content_and_cleans_old_credentials() {
        let _serial = test_serial_lock();
        let seed = seed("replace");
        let version = create_version(&seed, 1_700_000_000_000);
        mutate_current(&seed);
        let old_extra_count = seed.db.list_profiles().expect("profiles").len();
        assert_eq!(old_extra_count, 3);

        let outcome = restore_config(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &version_request(&version.file_name, "replace"),
        )
        .expect("restore replace");

        assert_eq!(outcome.mode, "replace");
        assert_eq!(outcome.source_label, version.file_name);
        let snapshot_json: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(
                seed.paths
                    .config_versions_dir()
                    .join(&outcome.snapshot.file_name),
            )
            .expect("read snapshot bundle"),
        )
        .expect("parse snapshot bundle");
        assert_eq!(snapshot_json["source"], serde_json::json!("pre_restore"));
        assert_eq!(outcome.snapshot.summary.profile_count, 3, "快照应记录恢复前的当前状态");
        assert!(outcome.runtime_config_changed);
        assert!(!outcome.restart_required, "核心未运行时不要求重启");
        assert_eq!(outcome.summary.profile_count, 2);
        assert_eq!(outcome.summary.routing_rule_count, 2);
        assert_eq!(outcome.summary.process_rule_count, 1);
        assert!(outcome.summary.override_present);
        assert_eq!(outcome.summary.missing_source_count, 0);
        assert_eq!(outcome.state.current_summary, outcome.summary);
        assert!(outcome.warnings.iter().any(|w| w.contains("TUN 覆写段已移除")));
        assert!(outcome.warnings.iter().any(|w| w.contains("远程订阅缺少订阅凭据")));
        assert!(!outcome.warnings.iter().any(|w| w.contains("原文缺失")));

        // 数据库恢复为备份内容
        let profiles = seed.db.list_profiles().expect("profiles");
        assert_eq!(profiles.len(), 2);
        let local = profiles.iter().find(|p| p.id == seed.local_id).unwrap();
        assert!(local.enabled);
        let remote = profiles.iter().find(|p| p.id == seed.remote_id).unwrap();
        assert!(!remote.enabled);
        assert!(remote.credential_ref.is_none(), "替换模式不恢复凭据");
        assert!(profiles.iter().all(|p| p.id != "当前独有"));
        let routing_ids: Vec<String> = seed
            .db
            .list_routing_rules()
            .expect("routing")
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(routing_ids, vec!["rule-domain", "rule-match"]);
        assert_eq!(seed.db.list_process_rules().expect("process").len(), 1);
        assert_eq!(
            settings_store::get_setting(&seed.db, "basic_settings").expect("basic"),
            Some(r#"{"closeBehavior":"minimize_to_tray"}"#.to_string())
        );
        assert_eq!(
            settings_store::get_setting(&seed.db, "other_setting").expect("other"),
            Some("\"KEEP\"".to_string()),
            "非白名单设置不受恢复影响"
        );

        // 旧配置目录与凭据密文被清理（仅保留备份中的两个配置目录）
        let mut profile_dirs: Vec<String> = fs::read_dir(seed.dir.join("profiles"))
            .expect("profiles dir")
            .flatten()
            .map(|item| item.file_name().to_string_lossy().into_owned())
            .collect();
        profile_dirs.sort();
        let mut expected_dirs = vec![seed.local_id.clone(), seed.remote_id.clone()];
        expected_dirs.sort();
        assert_eq!(profile_dirs, expected_dirs);
        assert!(!seed.dir.join("secrets").join("sub-cred-1.bin").exists());
        // 当前配置原文已恢复
        assert_eq!(
            fs::read_to_string(seed.profile_paths.source_path(&seed.local_id)).unwrap(),
            SOURCE_A
        );

        // override.yaml：保留 dns、移除 tun、按备份规则重新物化 rules
        let override_text =
            fs::read_to_string(seed.profile_paths.override_path()).expect("override");
        assert!(override_text.contains("dns:"));
        assert!(!override_text.contains("tun:"));
        assert!(override_text.contains("DOMAIN-SUFFIX,example.com,DIRECT"));
        assert!(override_text.contains("PROCESS-NAME,chrome.exe,DIRECT"));
        assert!(override_text.contains("MATCH,DIRECT"));

        // 运行配置已替换为已校验候选，且无残留候选文件
        let runtime = seed.profile_paths.runtime_config_path();
        assert!(runtime.is_file());
        let runtime_text = fs::read_to_string(&runtime).unwrap();
        assert!(runtime_text.contains("node-a"));
        assert!(!runtime_text.contains("# old runtime config"));
        assert!(!seed
            .profile_paths
            .working_dir()
            .join("config.yaml.candidate")
            .exists());
        // 版本列表：原备份版本 + 恢复前快照
        let versions = version_names(&seed);
        assert!(versions.contains(&version.file_name));
        let bundle_name = format!(
            "config-version-{}.json",
            outcome.snapshot.created_at_ms
        );
        assert!(versions.contains(&bundle_name));
    }

    #[test]
    fn replace_from_uploaded_file_without_settings_deletes_whitelisted_setting() {
        let _serial = test_serial_lock();
        let seed = seed("upload");
        let version = create_version(&seed, 1_700_000_000_000);
        let mut value = bundle_json(&seed, &version.file_name);
        value["settings"] = serde_json::json!([]);
        let local_idx = value["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .position(|p| p["id"] == serde_json::json!(seed.local_id))
            .unwrap();
        value["profiles"][local_idx]["name"] = serde_json::json!("上传恢复");

        let outcome = restore_config(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &file_request(
                "  my-backup.json  ",
                serde_json::to_string(&value).unwrap(),
                "replace",
            ),
        )
        .expect("restore from uploaded file");

        assert_eq!(outcome.mode, "replace");
        assert_eq!(outcome.source_label, "my-backup.json");
        assert_eq!(
            settings_store::get_setting(&seed.db, "basic_settings").expect("basic"),
            None,
            "备份中不存在的白名单设置应被删除"
        );
        assert_eq!(
            settings_store::get_setting(&seed.db, "other_setting").expect("other"),
            Some("\"KEEP\"".to_string()),
            "非白名单设置不删除"
        );
        let profiles = seed.db.list_profiles().expect("profiles");
        assert_eq!(profiles.len(), 2);
        assert_eq!(
            profiles.iter().find(|p| p.id == seed.local_id).unwrap().name,
            "上传恢复"
        );
    }

    #[test]
    fn merge_keeps_current_items_and_merges_by_id() {
        let _serial = test_serial_lock();
        let seed = seed("merge");
        let version = create_version(&seed, 1_700_000_000_000);

        // 备份中远程（停用）的 sourceYaml 置空：合并时应沿用当前磁盘原文
        let mut value = bundle_json(&seed, &version.file_name);
        let remote_idx = value["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .position(|p| p["id"] == serde_json::json!(seed.remote_id))
            .unwrap();
        value["profiles"][remote_idx]["sourceYaml"] = serde_json::Value::Null;
        let bundle_text = serde_json::to_string(&value).unwrap();

        // 当前状态改动
        let current_remote_source =
            "proxies:\n  - name: node-remote\n    type: direct\n# REMOTE_DISK_SENTINEL\n";
        write_text_atomic(
            &seed.profile_paths.source_path(&seed.remote_id),
            current_remote_source,
        )
        .expect("write current remote source");
        let current_only = seed
            .db
            .insert_profile(&NewProfile {
                name: "当前独有".to_string(),
                source_type: ProfileSourceType::Local,
                source_url: None,
                credential_ref: None,
                file_path: Some("profiles/placeholder/source.yaml".to_string()),
                auto_update_interval: 0,
            })
            .expect("insert current only");
        write_text_atomic(
            &seed.profile_paths.source_path(&current_only.id),
            SOURCE_EXTRA,
        )
        .expect("write current only source");
        seed.db
            .update_profile_file_path(
                &current_only.id,
                Some(&ProfilePaths::relative_source_path(&current_only.id)),
            )
            .expect("path");
        // 启用当前独有 → local 被停用；合并后备份的 local 应重新启用、当前独有停用
        seed.db
            .set_profile_enabled(&current_only.id, true)
            .expect("enable current only");

        seed.db
            .replace_rule_tables(
                &[
                    RoutingRule {
                        id: "r-dup".to_string(),
                        rule_type: RuleType::DomainSuffix,
                        payload: "example.com".to_string(),
                        policy: "DIRECT".to_string(),
                        enabled: true,
                        no_resolve: false,
                        sort_order: 0,
                        created_at: 1,
                        updated_at: 1,
                    },
                    RoutingRule {
                        id: "r-extra".to_string(),
                        rule_type: RuleType::Domain,
                        payload: "extra.test".to_string(),
                        policy: "DIRECT".to_string(),
                        enabled: true,
                        no_resolve: false,
                        sort_order: 1,
                        created_at: 1,
                        updated_at: 1,
                    },
                    RoutingRule {
                        id: "rule-match".to_string(),
                        rule_type: RuleType::Match,
                        payload: String::new(),
                        policy: "REJECT".to_string(),
                        enabled: true,
                        no_resolve: false,
                        sort_order: 2,
                        created_at: 1,
                        updated_at: 1,
                    },
                ],
                &[
                    ProcessRule {
                        id: "p-dup".to_string(),
                        rule_type: RuleType::ProcessName,
                        process_name: "chrome.exe".to_string(),
                        process_path: String::new(),
                        policy: "DIRECT".to_string(),
                        enabled: true,
                        sort_order: 0,
                        created_at: 1,
                        updated_at: 1,
                    },
                    ProcessRule {
                        id: "p-extra".to_string(),
                        rule_type: RuleType::ProcessName,
                        process_name: "firefox.exe".to_string(),
                        process_path: String::new(),
                        policy: "DIRECT".to_string(),
                        enabled: true,
                        sort_order: 1,
                        created_at: 1,
                        updated_at: 1,
                    },
                ],
            )
            .expect("mutate rules");
        settings_store::set_setting(&seed.db, "basic_settings", r#"{"closeBehavior":"exit"}"#)
            .expect("set basic");
        write_text_to_override(&seed, "log-level: warning\ndns:\n  enable: false\n");

        let outcome = restore_config(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &file_request("merge.json", bundle_text, "merge"),
        )
        .expect("merge restore");

        assert_eq!(outcome.mode, "merge");
        // 配置：local 被备份重新启用、名称为备份名称；当前独有保留但停用；远程保留凭据
        let profiles = seed.db.list_profiles().expect("profiles");
        assert_eq!(profiles.len(), 3);
        let local = profiles.iter().find(|p| p.id == seed.local_id).unwrap();
        assert!(local.enabled);
        assert_eq!(local.name, "本地配置");
        assert!(local.credential_ref.is_none());
        let remote = profiles.iter().find(|p| p.id == seed.remote_id).unwrap();
        assert!(!remote.enabled);
        assert_eq!(
            remote.credential_ref.as_deref(),
            Some("sub-cred-1"),
            "合并模式同 id 远程配置保留本机凭据引用"
        );
        let kept = profiles.iter().find(|p| p.id == current_only.id).unwrap();
        assert!(!kept.enabled, "备份启用的配置生效后其它配置停用");
        // 备份含原文的配置按备份覆盖；sourceYaml=null 时保留当前磁盘原文
        assert_eq!(
            fs::read_to_string(seed.profile_paths.source_path(&seed.local_id)).unwrap(),
            SOURCE_A
        );
        assert_eq!(
            fs::read_to_string(seed.profile_paths.source_path(&seed.remote_id)).unwrap(),
            current_remote_source
        );
        assert!(outcome.warnings.iter().all(|w| !w.contains("原文缺失")));

        // 规则：语义重复的当前规则移除，id 覆盖，新 id 追加，MATCH 以备份为准
        let routing = seed.db.list_routing_rules().expect("routing");
        let routing_ids: Vec<&str> = routing.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(routing_ids, vec!["r-extra", "rule-domain", "rule-match"]);
        let matched = routing.iter().find(|r| r.id == "rule-match").unwrap();
        assert_eq!(matched.policy, "DIRECT", "同 id 规则应以备份覆盖");
        let process = seed.db.list_process_rules().expect("process");
        let process_ids: Vec<&str> = process.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(process_ids, vec!["p-extra", "proc-chrome"]);
        // 设置：白名单设置被备份覆盖；非白名单保留
        assert_eq!(
            settings_store::get_setting(&seed.db, "basic_settings").expect("basic"),
            Some(r#"{"closeBehavior":"minimize_to_tray"}"#.to_string())
        );
        assert_eq!(
            settings_store::get_setting(&seed.db, "other_setting").expect("other"),
            Some("\"KEEP\"".to_string())
        );
        // override：顶层键合并（保留 log-level、dns 覆盖为备份值、移除 tun）、重新物化 rules
        let override_text =
            fs::read_to_string(seed.profile_paths.override_path()).expect("override");
        assert!(override_text.contains("log-level: warning"));
        assert!(!override_text.contains("tun:"));
        assert!(override_text.contains("enable: true"));
        assert!(override_text.contains("DOMAIN,extra.test,DIRECT"));
        assert!(override_text.contains("DOMAIN-SUFFIX,example.com,DIRECT"));
        assert!(override_text.contains("MATCH,DIRECT"));
        // 候选运行配置使用备份原文（启用的本地配置）
        let runtime_text =
            fs::read_to_string(seed.profile_paths.runtime_config_path()).expect("runtime");
        assert!(runtime_text.contains("node-a"));
        assert!(!runtime_text.contains("REMOTE_DISK_SENTINEL"));
        assert!(outcome.runtime_config_changed);
        assert_eq!(outcome.summary.profile_count, 3);
        assert_eq!(outcome.summary.routing_rule_count, 3);
        assert_eq!(outcome.summary.process_rule_count, 2);
    }

    fn write_text_to_override(seed: &Seed, text: &str) {
        write_text_atomic(&seed.profile_paths.override_path(), text).expect("write override");
    }

    #[test]
    fn rejects_invalid_request_parameters_and_version_names_without_changes() {
        let _serial = test_serial_lock();
        let seed = seed("bad-request");
        let version = create_version(&seed, 1_700_000_000_000);
        let before = fingerprint(&seed);
        let versions_before = version_names(&seed);

        let cases: Vec<(RestoreConfigRequest, &str)> = vec![
            (version_request(&version.file_name, "overwrite"), "恢复方式无效"),
            (
                RestoreConfigRequest {
                    source_kind: "cloud".to_string(),
                    file_name: Some(version.file_name.clone()),
                    content: None,
                    mode: "replace".to_string(),
                },
                "恢复来源无效",
            ),
            (version_request("../lanbridge.db", "replace"), "配置备份文件名无效"),
            (version_request("config-version-abc.json", "replace"), "配置备份文件名无效"),
            (version_request("config-version-1700000000001.json", "replace"), "未找到配置备份版本"),
            (
                RestoreConfigRequest {
                    source_kind: "file".to_string(),
                    file_name: Some("empty.json".to_string()),
                    content: None,
                    mode: "replace".to_string(),
                },
                "未提供备份文件内容",
            ),
            (file_request("empty.json", "   \n".to_string(), "replace"), "备份文件内容为空"),
            (file_request("bad.json", "{not json".to_string(), "replace"), "不是有效的配置备份 JSON"),
        ];

        for (request, expected) in cases {
            let err = restore_config(&seed.paths, &seed.db, &seed.manager, &request)
                .expect_err(&format!("应拒绝：{expected}"));
            let message = err.to_string();
            assert!(message.contains(expected), "期望包含「{expected}」，实际：{message}");
            assert_eq!(fingerprint(&seed), before, "失败不得改动数据：{expected}");
            assert_eq!(version_names(&seed), versions_before, "失败不得新增版本：{expected}");
        }
    }

    #[test]
    fn newer_bundle_format_is_rejected_with_upgrade_hint_and_future_settings_are_accepted() {
        let _serial = test_serial_lock();
        let seed = seed("newer-format");
        let version = create_version(&seed, 1_700_000_000_000);
        let before = fingerprint(&seed);
        let versions_before = version_names(&seed);

        // 更高版本写入的备份包：formatVersion = 2，且结构已变化（旧版结构无法解析）——
        // 应给出「由更新版本创建，请升级应用」提示，而不是笼统的 JSON 解析失败
        let mut newer = bundle_json(&seed, &version.file_name);
        newer["formatVersion"] = serde_json::json!(2);
        newer["newSection"] = serde_json::json!({"anything": true});
        newer.as_object_mut().unwrap().remove("profiles");
        let err = restore_config(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &file_request(
                "config-version-newer.json",
                serde_json::to_string(&newer).unwrap(),
                "replace",
            ),
        )
        .expect_err("newer format must be rejected");
        let message = err.to_string();
        assert!(message.contains("不支持的配置备份格式版本：2"), "{message}");
        assert!(message.contains("由更新版本的 LanBridge 创建"), "{message}");
        assert!(message.contains("请升级应用"), "{message}");
        assert_eq!(fingerprint(&seed), before, "拒绝时不得改动数据");
        assert_eq!(version_names(&seed), versions_before, "拒绝时不得新增版本");

        // 兼容层（P5-005）：formatVersion 1 的 basic_settings 带未知字段（更高版本写入）仍可恢复，
        // 且原始 JSON 原样入库（运行时读取按宽容解析处理）
        let future_value = r#"{"closeBehavior":"minimize","futureSetting":true}"#;
        let mut future = bundle_json(&seed, &version.file_name);
        future["settings"][0]["valueJson"] = serde_json::json!(future_value);
        restore_config(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &file_request(
                "future-settings.json",
                serde_json::to_string(&future).unwrap(),
                "replace",
            ),
        )
        .expect("future basic_settings should be accepted by compatible validator");
        assert_eq!(
            settings_store::get_setting(&seed.db, "basic_settings")
                .expect("read basic")
                .as_deref(),
            Some(future_value)
        );
    }

    #[test]
    fn rejects_structurally_invalid_bundles_without_changes() {
        let _serial = test_serial_lock();
        let seed = seed("bad-structure");
        let version = create_version(&seed, 1_700_000_000_000);
        let base = bundle_json(&seed, &version.file_name);
        let before = fingerprint(&seed);
        let versions_before = version_names(&seed);

        type Mutator = Box<dyn Fn(&mut serde_json::Value)>;
        let local_idx = base["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .position(|p| p["enabled"] == serde_json::json!(true))
            .unwrap();
        let remote_idx = base["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .position(|p| p["enabled"] == serde_json::json!(false))
            .unwrap();
        let rule_idx = 0usize;

        let cases: Vec<(&str, Mutator, &str)> = vec![
            (
                "format",
                Box::new(|v| v["format"] = serde_json::json!("other-format")),
                "format 应为",
            ),
            (
                "formatVersion",
                Box::new(|v| v["formatVersion"] = serde_json::json!(2)),
                "不支持的配置备份格式版本",
            ),
            (
                "appVersion",
                Box::new(|v| v["appVersion"] = serde_json::json!("bad\u{0001}")),
                "应用版本字段无效",
            ),
            (
                "source",
                Box::new(|v| v["source"] = serde_json::json!("bad source!")),
                "来源字段无效",
            ),
            (
                "unknown setting",
                Box::new(|v| {
                    v["settings"].as_array_mut().unwrap().push(serde_json::json!({
                        "key": "other_setting",
                        "valueJson": "1",
                        "updatedAtMs": 1
                    }))
                }),
                "不支持的设置项",
            ),
            (
                "duplicate setting",
                Box::new(|v| {
                    let first = v["settings"][0].clone();
                    v["settings"].as_array_mut().unwrap().push(first);
                }),
                "重复",
            ),
            (
                "bad basic_settings",
                Box::new(|v| {
                    v["settings"][0]["valueJson"] =
                        serde_json::json!("{\"closeBehavior\":\"bogus\"}");
                }),
                "基础设置内容无效",
            ),
            (
                "oversized setting",
                Box::new(|v| {
                    v["settings"][0]["valueJson"] = serde_json::json!(" ".repeat(64 * 1024 + 1));
                }),
                "内容过大",
            ),
            (
                "too many profiles",
                Box::new(move |v| {
                    let template = v["profiles"][0].clone();
                    let mut list = Vec::new();
                    for i in 0..201 {
                        let mut item = template.clone();
                        item["id"] = serde_json::json!(format!("p-{i}"));
                        item["filePath"] =
                            serde_json::json!(format!("profiles/p-{i}/source.yaml"));
                        list.push(item);
                    }
                    v["profiles"] = serde_json::Value::Array(list);
                }),
                "超过上限",
            ),
            (
                "unsafe profile id",
                Box::new(|v| v["profiles"][0]["id"] = serde_json::json!("../evil")),
                "无效或重复的配置标识",
            ),
            (
                "duplicate profile id",
                Box::new(move |v| {
                    v["profiles"][1]["id"] = v["profiles"][0]["id"].clone();
                }),
                "无效或重复的配置标识",
            ),
            (
                "empty profile name",
                Box::new(|v| v["profiles"][0]["name"] = serde_json::json!("   ")),
                "名称无效",
            ),
            (
                "bad sourceType",
                Box::new(|v| v["profiles"][0]["sourceType"] = serde_json::json!("cloud")),
                "来源类型无效",
            ),
            (
                "bad filePath",
                Box::new(|v| {
                    v["profiles"][0]["filePath"] = serde_json::json!("profiles/other/source.yaml");
                }),
                "原文路径无效",
            ),
            (
                "bad autoUpdateInterval",
                Box::new(|v| v["profiles"][0]["autoUpdateInterval"] = serde_json::json!(30)),
                "自动更新间隔无效",
            ),
            (
                "too long sourceUrl",
                Box::new(|v| {
                    v["profiles"][0]["sourceUrl"] = serde_json::json!("u".repeat(2049));
                }),
                "订阅地址展示值过长",
            ),
            (
                "too long lastError",
                Box::new(|v| {
                    v["profiles"][0]["lastError"] = serde_json::json!("x".repeat(2001));
                }),
                "错误信息字段过长",
            ),
            (
                "invalid sourceYaml",
                Box::new(move |v| {
                    v["profiles"][local_idx]["sourceYaml"] =
                        serde_json::json!("rules: not-a-list\n");
                }),
                "原文无效",
            ),
            (
                "enabled profile without source",
                Box::new(move |v| {
                    v["profiles"][local_idx]["sourceYaml"] = serde_json::Value::Null;
                }),
                "缺少原文",
            ),
            (
                "multiple enabled profiles",
                Box::new(move |v| {
                    v["profiles"][remote_idx]["enabled"] = serde_json::json!(true);
                    v["profiles"][remote_idx]["sourceYaml"] = serde_json::json!(SOURCE_REMOTE);
                }),
                "存在多个启用的配置",
            ),
            (
                "process rule type in routing rules",
                Box::new(move |v| {
                    v["routingRules"][rule_idx]["ruleType"] =
                        serde_json::json!("PROCESS-NAME");
                }),
                "普通规则中包含进程规则类型",
            ),
            (
                "unsupported routing rule type",
                Box::new(move |v| {
                    v["routingRules"][rule_idx]["ruleType"] = serde_json::json!("GEOSITE");
                }),
                "不支持的规则类型",
            ),
            (
                "duplicate routing rule id",
                Box::new(|v| {
                    v["routingRules"][1]["id"] = v["routingRules"][0]["id"].clone();
                }),
                "无效或重复的路由规则标识",
            ),
            (
                "duplicate routing rule semantics",
                Box::new(|v| {
                    let mut dup = v["routingRules"][0].clone();
                    dup["id"] = serde_json::json!("r-dup");
                    v["routingRules"].as_array_mut().unwrap().push(dup);
                }),
                "存在重复规则",
            ),
            (
                "wrong process rule type",
                Box::new(|v| {
                    v["processRules"][0]["ruleType"] = serde_json::json!("DOMAIN");
                }),
                "进程规则类型仅支持",
            ),
            (
                "duplicate process rule semantics",
                Box::new(|v| {
                    let mut dup = v["processRules"][0].clone();
                    dup["id"] = serde_json::json!("p-dup");
                    v["processRules"].as_array_mut().unwrap().push(dup);
                }),
                "存在重复进程规则",
            ),
            (
                "non-mapping override",
                Box::new(|v| v["overrideYaml"] = serde_json::json!("- a\n- b\n")),
                "override.yaml 无效",
            ),
            (
                "oversized override",
                Box::new(|v| {
                    v["overrideYaml"] = serde_json::json!("a".repeat(MAX_RESTORE_OVERRIDE_BYTES + 1));
                }),
                "override.yaml 过大",
            ),
        ];

        for (label, mutate, expected) in cases {
            let mut value = base.clone();
            mutate(&mut value);
            let content = serde_json::to_string(&value).expect("serialize");
            let err = restore_config(
                &seed.paths,
                &seed.db,
                &seed.manager,
                &file_request("invalid.json", content, "replace"),
            )
            .expect_err(&format!("应拒绝非法结构：{label}"));
            let message = err.to_string();
            assert!(
                message.contains(expected),
                "[{label}] 期望包含「{expected}」，实际：{message}"
            );
            assert_eq!(fingerprint(&seed), before, "[{label}] 失败不得改动任何数据");
            assert_eq!(version_names(&seed), versions_before, "[{label}] 失败不得新增版本");
        }
    }

    #[test]
    fn rejects_runtime_config_failing_real_validation_without_snapshot() {
        let _serial = test_serial_lock();
        let seed = seed("bad-runtime");
        let version = create_version(&seed, 1_700_000_000_000);
        let mut value = bundle_json(&seed, &version.file_name);
        // 规则引用不存在的策略：应用层校验通过，但真实 mihomo -t 应拒绝
        value["routingRules"].as_array_mut().unwrap().push(serde_json::json!({
            "id": "r-ghost",
            "ruleType": "DOMAIN",
            "payload": "ghost.test",
            "policy": "GhostPolicy",
            "enabled": true,
            "noResolve": false,
            "sortOrder": 99,
            "createdAt": 1,
            "updatedAt": 1
        }));
        let before = fingerprint(&seed);
        let expected_versions = version_names(&seed);
        let err = restore_config(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &file_request("ghost.json", serde_json::to_string(&value).unwrap(), "replace"),
        )
        .expect_err("真实校验失败必须拒绝恢复");
        let message = err.to_string();
        assert!(
            message.contains("运行配置校验未通过，未执行恢复"),
            "message: {message}"
        );
        assert_eq!(fingerprint(&seed), before, "未改动任何数据且不创建快照");
        assert_eq!(version_names(&seed), expected_versions, "未创建快照");
        assert!(!seed
            .profile_paths
            .working_dir()
            .join("config.yaml.candidate")
            .exists());
    }

    #[test]
    fn rolls_back_database_and_files_when_runtime_config_install_fails() {
        let _serial = test_serial_lock();
        let seed = seed("rollback");
        let version = create_version(&seed, 1_700_000_000_000);
        mutate_current(&seed);
        // 让读取当前运行配置失败（config.yaml 位置被目录占用）以触发回滚
        let runtime = seed.profile_paths.runtime_config_path();
        let _ = fs::remove_file(&runtime);
        fs::create_dir_all(&runtime).expect("make dir at config path");
        fs::write(runtime.join("blocker"), b"x").expect("blocker file");
        let before = fingerprint(&seed);
        let extra_count = seed.db.list_profiles().expect("profiles").len();
        let expected_versions = version_names(&seed);

        let err = restore_config(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &version_request(&version.file_name, "replace"),
        )
        .expect_err("安装运行配置失败应回滚");
        let message = err.to_string();
        assert!(!message.is_empty());
        assert_eq!(fingerprint(&seed), before, "数据库与文件应回滚到恢复前状态");
        assert_eq!(seed.db.list_profiles().expect("profiles").len(), extra_count);
        assert!(seed
            .profile_paths
            .override_path()
            .is_file());
        assert_eq!(
            fs::read_to_string(seed.profile_paths.override_path()).unwrap(),
            "# CURRENT_ONLY\n"
        );
        assert_eq!(
            settings_store::get_setting(&seed.db, "basic_settings").expect("basic"),
            Some(r#"{"closeBehavior":"exit"}"#.to_string())
        );
        assert!(!seed
            .profile_paths
            .working_dir()
            .join("config.yaml.candidate")
            .exists());
        // 恢复前快照应保留（可用于再次恢复或导出）：原版本文件之外新增快照包与元数据
        let after_versions = version_names(&seed);
        assert!(
            after_versions.len() > expected_versions.len(),
            "回滚后应保留恢复前快照：{after_versions:?}"
        );
        assert!(after_versions
            .iter()
            .any(|name| name.ends_with(".meta.json") && !expected_versions.contains(name)));
        let _ = fs::remove_dir_all(&runtime);
    }

    #[test]
    fn rejects_concurrent_restore_while_maintenance_active() {
        let _serial = test_serial_lock();
        let seed = seed("busy");
        let version = create_version(&seed, 1_700_000_000_000);
        let guard = super::super::MaintenanceGuard::enter().expect("enter guard");
        let err = restore_config(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &version_request(&version.file_name, "replace"),
        )
        .expect_err("维护操作进行中应拒绝并发恢复");
        assert!(err.to_string().contains("正在执行恢复或重置操作"));
        drop(guard);
        assert!(!super::super::is_maintenance_active());
    }
}
