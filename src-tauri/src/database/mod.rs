//! 本地数据层（SQLite）。
//!
//! 当前阶段（P2-001）：
//! - `Database` 包装单个 `rusqlite::Connection`（进程内 `Mutex` 串行访问），打开
//!   `<app_data_dir>/lanbridge.db`；连接启用 `PRAGMA foreign_keys = ON` 与 WAL 日志模式；
//! - `migrations` 维护 `schema_migrations`，在事务中按版本顺序执行内嵌迁移脚本；
//! - `profiles` 提供配置元数据仓储（订阅下载、YAML 解析、合并、凭据与界面在 P2-002 接入）。
//!
//! 约定：
//! - 所有 SQL 使用参数绑定，不把用户输入拼进 SQL；数据库错误消息不包含 SQL 参数值；
//! - 敏感凭据不落库，仅保存 DPAPI 引用名（`credential_ref`），IPC 不返回该字段；
//! - 不保存 Mihomo 实时连接数据；流量仅保存按分钟 / 自然日聚合后的字节数（`traffic_stats`，P4-005），
//!   不长期保存实时连接或流量明细。

use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::Connection;

pub mod chains;
pub mod migrations;
pub mod process_rules;
pub mod profiles;
pub mod restore;
pub mod rules;
pub mod settings;
pub mod traffic;

/// 数据库文件名（位于应用数据目录下）。
pub const DB_FILE_NAME: &str = "lanbridge.db";

/// 数据层错误：对外仅暴露可读消息，不携带 SQL 参数值。
#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    /// 标准 IO 错误（创建目录、删除文件等）
    #[error("数据库文件读写失败：{0}")]
    Io(#[from] std::io::Error),

    /// 约束冲突（唯一索引、CHECK 约束等）
    #[error("数据约束冲突：{0}")]
    Constraint(String),

    /// 其他 SQLite 错误
    #[error("数据库操作失败：{0}")]
    Sqlite(rusqlite::Error),

    /// 输入校验失败（名称为空、超长等）
    #[error("{0}")]
    InvalidInput(String),

    /// 目标配置不存在
    #[error("未找到配置：{0}")]
    NotFound(String),

    /// 数据库来自更高版本的 LanBridge，当前应用无法安全读写
    #[error("数据库版本（{found}）高于当前应用支持的版本（{supported}），请升级应用")]
    SchemaTooNew { found: i64, supported: i64 },
}

pub type DbResult<T> = Result<T, DatabaseError>;

impl From<rusqlite::Error> for DatabaseError {
    fn from(err: rusqlite::Error) -> Self {
        // 约束冲突单独映射为可读消息（SQLite 约束错误文本仅含表名 / 列名 / 约束名，不含绑定参数值）。
        match &err {
            rusqlite::Error::SqliteFailure(inner, message)
                if inner.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Self::Constraint(
                    message
                        .clone()
                        .unwrap_or_else(|| "不满足数据约束".to_string()),
                )
            }
            _ => Self::Sqlite(err),
        }
    }
}

/// 进程内数据库句柄，通过 Tauri `State` 注入各命令。
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// 打开（必要时创建）`<app_data_dir>/lanbridge.db`，设置连接参数并执行未应用的迁移。
    pub fn open(app_data_dir: &Path) -> DbResult<Self> {
        fs::create_dir_all(app_data_dir)?;
        let db_path = app_data_dir.join(DB_FILE_NAME);

        let mut conn = Connection::open(&db_path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        migrations::run(&mut conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// 当前数据库已应用的最大迁移版本（`schema_migrations` 最大 `version`；空表为 0）。
    pub fn schema_version(&self) -> DbResult<i64> {
        let conn = self.lock();
        let version: Option<i64> = conn.query_row(
            "SELECT MAX(version) FROM schema_migrations",
            [],
            |row| row.get(0),
        )?;
        Ok(version.unwrap_or(0))
    }

    /// 加锁访问连接；锁中毒时沿用进程内其余模块的约定恢复内部值。
    pub(crate) fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
pub(crate) fn unique_temp_dir(tag: &str) -> std::path::PathBuf {
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after unix epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "lanbridge-db-{tag}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    fn migration_rows(db: &Database) -> Vec<(i64, String)> {
        let conn = db.lock();
        let mut stmt = conn
            .prepare("SELECT version, name FROM schema_migrations ORDER BY version ASC")
            .expect("prepare migration query");
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
            .expect("query migrations");
        rows.map(|row| row.expect("read migration row")).collect()
    }

    #[test]
    fn creates_database_with_wal_foreign_keys_and_migrations() {
        let dir = unique_temp_dir("create");
        let db_path = dir.join(DB_FILE_NAME);
        assert!(!db_path.exists());

        let db = Database::open(&dir).expect("open database");
        assert!(db_path.exists(), "首次打开应创建数据库文件");

        {
            let conn = db.lock();
            let journal_mode: String = conn
                .query_row("PRAGMA journal_mode", [], |row| row.get(0))
                .expect("read journal_mode");
            assert_eq!(journal_mode.to_ascii_lowercase(), "wal");

            let foreign_keys: i64 = conn
                .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
                .expect("read foreign_keys");
            assert_eq!(foreign_keys, 1);

            for table in [
                "schema_migrations",
                "profiles",
                "app_settings",
                "routing_rules",
                "process_rules",
                "chain_configs",
                "traffic_stats",
            ] {
                let count: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                        [table],
                        |row| row.get(0),
                    )
                    .expect("query sqlite_master");
                assert_eq!(count, 1, "缺少表 {table}");
            }
        }

        let rows = migration_rows(&db);
        assert_eq!(rows.len(), migrations::MIGRATIONS.len());
        assert_eq!(rows[0], (1, "0001_init".to_string()));
        assert_eq!(
            db.schema_version().expect("schema version"),
            migrations::MIGRATIONS.len() as i64
        );

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reopening_database_does_not_reapply_migrations() {
        let dir = unique_temp_dir("idempotent");

        let db = Database::open(&dir).expect("first open");
        let applied_at_before: i64 = db
            .lock()
            .query_row(
                "SELECT applied_at FROM schema_migrations WHERE version = 1",
                [],
                |row| row.get(0),
            )
            .expect("read applied_at");
        drop(db);

        let db = Database::open(&dir).expect("second open");
        let rows = migration_rows(&db);
        assert_eq!(rows.len(), migrations::MIGRATIONS.len());
        let applied_at_after: i64 = db
            .lock()
            .query_row(
                "SELECT applied_at FROM schema_migrations WHERE version = 1",
                [],
                |row| row.get(0),
            )
            .expect("read applied_at after reopen");
        assert_eq!(applied_at_before, applied_at_after, "重复打开不应重新执行迁移");

        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_database_from_newer_app_version() {
        let dir = unique_temp_dir("too-new");
        {
            let db = Database::open(&dir).expect("open database");
            db.lock()
                .execute(
                    "INSERT INTO schema_migrations (version, name, applied_at) VALUES (999, 'future', 0)",
                    [],
                )
                .expect("insert future migration row");
        }

        match Database::open(&dir) {
            Err(DatabaseError::SchemaTooNew { found, supported }) => {
                let expected_supported = migrations::MIGRATIONS.len() as i64;
                assert_eq!(found, 999);
                assert_eq!(supported, expected_supported);
            }
            other => panic!("应拒绝更高版本的数据库，实际：{:?}", other.err()),
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_fails_when_data_dir_is_a_file() {
        let dir = unique_temp_dir("dir-is-file");
        let file_path = dir.join("not-a-directory");
        fs::write(&file_path, b"x").expect("create blocking file");

        let result = Database::open(&file_path);
        assert!(matches!(result, Err(DatabaseError::Io(_))));

        let _ = fs::remove_dir_all(&dir);
    }
}
