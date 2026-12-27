# LanBridge（岚桥）

Windows 10/11 x64 专业级网络代理客户端，基于 Tauri 2 + React 19 + Rust 构建，代理核心为 Mihomo。

> 完整产品需求与技术规范见 [`PROJECT_SPEC.md`](./PROJECT_SPEC.md)；开发规则与协作约定见 [`AGENTS.md`](./AGENTS.md)。

## 当前状态

- **阶段**：P0、P1 完成并验收（P1-006 补充 Job Object 守护，强杀应用不再遗留核心孤儿进程）；P2（基础代理）全部完成并通过整体验收（2026-12-24，端到端 37/37）：P2-001 配置元数据与 SQLite 数据层、P2-002 订阅/本地配置导入、三层合并、真实 `mihomo -t` 校验与备份恢复、自动更新及配置页、P2-003 代理组与节点真实读取、真实延迟测试（单 / 批量）、Selector 切换与代理页、P2-004 Windows 系统代理管理（快照 / 启用 / 关闭 / 冲突不覆盖 / PAC 临时清空与恢复 / 停止核心、正常退出、强杀重启恢复）与设置页 / 仪表盘卡片；P3 专业功能全部完成并通过整体验收：P3-001 规则管理（DONE，2026-12-24，SQLite `routing_rules` + `0002_routing_rules.sql`、规则物化 `custom/override.yaml`、三层合并用户规则优先且用户 `MATCH` 恒最后、不硬编码默认兜底、CRUD / 启停 / 排序 / 策略选择 / 导入导出、真实 `mihomo -t` 校验与备份、规则页；端到端 43/43）、P3-002 DNS 与 Fake-IP 设置（DONE，2026-12-24，`dns` 覆写段与规则共存、模式 / 监听 / Nameserver / Fallback / Fake-IP 网段与过滤 / Nameserver 策略、仅回环监听与强制 `fallback-filter.geoip: false`、真实 `mihomo -t` 校验与失败回滚、设置页 DNS 区块与重启核心提示；端到端 30/30）、P3-003 进程分流（DONE，2026-12-24，独立 `process_rules` 表与 `0003_process_rules.sql` 迁移、Windows 原生本机进程枚举与选择面板、`PROCESS-NAME` / `PROCESS-PATH` 规则生成与统一双表提交、进程规则优先于普通 / 订阅规则且与 DNS 覆写共存、真实 `mihomo -t` 校验与失败回滚、规则页进程分流区块；端到端 39/39）、P3-004 TUN 模式（DONE，2026-12-25，`get_tun_state` / `enable_tun` / `disable_tun` async 命令、`system/` 权限与 Wintun 适配器 / 默认路由探测（仅匹配 Up 适配器）、明确授权的 `--lanbridge-tun-helper` 最小权限提权托管核心、固定 TUN 段物化与真实 `mihomo -t` 校验回滚、关闭回收管理员权限、异常退出 / 强杀自动清理与恢复提示、设置页 TUN 区块；端到端 37/37）、P3-005 开机启动与关闭行为（DONE，2026-12-25，当前用户 Run 注册表开机启动真实读写 / 路径不一致「需修复」/ 损坏类型覆盖修复、`--autostart` / `--minimized` 启动参数解析与启动最小化、关闭行为 `exit` / `minimize` 持久化与窗口关闭事件处理、设置页基础设置区块；端到端 19/19）、P3-006 系统托盘（DONE，2026-12-25，Tauri 原生托盘图标与右键菜单（显示主窗口 / 核心状态与启停 / 系统代理状态与启停 / 最近托盘操作错误项 / 退出 LanBridge）、左键托盘显示恢复主窗口、动作复用既有命令且防重入、1.5 s 状态同步去重与 `get_tray_state` 只读诊断、关闭行为第三项 `minimize_to_tray` 隐藏到托盘与托盘不可用回退最小化、`exit` / `minimize` / `--minimized` 回归兼容、托盘显式退出通道与 `WM_ENDSESSION` 关机语义验证、设置页基础设置区块更新；端到端 23/23）；并完成订阅导入可用性修复（2026-12-25，修复 I-015：内置 `geoip.metadb` / `geosite.dat` 消除 `GEOIP` / `GEOSITE` 校验与启动的联网下载、订阅下载兼容 `clash.meta; mihomo` UA / gzip / deflate / 系统代理失败直连回退、HTML / 节点列表 / Base64 / JSON 错误与 HTTP 状态可读提示、本地导入 BOM 容忍；端到端 49/49）、P3-007-A 数据与维护（DONE，2026-12-25，逻辑配置备份包 v1（白名单设置 `basic_settings`、profiles 元数据与 `source.yaml` 原文、路由 / 进程规则、`override.yaml` 原文；不含订阅 URL / DPAPI 密文 / Controller Secret / 运行配置 / 缓存 / 日志）、本地版本目录 `backups/config-versions/` 保留最近 10 份 / 单包 32 MiB / 严格文件名校验 / 原子写与失败回滚 / 只读导出、诊断信息只读文本导出（固定分节、白名单字段、`%USERPROFILE%` 替换、日志二次脱敏、不落盘）、设置页数据与维护区块（数据目录只读与复制、创建 / 导出 / 二次确认删除版本、诊断预览 / 下载 / 复制）与全角标点脱敏边界补齐；单测 260 passed、端到端 32/32）、P3-007-B 配置恢复与数据重置（DONE，2026-12-26，配置恢复 `restore_config_from_backup`（本地版本 / 备份文件两种来源，`replace` 整体替换 / `merge` 合并，先全量结构校验与真实 `mihomo -t` 候选校验、失败零副作用，通过后创建 `pre_restore` 快照 → 单事务替换数据库 → 原子写原文 / 覆写 → 安装运行配置，失败回滚；凭据不可恢复 / TUN 段移除 / 合并保留项以警告返回；核心运行中不自动重启，返回 `restartRequired` 由 UI 一键重启核心）、分级重置 `reset_app_data`（`config` 清空配置数据并保留本地版本 / 运行配置备份 / 日志 / 缓存 / GeoData 且先建 `pre_reset` 快照；`all` 不建快照，额外清空版本目录 / 运行配置备份 / 核心日志 / `cache.db` / `config.yaml` / TUN helper 残留 / 系统代理状态文件、换新 Secret 并保留 GeoData；两者均按「清 TUN 段 → 条件恢复系统代理 → 停止核心」顺序执行并经真实 `mihomo -t` 校验最小配置）、维护期间 `MaintenanceGuard` 拒止后台订阅刷新 / 自动更新、设置页「配置恢复」与危险区「重置」区块（确认面板、结果、警告与重启核心提示）；单测 276 passed、端到端 27/27；P3-007 整卡完成）、P3-ACCEPT 整体验收（DONE，2026-12-26，复核 P3-001 ~ P3-007 文档与实现一致、无业务代码变更；`pnpm typecheck` / `pnpm build`、`cargo check --lib` 0 warning、`cargo test --lib` 276 passed；桌面端整体端到端 **42 / 42 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e/`，截图 01–08），覆盖远程订阅 / 规则 / 进程分流 / redir-host 与 fake-ip DNS / 托盘系统代理与 `.NET` 真实请求 / TUN 全链路（适配器、默认路由、helper、DNS 劫持、流量、关闭恢复）/ 托盘与开机启动 / 备份 / 诊断 / 配置恢复 / 分级重置 / 退出与重置后系统网络恢复；真实用户 AppData 与系统代理 / Run 注册表 / 路由基线已核对恢复；验收观察 I-027 / I-028 低优先）；P4 特色功能全部完成并通过整体验收（P4-ACCEPT，2026-12-27，端到端 25/25、0 控制台错误、单测 333 passed、72 命令、schema 5）：P4-001 链式代理与多级链路（DONE，2026-12-26，真实 Mihomo `dialer-proxy` 多级链路前置实验；迁移 `0004_chain_configs.sql`（schema version 4）与 `chain_configs` 表；链路 CRUD / 启停 / 上游排序；运行配置物化派生节点副本 + `dialer-proxy` 串接 + `select` 链代理组 `链式代理 · <名称>`（三层合并之后叠加，不改 `override.yaml` 与原节点）；`override_lock()` + 真实 `mihomo -t` 校验 + 事务 / 文件失败回滚；引用缺失或派生名冲突的链跳过并返回 warning / missingRefs；规则 / 进程规则 / MATCH 策略可选链代理组；链式代理页；单测 290 passed、端到端 34/34、0 控制台错误；已知边界：规则仍引用链组时重命名 / 停用 / 切换缺节点配置会被真实校验拦截，见 I-029），P4-002 链路诊断与出口 IP 检测（DONE，2026-12-26，链路诊断引擎 `chain/diagnose.rs`：独立临时 Mihomo 核心（`<app_data>/mihomo/diag/<uuid>/` 仅派生节点副本 + 链组 + 每上游 `listeners[]` 前缀监听 + 复制 / 最小 DNS（强制启用、移除 `listen`）+ 随机回环端口与新 Secret，`geodata::ensure_installed`，轮询 `/version` 就绪，`Drop` 终止并删除目录）；逐跳直连 TCP 3 s、逐跳前缀 HTTP 204、Controller `/dns/query` DNS 检测、经链 `https://www.gstatic.com/generate_204` TLS 检测、经链 vs 直连出口 IP 真实对照（`ipinfo.io` → `ip-api.com` → `api.ipify.org`，`differs`）；不改 `config.yaml` / `override.yaml` / 数据库、不影响主核心；停用 / 引用缺失 / 派生名冲突返回结构化失败且不启动进程；`detect_exit_ip`（核心就绪经 mixed 端口标记「经核心当前出口」，停止 / 未就绪直连并标注）；`diagnose_chain`、`detect_exit_ip` 2 命令（共 68 命令）；链式代理页每条链路「诊断」按钮与 `ChainDiagnosisPanel`（逐跳 / DNS / TLS / 出口 IP / 日志 / 重跑 / 关闭）、仪表盘「当前出口 IP」卡片（节点切换后随之变化、手动重新检测）；单测 296 passed、端到端 21/21、0 控制台错误；边界：UDP / 协议矩阵未自动验证、出口 IP 依赖公网回显端点、DNS 诊断页由 P4-003 完成）；P4-003 DNS 诊断（DONE，2026-12-27，设置页「网络设置 · DNS 诊断」：域名 + 记录类型 A/AAAA/CNAME/TXT/MX/NS → 真实核心 `/dns/query`；核心就绪时经运行中核心查询，否则以当前候选配置 `dns` 段启动独立临时诊断核心（回环随机 TCP/UDP 端口、随机 Secret、用后销毁，不写 `config.yaml` / `override.yaml` / 数据库）；命中策略静态匹配（exact / `+.` 含子域 / `*.` 单层 / 前导 `.` / `*`，`geosite:` / `rule-set:` 标注不可静态匹配）与 Fake-IP 静态判定 + 回环 UDP 实测；核心运行中且配置已被改写时从启动后备份恢复核心实际加载配置并在报告 `context.note` 提示需重启；`diagnose_dns` 命令（共 69 命令）；`export_diagnostics` 新增 `[DNS 诊断]` 区块（不导出策略服务器 / DNS 服务器地址 / Secret）；覆写开关、生效配置、订阅 DNS、核心启停或需重启状态变化后清空旧结果并提示重跑；单测 313 passed、端到端 25/25、0 控制台错误；边界见 `.agent/issues.md` I-031）；P4-004 连接监控（DONE，2026-12-27，连接页 `/connections` 实时展示运行中核心 `GET /connections` 活跃连接：目标 / 来源 / 进程（核心提供时）/ 命中规则 / 策略与链路 / 上下行流量 / 开始时间与持续时长，概览（核心状态 / 活跃连接 / 累计上下行 / 最近刷新），每 2 秒自动轮询与手动刷新，关键词 / 网络类型 / 命中策略搜索筛选，行内二次确认经 `DELETE /connections/{id}` 仅关闭指定连接；`get_connections_state` / `close_connection` 命令（共 71 命令）；白名单反序列化与脱敏截断、不写 SQLite / 不落盘 / 不改配置；单测 320 passed、端到端 22/22、0 控制台错误；边界见 `.agent/issues.md` I-032），P4-005 流量统计（DONE，2026-12-27，迁移 `0005_traffic_stats.sql`（schema 5）与 `traffic_stats` 分钟 / 本地自然日聚合表（仅聚合字节）；真实 Mihomo `GET /traffic` 流式每秒采样实时上行 / 下行速率与本次核心累计（`upTotal` / `downTotal`），后台 500 ms 巡检 / 3 s 空闲超时 / 断流 400 ms 重连 / 24 h 清理过期分钟行；`get_traffic_state` 命令（共 72 命令）；顶栏实时流量指示与仪表盘「流量统计」卡片（实时速率、本次核心累计、今日累计、最近 30 分钟上下行趋势、状态 / 消息 / 1 s 轮询）；核心停止不伪造速率且保留今日与历史，`config` 重置保留 / `all` 清空；单测 333 passed、端到端 22/22、0 控制台错误；边界见 `.agent/issues.md` I-033）；P4 整体验收（P4-ACCEPT，2026-12-27，端到端 25/25、0 控制台错误、单测 333 passed、72 命令、schema 5：订阅启用真实 `mihomo -t` → 链路生效与逐跳真实转发 → 链路诊断 / 出口 IP → DNS 诊断临时核心与策略命中 → 连接监控（用户连接 + 核心原生 `Inner` 链内部连接）与二次确认关闭 → 流量统计真实下载与 SQLite 一致 → 停止核心保留今日；无业务代码变更；真实用户 AppData 16 / 16 哈希恢复）；P5 发布与稳定性进行中（P5-001 品牌图标、版本信息与安装包基础配置 ✅ 2026-12-27：`assets/brand/app-icon.svg` 经 `pnpm tauri icon` 生成全量品牌图标，`pnpm check:version` 三处版本一致校验，`bundle` 元数据 + NSIS `currentUser` / 简中 + 英文 / 安装器图标 / 禁降级 + MSI `zh-CN`，`pnpm tauri build` 产出 `LanBridge_0.1.0_x64-setup.exe` 与 `LanBridge_0.1.0_x64_zh-CN.msi`；P5-002 安装 / 升级 / 卸载生命周期下一步，P5-003 ~ P5-006、P5 整体验收待开始）
- **已具备**：桌面壳（Tauri 2）、主窗口布局（侧边栏 + 顶部状态栏 + 主内容区）、8 个模块路由与占位页、shadcn/ui + Tailwind 主题；Rust 模块边界与真实 IPC（`get_app_info`、`get_backend_health`、`get_mihomo_core_info`、`get_mihomo_ports`、`check_mihomo_ports`、`prepare_mihomo_config`、`start_mihomo`、`stop_mihomo`、`get_mihomo_status`、`get_mihomo_runtime_status`、`get_mihomo_logs`、`list_profiles`、`rename_profile`、`delete_profile`、`import_local_profile`、`import_remote_profile`、`enable_profile`、`disable_profile`、`refresh_profile`、`list_config_backups`、`restore_config_backup`、`get_mihomo_proxies`、`test_proxy_delay`、`test_proxies_delay`、`select_proxy`、`get_system_proxy_status`、`enable_system_proxy`、`disable_system_proxy`、`forget_system_proxy_management`、`get_rules_state`、`create_routing_rule`、`update_routing_rule`、`delete_routing_rule`、`set_routing_rule_enabled`、`reorder_routing_rules`、`import_routing_rules`、`export_routing_rules`、`validate_rules_config`、`get_dns_state`、`save_dns_settings`、`clear_dns_override`、`list_local_processes`、`create_process_rule`、`update_process_rule`、`delete_process_rule`、`set_process_rule_enabled`、`reorder_process_rules`、`get_tun_state`、`enable_tun`、`disable_tun`、`get_basic_settings_state`、`save_basic_settings`、`set_autostart_enabled`、`get_tray_state`、`get_maintenance_state`、`create_config_backup`、`export_config_backup`、`delete_config_backup`、`export_diagnostics`、`restore_config_from_backup`、`reset_app_data`、`get_chains_state`、`create_chain`、`update_chain`、`delete_chain`、`set_chain_enabled`、`diagnose_chain`、`detect_exit_ip`、`diagnose_dns`）；仪表盘真实核心启停与运行状态、最近核心日志、核心日志页；SQLite 数据层（`<app_data_dir>/lanbridge.db`）；配置页（本地 YAML / 远程订阅导入、DPAPI 保护订阅 URL、`source.yaml` / `custom/override.yaml` / `config.yaml` 三层合并、真实 `mihomo -t` 校验与失败保留旧配置、运行配置备份与恢复、后台自动更新）；代理页（真实代理组与节点白名单读取、静态端点补充、单节点 / 批量真实延迟测试、Selector 切换与重启持久化、搜索 / 协议筛选 / 延迟排序、未运行与失败状态）；设置页（基础设置区块：开机启动状态 / 注册表位置与命令展示、启用 / 修复 / 关闭开机启动、关闭行为「退出应用 / 最小化主窗口 / 最小化到系统托盘」（托盘不可用时禁用并说明回退）、本次启动与支持的启动参数、托盘状态说明；真实系统代理管理区块：状态、启用 / 关闭、冲突与放弃接管、PAC 提示；DNS 与 Fake-IP 覆写区块：来源徽标、启用 / 关闭覆写、模式 / 监听 / Nameserver / Fallback / Fake-IP 网段与过滤 / Nameserver 策略动态行、需重启提示与「重启核心」；TUN 模式区块：状态徽标、启用前明确确认面板（UAC 授权 / helper 托管 / 适配器与 DNS 劫持 / 校验与回滚说明）、启用 / 关闭与回滚错误、残留告警、适配器 / 路由 / 权限 / 驱动 / 固定参数详情、异常退出恢复提示横幅；数据与维护区块：应用数据目录只读展示与复制路径、配置备份当前摘要与含明文节点信息警示、创建配置备份、导出结果面板与下载、版本列表（时间 / 大小 / 摘要 / 恢复 / 导出 / 二次确认删除、保留 10 份）、诊断信息生成 / 预览 / 下载 / 复制文本；配置恢复区块（整体替换 / 合并方式、本地版本与备份文件两种来源、确认面板、结果 / 警告与「重启核心」按钮）；危险区重置区块（清空配置数据与清空全部应用数据分级确认，后者需勾选不可恢复确认）；其余设置仅「代理与核心设置」占位）与仪表盘系统代理状态卡片；规则页（用户规则列表启停 / 排序 / 编辑 / 删除二次确认、最终兜底 `MATCH` 配置、订阅规则只读展示、导入导出、真实 `mihomo -t` 配置校验、策略建议与重启核心提示；进程分流区块：本机进程选择面板、`PROCESS-NAME` / `PROCESS-PATH` 规则增删改 / 启停 / 排序 / 删除二次确认、`find-process-mode` 告警）；链式代理页（P4-001）：链路概览（启用 / 生效 / 跳过计数、核心状态、需重启提示与「重启核心」）、新建 / 编辑表单（链路名称、上游节点有序列表添加 / 上移 / 下移 / 移除、出口节点下拉、启用开关、链路预览、缺失引用提示）、链路列表（启停、已跳过原因与缺失引用、节点时间线、编辑、二次确认删除）、空 / 加载 / 错误态；每条链路「诊断」按钮展开真实诊断面板（P4-002：逐跳 TCP / 前缀路径、DNS、TLS、经链 vs 直连出口 IP、诊断日志、重新诊断 / 关闭）；仪表盘「当前出口 IP」卡片（P4-002：真实检测当前出口 IP、来源徽标「经核心当前出口 / 直连检测（未经核心）」、端点 / 耗时 / 时间、手动重新检测）；SQLite `chain_configs` 表（迁移 0004，schema version 4）与 7 个链式代理命令（5 链路 + 诊断 / 出口 IP）；SQLite `process_rules` 表与本机进程真实枚举（`list_local_processes` 等 6 命令）；设置页「网络设置 · DNS 诊断」区块（P4-003：域名 + 记录类型查询、解析结果 / 耗时 / 来源「运行中的核心 / 独立临时诊断核心」/ 配置快照、命中策略与 Fake-IP 判定说明、配置变更后旧结果失效提示）；连接页实时连接监控（P4-004：真实 `GET /connections` 连接列表、概览、搜索 / 网络类型 / 命中策略筛选、行内二次确认关闭指定连接，不写 SQLite；`get_connections_state` / `close_connection` 命令）；顶栏实时流量指示与仪表盘「流量统计」卡片（P4-005：真实 `/traffic` 上行 / 下行速率、本次核心累计、今日累计与最近 30 分钟趋势，`get_traffic_state` 命令）
- **尚未实现**：应用与操作日志、日志级别筛选 / 清空导出（后续任务，见 `.agent/issues.md` I-011）；`--autostart` 不自动隐藏到托盘；`--autostart` 启动初期托盘左键恢复延迟（I-028，低）；P3 整体验收已通过（2026-12-26）；P4-001 链式代理与多级链路、P4-002 链路诊断与出口 IP 检测（2026-12-26）、P4-003 DNS 诊断（2026-12-27）、P4-004 连接监控（2026-12-27）、P4-005 流量统计（2026-12-27）已完成，P4 整体验收已通过（2026-12-27，端到端 25/25、0 控制台错误）；FIX-001 修复 I-023 启动应用禁用检测 / I-025 诊断日志单行 / I-027 阶段标签（2026-12-27）已完成

## 环境要求（Windows）

- Node.js ≥ 20（当前验证版本 v22.23.4）
- pnpm 10（通过 corepack 启用）
- Rust stable（`x86_64-pc-windows-msvc`）
- Visual Studio 2022 Build Tools（C++ 生成工具 + Windows SDK）
- WebView2 Runtime（Windows 11 自带；Windows 10 一般已随 Edge 安装）

## 快速开始

```bash
pnpm install          # 安装依赖
pnpm fetch:mihomo     # 下载并校验 Mihomo 核心二进制（不入库，克隆后首次需执行）
pnpm tauri dev        # 启动桌面开发窗口
pnpm build            # 前端生产构建（tsc + vite build）
pnpm typecheck        # TypeScript 类型检查
cd src-tauri && cargo check   # Rust 编译检查
```

## 目录结构

```text
├─ PROJECT_SPEC.md          产品需求与技术规范
├─ AGENTS.md                Agent / 开发者协作规则
├─ components.json          shadcn/ui 配置（new-york, neutral, 蓝色强调）
├─ src/                     前端（React 19 + TS + Tailwind v4）
│  ├─ app/                  App、Provider、Hash 路由
│  ├─ components/
│  │  ├─ ui/                shadcn/ui 组件
│  │  ├─ layout/            AppShell、Sidebar、TopBar
│  │  ├─ common/            PageHeader、ModulePlaceholder
│  │  └─ charts/            图表组件（预留）
│  ├─ features/             dashboard / proxies / profiles / rules / chains / connections / logs / settings
│  ├─ hooks/ stores/ services/ types/ utils/
├─ src-tauri/               Rust 桌面后端
│  ├─ binaries/             Mihomo Sidecar 存放目录（*.exe 不入库）
│  ├─ migrations/           SQLite 迁移脚本（0001_init.sql、0002_routing_rules.sql、0003_process_rules.sql、0004_chain_configs.sql、0005_traffic_stats.sql）
│  ├─ capabilities/         Tauri 最小权限能力
│  └─ src/
│     ├─ commands/          Tauri 命令白名单
│     ├─ core/              核心基础设施（错误类型等）
│     ├─ models/            跨层数据模型
│     ├─ mihomo/            核心集成（P1：启停 / Controller / 日志；P2-003：代理读取 / 延迟测试 / 切换；P3-004：提权 helper `elevated.rs`）
│     ├─ profiles/          配置导入、三层合并、真实校验、备份与自动更新（P2-002）
│     ├─ rules/             分流规则校验、物化、真实校验与导入导出（P3-001）
│     ├─ dns/               DNS 与 Fake-IP 校验、覆写物化、真实校验与回滚（P3-002）
│     ├─ process/           本机进程枚举、进程规则校验 / 服务（P3-003）
│     ├─ tun/               TUN 配置固定段校验 / 物化、启停、回滚与启动恢复（P3-004）
│     ├─ basic/             基础设置（P3-005：启动参数解析、关闭行为持久化、开机启动状态服务）
│     ├─ system/            系统集成（P2-004：Windows 系统代理管理与恢复；P3-004：权限检查 `elevation.rs`、Wintun 适配器 / 默认路由探测 `tun.rs`；P3-005：当前用户 Run 开机启动 `autostart.rs`；P3-006：系统托盘 `tray.rs`）
│     ├─ maintenance/       数据与维护（P3-007-A：逻辑配置备份包 v1、本地版本列表 / 导出 / 删除 / 保留上限、诊断信息只读文本导出；P3-007-B：配置恢复 `restore.rs`（整体替换 / 合并、校验、快照、真实 `-t`、回滚）、分级重置 `reset.rs`、`MaintenanceGuard`）
│     ├─ chain/             链式代理（P4-001：链路校验 / 派生节点与链组物化 `plan_chains`、CRUD / 启停服务）
│     ├─ connections/       连接监控（P4-004：运行中核心 `/connections` 白名单投影、脱敏截断、id 校验、关闭指定连接；不写 SQLite）
│     ├─ traffic/           流量统计（P4-005：核心 `/traffic` 流式后台采样 `TrafficManager`、实时速率 / 本次核心累计、分钟 + 本地自然日聚合 `traffic_stats`、24 h 过期分钟清理与断流重连）
│     ├─ database/          SQLite 数据层（P2-001：Database、迁移执行器、profiles 仓储；P3-001：rules 仓储；P3-003：process_rules 仓储；P3-005：settings 键值仓储；P3-007-A：schema_version / 白名单批量设置查询；P3-007-B：`restore.rs` 整表替换 `apply_config_state` / 清空 `clear_data_for_reset`；P4-005：`traffic.rs` 分钟 / 日聚合累加与查询）
│     └─ security/          凭据与脱敏（P1 redact / P2 DPAPI credentials；P3-007-A：全角标点键值边界）
├─ scripts/
│  └─ fetch-mihomo.ps1      按固定版本 + SHA-256 下载 Mihomo 核心二进制
└─ .agent/                  项目管理文档（进度、架构、决策、问题）
```
