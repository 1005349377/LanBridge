# P3-005 开机启动与关闭行为

- 阶段：P3 专业功能（✅ 完成，2026-12-25）
- 依赖：P2-001（`app_settings` 数据表）、P1-003 / P1-006（核心进程生命周期与 Job Object）、P2-004 / P3-004（退出清理）
- 目标：当前用户 Run 注册表开机启动、关闭行为设置（退出应用 / 最小化窗口保持后台运行）、启动参数处理

## 范围决策（2026-12-25 细化）

- **开机启动**：只读写当前用户 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下值名 `LanBridge`，写入 `"<当前 exe 完整路径>" --autostart`；不写 `HKLM`、不创建计划任务或服务、不需要管理员权限。读取时与当前程序路径比对，路径不一致（移动 / 升级 / 旧残留）标记为「需修复」并支持一键修复或关闭。不使用 `reg.exe`（本机安全策略拦截），全部经 Win32 Registry API。
- **启动参数**：`--autostart`（由 Run 注册表传入：启动应用并最小化主窗口）、`--minimized`（手动以最小化方式启动）。参数在 Rust 侧解析并返回给界面展示；`--lanbridge-tun-helper` 仍由既有提权 helper 分支在创建 Tauri 前处理，不进入本功能。开机启动只拉起应用并最小化主窗口，**不自动启动核心、不自动接管系统代理 / TUN**（避免未经本次会话明确授权的网络接管）。
- **关闭行为**：持久化到 SQLite `app_settings`（key `basic_settings`，JSON `{ "closeBehavior": "exit" | "minimize" }`），默认 `exit`：
  - `exit`（退出应用）：关闭主窗口即退出应用，沿用既有退出清理（恢复系统代理、清理 TUN 覆写、停止核心）。
  - `minimize`（最小化主窗口）：拦截主窗口关闭并最小化到任务栏，应用、核心、系统代理与 TUN 继续运行，可随时从任务栏恢复。
  - **最小化到托盘（隐藏到系统托盘）不在本任务提前实现**：依赖 P3-006 的托盘图标与菜单，由 P3-006 在 `trayAvailable=true` 时开放；当前界面明确标注该限制，不提供无效开关。
- **IPC**：新增 `get_basic_settings_state`、`save_basic_settings`、`set_autostart_enabled` 三个命令，均注册到 `lib.rs`；返回值不包含凭据或敏感信息。

## 实施方案

- **系统层（`system/autostart.rs`）**：
  - `AutostartBackend` trait 解耦注册表访问（生产 `WindowsRunBackend`，测试 `FakeBackend` 与临时注册表键 `HKCU\Software\LanBridge\TestAutostart`，不触碰真实 Run 项）。
  - 读取（`RegOpenKeyExW` + `RegQueryValueExW`，缺失键 / 值返回 `None`）、写入（`RegCreateKeyExW` + `RegSetValueExW` `REG_SZ`）、删除（`RegDeleteValueW`，不存在视为成功）。
  - `expected_command(exe)` 生成带引号的启动命令；`status()` 返回 `enabled / matchesCurrent / stale / entryCommand / expectedCommand / currentExe / valueName / registryKey / error`。
  - `set_enabled()` 启用前先读（已一致则幂等跳过），写入后回读校验；禁用后回读确认删除。
- **基础设置模块（`basic/`）**：
  - `basic/launch.rs`：`LaunchOptions::from_args` 解析 `--autostart` / `--minimized`（ASCII 大小写不敏感，忽略未知参数），提供 `minimized_on_launch()` 与 `LaunchInfo`、`supported_args()`。
  - `basic/service.rs`：`BasicSettingsManager`（进程内 `RwLock<CloseBehavior>` + `LaunchOptions`，启动时从 DB 加载，非法 JSON 回退默认 `exit`）；`get_state()` 组合关闭行为、真实注册表状态、本次启动信息；`save_settings()` 写 `app_settings`（单条 UPSERT）后更新内存；`set_autostart()` 调用系统层并返回最新状态。
  - `database/settings.rs`：`app_settings` 键值读写（`get_setting` / `set_setting`）。
  - `models/basic.rs`：`CloseBehavior`、`BasicSettings`、`AutostartStatus`、`StartupArgInfo`、`LaunchInfo`、`BasicSettingsState`（camelCase）。
  - `commands/basic.rs`：3 个命令；`AppError::Basic`（「基础设置错误：…」）。
- **Tauri 运行时（`lib.rs`）**：
  - 创建应用前（helper 分支之后）解析 `LaunchOptions` 并移入 `setup`；`BasicSettingsManager::load(&database, launch)` 托管为状态。
  - `setup` 中若 `minimized_on_launch()` 为真则最小化 `main` 窗口（窗口尚未就绪时异步重试）。
  - `Builder::on_window_event` 监听主窗口 `CloseRequested`：`close_behavior == Minimize` 时 `api.prevent_close()` 并 `window.minimize()`；`Exit` 时放行，沿用 `RunEvent::Exit` 清理。
- **前端**：`types/basic.ts`、`services/tauri.ts` 3 个函数、`hooks/use-basic-settings.ts`（10 s 轮询 + 保存 / 开机启动 mutation）、`features/settings/BasicSettingsSection.tsx`（开机启动状态 / 注册表位置 / 启动命令 / 启用 / 修复 / 关闭按钮、关闭行为单选、本次启动信息、支持的启动参数、托盘后续说明）、`SettingsPage.tsx` 接入并更新页头与占位列表、`nav-items.ts` 描述更新。

## 验收标准

- 设置页可启用开机启动：真实写入 `HKCU\...\Run\LanBridge = "<当前 exe>" --autostart`，独立读取注册表核对；再次点击关闭即删除值；状态与注册表一致。
- 注册表项指向其他路径时显示「需修复」与当前 / 期望命令对比，点击「修复开机启动」更新为当前程序路径。
- 关闭行为选择「最小化主窗口」关闭窗口：进程存活、主窗口最小化（OS 级 `IsIconic` 确认）、运行中的核心继续存活；选择「退出应用」关闭窗口：应用退出并完成既有清理。
- 关闭行为改动持久化：强杀重启后状态与选择保持；非法存储值回退默认 `exit`。
- 以 `--autostart` 启动：窗口启动时最小化为图标状态，状态接口返回 `launchedViaAutostart=true`、`startedMinimized=true`；`--minimized` 同样最小化但非开机启动标记。
- 空 / 无 LanBridge 开机启动值时默认未启用；读写失败返回可读错误且不破坏既有值；不支持平台提示清晰。
- 测试：`cargo check --lib` 0 warning；`cargo test --lib` 全量通过（新增 autostart / launch / basic service / 真实临时注册表键单测）；`pnpm typecheck`、`pnpm build` 通过；桌面端真实端到端脚本覆盖上述行为并核对系统代理 / 测试数据清理 / 原用户数据恢复。

## 实际结果（2026-12-25）

- **系统层（`system/autostart.rs`）**：`AutostartBackend` trait（`read_value` / `write_value` / `delete_value`）；生产 `WindowsRunBackend` 直接经 `RegOpenKeyExW` / `RegQueryValueExW` / `RegCreateKeyExW` / `RegSetValueExW` / `RegDeleteValueW` 读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下值 `LanBridge`（不调用 `reg.exe`，不触碰其它值）；`expected_command(exe)` 生成 `"<exe>" --autostart`；`status()` 返回 `enabled / matchesCurrent / stale / entryCommand / expectedCommand / currentExe / valueName / registryKey / startupArg / error`，比较 Windows 路径 / 参数大小写不敏感；`set_enabled()`：启用时先读一致则幂等跳过，否则写入并回读校验；**读取失败（如值被改成非字符串类型）仍尝试覆盖写入以修复损坏项**，写入 / 校验失败返回可读错误且不破坏原值；禁用时删除并回读确认；非 Windows 返回平台不支持。
- **基础设置模块（`basic/`）**：
  - `basic/launch.rs`：`LaunchOptions::from_args` 解析 `--autostart` / `--minimized`（首项程序路径跳过，ASCII 大小写不敏感，未知参数忽略，识别参数去重保序），`minimized_on_launch()`、`launch_info()`、`supported_args()`。
  - `basic/service.rs`：`BasicSettingsManager`（`RwLock<CloseBehavior>` + `LaunchOptions`；启动时从 `app_settings` key `basic_settings` 加载，缺失 / 非法 JSON / 未知字段（`deny_unknown_fields`）回退默认 `exit`）；`get_state()` 组合真实注册表状态、关闭行为、启动信息、支持参数、`trayAvailable=false`、stale / 不支持提示；`save_settings()` 先写 SQLite（单条 UPSERT）成功后更新内存状态；`set_autostart()` 委托系统层。
  - `database/settings.rs`：`get_setting` / `set_setting`（`INSERT ... ON CONFLICT DO UPDATE`，参数绑定）；`models/basic.rs`：`CloseBehavior`（`exit` / `minimize`）、`BasicSettings`、`AutostartStatus`、`StartupArgInfo`、`LaunchInfo`、`BasicSettingsState`（camelCase）；`AppError::Basic`（「基础设置错误：…」）。
  - `commands/basic.rs`：`get_basic_settings_state`、`save_basic_settings(settings)`、`set_autostart_enabled(enabled)`，注册于 `lib.rs`。
- **运行时（`lib.rs`）**：创建 Tauri 前（helper 分支之后）解析 `LaunchOptions`；`setup` 创建 `BasicSettingsManager` 并 `app.manage`，`minimized_on_launch()` 为真时最小化 `main` 窗口（窗口未就绪每 80 ms 重试，最多 20 次）；`Builder::on_window_event` 捕获主窗口 `CloseRequested`：`Minimize` → `api.prevent_close()` + `window.minimize()`，`Exit` → 放行并沿用 `RunEvent::Exit`（恢复系统代理 / 清理 TUN / 停止核心）。
- **前端**：`types/basic.ts`、`services/tauri.ts` 3 函数、`hooks/use-basic-settings.ts`（10 s 轮询；保存 / 开机启动 mutation `onSuccess` 写回状态、`onSettled` invalidate）、`features/settings/BasicSettingsSection.tsx`（标题徽标、开机启动状态 / 注册表位置展示、当前程序路径 / 期望命令 / 注册表当前值、启用 / 修复 / 关闭按钮与进行中状态、读取失败 / 需修复 / 不支持提示、关闭行为两个可点选项卡（`aria-pressed` + `data-testid`）、本次启动信息、支持的启动参数表、托盘后续说明、操作错误与刷新、最近刷新时间）、`SettingsPage.tsx` 接入并移除「基础设置」占位、`nav-items.ts` 描述更新。
- **验证**：
  - `cargo check --lib`：0 warning；`cargo test --lib`：**222 passed / 0 failed**（新增 19 项：`models::basic` 3、`database::settings` 1、`system::autostart` 6（含临时注册表键 `HKCU\Software\LanBridge\TestAutostart` 真实读写 / 覆盖 / 删除，不触碰真实 Run 键）、`basic::launch` 5、`basic::service` 4）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话 + CDP 端到端 **19 / 19 通过**、0 控制台错误、截图 01–05（`E:/WorkBuddy/2026-12-22-16-51-19/p3-005-e2e/results.json`）：
    - 初始 `exit` / 未启用 / 无错误 / 期望命令 `"E:\project\loom_pc\src-tauri\target\debug\lanbridge.exe" --autostart` / 手动启动 / 2 个支持参数 / `trayAvailable=false`；UI 展示未启用、退出应用选中、P3-006 说明；
    - 点击「启用开机启动」→ 独立系统脚本读取 `HKCU\...\Run\LanBridge` 为 REG_SZ 且值与状态一致（`"E:\...\lanbridge.exe" --autostart`），UI 显示已启用 / 关闭按钮 / 一致提示；点击「关闭开机启动」→ 真实删除、状态恢复未启用；
    - 外部写入旧路径 → 刷新识别需修复（stale），展示旧值与期望命令、修复 / 关闭按钮；点击「修复开机启动」→ 注册表更新为当前路径且提示消失；
    - 将 Run 值改成 DWORD 123 → 状态报告可读类型错误、UI 显示「读取失败」；点击「启用开机启动」→ 覆盖写入 REG_SZ 修复，错误消失，随后关闭清理；
    - 启用本地配置并启动核心 → 选择关闭行为「最小化主窗口」（保存成功、UI 选中）→ 对主窗口发送关闭：应用未退出、`IsIconic=true`（最小化）、核心保持同一 PID 且就绪、无系统代理状态文件；恢复窗口后 `IsIconic=false`；
    - 强杀重启后关闭行为仍为 `minimize`（SQLite 持久化），启动信息重置为手动启动；改回 `exit` 并启动核心后关闭窗口 → 应用真正退出、核心进程随之终止、无残留、运行配置保留；
    - 以 `--autostart` 启动：窗口启动即最小化（`IsIconic=true`）、状态 `launchedViaAutostart=true / startedMinimized=true / launchFlags=["--autostart"]`、不自动启动核心、无系统代理接管状态；恢复窗口后设置页展示启动方式=开机启动拉起、识别参数 `--autostart`；
    - 以 `--minimized` 启动：窗口最小化、`startedMinimized=true`、`launchedViaAutostart=false`、参数 `--minimized`；
    - 全程系统代理注册表与原快照一致（`127.0.0.1:7897`、`ProxyOverride` 未变），Run 注册表原无 `LanBridge` 值测试后仍未残留，无 lanbridge / 核心进程；测试后原用户 AppData 已恢复并逐文件比对一致。
- **说明 / 限制**：
  - 按范围决策，本任务只实现关闭行为 `exit` / `minimize`（最小化到任务栏，保持核心、系统代理与 TUN 运行并可恢复）；「最小化到系统托盘」由 P3-006 在接入托盘后开放（`trayAvailable` 当前恒 false，界面明确标注，不提供无效开关）。
  - 开机启动仅拉起应用并最小化主窗口，不自动启动核心 / 接管系统代理 / 开启 TUN。
  - 未检测 Windows 任务管理器「启动应用」开关对应的 `StartupApproved\Run` 禁用状态（仅以 Run 键值为准，登记 I-023）；`minimize` 关闭行为暂未区分托盘退出 / 系统关机（P3-006 需提供显式退出通道，登记 I-024）。
  - 桌面端端到端使用的 exe 为调试构建路径，写入注册表的开机启动项为该调试路径；正式安装包路径同理写入安装后的 exe。
