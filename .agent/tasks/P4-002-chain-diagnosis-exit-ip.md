# P4-002 · 链路诊断与出口 IP 检测

- **阶段**：P4 特色功能（第 2 项）
- **状态**：✅ 完成（2026-12-26）
- **依赖**：P4-001 链式代理与多级链路（已完成）；P1-004 Controller 客户端；P3-007 诊断导出（不冲突）
- **关联需求**：`PROJECT_SPEC.md` 4.1（仪表盘当前出口 IP，由真实检测请求获取并显示检测状态）、4.5（链路连通性测试、DNS/TCP/TLS 检测和出口 IP 检测；展示每一跳状态、失败原因和诊断日志；必须通过出口 IP 或其他独立方式验证链路真实生效）

## 1. 目标

1. **链路诊断**：对选定链路执行真实、独立、不影响运行配置的端到端诊断，返回逐跳与各阶段结果：
   - 逐跳直连 TCP 探测（原始节点的 `server:port`，延迟 / 失败原因）；
   - 逐跳前缀路径探测（经临时诊断核心的第 i 跳前缀独立监听端口，真实转发 HTTP `http://www.gstatic.com/generate_204`）；
   - DNS 检测（临时诊断核心 `GET /dns/query` 查询 `www.gstatic.com` A 记录，返回答案 / 耗时 / 失败原因）；
   - TLS 检测（经整条链路访问 `https://www.gstatic.com/generate_204`，真实 TCP + TLS + HTTP）；
   - 出口 IP 检测（经整条链路出口 vs 不经代理直连，真实请求 IP 回显服务；记录端点、耗时、是否不同）；
   - 诊断日志（带时间戳 / 级别的可读日志，不含任何凭据 / Secret / 节点敏感字段）。
2. **仪表盘当前出口 IP**：真实检测当前出口 IP（核心就绪时经核心混合端口、遵循当前规则 / 所选节点；核心未运行 / 未就绪时直连并明确标注），显示检测状态、来源、耗时与时间，可手动重新检测。
3. **链路页诊断入口**：链路列表每条链路增加「诊断」按钮，点击后在原位置展开诊断面板（重跑 / 关闭 / 逐跳 / DNS / TLS / 出口 IP / 日志 / 失败原因）。

## 2. 真实 Mihomo 前置实验（已完成）

实验脚本：`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-experiment/exp1.mjs`、`exp2.mjs`（真实 Mihomo v1.19.35 + 本地 HTTP 代理桩 hop1/19101 → hop2/19102 → exit/19103 → origin/18199）。

- **`listeners[].proxy` 可用**：在诊断配置中为每个上游前缀添加 `type: mixed`、`listen: 127.0.0.1`、`proxy: <第 i 跳派生节点>` 的监听；经 17911（上游1 前缀）仅命中 `hop1`；经 17912（上游2 前缀）命中 `hop1 → hop2`；经 17913（出口前缀）命中 `hop1 → hop2 → exit`；经 mixed 17910 + `MATCH,链路组` 命中完整链路。`mihomo -t` 退出码 0，`/proxies` 正常。
- **`/dns/query` 可用**（配置 `dns.enable: true` 时）：`GET /dns/query?name=www.gstatic.com&type=A` 返回 `200` DNS JSON（`Answer[].data = "180.163.150.162"`）；DNS 未启用时返回 `500 {"message":"DNS section is disabled"}`；解析超时返回 `500 {"message":"context deadline exceeded"}`。`dns.listen` 与主核心共用会端口冲突，诊断配置必须移除 `listen`。
- **`mihomo` 启动需要 geodata**：临时工作目录缺少 `geoip.metadb` 时启动失败并尝试联网下载；诊断目录必须先 `geodata::ensure_installed`（内置数据写入）。
- **出口 IP 回显端点在当前网络实测**：`https://ipinfo.io/ip` 200（纯文本 IP），`http://ip-api.com/json/?fields=query` 200（JSON `query`），`https://api.ipify.org/?format=json` 连接重置；`https://www.gstatic.com/generate_204` 200/204 可直连访问。
- **`/proxies/{派生节点}/delay`** 也可经前缀节点真实测延迟（`链 · 上游2` 经 `hop1 → hop2 → www.gstatic.com:80` 成功 67ms）；本任务逐跳路径探测使用 `listeners` 更通用（可直接核对 HTTP 状态与读写耗时）。

## 3. 范围

### 3.1 后端（Rust）

- **模型**（`models/chain.rs` 追加，只读输出、不含凭据）：
  - `ChainDiagStep { ok, latencyMs?, status?, error? }`
  - `ChainDiagHop { index, role: "upstream"|"exit", node, derivedName, kind?, server?, port?, tcp, path }`
  - `ChainDiagDns { ok, query, recordType, latencyMs?, answers[], error? }`
  - `ChainDiagTls { ok, target, status?, latencyMs?, error? }`
  - `ChainDiagIpProbe { ok, ip?, latencyMs?, target?, error? }`
  - `ChainDiagExitIp { viaChain, direct, differs }`
  - `ChainDiagLogEntry { timeMs, level: "info"|"warn"|"error", message }`
  - `ChainDiagnosis { chainId, chainName, groupName, checkedAtMs, durationMs, ok, summary, hops, dns, tls, exitIp, logs }`
  - `ExitIpReport { ip?, source: "core"|"direct", target?, latencyMs?, checkedAtMs, message? }`
- **Controller 客户端**（`mihomo/controller.rs`）：新增 `query_dns(name, type)`（`GET /dns/query`，仅回环 + Bearer；解析 `Status` 与 `Answer[].data`；非 200 读取受限响应体中的 `message` 并脱敏 / 截断，归为新错误 `DnsQueryFailed`）。
- **诊断引擎**（`chain/diagnose.rs`，纯逻辑 + 真实网络 / 进程编排）：
  - `diagnose_chain(paths, db, chain_id)`：
    1. `override_lock()` 内读取链路、基础候选（`service::load_base`）、对强制启用副本 `plan_chains`（不改 DB / 文件）；找不到链路 → `AppError::Chain`；链路被跳过（缺失引用 / 派生名冲突）→ 返回 `ok=false` 的结构化结果（逐跳标注缺失 / 未执行原因 + 日志 + summary）。
    2. 逐跳直连 TCP 探测（并行，单次 3s 超时；DNS 解析 / 拒绝 / 超时可读原因；延迟毫秒）。
    3. 生成临时诊断配置：`mixed-port` + 每上游前缀一个 `listeners[]`（`proxy` 指向派生节点）；`proxies` 仅含该链派生节点副本；`proxy-groups` 仅含该链组 `链式代理 · <名称>`；`rules: [MATCH,<链组>]`；复制基础候选的 `dns`（强制 `enable: true`、移除 `listen`，缺省用最小可用配置）；随机 Secret；独立回环 Controller 端口。
    4. 在 `<app_data>/mihomo/diag/<uuid>/` 写入配置与 `geodata::ensure_installed`，以隐藏窗口方式启动真实 `mihomo.exe`（`binary::resolve_binary_path`）；轮询 `/version` 就绪（上限约 6s），失败读取临时日志尾部（脱敏）报错；`Drop` 守卫确保任何路径都终止进程并删除目录。
    5. 并行探测各跳前缀（上游 1..n 用各自监听端口，出口用 mixed 端口 + 链组）：HTTP `http://www.gstatic.com/generate_204`，成功按 2xx/3xx、记录状态码与耗时，失败原因可读（超时 / 连接失败 / 状态异常）。
    6. DNS：临时核心 `/dns/query?name=www.gstatic.com&type=A`，返回答案 / 耗时 / 失败原因。
    7. TLS：经出口客户端访问 `https://www.gstatic.com/generate_204`（真实 TLS 握手 + HTTP）。
    8. 出口 IP：经出口客户端与直连客户端分别依次尝试 `https://ipinfo.io/ip`、`http://ip-api.com/json/?fields=query`、`https://api.ipify.org/?format=json`（解析纯文本 IP / JSON `ip` / `query`，校验为合法 IP；记录端点与耗时；HTTPS 优先、HTTP 回退）；`differs = 两者均成功且不同`。
    9. 汇总 `ok = 全部逐跳 TCP 成功 && 全部前缀路径成功 && DNS 成功 && TLS 成功 && 经链出口 IP 成功`（直连 IP 失败不影响 `ok`，但记录原因）；`summary` 给出通过 / 未通过原因；`logs` 全程记录。
    10. 停止临时核心并删除临时目录；日志追加清理结果。打开诊断不修改 `config.yaml` / `override.yaml` / 数据库，也不要求主核心运行。
  - `detect_exit_ip(mixed_port, core_running)`：核心就绪时经 `127.0.0.1:<mixed_port>` 探测（`source = "core"`）；否则直连（`source = "direct"`，`message` 说明核心未运行 / 未就绪）；失败返回可读 `message` 与 `ip = null`。
  - 安全：日志 / 错误 / 返回值不含节点凭据、Secret、完整配置；reqwest 错误用 `without_url()`；所有 HTTP 请求仅发往回环代理 / 公开回显端点 / 固定测试地址。
- **命令**（`commands/chain.rs` + `lib.rs`，共 66 → 68 命令）：
  - `diagnose_chain(chainId: String) -> AppResult<ChainDiagnosis>`（async）
  - `detect_exit_ip() -> ExitIpReport`（async，复用 `runtime::query_runtime` 取 `mixed_port` / `process_running`）
- **纯函数单元测试**（`chain/diagnose.rs`）：
  - `parse_ip_echo` 纯文本 / ipify JSON / ip-api JSON / 非法内容；
  - 诊断配置生成（仅派生节点、`listeners` 端口与 `proxy` 对应、`dns` 强制 enable 且移除 `listen`、`MATCH` 规则）；
  - 出口 IP 端点尝试顺序与聚合结果（以纯函数模拟）；
  - 跳过链路（缺失引用）的结构化诊断结果（不启动进程，使用注入的 plan 结果 / 纯函数）。

### 3.2 前端（React + TS）

- `types/chain.ts`：诊断与出口 IP 类型。
- `services/tauri.ts`：`diagnoseChain(chainId)`、`detectExitIp()`。
- `hooks/use-chains.ts`：`useDiagnoseChain()`（mutation，失败保留错误供面板展示）。
- `hooks/use-exit-ip.ts`：`useExitIp()`（`["exit-ip"]`，`staleTime 30s`、`refetchInterval 60s`、`retry false`）；`use-mihomo-control.ts` 启停核心后失效 `["exit-ip"]`。
- `features/chains/ChainDiagnosisPanel.tsx`：诊断面板（加载 / 错误 / 成功；总体结论；逐跳列表含 TCP 与前缀路径结果；DNS / TLS / 出口 IP（经链 vs 直连 + 是否不同）卡片；可滚动诊断日志；重新诊断 / 关闭）。
- `features/chains/ChainsPage.tsx`：链路列表每条增加「诊断」按钮（`data-testid="chain-diagnose-<id>"`），点击在链路边展开面板，删除链路时自动收起。
- `features/dashboard/ExitIpCard.tsx` + `DashboardPage.tsx`：仪表盘「当前出口 IP」卡片（加载 / 成功 / 失败 / 手动重新检测；IP、来源徽标、检测端点与耗时、时间、说明）。
- 相关 `data-testid`：`chain-diagnose-<id>`、`diag-panel`、`diag-badge`、`diag-rerun`、`diag-close`、`diag-summary`、`diag-hop-<n>`、`diag-hop-tcp-<n>`、`diag-hop-path-<n>`、`diag-dns`、`diag-tls`、`diag-exit-chain`、`diag-exit-direct`、`diag-logs`、`exit-ip-refresh`、`exit-ip-value`、`exit-ip-source`、`exit-ip-message`。

### 3.3 非目标

- P4-003 DNS 诊断页（本任务仅在链路诊断中查询 DNS，不改设置页 / DNS 诊断板块）；
- P4-004 连接监控、P4-005 流量统计；
- UDP / 不同协议矩阵的自动验证（记录为已知边界，链路诊断复制节点定义，协议兼容性由 Mihomo `dialer-proxy` 决定）；
- 不新增设置项 / 不新增依赖 / 不新增 capabilities。

## 4. 安全与一致性约束

- 诊断仅用回环端口（随机空闲端口）；临时配置含派生节点定义（运行配置本就包含），写入 `<app_data>/mihomo/diag/<uuid>/config.yaml`，结束后删除目录；日志不回显 Secret / 节点凭据。
- 主核心运行中执行诊断不得影响其进程 / 端口 / 运行配置；诊断核心使用独立 `-d` 目录、独立端口与 Secret。
- 诊断不写 `config.yaml`、`override.yaml`、数据库；不改变所选节点 / 规则。
- 复用 `override_lock()` 读取基础候选与链路，避免与并发保存竞争；读取后立即释放再执行耗时网络探测。
- 请求地址固定：`http://www.gstatic.com/generate_204`、`https://www.gstatic.com/generate_204`、`www.gstatic.com`（DNS）、`https://ipinfo.io/ip`、`http://ip-api.com/json/?fields=query`、`https://api.ipify.org/?format=json`；不接受前端传入任意 URL。

## 5. 验收标准

- [x] 链路页可对任意链路执行诊断：逐跳显示 TCP 与经前缀路径结果（延迟 / 失败原因）；DNS、TLS、出口 IP（经链 vs 直连）与诊断日志均来自真实请求 / 真实临时 Mihomo。
- [x] 真实端到端（桌面应用 + 真实 Mihomo + 本地订阅 / 代理桩 / 测试域名）：诊断证明 `relay-a → relay-b → exit-node` 逐跳与完整链路真实转发；经链出口 IP 与直连不同且值来自出口节点真实返回；DNS / TLS 检测通过；诊断期间主核心不受影响且运行配置未改。
- [x] 失败场景（如上游节点不可达）诊断 `ok=false`，对应跳 / 阶段给出可读失败原因，日志可定位，诊断进程 / 目录已清理。
- [x] 仪表盘显示当前出口 IP（核心就绪时经核心当前所选节点 / 规则，节点切换后重新检测结果随之变化；核心停止时标注直连），显示检测状态与时间。
- [x] 链路引用缺失（被跳过）时执行诊断返回结构化原因，不启动临时进程、不崩溃。
- [x] `cargo check --lib` 0 warning；`cargo test --lib` 全部通过（新增诊断单测）；`pnpm typecheck` / `pnpm build` 通过。
- [x] 真实用户 AppData 与系统代理 / Run 基线恢复、无残留进程 / 端口 / 临时文件；文档提交并推送 `origin/main`。

## 6. 测试命令

```bash
cd src-tauri && cargo check --lib
cd src-tauri && cargo test --lib
pnpm typecheck && pnpm build
```

桌面端端到端：临时调试启动器 + `pnpm dev` + CDP + 真实 Mihomo + 本地订阅 / 代理桩 / 测试源站（`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-e2e/`）。

## 实际结果（2026-12-26）

- **状态**：✅ 完成；桌面端端到端 **21 / 21 通过、0 控制台错误**；`cargo test --lib` **296 passed / 0 failed**（新增 6 项诊断单测）；`cargo check --lib` 0 warning；`pnpm typecheck` / `pnpm build` 通过。
- **前置实验**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-experiment/exp1.mjs`、`exp2.mjs`）：真实 Mihomo v1.19.35 验证 `listeners[].proxy` 逐跳前缀监听可用、`/dns/query` 需 `dns.enable: true` 且 `dns.listen` 与主核心共用会端口冲突（诊断配置移除 `listen`）、临时目录缺 geodata 会联网下载失败（须 `geodata::ensure_installed`）。
- **后端**：
  - `models/chain.rs` 追加 `ChainDiagStep`、`ChainDiagHopRole`、`ChainDiagHop`、`ChainDiagDns`、`ChainDiagTls`、`ChainDiagIpProbe`、`ChainDiagExitIp`、`ChainDiagLogLevel`、`ChainDiagLogEntry`、`ChainDiagnosis`、`ExitIpReport`；`models/mihomo.rs` 追加 `DnsQueryOutcome`。
  - `mihomo/controller.rs::query_dns`：`GET /dns/query?name=&type=`（仅回环 + Bearer；解析 `Status` / `Answer[].data`；非 200 读取受限响应体 `message` 并脱敏截断，归 `DnsQueryFailed`）。
  - `chain/diagnose.rs`：
    - `diagnose_chain(paths, db, chain_id)`：`override_lock()` 内读取链路与基础候选（`service::load_base`），对强制启用副本执行 `plan_chains` 判定生效（不改 DB / 文件）；停用 / 引用缺失 / 派生名冲突 → `inactive_diagnosis` 结构化失败（`ok=false`、逐跳标注「引用缺失」或未生效原因、日志含「链路在当前配置中未生效，未启动临时诊断核心，也未执行网络探测」）。
    - 逐跳直连 TCP（并行 `TcpStream::connect_timeout`，3 s，错误分类超时 / 拒绝 / 解析失败）。
    - 临时诊断核心：`<app_data>/mihomo/diag/<uuid>/` 独立配置（仅该链派生节点副本 + 链组 + 每上游一个 `listeners[]`（`type: mixed`、`listen: 127.0.0.1`、第 i 跳派生名）+ `MATCH,<链组>` + 复制基础 `dns`（强制 `enable: true`、移除 `listen`，缺省最小 DNS）+ 随机回环端口（`allocate_ports(2 + hop_count)`）与新 Secret）；`geodata::ensure_installed`；隐藏窗口启动真实 `mihomo.exe -d dir -f config`，轮询 `/version` 就绪（6 s 上限）；`DiagCore` 的 `Drop` 保证终止进程并 `remove_dir_all`。
    - 探测：逐跳前缀 / 出口 HTTP `http://www.gstatic.com/generate_204`（8 s）；DNS 经临时核心 `/dns/query` 查询 `www.gstatic.com` A；TLS 经出口客户端 `https://www.gstatic.com/generate_204`（8 s）；出口 IP 经链与直连并行，依次 `https://ipinfo.io/ip`、`http://ip-api.com/json/?fields=query`、`https://api.ipify.org/?format=json`，`parse_ip_echo` 解析纯文本 / JSON `ip` / `query` / `origin` / `address`，`differs = 两者均成功且不同`。
    - `ok = 逐跳 TCP 全部成功 && 逐跳前缀路径全部成功 && DNS ok && TLS ok && 经链出口 IP ok`（直连 IP 失败不影响 `ok` 但记录原因）；`summary` 汇总失败项；`logs` 全程可读且不含凭据 / Secret。
    - `detect_exit_ip(mixed_port, core_running)` / `detect_exit_ip_with_manager(manager)`：核心就绪时经 `127.0.0.1:<mixed_port>` 探测（`source = "core"`）；否则直连（`source = "direct"`，`message` 说明「核心未运行」/「核心未就绪」）；失败返回 `ip = null` 与可读 `message`。
    - 不写 `config.yaml` / `override.yaml` / 数据库、不要求主核心运行；临时诊断配置含派生节点定义（运行配置本就包含），结束后删除目录。
  - `chain/mod.rs` 暴露 `diagnose`；`commands/chain.rs` 新增 async `diagnose_chain(app, db, chain_id)`、`detect_exit_ip(app)`，注册于 `lib.rs`（共 **68** 命令）。
- **前端**：
  - `types/chain.ts` 追加诊断 / 出口 IP 类型；`services/tauri.ts` 追加 `diagnoseChain` / `detectExitIp`；`hooks/use-chains.ts` 追加 `useDiagnoseChain`；新增 `hooks/use-exit-ip.ts`（`EXIT_IP_KEY = ["exit-ip"]`，`staleTime 30_000`、`refetchInterval 60_000`、`retry: false`、`refetchOnWindowFocus: false`）；`use-mihomo-control.ts` 启停核心 `onSettled` 失效 `["exit-ip"]`。
  - 新增 `features/chains/ChainDiagnosisPanel.tsx`（加载 / 错误 / 结果：总体徽标、`diag-summary`、逐跳 TCP 与前缀路径、DNS / TLS / 出口 IP（经链 vs 直连 + 是否不同）、可滚动日志、重新诊断 / 关闭）；`ChainsPage.tsx` 每条链路「诊断」按钮（`chain-diagnose-<id>`），删除链路自动收起。
  - 新增 `features/dashboard/ExitIpCard.tsx` 并接入 `DashboardPage.tsx`（加载骨架 / 错误重试 / IP、来源徽标「经核心当前出口」或「直连检测（未经核心）」、检测端点与耗时、检测时间、说明、手动重新检测）。
  - `data-testid`：`chain-diagnose-<id>`、`diag-panel`、`diag-badge`、`diag-rerun`、`diag-close`、`diag-summary`、`diag-hop-<n>`、`diag-hop-tcp-<n>`、`diag-hop-path-<n>`、`diag-dns`、`diag-tls`、`diag-exit`、`diag-exit-diff`、`diag-exit-chain`、`diag-exit-direct`、`diag-logs`、`diag-error`、`exit-ip-refresh`、`exit-ip-value`、`exit-ip-source`、`exit-ip-message`。
- **测试**：
  - `chain/diagnose.rs` 新增 6 项单测（`parse_ip_echo`、诊断配置生成、探测顺序 / 聚合、跳过链路结构化结果等）。
  - `cargo test --lib`：首次全量 294 passed / 2 failed（均为既有 `profiles::service` 回环桩偶发，单独重跑通过，I-019）；复跑 **296 passed / 0 failed**。
  - `pnpm typecheck` / `pnpm build` 通过（仅既有 chunk 体积提示）；修复 `ChainDiagnosisPanel.tsx` 未使用变量 TS6133。
- **桌面端端到端**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-e2e/`：`stubs.mjs`、`e2e.mjs`、`read-proxy.ps1`、`original-proxy.json`、`results.json`、`e2e.out`、`stubs.log`、截图 `01-ui-diagnosis-passed.png`、`02-ui-diagnosis-failed.png`、`03-dashboard-exit-ip-core.png`、`04-dashboard-exit-ip-direct.png`、`05-ui-diagnosis-inactive.png`）：**21 / 21 通过、0 控制台错误**。
  - 通过：UI 创建「诊断链路」`relay-a → relay-b → exit-node` 与规则、启动核心；`diagnose_chain` 返回 `ok=true`、3 跳 TCP / 前缀 HTTP 204、DNS / TLS 成功、经链出口 IP `203.0.113.13` 与直连真实公网 IP 不同（`differs=true`）、日志 16+ 条含逐跳与清理标签；诊断期间 `config.yaml` / `override.yaml` 逐字节未变、主核心 PID 不变、`diag` 目录为空、仅 1 个 mihomo 进程、桩日志顺序 `hop1 → hop2 → exit` 且 `spare` 零命中；UI 面板展示逐跳 / DNS / TLS / 出口 IP / 日志、重新诊断、关闭。
  - 失败场景：停 `exit` 桩后诊断 `ok=false`，第 3 跳 TCP 拒绝 / 路径 HTTP 502、TLS 失败、经链 IP 失败，DNS 与直连 IP 仍成功，无副作用；UI 显示「存在问题」；恢复桩后再次通过。
  - 仪表盘：`select_proxy` 切换 `relay-a → relay-b → exit-node` 时 `exit-ip-value` 依次变为 `.11` / `.12` / `.13`，来源「经核心当前出口」；停止核心后显示直连真实公网 IP、来源「直连检测（未经核心）」、`exit-ip-message` 含「核心未运行」。
  - 未生效链路：删除规则并启用 `/sub2` 订阅使链路跳过（`effective=false`、`missingRefs` 3 项）→ 结构化失败「诊断未通过：链路未生效：…」、全部跳「引用缺失」、未启动临时进程 / 未创建目录、桩零命中、UI 显示「存在问题」且日志含「未启动临时诊断核心」。
  - 收尾：系统代理与原始快照一致、无 `system_proxy_state.json`、无 lanbridge / mihomo 残留、测试端口空闲、`diag` 目录空。
- **已知边界**：UDP / 不同协议矩阵未自动验证（由 Mihomo `dialer-proxy` 决定）；出口 IP 依赖公网回显端点与本机网络，端点失败自动回退下一端点（e2e 中 `ipinfo.io` 经桩拒绝后回退 `ip-api.com`）；DNS 诊断页属 P4-003。
- **清理与恢复**：测试 AppData 已删除；清理时 `Remove-Item` 因 `com.lanbridge.desktop` 前缀同时将真实用户 AppData 备份送入回收站，已从回收站（`$RYY8PVO.desktop`）完整恢复真实用户 AppData，逐项核对 6 项（`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`）与测试前基线一致，`config.yaml` 不含测试标记、`mihomo` 下无 `diag`；系统代理 5 键与 `original-proxy.json` 一致、Run 无 `LanBridge`、无残留进程；`src-tauri/examples`、`target/debug/{examples,incremental,build/lanbridge}` 已清理。教训：测试清理时隔离备份目录名不得含 `com.lanbridge.desktop` 子串。
- **下一步**：P4-003 DNS 诊断（开工前细化任务卡）。

