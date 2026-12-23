# P2-003 · 代理组与节点运行时、真实延迟测试与切换（Proxies）

| 项 | 内容 |
|---|---|
| 编号 | P2-003 |
| 阶段 | P2 · 基础代理 |
| 状态 | ✅ 完成（2026-12-23） |
| 依赖 | P2-002（可用运行配置）、P1-004（Controller API 客户端） |
| 开始日期 | 2026-12-23（同日完成） |

## 目标

通过 Mihomo Controller API 读取真实代理组与节点，发起核心侧真实延迟测试并支持策略切换，接入「代理」页面。节点、延迟、可用状态全部来自运行中的 Mihomo，不用任何模拟数据；核心未运行或未就绪时界面给出明确原因而非假列表。

## 范围

- 做：
  - **Controller 扩展**（`src-tauri/src/mihomo/controller.rs`）：
    - `GET /proxies`：只反序列化白名单字段（`name`、`type`、`now`、`all`、`history` 最近一项的 `delay` / `time`、`alive`、`udp`），其它字段（含可能出现的配置细节）不读取、不转发；
    - `PUT /proxies/{name}`：请求体 `{"name":"<target>"}`，用于 Selector 组切换；名称按 URL path segment 规则编码（支持中文、空格、`/` 等特殊字符，不直接字符串拼接）；
    - `GET /proxies/{name}/delay?timeout=<ms>&url=<encoded>`：单节点 / 组延迟测试；`timeoutMs` 限定范围（如 1000–10000，默认 5000），`url` 仅允许 `http` / `https` 且默认 `http://www.gstatic.com/generate_204`；
    - `ControllerError` 扩展或复用可读分类：超时 / 无可用节点 / 404 未知节点 / 不支持切换 / 未授权等，错误文本不含 Secret 与原始响应体。
    - **实现前先验证**：用真实 Mihomo v1.19.35 验证 `/proxies/{name}/delay` 对普通节点、Selector 组、URLTest 组的真实行为，以及超时 / 失败时的状态码与响应体；如组延迟需改用 `/group/{name}/delay` 或响应结构不同，以实测为准接入并在 `decisions.md` 记录，不按记忆硬编码。
  - **节点补充信息**：Mihomo `/proxies` 不返回节点服务器与端口。Rust 侧解析当前运行配置（`mihomo/config.yaml` 的静态 `proxies` 列表）为基础节点补充 `server` / `port`；**只读取这两个字段**，`password`、`uuid`、私钥、`sni`、`ws-opts` 等一律不解析/不返回。`proxy-providers` 提供的节点无静态配置可查，`server` / `port` 为可空（标注来源限制），不伪造。
  - **业务视图与命令**（`src-tauri/src/mihomo/proxies.rs` + `commands/mihomo.rs`）：
    - `get_mihomo_proxies` → `MihomoProxiesView { running, ready, mode?, groups: [{ name, type, now, all, selectable }], nodes: [{ name, type, server?, port?, delayMs?, alive?, udp? }], updatedAtMs, message? }`：
      - 进程未运行 / Controller 不可达 / 未就绪：不返回假条目，以 `running` / `ready=false` + `message` 描述原因；
      - `selectable` 仅对实测支持 `PUT /proxies/{name}` 的类型（如 `Selector`）为 `true`，其余组（URLTest / Fallback / LoadBalance 等）由核心自动选择、界面只读展示；
      - `delayMs` 取 `history` 最近一次真实延迟（无则空）。
    - `test_proxy_delay(name, url?)` → `ProxyDelayResult { name, ok, delayMs?, error?, testedAtMs, url }`；超时与失败以 `ok=false` + 可读 `error` 返回，不伪造 0 或默认值。
    - `test_proxies_delay(names, url?, timeoutMs?)`：批量测速，Rust 侧并发上限（如 4），单项失败不影响其余；返回逐项结果；限制单次数量上限（如 200）。
    - `select_proxy(group, name)`：先确认 `name` 在该组 `all` 列表中，`PUT` 后重新读取 `/proxies` 确认 `now` 已变化并返回最新视图；核心拒绝时返回可读错误。
    - 选择持久化：由 Mihomo 自身处理（P2-002 合并配置显式 `profile: store-selected: true`），本任务不写 SQLite；验证重读 / 重启核心后选择保持。
  - **前端「代理」页** `src/features/proxies/ProxiesPage.tsx`（替换占位）：
    - 数据：`useMihomoProxies`（轮询约 3 s，复用 Query 约定）、`useTestProxyDelay` / `useTestProxiesDelay`（mutation，逐项 pending 与结果）、`useSelectProxy`（`onSettled` 刷新代理视图与运行状态）；全部经 `services/tauri.ts`。
    - 状态：核心未运行 / Controller 未就绪（引导去仪表盘启动或等待）、加载骨架、失败横幅 + 重试、仅 DIRECT/REJECT 无真实节点（引导去「配置」导入）、正常列表。
    - 代理组卡片：组名、类型徽标、当前选择；`Selector` 组内节点可点击切换（切换中、失败原因提示、更新后当前项高亮）；非选择组只读并提示“由核心自动选择”；组内节点展示协议、`server:port`（可用时）、延迟与可用状态。
    - 节点视图 / 搜索筛选：关键词过滤（名称 / 服务器）、类型筛选、按延迟排序开关（未测排后）；单节点测速按钮与“测速当前结果”批量按钮，测速中逐项 loading；延迟用语义色分档（如 `<200ms` success / `<500ms` warning / 其余 danger），超时与失败明确显示“超时 / 失败”；未测显示“未测试”，不显示 `0 ms`。
    - 页面内说明：延迟来自核心真实请求，需要节点可用与网络可达；批量测速有并发限制。
  - 测试：
    - Stub Controller：`/proxies` 白名单解析（含中文 / 空格 / 斜杠名称与额外敏感字段不泄露）、`PUT` 请求体与 path 编码、delay 成功 / 超时（504 / 408 等按实测）/ 404 / 401 分类、批量并发上限与单项失败隔离、非法 `url` / 越界 timeout 拒绝；
    - 真实 Mihomo 端到端（临时目录 + 测试配置：包含静态节点、`Selector` 组、`URLTest` 组；测试用本地 HTTP stub 作为延迟测试目标以确保确定性）：读取组与节点 → 对本地节点测速得到核心返回的真实毫秒数 → 对不可达目标得到超时 / 失败 → 切换 `Selector` 组后 `now` 变化且重新启动核心后保持（`store-selected`）→ 停止核心后返回未运行状态；
    - 返回结构与错误文本断言不含 `password` / `uuid` / Secret 等字段值；
    - 前端 `pnpm typecheck`、`pnpm build`；桌面会话启动后配合 P2-002 导入的配置做实际界面验证（列表、过滤、测速、切换、错误状态）。

## 验收标准

- [x] `get_mihomo_proxies` 返回运行中 Mihomo 的真实代理组与节点；核心未运行 / 未就绪时不发请求、不展示假节点，并给出明确原因
- [x] 单节点与批量延迟测试由核心发起真实请求，成功显示核心返回的毫秒数，超时 / 失败如实展示；批量并发受限且单项失败不影响其余
- [x] `Selector` 组节点切换真实生效（`/proxies` 的 `now` 变化），重启核心后选择保持；非选择组不允许切换并有说明
- [x] 界面支持搜索、类型筛选、按延迟排序；加载 / 空 / 失败 / 未就绪状态齐全；未测节点不显示伪造延迟
- [x] IPC 返回值与错误不包含节点凭据字段（password / uuid / 私钥等）与 Controller Secret
- [x] `cargo check` 0 warning、`cargo test --lib` 通过（含真实 Mihomo 代理与延迟测试）、`pnpm typecheck` / `pnpm build` 通过；文档更新

## 实际结果（2026-12-23）

### 1. 实现前真实 Mihomo v1.19.35 探测结论（已写入 D-025）

- `/proxies`：顶层 `{ proxies: { <name>: {...} } }`；组类型 `Selector` / `URLTest` / `Fallback` / `LoadBalance` / `Relay`，节点类型 `Http` / `Socks5` / `Direct` / `Reject` 等；`now` / `all` 仅组有；节点 `history` 为数组，最近一项 `delay`（`0` 表示失败）；存在内置 `GLOBAL`（Selector 组）/ `COMPATIBLE` / `DIRECT` / `REJECT` / `REJECT-DROP` / `PASS` / `PASS-RULE`。
- `GET /proxies/{name}/delay?timeout=<ms>&url=<encoded>`：
  - 成功：`200 {"delay": N}`（整数毫秒）；**普通节点、Selector 组、URLTest 组均返回同一结构**（组内测速取最优），无需改用 `/group/{name}/delay`（其返回 `{成员: 毫秒}` 映射，未采用）；
  - 超时：`504 {"message":"Timeout"}`（约等待 `timeout + 150 ms`）；
  - 节点连接被拒绝 / 不可达：`503 {"message":"An error occurred in the delay test"}`；
  - 未知节点：`404 {"message":"Resource not found"}`；缺失 / 非法 url：`503`；非整数或缺失 timeout：`400`；
  - 测速目标返回 200（非 204）时仍成功；url 允许 `127.0.0.1` 回环；
  - 无 / 错 Authorization：`401`。
- `PUT /proxies/{name}`：请求体 `{"name":"<target>"}`，**必须带 `Content-Type: application/json` 且 UTF-8 编码**（否则中文目标被按 Latin-1 解码返回 `400 proxy not exist`）；成功 `204` 空体；目标不可选 / 非 Selector 组返回 `400 {"message":"Selector update error: proxy not exist"}`；对节点 PUT 返回 `400 {"message":"Must be a Selector"}`；未知组 `404`；非 JSON `400`；无 / 错鉴权 `401`。
- 选择持久化：`profile.store-selected: true` 时核心在工作目录写出 `cache.db`，重启核心后 `now` 保持（实测 PROXY 与 `测试 组/一` 两组重启后均保持）。
- 探测注意点：若启动 Mihomo 的进程环境带有 `HTTP_PROXY` / `HTTPS_PROXY` 等代理变量（如 WorkBuddy 会话注入），延迟测试请求会被该环境代理劫持导致 `503`；清除这些变量后恢复。正常从桌面启动应用不带该变量（记入 D-025 与 issues I-016）。

### 2. Rust 实现

- `models/mihomo.rs`：新增 `MihomoProxiesView`、`ProxyGroupView`、`ProxyNodeView`、`ProxyDelayResult`、`ProxyDelayBatchResult`（均 camelCase）。
- `mihomo/controller.rs`：`ControllerClient` 增加 `#[derive(Clone)]`；新增 `ProxyEntry`、`get_proxies()`（白名单字段反序列化，按名称排序）、`get_delay(name, url, timeout_ms)`、`update_selector(group, target)`；`proxy_url(&[segments])` 基于 `reqwest::Url` + `path_segments_mut().push()` 自动 percent-encode（中文 / 空格 / `/`）；PUT 使用 `.json()`（UTF-8 JSON + Content-Type）；delay 请求总超时 `timeoutMs + 3000ms`；错误按状态码分类为 `ProxyNotFound` / `SwitchRejected` / `DelayTimeout` / `DelayFailed` / `DelayRejected` / `Unauthorized` / `InvalidResponse`，**不读取非 2xx 响应体**。
- `mihomo/proxies.rs`（新）：
  - `load_static_endpoints` 仅用 `serde_yaml_ng` 读取 `mihomo/config.yaml` 静态 `proxies` 的 `name/server/port`，其余字段不解析；provider 节点无静态信息时 `server/port = null`；
  - `classify_entries` 排除内置组 `GLOBAL`、内置节点类型（Direct/Reject/RejectDrop/Pass/PassRule/Compatible）与内置组名；组判定 `is_group_type || !all.is_empty()`；`selectable` 仅 `Selector`；`delay_ms` 取 `history` 最后一项且仅 `> 0`；
  - `query_proxies` 用 `tokio::join!` 读取 `/proxies` 与 `/configs`（mode）；进程未运行 / 无 Secret / 非回环端口 / 未就绪时经 `unavailable_view` 返回 `running/ready=false`、空组与空节点、`message`；
  - `test_delay` / `run_single`：校验名称、URL（仅 http/https、禁 userinfo、≤2048 字符、默认 `http://www.gstatic.com/generate_204`）、超时（1000–10000 ms，默认 5000）；测速超时/失败返回 `ok=false, error=...`；
  - `test_batch_delays` / `run_batch`：1–200 个名称、`Semaphore(4)` + `JoinSet` 并发，结果按输入顺序落位，单项失败隔离；
  - `select_proxy`：读取 `/proxies` 确认组存在 → 组必须为 Selector → 目标必须在该组 `all` 中 → 必要时 `PUT` → 重新读取完整视图确认 `now == target` 后返回最新视图；核心拒绝/不匹配返回可读错误。
- `core/error.rs`：新增 `AppError::Proxy(String)`（「代理错误：…」）。
- `commands/mihomo.rs` + `lib.rs`：新增并注册 `get_mihomo_proxies`、`test_proxy_delay`、`test_proxies_delay`、`select_proxy`；`mihomo/runtime.rs::parse_loopback_port` 改为 `pub(crate)` 复用；`mihomo/mod.rs` 导出 `proxies`。

### 3. 前端实现

- `types/proxy.ts`（新）：与 Rust 返回结构一一对应的 TS 类型。
- `services/tauri.ts`：新增 `getMihomoProxies()`、`testProxyDelay()`、`testProxiesDelay()`、`selectProxy()`。
- `hooks/use-proxies.ts`（新）：`PROXIES_VIEW_KEY`；`useMihomoProxies`（3 s 轮询，失败不重试）；`useTestProxyDelay` / `useTestProxiesDelay`（`onSettled` 刷新代理视图）；`useSelectProxy`（`onSuccess` 直接写入最新视图，`onSettled` 刷新代理视图 + `mihomo/runtime-status` + `mihomo/status`）。
- `features/proxies/ProxiesPage.tsx` 重写：未运行卡片（引导前往仪表盘 / 重新检测）、运行未就绪卡片、骨架、失败横幅重试、无可用组/节点引导前往配置、正常视图；代理组卡片（类型徽标、可手动切换 / 由核心自动选择徽标、当前选择、Selector 成员点击切换与切换中状态、非 Selector 只读列表）；节点区搜索（名称 / 服务器）、协议筛选、按延迟排序开关（成功项升序、未测 / 失败在后）、单节点测速与「测速当前结果」批量测速（逐项 loading、单次 200 截断提示）、延迟语义色分档（<200 成功 / <500 警告 / 其余危险）、「未测试」不显示 `0 ms`、超时 / 失败徽标与可读原因、底部关于真实延迟与并发上限的说明。
- `components/layout/nav-items.ts`：代理页描述更新为「代理组、节点真实延迟测试与 Selector 切换」。

### 4. 验证结果

- `cargo check --lib`：0 warning。
- `cargo test --lib`：**106 passed**（本轮新增 10 项：controller 3 项——白名单读取与敏感字段不泄露、delay 状态码分类、PUT 编码路径与 UTF-8 请求体；proxies 7 项——视图分类与凭据不泄露、静态端点只读、URL / 超时 / 名称校验、未运行拒绝、Stub 批量并发上限（峰值 ≤4）与失败隔离及顺序、真实 Mihomo 端到端读取/测速/超时/失败/批量/切换/重启持久化/停止、最小配置空视图）。
- `pnpm typecheck`：通过；`pnpm build`：通过（`dist/assets/index-C9mIm_CV.css` 50.12 kB / `index-De8n1vwv.js` 484.67 kB）。
- 桌面会话 + WebView2 CDP 端到端（`E:\WorkBuddy\2026-12-22-16-51-19\p2-003-e2e\`，真实应用 + 真实 Mihomo + 本地 HTTP 代理 / 挂起桩 + 从「配置」导入并启用测试 YAML）：**38 / 38 通过**，无控制台未捕获异常，截图 01–11。覆盖：
  - 核心未运行：未运行卡片、无任何代理条目、视图 `running=false/ready=false/groups=[]/nodes=[]`、测速与切换返回「未运行」；
  - 导入并启用配置（真实 `mihomo -t`）、启动核心后视图 `ready=true/mode=rule`：4 个组（`PROXY`、`AUTO`、`FALLBACK 组`、`测试 组/一`）与 5 个节点，排除 `GLOBAL` / 内置策略；字段严格白名单；仅 Selector 组 `selectable=true`；静态节点 `server/port` 正确（Http / Socks5）；IPC 与视图均不含 Secret / 节点用户名密码；
  - 页面语义：组类型徽标、只读提示、静态端点、「未测试」徽标（无 `0 ms` 徽标）；非 Selector 组无切换按钮；Selector 组成员按钮与当前项高亮禁用；
  - 搜索（名称「挂起」1 项；服务器 `18870` 2 项）、协议筛选（Socks5 1 项）、清除筛选恢复 5 项；
  - 单节点真实测速：本地节点成功显示毫秒；拒绝节点失败并显示「延迟测试失败（节点不可达、连接被拒绝或测试地址无效）」；挂起节点默认 5000 ms 真实超时（实测 5152 ms）显示「超时」；
  - 批量测速：成功 2 个失败 3 个；按延迟排序成功项升序在前（7 ms、9 ms）其余在后，可关闭恢复名称顺序；
  - IPC 参数校验：timeout 500 / 20000、`ftp://`、内嵌凭据 URL、空名称列表、201 个名称均被拒绝；批量 `["拒绝节点","本地HTTP节点","挂起节点"]` 1200 ms 超时，顺序保持且单项失败隔离；单测默认 URL 正确；
  - 切换：非法切换（非成员 / 非 Selector / 组不存在）返回可读错误；UI 点击将 `PROXY` 切至「挂起节点」、将含空格与斜杠的 `测试 组/一` 切至「拒绝节点」，提示与高亮更新、IPC 视图 `now` 一致；
  - 停止核心后回到未运行卡片且测速被拒绝；重启核心后两组 `now` 保持（`store-selected`），真实测速仍可用，视图仍无 Secret / 凭据；
  - 清理：验证后关闭应用与桩服务、移除临时启动器、清理本轮测试应用数据目录、按约定删除 `target/debug/incremental` 与 `target/debug/build/lanbridge`。

### 5. 遗留 / 说明

- 应用未在「设置」中提供自定义并发数 / 默认测速 URL（P2 范围外，使用内置默认值）。
- 环境代理变量对核心测速的影响属部署注意点（I-016）；正常桌面双击启动不受影响。
- 未做：节点排序自定义、按分组内节点测速快捷操作、延迟历史曲线（后续阶段按需）。

## 测试命令

```bash
cd src-tauri && cargo check && cargo test --lib
cd /e/project/loom_pc && pnpm typecheck && pnpm build
```
