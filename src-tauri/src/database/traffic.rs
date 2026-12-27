//! `traffic_stats` 周期汇总仓储（P4-005）。
//!
//! - 只保存按分钟（`minute`）与本地自然日（`day`）聚合后的上行 / 下行字节数，
//!   不保存连接、域名、进程或凭据明细；
//! - 写入使用单事务内两条 UPSERT（同一分钟 / 同一天累加），任一步失败整体回滚；
//! - 所有 SQL 使用参数绑定，错误消息不包含绑定值；读取时将负数 / 越界值钳制为 0。

use rusqlite::params;

use super::{Database, DbResult};

/// 分钟聚合桶。
pub const PERIOD_MINUTE: &str = "minute";
/// 本地自然日聚合桶。
pub const PERIOD_DAY: &str = "day";

/// 一条周期汇总（分钟桶或日桶）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrafficRow {
    pub period_start_ms: u64,
    pub upload_bytes: u64,
    pub download_bytes: u64,
}

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn upsert_bucket(
    tx: &rusqlite::Transaction<'_>,
    period_type: &str,
    period_start_ms: u64,
    upload_bytes: u64,
    download_bytes: u64,
) -> DbResult<()> {
    tx.execute(
        "INSERT INTO traffic_stats (period_start, period_type, upload_bytes, download_bytes) \
         VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(period_type, period_start) DO UPDATE SET \
             upload_bytes = traffic_stats.upload_bytes + excluded.upload_bytes, \
             download_bytes = traffic_stats.download_bytes + excluded.download_bytes",
        params![
            to_i64(period_start_ms),
            period_type,
            to_i64(upload_bytes),
            to_i64(download_bytes),
        ],
    )?;
    Ok(())
}

/// 把一次采样的增量同时累加到分钟桶与自然日桶（单事务）。
pub fn add_traffic(
    db: &Database,
    minute_start_ms: u64,
    day_start_ms: u64,
    upload_bytes: u64,
    download_bytes: u64,
) -> DbResult<()> {
    let mut conn = db.lock();
    let tx = conn.transaction()?;
    upsert_bucket(&tx, PERIOD_MINUTE, minute_start_ms, upload_bytes, download_bytes)?;
    upsert_bucket(&tx, PERIOD_DAY, day_start_ms, upload_bytes, download_bytes)?;
    tx.commit()?;
    Ok(())
}

/// 读取某自然日桶的累计 `(上行, 下行)` 字节；不存在时返回 `(0, 0)`。
pub fn day_totals(db: &Database, day_start_ms: u64) -> DbResult<(u64, u64)> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT upload_bytes, download_bytes FROM traffic_stats \
         WHERE period_type = ?1 AND period_start = ?2",
    )?;
    let mut rows = stmt.query(params![PERIOD_DAY, to_i64(day_start_ms)])?;
    match rows.next()? {
        Some(row) => {
            let upload = to_u64(row.get::<_, i64>(0)?);
            let download = to_u64(row.get::<_, i64>(1)?);
            Ok((upload, download))
        }
        None => Ok((0, 0)),
    }
}

/// 读取起点不早于 `start_ms` 的分钟桶（按 `period_start` 升序）。
pub fn minute_rows_since(db: &Database, start_ms: u64) -> DbResult<Vec<TrafficRow>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT period_start, upload_bytes, download_bytes FROM traffic_stats \
         WHERE period_type = ?1 AND period_start >= ?2 ORDER BY period_start ASC",
    )?;
    let rows = stmt.query_map(params![PERIOD_MINUTE, to_i64(start_ms)], |row| {
        Ok(TrafficRow {
            period_start_ms: to_u64(row.get::<_, i64>(0)?),
            upload_bytes: to_u64(row.get::<_, i64>(1)?),
            download_bytes: to_u64(row.get::<_, i64>(2)?),
        })
    })?;
    let mut result = Vec::new();
    for row in rows {
        result.push(row?);
    }
    Ok(result)
}

/// 删除早于 `before_ms` 的分钟桶（日桶不受影响）；返回删除行数。
pub fn prune_minute_rows(db: &Database, before_ms: u64) -> DbResult<usize> {
    let conn = db.lock();
    let affected = conn.execute(
        "DELETE FROM traffic_stats WHERE period_type = ?1 AND period_start < ?2",
        params![PERIOD_MINUTE, to_i64(before_ms)],
    )?;
    Ok(affected)
}

/// 清空全部流量汇总（`reset_app_data("all")` 使用；`schema_migrations` 保留）。
/// 由 `Database::clear_data_for_reset(true)` 在同一事务中执行，本模块不单独暴露删除入口。

#[cfg(test)]
mod tests {
    use super::*;

    fn open(tag: &str) -> (Database, std::path::PathBuf) {
        let dir = super::super::unique_temp_dir(tag);
        let db = Database::open(&dir).expect("open db");
        (db, dir)
    }

    #[test]
    fn add_traffic_accumulates_minute_and_day_buckets() {
        let (db, dir) = open("traffic-add");
        let minute = 1_798_400_000_000u64 - 1_798_400_000_000u64 % 60_000;
        let day = 1_798_400_000_000u64 - 1_798_400_000_000u64 % 86_400_000;

        add_traffic(&db, minute, day, 100, 900).expect("first tick");
        add_traffic(&db, minute, day, 50, 250).expect("second tick");

        assert_eq!(day_totals(&db, day).expect("day"), (150, 1150));
        // 不存在的日期返回 0
        assert_eq!(day_totals(&db, day + 86_400_000).expect("missing day"), (0, 0));

        let rows = minute_rows_since(&db, minute).expect("minutes");
        assert_eq!(
            rows,
            vec![TrafficRow {
                period_start_ms: minute,
                upload_bytes: 150,
                download_bytes: 1150,
            }]
        );

        // 下一分钟独立成桶，日桶继续累加
        add_traffic(&db, minute + 60_000, day, 1, 2).expect("next minute");
        let rows = minute_rows_since(&db, minute).expect("minutes after rollover");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].period_start_ms, minute + 60_000);
        assert_eq!(day_totals(&db, day).expect("day after"), (151, 1152));

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn minute_queries_filter_by_start_and_prune_keeps_day_rows() {
        let (db, dir) = open("traffic-prune");
        let day = 1_798_300_800_000u64;
        let m0 = day + 60_000 * 10;
        let m1 = day + 60_000 * 11;
        let m2 = day + 60_000 * 12;
        add_traffic(&db, m0, day, 10, 20).expect("m0");
        add_traffic(&db, m1, day, 30, 40).expect("m1");
        add_traffic(&db, m2, day, 50, 60).expect("m2");

        let recent = minute_rows_since(&db, m1).expect("since m1");
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].period_start_ms, m1);
        assert_eq!(recent[1].period_start_ms, m2);

        let removed = prune_minute_rows(&db, m1).expect("prune");
        assert_eq!(removed, 1, "只删除早于 m1 的分钟桶");
        let after = minute_rows_since(&db, 0).expect("after prune");
        assert_eq!(after.len(), 2);
        assert!(after.iter().all(|row| row.period_start_ms >= m1));
        assert_eq!(day_totals(&db, day).expect("day kept"), (90, 120), "日桶不因分钟清理丢失");

        db.clear_data_for_reset(true).expect("clear");
        assert!(minute_rows_since(&db, 0).expect("minutes cleared").is_empty());
        assert_eq!(day_totals(&db, day).expect("day cleared"), (0, 0));

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
