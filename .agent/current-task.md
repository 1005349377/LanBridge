# 当前任务

## 状态：P1 Mihomo 核心集成进行中（P1-001、P1-002、P1-003 已完成，下一步 P1-004）

- **阶段**：P1 · Mihomo 核心集成
- **更新日期**：2026-12-22
- **版本管理**：仓库 `main` 已推送至 `origin`（https://github.com/1005349377/LanBridge.git），最新提交 `67a83b2`；Sidecar 二进制不入库，由 `scripts/fetch-mihomo.ps1` 下载（`.gitignore` 忽略 `*.exe`）。本轮 P1-003 改动尚未提交。

## P1 任务拆分（小任务推进）

| 编号 | 名称 | 状态 | 说明 |
|---|---|---|---|
| P1-001 | Sidecar 二进制与核心信息检测 | ✅ 完成 | v1.19.35 固定版本 + SHA-256 校验 + `get_mihomo_core_info` + 仪表盘核心卡片 |
| P1-002 | 运行配置生成与端口冲突检查 | ✅ 完成 | `config.yaml` 生成（随机 Secret、仅回环）、端口真实 bind 探测、`prepare_mihomo_config` 等命令，真实 `mihomo -t` 校验通过 |
| P1-003 | Mihomo 进程生命周期与异常退出 | ✅ 完成 | `MihomoProcessManager`：启动/停止/状态、隐藏控制台、管道读取与脱敏环形日志、200 ms 轮询记录意外退出、应用退出清理 |
| P1-004 | Controller API 客户端 | 下一步 | 恢复 `reqwest`；`/version`、`/configs` 等真实请求（携带 Secret，不回传前端）；状态查询 |
| P1-005 | 核心日志采集与前端集成 | 待开始 | 日志落盘与完整脱敏、最近日志查询、仪表盘快捷启停与状态展示（含错误记录） |

## P1-003 实际结果

- **新模型**（`models/mihomo.rs`）：`MihomoStatus { running, pid, startedAtMs, uptimeSecs, workingDir, configPath, controllerListen, lastExit }`、`MihomoExitInfo { timestampMs, exitCode, unexpected, message, recentLogs }`。
- **进程管理**（`mihomo/process.rs`）：
  - `start(working_dir, ports)`：核心校验 → 写配置 → 端口检查 → 隐藏控制台启动 `mihomo -d <dir> -f <config>` → 500 ms 存活确认；运行中重复启动返回「已在运行」；新一次启动成功后清空上次退出记录。
  - `stop()`：`Child::kill()` + `wait()` 强制终止并等待，记录 `unexpected=false`（见 D-020 / I-009）。
  - `status()`：返回当前状态并顺带 `try_wait` 一次；后台 `mihomo-monitor` 线程每 200 ms 轮询 / 空闲 500 ms。
  - 输出采集：stdout/stderr 各一个读取线程 → 500 行环形缓冲（去 ANSI、替换已知 Secret、单行截断 2000 字符）；`lastExit.recentLogs` 最近 8 条。
  - 清理：`RunEvent::Exit` → `shutdown()`；`Drop` 兜底。
- **新命令**（`commands/mihomo.rs`，已注册 `lib.rs`）：`start_mihomo`、`stop_mihomo`、`get_mihomo_status`。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：19 passed（新增 5 项，覆盖真实启动/停止 + Controller 端口存活/释放、外部 taskkill 后的意外退出记录与日志脱敏、端口占用拒绝、重复启动与重启、脱敏函数）。
  - `pnpm tauri dev`：启动成功（窗口 `LanBridge`、`Responding=True`）；未自动启动 Mihomo（符合预期）；验证后已关闭。
- **未做**：前端尚未接入启停/状态（P1-005）；Controller API（P1-004）。

## 验证命令

```bash
cd src-tauri && cargo test --lib && cargo check
```

## 当前未解决问题

- **I-002**：crates.io 直连超时，依赖用户级 rsproxy 镜像。
- **I-006**：GitHub Release 直连极慢；后续核心在线更新需设计可靠下载 + 校验链路。
- **I-009**：`stop_mihomo` 为强制终止，无优雅关闭；P2 启用系统代理前需设计清理顺序。
- **I-004 / I-005**：shadcn `cn` 导入需手工修正；3 个 UI 组件暂未使用。

## 下一步（P1-004）

恢复 `reqwest` 依赖（rustls-tls）；实现仅 Rust 侧使用的 Controller API 客户端：从配置文件读取 Secret、请求 `127.0.0.1:9090` 的 `/version`、`/configs` 等端点，返回结构化状态（不泄露 Secret）；结合进程状态确认核心真实就绪。
