# AGENTS.md — LanBridge（岚桥）开发指引

> 所有参与本项目的 Agent / 开发者开始工作前必须先读本文件。完整需求以 `PROJECT_SPEC.md` 为准。

## 1. 项目速览

- **产品**：LanBridge（岚桥），Windows 10/11 x64 专业级网络代理客户端（Advanced）。
- **代理内核**：Mihomo（Sidecar 分发，由 Rust 后端管理生命周期）。
- **当前阶段**：P1 Mihomo 核心集成已完成并验收（含 P1-006 Job Object 守护修复 I-017）；P2 基础代理全部完成并通过整体验收（P2-001 SQLite 数据层、P2-002 配置导入 / 合并 / 校验备份、P2-003 代理运行时 / 延迟测试 / Selector 切换、P2-004 Windows 系统代理管理与恢复，2026-12-24）；P3 专业功能全部完成并通过整体验收（P3-001 规则管理、P3-002 DNS 与 Fake-IP 设置、P3-003 进程分流完成 2026-12-24；P3-004 TUN 模式、P3-005 开机启动与关闭行为、P3-006 系统托盘完成 2026-12-25；P3-007 备份恢复与数据维护完成 2026-12-26；P3 整体验收 2026-12-26 端到端 42/42、0 控制台错误、单测 276 passed）；P4 特色功能全部完成并通过整体验收（P4-001 链式代理与多级链路 ✅ 2026-12-26，端到端 34/34、单测 290 passed；P4-002 链路诊断与出口 IP 检测 ✅ 2026-12-26，端到端 21/21、单测 296 passed、68 命令；P4-003 DNS 诊断 ✅ 2026-12-27，端到端 25/25、单测 313 passed、69 命令；P4-004 连接监控 ✅ 2026-12-27，端到端 22/22、单测 320 passed、71 命令；穿插修复 FIX-001（I-027 阶段标签 / I-025 诊断日志单行 / I-023 启动应用禁用检测）✅ 2026-12-27，端到端 13/13、单测 326 passed；P4-005 流量统计 ✅ 2026-12-27，端到端 22/22、单测 333 passed、72 命令、schema 5；P4-ACCEPT 整体验收 ✅ 2026-12-27，端到端 25/25、0 控制台错误、单测 333 passed、72 命令、schema 5）；P5 发布与稳定性全部完成并通过整体验收（P5-001 品牌图标、版本信息与安装包基础配置 ✅ 2026-12-27，`pnpm check:version`、单测 333 passed、`pnpm tauri build` exit 0，NSIS currentUser + SimpChinese/English、MSI zh-CN；P5-002 安装 / 升级 / 卸载生命周期 ✅ 2026-12-28，端到端 28/28、0 控制台错误、单测 342 passed、交付包重新构建并同步；P5-003 自动更新（应用 + 核心）与完整性校验 ✅ 2026-12-28，端到端 49/49、0 控制台错误、单测 363 passed、78 命令、交付包重新构建并同步；公开发布 v0.1.0 ✅ 2026-12-28（仓库转公开、MIT LICENSE、用户向 README、发布脚本 `scripts/publish-release.mjs`、GitHub Release `v0.1.0` 四资产）；P5-004 崩溃日志与稳定诊断 ✅ 完成（2026-12-28，端到端 24/24、无 FATAL、单测 372 passed、81 命令、交付包重新构建并同步）；P5-005 配置迁移与升级兼容 ✅ 完成（2026-12-28，端到端 39/39、无 FATAL、单测 384 passed、81 命令不变、交付包重新构建并同步）；P5-006 安全审查 ✅ 完成（2026-12-29，真实运行冒烟 8/8、0 控制台错误、单测 386 passed、81 命令不变、4 项加固修复、`pnpm audit` 0 漏洞、Cargo 442 包 1 条 informational（I-041）、交付包重新构建并同步）；P5 整体验收 ✅ 完成（2026-12-29，交付包 P5-006 构建端到端 21/21、0 控制台错误、无 FATAL、单测 386 passed、发布验收清单 15/15、任务卡 `.agent/tasks/P5-acceptance.md`、遗留 I-044 Windows 11 未本机实测，未重新打包与未重新发布 Release）。**P0 ~ P5 全部任务与整体验收完成。** v0.1.1 已发布（2026-12-29，GitHub Release `v0.1.1`：崩溃日志与稳定诊断、配置迁移与升级兼容、安全加固与侧边栏版本号修正；`release-notes/v0.1.1.md`）。I-035（MSI 卸载清理开机启动项与 `REMOVEAPPDATA=1` 删除应用数据）已完成（2026-12-29，WiX 片段 `wix/lifecycle.wxs` + 辅助模式 `--remove-app-data` / `--log-temp`，端到端 13/13、单测 387 passed；版本仍 0.1.1；2026-12-29 已刷新 v0.1.1 Release 的 MSI 资产为含 I-035 修复的新构建（setup / latest.json / .sig 不变，tag 前移，匿名校验 7/7，D-055），详见任务卡 `.agent/tasks/I-035-msi-cleanup.md`、`.agent/tasks/RELEASE-v0.1.1.md` 与 D-054 / D-055）。详见 `.agent/current-task.md`。
- **核心原则**：所有功能必须接入真实运行时能力；严禁用模拟数据、静态假数值或未生效的开关冒充已完成功能。

## 2. 每次任务的上下文加载规则

默认只读取以下内容，不要重复加载全部历史对话、全部日志或全部代码：

1. `AGENTS.md`（本文件）
2. `.agent/project.md`
3. `.agent/current-task.md`
4. `.agent/tasks/` 中当前任务对应的任务卡
5. 与当前任务直接相关的模块源码

需要背景时再按需查阅：`.agent/architecture.md`、`.agent/decisions.md`、`.agent/issues.md`、`.agent/completed.md`。

## 3. 技术栈（不得擅自替换）

| 层级 | 技术 |
|---|---|
| 桌面容器 | Tauri 2（Sidecar、能力最小化） |
| 前端 | React 19 + TypeScript（strict）+ Vite |
| UI | Tailwind CSS v4 + shadcn/ui（new-york，neutral + 蓝色强调）+ Lucide |
| 状态 | Zustand（客户端 UI 状态）+ TanStack Query（后端异步数据） |
| 路由 | React Router（HashRouter，适配 Tauri 自定义协议） |
| 桌面后端 | Rust + Tokio + Reqwest + Serde |
| 本地数据库 | SQLite（`rusqlite 0.44` bundled + `include_str!` 内嵌迁移，已引入） |
| 代理内核 | Mihomo |

## 4. 目录结构（摘要）

```text
├─ src/                        前端
│  ├─ app/                     入口、Provider、路由
│  ├─ components/{ui,layout,common,charts}/
│  ├─ features/<模块>/          dashboard proxies profiles rules chains connections logs settings
│  ├─ hooks/ stores/ services/ types/ utils/
├─ src-tauri/                  Rust 桌面后端
│  ├─ binaries/                Mihomo Sidecar（不入库，由 scripts/fetch-mihomo.ps1 下载）
│  ├─ migrations/              SQLite 迁移（P1/P2 起）
│  ├─ capabilities/            Tauri 权限能力
│  └─ src/{commands,core,mihomo,profiles,rules,dns,process,tun,basic,system,maintenance,chain,connections,compat,database,security,models}/
└─ .agent/                     项目管理文档（见第 7 节）
```

## 5. 常用命令

```bash
pnpm install            # 安装前端依赖
pnpm dev                # 仅启动 Vite（浏览器环境无 Tauri 后端，会显示"后端未连接"）
pnpm build              # tsc + vite 生产构建
pnpm typecheck          # tsc --noEmit
pnpm tauri dev          # 启动桌面窗口（P0 验收项）
pnpm tauri build        # 打包 Windows 安装包（P5）
cd src-tauri && cargo check   # Rust 编译检查（需 MSVC 工具链）
cd src-tauri && cargo test    # Rust 测试
```

> 本机环境提示：工作区位于 `E:\project\loom_pc`（原 D 盘项目已迁移删除，D 盘空间问题 I-018 已关闭），直接使用 E 盘默认 `src-tauri/target` 构建 / 测试即可；cargo / rustc 位于 `~/.cargo/bin`，若终端 PATH 未包含需手动加入；`reg.exe` 被本机安全策略拦截，注册表读写用系统 API / 脚本宿主；全量 `cargo test --lib` 与 pnpm 网络请求前清除 `HTTP_PROXY` / `HTTPS_PROXY` 等环境变量（见 `.agent/issues.md` I-016 / I-019）；本机系统代理原值 `127.0.0.1:7897`（Clash Verge），真实系统代理验证前后需核对恢复，且安全控件可能向 `ProxyOverride` 追加 `windows10.microdone.cn`（D-028 已兼容）。

## 6. 开发规则

### 6.1 任务驱动

- 一次只执行一个明确任务；不提前实现后续阶段功能，不做无关重构。
- 修改代码前先检查真实项目结构和相关实现，不凭摘要臆测。
- 遇到技术风险、需求冲突或需要重大架构调整时，先说明问题与建议，不擅自决定。
- 需要用户凭据、管理员授权或明确的系统级操作时，必须暂停并说明。

### 6.2 真实能力与占位

- 禁止伪造 API 响应、延迟、流量、状态或测试结果。
- 未实现模块仅提供占位页面，明确标注计划阶段，不展示演示数值。
- 确需占位代码时，注释明确写 `TODO(Px)` 并同步登记到 `.agent/issues.md`。

### 6.3 分层与安全红线

- 前端只能通过 `src/services/tauri.ts` 调用 Rust 白名单命令，**不得**直接访问 Mihomo Controller 或系统设置。
- Mihomo Controller 仅监听 `127.0.0.1` + 随机 Secret；禁止暴露到局域网/公网。
- 新 Tauri 命令必须注册到 `src-tauri/src/lib.rs` 的 `invoke_handler`；新增权限必须评估最小化。
- 凭据、订阅 URL、Secret、代理密码不得明文入库或写入日志；日志脱敏在 Rust 侧完成。
- 不以管理员权限长期运行 UI；系统代理 / TUN 变更前必须备份并可恢复。
- 重要配置变更前备份，校验失败保留上一个可用版本。

### 6.4 代码约定

- TypeScript 严格模式，禁止 `any`；路径别名统一 `@/*`。
- 组件按 `components/ui`（shadcn 生成）→ `components/layout|common` → `features/<模块>` 分层；单文件保持聚焦，逻辑抽到 hooks/services/stores。
- UI 文案使用简体中文；主题默认深色，同时保证浅色可用（只用语义色变量，不写死颜色值）。
- 所有异步操作需处理加载、成功、失败、空状态。
- Rust 模块按职责分层，命令层只做参数校验与编排，业务逻辑放在对应模块；错误统一 `AppError`。
- 新增 shadcn 组件后检查生成文件的 `cn` 导入路径是否为 `@/utils/cn`（CLI 可能生成错误路径）。

## 7. 文档更新要求

每个任务完成后必须更新：

- `.agent/current-task.md`：当前任务状态、进度、下一步。
- `.agent/completed.md`：追加已完成任务记录（编号、日期、结果、验证方式）。
- `.agent/issues.md`：新增/关闭问题与风险。
- 架构或技术决策变化时更新 `.agent/architecture.md`、`.agent/decisions.md`。

任务开工前，在 `.agent/tasks/` 下创建任务卡（编号、目标、范围、实施方案、验收标准、测试命令）。

## 8. 阶段路线

| 阶段 | 内容 | 状态 |
|---|---|---|
| P0 | 工程初始化：脚手架、布局路由、Rust 骨架、文档 | 已完成 |
| P1 | Mihomo 核心集成：Sidecar、启动/停止、状态、Controller API、端口检查、日志 | 已完成并验收（P1-001 ~ P1-005；P1-006 Job Object 守护 2026-12-24） |
| P2 | 基础代理：订阅/本地配置导入、节点切换、代理组、延迟测试、系统代理 | 已完成并通过验收（P2-001 ~ P2-004，2026-12-24） |
| P3 | 专业功能：规则、DNS、TUN、进程分流、开机启动、托盘、备份恢复 | ✅ 全部完成并通过整体验收（2026-12-26，端到端 42/42、单测 276 passed；P3-001 ~ P3-003 2026-12-24、P3-004 ~ P3-007 2026-12-25/26、P3-ACCEPT 2026-12-26） |
| P4 | 特色功能：链式代理、链路诊断、出口 IP、连接监控、流量统计 | ✅ 全部完成并通过整体验收（2026-12-27，端到端 25/25、0 控制台错误、单测 333 passed、72 命令、schema 5；P4-001 链式代理与多级链路 ✅ 2026-12-26；P4-002 链路诊断与出口 IP 检测 ✅ 2026-12-26；P4-003 DNS 诊断 ✅ 2026-12-27；P4-004 连接监控 ✅ 2026-12-27；FIX-001（I-027 / I-025 / I-023）✅ 2026-12-27；P4-005 流量统计 ✅ 2026-12-27；P4-ACCEPT 整体验收 ✅ 2026-12-27） |
| P5 | 发布与稳定性：安装包、图标、自动更新、崩溃日志、迁移、安全审查 | ✅ 全部完成并通过整体验收（2026-12-29，交付包 P5-006 构建端到端 21/21、0 控制台错误、单测 386 passed、发布验收清单 15/15；P5-001 品牌图标、版本信息与安装包基础配置 ✅ 完成（2026-12-27）；P5-002 安装 / 升级 / 卸载生命周期 ✅ 完成（2026-12-28，端到端 28/28、单测 342 passed、`--installer-cleanup` 辅助模式 + NSIS 钩子）；P5-003 自动更新（应用 + 核心）与完整性校验 ✅ 完成（2026-12-28，端到端 49/49、单测 363 passed、78 命令、Minisign 签名清单 + 核心镜像回退校验）；公开发布 v0.1.0 ✅ 完成（2026-12-28，仓库转公开、MIT LICENSE / README、发布脚本、GitHub Release）；P5-004 崩溃日志与稳定诊断 ✅ 完成（2026-12-28，端到端 24/24、无 FATAL、单测 372 passed、81 命令、交付包重新构建并同步）；P5-005 配置迁移与升级兼容 ✅ 完成（2026-12-28，端到端 39/39、无 FATAL、单测 384 passed、81 命令不变、`data_version.json` + 迁移前备份 + 兼容层、交付包重新构建并同步）；P5-006 安全审查 ✅ 完成（2026-12-29，真实运行冒烟 8/8、单测 386 passed、81 命令不变、4 项加固修复、交付包重新构建并同步）；P5 整体验收 ✅ 完成（2026-12-29，端到端 21/21、0 控制台错误、无 FATAL、单测 386 passed、发布验收清单 15/15、任务卡 `.agent/tasks/P5-acceptance.md`，遗留 I-044 Windows 11 未本机实测）；v0.1.1 ✅ 已发布（2026-12-29，GitHub Release `v0.1.1`，含 Sidebar 版本号动态化）；I-035 MSI 卸载清理与删除数据选项 ✅ 完成（2026-12-29，`wix/lifecycle.wxs` + `REMOVEAPPDATA=1` + 辅助模式 `--remove-app-data` `--log-temp`，端到端 13/13、单测 387 passed；2026-12-29 刷新 v0.1.1 Release MSI 资产，D-055） |
