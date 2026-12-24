-- P3-001 用户分流规则（Rules）。
-- 规则保存在 SQLite，由规则服务物化到 custom/override.yaml 的 rules 段并参与三层合并；
-- 运行配置始终由应用生成，用户规则优先于订阅规则，MATCH 兜底规则恒为最终一条。
-- 已发布迁移不可修改，只能追加新版本。

CREATE TABLE IF NOT EXISTS routing_rules (
    id          TEXT    PRIMARY KEY NOT NULL,
    rule_type   TEXT    NOT NULL CHECK (rule_type IN (
                    'DOMAIN', 'DOMAIN-SUFFIX', 'DOMAIN-KEYWORD',
                    'IP-CIDR', 'IP-CIDR6', 'GEOIP',
                    'PROCESS-NAME', 'PROCESS-PATH', 'MATCH'
                )),
    -- MATCH 不需要匹配内容；其余类型必须有非空内容（逗号 / 换行等在服务层校验）
    payload     TEXT    NOT NULL DEFAULT '',
    policy      TEXT    NOT NULL CHECK (length(trim(policy)) > 0 AND length(policy) <= 120),
    enabled     INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    no_resolve  INTEGER NOT NULL DEFAULT 0 CHECK (no_resolve IN (0, 1)),
    sort_order  INTEGER NOT NULL DEFAULT 0 CHECK (sort_order >= 0),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    CHECK (rule_type = 'MATCH' OR length(trim(payload)) > 0),
    CHECK (rule_type <> 'MATCH' OR payload = ''),
    CHECK (no_resolve = 0 OR rule_type IN ('IP-CIDR', 'IP-CIDR6', 'GEOIP'))
);

-- 同一时刻最多一条 MATCH 兜底规则（兜底策略唯一）
CREATE UNIQUE INDEX IF NOT EXISTS idx_routing_rules_single_match
    ON routing_rules (rule_type)
    WHERE rule_type = 'MATCH';

CREATE INDEX IF NOT EXISTS idx_routing_rules_sort_order
    ON routing_rules (sort_order, created_at);
