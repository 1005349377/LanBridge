# 当前任务

## 状态：P2 基础代理进行中 —— P2-001 ✅ 完成；下一步执行 P2-002

- **阶段**：P1 ✅ 完成并验收通过（P1-001 ~ P1-005）；P2 🔄 进行中（P2-001 完成，P2-002 ~ P2-004 待开始）
- **更新日期**：2026-12-23
- **版本管理**：P2-001 代码与文档已提交并推送至 `origin/main`；工作区保持干净（提交哈希见 `git log`）。

## 已完成阶段

| 阶段 | 状态 | 说明 |
|---|---|---|
| P0 工程初始化 | ✅ 完成 | 脚手架、布局路由、Rust 骨架、文档 |
| P1 Mihomo 核心集成 | ✅ 完成并验收（2026-12-23） | P1-001 二进制检测、P1-002 配置/端口、P1-003 进程生命周期、P1-004 Controller 客户端、P1-005 核心日志与前端集成；`cargo test --lib` 34 passed；台账见 `.agent/completed.md` |

## P2 任务拆分与进度

| 编号 | 名称 | 依赖 | 核心交付 | 状态 |
|---|---|---|---|---|
| P2-001 | 配置元数据与 SQLite 数据层 | P1-005 | 迁移执行器、`profiles`/`app_settings`、配置仓储与最小命令、`ProfileSummary`、清理 `cn` 依赖 | ✅ 完成（2026-12-23） |
| P2-002 | 订阅 / 本地配置导入、合并与备份（Profiles） | P2-001 | DPAPI URL 凭据、`source.yaml`/`override.yaml`/`config.yaml` 三层合并、`mihomo -t` 校验与备份恢复、自动更新、配置页 | ⬜ 待开始（下一步） |
| P2-003 | 代理组与节点运行时、真实延迟测试与切换（Proxies） | P2-002、P1-004 | `/proxies` 白名单读取、节点 server/port 补充、真实延迟测试（单 / 批量）、Selector 切换、代理页 | ⬜ 待开始 |
| P2-004 | Windows 系统代理管理与恢复 | P2-003、P1-003 | 注册表快照 / 恢复 / 外部修改冲突、PAC 处理、停核心与退出 / 崩溃恢复、设置页与仪表盘状态 | ⬜ 待开始 |

任务卡：

- `.agent/tasks/P2-001-config-database.md`（✅ 实际结果已记录）
- `.agent/tasks/P2-002-profiles-import-merge.md`
- `.agent/tasks/P2-003-proxies-delay-switch.md`
- `.agent/tasks/P2-004-system-proxy.md`

## P2-001 实际结果（2026-12-23）

- 依赖：`rusqlite 0.44`（`bundled`）+ `uuid 1.30`（`v4`）；未引入 `tauri-plugin-sql`；前端 `pnpm remove cn`。
- 数据层：`src-tauri/migrations/0001_init.sql`（`schema_migrations`、`profiles`、`app_settings`、`idx_profiles_single_enabled` 部分唯一索引）；`database/{mod,migrations,profiles}.rs`；`models/profile.rs`；`core/time.rs` 统一 `now_ms`。
- 启动：`lib.rs` 的 `setup` 解析 `app_data_dir` 并 `Database::open`（`%APPDATA%\com.lanbridge.desktop\lanbridge.db`，WAL、foreign_keys、busy_timeout 5s），失败中止启动；通过 `app.manage(Database)` 注入。
- 命令（已注册 `lib.rs`，前端尚未接入）：`list_profiles`、`rename_profile`、`set_enabled_profile`、`delete_profile`；返回 `ProfileSummary`（camelCase，仅 `hasCredential`，不含 `credential_ref`）与 `DeletedProfile { id, filePath }`。
- 验证：`cargo check` 0 warning；`cargo test --lib` **53 passed**（新增 19 项）；`pnpm typecheck` / `pnpm build` 通过；桌面会话启动 + 只读 SQLite 核验 + 重启幂等 + CDP 实测 4 个命令及错误文本。

## P2 阶段验收目标（PROJECT_SPEC 第 9 节）

导入真实配置后能切换节点，通过系统代理访问网络；订阅更新不会破坏用户自定义配置。

- 导入与合并 → P2-002；节点 / 代理组 / 真实延迟 / 切换 → P2-003；系统代理与恢复 → P2-004；P2-004 结束后按此做阶段验收。
- 节点、延迟、可用状态与系统代理状态必须来自真实 Mihomo / 真实注册表，不得用模拟数据；未就绪、失败、冲突需如实展示。

## 跨任务约束与设计要点

1. **凭据**：订阅 URL 中的凭据 / 敏感查询参数不得以明文进入 SQLite、IPC、界面、错误与日志；P2-002 用 DPAPI（当前用户）加密后仅存引用；`source_url` 只存脱敏可展示 URL。P2-001 已建表并预留 `credential_ref`，尚无真实写入（I-013）。
2. **合并安全**：托管运行参数（端口、Controller、Secret、allow-lan、bind-address、mode、log-level、profile）始终以应用值为准；P3 之前剥离订阅中的 `tun`、`listeners`；用户自定义层 `custom/override.yaml` 独立于订阅原文，更新订阅不得覆盖。
3. **配置生效**：候选配置先经真实 `mihomo -t` 校验，通过后备份旧配置再原子替换；失败保留上一个可用配置；运行中改配置不自动重启核心，返回 `restartRequired` 由界面提示。
4. **测试隔离**：P2-002 数据测试使用临时目录，凭据测试使用临时 ref 并清理；P2-004 系统代理逻辑测试用内存后端，自动测试不得修改真实 `HKCU\...\Internet Settings`，真实注册表仅验证临时测试键；真实系统代理端到端验证需用户知情并确保恢复原值（见 I-014）。
5. **不提前实现**：规则管理、TUN、托盘、开机启动属 P3；链式代理 / 连接 / 统计属 P4，P2 不触碰。
6. **P2-002 待选依赖**：YAML 解析库（优先维护中的分支，以 rsproxy 可得版本为准，记录 `decisions.md`）、`windows-sys`（DPAPI 最小 feature）、必要时 `reqwest` proxy feature（验证当前配置下是否支持系统代理下载订阅，不得关闭 TLS 校验）。
7. **P2-001 预留代码**：`insert_profile`、`update_profile_source_state`、`update_profile_file_path`、`NewProfile` 等已实现并测试，暂以 `#[allow(dead_code)]` 标注；P2-002 接入后移除标注。
8. **数据库**：单一 `<app_data_dir>/lanbridge.db`（WAL）；迁移脚本只追加、不修改已发布版本；高版本数据库拒绝打开；错误消息不包含 SQL 参数与凭据。

## 当前未解决问题（详见 `.agent/issues.md`）

- I-002：crates.io 直连超时，依赖用户级 rsproxy 镜像。
- I-004 / I-005：shadcn `cn` 导入需手工修正（`cn` npm 包已移除）；`scroll-area`、`tooltip` 暂未使用。
- I-006：GitHub Release 直连极慢；后续核心在线更新需可靠下载 + 校验链路。
- I-009：`stop_mihomo` 为强制终止（无优雅关闭）；P2-004 恢复系统代理须在强杀前由应用层完成。
- I-010：运行配置 `config.yaml` 中 Controller Secret 明文落盘（仅用户目录、仅回环）。
- I-011：日志仅核心日志；应用 / 操作日志、级别筛选、清空导出后续接入。
- I-012：WorkBuddy 会话沙盒内子进程退出码 5 限制；GUI 验证可用桌面会话 + CDP（P2-001 已用桌面会话启动 + CDP 实测命令）。
- I-013：订阅 URL 凭据尚未落地 DPAPI（必须在 P2-002 完成）。
- I-014：系统代理真实写操作影响当前用户环境（P2-004 需隔离测试 + 知情 + 恢复原值）。

## 清理约定

- 关闭验证用应用后，只删除 `src-tauri/target/debug/incremental` 与 `src-tauri/target/debug/build/lanbridge`，保留依赖缓存；不再整体 `cargo clean`。

## 下一步

从 **P2-002** 开始：先读 `AGENTS.md`、`.agent/project.md`、本文件与 `.agent/tasks/P2-002-profiles-import-merge.md`，按卡内顺序先实现 `security/credentials.rs`（DPAPI）与 `security/redact.rs::sanitize_url`（含单测），再接本地 / 远程导入、合并器、`mihomo -t` 校验与备份、自动更新与 Profiles 页。
