# 当前任务

## 状态：P1 Mihomo 核心集成已完成（P1-001 ~ P1-005 全部完成），下一步进入 P2 基础代理

- **阶段**：P1 · Mihomo 核心集成（✅ 完成）
- **更新日期**：2026-12-23
- **版本管理**：仓库 `main` 已推送至 `origin`（https://github.com/1005349377/LanBridge.git），最近提交 `908b4cb`；Sidecar 二进制不入库，由 `scripts/fetch-mihomo.ps1` 下载（`.gitignore` 忽略 `*.exe`）。本轮 P1-005 改动待提交（含首次纳入版本管理的 `src/features/logs/LogsPage.tsx`）。

## P1 任务拆分（全部完成）

| 编号 | 名称 | 状态 | 说明 |
|---|---|---|---|
| P1-001 | Sidecar 二进制与核心信息检测 | ✅ 完成 | v1.19.35 固定版本 + SHA-256 校验 + `get_mihomo_core_info` + 仪表盘核心卡片 |
| P1-002 | 运行配置生成与端口冲突检查 | ✅ 完成 | `config.yaml` 生成（随机 Secret、仅回环）、端口真实 bind 探测、`prepare_mihomo_config` 等命令 |
| P1-003 | Mihomo 进程生命周期与异常退出 | ✅ 完成 | `MihomoProcessManager`：启动/停止/状态、隐藏控制台、管道读取、200 ms 轮询记录意外退出、应用退出清理 |
| P1-004 | Controller API 客户端 | ✅ 完成 | `ControllerClient`（回环 + Bearer Secret）请求 `/version`、`/configs`；`get_mihomo_runtime_status` 判定就绪 |
| P1-005 | 核心日志采集与前端集成 | ✅ 完成 | `security::redact` 完整脱敏；`mihomo::logs` 缓冲 + `logs/core.log` 落盘/轮转；`get_mihomo_logs`；仪表盘启停与状态/退出记录/最近日志；日志页核心日志 |

## P1-005 实际结果

- **脱敏**（`src-tauri/src/security/redact.rs`）：无新增依赖的手写扫描器。去 ANSI / 控制字符；替换已知 Secret（长度 ≥ 4）；URL 用户信息 `://user:pass@` → `://***@`；敏感键值（`token/access_token/secret/api_key/password/authorization/...`，支持 `=` `:`、引号、JSON、URL 查询参数）；`Authorization: Bearer/Basic <token>` 保留方案名；独立 `Bearer <token>`；单行 2000 字符截断。
- **日志存储**（`src-tauri/src/mihomo/logs.rs`）：`LogStore` 内存环形缓冲 500 条（`seq` / `timestampMs` / `stream` / `message`）+ 追加写入 `<app_data>/mihomo/logs/core.log`；超过 2 MiB 轮转为 `core.log.1`（保留 1 份）；落盘 / 轮转失败记录 `logFileError` 且不阻断内存采集；每次启动核心清空内存缓冲、保留历史文件。
- **命令**：`get_mihomo_logs(limit?)`（0 → 默认 200，上限 500）已注册 `lib.rs`；`get_mihomo_status` 增加 `logs(limit)` 内部查询。
- **前端**：
  - 类型 / 服务：`MihomoStatus`、`MihomoExitInfo`、`MihomoRuntimeConfig`、`MihomoRuntimeStatus`、`MihomoLogsReport` 等；`getMihomoStatus` / `getMihomoRuntimeStatus` / `getMihomoLogs` / `startMihomo` / `stopMihomo`。
  - hooks：`useMihomoStatus`（2 s）、`useMihomoRuntimeStatus`（2.5 s）、`useMihomoLogs`（可配置间隔 / 关闭）、`useStartMihomo` / `useStopMihomo`（`onSettled` 仅刷新 status / runtime / logs，不重跑 SHA-256 核心校验）。
  - 仪表盘：保留「桌面后端」「Mihomo 核心」「模块路线」；新增「核心控制」（启停按钮与 pending 文案、失败原因、运行状态横幅、Controller 可达 / 版本一致 / 模式 / 日志等级 / 端口 / 监听地址 / 配置路径、上次退出记录含异常高亮与脱敏日志片段）与「最近核心日志」（最近 12 条、文件路径与大小、落盘异常提示、跳转日志页）。
  - 日志页：真实核心日志列表（时间 / 来源 / 文本）、关键词过滤、自动刷新开关（每 2 秒）、手动刷新、缓冲 / 显示 / 文件大小统计、加载 / 失败 / 空状态 / 无匹配状态、落盘路径。
  - 文案清理：仪表盘描述与徽标、核心卡片说明、`TopBar` 阶段标签（`P1`）、`Sidebar` 底部（阶段 P1 · 核心集成）、`nav-items` 日志描述。
- **`.gitignore` 修复**：原 `logs` 规则误忽略 `src/features/logs/`，导致日志页从未入库；改为 `/logs` 后该目录首次进入版本管理。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**34 passed**（新增 10 项；含真实 Mihomo 日志采集落盘端到端）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - `cargo build`：通过；窗口 `LanBridge` 正常。
  - **桌面会话 + WebView2 CDP 端到端验证**：启动 → Controller 就绪 → 日志页 10 条真实日志（core.log 1001 B）→ 过滤 → 停止（手动退出记录）→ 重启后外部 taskkill（异常退出记录）→ 最终启动并停止；截图核对仪表盘运行 / 停止 / 日志页界面，无运行时异常（仅既有 favicon 404）。

## 验证命令

```bash
cd src-tauri && cargo test --lib && cargo check
cd /d/project/loom_pc && pnpm typecheck && pnpm build
```

## 当前未解决问题

- **I-002**：crates.io 直连超时，依赖用户级 rsproxy 镜像。
- **I-006**：GitHub Release 直连极慢；后续核心在线更新需设计可靠下载 + 校验链路。
- **I-009**：`stop_mihomo` 为强制终止，无优雅关闭；P2 启用系统代理前需设计清理顺序。
- **I-010**：运行配置 `config.yaml` 中 Controller Secret 为明文落盘（仅用户目录、仅回环监听、不进 IPC/日志）；P2 接入凭据管理时评估收紧文件权限或临时配置。
- **I-011**：日志模块当前仅核心日志；应用日志 / 操作日志、级别筛选、清空与导出待后续阶段；查询只覆盖当前会话内存缓冲（历史在 `core.log` / `core.log.1`）。
- **I-012**：WorkBuddy 会话沙盒内由工具启动的 `lanbridge.exe` 所有子进程以退出码 5 立即退出；从桌面会话启动正常，属环境限制，非应用缺陷。
- **I-004 / I-005**：shadcn `cn` 导入需手工修正；`scroll-area`、`tooltip` 暂未使用（`input` 已在日志页使用）。

## 下一步（P2 基础代理 · 建议拆分）

按 `PROJECT_SPEC.md` 第 9 节与第 4.2 / 4.3 / 5.1 节进入 P2；建议先做最小任务：
- P2-001：配置/订阅数据模型与 SQLite 初始化（migration、`profiles` 表等）；
- P2-002：本地 YAML 导入 / 远程订阅下载与校验、原始订阅与运行配置合并策略；
- P2-003：通过 Controller API 读取 `/proxies` 展示节点与代理组、真实延迟测试；
- P2-004：节点 / 策略切换与系统代理管理（变更前记录原始状态、退出恢复）。

开始前先按规则补充任务卡与设计说明；不得用模拟数据冒充真实节点 / 延迟。
