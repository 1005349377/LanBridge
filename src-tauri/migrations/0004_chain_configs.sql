-- P4-001 链式代理配置（Chain Proxy）。
-- 每条链路保存名称、启停状态与链路定义（config_json）：
--   {"version":1,"hops":["上游节点名", ...],"exitNode":"出口节点名"}
-- 链路由运行配置合成阶段派生节点（dialer-proxy 串接）与 select 链代理组物化进 mihomo/config.yaml，
-- 不写入 custom/override.yaml；引用节点来自当前启用配置的 proxies（原创节点定义）。
-- 已发布迁移不可修改，只能追加新版本。

CREATE TABLE IF NOT EXISTS chain_configs (
    id          TEXT    PRIMARY KEY NOT NULL,
    name        TEXT    NOT NULL CHECK (length(trim(name)) > 0 AND length(name) <= 60),
    enabled     INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    config_json TEXT    NOT NULL CHECK (length(trim(config_json)) > 0),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

-- 链路名称（大小写不敏感）唯一，避免派生链组 / 派生节点重名
CREATE UNIQUE INDEX IF NOT EXISTS idx_chain_configs_name
    ON chain_configs (name COLLATE NOCASE);

CREATE INDEX IF NOT EXISTS idx_chain_configs_created_at
    ON chain_configs (created_at, id);
