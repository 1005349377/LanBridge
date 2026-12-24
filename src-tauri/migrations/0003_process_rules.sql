-- P3-003 进程分流规则（Process Rules）。
-- 位于 custom/override.yaml 的 rules 段之前，按 sort_order 顺序匹配（进程规则 → 用户普通规则 → 订阅规则 → MATCH）。
-- 旧版 routing_rules 中已有的 PROCESS-NAME / PROCESS-PATH 行迁入本表并从 routing_rules 删除，保证进程规则唯一事实源。
-- 已发布迁移不可修改，只能追加新版本。

CREATE TABLE IF NOT EXISTS process_rules (
    id           TEXT    PRIMARY KEY NOT NULL,
    rule_type    TEXT    NOT NULL CHECK (rule_type IN ('PROCESS-NAME', 'PROCESS-PATH')),
    process_name TEXT    NOT NULL DEFAULT '',
    process_path TEXT    NOT NULL DEFAULT '',
    policy       TEXT    NOT NULL CHECK (length(trim(policy)) > 0 AND length(policy) <= 120),
    enabled      INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    sort_order   INTEGER NOT NULL DEFAULT 0 CHECK (sort_order >= 0),
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    CHECK (rule_type <> 'PROCESS-NAME' OR length(trim(process_name)) > 0),
    CHECK (rule_type <> 'PROCESS-PATH' OR length(trim(process_path)) > 0)
);

CREATE INDEX IF NOT EXISTS idx_process_rules_sort_order
    ON process_rules (sort_order, created_at);

-- 旧 P3-001 规则中手工创建的进程规则迁入 process_rules（保持 id / 策略 / 启停 / 顺序 / 时间）
INSERT INTO process_rules
    (id, rule_type, process_name, process_path, policy, enabled, sort_order, created_at, updated_at)
SELECT
    id,
    rule_type,
    CASE WHEN rule_type = 'PROCESS-NAME' THEN payload ELSE '' END,
    CASE WHEN rule_type = 'PROCESS-PATH' THEN payload ELSE '' END,
    policy,
    enabled,
    sort_order,
    created_at,
    updated_at
FROM routing_rules
WHERE rule_type IN ('PROCESS-NAME', 'PROCESS-PATH');

DELETE FROM routing_rules WHERE rule_type IN ('PROCESS-NAME', 'PROCESS-PATH');

-- 两表分别重排 sort_order，保持原有相对顺序（窗口函数 ROW_NUMBER）
WITH ranked_routing AS (
    SELECT id, ROW_NUMBER() OVER (ORDER BY sort_order ASC, created_at ASC, id ASC) - 1 AS new_order
    FROM routing_rules
)
UPDATE routing_rules
SET sort_order = (SELECT new_order FROM ranked_routing WHERE ranked_routing.id = routing_rules.id);

WITH ranked_process AS (
    SELECT id, ROW_NUMBER() OVER (ORDER BY sort_order ASC, created_at ASC, id ASC) - 1 AS new_order
    FROM process_rules
)
UPDATE process_rules
SET sort_order = (SELECT new_order FROM ranked_process WHERE ranked_process.id = process_rules.id);
