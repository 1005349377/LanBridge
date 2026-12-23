//! `profiles` 表仓储：配置元数据的增删改查与启用事务。
//!
//! 语义约定：
//! - `id` 为 UUID v4 文本，所有时间戳为 Unix 毫秒；
//! - 全表任意时刻最多 1 个启用配置：由事务内「先停用其余行，再启用目标」与部分唯一索引双重保证；
//! - `name` 去首尾空白后非空，长度不超过 [`MAX_PROFILE_NAME_CHARS`] 个字符；
//! - `delete_profile` 返回 `file_path`，由调用方（P2-002）负责清理磁盘文件；
//! - `credential_ref` 仅在内部记录中保留，不进入 IPC 摘要。

use std::convert::TryFrom;

use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::core::time::now_ms;
use crate::models::profile::{ProfileRecord, ProfileSourceType};

use super::{Database, DatabaseError, DbResult};

/// 配置名称最大字符数（去首尾空白后）。
pub const MAX_PROFILE_NAME_CHARS: usize = 120;

const PROFILE_COLUMNS: &str = "id, name, source_type, source_url, credential_ref, file_path, \
     enabled, auto_update_interval, last_updated_at, last_error, created_at, updated_at";

/// 新建配置的输入；`id`、时间戳与初始启用状态由仓储生成。
/// P2-002 导入 / 合并流程调用。
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct NewProfile {
    pub name: String,
    pub source_type: ProfileSourceType,
    /// 可展示的脱敏订阅 URL（P2-002 传入脱敏后的值）
    pub source_url: Option<String>,
    /// DPAPI 密文引用名（P2-002 内部使用）
    pub credential_ref: Option<String>,
    /// 相对应用数据目录的源文件路径
    pub file_path: Option<String>,
    /// 自动更新间隔（秒；0 = 关闭）
    pub auto_update_interval: u64,
}

#[allow(dead_code)]
impl NewProfile {
    pub fn new(name: impl Into<String>, source_type: ProfileSourceType) -> Self {
        Self {
            name: name.into(),
            source_type,
            source_url: None,
            credential_ref: None,
            file_path: None,
            auto_update_interval: 0,
        }
    }
}

/// 校验并规范化配置名称：去首尾空白，拒绝空名与超长名称。
pub fn normalize_profile_name(raw: &str) -> DbResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DatabaseError::InvalidInput("配置名称不能为空".to_string()));
    }
    if trimmed.chars().count() > MAX_PROFILE_NAME_CHARS {
        return Err(DatabaseError::InvalidInput(format!(
            "配置名称不能超过 {MAX_PROFILE_NAME_CHARS} 个字符"
        )));
    }
    Ok(trimmed.to_string())
}

fn row_to_record(row: &Row<'_>) -> rusqlite::Result<ProfileRecord> {
    let source_type_raw: String = row.get(2)?;
    let source_type = ProfileSourceType::from_db_str(&source_type_raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            2,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("未知的配置来源类型：{source_type_raw}"),
            )),
        )
    })?;
    let auto_update_interval: i64 = row.get(7)?;
    let last_updated_at: Option<i64> = row.get(8)?;
    let created_at: i64 = row.get(10)?;
    let updated_at: i64 = row.get(11)?;

    Ok(ProfileRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        source_type,
        source_url: row.get(3)?,
        credential_ref: row.get(4)?,
        file_path: row.get(5)?,
        enabled: row.get(6)?,
        auto_update_interval: auto_update_interval.max(0) as u64,
        last_updated_at: last_updated_at.map(|value| value.max(0) as u64),
        last_error: row.get(9)?,
        created_at: created_at.max(0) as u64,
        updated_at: updated_at.max(0) as u64,
    })
}

impl Database {
    /// 新增配置（初始为停用状态），返回完整内部记录。
    /// P2-002 导入流程调用，当前任务先提供并测试。
    #[allow(dead_code)]
    pub fn insert_profile(&self, new: &NewProfile) -> DbResult<ProfileRecord> {
        let name = normalize_profile_name(&new.name)?;
        let auto_update_interval = i64::try_from(new.auto_update_interval)
            .map_err(|_| DatabaseError::InvalidInput("自动更新间隔超出范围".to_string()))?;
        let id = Uuid::new_v4().to_string();
        let now = now_ms() as i64;

        {
            let conn = self.lock();
            conn.execute(
                "INSERT INTO profiles (id, name, source_type, source_url, credential_ref, file_path, \
                 enabled, auto_update_interval, last_updated_at, last_error, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, NULL, NULL, ?8, ?8)",
                params![
                    id,
                    name,
                    new.source_type.as_str(),
                    new.source_url.as_deref(),
                    new.credential_ref.as_deref(),
                    new.file_path.as_deref(),
                    auto_update_interval,
                    now,
                ],
            )?;
        }

        self.get_profile(&id)?
            .ok_or_else(|| DatabaseError::NotFound(id.clone()))
    }

    /// 按 id 获取配置记录；不存在时返回 `None`。
    pub fn get_profile(&self, id: &str) -> DbResult<Option<ProfileRecord>> {
        let conn = self.lock();
        let sql = format!("SELECT {PROFILE_COLUMNS} FROM profiles WHERE id = ?1");
        let record = conn
            .query_row(&sql, params![id], row_to_record)
            .optional()?;
        Ok(record)
    }

    /// 列出全部配置，按创建时间升序（同一毫秒内按插入顺序）。
    pub fn list_profiles(&self) -> DbResult<Vec<ProfileRecord>> {
        let conn = self.lock();
        let sql = format!("SELECT {PROFILE_COLUMNS} FROM profiles ORDER BY created_at ASC, rowid ASC");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_record)?;
        let mut records = Vec::new();
        for row in rows {
            records.push(row?);
        }
        Ok(records)
    }

    /// 重命名配置（名称按 [`normalize_profile_name`] 校验与规范化）。
    pub fn rename_profile(&self, id: &str, name: &str) -> DbResult<ProfileRecord> {
        let name = normalize_profile_name(name)?;
        let now = now_ms() as i64;
        {
            let conn = self.lock();
            let changed = conn.execute(
                "UPDATE profiles SET name = ?1, updated_at = ?2 WHERE id = ?3",
                params![name, now, id],
            )?;
            if changed == 0 {
                return Err(DatabaseError::NotFound(id.to_string()));
            }
        }
        self.get_profile(id)?
            .ok_or_else(|| DatabaseError::NotFound(id.to_string()))
    }

    /// 删除配置并返回其源文件路径（可为空），供调用方清理磁盘文件；不存在时报错。
    pub fn delete_profile(&self, id: &str) -> DbResult<Option<String>> {
        let conn = self.lock();
        let existing: Option<Option<String>> = conn
            .query_row(
                "SELECT file_path FROM profiles WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        let file_path = existing.ok_or_else(|| DatabaseError::NotFound(id.to_string()))?;
        conn.execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
        Ok(file_path)
    }

    /// 启用 / 停用配置。
    ///
    /// 启用：在事务内先停用其余已启用行，再启用目标，保证全表最多 1 个启用配置；
    /// 停用：仅当目标当前启用时置为停用。目标不存在时报错且事务回滚。
    pub fn set_profile_enabled(&self, id: &str, enabled: bool) -> DbResult<ProfileRecord> {
        let now = now_ms() as i64;
        {
            let mut conn = self.lock();
            let tx = conn.transaction()?;

            let exists: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM profiles WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()?;
            if exists.is_none() {
                return Err(DatabaseError::NotFound(id.to_string()));
            }

            if enabled {
                tx.execute(
                    "UPDATE profiles SET enabled = 0, updated_at = ?1 WHERE enabled = 1 AND id <> ?2",
                    params![now, id],
                )?;
                tx.execute(
                    "UPDATE profiles SET enabled = 1, updated_at = ?1 WHERE id = ?2",
                    params![now, id],
                )?;
            } else {
                tx.execute(
                    "UPDATE profiles SET enabled = 0, updated_at = ?1 WHERE enabled = 1 AND id = ?2",
                    params![now, id],
                )?;
            }

            tx.commit()?;
        }

        self.get_profile(id)?
            .ok_or_else(|| DatabaseError::NotFound(id.to_string()))
    }

    /// 更新配置的来源状态：上次成功更新时间与上次失败原因（`None` 表示清空对应列）。
    ///
    /// P2-002 订阅导入 / 更新流程调用，当前任务先提供并测试。
    #[allow(dead_code)]
    pub fn update_profile_source_state(
        &self,
        id: &str,
        last_updated_at_ms: Option<u64>,
        last_error: Option<&str>,
    ) -> DbResult<()> {
        let last_updated_at = last_updated_at_ms
            .map(|value| {
                i64::try_from(value)
                    .map_err(|_| DatabaseError::InvalidInput("更新时间超出范围".to_string()))
            })
            .transpose()?;

        let conn = self.lock();
        let changed = conn.execute(
            "UPDATE profiles SET last_updated_at = ?1, last_error = ?2, updated_at = ?3 WHERE id = ?4",
            params![last_updated_at, last_error, now_ms() as i64, id],
        )?;
        if changed == 0 {
            return Err(DatabaseError::NotFound(id.to_string()));
        }
        Ok(())
    }

    /// 更新配置的源文件相对路径（`None` 表示清空）。
    ///
    /// P2-002 导入流程调用，当前任务先提供并测试。
    #[allow(dead_code)]
    pub fn update_profile_file_path(&self, id: &str, file_path: Option<&str>) -> DbResult<()> {
        let conn = self.lock();
        let changed = conn.execute(
            "UPDATE profiles SET file_path = ?1, updated_at = ?2 WHERE id = ?3",
            params![file_path, now_ms() as i64, id],
        )?;
        if changed == 0 {
            return Err(DatabaseError::NotFound(id.to_string()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;
    use crate::models::profile::ProfileSummary;

    struct TempDb {
        dir: std::path::PathBuf,
        db: Database,
    }

    impl TempDb {
        fn new(tag: &str) -> Self {
            let dir = unique_temp_dir(tag);
            let db = Database::open(&dir).expect("open temp database");
            Self { dir, db }
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn sample_new(name: &str) -> NewProfile {
        NewProfile {
            name: name.to_string(),
            source_type: ProfileSourceType::Remote,
            source_url: Some("https://example.com/sub?token=***".to_string()),
            credential_ref: Some("dpapi:profiles/cred-1".to_string()),
            file_path: Some("profiles/cred-1/source.yaml".to_string()),
            auto_update_interval: 3600,
        }
    }

    #[test]
    fn inserts_and_reads_profile_round_trip() {
        let temp = TempDb::new("roundtrip");
        let inserted = temp
            .db
            .insert_profile(&sample_new("  我的订阅  "))
            .expect("insert profile");

        assert!(Uuid::parse_str(&inserted.id).is_ok(), "id 应为 UUID 文本");
        assert_eq!(inserted.name, "我的订阅", "名称应去除首尾空白");
        assert_eq!(inserted.source_type, ProfileSourceType::Remote);
        assert_eq!(
            inserted.source_url.as_deref(),
            Some("https://example.com/sub?token=***")
        );
        assert_eq!(inserted.credential_ref.as_deref(), Some("dpapi:profiles/cred-1"));
        assert_eq!(
            inserted.file_path.as_deref(),
            Some("profiles/cred-1/source.yaml")
        );
        assert!(!inserted.enabled, "新建配置默认停用");
        assert_eq!(inserted.auto_update_interval, 3600);
        assert_eq!(inserted.last_updated_at, None);
        assert_eq!(inserted.last_error, None);
        assert!(inserted.created_at > 0);
        assert_eq!(inserted.created_at, inserted.updated_at);

        let fetched = temp
            .db
            .get_profile(&inserted.id)
            .expect("get profile")
            .expect("profile exists");
        assert_eq!(fetched, inserted);
        assert!(temp.db.get_profile("missing-id").expect("get missing").is_none());
    }

    #[test]
    fn supports_all_source_types() {
        let temp = TempDb::new("source-types");
        for (name, source_type) in [
            ("本地", ProfileSourceType::Local),
            ("远程", ProfileSourceType::Remote),
            ("合并", ProfileSourceType::Merge),
        ] {
            let record = temp
                .db
                .insert_profile(&NewProfile::new(name, source_type))
                .expect("insert profile");
            assert_eq!(record.source_type, source_type);
            let fetched = temp
                .db
                .get_profile(&record.id)
                .expect("get profile")
                .expect("profile exists");
            assert_eq!(fetched.source_type, source_type);
        }
    }

    #[test]
    fn lists_profiles_in_creation_order() {
        let temp = TempDb::new("list-order");
        let first = temp.db.insert_profile(&NewProfile::new("A", ProfileSourceType::Local)).unwrap();
        let second = temp.db.insert_profile(&NewProfile::new("B", ProfileSourceType::Local)).unwrap();
        let third = temp.db.insert_profile(&NewProfile::new("C", ProfileSourceType::Remote)).unwrap();

        let ids: Vec<String> = temp
            .db
            .list_profiles()
            .expect("list profiles")
            .into_iter()
            .map(|record| record.id)
            .collect();
        assert_eq!(ids, vec![first.id, second.id, third.id]);
    }

    #[test]
    fn rename_validates_name_and_updates_record() {
        let temp = TempDb::new("rename");
        let record = temp
            .db
            .insert_profile(&NewProfile::new("旧名称", ProfileSourceType::Local))
            .unwrap();

        let renamed = temp.db.rename_profile(&record.id, "  新名称  ").expect("rename");
        assert_eq!(renamed.name, "新名称");
        assert_eq!(renamed.updated_at, record.updated_at.max(renamed.updated_at));

        let stored = temp.db.get_profile(&record.id).unwrap().unwrap();
        assert_eq!(stored.name, "新名称");

        assert!(matches!(
            temp.db.rename_profile(&record.id, "   "),
            Err(DatabaseError::InvalidInput(_))
        ));
        let too_long = "字".repeat(MAX_PROFILE_NAME_CHARS + 1);
        assert!(matches!(
            temp.db.rename_profile(&record.id, &too_long),
            Err(DatabaseError::InvalidInput(_))
        ));
        let exactly_max = "字".repeat(MAX_PROFILE_NAME_CHARS);
        assert!(temp.db.rename_profile(&record.id, &exactly_max).is_ok());

        assert!(matches!(
            temp.db.rename_profile("missing-id", "名称"),
            Err(DatabaseError::NotFound(_))
        ));
    }

    #[test]
    fn insert_rejects_empty_and_overlong_names() {
        let temp = TempDb::new("name-validation");
        for invalid in ["", "   ", "\t\n"] {
            assert!(matches!(
                temp.db.insert_profile(&NewProfile::new(invalid, ProfileSourceType::Local)),
                Err(DatabaseError::InvalidInput(_))
            ));
        }
        let too_long = "a".repeat(MAX_PROFILE_NAME_CHARS + 1);
        assert!(matches!(
            temp.db.insert_profile(&NewProfile::new(too_long, ProfileSourceType::Local)),
            Err(DatabaseError::InvalidInput(_))
        ));
        assert!(temp.db.list_profiles().expect("list").is_empty());
    }

    #[test]
    fn delete_returns_file_path_and_rejects_missing() {
        let temp = TempDb::new("delete");
        let with_file = temp.db.insert_profile(&sample_new("带文件")).unwrap();
        let without_file = temp
            .db
            .insert_profile(&NewProfile::new("无文件", ProfileSourceType::Local))
            .unwrap();

        assert_eq!(
            temp.db.delete_profile(&with_file.id).expect("delete"),
            Some("profiles/cred-1/source.yaml".to_string())
        );
        assert!(temp.db.get_profile(&with_file.id).unwrap().is_none());

        assert_eq!(temp.db.delete_profile(&without_file.id).expect("delete"), None);
        assert!(temp.db.list_profiles().unwrap().is_empty());

        assert!(matches!(
            temp.db.delete_profile(&with_file.id),
            Err(DatabaseError::NotFound(_))
        ));
    }

    #[test]
    fn enabling_keeps_at_most_one_profile_enabled() {
        let temp = TempDb::new("enable");
        let a = temp.db.insert_profile(&NewProfile::new("A", ProfileSourceType::Local)).unwrap();
        let b = temp.db.insert_profile(&NewProfile::new("B", ProfileSourceType::Local)).unwrap();
        let c = temp.db.insert_profile(&NewProfile::new("C", ProfileSourceType::Remote)).unwrap();

        let enabled_a = temp.db.set_profile_enabled(&a.id, true).expect("enable A");
        assert!(enabled_a.enabled);

        let enabled_b = temp.db.set_profile_enabled(&b.id, true).expect("enable B");
        assert!(enabled_b.enabled);

        let records = temp.db.list_profiles().unwrap();
        let enabled_ids: Vec<&str> = records
            .iter()
            .filter(|record| record.enabled)
            .map(|record| record.id.as_str())
            .collect();
        assert_eq!(enabled_ids, vec![b.id.as_str()]);
        assert!(!records.iter().find(|record| record.id == a.id).unwrap().enabled);

        // 重复启用同一配置保持幂等
        let enabled_b_again = temp.db.set_profile_enabled(&b.id, true).expect("enable B again");
        assert!(enabled_b_again.enabled);
        assert_eq!(
            temp.db.list_profiles().unwrap().iter().filter(|r| r.enabled).count(),
            1
        );

        // 切换到 C
        temp.db.set_profile_enabled(&c.id, true).expect("enable C");
        let records = temp.db.list_profiles().unwrap();
        assert!(records.iter().find(|r| r.id == c.id).unwrap().enabled);
        assert!(!records.iter().find(|r| r.id == b.id).unwrap().enabled);

        // 停用后没有启用配置
        let disabled_c = temp.db.set_profile_enabled(&c.id, false).expect("disable C");
        assert!(!disabled_c.enabled);
        assert_eq!(
            temp.db.list_profiles().unwrap().iter().filter(|r| r.enabled).count(),
            0
        );

        // 停用未启用配置为幂等空操作
        assert!(!temp.db.set_profile_enabled(&a.id, false).expect("disable A").enabled);
    }

    #[test]
    fn enabling_missing_profile_fails_and_keeps_state() {
        let temp = TempDb::new("enable-missing");
        let a = temp.db.insert_profile(&NewProfile::new("A", ProfileSourceType::Local)).unwrap();
        temp.db.set_profile_enabled(&a.id, true).expect("enable A");

        assert!(matches!(
            temp.db.set_profile_enabled("missing-id", true),
            Err(DatabaseError::NotFound(_))
        ));
        // 失败事务不影响已有启用状态
        let records = temp.db.list_profiles().unwrap();
        assert!(records.iter().find(|r| r.id == a.id).unwrap().enabled);

        assert!(matches!(
            temp.db.set_profile_enabled("missing-id", false),
            Err(DatabaseError::NotFound(_))
        ));
    }

    #[test]
    fn unique_index_rejects_two_enabled_rows_even_with_raw_sql() {
        let temp = TempDb::new("unique-index");
        let a = temp.db.insert_profile(&NewProfile::new("A", ProfileSourceType::Local)).unwrap();
        let b = temp.db.insert_profile(&NewProfile::new("B", ProfileSourceType::Local)).unwrap();

        let result = temp.db.lock().execute(
            "UPDATE profiles SET enabled = 1 WHERE id IN (?1, ?2)",
            params![a.id, b.id],
        );
        assert!(matches!(result, Err(rusqlite::Error::SqliteFailure(_, _))));
        assert_eq!(
            temp.db.list_profiles().unwrap().iter().filter(|r| r.enabled).count(),
            0,
            "违反唯一索引的更新应整体失败"
        );
    }

    #[test]
    fn updates_source_state_and_clears_error() {
        let temp = TempDb::new("source-state");
        let record = temp.db.insert_profile(&sample_new("状态测试")).unwrap();

        temp.db
            .update_profile_source_state(&record.id, Some(1_800_000_000_000), Some("下载超时"))
            .expect("write source state");
        let stored = temp.db.get_profile(&record.id).unwrap().unwrap();
        assert_eq!(stored.last_updated_at, Some(1_800_000_000_000));
        assert_eq!(stored.last_error.as_deref(), Some("下载超时"));

        // 后续成功：更新成功时间并清除错误
        temp.db
            .update_profile_source_state(&record.id, Some(1_800_000_123_456), None)
            .expect("clear error");
        let stored = temp.db.get_profile(&record.id).unwrap().unwrap();
        assert_eq!(stored.last_updated_at, Some(1_800_000_123_456));
        assert_eq!(stored.last_error, None);

        assert!(matches!(
            temp.db.update_profile_source_state("missing-id", None, None),
            Err(DatabaseError::NotFound(_))
        ));
    }

    #[test]
    fn updates_file_path() {
        let temp = TempDb::new("file-path");
        let record = temp.db.insert_profile(&sample_new("路径测试")).unwrap();

        temp.db
            .update_profile_file_path(&record.id, Some("profiles/new-id/source.yaml"))
            .expect("update file path");
        let stored = temp.db.get_profile(&record.id).unwrap().unwrap();
        assert_eq!(stored.file_path.as_deref(), Some("profiles/new-id/source.yaml"));

        temp.db.update_profile_file_path(&record.id, None).expect("clear file path");
        let stored = temp.db.get_profile(&record.id).unwrap().unwrap();
        assert_eq!(stored.file_path, None);

        assert!(matches!(
            temp.db.update_profile_file_path("missing-id", Some("x")),
            Err(DatabaseError::NotFound(_))
        ));
    }

    #[test]
    fn summaries_hide_credential_reference_and_use_camel_case() {
        let temp = TempDb::new("summary");
        let record = temp.db.insert_profile(&sample_new("摘要")).unwrap();

        let summaries: Vec<ProfileSummary> = temp
            .db
            .list_profiles()
            .unwrap()
            .iter()
            .map(ProfileSummary::from)
            .collect();
        assert_eq!(summaries.len(), 1);
        let summary = &summaries[0];
        assert!(summary.has_credential);
        assert_eq!(
            summary.source_url.as_deref(),
            Some("https://example.com/sub?token=***")
        );

        let json = serde_json::to_string(summary).expect("serialize summary");
        assert!(!json.contains("dpapi:profiles/cred-1"), "IPC 摘要不得包含凭据引用");
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["hasCredential"], true);
        assert_eq!(value["sourceType"], "remote");
        assert_eq!(value["autoUpdateInterval"], 3600);
        assert_eq!(value["filePath"], "profiles/cred-1/source.yaml");
        assert!(value.get("credentialRef").is_none());
        assert!(value.get("credential_ref").is_none());
    }
}
