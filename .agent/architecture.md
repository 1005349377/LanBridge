# 架构说明 — LanBridge

> 当前文档描述 P1-004 完成时的真实代码结构；后续任务随实现更新。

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

## 2. 前端结构（P0 实际）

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
| `src/features/<模块>/<Name>Page.tsx` | 8 个模块页面（Dashboard 已接入真实后端信息，其余为占位） |
| `src/hooks/` | `use-theme`（主题同步）、`use-app-info`、`use-backend-health`、`use-mihomo-core`（核心二进制检测） |
| `src/stores/app-store.ts` | Zustand + persist：`theme`、`sidebarCollapsed`（localStorage key `lanbridge-ui`） |
| `src/services/tauri.ts` | IPC 唯一入口：`isTauriRuntime()`、`getAppInfo()`、`getBackendHealth()`、`getMihomoCoreInfo()` |
| `src/types/app.ts` / `src/types/mihomo.ts` | 与 Rust 返回结构对应的 TS 类型 |
| `src/utils/cn.ts` | `clsx` + `tailwind-merge` |
| `src/index.css` | Tailwind v4 入口、shadcn 语义变量（neutral + 蓝色强调、明暗双主题、状态色） |

### 状态分工

- **Zustand**：纯客户端 UI 偏好（主题、侧边栏折叠），持久化到 localStorage。
- **TanStack Query**：所有来自 Rust 后端的异步数据，不做本地副本写回。
- 业务数据后续统一由 Rust 为唯一事实来源；SQLite 只存业务元数据与设置。

### 路由表

| 路径 | 页面 | 计划阶段 |
|---|---|---|
| `/dashboard` | 仪表盘 | P1（已接入后端信息与核心二进制检测，进程/运行状态逐步接入） |
| `/proxies` | 代理 | P2 |
| `/profiles` | 配置 | P2 |
| `/rules` | 规则 | P3 |
| `/chains` | 链式代理 | P4 |
| `/connections` | 连接 | P4 |
| `/logs` | 日志 | P1 |
| `/settings` | 设置 | P2 起逐步开放 |

## 3. Rust 桌面服务层（P1-004 实际）

```text
src-tauri/src/
├─ main.rs            仅调用 lanbridge_lib::run()（release 隐藏控制台）
├─ lib.rs             Builder + manage(MihomoProcessManager) + invoke_handler；RunEvent::Exit 清理子进程
├─ commands/
│  ├─ mod.rs          命令白名单说明
│  ├─ app.rs          get_app_info（应用元数据）、get_backend_health（运行时长）
│  └─ mihomo.rs       get_mihomo_core_info、get_mihomo_ports、check_mihomo_ports、prepare_mihomo_config、start_mihomo、stop_mihomo、get_mihomo_status、get_mihomo_runtime_status
├─ core/error.rs      AppError（thiserror）+ AppResult；Serialize 输出脱敏字符串
├─ models/app_info.rs AppInfo、BackendHealth（camelCase 序列化）
├─ models/mihomo.rs   MihomoCoreInfo/MihomoCoreStatus、MihomoPorts、PortRole、PortCheckItem/Report、MihomoConfigInfo、MihomoStatus、MihomoExitInfo、ControllerVersion、MihomoRuntimeConfig、MihomoRuntimeStatus
├─ mihomo/binary.rs   Sidecar 定位、SHA-256 校验、`-v` 版本探测（`hidden_command` 隐藏控制台）
├─ mihomo/config.rs   运行配置 YAML 生成、随机 Secret、复用与原子写入
├─ mihomo/ports.rs    `127.0.0.1` 端口真实 bind 探测
├─ mihomo/process.rs  MihomoProcessManager：启动/停止/状态、管道读取与脱敏环形日志、退出监控（200ms 轮询）、退出清理、内部 `controller_credentials()`
├─ mihomo/controller.rs  ControllerClient：固定回环基址 + Bearer Secret，`/version`、`/configs`（白名单字段）；`ControllerError` 分类与脱敏
├─ mihomo/runtime.rs  query_runtime：进程状态 + Controller API → MihomoRuntimeStatus（就绪判定、失败复查）
├─ mihomo/mod.rs      P1 模块入口；日志持久化待 P1-005 实现
├─ system/mod.rs      P2/P3 占位：系统代理、TUN、开机启动、托盘
├─ chain/mod.rs       P4 占位：链式代理（先验证 dialer-proxy）
├─ database/mod.rs    P1/P2 占位：SQLite + migrations
└─ security/mod.rs    P1/P2 占位：DPAPI / 凭据 / 日志脱敏
```

### IPC 契约（P1-004）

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
| `get_mihomo_runtime_status` | 无（`AppHandle` 解析托管状态） | `MihomoRuntimeStatus { processRunning, ready, controllerReachable, pid, uptimeSecs, controllerListen, version, meta, versionMatchesExpected, config, checkedAtMs, message }` | async；进程未运行时不发请求；仅 Rust 侧携带 Secret 访问回环 `/version`、`/configs`（config 为白名单字段子集）；`ready` 要求进程存活且两接口均成功；失败走 `message`，返回与错误均不含 Secret；前端接入见 P1-005 |

### 安全配置

- `capabilities/default.json`：仅 `core:default`，不开放 shell / fs / http 等插件权限；无 `tauri-plugin-opener`。
- `tauri.conf.json`：`app.security.csp` 与 `devCsp` 均显式配置；窗口 label `main`。
- 依赖：`tauri 2`、`serde`、`serde_json`、`thiserror 2`、`tokio 1`、`sha2 0.10`、`getrandom 0.2`、`reqwest 0.12`（`default-features = false`，`json` + `rustls-tls`，P1-004 起用于 Controller API，见 D-006、D-011、D-021）。

## 4. 数据流（P0 示例：后端状态展示）

1. `TopBar` / `DashboardPage` 调用 `useAppInfo()` → `services/tauri.ts#getAppInfo()` → `invoke("get_app_info")`。
2. Rust `commands::app::get_app_info` 返回 `AppInfo`。
3. 浏览器环境（`pnpm dev` 直接打开）无 `__TAURI_INTERNALS__`，`services/tauri.ts` 抛出可读错误，UI 显示"后端未连接"，不做伪成功。

### 运行状态查询（P1-004 后端已提供，前端 P1-005 接入）

1. 前端调用 `get_mihomo_runtime_status` → Rust `runtime::query_runtime`。
2. 进程未运行：直接返回 `processRunning=false, ready=false, message="Mihomo 核心未运行"`，不发 HTTP。
3. 进程运行中：从进程管理器内部取监听地址与 Secret，向 `http://127.0.0.1:<controller>` 发送带 `Authorization: Bearer` 头的 `/version`、`/configs`；`/configs` 只解析白名单字段。
4. 合并为不含 Secret 的 `MihomoRuntimeStatus`；失败后复查进程状态，避免核心刚退出时的误导提示。

## 5. 构建与打包

- 开发：`pnpm tauri dev`（Vite 固定端口 1420，Rust debug 构建）。
- 前端构建：`pnpm build` → `dist/`。
- 打包配置：`bundle.active = true`，`targets = "all"`（P5 阶段细化 Windows 安装包配置）。
- `src-tauri/binaries/mihomo-x86_64-pc-windows-msvc.exe`：固定的 Mihomo v1.19.35 Sidecar（SHA-256 见 `mihomo/binary.rs`）；`bundle.externalBin = ["binaries/mihomo"]`；**不纳入 Git**（`.gitignore` 忽略 `*.exe`），克隆后用 `scripts/fetch-mihomo.ps1`（`pnpm fetch:mihomo`）按固定版本 + SHA-256 下载。
- 运行时数据：`<app_data_dir>/mihomo/config.yaml`（`%APPDATA%\com.lanbridge.desktop\mihomo\config.yaml`），仅本机，不纳入 Git。
- `src-tauri/migrations/` 预留给 SQLite 迁移。
