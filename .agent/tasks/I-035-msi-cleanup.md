# I-035 · MSI（perMachine）卸载清理开机启动项与「删除应用数据」

- **阶段**：P5 发布与稳定性 · 遗留问题处理（I-035）
- **状态**：✅ 完成（2026-12-29）
- **来源**：P5-002 实测（`p5-002/msi-residuals.json`）：MSI 安装到 `C:\Program Files\LanBridge`、启用开机启动后 `msiexec /x` 卸载，安装目录 / HKLM 卸载项 / 快捷方式 / `HKLM\Software\LanBridge` 清理完整，但 `Run\LanBridge` 与 `StartupApproved\Run\LanBridge` 残留；且无「删除应用数据」选项，也不停止运行中实例 / 不恢复系统代理。
- **关联**：`src-tauri/src/system/installer.rs`（辅助模式）、`src-tauri/wix/lifecycle.wxs`（新增，MSI 自定义动作）、`src-tauri/tauri.conf.json`（`bundle.windows.wix`）、`src-tauri/nsis/installer-hooks.nsh`（NSIS 对照实现）、`.agent/issues.md` I-035、`.agent/decisions.md` D-054。

## 1. 目标

1. **辅助模式补齐数据删除**：`lanbridge.exe --installer-cleanup` 新增 `--remove-app-data`：在停止实例 / 恢复系统代理 / 清理 TUN 覆写之后，删除 `%APPDATA%\com.lanbridge.desktop` 与 `%LOCALAPPDATA%\com.lanbridge.desktop`（与 NSIS `/DELETEAPPDATA` 删除范围一致；目录不存在视为成功；写入日志与退出码），新增单测。
2. **MSI 卸载清理（WiX 自定义动作）**：新增 WiX 片段 `src-tauri/wix/lifecycle.wxs` 接入 `bundle.windows.wix.fragmentPaths`：
   - 卸载前（`REMOVE~="ALL"`）以当前用户身份调用已安装的 `lanbridge.exe --installer-cleanup`：停止运行中实例（正常退出路径，恢复系统代理、清理 TUN 覆写、停止核心）；
   - 真卸载（`REMOVE~="ALL" AND NOT UPGRADINGPRODUCTCODE`）额外执行 `--purge-autostart`（删除 `HKCU\...\Run\LanBridge` 与 `StartupApproved\Run\LanBridge`）；**升级（major upgrade 旧产品卸载）不带 `--purge-autostart`**，保留用户开机启动设置；
   - 公开属性 `REMOVEAPPDATA`（`Secure="yes"`）：`REMOVE~="ALL" AND NOT UPGRADINGPRODUCTCODE AND REMOVEAPPDATA="1"` 时额外执行 `--remove-app-data`；默认保留数据。
3. **验证**：`cargo check --lib` 0 warning、`cargo test --lib` 全量通过（含新增单测）、`pnpm tauri build` 生成新 MSI；真实 MSI 端到端：
   - 安装 → 启动应用（CDP）启用开机启动 + 接管系统代理 → 应用运行中直接 `msiexec /x` 卸载 → 实例退出、核心/端口清理、系统代理恢复基线、`Run` / `StartupApproved` 清除、安装目录 / HKLM 卸载项 / 快捷方式 / `HKLM\Software\LanBridge` 清除、用户数据保留；
   - 安装 → 启用开机启动并写入数据 → 关闭应用 → 升级安装（旧 0.1.1 发布版 MSI → 新 MSI）→ 数据与开机启动保留；
   - 安装并生成数据 → `msiexec /x <msi> /qn REMOVEAPPDATA=1` → Roaming 与 Local 数据目录删除、其他清理同前；默认卸载保留数据；
   - NSIS 卸载 / `/DELETEAPPDATA` 回归（辅助模式未破坏既有路径）。
4. **收尾**：更新 `README` MSI 说明、`issues.md`（关闭 I-035）、`decisions.md`（D-054）、`current-task.md`、`completed.md`、`project.md`、`AGENTS.md`、`architecture.md`、任务卡；不修改版本号（0.1.1 已发布，本次构建产物留待下一版本发布），不改动 `package/` 中已发布 v0.1.1 交付包与 GitHub Release。

## 2. 范围

- 做：`src-tauri/src/system/installer.rs`、`src-tauri/wix/lifecycle.wxs`（新增）、`src-tauri/tauri.conf.json`、任务卡与验收脚本（`E:/WorkBuddy/2026-12-22-16-51-19/i-035/`）、文档与提交。
- 不做：不新增依赖、不改 NSIS 模板 / 钩子语义、不改版本号、不重新发布 Release、不改动已发布交付包；不实现 MSI 图形界面卸载复选框（以公开属性 `REMOVEAPPDATA=1` 命令行方式提供）。

## 3. 实施方案

1. `installer.rs`：`REMOVE_APP_DATA_FLAG = "--remove-app-data"`、`CleanupOptions.remove_app_data`、`CleanupReport.app_data_result`、`app_data_dirs()`（`APPDATA` / `LOCALAPPDATA` 非空时拼接 `com.lanbridge.desktop`）、`remove_app_data_dirs()`（逐个删除、`NotFound` 视为成功、其余错误汇总）、`run_cleanup` 第 6 步、`format_report` 输出；补充解析与临时目录删除单测。
   - **实现补充（`--log-temp`）**：MSI deferred 自定义动作中 `[TEMP]` 等属性不会被格式化（实测 `--log-file "[TEMP]\…"` 被写成 `"\LanBridge-installer-cleanup.log"`，落到盘根 `C:\LanBridge-installer-cleanup.log`），新增 `--log-temp`：`std::env::temp_dir().join("LanBridge-installer-cleanup.log")`（`DEFAULT_LOG_FILE_NAME`），MSI 片段统一使用 `--log-temp`；NSIS 仍使用 `--log-file "$TEMP\…"`（NSIS 安装器内展开，不受影响）。
2. `src-tauri/wix/lifecycle.wxs`：`<Fragment>` 内定义 `Property REMOVEAPPDATA`、3 个 `CustomAction`（`FileKey="Path"`、`Execute="deferred"`、`Impersonate="yes"`、`Return="ignore"`）与 `InstallExecuteSequence`（`After="InstallInitialize"`，条件如上）；`tauri.conf.json` → `bundle.windows.wix: { language: "zh-CN", fragmentPaths: ["wix/lifecycle.wxs"], componentGroupRefs: ["LanBridgeMsiLifecycle"] }`。
   - **实现补充（片段链接）**：仅 `fragmentPaths` 时片段会被 candle 编译但 light 会丢弃未被引用的片段内容（dark 反编译确认无任何自定义动作）；片段内增加 `ComponentGroup Id="LanBridgeMsiLifecycle"`（唯一组件 `LanBridgeMsiLifecycleMarker`，`Directory="INSTALLDIR"`、`Win64="yes"`，写 `HKLM\Software\LanBridge\LanBridge` 的 `Lifecycle Component=1` 作为 KeyPath，卸载由 MSI 自行清理）并在 tauri 配置 `componentGroupRefs` 引用后，片段内容才进入 MSI（dark 反编译验证 3 个 `LanBridgeMsi*` 动作、`REMOVEAPPDATA` 属性、3 条 `<Custom>` 序列与标记组件）。
3. 构建并核对生成 MSI 的自定义动作 / 序列 / 属性：`WixTools-3.14.1/dark.exe -x -o decompiled.wxs` 反编译核对（`WindowsInstaller.Installer` COM 在本机沙箱下 `OpenView` 不可用，改用 dark）。
4. 自动化基线 + `pnpm tauri build`（NSIS + MSI）→ 保存产物哈希。
5. `i-035/prep.mjs`（备份 / 暂存真实 AppData、记录基线）→ `i-035/embedded-sha.mjs`（dark 提取新 MSI 内嵌 exe / 核心哈希，作为升级安装后 exe 对比基准）→ `i-035/e2e.mjs`（MSI 场景 + NSIS 回归）→ `i-035/cleanup.mjs`（清理还原并逐文件校验）。
6. 文档更新与提交推送 `origin/main`。

## 4. 验收标准

- [x] 辅助模式 `--remove-app-data` 单测通过（参数解析、目录删除、不存在幂等）。
- [x] 新 MSI 含预期 `CustomAction` / 条件 / `REMOVEAPPDATA` 属性（dark 反编译核对）。
- [x] 运行中卸载：实例退出、系统代理恢复、核心 / 端口清理、`Run` / `StartupApproved` 清除、安装残留清理、数据保留。
- [x] 升级场景保留数据与开机启动（旧→新 MSI）；默认卸载保留数据；`REMOVEAPPDATA=1` 删除 Roaming / Local 数据。
- [x] NSIS 卸载 / `/DELETEAPPDATA` 回归通过。
- [x] `cargo check --lib` 0 warning、`cargo test --lib` 全量通过、前端 `typecheck` / `build` 通过。
- [x] 清理还原：真实 AppData 逐文件 SHA-256 一致、系统代理 / 注册表 / 进程 / 端口回到基线，Clash 进程未受影响。
- [x] 文档更新并推送 `origin/main`。

## 5. 测试命令

```bash
cd /e/project/loom_pc
export PATH="/c/Users/Administrator/.workbuddy/binaries/node/versions/22.23.4-6:$PATH"
pnpm check:version && pnpm typecheck && pnpm build
(cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo check --lib)
(cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo test --lib)
env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy pnpm tauri build
# 验收脚本（E:/WorkBuddy/2026-12-22-16-51-19/i-035/）
node prep.mjs && node embedded-sha.mjs && node e2e.mjs && node cleanup.mjs
```

## 6. 实际结果

### 6.1 代码改动

- `src-tauri/src/system/installer.rs`
  - 常量：`REMOVE_APP_DATA_FLAG = "--remove-app-data"`、`LOG_TEMP_FLAG = "--log-temp"`、`DEFAULT_LOG_FILE_NAME = "LanBridge-installer-cleanup.log"`。
  - `CleanupOptions { purge_autostart, remove_app_data, log_temp, log_file }`；`parse_cleanup_args` 增加 `--remove-app-data` / `--log-temp` 分支（`--log-file <path>` 保留）。
  - `CleanupReport.app_data_result: Option<Result<Vec<PathBuf>, String>>`；`app_data_dirs()`（`APPDATA` / `LOCALAPPDATA` 非空时拼接 `com.lanbridge.desktop`，去重）；`remove_app_data_dirs()`（`remove_dir_all`，`NotFound` 视为成功，其余错误汇总为一条消息，单个失败不阻断其余）；`run_cleanup` 第 6 步（数据删除在停止实例 / `startup_recovery` + `clear_tun_on_exit` / 清理开机启动之后）；`format_report` 首行加 `remove_app_data={}`，新增 `[lanbridge] app data removed: …` / `[lanbridge] app data cleanup error: …`；`run_cleanup_from_args` 日志路径 `log_file` 优先，其次 `log_temp → std::env::temp_dir().join(DEFAULT_LOG_FILE_NAME)`；退出码 0/1。
  - 单测：`parses_cleanup_options` 增加 `--remove-app-data` / `--log-temp` 断言；新增 `removes_app_data_dirs_idempotently`（删除 `com.lanbridge.desktop` 的 Roaming / Local 目录、重复调用幂等、保留无关目录）。
- `src-tauri/wix/lifecycle.wxs`（新增）
  - `Property REMOVEAPPDATA Secure="yes"`。
  - 3 个 `CustomAction`（`FileKey="Path"`、`Execute="deferred"`、`Impersonate="yes"`、`Return="ignore"`）：`LanBridgeMsiCleanup` = `--installer-cleanup --log-temp`；`LanBridgeMsiPurgeAutostart` = `--installer-cleanup --purge-autostart --log-temp`；`LanBridgeMsiRemoveAppData` = `--installer-cleanup --remove-app-data --log-temp`。
  - `InstallExecuteSequence`：`LanBridgeMsiCleanup` After `InstallInitialize`（`REMOVE~="ALL"`）→ `LanBridgeMsiPurgeAutostart`（`REMOVE~="ALL" AND NOT UPGRADINGPRODUCTCODE`）→ `LanBridgeMsiRemoveAppData`（`REMOVE~="ALL" AND NOT UPGRADINGPRODUCTCODE AND REMOVEAPPDATA="1"`）。
  - `ComponentGroup Id="LanBridgeMsiLifecycle"` + 组件 `LanBridgeMsiLifecycleMarker`（`Directory="INSTALLDIR"`、`Win64="yes"`，`HKLM\Software\LanBridge\LanBridge` 的 `Lifecycle Component=1` 为 KeyPath）——用于通过 `componentGroupRefs` 让 light 链接片段；卸载时该注册值由 MSI 组件移除，`HKLM\Software\LanBridge` 空键清理已被实测覆盖。
- `src-tauri/tauri.conf.json`：`bundle.windows.wix = { "language": "zh-CN", "fragmentPaths": ["wix/lifecycle.wxs"], "componentGroupRefs": ["LanBridgeMsiLifecycle"] }`。
- 不修改版本号（0.1.1）、IPC 命令数（81）、schema（5）、数据版本（1）。

### 6.2 自动化与构建

- `pnpm check:version`：三处 0.1.1 一致；`pnpm typecheck`、`pnpm build` exit 0（`logs/check-version.log`、`typecheck.log`、`frontend-build.log`）。
- `cargo check --lib`：0 warning，exit 0（`logs/cargo-check-r2.log`）。
- `cargo test --lib system::installer`：6 passed / 0 failed（`logs/cargo-test-installer-r2.log`）。
- `cargo test --lib` 全量：**387 passed / 0 failed**（`logs/cargo-test-r4.log`，40.90 s，含新增单测）。第 3 轮（`logs/cargo-test-r3.log`）出现 4 个失败（`crash::tests::installed_panic_hook_records_a_sanitized_panic` 与 `profiles::remote::tests::rejects_oversized_content_by_header_and_streaming`、`profiles::service::tests::refresh_of_enabled_profile_updates_runtime_config_and_backs_up`、`profiles::service::tests::remote_import_failure_leaves_no_trace`，后三者为本机回环 stub 请求 `error sending request`），均为高并发下既有偶发（与 I-019 同类测试环境时序问题），未改产品代码，重跑全量通过。
- `pnpm tauri build`（NSIS + MSI）exit 0（`logs/tauri-build-r4-full.log`：release 4m 38s，candle 编译 `src-tauri/wix/lifecycle.wxs`，light 产出 MSI，makensis 产出 NSIS；stderr 中 `wmic.exe` 沙箱黑名单提示非失败）。
- 新构建产物：
  - `LanBridge_0.1.1_x64_zh-CN.msi` 33,284,096 B SHA-256 `8f0cf24c98afdd9562663eb1af2e955682e5ef710aa9a755288301f9a6d7c5f0`；
  - `LanBridge_0.1.1_x64-setup.exe` 22,903,599 B SHA-256 `913d11ae7b6de04b2122efd8b5e16bedd4802bad8ed26deb9d5c4c7872efd0a2`；
  - MSI 内嵌 `lanbridge.exe`（dark 提取）：23,785,984 B SHA-256 `9bbb758f4418a9836982e602e1fe607eef99f9a365d4c4e87f7e2aca047b1f80`；内嵌核心 `mihomo.exe` SHA-256 `ae3ac5ffb692123e0ab06a0a2620a73381d945a5222ed9c3a843038e0c203db0`（`logs/msi-embedded.json`）。
- dark 反编译核对（`logs/dark-current/decompiled.wxs`）：3 个 `LanBridgeMsi*` 自定义动作 `ExeCommand` 均含 `--log-temp`、`REMOVEAPPDATA` 属性（Secure）、3 条 `<Custom>` 序列与条件、`LanBridgeMsiLifecycleMarker` 组件及 `ComponentRef` 均在 MSI 内。
- 产物归属更新（2026-12-29，D-055，任务卡 `.agent/tasks/RELEASE-v0.1.1.md`「v0.1.1 MSI 刷新」）：新 MSI（33,284,096 B `8f0cf24c…c5f0`）已替换 GitHub Release `v0.1.1` 的 MSI 资产并与 `package/`（含 `SHA256SUMS.txt`）、`dist-release/v0.1.1/`、`release-notes/v0.1.1.md`、`README.md` 同步；`tag v0.1.1` 前移至包含 I-035 代码与文档的提交；版本号仍 0.1.1。新 NSIS（22,903,599 B `913d11ae…0a2`）未发布，Release 的 `setup.exe` / `latest.json` / `latest.json.sig` 保持原字节不变（应用内自动更新链路不受影响）。

### 6.3 MSI / NSIS 端到端（`E:/WorkBuddy/2026-12-22-16-51-19/i-035/`）

- 真实环境：Windows 10 专业版 10.0.19045 x64；`prep.mjs` 备份并暂存真实 AppData（Roaming 15 文件、Local 1,036 文件，`baseline-before.json`），`clean.ok=true`。
- 结果：**13 / 13 PASS、0 失败、0 控制台错误、无 FATAL**（`i-035/results.json`、`logs/e2e-round3.log`，3 轮迭代：第 1 轮 `msiexec` 正斜杠路径 1619；第 2 轮 9 PASS / 4 FAIL 为 `[TEMP]` 未展开导致日志位置错误与升级 exe 哈希对比基准错误；修正后第 3 轮全过）。
  - **P0**：新 MSI 33,284,096 B `8f0cf24c…c5f0`、新 NSIS 22,903,599 B `913d11ae…0a2`、对照旧版已发布 MSI 33,275,904 B `bc9c4b22…9bd0b`；MSI 内嵌 exe SHA `9bbb758f…1f80`。
  - **S1-1** 新 MSI 静默安装：退出码 0；`C:\Program Files\LanBridge`（`lanbridge.exe` / `mihomo.exe`）、HKLM 卸载项 1 条 0.1.1、`HKLM\Software\LanBridge`、公共桌面 / 开始菜单快捷方式正常。
  - **S1-2** 启动应用（CDP）并启用开机启动 + 配置 + 核心就绪 + 系统代理接管 `127.0.0.1:7893`：`Run\LanBridge = "C:\Program Files\LanBridge\lanbridge.exe" --autostart`、`StartupApproved` 未禁用（启用态 `2,0,0,…`）、关闭行为保存、核心单进程单端口监听、状态文件存在。
  - **S1-3** 运行中直接 `msiexec /x` 卸载：退出码 0；无残留进程 / 端口；系统代理 5 项恢复基线 `127.0.0.1:7897`、`system_proxy_state.json` 清除；`Run\LanBridge` 与 `StartupApproved\Run\LanBridge` 清除；安装目录 / HKLM 卸载项 / `HKLM\Software\LanBridge` / 公共快捷方式清除；用户数据默认保留（Roaming 存在、`data_version.json` 字节一致、`basic_settings` 一致、Local 存在）；`%TEMP%\LanBridge-installer-cleanup.log` 记录两次调用：`purge_autostart=false remove_app_data=false signaled=false / result: ok` 与 `purge_autostart=true remove_app_data=false signaled=false / autostart entries removed / result: ok`。
  - **S2a** 应用退出后默认卸载（未传 `REMOVEAPPDATA`）：退出码 0；安装残留清理；Roaming（DB / `data_version.json`）与 Local 保留；日志 `remove_app_data=false`、无 app data 删除记录。
  - **S2b** `msiexec /x <msi> /qn REMOVEAPPDATA=1`：退出码 0；卸载前 Local 数据目录含 190 个文件、Roaming 含 DB，卸载后 `%APPDATA%\com.lanbridge.desktop` 与 `%LOCALAPPDATA%\com.lanbridge.desktop` 均已删除；安装残留、`Run` / `StartupApproved` 清理；代理保持基线；日志 `remove_app_data=true`、`app data removed: C:\Users\Administrator\AppData\Roaming\com.lanbridge.desktop, C:\Users\Administrator\AppData\Local\com.lanbridge.desktop`、`result: ok`。
  - **S3-1** 已发布 v0.1.1 MSI（无自定义动作）→ 新 MSI 升级：退出码 0；`lanbridge.exe` 替换为新 MSI 内嵌 exe（SHA-256 一致）；仅 1 条 HKLM 卸载项 0.1.1；数据（升级标记文件、DB 设置）与开机启动（`Run` / `StartupApproved`）保留；升级日志中自定义动作被跳过（`condition is false`，未清理开机启动）。
  - **S3-2** 升级后启动新版：版本 0.1.1；关闭行为保持 `minimize_to_tray`；开机启动仍启用、`matchesCurrent=true`、`startupApprovedDisabled=false`。
  - **S3-3** 升级后默认卸载清场：退出码 0；安装目录 / HKLM 卸载项 / `Run` / `StartupApproved` 清理；数据保留。
  - **S4-1 / S4-2 / S4-3** 新 NSIS 回归：静默安装并运行（Run 指向 `%LOCALAPPDATA%\LanBridge\lanbridge.exe`，代理接管 7893）；运行中 `/S` 卸载（进程 / 端口清理、代理回基线、状态文件清除、Run / StartupApproved 清除、安装目录与快捷方式清理、数据保留、日志含 `autostart entries removed`）；重装后 `/S /DELETEAPPDATA` 删除 Roaming 与 Local，其余清理同前，代理保持基线。
  - **Z** 最终基线：无进程 / 端口、代理等于测试前基线、无安装残留 / 开机启动 / 数据目录残留。

### 6.4 清理与还原

- `node cleanup.mjs` 退出码 0：`CLEANUP OK hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`（`i-035/cleanup-report.json`、`logs/cleanup.log`）。
- 真实数据：Roaming 15 / 15 文件 SHA-256 一致（`manifestMismatches=[]`、`extraFiles=[]`）、备份副本完整、Local 恢复；代理回到 `127.0.0.1:7897`；`Run\LanBridge` / `StartupApproved\Run\LanBridge` 不存在；用户 Clash 进程（`clash-verge:3176`、`verge-mihomo:12520`）未受影响；无 `%TEMP%` 日志或盘根日志残留、无安装目录 / 临时数据残留。

### 6.5 已知行为与边界（Restart Manager）

- 应用运行中执行 `msiexec /x` 时，Windows Installer 的 Restart Manager 会在自定义动作**之前**关闭持有文件的应用（卸载日志：`RESTART MANAGER: Successfully shut down all applications that held files in use`），并在卸载结束尝试重启被关闭的应用（此时安装目录与 exe 已删除，重启不产生进程）。因此：
  - 卸载辅助进程的 `ShutdownRequest` 信号步骤在此时为空操作（日志 `signaled=false`）；应用退出由 RM 结束，核心由 Job Object（KILL_ON_JOB_CLOSE）随之终止，残留检查无进程 / 端口。
  - 系统代理恢复依赖辅助模式步骤 4：`com.lanbridge.desktop` 存在时执行 `SystemProxyManager::startup_recovery()` 与 `clear_tun_on_exit`，实测代理 5 项恢复基线、状态文件清除。
  - 应用已退出时卸载（S2a / S2b / S3-3）或非运行状态：`--purge-autostart` / `--remove-app-data` 直接生效。
- `--log-temp` 仅用于 MSI 自定义动作（deferred 动作不展开 `[TEMP]`）；NSIS 钩子保持 `--log-file "$TEMP\…"`。
- 不提供 MSI 图形卸载界面复选框（WixUI 默认无该选项，Tauri 生成模板未启用自定义 UI）；通过公开属性 `msiexec /x <msi> /qn REMOVEAPPDATA=1` 或命令行 `msiexec /x <msi> REMOVEAPPDATA=1` 删除应用数据；默认卸载保留数据。
- 升级安装（major upgrade）不执行清理动作，数据与开机启动保留；`v0.1.1` 的 MSI 资产已更新为包含修复的构建（版本号不变，见 D-055），旧版 v0.1.1 MSI 用户安装新版 v0.1.1 MSI 即可升级到该构建（S3 实测 exe 替换为内嵌版本、数据与开机启动保留）。
- 文档更新与提交：见 `.agent/decisions.md` D-054 / D-055、`.agent/issues.md` I-035（CLOSED）、`.agent/tasks/RELEASE-v0.1.1.md`、`README.md`、`release-notes/v0.1.1.md`、`.agent/current-task.md`、`.agent/completed.md`、`AGENTS.md`、`.agent/project.md`、`.agent/architecture.md`。
