//! `process_rules` 表仓储（P3-003）与两表一致性替换。
//!
//! 语义约定：
//! - 进程规则顺序以 `sort_order` 升序表达（0 起始），同值按 `created_at`、`id` 稳定排序；
//! - 数据库约束兜底：`rule_type` 仅 `PROCESS-NAME` / `PROCESS-PATH`，对应匹配字段必须非空；
//! - 规则提交统一使用 [`Database::replace_rule_tables`]（单事务同时替换 `routing_rules` 与
//!   `process_rules`），任一插入失败回滚两张表；
//! - 所有 SQL 使用参数绑定，错误消息不含绑定值。

use std::convert::TryFrom;

use rusqlite::{params, Row};

use crate::models::process::ProcessRule;
use crate::models::rule::{RoutingRule, RuleType};

use super::rules::insert_routing_rules;
use super::{Database, DbResult};

const PROCESS_RULE_COLUMNS: &str = "id, rule_type, process_name, process_path, policy, enabled, sort_order, \
     created_at, updated_at";

fn row_to_process_rule(row: &Row<'_>) -> rusqlite::Result<ProcessRule> {
    let rule_type_raw: String = row.get(1)?;
    let rule_type = RuleType::parse(&rule_type_raw)
        .filter(|kind| matches!(kind, RuleType::ProcessName | RuleType::ProcessPath))
        .ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                1,
                rusqlite::types::Type::Text,
                Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("未知的进程规则类型：{rule_type_raw}"),
                )),
            )
        })?;
    let sort_order: i64 = row.get(6)?;
    let created_at: i64 = row.get(7)?;
    let updated_at: i64 = row.get(8)?;
    Ok(ProcessRule {
        id: row.get(0)?,
        rule_type,
        process_name: row.get(2)?,
        process_path: row.get(3)?,
        policy: row.get(4)?,
        enabled: row.get(5)?,
        sort_order: u32::try_from(sort_order.max(0)).unwrap_or(u32::MAX),
        created_at: created_at.max(0) as u64,
        updated_at: updated_at.max(0) as u64,
    })
}

pub(super) fn insert_process_rules(
    tx: &rusqlite::Transaction<'_>,
    rules: &[ProcessRule],
) -> rusqlite::Result<()> {
    for (index, rule) in rules.iter().enumerate() {
        tx.execute(
            "INSERT INTO process_rules \
             (id, rule_type, process_name, process_path, policy, enabled, sort_order, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                rule.id,
                rule.rule_type.as_str(),
                rule.process_name,
                rule.process_path,
                rule.policy,
                rule.enabled,
                index as i64,
                rule.created_at as i64,
                rule.updated_at as i64,
            ],
        )?;
    }
    Ok(())
}

impl Database {
    /// 按生效顺序列出全部进程规则（`sort_order` 升序；同序按创建时间、id 稳定）。
    pub fn list_process_rules(&self) -> DbResult<Vec<ProcessRule>> {
        let conn = self.lock();
        let sql = format!(
            "SELECT {PROCESS_RULE_COLUMNS} FROM process_rules \
             ORDER BY sort_order ASC, created_at ASC, id ASC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_process_rule)?;
        let mut rules = Vec::new();
        for row in rows {
            rules.push(row?);
        }
        Ok(rules)
    }

    /// 在单个事务内同时全量替换 `routing_rules` 与 `process_rules`（规则提交流程使用）。
    ///
    /// 任一插入违反约束（如空进程名、非法类型）都会回滚整个事务，两张表旧记录保持一致。
    pub fn replace_rule_tables(
        &self,
        routing: &[RoutingRule],
        process: &[ProcessRule],
    ) -> DbResult<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM routing_rules", [])?;
        tx.execute("DELETE FROM process_rules", [])?;
        insert_routing_rules(&tx, routing)?;
        insert_process_rules(&tx, process)?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;

    fn sample_process_rule(
        id: &str,
        rule_type: RuleType,
        name: &str,
        path: &str,
        policy: &str,
    ) -> ProcessRule {
        ProcessRule {
            id: id.to_string(),
            rule_type,
            process_name: name.to_string(),
            process_path: path.to_string(),
            policy: policy.to_string(),
            enabled: true,
            sort_order: 0,
            created_at: 1_700_000_000_000,
            updated_at: 1_700_000_000_000,
        }
    }

    fn sample_routing_rule(id: &str, payload: &str) -> RoutingRule {
        RoutingRule {
            id: id.to_string(),
            rule_type: RuleType::Domain,
            payload: payload.to_string(),
            policy: "DIRECT".to_string(),
            enabled: true,
            no_resolve: false,
            sort_order: 0,
            created_at: 1_700_000_000_000,
            updated_at: 1_700_000_000_000,
        }
    }

    #[test]
    fn migration_moves_legacy_process_rules_and_renumbers_both_tables() {
        let dir = unique_temp_dir("process-migration");
        let db_path = dir.join(super::super::DB_FILE_NAME);
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open legacy db");
            conn.execute_batch(include_str!("../../migrations/0001_init.sql"))
                .expect("apply 0001");
            conn.execute_batch(include_str!("../../migrations/0002_routing_rules.sql"))
                .expect("apply 0002");
            conn.execute_batch(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (1, '0001_init', 0);
                INSERT INTO schema_migrations (version, name, applied_at) VALUES (2, '0002_routing_rules', 0);",
            )
            .expect("mark legacy migrations");
            conn.execute_batch(
                "INSERT INTO routing_rules (id, rule_type, payload, policy, enabled, no_resolve, sort_order, created_at, updated_at) VALUES
                    ('d1', 'DOMAIN', 'one.example', 'DIRECT', 1, 0, 5, 100, 100),
                    ('p1', 'PROCESS-NAME', 'node.exe', 'PROXY', 1, 0, 2, 200, 200),
                    ('p2', 'PROCESS-PATH', 'C:\\Tools\\app.exe', 'REJECT', 0, 0, 4, 300, 300),
                    ('d2', 'DOMAIN-SUFFIX', 'two.example', 'PROXY', 1, 0, 8, 400, 400),
                    ('m1', 'MATCH', '', 'DIRECT', 1, 0, 9, 500, 500);",
            )
            .expect("seed legacy rules");
        }

        let db = Database::open(&dir).expect("upgrade database");
        let process = db.list_process_rules().expect("list process rules");
        assert_eq!(process.len(), 2);
        assert_eq!(process[0].id, "p1");
        assert_eq!(process[0].rule_type, RuleType::ProcessName);
        assert_eq!(process[0].process_name, "node.exe");
        assert_eq!(process[0].process_path, "");
        assert_eq!(process[0].policy, "PROXY");
        assert_eq!(process[0].enabled, true);
        assert_eq!(process[0].sort_order, 0);
        assert_eq!(process[1].id, "p2");
        assert_eq!(process[1].rule_type, RuleType::ProcessPath);
        assert_eq!(process[1].process_path, r"C:\Tools\app.exe");
        assert_eq!(process[1].process_name, "");
        assert_eq!(process[1].enabled, false);
        assert_eq!(process[1].sort_order, 1);

        let routing = db.list_routing_rules().expect("list routing rules");
        assert_eq!(
            routing.iter().map(|rule| rule.id.as_str()).collect::<Vec<_>>(),
            vec!["d1", "d2", "m1"]
        );
        assert_eq!(
            routing.iter().map(|rule| rule.sort_order).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_rule_tables_round_trips_and_rolls_back_on_constraint_failure() {
        let dir = unique_temp_dir("process-roundtrip");
        let db = Database::open(&dir).expect("open db");
        assert!(db.list_process_rules().expect("empty list").is_empty());

        let routing = vec![sample_routing_rule("d1", "keep.example")];
        let process = vec![
            sample_process_rule("p1", RuleType::ProcessName, "chrome.exe", "", "PROXY"),
            sample_process_rule(
                "p2",
                RuleType::ProcessPath,
                "node.exe",
                r"C:\Program Files\nodejs\node.exe",
                "DIRECT",
            ),
        ];
        db.replace_rule_tables(&routing, &process)
            .expect("replace both tables");
        let loaded = db.list_process_rules().expect("list process");
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, "p1");
        assert_eq!(loaded[0].sort_order, 0);
        assert_eq!(loaded[1].id, "p2");
        assert_eq!(loaded[1].sort_order, 1);
        assert_eq!(db.list_routing_rules().expect("list routing").len(), 1);

        // 第二条进程规则缺少路径：数据库 CHECK 失败，整个事务回滚（两表保持旧值）
        let invalid = vec![
            sample_process_rule("p3", RuleType::ProcessName, "curl.exe", "", "DIRECT"),
            sample_process_rule("p4", RuleType::ProcessPath, "bad.exe", "", "DIRECT"),
        ];
        let replaced = db.replace_rule_tables(
            &[sample_routing_rule("d2", "other.example")],
            &invalid,
        );
        assert!(replaced.is_err(), "空路径的 PROCESS-PATH 应被约束拒绝");
        assert_eq!(db.list_process_rules().expect("process preserved"), loaded);
        assert_eq!(
            db.list_routing_rules().expect("routing preserved"),
            routing
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
