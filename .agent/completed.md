# 已完成任务

> 按时间倒序追加。每条包含：编号、日期、范围、结果、验证方式、遗留项。

---

## P2-001 · 2026-12-23 · 配置元数据与 SQLite 数据层

- **任务卡**：`.agent/tasks/P2-001-config-database.md`
- **范围**：
  - 依赖：`rusqlite 0.44.0`（`bundled`）、`uuid 1.30.0`（`v4`）；未引入 `tauri-plugin-sql`。
  - `src-tauri/migrations/0001_init.sql`（新）：`schema_migrations`、`profiles`、`app_settings`；`profiles` 含 `source_type`/`enabled`/`name` CHECK、部分唯一索引 `idx_profiles_single_enabled ... WHERE enabled = 1`、`created_at` 索引。
  - `src-tauri/src/database/`：`database/mod.rs`（`Database` 包装 `Mutex<Connection>`，`foreign_keys=ON`、WAL、`busy_timeout=5s`，`DatabaseError` 映射约束冲突/输入校验/未找到/高版本数据库）、`migrations.rs`（内嵌迁移、逐版本事务、幂等、拒绝高版本 DB）、`profiles.rs`（`NewProfile`、名称规范化、`insert/get/list/rename/delete/set_enabled/update_source_state/update_file_path`）。
  - `src-tauri/src/models/profile.rs`（新）：`ProfileSourceType`、`ProfileRecord`、`ProfileSummary`（camelCase、`hasCredential`、不含 `credential_ref`）、`DeletedProfile`。
  - `src-tauri/src/core/time.rs`（新）：统一 `now_ms()`，替换 `mihomo/{logs,process,runtime}.rs` 三处重复实现；`core/error.rs` 新增 `AppError::Database`。
  - `src-tauri/src/commands/profiles.rs`（新）：`list_profiles`、`rename_profile`、`set_enabled_profile`、`delete_profile`；`lib.rs` 在 `setup` 打开 `Database`（失败中止启动，不回退临时目录）并注册 4 个命令。
  - 前端：`pnpm remove cn` 移除未使用的 `cn 0.5.2`（`package.json` / `pnpm-lock.yaml`）；源码未改。
- **验证**：
  - `cargo check --lib`：通过，0 error / 0 warning。
  - `cargo test --lib`：**53 passed**（新增 19 项：迁移 4、仓储 12、模型 3）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话启动实测：`%APPDATA%\com.lanbridge.desktop\lanbridge.db` 自动创建；只读查询 `journal_mode=wal`、三张表、两个索引、`schema_migrations=[(1,'0001_init',1798025156178)]`；重启后 `applied_at` 不变、仅 1 行。
  - WebView2 CDP 实测：`list_profiles` → `[]`；改名空名 / 超长 / 不存在 id、启停与删除不存在 id 均返回可读「数据错误：…」；未知命令返回 `Command ... not found`（对照）。
- **未做/遗留**：Profiles 页与导入 / 合并 / 自动更新 / 凭据在 P2-002；`insert_profile`、`update_profile_source_state`、`update_profile_file_path` 暂带 `#[allow(dead_code)]` 预留调用。

---

## P1-005 · 2026-12-23 · 核心日志采集与前端集成

- **任务卡**：`.agent/tasks/P1-005-core-logs-frontend.md`
- **范围**：
  - `security/redact.rs`（新）：`sanitize_log_line` / `truncate_chars`，无新增依赖的手写脱敏（ANSI / 控制字符、已知 Secret、URL 用户信息与敏感查询参数、敏感键值 / JSON、Authorization / Bearer 令牌、单行 2000 字符截断）。
  - `mihomo/logs.rs`（新）：`LogStore` 内存缓冲 500 条 + `mihomo/logs/core.log` 追加落盘、2 MiB 轮转 `core.log.1`、失败降级记录 `logFileError`。
  - `models/mihomo.rs`：`MihomoLogStream`、`MihomoLogEntry`、`MihomoLogsReport`；`mihomo/process.rs`：读取线程接入 `security::redact` + `LogStore`，新增 `logs(limit)`；命令 `get_mihomo_logs(limit?)` 注册。
  - 前端：类型 / 服务 / hooks（status、runtime、logs、control）；仪表盘新增「核心控制」「最近核心日志」；`LogsPage` 重写为真实核心日志页；TopBar / Sidebar / nav-items 文案更新。
  - `.gitignore`：`logs` → `/logs`，修复 `src/features/logs/` 被误忽略导致日志页未入库的问题。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**34 passed**（新增 10 项：脱敏 7、日志存储 3；另有真实 Mihomo 日志采集与落盘测试）。
  - `pnpm typecheck`、`pnpm build`：通过（JS 442.61 kB / CSS 45.73 kB）；`cargo build`：通过。
  - 桌面会话 + WebView2 CDP 端到端：启动 → Controller 就绪 → 日志页真实日志（core.log 1001 B）→ 过滤 → 停止（手动退出记录）→ 外部 taskkill（异常退出记录）→ 最终启停正常；截图核对界面，无控制台异常（仅既有 favicon 404）。
  - 环境说明：WorkBuddy 会话沙盒内由工具直接启动的 `lanbridge.exe` 所有子进程以退出码 5 退出；从桌面会话启动正常，非应用缺陷（I-012）。
- **未做/遗留**：应用日志 / 操作日志、级别筛选、清空与导出（I-011）；历史日志仅落盘、界面只读当前会话缓冲。

---

## P1-004 · 2026-12-23 · Controller API 客户端

- **任务卡**：`.agent/tasks/P1-004-controller-api.md`
- **范围**：恢复 `reqwest 0.12`（`json` + `rustls-tls`）；新增 `mihomo/controller.rs`（`ControllerClient`、`ControllerError`）、`mihomo/runtime.rs`（`query_runtime`）；`models/mihomo.rs` 新增 `ControllerVersion`、`MihomoRuntimeConfig`、`MihomoRuntimeStatus`；`process.rs` 新增 `controller_credentials()`；`AppError::Controller`；命令 `get_mihomo_runtime_status`（async）并注册；前端未改动。
- **关键行为**：
  - 客户端仅接受端口 + Secret，基址固定 `127.0.0.1`；Bearer 头鉴权、`no_proxy()`、不跟随重定向、超时、响应体上限 1 MiB；`/configs` 只解析白名单字段。
  - 运行状态 `ready` = 进程存活 && `/version` 成功 && `/configs` 成功；进程未运行时不发 HTTP；失败后复查进程状态；返回值/错误/提示均不含 Secret。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**24 passed**（新增 5 项：真实 Mihomo 端到端读取 `/version`（`v1.19.35`）与 `/configs`（端口/allow-lan/bind-address/mode/log-level/ipv6）并断言运行状态与错误 Secret → 401 不泄密、停止后未运行；桩服务校验 Bearer 头与 HTTP 500/401/非法 JSON 分类；不可达与未运行场景；非法端口；回环地址解析）。
  - `cargo build`：通过（24.28 s）；直接启动 `lanbridge.exe` 窗口 `LanBridge` 正常、`Responding=True`，验证后已清理且无残留进程。
- **未做/遗留**：前端接入 `get_mihomo_runtime_status`（P1-005）；业务接口（`/proxies` 等）按 P2+ 扩展；运行配置 Secret 明文落盘记为 I-010。

---

## P1-003 · 2026-12-22 · Mihomo 进程生命周期与异常退出处理

- **任务卡**：`.agent/tasks/P1-003-process-lifecycle.md`
- **范围**：`models/mihomo.rs` 增加 `MihomoStatus`、`MihomoExitInfo`；新增 `mihomo/process.rs`（`MihomoProcessManager`：`start`/`stop`/`status`/`shutdown`，后台监控线程，stdout/stderr 读取线程，脱敏日志环形缓冲）；命令 `start_mihomo`、`stop_mihomo`、`get_mihomo_status`；`lib.rs` 托管状态与 `RunEvent::Exit` 清理。
- **关键行为**：
  - `start` 严格串行：核心校验 → 写配置（复用 Secret）→ 端口检查 → 隐藏窗口启动 `mihomo -d <dir> -f <config>` → 500 ms 存活确认（立即退出返回带脱敏日志的错误）；运行中重复启动被拒绝；新运行清空上次退出记录。
  - 输出由独立线程读取并写入 500 行环形缓冲（去 ANSI、替换已知 Secret、单行截断 2000 字符），`lastExit.recentLogs` 返回最近 8 条。
  - 后台监控线程每 200 ms 轮询子进程；外部结束/崩溃记录 `unexpected = true`、退出码与最后日志摘要；用户 `stop` 或应用退出记录 `unexpected = false`。
  - 状态/错误/退出信息均不含 Secret（测试断言日志片段不含 Secret）。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**19 passed**（新增 5 项：真实启动/停止并验证 Controller 端口监听与释放、外部 taskkill 后意外退出记录与日志脱敏、端口占用拒绝启动、重复启动拒绝与停止后重启、脱敏函数）。
  - `pnpm tauri dev`：应用重新编译并启动成功（窗口 `LanBridge`，`Responding=True`，Vite 1420 正常；未自动启动 Mihomo 子进程，验证后已关闭）。
- **未做/遗留**：前端尚未接入启停与状态（P1-005）；`stop` 为强制终止，无优雅信号（见 I-009、D-020）；Controller API 请求属 P1-004。

---

## P1-002 · 2026-12-22 · 运行配置生成与端口冲突检查

- **任务卡**：`.agent/tasks/P1-002-config-ports.md`
- **范围**：`models/mihomo.rs`（`MihomoPorts` 默认 7890/7891/7893/9090、`PortRole`、`PortCheckItem`、`PortCheckReport`、`MihomoConfigInfo`）；`mihomo/ports.rs` 真实 `TcpListener::bind(127.0.0.1:port)` 端口检查（占用/重复/0 端口/无权限可读原因）；`mihomo/config.rs` 生成最小可运行 `config.yaml`（仅回环监听、`allow-lan: false`、32 位十六进制随机 Secret、复用已有合法 Secret、写临时文件后原子替换）；命令 `get_mihomo_ports` / `check_mihomo_ports` / `prepare_mihomo_config`；新增依赖 `getrandom 0.2`。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test`：14 passed（新增 10 项：端口占用/重复/0/空闲；配置渲染、Secret 生成、Secret 复用与无变更跳过写入、端口变化保留 Secret、损坏 Secret 重建；**真实 `mihomo -t` 校验生成的 config.yaml 通过**）。
  - `cargo build`：通过（6.26 s 增量）。
- **说明**：本任务只提供后端能力，尚未在界面暴露（P1-005 统一集成）；`prepare_mihomo_config` 的运行目录取 Tauri `app_data_dir()/mihomo/`，测试通过临时目录覆盖。
- **遗留**：I-006（核心在线更新下载链路）、I-008（等待用户配置提交身份与远程地址）。

---

## P1-001 · 2026-12-22 · Mihomo Sidecar 二进制与核心信息检测

- **任务卡**：`.agent/tasks/P1-001-sidecar-binary.md`
- **范围**：固定 Mihomo v1.19.35（windows-amd64-v1）到 `src-tauri/binaries/`；`tauri.conf.json` 声明 `externalBin`；`mihomo/binary.rs` 实现路径解析 / SHA-256 / `-v` 探测；新增 `get_mihomo_core_info` 与模型；仪表盘 Mihomo 卡片展示真实二进制状态。
- **验证**：
  - 二进制 `-v`：`Mihomo Meta v1.19.35 windows amd64 with go1.26.12 ...`，SHA-256 `ae3ac5ffb692123e0ab06a0a2620a73381d945a5222ed9c3a843038e0c203db0`。
  - `cargo check`：0 warning；`cargo test`：4 passed。
  - `pnpm typecheck`、`pnpm build`：通过（JS 420.27 kB，CSS 40.27 kB）。
  - `pnpm tauri dev`：启动成功，窗口 Responding=True；界面未做像素级核验。
- **遗留**：I-006（镜像下载来源）、I-007（二进制版本管理方式）。

---

## P0-001 · 2026-12-22 · P0 工程初始化

- **任务卡**：`.agent/tasks/P0-001-init.md`
- **范围**：
  - 环境检查与工具链补齐（用户批准）：pnpm 10.26.0（corepack）、Rust 1.100.1 stable-x86_64-pc-windows-msvc（rustup）、用户级 cargo 镜像 `~/.cargo/config.toml`（rsproxy）。
  - Tauri 2 + React 19.3 + TypeScript 6.0（strict）+ Vite 8.4 工程初始化（`create-tauri-app@4.7.5` react-ts 模板改造）。
  - Tailwind CSS 4.3 + shadcn/ui（new-york / neutral / 蓝色强调）+ Lucide；8 个基础 UI 组件。
  - 目录结构：`src/{app,components/{ui,layout,common,charts},features/*,hooks,stores,services,types,utils}`、`src-tauri/{binaries,capabilities,migrations,src/{commands,core,mihomo,system,chain,database,security,models}}`。
  - 主窗口布局（AppShell = Sidebar + TopBar + 主内容区）、Hash 路由（8 模块 + 404）、明暗主题（默认深色）、可折叠侧边栏（Zustand persist）。
  - Rust 模块边界 + `get_app_info` / `get_backend_health` 两个真实 IPC 命令；仪表盘"桌面后端"卡片展示真实返回值与运行时长，其余模块为零演示数据占位页。
  - `tauri.conf.json`：窗口 1280×800（最小 1024×680）、显式 `csp`/`devCsp`；`capabilities/default.json` 仅 `core:default`；移除 `tauri-plugin-opener`。
  - 文档：`AGENTS.md`、`README.md`、`.agent/{project,architecture,decisions,current-task,completed,issues}.md`、`.agent/tasks/P0-001-init.md`。
- **验证**：
  - `pnpm install`：成功（pnpm 10.26.0）。
  - `pnpm typecheck`：通过（tsc 6.0.3，strict）。
  - `pnpm build`：通过，产出 `dist/index.html`（0.43 kB）、CSS 37.98 kB（gzip 7.47 kB）、JS 415.91 kB（gzip 131.65 kB）。
  - `cargo check`：通过（首次 2m31s，0 error / 0 warning；含清理 `reqwest` 未使用告警与 `AppError` 预留变体告警后复跑 17s）。
  - `cargo build`：通过（2m25s，MSVC 链接成功，生成 `lanbridge.exe` / `lanbridge_lib`）。
  - `pnpm tauri dev`：通过 —— Vite `http://localhost:1420` 返回 200；`lanbridge.exe` 窗口标题 `LanBridge`、`Responding=True`、工作集约 73 MB、WebView2 子进程 6 个；验证后已手动结束进程。
  - 工具链补充：用户手动安装 Visual Studio 生成工具 2022（17.14.47）于 `D:\mvs\buildtools`（MSVC 14.44.35207 + Windows SDK 10.0.26100），rustc 自动发现，无需额外链接器配置。
- **遗留**：I-002（crates.io 镜像为机器级配置）、I-004（shadcn CLI 生成 `cn` 导入需手工修正）、I-005（3 个未使用 UI 组件）。P0 验收完成。
