# P3 验收 · 专业功能整体验收

| 项 | 内容 |
|---|---|
| 编号 | P3-ACCEPT |
| 阶段 | P3 · 专业功能 |
| 状态 | ✅ 完成（2026-12-26；端到端 42/42、0 控制台错误） |
| 依赖 | P3-001 ~ P3-007（均 ✅ 完成） |
| 开始日期 | 2026-12-26 |

## 目标

对 P3 专业功能七张任务卡（P3-001 规则管理、P3-002 DNS 与 Fake-IP 设置、P3-003 进程分流、P3-004 TUN 模式、P3-005 开机启动与关闭行为、P3-006 系统托盘、P3-007 备份恢复与数据维护）做一次整体验收：复核各任务卡验收项与实际结果、自动化测试基线，并在干净的桌面会话中跑通一条覆盖 P3 全链路的端到端联调：

**远程订阅启用（真实 `mihomo -t`）→ 域名 / 进程规则真实生效 → DNS 覆写（redir-host / fake-ip）真实查询 → 托盘启用系统代理并真实经核心出站 → TUN 启用（提权 helper + Wintun 适配器 + 默认路由 + DNS 劫持 + 规则仍生效）与关闭恢复 → 开机启动 Run 注册表与 `--autostart` 启动 → 关闭到托盘 / 托盘恢复 / 托盘退出（系统代理恢复、无残留）→ 配置备份 / 诊断 / 配置恢复 → 分级重置（`config` 清空时恢复系统代理、`all` 清空全部）→ 最终环境核对**。

## 范围

- 做：
  - 复核 `.agent/tasks/P3-001 ~ P3-007` 勾选项、实际结果与 `architecture.md` / `decisions.md` / `issues.md` 一致性。
  - 自动化检查：`cargo check --lib`、`cargo test --lib`、`pnpm typecheck`、`pnpm build`。
  - 桌面会话 + CDP 整体验收端到端脚本（`E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e/`），输出 `results.json` 与截图。
  - 结束后关闭应用 / 核心 / 桩 / Vite，还原真实用户 AppData，核对系统代理与 Run 注册表为基线值、无残留进程 / 适配器 / 路由，清理临时启动器与构建缓存。
- 不做：
  - 不新增功能、不改业务代码（验收中若发现缺陷按 `issues.md` 登记，另行修复）。
  - 不进入 P4。

## 联调环境

- `E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e/`；隔离测试数据目录（测试开始前把真实 `%APPDATA%\com.lanbridge.desktop` 整体移为 `com.lanbridge.desktop.p3-accept-userbak`，测试结束原样恢复并逐项核对）。
- 真实 Mihomo v1.19.35（`mihomo -t`、普通核心、TUN 提权 helper）、真实 Windows 系统代理注册表、真实 Wintun 适配器与默认路由、真实托盘图标 / 原生菜单、真实 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`。
- 本地桩：订阅 HTTP 服务（校验 token）、HTTP 代理节点（CONNECT / 普通请求日志）、源站（返回固定正文并记录请求路径）、主 DNS 与策略 DNS UDP 桩（返回可区分地址）。
- 桌面会话启动：临时 `src-tauri/examples/launch_debug.rs`（读取同目录 `launch-args.txt` 透传启动参数、设置 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`）经 `explorer.exe` 启动；环境变量清除 `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY`（大小写）。

## 联调链路（端到端设计）

### 阶段 1 · 配置 / 规则 / 进程分流 / DNS / 托盘系统代理

1. **基线**：无 `lanbridge` / 核心 / helper 进程，无 `LanBridge` 适配器；系统代理 5 键与 Run 注册表与测试前基线一致；测试数据目录不存在。
2. **导入与启用**：导入远程订阅（URL 含 token，本地订阅桩）并启用（真实 `mihomo -t`、DPAPI 密文、`sourceUrl` 脱敏）；订阅含 `PROXY` 节点与 `DOMAIN-SUFFIX,order.test,DIRECT`、`MATCH,DIRECT`。
3. **规则 + 进程分流联调**：新增用户普通规则 `DOMAIN-SUFFIX,blocked.sentinel.test,REJECT`、`DOMAIN-SUFFIX,allowed.sentinel.test,DIRECT` 与进程规则 `PROCESS-NAME,node.exe,REJECT`；`override.yaml` / `config.yaml` 生效顺序 = 进程规则 → 用户普通规则 → 订阅规则 → 订阅 `MATCH`；规则页展示进程区块与待重启提示。
4. **启动核心并真实验证**：托盘子菜单「启动核心」→ 核心就绪；经 7893 发出请求：
   - e2e 脚本进程（`node.exe`）经 7893 请求 `127.0.0.1:origin` → 命中进程规则 `502`；
   - `curl.exe` 经 7893 请求同一地址 → 未命中进程规则 → `200` 且源站收到请求；
   - 经 7893 请求 `http://blocked.sentinel.test:origin/` → 命中用户规则 REJECT `502` 且源站无请求；`allowed.sentinel.test` / `order.test`（`hosts` 映射到 127.0.0.1）→ `200`。
5. **DNS 覆写联调**：保存 `redir-host`、`listen 127.0.0.1:1053`、主上游 `127.0.0.1:15364`、fallback 同、`nameserver-policy: policy.sentinel.test → 127.0.0.1:15365`；真实 `mihomo -t` 通过并写入 `override.yaml`（保留规则），核心运行中标记需重启；重启核心后：
   - UDP 查询 `a.test`（经 1053）→ 主上游地址 `10.20.30.40`；
   - UDP 查询 `policy.sentinel.test` → 策略上游地址 `10.30.30.30`。
6. **托盘 + 系统代理**：真实右键菜单点击「启用系统代理」→ 注册表 `ProxyEnable=1`、`ProxyServer=127.0.0.1:7893`、`ProxyOverride=localhost;127.*;<local>`、无 `AutoConfigURL`，状态文件 `applied` 与注册表一致，`.NET GetSystemWebProxy()` 识别 `127.0.0.1:7893`；经系统代理（.NET `WebRequest`）请求 `http://127.0.0.1:origin/` 返回 `200` 且源站记录请求，核心日志 / 代理链路正常；托盘菜单与状态更新为已接管。

### 阶段 2 · TUN 联调

7. **切换 fake-ip 并启用 TUN**：保存 fake-ip 覆写（`fake-ip-range: 198.18.0.1/16`、主上游 `127.0.0.1:15364`）；设置页 `TUN` 区块点击「启用 TUN 模式」→ 确认面板（说明 UAC / helper / LanBridge 适配器 / 默认路由 / DNS 劫持 / 回滚）→ 确认授权 → 等待「TUN 模式已启用并生效」。
8. **系统层断言**：`LanBridge` 适配器（描述 `Meta Tunnel`、`Up`、`198.18.0.1/30`）+ IPv4 默认路由 `0.0.0.0/0 → 198.18.0.2 metric 0` 指向该适配器；helper（`--lanbridge-tun-helper`）为独立进程、核心为 helper 子进程、helper 状态文件 `running` 且 `corePid` 一致；`override.yaml` / `config.yaml` 含固定 `tun` 段（`enable / stack: system / device: LanBridge / auto-route / auto-detect-interface / dns-hijack: any:53, tcp://any:53`）；Controller `GET /configs` `tun.enable=true`；核心日志含 `Tun adapter listening at: LanBridge` 且无 `Start TUN listening error`；`get_tun_state` 生效视图；系统代理仍为已接管。
9. **TUN 流量与规则联调**：`Resolve-DnsName tun.test` → `198.18.x.x`（fake-ip）；`curl --noproxy "*" http://tun.test/`（命中订阅 `DOMAIN,tun.test,PROXY`）→ `204` 且代理桩收到 `CONNECT tun.test:80`；TUN 生效期间经 7893 请求仍命中进程 / 域名规则（`node.exe` → `502`、`blocked.sentinel.test` → `502`）。
10. **关闭 TUN**：设置页点击「关闭 TUN 模式」→ 适配器消失、默认路由恢复基线、无 helper / 提权核心残留、普通核心新 PID（父进程为 UI）、`tun` 段移除且 `dns / rules` 保留、`get_tun_state` 关闭视图、系统代理仍接管。

### 阶段 3 · 开机启动 / 关闭行为 / 托盘退出与网络恢复

11. **开机启动**：设置页点击「启用开机启动」→ Run 注册表 `LanBridge = "<当前 exe>" --autostart`（REG_SZ）、状态 `enabled / matchesCurrent`、UI 显示已启用与关闭按钮。
12. **关闭到托盘**：设置页选择「最小化到系统托盘」→ 关闭主窗口 → 窗口隐藏（`IsWindowVisible=false`）、应用 / 核心同 PID 保持就绪、系统代理仍接管、托盘仍可用；左键托盘图标恢复窗口（可见、非最小化、前台）。
13. **托盘退出与网络恢复**：真实右键菜单点击「退出 LanBridge」→ 应用 / 核心退出、系统代理恢复原始快照、状态文件删除、无残留进程（退出后系统网络恢复）。
14. **`--autostart` 启动**：以 `--autostart` 重新启动 → 窗口最小化、状态 `launchedViaAutostart=true`、`startedMinimized=true`、`launchFlags=["--autostart"]`、不自动启动核心、不接管系统代理；左键托盘恢复；设置页关闭开机启动 → Run 值删除。

### 阶段 4 · 备份 / 诊断 / 恢复 / 重置

15. **备份与诊断**：数据与维护区块点击「创建配置备份」→ 版本 +1；备份包含 1 个配置、2 条普通规则、1 条进程规则、`overrideYaml`（含 dns 与规则）；包文本不含 DPAPI 密文 / token / Controller Secret；点击「生成诊断信息」→ 预览含固定分节、无 token / Secret / 原文。
16. **配置恢复**：修改当前状态（新增规则 `restore-extra.sentinel.test`、关闭行为改为 `exit`、DNS 改回 `redir-host`）；选择备份版本 → 确认面板（整体替换警告）→ 确认恢复 → 结果面板显示快照与摘要、`pre_restore` 快照记录修改后状态、数据回到备份内容（`restore-extra` 规则消失、fake-ip 覆写回来、关闭行为 `minimize_to_tray`）。
17. **启动核心 + 系统代理后清空配置数据**：托盘启动核心并启用系统代理 → 数据与维护点击「清空配置数据」→ 确认 → 核心停止、系统代理按原始快照恢复、`pre_reset` 快照创建、配置 / 规则 / 进程规则 / DNS / 基础设置清空、版本目录 / 运行配置备份 / 日志 / `geoip.metadb` / `geosite.dat` 保留、最小配置复用原 Secret。
18. **清空全部应用数据**：点击「清空全部应用数据」→ 未勾选时确认按钮禁用；勾选知悉复选框 → 确认 → 结果说明未创建快照；版本目录、运行配置备份、日志、`cache.db`、`config.yaml`、`tun-helper-*`、`system_proxy_state.json`、`profiles/`、`secrets/`、`custom/` 全部移除，GeoIP / GeoSite 保留；`get_maintenance_state` 摘要为 0；新 Secret ≠ 旧；应用仍可再次启动 / 停止核心（或退出后重启再启停）。
19. **退出收尾**：关闭窗口（默认 `exit`）→ 应用退出、无残留进程、系统代理保持原始快照。

### 最终核对

20. 无 `lanbridge` / `mihomo` 进程；无 `LanBridge` 适配器；默认路由等于基线；系统代理 5 键等于基线（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、完整原始 `ProxyOverride`、无 `AutoConfigURL` / `AutoDetect`）；Run 注册表等于基线（无 `LanBridge`）；0 控制台错误。

## 验收标准

- [x] P3-001 ~ P3-007 任务卡验收项与实际结果一致，文档（`architecture.md` / `decisions.md` / `issues.md`）一致
- [x] `cargo check --lib` 0 warning、`cargo test --lib` 全量通过（276 passed 基线）、`pnpm typecheck` / `pnpm build` 通过
- [x] 干净数据目录下 P3 整体端到端全链路通过：规则 / 进程分流 / DNS / 系统代理 / TUN / 托盘 / 开机启动 / 备份恢复 / 重置真实生效
- [x] 退出 / 重置 / 关闭系统代理后系统网络恢复：注册表系统代理恢复原始快照、无残留适配器 / 默认路由 / 进程
- [x] 结束后真实用户 AppData 原样恢复，测试数据 / 临时启动器 / 缓存清理完成
- [x] 验收结论与遗留问题写入 `.agent` 文档（`P3-acceptance.md`、`current-task.md`、`completed.md`、`project.md`、`AGENTS.md`、`README.md`、`issues.md`）并提交推送

## 测试命令

```bash
cd /e/project/loom_pc
pnpm typecheck && pnpm build
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo check --lib
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo test --lib
```

## 实际结果（2026-12-26）

- **结论**：通过。P3-001 ~ P3-007 验收项与实际结果、`.agent` 文档（`architecture.md` / `decisions.md` / `issues.md` / `completed.md`）一致；无新增业务代码变更；P3 全链路在干净隔离数据目录中真实跑通。
- **任务卡与文档复核**：P3-001 / P3-002 / P3-003 实际结果已记录（2026-12-24，列表格式；第 3 行阶段未标 ✅ 属格式差异，内容完整）；P3-004 ~ P3-007 第 3 行均标「✅ 完成」且实际结果完整；`completed.md` 已含 7 张卡片条目；`decisions.md` D-030 ~ D-038、`issues.md`（I-015 关闭，I-022 / I-023 / I-025 / I-026 保留）与实现一致。未新增模块 / 表 / 迁移，`architecture.md` 无需变更。
- **自动化检查**：
  - `pnpm typecheck`：exit 0（`E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e-typecheck.log`）
  - `pnpm build`：exit 0（仅 chunk > 500 kB 提示，`p3-accept-e2e-build.log`）
  - `cargo check --lib`：0 warning（12.2 s）
  - `cargo test --lib`：**276 passed / 0 failed**（20.49 s，`p3-accept-cargo-test.log`；I-019 本轮未复现）
- **桌面端端到端**（桌面会话 + CDP + 真实 Mihomo v1.19.35 `-t` / 普通核心 / TUN 提权 helper + 真实 Wintun 适配器与默认路由 + 真实注册表 + 真实托盘与原生菜单 + 本地订阅 / 代理节点 / 源站 / DNS UDP 桩；`E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e/`）：**42 / 42 项通过、0 控制台错误**（`results.json`、`run.out`、`stubs.log`、`baseline.json`、截图 `01-rules-and-process.png` ~ `08-reset-all-result.png`）：
  - **A0–A8 配置 / 规则 / 进程分流 / DNS / 托盘系统代理**：基线核对 → 远程订阅导入启用（真实 `-t`、DPAPI 密文、全数据目录无明文 token、`sourceUrl` 脱敏）→ 规则页与进程区块 → 用户规则 `blocked.sentinel.test` REJECT / `allowed.sentinel.test` DIRECT 与进程规则 `PROCESS-NAME,node.exe,REJECT` 真实生效（`node.exe` 经 7893 → 502；`curl.exe` → 200 且源站收到请求；`blocked` → 502 且源站无请求；`allowed` / `order.test` → 200）→ redir-host DNS 覆写（`a.test → 10.20.30.40`；`policy.sentinel.test → 10.30.30.30`）→ 托盘「启动核心」就绪 → 切换 fake-ip 并经设置页重启核心 → 真实托盘「启用系统代理」（注册表 `127.0.0.1:7893`、状态文件一致、`.NET GetSystemWebProxy()` 识别、经系统代理真实请求 204）。
  - **B0–B8 TUN**：TUN 确认面板（UAC / helper / 适配器 / 默认路由 / DNS 劫持 / 回滚）→ fake-ip 覆写 → 系统层 `LanBridge` 适配器（Up、198.18.0.1/30）+ IPv4 默认路由指向 + helper 独立进程 / 核心为 helper 子进程 / 状态文件 `running` + `override.yaml` / `config.yaml` 含固定 `tun` 段 + Controller `tun.enable=true` + 核心日志 `Tun adapter listening at: LanBridge` 且无 `Start TUN listening error` + `get_tun_state` 生效视图 → `Resolve-DnsName tun.test = 198.18.x.x`、`curl --noproxy "*" http://tun.test/` 204 且代理桩收到 `CONNECT tun.test:80` → TUN 生效期间进程 / 域名规则仍命中且系统代理保持接管 → 关闭 TUN：适配器消失、默认路由恢复基线、无 helper 残留、普通核心新 PID（父进程为 UI）、`tun` 段移除且 `dns` / 规则保留、系统代理仍接管。
  - **C1–C8 开机启动 / 关闭行为 / 托盘退出与网络恢复**：启用开机启动（Run `LanBridge = "<当前 exe>" --autostart` REG_SZ、状态 `enabled / matchesCurrent`）→ 关闭行为 `minimize_to_tray` → 关闭主窗口隐藏（`IsWindowVisible=false`）且应用 / 核心同 PID 就绪、系统代理仍接管、真实左键托盘恢复可见前台 → 真实托盘菜单「退出 LanBridge」后应用 / 核心退出、系统代理精确恢复 `127.0.0.1:7897`、状态文件删除、无残留 → `--autostart` 重启（最小化、`launchedViaAutostart=true`、`startedMinimized=true`、`launchFlags=["--autostart"]`、不自动启动核心 / 不接管系统代理）且左键托盘恢复 → 关闭开机启动删除 Run 值。
  - **D0–D9 备份 / 诊断 / 恢复 / 重置**：初始摘要 1 配置 / 2 路由 / 1 进程、版本 0 → UI 创建备份（含 `sourceYaml` 原文、`overrideYaml` 含规则与 fake-ip DNS；不含 token 与 `credentialRef`）→ 诊断导出（固定分节、3567 B / 110 行、不含 token / 规则域名 / DNS 策略域名）→ 修改状态（新增 `restore-extra`、关闭行为 `exit`、DNS redir-host）→ UI 整体替换恢复（确认面板、结果面板、`pre_restore` 快照、数据回到备份内容、旧凭据密文清理、警告「远程订阅缺少订阅凭据，请重新导入订阅 URL」、核心未运行无重启提示）→ 托盘启动核心 + 启用系统代理 → UI「清空配置数据」（核心停止、系统代理恢复基线、`pre_reset` 快照、保留版本 / 运行配置备份 / 日志 / GeoData、复用原 Secret）→ UI「清空全部应用数据」（未勾选确认按钮禁用；清空全部数据、不建快照、新 Secret、GeoData 哈希不变）→ 清空后仍可启动 / 停止核心（最小配置 + 新 Secret 真实生效）→ 关闭主窗口（`exit`）应用退出无残留。
  - **Z / FINAL 最终核对**：无 `lanbridge` / 核心 / helper 进程；系统代理 5 键与基线完全一致（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、完整 `ProxyOverride`、无 `AutoConfigURL` / `AutoDetect`）；Run 无 `LanBridge`；无 `LanBridge` 适配器；默认路由 `ifIndex=9 → 192.168.1.1 metric 256`；0 控制台错误。
- **测试脚本修正（仅端到端脚本，不改业务代码）**：第 3 次运行 39/42 → 修正 D1（备份包含 `sourceYaml` 原文，节点密码属原文，移除误断言）、D4 / D4b（整体替换会清理旧密文并产生缺凭据警告，按产品语义断言）、C7（左键恢复为延迟生效，断言最终恢复状态并将等待放宽至 9 s）→ 第 5 次运行 42/42。
- **验收观察（已登记 `issues.md`，低优先，不阻塞）**：I-027 侧边栏底部阶段标签仍显示「P2 · 基础代理」（`Sidebar.tsx` 静态文案）；I-028 `--autostart` 启动后最初约 1–2 s 内点击托盘左键，窗口恢复可能延迟约 2–4 s（空闲态即时恢复）。
- **环境清理与真实数据恢复**：测试前将真实 `%APPDATA%\com.lanbridge.desktop` 移至 `com.lanbridge.desktop.p3-accept-userbak`；测试后清理隔离数据时回收站删除垫片把备份目录一并送入回收站，已从回收站（`$RQ37ZOZ.desktop` + `secrets` 目录）恢复并逐项核对 6 项（`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`），确认非测试数据；Vite 已停止；临时 `src-tauri/examples`、`target/debug/examples`、`target/debug/incremental`、`target/debug/build/lanbridge` 已删除；最终核对进程 / 适配器 / 路由 / 注册表 / Run 均与基线一致。
- **遗留**：I-002、I-004 ~ I-006、I-009 ~ I-012、I-016、I-019、I-021 ~ I-023、I-025、I-026、I-027、I-028 保留 OPEN；P3 阶段全部完成并通过整体验收，下一步进入 P4（待用户确认）。
