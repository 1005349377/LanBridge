# P5 验收 · 发布与稳定性整体验收

| 项 | 内容 |
|---|---|
| 编号 | P5-ACCEPT |
| 阶段 | P5 · 发布与稳定性（最终阶段） |
| 状态 | ✅ 完成（2026-12-29；端到端 21/21、0 控制台错误、单测 386 passed） |
| 依赖 | P5-001 ~ P5-006（均 ✅ 完成） |
| 开始日期 | 2026-12-29 |

## 目标

对 P5 发布与稳定性六张任务卡（P5-001 品牌图标 / 版本 / 安装包基础、P5-002 安装 / 升级 / 卸载生命周期、P5-003 自动更新、P5-004 崩溃日志与稳定诊断、P5-005 配置迁移与升级兼容、P5-006 安全审查）做一次整体验收：复核任务卡、审查报告与 `.agent` 文档一致，核对自动化测试基线，并在干净的桌面会话中用**交付目录中的最终安装包（P5-006 构建）**跑通一条跨阶段端到端联调：

**全新安装（NSIS `currentUser`）→ 首次启动（数据版本标记、最小权限 / CSP 实测）→ 导入配置 / 规则 / 关闭行为 / 开机启动 → 启动真实核心并接管系统代理 → 运行中退出（恢复系统代理、无残留核心进程、保留开机启动）→ 单实例覆盖安装（升级保留配置）→ 旧版本数据升级（迁移前备份 + v2→v5 schema 迁移 + 保留配置）→ 核心异常退出崩溃记录 + 诊断导出脱敏 → 更新清单验签（错误密钥拒绝 / 合法清单发现更新）→ 运行中卸载（恢复系统代理、清理安装与开机启动、保留用户数据）→ 重装复用数据 → 卸载删除应用数据 → 基线核对**；另按 `PROJECT_SPEC.md` §12 逐项核对发布验收清单（15 项）。

## 范围

- 做：
  - 复核 `.agent/tasks/P5-001 ~ P5-006` 勾选项、`.agent/security-review.md` 与实际结果、`architecture.md` / `decisions.md` / `issues.md` 一致性。
  - 自动化检查：`pnpm check:version`、`pnpm typecheck`、`pnpm build`、`cargo check --lib`、`cargo test --lib`。
  - 桌面会话 + CDP 整体验收端到端脚本（`E:/WorkBuddy/2026-12-22-16-51-19/p5-accept/`），输出 `results.json`、`logs/` 与截图。
  - 发布验收清单逐项对照（`PROJECT_SPEC.md` §12），并核对 Windows 10 实测 / Windows 11 说明。
  - 结束后卸载测试安装、还原真实用户 AppData，核对系统代理、Run / StartupApproved、卸载项与快捷方式为基线、无残留进程 / 端口，清理临时文件与测试数据。
- 不做：
  - 不新增功能、不改业务代码（验收中若发现缺陷按 `issues.md` 登记，另行修复；本轮无业务代码缺陷、无业务代码变更）。
  - 不重新打包（直接验收 `package/` 中 P5-006 最终构建 `6cb30a46…`）；不重新发布 GitHub Release `v0.1.0`（仍为 P5-003 构建，README 已注明）。
  - 不重跑 P5-003 的完整应用 / 核心下载安装替换端到端与 P5-002 的 MSI 端到端（分别由各自任务卡证据覆盖；本轮验收更新检查与 NSIS 生命周期）。

## 验收环境

- 交付包：`E:/WorkBuddy/2026-12-22-16-51-19/package/LanBridge_0.1.0_x64-setup.exe`（22,897,827 B，SHA-256 `6cb30a46342188214e0091909b85901eadab3b2d8d51d00bdd9ce777bc8576f0`）、`LanBridge_0.1.0_x64_zh-CN.msi`（33,275,904 B，SHA-256 `a567f5d0840db8004bf651b326030dabda072368d2b92bbf3418e05b4415f92b`）。
- 系统：**Windows 10 专业版 10.0.19045**（实测平台）；Microsoft Edge WebView2 Runtime；管理员会话但安装器为 `currentUser` 安装。
- 测试安装目录：`C:\Users\Administrator\AppData\Local\LanBridge`（`/S /D=…` 显式指定）；真实用户数据 `%APPDATA%\com.lanbridge.desktop`（15 文件）与 `%LOCALAPPDATA%\com.lanbridge.desktop`（WebView2 缓存 1,036 文件）由 `prep.mjs` 逐文件 SHA-256 备份并原名暂存，测试后还原。
- 真实安装基线：验收前 `E:\LanBridge` 已不存在（无用户安装、无 HKCU 卸载项 / `Software\LanBridge` / 快捷方式）——以「无安装」为基线并在验收结束核对保持不存在。
- 用户原有 Clash 进程 `clash-verge:3176`、`verge-mihomo:12520` 全程未触碰；系统代理基线 `ProxyEnable=1` / `ProxyServer=127.0.0.1:7897` / 原始长 `ProxyOverride` / 无 `AutoConfigURL`。
- 真实 Mihomo v1.19.35（随包 `mihomo.exe`，SHA-256 `ae3ac5ff…`）；本地更新夹具源 `p5-003/server.mjs`（端口 18080，复用已签名清单场景 `wrong-key` / `ok`）。

## 端到端用例（21 项）

### A 基线（2 项）

1. **A1** 无 `lanbridge` / `mihomo` 进程、测试端口（1420 / 7890 / 7891 / 7893 / 9090 / 9222 / 18080）空闲；无测试安装目录 / 卸载项 / 软件键 / 快捷方式 / Run 值；测试 AppData 全新（真实数据已暂存）；系统代理为基线；真实安装目录不存在。
2. **A2** 交付包大小与 SHA-256 与 P5-006 最终构建一致；系统为 Windows 10（10.0.19045）。

### B 安装（1 项）

3. **B1** 静默安装 NSIS（`/S /D=当前用户目录`）：退出码 0；`lanbridge.exe` / `mihomo.exe` / `uninstall.exe` 存在；`FileVersion=0.1.0` / `ProductName=LanBridge`；HKCU 卸载项 `DisplayName=LanBridge` / `DisplayVersion=0.1.0` / `InstallLocation` 指向安装目录 / `UninstallString` 指向 `uninstall.exe`；桌面与开始菜单快捷方式创建；不改动系统代理 / Run / 不创建 AppData。

### C 首次运行：数据标记 / 安全 / 配置 / 核心 / 系统代理（4 项）

4. **C1** 全新数据首启：`get_app_info.version=0.1.0`；`data_version.json` = `{dataVersion:1, schemaVersion:5, appVersion:"0.1.0", updatedAtMs}`（仅 4 字段）；SQLite schema 5；未创建 `backups/`；无 `crash.log`；界面挂载且无横向溢出；无 `window.__TAURI__`、有 `__TAURI_INTERNALS__`。
5. **C2** 安全加固（P5-006）：`plugin:event|listen` / `unlisten` 可用；`window|is_fullscreen` / `window|minimize` / `path|resolve_directory` / `app|version` 均被 ACL 拒绝；自定义 IPC `get_update_state` / `get_maintenance_state` 正常；生产 CSP 响应头含 `default-src 'self'` / `object-src 'none'` / `base-uri 'self'` / `frame-ancestors 'none'`、脚本仅 `'self'` + 构建哈希、无 `unsafe-eval` / 脚本 `unsafe-inline`；内联 `<script>` 与 `data:` 脚本均被拦截。
6. **C3** 写入配置：本地配置「P5 验收配置」导入并启用；规则 `DOMAIN,accept.test,DIRECT` 生效；关闭行为 `minimize_to_tray`；启用开机启动（Run 写入 `"<安装目录>\lanbridge.exe" --autostart`、`startupApprovedDisabled=false`）；SQLite 与文件一致；启动期间 `data_version.json` 字节未改写。
7. **C4** 启动核心并接管系统代理：1 个 `mihomo` 进程、4 个核心端口监听、Controller 就绪；注册表 `ProxyEnable=1` / `ProxyServer=127.0.0.1:7893` / `ProxyOverride=localhost;127.*;<local>` / 无 `AutoConfigURL`；`managedByApp=true` / `appliedActive=true` / `conflict=false` / `coreReady=true`；`system_proxy_state.json` 写入（截图 `02-ui-settings-configured.png`）。

### D 运行中退出（1 项）

8. **D1** 通过安装器退出事件（`--installer-cleanup` → 正常退出路径）退出：退出码 0；无 `lanbridge` / `mihomo` 进程；核心端口与 9222 释放；系统代理 5 项逐项恢复基线（`127.0.0.1:7897`）；`system_proxy_state.json` 清除；Run / StartupApproved 保留；无 `crash.log`；`data_version.json` 字节不变。

### E 升级保留用户配置（4 项）

9. **E1** 单实例覆盖安装（`/S` 升级）：退出码 0；0.1.0 安装文件 / 卸载项 / 快捷方式保持；关闭状态下安装钩子不修改用户数据（`source.yaml` / `override.yaml` 哈希、`data_version.json` 字节、DB schema / `basic_settings` / `profiles` / `routing_rules` 完全一致）；Run 保留；系统代理基线；无残留进程。
10. **E2** 升级后首次启动：配置仍启用、规则仍在、关闭行为 `minimize_to_tray`、开机启动启用且匹配当前路径；核心可启动就绪。
11. **E3** 旧版本数据（schema 2、无 `data_version.json`）升级：先创建 1 份 `backups/migrations/pre-migration-<毫秒>/`（manifest `fromDataVersion=0→1`、`fromSchemaVersion=2→5`、`appVersion=0.1.0`、files 与内容一致；备份库 schema=2，含「遗留配置」、`basic_settings=minimize`、`routing_rules` 2 条；备份 `override.yaml` 字节一致）；升级后 IPC：配置 1 条「遗留配置」启用、规则 `r-domain` + 进程规则 `r-proc` 迁入 `processRules`、关闭行为 `minimize`。
12. **E4** 旧库升级结果：schema=5（`chain_configs` / `traffic_stats` 存在且为空）；`profiles` / `source.yaml` 保留；`routing_rules` 仅 `r-domain`、`process_rules` 含 `r-proc`；`app_settings` 保留 `basic_settings` 与旧键 `future_module` 原样；`custom/override.yaml` 含进程与普通规则；标记写回 1 / 5 / 0.1.0；无 `crash.log`。

### F 崩溃日志与诊断（3 项）

13. **F1** 强制结束核心（非用户停止）：写入 `logs/crash.log`；`get_crash_log_report` 返回 `core_unexpected_exit`（`source=core`、`appVersion=0.1.0`、`detail` 含「退出码：」）；记录倒序首条即该记录；`invalidLines=0`、`readError=null`。
14. **F2** 诊断导出：含 `[崩溃与稳定性]`（核心异常退出记录）与 `[应用数据]`「数据版本：1（本版本支持最高 1）」「迁移前备份：0 份（最多保留 3 份）」「数据库 schema 版本：5」；路径脱敏为 `%USERPROFILE%`，文本不含 `C:\Users\Administrator`。
15. **F3** `clear_crash_log` 清空（报告 0 条、文件删除）；随后可重新启动核心就绪。

### G 更新清单验签（1 项）

16. **G1** 本地夹具更新源：`wrong-key` 清单 → 应用 `phase=error`「更新清单签名校验失败，已拒绝该更新源」、`available=null`、核心 `phase=error`；`ok` 清单 → 应用 `phase=available`（v0.1.1、文件名 / 大小 22,853,883 B / SHA-256 齐全）、核心 `phase=available`（v1.19.35、3 镜像）；仅检查未下载（`updates/` 不存在）。

### H 卸载 / 重装 / 删除数据卸载（3 项）

17. **H1** 运行中静默卸载（`/S`，系统代理已接管、核心运行中、开机启动已启用）：退出码 0；运行中实例与核心退出、无残留进程 / 端口；系统代理恢复基线、状态文件清除；安装目录、桌面 / 开始菜单快捷方式、HKCU 卸载项、`Software\LanBridge`、Run 与 StartupApproved 全部清理；用户数据默认保留（Roaming / profile / 标记仍在且哈希一致）。
18. **H2** 卸载后重装（`/S`）并启动：用户数据复用（配置启用、规则存在、关闭行为 `minimize_to_tray`、标记一致）；开机启动随卸载清除、重装后默认未启用；核心可启动就绪；退出后恢复基线。
19. **H3** 卸载并删除应用数据（`/S /DELETEAPPDATA`）：安装目录 / 快捷方式 / 卸载项 / 软件键 / Run 清理；Roaming 与 Local 下数据目录均删除；系统代理基线；无残留进程 / 端口。

### Z 收尾（2 项）

20. **Z2** 最终基线：无进程、测试端口空闲、系统代理等于基线、无测试安装 / 快捷方式 / 注册表残留；用户 Clash 进程未受影响；真实安装目录仍不存在。
21. **Z1** 全程页面未捕获异常 0 条（控制台 error 0 条）。

## 发布验收清单对照（`PROJECT_SPEC.md` §12）

| # | 清单项 | 结论 | 证据（本机实测） |
|---|---|---|---|
| 1 | 可独立安装，不依赖用户本机安装 Node.js | ✅ | P5-ACCEPT B1（NSIS 静默安装 / 版本 / 快捷方式 / 卸载项）；应用运行时仅依赖系统 WebView2 Runtime（Win10 通常已随 Edge 安装、缺失时安装器尝试联网安装，Win11 自带）与随包 Mihomo，无 Node.js |
| 2 | Mihomo 核心可真实启动和停止 | ✅ | P5-ACCEPT C4 / D1 / H1（真实 `mihomo.exe` 启动就绪、退出与卸载停止）；P1-003 / P2-003 / P4 端到端；核心真实版本 v1.19.35、随包哈希校验 |
| 3 | 可导入并更新订阅 | ✅ | P2-002 端到端、P3 整体验收（远程订阅 + 真实 `mihomo -t`、DPAPI、URL 脱敏）、P3 专项「导入订阅 / 选择代理 / 切换节点真实生效」、P4 验收（远程订阅启用 + 链路）；P5-ACCEPT C3 本地配置导入启用 |
| 4 | 可切换节点和代理组 | ✅ | P2-003 端到端、P3 整体验收、P4 验收（Selector 切换真实出口 IP 变化） |
| 5 | 延迟测试来自真实网络请求 | ✅ | P2-003 端到端（真实 HTTP 代理桩延迟、超时 / 失败状态） |
| 6 | 系统代理可启用、关闭并正确恢复 | ✅ | P5-ACCEPT C4（接管为 `127.0.0.1:7893`、状态文件）/ D1（退出恢复 5 项基线）/ H1（卸载恢复）；P2-004 与 P3 整体验收（PAC 清空恢复、冲突不覆盖、强杀重启恢复） |
| 7 | TUN 可启停，失败后有恢复指引 | ✅ | P3-004 端到端、P3 整体验收（helper、`LanBridge` 适配器、默认路由、DNS 劫持、关闭恢复与残留清理）；P5-ACCEPT 未重跑 TUN（相关逻辑未改动） |
| 8 | 规则真实生效 | ✅ | P3-001 端到端、P3 整体验收（`override.yaml` 生效顺序与真实请求命中 / 拒绝）；P5-ACCEPT C3 / E2（规则持久化） |
| 9 | 进程分流真实生效（以核心和系统实际支持能力为准） | ✅ | P3-003 端到端、P3 整体验收（`PROCESS-NAME` / `PROCESS-PATH` 真实分流）；P5-ACCEPT E3/E4（旧库进程规则迁移保留） |
| 10 | 链式代理可验证真实出口 | ✅ | P4-001 / P4-002 端到端、P4 整体验收（逐跳转发 `hop1 → hop2 → exit`、链路诊断经链出口 `203.0.113.13` 与直连不同） |
| 11 | 连接监控来自真实 Mihomo API | ✅ | P4-004 端到端、P4 整体验收（`/connections` 真实长连接、筛选、二次确认关闭） |
| 12 | 配置备份和恢复可用 | ✅ | P3-007 端到端、P3 整体验收（备份版本 / 导出 / 替换与合并恢复 / 重置）；P5-005 J3（`formatVersion=1` 备份包恢复成功）、J1/J2（更高 / 异常格式版本拒绝） |
| 13 | 应用退出后无残留错误系统代理状态和核心进程 | ✅ | P5-ACCEPT D1 / H1 / Z2（退出与卸载后无 `lanbridge` / `mihomo` 进程与端口占用、代理 5 项逐项回基线、状态文件清除）；P5-002 运行中卸载与 `--installer-cleanup` 幂等 |
| 14 | 升级后保留用户配置 | ✅ | P5-ACCEPT E1 / E2（覆盖安装数据逐字节 / 查询一致、升级后配置与开机启动保留）、E3 / E4（v2 旧库迁移前备份 + 数据保留）；P5-003 应用 0.1.0 → 0.1.1 升级保留配置与开机启动；P5-002 升级保留配置 |
| 15 | 日志、数据库和 IPC 满足安全要求 | ✅ | P5-006 安全审查报告（`.agent/security-review.md`）与 `p5-006` 冒烟 8/8；P5-ACCEPT C2（最小 capabilities、CSP 响应头与拦截、无 `window.__TAURI__`）；P5-ACCEPT F2（诊断导出脱敏）；依赖审计 `pnpm audit` 0 漏洞 / OSV 1 条 informational（I-041） |

其他任务卡证据：P5-001 图标 / 版本 / NSIS & MSI 基础配置（`check:version`、`pnpm tauri build`）；P5-002 安装 / 升级 / 卸载生命周期 28/28（含 MSI 结论与 I-035）；P5-003 自动更新 49/49（应用下载校验 / 真实 0.1.0 → 0.1.1 升级 / 核心镜像回退与替换回滚 / 旧 override 失效）；P5-004 崩溃日志 24/24；P5-005 配置迁移与升级兼容 39/39；P5-006 真实运行冒烟 8/8。

## 验收标准

- [x] P5-001 ~ P5-006 任务卡与审查报告、实际结果、`.agent` 文档一致
- [x] `pnpm check:version`、`pnpm typecheck`、`pnpm build`、`cargo check --lib`（0 warning）、`cargo test --lib` 全部通过（386 passed）
- [x] 最终交付安装包在干净隔离环境中跑通：安装 → 运行 → 配置 → 代理接管 → 退出恢复 → 升级保留配置 → 旧数据迁移 → 崩溃诊断 → 更新验签 → 运行中卸载 → 重装复用 → 删除数据卸载，全程 0 控制台错误、无 FATAL
- [x] `PROJECT_SPEC.md` §12 发布验收清单 15 项逐项核对通过；Windows 10 实测完成，Windows 11 说明记录（I-044）
- [x] 结束后真实用户 AppData 逐文件 SHA-256 恢复、系统代理 / 注册表 / 快捷方式 / 进程 / 端口基线核对通过
- [x] 验收结论、遗留与边界写入 `.agent` 文档并提交推送

## 测试命令

```bash
cd /e/project/loom_pc
export PATH="/c/Users/Administrator/.workbuddy/binaries/node/versions/22.23.4-6:$PATH"
pnpm check:version && pnpm typecheck && pnpm build
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo check --lib
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo test --lib
# 端到端（桌面会话，真实安装器）：
cd /e/WorkBuddy/2026-12-22-16-51-19/p5-accept
node prep.mjs && node e2e.mjs && node cleanup.mjs
```

## 实际结果（2026-12-29）

- **结论**：**通过**。P5-001 ~ P5-006 任务卡、审查报告、实际结果与 `.agent` 文档一致；`PROJECT_SPEC.md` §12 发布验收清单 15 项全部核对通过；P5 整体端到端 **21 / 21 通过、0 控制台错误、无 FATAL**；未发现新的业务代码缺陷，验收期间无业务代码变更；真实用户数据与系统状态已原样恢复。
- **自动化基线**（`p5-accept/logs/baseline-*.log`）：`pnpm check:version` 三处 0.1.0 一致（exit 0）；`pnpm typecheck` exit 0；`pnpm build` exit 0（仅 chunk 体积提示）；`cargo check --lib` exit 0、**0 warning**；`cargo test --lib` **386 passed / 0 failed**（31.30 s；I-019 未复现）。
- **交付包核对**：`package/LanBridge_0.1.0_x64-setup.exe` 22,897,827 B、SHA-256 `6cb30a46…c8576f0`；`package/LanBridge_0.1.0_x64_zh-CN.msi` 33,275,904 B、SHA-256 `a567f5d0…415f92b`——与 P5-006 最终构建一致（A2）。
- **端到端明细**（`p5-accept/results.json`、`logs/e2e-round2.log`、截图 `01-ui-dashboard-fresh.png` / `02-ui-settings-configured.png`）：
  - **B1 安装**：NSIS `/S /D=…` 3.4 s 退出码 0；安装目录三文件；`FileVersion=0.1.0` / `ProductName=LanBridge`；卸载项 `DisplayName=LanBridge`、`DisplayVersion=0.1.0`、`InstallLocation="C:\Users\Administrator\AppData\Local\LanBridge"`、`UninstallString="…\uninstall.exe"`；桌面 / 开始菜单快捷方式创建；安装不改代理 / Run / 不创建数据目录。
  - **C 运行**：全新数据标记 `dataVersion=1 / schemaVersion=5 / appVersion=0.1.0 / updatedAtMs=1798539126567`，schema 5，无 `backups/`、无 `crash.log`；安全探测全部符合（4 个 core 命令 `not allowed by ACL`、CSP 响应头含四项指令、内联 / data: 脚本被拦截、无 `window.__TAURI__`）；配置「P5 验收配置」启用、规则 `accept.test → DIRECT`、关闭行为 `minimize_to_tray`、Run 值正确；核心单进程 4 端口、系统代理接管为 `127.0.0.1:7893`、状态文件写入。
  - **D1 退出**：`--installer-cleanup` 486 ms 退出码 0；无残留进程 / 端口；系统代理 5 项逐项恢复（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、原始长 `ProxyOverride`、`AutoConfigURL=null`、`AutoDetect=null`）；状态文件删除；Run 保留；无 `crash.log`；标记字节不变。
  - **E 升级**：覆盖安装 3.4 s 退出码 0、数据快照逐项一致；重启后配置 / 规则 / 关闭行为 / 开机启动（`enabled=true`、`matchesCurrent=true`）保留、核心就绪；旧库（schema 2、无标记）升级生成 `pre-migration-1798539162066`（manifest 0→1 / 2→5 / 0.1.0、files `lanbridge.db` + `custom/override.yaml`，备份库 schema=2 含遗留配置 / 2 条 routing_rules），升级后 schema=5、`r-domain` + `r-proc` 迁入 `processRules`、`future_module` 原样保留、标记写回 1/5/0.1.0。
  - **F 崩溃 / 诊断**：强杀核心后 `core_unexpected_exit` 记录（`source=core`、`appVersion=0.1.0`、`退出码：-1` + 退出前最近核心日志），`totalEntries=1`、`invalidLines=0`；诊断导出 7,269 B / 133 行，含 `[崩溃与稳定性]` 与 `[应用数据]` 新两行（迁移前备份 0 份）、`%USERPROFILE%` 脱敏无真实用户名路径；清空后文件删除、核心可重启。
  - **G 更新验签**：`wrong-key` 场景应用 `phase=error`「更新清单签名校验失败，已拒绝该更新源」、核心 `phase=error`；`ok` 场景应用 `available` v0.1.1（22,853,883 B / `8d6e6ff6…`）、核心 `available` v1.19.35（3 镜像）；仅请求 4 次未下载，无 `updates/` 目录。
  - **H 卸载 / 重装**：运行中 `/S` 卸载（192 ms 退出码 0）→ 无进程 / 端口、代理回基线、状态文件清除、安装目录 / 快捷方式 / 卸载项 / 软件键 / Run 清理、数据保留（source / 标记哈希一致）；重装后配置 / 规则 / 关闭行为复用、开机启动默认未启用、核心可启动；`/S /DELETEAPPDATA` 卸载后 Roaming / Local 均删除、注册表 / 快捷方式 / 代理保持干净。
  - **Z**：最终无进程 / 端口 / 安装 / 注册表残留，用户 `clash-verge:3176`、`verge-mihomo:12520` 未受影响，真实安装目录仍不存在；全程控制台错误 0、异常 0。
- **脚本迭代（2 轮，均为端到端脚本自身问题，产品代码零修改）**：第 1 轮 5 PASS / 6 FAIL + FATAL——B1 卸载项 `InstallLocation` 带引号未去除；C3/D1/E1 误要求 `StartupApproved\Run` 必须存在值（实现仅在已有禁用记录时改写，缺省为 `null` 且 `startupApprovedDisabled=false`，属正常）；C4/E2 `waitCoreReady` 返回布尔导致 `.ready` 未定义；E3 跨盘 `renameSync` 报 `EXDEV` → 改为同盘临时目录 `com.lanbridge.desktop.p5-accept-current`；清理并重置测试安装状态后第 2 轮 **21 / 21**。
- **清理与恢复**（`p5-accept/cleanup-report.json`，`ok:true`）：`CLEANUP OK hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`；真实 Roaming 15 / 15 文件 SHA-256 与 `appdata-manifest.json` 一致（`manifestMismatches=[]`、`extraFiles=[]`）、Local 1,036 文件数一致、备份副本完整（`backupCopyIntact=true`）；系统代理等于基线；Run / StartupApproved / HKCU 卸载项 / `Software\LanBridge` / 快捷方式 / 安装目录 / 临时日志无残留；无 `lanbridge` / `mihomo` 进程与测试端口占用；`clash-verge:3176`、`verge-mihomo:12520` 完好。
- **遗留与边界**：
  - 新增 **I-044**（OPEN 提示）：Windows 11 未在本机实测，依据同 Tauri 2 / WebView2 / NSIS 框架与 Windows 10 实测结果作说明性兼容（`PROJECT_SPEC.md` P5 验收口径为「Windows 10 实测，Windows 11 说明」）。
  - 既有未关闭项：I-035（MSI 卸载不清理开机启动项、无删除数据选项；NSIS 不受影响）、I-039 / I-040（高版本数据边界与迁移备份边界）、I-041（`unsafe-libyaml` 未维护公告）、I-042（订阅 `http://` 明文边界）、I-043（未做 Authenticode 签名）等——均为已记录的已知边界 / 接受项，不阻断发布验收。
  - 本轮未重新构建安装包、未重新执行 MSI 生命周期与 P5-003 的应用 / 核心下载替换全链路（分别由 P5-002 / P5-003 证据覆盖，相关代码自 P5-006 后未变更）；GitHub Release `v0.1.0` 仍为 P5-003 构建，后续发版时使用 `package/` 当前构建。
- **下一步**：P0 ~ P5 全部任务与整体验收完成；后续按需发布新版本（重新生成并更新 GitHub Release 资产与校验值，见 `README.md`「发布版本」），或按 `.agent/issues.md` 优先级处理遗留项。
