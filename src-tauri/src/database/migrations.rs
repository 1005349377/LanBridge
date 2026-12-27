//! Schema 迁移执行器。
//!
//! - 迁移脚本内嵌于二进制（`include_str!`），随应用分发；
//! - `schema_migrations` 记录已应用版本；重复打开数据库不会重复执行；
//! - 每个版本在独立事务中执行，失败则回滚该版本的 SQL 与版本记录；
//! - 发现数据库版本高于当前应用支持的版本时直接报错，避免旧应用继续读写新结构。

use std::collections::HashSet;

use rusqlite::{params, Connection};

use crate::core::time::now_ms;

use super::{DatabaseError, DbResult};

pub(super) struct Migration {
    pub(super) version: i64,
    pub(super) name: &'static str,
    pub(super) sql: &'static str,
}

/// 内嵌迁移列表：按 `version` 严格升序追加，已发布版本不可修改。
pub(super) const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_init",
        sql: include_str!("../../migrations/0001_init.sql"),
    },
    Migration {
        version: 2,
        name: "0002_routing_rules",
        sql: include_str!("../../migrations/0002_routing_rules.sql"),
    },
    Migration {
        version: 3,
        name: "0003_process_rules",
        sql: include_str!("../../migrations/0003_process_rules.sql"),
    },
    Migration {
        version: 4,
        name: "0004_chain_configs",
        sql: include_str!("../../migrations/0004_chain_configs.sql"),
    },
    Migration {
        version: 5,
        name: "0005_traffic_stats",
        sql: include_str!("../../migrations/0005_traffic_stats.sql"),
    },
];

const SCHEMA_MIGRATIONS_DDL: &str = "CREATE TABLE IF NOT EXISTS schema_migrations (
    version    INTEGER PRIMARY KEY NOT NULL,
    name       TEXT    NOT NULL,
    applied_at INTEGER NOT NULL
)";

/// 依次执行尚未应用的迁移；幂等。
pub(super) fn run(conn: &mut Connection) -> DbResult<()> {
    conn.execute_batch(SCHEMA_MIGRATIONS_DDL)?;

    let applied: HashSet<i64> = {
        let mut stmt = conn.prepare("SELECT version FROM schema_migrations")?;
        let rows = stmt.query_map([], |row| row.get::<_, i64>(0))?;
        let mut versions = HashSet::new();
        for row in rows {
            versions.insert(row?);
        }
        versions
    };

    let latest_supported = MIGRATIONS
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or(0);
    if let Some(&max_applied) = applied.iter().max() {
        if max_applied > latest_supported {
            return Err(DatabaseError::SchemaTooNew {
                found: max_applied,
                supported: latest_supported,
            });
        }
    }

    for migration in MIGRATIONS {
        if applied.contains(&migration.version) {
            continue;
        }

        let tx = conn.transaction()?;
        tx.execute_batch(migration.sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![migration.version, migration.name, now_ms() as i64],
        )?;
        tx.commit()?;
    }

    Ok(())
}
