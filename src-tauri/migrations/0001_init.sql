-- P2-001 初始 Schema：迁移版本表、配置元数据、应用设置。
-- 迁移执行器（src-tauri/src/database/migrations.rs）在事务中按版本顺序执行本文件；
-- 已发布的迁移脚本不可修改，只能新增后续版本。

CREATE TABLE IF NOT EXISTS schema_migrations (
    version    INTEGER PRIMARY KEY NOT NULL,
    name       TEXT    NOT NULL,
    applied_at INTEGER NOT NULL
);

-- 配置元数据：订阅 / 本地配置的来源信息与状态；不保存凭据明文（仅保存 DPAPI 引用名）。
-- source_url 仅保存可展示的脱敏 URL；file_path 为相对应用数据目录的源文件路径。
CREATE TABLE IF NOT EXISTS profiles (
    id                   TEXT    PRIMARY KEY NOT NULL,
    name                 TEXT    NOT NULL CHECK (length(trim(name)) > 0 AND length(name) <= 120),
    source_type          TEXT    NOT NULL CHECK (source_type IN ('local', 'remote', 'merge')),
    source_url           TEXT,
    credential_ref       TEXT,
    file_path            TEXT,
    enabled              INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    auto_update_interval INTEGER NOT NULL DEFAULT 0 CHECK (auto_update_interval >= 0),
    last_updated_at      INTEGER,
    last_error           TEXT,
    created_at           INTEGER NOT NULL,
    updated_at           INTEGER NOT NULL
);

-- 事务内先停用其余行再启用目标；该部分唯一索引作为最后一道约束，保证全表最多 1 个启用配置。
CREATE UNIQUE INDEX IF NOT EXISTS idx_profiles_single_enabled
    ON profiles (enabled)
    WHERE enabled = 1;

CREATE INDEX IF NOT EXISTS idx_profiles_created_at
    ON profiles (created_at);

-- 应用设置：键值对（value_json 保存 JSON 文本），由各设置项按需读写。
CREATE TABLE IF NOT EXISTS app_settings (
    key        TEXT    PRIMARY KEY NOT NULL,
    value_json TEXT    NOT NULL,
    updated_at INTEGER NOT NULL
);
