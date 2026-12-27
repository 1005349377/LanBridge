# P4-004 · 连接监控

- **阶段**：P4 特色功能（第 4 项）
- **状态**：✅ 完成（2026-12-27）
- **依赖**：P1-004 Controller 客户端（已完成）；P2-003 `/proxies` 白名单与就绪态约定；P3-007-A 诊断导出约定（不冲突）
- **关联需求**：`PROJECT_SPEC.md` 4.6 Connections（连接）：通过 Mihomo Connections API 展示来源地址、目标域名/IP/端口、进程信息（若系统和核心能够提供）、命中规则、使用的代理/策略组、上下行流量、连接时间和连接状态；支持关闭指定连接、搜索和筛选；实时连接信息不写入 SQLite。P4 验收：连接列表来自 Mihomo API。第 11 节高风险操作（关闭连接）需要清晰确认。

## 1. 目标

1. **实时连接列表**：连接页（`/connections`）实时展示运行中 Mihomo `GET /connections` 的活跃连接：
   - 每行展示：目标（域名 / 嗅探域名 / 目标 IP + 端口、网络与类型）、来源地址（来源 IP + 端口）、进程（核心提供时展示进程名与路径；未提供时明确说明「核心未提供」）、命中规则（规则类型 + 匹配内容）、策略与链路（命中策略组及完整链路，如 `PROXY → 节点` 或 `DIRECT`）、上下行流量、连接开始时间与已持续时长、状态（活跃）；
   - 页首概览：核心状态、活跃连接数、核心自启动以来累计上行 / 下行（`uploadTotal` / `downloadTotal`）、最近刷新时间；每 2 秒自动轮询，可手动刷新；
   - 核心未运行 / Controller 未就绪 / 不可达时：不返回任何伪造连接，只展示可读状态与原因，不发起无效请求。
2. **搜索与筛选**：关键词搜索（目标域名 / 目标 IP / 端口 / 来源 / 进程名与路径 / 规则类型与内容 / 策略与链路），网络类型筛选（全部 / TCP / UDP），命中策略筛选（全部 + 当前列表中的策略组名）；显示匹配数 / 总数，空结果与筛选无结果分别提示，支持清空筛选。
3. **关闭指定连接**：每行「关闭」→ 行内二次确认（确认关闭 / 取消）→ 经核心 `DELETE /connections/{id}` 立即断开该连接；成功后提示并刷新列表，失败给出可读错误；不会关闭其他连接，不影响核心运行或其他配置。
4. **安全与数据边界**：
   - `/connections` 响应仅按白名单反序列化（id、metadata 的目标 / 来源 / 进程 / 规则相关字段、chains、upload、download、start、rule、rulePayload、总额），其余字段（`providerChains`、`sourceGeoIP`、`uid` 等）不读取、不转发；
   - 所有文本在返回前单行化、脱敏并截断；返回值与错误不包含 Secret；
   - 实时连接只存在内存与查询响应中，**不写入 SQLite**、不写文件、不修改运行配置、不重启核心。

## 2. 真实 Mihomo 前置实验（已完成，2026-12-27）

实验脚本：`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-experiment/exp.mjs`（真实 Mihomo v1.19.35 + 本地持有连接 TCP 服务 + 本地上游 HTTP 代理桩；结果 `exp-default.json` / `exp-always.json`）。

- **`GET /connections`**（需 Bearer；无鉴权 `401`）返回：
  `{"downloadTotal":0,"uploadTotal":165,"connections":[{...}],"memory":0}`；无连接时 `connections` 为 `null`（不是 `[]`）。
  连接字段：`id`、`metadata`（`network: "tcp"`、`type: "HTTP"`、`sourceIP`、`sourcePort: "49683"`（字符串）、`destinationIP`、`destinationPort: "19100"`（字符串）、`host`、`dnsMode`、`process`、`processPath`、`sniffHost` 等）、`upload`、`download`、`start: "2026-12-27T18:37:46.3310061+08:00"`（RFC3339，7 位小数 + 时区偏移）、`chains`、`rule: "Domain"`、`rulePayload: "slow.test"`。
- **`chains` 顺序**：选中代理组节点时为 `["TEST-NODE","PROXY"]`（末端节点在前、策略组在后）；直连为 `["DIRECT"]`。展示时反转为 `PROXY → TEST-NODE`。
- **进程信息**：核心默认配置（`find-process-mode` 缺省）下 `process` / `processPath` 为空字符串；配置 `find-process-mode: always` 后返回 `process: "curl.exe"`、`processPath: "C:\\Windows\\System32\\curl.exe"`。因此界面按核心实际返回展示，空时标注「核心未提供」。
- **`DELETE /connections/{id}`**：存在 / 不存在 / 非 UUID / 超长 id 均返回 `204`（不存在也视为成功）；被关闭的连接立即从列表消失，客户端请求因连接被断开而异常结束、curl 以非 0 退出码（实测 `18`，非 `502`）退出。
- **`DELETE /connections`**（全部关闭）：`204`，所有连接消失；`POST /connections` → `405`。
- **`uploadTotal` / `downloadTotal`**：核心自启动以来的累计值，关闭连接后不减少。

## 3. 范围

### 3.1 后端（Rust）

- **模型**（新增 `models/connections.rs`，`models/mod.rs` 导出）：
  - `ConnectionView { id, network, kind, host, sniffHost?, destinationIp, destinationPort, sourceIp, sourcePort, process?, processPath?, rule, rulePayload, chains, uploadBytes, downloadBytes, startedAtMs?, startedAtText }`（camelCase，字符串均已脱敏 / 截断）
  - `ConnectionsState { running, ready, connections, totalUploadBytes, totalDownloadBytes, updatedAtMs, message? }`
- **Controller 客户端**（`mihomo/controller.rs`）：
  - 新增 `ConnectionEntry { id, network, kind, host, sniff_host, destination_ip, destination_port, source_ip, source_port, process, process_path, rule, rule_payload, chains, upload, download, start }` 与 `ConnectionsSnapshot { upload_total, download_total, connections }`；
  - `get_connections() -> Result<ConnectionsSnapshot, ControllerError>`：`GET /connections`，白名单反序列化（端口字段兼容字符串 / 数字；`connections: null` → 空列表）；响应体上限 4 MiB；
  - `close_connection(id) -> Result<(), ControllerError>`：`DELETE /connections/{id}`（id 按路径段编码），`2xx` 成功，`401/403` → `Unauthorized`，其余非 2xx → `HttpStatus`。
- **服务**（新增 `connections/mod.rs`、`connections/service.rs`）：
  - `get_connections_state(manager) -> ConnectionsState`：未运行 → 不请求，`running=false, ready=false`；凭据缺失 / Controller 不可达 / 异常 → 可读 `message`；成功 → 映射为 `ConnectionView`（单行化脱敏、截断、端口解析、RFC3339 `start` 解析为 Unix 毫秒、chains 保留核心顺序、空进程 / 嗅探字段转为 `None`）；错误后复查进程状态，区分核心刚好退出。
  - `close_connection(manager, id) -> AppResult<()>`：本地校验 id（去空白、非空、≤ 128 字符、无控制字符 / 空白）；核心未运行 → 可读错误；调用 `DELETE /connections/{id}`；错误脱敏。
  - `parse_rfc3339_ms(text) -> Option<u64>`：纯函数解析 `YYYY-MM-DDTHH:MM:SS(.fraction)?(Z|±HH:MM)`（含时区偏移与闰年），非法返回 `None`。
- **错误**（`core/error.rs`）：新增 `AppError::Connection(String)`（「连接错误：…」）。
- **命令**（新增 `commands/connections.rs`，`lib.rs` 注册，命令 69 → **71**）：
  - `get_connections_state()`（async，只读）
  - `close_connection(id: String)`（async）
- **诊断导出**：本任务不新增导出区块（连接为实时数据；不修改 `maintenance/diagnostics.rs`）。
- **单测**：Controller 白名单解析 / 缺省与 null / 端口兼容 / 关闭请求与错误分类；`parse_rfc3339_ms`（含偏移、小数、闰年、非法）；`ConnectionView` 映射（脱敏截断、空字段、chains 上限）；id 校验；`AppError::Connection` 文本。

### 3.2 前端（React + TS）

- `types/connections.ts`：`ConnectionView`、`ConnectionsState`。
- `services/tauri.ts`：`getConnectionsState()`、`closeConnection(id)`。
- `hooks/use-connections.ts`：`useConnectionsState()`（2 秒轮询，`retry: false`）；`useCloseConnection()`（`onSettled` 失效 `["connections","state"]`）。
- `features/connections/ConnectionsPage.tsx`（重写占位页）：
  - 页头「连接」+ 徽标「P4 · 连接监控」+ 刷新按钮；说明数据来源与不写 SQLite；
  - 概览：核心状态、活跃连接数、累计上行 / 下行、最近刷新时间；
  - 未运行 / 未就绪：状态卡片（`connections-unavailable`）与引导文案，不显示表格与筛选；
  - 筛选：关键词输入（`connections-search`）、网络类型（`connections-filter-network`）、命中策略（`connections-filter-policy`）、匹配计数（`connections-match-count`）、清空筛选（`connections-clear-filters`）；
  - 列表：表格行（`data-testid="connection-row"`），单元格 `conn-target-host` / `conn-target-addr` / `conn-network` / `conn-kind` / `conn-source-addr` / `conn-process-name` / `conn-process-path` / `conn-rule-text` / `conn-policy-name` / `conn-policy-chain` / `conn-upload` / `conn-download` / `conn-start-time` / `conn-duration` / `conn-status` / 操作区 `conn-close` / `conn-confirm` / `conn-cancel`；
  - 关闭：行内二次确认，进行中禁用并显示加载态；成功 / 失败提示条（`connections-notice`）；
  - 空状态：无活跃连接（`connections-empty`）与筛选无匹配（`connections-empty-filtered`）；加载骨架（`connections-loading`）；IPC 错误重试卡片（`connections-error`）。
- `components/layout/nav-items.ts`：`/connections` 描述更新为实时连接监控。
- 非目标：不新增依赖 / 不新增 capabilities / 不新增迁移；不改代理页、仪表盘与诊断导出；不实现 P4-005 流量统计（累计值仅来自 `/connections` 的 `uploadTotal` / `downloadTotal`）。

## 4. 安全与一致性约束

- 前端仅经 `src/services/tauri.ts` 调用 `get_connections_state` / `close_connection`，不直接访问 Controller。
- Controller 请求仍为回环地址 + Bearer Secret，`no_proxy`；`DELETE` 路径段编码；错误不读取 / 回显响应体，不含 Secret。
- `/connections` 白名单只读取：`id`、`metadata.{network,type,sourceIP,sourcePort,destinationIP,destinationPort,host,sniffHost,process,processPath}`、`rule`、`rulePayload`、`chains`、`upload`、`download`、`start`、`uploadTotal`、`downloadTotal`；不读取 / 不转发 `providerChains`、`sourceGeoIP`、`destinationGeoIP`、`uid`、`dscp` 等其余字段。
- 返回前所有字符串 `sanitize_log_line` + `truncate_chars`；`chains` 最多 8 项、每项 ≤ 128 字符；关闭连接只发 `DELETE /connections/{id}`，不关闭全部连接。
- 不写 SQLite / 不写文件 / 不修改配置 / 不启停核心。

## 5. 验收标准

- [x] 连接页展示真实 `GET /connections` 数据：目标、来源、进程（可用时）、命中规则、策略与链路、上下行流量、开始时间与时长、状态；每 2 秒自动刷新且可手动刷新。
- [x] 核心未运行 / Controller 未就绪 / 不可达时显示可读状态，无伪造连接；核心启动后自动出现连接、停止后自动回到未运行状态。
- [x] 搜索与筛选（关键词 / 网络类型 / 命中策略）真实生效，匹配计数正确，空状态区分无连接与无匹配，可清空筛选。
- [x] 关闭指定连接：行内二次确认；确认后该连接立即从核心断开并从列表消失，其他连接与核心进程不受影响；取消不产生副作用；非法 id / 核心未运行时返回可读错误。
- [x] 返回值 / 错误不含 Secret 与白名单外字段；全程不写 SQLite（数据库文件哈希不变）。
- [x] `cargo check --lib` 0 warning；`cargo test --lib` 全部通过（新增连接监控单测）；`pnpm typecheck` / `pnpm build` 通过。
- [x] 真实端到端（桌面应用 + 真实 Mihomo + 本地持有连接服务 / 上游代理桩 + CDP）通过；真实用户 AppData / 系统代理 / Run 基线恢复、无残留进程 / 端口 / 临时文件；文档提交并推送 `origin/main`。

## 6. 测试命令

```bash
cd src-tauri && cargo check --lib
cd src-tauri && cargo test --lib
pnpm typecheck && pnpm build
```

桌面端端到端：临时调试启动器 + `pnpm dev` + CDP + 真实 Mihomo + 本地持有连接服务 / 上游代理桩（`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-e2e/`）。

## 7. 实际结果

- **状态**：✅ 完成（2026-12-27）。
- **前置实验**（真实 Mihomo v1.19.35 + 本地持有连接 TCP 服务 + 本地上游 HTTP 代理桩；`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-experiment/`：`exp.mjs`、`exp-default.json`、`exp-always.json`）：`/connections` 无 Bearer → `401`；默认 `find-process-mode` 下 `process` / `processPath` 为空串，配置 `find-process-mode: always` 后返回 `curl.exe` 与 `C:\Windows\System32\curl.exe`；`chains` 顺序为 `["TEST-NODE","PROXY"]`（末端节点在前、策略组在后），直连 `["DIRECT"]`；`start` 形如 `2026-12-27T18:37:46.3310061+08:00`；`uploadTotal` / `downloadTotal` 为核心自启动累计且关闭连接后不减少；`DELETE /connections/{id}` 对存在 / 不存在 / 非法 / 超长 id 均 `204`，关闭后连接立即消失且客户端连接断开。
- **后端**：`models/connections.rs`（`ConnectionView` 22 字段 + `ConnectionsState`，camelCase）；`mihomo/controller.rs` 新增 `ConnectionEntry` / `ConnectionsSnapshot` / `get_connections()`（`GET /connections`，白名单反序列化，端口字段兼容字符串 / 数字，`connections: null` → 空列表，响应体上限 4 MiB）/ `close_connection(id)`（`DELETE /connections/{id}`，路径段编码，2xx 成功、`401/403` → `Unauthorized`、其余 → `HttpStatus`，不读响应体），`read_limited_body(response, limit)` 参数化；`mihomo/proxies.rs::resolve_client` 提升为 `pub(crate)`；`connections/{mod,service}.rs`：`get_connections_state`（未运行不请求；`ConnectionView` 投影：脱敏单行化截断、`network` 小写、端口非法为 0、`chains` 取前 8 项并过滤空串、`start` RFC3339 解析为毫秒 / 失败保留原文、最多 2000 条并在 `message` 说明截断；失败复查进程状态）、`close_connection`（id trim 后非空、≤128 字符、无空白 / 控制字符；核心未运行报错；映射 `AppError::Connection`）、`parse_rfc3339_ms`（小数秒、`Z` / `±HH:MM` 偏移、闰年）；`core/error.rs` 新增 `Connection`（「连接错误：…」）；`commands/connections.rs` 2 命令注册于 `lib.rs`（共 **71** 命令）。
- **前端**：`types/connections.ts`（`ConnectionView` / `ConnectionsState`）；`services/tauri.ts` `getConnectionsState` / `closeConnection`；`hooks/use-connections.ts`（`CONNECTIONS_STATE_KEY = ["connections","state"]`，2 s 轮询、`staleTime: 0`、`retry: false`；`useCloseConnection` `onSettled` invalidate）；`features/connections/ConnectionsPage.tsx` 重写占位页（概览 5 格、不可用卡片（未运行 / 运行中未就绪）、截断提示、无连接空态、关键词 / 网络类型 / 命中策略筛选与匹配计数、表格行（目标 / 地址 / 网络 / 类型 / 嗅探域名 / 来源 / 进程或「核心未提供」/ 规则 / 策略 / 反转链路 `策略 → … → 末端节点` / 上下行 / 开始时间 / 持续时长 / 状态 / 关闭）、行内二次确认、提示条、无匹配空态与清空筛选、加载骨架 / 错误重试）；`nav-items.ts` 描述更新。
- **测试**：`cargo check --lib` 0 warning；`cargo test --lib` **320 passed / 0 failed**（新增 7 项：`connections::service` 5 + `mihomo::controller` 2；期间既有 `profiles::service` 回环桩偶发失败一次，单独复跑通过后全量通过，I-019）；`pnpm typecheck` / `pnpm build` 通过。
- **桌面端端到端**（桌面会话 + 临时调试启动器 + CDP + 真实 Mihomo v1.19.35 + 本地持有连接服务 `127.0.0.1:19200/19201` + 本地上游 HTTP 代理桩 `127.0.0.1:19202`；`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-e2e/`：`stubs.mjs`、`e2e.mjs`、`results.json`、`e2e.log`、`stubs.log`、`vite.log`、`original-proxy.json`、`original-run.json`、`backup-manifest.json`、截图 `01-ui-core-stopped.png` ~ `08-ui-core-stopped-again.png`）：**22 / 22 通过、0 控制台错误**。A1–A5（空 AppData 基线、未运行不可用态与无表格、导入启用含 `find-process-mode: always` 的真实校验通过配置、启动核心后空态「0 条」、记录 SQLite / 配置哈希基线）；B1–B3（经混合端口 7893 建立 3 条真实长连接：2 条直连 `127.0.0.1:19200` + 1 条经 `E2E-NODE` 代理到 `127.0.0.1:19201`，页面 2 s 内自动出现 3 行；字段全部来自核心：`DstPort, 19200` / `DIRECT` / `DstPort, 19201` / `PROXY → E2E-NODE`、进程 `curl.exe` + 真实路径、来源端口、上下行非零、开始时间与「已持续 1 秒」；未手动刷新时「最近刷新」2.6 s 内推进、累计 `260 B / 12.2 KB`）；C1–C4（关键词 `19201` → 1 行、`E2E-NODE` → 1 行、`curl.exe` → 3 行、无结果空态 + 清空筛选恢复 3 行；UDP → 0 行 + 无匹配空态、TCP → 3 行；PROXY → 1 行、DIRECT → 2 行与匹配计数）；D1–D6（行内确认面板与取消零副作用；关闭一条 DIRECT 后列表 2 行、被关连接 curl 退出码 18 其余存活、累计不减少；IPC 关闭不存在 id 返回成功且不误关；IPC 空 id / 含空白 id 返回「连接 ID 不能为空」/「含非法字符」且零副作用；关闭 PROXY 连接后上游代理桩记录 `stubProxy closed`；关闭最后一条后回到「当前没有活跃连接」空态且 3 个 curl 全部异常退出）；E1–E3（全程 `lanbridge.db` / `-wal` / `-shm` 哈希不变、表仅 `app_settings / chain_configs / process_rules / profiles / routing_rules / schema_migrations`、`config.yaml` 哈希不变、无 override 变化；核心 PID 不变且仅 1 个 mihomo 进程、系统代理与原始快照一致、无 `system_proxy_state.json`；停止核心后自动回到「Mihomo 核心未运行」、7890/7891/7893/9090 端口释放）；Z1（0 控制台错误、代理一致、无残留 mihomo 进程与端口）。首轮 20/22 两处失败均为脚本断言问题（原断言 curl 输出 `502`，实际为连接被断开、curl 非 0 退出），已修正断言后 22/22。
- **已知边界**（见 `.agent/issues.md` I-032）：核心对不存在的连接 id 也返回 `204`，工具层视为成功；持续时长基于最近一次 2 s 轮询快照；`chains` 最多 8 项、连接最多展示 2000 条（截断时 `message` 说明）；进程信息依赖核心 `find-process-mode`（默认可能为空并显示「核心未提供」，本端到端配置 `always` 验证）；UDP 连接未建立端到端样本（核心 `connections[].metadata.network` 为 udp 时映射与筛选已实现，UDP 筛选空态经真实 TCP 连接反向验证）。
- **清理与恢复**：真实用户 AppData 测试前备份、结束后从 `backup-user-data` 原样恢复并逐文件 SHA-256 与 `backup-manifest.json` 比对 **16 / 16 一致（ALL_MATCH）**，备份副本已删除；系统代理 5 键与 `original-proxy.json` 一致（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、原始 `ProxyOverride`、无 `AutoConfigURL` / `AutoDetect`）；Run 10 项与 `original-run.json` 一致（无 `LanBridge`）；测试应用 / Vite / 流量桩已停止，无 `lanbridge` / 测试 `mihomo` 进程，测试端口 1420/9222/7890–9093/19200–19202 空闲（用户的 `verge-mihomo.exe` 属 Clash Verge，未触碰）；删除临时启动器 `src-tauri/examples/` 与 `src-tauri/target/debug/examples/`。
- **下一步**：P4-005 流量统计（开工前细化任务卡），随后 P4 整体验收。
