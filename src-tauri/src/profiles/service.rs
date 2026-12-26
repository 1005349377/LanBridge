//! 配置导入、更新、启用 / 停用、删除、备份恢复与自动更新调度（P2-002）。
//!
//! 关键约束：
//! - 任何导入 / 更新在完整校验通过前不写入源文件、不替换 `config.yaml`；失败保留旧内容；
//! - 订阅完整 URL 只通过 DPAPI 密文保存与取回，数据库 `source_url` 仅存脱敏值，错误与 `last_error` 不含 URL 或凭据；
//! - 启用 / 停用 / 删除启用配置 / 恢复备份后，运行配置变更但核心运行中时不自动重启，
//!   通过 `restartRequired` 提示界面；
//! - 同一配置的刷新（手动与自动更新共用）通过进程内单飞表串行，不并发执行。

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::profiles::{normalize_profile_name, NewProfile};
use crate::database::Database;
use crate::mihomo::config;
use crate::models::mihomo::MihomoPorts;
use crate::models::profile::{
    ConfigBackupEntry, ConfigRestoreResult, DeletedProfile, ProfileMutationResult, ProfileRecord,
    ProfileSourceType, ProfileSummary,
};
use crate::security::{credentials, redact};

use super::compose::{compose_runtime_config, ManagedRuntime};
use super::{
    backup, remote, validate, ProfilePaths, CREDENTIAL_REF_PREFIX, MAX_PROFILE_CONTENT_BYTES,
    MAX_AUTO_UPDATE_INTERVAL_SECS, MIN_AUTO_UPDATE_INTERVAL_SECS,
};

fn profile_err(message: impl Into<String>) -> AppError {
    AppError::Profile(message.into())
}

/// 用户覆写层 `custom/override.yaml` 读改写的进程内互斥锁（规则 / DNS 等物化方共用），
/// 避免并发读改写互相覆盖顶层键。
pub(crate) fn override_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn require_profile(db: &Database, id: &str) -> AppResult<ProfileRecord> {
    if !super::is_safe_profile_id(id) {
        return Err(profile_err("配置标识无效"));
    }
    db.get_profile(id)?
        .ok_or_else(|| profile_err(format!("未找到配置：{id}")))
}

fn load_summary(db: &Database, id: &str) -> AppResult<ProfileSummary> {
    let record = require_profile(db, id)?;
    Ok(ProfileSummary::from(&record))
}

/// 校验自动更新间隔：`0`（关闭）或 [`MIN_AUTO_UPDATE_INTERVAL_SECS`, `MAX_AUTO_UPDATE_INTERVAL_SECS`] 秒。
pub fn validate_auto_update_interval(secs: u64) -> AppResult<()> {
    if secs == 0
        || (MIN_AUTO_UPDATE_INTERVAL_SECS..=MAX_AUTO_UPDATE_INTERVAL_SECS).contains(&secs)
    {
        return Ok(());
    }
    Err(profile_err(format!(
        "自动更新间隔无效：需为 0（关闭）或 {MIN_AUTO_UPDATE_INTERVAL_SECS}–{MAX_AUTO_UPDATE_INTERVAL_SECS} 秒"
    )))
}

/// 校验导入的配置文本：大小上限、非空、YAML 可解析、顶层结构与关键键类型合法。
///
/// 对常见的「非 Clash 配置」响应给出可操作的错误提示：HTML 错误页、明文节点分享链接、
/// Base64 编码节点列表、订阅服务器返回的 JSON 错误信息。
pub fn validate_import_content(content: &str) -> AppResult<()> {
    if content.len() > MAX_PROFILE_CONTENT_BYTES {
        return Err(profile_err(format!(
            "配置内容过大（{} 字节，上限 {} 字节）",
            content.len(),
            MAX_PROFILE_CONTENT_BYTES
        )));
    }
    let trimmed = content.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(profile_err("YAML 结构无效（导入配置）：内容为空"));
    }
    if let Some(message) = describe_unsupported_text_payload(trimmed) {
        return Err(profile_err(message));
    }
    let map = super::compose::parse_top_mapping(trimmed, "导入配置")
        .map_err(|err| profile_err(err.to_string()))?;
    super::compose::validate_structure(&map, "导入配置")
        .map_err(|err| profile_err(err.to_string()))?;
    if let Some(message) = describe_error_mapping(&map) {
        return Err(profile_err(message));
    }
    Ok(())
}

const HTML_CONTENT_HINT: &str = "导入配置格式无效：内容看起来是网页（HTML）而不是 Clash / Mihomo 配置。\
订阅地址可能已失效、需要登录或返回了错误页面；请确认链接可在浏览器直接下载 Clash YAML（部分服务需在地址后添加 ?clash=1），\
或改为导入本地 Clash 配置文件。";

const NODE_LIST_HINT: &str = "导入配置格式无效：内容看起来是 Base64 或节点分享链接列表（vmess / vless / ss / trojan 等），\
而不是 Clash / Mihomo YAML 配置。请使用服务商提供的 Clash 订阅链接（部分服务需在地址后添加 ?clash=1），\
或先将节点订阅转换为 Clash 配置后再导入。";

const ERROR_PAYLOAD_HINT: &str = "导入配置格式无效：内容看起来是订阅服务器返回的错误信息（JSON），而不是 Clash / Mihomo 配置。\
请检查订阅地址是否有效、是否已过期或被限制访问后重试。";

/// 识别明显不是 Clash YAML 的文本内容，返回可操作的中文提示。
fn describe_unsupported_text_payload(text: &str) -> Option<&'static str> {
    if looks_like_html(text) {
        return Some(HTML_CONTENT_HINT);
    }
    if looks_like_proxy_link_list(text) {
        return Some(NODE_LIST_HINT);
    }
    if super::remote::decode_base64_text(text)
        .map(|decoded| looks_like_proxy_link_list(&decoded))
        .unwrap_or(false)
    {
        return Some(NODE_LIST_HINT);
    }
    None
}

fn looks_like_html(text: &str) -> bool {
    let head: String = text.chars().take(1024).collect::<String>().to_ascii_lowercase();
    let head = head.trim_start();
    head.starts_with("<!doctype html")
        || head.starts_with("<html")
        || head.contains("<html")
        || head.contains("<head")
        || head.contains("<body")
}

fn looks_like_proxy_link_list(text: &str) -> bool {
    const PROXY_SCHEMES: &[&str] = &[
        "ss://",
        "ssr://",
        "vmess://",
        "vless://",
        "trojan://",
        "hysteria://",
        "hysteria2://",
        "hy2://",
        "tuic://",
        "socks://",
        "socks5://",
        "wireguard://",
        "anytls://",
    ];
    let first = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_ascii_lowercase);
    match first {
        Some(line) => PROXY_SCHEMES.iter().any(|scheme| line.starts_with(scheme)),
        None => false,
    }
}

/// 返回 JSON 错误响应的提示：顶层不含任何 Clash 配置键，但包含常见错误字段。
/// 若响应中包含可读的服务端错误说明（`message` / `msg` / `error` / `detail`），
/// 经脱敏与截断后附加到提示中，便于用户判断是订阅过期、权限不足还是地址错误。
fn describe_error_mapping(map: &serde_yaml_ng::Mapping) -> Option<String> {
    const CLASH_KEYS: &[&str] = &[
        "proxies",
        "proxy-groups",
        "proxy-providers",
        "rules",
        "rule-providers",
        "mixed-port",
        "port",
        "socks-port",
        "dns",
        "tun",
        "hosts",
        "sniffer",
        "listeners",
        "mode",
        "log-level",
        "external-controller",
        "secret",
        "profile",
    ];
    const ERROR_KEYS: &[&str] = &["error", "message", "msg", "code", "detail"];
    let mut has_clash_key = false;
    let mut has_error_key = false;
    for key in map.keys() {
        if let Some(name) = key.as_str() {
            let lower = name.to_ascii_lowercase();
            if CLASH_KEYS.contains(&lower.as_str()) {
                has_clash_key = true;
            }
            if ERROR_KEYS.contains(&lower.as_str()) {
                has_error_key = true;
            }
        }
    }
    if has_clash_key || !has_error_key {
        return None;
    }
    match extract_error_detail(map) {
        Some(detail) => Some(format!("{ERROR_PAYLOAD_HINT}（服务器返回：{detail}）")),
        None => Some(ERROR_PAYLOAD_HINT.to_string()),
    }
}

/// 从 JSON 错误对象中提取服务端说明文本（仅取可读标量，脱敏并限制长度）。
fn extract_error_detail(map: &serde_yaml_ng::Mapping) -> Option<String> {
    const DETAIL_KEYS: &[&str] = &["message", "msg", "error", "detail"];
    for key in DETAIL_KEYS {
        let Some(value) = map.get(*key) else {
            continue;
        };
        let raw = match value {
            serde_yaml_ng::Value::String(text) => text.clone(),
            serde_yaml_ng::Value::Number(number) => number.to_string(),
            serde_yaml_ng::Value::Bool(flag) => flag.to_string(),
            serde_yaml_ng::Value::Mapping(nested) => {
                // 常见形式：{"error": {"message": "..."}}
                let mut found = None;
                for nested_key in DETAIL_KEYS {
                    match nested.get(*nested_key) {
                        Some(serde_yaml_ng::Value::String(text)) => {
                            found = Some(text.clone());
                            break;
                        }
                        Some(serde_yaml_ng::Value::Number(number)) => {
                            found = Some(number.to_string());
                            break;
                        }
                        _ => {}
                    }
                }
                match found {
                    Some(text) => text,
                    None => continue,
                }
            }
            _ => continue,
        };
        let cleaned = crate::security::redact::sanitize_log_line(raw.trim(), &[]);
        let compact = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        let trimmed = crate::security::redact::truncate_chars(&compact, 160);
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    None
}

/// 读取用户覆写文件（不存在或仅空白视为无覆写）。
pub(crate) fn read_override_text(paths: &ProfilePaths) -> AppResult<Option<String>> {
    let text = super::read_optional_text(&paths.override_path())
        .map_err(|err| profile_err(format!("读取用户覆写配置失败：{err}")))?;
    Ok(text.filter(|value| !value.trim().is_empty()))
}

/// 读取配置原文（启用 / 更新时使用）。
fn read_profile_source(paths: &ProfilePaths, id: &str) -> AppResult<String> {
    if !super::is_safe_profile_id(id) {
        return Err(profile_err("配置标识无效"));
    }
    match super::read_optional_text(&paths.source_path(id)) {
        Ok(Some(text)) => Ok(text),
        Ok(None) => Err(profile_err(
            "该配置缺少源配置文件，请重新导入或更新该配置",
        )),
        Err(err) => Err(profile_err(format!("读取源配置失败：{err}"))),
    }
}

/// 读取当前运行配置的 Secret；不存在或非法时生成新的随机 Secret。
pub(crate) fn current_or_new_secret(working_dir: &Path) -> String {
    config::read_secret(working_dir).unwrap_or_else(config::generate_secret)
}

/// 生成候选运行配置文本（不写盘、不校验）。
pub(crate) fn compose_candidate(
    source: Option<&str>,
    override_text: Option<&str>,
    secret: &str,
) -> AppResult<String> {
    let managed = ManagedRuntime::new(MihomoPorts::default(), secret);
    compose_runtime_config(source, override_text, &managed)
        .map_err(|err| profile_err(err.to_string()))
}

pub(crate) fn read_current_config(working_dir: &Path) -> AppResult<Option<String>> {
    match fs::read_to_string(working_dir.join(config::RUNTIME_CONFIG_FILE)) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(profile_err(format!("读取当前运行配置失败：{err}"))),
    }
}

/// 写入并校验候选配置（独立临时文件，不影响当前 `config.yaml`）；成功返回候选文件路径。
pub(crate) fn prepare_validated_candidate(working_dir: &Path, candidate: &str) -> AppResult<PathBuf> {
    fs::create_dir_all(working_dir)
        .map_err(|err| profile_err(format!("创建运行目录失败：{err}")))?;
    let candidate_path = working_dir.join("config.yaml.candidate");
    super::write_text_atomic(&candidate_path, candidate)
        .map_err(|err| profile_err(format!("写入候选运行配置失败：{err}")))?;
    if let Err(err) = validate::validate_with_mihomo(working_dir, &candidate_path) {
        let _ = fs::remove_file(&candidate_path);
        return Err(profile_err(err.to_string()));
    }
    Ok(candidate_path)
}

/// 备份旧运行配置并原子替换为已校验的候选文件；内容未变化时不备份不替换。
pub(crate) fn install_validated_candidate(
    working_dir: &Path,
    candidate_path: &Path,
    candidate: &str,
    existing: Option<&str>,
) -> AppResult<bool> {
    if existing == Some(candidate) {
        let _ = fs::remove_file(candidate_path);
        return Ok(false);
    }
    if let Some(old) = existing {
        if let Err(err) = backup::create_backup(working_dir, old.as_bytes()) {
            let _ = fs::remove_file(candidate_path);
            return Err(profile_err(format!("备份当前运行配置失败：{err}")));
        }
    }
    let config_path = working_dir.join(config::RUNTIME_CONFIG_FILE);
    if let Err(err) = fs::rename(candidate_path, &config_path) {
        let _ = fs::remove_file(candidate_path);
        return Err(profile_err(format!("替换运行配置失败：{err}")));
    }
    Ok(true)
}

/// 将候选配置校验后应用到 `config.yaml`，返回是否发生了替换。
fn apply_candidate_config(paths: &ProfilePaths, candidate: &str) -> AppResult<bool> {
    let working_dir = paths.working_dir();
    let existing = read_current_config(&working_dir)?;
    if existing.as_deref() == Some(candidate) {
        return Ok(false);
    }
    let candidate_path = prepare_validated_candidate(&working_dir, candidate)?;
    install_validated_candidate(&working_dir, &candidate_path, candidate, existing.as_deref())
}

fn cleanup_profile_files(paths: &ProfilePaths, id: &str, credential_ref: Option<&str>) {
    if super::is_safe_profile_id(id) {
        let _ = fs::remove_dir_all(paths.profile_dir(id));
    }
    if let Some(reference) = credential_ref {
        let _ = credentials::remove(paths.data_dir(), reference);
    }
}

/// 导入本地 YAML 配置（内容来自前端文件选择读取的文本）。
pub fn import_local_profile(
    paths: &ProfilePaths,
    db: &Database,
    name: &str,
    content: &str,
) -> AppResult<ProfileSummary> {
    let normalized_name = normalize_profile_name(name)?;
    validate_import_content(content)?;

    let inserted = db.insert_profile(&NewProfile {
        name: normalized_name,
        source_type: ProfileSourceType::Local,
        source_url: None,
        credential_ref: None,
        file_path: None,
        auto_update_interval: 0,
    })?;
    let id = inserted.id.clone();

    let persist_result = (|| -> AppResult<()> {
        super::write_text_atomic(&paths.source_path(&id), content)
            .map_err(|err| profile_err(format!("保存源配置失败：{err}")))?;
        db.update_profile_file_path(&id, Some(&ProfilePaths::relative_source_path(&id)))?;
        db.update_profile_source_state(&id, Some(now_ms()), None)?;
        Ok(())
    })();

    match persist_result {
        Ok(()) => load_summary(db, &id),
        Err(err) => {
            cleanup_profile_files(paths, &id, None);
            let _ = db.delete_profile(&id);
            Err(err)
        }
    }
}

/// 导入远程订阅：下载 → 校验 → DPAPI 保存完整 URL → 保存原文与元数据。
///
/// 下载或校验失败时不创建任何数据库记录或文件。
pub async fn import_remote_profile(
    paths: &ProfilePaths,
    db: &Database,
    name: &str,
    url: &str,
    auto_update_interval: u64,
) -> AppResult<ProfileSummary> {
    let normalized_name = normalize_profile_name(name)?;
    let trimmed_url = url.trim();
    remote::validate_url(trimmed_url).map_err(|err| profile_err(err.to_string()))?;
    validate_auto_update_interval(auto_update_interval)?;

    let content = remote::download_text(trimmed_url)
        .await
        .map_err(|err| profile_err(err.to_string()))?;
    validate_import_content(&content)?;

    let credential_ref = format!("{CREDENTIAL_REF_PREFIX}{}", Uuid::new_v4().simple());
    let sanitized_url = redact::sanitize_url(trimmed_url);

    let inserted = db.insert_profile(&NewProfile {
        name: normalized_name,
        source_type: ProfileSourceType::Remote,
        source_url: Some(sanitized_url),
        credential_ref: Some(credential_ref.clone()),
        file_path: None,
        auto_update_interval,
    })?;
    let id = inserted.id.clone();

    let persist_result = (|| -> AppResult<()> {
        credentials::protect_to_file(paths.data_dir(), &credential_ref, trimmed_url.as_bytes())
            .map_err(|err| profile_err(err.to_string()))?;
        super::write_text_atomic(&paths.source_path(&id), &content)
            .map_err(|err| profile_err(format!("保存源配置失败：{err}")))?;
        db.update_profile_file_path(&id, Some(&ProfilePaths::relative_source_path(&id)))?;
        db.update_profile_source_state(&id, Some(now_ms()), None)?;
        Ok(())
    })();

    match persist_result {
        Ok(()) => load_summary(db, &id),
        Err(err) => {
            cleanup_profile_files(paths, &id, Some(&credential_ref));
            let _ = db.delete_profile(&id);
            Err(err)
        }
    }
}

/// 启用配置：合成（订阅原文 + 用户覆写 + 托管参数）→ `mihomo -t` 校验 → 备份并替换运行配置 → 更新启用状态。
///
/// 校验失败时不修改数据库与当前运行配置，返回可读原因。
pub fn enable_profile(
    paths: &ProfilePaths,
    db: &Database,
    id: &str,
    core_running: bool,
) -> AppResult<ProfileMutationResult> {
    let record = require_profile(db, id)?;
    let source = read_profile_source(paths, &record.id)?;
    let override_text = read_override_text(paths)?;
    let secret = current_or_new_secret(&paths.working_dir());
    let candidate = crate::chain::service::compose_candidate_with_chains(db, Some(&source), override_text.as_deref(), &secret)?;
    let changed = apply_candidate_config(paths, &candidate)?;
    let updated = db.set_profile_enabled(&record.id, true)?;
    Ok(ProfileMutationResult {
        profile: ProfileSummary::from(&updated),
        restart_required: core_running && changed,
        runtime_config_changed: changed,
    })
}

/// 停用配置：若停用的是当前启用配置，则回退运行配置为无启用配置时的最小托管配置。
pub fn disable_profile(
    paths: &ProfilePaths,
    db: &Database,
    id: &str,
    core_running: bool,
) -> AppResult<ProfileMutationResult> {
    let record = require_profile(db, id)?;
    let mut changed = false;
    if record.enabled {
        // 无启用配置时仍保留用户覆写层（规则 / DNS 等），只移除订阅原文
        let secret = current_or_new_secret(&paths.working_dir());
        let override_text = read_override_text(paths)?;
        let candidate = crate::chain::service::compose_candidate_with_chains(db, None, override_text.as_deref(), &secret)?;
        changed = apply_candidate_config(paths, &candidate)?;
    }
    let updated = db.set_profile_enabled(&record.id, false)?;
    Ok(ProfileMutationResult {
        profile: ProfileSummary::from(&updated),
        restart_required: core_running && changed,
        runtime_config_changed: changed,
    })
}

/// 删除配置：若为启用配置先回退运行配置，再删除数据库记录、源文件目录与 DPAPI 密文。
pub fn delete_profile_with_files(
    paths: &ProfilePaths,
    db: &Database,
    id: &str,
    core_running: bool,
) -> AppResult<DeletedProfile> {
    let record = require_profile(db, id)?;
    let mut restart_required = false;
    if record.enabled {
        // 删除启用配置后回退到「无启用配置 + 用户覆写层」（保留规则等），保持与停用一致
        let secret = current_or_new_secret(&paths.working_dir());
        let override_text = read_override_text(paths)?;
        let candidate = crate::chain::service::compose_candidate_with_chains(db, None, override_text.as_deref(), &secret)?;
        let changed = apply_candidate_config(paths, &candidate)?;
        restart_required = core_running && changed;
    }
    let file_path = db.delete_profile(&record.id)?;
    cleanup_profile_files(paths, &record.id, record.credential_ref.as_deref());
    Ok(DeletedProfile {
        id: record.id,
        file_path,
        restart_required,
    })
}

// ---------------------------------------------------------------------------
// 单飞：同一配置的刷新（手动与自动更新共用）不并发执行
// ---------------------------------------------------------------------------

fn flight_set() -> &'static Mutex<HashSet<String>> {
    static IN_FLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    IN_FLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

struct FlightGuard {
    id: String,
}

impl Drop for FlightGuard {
    fn drop(&mut self) {
        let mut set = flight_set()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        set.remove(&self.id);
    }
}

fn begin_flight(id: &str) -> Option<FlightGuard> {
    let mut set = flight_set()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !set.insert(id.to_string()) {
        return None;
    }
    Some(FlightGuard { id: id.to_string() })
}

fn record_refresh_failure(db: &Database, record: &ProfileRecord, message: &str) {
    let _ = db.update_profile_source_state(&record.id, record.last_updated_at, Some(message));
}

/// 启用中的配置更新：校验通过后先写 `source.yaml` 再替换运行配置，替换失败时回滚 `source.yaml`。
/// 返回运行配置是否发生变化。
fn apply_refreshed_source(
    paths: &ProfilePaths,
    db: &Database,
    id: &str,
    new_source: &str,
) -> AppResult<bool> {
    let old_source = super::read_optional_text(&paths.source_path(id))
        .map_err(|err| profile_err(format!("读取旧源配置失败：{err}")))?;
    let override_text = read_override_text(paths)?;
    let secret = current_or_new_secret(&paths.working_dir());
    let candidate = crate::chain::service::compose_candidate_with_chains(db, Some(new_source), override_text.as_deref(), &secret)?;

    let working_dir = paths.working_dir();
    let existing = read_current_config(&working_dir)?;
    if existing.as_deref() == Some(candidate.as_str()) {
        super::write_text_atomic(&paths.source_path(id), new_source)
            .map_err(|err| profile_err(format!("保存源配置失败：{err}")))?;
        return Ok(false);
    }

    let candidate_path = prepare_validated_candidate(&working_dir, &candidate)?;
    if let Err(err) = super::write_text_atomic(&paths.source_path(id), new_source) {
        let _ = fs::remove_file(&candidate_path);
        return Err(profile_err(format!("保存源配置失败：{err}")));
    }

    match install_validated_candidate(&working_dir, &candidate_path, &candidate, existing.as_deref())
    {
        Ok(changed) => Ok(changed),
        Err(err) => {
            // 回滚源配置，保持与旧运行配置一致
            match old_source.as_deref() {
                Some(old) => {
                    let _ = super::write_text_atomic(&paths.source_path(id), old);
                }
                None => {
                    let _ = fs::remove_file(paths.source_path(id));
                }
            }
            Err(err)
        }
    }
}

async fn refresh_inner(
    paths: &ProfilePaths,
    db: &Database,
    record: &ProfileRecord,
    url: &str,
    core_running: bool,
) -> AppResult<ProfileMutationResult> {
    let content = remote::download_text(url)
        .await
        .map_err(|err| profile_err(err.to_string()))?;
    validate_import_content(&content)?;

    let config_changed = if record.enabled {
        apply_refreshed_source(paths, db, &record.id, &content)?
    } else {
        super::write_text_atomic(&paths.source_path(&record.id), &content)
            .map_err(|err| profile_err(format!("保存源配置失败：{err}")))?;
        false
    };

    db.update_profile_source_state(&record.id, Some(now_ms()), None)?;
    let updated = require_profile(db, &record.id)?;
    Ok(ProfileMutationResult {
        profile: ProfileSummary::from(&updated),
        restart_required: core_running && config_changed,
        runtime_config_changed: config_changed,
    })
}

/// 刷新远程订阅（手动「立即更新」与后台自动更新共用）。
///
/// 任一步失败：保留旧 `source.yaml` 与旧 `config.yaml`，把脱敏后的失败原因写入 `last_error`。
pub async fn refresh_profile(
    paths: &ProfilePaths,
    db: &Database,
    id: &str,
    core_running: bool,
) -> AppResult<ProfileMutationResult> {
    if crate::maintenance::is_maintenance_active() {
        return Err(profile_err("正在执行配置恢复或重置操作，请稍后重试"));
    }
    let record = require_profile(db, id)?;
    if record.source_type != ProfileSourceType::Remote {
        return Err(profile_err("仅远程订阅配置支持更新"));
    }
    let Some(credential_ref) = record
        .credential_ref
        .clone()
        .filter(|value| !value.trim().is_empty())
    else {
        let message = "缺少订阅凭据，请重新导入该订阅";
        record_refresh_failure(db, &record, message);
        return Err(profile_err(message));
    };
    let Some(_guard) = begin_flight(&record.id) else {
        return Err(profile_err("该配置正在更新中，请稍后重试"));
    };

    let url = match credentials::unprotect_from_file(paths.data_dir(), &credential_ref) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) if !text.trim().is_empty() => text,
            _ => {
                let message = "订阅凭据内容无效，请重新导入该订阅";
                record_refresh_failure(db, &record, message);
                return Err(profile_err(message));
            }
        },
        Err(err) => {
            let message = format!("读取订阅凭据失败：{err}");
            record_refresh_failure(db, &record, &message);
            return Err(profile_err(message));
        }
    };

    match refresh_inner(paths, db, &record, &url, core_running).await {
        Ok(result) => Ok(result),
        Err(err) => {
            let message = redact::truncate_chars(
                &redact::sanitize_log_line(&err.to_string(), &[url.as_str()]),
                500,
            );
            record_refresh_failure(db, &record, &message);
            Err(err)
        }
    }
}

// ---------------------------------------------------------------------------
// 运行配置备份
// ---------------------------------------------------------------------------

/// 列出运行配置备份（最新在前，最多 5 份）。
pub fn list_config_backups(paths: &ProfilePaths) -> Vec<ConfigBackupEntry> {
    backup::list_backups(&paths.working_dir())
}

/// 恢复运行配置备份：先以 `mihomo -t` 校验备份，再备份当前配置并替换。
pub fn restore_config_backup(
    paths: &ProfilePaths,
    file_name: &str,
    core_running: bool,
) -> AppResult<ConfigRestoreResult> {
    let working_dir = paths.working_dir();
    let backup_file = backup::existing_backup_path(&working_dir, file_name)
        .map_err(|err| profile_err(err.to_string()))?;
    let content = backup::read_backup_text(&working_dir, file_name)
        .map_err(|err| profile_err(err.to_string()))?;

    if let Err(err) = validate::validate_with_mihomo(&working_dir, &backup_file) {
        return Err(profile_err(format!("无法恢复备份 {file_name}：{err}")));
    }

    let existing = read_current_config(&working_dir)?;
    let changed = if existing.as_deref() == Some(content.as_str()) {
        false
    } else {
        if let Some(old) = existing.as_deref() {
            backup::create_backup(&working_dir, old.as_bytes())
                .map_err(|err| profile_err(format!("备份当前运行配置失败：{err}")))?;
        }
        super::write_text_atomic(&paths.runtime_config_path(), &content)
            .map_err(|err| profile_err(format!("写入运行配置失败：{err}")))?;
        true
    };

    Ok(ConfigRestoreResult {
        restored_from: file_name.to_string(),
        restart_required: core_running && changed,
    })
}

// ---------------------------------------------------------------------------
// 自动更新调度（纯逻辑 + tick，便于测试）
// ---------------------------------------------------------------------------

/// 判断配置在 `now`（Unix 毫秒）时刻是否到期需要自动更新。
///
/// - 仅远程订阅、已启用且 `auto_update_interval > 0` 的配置参与；
/// - 最近一次尝试时间取 `updated_at` 与 `last_updated_at` 的较大值：刷新失败时
///   `update_profile_source_state` 会更新 `updated_at`，因此按间隔重试而不是每轮重试。
pub fn is_auto_update_due(record: &ProfileRecord, now: u64) -> bool {
    if record.source_type != ProfileSourceType::Remote
        || !record.enabled
        || record.auto_update_interval == 0
    {
        return false;
    }
    let interval_ms = record.auto_update_interval.saturating_mul(1000);
    let last_attempt = record.updated_at.max(record.last_updated_at.unwrap_or(0));
    now >= last_attempt.saturating_add(interval_ms)
}

/// 返回在 `now` 时刻到期需要自动更新的配置 id 列表。
pub fn due_profile_ids(records: &[ProfileRecord], now: u64) -> Vec<String> {
    records
        .iter()
        .filter(|record| is_auto_update_due(record, now))
        .map(|record| record.id.clone())
        .collect()
}

/// 后台自动更新的一轮检查：对到期配置逐个触发刷新（正在手动刷新中的配置由单飞表跳过）。
pub async fn auto_update_tick(
    paths: &ProfilePaths,
    db: &Database,
    core_running: bool,
) -> Vec<String> {
    if crate::maintenance::is_maintenance_active() {
        return Vec::new();
    }
    let records = match db.list_profiles() {
        Ok(rows) => rows,
        Err(_) => return Vec::new(),
    };
    let due = due_profile_ids(&records, now_ms());
    for id in &due {
        let _ = refresh_profile(paths, db, id, core_running).await;
    }
    due
}

/// 后台自动更新循环：每 [`super::AUTO_UPDATE_CHECK_INTERVAL_SECS`] 秒检查一次（首次在一个周期后）。
pub async fn auto_update_loop(app: tauri::AppHandle) {
    use tauri::Manager;

    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(
        super::AUTO_UPDATE_CHECK_INTERVAL_SECS,
    ));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // 消耗启动时立即完成的第一次 tick，避免应用刚启动就发起网络请求
    ticker.tick().await;

    loop {
        ticker.tick().await;
        let Ok(data_dir) = app.path().app_data_dir() else {
            continue;
        };
        let paths = ProfilePaths::new(data_dir);
        let db = app.state::<Database>();
        let core_running = app
            .state::<crate::mihomo::process::MihomoProcessManager>()
            .status()
            .running;
        let _ = auto_update_tick(&paths, &db, core_running).await;
    }
}

/// 启动时尽力使运行配置与当前启用配置一致（失败不阻断启动，保留原配置）。
pub fn reconcile_startup_config(paths: &ProfilePaths, db: &Database) {
    let Ok(records) = db.list_profiles() else {
        return;
    };
    let active = records.into_iter().find(|record| record.enabled);
    let _ = (|| -> AppResult<()> {
        let source = match active.as_ref() {
            Some(record) => Some(read_profile_source(paths, &record.id)?),
            None => None,
        };
        let override_text = read_override_text(paths)?;
        // 无启用配置且无用户覆写时保持现有最小运行配置，不额外重写；
        // 但若运行配置仍残留 TUN（如异常退出恢复后覆写已被清空），继续合成以移除 TUN
        if source.is_none()
            && override_text.is_none()
            && !config::runtime_tun_enabled(&paths.working_dir())
        {
            return Ok(());
        }
        let secret = current_or_new_secret(&paths.working_dir());
        let candidate = crate::chain::service::compose_candidate_with_chains(db, source.as_deref(), override_text.as_deref(), &secret)?;
        apply_candidate_config(paths, &candidate)?;
        Ok(())
    })();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;
    use crate::mihomo::config as mihomo_config;
    use crate::profiles::remote::stub::{StubResponse, StubServer};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    const VALID_SOURCE: &str = r#"
proxies:
  - name: demo-direct
    type: direct
    udp: true
rules:
  - DOMAIN-SUFFIX,example.com,DIRECT
  - MATCH,DIRECT
"#;

    struct TestEnv {
        dir: PathBuf,
        db: Database,
        paths: ProfilePaths,
    }

    impl TestEnv {
        fn new(tag: &str) -> Self {
            let dir = unique_temp_dir(&format!("profile-{tag}"));
            let db = Database::open(&dir).expect("open temp db");
            let paths = ProfilePaths::new(&dir);
            Self { dir, db, paths }
        }

        fn runtime_config(&self) -> Option<String> {
            fs::read_to_string(self.paths.runtime_config_path()).ok()
        }

        fn profile_count(&self) -> usize {
            self.db.list_profiles().expect("list profiles").len()
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn sample_record(id: &str, interval: u64, enabled: bool, updated_at: u64) -> ProfileRecord {
        ProfileRecord {
            id: id.to_string(),
            name: "样本".to_string(),
            source_type: ProfileSourceType::Remote,
            source_url: Some("https://example.com/sub?token=***".to_string()),
            credential_ref: Some("sub-sample".to_string()),
            file_path: Some(format!("profiles/{id}/source.yaml")),
            enabled,
            auto_update_interval: interval,
            last_updated_at: Some(updated_at),
            last_error: None,
            created_at: 1_000,
            updated_at,
        }
    }

    // ---------------- 本地导入 ----------------

    #[test]
    fn imports_local_profile_and_persists_source() {
        let env = TestEnv::new("local-import");
        let summary = import_local_profile(&env.paths, &env.db, "  我的本地配置  ", VALID_SOURCE)
            .expect("import local");
        assert_eq!(summary.name, "我的本地配置");
        assert_eq!(summary.source_type, ProfileSourceType::Local);
        assert!(!summary.enabled);
        assert_eq!(summary.source_url, None);
        assert_eq!(summary.auto_update_interval, 0);
        assert!(summary.last_updated_at.is_some());
        assert!(!summary.has_credential);
        assert_eq!(
            summary.file_path.as_deref(),
            Some(format!("profiles/{}/source.yaml", summary.id).as_str())
        );

        let source_path = env.paths.source_path(&summary.id);
        assert!(source_path.is_file());
        assert_eq!(fs::read_to_string(&source_path).unwrap(), VALID_SOURCE);

        // 服务层 update 函数已解除 dead_code，记录读取与摘要一致
        let record = env.db.get_profile(&summary.id).unwrap().unwrap();
        assert_eq!(record.file_path, summary.file_path);
    }

    #[test]
    fn local_import_rejects_invalid_yaml_and_oversize_without_saving() {
        let env = TestEnv::new("local-reject");

        for (label, content) in [
            ("invalid-yaml", "proxies: [unclosed"),
            ("rules-not-list", "rules: not-a-list\n"),
            ("top-level-list", "- a\n- b\n"),
            ("empty", "   \n"),
        ] {
            let err = import_local_profile(&env.paths, &env.db, "坏配置", content).unwrap_err();
            let message = err.to_string();
            assert!(
                message.starts_with("配置错误："),
                "{label} 应返回配置错误，实际: {message}"
            );
        }

        let oversize = format!("rules: []\n#{}", "x".repeat(MAX_PROFILE_CONTENT_BYTES));
        let err = import_local_profile(&env.paths, &env.db, "超大", &oversize).unwrap_err();
        assert!(err.to_string().contains("配置内容过大"), "实际: {err}");

        let err = import_local_profile(&env.paths, &env.db, "   ", VALID_SOURCE).unwrap_err();
        assert!(err.to_string().contains("配置名称不能为空"), "实际: {err}");

        assert_eq!(env.profile_count(), 0, "失败导入不应留下数据库记录");
        assert!(!env.paths.data_dir().join("profiles").exists());
    }

    #[test]
    fn rejects_html_node_list_and_error_payloads_with_readable_guidance() {
        let env = TestEnv::new("non-clash");
        let html = "<!DOCTYPE html>\n<html><head><title>502 Bad Gateway</title></head><body>error</body></html>";
        let links = "vmess://eyJ2IjoiMiIsInBzIjoi5rWL6K+VIn0=\nss://YWVzLTEyOC1nY206cGFzc0BleGFtcGxlLmNvbTo4Mzg4\n";
        // Base64("ss://YWVzLTEyOC1nY206cGFzc0BleGFtcGxlLmNvbTo4Mzg4\n")
        let base64_links = "c3M6Ly9ZV1Z6TFRFeU9DMW5ZMjA2Y0dGemMwQmxlR0Z0Y0d4bExtTnZiVG80TXpnNAo=";
        let json_error = r#"{"error":"subscription expired","code":401}"#;

        for (label, content, expected) in [
            ("html", html, "网页（HTML）"),
            ("links", links, "节点分享链接"),
            ("base64", base64_links, "Base64"),
            ("json-error", json_error, "错误信息（JSON）"),
        ] {
            let err = import_local_profile(&env.paths, &env.db, "非Clash", content).unwrap_err();
            let message = err.to_string();
            assert!(message.contains(expected), "{label} 提示应包含「{expected}」: {message}");
            assert!(!message.contains("eyJ2Ijoi"), "{label} 不应回显内容: {message}");
        }
        assert_eq!(env.profile_count(), 0, "非法格式不应写入数据库");

        // JSON 错误响应中的服务端说明应保留在提示中，便于定位（如 token 过期）
        let json_err = import_local_profile(&env.paths, &env.db, "JSON 错误", json_error)
            .unwrap_err()
            .to_string();
        assert!(
            json_err.contains("错误信息（JSON）") && json_err.contains("subscription expired"),
            "JSON 错误提示应包含服务端说明: {json_err}"
        );
    }

    #[test]
    fn accepts_content_with_bom_and_surrounding_blank_lines() {
        let env = TestEnv::new("bom");
        let content = format!("\u{feff}\n\n  {VALID_SOURCE}\n\n");
        let summary = import_local_profile(&env.paths, &env.db, "带 BOM", &content)
            .expect("BOM 与前后空行不应影响导入");
        assert_eq!(summary.name, "带 BOM");
        assert_eq!(env.profile_count(), 1);
    }

    // ---------------- 远程导入 ----------------

    #[tokio::test]
    async fn remote_import_protects_url_and_hides_credentials_everywhere() {
        let token = "super-secret-token-xyz";
        let server = StubServer::start(move |path| {
            if path == format!("/sub?token={token}&flag=1") {
                StubResponse::ok(VALID_SOURCE.as_bytes().to_vec())
            } else {
                StubResponse::not_found()
            }
        });
        let env = TestEnv::new("remote-import");
        let url = format!("{}/sub?token={token}&flag=1", server.url(""));

        let summary = import_remote_profile(&env.paths, &env.db, "远程订阅", &url, 3600)
            .await
            .expect("import remote");

        assert_eq!(summary.source_type, ProfileSourceType::Remote);
        assert_eq!(summary.auto_update_interval, 3600);
        assert!(summary.has_credential);
        assert!(summary.last_updated_at.is_some());
        assert_eq!(
            summary.source_url.as_deref(),
            Some(format!("http://{}/sub?token=***&flag=1", server.addr).as_str())
        );
        assert!(!summary.source_url.as_deref().unwrap().contains(token));

        // IPC 摘要 JSON 不含完整 URL / token
        let json = serde_json::to_string(&summary).unwrap();
        assert!(!json.contains(token), "摘要不得包含 token: {json}");
        assert!(!json.contains("credentialRef") && !json.contains("credential_ref"));

        // 真实数据库行不含 token；credential_ref 仅存引用名
        let record = env.db.get_profile(&summary.id).unwrap().unwrap();
        assert!(!record.source_url.as_deref().unwrap_or("").contains(token));
        let credential_ref = record.credential_ref.clone().expect("credential ref");
        assert!(credential_ref.starts_with(CREDENTIAL_REF_PREFIX));
        let raw_db = {
            let conn = env.db.lock();
            conn.query_row(
                "SELECT source_url || '|' || credential_ref || '|' || COALESCE(last_error, '') FROM profiles WHERE id = ?1",
                rusqlite::params![summary.id],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
        };
        assert!(!raw_db.contains(token), "数据库不得包含 token: {raw_db}");

        // 源文件内容即下载内容
        assert_eq!(
            fs::read_to_string(env.paths.source_path(&summary.id)).unwrap(),
            VALID_SOURCE
        );
        // 密文文件存在且盘上无明文 token
        let secret_file = credentials::secret_path(env.paths.data_dir(), &credential_ref).unwrap();
        assert!(secret_file.is_file());
        let ciphertext = String::from_utf8_lossy(&fs::read(&secret_file).unwrap()).to_string();
        assert!(!ciphertext.contains(token));
        assert!(!String::from_utf8_lossy(&fs::read(env.paths.source_path(&summary.id)).unwrap()).contains(token));
    }

    #[tokio::test]
    async fn remote_import_failure_leaves_no_trace() {
        let server = StubServer::start(|path| {
            if path.starts_with("/bad") {
                StubResponse::ok(b"proxies: [unclosed".to_vec())
            } else {
                StubResponse::not_found()
            }
        });
        let env = TestEnv::new("remote-fail");

        let url_500 = format!("{}/err?token=secret-abc", server.url(""));
        let err = import_remote_profile(&env.paths, &env.db, "订阅", &url_500, 0)
            .await
            .unwrap_err();
        let message = err.to_string();
        assert!(message.contains("HTTP 404"), "实际: {message}");
        assert!(!message.contains("secret-abc"));
        assert!(matches!(
            import_remote_profile(&env.paths, &env.db, "订阅", "ftp://example.com/sub", 0).await,
            Err(AppError::Profile(_))
        ));
        // 内容非法（YAML 解析失败）
        let bad_url = format!("{}/bad?token=secret-abc", server.url(""));
        let err = import_remote_profile(&env.paths, &env.db, "订阅", &bad_url, 0)
            .await
            .unwrap_err();
        assert!(!err.to_string().contains("secret-abc"));
        // 自动更新间隔非法
        let ok_url = format!("{}/ok", server.url(""));
        let err = import_remote_profile(&env.paths, &env.db, "订阅", &ok_url, 30)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("自动更新间隔无效"), "实际: {err}");

        assert_eq!(env.profile_count(), 0, "失败导入不应留下记录");
        let secrets_dir = env.paths.data_dir().join(credentials::SECRETS_DIR_NAME);
        let leftover = fs::read_dir(&secrets_dir)
            .map(|entries| entries.count())
            .unwrap_or(0);
        assert_eq!(leftover, 0, "失败导入不应留下凭据密文");
    }

    // ---------------- 启用 / 停用 / 删除 ----------------

    #[test]
    fn enable_then_disable_switches_runtime_config_and_keeps_backups() {
        let env = TestEnv::new("enable-disable");
        let summary =
            import_local_profile(&env.paths, &env.db, "可用配置", VALID_SOURCE).unwrap();

        let enabled = enable_profile(&env.paths, &env.db, &summary.id, false).expect("enable");
        assert!(enabled.profile.enabled);
        assert!(enabled.runtime_config_changed);
        assert!(!enabled.restart_required, "核心未运行不需要重启提示");

        let config_after_enable = env.runtime_config().expect("config.yaml");
        assert!(config_after_enable.contains("demo-direct"));
        assert!(config_after_enable.contains("DOMAIN-SUFFIX,example.com,DIRECT"));
        assert!(config_after_enable.contains("port: 7890"));
        assert!(config_after_enable.contains("store-selected: true"));
        assert!(list_config_backups(&env.paths).is_empty(), "首次写入无旧配置可备份");

        // 核心运行中再次启用同一配置：内容未变化，无需重启提示
        let again = enable_profile(&env.paths, &env.db, &summary.id, true).expect("re-enable");
        assert!(!again.runtime_config_changed);
        assert!(!again.restart_required);

        let disabled = disable_profile(&env.paths, &env.db, &summary.id, true).expect("disable");
        assert!(!disabled.profile.enabled);
        assert!(disabled.runtime_config_changed);
        assert!(disabled.restart_required, "核心运行中回退配置需要重启提示");

        let config_after_disable = env.runtime_config().expect("config.yaml");
        assert!(!config_after_disable.contains("demo-direct"));
        assert!(config_after_disable.contains("port: 7890"));
        let backups = list_config_backups(&env.paths);
        assert_eq!(backups.len(), 1, "停用时应备份旧运行配置");
        assert_eq!(backups[0].size_bytes as usize, config_after_enable.len());
    }

    #[test]
    fn invalid_runtime_config_is_rejected_and_old_config_kept() {
        let env = TestEnv::new("enable-invalid");
        // 先写入最小托管配置作为“上一个可用配置”
        mihomo_config::write_runtime_config(&env.paths.working_dir(), &MihomoPorts::default())
            .expect("write minimal config");
        let before = env.runtime_config().unwrap();

        // 结构合法但真实 mihomo -t 拒绝（缺少 server/port）
        let broken = "proxies:\n  - name: broken\n    type: ss\n";
        let summary = import_local_profile(&env.paths, &env.db, "残缺节点", broken).unwrap();
        let err = enable_profile(&env.paths, &env.db, &summary.id, true).unwrap_err();
        let message = err.to_string();
        assert!(message.contains("配置错误："), "实际: {message}");
        assert!(message.contains("配置校验未通过"), "实际: {message}");

        assert_eq!(env.runtime_config().as_deref(), Some(before.as_str()), "旧运行配置必须保持不变");
        let record = env.db.get_profile(&summary.id).unwrap().unwrap();
        assert!(!record.enabled, "校验失败不得启用配置");
        assert!(list_config_backups(&env.paths).is_empty(), "校验失败不应产生备份");
    }

    #[test]
    fn deleting_enabled_profile_reverts_config_and_cleans_files() {
        let env = TestEnv::new("delete-enabled");
        let summary =
            import_local_profile(&env.paths, &env.db, "待删除", VALID_SOURCE).unwrap();
        let enabled = enable_profile(&env.paths, &env.db, &summary.id, false).unwrap();
        assert!(enabled.profile.enabled);
        assert!(env.paths.profile_dir(&summary.id).exists());

        let deleted = delete_profile_with_files(&env.paths, &env.db, &summary.id, true).unwrap();
        assert_eq!(deleted.id, summary.id);
        assert_eq!(
            deleted.file_path.as_deref(),
            Some(format!("profiles/{}/source.yaml", summary.id).as_str())
        );
        assert!(deleted.restart_required, "核心运行中删除启用配置需提示重启");

        assert!(env.db.get_profile(&summary.id).unwrap().is_none());
        assert!(!env.paths.profile_dir(&summary.id).exists(), "源文件目录应被清理");
        let reverted = env.runtime_config().unwrap();
        assert!(!reverted.contains("demo-direct"), "应回退到最小托管配置");
        assert!(reverted.contains("port: 7890"));
        // 回退前备份了旧配置
        assert_eq!(list_config_backups(&env.paths).len(), 1);
    }

    // ---------------- 远程刷新 ----------------

    #[tokio::test]
    async fn refresh_updates_source_and_reports_failure_without_corrupting_state() {
        let token = "refresh-secret-token";
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let server = StubServer::start(move |_path| match calls_ref.fetch_add(1, Ordering::SeqCst) {
            0 => StubResponse::ok(VALID_SOURCE.as_bytes().to_vec()),
            1 => StubResponse::ok(
                b"proxies:\n  - name: updated-node\n    type: direct\nrules:\n  - MATCH,DIRECT\n"
                    .to_vec(),
            ),
            _ => StubResponse::not_found(),
        });
        let env = TestEnv::new("refresh");
        let url = format!("{}/sub?token={token}", server.url(""));
        let summary = import_remote_profile(&env.paths, &env.db, "刷新测试", &url, 3600)
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 第二次刷新成功（未启用配置：只更新 source.yaml）
        let refreshed = refresh_profile(&env.paths, &env.db, &summary.id, false)
            .await
            .expect("refresh ok");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(!refreshed.runtime_config_changed);
        assert_eq!(refreshed.profile.last_error, None);
        let source_v2 = fs::read_to_string(env.paths.source_path(&summary.id)).unwrap();
        assert!(source_v2.contains("updated-node"));
        assert!(env.runtime_config().is_none(), "未启用配置刷新不应写运行配置");

        // 第三次刷新失败：保留 v2 源文件，写入脱敏 last_error
        let err = refresh_profile(&env.paths, &env.db, &summary.id, false)
            .await
            .unwrap_err();
        let message = err.to_string();
        assert!(message.contains("HTTP 404"), "实际: {message}");
        assert!(!message.contains(token), "错误不得包含 token: {message}");
        let record = env.db.get_profile(&summary.id).unwrap().unwrap();
        assert_eq!(record.last_error.as_deref().map(|e| e.contains("HTTP 404")), Some(true));
        assert!(!record.last_error.as_deref().unwrap_or("").contains(token));
        assert_eq!(
            fs::read_to_string(env.paths.source_path(&summary.id)).unwrap(),
            source_v2,
            "失败时保留旧源文件"
        );

        // 非远程配置拒绝刷新
        let local = import_local_profile(&env.paths, &env.db, "本地", VALID_SOURCE).unwrap();
        let err = refresh_profile(&env.paths, &env.db, &local.id, false)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("仅远程订阅配置支持更新"), "实际: {err}");
    }

    #[tokio::test]
    async fn refresh_of_enabled_profile_updates_runtime_config_and_backs_up() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let server = StubServer::start(move |_path| match calls_ref.fetch_add(1, Ordering::SeqCst) {
            0 => StubResponse::ok(VALID_SOURCE.as_bytes().to_vec()),
            _ => StubResponse::ok(
                b"proxies:\n  - name: updated-node\n    type: direct\nrules:\n  - MATCH,DIRECT\n"
                    .to_vec(),
            ),
        });
        let env = TestEnv::new("refresh-enabled");
        let url = format!("{}/sub", server.url(""));
        let summary = import_remote_profile(&env.paths, &env.db, "启用后刷新", &url, 3600)
            .await
            .unwrap();
        enable_profile(&env.paths, &env.db, &summary.id, false).unwrap();
        let config_v1 = env.runtime_config().unwrap();
        assert!(config_v1.contains("demo-direct"));

        let refreshed = refresh_profile(&env.paths, &env.db, &summary.id, true)
            .await
            .expect("refresh enabled");
        assert!(refreshed.runtime_config_changed);
        assert!(refreshed.restart_required, "核心运行中配置变化需提示重启");
        let config_v2 = env.runtime_config().unwrap();
        assert!(config_v2.contains("updated-node"));
        assert!(!config_v2.contains("demo-direct"));
        assert_eq!(refreshed.profile.last_error, None);

        let backups = list_config_backups(&env.paths);
        assert_eq!(backups.len(), 1, "替换前应备份旧运行配置");
        assert_eq!(backups[0].size_bytes as usize, config_v1.len());
    }

    // ---------------- 备份恢复 ----------------

    #[test]
    fn restores_backup_after_validation_and_rejects_bad_backup() {
        let env = TestEnv::new("restore");
        let first = import_local_profile(
            &env.paths,
            &env.db,
            "A",
            "proxies:\n  - name: node-a\n    type: direct\nrules:\n  - MATCH,DIRECT\n",
        )
        .unwrap();
        enable_profile(&env.paths, &env.db, &first.id, false).unwrap();
        let config_a = env.runtime_config().unwrap();

        let second = import_local_profile(
            &env.paths,
            &env.db,
            "B",
            "proxies:\n  - name: node-b\n    type: direct\nrules:\n  - MATCH,DIRECT\n",
        )
        .unwrap();
        enable_profile(&env.paths, &env.db, &second.id, false).unwrap();
        let config_b = env.runtime_config().unwrap();
        assert!(config_b.contains("node-b"));

        let backups = list_config_backups(&env.paths);
        assert_eq!(backups.len(), 1, "切换到 B 时应备份 A 的运行配置");

        // 恢复 A 的备份
        let restored = restore_config_backup(&env.paths, &backups[0].file_name, true)
            .expect("restore");
        assert_eq!(restored.restored_from, backups[0].file_name);
        assert!(restored.restart_required, "核心运行中恢复需提示重启");
        let config_restored = env.runtime_config().unwrap();
        assert!(config_restored.contains("node-a"));
        assert_eq!(config_restored, config_a);
        // 恢复前当前配置（B）也被备份
        assert_eq!(list_config_backups(&env.paths).len(), 2);

        // 再次恢复同一备份：内容一致时不重复备份
        let again = restore_config_backup(&env.paths, &backups[0].file_name, false).unwrap();
        assert!(!again.restart_required);
        assert_eq!(list_config_backups(&env.paths).len(), 2);

        // 非法备份内容：校验失败，当前配置保持不变
        let bad_backup = env
            .paths
            .working_dir()
            .join(backup::BACKUPS_DIR_NAME)
            .join("config-9999999999999.yaml");
        fs::create_dir_all(bad_backup.parent().unwrap()).unwrap();
        fs::write(&bad_backup, "proxies:\n  - name: broken\n    type: ss\n").unwrap();
        let before = env.runtime_config().unwrap();
        let err = restore_config_backup(&env.paths, "config-9999999999999.yaml", false)
            .unwrap_err();
        assert!(err.to_string().contains("无法恢复备份"), "实际: {err}");
        assert_eq!(env.runtime_config().unwrap(), before);

        // 非法文件名（路径穿越）
        let err = restore_config_backup(&env.paths, "../config.yaml", false).unwrap_err();
        assert!(err.to_string().contains("备份文件名无效"), "实际: {err}");
        let err = restore_config_backup(&env.paths, "config-1234567890123.yaml", false).unwrap_err();
        assert!(err.to_string().contains("未找到配置备份"), "实际: {err}");
    }

    // ---------------- 自动更新调度 ----------------

    #[test]
    fn auto_update_due_logic_respects_interval_enabled_and_retry_window() {
        let base = sample_record("11111111-1111-4111-8111-111111111111", 3600, true, 10_000_000);
        // 未到期
        assert!(!is_auto_update_due(&base, 10_000_000 + 3_599_999));
        // 到期（恰好一个间隔）
        assert!(is_auto_update_due(&base, 10_000_000 + 3_600_000));
        // 停用 / 间隔为 0 / 本地配置不参与
        let mut disabled = base.clone();
        disabled.enabled = false;
        assert!(!is_auto_update_due(&disabled, u64::MAX));
        let mut manual = base.clone();
        manual.auto_update_interval = 0;
        assert!(!is_auto_update_due(&manual, u64::MAX));
        let mut local = base.clone();
        local.source_type = ProfileSourceType::Local;
        assert!(!is_auto_update_due(&local, u64::MAX));

        // 刷新失败后 updated_at 更新、last_updated_at 保持旧成功时间：
        // 重试窗口从 updated_at（上次尝试）起算，而不是每个检查周期都重试
        let mut failed = base.clone();
        failed.last_updated_at = Some(10_000_000);
        failed.updated_at = 10_000_000 + 3_600_000; // 上次尝试失败时刻
        assert!(!is_auto_update_due(&failed, 10_000_000 + 3_600_000 + 60_000));
        assert!(is_auto_update_due(&failed, 10_000_000 + 7_200_000));

        // due_profile_ids 仅返回到期配置
        let mut other = sample_record("22222222-2222-4222-8222-222222222222", 60, true, 10_000_000);
        other.updated_at = 10_000_000;
        let due = due_profile_ids(&[base.clone(), other.clone()], 10_000_000 + 60_000);
        assert_eq!(due, vec![other.id.clone()]);
        // last_updated_at 为 None 时以 updated_at 为基准
        let never = ProfileRecord {
            last_updated_at: None,
            updated_at: 1_000,
            auto_update_interval: 60,
            ..base.clone()
        };
        assert!(!is_auto_update_due(&never, 60_999));
        assert!(is_auto_update_due(&never, 61_000));
    }

    #[test]
    fn refresh_flight_guard_prevents_concurrent_refresh_of_same_profile() {
        let first = begin_flight("flight-test-id").expect("first flight");
        assert!(begin_flight("flight-test-id").is_none(), "同一配置并发刷新应被拒绝");
        let other = begin_flight("other-flight-id").expect("other profile allowed");
        drop(other);
        drop(first);
        assert!(begin_flight("flight-test-id").is_some(), "结束后可再次进入");
    }

    #[tokio::test]
    async fn auto_update_tick_refreshes_due_profiles_then_waits_for_interval() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let server = StubServer::start(move |_path| {
            let index = calls_ref.fetch_add(1, Ordering::SeqCst);
            if index == 2 {
                StubResponse::not_found()
            } else {
                StubResponse::ok(
                    format!(
                        "proxies:\n  - name: tick-node-{index}\n    type: direct\nrules:\n  - MATCH,DIRECT\n"
                    )
                    .as_bytes()
                    .to_vec(),
                )
            }
        });
        let env = TestEnv::new("auto-tick");
        let url = format!("{}/sub?token=tick-secret", server.url(""));
        let summary = import_remote_profile(&env.paths, &env.db, "自动更新", &url, 3600)
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        // 仅已启用配置参与自动更新；启用后运行配置包含首版节点
        enable_profile(&env.paths, &env.db, &summary.id, false).unwrap();
        assert!(env.runtime_config().unwrap().contains("tick-node-0"));

        // 未到期：tick 不触发下载
        let triggered = auto_update_tick(&env.paths, &env.db, false).await;
        assert!(triggered.is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 将时间戳拨回过去 → 到期
        env.db
            .lock()
            .execute(
                "UPDATE profiles SET updated_at = 0, last_updated_at = 0 WHERE id = ?1",
                rusqlite::params![summary.id],
            )
            .unwrap();
        let triggered = auto_update_tick(&env.paths, &env.db, false).await;
        assert_eq!(triggered, vec![summary.id.clone()]);
        assert_eq!(calls.load(Ordering::SeqCst), 2, "到期配置应触发一次下载");
        let source = fs::read_to_string(env.paths.source_path(&summary.id)).unwrap();
        assert!(source.contains("tick-node-1"));
        assert!(env.runtime_config().unwrap().contains("tick-node-1"));

        // 刚成功刷新：紧接着的 tick 不再重复下载
        let triggered = auto_update_tick(&env.paths, &env.db, false).await;
        assert!(triggered.is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        // 再次到期但服务器失败：写入 last_error，并进入下一个重试窗口
        env.db
            .lock()
            .execute(
                "UPDATE profiles SET updated_at = 0, last_updated_at = 0 WHERE id = ?1",
                rusqlite::params![summary.id],
            )
            .unwrap();
        let triggered = auto_update_tick(&env.paths, &env.db, false).await;
        assert_eq!(triggered, vec![summary.id.clone()]);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        let record = env.db.get_profile(&summary.id).unwrap().unwrap();
        assert!(record.last_error.as_deref().unwrap_or("").contains("HTTP 404"));
        assert_eq!(
            fs::read_to_string(env.paths.source_path(&summary.id)).unwrap(),
            source,
            "自动更新失败应保留旧源文件"
        );
        assert!(
            env.runtime_config().unwrap().contains("tick-node-1"),
            "自动更新失败应保留旧运行配置"
        );
        let triggered = auto_update_tick(&env.paths, &env.db, false).await;
        assert!(triggered.is_empty(), "失败后一个间隔内不应重复重试");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn reconcile_startup_config_restores_runtime_config_for_enabled_profile() {
        let env = TestEnv::new("reconcile");
        let summary = import_local_profile(&env.paths, &env.db, "启动恢复", VALID_SOURCE).unwrap();
        enable_profile(&env.paths, &env.db, &summary.id, false).unwrap();
        fs::remove_file(env.paths.runtime_config_path()).unwrap();
        assert!(env.runtime_config().is_none());

        reconcile_startup_config(&env.paths, &env.db);
        let recovered = env.runtime_config().expect("startup reconcile should recreate config");
        assert!(recovered.contains("demo-direct"));
        assert!(recovered.contains("store-selected: true"));

        // 无启用配置时不做任何事（不创建运行配置）
        let env2 = TestEnv::new("reconcile-empty");
        reconcile_startup_config(&env2.paths, &env2.db);
        assert!(env2.runtime_config().is_none());
    }
}
