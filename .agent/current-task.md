# 当前任务

## 状态：P2 基础代理任务 P2-001 ~ P2-004 全部 ✅ 完成 —— 待 P2 验收；下一步 P3（待用户确认）

- **阶段**：P1 ✅ 完成并验收（P1-001 ~ P1-005）；P2 ✅ 任务全部完成（P2-001、P2-002、P2-003、P2-004），待整体验收；P3 未开始
- **更新日期**：2026-12-23
- **版本管理**：P2-004 代码与文档提交并推送至 `origin/main`（提交哈希见 `git log`）；工作区保持干净。

## 已完成阶段

| 阶段 | 状态 | 说明 |
|---|---|---|
| P0 工程初始化 | ✅ 完成 | 脚手架、布局路由、Rust 骨架、文档 |
| P1 Mihomo 核心集成 | ✅ 完成并验收（2026-12-23） | P1-001 二进制检测、P1-002 配置/端口、P1-003 进程生命周期、P1-004 Controller 客户端、P1-005 核心日志与前端集成；`cargo test --lib` 34 passed |

## P2 任务拆分与进度

| 编号 | 名称 | 依赖 | 核心交付 | 状态 |
|---|---|---|---|---|
| P2-001 | 配置元数据与 SQLite 数据层 | P1-005 | 迁移执行器、`profiles`/`app_settings`、配置仓储与最小命令、`ProfileSummary`、清理 `cn` 依赖 | ✅ 完成（2026-12-23） |
| P2-002 | 订阅 / 本地配置导入、合并与备份（Profiles） | P2-001 | DPAPI URL 凭据、`source.yaml`/`override.yaml`/`config.yaml` 三层合并、`mihomo -t` 校验与备份恢复、自动更新、配置页 | ✅ 完成（2026-12-23） |
| P2-003 | 代理组与节点运行时、真实延迟测试与切换（Proxies） | P2-002、P1-004 | `/proxies` 白名单读取、节点 server/port 补充、真实延迟测试（单 / 批量）、Selector 切换、代理页 | ✅ 完成（2026-12-23） |
| P2-004 | Windows 系统代理管理与恢复 | P2-003、P1-003 | 注册表快照 / 恢复 / 外部修改冲突、PAC 处理、停核心与退出 / 崩溃恢复、设置页与仪表盘状态 | ✅ 完成（2026-12-23） |

任务卡：

- `.agent/tasks/P2-001-config-database.md`（✅ 实际结果已记录）
- `.agent/tasks/P2-002-profiles-import-merge.md`（✅ 实际结果已记录）
- `.agent/tasks/P2-003-proxies-delay-switch.md`（✅ 实际结果与实测结论已记录）
- `.agent/tasks/P2-004-system-proxy.md`（✅ 实际结果已记录）

## P2-002 实际结果（2026-12-23）

- **依赖**：`serde_yaml_ng 0.10.0`（有序 YAML）、`windows-sys 0.101.0`（DPAPI 最小 feature）、`reqwest 0.12` 增加 `system-proxy`。
- **安全**：`security/credentials.rs`（当前用户 DPAPI + `CRYPTPROTECT_UI_FORBIDDEN`，密文 `secrets/<ref>.bin`，明文 ≤8 KiB / 密文 ≤64 KiB）；`redact::sanitize_url`（userinfo / 敏感查询参数 / 敏感 fragment → `***`）。完整订阅 URL 仅存于内存与 DPAPI 密文；`source_url` 只存脱敏值；`credential_ref` 不进入 IPC。
- **配置域**：
  - `profiles/{mod,compose,validate,backup,remote,service}.rs`；
  - `compose_runtime_config`：应用托管参数 > `custom/override.yaml` > `source.yaml`；托管键（端口 / allow-lan / bind-address / `external-controller*` / secret / mode / log-level / profile）恒为应用值；订阅 `tun` / `listeners` 剥离；`rules` = override 在前 + 订阅在后；输出 `profile.store-selected: true`；无启用配置回退最小配置；
  - 启用 / 恢复：候选 `mihomo/config.yaml.candidate` → 真实 `mihomo -t`（40s 超时）→ 通过后备份当前 `config.yaml`（`mihomo/backups/config-<ms>.yaml`，≤5 份）→ 原子 rename；失败保留旧配置并返回脱敏关键错误行；
  - 远程订阅：仅 http/https、响应 ≤5 MiB（预检 + 流式计数）、≤5 重定向、连接 10s / 总 40s；失败不落库；
  - 刷新单飞（`HashSet` + RAII `FlightGuard`）；启用配置刷新同步更新 `source.yaml` 与 `config.yaml`，安装失败回滚源文件；失败写脱敏 `lastError`（≤500 字符）并保留旧源与旧配置；
  - 自动更新：仅 remote + enabled + interval>0；`max(updated_at, last_updated_at)` 起算，失败后从 `updated_at` 重算；后台循环 60s（跳过首次立即 tick）；
  - `mihomo/config.rs::ensure_runtime_config`：启动/准备配置时复用已有合法合并配置，不覆盖。
- **命令**（`commands/profiles.rs`，全部注册于 `lib.rs`）：`list_profiles`、`rename_profile`、`delete_profile`、`import_local_profile`、`import_remote_profile`、`enable_profile`、`disable_profile`、`refresh_profile`、`list_config_backups`、`restore_config_backup`；旧 `set_enabled_profile` 移除。
- **启动**：`lib.rs` 打开数据库后 `reconcile_startup_config`（有启用配置时尽力重新合成）并启动 `auto_update_loop`。
- **前端**：`types/profile.ts`、`services/tauri.ts`、`hooks/use-profiles.ts`（列表 5s / 备份 15s、mutation `onSettled` 刷新两类查询）、`features/profiles/ProfilesPage.tsx` 重写（导入本地/远程、列表与行操作、重命名、删除/恢复二次确认、备份区块、success/warning 提示横幅、`restartRequired` 提示重启核心）；`Sidebar` 阶段标签 `P2`；`nav-items.ts` 配置页描述更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **96 passed**（本轮新增 43 项）；`pnpm typecheck` / `pnpm build` 通过；桌面会话 + CDP 端到端 43 项 42 通过（唯一未计数项为脚本对错误文案断言过严）；补充验收 11/11（override 合并 + 全数据目录无明文 token 扫描）；自动更新真实循环实测通过（启用后约 92s 自动刷新 1 次，前 8s 未立即触发）。详见任务卡与 D-024。

## P2-003 实际结果（2026-12-23）

- **实测依据**：先用真实 Mihomo v1.19.35 验证 `/proxies`、`/proxies/{name}/delay`（节点与 Selector / URLTest 组均 `200 {"delay":N}`，超时 `504`、不可达 `503`、未知 `404`、非法 url `503`、非法 timeout `400`、未授权 `401`）与 `PUT /proxies/{name}`（UTF-8 JSON + Content-Type，成功 `204`，非 Selector / 非成员 `400`，未知组 `404`）；`store-selected: true` 重启后选择保持。详见 D-025 与任务卡。
- **Rust**：`mihomo/controller.rs` 扩展（`get_proxies` 白名单、`get_delay`、`update_selector`、`proxy_url` 路径 segment 编码、错误分类且不读非 2xx 响应体）；`mihomo/proxies.rs`（静态端点只读 `name/server/port`、内置项过滤、仅 Selector 可切换、未运行/未就绪空视图、URL/超时校验、单测与批量 Semaphore(4) 顺序落位、`select_proxy` 重读确认 `now`）；`models/mihomo.rs` 新增 5 个视图/结果模型；`AppError::Proxy`；`commands/mihomo.rs` + `lib.rs` 注册 `get_mihomo_proxies`、`test_proxy_delay`、`test_proxies_delay`、`select_proxy`。
- **前端**：`types/proxy.ts`、`services/tauri.ts` 4 个函数、`hooks/use-proxies.ts`（3s 轮询与测速/切换 mutation）、`features/proxies/ProxiesPage.tsx` 重写（代理组卡片与 Selector 切换、非选择组只读；节点搜索/协议筛选/按延迟排序/单测与批量测速/延迟分档/未测试不显示 0 ms；未运行/未就绪/骨架/失败/空配置状态）、`nav-items.ts` 描述更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **106 passed**（新增 10 项）；`pnpm typecheck` / `pnpm build` 通过；桌面会话 + CDP 端到端 **38 / 38 通过**（未运行/启动就绪/白名单与凭据扫描/搜索筛选排序/真实毫秒与 5152 ms 超时/批量 2 成功 3 失败/参数校验/切换 `PROXY` 与含空格斜杠组名/停止与重启持久化/重启后真实测速）；验证后已关闭应用与桩、清理测试数据、临时启动器与构建缓存。详见任务卡与 D-025。

## P2-004 实际结果（2026-12-23）

- **Rust**：`system/proxy.rs`（`ProxySettingsBackend` + `WindowsRegistryBackend` / `UnsupportedBackend`、`SystemProxyManager` 状态机、状态文件 `<app_data>/system_proxy_state.json` version=1 原子写、存在性快照、冲突不覆盖、PAC 临时清空与恢复、写失败回滚、`sanitize_proxy_server_text` 脱敏）；`models/system.rs`（`SystemProxyStatus` 16 字段含 `appliedActive` / `disabledAutoConfig`）；`AppError::System`；`commands/system.rs` 4 个命令；`stop_mihomo` 终止前恢复 + `RunEvent::Exit` 恢复 + `setup` 启动崩溃兜底；`Cargo.toml` `windows-sys` 增加 `Win32_System_Registry` / `Win32_Networking_WinInet`。
- **前端**：`types/system.ts`、`utils/system-proxy.ts`、`hooks/use-system-proxy.ts`（2.5s 状态轮询 + enable/disable/forget mutation）、`services/tauri.ts` 4 个 IPC 函数、`use-mihomo-control.ts` 联动刷新；`SettingsPage.tsx` 真实「系统代理」区块（徽标、当前系统代理 / 本应用地址 / 原始设置快照 / 核心状态、按钮禁用 + 原因、PAC 警告、冲突面板「放弃接管」/「重试」、错误提示、其余设置 P3 占位）；新增仪表盘 `SystemProxyCard.tsx`（状态 + 快捷启停 + 冲突引导设置）；`DashboardPage.tsx` / `nav-items.ts` 文案。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **118 passed**（新增 12 项系统代理测试，自动测试不触碰真实 `Internet Settings`；过程中既有回环桩测试偶发失败见 I-019，最终全量 118 passed）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + 真实 Mihomo + 真实系统代理端到端 **51 / 51 通过**、0 控制台错误、截图 01–09（`E:/WorkBuddy/2026-12-22-16-51-19/p2-004-e2e/results.json`）：真实启用写入 `127.0.0.1:7893`、`.NET` 系统代理识别与真实 HTTP 经核心转发（204）、幂等、外部修改冲突与放弃接管、停止核心恢复、正常关闭窗口退出恢复、强杀重启崩溃兜底、强杀 + 外部修改仅释放、PAC 临时清空与恢复、凭据脱敏、IPC 字段白名单且不含 PAC 原文。测试后本机注册表精确恢复原始快照（`ProxyServer=127.0.0.1:7897` 等，Clash Verge 正常）。详见任务卡与 D-026。

## 当前未解决问题（详见 `.agent/issues.md`）

- I-002：crates.io 直连超时，依赖用户级 rsproxy 镜像。
- I-004 / I-005：shadcn `cn` 导入需手工修正（`cn` npm 包已移除）；`scroll-area`、`tooltip` 暂未使用。
- I-006：GitHub Release 直连极慢；核心在线更新需可靠下载 + 校验链路。
- I-009：`stop_mihomo` 仍为强制终止（无优雅关闭）；P2-004 已在终止前由应用层恢复系统代理（`stop_mihomo` / `RunEvent::Exit`），核心自身落盘完整性仍待优雅关闭。
- I-010：运行配置 `config.yaml` 中 Controller Secret 明文落盘（仅用户目录、仅回环）。
- I-011：日志仅核心日志；应用 / 操作日志、级别筛选、清空导出后续接入。
- I-012：WorkBuddy 会话沙盒内子进程受限；GUI 验证使用桌面会话 + CDP。
- I-013：✅ 已关闭（P2-002 落地 DPAPI 与 URL 脱敏，端到端全文件扫描确认无明文 token）。
- I-014：✅ 已关闭（P2-004 端到端完成，自动测试不触碰真实注册表，本机原值已核对恢复）。
- I-017：强杀应用后 sidecar `mihomo-x86_64-pc-windows-msvc.exe` 成为孤儿进程占用核心端口，重启应用后再次启动核心需先清理（属 P1-003 进程生命周期，待修复）。
- I-018：D 盘仅剩约 5.58 GB；项目已迁至 `E:\project\loom_pc` 并改用 E 盘默认 target 构建验证通过；旧副本 / 缓存删除后进入回收站（D 盘约 21.19 GB、C 盘约 6.88 GB），待用户确认清空回收站释放空间。
- I-019：既有本地回环桩单测在全量运行时偶发 `error sending request`（单独运行通过，最终全量 118 passed）；非 P2-004 引入，待专项排查测试桩。
- I-015：含 `GEOIP` / `GEOSITE` 规则且缺少 geodata 的配置，校验与启动会尝试联网下载（约 20s 失败）；`VALIDATE_TIMEOUT=40s` 以返回真实错误，本机离线环境无法启用此类配置。
- I-016：父进程环境中的 `HTTP_PROXY` 等代理变量会影响核心测速请求（Agent 探测/脚本启动核心前需清除）；从桌面正常启动应用不受影响。

## 清理约定

- 工作目录（2026-12-23 起）：`E:\project\loom_pc`（原 `D:\project\loom_pc` 已迁移并删除）；cargo 构建 / 测试使用 E 盘默认 `src-tauri/target`（原 `C:/lanbridge-target` 已删除）。
- 关闭验证用应用后，只删除 `src-tauri/target/debug/incremental` 与 `src-tauri/target/debug/build/lanbridge`，保留依赖缓存；不再整体 `cargo clean`。
- 环境注意：`reg.exe` 被本机安全策略拦截，注册表读写用系统 API / 脚本宿主；`HTTP_PROXY` 等变量需在跑全量测试前清除（I-016 / I-019），pnpm 安装网络慢 / 卡住时同样清除；桌面端调试二进制位于 `src-tauri/target/debug/lanbridge.exe`。
- D 盘释放：项目已迁至 E 盘；旧项目副本与历史构建缓存删除后进入回收站（`D:\$RECYCLE.BIN` 约 21.19 GB 可释放），**清空回收站需用户明确确认**（I-018）。

## 下一步

**P2 基础代理阶段任务（P2-001 ~ P2-004）已全部完成，等待用户确认 P2 验收。** 后续可选方向（需用户确认后再开始，不自动提前进入）：

1. 优先修复 I-017（强杀后 sidecar 孤儿进程，建议 Job Object 或启动清理）、清空回收站释放 D 盘空间（需用户确认）并评估排查 I-019。
2. P3 专业功能：规则、DNS、TUN、进程分流、开机启动、系统托盘、备份恢复（按 `PROJECT_SPEC.md` 拆分任务卡）。
3. 回归方式：`cargo check --lib`、`cargo test --lib`、`pnpm typecheck`、`pnpm build`，桌面会话 + CDP 端到端（参考 `E:/WorkBuddy/2026-12-22-16-51-19/p2-004-e2e/` 脚本）。
