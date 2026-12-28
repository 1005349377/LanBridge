//! 配置迁移与升级兼容（P5-005）：应用数据版本标记、迁移前备份与数据迁移框架。
//!
//! 背景：SQLite 结构迁移（[`crate::database::migrations`]）已经覆盖数据库 schema 的
//! 升级与降级保护，但配置文件 / JSON 字段的语义变化没有统一版本标记。本模块补齐：
//!
//! - **版本标记** `<app_data>/data_version.json`：`dataVersion`（数据语义版本，不兼容变更递增）、
//!   `schemaVersion`（写入时 `schema_migrations` 最大版本）、`appVersion`、`updatedAtMs`；
//! - **降级保护**：启动时（打开数据库前）读取标记 —— `dataVersion` 高于当前应用支持的版本，
//!   或标记文件存在但无法识别时，**拒绝启动且不写任何数据**（不迁移、不备份、不写崩溃日志）；
//! - **迁移前备份**：检测到待执行的 schema 迁移（旧数据库）或数据版本升级（旧标记 / 无标记的已有数据）时，
//!   先把 `lanbridge.db`（含 `-wal` / `-shm`，存在则复制）与 `custom/override.yaml` 复制到
//!   `<app_data>/backups/migrations/pre-migration-<毫秒>/` 并写入 `manifest.json`，保留最近
//!   [`MAX_MIGRATION_BACKUPS`] 份；备份失败则中止启动、不执行迁移；
//! - **数据迁移步骤**：[`DATA_MIGRATIONS`] 按 `toVersion` 升序执行（当前基础版本 `dataVersion = 1`
//!   为占位步骤，后续不兼容变更在此追加步骤并递增 [`CURRENT_DATA_VERSION`]）。步骤须幂等：
//!   标记在数据库打开成功后由 [`finalize_startup`] 写回，中途异常退出会重新执行未完成的迁移；
//! - **全新安装**（无数据目录内容 / 无数据库 / 无标记）：不创建迁移前备份，数据库打开成功后直接写标记。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::time::now_ms;
use crate::database::migrations;
use crate::database::DB_FILE_NAME;
use crate::maintenance::BACKUPS_DIR_NAME;
use crate::profiles::ProfilePaths;

/// 数据版本标记文件名（位于应用数据目录）。
pub const DATA_VERSION_FILE_NAME: &str = "data_version.json";
/// 当前应用支持的数据版本（配置 / 数据语义版本；不兼容变更时递增并追加数据迁移步骤）。
pub const CURRENT_DATA_VERSION: u32 = 1;
/// 迁移前备份目录名（位于 `<app_data>/backups/` 下）。
pub const MIGRATIONS_BACKUP_DIR_NAME: &str = "migrations";
/// 迁移前备份目录名前缀（后接毫秒时间戳）。
pub const PRE_MIGRATION_DIR_PREFIX: &str = "pre-migration-";
/// 迁移前备份清单文件名。
pub const MANIFEST_FILE_NAME: &str = "manifest.json";
/// 保留的迁移前备份份数上限。
pub const MAX_MIGRATION_BACKUPS: usize = 3;

/// 数据版本标记（`<app_data>/data_version.json`）。
///
/// 反序列化不拒绝未知字段：更高版本新增的可选元数据不影响本版本的降级判断
/// （是否可读由 `dataVersion` 决定）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataVersionMarker {
    /// 配置 / 数据语义版本（[`CURRENT_DATA_VERSION`] 为当前应用写入值）
    pub data_version: u32,
    /// 写入时的数据库 schema 版本（`schema_migrations` 最大版本）
    pub schema_version: i64,
    /// 写入标记的应用版本（`CARGO_PKG_VERSION`）
    pub app_version: String,
    /// 本次写入时间（Unix 毫秒）
    pub updated_at_ms: u64,
}

/// 读取版本标记的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkerState {
    /// 文件不存在（旧版本数据或首次运行）
    Missing,
    /// 有效的版本标记
    Valid(DataVersionMarker),
    /// 文件存在但无法解析 / 字段无效（原因不含任何用户数据内容）
    Corrupt(String),
}

/// 迁移前备份清单（`manifest.json`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationBackupManifest {
    pub from_data_version: u32,
    pub to_data_version: u32,
    pub from_schema_version: i64,
    pub to_schema_version: i64,
    pub app_version: String,
    pub created_at_ms: u64,
    /// 备份目录内包含的相对路径（`lanbridge.db`、`lanbridge.db-wal`、`custom/override.yaml` 等）
    pub files: Vec<String>,
}

/// 一份迁移前备份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationBackup {
    pub dir_name: String,
    pub path: PathBuf,
    pub manifest: MigrationBackupManifest,
}

/// 启动检查通过后的迁移计划执行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupReport {
    /// 迁移前的数据版本（标记缺失时为 0）
    pub data_version_before: u32,
    /// 迁移前的数据库 schema 版本（数据库不存在 / 无法读取时为 0）
    pub schema_version_before: i64,
    /// 待执行的数据库 schema 迁移版本（升序）
    pub pending_schema_versions: Vec<i64>,
    /// 本次创建的迁移前备份（无需迁移时为 None）
    pub pre_migration_backup: Option<MigrationBackup>,
    /// 本次执行的数据迁移步骤名（按执行顺序）
    pub applied_migrations: Vec<&'static str>,
}

/// 启动检查失败的原因。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartupError {
    /// 数据由更新版本创建：拒绝启动（不写任何数据）
    #[error("应用数据由更新版本的 LanBridge 创建（数据版本 {found}，本版本最高支持 {supported}），请升级 LanBridge 后重试")]
    NewerData { found: u32, supported: u32 },
    /// 版本标记文件存在但无法识别：拒绝启动（不写任何数据）
    #[error("无法识别应用数据版本标记（{0}）；为避免损坏更新版本的数据已停止启动，请升级 LanBridge 或检查应用数据目录")]
    InvalidMarker(String),
    /// 迁移前备份失败：不执行迁移
    #[error("创建迁移前备份失败，未执行迁移：{0}")]
    BackupFailed(String),
    /// 数据迁移步骤失败
    #[error("数据迁移失败（步骤 {step}）：{message}")]
    MigrationFailed { step: &'static str, message: String },
}

/// 一个数据版本迁移步骤：把数据从 `to_version - 1` 升级到 `to_version`。
pub struct DataMigration {
    /// 该步骤完成后的数据版本
    pub to_version: u32,
    /// 步骤名（写入报告与日志，不含用户数据）
    pub name: &'static str,
    /// 执行步骤（参数为应用数据目录）；必须幂等，失败返回可读原因
    pub apply: fn(&Path) -> Result<(), String>,
}

/// 数据版本迁移步骤表（按 `to_version` 严格升序；已发布步骤不可修改）。
///
/// `dataVersion = 1` 为基础版本：与 0.1.0 发布版的数据布局一致（旧数据只需补写版本标记，
/// 不改写任何文件），因此步骤 0001 为空操作占位；后续不兼容的数据 / 配置变更在此追加步骤。
pub static DATA_MIGRATIONS: &[DataMigration] = &[DataMigration {
    to_version: 1,
    name: "0001_base",
    apply: migrate_to_base,
}];

fn migrate_to_base(_data_dir: &Path) -> Result<(), String> {
    // 基础版本：数据布局与旧版一致，仅由 finalize_startup 补写 data_version.json。
    Ok(())
}

/// 数据版本标记文件路径 `<app_data>/data_version.json`。
pub fn data_version_path(data_dir: &Path) -> PathBuf {
    data_dir.join(DATA_VERSION_FILE_NAME)
}

/// 迁移前备份根目录 `<app_data>/backups/migrations`。
pub fn migrations_backup_root(data_dir: &Path) -> PathBuf {
    data_dir.join(BACKUPS_DIR_NAME).join(MIGRATIONS_BACKUP_DIR_NAME)
}

/// 读取数据版本标记（不修改任何文件）。
pub fn read_marker(data_dir: &Path) -> MarkerState {
    let path = data_version_path(data_dir);
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<DataVersionMarker>(&text) {
            Ok(marker) => {
                let app_version_ok = !marker.app_version.trim().is_empty()
                    && marker.app_version.chars().count() <= 64
                    && !marker.app_version.chars().any(char::is_control);
                if marker.data_version == 0 || marker.schema_version < 0 || !app_version_ok {
                    MarkerState::Corrupt("字段取值无效".to_string())
                } else {
                    MarkerState::Valid(marker)
                }
            }
            Err(err) => MarkerState::Corrupt(format!("不是有效的 JSON：{err}")),
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => MarkerState::Missing,
        Err(err) => MarkerState::Corrupt(format!("读取失败：{err}")),
    }
}

/// 启动检查与迁移准备（在打开数据库前调用）。
///
/// 1. 读取版本标记：缺失按数据版本 0 处理；`dataVersion > CURRENT_DATA_VERSION` 或标记无法识别时
///    返回错误（调用方应直接中止启动，不写任何数据）；
/// 2. 判断是否需要迁移：存在待执行的数据库 schema 迁移，或数据版本低于当前支持版本（且不是全新安装）；
/// 3. 需要迁移时先创建迁移前备份（失败即中止），再按版本顺序执行数据迁移步骤。
///    数据库 schema 迁移本身仍由 [`crate::database::Database::open`] 在事务中执行。
pub fn prepare_startup(data_dir: &Path) -> Result<StartupReport, StartupError> {
    let (data_version_before, marker_present) = match read_marker(data_dir) {
        MarkerState::Missing => (0, false),
        MarkerState::Corrupt(reason) => return Err(StartupError::InvalidMarker(reason)),
        MarkerState::Valid(marker) => {
            if marker.data_version > CURRENT_DATA_VERSION {
                return Err(StartupError::NewerData {
                    found: marker.data_version,
                    supported: CURRENT_DATA_VERSION,
                });
            }
            (marker.data_version, true)
        }
    };

    let db_path = data_dir.join(DB_FILE_NAME);
    let db_exists = db_path.is_file();
    let pending_schema_versions = migrations::pending_versions(&db_path);
    let schema_version_before = migrations::applied_schema_version(&db_path).unwrap_or(0);

    let mut report = StartupReport {
        data_version_before,
        schema_version_before,
        pending_schema_versions,
        pre_migration_backup: None,
        applied_migrations: Vec::new(),
    };

    // 全新安装：没有旧数据需要备份或迁移，数据库打开成功后直接写入版本标记。
    if !marker_present && !db_exists {
        return Ok(report);
    }

    let data_migration_needed = data_version_before < CURRENT_DATA_VERSION;
    if report.pending_schema_versions.is_empty() && !data_migration_needed {
        return Ok(report);
    }

    let context = BackupContext {
        from_data_version: data_version_before,
        to_data_version: CURRENT_DATA_VERSION,
        from_schema_version: schema_version_before,
        to_schema_version: migrations::latest_supported_version(),
    };
    let backup = create_pre_migration_backup(data_dir, &context).map_err(StartupError::BackupFailed)?;
    report.pre_migration_backup = Some(backup);

    if data_migration_needed {
        let applied = run_data_migrations_until(
            data_dir,
            data_version_before,
            CURRENT_DATA_VERSION,
            DATA_MIGRATIONS,
        )
        .map_err(|failure| StartupError::MigrationFailed {
            step: failure.step,
            message: failure.message,
        })?;
        report.applied_migrations = applied;
    }

    Ok(report)
}

/// 数据库打开成功后写回版本标记（原子替换）。
///
/// 仅当 `dataVersion` / `schemaVersion` / `appVersion` 与现有标记不同（或标记缺失 / 无法解析）时写入，
/// 避免每次启动无谓改写；返回是否实际写入。写入失败不影响本次运行，调用方记录日志即可。
pub fn finalize_startup(data_dir: &Path, schema_version: i64) -> Result<bool, String> {
    let desired = DataVersionMarker {
        data_version: CURRENT_DATA_VERSION,
        schema_version,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        updated_at_ms: 0,
    };
    if let MarkerState::Valid(existing) = read_marker(data_dir) {
        if existing.data_version == desired.data_version
            && existing.schema_version == desired.schema_version
            && existing.app_version == desired.app_version
        {
            return Ok(false);
        }
    }
    let marker = DataVersionMarker {
        updated_at_ms: now_ms(),
        ..desired
    };
    write_marker_atomic(data_dir, &marker)?;
    Ok(true)
}

fn write_marker_atomic(data_dir: &Path, marker: &DataVersionMarker) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|err| format!("创建应用数据目录失败：{err}"))?;
    let json = serde_json::to_string_pretty(marker)
        .map_err(|err| format!("序列化数据版本标记失败：{err}"))?;
    let path = data_version_path(data_dir);
    let temp_path = data_dir.join(format!("{DATA_VERSION_FILE_NAME}.tmp"));
    fs::write(&temp_path, json.as_bytes()).map_err(|err| format!("写入数据版本标记失败：{err}"))?;
    if let Err(err) = fs::rename(&temp_path, &path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!("替换数据版本标记失败：{err}"));
    }
    Ok(())
}

/// 数据迁移执行失败信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationFailure {
    pub step: &'static str,
    pub message: String,
}

/// 按 `to_version` 升序执行 `(from_version, until_version]` 区间内的数据迁移步骤；
/// 某一步失败立即停止并返回（已执行步骤不回滚，步骤须幂等）。
pub(crate) fn run_data_migrations_until(
    data_dir: &Path,
    from_version: u32,
    until_version: u32,
    steps: &'static [DataMigration],
) -> Result<Vec<&'static str>, MigrationFailure> {
    let mut applied = Vec::new();
    for step in steps {
        if step.to_version <= from_version {
            continue;
        }
        if step.to_version > until_version {
            break;
        }
        (step.apply)(data_dir).map_err(|message| MigrationFailure {
            step: step.name,
            message,
        })?;
        applied.push(step.name);
    }
    Ok(applied)
}

/// 迁移前备份的版本上下文。
struct BackupContext {
    from_data_version: u32,
    to_data_version: u32,
    from_schema_version: i64,
    to_schema_version: i64,
}

/// 创建迁移前备份（保留最近 [`MAX_MIGRATION_BACKUPS`] 份）；失败时清理未完成的备份目录。
fn create_pre_migration_backup(
    data_dir: &Path,
    context: &BackupContext,
) -> Result<MigrationBackup, String> {
    create_pre_migration_backup_at(data_dir, context, now_ms())
}

fn create_pre_migration_backup_at(
    data_dir: &Path,
    context: &BackupContext,
    timestamp_ms: u64,
) -> Result<MigrationBackup, String> {
    let root = migrations_backup_root(data_dir);
    fs::create_dir_all(&root).map_err(|err| format!("创建迁移备份目录失败：{err}"))?;

    // 目录名严格 `<前缀><毫秒>`；同一毫秒内多次创建时递增时间戳避免覆盖已有备份。
    let mut timestamp = timestamp_ms;
    let (dir_name, dir) = loop {
        let name = format!("{PRE_MIGRATION_DIR_PREFIX}{timestamp}");
        let path = root.join(&name);
        if !path.exists() {
            break (name, path);
        }
        timestamp = timestamp
            .checked_add(1)
            .ok_or_else(|| "无法生成迁移备份目录名".to_string())?;
    };

    let manifest = match write_backup_contents(data_dir, &dir, context, timestamp) {
        Ok(manifest) => manifest,
        Err(err) => {
            let _ = fs::remove_dir_all(&dir);
            return Err(err);
        }
    };
    prune_pre_migration_backups(&root, MAX_MIGRATION_BACKUPS);
    Ok(MigrationBackup {
        dir_name,
        path: dir,
        manifest,
    })
}

/// 复制数据库与用户覆写文件并写入清单；返回清单内容（失败时调用方删除半成品目录）。
fn write_backup_contents(
    data_dir: &Path,
    dir: &Path,
    context: &BackupContext,
    timestamp_ms: u64,
) -> Result<MigrationBackupManifest, String> {
    fs::create_dir_all(dir).map_err(|err| format!("创建迁移备份目录失败：{err}"))?;
    let mut files: Vec<String> = Vec::new();

    // 数据库与 WAL / SHM：作为一组复制，保留备份时点的一致性（启动早期无并发写入）。
    for name in [
        DB_FILE_NAME.to_string(),
        format!("{DB_FILE_NAME}-wal"),
        format!("{DB_FILE_NAME}-shm"),
    ] {
        let source = data_dir.join(&name);
        if source.is_file() {
            copy_file(&source, &dir.join(&name), &name)?;
            files.push(name);
        }
    }

    // 用户覆写 `custom/override.yaml`（DNS 设置与用户规则原文）。
    let override_path = ProfilePaths::new(data_dir).override_path();
    if override_path.is_file() {
        let relative = format!("custom/{}", crate::profiles::OVERRIDE_FILE_NAME);
        let dest = dir.join("custom").join(crate::profiles::OVERRIDE_FILE_NAME);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("创建迁移备份子目录失败：{err}"))?;
        }
        copy_file(&override_path, &dest, &relative)?;
        files.push(relative);
    }

    let manifest = MigrationBackupManifest {
        from_data_version: context.from_data_version,
        to_data_version: context.to_data_version,
        from_schema_version: context.from_schema_version,
        to_schema_version: context.to_schema_version,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        created_at_ms: timestamp_ms,
        files,
    };
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|err| format!("序列化迁移备份清单失败：{err}"))?;
    fs::write(dir.join(MANIFEST_FILE_NAME), json.as_bytes())
        .map_err(|err| format!("写入迁移备份清单失败：{err}"))?;
    Ok(manifest)
}

fn copy_file(source: &Path, dest: &Path, label: &str) -> Result<(), String> {
    fs::copy(source, dest).map(|_| ()).map_err(|err| format!("复制 {label} 失败：{err}"))
}

/// 解析迁移备份目录名中的时间戳（严格 `<前缀><数字>`）。
fn parse_backup_timestamp(name: &str) -> Option<u64> {
    let suffix = name.strip_prefix(PRE_MIGRATION_DIR_PREFIX)?;
    if suffix.is_empty() || !suffix.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    suffix.parse::<u64>().ok()
}

/// 清理超出保留份数的旧迁移备份（按时间戳倒序保留最新 `keep` 份；删除失败忽略）。
fn prune_pre_migration_backups(root: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut backups: Vec<(u64, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(timestamp) = parse_backup_timestamp(name) else {
            continue;
        };
        let path = entry.path();
        if path.is_dir() {
            backups.push((timestamp, path));
        }
    }
    backups.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in backups.into_iter().skip(keep) {
        let _ = fs::remove_dir_all(path);
    }
}

/// 当前保留的迁移前备份数量（供诊断导出展示）。
pub fn count_migration_backups(data_dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(migrations_backup_root(data_dir)) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(parse_backup_timestamp)
                .is_some()
                && entry.path().is_dir()
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;
    use rusqlite::{params, Connection};

    fn seed_legacy_db(dir: &Path, versions: usize) {
        let conn = Connection::open(dir.join(DB_FILE_NAME)).expect("open legacy db");
        let scripts = [
            include_str!("../../migrations/0001_init.sql"),
            include_str!("../../migrations/0002_routing_rules.sql"),
            include_str!("../../migrations/0003_process_rules.sql"),
            include_str!("../../migrations/0004_chain_configs.sql"),
        ];
        for (index, sql) in scripts.iter().take(versions).enumerate() {
            conn.execute_batch(sql).expect("apply legacy migration");
            conn.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![(index + 1) as i64, format!("legacy-{}", index + 1), 0i64],
            )
            .expect("mark legacy migration");
        }
    }

    fn write_marker(dir: &Path, data_version: u32, schema_version: i64) {
        let marker = DataVersionMarker {
            data_version,
            schema_version,
            app_version: "9.9.9".to_string(),
            updated_at_ms: 42,
        };
        fs::write(
            data_version_path(dir),
            serde_json::to_string_pretty(&marker).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn fresh_install_skips_backup_and_writes_marker_once() {
        let dir = unique_temp_dir("compat-fresh");
        let report = prepare_startup(&dir).expect("fresh startup");
        assert_eq!(report.data_version_before, 0);
        assert!(report.pre_migration_backup.is_none());
        assert!(report.pending_schema_versions.is_empty());
        assert!(report.applied_migrations.is_empty());
        assert!(!migrations_backup_root(&dir).exists());

        let written = finalize_startup(&dir, 5).expect("finalize");
        assert!(written);
        let marker = match read_marker(&dir) {
            MarkerState::Valid(marker) => marker,
            other => panic!("expected valid marker, got {other:?}"),
        };
        assert_eq!(marker.data_version, CURRENT_DATA_VERSION);
        assert_eq!(marker.schema_version, 5);
        assert_eq!(marker.app_version, env!("CARGO_PKG_VERSION"));
        assert!(marker.updated_at_ms > 0);
        let raw = fs::read_to_string(data_version_path(&dir)).unwrap();
        assert!(!raw.contains('\u{0}'));

        // 内容未变化时再次 finalize 不重写文件（updatedAtMs 保持）
        assert!(!finalize_startup(&dir, 5).expect("second finalize"));
        let again = fs::read_to_string(data_version_path(&dir)).unwrap();
        assert_eq!(again, raw);
        // schemaVersion 变化时重写
        assert!(finalize_startup(&dir, 6).expect("schema changed"));
        assert!(matches!(read_marker(&dir), MarkerState::Valid(m) if m.schema_version == 6));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_database_upgrade_creates_backup_then_applies_schema_migration() {
        let dir = unique_temp_dir("compat-legacy");
        seed_legacy_db(&dir, 4);
        fs::create_dir_all(dir.join("custom")).unwrap();
        fs::write(dir.join("custom").join("override.yaml"), "dns:\n  enable: true\n").unwrap();
        // 旧版 0.1.0 数据：没有 data_version.json
        assert!(!data_version_path(&dir).exists());

        let report = prepare_startup(&dir).expect("legacy startup");
        assert_eq!(report.data_version_before, 0);
        assert_eq!(report.schema_version_before, 4);
        assert_eq!(report.pending_schema_versions, vec![5]);
        assert_eq!(report.applied_migrations, vec!["0001_base"]);
        let backup = report.pre_migration_backup.expect("backup created");
        assert!(backup.path.is_dir());
        assert_eq!(backup.dir_name, format!("{PRE_MIGRATION_DIR_PREFIX}{}", backup.manifest.created_at_ms));
        assert_eq!(backup.manifest.from_data_version, 0);
        assert_eq!(backup.manifest.to_data_version, CURRENT_DATA_VERSION);
        assert_eq!(backup.manifest.from_schema_version, 4);
        assert_eq!(backup.manifest.to_schema_version, 5);
        assert_eq!(backup.manifest.app_version, env!("CARGO_PKG_VERSION"));
        assert!(backup.manifest.files.contains(&"lanbridge.db".to_string()));
        assert!(backup.manifest.files.contains(&"custom/override.yaml".to_string()));
        assert!(backup.path.join("lanbridge.db").is_file());
        assert_eq!(
            fs::read_to_string(backup.path.join("custom").join("override.yaml")).unwrap(),
            "dns:\n  enable: true\n"
        );
        let manifest: MigrationBackupManifest = serde_json::from_str(
            &fs::read_to_string(backup.path.join(MANIFEST_FILE_NAME)).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest, backup.manifest);

        // 数据库 schema 迁移仍由 Database::open 完成；随后写回标记
        let db = crate::database::Database::open(&dir).expect("open database");
        let schema = db.schema_version().unwrap();
        assert_eq!(schema, 5);
        drop(db);
        assert!(finalize_startup(&dir, schema).expect("finalize"));
        let marker = match read_marker(&dir) {
            MarkerState::Valid(marker) => marker,
            other => panic!("expected valid marker, got {other:?}"),
        };
        assert_eq!(marker.data_version, 1);
        assert_eq!(marker.schema_version, 5);

        // 已完成迁移：再次启动不再备份、不再执行步骤、不重写标记
        let again = prepare_startup(&dir).expect("startup after migration");
        assert!(again.pre_migration_backup.is_none());
        assert!(again.pending_schema_versions.is_empty());
        assert!(again.applied_migrations.is_empty());
        assert_eq!(again.data_version_before, 1);
        assert_eq!(again.schema_version_before, 5);
        assert!(!finalize_startup(&dir, schema).expect("finalize again"));
        assert_eq!(count_migration_backups(&dir), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_schema_data_is_preserved_across_upgrade_to_current() {
        let dir = unique_temp_dir("compat-legacy-data");
        {
            let conn = Connection::open(dir.join(DB_FILE_NAME)).expect("open legacy v2 db");
            conn.execute_batch(include_str!("../../migrations/0001_init.sql"))
                .expect("v1 schema");
            conn.execute_batch(include_str!("../../migrations/0002_routing_rules.sql"))
                .expect("v2 schema");
            conn.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES \
                 (1, '0001_init', 0), (2, '0002_routing_rules', 0)",
                [],
            )
            .expect("mark v2");
            conn.execute(
                "INSERT INTO profiles (id, name, source_type, source_url, credential_ref, file_path, \
                 enabled, auto_update_interval, last_updated_at, last_error, created_at, updated_at) \
                 VALUES ('p-legacy', '旧版配置', 'local', NULL, NULL, 'profiles/p-legacy/source.yaml', \
                 1, 0, NULL, NULL, 100, 200)",
                [],
            )
            .expect("seed legacy profile");
            conn.execute(
                "INSERT INTO app_settings (key, value_json, updated_at) VALUES \
                 ('basic_settings', ?1, 1), ('update_settings', ?2, 2)",
                params![
                    r#"{"closeBehavior":"minimize"}"#,
                    r#"{"endpoint":"https://example.com/latest.json","autoCheck":true}"#
                ],
            )
            .expect("seed legacy settings");
            conn.execute(
                "INSERT INTO routing_rules (id, rule_type, payload, policy, enabled, no_resolve, \
                 sort_order, created_at, updated_at) VALUES \
                 ('r-domain', 'DOMAIN', 'example.com', 'DIRECT', 1, 0, 0, 10, 20), \
                 ('r-proc', 'PROCESS-NAME', 'chrome.exe', 'DIRECT', 1, 0, 1, 11, 21)",
                [],
            )
            .expect("seed legacy rules");
        }

        let report = prepare_startup(&dir).expect("prepare upgrade");
        assert_eq!(report.data_version_before, 0);
        assert_eq!(report.schema_version_before, 2);
        assert_eq!(report.pending_schema_versions, vec![3, 4, 5]);
        assert!(report.pre_migration_backup.is_some());

        let db = crate::database::Database::open(&dir).expect("upgrade db");
        assert_eq!(db.schema_version().unwrap(), 5);

        // 配置元数据保留
        let profiles = db.list_profiles().unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].id, "p-legacy");
        assert_eq!(profiles[0].name, "旧版配置");
        assert!(profiles[0].enabled);

        // 设置键值原样保留
        assert_eq!(
            crate::database::settings::get_setting(&db, "basic_settings")
                .unwrap()
                .as_deref(),
            Some(r#"{"closeBehavior":"minimize"}"#)
        );
        assert_eq!(
            crate::database::settings::get_setting(&db, "update_settings")
                .unwrap()
                .as_deref(),
            Some(r#"{"endpoint":"https://example.com/latest.json","autoCheck":true}"#)
        );

        // 0003 迁移：进程规则从 routing_rules 迁入 process_rules，普通规则保留
        let rules = db.list_routing_rules().unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].id, "r-domain");
        let process_rules = db.list_process_rules().unwrap();
        assert_eq!(process_rules.len(), 1);
        assert_eq!(process_rules[0].id, "r-proc");
        assert_eq!(process_rules[0].process_name, "chrome.exe");

        // 升级完成后写回数据版本标记
        assert!(finalize_startup(&dir, 5).expect("finalize"));
        assert_eq!(count_migration_backups(&dir), 1);

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn current_marker_with_pending_schema_still_backs_up_but_skips_data_steps() {
        let dir = unique_temp_dir("compat-pending-schema");
        seed_legacy_db(&dir, 3);
        write_marker(&dir, CURRENT_DATA_VERSION, 3);

        let report = prepare_startup(&dir).expect("startup");
        assert_eq!(report.pending_schema_versions, vec![4, 5]);
        assert_eq!(report.pre_migration_backup.expect("backup").manifest.from_schema_version, 3);
        assert!(report.applied_migrations.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn newer_data_version_blocks_startup_without_writing_anything() {
        let dir = unique_temp_dir("compat-newer");
        write_marker(&dir, CURRENT_DATA_VERSION + 1, 6);
        fs::write(dir.join(DB_FILE_NAME), b"sentinel-db-bytes").unwrap();
        let marker_before = fs::read(data_version_path(&dir)).unwrap();
        let db_before = fs::read(dir.join(DB_FILE_NAME)).unwrap();
        let entries_before: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();

        let err = prepare_startup(&dir).expect_err("newer data must block startup");
        assert_eq!(
            err,
            StartupError::NewerData {
                found: CURRENT_DATA_VERSION + 1,
                supported: CURRENT_DATA_VERSION,
            }
        );
        assert!(err.to_string().contains("请升级 LanBridge"));
        assert!(!migrations_backup_root(&dir).exists());
        assert_eq!(fs::read(data_version_path(&dir)).unwrap(), marker_before);
        assert_eq!(fs::read(dir.join(DB_FILE_NAME)).unwrap(), db_before);
        let entries_after: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(entries_after.len(), entries_before.len());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_or_invalid_marker_blocks_startup_without_writing_anything() {
        for (label, content) in [
            ("broken-json", "{not json"),
            ("zero-version", r#"{"dataVersion":0,"schemaVersion":5,"appVersion":"0.1.0","updatedAtMs":1}"#),
            ("empty-version", r#"{"dataVersion":1,"schemaVersion":5,"appVersion":"","updatedAtMs":1}"#),
            ("missing-field", r#"{"dataVersion":1}"#),
        ] {
            let dir = unique_temp_dir(&format!("compat-corrupt-{label}"));
            fs::write(data_version_path(&dir), content).unwrap();
            let err = prepare_startup(&dir).expect_err("corrupt marker must block");
            assert!(
                matches!(err, StartupError::InvalidMarker(_)),
                "{label}: {err:?}"
            );
            assert!(!migrations_backup_root(&dir).exists(), "{label}: 不得创建备份");
            assert_eq!(
                fs::read_to_string(data_version_path(&dir)).unwrap(),
                content,
                "{label}: 不得改写标记"
            );
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn backup_retention_keeps_latest_three() {
        let dir = unique_temp_dir("compat-retention");
        fs::write(dir.join(DB_FILE_NAME), b"db").unwrap();
        let context = BackupContext {
            from_data_version: 0,
            to_data_version: CURRENT_DATA_VERSION,
            from_schema_version: 4,
            to_schema_version: 5,
        };
        for ts in [1_000u64, 2_000, 3_000, 4_000] {
            create_pre_migration_backup_at(&dir, &context, ts).expect("backup");
        }
        let root = migrations_backup_root(&dir);
        let mut names: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "pre-migration-2000".to_string(),
                "pre-migration-3000".to_string(),
                "pre-migration-4000".to_string(),
            ]
        );
        assert_eq!(count_migration_backups(&dir), 3);
        let manifest: MigrationBackupManifest = serde_json::from_str(
            &fs::read_to_string(root.join("pre-migration-4000").join(MANIFEST_FILE_NAME)).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest.created_at_ms, 4_000);
        // 同毫秒再次创建：递增时间戳，不覆盖已有备份
        let extra = create_pre_migration_backup_at(&dir, &context, 4_000).expect("extra backup");
        assert_eq!(extra.dir_name, "pre-migration-4001");
        assert_eq!(count_migration_backups(&dir), 3);

        let _ = fs::remove_dir_all(&dir);
    }

    static RUNNER_STEPS: &[DataMigration] = &[
        DataMigration { to_version: 1, name: "0001_first", apply: step_first },
        DataMigration { to_version: 2, name: "0002_second", apply: step_second },
        DataMigration { to_version: 3, name: "0003_fail", apply: step_fail },
    ];

    fn step_first(dir: &Path) -> Result<(), String> {
        let mut existing = fs::read_to_string(dir.join("steps.log")).unwrap_or_default();
        existing.push_str("1;");
        fs::write(dir.join("steps.log"), existing).map_err(|err| err.to_string())
    }

    fn step_second(dir: &Path) -> Result<(), String> {
        let mut existing = fs::read_to_string(dir.join("steps.log")).unwrap_or_default();
        existing.push_str("2;");
        fs::write(dir.join("steps.log"), existing).map_err(|err| err.to_string())
    }

    fn step_fail(_dir: &Path) -> Result<(), String> {
        Err("模拟迁移失败".to_string())
    }

    #[test]
    fn migration_runner_applies_steps_in_order_and_stops_on_failure() {
        let dir = unique_temp_dir("compat-runner");
        // 从 0 到 3：按序执行 1、2，失败于 3（失败步骤不记入已执行列表）
        let failure = run_data_migrations_until(&dir, 0, 3, RUNNER_STEPS).expect_err("must fail");
        assert_eq!(
            failure,
            MigrationFailure {
                step: "0003_fail",
                message: "模拟迁移失败".to_string(),
            }
        );
        assert_eq!(fs::read_to_string(dir.join("steps.log")).unwrap(), "1;2;");

        // 从 1 到 2（不执行 ≤1 的步骤，也不执行 >2 的步骤）
        let applied = run_data_migrations_until(&dir, 1, 2, RUNNER_STEPS).expect("steps 1..=2");
        assert_eq!(applied, vec!["0002_second"]);
        assert_eq!(fs::read_to_string(dir.join("steps.log")).unwrap(), "1;2;2;");

        let _ = fs::remove_dir_all(&dir);
    }
}
