-- P4-005 流量统计周期汇总（Traffic Stats）。
-- 仅保存按分钟 / 本地自然日聚合后的上行 / 下行字节数，不保存连接、域名、进程等明细；
-- 数据来源为运行中 Mihomo Controller `GET /traffic` 的每秒推送（`up` / `down`）。
--   minute：按分钟桶聚合，用于最近 30 分钟趋势与 24 小时明细（超出清理）；
--   day   ：按本地自然日起点聚合，用于今日累计（长期保留）。
-- 已发布迁移不可修改，只能追加新版本。

CREATE TABLE IF NOT EXISTS traffic_stats (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    period_start   INTEGER NOT NULL CHECK (period_start >= 0),
    period_type    TEXT    NOT NULL CHECK (period_type IN ('minute', 'day')),
    upload_bytes   INTEGER NOT NULL DEFAULT 0 CHECK (upload_bytes >= 0),
    download_bytes INTEGER NOT NULL DEFAULT 0 CHECK (download_bytes >= 0)
);

-- 周期桶唯一：写入使用 UPSERT 累加同一分钟 / 同一天的字节数
CREATE UNIQUE INDEX IF NOT EXISTS idx_traffic_stats_period
    ON traffic_stats (period_type, period_start);
