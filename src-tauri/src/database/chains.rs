//! 链式代理配置仓储（P4-001）。
//!
//! - `chain_configs` 表：`id / name / enabled / config_json / created_at / updated_at`；
//! - `config_json` 保存 [`ChainDefinition`]（`{"version":1,"hops":[...],"exitNode":"..."}`）；
//! - 所有写操作走单事务整表替换（与服务层「校验通过后一次提交」模式一致）；
//! - 错误消息不包含 SQL 绑定值。

use rusqlite::params;

use crate::models::chain::{ChainConfig, ChainDefinition};

use super::{Database, DatabaseError, DbResult};

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn to_u64(value: i64) -> u64 {
    value.max(0) as u64
}

fn parse_row(
    id: String,
    name: String,
    enabled: i64,
    config_json: String,
    created_at: i64,
    updated_at: i64,
) -> DbResult<ChainConfig> {
    let definition: ChainDefinition = serde_json::from_str(&config_json)
        .map_err(|_| DatabaseError::InvalidInput("链路配置数据损坏，无法解析链路定义".to_string()))?;
    if definition.version != crate::models::chain::CHAIN_DEFINITION_VERSION {
        return Err(DatabaseError::InvalidInput(format!(
            "链路配置数据版本不受支持（{}）",
            definition.version
        )));
    }
    Ok(ChainConfig {
        id,
        name,
        enabled: enabled != 0,
        definition,
        created_at: to_u64(created_at),
        updated_at: to_u64(updated_at),
    })
}

impl Database {
    /// 列出全部链路（按创建时间、id 升序）。
    pub fn list_chain_configs(&self) -> DbResult<Vec<ChainConfig>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, name, enabled, config_json, created_at, updated_at \
             FROM chain_configs ORDER BY created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })?;
        let mut chains = Vec::new();
        for row in rows {
            let (id, name, enabled, config_json, created_at, updated_at) = row?;
            chains.push(parse_row(
                id,
                name,
                enabled,
                config_json,
                created_at,
                updated_at,
            )?);
        }
        Ok(chains)
    }

    /// 在单个事务内以 `chains` 全量替换 `chain_configs`；任一步失败回滚，旧数据保持不变。
    pub fn replace_chain_configs(&self, chains: &[ChainConfig]) -> DbResult<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM chain_configs", [])?;
        for chain in chains {
            let config_json = serde_json::to_string(&chain.definition).map_err(|err| {
                DatabaseError::InvalidInput(format!("序列化链路定义失败：{err}"))
            })?;
            tx.execute(
                "INSERT INTO chain_configs \
                 (id, name, enabled, config_json, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    chain.id,
                    chain.name,
                    chain.enabled,
                    config_json,
                    to_i64(chain.created_at),
                    to_i64(chain.updated_at),
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;

    fn chain(id: &str, name: &str, enabled: bool, hops: &[&str], exit: &str) -> ChainConfig {
        ChainConfig {
            id: id.to_string(),
            name: name.to_string(),
            enabled,
            definition: ChainDefinition {
                version: crate::models::chain::CHAIN_DEFINITION_VERSION,
                hops: hops.iter().map(|s| s.to_string()).collect(),
                exit_node: exit.to_string(),
            },
            created_at: 100,
            updated_at: 200,
        }
    }

    #[test]
    fn replace_and_list_roundtrip_preserves_order_and_fields() {
        let dir = unique_temp_dir("chain-db");
        let db = Database::open(&dir).expect("open db");
        assert!(db.list_chain_configs().expect("empty list").is_empty());

        let first = chain("c-1", "公司链路", true, &["香港 01", "日本 02"], "美国 03");
        let second = chain("c-2", "测试链路", false, &["香港 01"], "美国 03");
        db.replace_chain_configs(&[first.clone(), second.clone()])
            .expect("replace");

        let listed = db.list_chain_configs().expect("list");
        assert_eq!(listed, vec![first.clone(), second.clone()]);

        // 再次替换为空表（删除全部）
        db.replace_chain_configs(&[]).expect("clear by replace");
        assert!(db.list_chain_configs().expect("list empty").is_empty());

        // 名称唯一索引：大小写不敏感重复插入应失败并回滚
        let a = chain("c-a", "ChainA", true, &["n1"], "n2");
        let b = chain("c-b", "chaina", true, &["n1"], "n2");
        assert!(db.replace_chain_configs(&[a, b]).is_err());
        assert!(db.list_chain_configs().expect("list after failed replace").is_empty());

        // 保留已提交数据：单事务内同批两行同名（大小写不敏感）失败并整体回滚
        db.replace_chain_configs(&[first.clone()]).expect("re-insert");
        let dup_a = chain("c-c", "公司链路", true, &["n1"], "n2");
        let dup_b = chain("c-d", "公司链路", true, &["n2"], "n1");
        assert!(db.replace_chain_configs(&[dup_a, dup_b]).is_err());
        assert_eq!(db.list_chain_configs().expect("kept"), vec![first]);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_corrupt_definition_without_leaking_raw_json() {
        let dir = unique_temp_dir("chain-corrupt");
        let db = Database::open(&dir).expect("open db");
        db.lock()
            .execute(
                "INSERT INTO chain_configs (id, name, enabled, config_json, created_at, updated_at) \
                 VALUES ('c-x', '坏链路', 1, '{\"secret\":\"top-secret-value\"', 1, 2)",
                [],
            )
            .expect("insert corrupt row");
        let err = db.list_chain_configs().expect_err("corrupt row must fail");
        let message = err.to_string();
        assert!(message.contains("链路配置数据损坏"), "message: {message}");
        assert!(!message.contains("top-secret-value"), "不应回显原始 JSON：{message}");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
