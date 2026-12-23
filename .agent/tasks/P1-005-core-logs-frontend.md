# P1-005 · 核心日志采集与前端集成

| 项 | 内容 |
|---|---|
| 编号 | P1-005 |
| 阶段 | P1 · Mihomo 核心集成 |
| 状态 | ✅ 完成（2026-12-23） |
| 开始日期 | 2026-12-23 |

## 目标

把 P1-001 ~ P1-004 的 Rust 能力真正接入界面：核心 stdout / stderr 经统一脱敏后写入内存缓冲并落盘，提供最近日志查询；仪表盘提供启动 / 停止快捷操作，展示进程状态、Controller 就绪状态、异常退出记录与最近日志；日志页展示真实核心日志。所有展示数据来自真实后端，不做模拟。

## 范围

- 做：
  - `security/redact.rs`：统一日志脱敏（ANSI / 控制字符、已知 Secret、URL 用户信息与敏感查询参数、`token/password/secret/api_key` 等键值、`Authorization` / `Bearer` 令牌、单行截断）。
  - `mihomo/logs.rs`：`LogStore` —— 内存环形缓冲（500 条，带序号、时间、stdout/stderr 来源）+ 落盘 `mihomo/logs/core.log`（追加写入、2 MiB 自动轮转为 `core.log.1`、失败记录不阻断采集）。
  - `models/mihomo.rs`：`MihomoLogStream`、`MihomoLogEntry`、`MihomoLogsReport`。
  - `mihomo/process.rs`：读取线程改为写入 `LogStore`；新增 `MihomoProcessManager::logs(limit)`；`lastExit.recentLogs` 保持兼容。
  - `commands/mihomo.rs` + `lib.rs`：新增并注册 `get_mihomo_logs`（`limit` 可选，0 → 默认 200，最大 500）。
  - 前端：
    - `types/mihomo.ts`、`services/tauri.ts`：新增状态 / 运行状态 / 日志 / 启停的类型与调用。
    - `hooks/use-mihomo-status.ts`、`use-mihomo-runtime.ts`、`use-mihomo-logs.ts`、`use-mihomo-control.ts`。
    - 仪表盘：`CoreControlCard`（启动 / 停止、加载 / 失败态、进程与 Controller 状态、配置摘要、上次退出记录）与 `RecentLogsCard`（最近日志 + 日志文件信息 + 日志页入口）。
    - `LogsPage`：真实核心日志列表（关键词过滤、自动刷新开关、刷新、加载 / 失败 / 空状态、日志文件路径与大小）。
    - 清理过时文案（仪表盘描述、核心卡片说明、侧边栏阶段、TopBar 阶段标签）。
- 不做：
  - 应用日志 / 操作日志、日志级别筛选、清空与导出（后续阶段，登记 I-011）。
  - 修改端口 / 模式 / 日志等级（设置页，P2+）。
  - 系统代理、TUN、订阅、节点、规则等后续阶段能力。

## 实施方案

1. `security/redact.rs`：无新增依赖的手写扫描器，按「已知秘密 → URL 用户信息 → 敏感键值 → Bearer 令牌 → 截断」顺序处理，提供单元测试。
2. `mihomo/logs.rs`：`LogStore` 持 `VecDeque<MihomoLogEntry>` 与追加文件句柄；`prepare_for_run` 清空缓冲并打开日志文件；`record` 落盘 + 入缓冲；`report(limit)` 返回脱敏条目、文件路径 / 大小 / 错误；单元测试覆盖落盘、轮转、缓冲淘汰、错误降级。
3. `process.rs`：读取线程用 `redact::sanitize_log_line` 后写入 `LogStore`；启动时准备日志文件；Manager 暴露 `logs(limit)`；测试补充真实 Mihomo 的日志采集与落盘验证。
4. 命令与注册：`get_mihomo_logs`。
5. 前端类型 / 服务 / hooks → 仪表盘两张新卡片 → 日志页 → 过时文案清理。
6. 验证：`cargo check`、`cargo test --lib`、`cargo build`、`pnpm typecheck`、`pnpm build`，并启动应用检查窗口与进程清理。
7. 更新 `.agent` 文档与提交推送。

## 验收标准

- [x] `cargo check` 0 error / 0 warning；`cargo test --lib` 全部通过（含新增脱敏、落盘、轮转、真实 Mihomo 日志测试）
- [x] 真实启动 Mihomo 后 `get_mihomo_logs` 返回带序号 / 时间 / 来源的脱敏条目，`logs/core.log` 文件真实写入且不含 Secret / ANSI
- [x] 日志文件超过上限时轮转为 `core.log.1`，内存缓冲最多 500 条；日志文件不可写时仍保留内存缓冲并返回 `logFileError`
- [x] 仪表盘可真实启动 / 停止核心，加载、成功、失败、空状态齐全；异常退出记录（`unexpected=true`）显著展示
- [x] 日志页展示真实核心日志，支持关键词过滤、自动刷新开关、刷新；加载 / 失败 / 空状态齐全
- [x] 前端 `pnpm typecheck`、`pnpm build` 通过；应用窗口可正常启动且无残留 `mihomo` 进程
- [x] 文档更新完毕

## 实际结果

- **新增/修改文件**：
  - `src-tauri/src/security/redact.rs`（新）：`sanitize_log_line` / `truncate_chars`；无新增依赖的手写扫描器，脱敏 ANSI 与控制字符、已知 Secret、URL 用户信息、敏感键值（`token/password/secret/api_key/authorization` 等，支持 `key=value`、`key: value`、引号、JSON 与 URL 查询参数）、`Bearer` 令牌，单行截断 2000 字符。
  - `src-tauri/src/mihomo/logs.rs`（新）：`LogStore` 内存环形缓冲（500 条，含 `seq` / `timestampMs` / `stream` / `message`）+ 追加写入 `<app_data>/mihomo/logs/core.log`，2 MiB 轮转为 `core.log.1`；失败不阻断内存采集，错误通过 `logFileError` 透出；`prepare_for_run` 清空缓冲但保留历史文件。
  - `src-tauri/src/models/mihomo.rs`：`MihomoLogStream`、`MihomoLogEntry`、`MihomoLogsReport`。
  - `src-tauri/src/mihomo/process.rs`：读取线程改用 `security::redact` + `LogStore`；新增 `MihomoProcessManager::logs(limit)`；`lastExit.recentLogs` 仍返回最近 8 条（保持兼容）。
  - `src-tauri/src/commands/mihomo.rs` + `lib.rs`：新增并注册 `get_mihomo_logs(limit?)`（0 → 默认 200，最大 500）。
  - 前端：`src/types/mihomo.ts`、`src/services/tauri.ts` 补齐状态 / 运行状态 / 日志 / 启停类型与调用；新增 `src/hooks/use-mihomo-{status,runtime,logs,control}.ts`、`src/utils/{error,format}.ts`、`src/features/dashboard/{CoreControlCard,RecentLogsCard}.tsx`；`DashboardPage` 接入两张新卡片；`LogsPage` 重写为真实核心日志页（关键词过滤、自动刷新开关、刷新、加载 / 失败 / 空状态、文件路径与大小）；`TopBar` 阶段标签、`Sidebar` 阶段标识、`nav-items` 日志描述更新。
  - `.gitignore`：`logs` → `/logs`，修复 `src/features/logs/` 被误忽略、日志页未纳入版本管理的问题。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**34 passed**（新增 10 项：脱敏 7 项、`LogStore` 落盘 / 轮转 / 缓冲淘汰 / 重复运行保留历史文件 / 落盘失败降级 3 项；另有真实 Mihomo 日志采集与落盘端到端测试 `collects_and_persists_real_mihomo_logs`）。
  - `pnpm typecheck`、`pnpm build`：通过（JS 442.61 kB / CSS 45.73 kB）。
  - `cargo build`：通过；应用窗口 `LanBridge` 正常启动、`Responding=True`。
  - **端到端界面验证（桌面会话 + WebView2 CDP）**：仪表盘初始空状态 → 点击「启动核心」→ 显示「核心运行中 · Controller 已就绪」、PID、版本一致、端口与监听地址 → 日志页显示 10 条真实核心日志（1001 B 落盘）→ 关键词过滤无匹配提示 → 点击「停止核心」→ 显示「上次退出记录 / 手动停止」与日志片段 → 再次启动后外部 `taskkill` 强杀 → 2 秒轮询内显示「上次意外退出 / 异常」、退出码与最后日志 → 最后启动并手动停止，界面停留在正常停止状态；全程无控制台异常（仅既有 `/favicon.ico` 404）。
  - **环境说明**：在 WorkBuddy 会话沙盒内由工具直接启动的 `lanbridge.exe`，其所有子进程（包括 `cmd /c echo`、`mihomo -v`）均以退出码 5 立即退出；从桌面会话启动则完全正常。属于会话沙盒对子进程的限制，不是应用代码问题（见 I-012）。
- **未做/遗留**：应用日志 / 操作日志、级别筛选、清空与导出未实现（I-011）；日志页仅展示本次会话内存缓冲，重启后历史内容保留在 `core.log` / `core.log.1` 中但不在界面读取。

## 测试命令

```bash
cd src-tauri && cargo check
cd src-tauri && cargo test --lib
cd /e/project/loom_pc && pnpm typecheck && pnpm build
```
