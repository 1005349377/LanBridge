//! 配置恢复 / 重置的数据层事务（P3-007-B）。
//!
//! - [`Database::apply_config_state`]：单事务内全量替换配置（`profiles` / `routing_rules` /
//!   `process_rules`）并按白名单写入 / 删除 `app_settings`；任一步失败回滚整个事务，旧数据保持不变；
//! - [`Database::clear_data_for_reset`]：单事务清空配置表（保留 `schema_migrations`；
//!   `all` 重置时同时清空 `traffic_stats`）；
//! - 所有 SQL 使用参数绑定，错误消息不包含绑定值。

use rusqlite::params;

use crate::models::process::ProcessRule;
use crate::models::profile::ProfileRecord;
use crate::models::rule::RoutingRule;

use super::process_rules::insert_process_rules;
use super::rules::insert_routing_rules;
use super::settings::SettingRow;
use super::{Database, DbResult};

/// 恢复 / 回滚时一次性写入的完整配置数据状态。
pub struct ConfigDbState<'a> {
    /// 目标 `profiles` 全量记录（含 `credential_ref` 内部字段；替换后旧记录全部清除）
    pub profiles: &'a [ProfileRecord],
    /// 目标用户路由规则（按切片顺序写入并重排 `sort_order`）
    pub routing: &'a [RoutingRule],
    /// 目标进程规则（按切片顺序写入并重排 `sort_order`）
    pub process: &'a [ProcessRule],
    /// 需要写入 / 覆盖的白名单设置项
    pub settings_upserts: &'a [SettingRow],
    /// 需要删除的白名单设置键
    pub settings_deletes: &'a [String],
}

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

impl Database {
    /// 在单个事务内以 `state` 全量替换配置数据：清空 `profiles` / `routing_rules` / `process_rules`
    /// 后按顺序写入，并应用 `app_settings` 的 UPSERT 与 DELETE。
    ///
    /// 任一步失败（如多个启用配置违反唯一索引）回滚整个事务，旧数据保持不变。
    pub fn apply_config_state(&self, state: &ConfigDbState<'_>) -> DbResult<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM profiles", [])?;
        tx.execute("DELETE FROM routing_rules", [])?;
        tx.execute("DELETE FROM process_rules", [])?;

        for profile in state.profiles {
            tx.execute(
                "INSERT INTO profiles (id, name, source_type, source_url, credential_ref, file_path, \
                 enabled, auto_update_interval, last_updated_at, last_error, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    profile.id,
                    profile.name,
                    profile.source_type.as_str(),
                    profile.source_url,
                    profile.credential_ref,
                    profile.file_path,
                    profile.enabled,
                    to_i64(profile.auto_update_interval),
                    profile.last_updated_at.map(to_i64),
                    profile.last_error,
                    to_i64(profile.created_at),
                    to_i64(profile.updated_at),
                ],
            )?;
        }

        insert_routing_rules(&tx, state.routing)?;
        insert_process_rules(&tx, state.process)?;

        for key in state.settings_deletes {
            tx.execute("DELETE FROM app_settings WHERE key = ?1", params![key])?;
        }
        for row in state.settings_upserts {
            tx.execute(
                "INSERT INTO app_settings (key, value_json, updated_at) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(key) DO UPDATE SET \
                     value_json = excluded.value_json, updated_at = excluded.updated_at",
                params![row.key, row.value_json, to_i64(row.updated_at_ms)],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    /// 单事务清空配置数据表（`profiles` / `routing_rules` / `process_rules` /
    /// `chain_configs` / `app_settings`）；`include_traffic = true`（`all` 范围）时同时清空
    /// `traffic_stats` 流量汇总，`false`（`config` 范围）时保留流量统计。
    ///
    /// `schema_migrations` 保留，数据库结构与版本号不变。
    pub fn clear_data_for_reset(&self, include_traffic: bool) -> DbResult<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM profiles", [])?;
        tx.execute("DELETE FROM routing_rules", [])?;
        tx.execute("DELETE FROM process_rules", [])?;
        tx.execute("DELETE FROM chain_configs", [])?;
        tx.execute("DELETE FROM app_settings", [])?;
        if include_traffic {
            tx.execute("DELETE FROM traffic_stats", [])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;
    use crate::models::profile::ProfileSourceType;
    use crate::models::rule::RuleType;

    fn profile(id: &str, enabled: bool, credential_ref: Option<&str>) -> ProfileRecord {
        ProfileRecord {
            id: id.to_string(),
            name: format!("配置 {id}"),
            source_type: ProfileSourceType::Remote,
            source_url: Some("https://sub.example.com/api?token=***".to_string()),
            credential_ref: credential_ref.map(str::to_string),
            file_path: Some(format!("profiles/{id}/source.yaml")),
            enabled,
            auto_update_interval: 3600,
            last_updated_at: Some(10),
            last_error: None,
            created_at: 1,
            updated_at: 2,
        }
    }

    fn routing(id: &str, kind: RuleType, payload: &str, policy: &str) -> RoutingRule {
        RoutingRule {
            id: id.to_string(),
            rule_type: kind,
            payload: payload.to_string(),
            policy: policy.to_string(),
            enabled: true,
            no_resolve: false,
            sort_order: 0,
            created_at: 1,
            updated_at: 2,
        }
    }

    fn process(id: &str, name: &str, policy: &str) -> ProcessRule {
        ProcessRule {
            id: id.to_string(),
            rule_type: RuleType::ProcessName,
            process_name: name.to_string(),
            process_path: String::new(),
            policy: policy.to_string(),
            enabled: true,
            sort_order: 0,
            created_at: 1,
            updated_at: 2,
        }
    }

    #[test]
    fn apply_config_state_replaces_tables_and_settings_atomically() {
        let dir = unique_temp_dir("apply-state");
        let db = Database::open(&dir).expect("open db");
        crate::database::settings::set_setting(&db, "basic_settings", r#"{"closeBehavior":"exit"}"#)
            .expect("seed basic");
        crate::database::settings::set_setting(&db, "secret_other", "keep")
            .expect("seed other");

        let profiles = vec![profile("p-new", true, Some("sub-ref"))];
        let routing = vec![
            routing("r-1", RuleType::DomainSuffix, "example.com", "Proxy"),
            RoutingRule {
                sort_order: 1,
                ..routing("r-2", RuleType::Match, "", "DIRECT")
            },
        ];
        let process = vec![process("proc-1", "chrome.exe", "Proxy")];
        let upserts = vec![SettingRow {
            key: "basic_settings".to_string(),
            value_json: r#"{"closeBehavior":"minimize_to_tray"}"#.to_string(),
            updated_at_ms: 99,
        }];
        let deletes = vec!["missing_key".to_string()];

        db.apply_config_state(&ConfigDbState {
            profiles: &profiles,
            routing: &routing,
            process: &process,
            settings_upserts: &upserts,
            settings_deletes: &deletes,
        })
        .expect("apply state");

        assert_eq!(db.list_profiles().expect("profiles"), profiles);
        assert_eq!(db.list_routing_rules().expect("routing"), routing);
        assert_eq!(db.list_process_rules().expect("process"), process);
        assert_eq!(
            crate::database::settings::get_setting(&db, "basic_settings").unwrap(),
            Some(r#"{"closeBehavior":"minimize_to_tray"}"#.to_string())
        );
        // 非白名单键不受影响
        assert_eq!(
            crate::database::settings::get_setting(&db, "secret_other").unwrap(),
            Some("keep".to_string())
        );

        // 约束失败（两个启用配置）回滚整个事务，旧数据保持不变
        let bad_profiles = vec![
            profile("p-a", true, None),
            profile("p-b", true, None),
        ];
        let empty: Vec<SettingRow> = Vec::new();
        let no_deletes: Vec<String> = Vec::new();
        let err = db
            .apply_config_state(&ConfigDbState {
                profiles: &bad_profiles,
                routing: &routing,
                process: &process,
                settings_upserts: &empty,
                settings_deletes: &no_deletes,
            })
            .expect_err("two enabled profiles must fail");
        assert!(
            matches!(err, crate::database::DatabaseError::Constraint(_)),
            "unexpected error: {err}"
        );
        assert_eq!(db.list_profiles().expect("profiles after rollback"), profiles);
        assert_eq!(db.list_routing_rules().expect("routing after rollback"), routing);
        assert_eq!(db.list_process_rules().expect("process after rollback"), process);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_config_data_empties_tables_and_keeps_other_keys() {
        let dir = unique_temp_dir("clear-config");
        let db = Database::open(&dir).expect("open db");
        crate::database::settings::set_setting(&db, "basic_settings", r#"{"closeBehavior":"minimize"}"#)
            .expect("seed basic");
        let profiles = vec![profile("p-1", true, None)];
        let routing = vec![routing("r-1", RuleType::Match, "", "DIRECT")];
        let process = vec![process("proc-1", "node.exe", "DIRECT")];
        let upserts = vec![SettingRow {
            key: "basic_settings".to_string(),
            value_json: r#"{"closeBehavior":"minimize"}"#.to_string(),
            updated_at_ms: 1,
        }];
        let deletes: Vec<String> = Vec::new();
        db.apply_config_state(&ConfigDbState {
            profiles: &profiles,
            routing: &routing,
            process: &process,
            settings_upserts: &upserts,
            settings_deletes: &deletes,
        })
        .expect("seed state");

        db.clear_data_for_reset(true).expect("clear");
        assert!(db.list_profiles().unwrap().is_empty());
        assert!(db.list_routing_rules().unwrap().is_empty());
        assert!(db.list_process_rules().unwrap().is_empty());
        assert_eq!(
            crate::database::settings::list_settings_by_keys(&db, &["basic_settings"]).unwrap(),
            Vec::new()
        );
        assert_eq!(
            db.schema_version().expect("schema version"),
            crate::database::migrations::MIGRATIONS.len() as i64
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
