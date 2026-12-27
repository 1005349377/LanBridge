# 项目概况 — LanBridge（岚桥）

## 基本信息

| 项 | 内容 |
|---|---|
| 项目代号 | LanBridge（岚桥） |
| 产品定位 | Windows 专业级网络代理客户端（Advanced） |
| 首发平台 | Windows 10 / 11 x64 |
| 代理核心 | Mihomo（Sidecar 方式分发） |
| 当前版本 | 0.1.0（开发期） |
| 当前阶段 | P1 ✅ 完成并验收（含 P1-006 修复 I-017）；P2 ✅ 全部完成并通过验收（P2-001 ~ P2-004，2026-12-24）；P3 ✅ 全部完成并通过整体验收（P3-001 规则管理、P3-002 DNS 与 Fake-IP 设置、P3-003 进程分流、P3-004 TUN 模式、P3-005 开机启动与关闭行为、P3-006 系统托盘、P3-007 备份恢复与数据维护（阶段 A + B），2026-12-26；P3 整体验收 42/42、0 控制台错误）；P4 特色功能进行中（P4-001 链式代理与多级链路 ✅ 2026-12-26，端到端 34/34、单测 290 passed；P4-002 链路诊断与出口 IP 检测 ✅ 2026-12-26，端到端 21/21、单测 296 passed、68 命令；P4-003 DNS 诊断 ✅ 2026-12-27，端到端 25/25、单测 313 passed、69 命令；P4-004 连接监控 ✅ 2026-12-27，端到端 22/22、单测 320 passed、71 命令；P4-005 流量统计与 P4 验收待开始） |
| 需求来源 | `PROJECT_SPEC.md`（V1.0，唯一权威需求） |

## 产品目标

独立品牌、独立 UI、清晰分层架构的 Windows 代理客户端：稳定管理 Mihomo，真实控制 Windows 系统代理、节点、规则与网络连接；参考 Clash Verge Rev 的交互体验但不复制品牌与界面。

首期范围仅 Windows；不开发 macOS/Linux、账号系统、云端订阅平台、付费功能。

## 技术栈（已锁定，不得擅自替换）

- 桌面容器：Tauri 2
- 前端：React 19 + TypeScript（strict）+ Vite，React Router（Hash 路由）
- UI：Tailwind CSS v4 + shadcn/ui（new-york）+ Lucide
- 状态：Zustand（UI 偏好）+ TanStack Query（后端异步数据）
- 后端：Rust + Tokio + Reqwest + Serde，Tauri Commands IPC
- 本地数据库：SQLite（已引入：`rusqlite 0.44` bundled + 内嵌迁移，P2-001；数据库文件 `<app_data_dir>/lanbridge.db`）
- 代理内核：Mihomo（规划，P1 接入）

## 阶段划分

| 阶段 | 主题 | 状态 |
|---|---|---|
| P0 | 工程初始化 | ✅ 完成（2026-12-22） |
| P1 | Mihomo 核心集成（Sidecar、启停、状态、Controller API、端口检查、日志） | ✅ 完成并验收（2026-12-22，P1-001 ~ P1-005；2026-12-24 P1-006 补充 Job Object 守护修复 I-017） |
| P2 | 基础代理（订阅/配置、节点、代理组、延迟测试、系统代理） | ✅ 全部完成并通过验收（2026-12-24，P2-001 数据层、P2-002 配置导入合并与备份、P2-003 代理运行时 / 延迟测试 / Selector 切换、P2-004 Windows 系统代理管理与恢复；整体验收 37/37） |
| P3 | 专业功能（规则、DNS、TUN、进程分流、开机启动、托盘、备份恢复） | ✅ 全部完成并通过整体验收（2026-12-26，端到端 42/42、单测 276 passed；P3-001 规则管理、P3-002 DNS 与 Fake-IP 设置、P3-003 进程分流 ✅ 2026-12-24；P3-004 TUN 模式、P3-005 开机启动与关闭行为、P3-006 系统托盘、P3-007-A 数据与维护（配置备份与版本管理、诊断导出） ✅ 2026-12-25；P3-007-B 配置恢复与分级重置 ✅ 2026-12-26；P3-ACCEPT 整体验收 ✅ 2026-12-26） |
| P4 | 特色功能（链式代理、链路诊断、出口 IP、连接监控、流量统计） | 🟡 进行中：P4-001 链式代理与多级链路 ✅ 完成（2026-12-26，端到端 34/34、单测 290 passed、schema 4）；P4-002 链路诊断与出口 IP 检测 ✅ 完成（2026-12-26，端到端 21/21、单测 296 passed、68 命令）；P4-003 DNS 诊断 ✅ 完成（2026-12-27，端到端 25/25、单测 313 passed、69 命令）；P4-004 连接监控 ✅ 完成（2026-12-27，端到端 22/22、单测 320 passed、71 命令）；P4-005 流量统计与 P4 验收待开始 |
| P5 | 发布与稳定性（安装包、自动更新、崩溃日志、迁移、安全审查） | 未开始 |

## 不可违反的约束

1. 前端不得绕过 Rust 访问 Mihomo Controller 或修改 Windows 系统设置。
2. 所有运行数据必须来自 Mihomo API 或真实网络检测；未实现功能只做占位并标明阶段，禁止演示数据冒充。
3. Controller 只监听 `127.0.0.1` + 随机 Secret。
4. 凭据（订阅 URL 凭据、密码、Secret）使用 DPAPI / Credential Manager 保存，日志必须脱敏。
5. 系统代理 / TUN 变更前记录原始状态，退出或失败时恢复；不以管理员权限长期运行 UI。
6. `dialer-proxy` 等链式代理能力必须先在真实 Mihomo 上验证再实现。
7. 不提前实现后续阶段功能。

## 本机开发环境（P0 实测）

- 项目工作目录：`E:\project\loom_pc`（2026-12-23 由 `D:\project\loom_pc` 迁移；E 盘约 353 GB 可用）

- OS：Windows 10 19045 x64
- Node.js：v22.23.4（WorkBuddy 内置运行时），npm 10.9.9
- pnpm：10.26.0（通过 corepack 启用）
- Rust：stable `x86_64-pc-windows-msvc`（rustup 用户级安装到 `~/.cargo`、`~/.rustup`）
- WebView2 Runtime：149.0.4022.98
- MSVC：Visual Studio 生成工具 2022（17.14.47），自定义安装在 `D:\mvs\buildtools`；MSVC 14.44.35207 + Windows SDK 10.0.26100。rustc 通过 vswhere / Setup Configuration 自动发现，无需配置 `rustc-linker`。
