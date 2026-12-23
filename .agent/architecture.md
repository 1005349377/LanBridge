# 架构说明 — LanBridge

> 当前文档描述 P2-001 完成时的真实代码结构；后续任务随实现更新。

## 1. 三层架构

```text
┌─────────────────────────────────────────────────────────┐
│ React 前端层 (src/)                                      │
│  UI / 交互 / 状态；只通过 services/tauri.ts 调用命令       │
└───────────────────────┬─────────────────────────────────┘
                        │ Tauri IPC（白名单命令）
┌───────────────────────▼─────────────────────────────────┐
│ Rust 桌面服务层 (src-tauri/src/)                          │
│  commands（白名单）→ 业务模块（mihomo/system/chain/...）    │
│  统一负责：Mihomo 生命周期、配置生成、Controller API、      │
│  系统代理、TUN、SQLite、安全与日志                         │
└───────────────────────┬─────────────────────────────────┘
                        │ Sidecar 进程 + 127.0.0.1 API（P1+）
┌───────────────────────▼─────────────────────────────────┐
│ Mihomo 核心层（P1 接入）                                   │
└─────────────────────────────────────────────────────────┘
```

## 2. 前端结构（P1-005 实际；P2-001 未改前端源码，仅 `pnpm remove cn`）

| 路径 | 职责 |
|---|---|
| `src/main.tsx` | 挂载 React 根节点，引入全局样式 |
| `src/app/App.tsx` | 应用根组件：同步主题 + 挂载 Provider 与 Router |
| `src/app/providers.tsx` | TanStack Query `QueryClient`（retry=false, refetchOnWindowFocus=false, staleTime=10s） |
| `src/app/router.tsx` | `createHashRouter`：`/` → AppShell，子路由 8 个模块 + 404 |
| `src/app/NotFoundPage.tsx` | 404 占位 |
| `src/components/ui/` | shadcn/ui 生成组件：button/badge/card/separator/skeleton/input/scroll-area/tooltip |
| `src/components/layout/AppShell.tsx` | 主窗口骨架：Sidebar + TopBar + `<Outlet/>` 主内容区 |
| `src/components/layout/Sidebar.tsx` | 左侧导航：品牌区、分组导航（代理工作台 / 系统）、阶段标识；支持折叠 |
| `src/components/layout/TopBar.tsx` | 顶部状态栏：侧边栏开关、当前页标题、后端连接状态、主题切换 |
| `src/components/layout/nav-items.ts` | 导航配置（路径、标题、图标、计划阶段）——单一数据源 |
| `src/components/common/PageHeader.tsx` | 页头（标题/描述/徽标/操作区） |
| `src/components/common/ModulePlaceholder.tsx` | 未实现模块占位：仅展示计划能力，声明无演示数据 |
| `src/features/dashboard/DashboardPage.tsx` | 仪表盘：接入真实后端信息、核心二进制检测、核心控制与最近核心日志 |
| `src/features/dashboard/CoreControlCard.tsx` | 核心启停：启动/停止按钮、运行状态横幅、PID/运行时长/Controller 可达/版本一致/配置摘要、上次退出记录（手动停止/异常） |
| `src/features/dashboard/RecentLogsCard.tsx` | 最近 12 条真实核心日志、落盘错误提示、日志文件路径与大小、跳转日志页 |
| `src/features/logs/LogsPage.tsx` | 核心日志页：最近 500 条、2s 自动刷新开关、关键词过滤、落盘路径/大小、加载/失败/空/无匹配状态 |
| 其余 `src/features/<模块>/` | 仅占位（声明计划阶段，无演示数据） |
| `src/hooks/` | `use-theme`、`use-app-info`、`use-backend-health`、`use-mihomo-core`、`use-mihomo-status`（2s）、`use-mihomo-runtime`（2.5s）、`use-mihomo-logs`（2s）、`use-mihomo-control`（start/stop mutation，`onSettled` 刷新状态/运行状态/日志） |
| `src/stores/app-store.ts` | Zustand + persist：`theme`、`sidebarCollapsed`（localStorage key `lanbridge-ui`） |
| `src/services/tauri.ts` | IPC 唯一入口：`isTauriRuntime()`、`getAppInfo()`、`getBackendHealth()`、`getMihomoCoreInfo()`、`getMihomoStatus()`、`getMihomoRuntimeStatus()`、`startMihomo()`、`stopMihomo()`、`getMihomoLogs()` |
| `src/types/app.ts` / `src/types/mihomo.ts` | 与 Rust 返回结构对应的 TS 类型（含 `MihomoLogEntry`、`MihomoLogsReport`、`MihomoRuntimeStatus` 等） |
| `src/utils/cn.ts` / `error.ts` / `format.ts` | 类名合并；IPC 错误提取（`getErrorMessage`）；运行时长/字节/时间格式化 |
| `src/index.css` | Tailwind v4 入口、shadcn 语义变量（neutral + 蓝色强调、明暗双主题、状态色） |

### 状态分工

- **Zustand**：纯客户端 UI 偏好（主题、侧边栏折叠），持久化到 localStorage。
- **TanStack Query**：所有来自 Rust 后端的异步数据，不做本地副本写回。
- 业务数据后续统一由 Rust 为唯一事实来源；SQLite 只存业务元数据与设置。
- **P2-001 现状**：前端依赖已移除未使用的 `cn 0.5.2`；配置元数据 4 个命令（`list_profiles` 等）已注册但尚未接入任何页面，`ProfilesPage` 仍为占位，P2-002 接入。

### 路由表

| 路径 | 页面 | 计划阶段 |
|---|---|---|
| `/dashboard` | 仪表盘 | P1（真实后端信息、核心二进制检测、核心启停与运行状态、最近核心日志） |
| `/proxies` | 代理 | P2 |
| `/profiles` | 配置 | P2 |
| `/rules` | 规则 | P3 |
| `/chains` | 链式代理 | P4 |
| `/connections` | 连接 | P4 |
| `/logs` | 日志 | P1（核心日志已接入；应用/操作日志后续接入） |
| `/settings` | 设置 | P2 起逐步开放 |

## 3. Rust 桌面服务层（P2-001 实际）

```text
src-tauri/
├─ migrations/0001_init.sql  初始 Schema：schema_migrations、profiles、app_settings、部分唯一索引
├─ src/
├─ main.rs            仅调用 lanbridge_lib::run()（release 隐藏控制台）
├─ lib.rs             Builder：manage(MihomoProcessManager) + setup 解析 app_data_dir 并 Database::open → manage(Database)（失败中止启动）+ invoke_handler；RunEvent::Exit 清理子进程
├─ commands/
│  ├─ mod.rs          命令白名单说明
│  ├─ app.rs          get_app_info（应用元数据）、get_backend_health（运行时长）
│  ├─ mihomo.rs       get_mihomo_core_info、get_mihomo_ports、check_mihomo_ports、prepare_mihomo_config、start_mihomo、stop_mihomo、get_mihomo_status、get_mihomo_runtime_status、get_mihomo_logs
│  └─ profiles.rs     list_profiles、rename_profile、set_enabled_profile、delete_profile（P2-001）
├─ core/
│  ├─ error.rs        AppError（thiserror）+ AppResult；Serialize 输出脱敏字符串；含 Database 变体（前缀「数据错误：」）
│  └─ time.rs         统一 now_ms()（Unix 毫秒）
├─ models/
│  ├─ app_info.rs     AppInfo、BackendHealth（camelCase 序列化）
│  ├─ mihomo.rs       MihomoCoreInfo/MihomoCoreStatus、MihomoPorts、PortRole、PortCheckItem/Report、MihomoConfigInfo、MihomoStatus、MihomoExitInfo、ControllerVersion、MihomoRuntimeConfig、MihomoRuntimeStatus、MihomoLogStream、MihomoLogEntry、MihomoLogsReport
│  └─ profile.rs      ProfileSourceType、ProfileRecord（内部）、ProfileSummary（IPC，不含 credential_ref）、DeletedProfile
├─ mihomo/binary.rs   Sidecar 定位、SHA-256 校验、`-v` 版本探测（`hidden_command` 隐藏控制台）
├─ mihomo/config.rs   运行配置 YAML 生成、随机 Secret、复用与原子写入
├─ mihomo/ports.rs    `127.0.0.1` 端口真实 bind 探测
├─ mihomo/process.rs  MihomoProcessManager：启动/停止/状态、管道读取 → 脱敏 → LogStore、退出监控（200ms 轮询）、退出清理、内部 `controller_credentials()`、`logs(limit)`
├─ mihomo/controller.rs  ControllerClient：固定回环基址 + Bearer Secret，`/version`、`/configs`（白名单字段）；`ControllerError` 分类与脱敏
├─ mihomo/runtime.rs  query_runtime：进程状态 + Controller API → MihomoRuntimeStatus（就绪判定、失败复查）
├─ mihomo/logs.rs     LogStore：内存环形缓冲（500 条，seq/timestampMs/stream/message）+ 追加落盘 `logs/core.log` + 2 MiB 轮转（`core.log.1`）；落盘失败记 `fileError` 不阻断内存缓冲；`prepare_for_run` 每次启动清空缓冲、保留文件；`report(limit)` 默认 200 / 上限 500
├─ mihomo/mod.rs      P1 模块入口
├─ database/
│  ├─ mod.rs          Database（Mutex<Connection>，foreign_keys=ON、WAL、busy_timeout=5s）、DatabaseError（Io/Constraint/Sqlite/InvalidInput/NotFound/SchemaTooNew）
│  ├─ migrations.rs   内嵌迁移列表（include_str!）、schema_migrations 幂等执行、逐版本事务、拒绝高版本数据库
│  └─ profiles.rs     NewProfile、名称校验（trim、1–120 字符）、insert/get/list/rename/delete/set_enabled/update_source_state/update_file_path；事务内唯一启用 + 部分唯一索引兜底
├─ system/mod.rs      P2/P3 占位：系统代理、TUN、开机启动、托盘
├─ chain/mod.rs       P4 占位：链式代理（先验证 dialer-proxy）
└─ security/mod.rs    P1/P2 入口；`redact.rs`：统一日志脱敏（ANSI/控制字符去除、已知 Secret 替换、URL 凭据、敏感键值/认证头/JSON、Bearer token，单行上限 2000 字符）；DPAPI 凭据留 P2-002
```

### 日志管道（P1-005）

1. 核心 stdout/stderr 分别由读取线程按行读取。
2. 每行先经 `security::redact::sanitize_log_line(raw, known_secrets)`：去除 ANSI/控制字符 → 替换当前 Secret 为 `***` → 脱敏 URL 用户信息、敏感键值（token/secret/password/authorization/cookie/...）、独立 Bearer token → 截断到 2000 字符。
3. `LogStore::record`：追加写入 `<data_dir>/mihomo/logs/core.log`（UTF-8 文本，超 2 MiB 轮转为 `core.log.1`），同时进入内存环形缓冲；写失败记录 `fileError` 并继续保留内存数据。
4. 前端通过 `get_mihomo_logs(limit)` 读取内存缓冲快照（`MihomoLogsReport`，含 `entries`、`totalBuffered`、`limit`、`logFilePath`、`logFileSizeBytes`、`logFileError`、`capturedAtMs`）；只读内存，不解析历史文件（I-011）。

### IPC 契约（P2-001）

| 命令 | 入参 | 返回 | 说明 |
|---|---|---|---|
| `get_app_info` | 无 | `AppInfo { name, version, phase, os, arch, debug }` | 编译期元数据 + 运行平台 |
| `get_backend_health` | 无 | `BackendHealth { status: "ok", service, uptimeSecs }` | 后端进程真实运行时长 |
| `get_mihomo_core_info` | 无 | `MihomoCoreInfo { status, available, expectedVersion, version, versionLine, tags, path, binarySizeBytes, sha256, checksumOk, sourceUrl, message }` | 核心二进制真实检测；非就绪时通过 `status`/`message` 描述，不执行未通过校验的文件 |
| `get_mihomo_ports` | 无 | `MihomoPorts { http, socks, mixed, controller }` | 当前端口配置（P1 固定默认值） |
| `check_mihomo_ports` | 无 | `PortCheckReport { allAvailable, items: [{ role, port, available, message }] }` | 对默认端口做真实 `127.0.0.1` bind 探测 |
| `prepare_mihomo_config` | 无（后端用 `AppHandle` 解析数据目录） | `MihomoConfigInfo { configPath, workingDir, generated, ready, ports, controllerListen, mode, logLevel, portCheck, message }` | 生成/更新运行配置并检查端口；**不返回 Secret** |
| `start_mihomo` | 无（`AppHandle` 解析数据目录） | `AppResult<MihomoStatus>` | 校验核心 → 写配置 → 检查端口 → 隐藏窗口启动；500 ms 内立即退出返回带脱敏日志的错误；已运行时返回错误 |
| `stop_mihomo` | 无 | `AppResult<MihomoStatus>` | 强制终止并等待退出（幂等：未运行直接返回状态）；`lastExit.unexpected=false` |
| `get_mihomo_status` | 无 | `MihomoStatus { running, pid, startedAtMs, uptimeSecs, workingDir, configPath, controllerListen, lastExit }` | 当前运行状态与最近一次退出信息（`lastExit { timestampMs, exitCode, unexpected, message, recentLogs }`）；不含 Secret |
| `get_mihomo_runtime_status` | 无（`AppHandle` 解析托管状态） | `MihomoRuntimeStatus { processRunning, ready, controllerReachable, pid, uptimeSecs, controllerListen, version, meta, versionMatchesExpected, config, checkedAtMs, message }` | async；进程未运行时不发请求；仅 Rust 侧携带 Secret 访问回环 `/version`、`/configs`（config 为白名单字段子集）；`ready` 要求进程存活且两接口均成功；失败走 `message`，返回与错误均不含 Secret |
| `get_mihomo_logs` | `limit?: number`（缺省 200，0 取默认，上限 500） | `MihomoLogsReport { entries: [{ seq, timestampMs, stream: "stdout"\|"stderr", message }], totalBuffered, limit, logFilePath, logFileSizeBytes, logFileError, capturedAtMs }` | 同步返回内存环形缓冲最近 `limit` 条（已脱敏），并附带落盘文件路径/大小与落盘错误；不读取历史文件 |
| `list_profiles` | 无 | `ProfileSummary[]`（按 `createdAt`、插入顺序升序） | 配置元数据列表；`ProfileSummary` 为 camelCase，含 `hasCredential`，**不含** `credentialRef` |
| `rename_profile` | `id: string`, `name: string` | `ProfileSummary` | 名称 trim 后 1–120 字符；空名/超长/不存在返回可读错误 |
| `set_enabled_profile` | `id: string`, `enabled: boolean` | `ProfileSummary` | 启用时事务内停用其余配置（全表最多 1 个启用）；不存在报错并回滚 |
| `delete_profile` | `id: string` | `DeletedProfile { id, filePath: string \| null }` | 仅删元数据并返回源文件相对路径，磁盘文件由 P2-002 清理 |

### 安全配置

- `capabilities/default.json`：仅 `core:default`，不开放 shell / fs / http 等插件权限；无 `tauri-plugin-opener`。
- `tauri.conf.json`：`app.security.csp` 与 `devCsp` 均显式配置；窗口 label `main`。
- 依赖：`tauri 2`、`serde`、`serde_json`、`thiserror 2`、`tokio 1`、`sha2 0.10`、`getrandom 0.2`、`reqwest 0.12`（`default-features = false`，`json` + `rustls-tls`，P1-004 起用于 Controller API，见 D-006、D-011、D-021）、`rusqlite 0.44`（`bundled`，内置 SQLite，P2-001 起，见 D-023）、`uuid 1.30`（`v4`，P2-001 起）；未引入 `tauri-plugin-sql`。

## 4. 数据流（P0 示例：后端状态展示）

1. `TopBar` / `DashboardPage` 调用 `useAppInfo()` → `services/tauri.ts#getAppInfo()` → `invoke("get_app_info")`。
2. Rust `commands::app::get_app_info` 返回 `AppInfo`。
3. 浏览器环境（`pnpm dev` 直接打开）无 `__TAURI_INTERNALS__`，`services/tauri.ts` 抛出可读错误，UI 显示"后端未连接"，不做伪成功。

### 运行状态查询（P1-004 后端 + P1-005 前端已接入）

1. 前端调用 `get_mihomo_runtime_status` → Rust `runtime::query_runtime`。
2. 进程未运行：直接返回 `processRunning=false, ready=false, message="Mihomo 核心未运行"`，不发 HTTP。
3. 进程运行中：从进程管理器内部取监听地址与 Secret，向 `http://127.0.0.1:<controller>` 发送带 `Authorization: Bearer` 头的 `/version`、`/configs`；`/configs` 只解析白名单字段。
4. 合并为不含 Secret 的 `MihomoRuntimeStatus`；失败后复查进程状态，避免核心刚退出时的误导提示。

### 仪表盘控制与日志（P1-005 前端数据流）

1. `CoreControlCard` 读取 `useMihomoStatus()`（2s）与 `useMihomoRuntime()`（2.5s）；启动/停止按钮调用 `useStartMihomo()` / `useStopMihomo()`，成功后 `onSettled` 只 invalidate `["mihomo","status"|"runtime-status"|"logs"]`，不触发核心二进制 SHA-256 重检。
2. `RecentLogsCard`（仪表盘，12 条）与 `LogsPage`（500 条）读取 `useMihomoLogs()`（2s，可手动关闭自动刷新），数据直接来自 `get_mihomo_logs`。
3. 所有失败通过 `getErrorMessage` 转为可读文案展示，不伪造成功状态。

### 配置元数据数据流（P2-001，前端尚未接入）

1. 应用启动：`lib.rs` 的 `setup` 解析 `app_data_dir` → `Database::open`（创建目录与 `lanbridge.db`、WAL / foreign_keys、执行内嵌迁移）→ `app.manage(Database)`；数据目录或数据库失败时启动中止并给出可读错误。
2. 前端（P2-002 起）经 `services/tauri.ts` 调用 `list_profiles` / `rename_profile` / `set_enabled_profile` / `delete_profile`；命令只做编排，SQL 与事务在 `database::profiles`。
3. 仓储返回内部 `ProfileRecord`（含 `credential_ref`），命令层转为 `ProfileSummary`（仅 `hasCredential`）后返回；前端拿不到凭据引用实体值。
4. 启用切换在单个 SQLite 事务中完成，另有部分唯一索引兜底；错误经 `AppError::Database` 输出「数据错误：…」可读文本，不回传 SQL 参数。

## 5. 构建与打包

- 开发：`pnpm tauri dev`（Vite 固定端口 1420，Rust debug 构建）。
- 前端构建：`pnpm build` → `dist/`。
- 打包配置：`bundle.active = true`，`targets = "all"`（P5 阶段细化 Windows 安装包配置）。
- `src-tauri/binaries/mihomo-x86_64-pc-windows-msvc.exe`：固定的 Mihomo v1.19.35 Sidecar（SHA-256 见 `mihomo/binary.rs`）；`bundle.externalBin = ["binaries/mihomo"]`；**不纳入 Git**（`.gitignore` 忽略 `*.exe`），克隆后用 `scripts/fetch-mihomo.ps1`（`pnpm fetch:mihomo`）按固定版本 + SHA-256 下载。
- 运行时数据：`<app_data_dir>/lanbridge.db`（SQLite，WAL 模式，伴有 `-wal` / `-shm`；仅本机，不纳入 Git）；`<app_data_dir>/mihomo/config.yaml`（仅本机，不纳入 Git）；核心日志 `<app_data_dir>/mihomo/logs/core.log`（及轮转文件 `core.log.1`，仅本机，不纳入 Git）。
- `src-tauri/migrations/0001_init.sql` 为当前初始 Schema，新迁移按版本递增新增文件并在 `database/migrations.rs` 的 `MIGRATIONS` 中登记。
