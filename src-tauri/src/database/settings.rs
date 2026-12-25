//! `app_settings` 键值仓储（P3-005 起用于基础设置持久化）。
//!
//! 约定：`value_json` 保存调用方序列化后的 JSON 文本；读写仅使用参数绑定，
//! 单条 UPSERT 语句本身原子执行。

use rusqlite::{params, params_from_iter, OptionalExtension};

use crate::core::time::now_ms;

use super::{Database, DbResult};

/// `app_settings` 中一条设置项（白名单读取使用，P3-007）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingRow {
    pub key: String,
    pub value_json: String,
    pub updated_at_ms: u64,
}

/// 读取设置项 JSON 文本；不存在返回 `None`。
pub fn get_setting(db: &Database, key: &str) -> DbResult<Option<String>> {
    let conn = db.lock();
    conn.query_row(
        "SELECT value_json FROM app_settings WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .map_err(Into::into)
}

/// 写入或覆盖设置项 JSON 文本（`INSERT ... ON CONFLICT DO UPDATE` 单语句原子提交）。
pub fn set_setting(db: &Database, key: &str, value_json: &str) -> DbResult<()> {
    let conn = db.lock();
    let updated_at = i64::try_from(now_ms()).unwrap_or(i64::MAX);
    conn.execute(
        "INSERT INTO app_settings (key, value_json, updated_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET
             value_json = excluded.value_json,
             updated_at = excluded.updated_at",
        params![key, value_json, updated_at],
    )
    .map_err(super::DatabaseError::from)?;
    Ok(())
}

/// 按白名单键读取设置项（仅返回存在的键，按 key 升序；空列表直接返回空）。
pub fn list_settings_by_keys(db: &Database, keys: &[&str]) -> DbResult<Vec<SettingRow>> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = (1..=keys.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT key, value_json, updated_at FROM app_settings WHERE key IN ({placeholders}) ORDER BY key ASC"
    );
    let conn = db.lock();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(keys.iter()), |row| {
        let updated_at: i64 = row.get(2)?;
        Ok(SettingRow {
            key: row.get(0)?,
            value_json: row.get(1)?,
            updated_at_ms: u64::try_from(updated_at).unwrap_or(0),
        })
    })?;
    let mut result = Vec::new();
    for row in rows {
        result.push(row?);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_round_trips_and_upserts() {
        let dir = super::super::unique_temp_dir("settings");
        let db = Database::open(&dir).expect("open db");

        assert!(get_setting(&db, "basic_settings").expect("get missing").is_none());

        set_setting(&db, "basic_settings", r#"{"closeBehavior":"exit"}"#).expect("insert");
        assert_eq!(
            get_setting(&db, "basic_settings").expect("get inserted").as_deref(),
            Some(r#"{"closeBehavior":"exit"}"#)
        );

        set_setting(&db, "basic_settings", r#"{"closeBehavior":"minimize"}"#)
            .expect("update");
        assert_eq!(
            get_setting(&db, "basic_settings").expect("get updated").as_deref(),
            Some(r#"{"closeBehavior":"minimize"}"#)
        );

        // 其他键互不影响
        set_setting(&db, "other_key", "{}").expect("insert other");
        assert_eq!(
            get_setting(&db, "other_key").expect("get other").as_deref(),
            Some("{}")
        );
        assert_eq!(
            get_setting(&db, "basic_settings").expect("get basic").as_deref(),
            Some(r#"{"closeBehavior":"minimize"}"#)
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_settings_by_keys_only_returns_requested_existing_keys() {
        let dir = super::super::unique_temp_dir("settings-list");
        let db = Database::open(&dir).expect("open db");
        set_setting(&db, "basic_settings", r#"{"closeBehavior":"exit"}"#).expect("insert basic");
        set_setting(&db, "secret_other", r#"{"token":"hidden"}"#).expect("insert other");

        let rows = list_settings_by_keys(&db, &["basic_settings"]).expect("list one");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key, "basic_settings");
        assert_eq!(rows[0].value_json, r#"{"closeBehavior":"exit"}"#);
        assert!(rows[0].updated_at_ms > 0);

        let rows = list_settings_by_keys(&db, &["basic_settings", "missing_key", "secret_other"])
            .expect("list multiple");
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, vec!["basic_settings", "secret_other"], "按 key 升序且忽略缺失键");

        assert!(list_settings_by_keys(&db, &["missing_key"]).expect("missing").is_empty());
        assert!(list_settings_by_keys(&db, &[]).expect("empty keys").is_empty());

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
