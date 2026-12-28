//! 链式代理配置仓储（P4-001）。
//!
//! - `chain_configs` 表：`id / name / enabled / config_json / created_at / updated_at`；
//! - `config_json` 保存 [`ChainDefinition`]（`{"version":1,"hops":[...],"exitNode":"..."}`）；
//! - 所有写操作走单事务整表替换（与服务层「校验通过后一次提交」模式一致）；
//! - 兼容层（P5-005）：`config_json` 版本高于当前支持（或带未知字段导致当前结构解析失败）的行
//!   归为 [`UnsupportedChain`]，列表跳过并单独返回（供界面提示），整表替换时原样保留、不删除不覆盖；
//! - 错误消息不包含 SQL 绑定值。

use rusqlite::params;

use crate::models::chain::{ChainConfig, ChainDefinition, CHAIN_DEFINITION_VERSION};

use super::{Database, DatabaseError, DbResult};

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn to_u64(value: i64) -> u64 {
    value.max(0) as u64
}

/// 当前版本无法解析、已跳过并保留原数据的链路记录（P5-005 兼容层）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedChain {
    pub id: String,
    pub name: String,
    /// 原始 `config_json` 中声明的定义版本（无法从损坏内容读取时为 None）
    pub version: Option<u32>,
    /// 面向界面的原因说明（不含原始 JSON 或节点名称）
    pub reason: String,
}

fn newer_version_reason(version: u32) -> String {
    format!(
        "链路由更新版本的 LanBridge 写入（定义版本 {version}，当前仅支持版本 {CHAIN_DEFINITION_VERSION}）；已跳过并保留原数据，请升级 LanBridge 后管理该链路。"
    )
}

/// 解析单行结果：当前版本可用，或由更新版本写入（跳过并保留）。
enum ParsedChainRow {
    Supported(ChainConfig),
    Unsupported(UnsupportedChain),
}

/// 从原始 `config_json` 中尽力读取 `version` 字段（仅用于区分「更新版本写入」与「内容损坏」）。
fn raw_definition_version(config_json: &str) -> Option<u32> {
    let value: serde_json::Value = serde_json::from_str(config_json).ok()?;
    let version = value.get("version")?.as_u64()?;
    u32::try_from(version).ok()
}

/// 该行是否可由当前版本解析为受支持的链路定义（损坏行与更高版本行返回 false）。
pub(crate) fn is_supported_definition(config_json: &str) -> bool {
    matches!(
        serde_json::from_str::<ChainDefinition>(config_json),
        Ok(definition) if definition.version == CHAIN_DEFINITION_VERSION
    )
}

fn parse_row(
    id: String,
    name: String,
    enabled: i64,
    config_json: String,
    created_at: i64,
    updated_at: i64,
) -> DbResult<ParsedChainRow> {
    let definition = match serde_json::from_str::<ChainDefinition>(&config_json) {
        Ok(definition) => definition,
        Err(_) => {
            // 带未知字段的定义（更高版本新增字段）会因 `deny_unknown_fields` 解析失败：
            // 原始 JSON 声明了更高版本 → 视为更新版本写入；否则按损坏处理（不含原始 JSON）。
            return match raw_definition_version(&config_json) {
                Some(version) if version > CHAIN_DEFINITION_VERSION => {
                    Ok(ParsedChainRow::Unsupported(UnsupportedChain {
                        id,
                        name,
                        version: Some(version),
                        reason: newer_version_reason(version),
                    }))
                }
                _ => Err(DatabaseError::InvalidInput(
                    "链路配置数据损坏，无法解析链路定义".to_string(),
                )),
            };
        }
    };
    if definition.version == CHAIN_DEFINITION_VERSION {
        Ok(ParsedChainRow::Supported(ChainConfig {
            id,
            name,
            enabled: enabled != 0,
            definition,
            created_at: to_u64(created_at),
            updated_at: to_u64(updated_at),
        }))
    } else if definition.version > CHAIN_DEFINITION_VERSION {
        Ok(ParsedChainRow::Unsupported(UnsupportedChain {
            id,
            name,
            version: Some(definition.version),
            reason: newer_version_reason(definition.version),
        }))
    } else {
        Err(DatabaseError::InvalidInput(format!(
            "链路配置数据版本不受支持（{}）",
            definition.version
        )))
    }
}

type RawChainRow = (String, String, i64, String, i64, i64);

fn query_raw_rows(conn: &rusqlite::Connection, sql: &str) -> DbResult<Vec<RawChainRow>> {
    let mut stmt = conn.prepare(sql)?;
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
    let mut raw = Vec::new();
    for row in rows {
        raw.push(row?);
    }
    Ok(raw)
}

const SELECT_CHAINS_SQL: &str = "SELECT id, name, enabled, config_json, created_at, updated_at \
     FROM chain_configs ORDER BY created_at ASC, id ASC";

const INSERT_CHAIN_SQL: &str = "INSERT INTO chain_configs \
     (id, name, enabled, config_json, created_at, updated_at) \
     VALUES (?1, ?2, ?3, ?4, ?5, ?6)";

impl Database {
    /// 列出全部链路与当前版本无法解析（已跳过）的链路（按创建时间、id 升序）。
    ///
    /// 内容损坏的行仍返回错误（与旧行为一致）；由更新版本写入的行归入 `unsupported`，不阻断列表。
    pub fn list_chain_configs_with_unsupported(
        &self,
    ) -> DbResult<(Vec<ChainConfig>, Vec<UnsupportedChain>)> {
        let conn = self.lock();
        let raw_rows = query_raw_rows(&conn, SELECT_CHAINS_SQL)?;
        let mut chains = Vec::new();
        let mut unsupported = Vec::new();
        for (id, name, enabled, config_json, created_at, updated_at) in raw_rows {
            match parse_row(id, name, enabled, config_json, created_at, updated_at)? {
                ParsedChainRow::Supported(chain) => chains.push(chain),
                ParsedChainRow::Unsupported(item) => unsupported.push(item),
            }
        }
        Ok((chains, unsupported))
    }

    /// 列出全部当前版本可解析的链路（更新版本写入的行被跳过；使用
    /// [`Database::list_chain_configs_with_unsupported`] 获取被跳过项）。
    pub fn list_chain_configs(&self) -> DbResult<Vec<ChainConfig>> {
        Ok(self.list_chain_configs_with_unsupported()?.0)
    }

    /// 在单个事务内以 `chains` 全量替换可解析的链路；任一步失败回滚，旧数据保持不变。
    ///
    /// 当前版本无法解析的既有行（由更新版本写入或内容损坏）原样保留：
    /// 写入路径不会删除 / 改写它们（P5-005 兼容层）。
    pub fn replace_chain_configs(&self, chains: &[ChainConfig]) -> DbResult<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let preserved: Vec<RawChainRow> = query_raw_rows(&tx, SELECT_CHAINS_SQL)?
            .into_iter()
            .filter(|row| !is_supported_definition(&row.3))
            .collect();
        tx.execute("DELETE FROM chain_configs", [])?;
        for chain in chains {
            let config_json = serde_json::to_string(&chain.definition).map_err(|err| {
                DatabaseError::InvalidInput(format!("序列化链路定义失败：{err}"))
            })?;
            tx.execute(
                INSERT_CHAIN_SQL,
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
        for (id, name, enabled, config_json, created_at, updated_at) in preserved {
            tx.execute(
                INSERT_CHAIN_SQL,
                params![id, name, enabled, config_json, created_at, updated_at],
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

    #[test]
    fn newer_version_rows_are_skipped_reported_and_preserved_on_replace() {
        let dir = unique_temp_dir("chain-newer");
        let db = Database::open(&dir).expect("open db");
        db.replace_chain_configs(&[chain("c-1", "可用链路", true, &["n1"], "n2")])
            .expect("seed usable");
        // 更高版本写入的行：带未知字段（严格解析失败）与同字段但 version=2（版本校验拒绝）
        let raw_with_field = r#"{"version":2,"hops":["secret-node-a"],"exitNode":"secret-node-b","fallback":true}"#;
        let raw_same_fields = r#"{"version":2,"hops":["n1"],"exitNode":"n2"}"#;
        db.lock()
            .execute(
                "INSERT INTO chain_configs (id, name, enabled, config_json, created_at, updated_at) \
                 VALUES ('c-2', '新版本链路', 1, ?1, 3, 4)",
                params![raw_with_field],
            )
            .expect("insert newer with field");
        db.lock()
            .execute(
                "INSERT INTO chain_configs (id, name, enabled, config_json, created_at, updated_at) \
                 VALUES ('c-3', '新版本链路2', 0, ?1, 5, 6)",
                params![raw_same_fields],
            )
            .expect("insert newer same fields");

        let (usable, unsupported) = db.list_chain_configs_with_unsupported().expect("list");
        assert_eq!(usable, vec![chain("c-1", "可用链路", true, &["n1"], "n2")]);
        assert_eq!(unsupported.len(), 2);
        assert_eq!(unsupported[0].id, "c-2");
        assert_eq!(unsupported[0].name, "新版本链路");
        assert_eq!(unsupported[0].version, Some(2));
        assert!(unsupported[0].reason.contains("更新版本"), "{}", unsupported[0].reason);
        assert!(unsupported[0].reason.contains("版本 2"), "{}", unsupported[0].reason);
        assert!(
            !unsupported[0].reason.contains("secret-node") && !unsupported[0].reason.contains("fallback"),
            "原因说明不得回显原始 JSON：{}",
            unsupported[0].reason
        );
        assert_eq!(unsupported[1].id, "c-3");
        assert_eq!(unsupported[1].version, Some(2));

        // 普通列表：跳过更高版本行而不报错
        assert_eq!(
            db.list_chain_configs().expect("usable only"),
            vec![chain("c-1", "可用链路", true, &["n1"], "n2")]
        );

        // 整表替换：只替换可解析行，更高版本行原样保留（不删除、不改写）
        db.replace_chain_configs(&[chain("c-1", "改名链路", false, &["n1"], "n3")])
            .expect("replace usable");
        let (usable, unsupported) = db
            .list_chain_configs_with_unsupported()
            .expect("list after replace");
        assert_eq!(usable, vec![chain("c-1", "改名链路", false, &["n1"], "n3")]);
        assert_eq!(unsupported.len(), 2);
        let stored_2: String = db
            .lock()
            .query_row(
                "SELECT config_json FROM chain_configs WHERE id = 'c-2'",
                [],
                |row| row.get(0),
            )
            .expect("read preserved c-2");
        let stored_3: String = db
            .lock()
            .query_row(
                "SELECT config_json FROM chain_configs WHERE id = 'c-3'",
                [],
                |row| row.get(0),
            )
            .expect("read preserved c-3");
        assert_eq!(stored_2, raw_with_field);
        assert_eq!(stored_3, raw_same_fields);

        // 清空全部可解析链路时，更高版本行仍然保留
        db.replace_chain_configs(&[]).expect("clear usable");
        assert!(db.list_chain_configs().expect("usable empty").is_empty());
        assert_eq!(db.list_chain_configs_with_unsupported().expect("list").1.len(), 2);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
