# 已完成任务

> 按时间倒序追加。每条包含：编号、日期、范围、结果、验证方式、遗留项。

---

## P2-003 · 2026-12-23 · 代理组与节点运行时、真实延迟测试与切换（Proxies）

- **任务卡**：`.agent/tasks/P2-003-proxies-delay-switch.md`
- **实现前实测**：使用真实 Mihomo v1.19.35 探测 `/proxies` 字段、`/proxies/{name}/delay` 对节点 / Selector 组 / URLTest 组的行为（统一 `200 {"delay":N}`，组取最优）、超时 `504`、连接失败 `503`、未知节点 `404`、缺/非法 url `503`、非整数 timeout `400`、未授权 `401`；`PUT /proxies/{name}` 必须 `Content-Type: application/json` + UTF-8 body（中文目标否则 `400 proxy not exist`），成功 `204`，非 Selector `400 Must be a Selector`，非成员 `400 Selector update error: proxy not exist`，未知组 `404`；`store-selected: true` 时重启核心后选择保持（`cache.db`）。探测发现父进程 `HTTP_PROXY` 等环境变量会劫持核心测速请求（I-016）。
- **范围**：
  - `mihomo/controller.rs`：`ControllerClient` 可克隆；`get_proxies`（白名单字段反序列化，名称排序）、`get_delay`、`update_selector`；`proxy_url` 用 `reqwest::Url` path segment 自动 percent-encode；PUT 使用 UTF-8 JSON；delay 总超时 `timeoutMs + 3000ms`；`ControllerError` 新增 `ProxyNotFound` / `SwitchRejected` / `DelayTimeout` / `DelayFailed` / `DelayRejected`；非 2xx 不读取响应体。
  - `mihomo/proxies.rs`（新）：`load_static_endpoints`（只解析 `mihomo/config.yaml` 静态 `proxies` 的 `name/server/port`）；`classify_entries`（排除 `GLOBAL` 与内置策略/类型；仅 `Selector` 可切换；`delayMs` 取 `history` 最后一项且 >0）；`query_proxies`（`tokio::join!` `/proxies` + `/configs`；未运行/未就绪返回空视图 + `message`）；`normalize_test_url` / `normalize_timeout_ms`；`test_delay`（单节点/组真实测速，失败 `ok=false` + 可读 error）；`test_batch_delays`（1–200 名称，`Semaphore(4)` + `JoinSet`，顺序落位、失败隔离）；`select_proxy`（校验组存在/Selector/成员 → PUT → 重读确认 `now` 并返回最新视图）。
  - `models/mihomo.rs`：`MihomoProxiesView`、`ProxyGroupView`、`ProxyNodeView`、`ProxyDelayResult`、`ProxyDelayBatchResult`（camelCase）。
  - `core/error.rs`：`AppError::Proxy`（「代理错误：…」）。
  - `commands/mihomo.rs` + `lib.rs`：`get_mihomo_proxies`、`test_proxy_delay`、`test_proxies_delay`、`select_proxy` 注册；`mihomo/runtime.rs::parse_loopback_port` 改 `pub(crate)`。
  - 前端：`types/proxy.ts`、`services/tauri.ts` 新增 4 个 IPC 函数、`hooks/use-proxies.ts`（视图 3s 轮询、单测/批测 mutation、切换 mutation 刷新视图与运行状态）、`features/proxies/ProxiesPage.tsx` 重写（未运行/未就绪/骨架/失败重试/空配置引导/正常；代理组卡片与 Selector 点击切换、非 Selector 只读；节点搜索、协议筛选、按延迟排序、单测/批量测速、延迟语义分档、未测试不显示 0 ms）、`nav-items.ts` 描述更新。
- **关键行为**：
  - 节点凭据与 Secret 不进入任何视图、IPC 或错误文本；节点端点仅来自静态 `proxies`，provider 节点为空。
  - 批量测速并发上限 4、单次上限 200，单项超时/失败不影响其余且结果顺序与输入一致。
  - Selector 切换持久化完全交给 Mihomo `profile.store-selected: true`，本应用不写 SQLite。
- **验证**：
  - `cargo check --lib` 0 warning；`cargo test --lib` **106 passed**（新增 10 项：controller 3 + proxies 7，含真实 Mihomo 端到端读取/测速/超时/失败/批量/切换/重启持久化/停止与最小配置空视图）。
  - `pnpm typecheck`、`pnpm build` 通过。
  - 桌面会话 + WebView2 CDP 端到端（真实应用 + 真实核心 + 本地代理/挂起桩 + 从配置页导入启用的测试配置）：**38 / 38 通过**，无控制台异常，截图 01–11；覆盖未运行状态、视图白名单与凭据扫描、搜索/筛选/排序、单测成功/失败/超时（5152 ms）、批量 2 成功 3 失败、非法参数拒绝、切换 `PROXY` 与含空格斜杠的 `测试 组/一`、停止与重启后选择保持、重启后真实测速可用。验证后已关闭应用与桩、清理测试数据目录、临时启动器与构建缓存。
- **遗留 / 后续**：I-016（父进程环境代理变量影响核心测速）；自定义默认测速 URL / 并发数未做（P2 范围外）；下一步 P2-004（Windows 系统代理管理与恢复）。

---

## P2-002 · 2026-12-23 · 订阅 / 本地配置导入、合并与备份（Profiles）

- **任务卡**：`.agent/tasks/P2-002-profiles-import-merge.md`
- **范围**：
  - 依赖：`serde_yaml_ng 0.10.0`（有序 YAML 解析 / 输出）、`windows-sys 0.101.0`（DPAPI 最小 feature）、`reqwest 0.12` 增加 `system-proxy`。
  - 安全：`security/credentials.rs`（当前用户 DPAPI `CryptProtectData` / `CryptUnprotectData` + `CRYPTPROTECT_UI_FORBIDDEN`，密文 `secrets/<ref>.bin` 原子写，明文 ≤8 KiB / 密文 ≤64 KiB，ref 校验）；`redact::sanitize_url`（userinfo / 敏感查询参数 / 敏感 fragment → `***`）。
  - 配置域：`profiles/{mod,compose,validate,backup,remote,service}.rs`；`models/profile.rs` 新增 `ProfileMutationResult`、`ConfigBackupEntry`、`ConfigRestoreResult` 与 `DeletedProfile.restart_required`；`AppError::Profile`；`mihomo/config.rs` 复用合并器并新增 `ensure_runtime_config`（启动不覆盖合并配置）。
  - 命令（`commands/profiles.rs` 重写并注册）：`list_profiles`、`rename_profile`、`delete_profile`、`import_local_profile`、`import_remote_profile`、`enable_profile`、`disable_profile`、`refresh_profile`、`list_config_backups`、`restore_config_backup`（移除 `set_enabled_profile`）。
  - 启动与后台：`lib.rs` 启动对账 `reconcile_startup_config` + `auto_update_loop`（60 s，首 tick 跳过）。
  - 前端：`types/profile.ts`、`services/tauri.ts`、`hooks/use-profiles.ts`、`features/profiles/ProfilesPage.tsx` 重写（导入 / 列表 / 启用停用 / 立即更新 / 重命名 / 删除二次确认 / 备份恢复 / 状态横幅）；`Sidebar` 阶段 `P2`、`nav-items.ts` 配置页描述更新。
- **关键行为**：
  - 合并优先级：应用托管参数 > `custom/override.yaml` > `source.yaml`；托管键（端口、allow-lan、bind-address、`external-controller*`、secret、mode、log-level、profile）恒为应用值；订阅 `tun` / `listeners` 剥离；`rules` = override 在前 + 订阅在后；输出 `profile.store-selected: true`；无启用配置回退 P1 最小配置。
  - 启用 / 恢复 / 停用 / 删除：候选写 `mihomo/config.yaml.candidate` → 真实 `mihomo -t`（`VALIDATE_TIMEOUT = 40s`）→ 通过后备份当前 `config.yaml`（`mihomo/backups/config-<ms>.yaml`，≤5 份）→ 原子 rename；失败保留旧配置并返回脱敏的关键错误行；核心运行中变更返回 `restartRequired`，不自动重启。
  - 远程订阅：仅 http/https，URL ≤2048，响应 ≤5 MiB（Content-Length 预检 + 流式计数），重定向 ≤5，连接 10s / 总 40s；完整 URL 经 DPAPI 加密保存，仅脱敏 URL 进 DB / IPC / 界面；错误与 `last_error` 脱敏且不含 URL。
  - 刷新：单飞守卫防并发；启用配置刷新成功且运行配置变化时更新 `source.yaml` 与 `config.yaml`（安装失败回滚 `source.yaml`），失败保留旧源文件与旧配置并写脱敏 `lastError`。
  - 自动更新：仅 `remote + enabled + interval > 0`；以 `max(updated_at, last_updated_at)` 起算，失败后从 `updated_at` 重新计时；写 `lastError` 后按间隔重试。
- **验证**：
  - `cargo check --lib`：0 warning；`cargo test --lib`：**96 passed**（新增 43 项，含真实 `mihomo -t` 与真实 `mihomo` 进程用例）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话 + WebView2 CDP 端到端（真实应用 + 真实核心 + 本地 stub 订阅服务，43 项断言 42 通过，唯一未计数项为脚本错误文案断言过严，拒绝行为正确）：本地合法 / 非法 / 残缺配置导入与 `mihomo -t` 拒绝；远程订阅导入脱敏、HTTP 500 / 非法协议失败不落库；启用生成合并运行配置并启动核心（`v1.19.35`，`ready=true`，`mode=rule/allowLan=false/mixedPort=7893`）；核心运行中更新提示重启并同步 `source.yaml` / `config.yaml`；本地配置启用、备份（≤5 份）与 UI 恢复；UI 停用回退最小配置；UI 删除清理源目录、密文与记录；无明文 token、无控制台异常。
  - 补充验收 11/11：真实 `custom/override.yaml` 合并（非托管键生效、规则前置、托管键不可覆写、更新订阅后 override 保留）；`secrets/sub-*.bin` 为 DPAPI 密文且全数据目录（15 文件）无明文 token；删除后密文清理。
  - 自动更新真实循环实测（`p2-002-e2e/auto-update-live.mjs`，pass）：间隔 60 s 的启用远程订阅前 8 s 不立即触发，启用后约 92 s 由后台循环自动刷新 1 次（stub 请求 +1），`lastUpdatedAt` 更新、`lastError=null`，运行配置仍有效、备份保持 5 份；验证后清理成功。
- **未做/遗留**：`override.yaml` 无编辑 UI（P3）；订阅含 GEOIP 规则且无本地 geodata 时校验会联网下载失败（I-015）；配置 diff / 剪贴板导入未做。

---

## P2-001 · 2026-12-23 · 配置元数据与 SQLite 数据层

- **任务卡**：`.agent/tasks/P2-001-config-database.md`
- **范围**：
  - 依赖：`rusqlite 0.44.0`（`bundled`）、`uuid 1.30.0`（`v4`）；未引入 `tauri-plugin-sql`。
  - `src-tauri/migrations/0001_init.sql`（新）：`schema_migrations`、`profiles`、`app_settings`；`profiles` 含 `source_type`/`enabled`/`name` CHECK、部分唯一索引 `idx_profiles_single_enabled ... WHERE enabled = 1`、`created_at` 索引。
  - `src-tauri/src/database/`：`database/mod.rs`（`Database` 包装 `Mutex<Connection>`，`foreign_keys=ON`、WAL、`busy_timeout=5s`，`DatabaseError` 映射约束冲突/输入校验/未找到/高版本数据库）、`migrations.rs`（内嵌迁移、逐版本事务、幂等、拒绝高版本 DB）、`profiles.rs`（`NewProfile`、名称规范化、`insert/get/list/rename/delete/set_enabled/update_source_state/update_file_path`）。
  - `src-tauri/src/models/profile.rs`（新）：`ProfileSourceType`、`ProfileRecord`、`ProfileSummary`（camelCase、`hasCredential`、不含 `credential_ref`）、`DeletedProfile`。
  - `src-tauri/src/core/time.rs`（新）：统一 `now_ms()`，替换 `mihomo/{logs,process,runtime}.rs` 三处重复实现；`core/error.rs` 新增 `AppError::Database`。
  - `src-tauri/src/commands/profiles.rs`（新）：`list_profiles`、`rename_profile`、`set_enabled_profile`、`delete_profile`；`lib.rs` 在 `setup` 打开 `Database`（失败中止启动，不回退临时目录）并注册 4 个命令。
  - 前端：`pnpm remove cn` 移除未使用的 `cn 0.5.2`（`package.json` / `pnpm-lock.yaml`）；源码未改。
- **验证**：
  - `cargo check --lib`：通过，0 error / 0 warning。
  - `cargo test --lib`：**53 passed**（新增 19 项：迁移 4、仓储 12、模型 3）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话启动实测：`%APPDATA%\com.lanbridge.desktop\lanbridge.db` 自动创建；只读查询 `journal_mode=wal`、三张表、两个索引、`schema_migrations=[(1,'0001_init',1798025156178)]`；重启后 `applied_at` 不变、仅 1 行。
  - WebView2 CDP 实测：`list_profiles` → `[]`；改名空名 / 超长 / 不存在 id、启停与删除不存在 id 均返回可读「数据错误：…」；未知命令返回 `Command ... not found`（对照）。
- **未做/遗留**：Profiles 页与导入 / 合并 / 自动更新 / 凭据在 P2-002；`insert_profile`、`update_profile_source_state`、`update_profile_file_path` 暂带 `#[allow(dead_code)]` 预留调用。

---

## P1-005 · 2026-12-23 · 核心日志采集与前端集成

- **任务卡**：`.agent/tasks/P1-005-core-logs-frontend.md`
- **范围**：
  - `security/redact.rs`（新）：`sanitize_log_line` / `truncate_chars`，无新增依赖的手写脱敏（ANSI / 控制字符、已知 Secret、URL 用户信息与敏感查询参数、敏感键值 / JSON、Authorization / Bearer 令牌、单行 2000 字符截断）。
  - `mihomo/logs.rs`（新）：`LogStore` 内存缓冲 500 条 + `mihomo/logs/core.log` 追加落盘、2 MiB 轮转 `core.log.1`、失败降级记录 `logFileError`。
  - `models/mihomo.rs`：`MihomoLogStream`、`MihomoLogEntry`、`MihomoLogsReport`；`mihomo/process.rs`：读取线程接入 `security::redact` + `LogStore`，新增 `logs(limit)`；命令 `get_mihomo_logs(limit?)` 注册。
  - 前端：类型 / 服务 / hooks（status、runtime、logs、control）；仪表盘新增「核心控制」「最近核心日志」；`LogsPage` 重写为真实核心日志页；TopBar / Sidebar / nav-items 文案更新。
  - `.gitignore`：`logs` → `/logs`，修复 `src/features/logs/` 被误忽略导致日志页未入库的问题。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**34 passed**（新增 10 项：脱敏 7、日志存储 3；另有真实 Mihomo 日志采集与落盘测试）。
  - `pnpm typecheck`、`pnpm build`：通过（JS 442.61 kB / CSS 45.73 kB）；`cargo build`：通过。
  - 桌面会话 + WebView2 CDP 端到端：启动 → Controller 就绪 → 日志页真实日志（core.log 1001 B）→ 过滤 → 停止（手动退出记录）→ 外部 taskkill（异常退出记录）→ 最终启停正常；截图核对界面，无控制台异常（仅既有 favicon 404）。
  - 环境说明：WorkBuddy 会话沙盒内由工具直接启动的 `lanbridge.exe` 所有子进程以退出码 5 退出；从桌面会话启动正常，非应用缺陷（I-012）。
- **未做/遗留**：应用日志 / 操作日志、级别筛选、清空与导出（I-011）；历史日志仅落盘、界面只读当前会话缓冲。

---

## P1-004 · 2026-12-23 · Controller API 客户端

- **任务卡**：`.agent/tasks/P1-004-controller-api.md`
- **范围**：恢复 `reqwest 0.12`（`json` + `rustls-tls`）；新增 `mihomo/controller.rs`（`ControllerClient`、`ControllerError`）、`mihomo/runtime.rs`（`query_runtime`）；`models/mihomo.rs` 新增 `ControllerVersion`、`MihomoRuntimeConfig`、`MihomoRuntimeStatus`；`process.rs` 新增 `controller_credentials()`；`AppError::Controller`；命令 `get_mihomo_runtime_status`（async）并注册；前端未改动。
- **关键行为**：
  - 客户端仅接受端口 + Secret，基址固定 `127.0.0.1`；Bearer 头鉴权、`no_proxy()`、不跟随重定向、超时、响应体上限 1 MiB；`/configs` 只解析白名单字段。
  - 运行状态 `ready` = 进程存活 && `/version` 成功 && `/configs` 成功；进程未运行时不发 HTTP；失败后复查进程状态；返回值/错误/提示均不含 Secret。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**24 passed**（新增 5 项：真实 Mihomo 端到端读取 `/version`（`v1.19.35`）与 `/configs`（端口/allow-lan/bind-address/mode/log-level/ipv6）并断言运行状态与错误 Secret → 401 不泄密、停止后未运行；桩服务校验 Bearer 头与 HTTP 500/401/非法 JSON 分类；不可达与未运行场景；非法端口；回环地址解析）。
  - `cargo build`：通过（24.28 s）；直接启动 `lanbridge.exe` 窗口 `LanBridge` 正常、`Responding=True`，验证后已清理且无残留进程。
- **未做/遗留**：前端接入 `get_mihomo_runtime_status`（P1-005）；业务接口（`/proxies` 等）按 P2+ 扩展；运行配置 Secret 明文落盘记为 I-010。

---

## P1-003 · 2026-12-22 · Mihomo 进程生命周期与异常退出处理

- **任务卡**：`.agent/tasks/P1-003-process-lifecycle.md`
- **范围**：`models/mihomo.rs` 增加 `MihomoStatus`、`MihomoExitInfo`；新增 `mihomo/process.rs`（`MihomoProcessManager`：`start`/`stop`/`status`/`shutdown`，后台监控线程，stdout/stderr 读取线程，脱敏日志环形缓冲）；命令 `start_mihomo`、`stop_mihomo`、`get_mihomo_status`；`lib.rs` 托管状态与 `RunEvent::Exit` 清理。
- **关键行为**：
  - `start` 严格串行：核心校验 → 写配置（复用 Secret）→ 端口检查 → 隐藏窗口启动 `mihomo -d <dir> -f <config>` → 500 ms 存活确认（立即退出返回带脱敏日志的错误）；运行中重复启动被拒绝；新运行清空上次退出记录。
  - 输出由独立线程读取并写入 500 行环形缓冲（去 ANSI、替换已知 Secret、单行截断 2000 字符），`lastExit.recentLogs` 返回最近 8 条。
  - 后台监控线程每 200 ms 轮询子进程；外部结束/崩溃记录 `unexpected = true`、退出码与最后日志摘要；用户 `stop` 或应用退出记录 `unexpected = false`。
  - 状态/错误/退出信息均不含 Secret（测试断言日志片段不含 Secret）。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**19 passed**（新增 5 项：真实启动/停止并验证 Controller 端口监听与释放、外部 taskkill 后意外退出记录与日志脱敏、端口占用拒绝启动、重复启动拒绝与停止后重启、脱敏函数）。
  - `pnpm tauri dev`：应用重新编译并启动成功（窗口 `LanBridge`，`Responding=True`，Vite 1420 正常；未自动启动 Mihomo 子进程，验证后已关闭）。
- **未做/遗留**：前端尚未接入启停与状态（P1-005）；`stop` 为强制终止，无优雅信号（见 I-009、D-020）；Controller API 请求属 P1-004。

---

## P1-002 · 2026-12-22 · 运行配置生成与端口冲突检查

- **任务卡**：`.agent/tasks/P1-002-config-ports.md`
- **范围**：`models/mihomo.rs`（`MihomoPorts` 默认 7890/7891/7893/9090、`PortRole`、`PortCheckItem`、`PortCheckReport`、`MihomoConfigInfo`）；`mihomo/ports.rs` 真实 `TcpListener::bind(127.0.0.1:port)` 端口检查（占用/重复/0 端口/无权限可读原因）；`mihomo/config.rs` 生成最小可运行 `config.yaml`（仅回环监听、`allow-lan: false`、32 位十六进制随机 Secret、复用已有合法 Secret、写临时文件后原子替换）；命令 `get_mihomo_ports` / `check_mihomo_ports` / `prepare_mihomo_config`；新增依赖 `getrandom 0.2`。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test`：14 passed（新增 10 项：端口占用/重复/0/空闲；配置渲染、Secret 生成、Secret 复用与无变更跳过写入、端口变化保留 Secret、损坏 Secret 重建；**真实 `mihomo -t` 校验生成的 config.yaml 通过**）。
  - `cargo build`：通过（6.26 s 增量）。
- **说明**：本任务只提供后端能力，尚未在界面暴露（P1-005 统一集成）；`prepare_mihomo_config` 的运行目录取 Tauri `app_data_dir()/mihomo/`，测试通过临时目录覆盖。
- **遗留**：I-006（核心在线更新下载链路）、I-008（等待用户配置提交身份与远程地址）。

---

## P1-001 · 2026-12-22 · Mihomo Sidecar 二进制与核心信息检测

- **任务卡**：`.agent/tasks/P1-001-sidecar-binary.md`
- **范围**：固定 Mihomo v1.19.35（windows-amd64-v1）到 `src-tauri/binaries/`；`tauri.conf.json` 声明 `externalBin`；`mihomo/binary.rs` 实现路径解析 / SHA-256 / `-v` 探测；新增 `get_mihomo_core_info` 与模型；仪表盘 Mihomo 卡片展示真实二进制状态。
- **验证**：
  - 二进制 `-v`：`Mihomo Meta v1.19.35 windows amd64 with go1.26.12 ...`，SHA-256 `ae3ac5ffb692123e0ab06a0a2620a73381d945a5222ed9c3a843038e0c203db0`。
  - `cargo check`：0 warning；`cargo test`：4 passed。
  - `pnpm typecheck`、`pnpm build`：通过（JS 420.27 kB，CSS 40.27 kB）。
  - `pnpm tauri dev`：启动成功，窗口 Responding=True；界面未做像素级核验。
- **遗留**：I-006（镜像下载来源）、I-007（二进制版本管理方式）。

---

## P0-001 · 2026-12-22 · P0 工程初始化

- **任务卡**：`.agent/tasks/P0-001-init.md`
- **范围**：
  - 环境检查与工具链补齐（用户批准）：pnpm 10.26.0（corepack）、Rust 1.100.1 stable-x86_64-pc-windows-msvc（rustup）、用户级 cargo 镜像 `~/.cargo/config.toml`（rsproxy）。
  - Tauri 2 + React 19.3 + TypeScript 6.0（strict）+ Vite 8.4 工程初始化（`create-tauri-app@4.7.5` react-ts 模板改造）。
  - Tailwind CSS 4.3 + shadcn/ui（new-york / neutral / 蓝色强调）+ Lucide；8 个基础 UI 组件。
  - 目录结构：`src/{app,components/{ui,layout,common,charts},features/*,hooks,stores,services,types,utils}`、`src-tauri/{binaries,capabilities,migrations,src/{commands,core,mihomo,system,chain,database,security,models}}`。
  - 主窗口布局（AppShell = Sidebar + TopBar + 主内容区）、Hash 路由（8 模块 + 404）、明暗主题（默认深色）、可折叠侧边栏（Zustand persist）。
  - Rust 模块边界 + `get_app_info` / `get_backend_health` 两个真实 IPC 命令；仪表盘"桌面后端"卡片展示真实返回值与运行时长，其余模块为零演示数据占位页。
  - `tauri.conf.json`：窗口 1280×800（最小 1024×680）、显式 `csp`/`devCsp`；`capabilities/default.json` 仅 `core:default`；移除 `tauri-plugin-opener`。
  - 文档：`AGENTS.md`、`README.md`、`.agent/{project,architecture,decisions,current-task,completed,issues}.md`、`.agent/tasks/P0-001-init.md`。
- **验证**：
  - `pnpm install`：成功（pnpm 10.26.0）。
  - `pnpm typecheck`：通过（tsc 6.0.3，strict）。
  - `pnpm build`：通过，产出 `dist/index.html`（0.43 kB）、CSS 37.98 kB（gzip 7.47 kB）、JS 415.91 kB（gzip 131.65 kB）。
  - `cargo check`：通过（首次 2m31s，0 error / 0 warning；含清理 `reqwest` 未使用告警与 `AppError` 预留变体告警后复跑 17s）。
  - `cargo build`：通过（2m25s，MSVC 链接成功，生成 `lanbridge.exe` / `lanbridge_lib`）。
  - `pnpm tauri dev`：通过 —— Vite `http://localhost:1420` 返回 200；`lanbridge.exe` 窗口标题 `LanBridge`、`Responding=True`、工作集约 73 MB、WebView2 子进程 6 个；验证后已手动结束进程。
  - 工具链补充：用户手动安装 Visual Studio 生成工具 2022（17.14.47）于 `D:\mvs\buildtools`（MSVC 14.44.35207 + Windows SDK 10.0.26100），rustc 自动发现，无需额外链接器配置。
- **遗留**：I-002（crates.io 镜像为机器级配置）、I-004（shadcn CLI 生成 `cn` 导入需手工修正）、I-005（3 个未使用 UI 组件）。P0 验收完成。
