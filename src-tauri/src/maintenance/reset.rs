//! 应用数据重置（P3-007-B）：分级清空配置数据（`config`）或全部应用数据（`all`）。
//!
//! 流程（持有维护标记；停止核心后持有 `override_lock`）：
//! 1. 核心运行中先按与 `stop_mihomo` 一致的顺序停止：尽力清理 TUN 覆写段 → 条件恢复系统代理
//!    （冲突 / 损坏 / 失败不改写注册表并计入 `warnings`）→ 停止核心 / 提权 helper
//!    （失败则中止重置、数据不改动）；核心未运行时仍执行系统代理条件恢复；
//! 2. 清理 `TunNoticeState`；
//! 3. 生成并校验最小运行配置（`compose_candidate(None, None, secret)` → 真实 `mihomo -t`）：
//!    `config` 复用当前 Controller Secret，`all` 生成全新 Secret；校验失败不改动数据；
//! 4. `config` 重置前自动创建 `pre_reset` 快照（失败则中止且不改动数据）；`all` 不创建快照；
//! 5. 单事务清空数据库配置表（profiles / routing_rules / process_rules / chain_configs /
//!    app_settings，保留 `schema_migrations`；`all` 同时清空流量统计 `traffic_stats`）；删除
//!    `profiles/`、`secrets/`、`custom/` 目录；`all` 额外删除
//!    `backups/`、`mihomo/backups/`、`mihomo/logs/`（先释放日志句柄并清空内存日志）、缓存、
//!    TUN helper 残留、系统代理状态文件与旧运行配置（保留内置 GeoData）；
//! 6. 安装最小运行配置：`config` 走 `install_validated_candidate`（旧配置进入运行配置备份，5 份上限）；
//!    `all` 直接 rename 候选文件（不产生旧配置备份）；
//! 7. 返回重置结果与最新维护状态。

use std::fs;
use std::io;
use std::path::Path;

use crate::core::error::AppResult;
use crate::core::time::now_ms;
use crate::database::Database;
use crate::mihomo::config;
use crate::mihomo::elevated;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::maintenance::AppResetResult;
use crate::profiles::service as profile_service;
use crate::profiles::ProfilePaths;
use crate::security::credentials::SECRETS_DIR_NAME;
use crate::system::proxy::{RestoreOutcome, SystemProxyManager, STATE_FILE_NAME as PROXY_STATE_FILE};
use crate::tun::service::{self as tun_service, TunNoticeState};

use super::service;
use super::{
    error_message, maintenance_err, MaintenanceGuard, MaintenancePaths, SNAPSHOT_SOURCE_PRE_RESET,
    MAX_CONFIG_BACKUP_BYTES, MAX_CONFIG_VERSIONS,
};

const RESET_SCOPE_CONFIG: &str = "config";
const RESET_SCOPE_ALL: &str = "all";

/// 重置范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetScope {
    /// 清空配置数据（保留本地配置版本、运行配置备份、日志与缓存）
    Config,
    /// 清空全部应用数据（含本地配置版本、运行配置备份、日志与缓存，不可恢复）
    All,
}

impl ResetScope {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            RESET_SCOPE_CONFIG => Some(Self::Config),
            RESET_SCOPE_ALL => Some(Self::All),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Config => RESET_SCOPE_CONFIG,
            Self::All => RESET_SCOPE_ALL,
        }
    }
}

/// 删除目录（不存在视为成功）；失败返回可读说明。
fn remove_dir_if_exists(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{}（{err}）", dir.display())),
    }
}

/// 删除文件（不存在视为成功）；失败返回可读说明。
fn remove_file_if_exists(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{}（{err}）", path.display())),
    }
}

/// 仅在系统代理与本应用写入值冲突 / 状态文件损坏 / 恢复失败时生成警告文案；
/// 正常恢复或无需处理不产生警告。
fn proxy_restore_warning(outcome: &RestoreOutcome) -> Option<String> {
    match outcome {
        RestoreOutcome::ConflictPreserved
        | RestoreOutcome::CorruptState
        | RestoreOutcome::UnsupportedVersion(_)
        | RestoreOutcome::Failed(_) => outcome.message(),
        RestoreOutcome::NotManaged | RestoreOutcome::Restored | RestoreOutcome::AlreadyOriginal => {
            None
        }
    }
}

/// 清空配置数据（`config`）或全部应用数据（`all`）。
pub fn reset_app_data(
    paths: &MaintenancePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    proxy: &SystemProxyManager,
    notice: &TunNoticeState,
    scope: ResetScope,
) -> AppResult<AppResetResult> {
    let _maint = MaintenanceGuard::enter()?;
    let profile_paths = ProfilePaths::new(paths.data_dir().to_path_buf());
    let working_dir = profile_paths.working_dir();
    let data_dir = paths.data_dir();
    let mut warnings: Vec<String> = Vec::new();

    // ---- 1. 停止核心（顺序与 stop_mihomo 一致）与系统代理条件恢复 ----
    let core_running = manager.status().running;
    if core_running {
        if let Err(err) = tun_service::clear_tun_config_on_core_stop(&profile_paths, db) {
            warnings.push(format!(
                "停止核心前清理 TUN 覆写段失败：{}",
                error_message(&err)
            ));
        }
        if let Some(message) = proxy_restore_warning(&proxy.restore_before_core_stop()) {
            warnings.push(message);
        }
        if let Err(err) = manager.stop() {
            return Err(maintenance_err(format!(
                "停止核心失败，未执行重置：{}",
                error_message(&err)
            )));
        }
    } else if let Some(message) = proxy_restore_warning(&proxy.restore_before_core_stop()) {
        warnings.push(message);
    }
    // ---- 2. 清理 TUN 恢复提示（会话级状态）----
    notice.clear();

    // 后续写入与清空过程持有覆写锁（clear_tun_config_on_core_stop 内部已单独加锁并释放）
    let _guard = profile_service::override_lock();

    // ---- 3. 最小运行配置：合成 + 真实 mihomo -t（失败不改动任何数据）----
    let secret = match scope {
        ResetScope::Config => profile_service::current_or_new_secret(&working_dir),
        ResetScope::All => config::generate_secret(),
    };
    let candidate = profile_service::compose_candidate(None, None, &secret).map_err(|err| {
        maintenance_err(format!(
            "重置校验失败，未执行重置：最小运行配置无法合成（{}）",
            error_message(&err)
        ))
    })?;
    let candidate_path = profile_service::prepare_validated_candidate(&working_dir, &candidate)
        .map_err(|err| {
            maintenance_err(format!(
                "最小运行配置校验未通过，未执行重置：{}",
                error_message(&err)
            ))
        })?;

    // ---- 4. 重置前快照（仅 config；失败则中止且不改动任何数据）----
    let snapshot = match scope {
        ResetScope::Config => match service::create_version_with_source(
            paths,
            db,
            env!("CARGO_PKG_VERSION"),
            now_ms(),
            MAX_CONFIG_BACKUP_BYTES,
            MAX_CONFIG_VERSIONS,
            SNAPSHOT_SOURCE_PRE_RESET,
        ) {
            Ok(entry) => Some(entry),
            Err(err) => {
                let _ = fs::remove_file(&candidate_path);
                return Err(maintenance_err(format!(
                    "创建重置前快照失败，未执行重置：{}",
                    error_message(&err)
                )));
            }
        },
        ResetScope::All => None,
    };

    // ---- 5. 清空数据库（单事务，保留 schema_migrations；`all` 同时清空 traffic_stats）----
    if let Err(err) = db.clear_data_for_reset(matches!(scope, ResetScope::All)) {
        let _ = fs::remove_file(&candidate_path);
        return Err(maintenance_err(format!(
            "清空配置数据失败，未执行重置：{err}"
        )));
    }

    // ---- 6. 文件清理 ----
    let mut cleanup_warnings: Vec<String> = Vec::new();
    let mut cleanup = |result: Result<(), String>| {
        if let Err(detail) = result {
            cleanup_warnings.push(format!("清理文件失败：{detail}"));
        }
    };

    // 两种范围均删除：配置原文 / 凭据密文 / 用户覆写
    cleanup(remove_dir_if_exists(&data_dir.join("profiles")));
    cleanup(remove_dir_if_exists(&data_dir.join(SECRETS_DIR_NAME)));
    cleanup(remove_dir_if_exists(&data_dir.join("custom")));

    match scope {
        ResetScope::Config => {
            // 保留本地配置版本（backups/）、运行配置备份（mihomo/backups）、日志与缓存
        }
        ResetScope::All => {
            // 删除日志目录前先释放日志文件句柄并清空内存日志
            manager.clear_logs();
            cleanup(remove_dir_if_exists(&paths.backups_dir()));
            cleanup(remove_dir_if_exists(
                &working_dir.join(crate::profiles::backup::BACKUPS_DIR_NAME),
            ));
            cleanup(remove_dir_if_exists(
                &working_dir.join(crate::mihomo::logs::LOGS_DIR_NAME),
            ));
            for name in [
                "cache.db",
                config::RUNTIME_CONFIG_FILE,
                "config.yaml.tmp",
                elevated::HELPER_SPEC_FILE,
                elevated::HELPER_STATUS_FILE,
            ] {
                cleanup(remove_file_if_exists(&working_dir.join(name)));
            }
            cleanup(remove_file_if_exists(&data_dir.join(PROXY_STATE_FILE)));
            // 崩溃与稳定性记录（P5-004）：`all` 一并清空 `<app_data>/logs/crash.log*`
            cleanup(remove_dir_if_exists(&data_dir.join(crate::crash::CRASH_DIR_NAME)));
        }
    }
    warnings.extend(cleanup_warnings);

    // ---- 7. 安装最小运行配置 ----
    match scope {
        ResetScope::Config => {
            // 读取旧运行配置（用于备份旧配置并替换；custom/ 已删除，不再有 override）
            let existing_config = profile_service::read_current_config(&working_dir).map_err(|err| {
                maintenance_err(format!(
                    "读取当前运行配置失败：{}",
                    error_message(&err)
                ))
            })?;
            if let Err(err) = profile_service::install_validated_candidate(
                &working_dir,
                &candidate_path,
                &candidate,
                existing_config.as_deref(),
            ) {
                let _ = fs::remove_file(&candidate_path);
                return Err(maintenance_err(format!(
                    "安装最小运行配置失败：{}",
                    error_message(&err)
                )));
            }
        }
        ResetScope::All => {
            let config_path = profile_paths.runtime_config_path();
            if let Err(err) = fs::rename(&candidate_path, &config_path) {
                let _ = fs::remove_file(&candidate_path);
                return Err(maintenance_err(format!(
                    "安装最小运行配置失败：{err}"
                )));
            }
        }
    }

    let state = service::get_state(paths, db)?;
    Ok(AppResetResult {
        scope: scope.as_str().to_string(),
        snapshot,
        core_stopped: core_running,
        state,
        warnings,
        completed_at_ms: now_ms(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::profiles::NewProfile;
    use crate::database::settings as settings_store;
    use crate::maintenance::test_serial_lock;
    use crate::models::process::ProcessRule;
    use crate::models::profile::ProfileSourceType;
    use crate::models::rule::{RoutingRule, RuleType};
    use crate::profiles::{write_bytes_atomic, write_text_atomic};
    use std::path::PathBuf;

    const SOURCE_LOCAL: &str = "proxies:\n  - name: node-local\n    type: direct\n";
    const SOURCE_REMOTE: &str = "proxies:\n  - name: node-remote\n    type: direct\n";
    const OLD_SECRET: &str = "0123456789abcdef0123456789abcdef";
    const PROXY_STATE_CORRUPT: &str = "{\"version\": 1, broken";

    struct Seed {
        dir: PathBuf,
        db: Database,
        paths: MaintenancePaths,
        profile_paths: ProfilePaths,
        manager: MihomoProcessManager,
        proxy: SystemProxyManager,
        notice: TunNoticeState,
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
            "lanbridge-reset-{tag}-{}-{nanos}",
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
        let working_dir = profile_paths.working_dir();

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
        write_text_atomic(&profile_paths.source_path(&local.id), SOURCE_LOCAL)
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
        write_bytes_atomic(&dir.join(SECRETS_DIR_NAME).join("sub-cred-1.bin"), b"DPAPI_CIPHER")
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
        write_text_atomic(&profile_paths.override_path(), "dns:\n  enable: true\n")
            .expect("write override");

        // 本地配置版本（backups/config-versions）
        service::create_version_with_source(
            &paths,
            &db,
            "0.1.0",
            1_700_000_000_000,
            MAX_CONFIG_BACKUP_BYTES,
            MAX_CONFIG_VERSIONS,
            "manual",
        )
        .expect("create version");
        write_text_atomic(&paths.backups_dir().join("sentinel.txt"), "backup-sentinel")
            .expect("write backups sentinel");

        // 运行目录：旧运行配置、运行配置备份、日志、缓存、TUN helper 残留、GeoData
        write_text_atomic(
            &working_dir.join(config::RUNTIME_CONFIG_FILE),
            &format!("mixed-port: 7893\nsecret: '{OLD_SECRET}'\n"),
        )
        .expect("write runtime config");
        write_text_atomic(
            &working_dir
                .join(crate::profiles::backup::BACKUPS_DIR_NAME)
                .join("config-old.yaml"),
            "old-config-backup",
        )
        .expect("write config backup");
        write_text_atomic(
            &working_dir.join(crate::mihomo::logs::LOGS_DIR_NAME).join("core.log"),
            "old-log",
        )
        .expect("write log");
        write_text_atomic(
            &working_dir
                .join(crate::mihomo::logs::LOGS_DIR_NAME)
                .join(elevated::HELPER_SPEC_FILE),
            "{}",
        )
        .expect("write helper spec in logs");
        write_text_atomic(&working_dir.join("cache.db"), "cache")
            .expect("write cache");
        write_text_atomic(&working_dir.join("config.yaml.tmp"), "tmp")
            .expect("write config tmp");
        write_text_atomic(&working_dir.join("config.yaml.candidate"), "stale-candidate")
            .expect("write stale candidate");
        write_text_atomic(&working_dir.join(elevated::HELPER_SPEC_FILE), "{}")
            .expect("write helper spec");
        write_text_atomic(&working_dir.join(elevated::HELPER_STATUS_FILE), "{}")
            .expect("write helper status");
        write_bytes_atomic(&working_dir.join(crate::geodata::GEOIP_METADB_FILE), b"GEOIP")
            .expect("write geoip");
        write_bytes_atomic(&working_dir.join(crate::geodata::GEOSITE_DAT_FILE), b"GEOSITE")
            .expect("write geosite");

        // 损坏的系统代理接管状态文件：只触发冲突/损坏分支，不改写真实注册表
        write_text_atomic(&dir.join(PROXY_STATE_FILE), PROXY_STATE_CORRUPT)
            .expect("write proxy state");

        let proxy = SystemProxyManager::new(&dir);
        Seed {
            dir,
            db,
            paths,
            profile_paths,
            manager: MihomoProcessManager::new(),
            proxy,
            notice: TunNoticeState::new(),
        }
    }

    fn version_files(seed: &Seed) -> Vec<String> {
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

    #[test]
    fn scope_parse_accepts_only_known_values() {
        assert_eq!(ResetScope::parse("config"), Some(ResetScope::Config));
        assert_eq!(ResetScope::parse("  all "), Some(ResetScope::All));
        assert_eq!(ResetScope::parse("everything"), None);
        assert_eq!(ResetScope::parse(""), None);
        assert_eq!(ResetScope::Config.as_str(), "config");
        assert_eq!(ResetScope::All.as_str(), "all");
    }

    #[test]
    fn reset_config_clears_config_and_keeps_backups_logs_and_cache() {
        let _serial = test_serial_lock();
        let seed = seed("config");
        let working_dir = seed.profile_paths.working_dir();
        seed.notice.set("TUN 恢复提示".to_string());
        let versions_before = version_files(&seed);
        let before_state = service::get_state(&seed.paths, &seed.db).expect("state before");
        assert_eq!(before_state.current_summary.profile_count, 2);
        assert!(before_state.current_summary.override_present);
        let traffic_day = 1_798_300_800_000u64;
        crate::database::traffic::add_traffic(&seed.db, traffic_day + 60_000, traffic_day, 12, 34)
            .expect("seed traffic");
        fs::create_dir_all(seed.dir.join(crate::crash::CRASH_DIR_NAME)).expect("seed crash dir");
        fs::write(
            seed.dir.join(crate::crash::CRASH_DIR_NAME).join(crate::crash::CRASH_FILE_NAME),
            "crash-log-sentinel\n",
        )
        .expect("seed crash log");

        let result = reset_app_data(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &seed.proxy,
            &seed.notice,
            ResetScope::Config,
        )
        .expect("reset config");

        assert_eq!(result.scope, "config");
        assert!(!result.core_stopped, "核心未运行时为 false");
        let snapshot = result.snapshot.expect("config 重置应生成快照");
        assert_eq!(snapshot.summary.profile_count, 2);
        assert_eq!(snapshot.summary.routing_rule_count, 2);
        assert_eq!(snapshot.summary.process_rule_count, 1);
        assert!(result
            .warnings
            .iter()
            .any(|w| w.contains("系统代理状态文件损坏")));
        assert_eq!(result.state.current_summary.profile_count, 0);
        assert_eq!(result.state.current_summary.routing_rule_count, 0);
        assert_eq!(result.state.current_summary.process_rule_count, 0);
        assert!(!result.state.current_summary.override_present);
        assert_eq!(result.state.current_summary.missing_source_count, 0);

        // 数据库：配置 / 规则 / 设置全部清空，schema 保留
        assert!(seed.db.list_profiles().expect("profiles").is_empty());
        assert!(seed.db.list_routing_rules().expect("routing").is_empty());
        assert!(seed.db.list_process_rules().expect("process").is_empty());
        assert_eq!(
            settings_store::get_setting(&seed.db, "basic_settings").expect("basic"),
            None
        );
        assert_eq!(
            settings_store::get_setting(&seed.db, "other_setting").expect("other"),
            None
        );
        assert_eq!(seed.db.schema_version().expect("schema"), 5);
        // config 重置保留流量统计（与日志 / 缓存一致）
        assert_eq!(
            crate::database::traffic::day_totals(&seed.db, traffic_day).expect("traffic day"),
            (12, 34)
        );
        assert_eq!(
            crate::database::traffic::minute_rows_since(&seed.db, 0)
                .expect("traffic minutes")
                .len(),
            1
        );

        // 配置文件清理与保留
        assert!(!seed.dir.join("profiles").exists());
        assert!(!seed.dir.join(SECRETS_DIR_NAME).exists());
        assert!(!seed.dir.join("custom").exists());
        // 保留：本地版本（含快照）、运行配置备份、日志、缓存、GeoData、代理状态文件
        let versions_after = version_files(&seed);
        assert!(versions_after.len() > versions_before.len());
        assert!(seed.paths.backups_dir().join("sentinel.txt").is_file());
        let snapshot_json: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(
                seed.paths
                    .config_versions_dir()
                    .join(&snapshot.file_name),
            )
            .expect("read snapshot bundle"),
        )
        .expect("parse snapshot bundle");
        assert_eq!(snapshot_json["source"], serde_json::json!("pre_reset"));
        assert!(versions_after.contains(&format!(
            "config-version-{}.json",
            snapshot.created_at_ms
        )));
        assert!(working_dir
            .join(crate::profiles::backup::BACKUPS_DIR_NAME)
            .join("config-old.yaml")
            .is_file());
        assert!(working_dir
            .join(crate::mihomo::logs::LOGS_DIR_NAME)
            .join("core.log")
            .is_file());
        assert!(working_dir.join("cache.db").is_file());
        assert!(working_dir.join(crate::geodata::GEOIP_METADB_FILE).is_file());
        assert!(working_dir.join(crate::geodata::GEOSITE_DAT_FILE).is_file());
        assert!(seed.dir.join(PROXY_STATE_FILE).is_file());
        assert!(
            seed.dir
                .join(crate::crash::CRASH_DIR_NAME)
                .join(crate::crash::CRASH_FILE_NAME)
                .is_file(),
            "config 重置保留崩溃日志（与日志 / 缓存一致）"
        );

        // 最小运行配置已安装：复用原 Secret、不再包含原配置节点，旧配置进入运行配置备份
        let runtime_text =
            fs::read_to_string(seed.profile_paths.runtime_config_path()).expect("runtime");
        assert!(!runtime_text.contains("node-local"));
        assert_eq!(config::read_secret(&working_dir).as_deref(), Some(OLD_SECRET));
        let runtime_backups: Vec<String> = fs::read_dir(
            working_dir.join(crate::profiles::backup::BACKUPS_DIR_NAME),
        )
        .expect("runtime backups")
        .flatten()
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .collect();
        assert!(
            runtime_backups.len() >= 2,
            "旧运行配置应被备份：{runtime_backups:?}"
        );
        assert!(!working_dir.join("config.yaml.candidate").exists());
        assert!(seed.notice.get().is_none(), "TUN 恢复提示应被清理");
    }

    #[test]
    fn reset_all_clears_everything_and_uses_new_secret_keeping_geodata() {
        let _serial = test_serial_lock();
        let seed = seed("all");
        let working_dir = seed.profile_paths.working_dir();
        seed.notice.set("TUN 恢复提示".to_string());
        let traffic_day = 1_798_300_800_000u64;
        crate::database::traffic::add_traffic(&seed.db, traffic_day + 60_000, traffic_day, 56, 78)
            .expect("seed traffic");
        fs::create_dir_all(seed.dir.join(crate::crash::CRASH_DIR_NAME)).expect("seed crash dir");
        fs::write(
            seed.dir.join(crate::crash::CRASH_DIR_NAME).join(crate::crash::CRASH_FILE_NAME),
            "crash-log-sentinel\n",
        )
        .expect("seed crash log");

        let result = reset_app_data(
            &seed.paths,
            &seed.db,
            &seed.manager,
            &seed.proxy,
            &seed.notice,
            ResetScope::All,
        )
        .expect("reset all");

        assert_eq!(result.scope, "all");
        assert!(!result.core_stopped, "核心未运行时为 false");
        assert!(result.snapshot.is_none(), "all 重置不创建快照");
        assert!(result
            .warnings
            .iter()
            .any(|w| w.contains("系统代理状态文件损坏")));
        assert_eq!(result.state.current_summary.profile_count, 0);
        assert_eq!(result.state.current_summary.routing_rule_count, 0);
        assert_eq!(result.state.current_summary.process_rule_count, 0);
        assert!(!result.state.current_summary.override_present);
        assert!(result.state.versions.is_empty(), "全部版本被删除");

        assert!(seed.db.list_profiles().expect("profiles").is_empty());
        assert!(seed.db.list_routing_rules().expect("routing").is_empty());
        assert!(seed.db.list_process_rules().expect("process").is_empty());
        assert_eq!(
            settings_store::get_setting(&seed.db, "basic_settings").expect("basic"),
            None
        );
        assert_eq!(
            settings_store::get_setting(&seed.db, "other_setting").expect("other"),
            None
        );
        assert_eq!(seed.db.schema_version().expect("schema"), 5);
        // all 重置同时清空流量统计
        assert_eq!(
            crate::database::traffic::day_totals(&seed.db, traffic_day).expect("traffic day"),
            (0, 0)
        );
        assert!(crate::database::traffic::minute_rows_since(&seed.db, 0)
            .expect("traffic minutes")
            .is_empty());

        // 全部数据目录 / 文件被清理
        assert!(!seed.dir.join("profiles").exists());
        assert!(!seed.dir.join(SECRETS_DIR_NAME).exists());
        assert!(!seed.dir.join("custom").exists());
        assert!(!seed.paths.backups_dir().exists());
        assert!(!working_dir
            .join(crate::profiles::backup::BACKUPS_DIR_NAME)
            .exists());
        assert!(!working_dir
            .join(crate::mihomo::logs::LOGS_DIR_NAME)
            .exists());
        assert!(!working_dir.join("cache.db").exists());
        assert!(!working_dir.join("config.yaml.tmp").exists());
        assert!(!working_dir.join("config.yaml.candidate").exists());
        assert!(!working_dir.join(elevated::HELPER_SPEC_FILE).exists());
        assert!(!working_dir.join(elevated::HELPER_STATUS_FILE).exists());
        assert!(!seed.dir.join(PROXY_STATE_FILE).exists());
        assert!(
            !seed.dir.join(crate::crash::CRASH_DIR_NAME).exists(),
            "all 重置清空崩溃日志目录"
        );
        // 内置 GeoData 保留
        assert!(working_dir.join(crate::geodata::GEOIP_METADB_FILE).is_file());
        assert!(working_dir.join(crate::geodata::GEOSITE_DAT_FILE).is_file());

        // 全新 Secret 的最小运行配置
        let runtime_text =
            fs::read_to_string(seed.profile_paths.runtime_config_path()).expect("runtime");
        assert!(!runtime_text.contains("node-local"));
        let new_secret = config::read_secret(&working_dir).expect("new secret");
        assert_ne!(new_secret, OLD_SECRET);
        assert!(!new_secret.is_empty());
        assert!(seed.notice.get().is_none());
    }

    #[test]
    fn reset_aborts_before_changing_data_when_minimal_config_cannot_be_prepared() {
        let _serial = test_serial_lock();
        let dir = temp_data_dir("blocked-dir");
        let db = Database::open(&dir).expect("open db");
        let paths = MaintenancePaths::new(dir.clone());
        let profile_paths = ProfilePaths::new(dir.clone());
        // 用普通文件占用运行目录，令候选运行配置无法写入
        fs::write(dir.join("mihomo"), b"blocker").expect("write blocker");
        let profile = db
            .insert_profile(&NewProfile {
                name: "保留配置".to_string(),
                source_type: ProfileSourceType::Local,
                source_url: None,
                credential_ref: None,
                file_path: Some("profiles/placeholder/source.yaml".to_string()),
                auto_update_interval: 0,
            })
            .expect("insert profile");
        write_text_atomic(&profile_paths.source_path(&profile.id), SOURCE_LOCAL).ok();
        settings_store::set_setting(&db, "other_setting", "\"KEEP\"").expect("set setting");
        let manager = MihomoProcessManager::new();
        let proxy = SystemProxyManager::new(&dir);
        let notice = TunNoticeState::new();

        let err = reset_app_data(
            &paths,
            &db,
            &manager,
            &proxy,
            &notice,
            ResetScope::Config,
        )
        .expect_err("运行目录不可用时应中止重置");
        let message = err.to_string();
        assert!(
            message.contains("最小运行配置校验未通过，未执行重置")
                || message.contains("重置校验失败，未执行重置"),
            "message: {message}"
        );
        assert_eq!(db.list_profiles().expect("profiles").len(), 1, "数据不得改动");
        assert_eq!(
            settings_store::get_setting(&db, "other_setting").expect("other"),
            Some("\"KEEP\"".to_string())
        );
        assert!(!paths.backups_dir().exists(), "校验失败不得创建快照");
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn maintenance_guard_blocks_profile_refresh_and_auto_update() {
        let _serial = test_serial_lock();
        let seed = seed("guard");
        let guard = MaintenanceGuard::enter().expect("enter guard");
        assert!(super::super::is_maintenance_active());

        let remote_id = seed
            .db
            .list_profiles()
            .expect("profiles")
            .into_iter()
            .find(|p| p.source_type == ProfileSourceType::Remote)
            .expect("remote profile")
            .id;
        let err = profile_service::refresh_profile(
            &seed.profile_paths,
            &seed.db,
            &remote_id,
            false,
        )
        .await
        .expect_err("维护操作进行中应拒绝刷新订阅");
        assert!(err.to_string().contains("正在执行配置恢复或重置操作"));

        let due = profile_service::auto_update_tick(&seed.profile_paths, &seed.db, false).await;
        assert!(due.is_empty(), "维护操作进行中后台自动更新应跳过");

        // 重复进入应被拒绝；离开作用域后自动释放
        let second = MaintenanceGuard::enter().err().expect("重复进入应失败");
        assert!(second.to_string().contains("正在执行恢复或重置操作"));
        drop(guard);
        assert!(!super::super::is_maintenance_active());
        let _third = MaintenanceGuard::enter().expect("释放后可再次进入");
    }
}
