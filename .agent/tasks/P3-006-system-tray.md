# P3-006 系统托盘

- 阶段：P3 专业功能（✅ 完成，2026-12-25）
- 依赖：P3-005（基础设置 / 关闭行为持久化 / 窗口关闭拦截 / 退出清理）、P1-003 / P1-006（核心启停与 Job Object 守护）、P2-004（系统代理启用 / 关闭 / 冲突不覆盖 / 启动恢复）、P3-004（退出清理 TUN 覆写）
- 目标：系统托盘图标与菜单（显示主窗口、核心状态与启停、系统代理状态与启停、退出清理流程）；关闭行为扩展「最小化到系统托盘（隐藏窗口）」；托盘显式退出通道；明确并验证系统关机 / 注销语义（I-024）

## 范围决策（2026-12-25 细化）

- **托盘实现**：Tauri 2 原生托盘（`TrayIconBuilder` + 原生菜单），`src-tauri/Cargo.toml` 的 `tauri` 启用 `tray-icon` 与 `image-png` features（`tray-icon 0.27.0` / `muda 0.22.3` / `png` 已在 `Cargo.lock` 与本地 cargo registry 缓存，预计无需联网）；托盘图标使用 `icons/32x32.png`。不引入第三方托盘插件、不新增 npm 依赖、不新增 capabilities 权限（托盘全部在 Rust 侧）。
- **平台**：仅 Windows 桌面会话创建托盘（与系统代理 / 开机启动定位一致）；非 Windows 不创建托盘，`trayAvailable=false`。
- **托盘交互**：
  - 左键单击托盘图标：显示并恢复主窗口（`show` + `unminimize` + `set_focus`），不弹菜单（`show_menu_on_left_click(false)`）。
  - 右键单击：弹出系统托盘菜单（`show_menu_on_right_click(true)`）。
  - 菜单结构（标题随状态动态变化，`id` 固定）：

    | 顺序 | id | 文案 / 状态 | 说明 |
    | --- | --- | --- | --- |
    | 1 | `tray.show` | 显示主窗口 | 始终可用 |
    | — | — | 分隔线 | |
    | 2 | `tray.core.status` | 核心：运行中（就绪）/ 核心：运行中（启动中）/ 核心：已停止 | 禁用只读状态项 |
    | 3 | `tray.core.toggle` | 启动核心 / 停止核心 | 按核心运行状态动态切换；执行期间防重入 |
    | 4 | `tray.proxy.status` | 系统代理：已接管 / 系统代理：未接管 / 系统代理：存在冲突 | 禁用只读状态项 |
    | 5 | `tray.proxy.toggle` | 启用系统代理 / 关闭系统代理 / 系统代理冲突，请到设置页处理 | 冲突时禁用并引导到设置页；`can_enable` / `can_disable` 均不满足时「启用系统代理」禁用 |
    | 6 | `tray.error` | 上次操作失败：<截断> | 仅存在最近一次托盘操作错误时显示，禁用 |
    | — | — | 分隔线 | |
    | 7 | `tray.exit` | 退出 LanBridge | 显式退出，走完整退出清理 |

  - 托盘**不提供**「放弃接管」「修复开机启动」等需要设置页上下文和解释的操作；系统代理冲突 / 状态文件损坏时只在托盘提示到设置页处理，不擅自覆盖注册表。
  - 不引入通知插件；托盘操作失败时把可读错误写入 `lastError`（完整存状态，菜单项截断显示、tooltip 保持简短），下次托盘操作成功后清除，不弹窗、不崩溃。
- **动作复用既有业务入口（不绕过不变量）**：托盘菜单动作直接复用现有命令实现，不复制业务逻辑、不直接写注册表或操作进程：
  - 显示主窗口 → 主窗口 `show` / `unminimize` / `set_focus`；
  - 启动核心 → `commands::mihomo::start_mihomo`（含「配置启用 TUN 时走提权 helper」的既有分支）；
  - 停止核心 → `commands::mihomo::stop_mihomo`（先按条件恢复系统代理、清理 TUN 配置、停止进程）；
  - 启用系统代理 → `commands::system::enable_system_proxy`（要求核心运行且 Controller 就绪，首次接管先记录原始设置快照）；
  - 关闭系统代理 → `commands::system::disable_system_proxy`（注册表仍等于本应用写入值时才按原始快照恢复，外部修改不覆盖）；
  - 退出 → 置显式退出标志后 `app.exit(0)`，沿用 `RunEvent::Exit` 现有清理（系统代理 `restore_on_exit` → TUN `clear_tun_on_exit` → `MihomoProcessManager::shutdown`）。
  - 核心 / 代理动作在异步任务中执行（`tauri::async_runtime::spawn`），同一时间只允许一个托盘动作执行（防重入）；点击与执行之间状态可能变化，执行时重新读取实时状态决定启动 / 停止或启用 / 关闭。
- **关闭行为扩展**：
  - `CloseBehavior` 新增 `MinimizeToTray`（序列化 `minimize_to_tray`）；已存储的 `exit` / `minimize` 语义不变、兼容旧数据；未知值（如 `"tray"`）仍回退默认 `exit`。
  - 主窗口关闭统一由纯函数 `resolve_close_action(close_behavior, tray_available, explicit_exit) -> CloseAction::{Exit, Minimize, HideToTray}` 决定：
    - `explicit_exit=true` → `Exit`（优先级最高，防止托盘退出时被关闭拦截再次挡住）；
    - `Exit` → `Exit`（放行，沿用 `RunEvent::Exit` 清理）；
    - `Minimize` → `Minimize`（`prevent_close` + `window.minimize()`，与 P3-005 一致）；
    - `MinimizeToTray` 且托盘可用 → `HideToTray`（`prevent_close` + `window.hide()`，窗口从任务栏与 Alt-Tab 移除，核心 / 系统代理 / TUN 继续运行）；
    - `MinimizeToTray` 但托盘不可用 → 回退 `Minimize`（不困住用户，不出现「无入口的隐藏窗口」）。
  - 恢复主窗口：`show` → `unminimize` → `set_focus`；也用于 `--minimized` 后从托盘恢复。
  - **启动参数语义保持不变**：`--autostart` / `--minimized` 仍最小化到任务栏（不隐藏到托盘），不改变 P3-005 已验收行为与界面说明；「开机启动随关闭行为静默进托盘」不作为本任务内容（可作后续可选项）。
- **托盘可用性（`trayAvailable`）**：Windows 且托盘图标创建成功为 `true`；创建失败（如桌面外壳未就绪）不阻断应用启动，记录 `eprintln` 错误并置 `false`，设置页标注不可用，`minimize_to_tray` 实际按 `minimize` 处理。`get_basic_settings_state` 的 `trayAvailable` 改为真实值；P3-005 占位文案「P3-006 接入后开放」移除并替换为真实状态说明。
- **显式退出与系统关机 / 注销（I-024）**：
  - 托盘「退出 LanBridge」：置 `explicit_exit=true` → `app.exit(0)` → `on_window_event` 对关闭请求一律放行 → `RunEvent::Exit` 完成系统代理恢复 / TUN 清理 / 核心停止；置位后忽略后续托盘动作。
  - 已核对 tao 0.38 源码（`wm_handler`）：不处理 `WM_QUERYENDSESSION`；收到 `WM_ENDSESSION(TRUE)` 直接 `std::process::exit(0)`，不经过窗口 `CloseRequested` 与 `RunEvent::Exit`。因此「关闭到托盘」不会阻塞系统关机 / 注销；但系统关机不会执行 `RunEvent::Exit` 清理，依赖既有崩溃兜底在下次启动恢复（`SystemProxyManager::startup_recovery` 恢复仍被接管的系统代理、`tun::service::recover_on_startup` 清理遗留 TUN 覆写、核心随 Job Object 终止）。本任务不额外 hook Win32 WndProc，只做端到端验证与文档说明（模拟 `WM_ENDSESSION` 验证不被关闭拦截、进程退出、核心终止）。
  - 完成后关闭 I-024；I-023（`StartupApproved\Run` 未检测）保持 OPEN（低），不在本任务范围。

## 实施方案

### 后端（Rust）

- **`src-tauri/Cargo.toml`**：`tauri = { version = "2", features = ["tray-icon", "image-png"] }`。实现时先 `cargo check --lib` 确认离线可编译（依赖已在本地缓存）；如缺 crate 再评估联网拉取。
- **`models/basic.rs`**：`CloseBehavior` 增加 `MinimizeToTray`（`#[serde(rename_all = "snake_case")]` → `"minimize_to_tray"`）；补充序列化 / 反序列化单测（旧未知值 `"tray"` 仍非法）。
- **`models/tray.rs`（新建）**：`TraySnapshot`（camelCase）：
  - `available`、`tooltip`；
  - `core_status_label`、`core_action_label`、`core_action_enabled`；
  - `proxy_status_label`、`proxy_action_label`、`proxy_action_enabled`；
  - `last_error: Option<String>`、`updated_at_ms`。
- **`system/tray.rs`（新建）**：
  - 常量：托盘 id `main`、菜单 id 常量（`tray.show` / `tray.core.status` / `tray.core.toggle` / `tray.proxy.status` / `tray.proxy.toggle` / `tray.error` / `tray.exit`）、同步周期约 1.5 s、tooltip 与菜单错误截断长度上限。
  - `TrayState`（Tauri managed state）：`available: AtomicBool`、`explicit_exit: AtomicBool`、`action_in_flight: AtomicBool`、`last_error: Mutex<Option<String>>`、`snapshot: Mutex<TraySnapshot>`；提供 `is_available()`、`is_explicit_exit()`、`mark_explicit_exit()`、`last_error()`、`set_last_error()` / `clear_last_error()`、`enter_action()` / `leave_action()`。
  - 纯函数（无 Tauri 依赖，便于单测）：
    - `TrayAction::{ShowWindow, ToggleCore, ToggleProxy, Exit}` 与 `parse_menu_action(id) -> Option<TrayAction>`（未知 / 只读项返回 `None`）；
    - `build_snapshot(status: &SystemProxyStatus, last_error: Option<&str>, available: bool, now_ms: u64) -> TraySnapshot`：基于 `core_running` / `core_ready` / `can_enable` / `can_disable` / `conflict` / `applied_active` / `managed_by_app` 生成状态文案、动作文案与可用性、tooltip（含核心与系统代理状态，长度安全截断）；错误项按截断显示；`available=false` 时给不可用文案；
    - `truncate_error_for_menu` / `truncate_tooltip`。
  - `init(app: &AppHandle) -> Result<(), String>`：
    - `MenuBuilder` + `MenuItem::with_id` 构建菜单（状态项与错误项初始 `enabled=false`，操作项按初始快照设置启用状态，错误项初始隐藏 `set_visible(false)`）；
    - `TrayIconBuilder::with_id("main")` + `.icon(Image::from_bytes(include_bytes!("../../icons/32x32.png"))?)` + `.tooltip("LanBridge")` + `.menu(&menu)` + `.show_menu_on_left_click(false)` + `.show_menu_on_right_click(true)` + `.on_tray_icon_event(左键 Up → show_main_window)` + `.on_menu_event(dispatch)` + `.build(app)`；
    - 成功：`TrayState.available = true`，保存菜单项句柄（供文本 / 启用状态 / 可见性更新）；
    - 失败：`available=false` 并返回可读错误（由 `setup` 记录日志，不中止启动）。
  - `show_main_window(app: &AppHandle)`：取 `main` 窗口 → `show()`、`unminimize()`、`set_focus()`；窗口不存在或失败仅记录日志。
  - `dispatch_menu_event(app: &AppHandle, id: &str)`：
    - `ShowWindow` → 直接 `show_main_window`；
    - `Exit` → `mark_explicit_exit()` → `app.exit(0)`（不进入防重入队列，置位后忽略其它动作）；
    - `ToggleCore` / `ToggleProxy` → `enter_action()` 成功后在 `tauri::async_runtime::spawn` 中执行：读取实时 `SystemProxyStatus` 决定动作目标 → 调用既有命令实现（`commands::mihomo::{start_mihomo, stop_mihomo}`、`commands::system::{enable_system_proxy, disable_system_proxy}`）→ 成功清 `last_error`、失败写 `AppError` 文案 → 立即 `refresh_now(app).await` 刷新菜单与 tooltip → `leave_action()`；
    - 执行过程中再次点击托盘操作项直接忽略（菜单项保持可点，但服务端防重入）。
  - `spawn_sync_loop(app: AppHandle)`：`tokio::time::interval(1.5s)`（`MissedTickBehavior::Skip`）循环调用 `commands::system::get_system_proxy_status(app.clone()).await`（内部已含 `core_running` / `core_ready` 与系统代理真实状态，核心未运行时不发 HTTP）→ `build_snapshot` → 仅当快照变化时在 `app.run_on_main_thread` 中更新 tooltip、各菜单项文本 / 启用状态 / 错误项可见性并写回缓存；托盘 / 菜单不可用时退出循环。
  - `refresh_now(app)`：供动作完成后立即刷新（与循环共用同一快照构建与应用逻辑）。
  - `read_snapshot(app).await`：供 `get_tray_state` 实时计算快照（`get_system_proxy_status` + `last_error` + `available`），保证 E2E 读取不依赖 1.5 s 同步拍。
- **`basic/service.rs`**：
  - `CloseAction::{Exit, Minimize, HideToTray}` 与 `resolve_close_action(behavior: CloseBehavior, tray_available: bool, explicit_exit: bool) -> CloseAction`（纯函数 + 全组合单测）；
  - `get_state(manager, backend, exe, tray_available: bool)`：`tray_available` 取真实托盘状态；当 `close_behavior == MinimizeToTray && !tray_available` 时 `message` 增加「系统托盘不可用，关闭主窗口时按最小化主窗口处理」提示；保留开机启动 stale / 不支持提示逻辑；`BasicSettingsState.tray_available` 使用传入值；
  - 既有保存 / 加载逻辑无需改表结构（`app_settings` key `basic_settings` 兼容新增枚举值）。
- **`commands/basic.rs`**：`get_basic_settings_state` 读取 `State<TrayState>` 的 `is_available()` 传给 `get_state`。
- **`commands/tray.rs`（新建）**：`get_tray_state(app) -> TraySnapshot`（只读：实时 `get_system_proxy_status` + `last_error` + `available` + `now_ms`，不修改托盘、无敏感信息），用于诊断与端到端验证。
- **`commands/mod.rs` / `models/mod.rs`**：注册 `tray` 模块。
- **`lib.rs`**：
  - `setup` 中 `manage(TrayState::default())`（需早于托盘初始化与 `get_basic_settings_state` 可用），在 `SystemProxyManager` 等状态就绪后调用 `tray::init(app.handle())`（失败仅 `eprintln`），成功则 `tray::spawn_sync_loop(app.handle().clone())`；
  - `on_window_event` 主窗口 `CloseRequested`：读取 `BasicSettingsManager::close_behavior()`、`TrayState` 的 `is_available()` / `is_explicit_exit()` → `resolve_close_action`：`Exit` 放行；`Minimize` `prevent_close()` + `window.minimize()`；`HideToTray` `prevent_close()` + `window.hide()`（失败记录日志）；
  - `minimize_main_window_when_ready` 保持不变（启动参数语义不变）；
  - `invoke_handler` 增加 `commands::tray::get_tray_state`；
  - `RunEvent::Exit` 清理逻辑保持不变。

### 前端（React / TypeScript）

- **`src/types/basic.ts`**：`CloseBehavior = "exit" | "minimize" | "minimize_to_tray"`；更新 `trayAvailable` 注释（真实托盘可用性）。
- **`src/features/settings/BasicSettingsSection.tsx`**：
  - `CLOSE_OPTIONS` 增加第三项「最小化到系统托盘」：说明「关闭窗口时隐藏到系统托盘，核心、系统代理与 TUN 继续运行；可从托盘图标恢复或退出」；`data-testid="close-option-minimize_to_tray"`、`aria-label="关闭行为：最小化到系统托盘"`；
  - 三选项布局改为 `sm:grid-cols-3`；第三项在 `!data.trayAvailable` 时禁用（`disabled` + 说明），若当前已选但托盘不可用仍可切换到其他项；
  - 关闭行为下方提示改为真实状态：托盘可用 →「系统托盘已就绪：左键显示主窗口，右键菜单可启停核心 / 系统代理并退出」；不可用 →「当前环境系统托盘不可用，选择「最小化到系统托盘」时实际按「最小化主窗口」处理」；移除「将在 P3-006 接入后开放」占位文案；
  - 顶部说明 / 开机启动说明核对与新行为一致（开机启动仍仅拉起并最小化主窗口）。
- **`src/features/settings/SettingsPage.tsx`**：页头描述与占位无需新增卡片；如提及托盘仅保留既有概览（可选微调）。
- **`get_tray_state`**：不在界面轮询使用（诊断 / 端到端），前端不新增无消费方的状态 hook。

## 验收标准

- **托盘创建与状态**：Windows 桌面会话启动应用后托盘图标真实存在（`get_tray_state.available=true`、`get_basic_settings_state.trayAvailable=true`）；tooltip 与 `get_tray_state` 随核心 / 系统代理状态变化（已停止 / 启动中 / 运行中就绪 / 已接管 / 未接管 / 冲突）；托盘创建失败不阻断启动、界面标注不可用、关闭行为回退安全。
- **托盘菜单真实动作**：
  - 左键托盘（或菜单「显示主窗口」）能显示并恢复隐藏 / 最小化的主窗口到前台；
  - 「启动核心」真实启动核心并就绪、「停止核心」真实停止（沿用先恢复系统代理 / 清理 TUN 配置的既有不变量），菜单状态与 tooltip 随之更新；
  - 「启用系统代理」真实写入接管值、「关闭系统代理」按原始快照恢复；冲突时不覆盖外部修改，菜单提示到设置页处理；
  - 关闭行为为 `minimize_to_tray` 时托盘「退出 LanBridge」真正退出应用并完成清理（系统代理恢复、TUN 清理、核心终止、无残留），不会仅隐藏窗口；
  - 托盘动作失败返回可读错误（`get_tray_state.lastError` 非空、下次成功后清除），不崩溃、不破坏注册表。
- **关闭行为**：
  - 三选项可切换并持久化，强杀重启后保持 `minimize_to_tray`；旧值 `exit` / `minimize` 兼容；非法值回退 `exit`；
  - `minimize_to_tray`：关闭主窗口后窗口隐藏（`IsWindowVisible=false` 且任务栏无窗口）、进程 / 核心（同 PID 且就绪）/ 系统代理继续运行；托盘左键或菜单「显示主窗口」恢复可见并聚焦（`IsWindowVisible=true` 且非最小化）；
  - `minimize`（任务栏最小化、`IsIconic=true`）与 `exit`（关闭退出并清理）行为与 P3-005 一致；
  - `minimize_to_tray` 在托盘不可用时回退 `Minimize`（单测覆盖全组合）。
- **启动参数兼容**：`--autostart` / `--minimized` 仍按 P3-005 最小化到任务栏且不自动启动核心 / 不接管代理，可从托盘恢复主窗口。
- **系统关机 / 注销（I-024）**：模拟向主窗口发送 `WM_ENDSESSION(TRUE)` 时，即使关闭行为为 `minimize_to_tray` 也不被关闭拦截，进程退出、核心随 Job Object 终止、无残留；文档明确下次启动由既有 `startup_recovery` / `recover_on_startup` 恢复。
- **测试与质量**：`cargo check --lib` 0 warning；`cargo test --lib` 全量通过（新增 `models::basic` 枚举序列化、`basic::service` 的 `resolve_close_action` 全组合 / 持久化 / 托盘不可用提示、`system::tray` 的菜单动作映射 / 快照与 tooltip 生成 / 错误截断，预计 +12~18 项）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP + 真实核心 + 真实注册表端到端通过、0 控制台错误（脚本含真实托盘图标 / 菜单触发、清理与原用户数据 / 系统代理原值核对）；文档同步（任务卡实际结果、D-036、I-024 关闭、architecture / current-task / completed / project / AGENTS / README）。

### 端到端验证方案（工作区 `E:\WorkBuddy\2026-12-22-16-51-19\p3-006-e2e\`）

- 沿用 P3-005 桌面端验证方式：临时启动器 `src-tauri/examples/launch_debug.rs`（读取 `launch-args.txt`、注入 `--remote-debugging-port=9222`、经 `explorer.exe` 启动）、CDP 页面操作与截图、PowerShell 读写注册表 / 窗口状态；清除 `HTTP_PROXY` 等变量。
- 隔离：测试前只读备份并移走真实 `%APPDATA%\com.lanbridge.desktop`、记录系统代理原值与 Run 原始状态；测试结束恢复并逐文件 / 逐值核对；需要真实接管系统代理的场景先备份 `Internet Settings` 原值，`finally` 中按原值恢复并核对（避免残留指向已停止核心的代理地址）。
- 真实托盘图标 / 菜单触发：
  1. 首选 Windows UI Automation：在通知区域（含溢出窗口 `NotifyIconOverflowWindow`）定位 tooltip 含 `LanBridge` 的托盘按钮，左键 / 右键真实操作并读取弹出菜单项（按中文名称匹配菜单项并 Invoke）；
  2. 备选（若 UIA 无法定位通知区域图标）：向本进程 `tray_icon_app` 隐藏窗口投递 tray-icon 回调消息 `WM_USER_TRAYICON (6002)`，`lparam = WM_RBUTTONUP` 触发原生菜单弹出、`lparam = WM_LBUTTONUP` 触发左键 `TrayIconEvent`，再用 UIA 定位并点击弹出菜单项；
  3. 如实记录采用的方式与可验证边界；无论哪种方式，`get_tray_state` 与真实状态（核心进程 PID、注册表、窗口可见性）必须交叉核对。
- 场景清单（初稿，实施时按实际补充）：
  - T0 手动启动：`trayAvailable=true`、`get_tray_state` 初始（核心已停止 / 系统代理未接管 / tooltip），设置页可见第三个关闭选项与托盘就绪说明，截图；
  - T1 打开托盘菜单：菜单项齐全、核心 / 代理状态文案正确；
  - T2 托盘「启动核心」：核心真实运行并就绪、菜单 / tooltip / `get_tray_state` 更新；
  - T3 托盘「启用系统代理」：注册表真实接管（先备份）、状态与菜单更新、设置页刷新可见；
  - T4 托盘「关闭系统代理」：按原始快照恢复、状态回到未接管；
  - T5 选择「最小化到系统托盘」并持久化；关闭主窗口 → 窗口隐藏（`IsWindowVisible=false`）、应用存活、核心同 PID 就绪；截图（隐藏前设置页）；
  - T6 左键托盘 / 菜单「显示主窗口」→ 窗口恢复可见、非最小化、前台聚焦；
  - T7 重新隐藏后托盘「退出 LanBridge」→ 应用真正退出（关闭行为为托盘不拦截）、系统代理按原值恢复、核心终止、无残留；
  - T8 重启：关闭行为仍为 `minimize_to_tray`（SQLite 持久化）；启动核心后托盘「停止核心」→ 先恢复系统代理再停核心，菜单变为「启动核心」；
  - T9 冲突：应用接管期间外部修改系统代理 → 托盘状态显示冲突、代理动作禁用 / 提示到设置页处理、不覆盖外部值；结束后恢复原值；
  - T10 托盘动作不可用 / 失败路径：核心未运行时菜单项禁用与其说明；`lastError` 记录与清除（可由单测 + 可行时真实触发验证）；
  - T11 `--minimized` 回归：任务栏最小化（`IsIconic=true`）、托盘可用、左键托盘恢复窗口；
  - T12 系统关机模拟：未接管系统代理状态下向主窗口发送 `WM_ENDSESSION(TRUE)` → 进程退出、核心随 Job Object 终止、无残留；
  - T13 全程 0 控制台错误；结束时真实 AppData 恢复一致、Run 无残留、系统代理原值一致、无 lanbridge / mihomo 进程，清理测试数据与构建缓存。

## 风险与边界（实现时留意）

- 托盘消息 / 菜单更新线程：`set_tooltip`、菜单项 `set_text` / `set_enabled` 统一经 `app.run_on_main_thread` 应用；原生右键菜单弹出时 `TrackPopupMenu` 会阻塞其消息线程，动作执行与状态刷新必须放在异步任务 / 后续事件中。
- 托盘初始化时机：`setup` 中需在 `TrayState` 等状态托管后创建；失败不能阻断启动。
- `get_basic_settings_state` 现有单测签名变化：更新既有断言 `tray_available` 与新增组合用例。
- 真实托盘菜单的 UI Automation 可及性因系统托盘实现（溢出区 / Windows 11 XAML 托盘）而异，端到端脚本准备备选触发方案并在结果中如实记录。
- 托盘图标使用 `icons/32x32.png`，不新增图标资源；`icon` 路径随 crate 编译期相对路径固定（`src-tauri/icons/32x32.png`）。

## 待确认点（开工前）

1. 关闭行为新增第三项「最小化到系统托盘」（枚举值 `minimize_to_tray`），托盘不可用时回退为最小化到任务栏。
2. `--autostart` / `--minimized` 启动语义保持「最小化到任务栏」，不自动隐藏到托盘。
3. 托盘菜单仅提供：显示主窗口、核心状态与启停、系统代理状态与启停、退出；冲突 / 放弃接管 / 修复开机启动仍到设置页处理；不引入系统通知弹窗。
4. 系统关机 / 注销沿用 tao 直接退出进程行为（不阻塞关机，清理依赖下次启动恢复），不额外 hook WndProc。

> 2026-12-25 用户确认「按这 4 点开工实现」，实现与验证即按上述范围决策执行。

## 实际结果（2026-12-25）

- **依赖与能力**：`src-tauri/Cargo.toml` 启用 `tauri = { version = "2", features = ["tray-icon", "image-png"] }`（`tray-icon 0.27.0` / `muda 0.22.3` 等从本地缓存解析，`Cargo.lock` 新增依赖）；不引入第三方托盘插件、不新增 npm 依赖、不新增 capabilities 权限（托盘全部在 Rust 侧）。
- **模型与基础设置**：
  - `models/basic.rs`：`CloseBehavior` 增加 `MinimizeToTray`（序列化 `minimize_to_tray`），旧值 `exit` / `minimize` 兼容、未知值（如 `"tray"`）仍非法并回退默认 `exit`；补充枚举序列化 / 反序列化单测。
  - `basic/service.rs`：新增 `CloseAction::{Exit, Minimize, HideToTray}` 与 `resolve_close_action(close_behavior, tray_available, explicit_exit)`（显式退出优先 `Exit`；`MinimizeToTray` 且托盘可用 → `HideToTray`，托盘不可用回退 `Minimize`，不出现无入口的隐藏窗口）；`get_state(..., tray_available)` 传入真实托盘可用性，`close_behavior == MinimizeToTray && !tray_available` 时在 `message` 拼接「系统托盘当前不可用，关闭主窗口时按『最小化主窗口』处理」提示（与 stale / 平台不支持提示可并存）；`BasicSettingsState.trayAvailable` 为真实值；单测覆盖全组合 `resolve_close_action` 9 种组合、`minimize_to_tray` 持久化（原始 JSON `{"closeBehavior":"minimize_to_tray"}`）与重启加载、托盘可用 / 不可用提示。
  - `models/tray.rs`（新建）：`TraySnapshot`（camelCase：`available`、`tooltip`、`coreStatusLabel`、`coreActionLabel`、`coreActionEnabled`、`proxyStatusLabel`、`proxyActionLabel`、`proxyActionEnabled`、`lastError`、`updatedAtMs`）。
- **系统托盘（`system/tray.rs`，新建）**：
  - 常量：`TRAY_ID="main"`、菜单 id `tray.show` / `tray.core.status` / `tray.core.toggle` / `tray.proxy.status` / `tray.proxy.toggle` / `tray.error` / `tray.exit`、同步周期 1.5 s、tooltip 上限 120 字符、菜单错误项上限 48 字符；托盘图标编译期嵌入 `icons/32x32.png`。
  - `TrayState`（managed state）：`available` / `explicit_exit` / `action_in_flight` 原子标志 + `last_error`（Mutex）+ 菜单与托盘句柄；`is_available` / `is_explicit_exit` / `mark_explicit_exit` / `last_error` / 错误读写 / 防重入。
  - 纯函数（不依赖 Tauri）：`parse_menu_action`（只映射可触发动作，只读状态项 / 错误项 / 未知 id 返回 `None`）、`truncate_chars`（按字符截断含省略号，中文安全）、`menu_error_label`（无错误 `最近托盘操作：正常`，有错误 `上次操作失败：<单行 + 截断>`）、`build_snapshot`（由 `SystemProxyStatus` 真实字段生成核心状态 / 动作文案与可用性、代理状态 / 动作文案与可用性、tooltip `LanBridge · {核心状态} · {系统代理状态}` 或 `LanBridge（系统托盘不可用）`；核心运行但未就绪显示「核心：运行中（启动中）」；代理区分未接管可启用 / 已接管可关闭 / 已接管但 `can_disable=false` / 存在冲突（提示到设置页、禁用）/ 平台不支持；托盘不可用时操作项禁用）。
  - `init` / `init_windows`：`MenuBuilder` + `MenuItem::with_id` 构建菜单（显示主窗口 / 分隔线 / 核心状态项（只读禁用）/ 核心操作项 / 系统代理状态项（只读禁用）/ 系统代理操作项 / 错误状态项（只读禁用，恒显示「最近托盘操作：正常」或截断失败文案；muda 未提供 `set_visible`）/ 分隔线 / 退出 LanBridge）；`TrayIconBuilder::with_id("main").icon(Image::from_bytes(...)).tooltip(...).menu(...).show_menu_on_left_click(false).show_menu_on_right_click(true)`；左键 `TrayIconEvent::Click { Left, Up }` → `show_main_window`；`on_menu_event` → `handle_menu_event`；仅 Windows 创建，非 Windows 返回不支持错误；创建失败只记日志、`available=false`，不阻断启动。
  - 动作复用既有命令：`ShowWindow` → `show_main_window`（`show` + `unminimize` + `set_focus`）；`Exit` → `mark_explicit_exit()` 后 `app.exit(0)`（置位后忽略后续托盘动作，由 `on_window_event` 放行，沿用 `RunEvent::Exit` 清理）；`ToggleCore` / `ToggleProxy` → `action_in_flight` 防重入后在 `tauri::async_runtime::spawn` 中重新实时读取 `get_system_proxy_status` 决定目标，分别调用 `commands::mihomo::{start_mihomo, stop_mihomo}` 或 `commands::system::{enable_system_proxy, disable_system_proxy}`；成功清除 `last_error`，失败写入 `AppError` 文本（含「内部错误：」等前缀）；每次动作结束立即刷新菜单与 tooltip；冲突 / 不支持的代理动作返回可读错误但不写注册表。
  - 状态同步：`spawn_sync_loop` 每 1.5 s 读取实时状态并构建快照，将 `updatedAtMs` 置 0 后与上次内容比较，仅变化时经 `app.run_on_main_thread(apply_snapshot)` 更新 tooltip 与菜单文本 / 启用状态 / 错误项；托盘不可用或已请求显式退出时退出循环。`read_snapshot` 供 `get_tray_state` 与动作后刷新实时计算。
  - 单测 8 项：`parse_menu_action`、`truncate_chars`（含中文 / 边界 / 0）、`menu_error_label`（多行压缩与截断长度）、`build_snapshot` 5 场景（停止 / 就绪 / 启动中 / 已接管 / managed 未接管 / 冲突 / 不支持平台 / 托盘不可用）。
- **命令与运行时**：
  - `commands/tray.rs`（新建）：`get_tray_state(app) -> TraySnapshot`（只读实时快照，不修改托盘，不含敏感信息）；注册于 `lib.rs` 与 `commands/mod.rs`。
  - `commands/basic.rs`：3 个命令读取 `State<TrayState>::is_available()` 传入 `get_state`。
  - `lib.rs`：`app.manage(TrayState::default())` → 在既有状态就绪后 `tray::init(app.handle())`，成功则 `tray::spawn_sync_loop`，失败仅 `eprintln!`；`on_window_event` 主窗口 `CloseRequested` 读取 `BasicSettingsManager::close_behavior()`、`TrayState` 的可用性与显式退出标志 → `resolve_close_action`：`Exit` 放行；`Minimize` → `prevent_close()` + `window.minimize()`；`HideToTray` → `prevent_close()` + `window.hide()`（失败记录日志）；`--autostart` / `--minimized` 启动最小化逻辑保持不变；`invoke_handler` 注册 `get_tray_state`。
- **前端**：`types/basic.ts`（`CloseBehavior = "exit" | "minimize" | "minimize_to_tray"`，`trayAvailable` 注释更新为真实可用性）；`features/settings/BasicSettingsSection.tsx` 关闭行为三选项 `sm:grid-cols-3`（`exit` / `minimize` / `minimize_to_tray`），第三项 `data-testid="close-option-minimize_to_tray"`、`aria-label="关闭行为：最小化到系统托盘"`，`!trayAvailable` 时禁用并说明回退，已选中但不可用时仍可切换；说明改为真实状态（托盘可用 →「系统托盘已就绪：左键显示主窗口，右键菜单可启停核心 / 系统代理并退出」；不可用 → 最小化到托盘实际按最小化主窗口处理），移除「P3-006 接入后开放」占位。
- **验证**：
  - `cargo check --lib`：0 warning；`cargo test --lib`：**233 passed / 0 failed**（P3-005 时 222，新增 11 项：`models::basic` 枚举、`basic::service` 2 项、`system::tray` 8 项；本机全量 `cargo test --lib` 正常通过）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话 + CDP + 真实 Mihomo v1.19.35 + 真实注册表 + 真实托盘图标 / 原生菜单端到端 **23 / 23 通过**、0 控制台错误、截图 01–03（`E:/WorkBuddy/2026-12-22-16-51-19/p3-006-e2e/results.json`、`run7.out`）：
    - T0 基线：测试数据目录隔离为空、无测试进程、Run 注册表无 `LanBridge` 值、系统代理原值快照（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`）；
    - T1 首次启动：`get_tray_state` `available=true`、tooltip `LanBridge · 核心：已停止 · 系统代理：未接管`、`coreActionEnabled=true` / `proxyActionEnabled=false`、`lastError=null`；`get_basic_settings_state.trayAvailable=true`；设置页出现第三项「最小化到系统托盘」可选并展示托盘就绪说明（`01-basic-tray-options.png`）；
    - T2 真实右键托盘图标弹出原生菜单（Win32 向隐藏 `tray_icon_app` 窗口投递 `WM_USER_TRAYICON (6002)` + `WM_RBUTTONUP` 并用 `MN_GETHMENU` 读取项）：显示主窗口 [enabled]、核心：已停止 [disabled]、启动核心 [enabled]、系统代理：未接管 [disabled]、启用系统代理 [disabled]、最近托盘操作：正常 [disabled]、退出 LanBridge [enabled]；
    - T3 鼠标点击菜单「启动核心」：核心真实启动并就绪（PID 53108），tooltip / 菜单 / 状态更新为「核心：运行中（就绪）」与「停止核心」、系统代理启用可用；
    - T4 点击「启用系统代理」：注册表真实写入 `127.0.0.1:7893`（`ProxyEnable=1`）且状态文件 `applied.proxyServer` 一致，菜单更新为「系统代理：已接管」/「关闭系统代理」；
    - T5 点击「关闭系统代理」：注册表按原始快照恢复（与 `original-proxy.json` 一致）、状态文件删除、菜单回到未接管 / 启用可用；
    - T6 设置页选择「最小化到系统托盘」保存成功（第三项选中、其余未选中）；T7 关闭主窗口：窗口隐藏（`IsWindowVisible=false`）、应用进程（PID 21972）与核心（PID 53108）存活且核心就绪、系统代理仍接管、托盘仍可用（`02-close-minimize-to-tray.png`）；
    - T8 隐藏状态下真实左键单击托盘图标（`TrayIconEvent::Click { Left, Up }`）：窗口恢复可见、非最小化并置前台；T9 菜单「显示主窗口」恢复同理（`03-after-tray-restore.png`）；
    - T10 隐藏 + 系统代理接管中点击菜单「退出 LanBridge」：应用真正退出（不被关闭行为拦截）、核心终止、系统代理恢复原始快照、状态文件删除、无残留；
    - T11 重启（手动启动）：关闭行为持久化 `minimize_to_tray`、第三项选中、窗口正常可见、托盘与菜单就绪且无错误；
    - T12 应用接管期间外部修改 `ProxyServer=127.0.0.1:9`：托盘显示「系统代理：存在冲突」/「系统代理冲突，请到设置页处理」disabled、不覆盖外部值、菜单同步；
    - T13 既有 `forget_system_proxy_management` + 恢复原始注册表后回到未接管 / 启用可用、状态文件清除；
    - T14 真实失败路径：托盘停止核心后由 Node 占用 `127.0.0.1:7890` 再点击托盘「启动核心」→ 失败被捕获：`lastError="内部错误：端口检查未通过，无法启动 Mihomo：端口 7890 已被其他程序占用"`、菜单错误项「上次操作失败：内部错误：端口检查未通过…」disabled、核心保持已停止、不写注册表 / 状态文件；T14b 释放端口后点击「启动核心」成功 → `lastError=null`、菜单恢复「最近托盘操作：正常」；
    - T15 回归：关闭行为 `minimize` 关闭主窗口 → `IsIconic=true`、窗口可见、核心同 PID 仍就绪；T15b 从任务栏恢复窗口；T16 回归：`exit` 关闭（系统代理接管中）→ 应用退出、核心终止、代理恢复、无残留；
    - T17 回归 `--minimized`：窗口最小化到任务栏（`IsIconic=true`）、`launchedViaAutostart=false`、`trayAvailable=true`；T17b 最小化状态下左键托盘恢复窗口（可见、非最小化、前台）；
    - T18 系统关机模拟：关闭行为 `minimize_to_tray` 且窗口隐藏到托盘时，向进程的 `Tauri Window` 与 `Tao Thread Event Target` 两个顶层窗口投递 `WM_ENDSESSION(1)`（`posted=2`）→ 不被关闭拦截、应用进程直接退出（tao 处理 `WM_ENDSESSION` 调用 `process::exit(0)`）、核心随 Job Object 终止、无残留、注册表未被测试外修改；
    - T19 最终核对：无 lanbridge / mihomo 进程、Run 注册表无 `LanBridge` 残留、系统代理与原始快照完全一致、0 控制台错误。
  - 清理与数据恢复：删除测试 `%APPDATA%\com.lanbridge.desktop`（端到端开始前已备份真实用户目录），将 `com.lanbridge.desktop.p3-006-userbak` 恢复为 `com.lanbridge.desktop` 并通过 `diff -rq` 与备份逐文件比对一致；系统代理注册表原值 `127.0.0.1:7897` 与 `original-proxy.json` 核对一致、Run 值无残留；结束后删除 `userdata-backup`、临时启动器 `src-tauri/examples` 与 `target/debug/examples`、`target/debug/{incremental,build/lanbridge}` 及探测脚本。
- **说明 / 限制**：
  - 托盘错误项按设计恒显示（muda `MenuItem` 无 `set_visible`）：无错误时显示禁用的「最近托盘操作：正常」，有错误显示截断后的「上次操作失败：…」；完整错误经 `get_tray_state.lastError` 读取。
  - 托盘菜单在右键触发时才同步 / 显示：1.5 s 同步循环仅在快照变化时更新菜单项与 tooltip；菜单打开期间由系统模态消息循环处理，动作完成后立即刷新。
  - 系统关机 / 注销沿用 tao 0.38 直接 `process::exit(0)` 语义，不执行 `RunEvent::Exit` 清理；依赖既有启动恢复（`SystemProxyManager::startup_recovery`、`tun::service::recover_on_startup` 与 Job Object 守护核心）兜底；未额外 hook WndProc。
  - `--autostart` / `--minimized` 语义保持最小化到任务栏，不自动隐藏到托盘；「开机启动随关闭行为静默进托盘」未实现。
  - 本机真实托盘验证采用 Win32 消息触发（`WM_USER_TRAYICON + WM_RBUTTONUP` + `ForceForeground` 前台化 + `MN_GETHMENU` 读菜单项，鼠标点击菜单项），未依赖 UIA 定位通知区域图标；已记录为验证方式边界。
  - 桌面端验证使用调试构建 `lanbridge.exe`；托盘图标使用打包的 `icons/32x32.png`。
