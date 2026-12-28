# P5-002 · 安装 / 升级 / 卸载生命周期

- **阶段**：P5 发布与稳定性（第 2 项）
- **状态**：✅ 完成（2026-12-28；真实端到端 28/28、0 控制台错误；单测 342 passed）
- **依赖**：P5-001（品牌图标 / 版本信息 / NSIS & MSI 打包基础配置）、P2-004（系统代理恢复）、P3-005（开机启动 Run / StartupApproved）
- **关联需求**：`PROJECT_SPEC.md` P5「Windows 安装包…」与验收「安装、运行、升级、卸载流程完整；升级保留用户配置；卸载/退出不会留下错误系统代理状态或残留核心进程」；§11「启动、崩溃、退出、卸载时均需考虑系统代理恢复和 Mihomo 进程清理」；发布验收清单「升级后保留用户配置」「应用退出后无残留错误系统代理状态和核心进程」。

## 1. 目标

1. **安装 / 升级前停止运行中实例与核心（不留错误系统代理）**：
   - 应用运行时监听当前会话命名事件 `Local\LanBridge.ShutdownRequest`，收到后走既有 `app.exit(0)` → `RunEvent::Exit` 正常退出路径（恢复系统代理、清理 TUN 覆写、停止核心）；
   - 新增无界面辅助模式 `lanbridge.exe --installer-cleanup [--purge-autostart] [--log-file <path>]`：触发退出事件 → 等待主实例退出（超时兜底结束其它 `lanbridge.exe` 与同目录 `mihomo.exe`）→ 按 `system_proxy_state.json` 恢复被接管的系统代理（不覆盖外部修改）→ 清理 TUN 覆写残留；
   - NSIS 钩子 `NSIS_HOOK_PREINSTALL`：升级 / 修复安装前调用辅助模式（不带 `--purge-autostart`，**保留**用户开机启动设置）。
2. **卸载清理**：
   - `NSIS_HOOK_PREUNINSTALL`：调用 `--installer-cleanup --purge-autostart`（停止实例、恢复系统代理、删除 `HKCU\...\Run\LanBridge` 与 `StartupApproved\Run\LanBridge`）；另以 NSIS 原生 `DeleteRegValue` 兜底（即使 exe 缺失也清理两项、并清理空的 `StartupApproved\Run` 键）；
   - `NSIS_HOOK_POSTUNINSTALL`：非更新卸载时清理安装器写入的 `HKCU\Software\LanBridge\LanBridge`（默认值 = 安装位置、`Installer Language`）及空键；
   - **用户数据保留策略**：交互卸载默认保留 `%APPDATA%\com.lanbridge.desktop` 与 `%LOCALAPPDATA%\com.lanbridge.desktop`；勾选「删除应用数据」或静默 `/DELETEAPPDATA` 时由模板删除两个目录（沿用 Tauri 模板行为，不新增自定义清理）。
3. **升级保留用户配置**：NSIS 静默 / 交互升级不卸载旧版、不触碰 `%APPDATA%\com.lanbridge.desktop`；升级后用户数据（数据库 schema / 设置 / 配置 / 订阅凭据）、开机启动项保持不变；`allowDowngrades=false` 静默降级被拒绝且不改动现有安装。
4. **MSI 卸载行为核对**：实测 MSI 安装 / 卸载（本机为管理员会话），核对文件、快捷方式、卸载注册表项、用户数据保留、开机启动与系统代理残留，记录结论与已知边界（MSI 无 NSIS 自定义钩子；如有残留缺陷则评估补齐或明确登记）。
5. **真实端到端验证（隔离验收脚本 + 真实安装器）**：真实执行 NSIS 安装 → 启动应用（CDP / IPC）→ 启用开机启动与系统代理、写入用户配置 → 运行中静默升级（0.1.0 → 临时构建的 0.1.1 测试包）→ 验证升级保留配置并恢复系统代理 → 降级被拒 → 卸载（运行中且系统代理已接管）→ 验证代理恢复、进程 / 端口 / 文件 / 快捷方式 / 注册表清理、数据默认保留 → 重装后数据仍在 → `/DELETEAPPDATA` 卸载清理数据；结束后恢复真实用户数据与系统代理基线。

## 2. 范围

- 做：`src-tauri/src/system/installer.rs`（新增）、`system/mod.rs`、`lib.rs`（辅助模式入口 + 启动监听）、`system/autostart.rs`（`delete_approved_state` / `purge_entry` 及单测）、`src-tauri/nsis/installer-hooks.nsh`（新增）、`src-tauri/tauri.conf.json`（`nsis.installerHooks`）；P5-002 验收脚本与报告（`E:/WorkBuddy/2026-12-22-16-51-19/p5-002/`）；临时构建 0.1.1 测试升级包（不入库，构建后版本号恢复 0.1.0）；文档更新与提交。
- 不做：自动更新（P5-003）、崩溃日志（P5-004）、配置迁移（P5-005）、安全审查（P5-006）；不改变版本号（最终仍为 0.1.0）；不新增依赖；不修改 MSI 打包模板（仅核对并记录结论，除非发现必须修复的缺陷）。

## 3. 实施方案

1. 实现 `system/installer.rs`：`CleanupOptions` 解析、`run_cleanup`、`run_cleanup_from_args`、`spawn_shutdown_listener`、Windows 平台实现（命名事件、ToolHelp 进程枚举、`TerminateProcess`、同目录核心识别）；单元测试（参数解析、命名事件唤醒、缺失事件、进程枚举排除自身）。
2. `system/autostart.rs`：`AutostartBackend::delete_approved_state`（默认 no-op，Windows 后端删除 `StartupApproved\Run` 同名值并回读）、`purge_entry`（删除 Run + StartupApproved 并回读校验）与单测（FakeBackend + 临时真实注册表键）。
3. `lib.rs`：`--installer-cleanup` 入口（创建 Tauri 前处理并退出）；`setup` 中注册退出事件监听。
4. `src-tauri/nsis/installer-hooks.nsh` + `tauri.conf.json` 的 `nsis.installerHooks`；构建后核对生成的 `installer.nsi` 包含钩子、`installer.nsi` 编译通过。
5. 自动化基线：`pnpm check:version` / `typecheck` / `build`、`cargo check --lib`（0 warning）、`cargo test --lib`（基线 333 + 新增）。
6. 打包 0.1.0（NSIS + MSI）；临时把三处版本改为 0.1.1 构建 NSIS 测试升级包（保存到 `p5-002/upgrade/`），随后恢复版本为 0.1.0 并重新构建最终 0.1.0 包与交付目录同步。
7. 真实安装端到端（`p5-002/e2e.mjs`）：先备份真实 AppData 与系统代理基线并暂存真实数据（已完成 `prep.mjs`），再执行安装 / 运行 / 升级 / 降级拒绝 / 卸载 / 重装 / `DELETEAPPDATA` 卸载；MSI 安装 / 卸载核对；每步记录检查详情与截图。
8. 清理恢复：卸载测试安装、删除测试残留、恢复真实 AppData（逐文件 SHA-256 对照）与系统代理基线；`cleanup.mjs` 输出报告；确认用户原有 Clash 进程未受影响。
9. 更新 `.agent` 文档（任务卡、`current-task.md`、`completed.md`、`project.md`、`AGENTS.md`、`README.md`、`issues.md`、`decisions.md`）并提交推送。

## 4. 验收标准

- [x] 应用运行中收到安装器退出事件后走正常退出路径（恢复系统代理、清理 TUN 覆写、停止核心），辅助模式在无主实例时幂等成功。
- [x] NSIS 钩子接入生成脚本：升级前停止实例并恢复系统代理且保留开机启动；卸载前停止实例、恢复系统代理并删除 Run / StartupApproved 开机启动项；卸载后清理安装器注册表残留。
- [x] 真实 NSIS 端到端通过：全新安装 → 启动运行 → 升级（0.1.0 → 0.1.1）保留用户配置与开机启动 → 降级被拒 → 运行中卸载（系统代理已接管）恢复代理、无残留进程 / 端口 / 文件 / 快捷方式 / 注册表 → 数据默认保留 → 重装复用数据 → `/DELETEAPPDATA` 卸载清理数据。
- [x] MSI 安装 / 卸载实测完成并记录结论（含已知边界）。
- [x] 自动化基线通过：`pnpm check:version` / `typecheck` / `build`、`cargo check --lib` 0 warning、`cargo test --lib` 全量通过（含新增单测）。
- [x] 真实用户 AppData 逐文件恢复（SHA-256 一致）、系统代理基线一致、无残留进程 / 端口 / 测试注册表项；用户 Clash 进程未受影响。
- [x] 文档更新完成，提交推送 `origin/main`。

## 5. 测试命令

```bash
cd /e/project/loom_pc
export PATH="/c/Users/Administrator/.workbuddy/binaries/node/versions/22.23.4-6:$PATH"
pnpm check:version && pnpm typecheck && pnpm build
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo check --lib
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo test --lib
cd /e/project/loom_pc && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy pnpm tauri build
```

## 6. 实际结果（2026-12-28）

- **结果**：✅ 完成。NSIS 生命周期钩子 + 无界面辅助模式 + 开机启动清理落地；真实端到端 **28 / 28 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-002/e2e-run2.log` / `results.json`）；全量单测 **342 passed / 0 failed**；交付包已用修复后代码重新构建并同步 `package/`。
- **实现**：
  - `src-tauri/src/system/installer.rs`（新增）：无界面辅助模式 `lanbridge.exe --installer-cleanup [--purge-autostart] [--log-file <path>]`（`lib.rs::run` 在创建 Tauri 前处理）：① 触发命名事件 `Local\LanBridge.ShutdownRequest`；② ToolHelp 枚举其它 `lanbridge.exe`（排除自身 PID）等待 ≤10 s，超时 `TerminateProcess`；③ 枚举路径等于 `<自身目录>\mihomo.exe` 的核心进程等待 ≤4 s，超时终止；④ `%APPDATA%\com.lanbridge.desktop` 存在时 `SystemProxyManager::startup_recovery()`（仅当注册表仍等于本应用接管值时还原）与 `tun::service::clear_tun_on_exit`；⑤ `--purge-autostart` 时 `autostart::purge_entry` 删除 `Run\LanBridge` 与 `StartupApproved\Run\LanBridge` 并回读校验；逐行写日志，退出码 0 / 1。
  - 主实例 `setup` 注册 `installer::spawn_shutdown_listener`：等待命名事件，被触发后 `app.exit(0)` → 既有 `RunEvent::Exit`（恢复系统代理、清理 TUN 覆写、`mihomo.shutdown()`）。
  - `system/autostart.rs`：`AutostartBackend::delete_approved_state`、`purge_entry`（Run + StartupApproved 删除并回读校验）；`registry_impl::delete_binary_value` 转为正式实现（`RegOpenKeyExW` / `RegDeleteValueW` 的 `ERROR_FILE_NOT_FOUND` 视为成功）。
  - `src-tauri/nsis/installer-hooks.nsh` + `tauri.conf.json` `bundle.windows.nsis.installerHooks`：`NSIS_HOOK_PREINSTALL`（存在旧 exe 时 `--installer-cleanup --log-file "%TEMP%\LanBridge-installer-cleanup.log"`，不带 `--purge-autostart` → 升级保留开机启动）；`NSIS_HOOK_PREUNINSTALL`（`--purge-autostart` + 原生 `DeleteRegValue` 兜底删 Run / StartupApproved 两项并清理空 `StartupApproved\Run` 键）；`NSIS_HOOK_POSTUNINSTALL`（`$UpdateMode <> 1` 时清理 `HKCU\Software\LanBridge\LanBridge` 安装位置默认值、`Installer Language` 与空键）。生成的 `installer.nsi` 已核验 `!include "E:\project\loom_pc\src-tauri\nsis\installer-hooks.nsh"`。
- **端到端首轮暴露并修复的问题**：
  - **核心二进制定位优先级缺陷（产品缺陷，已修复）**：`mihomo/binary.rs::resolve_binary_path` 原先把编译期 `CARGO_MANIFEST_DIR/binaries/mihomo-<triple>.exe` 排在首位，导致构建机上安装后的应用优先加载源码目录核心而非安装目录随包核心（核心进程名成为 `mihomo-x86_64-pc-windows-msvc`，`--installer-cleanup` 按安装目录查找核心进程会落空）。改为「当前可执行文件同目录 `mihomo.exe` → 同目录 triple 名 → 源码目录」并新增 2 项单测；0.1.0（NSIS + MSI）与 0.1.1（NSIS）均已重新构建。
  - 首轮 `ProxyEnable` 基线不一致为外部环境变更：Clash Verge `verge.yaml` 于 10:14:23 将 `enable_system_proxy` 置为 `false`（`ProxyEnable` 1→0，`ProxyServer` / `ProxyOverride` 未动）；测试前已恢复 10:12 基线（`ProxyEnable=1`、`127.0.0.1:7897`），Clash 随后同步 `enable_system_proxy: true`。
  - 验收脚本修正：`msiexec` 需 Windows 反斜杠路径（正斜杠被截断 → 1619）；D5 补 `--log-file "%TEMP%\..."`、D6 按显式日志文件读取；MSI perMachine 快捷方式按公共桌面 / 公共开始菜单核对；F5 增记 `HKLM\Software\LanBridge` 与公共快捷方式残留。
- **验收实测摘要**：A1 安装前干净基线；B1–B3 静默全新安装（`/S`，currentUser）与 HKCU 卸载项、不创建 AppData、不改系统代理 / Run / StartupApproved；C1–C5 启动已安装 exe（CDP）、schema 5、导入并启用本地配置、核心就绪且运行于安装目录、开机启动写 Run + StartupApproved、`closeBehavior=minimize_to_tray` 落库（IPC 与 SQLite 一致）、系统代理接管 `127.0.0.1:7893`；D1 运行中静默升级 0.1.0 → 0.1.1（退出码 0、FileVersion 0.1.1、无残留进程 / 端口、日志 `purge_autostart=false signaled=true` / 无 `force-terminated` / `result: ok`）；D2 代理回到原始基线且状态文件清除；D3 升级保留 AppData（`config.yaml` / profile source / DB schema 5 / `basic_settings`）与 Run / StartupApproved；D4 0.1.1 启动保留配置且设置页 UI 一致；D5 带主实例 `--installer-cleanup` 正常退出；D6 无主实例幂等（`signaled=false`）；D7 静默降级 0.1.0 被拒（退出码非 0，现状仍 0.1.1）；E1–E4 运行中静默卸载（清理安装目录 / 快捷方式 / 卸载项 / `HKCU\Software\LanBridge` / Run / StartupApproved 空键；代理恢复基线；数据保留）；E5 重装 0.1.0 复用数据（开机启动为未启用）；E6 `/S /DELETEAPPDATA` 卸载删除 Roaming 与 Local；F1–F5 MSI。
- **MSI 结论与边界（I-035）**：perMachine 安装到 `C:\Program Files\LanBridge`；`msiexec /i /qn` 与 `/x /qn` 成功；文件、HKLM 卸载项、公共桌面 / 公共开始菜单快捷方式、`HKLM\Software\LanBridge` 均清理完整；用户数据保留；系统代理经应用正常退出（辅助模式）恢复基线。**边界**：MSI 模板无生命周期钩子，卸载不清理 `HKCU\...\Run\LanBridge` 与 `StartupApproved\Run\LanBridge`（实测残留 `"C:\Program Files\LanBridge\lanbridge.exe" --autostart` 与 `[2,0,0,0,0,0,0,0,0,0,0,0]`，已由收尾脚本清理），也无「删除应用数据」选项；NSIS 为推荐分发格式。
- **清理与还原（`cleanup-report.json`，`ok:true`）**：Roaming 16 / 16 文件 SHA-256 与 `appdata-manifest.json` 一致（`allHashesMatch:true`、`extraFiles:[]`）、Local `EBWebView` 1034 文件 / 241 MB 完整还原、备份副本完整（`backupCopyIntact:true`）；系统代理 5 项与 10:12 基线一致（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、原始长 `ProxyOverride`、无 `AutoConfigURL` / `AutoDetect`）；`Run` / `StartupApproved\Run`（键不存在）/ HKCU 与 HKLM 卸载项 / `HKCU` 与 `HKLM\Software\LanBridge` / 用户与公共快捷方式 / 安装目录 / 临时日志均无残留；无 `lanbridge` / `mihomo` 进程、端口 7890 / 7891 / 7893 / 9090 / 9222 空闲；用户 Clash 进程 `clash-verge:27080`、`verge-mihomo:49888` 未受影响。备注：Roaming 暂存目录在收尾期间缺失（原因未查明），由 prep 阶段逐文件校验的 `backup/appdata-backup` 还原；Local 暂存目录正常还原。
- **自动化基线**：`pnpm check:version`（0.1.0 三处一致）、`pnpm typecheck`、`pnpm build` 通过；`cargo check --lib` **0 warning**；`cargo test --lib` **342 passed / 0 failed**（基线 333 + 新增 9：`system::installer` 5、`system::autostart` 2、`mihomo::binary` 2）。
- **交付产物（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换 P5-001 旧构建）**：`LanBridge_0.1.0_x64-setup.exe` 22,774,917 B SHA-256 `111df53b5e26d03bf4a409773f5be533b30d28e45024ca3213cf001b1a4e1856`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,095,680 B SHA-256 `1fc9cac1aeff2d3324fbf352d3fa56fb84dcf31faedc62e19fb2cb91aa887875`。0.1.1 测试包仅存验收目录 `pkgs/011/`（`0c7f9b9b…d3537a`），不入交付、不入库；`target/release/bundle/nsis` 中的 0.1.1 测试包已移除。
- **遗留**：MSI 卸载残留开机启动项与无删除数据选项（I-035，已知边界，NSIS 不受影响）；代码签名与自动更新归 P5-003 / 后续。

