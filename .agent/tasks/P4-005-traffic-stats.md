# P4-005 · 流量统计

- **阶段**：P4 特色功能（第 5 项）
- **状态**：✅ 已完成（2026-12-27）
- **依赖**：P1-004 Controller 客户端；P2-001 SQLite 迁移执行器；P4-004 连接监控（`/connections` 与累计流量口径）；P3-007-B 分级重置（`all` 清空全部应用数据）
- **关联需求**：`PROJECT_SPEC.md` 4.1 Dashboard（实时上行 / 下行速率、累计流量）；第 6 节建议业务表 `traffic_stats`（`id`, `period_start`, `period_type`, `upload_bytes`, `download_bytes`）；P4 验收「流量数据有真实来源」。

## 1. 目标

1. **真实实时速率**：从运行中 Mihomo Controller `GET /traffic` 流（每秒推送）读取实时上行 / 下行速率（字节/秒）与本次核心累计上行 / 下行（`uploadTotal` / `downloadTotal`）；核心未运行 / 未就绪 / Controller 不可达时返回 `running=false / ready=false` 与可读原因，不展示伪造速率。
2. **周期汇总持久化**：后台采样任务把每个 1 秒 tick 的增量按分钟（`minute`）和本地自然日（`day`）聚合写入 SQLite `traffic_stats`（仅聚合字节数，不记录连接 / 域名 / 进程明细）；分钟明细保留最近 24 小时（超出自动清理），日汇总长期保留；今日累计与最近 30 分钟明细由数据库读取。
3. **仪表盘 / 顶栏展示**：
   - 顶栏紧凑显示实时 `↑ 上行速率 / ↓ 下行速率`（核心未运行时显示未采样态；悬停显示本次核心累计与今日累计）；
   - 仪表盘新增「流量统计」卡片：实时下行 / 上行速率、本次核心累计、今日累计（持久化）、最近 30 分钟柱状趋势（每分钟上下行）、最近采样时间与状态说明；
   - 核心停止后：实时速率归零、本次核心累计归零，今日累计与最近 30 分钟历史仍保留展示；核心重启后本次核心累计重新开始，今日累计继续累加。
4. **重置联动**：`reset_app_data("all")` 同时清空 `traffic_stats` 与内存采样状态；`reset_app_data("config")` 视为配置重置，保留流量统计（与日志 / 缓存一致）。

## 2. 真实 Mihomo 前置实验（已完成，2026-12-27）

实验脚本：`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-experiment/exp.mjs`（真实 Mihomo v1.19.35 + 本地 HTTP 源站 + 经混合端口下载 512 KiB、限速 120 KB/s；结果 `exp-out.txt` / `exp-result.json`）。

- **`GET /traffic`**：需要 Bearer；无鉴权返回 `401 {"message":"Unauthorized"}`；成功 `200 application/json`、`Transfer-Encoding: chunked`，按秒持续推送 JSON 行：`{"up":0,"down":0,"upTotal":0,"downTotal":0}`（实测约每 1000 ms 一行）。
- **字段语义**：`up` / `down` 为上一秒的上行 / 下行字节数（B/s）；`upTotal` / `downTotal` 为核心自启动累计，与 `/connections` 的 `uploadTotal` / `downloadTotal` 一致（实测下载 524288 B 后两者均为 `upTotal=82, downTotal=524455`）。
- **空闲**：仍每秒推送全 0 的 tick。
- **并发**：多个 `/traffic` 流可同时存在（每个都收到 tick）。
- **核心退出**：流立即断开 / 读取报错；无核心时连接被拒绝。
- **环境提示**：`curl` 经混合端口访问 `127.0.0.1` 目标时需 `--noproxy ""` 并清除 `NO_PROXY`，否则本机 `NO_PROXY=127.0.0.1,...` 会让流量绕过核心（实验首轮即因此得全 0）。

## 3. 实际实现

### 3.1 后端（Rust）

- **迁移**（`src-tauri/migrations/0005_traffic_stats.sql`，schema version 4 → **5**；`migrations.rs` 登记）：
  - `traffic_stats (id INTEGER PRIMARY KEY AUTOINCREMENT, period_start INTEGER NOT NULL CHECK (period_start >= 0), period_type TEXT NOT NULL CHECK (period_type IN ('minute','day')), upload_bytes INTEGER NOT NULL DEFAULT 0 CHECK (upload_bytes >= 0), download_bytes INTEGER NOT NULL DEFAULT 0 CHECK (download_bytes >= 0))`；
  - 唯一索引 `(period_type, period_start)`；仅聚合字节。
- **数据层**（`database/traffic.rs`）：`add_traffic(db, minute_start_ms, day_start_ms, upload, download)` 单事务对 `minute` 与 `day` 两行 `ON CONFLICT (period_type, period_start) DO UPDATE` 累加；`day_totals`；`minute_rows_since`（升序）；`prune_minute_rows(before_ms)` 仅删 `period_type='minute' AND period_start < ?`（返回删除行数，日行保留）；`TrafficRow`；2 项单测。
- **重置数据层**（`database/restore.rs`）：`clear_config_data` 替换为 `clear_data_for_reset(include_traffic: bool)`（单事务清配置表，`include_traffic=true` 同事务清空 `traffic_stats`）；`maintenance/reset.rs` 对 `ResetScope::All` 传 `true`、`Config` 传 `false`；`commands/maintenance.rs::reset_app_data` 在 `all` 成功后 `traffic_service::reset_runtime`；`chain/service.rs` 测试同步更新。
- **模型**（`models/traffic.rs`）：`TrafficBucket { period_start_ms, upload_bytes, download_bytes }`；`TrafficState { running, ready, upload_rate_bytes_per_sec, download_rate_bytes_per_sec, session_upload_bytes, session_download_bytes, today_upload_bytes, today_download_bytes, recent_minutes, last_sample_at_ms, updated_at_ms, message }`（camelCase）。
- **Controller 流客户端**（`mihomo/controller.rs`）：`ControllerClient` 新增 `stream_http` reqwest 客户端（`no_proxy`、不跟随重定向、仅 `connect_timeout(800 ms)`、无总超时）；`open_traffic_stream()`：`GET {base_url}/traffic` + Bearer，`401/403` → `Unauthorized`，其余非 2xx → `HttpStatus`，不读取错误响应体；普通请求仍用 3 s 超时 `http`。
- **流量服务**（`traffic/{mod,service}.rs`）：
  - `TrafficManager`（`Mutex<TrafficRuntime>`：running / ready / 速率 / 本次核心累计 / 最近采样时间 / message）、`new()`、`reset_runtime()`；
  - `parse_traffic_tick`：白名单反序列化 `up` / `down` / `upTotal` / `downTotal`（`u64`，忽略未知字段；超长 >1024 / 非 JSON / 缺字段 / 负数 / 小数一行丢弃）；
  - `minute_start_ms`、`local_day_start_ms`：Windows 经 `GetLocalTime` 取本地日期时间与同一时刻 UTC 计算偏移（四舍五入到整分钟消除两次系统调用毫秒抖动）再求本地 00:00 起点；非 Windows / 异常回退 UTC 日；`windows-sys` 追加 `Win32_System_SystemInformation` feature；
  - `apply_tick`：写 `traffic_stats`（分钟 + 日本地日单事务）→ 更新实时速率、`session`（`upTotal` / `downTotal`）、`last_sample_at_ms`、就绪与清空错误；写库失败仍更新实时速率 / 本次核心累计并在 `message` 标注「流量汇总写入数据库失败：…」；
  - `get_state`：合并实时状态 + 今日 `day` 行 + 最近 30 分钟 `minute` 行（缺省补 0，含当前分钟）；
  - `mark_stream_connected` / `mark_stream_down` / `mark_not_running`（核心未运行时速率 / 会话清零，`message`「Mihomo 核心未运行」）；
  - `spawn_sampler(app)`（`setup` 启动）：每 500 ms 检查核心；未运行 → `mark_not_running`；运行中 → `resolve_client` → `prune_minute_rows(now - 24h)` → `open_traffic_stream` → `mark_stream_connected` → `timeout(3 s, response.chunk())` 读取并按行解析 tick → `apply_tick`；流断开 / 读取失败 / 3 s 空闲超时 → `mark_stream_down` → 400 ms 后重连；行缓冲上限 8192 字节；5 项单测 + 数据库 2 项。
- **命令与运行时**（`commands/traffic.rs`、`lib.rs`）：`get_traffic_state`（只读合并状态，命令 71 → **72**）；`.manage(TrafficManager::new())`；`setup` 在托盘初始化后 `spawn_sampler`。
- 未修改 `maintenance/diagnostics.rs`、备份包 v1 与 `bundle.rs`；无新依赖 / capabilities（`Cargo.toml` 仅追加 `windows-sys` feature）。

### 3.2 前端（React + TS）

- `types/traffic.ts`、`services/tauri.ts::getTrafficState()`、`hooks/use-traffic.ts`（`TRAFFIC_STATE_KEY = ["traffic","state"]`，1 s 轮询、`staleTime: 0`、`retry: false`、`refetchOnWindowFocus: false`；顶栏与仪表盘共用）。
- `utils/format.ts`：`formatTrafficBytes`（B / KB / MB / GB / TB 自适应小数位）与 `formatByteRate`（`…/s`）。
- `components/layout/TopBar.tsx`：`TrafficIndicator`（`topbar-traffic`；就绪时 `topbar-upload-rate` / `topbar-download-rate` 带 `ArrowUp` / `ArrowDown` 显示实时速率；否则 `topbar-traffic-idle`「流量采样中」/「流量未采样」；`title` 含实时速率 / 本次核心累计 / 今日累计或原因）。
- `features/dashboard/TrafficCard.tsx` + `DashboardPage.tsx` 接入（位于 `ExitIpCard` 之后、路线卡之前）：状态徽标 `traffic-status`（实时采样中 / 等待采样 / 核心未运行）、最近采样 `traffic-updated-at`（毫秒）、消息条 `traffic-message`、四项指标（`traffic-download-rate`、`traffic-upload-rate`、`traffic-session-download` / `traffic-session-upload`、`traffic-today-download` / `traffic-today-upload`）、最近 30 分钟上下行双柱趋势（`traffic-history` / `traffic-history-bar`，下行 `bg-chart-1` / 上行 `bg-chart-2`，`title` 为 `HH:mm 下行 … · 上行 …`，无数据提示「最近 30 分钟暂无流量记录」）、刷新按钮 `traffic-refresh`、加载骨架 / 错误重试 `traffic-error`、底部说明；页头描述与路线文案同步。

## 4. 安全与一致性约束（已满足）

- 前端仅经 `src/services/tauri.ts::getTrafficState()` 调用 `get_traffic_state`，不直接访问 Controller。
- Controller 流仍为回环地址 + Bearer Secret、`no_proxy`，不跟随重定向；`/traffic` 响应只解析 `up` / `down` / `upTotal` / `downTotal` 四个数值字段，其余内容忽略。
- `traffic_stats` 只存分钟 / 日聚合字节，不含连接、域名、进程、凭据或 Secret；重置 `all` 清空。
- 不新增第三方依赖、不新增 capabilities；实时采样只读取核心接口，不修改运行配置、不启停核心、不写系统代理 / 注册表。

## 5. 验收结果

- [x] 核心运行且收到真实流量时：`get_traffic_state` / 顶栏 / 仪表盘展示非零实时上行 / 下行速率，数值来自 `/traffic`（字节/秒），空闲回落 0；本次核心累计来自 `upTotal` / `downTotal`。实测下载 3 MB（源站 400 KB/s）：采样峰值下行 409600 B/s、界面 360–400 KB/s；上传 2 MB（300 KB/s）：采样峰值上行 524288 B/s、界面 512 KB/s；空闲 tick 后速率回落 0。
- [x] 流量写入 `traffic_stats`：存在对应分钟 `minute` 行与本地今天的 `day` 行，累加值 ≥ 实测传输量；今日累计与最近 30 分钟趋势来自数据库；分钟行超过 24 小时被清理、`day` 行保留。实测下载后 `sessionDownloadBytes = todayDownloadBytes = 3145921` 与日行 / 分钟行 / 最近 30 分钟合计一致；上传后日行 `upload_bytes = 2097435`；预置 25 h 前分钟行（111/222）在连接核心后被清理，昨日日行（333/444）保留。
- [x] 核心未运行 / 未就绪：不展示伪造速率（速率 0、ready false、session 0、可读 `message`），今日累计与历史保留；核心重启后本次核心累计重新开始，今日累计继续累加。实测停止后界面「核心未运行」/ 今日 3.00 MB / 会话 0 B / 历史柱保留；重启后空闲 session 0，再下载 1 MB 后 session 1048769 < today 4194909（界面 1.00 MB / 4.00 MB）。
- [x] 顶栏与仪表盘实时刷新（约 1 秒轮询）；核心启停状态切换正确（1.7 s 内采样时间与界面毫秒时间戳前进；核心停 / 启 / 重启后状态正确）。
- [x] `reset_app_data("all")` 清空 `traffic_stats`（0 行）并重置内存态；`config` 保留（今日 4194909 / 4 行保持，界面 4.00 MB 与历史柱保留）。
- [x] `cargo check --lib` 0 warning；`cargo test --lib` **333 passed / 0 failed**（新增 7 项：`database::traffic` 2、`traffic::service` 5）；`pnpm typecheck` / `pnpm build` 通过。
- [x] 桌面端真实端到端（真实 Mihomo + 真实限速 HTTP 上下行 + CDP + SQLite 核对）**22 / 22 通过、0 控制台错误**；真实用户 AppData / 系统代理 / Run 基线恢复、无残留进程 / 端口 / 临时文件；文档更新并提交推送 `origin/main`。

## 6. 测试命令

```bash
cd src-tauri && cargo check --lib
cd src-tauri && cargo test --lib
pnpm typecheck && pnpm build
```

桌面端端到端：临时调试启动器 + `pnpm dev` + CDP + 真实 Mihomo + 本地 HTTP 源站（`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-e2e/`）。

## 7. 实际结果

- **自动化检查**：`cargo check --lib` 0 warning；`cargo test --lib` **333 passed / 0 failed**（并行全量时段既有回环桩 `profiles::remote::tests::downloads_text_and_strips_bom`、`profiles::service::tests::refresh_updates_source_and_reports_failure_without_corrupting_state` 偶发失败，单线程全量时 `mihomo::proxies::tests::stub_batch_limits_concurrency_and_isolates_failures` 偶发失败，均单独复跑通过，I-019）；`pnpm typecheck` exit 0；`pnpm build` exit 0（仅既有 chunk 大小提示）。
- **桌面端端到端**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-e2e/`：`e2e.mjs`、`server.mjs`、`prep.mjs`、`cleanup.mjs`、`results.json`、`e2e.out`、`server.log`、`backup-manifest.json`、`cleanup-report.json`、截图 01–08）：**22 / 22 通过、0 控制台错误**。
  - A1–A2：测试 AppData 全新、无测试进程 / 端口占用、源站 19210 就绪；核心未运行初始态（顶栏「流量未采样」、卡片「核心未运行」、速率 0 B/s、会话 / 今日 0 B、最近采样「尚未收到」、消息「Mihomo 核心未运行」、30 根全 0 柱、IPC 状态一致）。
  - B1–B5：导入并启用本地测试配置（真实 `mihomo -t`，mixed-port 7893）→ 预置 25 h 前分钟行与昨日日行 → 启动真实核心，`/traffic` 流连通收到 tick（状态「实时采样中」、顶栏 ↑/↓ 0 B/s、最近采样含毫秒）→ 过期分钟行被清理、昨日日行保留 → 空闲 1.7 s 内采样时间与界面时间戳前进、速率保持 0 → 核心 PID 稳定。
  - C1–C4：经混合端口 7893 限速下载 3 MB（源站 400 KB/s，curl 退出码 0、HTTP 200 3145728 字节）→ 采样 33 点，峰值下行 409600 B/s、上行 101 B/s → 下载中界面：状态「实时采样中」、卡片 / 顶栏下行 360–400 KB/s、分钟柱出现非零 → 结束后速率回落 0，`sessionDownloadBytes = todayDownloadBytes = 3145921` 与 SQLite 日行 / 分钟行（101 / 3145921）及最近 30 分钟合计一致。
  - D1–D4：经混合端口限速上传 2 MB（`--limit-rate 300k`，HTTP 200 2097152 字节，源站收 2097152 字节）→ 采样 28 点，峰值上行 524288 B/s → 上传中卡片 / 顶栏上行非零（512 KB/s）→ 结束后速率回落 0，今日上行 2097435 / 下行 3146140 与日行一致，最近 30 分钟上行合计 ≥ 2 MB。
  - E1–E4：停止核心 → 速率 0 / ready false / session 0 / 消息「Mihomo 核心未运行」，今日 3146140 / 2097435 与历史（2 根非零柱）保留，顶栏「流量未采样」、卡片「核心未运行」/ 今日 3.00 MB / 会话 0 B；重启核心 → 空闲 session 0，今日与历史保留；再下载 1 MB（4.35 s）→ session 1048769 < today 4194909（界面 1.00 MB / 4.00 MB），日行同步。
  - F1–F2：`reset_app_data("config")` → 核心停止、今日 4194909 / 2097536 与 4 行（2 分钟 + 日行等）保留，界面 4.00 MB / 2 根历史柱 / 会话 0 B；`reset_app_data("all")` → `traffic_stats` 0 行、今日 / 会话 / 速率归零、最近 30 分钟全 0、界面 0 B 且显示「最近 30 分钟暂无流量记录」。
  - Z1：全程 0 异常 / 0 `console.error`。
  - 首轮 20/22 为脚本断言问题（`smRun.result` 笔误；同一分钟内仅 1 根非零柱被误要求 ≥ 2），修正断言后 22/22（第二次与第三次运行均 22/22）。
- **清理与恢复**：真实用户 AppData 测试前备份到 `appdata-backup/` 并原目录暂存，测试后移除测试目录并恢复原目录，逐文件 SHA-256 与 `backup-manifest.json` 一致（16 / 16，`diffs=[]`，`backupIntact=true`）；系统代理 5 键与 `original-proxy.json` 一致、Run 无 `LanBridge`、`StartupApproved\Run` 无 `LanBridge`；无残留 `lanbridge` / `launch_debug` / `mihomo` 进程，1420 / 9222 / 7890 / 7891 / 7893 / 9090 / 19210 全部空闲；临时启动器 `src-tauri/examples/` 与 `target/debug/examples/` 已删除。
- **已知边界**：见 `.agent/issues.md` I-033（`/traffic` 秒级快照增量、3 s 空闲超时重连、本地自然日、分钟明细 24 h / 日桶长期保留、仅聚合字节、失焦暂停轮询）。
- **下一步**：P4 整体验收（P4-ACCEPT）。
