# P3-004 TUN 模式

- 阶段：P3 专业功能（✅ 完成，2026-12-25）
- 依赖：P3-001 ~ P3-003（共享 `override.yaml` 覆写锁与提交链路）、P1-003（进程生命周期）、P1-006（Job Object）、P2-004（系统代理恢复）
- 目标：Wintun 与权限检查、明确授权的最小权限提权启动方式、TUN 配置生成与启停、异常退出 / 网络恢复与故障诊断提示

## 实测依据（2026-12-25，真实 Mihomo v1.19.35 / 本机 Windows 管理员会话）

- **核心能力**：二进制内嵌 `github.com/metacubex/sing-tun/internal/wintun`（含 `wintun.sys` / `wintun.dll` 内存加载 `memmod`，无需系统 `wintun.dll`；本机 `C:\Windows\System32\drivers\wintun.sys` 0.14 已存在，服务 `Wintun` Stopped/Manual）。
- **TUN 配置**：`tun: {enable: true, stack: system, device: LanBridgeProbe, auto-route: true, auto-detect-interface: true, dns-hijack: [any:53, tcp://any:53]}` `mihomo -t` 4 ms 通过；`stack: system/gvisor/mixed`、`mtu: 1400` 均通过。
- **适配器与路由**：启动后创建 `Meta Tunnel` 适配器（别名 = `device`，IP `198.18.0.1/30`），`0.0.0.0/0 → NextHop 198.18.0.2 RouteMetric 0`（约 0.4–1 s 就绪）；`auto-route: false` 不写默认路由；`auto-detect-interface: true` 自动选定物理出接口 `以太网`，TUN 内直连 `www.baidu.com` / `gstatic` 真实 200 / 204，无回环。
- **流量与 DNS**：TUN 运行中 `Resolve-DnsName tun.test` 返回 fake-ip（`198.18.0.x`），核心日志出现 `[DNS] hijack udp:… from 198.18.0.1`；规则 `DOMAIN,tun.test,PROXY` 命中并真实向本地代理桩发出 `CONNECT tun.test:80`（`[TCP] dial PROXY (match Domain/tun.test)`）。
- **恢复**：正常 `kill` 与 `taskkill /F /T` 后默认路由恢复 `9|192.168.1.1`、适配器消失、直连恢复；`RunEvent` / Job Object 之外还需保证提权 helper 在主 UI 退出时终止核心。
- **Controller 白名单**：`GET /configs` 返回 `tun.enable` 等字段；`PATCH /configs` 可热启停 TUN（探测用 `204`，启用后适配器/路由出现、禁用后消失）；本任务不依赖 PATCH，采用写配置 + 重启核心以回收管理员权限。
- **非管理员失败表现**：受限令牌（`runas /trustlevel:0x20000`）启动 TUN 核心时核心不退出，仅日志出现 `level=error msg="Start TUN listening error: configure tun interface: Access is denied."`，无适配器/路由；因此必须做提权启动，并检测日志 / 适配器就绪双条件，不能以核心存活冒充 TUN 成功。

## 范围与实施方案

- **系统层（`system/elevation.rs`、`system/tun.rs`）**：
  - 当前进程是否管理员（TokenElevation）；`ShellExecuteExW("runas")` 启动自身 helper 作为唯一提权组件（UI 保持普通权限），取消授权（ERROR_CANCELLED）返回明确错误。
  - Windows 系统状态探测：按别名 `LanBridge` / 描述 `Meta Tunnel` 查询适配器、IPv4 默认路由是否指向该适配器、残留检测；Wintun 驱动文件（`System32\drivers\wintun.sys`）检查与说明。
- **提权核心宿主（`mihomo/elevated.rs`、`mihomo/process.rs`）**：
  - `lanbridge.exe --lanbridge-tun-helper <spec>` 提权 helper：固定以应用解析到的 Mihomo 二进制启动核心（`-d/-f` 参数来自 spec），输出追加 `mihomo/logs/core.log`，Job Object KILL_ON_JOB_CLOSE 守护；写状态文件（starting / running / failed / stopped + corePid / exitCode / message），监听命名停止事件与 UI 进程退出（UI 崩溃时自动终止核心、移除适配器并恢复路由）。
  - `MihomoProcessManager` 支持 `Direct` 与 `Elevated` 两种后端：`start_elevated` 创建停止事件、写 spec、`runas` 启动 helper 并等待运行状态；`stop` / `shutdown` 置位停止事件并等待状态；状态、退出记录、日志查询（读 `core.log` 尾部）保持统一。
  - `start_mihomo` 命令在运行配置启用 TUN 时自动走提权启动；普通模式仍直接隐藏窗口启动，不弹授权。
- **TUN 服务（`tun/`）**：
  - 配置物化到 `custom/override.yaml` 的 `tun` 段（固定 `enable / stack: system / device: LanBridge / auto-route / auto-detect-interface / dns-hijack[any:53, tcp://any:53]`），保留其它顶层键；启用 / 关闭与规则 / DNS 共用 `override_lock`，合成候选经真实 `mihomo -t` 后才写入覆写并备份替换 `config.yaml`，失败回滚。
  - `enable_tun`：前置检查 → 写配置 → 停止现有核心 → 提权启动 → 轮询就绪（核心存活 + 无 `Start TUN listening error` + 适配器出现 + 默认路由指向 TUN + Controller `/configs` 中 `tun.enable=true`）；任一步失败回滚配置与运行配置、停止提权核心、必要时恢复普通核心，并返回含修复指引的错误。
  - `disable_tun`：移除 `tun` 段并校验替换 → 停止提权核心 → 若原本在运行则重启普通核心（回收管理员权限）→ 校验适配器与路由恢复；残留时返回指引。
  - `get_tun_state`：配置启停、核心运行 / 是否提权、适配器与路由、残留、权限（当前是否管理员 / 是否需授权）、Wintun 检查、恢复提示。
  - 生命周期：启动时清理上次异常退出遗留的 `override.yaml` `tun` 段并给出恢复提示；正常退出清理 `tun` 段；`stop_mihomo` 停止核心前同步清理 TUN 配置。
- **前端**：`types/tun.ts`、`services/tauri.ts` 3 个函数、`hooks/use-tun.ts`、设置页 `TunSettingsSection.tsx`（状态与检查项、启用前明确确认面板、启停按钮、失败 / 恢复指引、权限 / Wintun 提示），更新 `SettingsPage.tsx` 与 `nav-items.ts`。
- **非目标**：不实现托盘 / 开机启动 / 链式代理；不提供 stack / mtu / 自定义设备名表单；不做服务模式常驻后台；不修改系统 DNS 服务器或注册表代理。

## 验收标准

- 设置页可启用 / 关闭 TUN：启用请求管理员授权后真实创建 `LanBridge`（`Meta Tunnel`）适配器、默认路由指向 `198.18.0.2`，Controller `/configs.tun.enable=true`，经 TUN 的真实域名 / 规则流量命中（本地代理桩收到 `CONNECT`），关闭后适配器消失、默认路由恢复原值、核心以普通权限重启。
- 权限检查：普通权限下说明需要授权；取消 / 失败返回可读错误；核心仍以最小权限运行（仅 TUN 核心提权，UI 非管理员）。
- 错误路径：配置校验失败 / TUN 启动失败时旧配置保留、无残留适配器 / 路由 / 提权核心，并返回恢复指引。
- 异常退出：TUN 运行中强杀主 UI，helper 检测到 UI 退出自动终止核心，默认路由与适配器恢复；重新启动应用清理遗留 `tun` 配置并展示恢复提示。正常退出同样恢复网络与清理配置。
- 测试：`cargo check --lib` 0 warning；`cargo test --lib` 全量通过（新增 TUN 校验 / 配置 / 提权结构 / 状态映射单测）；`pnpm typecheck`、`pnpm build`；桌面端真实端到端脚本覆盖启用 / 流量 / 关闭 / 异常退出恢复 / 残留检查。

## 实际结果（2026-12-25）

- **系统层**：`system/elevation.rs`（`is_elevated()` 查 `TokenElevation`；`launch_elevated()` 用 `ShellExecuteExW("runas")` + `SEE_MASK_NOCLOSEPROCESS`，取消授权映射 `Cancelled`，非 Windows 返回 `Unsupported`）；`system/tun.rs`（`GetAdaptersAddresses` + `GetIpForwardTable2` 探测适配器与 IPv4 默认路由；`inspect_wintun()` 检查 `System32\drivers\wintun.sys`）。
- **实测修正（Wintun 幽灵设备）**：首版探测把本机历史 Probe 遗留的 `SWD\WINTUN` 非 Present 设备（`GetAdaptersAddresses` 仍返回 `friendly=LanBridgeProbe / desc=Meta Tunnel / up=false / ifIndex=26`）误判为残留适配器，导致 `get_tun_state` 报残留且启用被拒。改为**仅匹配 `OperStatus == Up` 的适配器**（别名 `LanBridge` 优先、描述 `Meta Tunnel` 次选），并在 `system::tun::tests` 增加 2 项纯函数单测（忽略非 Up 幽灵、Up 适配器别名优先 / 描述次选）。
- **提权 helper 与进程管理**：`mihomo/elevated.rs`（`--lanbridge-tun-helper <spec>` 入口在 `lib.rs::run` 创建 Tauri 应用前处理；spec / 状态文件位于 `mihomo/logs/tun-helper-spec.json` / `tun-helper-status.json`（`starting/running/failed/stopped + corePid/exitCode/message`）；helper 校验工作目录规范化为 `%APPDATA%\com.lanbridge.desktop\mihomo`，固定以 `binary::inspect_core()` 校验通过的 Mihomo 启动（`-d/-f`），stdout/stderr 追加 `logs/core.log`，Job Object `KILL_ON_JOB_CLOSE` 守护；每 150 ms 检查 UI 进程句柄 / 命名停止事件 / 核心退出，UI 崩溃或强杀时自动终止核心并写 `stopped`；`ElevatedSession::stop_and_wait` 供管理器等待终态；`read_log_report` 尾部读取并脱敏 `core.log`）；`mihomo/process.rs` 重写为 `Backend::Direct | Backend::Elevated`：`start` 维持普通隐藏启动，新增 `start_elevated`（要求运行配置启用 TUN）、`is_elevated_backend()`，`stop` / `shutdown` 对 Elevated 置位停止事件并等待终态（8 s / 3 s），`status` / `poll_exit` / `logs` 统一；`mihomo/config.rs` 新增 `yaml_tun_enabled` / `runtime_tun_enabled`；`start_mihomo` 在运行配置启用 TUN 时自动走 `start_elevated`。
- **TUN 服务与命令**：`tun/validate.rs`（固定段 `enable / stack: system / device: LanBridge / auto-route / auto-detect-interface / dns-hijack [any:53, tcp://any:53]`；读改写仅替换 / 移除 `tun` 段并保留其它顶层键，空映射删除文件）；`tun/service.rs`（与规则 / DNS 共用 `profiles::service::override_lock()`；`get_tun_state` 返回 `TunState`；`enable_tun`：前置校验 → 合成候选 → 真实 `mihomo -t` → 写覆写并安装 → 停旧核心 → `start_elevated` → `wait_tun_ready`（核心存活 + 最近日志无 `Start TUN listening error` + 适配器 Up + 默认路由指向 TUN，20 s）；任一步失败 `rollback_after_failed_start` 恢复旧覆写 / 旧运行配置并尽力重启旧核心（普通直连重试 3 次，旧配置启用 TUN 时提权重启），等待失败附修复指引；`disable_tun`：移除 `tun` 并校验安装 → 停止提权核心 → 原本在运行时重启普通核心（回收管理员权限）→ 5 s 内轮询适配器 / 路由消失（超时合并 warning）；`clear_tun_config_on_core_stop`（`stop_mihomo` 停止前调用）、`clear_tun_on_exit`（`RunEvent::Exit` 静默移除覆写 `tun` 段）、`recover_on_startup`（启动清理遗留 `tun` 段并生成恢复提示，`reconcile_startup_config` 在运行配置仍含 TUN 时继续合成以移除 `config.yaml` 残留）、`detect_tun_startup_error`（区分 `Access is denied` / 同名适配器冲突 / 通用错误）、`TunNoticeState`）；`commands/tun.rs` 3 个 **async** 命令（避免启用等待期间阻塞 Tauri 主线程 / UI）；`models/tun.rs`（`WintunStatus` / `TunState`，camelCase，不含 Secret / 配置原文）；`AppError::Tun`（「TUN 错误：…」）；`Cargo.toml` `windows-sys` 增加 `Win32_UI_Shell`、`Win32_NetworkManagement_IpHelper`、`Win32_NetworkManagement_Ndis`、`Win32_Networking_WinSock`、`Win32_UI_WindowsAndMessaging` 等 features。
- **前端**：`types/tun.ts`、`services/tauri.ts` 3 函数、`hooks/use-tun.ts`（3 s 轮询；启停 mutation `onSuccess` 写回返回状态，`onSettled` invalidate TUN / 核心状态 / 运行状态 / 日志 / 系统代理）、`features/settings/TunSettingsSection.tsx`（徽标与摘要、可关闭恢复提示横幅、启用前明确确认面板、启用 / 关闭按钮与禁用规则、操作错误与刷新、残留告警、8 项状态详情（TUN 状态 / 核心进程 / 适配器 / 默认路由 / 权限与授权 / Wintun 驱动 / 固定参数 / 更新时间）、Wintun 与权限说明）、`SettingsPage.tsx` 接入并更新页头徽标 / 说明与「其余设置」列表、`nav-items.ts` 描述更新。
- **验证**：
  - `cargo check --lib`：0 warning；`cargo test --lib`：**190 passed / 0 failed**（新增 17 项：`models::tun` 1、`system::tun` 2、`mihomo::elevated` 5、`mihomo::config` 1、`tun::validate` 5、`tun::service` 6，含真实 `mihomo -t` 校验固定 TUN 段；全量运行期间再次偶发既有 I-019 回环桩失败，复跑最终 190 passed）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话 + CDP 真实 Mihomo v1.19.35 + 真实 Wintun 端到端 **37 / 37 通过**、0 控制台错误、截图 01–06（`E:/WorkBuddy/2026-12-22-16-51-19/p3-004-e2e/results.json`、`e2e.mjs`、`stubs.mjs`、`stubs.log`）：初始状态 / 固定参数 / Wintun 已检测 → 确认面板与取消无副作用 → 确认授权后真实创建 `LanBridge`（Meta Tunnel、Up、198.18.0.1/30）+ 默认路由 `0.0.0.0/0 → 198.18.0.2 metric 0`，helper 独立进程托管核心（核心父进程 = helper、状态文件 running / corePid 一致）→ `override.yaml` / `config.yaml` 固定 `tun` 段且 `mihomo -t` 通过 → Controller `/configs` 报 `tun.enable=true`（`stack: "System"`）→ IPC 读取 `logs/core.log` 含 `Tun adapter listening at: LanBridge` → `Resolve-DnsName tun.test = 198.18.0.12` → `curl --noproxy http://tun.test/` 204 且本地代理桩收到 `CONNECT tun.test:80` → 关闭后适配器 / 路由 / helper 消失、配置清理、核心新 PID 普通权限重启（helper 状态 stopped）、本地代理仍可用 → 模拟 7890 端口占用使提权核心启动失败：可读错误含「端口 7890 已被其他程序占用…已恢复原运行配置，核心保持未运行状态」、`override.yaml` / `config.yaml` 精确回滚、无残留 → 强杀 UI 后 helper 自动终止核心、适配器 / 路由恢复（≤15 s）、遗留 `tun` 配置保留 → 重启应用自动清理 `override.yaml` / `config.yaml` 的 `tun` 并展示「已从异常退出中恢复」横幅（可关闭，3 s 轮询不重复弹出），启动核心为普通权限直连 → `stop_mihomo` 运行中先移除 TUN 配置再停提权核心，重启核心普通直连 → TUN 生效中正常关闭窗口：退出清理 `override.yaml` 的 `tun`、停止提权核心、网络恢复；重启后 reconcile 清理 `config.yaml` 残留 `tun` 且无恢复提示 → 全程系统代理注册表保持原始 `127.0.0.1:7897` / 无 PAC / 无接管状态文件，无残留进程 / 适配器 / 路由。
- **说明 / 限制**：
  - 本机桌面会话本身为管理员令牌（`uiElevated=true`，内置 Administrator 登录环境），因此「UI 普通权限」分支在本机无法真实端到端复现；`get_tun_state.uiElevated` 与 UI 文案（「界面进程已具备管理员权限」/「界面保持普通权限 · 启用时请求 UAC 授权」）按真实令牌判定，普通用户会话下 UI 保持原权限、仅 helper 以 `runas` 提权；UAC 取消 / 被拒分支由 `ElevationError::Cancelled` + 单测覆盖，本机 `ConsentPromptBehaviorAdmin=0` 无交互弹窗（登记 I-022）。
  - 正常退出时 `clear_tun_on_exit` 仅在退出阶段静默移除 `override.yaml` 的 `tun` 段（不执行 `mihomo -t`，避免阻塞退出）；`config.yaml` 中的 `tun` 残留由下次启动 `reconcile_startup_config` 移除（E2E H2 已验证）。
  - 测试后已停止 Vite / 测试桩、删除临时启动器 `src-tauri/examples/launch_debug.rs`（及空目录）、删除测试数据目录 `%APPDATA%\com.lanbridge.desktop` 与探查目录 `p3-004-probe`；无残留进程 / 适配器 / 路由，系统代理原值核对一致。本机 PnP 仍保留若干 `Not Present` 的 Wintun 幽灵设备（名称 `LanBridgeProbe` / `LanBridge`，非 Up，已被快照过滤，不影响网络）。
