# VERIFY · 2026-12-26 · 重点验证：导入订阅 → 选择代理 → 切换代理节点是否真实生效

- **类型**：专项真实端到端验证（用户指定；非新功能开发，不改产品代码）
- **状态**：✅ 完成（2026-12-26；端到端 22/22 通过、0 控制台错误；未修改产品代码）
- **背景**：P4-001 完成后，用户要求重点验证「导入订阅、选择代理、切换代理节点」的真实生效链路（配置导入 / 代理组切换 / 真实流量走向 / 重启后保持）。

## 目标与范围

1. 通过界面导入远程订阅（`#/profiles` 的「导入远程订阅」表单，真实 HTTP 拉取本地订阅桩）并启用，确认真实 `mihomo -t` 校验通过、生成 `config.yaml`。
2. 启动真实 Mihomo 核心，打开代理页：确认代理组 `PROXY`（Selector）与 4 个节点来自运行中 Controller API，初始选择为组内第一个成员。
3. 在代理页点击切换节点：确认界面提示、Controller API `now` 值、页面「当前选择」与按下态一致；**经 mixed 端口 7893 发真实 HTTP 请求，严格桩日志显示流量只经过当前选中节点后到达源站**。
4. 连续切换多个节点（含 `DIRECT`）均真实生效；切换后停止 / 启动核心仍保持所选节点并继续走该节点。
5. 重启桌面应用后再次启动核心，所选节点保持并继续生效。
6. 负向：核心未运行时代理页不展示任何条目；对不存在 / 不在组内目标调用 `select_proxy` 返回可读错误且不改变当前选择。
7. 全程不清空真实用户数据：先备份真实 `%APPDATA%\com.lanbridge.desktop`，使用隔离测试数据目录，结束后删除测试目录并原样恢复真实数据；核对系统代理注册表基线（不启用系统代理）、Run 项与无残留进程。

## 非目标

- 不新增 / 修改产品代码与命令；不进入 P4-002。
- 不验证系统代理接管、TUN、链式代理（已由 P4-001 覆盖）。

## 验收标准

- [x] 界面导入远程订阅成功并启用，运行配置含订阅节点 / 组 / 规则（store-selected: true）
- [x] 代理页展示来自真实 Controller 的 `PROXY` 组与 4 个节点
- [x] 点击切换后界面提示、API `now`、真实流量走向三者一致（桩日志仅命中选中节点 → 源站）
- [x] 多次切换（含 DIRECT）均真实生效
- [x] 重启核心 / 重启应用后仍保持所选节点并走该节点
- [x] 非法切换返回错误且零副作用
- [x] 真实用户数据恢复并核对 6 项，系统代理 / Run / 进程基线一致

## 测试环境

- 目录：`E:/WorkBuddy/2026-12-22-16-51-19/verify-proxy-switch/`（`stubs.mjs`、`e2e.mjs`、`results.json`、截图）
- 桩：订阅服务 `127.0.0.1:18776`、源站 `127.0.0.1:18100`、4 个 HTTP 代理桩 `19111–19114`（HK-01 / JP-02 / SG-03 / US-04）
- 应用：debug `lanbridge.exe` + 临时调试启动器（CDP 9222）+ 后台 `pnpm dev`
- 真实用户数据备份：`E:/WorkBuddy/2026-12-22-16-51-19/verify-proxy-switch-userdata-bak`

## 实际结果（2026-12-26）

- **结论**：**22 / 22 通过、0 控制台错误**；导入订阅 → 选择代理组 → 切换节点（含 DIRECT）→ 核心重启 / 应用重启保持均真实生效，未发现产品缺陷，未修改任何产品代码。
- **环境**：真实桌面应用（debug `lanbridge.exe` + 临时调试启动器 + CDP 9222）+ 真实 Mihomo v1.19.35；`%APPDATA%\com.lanbridge.desktop` 隔离（真实用户数据先移出备份，结束后原样恢复）；本地桩（`E:/WorkBuddy/2026-12-22-16-51-19/verify-proxy-switch/stubs.mjs`）：订阅服务 `127.0.0.1:18776`（4 个 HTTP 节点 `HK-01/JP-02/SG-03/US-04` → `19111–19114`，`PROXY(select)=[HK-01,JP-02,SG-03,US-04,DIRECT]`，规则 `DOMAIN-SUFFIX,direct.test,DIRECT` + `MATCH,PROXY`）、源站 `127.0.0.1:18100`、4 个 HTTP 代理节点桩（记录每个 `CONNECT` / 转发日志）。
- **验证脚本与产物**：`e2e.mjs`、`stubs.mjs`、`results.json`、`e2e.out`、`stubs.log`、`original-proxy.json`、`final-proxy.json`、截图 `01-profiles-imported.png` ~ `10-after-app-relaunch.png`（同目录）。
- **通过的检查**：
  - T1/T2 基线：隔离数据目录为空、核心未运行、无核心端口监听、系统代理保持原始快照（`127.0.0.1:7897`、无 PAC）、无接管状态文件。
  - A1/A2 **界面导入远程订阅**：在配置页「导入远程订阅」表单填写名称 / URL 并点击「下载并导入订阅」→ 本地订阅桩收到真实 `GET /sub`（`token=<present>`，UA `LanBridge/0.1.0`）；列表出现「验收订阅 A」（远程订阅、`hasCredential=true`、未启用）；IPC 返回的 `sourceUrl` 为 `http://127.0.0.1:18776/sub?token=***`，不含完整 token，且 token 未写入配置文件。
  - B1–B3 **界面启用**：点击行内「启用」→ 真实 `mihomo -t` 通过、`enabled=true`、生成 `config.yaml`（含 `profile.store-selected: true`、`mode: rule`）：4 个 HTTP 节点（`127.0.0.1:19111–19114`）、`PROXY(select)` 成员顺序一致、规则 `DIRECT` 与 `MATCH,PROXY` 正确；`override.yaml` 未写入任何订阅节点 / 规则。
  - C1 核心未运行时：代理页展示「Mihomo 核心未运行」引导与「前往仪表盘启动核心」，不展示任何组 / 节点；`select_proxy` 返回「代理错误：Mihomo 核心未运行，请先启动核心」。
  - D1/D2 核心启动后：数据来自真实 Controller（`mode=rule`）；`PROXY` 为 `Selector`、`selectable=true`、`now=HK-01`、成员顺序完整；4 个节点 `Http` + `server=127.0.0.1` + 端口 `19111–19114`；页面显示「手动选择 / 可手动切换 / 当前选择：HK-01」、当前节点按钮禁用且 `aria-pressed=true`、其它成员可切换、延迟均为「未测试」。
  - E1 初始 HK-01 真实流量：经 mixed `7893` 请求 `http://origin.test:18100/initial-hk` 返回 `200 ORIGIN-OK /initial-hk host=origin.test:18100`；桩日志 `proxy HK-01 CONNECT origin.test:18100 → origin GET /initial-hk host=origin.test:18100`，其它 3 个节点桩无命中。
  - F1/F2/F4 **界面连续切换**：点击「切换」到 `JP-02` → 提示「已切换「PROXY」当前节点为「JP-02」」、API `now=JP-02`、页面按下态 `JP-02`；请求 `/after-jp` 仅经 `JP-02(19112)`；切换 `SG-03` 后 `/after-sg` 仅经 `SG-03(19113)`；切回 `HK-01` 后 `/back-hk` 恢复仅经 `HK-01(19111)`。
  - F3 切换 `DIRECT`：提示 / API / 按下态均为 `DIRECT`；经 `7893` 请求 `http://127.0.0.1:18100/direct-check` 返回 200，源站直接收到请求，**任何代理桩均无命中**。
  - G1 **重启核心保持**：选中 `JP-02` 后 `stop_mihomo` → `start_mihomo`，重新就绪后 `PROXY.now` 仍为 `JP-02`、页面按下态保持，`/after-core-restart` 仍仅经 `JP-02(19112)`（`profile.store-selected` 生效）。
  - G2 非法切换零副作用：组外节点返回「代理错误：目标「NOT-A-MEMBER」不在代理组「PROXY」的可选列表中」；不存在组返回「代理错误：未找到代理组「NO-SUCH-GROUP」」；`now` 仍为 `JP-02`，后续流量仍经 `JP-02`。
  - H1 **重启应用保持**：优雅关闭应用并重新启动（核心未运行）→ 配置「验收订阅 A」仍启用 → 启动核心后 `PROXY.now` 仍为 `JP-02`、页面按下态保持，`/after-app-relaunch` 仍仅经 `JP-02(19112)`。
  - Z1–Z3：收尾应用 / 核心均已退出、无核心端口监听；全程未启用系统代理，注册表与原始快照一致、无 `system_proxy_state.json`；控制台 0 错误。
- **清理与恢复**：测试用 AppData 已删除，真实用户数据由 `verify-proxy-switch-userdata-bak` 原样恢复并核对 6 项（`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`）；系统代理 5 键与基线一致、Run 无 `LanBridge` 项、无 `lanbridge` / `mihomo*` 残留进程、无测试端口 / Vite / 桩监听；临时启动器 `src-tauri/examples` 与 `target/debug/{examples,incremental,build/lanbridge}` 已清理。
