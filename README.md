# LanBridge（岚桥）

Windows 10/11 x64 专业级网络代理客户端，基于 Tauri 2 + React 19 + Rust 构建，代理核心为 Mihomo。

> 完整产品需求与技术规范见 [`PROJECT_SPEC.md`](./PROJECT_SPEC.md)；开发规则与协作约定见 [`AGENTS.md`](./AGENTS.md)。

## 当前状态

- **阶段**：P0 完成，P1（Mihomo 核心集成）完成：P1-001 核心二进制检测、P1-002 运行配置生成与端口检查、P1-003 进程启停/状态/异常退出记录、P1-004 Controller API 客户端、P1-005 核心日志采集（脱敏 + 落盘轮转）与仪表盘/日志页前端集成；下一步 P2 基础代理
- **已具备**：桌面壳（Tauri 2）、主窗口布局（侧边栏 + 顶部状态栏 + 主内容区）、8 个模块路由与占位页、shadcn/ui + Tailwind 主题；Rust 模块边界与真实 IPC（`get_app_info`、`get_backend_health`、`get_mihomo_core_info`、`get_mihomo_ports`、`check_mihomo_ports`、`prepare_mihomo_config`、`start_mihomo`、`stop_mihomo`、`get_mihomo_status`、`get_mihomo_runtime_status`、`get_mihomo_logs`）；仪表盘真实核心启停与运行状态、最近核心日志、核心日志页
- **尚未实现**：代理/订阅/节点/规则/链式代理/连接/设置等业务功能（按阶段接入真实能力）；应用与操作日志、日志级别筛选/清空导出（后续任务，见 `.agent/issues.md` I-011）

## 环境要求（Windows）

- Node.js ≥ 20（当前验证版本 v22.23.4）
- pnpm 10（通过 corepack 启用）
- Rust stable（`x86_64-pc-windows-msvc`）
- Visual Studio 2022 Build Tools（C++ 生成工具 + Windows SDK）
- WebView2 Runtime（Windows 11 自带；Windows 10 一般已随 Edge 安装）

## 快速开始

```bash
pnpm install          # 安装依赖
pnpm fetch:mihomo     # 下载并校验 Mihomo 核心二进制（不入库，克隆后首次需执行）
pnpm tauri dev        # 启动桌面开发窗口
pnpm build            # 前端生产构建（tsc + vite build）
pnpm typecheck        # TypeScript 类型检查
cd src-tauri && cargo check   # Rust 编译检查
```

## 目录结构

```text
├─ PROJECT_SPEC.md          产品需求与技术规范
├─ AGENTS.md                Agent / 开发者协作规则
├─ components.json          shadcn/ui 配置（new-york, neutral, 蓝色强调）
├─ src/                     前端（React 19 + TS + Tailwind v4）
│  ├─ app/                  App、Provider、Hash 路由
│  ├─ components/
│  │  ├─ ui/                shadcn/ui 组件
│  │  ├─ layout/            AppShell、Sidebar、TopBar
│  │  ├─ common/            PageHeader、ModulePlaceholder
│  │  └─ charts/            图表组件（预留）
│  ├─ features/             dashboard / proxies / profiles / rules / chains / connections / logs / settings
│  ├─ hooks/ stores/ services/ types/ utils/
├─ src-tauri/               Rust 桌面后端
│  ├─ binaries/             Mihomo Sidecar 存放目录（*.exe 不入库）
│  ├─ migrations/           SQLite 迁移目录（预留）
│  ├─ capabilities/         Tauri 最小权限能力
│  └─ src/
│     ├─ commands/          Tauri 命令白名单
│     ├─ core/              核心基础设施（错误类型等）
│     ├─ models/            跨层数据模型
│     ├─ mihomo/            核心集成（P1）
│     ├─ system/            系统集成（P2/P3）
│     ├─ chain/             链式代理（P4）
│     ├─ database/          数据层（P1/P2）
│     └─ security/          凭据与脱敏（P1/P2）
├─ scripts/
│  └─ fetch-mihomo.ps1      按固定版本 + SHA-256 下载 Mihomo 核心二进制
└─ .agent/                  项目管理文档（进度、架构、决策、问题）
```
