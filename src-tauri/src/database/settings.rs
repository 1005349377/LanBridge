//! `app_settings` 键值仓储（P3-005 起用于基础设置持久化）。
//!
//! 约定：`value_json` 保存调用方序列化后的 JSON 文本；读写仅使用参数绑定，
//! 单条 UPSERT 语句本身原子执行。

use rusqlite::{params, OptionalExtension};

use crate::core::time::now_ms;

use super::{Database, DbResult};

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
}
