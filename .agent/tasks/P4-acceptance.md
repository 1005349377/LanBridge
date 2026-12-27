# P4 验收 · 特色功能整体验收

| 项 | 内容 |
|---|---|
| 编号 | P4-ACCEPT |
| 阶段 | P4 · 特色功能 |
| 状态 | ✅ 完成（2026-12-27；端到端 25/25、0 控制台错误、单测 333 passed） |
| 依赖 | P4-001 ~ P4-005（均 ✅ 完成） |
| 开始日期 | 2026-12-27 |

## 目标

对 P4 特色功能五张任务卡（P4-001 链式代理与多级链路、P4-002 链路诊断与出口 IP 检测、P4-003 DNS 诊断、P4-004 连接监控、P4-005 流量统计）做一次整体验收：复核各任务卡验收项与实际结果、自动化测试基线，并在干净的桌面会话中跑通一条覆盖 P4 全链路的端到端联调：

**远程订阅启用（真实 `mihomo -t`）→ 创建链路「验收链路」（relay-a → relay-b → exit-node）并建规则使 `chain.test` 走入链组 → 启动真实核心，经混合端口 7893 访问 `http://chain.test:18299/...` 由桩日志证明逐跳 `hop1 → hop2 → exit → origin` 真实转发 → 链路诊断（逐跳 TCP / 前缀 HTTP / DNS / TLS / 经链与直连出口 IP 对照）+ 仪表盘出口 IP 卡片随节点切换变化 → DNS 诊断（核心未运行临时诊断核心 / 运行中核心命中策略 / fake-ip-filter 不接管）→ 连接监控（真实长连接列表、字段来自 `/connections`、搜索筛选、二次确认关闭指定连接）→ 流量统计（`/traffic` 实时速率、本次核心 / 今日累计、`traffic_stats` SQLite 与界面一致、停止核心后保留今日）→ 退出与基线核对**。

## 范围

- 做：
  - 复核 `.agent/tasks/P4-001 ~ P4-005` 勾选项、实际结果与 `architecture.md` / `decisions.md` / `issues.md` 一致性。
  - 自动化检查：`cargo check --lib`、`cargo test --lib`、`pnpm typecheck`、`pnpm build`。
  - 桌面会话 + CDP 整体验收端到端脚本（`E:/WorkBuddy/2026-12-22-16-51-19/p4-accept-e2e/`），输出 `results.json` 与截图。
  - 结束后关闭应用 / 核心 / 桩 / Vite，还原真实用户 AppData，核对系统代理与 Run 注册表为基线值、无残留进程 / 端口，清理临时启动器与构建缓存。
- 不做：
  - 不新增功能、不改业务代码（验收中若发现缺陷按 `issues.md` 登记，另行修复）。
  - 不进入 P5。

## 联调环境

- `E:/WorkBuddy/2026-12-22-16-51-19/p4-accept-e2e/`；隔离测试数据目录（测试开始前把真实 `%APPDATA%\com.lanbridge.desktop` 复制备份并原名暂存为 `com.lanbridge.desktop.p4-accept-bak`，测试结束原样恢复并逐文件 SHA-256 核对）。
- 真实 Mihomo v1.19.35（`mihomo -t`、普通核心、临时诊断核心）、真实 SQLite `lanbridge.db`。
- 本地桩：订阅 HTTP 服务（校验 token，含 4 个 HTTP 节点与 DNS fake-ip / 策略 / fake-ip-filter）、源站（accept / hold / download）、4 个 HTTP 代理节点桩（hop1 19721 / hop2 19722 / exit 19723 / spare 19724，`ip-api.com` 按节点返回可区分出口 IP `203.0.113.11 ~ .14`，`www.gstatic.com:80` 返回 204，`www.gstatic.com:443` 隧道真实公网）、两个本地 UDP DNS 上游（stubA 15384 / stubB 15385）。
- 桌面会话启动：临时 `src-tauri/examples/launch_debug.rs`（设置 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` 后调用 `lanbridge_lib::run()`）经 `explorer.exe` 启动；环境变量清除 `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY`（大小写）。

## 联调链路（端到端设计）

### 阶段 A · 基线与初始态

1. **基线**：测试 AppData 全新（真实数据已暂存）、无 `lanbridge` / `launch_debug` / 测试 `mihomo` 进程、1420 / 9222 / 7890 / 7891 / 7893 / 9090 空闲、系统代理与 `original-proxy.json` 一致、Run 注册表与 `original-run.json` 一致、桩端口就绪。
2. **初始态真实**：仪表盘 `ExitIpCard` 显示直连检测结果与「直连检测（未经核心）」来源（核心未运行）；`TrafficCard` 显示「核心未运行」且无伪造速率；连接页显示未运行不可用态。

### 阶段 B · 链式代理、真实转发、链路诊断与出口 IP（P4-001 / P4-002）

3. **订阅 + 链路 + 规则**：导入并启用远程订阅（真实 `mihomo -t`，DPAPI 密文，`sourceUrl` 脱敏）；创建链路「验收链路」（hops `relay-a` → `relay-b`，exit `exit-node`，启用）；创建规则 `DOMAIN,chain.test,链式代理 · 验收链路`、`DOMAIN,ipinfo.io,PROXY`、`DOMAIN,ip-api.com,PROXY`；`get_chains_state` 显示 `effective=true`、无缺失引用；`config.yaml` 含派生节点 / `dialer-proxy` / 链组 / 规则。
4. **界面展示**：链式代理页展示链路与「生效」状态；代理页展示真实 `链式代理 · 验收链路` 组。
5. **启动核心 + 真实链路转发**：启动核心就绪；经 7893 访问 `http://chain.test:18299/accept-1` 与 `/accept-2` 均返回 `200 ORIGIN-OK`，桩日志顺序为 `proxy hop1 CONNECT 127.0.0.1:19722` → `proxy hop2 CONNECT 127.0.0.1:19723` → `proxy exit CONNECT chain.test:18299` → `origin GET ...`，`spare` 零命中。
6. **链路诊断（UI + 结构化）**：链式代理页点击链路诊断 → 徽标「通过」、摘要含「诊断通过」、3 跳 TCP 成功、DNS / TLS 成功、经链出口 IP `203.0.113.13` 与直连不同；诊断无副作用（配置 / override 未变、主核心 PID 不变、诊断目录清空、仅 1 个 mihomo）。
7. **出口 IP 卡片**：切换 `PROXY` 到 `relay-a` → 仪表盘 `ExitIpCard` 显示 `203.0.113.11`「经核心当前出口」；切到 `exit-node` → `203.0.113.13`。

### 阶段 C · DNS 诊断（P4-003）

8. **核心未运行（临时诊断核心）**：停止核心；设置页 DNS 诊断卡片诊断 `www.example.test` A → 徽标「解析成功」、答案 `10.0.0.1`、执行方式「独立临时诊断核心」、Fake-IP 实测落在 `198.18.*` 网段；`diag` 目录为空、无临时核心残留。
9. **运行中核心 + 命中策略**：启动核心；诊断 `a.policy.test` A → 答案 `10.0.0.2`、命中策略 `+.policy.test` → `127.0.0.1:15385`、执行方式「运行中的核心」，stubB 收到查询、stubA 未收到。
10. **fake-ip-filter**：诊断 `filtered.test` A → 答案 `10.0.0.9`、Fake-IP 不接管、实测不在 Fake-IP 网段。

### 阶段 D · 连接监控（P4-004）

11. **真实长连接**：经 7893 建立 2 条长连接：`http://127.0.0.1:18299/hold-direct`（DIRECT）与 `http://chain.test:18299/hold-chain`（经链组）；连接页在轮询周期内出现 4 行（来自 `/connections`）：2 条 `curl.exe` 用户连接（直连目标 `127.0.0.1:18299` / 规则 `Match` / `DIRECT`，经链目标 `chain.test:18299` / 规则 `Domain, chain.test` / 策略 `链式代理 · 验收链路` / 反转链路 `链式代理 · 验收链路 → 验收链路 · 出口`；字段含来源、TCP、HTTP、进程真实路径、上下行字节、开始与持续时长、活跃、可关闭）+ 核心原生报告的 2 条链内部 dialer 连接（`kind=Inner`，链 `验收链路 · 上游1` / `验收链路 · 上游2`，目标 `127.0.0.1:19722/19723`，无 host / 进程 / 规则）。
12. **搜索筛选**：搜索 `chain.test` → 仅保留 1 行且匹配计数「匹配 1 条 / 共 4 条活跃连接」，清空后恢复 4 行。
13. **关闭指定连接（二次确认）**：对 DIRECT 连接点击关闭 → 行内确认 → 确认关闭 → 对应 curl 退出（码 18）、直连行消失（剩余 3 行：经链连接 1 + 链内部 2）、经链 curl 仍存活；再关闭经链连接 → 经链 curl 退出、2 条链内部 dialer 连接随之消失并回到空态（0 行）；全程不写 SQLite（表清单无连接表、schema 5）。

### 阶段 E · 流量统计（P4-005）

14. **采样就绪**：核心运行中 `get_traffic_state` 为 `running=true, ready=true`、`lastSampleAtMs` 持续推进；顶栏显示 ↑ / ↓ 速率、仪表盘 `TrafficCard` 状态「实时采样中」。
15. **限速下载与汇总一致**：经 7893 限速下载 2 MB（源站 `/download?mb=2&rate=450`）：下载中实时下行速率非零（卡片 / 顶栏 / IPC 一致）、结束后回落 0；今日累计 `todayDownloadBytes` 与 SQLite 今日 `day` 行逐字节一致（上行 / 下行）、分钟行与最近 30 分钟合计均等于今日累计且 ≥ 2 MB；`sessionDownloadBytes` ≥ 2 MB 且不超过今日累计（与今日累计之差为采样基线之前的既有流量，≤ 4 KiB）。
16. **停止核心**：`stop_mihomo` → 采样停止（`ready=false`、速率 0、会话累计 0）、今日累计与历史保留，界面卡片「核心未运行」且今日数值保留、顶栏「流量未采样」；SQLite 日行保留且 ≥ 2 MB。

### 阶段 F · 收尾与基线核对

17. **退出与清理**：停止核心并结束应用 / Vite / 桩；还原真实 AppData 并逐文件 SHA-256 核对；系统代理 5 键与基线一致、Run 注册表无 `LanBridge`、无 `LanBridge` 适配器；无 `lanbridge` / `launch_debug` / 测试 `mihomo` 进程与测试端口占用；临时启动器与构建缓存已清理。
18. **0 控制台错误**。

## 验收标准

- [x] P4-001 ~ P4-005 任务卡验收项与实际结果一致，文档（`architecture.md` / `decisions.md` / `issues.md`）一致
- [x] `cargo check --lib` 0 warning、`cargo test --lib` 全量通过（333 passed 基线）、`pnpm typecheck` / `pnpm build` 通过
- [x] 干净数据目录下 P4 整体端到端全链路通过：链式代理真实生效并验证出口 IP；连接列表来自 Mihomo API；流量数据有真实来源（SQLite 一致）；DNS 诊断真实结果
- [x] 结束后真实用户 AppData 原样恢复，测试数据 / 临时启动器 / 缓存清理完成
- [x] 验收结论与遗留问题写入 `.agent` 文档（`P4-acceptance.md`、`current-task.md`、`completed.md`、`project.md`、`AGENTS.md`、`README.md`、`issues.md`）并提交推送

## 测试命令

```bash
cd /e/project/loom_pc
pnpm typecheck && pnpm build
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo check --lib
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo test --lib
```

## 实际结果（2026-12-27）

- **结论**：**通过**。P4-001 ~ P4-005 任务卡验收项与实际结果、`.agent` 文档一致；无业务代码缺陷、无业务代码变更（验收期间未修改任何产品代码）；P4 全链路在干净隔离数据目录中真实跑通，真实用户数据已原样恢复。
- **任务卡与文档复核**：P4-001（链式代理与多级链路，端到端 34/34、单测 290 passed、schema 4）、P4-002（链路诊断与出口 IP，端到端 21/21、单测 296 passed、68 命令）、P4-003（DNS 诊断，端到端 25/25、单测 313 passed、69 命令）、P4-004（连接监控，端到端 22/22、单测 320 passed、71 命令）、P4-005（流量统计，端到端 22/22、单测 333 passed、72 命令、schema 5）任务卡均 ✅ 并已记录实际结果；`architecture.md`（72 命令、schema 5、P4 模块边界与数据流）/ `decisions.md` / `issues.md`（I-029 ~ I-033）与实现一致，本阶段无需变更；FIX-001 已关闭 I-023 / I-025 / I-027。
- **自动化检查**（日志 `E:/WorkBuddy/2026-12-22-16-51-19/p4-accept-{typecheck,build,cargo-check,cargo-test}.log`）：
  - `pnpm typecheck`：exit 0。
  - `pnpm build`：exit 0（仅 chunk > 500 kB 提示）。
  - `cargo check --lib`：exit 0、**0 warning**。
  - `cargo test --lib`：**333 passed / 0 failed**（21.03 s；本轮 I-019 未复现）。
- **桌面端端到端**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-accept-e2e/`：`e2e.mjs`、`stubs.mjs`、`prep.mjs`、`cleanup.mjs`、`results.json`、`e2e-run7.log`、`cleanup-report.json`、截图 `01` ~ `12`）：干净数据目录 + 真实 Mihomo v1.19.35（普通核心 + 临时诊断核心）+ 真实 SQLite + 本地订阅 / 源站 / 4 个代理节点桩 / 2 个 UDP DNS 上游，**25 / 25 通过、0 控制台错误、无致命项**。
  - **A 基线（A1–A3）**：测试 AppData 全新、无残留进程、端口 1420 / 9222 / 7890 / 7891 / 7893 / 9090 与桩端口就绪、系统代理 / Run 与基线一致；核心未运行初始态真实（流量卡片「核心未运行」、顶栏「流量未采样」、0 B/s、30 根零柱；出口 IP 卡片直连检测合法 IPv4 并标注「直连检测（未经核心）」；连接页「Mihomo 核心未运行」不可用态、无表格 / 伪造行）。
  - **B 链式代理 / 真实转发 / 链路诊断 / 出口 IP（B1–B6）**：远程订阅启用（真实 `mihomo -t`、DPAPI、`sourceUrl` 脱敏为 `?token=***`）→ 链路「验收链路」（relay-a → relay-b → exit-node）生效、规则 `DOMAIN,chain.test,链式代理 · 验收链路` → 启动真实核心（mixedPort 7893、仅 1 个 mihomo）→ 经 7893 两次访问 `http://chain.test:18299/accept-1|2` 返回 `200 ORIGIN-OK`，桩日志按序 `hop1 → hop2 → exit → origin`，spare 零命中；代理页展示真实链组与派生节点；UI 链路诊断徽标「诊断通过」、3 跳逐跳 TCP / 前缀 / DNS（`www.gstatic.com A → 198.51.100.10`）/ TLS（`HTTP 204`）成功、经链出口 `203.0.113.13`（ip-api.com）与直连 `60.167.105.252` 不同，诊断无副作用（运行配置 / override 逐字节未变、主核心 PID 不变、诊断目录为空）；仪表盘出口 IP 卡片随 `PROXY` 切换 relay-a `203.0.113.11` → exit-node `203.0.113.13`，来源均「经核心当前出口」。
  - **C DNS 诊断（C1–C4）**：核心未运行时 UI 诊断 `www.example.test A` 走独立临时诊断核心 → 答案 `10.0.0.1`、`NOERROR（0）`、Fake-IP 实测 `198.18.0.4`、无残留核心 / 目录；运行中核心诊断 `a.policy.test A` 命中 `nameserver-policy +.policy.test → 127.0.0.1:15385` 仅 stubB 收到查询、答案 `10.0.0.2`、来源「运行中的核心」；`filtered.test A` 命中 `fake-ip-filter` 不接管 → 答案 `10.0.0.9`、实测不在 Fake-IP 网段；诊断期间运行配置 / override 逐字节未变、主核心 PID 不变、诊断目录为空。
  - **D 连接监控（D1–D5）**：2 条真实长连接 → 连接页 4 行来自 `/connections`（2 条 `curl.exe` 用户连接 + 2 条核心原生 `kind=Inner` 链内部 dialer 连接；字段含目标 / 地址 / 来源 / 进程与真实路径 / 规则 / 策略 / 反转链路 / 上下行 / 开始时间 / 持续时长 / 活跃 / 关闭）；搜索 `chain.test` → 1 行（匹配 1 条 / 共 4 条活跃连接），清空恢复 4 行；行内二次确认关闭 DIRECT → curl 退出码 18、直连行消失、剩余 3 行（经链 1 + Inner 2）、经链 curl 存活；再关闭经链 → curl 退出、2 条 Inner 随之消失、回到空态 0 行；schema 5、表清单含 `traffic_stats` 且无任何连接表。
  - **E 流量统计（E1–E5）**：采样就绪（IPC `running=true, ready=true`、`lastSampleAtMs` 有效、卡片「实时采样中」、最近采样含毫秒、30 根柱）；经 7893 限速下载 2 MB（curl 退出 0、HTTP 200、2097152 字节、5.88 s）：采样 22 次峰值下行 `360448 B/s`、界面下载中卡片 `144 KB/s` 与顶栏 ↓ 非零且带 `/s`、非零柱出现；结束速率回落 `0 B/s`，`sessionDownloadBytes = 2105895`、`todayDownloadBytes = 2106376`（差值 481 B 为采样基线前上一分钟的既有流量）、与 SQLite 今日日行（上行 582 / 下行 2106376）逐字节一致、分钟行与最近 30 分钟合计均等于 2106376、卡片 / 顶栏今日显示 `2.01 MB`；停止核心后 `running=false, ready=false`、实时速率 0、会话清零，今日 2106376 与 SQLite 日行保留、卡片「核心未运行」保留今日 `2.01 MB`、顶栏「流量未采样」。
  - **F 收尾与基线（F1、Z1）**：验收全程未接管系统代理、未写 Run 注册表（系统代理 5 键与基线一致、Run 无 `LanBridge`、无 `system_proxy_state.json`）；全程 0 控制台错误。
- **脚本迭代（7 轮，均为端到端脚本自身问题，产品代码零修改）**：第 1 轮 B2 代理页锚点时机（核心未运行时无数据）+ B4 DNS 桩缺 `www.gstatic.com` 记录 → 桩补记录、代理页断言移到启动核心后；第 2 轮代理页仍过早 → 与第 3 轮合并到核心就绪后；第 3 轮 D1 期望 2 行实际 4 行（核心报告的 2 条 `Inner` 链内部 dialer 连接，经 CDP / IPC 确认属核心原生数据）→ 断言改为 4 行 / 3 行 / 空态并区分用户连接与 Inner；第 4 轮 D3 二次确认脚本在等待阶段误点 `conn-confirm` 导致重复点击 → 改为先检查存在再点一次；第 5 轮 E1 顶栏出现残余真实流量（`180 B/s` / `8.35 KB/s`）+ E4 `session === today` 忽略采样基线前 481 B 既有流量 → 改为速率格式断言与「session ≤ today、差值 ≤ 4 KiB、today 与日行逐字节相等」；第 6 轮 E3 抓取瞬间下行 `144 KB/s` 低于脚本硬编码 150000 B/s 阈值 → 界面阈值放宽为 ≥ 64 KB/s（峰值由 E2 保证）；第 7 轮 **25 / 25**。
- **验收观察（非缺陷，已登记 I-034）**：使用链式代理时，Connections 页会展示核心原生报告的链内部 dialer 连接（`kind=Inner`、以派生节点 `验收链路 · 上游1 / 上游2` 为策略，无目标域名 / 进程 / 规则，关闭经链用户连接后随之消失）；数据真实且与 `/connections` 一致，仅对普通用户可能造成理解成本，后续可评估折叠或加注说明。另：`sessionDownloadBytes` 为采样会话累计（首采样基线起算），与今日累计的差值来自采样基线前的既有流量，属设计语义而非误差。
- **清理与恢复**：真实用户 AppData 16 文件测试前逐文件 SHA-256 备份并原名暂存（`com.lanbridge.desktop.p4-accept-bak`），测试后 `cleanup.mjs` 移除测试 AppData 并恢复暂存目录，**16 / 16 哈希一致**（`diffs=[]`、`backupIntact=true`、`E:/WorkBuddy/2026-12-22-16-51-19/p4-accept-e2e/cleanup-report.json`）；系统代理 5 键与 `original-proxy.json` 一致（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`）、Run 无 `LanBridge`、`StartupApproved\Run` 无 `LanBridge`；无 `lanbridge` / `launch_debug` / `mihomo` 残留进程与测试端口占用（用户原有 `clash-verge` 27080 / `verge-mihomo` 49888 全程未触碰）；临时启动器 `src-tauri/examples/`、`target/debug/examples/` 已删除；Vite 与桩服务已停止。
- **遗留**：无阻断项；观察项 I-034（连接页展示链内部 `Inner` 连接，低）；其余 P4 已知边界见 I-029（链式代理）、I-030（链路诊断）、I-031（DNS 诊断）、I-032（连接监控）、I-033（流量统计）。下一步：**P5 发布与稳定性**（安装包、图标、自动更新、崩溃日志、迁移、安全审查），待开始。
