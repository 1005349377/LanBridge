//! 配置备份版本服务：创建、列表、导出、删除与保留策略（P3-007-A）。
//!
//! 目录：`<app_data>/backups/config-versions/`，每个版本由两个严格命名的文件组成：
//! - `config-version-<毫秒>.json`：备份包；
//! - `config-version-<毫秒>.meta.json`：版本元数据（`ConfigVersionEntry`）。
//!
//! 约束：
//! - 所有文件名读写前先经严格校验（仅数字时间戳），拒绝路径分隔符 / `..` / `.meta.json` 等；
//! - 先收集、序列化并检查大小上限，再写文件；写 meta 失败时回滚刚写的包；
//! - 创建成功后尽力清理超出保留上限的最旧版本；列表容错（忽略损坏 meta / 缺失包 / 非匹配文件）。

use std::fs;
use std::io;
use std::path::Path;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::settings as settings_repo;
use crate::database::Database;
use crate::models::maintenance::{
    ConfigBackupExport, ConfigSummary, ConfigVersionEntry, MaintenanceState,
};
use crate::profiles::{is_safe_profile_id, write_bytes_atomic, ProfilePaths};
use crate::security::redact::{sanitize_log_line, truncate_chars};

use super::bundle::{
    build_bundle, serialize_bundle, summarize, BackupProcessRule, BackupRoutingRule,
    ConfigBackupBundle, ConfigBackupProfile, ConfigBackupSetting,
};
use super::{
    format_utc_compact, maintenance_err, MaintenancePaths, EXPORTED_SETTING_KEYS,
    MAX_CONFIG_BACKUP_BYTES, MAX_CONFIG_VERSIONS, VERSION_FILE_PREFIX, VERSION_FILE_SUFFIX,
    VERSION_META_FILE_SUFFIX,
};

/// 文件名中时间戳最大位数（防止超长文件名）。
const MAX_TIMESTAMP_DIGITS: usize = 20;

/// 校验备份包文件名：仅接受 `config-version-<数字>.json`。
pub fn is_valid_bundle_file_name(file_name: &str) -> bool {
    let Some(rest) = file_name.strip_prefix(VERSION_FILE_PREFIX) else {
        return false;
    };
    let Some(digits) = rest.strip_suffix(VERSION_FILE_SUFFIX) else {
        return false;
    };
    is_valid_timestamp_digits(digits)
}

/// 校验版本元数据文名：仅接受 `config-version-<数字>.meta.json`。
pub fn is_valid_meta_file_name(file_name: &str) -> bool {
    let Some(rest) = file_name.strip_prefix(VERSION_FILE_PREFIX) else {
        return false;
    };
    let Some(digits) = rest.strip_suffix(VERSION_META_FILE_SUFFIX) else {
        return false;
    };
    is_valid_timestamp_digits(digits)
}

fn is_valid_timestamp_digits(digits: &str) -> bool {
    !digits.is_empty()
        && digits.len() <= MAX_TIMESTAMP_DIGITS
        && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// 解析备份包文件名中的时间戳（毫秒）；文件名无效返回 `None`。
pub fn parse_version_timestamp(file_name: &str) -> Option<u64> {
    if !is_valid_bundle_file_name(file_name) {
        return None;
    }
    let digits = file_name
        .strip_prefix(VERSION_FILE_PREFIX)?
        .strip_suffix(VERSION_FILE_SUFFIX)?;
    digits.parse::<u64>().ok()
}

fn parse_meta_timestamp(file_name: &str) -> Option<u64> {
    if !is_valid_meta_file_name(file_name) {
        return None;
    }
    let digits = file_name
        .strip_prefix(VERSION_FILE_PREFIX)?
        .strip_suffix(VERSION_META_FILE_SUFFIX)?;
    digits.parse::<u64>().ok()
}

/// 备份包文件名 `config-version-<毫秒>.json`。
pub fn bundle_file_name(timestamp_ms: u64) -> String {
    format!("{VERSION_FILE_PREFIX}{timestamp_ms}{VERSION_FILE_SUFFIX}")
}

/// 版本元数据文件名 `config-version-<毫秒>.meta.json`。
pub fn meta_file_name(timestamp_ms: u64) -> String {
    format!("{VERSION_FILE_PREFIX}{timestamp_ms}{VERSION_META_FILE_SUFFIX}")
}

pub(crate) fn invalid_name_error(file_name: &str) -> AppError {
    let flattened: String = file_name
        .chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .collect();
    let cleaned = sanitize_log_line(&flattened, &[]);
    maintenance_err(format!(
        "配置备份文件名无效（仅支持 config-version-<毫秒>.json）：{}",
        truncate_chars(&cleaned, 80)
    ))
}

fn read_text_optional(path: &Path) -> Option<String> {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).ok(),
        Err(_) => None,
    }
}

/// 组装当前配置备份包并指定来源标记（`manual` / `pre_restore` / `pre_reset`）；
/// 测试与历史调用默认使用 `manual`。
pub(crate) fn collect_bundle_with_source(
    paths: &MaintenancePaths,
    db: &Database,
    created_at_ms: u64,
    app_version: &str,
    source: &str,
) -> AppResult<ConfigBackupBundle> {
    let profile_paths = ProfilePaths::new(paths.data_dir().to_path_buf());

    let settings: Vec<ConfigBackupSetting> =
        settings_repo::list_settings_by_keys(db, EXPORTED_SETTING_KEYS)?
            .into_iter()
            .map(|row| ConfigBackupSetting {
                key: row.key,
                value_json: row.value_json,
                updated_at_ms: row.updated_at_ms,
            })
            .collect();

    let profiles: Vec<ConfigBackupProfile> = db
        .list_profiles()?
        .into_iter()
        .map(|record| {
            let source_yaml = if is_safe_profile_id(&record.id) {
                read_text_optional(&profile_paths.source_path(&record.id))
            } else {
                None
            };
            ConfigBackupProfile::from_record(&record, source_yaml)
        })
        .collect();

    let routing_rules: Vec<BackupRoutingRule> = db
        .list_routing_rules()?
        .iter()
        .map(BackupRoutingRule::from)
        .collect();
    let process_rules: Vec<BackupProcessRule> = db
        .list_process_rules()?
        .iter()
        .map(BackupProcessRule::from)
        .collect();
    let override_yaml = read_text_optional(&profile_paths.override_path());

    Ok(build_bundle(
        app_version,
        created_at_ms,
        source,
        settings,
        profiles,
        routing_rules,
        process_rules,
        override_yaml,
    ))
}

/// 当前配置摘要（只做计数与文件存在性检查，不读取原文内容）。
pub(crate) fn current_summary(
    paths: &MaintenancePaths,
    db: &Database,
) -> AppResult<ConfigSummary> {
    let profile_paths = ProfilePaths::new(paths.data_dir().to_path_buf());
    let profiles = db.list_profiles()?;
    let missing_source_count = profiles
        .iter()
        .filter(|record| {
            !is_safe_profile_id(&record.id) || !profile_paths.source_path(&record.id).is_file()
        })
        .count() as u32;
    Ok(ConfigSummary {
        profile_count: profiles.len() as u32,
        routing_rule_count: db.list_routing_rules()?.len() as u32,
        process_rule_count: db.list_process_rules()?.len() as u32,
        override_present: profile_paths.override_path().is_file(),
        missing_source_count,
    })
}

/// 查询数据与维护状态（只读）。
pub fn get_state(paths: &MaintenancePaths, db: &Database) -> AppResult<MaintenanceState> {
    let updated_at_ms = now_ms();
    Ok(MaintenanceState {
        app_data_dir: paths.data_dir().display().to_string(),
        config_version_dir: paths.config_versions_dir().display().to_string(),
        max_config_versions: MAX_CONFIG_VERSIONS,
        max_config_backup_bytes: MAX_CONFIG_BACKUP_BYTES,
        current_summary: current_summary(paths, db)?,
        versions: list_versions(&paths.config_versions_dir()),
        updated_at_ms,
    })
}

/// 创建一份配置备份版本（应用默认上限与保留策略）。
pub fn create_backup(paths: &MaintenancePaths, db: &Database) -> AppResult<ConfigVersionEntry> {
    create_version_with_limit(
        paths,
        db,
        env!("CARGO_PKG_VERSION"),
        now_ms(),
        MAX_CONFIG_BACKUP_BYTES,
        MAX_CONFIG_VERSIONS,
    )
}

/// 创建配置备份版本（可注入应用版本、当前时间、大小上限与保留数量，便于测试；来源 `manual`）。
pub fn create_version_with_limit(
    paths: &MaintenancePaths,
    db: &Database,
    app_version: &str,
    requested_at_ms: u64,
    max_bytes: usize,
    keep: usize,
) -> AppResult<ConfigVersionEntry> {
    create_version_with_source(
        paths,
        db,
        app_version,
        requested_at_ms,
        max_bytes,
        keep,
        "manual",
    )
}

/// 创建配置备份版本并指定来源标记（`manual` / `pre_restore` / `pre_reset`）。
pub(crate) fn create_version_with_source(
    paths: &MaintenancePaths,
    db: &Database,
    app_version: &str,
    requested_at_ms: u64,
    max_bytes: usize,
    keep: usize,
    source: &str,
) -> AppResult<ConfigVersionEntry> {
    let dir = paths.config_versions_dir();
    let initial_ts = next_free_timestamp(&dir, requested_at_ms);
    let bundle = collect_bundle_with_source(paths, db, initial_ts, app_version, source)?;
    let content = serialize_bundle(&bundle)?;
    if content.len() > max_bytes {
        return Err(maintenance_err(format!(
            "配置备份过大（{} 字节，上限 {} 字节），未写入任何文件",
            content.len(),
            max_bytes
        )));
    }

    fs::create_dir_all(&dir)
        .map_err(|err| maintenance_err(format!("创建配置版本目录失败：{err}")))?;

    // 目录创建后再次确认时间戳不相撞（并发创建的兜底）。
    let created_at_ms = next_free_timestamp(&dir, initial_ts);
    let (bundle, content) = if created_at_ms != bundle.created_at_ms {
        let mut updated = bundle;
        updated.created_at_ms = created_at_ms;
        let content = serialize_bundle(&updated)?;
        if content.len() > max_bytes {
            return Err(maintenance_err(format!(
                "配置备份过大（{} 字节，上限 {} 字节），未写入任何文件",
                content.len(),
                max_bytes
            )));
        }
        (updated, content)
    } else {
        (bundle, content)
    };

    let entry = ConfigVersionEntry {
        file_name: bundle_file_name(created_at_ms),
        created_at_ms,
        size_bytes: content.len() as u64,
        app_version: app_version.to_string(),
        summary: summarize(&bundle),
    };
    let meta_json = serde_json::to_string_pretty(&entry)
        .map_err(|err| maintenance_err(format!("序列化配置备份元数据失败：{err}")))?;

    let bundle_path = dir.join(&entry.file_name);
    let meta_path = dir.join(meta_file_name(created_at_ms));

    write_bytes_atomic(&bundle_path, content.as_bytes())
        .map_err(|err| maintenance_err(format!("写入配置备份失败：{err}")))?;
    if let Err(err) = write_bytes_atomic(&meta_path, meta_json.as_bytes()) {
        // 元数据写入失败：删除刚写的备份包，避免留下无法列出 / 导出的孤立文件。
        let _ = fs::remove_file(&bundle_path);
        return Err(maintenance_err(format!("写入配置备份元数据失败：{err}")));
    }

    // 尽力清理超出保留上限的最旧版本；失败不影响本次创建结果。
    let _ = prune_versions(paths, keep);
    Ok(entry)
}

fn next_free_timestamp(dir: &Path, start_ms: u64) -> u64 {
    let mut timestamp = start_ms;
    while dir.join(bundle_file_name(timestamp)).exists()
        || dir.join(meta_file_name(timestamp)).exists()
    {
        match timestamp.checked_add(1) {
            Some(next) => timestamp = next,
            None => break,
        }
    }
    timestamp
}

/// 列出目录中的有效配置版本（按 `createdAtMs` 倒序，最新在前）。
///
/// 仅接受严格命名的包 + 元数据配对；元数据损坏、字段与文件名不一致、备份包缺失的条目忽略；
/// `sizeBytes` 以备份包文件实际大小为准。
pub fn list_versions(dir: &Path) -> Vec<ConfigVersionEntry> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let Ok(file_type) = item.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let file_name = item.file_name().to_string_lossy().into_owned();
        let Some(timestamp) = parse_meta_timestamp(&file_name) else {
            continue;
        };
        let bundle_path = dir.join(bundle_file_name(timestamp));
        let Ok(bundle_metadata) = fs::metadata(&bundle_path) else {
            continue;
        };
        if !bundle_metadata.is_file() {
            continue;
        }
        let Ok(meta_bytes) = fs::read(item.path()) else {
            continue;
        };
        let Ok(meta_text) = String::from_utf8(meta_bytes) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<ConfigVersionEntry>(&meta_text) else {
            continue;
        };
        if parsed.file_name != bundle_file_name(timestamp)
            || parsed.created_at_ms != timestamp
        {
            continue;
        }
        let mut entry = parsed;
        entry.size_bytes = bundle_metadata.len();
        entries.push(entry);
    }
    entries.sort_by(|a, b| {
        b.created_at_ms
            .cmp(&a.created_at_ms)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    entries
}

/// 导出指定本地版本（只读）：读取备份包与元数据，返回内容与稳定下载名。
pub fn export_version(paths: &MaintenancePaths, file_name: &str) -> AppResult<ConfigBackupExport> {
    if !is_valid_bundle_file_name(file_name) {
        return Err(invalid_name_error(file_name));
    }
    let Some(timestamp) = parse_version_timestamp(file_name) else {
        return Err(invalid_name_error(file_name));
    };
    let dir = paths.config_versions_dir();
    let bytes = match fs::read(dir.join(file_name)) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(maintenance_err(format!("未找到配置备份版本：{file_name}")));
        }
        Err(err) => {
            return Err(maintenance_err(format!("读取配置备份版本失败：{err}")));
        }
    };
    if bytes.len() > MAX_CONFIG_BACKUP_BYTES {
        return Err(maintenance_err(format!(
            "配置备份文件过大（{} 字节，上限 {} 字节）",
            bytes.len(),
            MAX_CONFIG_BACKUP_BYTES
        )));
    }

    let meta_path = dir.join(meta_file_name(timestamp));
    let meta_text = match fs::read_to_string(&meta_path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(maintenance_err(format!(
                "配置备份版本元数据缺失：{file_name}"
            )));
        }
        Err(err) => {
            return Err(maintenance_err(format!("读取配置备份版本元数据失败：{err}")));
        }
    };
    let meta: ConfigVersionEntry = serde_json::from_str(&meta_text).map_err(|_| {
        maintenance_err(format!("配置备份版本元数据损坏：{file_name}"))
    })?;
    if meta.file_name != file_name || meta.created_at_ms != timestamp {
        return Err(maintenance_err(format!(
            "配置备份版本元数据损坏：{file_name}"
        )));
    }

    let content = String::from_utf8(bytes)
        .map_err(|_| maintenance_err(format!("配置备份文件不是有效的 UTF-8 文本：{file_name}")))?;
    let size_bytes = content.len() as u64;
    Ok(ConfigBackupExport {
        file_name: file_name.to_string(),
        download_name: format!(
            "lanbridge-config-backup-{}.json",
            format_utc_compact(meta.created_at_ms)
        ),
        content,
        size_bytes,
        created_at_ms: meta.created_at_ms,
        summary: meta.summary,
    })
}

/// 删除指定本地版本（同时删除备份包与元数据；元数据已缺失不报错）。
pub fn delete_version(paths: &MaintenancePaths, file_name: &str) -> AppResult<()> {
    if !is_valid_bundle_file_name(file_name) {
        return Err(invalid_name_error(file_name));
    }
    let Some(timestamp) = parse_version_timestamp(file_name) else {
        return Err(invalid_name_error(file_name));
    };
    let dir = paths.config_versions_dir();
    match fs::remove_file(dir.join(file_name)) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(maintenance_err(format!("未找到配置备份版本：{file_name}")));
        }
        Err(err) => {
            return Err(maintenance_err(format!("删除配置备份版本失败：{err}")));
        }
    }
    match fs::remove_file(dir.join(meta_file_name(timestamp))) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(maintenance_err(format!("删除配置备份元数据失败：{err}")));
        }
    }
    Ok(())
}

/// 保留最新 `keep` 个有效版本，删除其余有效版本的包与元数据；返回删除的版本数量。
///
/// 只处理通过严格命名与配对校验的有效条目，目录中的其他文件不受影响。
pub fn prune_versions(paths: &MaintenancePaths, keep: usize) -> usize {
    let dir = paths.config_versions_dir();
    let versions = list_versions(&dir);
    let mut removed = 0usize;
    for version in versions.into_iter().skip(keep) {
        let bundle_path = dir.join(&version.file_name);
        let meta_path = dir.join(meta_file_name(version.created_at_ms));
        let mut removed_any = false;
        if fs::remove_file(&bundle_path).is_ok() {
            removed_any = true;
        }
        if fs::remove_file(&meta_path).is_ok() {
            removed_any = true;
        }
        if removed_any {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::profiles::NewProfile;
    use crate::models::process::ProcessRule;
    use crate::models::profile::ProfileSourceType;
    use crate::models::rule::{RoutingRule, RuleType};
    use std::path::PathBuf;

    const PROFILE_SENTINEL: &str = "NODE_SECRET_SENTINEL";
    const OVERRIDE_SENTINEL: &str = "OVERRIDE_SENTINEL";
    const CRED_REF_SENTINEL: &str = "sub-cred-ref-sentinel";
    const OTHER_SETTING_SENTINEL: &str = "OTHER_SETTING_SENTINEL";

    struct Seed {
        dir: PathBuf,
        db: Database,
        paths: MaintenancePaths,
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
            "lanbridge-maint-{tag}-{}-{nanos}",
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
        write_bytes_atomic(
            &profile_paths.source_path(&local.id),
            format!("mixed-port: 7890\nproxies:\n  - name: node\n    password: {PROFILE_SENTINEL}\n").as_bytes(),
        )
        .expect("write local source");
        db.update_profile_file_path(&local.id, Some(&ProfilePaths::relative_source_path(&local.id)))
            .expect("update path");
        db.set_profile_enabled(&local.id, true).expect("enable local");

        // 远程订阅：有脱敏 URL 与凭据引用，但不写 source.yaml（模拟原文缺失）
        db.insert_profile(&NewProfile {
            name: "远程订阅".to_string(),
            source_type: ProfileSourceType::Remote,
            source_url: Some("https://sub.example.com/api?token=***".to_string()),
            credential_ref: Some(CRED_REF_SENTINEL.to_string()),
            file_path: None,
            auto_update_interval: 3600,
        })
        .expect("insert remote");
        write_bytes_atomic(
            &dir.join("secrets").join(format!("{CRED_REF_SENTINEL}.bin")),
            b"DPAPI_CIPHER_SENTINEL",
        )
        .expect("write credential file");
        write_bytes_atomic(
            &paths.data_dir().join("mihomo").join("config.yaml"),
            b"secret: controller-secret-sentinel\nrules:\n  - MATCH,DIRECT\n",
        )
        .expect("write runtime config");

        crate::database::settings::set_setting(
            &db,
            "basic_settings",
            r#"{"closeBehavior":"minimize_to_tray"}"#,
        )
        .expect("set basic");
        crate::database::settings::set_setting(&db, "secret_other", OTHER_SETTING_SENTINEL)
            .expect("set other");

        db.replace_rule_tables(
            &[
                RoutingRule {
                    id: "rule-1".to_string(),
                    rule_type: RuleType::DomainSuffix,
                    payload: "example.com".to_string(),
                    policy: "Proxy".to_string(),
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
                id: "proc-1".to_string(),
                rule_type: RuleType::ProcessName,
                process_name: "chrome.exe".to_string(),
                process_path: String::new(),
                policy: "Proxy".to_string(),
                enabled: true,
                sort_order: 0,
                created_at: 10,
                updated_at: 20,
            }],
        )
        .expect("seed rules");

        write_bytes_atomic(
            &profile_paths.override_path(),
            format!("dns:\n  enable: true\n# {OVERRIDE_SENTINEL}\n").as_bytes(),
        )
        .expect("write override");

        Seed { dir, db, paths }
    }

    #[test]
    fn validates_version_file_names_strictly() {
        assert!(is_valid_bundle_file_name("config-version-1700000000000.json"));
        assert!(is_valid_bundle_file_name("config-version-0.json"));
        assert!(!is_valid_bundle_file_name("config-version-.json"));
        assert!(!is_valid_bundle_file_name("config-version-abc.json"));
        assert!(!is_valid_bundle_file_name("config-version-1.meta.json"));
        assert!(!is_valid_bundle_file_name("../config-version-1.json"));
        assert!(!is_valid_bundle_file_name("config-version-1.json.bak"));
        assert!(!is_valid_bundle_file_name("config-version-1.yml"));
        assert!(is_valid_meta_file_name("config-version-1.meta.json"));
        assert!(!is_valid_meta_file_name("config-version-1.json"));
        assert!(!is_valid_meta_file_name("config-version-1.meta.json.json"));
        assert_eq!(
            parse_version_timestamp("config-version-1700000000000.json"),
            Some(1_700_000_000_000)
        );
        assert_eq!(parse_version_timestamp("config-version-1.meta.json"), None);
        assert_eq!(bundle_file_name(42), "config-version-42.json");
        assert_eq!(meta_file_name(42), "config-version-42.meta.json");
    }

    #[test]
    fn create_backup_collects_expected_content_and_excludes_secrets() {
        let seed = seed("create");
        let entry = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            1_700_000_000_000,
            10 * 1024 * 1024,
            10,
        )
        .expect("create version");

        assert_eq!(entry.file_name, "config-version-1700000000000.json");
        assert_eq!(entry.created_at_ms, 1_700_000_000_000);
        assert_eq!(entry.app_version, "0.1.0");
        assert!(entry.size_bytes > 0);
        assert_eq!(entry.summary.profile_count, 2);
        assert_eq!(entry.summary.routing_rule_count, 2);
        assert_eq!(entry.summary.process_rule_count, 1);
        assert!(entry.summary.override_present);
        assert_eq!(entry.summary.missing_source_count, 1);

        let dir = seed.paths.config_versions_dir();
        let bundle_path = dir.join(&entry.file_name);
        let meta_path = dir.join("config-version-1700000000000.meta.json");
        assert!(bundle_path.is_file());
        assert!(meta_path.is_file());
        assert_eq!(fs::metadata(&bundle_path).unwrap().len(), entry.size_bytes);

        let content = fs::read_to_string(&bundle_path).expect("read bundle");
        // 包含项
        assert!(content.contains("\"format\": \"lanbridge-config-backup\""));
        assert!(content.contains("\"formatVersion\": 1"));
        assert!(content.contains("basic_settings"));
        assert!(content.contains("minimize_to_tray"));
        assert!(content.contains(PROFILE_SENTINEL));
        assert!(content.contains(OVERRIDE_SENTINEL));
        assert!(content.contains("\"ruleType\": \"DOMAIN-SUFFIX\""));
        assert!(content.contains("\"ruleType\": \"PROCESS-NAME\""));
        assert!(content.contains("\"hasCredential\": true"));
        // 排除项
        assert!(!content.contains("credentialRef"));
        assert!(!content.contains("credential_ref"));
        assert!(!content.contains(CRED_REF_SENTINEL));
        assert!(!content.contains("DPAPI_CIPHER_SENTINEL"));
        assert!(!content.contains("controller-secret-sentinel"));
        assert!(!content.contains("\"secret\":"), "运行配置内容不应进入备份");
        assert!(!content.contains(OTHER_SETTING_SENTINEL));
        assert!(!content.contains("secret_other"));

        let bundle: ConfigBackupBundle = serde_json::from_str(&content).expect("parse bundle");
        assert_eq!(bundle.created_at_ms, 1_700_000_000_000);
        assert_eq!(bundle.source, "manual");
        assert_eq!(bundle.profiles.len(), 2);
        assert_eq!(bundle.settings.len(), 1);
        assert_eq!(bundle.routing_rules.len(), 2);
        assert_eq!(bundle.process_rules.len(), 1);
        assert!(bundle.override_yaml.as_deref().unwrap().contains(OVERRIDE_SENTINEL));
    }

    #[test]
    fn export_version_returns_file_content_and_stable_download_name() {
        let seed = seed("export");
        let entry = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            1_700_000_000_000,
            10 * 1024 * 1024,
            10,
        )
        .expect("create");
        let disk = fs::read_to_string(seed.paths.config_versions_dir().join(&entry.file_name))
            .expect("read disk");

        let export = export_version(&seed.paths, &entry.file_name).expect("export");
        assert_eq!(export.file_name, entry.file_name);
        assert_eq!(export.download_name, "lanbridge-config-backup-20231114-221320.json");
        assert_eq!(export.content, disk);
        assert_eq!(export.size_bytes, disk.len() as u64);
        assert_eq!(export.created_at_ms, entry.created_at_ms);
        assert_eq!(export.summary, entry.summary);

        // 导出不新增版本、不修改磁盘
        assert_eq!(list_versions(&seed.paths.config_versions_dir()).len(), 1);
        assert_eq!(
            fs::read_to_string(seed.paths.config_versions_dir().join(&entry.file_name)).unwrap(),
            disk
        );
    }

    #[test]
    fn export_and_delete_reject_invalid_or_missing_names_without_touching_other_files() {
        let seed = seed("names");
        let entry = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            1_700_000_000_000,
            10 * 1024 * 1024,
            10,
        )
        .expect("create");
        let db_path = seed.dir.join("lanbridge.db");
        let db_before = fs::read(&db_path).expect("read db");

        for bad_name in [
            "../lanbridge.db",
            "..\\lanbridge.db",
            "config-version-1700000000000.meta.json",
            "config-version-abc.json",
            "config-version-..json",
            "",
            "lanbridge.db",
        ] {
            let export_err = export_version(&seed.paths, bad_name).expect_err("export must fail");
            assert!(
                export_err.to_string().contains("配置备份文件名无效"),
                "unexpected export error for {bad_name}: {export_err}"
            );
            let delete_err = delete_version(&seed.paths, bad_name).expect_err("delete must fail");
            assert!(
                delete_err.to_string().contains("配置备份文件名无效"),
                "unexpected delete error for {bad_name}: {delete_err}"
            );
        }

        let missing = "config-version-123456.json";
        assert!(export_version(&seed.paths, missing)
            .expect_err("missing export")
            .to_string()
            .contains("未找到配置备份版本"));
        assert!(delete_version(&seed.paths, missing)
            .expect_err("missing delete")
            .to_string()
            .contains("未找到配置备份版本"));

        assert_eq!(fs::read(&db_path).expect("db still readable"), db_before);
        assert!(seed
            .paths
            .config_versions_dir()
            .join(&entry.file_name)
            .is_file());
        assert_eq!(list_versions(&seed.paths.config_versions_dir()).len(), 1);
    }

    #[test]
    fn delete_version_removes_bundle_and_meta_only() {
        let seed = seed("delete");
        let first = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            1_700_000_000_000,
            10 * 1024 * 1024,
            10,
        )
        .expect("create first");
        let second = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            1_700_000_000_001,
            10 * 1024 * 1024,
            10,
        )
        .expect("create second");
        let dir = seed.paths.config_versions_dir();
        write_bytes_atomic(&dir.join("notes.txt"), b"canary").expect("canary");

        delete_version(&seed.paths, &first.file_name).expect("delete first");
        assert!(!dir.join(&first.file_name).exists());
        assert!(!dir.join(meta_file_name(first.created_at_ms)).exists());
        assert!(dir.join(&second.file_name).is_file());
        assert!(dir.join(meta_file_name(second.created_at_ms)).is_file());
        assert!(dir.join("notes.txt").is_file());
        assert_eq!(list_versions(&dir).len(), 1);
        assert_eq!(list_versions(&dir)[0].file_name, second.file_name);

        assert!(delete_version(&seed.paths, &first.file_name)
            .expect_err("already deleted")
            .to_string()
            .contains("未找到配置备份版本"));
        assert!(dir.join("notes.txt").is_file());
    }

    #[test]
    fn retention_prunes_oldest_versions_and_keeps_canary_files() {
        let seed = seed("retention");
        let dir = seed.paths.config_versions_dir();
        fs::create_dir_all(&dir).expect("create dir");
        write_bytes_atomic(&dir.join("canary.txt"), b"keep me").expect("canary");
        write_bytes_atomic(&dir.join("config-version-1.meta.json.bak"), b"keep me too")
            .expect("canary 2");

        let mut created = Vec::new();
        for offset in 1..=12u64 {
            let entry = create_version_with_limit(
                &seed.paths,
                &seed.db,
                "0.1.0",
                1_000 + offset,
                10 * 1024 * 1024,
                10,
            )
            .expect("create");
            created.push(entry);
        }
        assert_eq!(created.len(), 12);

        let versions = list_versions(&dir);
        assert_eq!(versions.len(), 10);
        assert_eq!(versions.first().unwrap().created_at_ms, 1012);
        assert_eq!(versions.last().unwrap().created_at_ms, 1003);
        let remaining: Vec<u64> = (1003..=1012).collect();
        assert_eq!(
            versions.iter().map(|v| v.created_at_ms).collect::<Vec<_>>(),
            remaining.into_iter().rev().collect::<Vec<_>>()
        );

        // 最旧两份的包与元数据都应被删除
        for old in [1001u64, 1002u64] {
            assert!(!dir.join(bundle_file_name(old)).exists());
            assert!(!dir.join(meta_file_name(old)).exists());
        }
        // canary 不受影响
        assert!(dir.join("canary.txt").is_file());
        assert!(dir.join("config-version-1.meta.json.bak").is_file());

        // get_state 也返回同样的最新 10 份
        let state = get_state(&seed.paths, &seed.db).expect("state");
        assert_eq!(state.versions, versions);
    }

    #[test]
    fn list_versions_ignores_broken_entries_and_uses_actual_bundle_size() {
        let seed = seed("list");
        let entry = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            5_000,
            10 * 1024 * 1024,
            10,
        )
        .expect("create");
        let dir = seed.paths.config_versions_dir();

        // 1) meta JSON 损坏
        write_bytes_atomic(&dir.join(bundle_file_name(6_000)), b"{}").expect("bundle 6000");
        write_bytes_atomic(&dir.join(meta_file_name(6_000)), b"{not-json").expect("meta 6000");
        // 2) 有 meta 但包缺失
        let orphan = ConfigVersionEntry {
            file_name: bundle_file_name(7_000),
            created_at_ms: 7_000,
            size_bytes: 10,
            app_version: "0.1.0".to_string(),
            summary: entry.summary.clone(),
        };
        write_bytes_atomic(
            &dir.join(meta_file_name(7_000)),
            serde_json::to_string(&orphan).unwrap().as_bytes(),
        )
        .expect("orphan meta");
        // 3) meta 与文件名不一致
        let mismatched = ConfigVersionEntry {
            file_name: bundle_file_name(8_000),
            created_at_ms: 8_001,
            size_bytes: 10,
            app_version: "0.1.0".to_string(),
            summary: entry.summary.clone(),
        };
        write_bytes_atomic(&dir.join(bundle_file_name(8_000)), b"{}").expect("bundle 8000");
        write_bytes_atomic(
            &dir.join(meta_file_name(8_000)),
            serde_json::to_string(&mismatched).unwrap().as_bytes(),
        )
        .expect("mismatched meta");
        // 4) 非匹配文件
        write_bytes_atomic(&dir.join("other.json"), b"{}").expect("other");
        write_bytes_atomic(&dir.join("config-version-abc.json"), b"{}").expect("bad name");
        // 5) 篡改有效 meta 的 sizeBytes，列表应使用实际文件大小
        let meta_path = dir.join(meta_file_name(5_000));
        let mut forged = entry.clone();
        forged.size_bytes = 1;
        write_bytes_atomic(&meta_path, serde_json::to_string(&forged).unwrap().as_bytes())
            .expect("forge meta");

        let versions = list_versions(&dir);
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].file_name, bundle_file_name(5_000));
        assert_eq!(
            versions[0].size_bytes,
            fs::metadata(dir.join(bundle_file_name(5_000))).unwrap().len()
        );
        assert!(versions[0].size_bytes > 1);
    }

    #[test]
    fn oversized_backup_is_rejected_without_writing_files() {
        let seed = seed("oversize");
        let err = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            9_000,
            8,
            10,
        )
        .expect_err("should reject");
        let message = err.to_string();
        assert!(message.contains("配置备份过大"), "message: {message}");
        assert!(message.contains("上限 8 字节"), "message: {message}");
        let dir = seed.paths.config_versions_dir();
        assert!(!dir.exists(), "超限时不应创建版本目录");
        assert!(list_versions(&dir).is_empty());
        let state = get_state(&seed.paths, &seed.db).expect("state");
        assert!(state.versions.is_empty());
    }

    #[test]
    fn timestamp_collision_increments_until_file_name_is_free() {
        let seed = seed("collision");
        let dir = seed.paths.config_versions_dir();
        fs::create_dir_all(&dir).expect("create dir");
        write_bytes_atomic(&dir.join(bundle_file_name(1_000)), b"existing-canary").expect("canary");

        let entry = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            1_000,
            10 * 1024 * 1024,
            10,
        )
        .expect("create");
        assert_eq!(entry.created_at_ms, 1_001);
        assert_eq!(entry.file_name, "config-version-1001.json");
        assert!(dir.join("config-version-1001.json").is_file());
        assert!(dir.join("config-version-1001.meta.json").is_file());
        assert_eq!(
            fs::read_to_string(dir.join("config-version-1000.json")).unwrap(),
            "existing-canary",
            "既有文件不应被覆盖"
        );
        // 无有效 meta 的 canary 不在列表中
        let versions = list_versions(&dir);
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].created_at_ms, 1_001);
    }

    #[test]
    fn get_state_reports_current_summary_and_counts_without_reading_sources() {
        let seed = seed("state");
        let state = get_state(&seed.paths, &seed.db).expect("state");
        assert_eq!(state.app_data_dir, seed.paths.data_dir().display().to_string());
        assert_eq!(
            state.config_version_dir,
            seed.paths.config_versions_dir().display().to_string()
        );
        assert_eq!(state.max_config_versions, 10);
        assert_eq!(state.max_config_backup_bytes, 32 * 1024 * 1024);
        assert_eq!(
            state.current_summary,
            ConfigSummary {
                profile_count: 2,
                routing_rule_count: 2,
                process_rule_count: 1,
                override_present: true,
                missing_source_count: 1,
            }
        );
        assert!(state.versions.is_empty());
        assert!(state.updated_at_ms > 0);

        // get_state 不读取原文内容：把本地 source.yaml 改成无效 UTF-8 仍计为「存在」
        fs::write(
            ProfilePaths::new(seed.dir.clone()).source_path(
                &seed.db.list_profiles().unwrap()[0].id,
            ),
            b"\xff\xfe\x00",
        )
        .expect("write invalid utf8");
        let state = get_state(&seed.paths, &seed.db).expect("state again");
        assert_eq!(state.current_summary.missing_source_count, 1);

        // 移除 override 后 overridePresent 变为 false
        let _ = fs::remove_file(ProfilePaths::new(seed.dir.clone()).override_path());
        let state = get_state(&seed.paths, &seed.db).expect("state after remove override");
        assert!(!state.current_summary.override_present);

        // create 后状态包含该版本；重新构造 MaintenancePaths 仍可列出（持久化）
        let entry = create_backup(&seed.paths, &seed.db).expect("create default");
        let reloaded = get_state(&MaintenancePaths::new(seed.dir.clone()), &seed.db).expect("reload");
        assert_eq!(reloaded.versions.len(), 1);
        assert_eq!(reloaded.versions[0].file_name, entry.file_name);
    }

    #[test]
    fn collect_handles_missing_or_invalid_source_and_override() {
        let seed = seed("missing");
        // 把本地原文删掉，override 改为无效 UTF-8
        let records = seed.db.list_profiles().expect("profiles");
        for record in &records {
            let _ = fs::remove_file(ProfilePaths::new(seed.dir.clone()).source_path(&record.id));
        }
        fs::write(
            ProfilePaths::new(seed.dir.clone()).override_path(),
            b"\xff\xfeinvalid",
        )
        .expect("write invalid override");

        let bundle = collect_bundle_with_source(&seed.paths, &seed.db, 42, "0.1.0", "manual")
            .expect("collect");
        assert!(bundle.profiles.iter().all(|p| p.source_yaml.is_none()));
        assert!(bundle.override_yaml.is_none());
        let summary = summarize(&bundle);
        assert_eq!(summary.missing_source_count, 2);
        assert!(!summary.override_present);

        let entry = create_version_with_limit(
            &seed.paths,
            &seed.db,
            "0.1.0",
            42,
            10 * 1024 * 1024,
            10,
        )
        .expect("create with missing sources");
        assert_eq!(entry.summary.missing_source_count, 2);
        assert!(!entry.summary.override_present);
    }
}
