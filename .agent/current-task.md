# 当前任务

## 状态：P1 Mihomo 核心集成进行中（P1-001 ~ P1-004 已完成，下一步 P1-005）

- **阶段**：P1 · Mihomo 核心集成
- **更新日期**：2026-12-23
- **版本管理**：仓库 `main` 已推送至 `origin`（https://github.com/1005349377/LanBridge.git），最近提交 `8ce3a91`；Sidecar 二进制不入库，由 `scripts/fetch-mihomo.ps1` 下载（`.gitignore` 忽略 `*.exe`）。本轮 P1-004 改动尚未提交。

## P1 任务拆分（小任务推进）

| 编号 | 名称 | 状态 | 说明 |
|---|---|---|---|
| P1-001 | Sidecar 二进制与核心信息检测 | ✅ 完成 | v1.19.35 固定版本 + SHA-256 校验 + `get_mihomo_core_info` + 仪表盘核心卡片 |
| P1-002 | 运行配置生成与端口冲突检查 | ✅ 完成 | `config.yaml` 生成（随机 Secret、仅回环）、端口真实 bind 探测、`prepare_mihomo_config` 等命令 |
| P1-003 | Mihomo 进程生命周期与异常退出 | ✅ 完成 | `MihomoProcessManager`：启动/停止/状态、隐藏控制台、管道读取与脱敏环形日志、200 ms 轮询记录意外退出、应用退出清理 |
| P1-004 | Controller API 客户端 | ✅ 完成 | 恢复 `reqwest`；Rust 侧 `ControllerClient`（回环 + Bearer Secret）请求 `/version`、`/configs`；`get_mihomo_runtime_status` 结合进程状态确认核心就绪 |
| P1-005 | 核心日志采集与前端集成 | 下一步 | 日志落盘与完整脱敏、最近日志查询；仪表盘快捷启停、接入运行状态与错误记录展示 |

## P1-004 实际结果

- **依赖**：`src-tauri/Cargo.toml` 恢复 `reqwest 0.12`（`default-features = false`，`json` + `rustls-tls`）；`Cargo.lock` 新增 34 个传递依赖。
- **Controller 客户端**（`mihomo/controller.rs`）：
  - `ControllerClient::new(port, secret)` 基址固定 `http://127.0.0.1:<port>`；`Authorization: Bearer <secret>` 请求头（不进 URL）；`no_proxy()`、不跟随重定向、连接超时 800 ms / 总超时 3 s、响应体上限 1 MiB；非 2xx 不读响应体。
  - `get_version()` → `ControllerVersion { meta, version }`（真实 Mihomo v1.19.35 返回 `{"meta":true,"version":"v1.19.35"}`）。
  - `get_configs()` → `MihomoRuntimeConfig`（只解析白名单字段：port / socksPort / mixedPort / allowLan / bindAddress / mode / logLevel / ipv6，不读取 Secret 或其他字段）。
  - `ControllerError`：`Unreachable` / `Unauthorized(401|403)` / `HttpStatus` / `InvalidResponse` / `ClientBuild`；错误不回显响应体、不含 Secret。
- **Secret 来源**：`MihomoProcessManager::controller_credentials()`（`pub(crate)`）返回监听地址与运行期 Secret，未运行时为 `None`；不进入任何 IPC 返回值。
- **运行状态编排**（`mihomo/runtime.rs`）：`query_runtime` → `MihomoRuntimeStatus { processRunning, ready, controllerReachable, pid, uptimeSecs, controllerListen, version, meta, versionMatchesExpected, config, checkedAtMs, message }`。
  - 进程未运行时不发 HTTP；`ready` 要求进程存活且 `/version`、`/configs` 均成功；失败后复查进程状态，若已退出则以退出信息说明。
- **命令**（`commands/mihomo.rs`、已注册 `lib.rs`）：`get_mihomo_runtime_status`（async，经 `AppHandle` 取托管状态）。**前端未改动**，界面接入留待 P1-005。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**24 passed**（新增 5 项：真实 Mihomo 的 `/version` + `/configs` + 运行状态 + 错误 Secret 401、桩服务 Bearer 头与 500/401/非法 JSON 分类、不可达/未运行不泄密、非法端口、回环地址解析）。
  - `cargo build`：通过（24.28 s）；直接运行 `target\debug\lanbridge.exe` 窗口 `LanBridge` 正常、`Responding=True`，验证后无残留进程。

## 验证命令

```bash
cd src-tauri && cargo test --lib && cargo check
```

## 当前未解决问题

- **I-002**：crates.io 直连超时，依赖用户级 rsproxy 镜像。
- **I-006**：GitHub Release 直连极慢；后续核心在线更新需设计可靠下载 + 校验链路。
- **I-009**：`stop_mihomo` 为强制终止，无优雅关闭；P2 启用系统代理前需设计清理顺序。
- **I-010**：运行配置 `config.yaml` 中 Controller Secret 为明文落盘（仅用户目录、仅回环监听、不进 IPC/日志）；P2 接入凭据管理时评估收紧文件权限或临时配置。
- **I-004 / I-005**：shadcn `cn` 导入需手工修正；3 个 UI 组件暂未使用。

## 下一步（P1-005）

核心日志采集与前端集成：日志落盘与完整脱敏、最近日志查询命令；仪表盘快捷启停与状态展示（接入 `get_mihomo_status` / `get_mihomo_runtime_status`、展示错误与退出记录，加载/成功/失败/空状态齐全）；所有展示数据必须来自真实后端。
