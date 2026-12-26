# 架构说明 — LanBridge

> 当前文档描述 P4-003 DNS 诊断完成时的真实代码结构（2026-12-27）；后续任务随实现更新。

## 1. 三层架构

```text
┌─────────────────────────────────────────────────────────┐
│ React 前端层 (src/)                                      │
│  UI / 交互 / 状态；只通过 services/tauri.ts 调用命令       │
└───────────────────────┬─────────────────────────────────┘
                        │ Tauri IPC（白名单命令）
┌───────────────────────▼─────────────────────────────────┐
│ Rust 桌面服务层 (src-tauri/src/)                          │
│  commands（白名单）→ 业务模块（mihomo/system/chain/...）    │
│  统一负责：Mihomo 生命周期、配置生成、Controller API、      │
│  系统代理、TUN、SQLite、安全与日志                         │
└───────────────────────┬─────────────────────────────────┘
                        │ Sidecar 进程 + 127.0.0.1 API（P1+）
┌───────────────────────▼─────────────────────────────────┐
│ Mihomo 核心层（P1 接入）                                   │
└─────────────────────────────────────────────────────────┘
```

## 2. 前端结构（P4-003 实际）

| 路径 | 职责 |
|---|---|
| `src/main.tsx` | 挂载 React 根节点，引入全局样式 |
| `src/app/App.tsx` | 应用根组件：同步主题 + 挂载 Provider 与 Router |
| `src/app/providers.tsx` | TanStack Query `QueryClient`（retry=false, refetchOnWindowFocus=false, staleTime=10s） |
| `src/app/router.tsx` | `createHashRouter`：`/` → AppShell，子路由 8 个模块 + 404 |
| `src/app/NotFoundPage.tsx` | 404 占位 |
| `src/components/ui/` | shadcn/ui 生成组件：button/badge/card/separator/skeleton/input/scroll-area/tooltip |
| `src/components/layout/AppShell.tsx` | 主窗口骨架：Sidebar + TopBar + `<Outlet/>` 主内容区 |
| `src/components/layout/Sidebar.tsx` | 左侧导航：品牌区、分组导航（代理工作台 / 系统）、阶段标识；支持折叠 |
| `src/components/layout/TopBar.tsx` | 顶部状态栏：侧边栏开关、当前页标题、后端连接状态、主题切换 |
| `src/components/layout/nav-items.ts` | 导航配置（路径、标题、图标、计划阶段）——单一数据源 |
| `src/components/common/PageHeader.tsx` | 页头（标题/描述/徽标/操作区） |
| `src/components/common/ModulePlaceholder.tsx` | 未实现模块占位：仅展示计划能力，声明无演示数据 |
| `src/features/dashboard/DashboardPage.tsx` | 仪表盘：接入真实后端信息、核心二进制检测、核心控制、最近核心日志与系统代理状态卡片、当前出口 IP 卡片（`ExitIpCard` 位于系统代理与路线卡之间）；副标题 / 路线卡说明同步 |
| `src/features/dashboard/CoreControlCard.tsx` | 核心启停：启动/停止按钮、运行状态横幅、PID/运行时长/Controller 可达/版本一致/配置摘要、上次退出记录（手动停止/异常） |
| `src/features/dashboard/RecentLogsCard.tsx` | 最近 12 条真实核心日志、落盘错误提示、日志文件路径与大小、跳转日志页 |
| `src/features/dashboard/SystemProxyCard.tsx` | 系统代理概览卡片：状态徽标（外部开启 / 本应用已开启 / 接管冲突 / 未开启）、当前系统代理、本应用地址、PAC 接管中徽标、快捷启用 / 关闭（不可用时禁用并说明原因）、冲突提示并引导前往设置页（不提供覆盖按钮），与设置页共用 `get_system_proxy_status` 查询 |
| `src/features/dashboard/ExitIpCard.tsx` | 当前出口 IP 卡片（P4-002）：`useExitIp` 加载骨架（`aria-busy`）/ 错误面板（`getErrorMessage` + 重新检测）/ 结果（`exit-ip-value` IP 或「未检测到」、`exit-ip-source` 徽标「经核心当前出口」或「直连检测（未经核心）」、检测时间、`<dl>` 检测端点与耗时、`exit-ip-message` 说明）、页头 `exit-ip-refresh` 手动重新检测（进行中禁用并旋转图标）；`lg:col-span-3` |
| `src/features/logs/LogsPage.tsx` | 核心日志页：最近 500 条、2s 自动刷新开关、关键词过滤、落盘路径/大小、加载/失败/空/无匹配状态 |
| `src/features/profiles/ProfilesPage.tsx` | 配置页：本地 YAML / 远程订阅导入卡片（文件读取、5 MB 前端预检、自动更新档位）、配置列表（骨架/错误重试/空态；启用/停用/立即更新/重命名/删除二次确认；来源/启用/自动更新徽标、脱敏地址、缺凭据与 `lastError` 提示）、运行配置备份（时间/大小/恢复二次确认）、页面级 success/warning `notice`（`restartRequired` 提示重启核心）与 `ErrorBanner` |
| `src/features/settings/SettingsPage.tsx` | 设置页：`PageHeader`「P2 · 系统代理 / P3 · 基础设置 / DNS / TUN / 数据维护与恢复重置 / P4 · DNS 诊断」+ `BasicSettingsSection` 基础设置区块（P3-005：当前用户 Run 开机启动、关闭行为、启动参数）+ 真实「系统代理」区块（状态徽标、当前系统代理 / 本应用应用地址 / 原始设置快照 / 核心状态、启用 / 关闭按钮按 `canEnable` / `canDisable` 禁用并解释、PAC 临时清空警告、冲突 `role=alert` 面板含「放弃接管」/「重试」、操作失败 `role=alert`、非冲突 message 横幅）+ `DnsSettingsSection` 网络设置区块 + `DnsDiagnosisSection` DNS 诊断区块（P4-003）+ `TunSettingsSection` TUN 模式区块 + `DataMaintenanceSection` 数据与维护区块（P3-007-A/B；Basic → SystemProxy → Dns → DnsDiagnosis → Tun → DataMaintenance）+「其余设置（未开放）」占位卡片（仅「代理与核心设置」），不展示假开关 |
| `src/features/settings/BasicSettingsSection.tsx` | 基础设置区块（P3-005 / P3-006）：开机启动状态徽标与摘要（未启用 / 已启用 / 需修复 / 读取失败 / 当前平台不支持）、注册表位置 / 值名称 / 当前程序路径 / 期望启动命令 / 注册表当前值、启用 / 修复 / 关闭按钮（进行中状态与禁用规则）、stale 提示与读取失败错误、关闭行为三个可点选项卡（`close-option-exit` / `close-option-minimize` / `close-option-minimize_to_tray`，`aria-pressed`，第三项「最小化到系统托盘」托盘不可用时禁用并说明回退）、本次启动信息（启动方式 / 启动时最小化 / 识别参数）、支持的启动参数表、真实托盘状态说明（可用 → 左键显示主窗口 / 右键菜单启停核心与系统代理并退出；不可用 → 最小化到托盘按最小化主窗口处理）、操作错误与刷新；`data-testid`：`basic-settings-section`、`basic-status-badge`、`autostart-block`、`close-behavior-block`、`launch-info-block`、`basic-action-error`；全部操作带 `aria-label` |
| `src/features/settings/DnsSettingsSection.tsx` | DNS 与 Fake-IP 设置区块（P3-002）：来源徽标（DNS 覆写生效 / 跟随订阅 DNS / 内核默认 DNS）、启用覆写开关意向与取消勾选说明、DNS 模式 / 监听地址 / Fake-IP 网段 / IPv6、默认 DNS / Nameserver / Fallback / Fake-IP 过滤文本域（每行一个）、Nameserver 策略动态行（域名 + 服务器 + 添加 / 删除）、保存 / 关闭覆写、成功 / 失败提示、需重启横幅与「重启核心」、说明；`aria-label` 覆盖全部字段与操作；未编辑时跟随后端状态、编辑中不覆盖 |
| `src/features/proxies/ProxiesPage.tsx` | 代理页：真实代理组卡片（类型徽标、可手动切换 / 由核心自动选择、当前选择；Selector 成员点击切换与切换中状态；非 Selector 只读）、节点列表（搜索名称 / 服务器、协议筛选、按延迟排序、单测 / 批量测速、延迟语义分档与未测试状态、失败原因）、未运行 / 未就绪 / 骨架 / 失败重试 / 空配置引导状态与底部说明 |
| `src/features/rules/RulesPage.tsx` | 规则页（P3-001 / P3-003）：状态概览（启用配置、用户规则数 / 启用数含进程规则、订阅规则数、最终兜底策略、未配置 `MATCH` 警告、需重启横幅与「重启核心」按钮）、`ProcessRulesSection` 进程分流区块、新增 / 编辑规则表单（7 类手动规则、匹配内容、策略 datalist `rule-policy-options`、`no-resolve`、保存后启用）、用户规则列表（复选框启停、上移 / 下移、编辑、删除二次确认、规则语法；`MATCH` 恒在末尾）、最终兜底策略卡片、导入（粘贴 / 选择文件，逐行校验含行号）与导出（仅启用规则按生效顺序，复制 / 下载 .yaml）、订阅规则只读列表、校验配置按钮、加载骨架 / 错误 / 空状态与 success / warning 提示 |
| `src/features/settings/DataMaintenanceSection.tsx` | 数据与维护区块（P3-007-A/B）：应用数据目录只读展示 + 复制路径；配置备份与版本（当前摘要 + `override.yaml` 存在 / 原文缺失徽标、含明文节点信息与「不含订阅 URL 与凭据密文」警示、保留 10 份 / 单包 32 MiB 说明、「创建配置备份」、导出结果面板 + 「下载备份文件」（`Blob` + `<a download>`）、版本列表倒序（时间 / 大小 / 摘要徽标 / 恢复（选中并高亮，`restore-config-backup-<fileName>`）/ 导出 / 二次确认删除）、空状态）；**配置恢复区块**（`restore-block`）：恢复方式单选（`restore-mode-replace` 整体替换 / `restore-mode-merge` 合并 + 语义与风险说明）、来源（本地版本选中或备份文件 `restore-file-input` + `choose-restore-file`，读取前校验 32 MiB / 空内容，`restore-file-selected` 显示文件名与大小 + `remove-restore-file`，`restore-file-error`）、确认面板（`restore-confirm-panel`：来源 / 方式 / 自动快照 / 凭据不可恢复 / 不自动重启 / 替换删除范围四条警告，`confirm-restore-config` / `cancel-restore-config`）、失败 `restore-config-error`、结果面板（`restore-result-panel`：来源 / 摘要 / 快照 / 运行配置是否更新 / 警告列表；`restartRequired` 时 `restore-restart-hint` 与 `restart-core-after-restore`（执行停止 + 启动核心）；运行配置未变时 `restore-runtime-hint`；重启成功 `restore-restarted-hint`；`close-restore-result`）；**重置区块**（`reset-block`，危险区样式）：`open-reset-config` → `reset-config-confirm-panel`（`confirm-reset-config` / `cancel-reset-config`），`open-reset-all` → `reset-all-confirm-panel`（需勾选 `reset-all-ack` 才启用 `confirm-reset-all-data`，说明不创建快照不可恢复 / `cancel-reset-all-data`），失败 `reset-error`，结果面板（`reset-result-panel`：`reset-result-scope` / `reset-result-core` / `reset-result-snapshot` / `reset-result-warnings` / `close-reset-result`）；操作中 `actionBusy` 禁用全部恢复 / 重置控件；诊断信息导出（「生成诊断信息」、文件名 / 行数 / 字节数、`<pre>` 限高预览、下载、复制文本、关闭）；`data-testid`：`data-maintenance-section`、`refresh-maintenance`、`data-dir-block`、`data-dir-path`、`copy-data-dir`、`current-config-summary`、`create-config-backup`、`config-backup-export-panel`、`download-config-backup`、`config-version-list`、`config-version-empty`、`missing-source-badge`、`override-present-badge`、`maintenance-notice`、`restore-block`、`restore-mode-replace` / `restore-mode-merge`、`choose-restore-file`、`restore-file-input`、`restore-file-selected`、`remove-restore-file`、`restore-confirm-panel`、`confirm-restore-config`、`cancel-restore-config`、`restore-result-panel`、`restart-core-after-restore`、`reset-block`、`open-reset-config`、`reset-config-confirm-panel`、`confirm-reset-config`、`open-reset-all`、`reset-all-confirm-panel`、`reset-all-ack`、`confirm-reset-all-data`、`reset-result-panel`、`generate-diagnostics`、`diagnostics-panel`、`diagnostics-preview`、`download-diagnostics`、`copy-diagnostics` 等；全部操作带 `aria-label`，错误 `role=alert` |
| `src/features/settings/DnsDiagnosisSection.tsx` | DNS 诊断区块（P4-003）：概览（来源徽标「DNS 覆写生效 / 跟随订阅 DNS / 内核默认 DNS」、生效模式、监听、Fake-IP 网段、策略条数、核心运行状态说明；`overrideEnabled=false` 提示；`restartRequired` 时「需要重启核心」警示 `dns-diag-overview-restart`）；表单（域名 `dns-diag-domain`、记录类型 `dns-diag-type` A/AAAA/CNAME/TXT/MX/NS、`dns-diag-run`，加载中提示）；错误面板 `dns-diag-error`；失效提示 `dns-diag-stale`；结果（`dns-diag-badge` 解析成功 / 解析失败、`dns-diag-summary`、`dns-diag-meta`、`dns-diag-status`、`dns-diag-latency`、`dns-diag-source`、配置快照、`dns-diag-context-note`、失败原因、`dns-diag-answers` + `dns-diag-answer-<n>`、`dns-diag-policy` + `dns-diag-policy-note`、`dns-diag-fakeip` + `dns-diag-fakeip-note`）；对 DNS 状态签名（覆写开关 / 设置内容 / 需重启 / 核心运行状态）变化自动清空旧结果并提示重新诊断 |
| `src/features/settings/TunSettingsSection.tsx` | TUN 模式区块（P3-004）：状态徽标与摘要（平台不支持 / 已启用并生效 / 残留 / 已配置·核心未运行 / 已配置·核心未提权 / 启动中 / 未启用）、可关闭恢复提示横幅（`TunNoticeState`）、启用前明确确认面板（UAC 授权、helper 托管核心、`LanBridge` 适配器与默认路由 / DNS 劫持、`mihomo -t` 校验与回滚、关闭回收权限与异常退出说明）、启用 / 关闭按钮及禁用规则（`canEnable = platformSupported && coreAvailable && !active && !busy`、`canDisable = (configured \|\| coreElevated) && !busy`）、操作错误与刷新、残留告警、8 项状态详情（TUN 状态 / 核心进程 / TUN 适配器 / IPv4 默认路由 / 权限与授权 / Wintun 驱动 / 固定 TUN 参数 / 状态更新时间）、Wintun 与系统代理 / DNS 提示；`data-testid`：`tun-section`、`tun-status-badge`、`tun-enable-confirm`、`tun-action-error`、`tun-recovery-notice`；全部操作带 `aria-label` |
| `src/features/rules/ProcessRulesSection.tsx` | 进程分流区块（P3-003）：进程规则数量 / 上限徽标、`find-process-mode: off` 告警、本机进程选择面板（搜索、刷新、进程名 + 路径 + PID 列表，路径不可用禁用按路径匹配并提示）、匹配方式（`PROCESS-NAME` / `PROCESS-PATH`）、策略 datalist、启用勾选、添加；进程规则列表（序号、类型徽标、规则语法、路径说明、启停、上移 / 下移、编辑、删除二次确认）；编辑可改匹配方式 / 策略 / 启停；空状态与失败重试；所有操作带 `aria-label`；新增 / 编辑 mutation 失败后通过 `resetFormMutations()` 在打开选择器 / 选择进程 / 进入编辑 / 取消编辑时重置旧错误 |
| `src/features/chains/ChainsPage.tsx` | 链式代理页（P4-001，替换占位）：P4 徽标页头与刷新；链路概览（当前启用配置、链路总数 / 启用 / 生效 / 跳过计数与上限、可选节点数、单链上限、核心运行状态、需重启徽标与「重启核心」）；新建 / 编辑表单（链路名称、上游节点有序列表：下拉添加 / 上移 / 下移 / 移除，出口节点下拉排除上游，启用开关、无可用节点说明、链路预览、末尾可加同一节点校验、错误展示）；链路列表（已启用 / 已停用 / 生效中 / 已跳过徽标、代理组名、更新时间、节点时间线、缺失引用 warning、启用 / 停用、编辑、二次确认删除）；空 / 加载 / 错误重试状态；`data-testid`：`chain-count`、`chain-restart-core`、`chain-name-input`、`chain-hop-select`、`chain-hop-row-<i>`、`chain-hop-up-<i>` / `chain-hop-down-<i>` / `chain-hop-remove-<i>`、`chain-exit-select`、`chain-enabled-checkbox`、`chain-submit`、`chain-cancel-edit`、`chain-item-<id>`（`data-chain-name`）、`chain-toggle-<id>`、`chain-edit-<id>`、`chain-delete-<id>`、`chain-confirm-delete-<id>`、`chain-cancel-delete-<id>`、`chain-warning-<id>`；每条链路「诊断」按钮 `chain-diagnose-<id>`，点击在链路边原位置展开 `ChainDiagnosisPanel`（删除链路自动收起） |
| `src/features/chains/ChainDiagnosisPanel.tsx` | 链路诊断面板（P4-002）：加载中（`aria-busy`、重新诊断禁用）/ 错误面板 `diag-error` / 结果（`diag-panel` 内 `diag-badge` 通过 / 存在问题、`diag-summary` 汇总、`diag-hop-<n>`（`data-hop-node`）逐跳节点 / TCP（`diag-hop-tcp-<n>`）/ 前缀路径（`diag-hop-path-<n>`）、`diag-dns`、`diag-tls`、出口 IP 卡片（`diag-exit-chain` / `diag-exit-direct` / `diag-exit-diff`）、可滚动诊断日志 `diag-logs`、`diag-rerun` 重新诊断、`diag-close` 关闭） |
| 其余 `src/features/<模块>/` | 仅占位（connections，声明计划阶段，无演示数据） |
| `src/hooks/` | `use-theme`、`use-app-info`、`use-backend-health`、`use-mihomo-core`、`use-mihomo-status`（2s）、`use-mihomo-runtime`（2.5s）、`use-mihomo-logs`（2s）、`use-mihomo-control`（start/stop，`onSettled` 同时 invalidate 系统代理状态与 `["exit-ip"]`）；`use-system-proxy`（`SYSTEM_PROXY_STATUS_KEY = ["system","proxy","status"]` 2.5s 轮询、`useEnableSystemProxy` / `useDisableSystemProxy` / `useForgetSystemProxyManagement` mutation：`onSuccess` 写入返回状态、`onSettled` invalidate 系统代理状态与核心 status / runtime-status）；`use-profiles`（配置列表 5s、备份列表 15s、导入/启停/刷新/重命名/删除/恢复 mutation，`onSettled` 刷新 `["profiles","list"]` 与 `["profiles","backups"]`）；`use-proxies`（`PROXIES_VIEW_KEY = ["proxies","view"]` 3s 轮询、单测 / 批测 mutation `onSettled` 刷新视图、切换 mutation `onSuccess` 写入最新视图并 `onSettled` 刷新视图与核心运行状态）；`use-rules`（`RULES_STATE_KEY = ["rules","state"]` 8s 轮询；新增 / 编辑 / 删除 / 启停 / 排序 / 导入 / 导出 / 校验 mutation，`onSettled` invalidate 规则状态）；`use-dns`（`DNS_STATE_KEY = ["dns","state"]` 8s 轮询；保存 / 关闭覆写 mutation `onSettled` invalidate；P4-003 新增 `useDiagnoseDns`（mutation 返回 `DnsDiagnosisReport`，不重试））；`use-process-rules`（本机进程查询 `["process","local"]` 仅面板打开时启用、`staleTime: 0`、`gcTime: 0`、不轮询、手动刷新；进程规则新增 / 编辑 / 删除 / 启停 / 排序 mutation `onSettled` invalidate `["rules"]`，失败由表单 `resetFormMutations()` 清理）；`use-tun`（`TUN_STATE_KEY = ["tun","state"]` 3s 轮询；`useEnableTun` / `useDisableTun` mutation `onSuccess` 写回返回状态、`onSettled` invalidate TUN 状态 / 核心状态 / 运行状态 / 日志 / 系统代理）；`use-basic-settings`（`BASIC_SETTINGS_KEY = ["basic","settings"]` 10s 轮询、`staleTime: 0`、不随失焦暂停配置（`refetchOnWindowFocus: false`）；`useSaveBasicSettings` / `useSetAutostartEnabled` mutation `onSuccess` 写回返回状态、`onSettled` invalidate）；`use-maintenance`（P3-007-A/B：`MAINTENANCE_STATE_KEY = ["maintenance","state"]`，`staleTime: 0`、不轮询、页面「刷新数据与维护」手动刷新；`useCreateConfigBackup` / `useDeleteConfigBackup` mutation `onSuccess` 写入返回的最新 `MaintenanceState`；`useExportConfigBackup` / `useExportDiagnostics` 每次重置旧结果与错误；`syncAfterConfigMutation` 写回维护状态并 invalidate `["profiles"]`、`["rules"]`、`["dns"]`、`["basic"]`、`["tun"]`、`["system"]`、`["proxies"]`、`["mihomo","status"]`、`["mihomo","runtime-status"]`、`["mihomo","logs"]`；`useRestoreConfigFromBackup` / `useResetAppData` 成功后调用该函数刷新受影响查询） |
| `src/hooks/use-chains.ts` | 链式代理状态与 mutation（P4-001）：`useChainsState`（`CHAINS_STATE_KEY = ["chains","state"]`，8 s 轮询、`staleTime: 0`、`retry: false`）、`useCreateChain` / `useUpdateChain` / `useDeleteChain` / `useSetChainEnabled`（`onSettled` invalidate `["chains","state"]` 与 `["rules","state"]`）、`useDiagnoseChain`（mutation 返回 `ChainDiagnosis`，失败保留错误供面板展示，P4-002） |
| `src/hooks/use-exit-ip.ts` | 仪表盘当前出口 IP 查询（P4-002）：`EXIT_IP_KEY = ["exit-ip"]`，`useExitIp`（`detectExitIp`，`retry: false`、`staleTime: 30_000`、`refetchInterval: 60_000`、`refetchOnWindowFocus: false`） |
| `src/stores/app-store.ts` | Zustand + persist：`theme`、`sidebarCollapsed`（localStorage key `lanbridge-ui`） |
| `src/services/tauri.ts` | IPC 唯一入口：`isTauriRuntime()`、`getAppInfo()`、`getBackendHealth()`、`getMihomoCoreInfo()`、`getMihomoStatus()`、`getMihomoRuntimeStatus()`、`startMihomo()`、`stopMihomo()`、`getMihomoLogs()`、`listProfiles()`、`renameProfile()`、`deleteProfile()`、`importLocalProfile()`、`importRemoteProfile()`、`enableProfile()`、`disableProfile()`、`refreshProfile()`、`listConfigBackups()`、`restoreConfigBackup()`、`getMihomoProxies()`、`testProxyDelay()`、`testProxiesDelay()`、`selectProxy()`、`getSystemProxyStatus()`、`enableSystemProxy()`、`disableSystemProxy()`、`forgetSystemProxyManagement()`、`getRulesState()`、`createRoutingRule()`、`updateRoutingRule()`、`deleteRoutingRule()`、`setRoutingRuleEnabled()`、`reorderRoutingRules()`、`importRoutingRules()`、`exportRoutingRules()`、`validateRulesConfig()`、`getDnsState()`、`saveDnsSettings()`、`clearDnsOverride()`、`listLocalProcesses()`、`createProcessRule()`、`updateProcessRule()`、`deleteProcessRule()`、`setProcessRuleEnabled()`、`reorderProcessRules()`、`getTunState()`、`enableTun()`、`disableTun()`、`getBasicSettingsState()`、`saveBasicSettings()`、`setAutostartEnabled()`、`getMaintenanceState()`、`createConfigBackup()`、`exportConfigBackup()`、`deleteConfigBackup()`、`exportDiagnostics()`（P3-007-A 后 5 个）、`restoreConfigFromBackup()`、`resetAppData()`（P3-007-B 后 2 个）、`diagnoseChain()`、`detectExitIp()`（P4-002）、`diagnoseDns()`（P4-003） |
| `src/types/app.ts` / `mihomo.ts` / `profile.ts` / `proxy.ts` / `system.ts` / `rule.ts` / `dns.ts` / `process.ts` / `tun.ts` / `basic.ts` | 与 Rust 返回结构对应的 TS 类型（`ProfileSummary`、`DeletedProfile`、`ProfileMutationResult`、`ConfigBackupEntry`、`ConfigRestoreResult`、`MihomoProxiesView`、`ProxyGroupView`、`ProxyNodeView`、`ProxyDelayResult`、`ProxyDelayBatchResult`、`SystemProxyStatus`、`RuleType`、`RoutingRule`、`RulesState`、`RuleChangeResult`、`RuleImportResult`、`RuleExportResult`、`RuleValidationResult`、`DnsEnhancedMode`、`DnsPolicyEntry`、`DnsSettings`、`DnsState`、`DnsSaveResult`、`ProcessMatchType`、`ProcessRule`、`LocalProcess`、`LocalProcessList`、`WintunStatus`、`TunState`、`CloseBehavior`、`AutostartStatus`、`StartupArgInfo`、`LaunchInfo`、`BasicSettingsState`、`BasicSettings`、`ConfigSummary`、`ConfigVersionEntry`、`ConfigBackupCreateResult`、`ConfigBackupExport`、`MaintenanceState`、`DiagnosticsExport`、`RestoreMode`、`RestoreConfigRequest`、`ConfigRestoreOutcome`、`ResetScope`、`AppResetResult` 等，均 camelCase；`types/maintenance.ts` 为 P3-007-A 新增、P3-007-B 扩展；`types/chain.ts` 为 P4-001 新增（`ChainProxyOption`、`ChainView`、`ChainState`、`ChainChangeResult`、`ChainInput`）；P4-002 扩展诊断与出口 IP 类型（`ChainDiagnosis`、`ChainDiagHop`、`ChainDiagDns`、`ChainDiagTls`、`ChainDiagExitIp`、`ChainDiagLogEntry`、`ExitIpReport` 等）；P4-003 扩展 DNS 诊断类型：`DnsDiagSource`、`DnsAnswerRecord`、`DnsPolicyHit`、`DnsFakeIpInfo`、`DnsDiagnosisContext`、`DnsDiagnosisReport`） |
| `src/utils/cn.ts` / `error.ts` / `format.ts` / `system-proxy.ts` | 类名合并；IPC 错误提取（`getErrorMessage`）；运行时长/字节/时间格式化（`formatTime` / `formatDateTime` 用于备份、视图更新时间与快照时间）；系统代理状态徽标语义（`summarizeSystemProxy`）、禁用原因（`systemProxyEnableHint` / `systemProxyDisableHint`）与静态语义色类 `SYSTEM_PROXY_TONE_CLASS` |
| `src/index.css` | Tailwind v4 入口、shadcn 语义变量（neutral + 蓝色强调、明暗双主题、状态色） |

### 状态分工

- **Zustand**：纯客户端 UI 偏好（主题、侧边栏折叠），持久化到 localStorage。
- **TanStack Query**：所有来自 Rust 后端的异步数据，不做本地副本写回。
- 业务数据后续统一由 Rust 为唯一事实来源；SQLite 只存业务元数据与设置。
- **P3-001 现状**：规则页状态只来自 `get_rules_state`（SQLite 规则 + 当前启用配置订阅规则 + 策略建议 + 运行配置对比结果）；规则写操作全部在 Rust `rules/service.rs` 内完成「真实 `mihomo -t` → DB 事务 → `override.yaml` → 备份替换 `config.yaml`」，前端 mutation 仅在 `onSettled` 刷新状态并展示 `restartRequired` / 提示重启核心；规则导出文本由后端生成，前端不直接读写 YAML 文件。
- **P3-002 现状**：DNS 设置区块只来自 `get_dns_state`（`override.yaml` `dns` 段 + 默认值 + 启用配置 / 订阅 DNS 检测 + 核心运行 / 重启需求）；保存 / 关闭全部在 Rust `dns/service.rs` 内完成「应用层校验 → 渲染 `override.yaml`（保留 `rules` 与未知键）→ 合成 → 真实 `mihomo -t` → 备份替换 `config.yaml`」，前端不直接读写 YAML 文件；`override.yaml` 的规则与 DNS 写路径共用 `profiles::service::override_lock()` 互斥。
- **P2-004 现状**：系统代理状态只来自 `get_system_proxy_status`（设置页与仪表盘卡片共用 `useSystemProxyStatus` 2.5s 轮询，按钮禁用依据后端 `canEnable` / `canDisable` 并展示原因）；启用 / 关闭 / 放弃接管经 IPC mutation 后刷新系统代理状态与核心运行状态；`AutoConfigURL` 原文与凭据永不进入前端。
- **P3-005 现状**：基础设置区块状态只来自 `get_basic_settings_state`（10 s 轮询；`closeBehavior` 来自 SQLite `app_settings` 与进程内管理器，开机启动状态每次读取当前用户 Run 注册表并与当前 exe 比对，启动信息来自本次命令行参数、`startupArgs` 来自 Rust 解析器定义，`trayAvailable` 来自真实 `TrayState`，P3-006 起）；启用 / 修复 / 关闭开机启动经 `set_autostart_enabled` 在 Rust 侧写删注册表并回读校验，关闭行为经 `save_basic_settings` 先写 SQLite 成功后更新内存，下一次窗口关闭事件立即生效；前端不直接读写注册表或数据库。窗口关闭拦截在 Rust `on_window_event` 完成（`resolve_close_action`：`minimize` → 最小化保持运行；`minimize_to_tray` → 托盘可用时隐藏窗口、不可用回退最小化；`exit` 或显式退出 → 放行沿用退出清理），`--autostart` / `--minimized` 的启动最小化也只在 Rust `setup` 中执行。
- **P3-007-A/B 现状**：设置页「数据与维护」区块只来自 `get_maintenance_state`（`staleTime: 0`、不轮询，页面「刷新」手动刷新；摘要为当前逻辑配置计数与 `override.yaml` 是否存在；版本列表为 `<app_data>/backups/config-versions/` 中严格命名的 `config-version-<ms>.json` + `.meta.json`）；「创建配置备份」「删除配置备份」mutation `onSuccess` 直接写入后端返回的最新状态；「导出配置备份」与「生成诊断信息」由 Rust 返回只读内容 / 文件名后，前端仅用于预览、复制与 `Blob` 下载，不直接读写数据目录、不调用 Shell / 对话框插件；诊断内容不落盘；应用数据目录仅只读展示并可复制路径。配置恢复（`restore_config_from_backup`）与分级重置（`reset_app_data`）全部校验、快照、事务、真实 `mihomo -t` 与文件回滚均在 Rust 内完成，前端只提交请求（版本文件名或 `<input type="file">` 读取的文本 + 方式）并展示结果 / 警告 / 重启提示；成功后 mutation 写回返回的最新维护状态并刷新配置、规则、DNS、基础设置、TUN、系统代理、代理与核心查询；前端不直接读写数据库或配置文件。
- **P3-006 现状**：系统托盘图标、原生菜单、tooltip 与菜单项文本 / 启用状态全部由 Rust `system/tray.rs` 在 Windows 桌面会话维护（左键显示主窗口、右键原生菜单；约 1.5 s 状态同步仅在快照变化时更新）；菜单动作直接复用 `commands::mihomo::{start_mihomo, stop_mihomo}` 与 `commands::system::{enable_system_proxy, disable_system_proxy}`，不绕过后端不变量。前端仅通过 `get_basic_settings_state` 读取 `trayAvailable` 与托盘不可用提示，不轮询 `get_tray_state`（该命令只读、供诊断与端到端验证）。
- **P3-004 现状**：设置页 TUN 区块只来自 `get_tun_state`（3 s 轮询；平台支持、Wintun 驱动、`uiElevated` / `coreElevated` / `helperRunning`、适配器 / 默认路由探测、固定参数、`notice` 恢复提示）；启用 / 关闭经 `enable_tun` / `disable_tun` 两个 async 命令，Rust 侧完成提权 helper 启动、真实 `mihomo -t`、备份替换与失败回滚，前端仅展示结果、确认面板与错误，不直接操作服务 / 适配器 / 配置；`ProxiesPage` 通过 `use-proxies` 轮询 `get_mihomo_proxies`（3s），测速与切换 mutation 刷新视图与核心运行状态；节点与延迟全部来自运行中 Mihomo，未测节点显示「未测试」而非 0 ms；切换后的选择由核心 `store-selected` 持久化。`src/types/proxy.ts` 与 Rust 模型对应；业务数据以后端 + SQLite / 核心为唯一事实来源，前端不做本地副本写回（测速结果仅作为会话内展示缓存，核心未就绪即清空）。

### 路由表

| 路径 | 页面 | 计划阶段 |
|---|---|---|
| `/dashboard` | 仪表盘 | P1 / P4（真实后端信息、核心二进制检测、核心启停与运行状态、最近核心日志、系统代理状态；P4-002 当前出口 IP 卡片） |
| `/proxies` | 代理 | P2（代理组 / 节点真实读取、单测与批量延迟测试、Selector 切换已接入） |
| `/profiles` | 配置 | P2（本地/远程导入、三层合并、真实校验、自动更新、备份恢复已接入） |
| `/rules` | 规则 | P3（P3-001 已接入：规则 CRUD / 启停 / 排序 / 策略选择 / 兜底 `MATCH` / 导入导出 / 真实校验 / 重启提示） |
| `/chains` | 链式代理（P4-001 链路 CRUD 已接入；P4-002 每条链路诊断按钮与诊断面板已接入） | P4 |
| `/connections` | 连接 | P4 |
| `/logs` | 日志 | P1（核心日志已接入；应用/操作日志后续接入） |
| `/settings` | 设置 | P2 / P3 / P4（基础设置：开机启动 / 关闭行为 / 启动参数、系统代理真实管理、DNS 与 Fake-IP 覆写设置、P4-003 DNS 诊断（概览 / 表单 / 结果 / 失效提示）、TUN 模式、数据与维护：配置备份与版本、配置恢复（替换 / 合并）、分级重置、诊断信息导出；其余设置后续阶段开放） |

## 3. Rust 桌面服务层（P4-003 实际）

```text
src-tauri/
├─ migrations/0001_init.sql  初始 Schema：schema_migrations、profiles、app_settings、部分唯一索引
├─ migrations/0002_routing_rules.sql  routing_rules 表（9 类 rule_type、payload/policy/no_resolve CHECK、单 MATCH 部分唯一索引、排序索引）
├─ migrations/0003_process_rules.sql  process_rules 表（仅 PROCESS-NAME / PROCESS-PATH、名称 / 路径约束、排序索引）+ 迁入旧 routing_rules 进程行并双表 ROW_NUMBER() 重排 sort_order
├─ migrations/0004_chain_configs.sql  chain_configs 表（链路定义 config_json、名称唯一 NOCASE、排序索引）
├─ src/
├─ main.rs            仅调用 lanbridge_lib::run()（release 隐藏控制台）
├─ lib.rs             Builder：manage(MihomoProcessManager) + setup 解析 app_data_dir 并 Database::open → 创建 `BasicSettingsManager::load(&database, LaunchOptions::from_args(...))` 并 `app.manage`（P3-005，启动参数 `--autostart` / `--minimized` 时在窗口就绪后最小化主窗口，未就绪每 80 ms 重试最多 20 次）→ 创建 `TunNoticeState` 并执行 `tun::service::recover_on_startup`（清理遗留 TUN 覆写并记录恢复提示）→ reconcile_startup_config → SystemProxyManager::new + startup_recovery（崩溃兜底恢复 / 释放，日志）→ manage(Database) / manage(TunNoticeState) / manage(SystemProxyManager)（失败中止启动）→ `app.manage(TrayState::default())` 后调用 `tray::init(app.handle())`（成功启动 `tray::spawn_sync_loop`，失败仅 eprintln，不阻断启动）→ 后台 auto_update_loop + `on_window_event`（主窗口 `CloseRequested` 经 `resolve_close_action(close_behavior, tray_available, explicit_exit)`：`Exit` 放行；`Minimize` → `api.prevent_close()` + `window.minimize()`；`HideToTray` → `api.prevent_close()` + `window.hide()`）+ invoke_handler（含基础设置 3 命令、托盘 1 命令、系统代理 4 命令、规则 9 命令、DNS 4 命令（含 P4-003 `diagnose_dns`）、进程 6 命令、TUN 3 命令、维护 7 命令、链式代理 7 命令，共 69 个命令；setup 同时 `app.manage(DnsDiagnosisStore::new())` 保存会话内最近一次 DNS 诊断）；`run()` 开头检测 `--lanbridge-tun-helper` 并直接进入 helper 入口（不创建 Tauri 应用），随后解析 `LaunchOptions`；RunEvent::Exit 先 restore_on_exit → clear_tun_on_exit（静默移除 `override.yaml` 的 `tun` 段）→ MihomoProcessManager::shutdown
├─ commands/
│  ├─ mod.rs          命令白名单说明
│  ├─ app.rs          get_app_info（应用元数据）、get_backend_health（运行时长）
│  ├─ basic.rs        get_basic_settings_state、save_basic_settings(settings: BasicSettings)、set_autostart_enabled(enabled: bool)（P3-005；读取 `State<TrayState>::is_available()` 传入真实托盘可用性，P3-006）
│  ├─ tray.rs         get_tray_state（async，只读实时 `TraySnapshot`，供诊断与端到端验证；P3-006）
│  ├─ mihomo.rs       get_mihomo_core_info、get_mihomo_ports、check_mihomo_ports、prepare_mihomo_config（复用 ensure_runtime_config）、start_mihomo（运行配置启用 TUN 时自动走提权后端，P3-004）、stop_mihomo（终止核心前调用 restore_before_core_stop 与 clear_tun_config_on_core_stop）、get_mihomo_status、get_mihomo_runtime_status、get_mihomo_logs、get_mihomo_proxies、test_proxy_delay、test_proxies_delay、select_proxy（P2-003）、系统代理恢复编排（P2-004）
│  ├─ system.rs       get_system_proxy_status、enable_system_proxy、disable_system_proxy、forget_system_proxy_management；core_availability 复用 runtime::query_runtime 取真实运行 / 就绪与 mixedPort（缺失回退 MihomoPorts::default().mixed），启用地址 127.0.0.1:<mixed>（P2-004）
│  ├─ profiles.rs     list_profiles、rename_profile、delete_profile、import_local_profile、import_remote_profile、enable_profile、disable_profile、refresh_profile、list_config_backups、restore_config_backup（P2-002）
│  ├─ rules.rs        get_rules_state、create_routing_rule、update_routing_rule、delete_routing_rule、set_routing_rule_enabled、reorder_routing_rules、import_routing_rules、export_routing_rules、validate_rules_config（P3-001）
│  ├─ dns.rs          get_dns_state、save_dns_settings(settings: DnsSettings)、clear_dns_override（P3-002）、diagnose_dns(domain, record_type?)（async；校验输入 → 诊断 → 写入 `DnsDiagnosisStore`，P4-003）
│  ├─ process.rs      list_local_processes、create_process_rule、update_process_rule、delete_process_rule、set_process_rule_enabled、reorder_process_rules（P3-003）
│  ├─ tun.rs          get_tun_state、enable_tun、disable_tun（均为 async，P3-004）
│  ├─ chain.rs        get_chains_state、create_chain、update_chain、delete_chain、set_chain_enabled（P4-001）、diagnose_chain(app, db, chain_id)（async；真实独立临时核心诊断）、detect_exit_ip(app)（async；经 runtime::query_runtime 取 mixed_port / 运行状态，P4-002）
│  ├─ maintenance.rs  get_maintenance_state、create_config_backup、export_config_backup(file_name)、delete_config_backup(file_name)、export_diagnostics（async；只读诊断，不落盘）、restore_config_from_backup(app, db, basic, request)（恢复配置：校验 / 快照 / 真实 `-t` / 回滚 / 同步关闭行为，P3-007-B）、reset_app_data(app, db, basic, scope)（`config` / `all` 分级重置，P3-007-B）
├─ core/
│  ├─ error.rs        AppError（thiserror）+ AppResult；Serialize 输出脱敏字符串；含 Database（「数据错误：」）、Profile（「配置错误：」）、Proxy（「代理错误：」）、System（「系统错误：」，P2-004）、Rule（「规则错误：」，P3-001）、Dns（「DNS 错误：」，P3-002）、Process（「进程错误：」，P3-003）、Tun（「TUN 错误：」，P3-004）、Basic（「基础设置错误：」，P3-005）、Maintenance（「维护错误：」，P3-007-A）等变体
│  └─ time.rs         统一 now_ms()（Unix 毫秒）
├─ models/
│  ├─ app_info.rs     AppInfo、BackendHealth（camelCase 序列化）
│  ├─ mihomo.rs       MihomoCoreInfo/MihomoCoreStatus、MihomoPorts、PortRole、PortCheckItem/Report、MihomoConfigInfo、MihomoStatus、MihomoExitInfo、ControllerVersion、MihomoRuntimeConfig、MihomoRuntimeStatus、MihomoLogStream、MihomoLogEntry、MihomoLogsReport、MihomoProxiesView、ProxyGroupView、ProxyNodeView、ProxyDelayResult、ProxyDelayBatchResult、DnsQueryOutcome（P4-002）
│  ├─ profile.rs      ProfileSourceType、ProfileRecord（内部）、ProfileSummary（IPC，不含 credential_ref）、DeletedProfile（含 restart_required）、ProfileMutationResult、ConfigBackupEntry、ConfigRestoreResult
│  ├─ rule.rs         RuleType（9 类，手写 Serialize 为 Mihomo 类型字符串）、RoutingRule、RulesState、RuleChangeResult、RuleImportResult、RuleExportResult、RuleValidationResult（camelCase）
│  ├─ dns.rs          DnsPolicyEntry、DnsSettings（默认 fake-ip / 127.0.0.1:1053 / 198.18.0.1/16）、DnsState、DnsSaveResult（camelCase，P3-002）；P4-003 诊断模型：DnsDiagSource（runningCore / tempCore）、DnsAnswerRecord、DnsPolicyHit、DnsFakeIpInfo、DnsDiagnosisContext、DnsDiagnosisReport（camelCase，不含 Secret / 凭据 / 完整配置）
│  ├─ process.rs      ProcessRule、LocalProcess（path 可空）、LocalProcessList（camelCase，P3-003）
│  ├─ tun.rs          WintunStatus、TunState（平台支持、驱动检查、权限、适配器 / 默认路由探测、固定参数、恢复提示；camelCase，不含 Secret 与配置原文，P3-004）
│  ├─ tray.rs         TraySnapshot（available / tooltip / coreStatusLabel / coreActionLabel / coreActionEnabled / proxyStatusLabel / proxyActionLabel / proxyActionEnabled / lastError / updatedAtMs；camelCase，P3-006）
│  ├─ chain.rs         ChainProxyOption、ChainView、ChainState、ChainChangeResult（P4-001）；ChainDiagStep、ChainDiagHopRole、ChainDiagHop、ChainDiagDns、ChainDiagTls、ChainDiagIpProbe、ChainDiagExitIp、ChainDiagLogLevel、ChainDiagLogEntry、ChainDiagnosis、ExitIpReport（P4-002，camelCase，不含凭据 / Secret）
│  ├─ maintenance.rs  ConfigSummary、ConfigVersionEntry、ConfigBackupCreateResult、ConfigBackupExport、MaintenanceState、DiagnosticsExport（P3-007-A）；RestoreConfigRequest、ConfigRestoreOutcome、AppResetResult（P3-007-B；camelCase）
│  └─ system.rs       SystemProxyStatus（platformSupported / managedByApp / enabled / appliedActive / currentProxyServer? / appliedAddress? / appliedAtMs? / snapshotAtMs? / conflict / hasAutoConfigUrl / disabledAutoConfig / coreRunning / coreReady / canEnable / canDisable / message?；camelCase，不含 AutoConfigURL 原文与凭据）
├─ geodata.rs         内置 GeoIP / GeoSite 数据（`resources/geodata/geoip.metadb`、`geosite.dat`，`include_bytes!` 编译进二进制）；`ensure_installed(working_dir)` 幂等写入（已存在且大小一致跳过，大小不一致视为不完整文件原子覆盖修复），供 `profiles/validate.rs::validate_with_mihomo` 与核心启动前（`mihomo/process.rs::prepare_core`、`commands/mihomo.rs::prepare_mihomo_config`）调用，避免 `GEOIP` / `GEOSITE` 配置在 `-t` / 启动时联网下载 geodata（修复 I-015，D-034）
├─ mihomo/binary.rs   Sidecar 定位、SHA-256 校验、`-v` 版本探测（`hidden_command` 隐藏控制台）
├─ mihomo/job.rs      ChildJobGuard：Windows Job Object（`CreateJobObjectW` + `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` + `AssignProcessToJobObject`），应用被强杀 / 崩溃时随 Job 句柄关闭终止核心进程；非 Windows 空操作（P1-006）
├─ mihomo/config.rs   最小托管配置生成（复用 compose）、随机 Secret、`ensure_runtime_config` 复用已有合法配置、原子写入；`yaml_tun_enabled` / `runtime_tun_enabled`（P3-004）
├─ mihomo/ports.rs    `127.0.0.1` 端口真实 bind 探测
├─ mihomo/process.rs  MihomoProcessManager：`Backend::Direct | Elevated`、启动 / 停止 / 状态、管道读取 → 脱敏 → LogStore、退出监控（200ms 轮询）、退出清理、内部 `controller_credentials()`、`logs(limit)`、`clear_logs()`（P3-007-B：结束日志任务、清空内存缓冲并释放 `core.log` 句柄，供「清空全部应用数据」删除日志文件前调用）；`start_elevated`（要求运行配置启用 TUN，经 `elevated::run_helper` 提权）、`is_elevated_backend()`、Elevated 停止置命名事件并等待 helper 终态（8 s / 3 s）；首次启动创建 Job、每次 `spawn()` 后立即 `assign(pid)` 绑定 Job（失败仅日志，不阻断启动，P1-006）
├─ mihomo/controller.rs  ControllerClient（可克隆）：固定回环基址 + Bearer Secret，`/version`、`/configs`、`/proxies`（白名单字段）、`/proxies/{name}/delay`、`PUT /proxies/{name}`；URL path segment 编码；`ControllerError` 分类与脱敏（不读取非 2xx 响应体）；P4-002 增 `query_dns(name, type)`（`GET /dns/query?name=&type=`，解析 `Status` 与 `Answer[].data`，非 200 读取受限响应体 `message` 脱敏截断，`DnsQueryFailed`）；P4-003 抽出 `fetch_dns_json`，`query_dns` 保持兼容，新增 `query_dns_records` / `parse_dns_reply`（`Status` + `Answer[]{name,type,TTL,data}`，`data` 单行化并截断至 512 字符，`name` 截断至 255）
├─ mihomo/proxies.rs  代理业务：load_static_endpoints（只读静态 server/port）、classify_entries（内置过滤 / Selector 判定 / 延迟取 history 末项 >0）、query_proxies（/proxies + /configs，未运行/未就绪返回空视图 + message）、normalize_test_url / normalize_timeout_ms、test_delay / test_batch_delays（Semaphore(4) + JoinSet，≤200，顺序落位与失败隔离）、select_proxy（校验组/Selector/成员 → PUT → 重读确认 now）
├─ mihomo/runtime.rs  query_runtime：进程状态 + Controller API → MihomoRuntimeStatus（就绪判定、失败复查）
├─ mihomo/logs.rs     LogStore：内存环形缓冲（500 条）+ 追加落盘 `logs/core.log` + 2 MiB 轮转（`core.log.1`）；落盘失败记 `fileError` 不阻断内存缓冲；`clear()` 清空缓冲与序号并释放日志文件句柄（P3-007-B）
├─ mihomo/elevated.rs 提权 helper（P3-004）：`--lanbridge-tun-helper <spec>` 入口（`lib.rs::run` 优先处理）校验工作目录为 `%APPDATA%\com.lanbridge.desktop\mihomo`、固定以校验通过的 Mihomo `-d/-f` 启动、stdout/stderr 追加 `logs/core.log`、Job Object `KILL_ON_JOB_CLOSE` 守护；150 ms 检查 UI 进程句柄 / 命名停止事件 / 核心退出并写 `tun-helper-status.json`（`starting/running/failed/stopped + corePid/exitCode/message`）；`read_log_report` 尾部读取并脱敏；`ElevatedSession::stop_and_wait`
├─ mihomo/mod.rs      P1~P4 模块入口（binary/config/ports/process/controller/runtime/logs/proxies/job/elevated）
├─ profiles/
│  ├─ mod.rs          ProfilePaths（data_dir/mihomo/custom/profiles/<id>/source.yaml）、常量（5 MiB、自动更新间隔 60s–30 天、sub- 前缀）、安全 id 校验、原子写/读辅助
│  ├─ compose.rs      ManagedRuntime、ComposeError、compose_runtime_config（托管键优先、剥离 tun/listeners、override 覆盖、rules = 用户启用规则 → 订阅规则 → 用户 MATCH（存在时过滤订阅 MATCH）且无默认兜底、store-selected）、结构校验
│  ├─ validate.rs     validate_with_mihomo：真实 `mihomo -t -d <working_dir> -f <candidate>`（并发读输出、25ms 轮询、40s 超时、脱敏关键错误行）
│  ├─ backup.rs       backups/config-<ms>.yaml 列表（最新在前）、创建（≤5 份）、读文本、存在性/文件名校验
│  ├─ remote.rs       订阅 URL 校验、reqwest 下载（仅 http/https、≤5 MiB 流式计数、≤5 重定向、连接 10s/总 40s、BOM、错误脱敏，system-proxy）；测试桩 StubServer
│  └─ service.rs      导入（本地/远程）、启用/停用/删除（无启用配置时保留 override.yaml 覆写层）、单飞刷新、备份恢复、自动更新调度（is_auto_update_due/due_profile_ids/auto_update_tick/auto_update_loop）、启动对账 reconcile_startup_config；维护期间（`maintenance::is_maintenance_active()`）`refresh_profile` 拒绝并返回「正在执行配置恢复或重置操作，请稍后重试」、`auto_update_tick` 跳过（P3-007-B）；公开 `pub(crate)` 合成 / 候选 / 校验 / 替换能力供规则与 DNS 服务复用；`override_lock()` 进程内互斥（规则 / DNS / TUN / 恢复 / 重置共用读改写 override.yaml）
├─ database/
│  ├─ mod.rs          Database（Mutex<Connection>，foreign_keys=ON、WAL、busy_timeout=5s）、`schema_version()`（`MAX(version) FROM schema_migrations`，缺省 0，P3-007-A）、DatabaseError
│  ├─ migrations.rs   内嵌迁移列表（include_str!）、schema_migrations 幂等执行、逐版本事务、拒绝高版本数据库
│  ├─ chains.rs     list_chain_configs（按 created_at, id 升序）/ replace_chain_configs（单事务整表替换；损坏定义返回可读错误且不回显原始 JSON）（P4-001）
│  ├─ profiles.rs     NewProfile、名称校验（trim、1–120 字符）、insert/get/list/rename/delete/set_enabled/update_source_state/update_file_path；事务内唯一启用 + 部分唯一索引兜底
│  ├─ rules.rs        list_routing_rules（按 sort_order, created_at, id）、replace_routing_rules（单事务全量替换并重写 sort_order）、insert_routing_rules（供进程统一提交复用）
│  ├─ process_rules.rs list_process_rules、insert_process_rules、replace_process_rules、replace_rule_tables（单事务同时全量替换 routing_rules 与 process_rules，P3-003）
│  ├─ restore.rs     ConfigDbState、Database::apply_config_state（单事务整表替换 profiles / routing_rules / process_rules + 白名单设置 UPSERT / DELETE）、Database::clear_config_data（单事务清空 profiles / routing_rules / process_rules / chain_configs / app_settings，保留 schema_migrations）（P3-007-B）
│  └─ settings.rs     app_settings 键值仓储：get_setting（缺失返回 None）、set_setting（INSERT ... ON CONFLICT DO UPDATE 原子幂等，P3-005）、SettingRow 与 list_settings_by_keys（白名单键参数化 `IN` 查询、按 key 排序，P3-007-A）
├─ rules/
│  ├─ mod.rs          P3-001 规则模块入口（validate / service）
│  ├─ validate.rs     纯函数校验与序列化：normalize_rule（类型专属校验、no-resolve 限定、MATCH 无 payload）、render_rule、parse_rule_line、parse_import_text（BOM / 注释 / rules: / - 前缀 / 引号 / 行号错误 / 512 KiB / 5000 行）、常量（MAX_RULES=2000 等）
│  └─ service.rs      共用 `profiles::service::override_lock()`；RuleTables { routing, process } + commit_rule_tables 统一双表提交（共享写路径、失败回滚）；`render_override_from_existing(existing, tables)`（在既有覆写文本上重写 `rules` 段并保留其它顶层键，供恢复 / 重置复用，P3-007-B）；`validate_rule_tables(routing, process)`（规范排序 + 单 MATCH / 去重 / 类型 / 上限校验，供恢复合并校验复用，P3-007-B）；get_rules_state（含 processRules / processFindMode / processRuleLimit）、create/update/delete/set_enabled/reorder/import（按类型分流两表）/export（进程规则在前）/validate_rules_config；写路径 = 变更 → 排序规范 → 校验（普通表拒绝进程类型、合计 ≤2000）→ override.yaml（进程规则最先，保留 DNS 与其它顶层键）→ 合成候选 → 仅运行配置差异变化时真实 mihomo -t → 单事务替换两表 → 备份并替换 config.yaml；策略建议 = 运行配置代理组/节点 + 内置策略
├─ process/
│  ├─ mod.rs          P3-003 进程分流模块入口（validate / enumerate / service）
│  ├─ validate.rs     MAX_PROCESS_RULES=200、名称 ≤260 / 路径 ≤512；PROCESS-NAME 禁止 / \ 逗号控制字符；PROCESS-PATH 必须含 \ 且不含 /；NormalizedProcessRule、normalize_process_rule、render_process_rule（纯函数）
│  ├─ enumerate.rs    enumerate_local_processes：CreateToolhelp32Snapshot + Process32FirstW/NextW + OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION) + QueryFullProcessImageNameW；按 (小写名, 小写路径) 去重、排序、路径不可读 path: None；非 Windows 返回空列表
│  └─ service.rs      list_local_processes、create/update/delete_process_rule、set_process_rule_enabled、reorder_process_rules；经 rules::service::commit_rule_tables 提交并映射 AppError::Process
├─ dns/
│  ├─ mod.rs          DNS 模块入口（validate / service / diagnose（P4-003））
│  ├─ validate.rs     纯函数校验与规范化：enhanced-mode 白名单、listen 仅 127.0.0.1:<port>、服务器列表（nameserver 1–32 / default-nameserver 0–16 仅 IP[:port] / fallback 0–32；协议白名单 + system:// 可空地址 + #hint）、fake-ip-range IPv4 CIDR、fake-ip-filter ≤200、nameserver-policy ≤200 条域名模式（拒绝 geosite:/rule-set:、大小写不敏感去重、每键 1–8 服务器）；P4-003 `normalize_diagnosis_input`（诊断域名 trim / 小写 / 去末尾点、拒绝协议 / 路径 / 端口 / 通配符 / 非 ASCII 等、标签 ≤63、总长 ≤253；记录类型白名单 A / AAAA / CNAME / TXT / MX / NS，缺省 A）；去空行项、可读中文错误
│  ├─ service.rs      共用 override_lock；get_dns_state、save_dns_settings、clear_dns_override；commit_dns = 校验 → 渲染 override.yaml `dns` 段（保留 rules / 其它顶层键与 dns 未知子键，恒写 enable:true 与 fallback-filter.geoip:false）→ 合成 → 仅变化时真实 mihomo -t → 原子写 override → 安装（备份替换 config.yaml），失败回滚；关闭覆写移除 dns 段，无剩余键删除文件；无启用配置仍生效；P4-003 增 `snapshot_config`（override_lock 内读覆写启用状态 / 候选 / 运行配置）与 `pub(crate) config_modified_after_start`
│  └─ diagnose.rs     P4-003 DNS 诊断：DnsDiagnosisStore（会话最近一次）；parse_effective_dns（enable / enhanced-mode / 仅回环 listen / fake-ip-range / fake-ip-filter / nameserver-policy）；pattern_matches（精确 / `+.` / `*.` / 前导 `.` 后缀 / `*`；`geosite:` 等返回 None）+ pattern_specificity + match_policy（精确 > `*.` > `+.`/后缀，同类最长后缀）；evaluate_fake_ip / ipv4_in_cidr / build_fake_ip_note；UDP A 查询报文编码 / 响应解析（压缩指针、环检测、截断安全）与回环监听实测（2 s）；dns_status_text / record_type_name / status_error / describe_dns_query_error；临时诊断核心（`<app_data>/mihomo/diag/dns-<uuid>/`、随机回环 TCP / UDP 端口与 Secret、复制并改写 `dns` 段（enable:true、listen 替换）、`geodata::ensure_installed`、隐藏窗口真实 mihomo、`/version` 6 s、`DnsTempCore` Drop 终止并删除目录）；`diagnose_dns`：主核心运行 → `query_dns_records`（`config_modified_after_start` 时从启动后最早 `mihomo/backups/config-<ms>.yaml` 恢复核心实际加载配置做静态判定，`restartRequired` + note）；主核心未运行 → 临时核心 / 无 dns 段返回结构化失败不启动进程；不写 config.yaml / override.yaml / 数据库；13 项单测
├─ tun/
│  ├─ mod.rs          P3-004 TUN 模块入口（validate / service）
│  ├─ validate.rs     固定 TUN 段（enable / stack: system / device: LanBridge / auto-route / auto-detect-interface / dns-hijack）、读改写仅替换 / 移除 `tun` 段并保留其它顶层键与未知子键、空映射删文件
│  └─ service.rs      get_tun_state、enable_tun、disable_tun；共用 `override_lock()`；`enable_tun` 校验 → 合成 → 真实 `mihomo -t` → 写覆写并安装 → 停旧核心 → `start_elevated` → `wait_tun_ready`（20 s：核心存活 + 日志无 `Start TUN listening error` + 适配器 Up + 默认路由指向 TUN），失败回滚并重启旧核心；`disable_tun` 停提权核心 → 原本运行时重启普通核心 → 5 s 轮询适配器 / 路由消失；`clear_tun_config_on_core_stop`（`stop_mihomo` 调用）、`clear_tun_on_exit`（退出静默移 `tun` 段）、`recover_on_startup` / `detect_tun_startup_error` / `TunNoticeState`
├─ basic/
│  ├─ mod.rs          P3-005 基础设置模块入口（launch / service）
│  ├─ launch.rs       LaunchOptions::from_args（--autostart / --minimized，大小写不敏感、忽略未知参数）、minimized_on_launch、launch_info、supported_args
│  └─ service.rs      BasicSettingsManager（RwLock<CloseBehavior> + LaunchOptions，DB 加载非法内容回退 exit）、CloseAction::{Exit, Minimize, HideToTray}、resolve_close_action（显式退出优先；MinimizeToTray 托盘不可用回退 Minimize，P3-006）、get_state（组合真实注册表状态 / 关闭行为 / 启动信息 / 真实 tray_available，MinimizeToTray 且托盘不可用时 message 提示回退）、save_settings（先写 app_settings 成功后更新内存）、set_autostart
├─ system/
│  ├─ mod.rs          P2-004 系统代理、P3-004 权限 / TUN 探测（elevation / tun）、P3-005 开机启动（autostart）、P3-006 系统托盘（tray）
│  ├─ tray.rs         TRAY_ID / 菜单 id 常量（tray.show / core.status / core.toggle / proxy.status / proxy.toggle / error / exit）、TrayState（available / explicit_exit / action_in_flight / last_error / handles）、parse_menu_action、truncate_chars、menu_error_label、build_snapshot（纯函数）、init / init_windows（TrayIconBuilder + 原生菜单，左键仅显示窗口、右键弹菜单，仅 Windows，失败不阻断）、show_main_window、request_exit（置显式退出后 app.exit(0)）、run_tray_action（防重入 + async 复用 start/stop_mihomo 与 enable/disable_system_proxy 并在实时状态上重新决策）、read_snapshot / refresh_and_apply、spawn_sync_loop（1.5 s，内容去重）、apply_snapshot（run_on_main_thread 更新 tooltip / 菜单文本 / 启用状态 / 错误项）（P3-006）
│  ├─ autostart.rs    AutostartBackend trait、WindowsRunBackend（Win32 Registry API 读写删 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下值 LanBridge，`REG_SZ` `"<exe>" --autostart`，缺失键 / 值返回 None）、expected_command、status（enabled / matchesCurrent / stale / entryCommand / expectedCommand / currentExe / error，大小写不敏感）、set_enabled（启用先读一致则跳过，否则写入并回读校验；读取失败仍尝试覆盖修复损坏类型；禁用删除并回读确认；失败返回可读错误且不破坏原值）、system_backend；FakeBackend + 临时键测试（P3-005）
│  ├─ proxy.rs        ProxySettingsBackend（read/write/delete/notify_changed）、WindowsRegistryBackend（windows-sys：HKCU Internet Settings 4 键读写 / 删除 + InternetSetOptionW 通知，非 Windows UnsupportedBackend）、SystemProxyManager（status/enable/disable/forget/restore_before_core_stop/restore_on_exit/startup_recovery）、<app_data>/system_proxy_state.json（version=1、backup 存在性快照、applied、appliedAtMs/snapshotAtMs 原子写）、写入失败回滚、currentProxyServer 脱敏；FakeBackend 测试不触碰真实 Internet Settings
│  ├─ elevation.rs   is_elevated()（TokenElevation）、launch_elevated()（ShellExecuteExW "runas" + SEE_MASK_NOCLOSEPROCESS）、ElevationError（Cancelled / Unsupported / Failed）
│  ├─ tun.rs         Win32 适配器 / IPv4 默认路由探测（GetAdaptersAddresses + GetIpForwardTable2，`select_tun_adapter` 仅匹配 OperStatus == Up：别名 LanBridge 优先、描述 Meta Tunnel 次选）、inspect_wintun()（System32\drivers\wintun.sys）
├─ maintenance/
│  ├─ mod.rs          P3-007-A/B 数据与维护入口：常量（`backups/config-versions`、`config-version-<ms>.json` / `.meta.json`、保留 10 份、单包 32 MiB、`lanbridge-config-backup` v1、`EXPORTED_SETTING_KEYS = ["basic_settings"]`、`SNAPSHOT_SOURCE_PRE_RESTORE = "pre_restore"`、`SNAPSHOT_SOURCE_PRE_RESET = "pre_reset"`、`MAX_RESTORE_OVERRIDE_BYTES = 2 MiB`、`MAX_RESTORE_PROFILES = 200`、诊断格式版本 1、日志上限 100）、MaintenancePaths、纯函数 UTC 格式化（无 chrono）、`MaintenanceGuard`（进程内维护标记 RAII，`Drop` 复位）与 `is_maintenance_active()`、`message_of`（提取 AppError 内部可读消息）
│  ├─ bundle.rs       ConfigBackupBundle / ConfigBackupSetting / ConfigBackupProfile / BackupRoutingRule / BackupProcessRule；build_bundle、summarize、serialize_bundle（pretty JSON；不含 credentialRef / DPAPI 密文 / 完整订阅 URL / Controller Secret / 运行配置 / 缓存 / 日志 / 系统代理状态 / 非白名单设置；原文缺失置 null 并计入 missingSourceCount）
│  ├─ service.rs      collect_bundle_with_source / create_version_with_source（`source` 参数：manual / pre_restore / pre_reset；旧 create_backup 委托 manual）、get_state、create_backup（收集 → 序列化 / 32 MiB 校验 → 时间戳碰撞递增 → 原子写包 → 原子写 meta（失败删包回滚）→ 清理超上限最旧版本（仅严格命名文件））、list_versions（严格命名、容错忽略损坏 / 越界条目、sizeBytes 取实际文件、倒序）、export_version（只读，返回 content 与 `lanbridge-config-backup-<UTC>.json`）、delete_version（删包与 meta）、prune_versions、文件名辅助（`current_summary` / `invalid_name_error` 提升 `pub(crate)` 供 restore 复用）
│  ├─ diagnostics.rs  export_diagnostics(app)（只读聚合应用 / 核心 / 端口 / 运行时 / 最近 100 条核心日志 / 系统代理 / TUN / DNS / 规则 / 配置统计 / 基础设置与托盘 / 版本计数 + P4-003 `DnsDiagnosisStore::latest()`）、render_diagnostics（纯函数白名单分节）、redact_user_path（USERPROFILE → `%USERPROFILE%`）、所有自由文本与日志行经 sanitize_log_line 二次脱敏；P4-003 在 `[DNS 摘要]` 后新增 `render_dns_diagnosis`（`[DNS 诊断]`：未执行 / 最近一次摘要，命中策略只输出模式、服务器列表不导出）；返回 DiagnosticsExport 不落盘
│  ├─ restore.rs      RestoreMode::{Replace, Merge}、restore_config（P3-007-B）：`load_source`（`version` 严格版本文件名 / `file` 使用前端文本，上限 32 MiB）→ `validate_bundle_content`（先于任何写入与快照：JSON 解析只报行列、format / formatVersion / appVersion / source、白名单设置与 `basic_settings` 反序列化、profiles 上限与安全 id / `filePath` 匹配 / 启用配置必须带原文且最多 1 个 / `sourceYaml` 经 `validate_import_content`、规则禁进程类型并规范化 + `validate_rule_tables`、`overrideYaml` ≤2 MiB 且顶层映射）→ `compose_candidate` + `prepare_validated_candidate`（真实 `mihomo -t`，失败「运行配置校验未通过，未执行恢复：…」）→ `create_version_with_source(..., pre_restore)` 快照 → `Database::apply_config_state` → 原子写原文 / 删多余目录 / 写删 `override.yaml` → `install_validated_candidate`；失败 `rollback_restore` 回滚 DB 与文件（快照保留）；replace 成功后 `credentials::remove` 清理旧密文凭据；merge 保留同 id 远程 profile 的 `credentialRef`、当前额外 profile / 规则 / 覆写顶层键，备份优先去重并重写 `rules` 段；两种模式均移除 `tun` 段；`warnings`（凭据不可恢复 / 原文缺失 / TUN 段移除 / 合并保留项等）；`restart_required = core_running && runtime_config_changed`
│  └─ reset.rs        ResetScope::{Config, All}、reset_app_data（P3-007-B）：`MaintenanceGuard` → 核心运行中 `clear_tun_config_on_core_stop`（失败仅 warning）→ `proxy.restore_before_core_stop()`（ConflictPreserved / CorruptState / Failed 计入 warnings）→ `manager.stop()`（失败「停止核心失败，未执行重置：…」）→ 核心未运行也条件恢复系统代理 → `notice.clear()` → 最小配置 `compose_candidate(None, None, secret)` + 真实 `-t`（config 复用当前 Secret / all 生成新 Secret）→ 仅 config 创建 `pre_reset` 快照 → `Database::clear_config_data` + 删除 `profiles/`、`secrets/`、`custom/`（all 额外 `manager.clear_logs()` 并删 `backups/`、`mihomo/{backups,logs,cache.db,config.yaml,config.yaml.tmp,tun-helper-spec.json,tun-helper-status.json}` 与 `<data_dir>/system_proxy_state.json`，保留 GeoData）→ config 走 `install_validated_candidate`（旧配置进 `mihomo/backups`），all 直接 rename 候选文件（不保留旧配置备份）；结果 `AppResetResult { scope, snapshot, coreStopped, state, warnings, completedAtMs }`
├─ chain/
│  ├─ mod.rs           P4-001 链式代理模块入口（validate / materialize / service / diagnose）
│  ├─ validate.rs      名称 / 节点名规范化、结构校验（1–8 上游、不重复、派生名跨链唯一）、derived_names（链式代理 · 名称 / 名称 · 上游{i} / 名称 · 出口）
│  ├─ materialize.rs   plan_chains 纯函数：解析基础候选、收集原节点定义与保留名；启用链生成派生节点副本（首跳移除 dialer-proxy，后续跳 dialer-proxy 指向上一跳派生名，出口指向最后上游派生名）并追加 select 链组；停用 / 引用缺失 / 派生名冲突跳过并返回 ChainStatus（effective / warning / missing_refs）；无新增时原样返回基础候选
│  ├─ diagnose.rs     P4-002 链路诊断：diagnose_chain（override_lock 读取 + plan_chains 判定生效；inactive_diagnosis 结构化失败不启动进程；逐跳直连 TCP 3 s 并行；`<app_data>/mihomo/diag/<uuid>/` 临时配置仅含该链派生节点副本 + 链组 + 每上游 listeners[]（mixed / 127.0.0.1 / 第 i 跳派生名）+ MATCH,<链组> + 复制 / 最小 dns（强制 enable、移除 listen）+ 随机回环端口 / 新 Secret；geodata::ensure_installed；隐藏窗口真实 mihomo.exe 轮询 /version 6 s；逐跳前缀 / DNS / TLS 探测；经链 vs 直连出口 IP 对照，ipinfo.io → ip-api.com → api.ipify.org；DiagCore Drop 终止并删除目录；不改 config.yaml / override.yaml / DB）、detect_exit_ip / detect_exit_ip_with_manager（core / direct）、parse_ip_echo / extract_derived / probe_exit_ip / probe_http / probe_all_tcp / tcp_probe 与 6 项单测
│  └─ service.rs       compose_candidate_with_chains（供 profiles / rules / dns / tun / restore 共用）、get_chains_state、create_chain / update_chain / delete_chain / set_chain_enabled（override_lock → 规范化校验 → plan_chains → 仅运行配置变化时真实 mihomo -t → replace_chain_configs 事务 → 备份替换 config.yaml，失败回滚）
└─ security/
   ├─ mod.rs          安全模块入口（redact / credentials）
   ├─ redact.rs       统一脱敏：sanitize_log_line（ANSI/控制字符、已知 Secret、URL userinfo/敏感参数、敏感键值、Bearer token、2000 字符截断；P3-007-A 起键值边界含中文全角标点）+ sanitize_url（DB/IPC 展示用脱敏 URL）
   └─ credentials.rs  Windows DPAPI 当前用户加密（CryptProtectData/CryptUnprotectData + UI_FORBIDDEN），secrets/<ref>.bin 原子读写、引用名与大小校验、错误不含明文
```

### 日志管道（P1-005）

1. 核心 stdout/stderr 分别由读取线程按行读取。
2. 每行先经 `security::redact::sanitize_log_line(raw, known_secrets)`：去除 ANSI/控制字符 → 替换当前 Secret 为 `***` → 脱敏 URL 用户信息、敏感键值（token/secret/password/authorization/cookie/...）、独立 Bearer token → 截断到 2000 字符。
3. `LogStore::record`：追加写入 `<data_dir>/mihomo/logs/core.log`（UTF-8 文本，超 2 MiB 轮转为 `core.log.1`），同时进入内存环形缓冲；写失败记录 `fileError` 并继续保留内存数据。
4. 前端通过 `get_mihomo_logs(limit)` 读取内存缓冲快照（`MihomoLogsReport`，含 `entries`、`totalBuffered`、`limit`、`logFilePath`、`logFileSizeBytes`、`logFileError`、`capturedAtMs`）；只读内存，不解析历史文件（I-011）。

### IPC 契约（P4-001）

| 命令 | 入参 | 返回 | 说明 |
|---|---|---|---|
| `get_app_info` | 无 | `AppInfo { name, version, phase, os, arch, debug }` | 编译期元数据 + 运行平台 |
| `get_backend_health` | 无 | `BackendHealth { status: "ok", service, uptimeSecs }` | 后端进程真实运行时长 |
| `get_mihomo_core_info` | 无 | `MihomoCoreInfo { status, available, expectedVersion, version, versionLine, tags, path, binarySizeBytes, sha256, checksumOk, sourceUrl, message }` | 核心二进制真实检测；非就绪时通过 `status`/`message` 描述，不执行未通过校验的文件 |
| `get_mihomo_ports` | 无 | `MihomoPorts { http, socks, mixed, controller }` | 当前端口配置（P1 固定默认值） |
| `check_mihomo_ports` | 无 | `PortCheckReport { allAvailable, items: [{ role, port, available, message }] }` | 对默认端口做真实 `127.0.0.1` bind 探测 |
| `prepare_mihomo_config` | 无（后端用 `AppHandle` 解析数据目录） | `MihomoConfigInfo { configPath, workingDir, generated, ready, ports, controllerListen, mode, logLevel, portCheck, message }` | 生成/更新运行配置并检查端口；**不返回 Secret** |
| `start_mihomo` | 无（`AppHandle` 解析数据目录） | `AppResult<MihomoStatus>` | 校验核心 → 写配置 → 检查端口 → 隐藏窗口启动；500 ms 内立即退出返回带脱敏日志的错误；已运行时返回错误 |
| `stop_mihomo` | 无 | `AppResult<MihomoStatus>` | 强制终止并等待退出（幂等：未运行直接返回状态）；`lastExit.unexpected=false` |
| `get_mihomo_status` | 无 | `MihomoStatus { running, pid, startedAtMs, uptimeSecs, workingDir, configPath, controllerListen, lastExit }` | 当前运行状态与最近一次退出信息（`lastExit { timestampMs, exitCode, unexpected, message, recentLogs }`）；不含 Secret |
| `get_mihomo_runtime_status` | 无（`AppHandle` 解析托管状态） | `MihomoRuntimeStatus { processRunning, ready, controllerReachable, pid, uptimeSecs, controllerListen, version, meta, versionMatchesExpected, config, checkedAtMs, message }` | async；进程未运行时不发请求；仅 Rust 侧携带 Secret 访问回环 `/version`、`/configs`（config 为白名单字段子集）；`ready` 要求进程存活且两接口均成功；失败走 `message`，返回与错误均不含 Secret |
| `get_mihomo_logs` | `limit?: number`（缺省 200，0 取默认，上限 500） | `MihomoLogsReport { entries: [{ seq, timestampMs, stream: "stdout"\|"stderr", message }], totalBuffered, limit, logFilePath, logFileSizeBytes, logFileError, capturedAtMs }` | 同步返回内存环形缓冲最近 `limit` 条（已脱敏），并附带落盘文件路径/大小与落盘错误；不读取历史文件 |
| `list_profiles` | 无 | `ProfileSummary[]`（按 `createdAt`、插入顺序升序） | 配置元数据列表；`ProfileSummary` 为 camelCase，含 `hasCredential`，**不含** `credentialRef` |
| `rename_profile` | `id: string`, `name: string` | `ProfileSummary` | 名称 trim 后 1–120 字符；空名/超长/不存在返回可读错误 |
| `delete_profile` | `id: string` | `DeletedProfile { id, filePath: string \| null, restartRequired: boolean }` | 启用中的配置先回退最小托管配置再删除记录、源文件目录与 DPAPI 密文；核心运行中且配置变化时 `restartRequired=true` |
| `import_local_profile` | `name: string`, `content: string` | `ProfileSummary` | 校验名称、≤5 MiB、YAML 顶层映射与结构；原文写 `profiles/<id>/source.yaml`；错误前缀「配置错误：」 |
| `import_remote_profile` | `name: string`, `url: string`, `autoUpdateInterval?: number`（缺省沿用服务端默认） | `ProfileSummary` | async；仅 http/https，下载 ≤5 MiB / ≤5 重定向 / 超时，结构校验后入库；完整 URL 经 DPAPI 存 `secrets/sub-<uuid>.bin`，`sourceUrl` 为脱敏地址；失败不落库 |
| `enable_profile` | `id: string` | `ProfileMutationResult { profile, restartRequired, runtimeConfigChanged }` | 合成 → 候选 `mihomo/config.yaml.candidate` → 真实 `mihomo -t` → 备份当前 `config.yaml` → 原子替换；失败保留旧配置；`restartRequired = 核心运行中 && 运行配置变化`；事务停用其它配置 |
| `disable_profile` | `id: string` | `ProfileMutationResult` | 停用配置；若原为启用配置，运行配置回退最小托管配置（同样校验/备份/替换） |
| `refresh_profile` | `id: string` | `ProfileMutationResult` | async；仅远程配置；单飞；DPAPI 解密 URL → 下载 → 结构校验 →（启用配置重新合成/校验/替换并回滚保护）→ 更新 `source.yaml`、`lastUpdatedAt`、清 `lastError`；失败保留旧源/旧配置并写脱敏 `lastError` |
| `list_config_backups` | 无 | `ConfigBackupEntry[] { fileName, sizeBytes, createdAtMs }` | `mihomo/backups/config-<ms>.yaml`，最新在前，最多 5 份 |
| `restore_config_backup` | `fileName: string` | `ConfigRestoreResult { restoredFrom, restartRequired }` | 校验文件名/存在性 + 真实 `mihomo -t`；先备份当前配置再原子替换；与当前内容相同则跳过替换 |
| `get_mihomo_proxies` | 无（`AppHandle` 解析数据目录） | `MihomoProxiesView { running, ready, mode, groups: [{ name, type, now, all, selectable }], nodes: [{ name, type, server, port, delayMs, alive, udp }], updatedAtMs, message }` | 仅经 Rust 读取 `/proxies` 白名单字段并可选用静态 `proxies` 的 `server/port`；排除 `GLOBAL` 与内置策略；仅 `Selector` 组 `selectable=true`；未运行 / 未就绪时不发请求、返回空组与空节点 + 可读 `message`；不含 Secret 与节点凭据 |
| `test_proxy_delay` | `name: string`, `url?: string`, `timeoutMs?: number`（1000–10000，默认 5000；url 默认 `http://www.gstatic.com/generate_204`） | `AppResult<ProxyDelayResult { name, ok, delayMs, error, testedAtMs, url }>` | 核心侧 `GET /proxies/{name}/delay` 真实测速（节点 / 组均可）；超时与失败以 `ok=false` + 分类后可读 `error` 返回；非法参数 / 未运行返回 `AppError::Proxy`；不伪造延迟 |
| `test_proxies_delay` | `names: string[]`（1–200）, `url?: string`, `timeoutMs?: number` | `AppResult<ProxyDelayBatchResult { results: ProxyDelayResult[], url, timeoutMs, testedAtMs }>` | 并发上限 4（`Semaphore`），结果顺序与 `names` 一致，单项失败隔离；空列表 / 超 200 / 非法名称、URL、超时返回可读错误 |
| `select_proxy` | `group: string`, `name: string` | `AppResult<MihomoProxiesView>` | 读取确认组存在且为 `Selector`、目标在 `all` 内 → 必要时 `PUT /proxies/{group}`（UTF-8 JSON，路径编码）→ 重读确认 `now == name` 并返回最新视图；非 Selector / 非成员 / 组不存在 / 核心拒绝均返回可读错误；持久化交核心 `store-selected` |
| `get_system_proxy_status` | 无（`AppHandle` 解析托管状态） | `SystemProxyStatus` | async；只读查询当前用户注册表与本应用接管状态；`coreRunning/coreReady` 来自 `runtime::query_runtime`；不回传 `AutoConfigURL` 原文（仅 `hasAutoConfigUrl`）；`currentProxyServer` 脱敏且 ≤256 字符；损坏状态返回 `conflict=true, managedByApp=true` 并提示放弃接管 |
| `enable_system_proxy` | 无（`AppHandle`） | `AppResult<SystemProxyStatus>` | async；要求核心运行且 Controller 就绪（否则「系统错误：Mihomo 核心未运行… / 尚未就绪…」）；目标 `127.0.0.1:<运行时 mixedPort 或默认 7893>`；首次先写状态文件快照（含 `AutoConfigURL` 存在性）再写注册表；当前等于 applied 时幂等；外部修改 / 损坏状态拒绝且不覆盖；有 PAC 被临时清空时 `disabledAutoConfig=true` 与提示 |
| `disable_system_proxy` | 无（`AppHandle`） | `AppResult<SystemProxyStatus>` | async；未受管幂等返回；当前等于 applied 时按快照精确恢复（写回存在的原值 / 删除原本不存在的键 / 恢复 PAC）并删状态文件；已被外部修改时不写注册表并返回 `conflict=true` 状态；损坏状态返回错误引导放弃接管 |
| `forget_system_proxy_management` | 无（`AppHandle`） | `AppResult<SystemProxyStatus>` | async；放弃接管：仅删除状态文件，不修改注册表，返回最新状态 |

| `get_rules_state` | 无（`AppHandle`） | `RulesState { rules: RoutingRule[], processRules: ProcessRule[], subscriptionRules: string[], policyOptions: string[], activeProfileName: string \| null, coreRunning, processFindMode: "strict"\|"always"\|"off"\|string, processRuleLimit: 200, restartRequired, updatedAtMs }` | 当前用户普通规则（按生效排序）、进程规则（按 sort_order）、当前启用配置订阅规则（只读）、策略建议（不含 Secret）、合并运行配置的 `find-process-mode`（缺省 `strict`）、进程规则上限与期望合成 vs 现有配置的 `restartRequired` |
| `create_routing_rule` | `ruleType: string`, `payload: string`, `policy: string`, `enabled?: boolean`, `noResolve?: boolean` | `AppResult<RuleChangeResult { state: RulesState, runtimeConfigChanged, restartRequired }>` | 校验 → 重复检查 → 单 `MATCH` 检查 → 上限检查 → 物化 + 真实 `mihomo -t` → 提交；失败不改 DB / 覆写 / 运行配置 |
| `update_routing_rule` | `id: string` + 同上字段 | `AppResult<RuleChangeResult>` | 可修改类型、匹配内容、策略、启用状态与 `no-resolve`；规则不存在返回可读错误 |
| `delete_routing_rule` | `id: string` | `AppResult<RuleChangeResult>` | 删除规则并重写排序；经真实校验后提交 |
| `set_routing_rule_enabled` | `id: string`, `enabled: boolean` | `AppResult<RuleChangeResult>` | 停用 / 启用规则；停用后不再物化到 `override.yaml` / 运行配置 |
| `reorder_routing_rules` | `ids: string[]` | `AppResult<RuleChangeResult>` | 要求为当前全部规则 id 的无重复排列；按新顺序写 `sort_order`；启用规则顺序变化才触发运行配置重写 |
| `import_routing_rules` | `content: string` | `AppResult<RuleImportResult { state: RulesState, runtimeConfigChanged, restartRequired, imported, skipped }>` | 文本 / YAML 列表整批解析（任一非法行整批拒绝并给出行号）；按类型分流写入 `process_rules` 与 `routing_rules`；重复与多余 `MATCH` 计入 `skipped`；规则合计 ≤2000、进程规则 ≤200 |
| `export_routing_rules` | 无 | `AppResult<RuleExportResult { content, ruleCount, exportedAtMs }>` | 仅包含已启用规则，按生效顺序（进程规则 → 普通规则 → `MATCH`）生成带注释头与 `- TYPE,payload,policy` 行的可再导入文本 |
| `validate_rules_config` | 无（`AppHandle`） | `AppResult<RuleValidationResult { valid, message: string \| null, checkedAtMs }>` | 用当前规则合成候选写入 `config.validate.yaml` 并执行真实 `mihomo -t` 后删除，不修改任何配置 / 数据库 |
| `get_dns_state` | 无（`AppHandle`） | `AppResult<DnsState { overrideEnabled, settings: DnsSettings, activeProfileName: string \| null, subscriptionDnsPresent, coreRunning, restartRequired, updatedAtMs }>` | 读取 `override.yaml` 的 `dns` 段（未启用返回默认表单值）、当前启用配置名与订阅原文是否自带 `dns`、核心运行与重启需求；不含 Secret / 配置原文 |
| `save_dns_settings` | `settings: DnsSettings`（camelCase） | `AppResult<DnsSaveResult { state, runtimeConfigChanged, restartRequired }>` | 校验 → 渲染 `override.yaml` `dns` 段（保留 `rules` / 其它顶层键 / dns 未知子键，恒写 `enable: true`、`fallback-filter.geoip: false`）→ 合成 → 仅配置变化时真实 `mihomo -t` → 原子写覆写并备份替换运行配置；失败回滚并返回可读错误 |
| `clear_dns_override` | 无（`AppHandle`） | `AppResult<DnsSaveResult>` | 仅移除 `override.yaml` 的 `dns` 段，保留规则等其它键（无剩余键删文件）；经真实校验后替换运行配置（无 `dns` 段）；失败回滚 |
| `diagnose_dns` | `domain: string`, `recordType?: string`（A / AAAA / CNAME / TXT / MX / NS，缺省 A） | `AppResult<DnsDiagnosisReport { domain, recordType, ok, checkedAtMs, durationMs, queryLatencyMs: number \| null, dnsStatus: number \| null, dnsStatusText, answers: [{ name, recordType, ttl: number \| null, data }], matchedPolicy: { pattern, servers } \| null, policyNote, fakeIp: { modeEnabled, appliesToQuery, range, filterPattern, observedIp, observedInRange, probeChecked, probeError, note }, context: { source, overrideEnabled, enhancedMode, listen, fakeIpRange, coreRunning, restartRequired, note }, error: string \| null, summary }>` | async；P4-003：输入校验 → 读 DNS 状态快照 → 主核心运行经运行中核心 `/dns/query`（`config_modified_after_start` 时按启动后最早备份恢复运行配置做静态判定），否则经独立临时诊断核心（`dns` 缺失 / 未启用返回结构化失败不启进程）→ 命中策略静态匹配 + Fake-IP 判定与回环 UDP A 实测 → 写 `DnsDiagnosisStore`；只读配置 / 数据库，不含 Secret / 凭据 |
| `list_local_processes` | 无 | `AppResult<LocalProcessList { processes: [{ name, path: string \| null, pid }], scannedAtMs }>` | 真实枚举本机运行进程（Toolhelp32 + 完整路径），按小写名称 / 路径去重排序；受保护进程 `path=null`；失败返回可读错误，不伪造列表 |
| `create_process_rule` | `ruleType: string`, `processName: string`, `processPath?: string`, `policy: string`, `enabled?: boolean` | `AppResult<RuleChangeResult { state: RulesState, runtimeConfigChanged, restartRequired }>` | 仅 `PROCESS-NAME` / `PROCESS-PATH`；字段校验与重复检查 → `override.yaml`（进程规则最先）→ 合成 → 仅运行配置差异变化时真实 `mihomo -t` → 单事务提交；失败不改库 / 覆写 / 运行配置 / 备份 |
| `update_process_rule` | `id: string` + 同上字段 | `AppResult<RuleChangeResult>` | 可修改匹配方式、进程名 / 路径、策略、启用状态；规则不存在 / 重复 / 校验失败返回可读错误 |
| `delete_process_rule` | `id: string` | `AppResult<RuleChangeResult>` | 删除并重排进程规则顺序，经同一提交流程 |
| `set_process_rule_enabled` | `id: string`, `enabled: boolean` | `AppResult<RuleChangeResult>` | 停用后不再物化到 `override.yaml` / 运行配置；启用时排入进程规则 `sort_order` |
| `reorder_process_rules` | `ids: string[]` | `AppResult<RuleChangeResult>` | 要求为当前全部进程规则 id 的无重复排列；按新顺序写 `sort_order` 并重写运行配置（如变化） |
| `get_tun_state` | 无（`AppHandle` 解析托管状态） | `AppResult<TunState { platformSupported, configured, active, coreRunning, coreElevated, adapterPresent, adapterIfIndex, routeActive, residualDetected, uiElevated, canRequestElevation, deviceName, stack, dnsHijack: string[], coreAvailable, wintun: WintunStatus { driverInstalled, driverPath, message }, recoveryNotice: string \| null, message: string \| null, updatedAtMs }>` | async；只读探测系统 Wintun 驱动 / 适配器（仅 `OperStatus == Up`）/ IPv4 默认路由、权限与配置状态；不含 Secret 与配置原文 |
| `enable_tun` | 无（`AppHandle` 解析托管状态） | `AppResult<TunState>` | async；明确确认后请求管理员授权（`ShellExecuteExW("runas")` 启动提权 helper）；固定 TUN 段物化 `override.yaml` 并真实 `mihomo -t`、备份替换 `config.yaml`；停止旧核心 → 提权核心 → 20 s 内等待核心存活 + 日志无 `Start TUN listening error` + 适配器 Up + 默认路由指向 TUN；失败回滚覆写 / 运行配置并尽力恢复旧核心，返回可读错误；取消授权返回可读错误 |
| `disable_tun` | 无（`AppHandle` 解析托管状态） | `AppResult<TunState>` | async；移除 `tun` 覆写并校验安装 → 停止提权核心 → 原本运行时重启普通核心（回收管理员权限）→ 5 s 内等待适配器 / 路由消失（超时以 message 提示）；未启用时幂等返回当前状态 |

| `get_basic_settings_state` | 无 | `AppResult<BasicSettingsState { closeBehavior: "exit"\|"minimize"\|"minimize_to_tray", autostart: AutostartStatus { supported, enabled, matchesCurrent, stale, valueName, registryKey, entryCommand, expectedCommand, currentExe, startupArg, error }, launch: LaunchInfo { launchedViaAutostart, startedMinimized, launchFlags }, startupArgs: StartupArgInfo[], trayAvailable, message, updatedAtMs }>` | 只读组合关闭行为（进程内 / SQLite）、当前用户 Run 开机启动真实状态（每次读注册表并与当前 exe 比对）、本次启动参数与支持参数说明、真实托盘可用性（`trayAvailable = TrayState::is_available()`，P3-006）；`MinimizeToTray` 且托盘不可用时 `message` 提示按最小化主窗口处理；不含凭据 |
| `save_basic_settings` | `settings: BasicSettings { closeBehavior }` | `AppResult<BasicSettingsState>` | 关闭行为写 SQLite `app_settings` key `basic_settings`（`deny_unknown_fields`，接受 `minimize_to_tray`）成功后更新进程内状态并立即影响窗口关闭事件；失败返回「基础设置错误：…」 |
| `set_autostart_enabled` | `enabled: boolean` | `AppResult<BasicSettingsState>` | 启用 / 修复：写入 `"<当前 exe>" --autostart` 并回读校验（已一致幂等；读取失败仍尝试覆盖修复损坏类型）；关闭：删除值并回读确认；返回最新完整状态；失败保留原值并返回可读错误 |
| `get_tray_state` | 无（`AppHandle`） | `AppResult<TraySnapshot { available, tooltip, coreStatusLabel, coreActionLabel, coreActionEnabled, proxyStatusLabel, proxyActionLabel, proxyActionEnabled, lastError: string \| null, updatedAtMs }>` | async 只读：实时调用 `get_system_proxy_status` 组合 `TrayState` 的可用性 / 最近托盘操作错误构建快照；不修改托盘、不含敏感信息；用于诊断与端到端验证，前端不轮询（P3-006） |
| `get_maintenance_state` | 无（`AppHandle` 解析托管状态 / 数据库） | `AppResult<MaintenanceState { appDataDir, configVersionDir, maxConfigVersions: 10, maxConfigBackupBytes: 33554432, currentSummary: ConfigSummary { profileCount, routingRuleCount, processRuleCount, overridePresent, missingSourceCount }, versions: ConfigVersionEntry[] { fileName, createdAtMs, sizeBytes, appVersion, summary }, updatedAtMs }>` | 只读：当前逻辑配置摘要（计数 + `override.yaml` 存在 + 原文缺失数）+ 本地版本列表（严格命名、倒序、取实际大小）；不含密钥 / 原文（P3-007-A） |
| `create_config_backup` | 无（`AppHandle` 解析托管状态 / 数据库） | `AppResult<ConfigBackupCreateResult { version: ConfigVersionEntry, state: MaintenanceState }>` | 收集逻辑配置 → 序列化并校验 ≤32 MiB → 原子写 `config-version-<ms>.json` 与 `.meta.json` → 清理超出 10 份的最旧版本；失败不写 / 回滚并返回可读错误；备份含配置原文需妥善保管（P3-007-A） |
| `export_config_backup` | `fileName: string` | `AppResult<ConfigBackupExport { fileName, downloadName, content, sizeBytes, createdAtMs, summary }>` | 只读：要求严格 `config-version-<毫秒>.json`（拒绝路径分隔符 / `..` / `.meta.json` / 无效名），返回与磁盘一致的包内容与 `lanbridge-config-backup-<UTC>.json` 下载名；不新增 / 修改版本（P3-007-A） |
| `delete_config_backup` | `fileName: string` | `AppResult<MaintenanceState>` | 校验文件名后删除对应包与 `.meta.json`（meta 缺失不报错），返回最新状态；不存在 / 无效名返回可读错误（P3-007-A） |
| `export_diagnostics` | 无（`AppHandle`） | `AppResult<DiagnosticsExport { fileName, content, byteSize, lineCount, generatedAtMs }>` | async 只读：汇总只读状态与最近 100 条核心日志生成脱敏文本（固定分节、白名单字段、`%USERPROFILE%` 替换、日志行二次脱敏）；不落盘、不修改配置 / 注册表 / 核心；不输出订阅 URL / 凭据 / Secret / 配置与规则原文 / DNS 服务器与策略服务器地址 / 注册表原始代理值（P3-007-A；P4-003 的 `[DNS 诊断]` 输出最近一次诊断摘要，命中策略只输出模式） |
| `restore_config_from_backup` | `request: RestoreConfigRequest { sourceKind: "version" \| "file", fileName: string, content?: string, mode: "replace" \| "merge" }` | `AppResult<ConfigRestoreOutcome { sourceLabel, mode, snapshot: ConfigVersionEntry, summary: ConfigSummary, warnings: string[], runtimeConfigChanged, restartRequired, state: MaintenanceState, restoredAtMs }>` | 从本地版本（严格文件名）或备份文件文本恢复；先全量校验 + 真实 `mihomo -t` 候选校验（失败不建快照、不改任何数据 / 文件 / 数据库 / 版本）；通过后创建 `pre_restore` 快照、单事务替换数据库、原子写原文 / 覆写并安装运行配置，失败回滚（附「已回滚本次恢复」）；replace 成功后清理旧凭据密文；凭据不可恢复 / 原文缺失 / TUN 段移除 / 合并保留项以 `warnings` 返回；核心运行中不停止 / 重启核心，`restartRequired = 核心运行且运行配置变化`；成功后同步关闭行为并返回最新 `state`（P3-007-B） |
| `reset_app_data` | `scope: "config" \| "all"` | `AppResult<AppResetResult { scope, snapshot: ConfigVersionEntry \| null, coreStopped, state: MaintenanceState, warnings: string[], completedAtMs }>` | 分级重置：先清 TUN 段（尽力）→ 条件恢复系统代理（冲突 / 损坏 / 失败记 warning）→ 停止核心（失败中止不改数据），再经真实 `mihomo -t` 校验最小配置（`config` 复用 Secret / `all` 换新 Secret）；`config` 创建 `pre_reset` 快照后清空配置数据并保留本地版本 / 运行配置备份 / 核心日志 / 缓存 / GeoData；`all` 不建快照，额外清空版本目录、运行配置备份、核心日志（内存 + 磁盘）、`cache.db`、`config.yaml`、TUN helper 残留、`system_proxy_state.json` 并保留 GeoData；无效 scope 返回「维护错误：重置范围无效（仅支持 config / all）」；成功后同步关闭行为并返回最新 `state`（P3-007-B） |
| `get_chains_state` | 无（`AppHandle`） | `AppResult<ChainState { chains: ChainView[], availableProxies: ChainProxyOption[], activeProfileName: string \| null, coreRunning, restartRequired, chainLimit, maxHops, updatedAtMs }>` | 只读：链路列表（`id` / `name` / `enabled` / `hops` / `exitNode` / `groupName` / `effective` / `warning` / `missingRefs` / 时间戳）+ 当前可用节点（仅名称与类型）+ 核心 / 重启状态 |
| `create_chain` | `name: string`, `hops: string[]`, `exitNode: string`, `enabled?: boolean` | `AppResult<ChainChangeResult { state: ChainState, runtimeConfigChanged, restartRequired }>` | 新增链路；启用时校验引用节点与派生名冲突；真实 `mihomo -t`、事务与文件替换失败回滚 |
| `update_chain` | `id: string` + 同上字段 | `AppResult<ChainChangeResult>` | 编辑名称 / 上游顺序 / 出口节点 / 启用状态；启用时严格校验引用；失败零副作用 |
| `delete_chain` | `id: string` | `AppResult<ChainChangeResult>` | 删除链路并重写运行配置 |
| `set_chain_enabled` | `id: string`, `enabled: boolean` | `AppResult<ChainChangeResult>` | 启用时校验引用节点存在；停用不因引用缺失阻止 |
| `diagnose_chain` | `chainId: string` | `AppResult<ChainDiagnosis { chainId, chainName, groupName, checkedAtMs, durationMs, ok, summary, hops: ChainDiagHop[], dns: ChainDiagDns, tls: ChainDiagTls, exitIp: ChainDiagExitIp { viaChain, direct, differs }, logs: ChainDiagLogEntry[] }>` | async；真实独立临时 Mihomo 诊断（不写运行配置 / 覆写 / DB、不影响主核心）；停用 / 引用缺失 / 派生名冲突返回 `ok=false` 结构化结果且不启动进程；逐跳 TCP / 前缀路径、DNS、TLS、经链 vs 直连出口 IP；日志 / 错误不含凭据与 Secret（P4-002） |
| `detect_exit_ip` | 无（`AppHandle` 解析托管状态） | `ExitIpReport { ip: string \| null, source: "core" \| "direct", target: string \| null, latencyMs: number \| null, checkedAtMs, message: string \| null }` | async；核心就绪时经 `127.0.0.1:<mixedPort>` 真实请求回显端点（`source="core"`），核心未运行 / 未就绪时直连检测（`source="direct"` 并在 `message` 说明）；依次尝试 `https://ipinfo.io/ip`、`http://ip-api.com/json/?fields=query`、`https://api.ipify.org/?format=json`；失败返回可读 `message` 与 `ip=null`（P4-002） |

### 安全配置

- `capabilities/default.json`：仅 `core:default`，不开放 shell / fs / http 等插件权限；无 `tauri-plugin-opener`。
- `tauri.conf.json`：`app.security.csp` 与 `devCsp` 均显式配置；窗口 label `main`。
- 依赖：`tauri 2`（P3-006 启用 `tray-icon` / `image-png` features 以创建原生托盘与嵌入图标）、`serde`、`serde_json`、`thiserror 2`、`tokio 1`、`sha2 0.10`、`getrandom 0.2`、`reqwest 0.12`（`default-features = false`，`json` + `rustls-tls` + `system-proxy`，P1-004 起用于 Controller API / P2-002 用于订阅下载，见 D-006、D-011、D-021、D-024）、`rusqlite 0.44`（`bundled`，内置 SQLite，P2-001 起）、`uuid 1.30`（`v4`，P2-001 起）、`serde_yaml_ng 0.10`（有序 YAML 解析 / 输出，P2-002 起）、`windows-sys 0.101`（仅 Windows：DPAPI / LocalFree，P2-002 起；P2-004 增加 `Win32_System_Registry` / `Win32_Networking_WinInet`；P1-006 增加 `Win32_System_JobObjects` / `Win32_System_Threading`；P3-003 增加 `Win32_System_Diagnostics_ToolHelp`；P3-004 增加 `Win32_UI_Shell` / `Win32_NetworkManagement_IpHelper` / `Win32_NetworkManagement_Ndis` / `Win32_Networking_WinSock` / `Win32_UI_WindowsAndMessaging` 等）；未引入 `tauri-plugin-sql`。

## 4. 数据流（P0 示例：后端状态展示）

1. `TopBar` / `DashboardPage` 调用 `useAppInfo()` → `services/tauri.ts#getAppInfo()` → `invoke("get_app_info")`。
2. Rust `commands::app::get_app_info` 返回 `AppInfo`。
3. 浏览器环境（`pnpm dev` 直接打开）无 `__TAURI_INTERNALS__`，`services/tauri.ts` 抛出可读错误，UI 显示"后端未连接"，不做伪成功。

### 运行状态查询（P1-004 后端 + P1-005 前端已接入）

1. 前端调用 `get_mihomo_runtime_status` → Rust `runtime::query_runtime`。
2. 进程未运行：直接返回 `processRunning=false, ready=false, message="Mihomo 核心未运行"`，不发 HTTP。
3. 进程运行中：从进程管理器内部取监听地址与 Secret，向 `http://127.0.0.1:<controller>` 发送带 `Authorization: Bearer` 头的 `/version`、`/configs`；`/configs` 只解析白名单字段。
4. 合并为不含 Secret 的 `MihomoRuntimeStatus`；失败后复查进程状态，避免核心刚退出时的误导提示。

### 仪表盘控制与日志（P1-005 前端数据流）

1. `CoreControlCard` 读取 `useMihomoStatus()`（2s）与 `useMihomoRuntime()`（2.5s）；启动/停止按钮调用 `useStartMihomo()` / `useStopMihomo()`，成功后 `onSettled` 只 invalidate `["mihomo","status"|"runtime-status"|"logs"]`，不触发核心二进制 SHA-256 重检。
2. `RecentLogsCard`（仪表盘，12 条）与 `LogsPage`（500 条）读取 `useMihomoLogs()`（2s，可手动关闭自动刷新），数据直接来自 `get_mihomo_logs`。
3. 所有失败通过 `getErrorMessage` 转为可读文案展示，不伪造成功状态。

### 配置导入 / 合并 / 自动更新数据流（P2-002 已接入）

1. 应用启动：`lib.rs` 的 `setup` 解析 `app_data_dir` → `Database::open`（创建目录与 `lanbridge.db`、WAL / foreign_keys、执行内嵌迁移）→ `reconcile_startup_config`（存在启用配置时尽力重新合成 `config.yaml`，失败不阻断）→ `app.manage(Database)` → 启动后台 `auto_update_loop`（60s）。数据目录或数据库失败时启动中止并给出可读错误。
2. 前端经 `services/tauri.ts` → `use-profiles` 调用命令；命令层只做参数解析与编排，业务逻辑在 `profiles::service`，SQL 与事务在 `database::profiles`。仓储返回内部 `ProfileRecord`（含 `credential_ref`），命令层转为 `ProfileSummary`（仅 `hasCredential`）后返回。
3. 导入：本地内容来自页面 `<input type="file">` 的 `selected.text()`；远程由 `profiles::remote::download_text` 下载。两者都经 `validate_import_content`（5 MiB + YAML 解析 + 结构校验）后入库并原子写 `profiles/<id>/source.yaml`；远程额外把完整 URL 经 DPAPI 写入 `secrets/sub-<uuid>.bin`，仅脱敏 URL 入库。
4. 启用：`compose_runtime_config(source.yaml, custom/override.yaml, ManagedRuntime)` 生成候选 → 写 `mihomo/config.yaml.candidate` → `validate_with_mihomo` 调真实 `mihomo -t` → 通过后备份当前 `config.yaml` 到 `mihomo/backups/` → 原子 rename 替换 → 事务停用其它配置并启用目标；失败删除候选并返回脱敏的关键错误行。核心启动流程（`process.rs` / `prepare_mihomo_config`）通过 `ensure_runtime_config` 复用已有合法配置，不会覆盖合并结果。
5. 刷新 / 自动更新：`refresh_profile` 与后台 `auto_update_tick` 共用 `refresh_inner`；单飞保证同一配置不并发；启用配置刷新成功且运行配置变化时更新 `source.yaml` 与 `config.yaml`（失败回滚源文件）；失败写脱敏 `last_error`。后台循环仅刷新远程、已启用、间隔 >0 且到期的配置；核心运行中不自动重启核心，`restartRequired` 由前端提示用户到仪表盘重启。
6. 恢复 / 停用 / 删除：均走同一校验与备份替换流程；删除启用配置先回退最小托管配置，再清理记录、`profiles/<id>` 与 `secrets/<ref>.bin`。
7. 错误统一经 `AppError` 输出可读中文（「配置错误：…」/「数据错误：…」），不包含完整 URL、凭据、Secret 配置原文或 SQL 参数；前端通过 `getErrorMessage` 展示。

### 代理读取、延迟测试与切换数据流（P2-003 已接入）

1. `ProxiesPage` 通过 `useMihomoProxies()` 每 3 s 调用 `get_mihomo_proxies` → Rust `mihomo::proxies::query_proxies`。
2. Rust 先确认核心进程与内部凭据（`resolve_client`）；未运行时直接返回 `running=false, ready=false, message="Mihomo 核心未运行"`，不发起任何 HTTP 请求。运行中时并发读取 Controller `/proxies`（白名单字段）与 `/configs`（mode），读取 `mihomo/config.yaml` 静态 `proxies` 的 `name/server/port` 补充端点，过滤内置项后返回 `MihomoProxiesView`；任一步失败复查进程状态并返回空视图 + 脱敏原因。
3. 单节点 / 批量测速：前端 `useTestProxyDelay` / `useTestProxiesDelay` → Rust 校验名称、URL、超时 → 批量时 `Semaphore(4)` 并发调用 Controller `/proxies/{name}/delay`（URL path segment 编码、查询参数编码）→ 返回逐项 `ProxyDelayResult`（毫秒或超时/失败原因）；前端仅在当前会话显示测速结果并在 `onSettled` 刷新视图，核心未就绪即清空。
4. 切换：`useSelectProxy` → `select_proxy` 读取 `/proxies` 校验组与成员 → `PUT /proxies/{group}`（UTF-8 JSON）→ 重新读取完整视图确认 `now` 已变为目标 → 返回最新视图供前端直接写入缓存并刷新运行状态。
5. 选择持久化由 Mihomo `profile.store-selected: true` 写 `<app_data_dir>/mihomo/cache.db` 完成；应用不写 SQLite、不保存选择副本。

### 系统代理管理与恢复数据流（P2-004 已接入）

1. `SettingsPage` 的系统代理区块与仪表盘 `SystemProxyCard` 均通过 `useSystemProxyStatus()`（2.5s）调用 `get_system_proxy_status` → Rust `SystemProxyManager::status(core)`。
2. `status` 读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings`（`WindowsRegistryBackend`）与 `<app_data>/system_proxy_state.json`，计算 `enabled / appliedActive / conflict / disabledAutoConfig / hasAutoConfigUrl` 等；无状态文件时 `canEnable = core.ready`；受管时 `canEnable = core.ready && !conflict && !appliedActive`、`canDisable = !conflict`；损坏状态文件视为冲突并禁止启用 / 关闭。
3. 启用：`useEnableSystemProxy()` → `enable_system_proxy` → 校验核心运行 / 就绪 / 回环地址 → 首次快照（`backup` 4 键存在性 + 值）写状态文件 → 写 `ProxyEnable=1`、`ProxyServer=127.0.0.1:<mixed>`、`ProxyOverride=localhost;127.*;<local>`、删除 `AutoConfigURL` → `InternetSetOptionW` 通知 → 返回新状态；重复启用且当前等于 applied 幂等；外部修改返回可读错误。`matches_applied` 对 `ProxyOverride` 按绕过项集合包含判定（`override_covers_applied`，容忍安全控件追加的额外绕过项；缺项 / 替换仍判冲突，P2 验收 D-028）。
4. 关闭 / 放弃接管：`disable_system_proxy` 仅在当前等于 applied 时按快照精确恢复（保留 / 删除键、PAC 恢复）并删状态文件；`forget_system_proxy_management` 仅删状态文件；冲突时 UI 展示「放弃接管」与「重试」，不提供覆盖。
5. 生命周期：`stop_mihomo` 在终止核心前调用 `restore_before_core_stop()`；`RunEvent::Exit` 在 `shutdown()` 前调用 `restore_on_exit()`；两者仅当注册表仍等于 applied 时恢复；`setup` 执行 `startup_recovery()`：残留且匹配 applied → 恢复并清状态；已被修改 / 损坏 → 仅清状态不写注册表。
6. 状态文件 `<app_data>/system_proxy_state.json` 带 `version: 1`，原子写（临时文件 + rename）；不保存凭据或 PAC 内容。

### 规则管理与真实生效数据流（P3-001 已接入）

1. `RulesPage` 通过 `useRulesState`（8 s 轮询）调用 `get_rules_state`：Rust 读取 SQLite 规则、当前启用配置 `source.yaml` 中的订阅规则、运行配置中的策略名，并对比“当前期望合成结果 vs 现有 `config.yaml`”得到 `restartRequired`。
2. 任意写操作（新增 / 编辑 / 删除 / 启停 / 排序 / 导入）经 `rules/service.rs` 的全局 `rules_lock` 串行执行：变更 → 排序规范化 → 业务校验（重复、单 `MATCH`、2000 条上限）→ 渲染 `override.yaml` 的 `rules` 段（保留其它顶层键，启用普通规则按 `sort_order`，用户 `MATCH` 恒最后）→ 合成候选 `config.yaml.candidate` → 真实 `mihomo -t` → 通过后单事务替换 DB 规则、原子写 `override.yaml`、备份旧 `config.yaml` 并原子替换；任一步失败回滚 DB / 覆写并清理候选，旧运行配置保持不变。
3. `compose.rs` 合并规则顺序为：用户启用普通规则 → 订阅规则 → 用户启用 `MATCH`（若存在则过滤订阅中的 `MATCH`，不存在时不添加任何默认兜底）。核心运行时变更只标记 `restartRequired`，由用户点击「重启核心」执行 `stop_mihomo` → `start_mihomo` 后生效。
4. `validate_rules_config` 仅使用临时 `config.validate.yaml` 做真实校验并清理，不写 DB / 覆写 / 备份；导出由后端按已启用规则与生效顺序生成文本，前端仅提供复制 / 下载。
5. 无启用配置时规则仍可生效：停用 / 删除 / 启动对账合成运行配置时保留 `custom/override.yaml` 覆写层（无其它覆写键时删除）。

### DNS 与 Fake-IP 覆写数据流（P3-002 已接入）

1. `DnsSettingsSection` 通过 `useDnsState`（8 s 轮询）调用 `get_dns_state`：Rust 读取 `custom/override.yaml` 的 `dns` 段解析 `DnsSettings`（未配置时返回默认表单值并标记 `overrideEnabled=false`），同时读取当前启用配置名、订阅原文是否含 `dns` 键、核心运行状态与 `restartRequired`（核心运行且期望合成 ≠ 现有 `config.yaml` 或配置修改晚于启动）。
2. 保存（`save_dns_settings`）与关闭（`clear_dns_override`）共用 `commit_dns`，在 `profiles::service::override_lock()` 互斥下执行：应用层校验与规范化 → 读取旧 `override.yaml` → 仅替换 / 移除 `dns` 段（保留 `rules`、其它顶层键、`fallback-filter` 其它子键与 dns 非表单未知子键）→ 合成候选 → 仅当与现有 `config.yaml` 不同时执行真实 `mihomo -t`（`config.yaml.candidate`）→ 原子写 `override.yaml` → 备份并原子替换 `config.yaml`；任一步失败回滚覆写、清理候选并保留旧运行配置。
3. 物化 `dns` 固定写 `enable: true`、`listen`、`ipv6`、`enhanced-mode`、`fake-ip-range`、非空时的 `fake-ip-filter` / `default-nameserver` / `nameserver` / `fallback` / `nameserver-policy`，并恒写 `fallback-filter.geoip: false`（避免离线校验 / 启动触发 `geoip.metadb` 下载，保留其它 `fallback-filter` 键）；关闭覆写仅移除 `dns` 段，无剩余键删除 `override.yaml`。
4. 前端仅在未编辑时跟随最新后端状态初始化表单，编辑中不覆盖用户输入；保存 / 关闭 mutation `onSettled` invalidate 状态，核心运行中提示重启并经设置页「重启核心」按钮执行 `stop_mihomo` → `start_mihomo` 后生效。

### 进程分流数据流（P3-003 已接入）

1. `ProcessRulesSection` 打开本机进程选择面板时启用 `useLocalProcesses`（`["process","local"]`，`staleTime/gcTime: 0`，不轮询）→ `list_local_processes` → Rust `process::enumerate::enumerate_local_processes` 用 Toolhelp32 枚举 PID / 名称、`QueryFullProcessImageNameW` 取完整路径；受保护进程 `path: null` 时 UI 禁用「按完整路径匹配（PROCESS-PATH）」并提示权限不足，仍可按进程名创建。
2. 新增 / 编辑 / 启停 / 排序 / 删除经 `use-process-rules.ts` mutation → 对应命令 → `process/service.rs`，最终进入 `rules/service.rs::commit_rule_tables`（与普通规则 / DNS 共用 `override_lock()` 同一把锁）：变更 → 排序规范化（进程规则保持自身顺序重编号；普通规则在前、用户 `MATCH` 恒最后）→ 业务校验（进程表仅允许 `PROCESS-NAME` / `PROCESS-PATH`、路由表拒绝进程类型、去重、合计 ≤2000、进程 ≤200）→ 渲染 `override.yaml`（进程规则最先，保留 `dns` 与其它顶层键）→ 合成候选 `config.yaml.candidate` → 仅当与现有 `config.yaml` 有差异时执行真实 `mihomo -t` → 单事务替换两表 → 原子写 `override.yaml` → 备份并原子替换 `config.yaml`；失败回滚两表、旧覆写并清理候选。
3. 生效顺序（`compose.rs`）：启用的进程规则（`sort_order`）→ 用户启用的普通规则（`sort_order`）→ 订阅规则 → 用户启用的 `MATCH`。真实 Mihomo v1.19.35 在默认 `find-process-mode` 下即按进程名 / 路径匹配（大小写不敏感，路径需 Windows 反斜杠）；`get_rules_state.processFindMode` 反映合并运行配置的 `find-process-mode`（`off` 时前端告警说明进程规则不会命中，修改由用户在配置中自行处理）。
4. 前端 mutation `onSettled` invalidate `["rules"]` 即时刷新；核心运行中变更展示 `restartRequired` 提示与「重启核心」；本机进程查询不持久化、不缓存。

### TUN 模式数据流（P3-004 已接入）

1. `TunSettingsSection` 通过 `useTunState`（3 s 轮询）调用 `get_tun_state`（async）：Rust 读取 `custom/override.yaml` 的 `tun` 段（`configured`）、探测当前进程权限（`ui_elevated` / `can_request_elevation`）、核心进程与后端（`core_running` / `core_elevated`）、`GetAdaptersAddresses` 适配器（仅 `OperStatus == Up`，别名 `LanBridge` 优先 / 描述 `Meta Tunnel` 次选，`adapter_present` / `adapter_if_index`）与 `GetIpForwardTable2` 默认路由是否指向该适配器（`route_active`）、Wintun 驱动检查（`inspect_wintun`）与启动恢复提示（`recovery_notice`）；`active` = 配置启用 + 核心提权后端 + 适配器存在 + 默认路由在。
2. 启用：用户点击「启用 TUN 模式」→ 确认面板明确列出 UAC 授权 / helper 托管 / 适配器与 DNS 劫持 / `mihomo -t` 与回滚 / 关闭回收权限与异常退出 → `enable_tun`（async）：`tun/validate.rs` 物化固定 `tun` 段并保留其它顶层键 → 合成候选 → 真实 `mihomo -t` 通过 → 写 `override.yaml` 并备份替换 `config.yaml` → 停止旧核心 → `start_elevated` 经 `ShellExecuteExW("runas")` 启动 `lanbridge.exe --lanbridge-tun-helper <spec>`（helper 校验工作目录、Job Object 守护核心、输出追加 `logs/core.log`、周期检查 UI 进程句柄与停止事件）→ `wait_tun_ready` 20 s 内确认核心存活、日志无 `Start TUN listening error`、适配器 Up、默认路由指向 TUN；任一步失败回滚覆写 / 运行配置并尽力恢复旧核心，返回可读错误。
3. 关闭：`disable_tun`（async）移除 `tun` 段并校验安装 → 置停止事件停止提权核心（等待 helper 终态）→ 原本运行时经普通权限 `start` 重启核心（回收管理员权限）→ 5 s 内轮询适配器 / 路由消失（超时以 `message` 提示）。`stop_mihomo` 在终止提权核心前调用 `clear_tun_config_on_core_stop`，使后续普通启动不再启用 TUN；`RunEvent::Exit` 在 `shutdown()` 前调用 `clear_tun_on_exit` 静默移除 `override.yaml` 的 `tun` 段。
4. 异常退出 / 强杀 / 崩溃：helper 检测到 UI 进程句柄失效或停止事件后立即终止核心并写 `tun-helper-status.json = stopped`，系统适配器与路由随核心进程退出由 Wintun 回收；下次 `setup` 的 `recover_on_startup` 清理遗留 `tun` 覆写并经 `reconcile_startup_config`（运行配置仍含 TUN 时继续合成）清除 `config.yaml` 残留，同时写入 `TunNoticeState` 由设置页展示可关闭的恢复提示横幅。
5. `start_mihomo` 在运行配置启用 TUN 时自动走提权后端（`start_elevated`）；控制器 `PATCH /configs` 不用于 TUN 切换，所有 TUN 状态变化均经「`mihomo -t` 校验 + 备份替换 + 重启核心」路径。

### 基础设置数据流（P3-005 已接入）

1. 启动：`lib.rs::run` 在 helper 分支之后解析 `LaunchOptions`（`--autostart` / `--minimized`）；`setup` 中 `BasicSettingsManager::load(&database, launch_options)` 从 `app_settings` key `basic_settings` 读取 `{ "closeBehavior": "exit" | "minimize" }`（缺失 / 非法 JSON / 未知字段回退 `exit`），托管为状态；若 `minimized_on_launch()` 为真则把 `main` 窗口最小化（未就绪每 80 ms 重试，最多 20 次）。
2. 设置页 `BasicSettingsSection` 经 `useBasicSettings`（10 s 轮询与手动刷新）调用 `get_basic_settings_state`：Rust 实时读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `LanBridge` 值并与 `"<current_exe>" --autostart` 比对（`enabled / matchesCurrent / stale / entryCommand / expectedCommand / error`），组合关闭行为、本次启动信息（`launchedViaAutostart / startedMinimized / launchFlags`）、支持的启动参数列表与真实 `trayAvailable`（`TrayState::is_available()`，P3-006）。
3. 开机启动操作：点击启用 / 修复 / 关闭 → `set_autostart_enabled(enabled)` → `system::autostart::set_enabled`：启用时若当前值已与期望一致则幂等跳过，否则经 Win32 Registry API 写入 `REG_SZ` 并回读校验（读取失败 / 类型损坏时仍尝试覆盖写入以修复）；关闭时删除值并回读确认；写入 / 校验失败返回可读错误且不破坏原值；返回最新 `BasicSettingsState`。单元测试使用 `FakeBackend` 与临时键 `HKCU\Software\LanBridge\TestAutostart`，不触碰真实 Run 键。
4. 关闭行为：点击选项 → `save_basic_settings` → `database/settings.rs::set_setting` 原子 UPSERT 成功后 `BasicSettingsManager::set_close_behavior`（`RwLock`）即时生效。用户点击主窗口关闭 → `Builder::on_window_event` 捕获 `CloseRequested` → `resolve_close_action(close_behavior, tray_available, explicit_exit)`：`Minimize` → `api.prevent_close()` + `window.minimize()`（最小化到任务栏，应用、核心、系统代理与 TUN 继续运行）；`HideToTray` → `api.prevent_close()` + `window.hide()`（隐藏到系统托盘，P3-006）；`MinimizeToTray` 但托盘不可用回退 `Minimize`；`Exit` 或显式退出 → 放行，窗口关闭触发 `RunEvent::Exit` 执行既有清理（恢复系统代理 → 清理 TUN 覆写 → `shutdown()` 核心）。
5. 开机启动只拉起应用并最小化主窗口，不自动启动核心 / 接管系统代理 / 开启 TUN；`minimize_to_tray` 在 P3-006 接入（托盘不可用回退最小化，`message` 提示）。

### 系统托盘与关闭行为扩展数据流（P3-006 已接入）

1. 启动：`setup` 在 `TrayState` 等状态就绪后调用 `system/tray::init`（仅 Windows 创建 `TrayIconBuilder` + 原生菜单；编译期嵌入 `icons/32x32.png`）；失败仅记录日志、`available=false`，不阻断启动；成功启动 `spawn_sync_loop`。左键 `TrayIconEvent::Click { Left, Up }` 仅 `show_main_window`（`show` → `unminimize` → `set_focus`），不弹菜单；右键弹原生菜单。
2. 状态同步：每 1.5 s 读取 `get_system_proxy_status`（真实核心运行 / 就绪与系统代理接管 / 冲突 / 平台支持状态）→ `build_snapshot`（纯函数，含核心状态文案、核心操作项、系统代理状态 / 操作项、tooltip、错误项文案）→ `updatedAtMs` 置 0 后与上次内容比较 → 仅在变化时经 `app.run_on_main_thread(apply_snapshot)` 更新 tooltip、菜单项文本 / 启用状态 / 错误项；托盘不可用或已请求显式退出时循环退出。`get_tray_state` 实时计算同一快照供只读查询。
3. 托盘动作：菜单事件 → `parse_menu_action` → `ShowWindow` 直接显示窗口；`Exit` 置 `explicit_exit` 后 `app.exit(0)`（`on_window_event` 放行，沿用 `RunEvent::Exit` 清理；置位后忽略其它托盘动作）；`ToggleCore` / `ToggleProxy` 经 `action_in_flight` 防重入后在 `tauri::async_runtime::spawn` 中重新读取实时 `SystemProxyStatus` 决定目标：核心运行 → `stop_mihomo`（先恢复系统代理 / 清 TUN 配置），否则 `start_mihomo`（启用 TUN 时走提权后端）；代理按 `can_disable` → `disable_system_proxy`（仅注册表等于应用写入值才按原始快照恢复），否则 `can_enable` → `enable_system_proxy`，冲突 / 不支持 / 未就绪返回可读错误且不写注册表。成功清 `last_error`，失败写入 `AppError` 文案；每次动作结束调用 `refresh_and_apply` 立即刷新菜单与 tooltip。
4. 菜单错误状态项：muda `MenuItem` 无 `set_visible`，`tray.error` 恒显示为只读禁用项：无错误「最近托盘操作：正常」，有错误「上次操作失败：<单行 + 48 字符截断>」，完整错误经 `get_tray_state.lastError` 读取；不引入系统通知弹窗。
5. 关闭行为扩展：`CloseBehavior::MinimizeToTray`（`minimize_to_tray`）在 `on_window_event` 按 `resolve_close_action` 隐藏到托盘（窗口从任务栏与 Alt-Tab 移除，核心 / 系统代理 / TUN 继续运行），可从托盘左键或菜单「显示主窗口」恢复；托盘不可用时回退最小化到任务栏并由 `get_basic_settings_state.message` 提示；`--autostart` / `--minimized` 语义保持最小化到任务栏。
6. 系统关机 / 注销：沿用 tao 0.38 `WM_ENDSESSION(TRUE) → std::process::exit(0)`（不经过 `CloseRequested` 与 `RunEvent::Exit`，不阻塞关机）；清理由下次启动 `SystemProxyManager::startup_recovery` / `tun::service::recover_on_startup` 与 Job Object 兜底；未额外 hook WndProc（D-036）。

### 数据与维护数据流（P3-007-A 备份 / 诊断 + P3-007-B 恢复 / 重置）

1. 设置页 `DataMaintenanceSection` 经 `useMaintenanceState`（`["maintenance","state"]`，`staleTime: 0`、不轮询、页面「刷新」手动刷新）调用 `get_maintenance_state` → Rust `maintenance::service::get_state`：组合当前逻辑配置摘要（profiles / 路由规则 / 进程规则计数、`override.yaml` 是否存在、`source.yaml` 原文缺失数，不读原文内容）与 `<app_data>/backups/config-versions/` 中的版本列表（严格 `config-version-<ms>.meta.json` 命名、忽略损坏或缺失包的条目、`sizeBytes` 取实际包文件大小、按 `createdAtMs` 倒序）。
2. 创建：点击「创建配置备份」→ `create_config_backup` → `maintenance::service::create_backup` → `collect_bundle`（白名单 `app_settings` 键 `basic_settings` 经 `list_settings_by_keys`、`db.list_profiles()` + 逐个读取 `profiles/<id>/source.yaml`（失败置 `null`）、路由 / 进程规则、`override.yaml` 原文）→ `serialize_bundle`（pretty JSON）→ 字节数 ≤ 32 MiB → 时间戳碰撞递增 → 原子写包 → 原子写 meta（失败删除包回滚）→ `prune_versions` 保留最新 10 份 → 返回新条目与最新状态，前端 `onSuccess` 直接写入查询缓存。
3. 导出：列表项「导出」→ `export_config_backup(fileName)`：严格文件名校验 → 读取包（≤32 MiB）→ 组装 `downloadName = lanbridge-config-backup-<UTC YYYYMMDD-HHMMSS>.json` → 返回内容与摘要；前端展示结果面板，点击下载用 `Blob("application/json")` + `<a download>`；导出只读，不新增 / 修改版本文件。
4. 删除：列表项「删除」→ 行内二次确认 → `delete_config_backup(fileName)`：严格校验 → 删除包与对应 meta（meta 缺失不报错）→ 返回最新状态并写回缓存；无效名 / 越界路径（`../`、`.meta.json` 等）与不存在版本返回可读错误，不触碰其它文件。
5. 诊断：点击「生成诊断信息」→ `export_diagnostics`（async）→ Rust 读取应用信息 / 后端时长 / 核心信息 / 端口 / 状态 / 运行时 / 最近 100 条核心日志（内存缓冲）/ 系统代理状态 / TUN / DNS / 规则 / 配置统计 / 基础设置与托盘 / 版本计数，经 `render_diagnostics` 字段白名单输出固定分节，所有自由文本先 `sanitize_log_line` 再 `redact_user_path`；返回 `DiagnosticsExport` 不落盘，前端展示文件名 / 行数 / 字节数 / `<pre>` 预览并提供下载（`text/plain`）与复制（剪贴板）。
6. 凭据与原文边界：版本目录中的备份文件含 `source.yaml` / `override.yaml` 明文，但**不含** `credential_ref`、DPAPI 密文、完整订阅 URL、Controller Secret、运行配置、缓存 / GeoData / 日志、`system_proxy_state.json` 与未列入 `EXPORTED_SETTING_KEYS` 的设置；诊断文本不包含任何配置 / 规则原文与上述敏感值。
7. 恢复：设置页在「配置恢复」区块选择方式（`replace` 整体替换 / `merge` 合并）与来源（版本项「恢复」或 `<input type="file">` 读取的 `.json` 文本，读取前校验 32 MiB / 空内容）→ 确认面板 → `restore_config_from_backup(request)` → `maintenance::restore::restore_config`：读取来源（版本严格校验 `config-version-<数字>.json`）→ `validate_bundle_content` 全量校验 → `compose_candidate` + `prepare_validated_candidate` 真实 `mihomo -t` → `create_version_with_source(..., pre_restore)` 快照 → `Database::apply_config_state` 单事务 → 原子写原文 / 删多余目录 / 写删 `override.yaml` → `install_validated_candidate`（任一步失败 `rollback_restore` 回滚数据库与文件并返回附「已回滚本次恢复」的错误，快照保留）→ 返回 `ConfigRestoreOutcome`（含 `warnings`、`restartRequired`、最新 `state`）。前端 mutation 写回状态并刷新受影响查询；`restartRequired` 时结果面板显示「重启核心」按钮（`stop_mihomo` → `start_mihomo`）；核心运行中恢复不停止核心。
8. 重置：设置页危险区「重置」提供 `config`（确认面板）与 `all`（需勾选不可恢复确认）→ `reset_app_data(scope)` → `maintenance::reset::reset_app_data`：`MaintenanceGuard` → 清 TUN 段 → 条件恢复系统代理 → `manager.stop()` → 最小配置真实 `mihomo -t` → `config` 建 `pre_reset` 快照 → `Database::clear_config_data` + 删 `profiles/`、`secrets/`、`custom/`（`all` 额外 `manager.clear_logs()` 并删 `backups/`、`mihomo/{backups,logs,cache.db,config.yaml,config.yaml.tmp,tun-helper-*}`、`system_proxy_state.json`，保留 GeoData）→ 安装最小运行配置（`config` 备份旧配置，`all` 直接 rename）→ 返回 `AppResetResult`；结果面板展示范围、核心与代理恢复说明、快照（或「未创建快照」）、警告与清空结果。维护期间后台订阅刷新 / 自动更新被 `MaintenanceGuard` 拒止。

### 链式代理数据流（P4-001 已接入）

1. 链式代理页通过 `use-chains.ts` 调用 `get_chains_state`（8 s 轮询；页面「刷新」手动触发）→ `chain::service::get_chains_state` 持有 `override_lock()` 读取 DB 链路、取当前启用配置源与 `override.yaml` 合成基础候选（不含链），再由 `plan_chains` 生成含派生节点 / 链组的状态视图（不写文件）。
2. 新建 / 编辑 / 启停 / 删除经对应 mutation → 命令 → `chain::service::commit_chains`：`override_lock()` → `normalize_and_validate` → `plan_chains(base, chains)` → 仅在 `config.yaml` 内容变化时写 `config.yaml.candidate` 并执行真实 `mihomo -t`（`profiles::service::prepare_validated_candidate`）→ `Database::replace_chain_configs` 单事务 → `install_validated_candidate` 备份替换 `config.yaml`；失败回滚数据库（旧链）与候选文件。
3. 所有其它入口（启用 / 停用 / 删除 / 刷新配置、规则 / 进程规则 / DNS / TUN 保存、备份恢复）在原有 `compose_candidate` 结果后统一经 `compose_candidate_with_chains(db, source, override_text, secret)` 叠加链物化，再走各自既有真实 `mihomo -t` 与提交逻辑；因此规则策略、进程规则、DNS / TUN 覆写与链可共存。
4. 界面通过 mutation 返回值 / `onSettled` 失效查询展示 success / warning（需重启核心）提示与 `restartRequired` 横幅；核心运行中变更不自动重启，用户点击「重启核心」执行 `stop_mihomo` + `start_mihomo` 后新配置生效。
5. 订阅切换 / 更新后引用缺失的启用链由 `plan_chains` 跳过并在 `ChainState` 中返回 `warning` / `missingRefs`；规则若仍引用该链组会由真实 `mihomo -t` 拦截相关操作（需先停用 / 删除引用规则）。`config` / `all` 重置清空 `chain_configs`。

### 链路诊断与出口 IP 数据流（P4-002 已接入）

1. 链式代理页每条链路点击「诊断」→ `ChainDiagnosisPanel` 调用 `useDiagnoseChain().mutate(chainId)` → `diagnose_chain`（async）→ `chain::diagnose::diagnose_chain(paths, db, chain_id)`：`override_lock()` 内读取链路与基础候选并对强制启用副本执行 `plan_chains` 判定生效 → 停用 / 引用缺失 / 派生名冲突返回 `inactive_diagnosis`（不启动进程，日志说明未启动临时诊断核心）→ 否则并行直连 TCP 3 s 探测 → 在 `<app_data>/mihomo/diag/<uuid>/` 写入独立临时配置（仅该链派生节点副本、链组、每上游 `listeners[]` 前缀监听、`MATCH,<链组>`、复制或最小 `dns` 强制启用并移除 `listen`、随机回环端口与新 Secret）→ `geodata::ensure_installed` → 隐藏窗口启动真实 `mihomo.exe` → 轮询 `/version` 6 s 就绪（失败读取临时日志脱敏尾部报错）→ 并行探测逐跳前缀 / DNS / TLS / 经链 vs 直连出口 IP → 汇总 `ok` / `summary` / `logs` → `DiagCore` 的 `Drop` 终止临时核心并删除目录。前端展示逐跳状态、失败原因、DNS / TLS / 出口 IP（经链 vs 直连 + 是否不同）与日志；`restartRequired` 不涉及，诊断不改任何配置 / 数据库，也不要求主核心运行。
2. 仪表盘 `ExitIpCard` 通过 `useExitIp`（60 s 轮询、30 s stale、无重试）调用 `detect_exit_ip` → Rust `detect_exit_ip_with_manager`：`runtime::query_runtime` 得 `mixed_port` 且核心就绪时经 `127.0.0.1:<mixed_port>` 真实请求回显端点（`source="core"`），否则直连检测（`source="direct"`，`message` 说明核心未运行 / 未就绪）→ 依次回退 `https://ipinfo.io/ip`、`http://ip-api.com/json/?fields=query`、`https://api.ipify.org/?format=json` 并校验合法 IP；前端展示 IP、来源徽标、检测端点与耗时、时间与说明，可点「重新检测」（`exit-ip-refresh`）；启停核心后 `use-mihomo-control` 失效 `["exit-ip"]` 立即重查。
3. 诊断日志与返回值只包含节点名称、端口、状态 / 耗时与失败原因，不含节点凭据、Secret、完整配置或订阅 URL；请求地址固定，不接受前端传入任意 URL。

### DNS 诊断数据流（P4-003 已接入）

1. 设置页 `DnsDiagnosisSection` 通过 `useDnsState()`（8 s 轮询）展示当前 DNS 来源 / 模式 / 监听 / Fake-IP 网段 / 策略条数 / 核心状态 / 需重启警示；输入域名与记录类型后点击「开始诊断」→ `useDiagnoseDns().mutate({ domain, recordType })` → `diagnose_dns`（async）→ `dns::diagnose::diagnose_dns(paths, db, manager, domain, recordType?)`：`normalize_diagnosis_input` 校验 → `manager.status()` + `service::snapshot_config`（`override_lock()` 内读取启用配置 / 覆写 / 候选 / 运行配置后立即释放）→ 计算 `restartRequired`。
2. 主核心运行且 Controller 就绪：用运行中核心 `ControllerClient::query_dns_records`（`GET /dns/query?name=&type=`）返回真实答案 / 状态码；若 `config.yaml` 在核心启动后被改写（保存 / 关闭覆写），静态判定改用启动后最早一份运行配置备份（核心实际加载的配置）；核心未运行：以候选配置的 `dns` 段生成独立临时诊断核心（`<app_data>/mihomo/diag/dns-<uuid>/`、随机回环端口与 Secret、`dns` 段 `listen` 替换为随机 UDP 端口、`geodata::ensure_installed`、隐藏窗口启动真实 `mihomo.exe`、`/version` 6 s 就绪、`Drop` 终止并删目录）；候选无 `dns` 段或 `enable:false` 直接返回结构化失败，不启动进程。
3. 命中策略：按生效（或运行中核心实际加载的）`dns.nameserver-policy` 静态匹配域名模式（精确 / `+.` / `*.` / 前导 `.` / `*`），按具体度选择并给出 `policyNote`；`geosite:` / `rule-set:` 标注不可静态匹配。Fake-IP：按 `enhanced-mode` / `fake-ip-range` / `fake-ip-filter` 判定是否接管本次查询，并向回环 `dns.listen` 发送一次真实 UDP A 查询（2 s 超时）观察首个 A 是否落在网段。
4. 结果返回并写入 `DnsDiagnosisStore`（会话最近一次，不持久化）；前端结果区展示答案 / 状态码 / 耗时 / 执行方式 / 配置快照 / 命中策略 / Fake-IP 判定与实测 / 失败原因。DNS 状态签名（覆写开关、设置内容、是否需重启、核心运行状态）变化时前端清空旧结果并提示「DNS 设置或核心状态已变化，请重新诊断」；新诊断以最新状态签名记录。
5. 诊断导出：`export_diagnostics` 读取 `DnsDiagnosisStore::latest()`，在 `[DNS 摘要]` 后输出 `[DNS 诊断]`（未执行 / 最近一次：域名、类型、UTC 时间、结果、执行方式、配置来源、状态码、耗时、最多 10 条答案、命中策略模式（服务器列表不导出）、Fake-IP 判定与实测、失败原因、结论、配置说明）；不输出 DNS 服务器 / 策略服务器地址 / Secret。

## 5. 构建与打包

- 开发：`pnpm tauri dev`（Vite 固定端口 1420，Rust debug 构建）。
- 前端构建：`pnpm build` → `dist/`。
- 打包配置：`bundle.active = true`，`targets = "all"`（P5 阶段细化 Windows 安装包配置）。
- `src-tauri/binaries/mihomo-x86_64-pc-windows-msvc.exe`：固定的 Mihomo v1.19.35 Sidecar（SHA-256 见 `mihomo/binary.rs`）；`bundle.externalBin = ["binaries/mihomo"]`；**不纳入 Git**（`.gitignore` 忽略 `*.exe`），克隆后用 `scripts/fetch-mihomo.ps1`（`pnpm fetch:mihomo`）按固定版本 + SHA-256 下载。
- 运行时数据：`<app_data_dir>/lanbridge.db`（SQLite，WAL 模式，伴有 `-wal` / `-shm`；`app_settings` 表 P3-005 起保存 `basic_settings` 关闭行为；仅本机，不纳入 Git）；`<app_data_dir>/system_proxy_state.json`（系统代理接管快照 / 期望状态，P2-004，仅本机）；`<app_data_dir>/mihomo/config.yaml`（合并后的运行配置，仅本机）；`<app_data_dir>/mihomo/config.yaml.candidate`（校验期间的临时候选，校验后删除）；`<app_data_dir>/mihomo/diag/<uuid>/`（P4-002 链路诊断临时配置与临时核心工作目录，仅含该链派生节点副本，诊断结束即删除）；`<app_data_dir>/mihomo/backups/config-<ms>.yaml`（最多 5 份）；`<app_data_dir>/profiles/<id>/source.yaml`（原始配置 / 订阅原文）；`<app_data_dir>/custom/override.yaml`（用户覆写层，P3-001 起 `rules` 段、P3-002 起 `dns` 段、P3-003 起进程规则同样写入 `rules` 段且位于最前，由对应服务物化并保留其它顶层键）；`<app_data_dir>/mihomo/config.validate.yaml`（单次校验临时文件，校验后删除）；`<app_data_dir>/secrets/sub-<uuid>.bin`（DPAPI 密文凭据，仅当前用户可解密）；核心日志 `<app_data_dir>/mihomo/logs/core.log`（及 `core.log.1`）；`<app_data_dir>/mihomo/logs/tun-helper-spec.json` / `tun-helper-status.json`（提权 helper 启动参数与状态，P3-004，仅本机）；`<app_data_dir>/backups/config-versions/config-version-<ms>.json` 与 `.meta.json`（P3-007-A 逻辑配置备份包与版本元数据，保留最近 10 份，含 `source.yaml` / `override.yaml` 明文但不含凭据密文 / 完整订阅 URL / Controller Secret，仅本机；P3-007-B 起恢复 / `config` 重置前自动创建的快照亦写入该目录，`meta` 来源 `source` 标为 `manual` / `pre_restore` / `pre_reset`，均计入 10 份保留；`all` 重置会清空整个 `backups/` 目录并重建版本上限状态）；Mihomo 自身 `store-selected` 缓存 `<app_data_dir>/mihomo/cache.db`（重启核心后保持 Selector 选择）——均仅本机，不纳入 Git。
- `src-tauri/migrations/0001_init.sql` 为初始 Schema，`0002_routing_rules.sql` 为 P3-001 规则表迁移，`0003_process_rules.sql` 为 P3-003 进程规则表迁移（含旧进程类型行搬迁）；`0004_chain_configs.sql` 为 P4-001 链式代理链路表迁移（schema version 4）；新迁移按版本递增新增文件并在 `database/migrations.rs` 的 `MIGRATIONS` 中登记。

### 订阅导入数据流（2026-12-25 增强）

1. 远程 / 本地导入先经 `profiles/remote.rs` 下载（仅 http / https、必须含主机名；`User-Agent: LanBridge/<version> (clash.meta; mihomo)`；`Accept-Encoding: gzip, deflate` 由 `flate2` 手动解压并对解压后内容执行 5 MiB 上限；默认经系统 / 环境代理，仅连接阶段失败时用 `.no_proxy()` 直连重试一次；非 2xx 映射为带原因说明的中文错误，所有错误不回显 URL / 凭据）或本地文件读取（去除 BOM 与首尾空白）。
2. `profiles/service.rs::validate_import_content` 在 YAML 解析前识别 HTML 网页、明文节点链接列表、Base64 节点列表；解析后若顶层仅含 `error/message/msg/code/detail` 等键且无 Clash 配置键则判为 JSON 错误（附加脱敏截断的服务端说明）；校验 5 MiB 上限与 `validate_structure` 后写入源文件 / DPAPI 凭据。
3. 启用 / 更新 / 启动核心前，`geodata::ensure_installed` 将内置 `geoip.metadb` / `geosite.dat` 幂等安装到 `mihomo/`；`profiles/validate.rs::validate_with_mihomo` 在真实 `mihomo -t` 前安装并校验，若输出仍出现 geodata 下载失败特征则返回 `ValidateError::GeodataUnavailable`（含可操作建议），超时路径同样读取部分输出分类，不再只报笼统超时。
