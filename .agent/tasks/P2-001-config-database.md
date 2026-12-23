# P2-001 · 配置元数据与 SQLite 数据层

| 项 | 内容 |
|---|---|
| 编号 | P2-001 |
| 阶段 | P2 · 基础代理 |
| 状态 | ⬜ 待开始 |
| 依赖 | P1-005（已完成） |
| 开始日期 | — |

## 目标

引入受迁移管理的 SQLite 数据层，建立配置（profile）元数据模型、仓储与最小命令集，作为后续订阅/本地配置导入（P2-002）与运行配置生成的唯一元数据来源。本任务不处理订阅内容解析、凭据和界面。

## 范围

- 做：
  - `src-tauri/migrations/0001_init.sql`：新建 `schema_migrations`、`profiles`、`app_settings` 三张表。均使用 UUID 文本主键、Unix 毫秒时间戳、必要 `CHECK` 与索引。
    - `profiles`：`id`、`name`、`source_type`（`local` / `remote`，预留 `merge`）、`source_url`（仅可展示的**脱敏** URL，可空）、`credential_ref`（DPAPI 密文引用名，可空）、`file_path`（相对 app data 的源文件路径，如 `profiles/<id>/source.yaml`）、`enabled`（0/1，事务内保证全表最多 1 个启用）、`auto_update_interval`（秒，0 = 关闭）、`last_updated_at`（上次成功更新时间，可空）、`last_error`（上次更新失败原因，脱敏，可空）、`created_at`、`updated_at`；`source_type`、`enabled` 加 `CHECK`，`enabled` 建部分唯一索引（`WHERE enabled = 1`）或由事务 + 唯一索引双重保证。
    - `app_settings`：`key` 主键、`value_json`、`updated_at`。
  - `src-tauri/src/database/`：`Database`（包装 `rusqlite::Connection` + `Mutex`，打开 `<app_data_dir>/lanbridge.db`，`PRAGMA foreign_keys = ON`、`journal_mode = WAL`）；迁移执行器（版本表 + 事务内逐条执行，已应用版本跳过）；`profiles` 仓储方法：`insert` / `get` / `list` / `rename` / `delete` / `set_enabled` / `update_source_state`（`last_updated_at`、`last_error`）/ `update_file_path`。
  - `models/profile.rs`：`ProfileSourceType`、`ProfileRecord`（内部）与 `ProfileSummary`（IPC，camelCase：`id`、`name`、`sourceType`、`sourceUrl`、`filePath`、`enabled`、`autoUpdateInterval`、`lastUpdatedAt`、`lastError`、`createdAt`、`updatedAt`、`hasCredential`；**不返回** `credential_ref` 实体值）。
  - `commands/profiles.rs` 并注册到 `lib.rs`：`list_profiles`、`rename_profile`、`delete_profile`、`set_enabled_profile`（启用/停用，事务内唯一启用；删除返回 `filePath` 供后续清理文件）。
  - 错误统一转 `AppError`：SQLite / IO 错误映射为可读消息（唯一约束、空名、超长等），不把含敏感值的 SQL 参数拼进错误。
  - 依赖：`rusqlite`（`bundled`，用现有 MSVC 工具链编译内置 SQLite）、`uuid`（`v4`）。**不引入** `tauri-plugin-sql`，避免把 SQL 执行能力暴露给前端；前端仍只走白名单命令。
  - 顺带清理：`pnpm remove cn`，移除 `package.json` 中未使用的 `cn` 依赖。
- 不做：
  - 订阅下载、YAML 解析、合并与运行配置生成（P2-002）；
  - DPAPI 凭据实现与 URL 脱敏入口（留给 P2-002；本任务仅预留 `credential_ref` 列）；
  - Profiles 页面 UI（P2-002 接入）；
  - `proxy_nodes`、`proxy_groups` 索引表（节点/代理组以 Mihomo 运行时 `/proxies` 为准，是否落库在 P2-003 按实际需要决定）；`routing_rules`、`chain_configs`、`traffic_stats` 等后续阶段表不提前创建。

## 实施方案

1. 依赖验证：在 `src-tauri/Cargo.toml` 增加 `rusqlite`（`bundled`）与 `uuid`（`v4`），经 rsproxy 镜像拉取；`cargo check` 确认 bundled SQLite 在 MSVC 下可编译（首次编译耗时较长，一次性成本）。
2. 迁移执行器：`database/migrations.rs` 用 `include_str!("../../migrations/0001_init.sql")` 内嵌迁移，维护 `const MIGRATIONS: &[(i64, &str)]`；`Database::open(app_data_dir)` 创建目录与连接后按版本顺序在事务中执行并写入 `schema_migrations`；`migrate()` 幂等。
3. 仓储：`database/profiles.rs` 实现上述方法。`set_enabled(id, true)` 在事务内先把其余行 `enabled = 0` 再启用目标；`set_enabled(id, false)` 直接置 0。`delete` 返回源文件路径（可为空）供 P2-002 清理磁盘文件。`name` 去首尾空白后非空、长度上限（如 120 字符）。
4. 状态注入：`lib.rs` 启动时解析 `app_data_dir`，`Database::open` 后通过 `.manage` 注入；命令用 `State` 访问，锁中毒沿用 `unwrap_or_else(|p| p.into_inner())` 约定（同 `process.rs`）。数据目录失败时给出可读启动错误，不静默使用临时目录。
5. 时间戳：新增 `core/time.rs`（`now_ms()`）或复用现有实现，避免三处重复的 `now_ms`。
6. 测试（全部使用临时目录，不触碰用户真实数据目录）：
   - 迁移幂等：重复 `open` 不重复执行、版本记录正确；
   - CRUD 往返、列表排序（`created_at` 升序）、重命名、空名/超长拒绝、删除返回路径；
   - 启用事务：多次启用后全表仅 1 个启用；停用后为 0；启用不存在的 id 报错；
   - `last_error` 写入 / 清除、`last_updated_at` 更新；
   - `ProfileSummary` 序列化字段为 camelCase 且不含 `credential_ref`。

## 验收标准

- [ ] `cargo check` 0 error / 0 warning；`cargo test --lib` 通过（含新增数据库测试）
- [ ] 首次启动在 `<app_data_dir>` 创建 `lanbridge.db` 并记录迁移版本；重复打开不重复迁移
- [ ] 配置元数据 CRUD 与启用事务按上述语义工作；任意时刻最多 1 个启用配置
- [ ] 新命令全部注册到 `lib.rs`；IPC 返回值不含凭据引用实体值或敏感配置
- [ ] `pnpm remove cn` 后 `pnpm typecheck`、`pnpm build` 通过
- [ ] 文档更新：`.agent/current-task.md`、`completed.md`、`decisions.md`（依赖与数据目录决策）、`architecture.md`、`issues.md`、`project.md`

## 测试命令

```bash
cd src-tauri && cargo check && cargo test --lib
cd /d/project/loom_pc && pnpm typecheck && pnpm build
```
