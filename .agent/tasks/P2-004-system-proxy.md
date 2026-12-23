# P2-004 · Windows 系统代理管理与恢复

| 项 | 内容 |
|---|---|
| 编号 | P2-004 |
| 阶段 | P2 · 基础代理 |
| 状态 | ⬜ 待开始 |
| 依赖 | P2-003（代理可用与节点切换）、P1-003（核心停启） |
| 开始日期 | — |

## 目标

真实管理 Windows 当前用户系统代理（启用 / 关闭 / 状态检查），启用前记录原始设置，在停止核心、正常退出、异常退出后均能安全恢复；检测外部修改时不盲目覆盖；接入仪表盘状态与设置页开关。完成后满足 P2 验收：“通过系统代理访问网络”。

## 范围

- 做：
  - **系统代理模块** `src-tauri/src/system/proxy.rs`（Windows 专用；`#[cfg(windows)]` 真实实现）：
    - 可替换后端 `ProxySettingsBackend`：读写当前用户注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` 的 `ProxyEnable`（DWORD）、`ProxyServer`（SZ）、`ProxyOverride`（SZ）、`AutoConfigURL`（SZ），需区分「值存在 / 不存在」；真实实现 `WindowsRegistryBackend`（`windows-sys` 最小 feature：Registry / WinInet / Foundation；或 `winreg`，实现时二选一并记录决策）+ 写后调用 WinINet `InternetSetOptionW(NULL, INTERNET_OPTION_SETTINGS_CHANGED / INTERNET_OPTION_REFRESH)` 通知系统生效；逻辑测试使用内存 `FakeBackend`，**自动测试不修改真实 `Internet Settings`**。
    - 快照与状态文件 `<app_data>/system_proxy_state.json`（原子写）：`{ version, backup: { proxyEnable?, proxyServer?, proxyOverride?, autoConfigUrl? }, applied: { proxyServer, proxyOverride, disabledAutoConfig, proxyEnable: 1 }, appliedAtMs }`；备份记录原始值及存在性；启用静态代理时若存在 `AutoConfigURL`（PAC），临时清空并记录 `disabledAutoConfig=true`，关闭 / 恢复时写回。
    - 目标地址：`127.0.0.1:<Mihomo mixed 端口>`（优先取运行时 `/configs` 的实际 `mixedPort`，取不到时用当前 `MihomoPorts.mixed`）；`ProxyOverride` 设为 `localhost;127.*;<local>`。
    - **启用** `enable_system_proxy`：要求核心运行且 Controller 就绪（否则返回可读错误，如“请先启动核心”）；无受管状态时先记录快照再写入；重复启用且当前注册表仍等于上次 applied 时幂等；检测到当前值既不等于备份原始值也不等于上次 applied（外部修改）时**拒绝**并返回冲突说明；有 PAC 被接管时在返回状态中给出警告标记。
    - **关闭** `disable_system_proxy`：未受管时幂等返回当前状态；当前注册表等于我们 applied 时按备份精确恢复（写回存在的值、删除原本不存在的值；清空 `ProxyEnable` 时置 0 或恢复原值），通知刷新并删除状态文件；当前值被外部修改时不覆盖，返回冲突状态。
    - **冲突处理**：`forget_system_proxy_management`（放弃接管）只清除状态文件、不修改注册表，用于外部修改后由用户确认放弃恢复。
    - **查询** `get_system_proxy_status` → `SystemProxyStatus { platformSupported, managedByApp, enabled, currentProxyServer?, appliedAddress?, appliedAtMs?, snapshotAtMs?, conflict, hasAutoConfigUrl, coreReady, coreRunning, canEnable, canDisable, message? }`：不返回 `AutoConfigURL` 原文（可能含凭据，仅返回 `hasAutoConfigUrl`）；`currentProxyServer` 为注册表原值（不含凭据；必要时截断），`appliedAddress` 为 `127.0.0.1:<mixed>`。
  - **生命周期恢复**：
    - `stop_mihomo`：在结束核心进程**之前**，若系统代理由本应用启用且当前值仍匹配 applied，先恢复原始设置；冲突时不覆盖（保留用户/其他软件设置），核心仍正常停止，冲突通过后续状态查询展示；恢复逻辑独立于强制终止，不依赖 I-009 的优雅关闭。
    - 应用退出 `RunEvent::Exit`：在 `MihomoProcessManager::shutdown()` 之前执行同样的条件恢复（匹配 applied 才恢复，冲突不覆盖）。
    - 启动恢复（崩溃兜底）：`setup` 时读取状态文件；若存在且注册表仍匹配 applied（上次异常退出未恢复）→ 自动恢复备份原始值、清理状态文件并记录；若已被外部修改 → 放弃接管（清理状态文件、不写注册表）并记录；无状态文件不动作。
  - **命令**（`commands/system.rs` 新文件，注册 `lib.rs`）：`get_system_proxy_status`、`enable_system_proxy`、`disable_system_proxy`、`forget_system_proxy_management`。
  - **前端**：
    - 设置页 `src/features/settings/SettingsPage.tsx`（替换占位）首个真实区块「系统代理」：当前状态徽标（未开启 / 本应用已开启 / 外部开启 / 冲突）、当前系统代理地址、本应用应用地址、核心运行/就绪说明、开 / 关按钮（核心未就绪时禁用并解释原因；pending 文案）、PAC 接管警告、冲突说明与“放弃接管”/“重试”入口、操作失败原因；页面保留“其余设置随后续阶段开放”的明确占位说明（不展示假开关）。
    - 仪表盘：在「核心控制」内或新增小卡片展示系统代理状态与快捷开关（数据来自同一状态查询，轮询约 2–3 s），并在核心未运行 / 冲突时给出说明；满足 4.1“系统代理状态 + 快捷操作”。
    - `types/mihomo.ts` 或 `types/system.ts`、`services/tauri.ts`、`hooks/use-system-proxy.ts`（status 查询 + enable/disable/forget mutation，`onSettled` 刷新状态与核心状态相关 query）。
  - 测试：
    - 状态机（`FakeBackend`，不触碰真实注册表）：首次启用生成完整快照（含原本不存在的键）；重复启用幂等；关闭精确恢复（写回原值、删除新增键、恢复 `AutoConfigURL`）；外部修改后关闭不覆盖并报冲突；`forget` 仅清状态；`stop_mihomo` 前恢复；退出恢复；崩溃恢复（状态文件存在且匹配 → 自动恢复；不匹配 → 放弃接管）；核心未就绪拒绝启用。
    - 真实注册表适配器：仅在临时键 `HKCU\Software\LanBridge\TestProxySettings` 验证四值的读写 / 删除 / 存在性区分并在结束时清理；`InternetSetOption` 通知调用不崩溃。
    - 真实 Mihomo + 真实系统代理端到端（桌面会话；**需用户知情，属于真实系统设置写操作**）：启动核心并确认就绪 → 启用系统代理 → 校验注册表值与 `System.Net.WebRequest.GetSystemWebProxy()` / `GetProxy(uri)` 识别到 `127.0.0.1:<mixed>` → 通过系统代理发出真实 HTTP 请求（验证核心日志 / 连接，确认经核心转发）→ 停止核心后注册表恢复原值、状态文件清除；再测退出应用恢复与强制结束进程后重启恢复。若环境或网络不允许完整直连验证，至少完成注册表 + 系统代理识别校验并如实记录限制。
  - 文档与问题：`issues.md` 记录 I-014（真实系统代理写操作与测试隔离）；更新 `decisions.md`（注册表/DPAPI 依赖选择、冲突策略、PAC 策略）、`architecture.md`，完成 `current-task.md`、`completed.md`。
- 不做：
  - TUN（P3）、WinHTTP / 服务级代理（`netsh winhttp`）、PAC 自动配置生成；
  - 开机启动、系统托盘（P3）；管理员权限提权；
  - 读取 / 修改浏览器或第三方软件的独立代理配置（仅 Windows 当前用户系统代理设置）。

## 实施方案

1. 先做纯逻辑状态机 + `FakeBackend` 测试，再接真实注册表后端，避免在迭代中反复触碰真实 `Internet Settings`。
2. 状态文件读写复用原子写约定（临时文件 + rename）；JSON 序列化用 `serde`，版本号字段便于后续迁移。
3. 与进程管理集成点：`process.rs` 的 `stop()` 在执行 `kill` 前调用恢复回调/注入的 `SystemProxyManager`；`RunEvent::Exit` 回调同样先恢复系统代理再 `shutdown()`；`setup` 钩子启动时执行崩溃恢复检查。需要 `SystemProxyManager` 作为托管状态注入 `lib.rs`（与 `MihomoProcessManager` 同级），或放入 `AppState` 统一持有，避免循环依赖（`ProcessManager` 不反向依赖系统代理模块时由命令层编排，二者选一并在 `decisions.md` 记录）。
4. 依赖：`windows-sys` 最小 feature（`Win32_System_Registry`、`Win32_Networking_WinInet`、`Win32_Foundation`；DPAPI 在 P2-002 已引入 Cryptography 相关 feature，可共用同一 crate 版本）。不引入 shell / PowerShell 执行来读写注册表。
5. 验证顺序：`cargo test --lib`（fake + 临时键）→ 桌面会话启动核心并实际启用 → 检查注册表与系统代理识别 → 执行真实请求 → 停止核心 / 退出 / 强杀重启验证恢复路径；每次操作前人工确认当前真实代理原值（本机环境可能有其他代理软件，如常驻 Clash，验收前需记录并确保测试后恢复原样，不得残留）。

## 验收标准

- [ ] 核心运行且就绪时可真实启用 / 关闭当前用户系统代理，`ProxyEnable`、`ProxyServer`、`ProxyOverride` 按预期写入并恢复；`AutoConfigURL` 被临时接管后能恢复
- [ ] 核心未运行 / 未就绪时拒绝启用并给出明确原因；界面按钮禁用并解释
- [ ] 外部修改检测生效：冲突时不覆盖其他软件设置，界面给出冲突说明与“放弃接管”入口
- [ ] 停止核心、正常退出应用、强制结束进程后重启三种路径均能恢复原始系统代理；不遗留指向已停止端口的代理地址
- [ ] 仪表盘与设置页状态来自真实查询，加载 / 失败 / 冲突 / 未就绪 / pending 状态齐全，无伪造开关
- [ ] 自动测试不修改真实 `Internet Settings`；`cargo check` 0 warning、`cargo test --lib` 通过、`pnpm typecheck` / `pnpm build` 通过；桌面会话端到端验证记录完整（含本机原代理值已恢复的确认）
- [ ] 文档更新

## 测试命令

```bash
cd src-tauri && cargo check && cargo test --lib
cd /d/project/loom_pc && pnpm typecheck && pnpm build
```
