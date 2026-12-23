# P2-003 · 代理组与节点运行时、真实延迟测试与切换（Proxies）

| 项 | 内容 |
|---|---|
| 编号 | P2-003 |
| 阶段 | P2 · 基础代理 |
| 状态 | ⬜ 待开始 |
| 依赖 | P2-002（可用运行配置）、P1-004（Controller API 客户端） |
| 开始日期 | — |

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

- [ ] `get_mihomo_proxies` 返回运行中 Mihomo 的真实代理组与节点；核心未运行 / 未就绪时不发请求、不展示假节点，并给出明确原因
- [ ] 单节点与批量延迟测试由核心发起真实请求，成功显示核心返回的毫秒数，超时 / 失败如实展示；批量并发受限且单项失败不影响其余
- [ ] `Selector` 组节点切换真实生效（`/proxies` 的 `now` 变化），重启核心后选择保持；非选择组不允许切换并有说明
- [ ] 界面支持搜索、类型筛选、按延迟排序；加载 / 空 / 失败 / 未就绪状态齐全；未测节点不显示伪造延迟
- [ ] IPC 返回值与错误不包含节点凭据字段（password / uuid / 私钥等）与 Controller Secret
- [ ] `cargo check` 0 warning、`cargo test --lib` 通过（含真实 Mihomo 代理与延迟测试）、`pnpm typecheck` / `pnpm build` 通过；文档更新

## 测试命令

```bash
cd src-tauri && cargo check && cargo test --lib
cd /d/project/loom_pc && pnpm typecheck && pnpm build
```
