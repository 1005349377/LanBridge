# FIX-001 · 修复 I-027 / I-025 / I-023

- **阶段**：P4 收尾穿插的低优先级缺陷修复（不改变阶段路线）
- **状态**：✅ 完成（2026-12-27）
- **关联问题**：`I-027`（侧边栏阶段标签滞后）、`I-025`（诊断导出最近核心日志续行）、`I-023`（开机启动未检测任务管理器「启动应用」禁用状态）

## 1. 目标

1. **I-027**：侧边栏底部阶段标签不再写死「P2 · 基础代理」，改为由应用信息 `AppInfo.phase` 驱动；Rust `AppInfo::current().phase` 更新为当前阶段「P4 · 特色功能」。
2. **I-025**：诊断导出 `[最近核心日志]` 每条日志严格占一行：输出前把消息内的 `\r` / `\n` / `\t` 折叠为空格；每条行保持 `- <UTC>（Unix 毫秒：N）[stdout|stderr] …` 前缀。
3. **I-023**：读取 `HKCU\...\Explorer\StartupApproved\Run` 的 `LanBridge` 二进制值（12 字节，首字节奇数 = 被任务管理器「启动应用」禁用），在 `AutostartStatus.startupApprovedDisabled`、设置页徽标 / 警告、诊断导出中体现；`set_autostart_enabled(true)`（启用 / 修复 / 重新启用）在检测到禁用时写回启用状态（首字节 `0x02` + 11 个 0）并回读校验；设置页在 Run 值一致但被禁用时提供「重新启用开机启动」按钮。

## 2. 实施方案

- **Rust**
  - `models/app_info.rs`：`phase` 改为 `"P4 · 特色功能"`。
  - `models/basic.rs`：`AutostartStatus` 新增 `startup_approved_disabled: bool`（camelCase `startupApprovedDisabled`）；更新模型测试。
  - `system/autostart.rs`：
    - 新增 `STARTUP_APPROVED_SUBKEY` / `STARTUP_APPROVED_DISPLAY_PATH`、`STARTUP_APPROVED_ENABLED_VALUE`、`startup_approved_is_disabled(&[u8]) -> bool`（首字节奇数即禁用）；
    - `AutostartBackend` 增加带默认实现 `read_approved_state` / `write_approved_state`（默认无记录 / 成功，不破坏已有测试桩）；
    - `status()` 读取 StartupApproved 状态（读取失败并入 `error`），`stale` 判定不变；
    - `set_enabled(true)` 在写入 / 确认 Run 值后，若 StartupApproved 为禁用则写回启用值并回读校验（写 / 校验失败返回可读错误）；`set_enabled(false)` 行为不变（仅删 Run 值）；
    - `WindowsRunBackend` 新增 `approved_subkey` 与真实注册表二进制读写（`REG_BINARY`）；临时键测试扩展覆盖缺失 / 禁用 / 重新启用。
  - `basic/service.rs::get_state`：`enabled && !stale && startup_approved_disabled` 时追加提示消息。
  - `maintenance/diagnostics.rs`：`[基础设置与托盘]` 开机启动行增加「已被启动应用禁用=」；`[最近核心日志]` 渲染前折叠 `\r` / `\n` / `\t` 为空格；更新 / 新增单测。
- **前端**
  - `types/basic.ts`：`AutostartStatus` 增加 `startupApprovedDisabled: boolean`。
  - `features/settings/BasicSettingsSection.tsx`：`summarizeAutostart` 增加「已被启动应用禁用」（warning）；新增警告块 `autostart-startup-approved-warning` 与「重新启用开机启动」按钮 `autostart-reenable`（`enabled && matchesCurrent && startupApprovedDisabled` 时显示）；徽标 variant / 底部说明同步。
  - `components/layout/Sidebar.tsx`：改为 `useAppInfo()` 驱动阶段标签（兜底常量与 Rust 一致）：「阶段 P4 · 特色功能」，折叠时显示阶段代码 `P4`。
- **文档**：关闭 `I-027`、`I-025`、`I-023`；`completed.md` / `current-task.md` / 架构说明同步。

## 3. 验收标准

- [x] 侧边栏底部（展开 / 折叠）与仪表盘「当前阶段」均显示 `P4 · 特色功能`，不再出现「阶段 P2 · 基础代理」；`grep` 确认源码无残留硬编码。
- [x] 诊断导出中每条最近核心日志恰好一行且前缀完整；含 `\r` / `\n` / `\t` 的日志消息折叠为单个空格；新增单测覆盖。
- [x] StartupApproved 首字节偶数（`0x02` / `0x06`）或缺失 → 未禁用；奇数（`0x03` / `0x07`）→ `startupApprovedDisabled=true` 并在设置页警告、诊断导出体现。
- [x] `set_autostart_enabled(true)` 在 Run 值一致但被禁用时也写回启用值并校验；写入失败返回可读错误；真实注册表临时键单测覆盖。
- [x] `cargo check --lib` 0 warning；`cargo test --lib` 全部通过；`pnpm typecheck` / `pnpm build` 通过；桌面端真实核对（阶段标签、诊断导出、StartupApproved 读写与 UI 提示）通过；真实用户基线恢复无残留；提交并推送 `origin/main`。

## 4. 实际结果

- **I-027 阶段标签**：`models/app_info.rs::AppInfo::current().phase` 改为 `"P4 · 特色功能"`；`Sidebar.tsx` 改为 `useAppInfo()` 驱动（兜底常量 `P4 · 特色功能`），展开显示 `阶段 {phase}`（`data-testid="sidebar-phase-label"`），折叠显示阶段代码 `P4`；仪表盘「当前阶段」随 `AppInfo` 同步更新。
- **I-025 诊断日志单行**：`maintenance/diagnostics.rs` 新增 `single_line_log_message`（`\r\n` → 单空格，`\r` / `\n` / `\t` → 空格），`[最近核心日志]` 渲染每条日志前折叠；新增单测 `render_keeps_each_recent_log_entry_on_one_line`（含 `\r\n` / `\t` / `\n` / `\r` 消息，断言日志区仅 2 行、前缀完整、不拼接）。
- **I-023 StartupApproved**：
  - `models/basic.rs::AutostartStatus` 新增 `startup_approved_disabled`（camelCase）；`system/autostart.rs` 新增 `STARTUP_APPROVED_SUBKEY` / `STARTUP_APPROVED_ENABLED_VALUE`（12 字节，首字节 `0x02`）/ `startup_approved_is_disabled`（首字节奇数即禁用）；`AutostartBackend` 增加默认实现 `read_approved_state` / `write_approved_state`；`WindowsRunBackend` 增加 `approved_subkey` 与 `REG_BINARY` 真实读写；`status()` 读取状态并在读取失败时并入 `error`；`set_enabled(true)` 发现被禁用时写回启用值并回读校验（写入 / 校验失败返回可读错误并保留失败状态），`set_enabled(false)` 仍仅删 Run 值。
  - `basic/service.rs::get_state` 在启用且未 stale、但被启动应用禁用时追加可读提示；`maintenance/diagnostics.rs` 开机启动行新增「已被启动应用禁用=」。
  - `types/basic.ts` 新增字段；`BasicSettingsSection.tsx` 徽标 / 摘要支持「已被启动应用禁用」，新增警告块 `autostart-startup-approved-warning` 与「重新启用开机启动」按钮 `autostart-reenable`（`enabled && matchesCurrent && startupApprovedDisabled` 时显示）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **326 passed / 0 failed**（新增 6 项：`system::autostart` 3 + 扩展临时注册表往返、`basic::service` 1、`maintenance::diagnostics` 2；全量中 `mihomo::proxies` 2 项与 `proxies` 既有回环桩偶发失败一次，复跑通过，I-019）；`pnpm typecheck` / `pnpm build` 通过；桌面端真实 CDP 端到端 **13 / 13 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/fix-001-e2e/`，`results.json`、`e2e.log`、截图 01–03）：
  - 基线 Run 10 项且无 `LanBridge`、`StartupApproved\Run` 无 `LanBridge`；
  - 侧边栏 / AppInfo 均为 `P4 · 特色功能`，无 P2/P1 旧文案；折叠显示 `P4`，展开恢复；
  - 诊断导出含 `已被启动应用禁用=否`，无核心日志时显示占位（含日志时单测覆盖单行前缀）；
  - `set_autostart_enabled(true)` 写入 `"<target/debug/lanbridge.exe>" --autostart` 且未写 StartupApproved；PowerShell 将 `StartupApproved\Run\LanBridge` 置为 12 字节 `[3,0,…]` 后：IPC `startupApprovedDisabled=true` + 提示、诊断导出 `已被启动应用禁用=是`、设置页警告 / 徽标「已被启动应用禁用」/「重新启用开机启动」按钮全部出现；
  - 点击「重新启用开机启动」：写回 `[2,0,…]`（12 字节、偶数首字节）、警告与按钮消失、徽标恢复「已启用」、`message=null`；
  - 关闭开机启动移除 Run 值（StartupApproved 未动，仍 `[2,0,…]`），清理测试 StartupApproved 值后回到基线；刷新设置页徽标「未启用」。
- **清理与恢复**：真实用户 AppData 备份后测试、结束后原样恢复并逐文件 SHA-256 比对一致（16 / 16，ALL_MATCH），备份副本已删除；Run 10 项与 `original-run.json` 一致（无 `LanBridge`）、`StartupApproved\Run` 0 值、系统代理 `127.0.0.1:7897` 未变；临时启动器 `src-tauri/examples/`、`target/debug/examples` 已删除；应用 / Vite 已停止，无 `lanbridge` / 测试 `mihomo` 进程、1420 / 9222 端口空闲。
- **说明**：本轮端到端未启动核心（诊断导出无核心日志，显示占位）；日志单行化由单测覆盖渲染边界。
