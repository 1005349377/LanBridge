//! `routing_rules` 表仓储（P3-001）。
//!
//! 语义约定：
//! - 规则顺序以 `sort_order` 升序表达（0 起始），同值按 `created_at`、`id` 稳定排序；
//! - 写操作统一使用 [`Database::replace_routing_rules`]（单事务全量替换），
//!   由 `rules::service` 在真实 `mihomo -t` 校验通过前后编排一致性；
//! - 数据库约束兜底：`MATCH` 全局最多一条、`MATCH` 的 `payload` 必须为空、
//!   非 `MATCH` 的 `payload` 非空、`no_resolve` 仅允许 IP / GEOIP 类型；
//! - 所有 SQL 使用参数绑定，错误消息不含绑定值。

use std::convert::TryFrom;

use rusqlite::{params, Row};

use crate::models::rule::{RoutingRule, RuleType};

use super::{Database, DbResult};

const RULE_COLUMNS: &str = "id, rule_type, payload, policy, enabled, no_resolve, sort_order, \
     created_at, updated_at";

fn row_to_rule(row: &Row<'_>) -> rusqlite::Result<RoutingRule> {
    let rule_type_raw: String = row.get(1)?;
    let rule_type = RuleType::parse(&rule_type_raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            1,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("未知的规则类型：{rule_type_raw}"),
            )),
        )
    })?;
    let sort_order: i64 = row.get(6)?;
    let created_at: i64 = row.get(7)?;
    let updated_at: i64 = row.get(8)?;
    Ok(RoutingRule {
        id: row.get(0)?,
        rule_type,
        payload: row.get(2)?,
        policy: row.get(3)?,
        enabled: row.get(4)?,
        no_resolve: row.get(5)?,
        sort_order: u32::try_from(sort_order.max(0)).unwrap_or(u32::MAX),
        created_at: created_at.max(0) as u64,
        updated_at: updated_at.max(0) as u64,
    })
}

/// 在给定事务中按切片顺序写入 `routing_rules`（供单表 / 双表事务替换共用；`sort_order` 取切片下标）。
pub(super) fn insert_routing_rules(
    tx: &rusqlite::Transaction<'_>,
    rules: &[RoutingRule],
) -> rusqlite::Result<()> {
    for (index, rule) in rules.iter().enumerate() {
        tx.execute(
            "INSERT INTO routing_rules \
             (id, rule_type, payload, policy, enabled, no_resolve, sort_order, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                rule.id,
                rule.rule_type.as_str(),
                rule.payload,
                rule.policy,
                rule.enabled,
                rule.no_resolve,
                index as i64,
                rule.created_at as i64,
                rule.updated_at as i64,
            ],
        )?;
    }
    Ok(())
}

impl Database {
    /// 按生效顺序列出全部用户规则（`sort_order` 升序；同序按创建时间、id 稳定）。
    pub fn list_routing_rules(&self) -> DbResult<Vec<RoutingRule>> {
        let conn = self.lock();
        let sql = format!(
            "SELECT {RULE_COLUMNS} FROM routing_rules ORDER BY sort_order ASC, created_at ASC, id ASC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_rule)?;
        let mut rules = Vec::new();
        for row in rows {
            rules.push(row?);
        }
        Ok(rules)
    }

    /// 在单个事务内全量替换用户规则（删除旧记录后按切片顺序写入，`sort_order` 以切片下标为准）。
    ///
    /// 任意 INSERT 失败（如第二条 MATCH、非法规则类型）都会回滚整个事务，旧规则保持不变。
    /// 仅测试使用；生产提交统一走 [`Database::replace_rule_tables`] 同时替换两张规则表。
    #[cfg(test)]
    pub fn replace_routing_rules(&self, rules: &[RoutingRule]) -> DbResult<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM routing_rules", [])?;
        insert_routing_rules(&tx, rules)?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;

    fn sample_rule(id: &str, rule_type: RuleType, payload: &str, policy: &str) -> RoutingRule {
        RoutingRule {
            id: id.to_string(),
            rule_type,
            payload: payload.to_string(),
            policy: policy.to_string(),
            enabled: true,
            no_resolve: false,
            sort_order: 0,
            created_at: 1_700_000_000_000,
            updated_at: 1_700_000_000_000,
        }
    }

    #[test]
    fn migration_creates_routing_rules_and_replace_round_trips() {
        let dir = unique_temp_dir("rules-roundtrip");
        let db = Database::open(&dir).expect("open db");

        assert!(db.list_routing_rules().expect("list empty").is_empty());

        let mut rules = vec![
            sample_rule("a", RuleType::DomainSuffix, "example.com", "PROXY"),
            sample_rule("b", RuleType::IpCidr, "192.168.0.0/16", "DIRECT"),
            sample_rule("c", RuleType::Match, "", "REJECT"),
        ];
        rules[1].no_resolve = true;
        rules[1].enabled = false;
        rules[2].sort_order = 99; // 以切片下标重写
        db.replace_routing_rules(&rules).expect("replace rules");

        let loaded = db.list_routing_rules().expect("list rules");
        let mut expected = rules.clone();
        for (index, rule) in expected.iter_mut().enumerate() {
            rule.sort_order = index as u32;
        }
        assert_eq!(loaded, expected, "字段与顺序应完整往返");
        assert_eq!(loaded[0].sort_order, 0);
        assert_eq!(loaded[1].sort_order, 1);
        assert_eq!(loaded[2].sort_order, 2);

        // 再次替换为新列表（旧记录全部清除）
        let replaced = vec![
            sample_rule("d", RuleType::Domain, "example.com", "DIRECT"),
            sample_rule("e", RuleType::Match, "", "PROXY"),
        ];
        db.replace_routing_rules(&replaced).expect("replace again");
        let mut expected_replaced = replaced.clone();
        expected_replaced[1].sort_order = 1;
        assert_eq!(db.list_routing_rules().expect("list again"), expected_replaced);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_match_constraint_rolls_back_whole_transaction() {
        let dir = unique_temp_dir("rules-single-match");
        let db = Database::open(&dir).expect("open db");

        let original = vec![sample_rule("keep", RuleType::Domain, "keep.example", "DIRECT")];
        db.replace_routing_rules(&original).expect("seed rules");

        let invalid = vec![
            sample_rule("m1", RuleType::Match, "", "DIRECT"),
            sample_rule("m2", RuleType::Match, "", "REJECT"),
        ];
        assert!(
            db.replace_routing_rules(&invalid).is_err(),
            "第二条 MATCH 应被唯一索引拒绝"
        );
        assert_eq!(
            db.list_routing_rules().expect("list after failure"),
            original,
            "事务失败后旧规则应完整保留"
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn payload_and_no_resolve_constraints_are_enforced() {
        let dir = unique_temp_dir("rules-check");
        let db = Database::open(&dir).expect("open db");

        // MATCH 的 payload 必须为空
        let bad_match = vec![sample_rule("m", RuleType::Match, "not-empty", "DIRECT")];
        assert!(db.replace_routing_rules(&bad_match).is_err());

        // 非 MATCH 的 payload 不能为空白
        let bad_payload = vec![sample_rule("d", RuleType::Domain, "   ", "DIRECT")];
        assert!(db.replace_routing_rules(&bad_payload).is_err());

        // no_resolve 仅允许 IP-CIDR / IP-CIDR6 / GEOIP
        let mut bad_no_resolve = sample_rule("x", RuleType::Domain, "x.example", "DIRECT");
        bad_no_resolve.no_resolve = true;
        assert!(db.replace_routing_rules(&[bad_no_resolve]).is_err());

        // 合法 no_resolve 可写入
        let mut ok_no_resolve = sample_rule("ok", RuleType::GeoIp, "CN", "DIRECT");
        ok_no_resolve.no_resolve = true;
        db.replace_routing_rules(&[ok_no_resolve.clone()])
            .expect("valid no_resolve rule");
        assert_eq!(db.list_routing_rules().expect("list"), vec![ok_no_resolve]);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
