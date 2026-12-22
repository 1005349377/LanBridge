# P1-004 · Controller API 客户端

| 项 | 内容 |
|---|---|
| 编号 | P1-004 |
| 阶段 | P1 · Mihomo 核心集成 |
| 状态 | ✅ 完成（2026-12-23） |
| 开始日期 | 2026-12-23 |

## 目标

恢复 `reqwest` 依赖，实现仅 Rust 侧使用的 Mihomo Controller API 客户端：从 Rust 内部获取运行期 Secret，通过回环 `127.0.0.1` 真实请求 `/version`、`/configs`，并结合进程状态确认核心是否真实就绪，返回不含 Secret 的结构化运行状态，供 P1-005 界面集成与后续 P2+ 模块复用。

## 现场探测（真实 Mihomo v1.19.35）

- `GET /version`（`Authorization: Bearer <secret>`）→ `{"meta":true,"version":"v1.19.35"}`。
- `GET /configs` → 包含 `port`、`socks-port`、`mixed-port`、`allow-lan`、`bind-address`、`mode`、`log-level`、`ipv6` 等字段；**不返回** `secret`、`external-controller`。
- 错误或缺失 Secret → HTTP 401，响应体 `{"message":"Unauthorized"}`。

## 范围

- 做：
  - `Cargo.toml`：恢复 `reqwest 0.12`（`default-features = false`，`json` + `rustls-tls`）。
  - `core/error.rs`：新增 `AppError::Controller` 变体并支持从 `ControllerError` 转换。
  - `models/mihomo.rs`：`ControllerVersion`、`MihomoRuntimeConfig`（白名单子集）、`MihomoRuntimeStatus`。
  - `mihomo/controller.rs`：`ControllerClient`（仅接受端口 + Secret，固定 `http://127.0.0.1:<port>`）、`ControllerError`（`Unreachable` / `Unauthorized` / `HttpStatus` / `InvalidResponse` / `ClientBuild`）、`get_version()`、`get_configs()`；强制 `no_proxy()`、不跟随重定向、超时、响应体大小上限；错误信息不回显响应体、不包含 Secret。
  - `mihomo/runtime.rs`：`query_runtime(&MihomoProcessManager)` 组合进程状态 + `controller_credentials()` + Controller 请求，产出 `MihomoRuntimeStatus`；进程未运行时不发起 HTTP 请求。
  - `mihomo/process.rs`：新增 `pub(crate) fn controller_credentials()`（仅 Rust 内部使用，不进入 IPC 返回值）。
  - `commands/mihomo.rs` + `lib.rs`：新增并注册 `get_mihomo_runtime_status`（async 命令）。
  - 测试：真实 Mihomo 的 `/version`、`/configs` 与就绪状态；错误 Secret → 401 且错误文本不含 Secret；端口无监听 → 不可达；桩服务验证 Bearer 头、非 2xx 分类与非法 JSON 分类；未运行时不发请求。
- 不做：
  - 前端接入（`src/` 全部不动，P1-005 统一集成）；
  - `/proxies`、`/rules`、`/connections` 等业务接口与写操作（P2+ 按需扩展）；
  - 核心日志落盘（P1-005）；
  - 自动重试/轮询（由调用方决定，P1-005 按查询刷新）。

## 实施方案

1. 恢复 `reqwest`，新增模型与错误变体。
2. 实现 `ControllerClient`：每个请求 `GET`，`Authorization: Bearer <secret>` 走请求头（不放 URL）；只允许回环基址；连接超时 ~800 ms、总超时 ~3 s；不读取系统代理（避免被系统代理劫持回环请求）；非 2xx 不读取响应体。
3. 实现 `query_runtime`：
   - 进程未运行 → `ready=false`、`message="Mihomo 核心未运行"`，不发请求；
   - 运行中 → `/version` + `/configs`，两者均成功才 `ready=true`；`/version` 成功而 `/configs` 失败时 `controllerReachable=true`、`ready=false` 并给出原因；
   - 失败后复查一次进程状态，若已退出则以退出信息说明；
   - `versionMatchesExpected = (version == EXPECTED_VERSION)`。
4. 注册 `get_mihomo_runtime_status`（`async fn`，通过 `AppHandle` 获取托管状态；测试不依赖 Tauri）。
5. 编写单元/集成测试并运行 `cargo check`、`cargo test`。
6. 更新 `.agent` 文档（任务卡、current-task、completed、decisions D-021、architecture、issues）。

## 验收标准

- [x] `reqwest` 恢复且 `cargo check` 0 error / 0 warning
- [x] 真实 Mihomo 运行时 `/version` 返回 `v1.19.35`、`/configs` 的端口/模式/日志级别与生成配置一致
- [x] `get_mihomo_runtime_status` 在真实运行时返回 `ready=true`、`versionMatchesExpected=true`；停止后 `processRunning=false`、`ready=false`
- [x] 错误 Secret 被识别为 401 鉴权失败；任何返回值/错误文本均不含 Secret
- [x] 未运行的进程不发起任何 Controller 请求
- [x] `cargo test` 全部通过（含新增测试）
- [x] 文档全部更新，前端代码未改动

## 实际结果

- **新增/修改文件**：
  - `src-tauri/Cargo.toml`：恢复 `reqwest 0.12`（`json` + `rustls-tls`，不启用默认特性）；`Cargo.lock` 增加 34 个传递依赖。
  - `src-tauri/src/mihomo/controller.rs`（新）：`ControllerClient`、`ControllerError`、`/version` 与 `/configs` 读取（白名单字段）。
  - `src-tauri/src/mihomo/runtime.rs`（新）：`query_runtime` 合成 `MihomoRuntimeStatus`；仅接受 `127.0.0.1:<port>` 地址。
  - `src-tauri/src/mihomo/process.rs`：新增 `pub(crate) fn controller_credentials()`（运行期监听地址 + Secret，不进入 IPC）。
  - `src-tauri/src/models/mihomo.rs`：`ControllerVersion`、`MihomoRuntimeConfig`、`MihomoRuntimeStatus`（camelCase，均不含 Secret）。
  - `src-tauri/src/core/error.rs`：`AppError::Controller` 及 `From<ControllerError>`。
  - `src-tauri/src/commands/mihomo.rs`、`lib.rs`：`get_mihomo_runtime_status`（async 命令）注册。
  - 前端 `src/` 未改动。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**24 passed**（新增 5 项：真实 Mihomo 的 `/version` + `/configs` + 运行状态端到端与错误 Secret 401、桩服务验证 Bearer 头与 500/401/非法 JSON 分类、不可达与未运行不泄密、非法端口、回环地址解析）。
  - `cargo build`：通过（24.28 s）；直接运行 `target\debug\lanbridge.exe`：窗口 `LanBridge` 正常、`Responding=True`，验证后已结束且无残留 `lanbridge`/`mihomo` 进程。
- **未做/遗留**：前端尚未调用 `get_mihomo_runtime_status`（P1-005 接入）；`/proxies`、`/rules` 等业务接口与写操作按 P2+ 需要扩展；运行配置中的 Secret 明文落盘风险记为 I-010。

## 测试命令

```bash
cd src-tauri && cargo check
cd src-tauri && cargo test
```
