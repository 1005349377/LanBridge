# P0-001 · 工程初始化

| 项 | 内容 |
|---|---|
| 编号 | P0-001 |
| 阶段 | P0 |
| 状态 | ✅ 完成（2026-12-22，含 MSVC 就绪后的 Rust 编译与桌面启动复验） |
| 开始日期 | 2026-12-22 |

## 目标

搭建 LanBridge 可运行的工程骨架：Tauri 2 + React 19 + TypeScript + Vite；Tailwind + shadcn/ui + Lucide；目录结构、主布局、侧边栏、基础路由；Rust 模块边界与最小可编译骨架；项目管理文档。

## 范围

- 做：环境检查、工程初始化、UI 基础、目录/路由/布局、Rust 骨架与 2 个真实命令、AGENTS.md 与 `.agent/` 文档、前端构建检查。
- 不做：Mihomo 接入、代理节点、订阅、链式代理及任何 P1+ 功能。

## 实施方案（实际执行）

1. 检查环境，发现缺少 pnpm / Rust / MSVC，经用户确认后安装 pnpm（corepack）与 Rust（rustup stable-msvc）。
2. 用 `create-tauri-app@4.7.5`（react-ts 模板，Tauri 2）生成基线，迁入项目根目录并清理模板示例代码与 `tauri-plugin-opener`。
3. 安装前端依赖：react-router-dom、zustand、@tanstack/react-query、lucide-react、cva/clsx/tailwind-merge、tailwindcss v4、@tailwindcss/vite、tw-animate-css、@types/node、radix-ui（shadcn 组件依赖）。
4. 配置 Tailwind v4（`src/index.css` 语义变量 + 明暗主题）、`components.json`（new-york / neutral）、路径别名 `@/*`、shadcn CLI 添加 8 个基础组件并修正 `cn` 导入路径。
5. 实现 `src/app`（App / providers / router / NotFound）、布局（AppShell / Sidebar / TopBar）、通用组件（PageHeader / ModulePlaceholder）、8 个模块页面、hooks、store、services、types、utils。
6. 实现 Rust 模块目录（commands / core / models / mihomo / system / chain / database / security）与 `get_app_info`、`get_backend_health` 命令；配置 capabilities 最小权限与 CSP。
7. 编写 AGENTS.md、README.md 与 `.agent/` 文档。
8. 验证：`pnpm typecheck`、`pnpm build` 通过；用户完成 MSVC Build Tools 安装（`D:\mvs\buildtools`，VS 17.14.47 / MSVC 14.44.35207 / Windows SDK 10.0.26100）后，`cargo check`、`cargo build`、`pnpm tauri dev` 全部通过。
9. 收尾：清理 Cargo 告警（注释未使用的 `reqwest`、`AppError` 预留变体加 `allow(dead_code)`），`cargo check` 零告警。

## 验收标准

- [x] `pnpm install` 成功
- [x] `pnpm typecheck` 通过（TS strict）
- [x] `pnpm build` 前端生产构建成功
- [x] `cd src-tauri && cargo check` 通过（0 error 0 warning）
- [x] `pnpm tauri dev` 启动桌面窗口（窗口标题 LanBridge、Responding、WebView2 子进程正常）
- [x] 页面路由与主布局可用（代码与构建验证；运行时进程级验证通过，视觉细节待目视确认）
- [x] AGENTS.md、`.agent/` 文档建立

## 测试命令

```bash
pnpm install
pnpm typecheck
pnpm build
cd src-tauri && cargo check
pnpm tauri dev
```
