# 当前任务

## 状态：P1、P2 全部完成并通过验收；P3 专业功能全部完成并通过整体验收（P3-001 ~ P3-007 ✅，2026-12-26 端到端 42/42、0 控制台错误）；P4 特色功能全部完成并通过整体验收（P4-001 链式代理与多级链路 ✅ 2026-12-26，端到端 34/34、单测 290 passed；P4-002 链路诊断与出口 IP 检测 ✅ 2026-12-26，端到端 21/21、单测 296 passed；P4-003 DNS 诊断 ✅ 2026-12-27，端到端 25/25、单测 313 passed、69 命令；P4-004 连接监控 ✅ 2026-12-27，端到端 22/22、0 控制台错误、单测 320 passed、71 命令；P4-005 流量统计 ✅ 2026-12-27，端到端 22/22、0 控制台错误、单测 333 passed、72 命令；穿插修复 FIX-001 ✅ 2026-12-27，端到端 13/13、单测 326 passed、0 控制台错误；P4-ACCEPT 整体验收 ✅ 2026-12-27，端到端 25/25、0 控制台错误、单测 333 passed、72 命令、schema 5）；P5 发布与稳定性进行中（P5-001 品牌图标、版本信息与安装包基础配置 ✅ 2026-12-27，`check:version` 通过、单测 333 passed、`pnpm tauri build` exit 0、NSIS currentUser + SimpChinese/English、MSI zh-CN；P5-002 安装 / 升级 / 卸载生命周期 ✅ 2026-12-28，端到端 28/28、0 控制台错误、单测 342 passed、交付包重新构建并同步；P5-003 自动更新（应用 + 核心）与完整性校验 ✅ 2026-12-28，真实端到端 49/49、0 控制台错误、无 FATAL、单测 363 passed、78 命令、交付包重新构建并同步；公开发布 v0.1.0 ✅ 2026-12-28（仓库转公开、MIT LICENSE、面向用户 README、发布脚本 `scripts/publish-release.mjs`、GitHub Release `v0.1.0` 四资产、应用默认端点线上检查更新 7/7 验证）；P5-004 崩溃日志与稳定诊断 🟡 下一步；P5-005 配置迁移与升级兼容、P5-006 安全审查、P5 整体验收 待开始）

- **阶段**：P1 ✅ 完成并验收（P1-001 ~ P1-005，补充 P1-006 修复 I-017）；P2 ✅ 任务全部完成并通过整体验收（P2-001 ~ P2-004，2026-12-24）；P3 ✅ 任务全部完成并通过整体验收（P3-001 ~ P3-003，2026-12-24；P3-004 ~ P3-007-A，2026-12-25；P3-007-B，2026-12-26；P3 整体验收 2026-12-26，端到端 42/42）；P4 ✅ 全部完成并通过整体验收（P4-001 链式代理与多级链路 ✅ 2026-12-26，端到端 34/34、单测 290 passed；P4-002 链路诊断与出口 IP 检测 ✅ 2026-12-26，端到端 21/21、单测 296 passed；P4-003 DNS 诊断 ✅ 2026-12-27，端到端 25/25、单测 313 passed、69 命令；P4-004 连接监控 ✅ 2026-12-27，端到端 22/22、单测 320 passed、71 命令；P4-005 流量统计 ✅ 2026-12-27，端到端 22/22、单测 333 passed、72 命令；穿插修复 FIX-001（I-027 / I-025 / I-023）✅ 2026-12-27；P4-ACCEPT 整体验收 ✅ 2026-12-27，端到端 25/25、0 控制台错误、单测 333 passed、72 命令、schema 5）；P5 🟡 发布与稳定性进行中（P5-001 品牌图标、版本信息与安装包基础配置 ✅ 2026-12-27，`check:version` 通过、单测 333 passed、`pnpm tauri build` exit 0；P5-002 安装 / 升级 / 卸载生命周期 ✅ 2026-12-28，端到端 28/28、0 控制台错误、单测 342 passed；P5-003 自动更新（应用 + 核心）与完整性校验 ✅ 2026-12-28，端到端 49/49、0 控制台错误、单测 363 passed、78 命令；公开发布 v0.1.0（仓库公开、MIT LICENSE / README、发布脚本、GitHub Release 四资产）✅ 2026-12-28；P5-004 ~ P5-006 与 P5 整体验收待开始）
- **更新日期**：2026-12-28
- **版本管理**：P3 整体验收（P3-ACCEPT）文档与记录已提交并推送至 `origin/main`；P4-001 与专项验证（订阅导入 / 代理切换）文档与记录已提交并推送至 `origin/main`（2026-12-26）；P4-002 文档与记录已提交并推送至 `origin/main`（2026-12-26）；P4-003 文档与记录已提交并推送至 `origin/main`（2026-12-27）；P4-004 文档与记录已提交并推送至 `origin/main`（2026-12-27）；FIX-001 文档与记录已提交并推送至 `origin/main`（2026-12-27）；P4-005 文档与记录已提交并推送至 `origin/main`（2026-12-27）；P4-ACCEPT 文档与记录已提交并推送至 `origin/main`（2026-12-27）；P5-001 文档与记录已提交并推送至 `origin/main`（2026-12-27）；P5-002 文档与记录已提交并推送至 `origin/main`（2026-12-28）；P5-003 文档与记录已提交并推送至 `origin/main`（2026-12-28）；公开发布 v0.1.0（仓库公开、MIT LICENSE / README、发布脚本、GitHub Release）文档与记录已提交并推送至 `origin/main`（2026-12-28）。

## 已完成阶段

| 阶段 | 状态 | 说明 |
|---|---|---|
| P0 工程初始化 | ✅ 完成 | 脚手架、布局路由、Rust 骨架、文档 |
| P1 Mihomo 核心集成 | ✅ 完成并验收（2026-12-23）；P1-006 补充修复 2026-12-24 | P1-001 二进制检测、P1-002 配置/端口、P1-003 进程生命周期、P1-004 Controller 客户端、P1-005 核心日志与前端集成；P1-006 Job Object 守护（I-017）；全量 `cargo test --lib` 122 passed |

## P5 任务拆分与进度（发布与稳定性）

| 编号 | 名称 | 依赖 | 核心交付 | 状态 |
|---|---|---|---|---|
| P5-001 | 品牌图标、版本信息与安装包基础配置 | P0-001、P4-ACCEPT | LanBridge 品牌图标集（SVG 源 + `tauri icon` 全量生成，窗口 / 托盘 / 安装器 / Store 资源）；统一版本与发布元数据（publisher / copyright / description / category、`check:version` 校验脚本）；NSIS（currentUser、简中 + 英文、安装器图标、禁降级）与 MSI（zh-CN）基础配置；阶段标签切换 P5；重新打包核对 `.exe` 版本资源与安装包 | ✅ 完成（2026-12-27；`check:version` 通过、单测 333 passed、`pnpm tauri build` exit 0；NSIS 22,770,154 B、MSI zh-CN 33,091,584 B） |
| P5-002 | 安装 / 升级 / 卸载生命周期 | P5-001、P2-004、P3-005 | NSIS 安装 / 卸载钩子与卸载流程：停止运行中实例与核心、恢复系统代理、清理 Run / StartupApproved 开机启动；卸载时用户数据保留 / 清理策略；升级保留用户配置；MSI 卸载行为核对；安装 → 运行 → 升级 → 卸载真实端到端 | ✅ 完成（2026-12-28；真实端到端 28/28、0 控制台错误；单测 342 passed；`--installer-cleanup` 辅助模式 + `nsis/installer-hooks.nsh`；修复核心二进制定位优先级；MSI 残留开机启动登记 I-035） |
| P5-003 | 自动更新（应用 + 核心）与完整性校验 | P5-001、P1-001（I-006） | Tauri updater 签名密钥 / 更新端点（可配置）与检查更新、下载进度、签名校验、安装重启；设置页 / 关于更新入口；核心在线更新设计（镜像回退 + 官方 SHA-256 固定校验，不执行未验证二进制）；失败提示与回滚 | ✅ 完成（2026-12-28；真实端到端 49/49、0 控制台错误、无 FATAL；单测 363 passed、命令 72 → 78；Minisign 签名清单 `latest.json` + `.sig`；应用更新 `/S /UPDATE /R` 真实升级 0.1.0 → 0.1.1；核心镜像回退 + SHA-256 + 版本探测 + `core_state.json` override 与回滚；交付包重新构建并同步） |
| P5-004 | 崩溃日志与稳定诊断 | P1-005、P3-007-A | Rust panic hook / 关键错误崩溃记录（脱敏、大小上限、轮转）；WebView 前端未捕获错误上报；启动失败记录；诊断导出纳入崩溃日志摘要；日志页 / 设置页展示 | 待开始 |
| P5-005 | 配置迁移与升级兼容 | P2-001、P3-007 | 应用数据版本标记与迁移框架（schema 迁移已具备，补配置 / 数据兼容层）；旧版本数据升级兼容（profile / 设置 / 规则 / 链 / 流量）；升级保留用户配置验证；降级保护与迁移前备份 | 待开始 |
| P5-006 | 安全审查 | 全部 | IPC 命令与 capabilities / CSP 最小权限审计；凭据与日志脱敏审计；依赖审计（cargo / pnpm）；安装包完整性与签名说明；敏感文件权限与卸载残留审查；输出安全审查报告并修复发现项 | 待开始 |
| P5 验收 | 整体验收 | P5-001 ~ P5-006 | 安装、运行、升级、卸载流程完整；升级保留用户配置；卸载 / 退出不留错误系统代理或残留核心进程；发布验收清单核对（Windows 10 实测，Windows 11 说明） | 待开始 |

## 公开发布 v0.1.0（2026-12-28）

- **结果**：✅ 仓库 `1005349377/LanBridge` 由 private 转为 public；GitHub Release `v0.1.0` 已发布（非 draft、非 prerelease、latest，tag 指向 `a185fd1`），4 个资产：`LanBridge_0.1.0_x64-setup.exe`（22,866,767 B）、`LanBridge_0.1.0_x64_zh-CN.msi`（33,222,656 B）、`latest.json`（1,001 B）、`latest.json.sig`（396 B）。
- **许可与文档**：新增 `LICENSE`（MIT，Copyright 2026 LanBridge Contributors），`package.json` / `src-tauri/Cargo.toml` 加 `license = "MIT"`；README 重写为面向用户 + 开发者（下载与 0.1.0 哈希、SmartScreen 未签名提示、快速上手、页面说明、自动更新、已知限制、数据与隐私、开发、发布版本、目录结构、许可与第三方 Mihomo GPL-3.0、免责声明）；`release-notes/v0.1.0.md` 为 Release 正文；`.gitignore` 增加 `dist-release/`。
- **发布脚本**：`scripts/publish-release.mjs`（`--help`）：校验三处版本一致 → 拷贝安装包并签名 → key id 与 `src-tauri/keys/updater.pubkey` 比对 → 生成 `latest.json` + `latest.json.sig`（输出 `dist-release/<tag>/`，不入库）→ `--publish` 创建 / 更新（`--replace`）GitHub Release 并上传资产 → 校验 `releases/latest` 非草稿非预发布、`releases/latest/download/latest.json(.sig)` 与本地字节一致、完整下载安装包比对 SHA-256 与大小；支持 `--extra-asset`、`--core`、`--proxy`、`--no-download-verify`。私钥与口令仅经 `LANBRIDGE_UPDATER_KEY` / `LANBRIDGE_UPDATER_KEY_PASSWORD`（或参数）传入，不落盘。
- **发布前验证**：临时单测调用应用真实代码（`update::verify::verify_bytes` + `manifest::parse_manifest` + `windows_asset`）验证生成的 `latest.json` 清单签名、安装包签名、大小与 URL 通过（1 passed），随后已还原临时测试改动；`cargo test --lib` 保持 363 passed。
- **发布后真实验证**（`p5-003/release/verify-release.json`，7/7 通过、0 控制台错误）：安装 0.1.0 交付包 → 清空代理环境变量启动（仅依赖 Windows 系统代理 `127.0.0.1:7897`）→ 默认端点 `https://github.com/1005349377/LanBridge/releases/latest/download/latest.json` 检查更新 4,541 ms 成功：应用 `up_to_date`「当前已是最新版本（v0.1.0）」、核心 `up_to_date`「更新源未提供核心更新信息」；设置页展示「应用：已是最新版本 / 核心：核心已是最新」、无横向溢出（`release/verify-release-settings.png`）；`--installer-cleanup` 正常退出、卸载完成；`cleanup.mjs` 再次 `CLEANUP OK hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`（真实数据还原）。
- **独立匿名校验**：不带 token 访问 GitHub API `releases/latest` 为 `v0.1.0`，4 个资产 `state=uploaded` 且大小一致；`releases/latest/download/latest.json(.sig)` 与安装包经 302 到 `release-assets.githubusercontent.com` 返回 200、大小一致；Release 页面 200；tag 指向 `a185fd1`。
- **提交**：`58b0e51`（LICENSE / README）、`a185fd1`（发布脚本与 Release 说明）已推送 `origin/main`；`v0.1.0` tag 与 Release 已创建。D-048；新增 I-037。
- **注意**：`.agent/` 与 `AGENTS.md` 等内部文档随仓库公开（含本机路径与内部验收记录，无密钥 / 口令 / 私钥）；签名私钥仍仅离线保存于 `p5-003/keys/updater.key`，需离线备份。

## P5-003 实际结果（2026-12-28）

- **结果**：✅ 完成。应用 + 核心自动更新与完整性校验落地；真实端到端 **49 / 49 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-003/results.json` / `logs/e2e.log`）；全量单测 **363 passed / 0 failed**（基线 342 + 新增 21：`update` 19、`mihomo::binary` +2）；IPC 命令 72 → **78**。
- **后端**：`update/{mod,manifest,verify,core_update}.rs`（新增）：Minisign 验签（公钥 `src-tauri/keys/updater.pubkey` 入库 `include_str!`，私钥离线不入库）；清单 `latest.json` + 同址 `.sig`，仅 HTTPS、回环允许 HTTP 且 `no_proxy`；设置持久化 `update_settings`（`endpoint` 默认 GitHub Releases `latest.json`、`autoCheck` 默认 false）；`check_updates` 验签解析后比较应用 semver 与核心哈希（核心按哈希差异判定可用），清单获取 / 验签失败时核心阶段置 `Error`；`download_app_update` 暂存 `updates\app\*.part` → rename，进度事件 `update://state`（约 120 ms 节流），上限 1 GiB，严格比对声明大小 + SHA-256 + Minisign 验签，任何失败清理暂存；`install_app_update` 再次校验后 `spawn <file> /S /UPDATE /R`，等待安装器退出码（非 0 → Error，成功延时后退出）；`download_core_update` 按 `core.urls` 镜像回退（汇总逐镜像原因），大小 + SHA-256 + `probe_binary_version` 必须等于清单版本，替换时先清 TUN / 恢复代理 / 停核心 → `.p5-003.new` / `.p5-003.bak` 原子替换 → 写 `core_state.json`（`version/sha256/appVersion`）→ 重检必须 Ready 且版本 / 哈希匹配，否则回滚并清 override；启动清理遗留 `updates/` 暂存（`cleanup_stale_staging`）。`mihomo/binary.rs`：override 仅当 `appVersion == CARGO_PKG_VERSION` 生效，哈希不符时 `inspect_core_resolved` 早退为 `checksum_mismatch`（`checksumOk=false`、`available=false`、`version=null`、不执行该文件）。`commands/update.rs` 6 命令（`get_update_state` / `save_update_settings` / `check_updates` / `download_app_update` / `install_app_update` / `download_core_update`）；`AppError::Update`（「更新错误：…」）；并发保护「已有更新操作正在进行，请稍候」。
- **前端**：`types/update.ts`、`services/tauri.ts` 6 函数、`hooks/use-update.ts`（`["update","state"]` 查询 + `update://state` 事件监听合并）、`features/settings/AppUpdateSection.tsx`（更新源与自动检查、应用更新卡片、核心更新卡片、进度、错误提示、守卫按钮）、`SettingsPage.tsx`、`TopBar.tsx` 更新入口与提示点（`topbar-update-entry` / `topbar-update-dot`）。首轮验收后修复两处界面问题：`up_to_date` 阶段重复消息（兜底消息排除 `up_to_date` / `available`）、核心说明中的字面量反引号。
- **夹具与验收脚本**（`p5-003/`）：`make-fixtures.mjs`（真实核心末追加数据生成 `mihomo-padded.exe` 61,185,067 B / SHA-256 `6b77673d…c464f799`、`mihomo-padded-b.exe`、`bogus-core.bin`、0.1.1 包副本与篡改副本、12 个签名清单场景）；`server.mjs` 本地更新源（18080，限速 / 截断 / 404 镜像 / 请求记录）；`e2e.mjs` 49 项；`prep.mjs` / `restash.mjs` 暂存真实 AppData；`cleanup.mjs` 收尾。
- **端到端覆盖**：A 基线 → B 安装 0.1.0 → C 启动 / 初始状态 / 端点校验 / 设置持久化 / 代理接管 / UI 初始 → D 错密钥、篡改签名、畸形 JSON、缺平台、无核心清单拒绝（下载被拒、消息 1 条）→ E 应用更新可用、UI、SHA / 签名 / 大小不符拒绝、下载进度、幂等、下载后篡改 / 删除被拒、重下就绪 → F 真实安装 0.1.0 → 0.1.1（安装器清理日志 `purge_autostart=false signaled=true result: ok`、代理还原、配置与 DB 保留、新版本启动清理 `updates/`、0.1.1 复检）→ G 核心镜像回退失败（404 / 坏哈希 / 截断逐镜像原因）、版本探测不符放弃、正常更新（`sourceIndexesSeen=[1,2,3]`、`core_state.json` 落盘、无 `.bak/.new`）、核心重启与代理恢复、再次检查 UpToDate 与守卫、跨重启 override 持久、`appVersion` 改为 0.1.0 后判 `checksum_mismatch`（不执行）、恢复后 ready、`autoCheck` 重启约 6 s 自动检查 → Z 0 控制台错误。
- **清理与还原**：`cleanup-report.json` `ok:true`（`restoreInfo` Roaming / Local 均为 stash）；真实 Roaming 16 / 16 文件 SHA-256 与清单一致、备份副本完整；系统代理 5 项回基线、Run / StartupApproved / 卸载项（HKCU & HKLM）/ `Software\LanBridge` / 快捷方式 / 安装目录均无残留；无 `lanbridge` / `mihomo` 进程与测试端口占用；`clash-verge:27080`、`verge-mihomo:49888` 未受影响；恢复数据无 `core_state.json` 与 `updates/`。二轮运行前用 `restash.mjs` 再次暂存真实 AppData（prep 因备份目录已存在拒绝重跑），未重跑 prep。
- **自动化基线**：`pnpm check:version`（0.1.0 三处一致）、`pnpm typecheck`、`pnpm build`、`cargo check --lib` 0 warning、`cargo test --lib` 363 passed；0.1.0 全量重建 exit 0（`tauri-build-010.log`），临时 0.1.1 NSIS 构建 exit 0（`tauri-build-011.log`，已删除 target 中 0.1.1 产物，版本与 `Cargo.lock` 已恢复 0.1.0）。
- **交付产物**（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换 P5-002 旧构建）：`LanBridge_0.1.0_x64-setup.exe` 22,866,767 B SHA-256 `3ee8cbbb5b05056e45b952fb27d0c62eb4a3a9e67015f016bef637853ddb19b4`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,222,656 B SHA-256 `eb1e5383a269c17ce6d1f564353badd7ddef36b03a0a4cd1062c3322f739220f`。0.1.1 测试包仅存验收目录 `pkgs/011/`（不入交付、不入库）。
- **决策 / 问题**：D-047；I-006 关闭（核心在线更新已提供镜像回退 + SHA-256 + 版本探测 + 不执行未验证二进制）；新增 I-036（在线更新 override 绑定应用版本，应用升级后旧 override 失效并按随包基准判 `checksum_mismatch`）。任务卡 `.agent/tasks/P5-003-auto-update.md`。
- **下一步**：P5-004 崩溃日志与稳定诊断。

## P5-002 实际结果（2026-12-28）

- **结果**：✅ 完成。安装 / 升级 / 卸载生命周期落地；真实端到端 **28 / 28 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-002/e2e-run2.log` / `results.json`）；全量单测 **342 passed / 0 failed**（基线 333 + 新增 9：`system::installer` 5、`system::autostart` 2、`mihomo::binary` 2）。
- **实现**：`system/installer.rs`（新增）无界面辅助模式 `lanbridge.exe --installer-cleanup [--purge-autostart] [--log-file <path>]`：触发命名事件 `Local\LanBridge.ShutdownRequest` → 主实例 `spawn_shutdown_listener` 收到后 `app.exit(0)` 走正常退出（恢复系统代理 / 清理 TUN / 停止核心）；等待其它 `lanbridge.exe`（≤10 s）与 `<自身目录>\mihomo.exe`（≤4 s），超时强杀兜底；`%APPDATA%\com.lanbridge.desktop` 存在时 `startup_recovery()`（仅注册表仍等于接管值时还原）+ `clear_tun_on_exit`；`--purge-autostart` 调 `autostart::purge_entry` 删除 `Run\LanBridge` 与 `StartupApproved\Run\LanBridge` 并回读校验；逐行日志、退出码 0/1。`autostart.rs` 新增 `delete_approved_state` / `purge_entry`。`nsis/installer-hooks.nsh` + `tauri.conf.json` `nsis.installerHooks`：`PREINSTALL` 停止实例 + 恢复代理（不带 `--purge-autostart`，保留开机启动）；`PREUNINSTALL` 停止实例 + 恢复代理 + 清理 Run / StartupApproved（含空键）+ 原生 `DeleteRegValue` 兜底；`POSTUNINSTALL`（非更新）清理 `HKCU\Software\LanBridge\LanBridge`（安装位置默认值、`Installer Language`）与空键；卸载默认保留 AppData，`/DELETEAPPDATA` 删除。
- **端到端发现并修复**：
  - **核心二进制定位优先级缺陷（`mihomo/binary.rs`，已修复）**：原先编译期源码目录 sidecar 优先于可执行文件同目录，构建机上安装版会运行源码目录核心而不是安装目录核心（核心进程名 `mihomo-x86_64-pc-windows-msvc`，`--installer-cleanup` 按安装目录查找核心进程也会落空）。改为「同目录 `mihomo.exe` → 同目录 triple 名 → 源码目录」，新增 2 项单测；0.1.0（NSIS + MSI）与 0.1.1（NSIS 测试包）均已重新构建。
  - 环境漂移：Clash Verge `verge.yaml` 于 10:14:23 将 `enable_system_proxy` 改为 `false`（`ProxyEnable` 1→0），与代码无关；测试前恢复 10:12 基线，收尾确认一致。
  - 验收脚本修正：msiexec 反斜杠路径（1619）、D5/D6 日志读取、MSI 公共快捷方式位置核对。
- **验收要点**：升级（0.1.0 → 0.1.1，运行中静默）退出码 0、代理回到原始基线、状态文件清除、AppData（DB schema 5 / `basic_settings` / profile / `config.yaml`）与 Run / StartupApproved 保留；降级 0.1.0 静默被拒；运行中静默卸载恢复代理并清理安装目录 / 快捷方式 / 卸载项 / `HKCU\Software\LanBridge` / Run / StartupApproved（空键）/ 临时日志，数据默认保留；重装复用数据（开机启动为未启用）；`/S /DELETEAPPDATA` 删除两处 AppData；辅助模式带主实例正常退出、无主实例幂等；MSI perMachine（`C:\Program Files\LanBridge`）安装 / 运行 / 正常退出 / 卸载实测通过。
- **MSI 边界（I-035）**：MSI 模板无自定义钩子，卸载不清理 `Run\LanBridge` 与 `StartupApproved\Run\LanBridge`（实测残留），也无删除应用数据选项；NSIS 为推荐分发格式。
- **清理与还原**：`cleanup-report.json` `ok:true`；Roaming 16/16 文件 SHA-256 与 `appdata-manifest.json` 一致、Local `EBWebView`（1034 文件 / 241 MB）完整、系统代理 5 项回到基线（`ProxyEnable=1`、`127.0.0.1:7897`、原始长 `ProxyOverride`）、Run / StartupApproved（键不存在）/ 卸载项（HKCU & HKLM）/ `Software\LanBridge`（HKCU & HKLM）/ 快捷方式（用户与公共）/ 安装目录均无残留、无 `lanbridge` / `mihomo` 进程与端口占用、用户 Clash 进程 `clash-verge:27080`、`verge-mihomo:49888` 未受影响。备注：Roaming 暂存目录收尾期间缺失（原因未查明），由 prep 阶段逐文件校验过的 `backup/appdata-backup` 还原。
- **自动化基线**：`pnpm check:version`（0.1.0 三处一致）、`pnpm typecheck`、`pnpm build`、`cargo check --lib` 0 warning、`cargo test --lib` 342 passed。
- **交付产物**（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换 P5-001 旧构建）：`LanBridge_0.1.0_x64-setup.exe` 22,774,917 B SHA-256 `111df53b5e26d03bf4a409773f5be533b30d28e45024ca3213cf001b1a4e1856`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,095,680 B SHA-256 `1fc9cac1aeff2d3324fbf352d3fa56fb84dcf31faedc62e19fb2cb91aa887875`。0.1.1 测试包仅存验收目录 `pkgs/011/`（不入交付、不入库）。
- **决策 / 问题**：D-046、I-035。任务卡 `.agent/tasks/P5-002-install-lifecycle.md`。
- **下一步**：P5-003 自动更新（应用 + 核心）与完整性校验（含 I-006）。

## P5-001 实际结果（2026-12-27）

- **结果**：✅ 完成。品牌图标（`assets/brand/app-icon.svg` → `pnpm tauri icon` 生成 `src-tauri/icons/` 全量桌面图标，32 / 64 / 128 / 128@2x、`icon.ico` 6 尺寸、`icon.icns`、`icon.png`、`Square*Logo`、`StoreLogo`；删除 `android/`、`ios/`）；`scripts/check-version.mjs` + `pnpm check:version`（三处 0.1.0 一致 exit 0、人为不一致 exit 1）；`tauri.conf.json` 元数据（publisher / copyright / category / short / long description）与 Windows 配置（`allowDowngrades=false`、`webviewInstallMode=downloadBootstrapper(silent)`、NSIS `currentUser` + `[SimpChinese, English]` + `installerIcon/uninstallerIcon=icons/icon.ico` + `startMenuFolder=LanBridge`、WiX `language=zh-CN`）；阶段标签 `P5 · 发布与稳定性`（`app_info.rs`、`Sidebar.tsx` 兜底、`lib.rs`）；决策 D-045。
- **检查**：`pnpm check:version` / `pnpm typecheck` / `pnpm build` 通过；`cargo check --lib` 0 warning；`cargo test --lib` 首轮 1 项既有回环桩偶发失败（I-019），单独复跑与全量复跑 **333 passed**。
- **打包**：`pnpm tauri build` exit 0（release 4m08s / 总计 5m28s）；`lanbridge.exe` 版本资源 ProductName / CompanyName `LanBridge`、LegalCopyright `Copyright © 2026 LanBridge`、FileVersion / ProductVersion `0.1.0`；`installer.nsi` 核验 `INSTALLMODE currentUser`、`RequestExecutionLevel user`、`MUI_LANGUAGE SimpChinese` + `English`、`MUI_ICON`/`MUI_UNICON` → 新 `icon.ico`、`STARTMENUFOLDER LanBridge`；`main.wxs` 核验 `Manufacturer=LanBridge`、`Version=0.1.0`、`ProductIcon` = 新 `icon.ico`（`resources/icon.ico` 与 `src-tauri/icons/icon.ico` 哈希一致 `bafbd519…`）。
- **产物**（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换旧产物）：`LanBridge_0.1.0_x64-setup.exe` 22,770,154 B SHA-256 `f1ea25e290bb375100e17d40e9cb3986b5645c89f9666d09d0b855450e7546ac`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,091,584 B SHA-256 `7d2ce16738950c309c723387b52a34542fc78ddd4f837a8dd5625f45b719671d`；旧 `_en-US.msi` 已移除。日志 `E:/WorkBuddy/2026-12-22-16-51-19/p5-001/`。
- **下一步**：P5-002 安装 / 升级 / 卸载生命周期（NSIS 钩子：停实例 / 核心、恢复系统代理、清理 Run / StartupApproved；卸载数据保留 / 清理策略；升级保留配置；真实安装 → 运行 → 升级 → 卸载端到端）。

## P4 任务拆分与进度（特色功能）

| 编号 | 名称 | 依赖 | 核心交付 | 状态 |
|---|---|---|---|---|
| P4-001 | 链式代理与多级链路 | P2-002、P3-001 ~ P3-003、P3-004、P3-007-B | 真实 Mihomo `dialer-proxy` 多级链路实验；`chain_configs` 表 + 0004 迁移；链路 CRUD / 启停；派生节点 + 链代理组物化进运行配置（三层合并后再应用、订阅更新不覆盖）；真实 `mihomo -t` 校验与失败回滚；链组可被规则 / 进程规则 / MATCH 策略选用；链式代理页 | ✅ 完成（2026-12-26；端到端 34/34、0 控制台错误；单测 290 passed；schema 4、5 命令） |
| P4-002 | 链路诊断与出口 IP 检测 | P4-001 | 链路连通性 / 逐跳 TCP·TLS·DNS 检测、延迟、失败原因与诊断日志；出口 IP 真实检测（经链 vs 直连）；仪表盘出口 IP 卡片 | ✅ 完成（2026-12-26；端到端 21/21、0 控制台错误；单测 296 passed、68 命令） |
| P4-003 | DNS 诊断 | P3-002 | 经核心 DNS 的域名解析诊断（记录类型、耗时、结果 / 命中策略 / fake-ip）、与当前 DNS 覆写联动展示、诊断导出纳入 | ✅ 完成（2026-12-27；端到端 25/25、0 控制台错误；单测 313 passed、69 命令） |
| P4-004 | 连接监控 | P1-004 / P2-003 | Mihomo `/connections` 白名单模型、当前连接列表（来源 / 目标 / 进程 / 规则 / 策略 / 流量 / 时间）、搜索筛选、关闭指定连接、实时刷新；不写 SQLite | ✅ 完成（2026-12-27；端到端 22/22、0 控制台错误；单测 320 passed、71 命令） |
| P4-005 | 流量统计 | P4-004 相关能力 | 真实上行 / 下行速率与累计流量（Mihomo `/traffic` 数据源）、`traffic_stats` 分钟 / 本地自然日聚合、仪表盘 / 顶栏展示、分钟明细 24 h 清理 | ✅ 完成（2026-12-27；端到端 22/22、0 控制台错误；单测 333 passed、72 命令、schema 5） |
| P4 验收 | 整体验收 | P4-001 ~ P4-005 | 链式代理真实生效并能验证出口 IP；连接列表来自 Mihomo API；流量数据有真实来源；DNS 诊断真实结果 | ✅ 完成（2026-12-27；端到端 25/25、0 控制台错误；单测 333 passed、72 命令、schema 5；无业务代码变更） |

任务卡：`.agent/tasks/P4-001-chain-proxy.md`、`.agent/tasks/P4-002-chain-diagnosis-exit-ip.md`、`.agent/tasks/P4-003-dns-diagnosis.md`、`.agent/tasks/P4-004-connections.md`、`.agent/tasks/P4-005-traffic-stats.md`（均已完成并记录实际结果）。

## P4-005 实际结果（2026-12-27）

- **前置实验**：真实 Mihomo v1.19.35 `GET /traffic`（Bearer）返回 chunked 流，约每 1 s 一行 `{"up":0,"down":0,"upTotal":0,"downTotal":0}`；`up`/`down` 为上一秒收发字节数（B/s），`upTotal`/`downTotal` 为核心自启动累计并与 `/connections` 的 `uploadTotal`/`downloadTotal` 一致；空闲仍推 0；多流并发均收到 tick；核心退出流即断；401 未授权（`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-experiment/`）。环境 `NO_PROXY=127.0.0.1,…` 会使 curl 绕过混合端口，端到端需清除并 `--noproxy ""`。
- **后端**：迁移 `0005_traffic_stats.sql`（schema 4 → **5**）：`traffic_stats(id, period_start, period_type CHECK IN ('minute','day'), upload_bytes, download_bytes)` + 唯一索引 `(period_type, period_start)`，仅聚合字节；`database/traffic.rs`（`add_traffic` 单事务分钟 + 日两行 UPSERT 累加、`day_totals`、`minute_rows_since`、`prune_minute_rows` 只删分钟行、`TrafficRow`）；`database/restore.rs::clear_config_data` 替换为 `clear_data_for_reset(include_traffic: bool)`（`config` 保留流量、`all` 同事务清空）；`models/traffic.rs`（`TrafficBucket`、`TrafficState` 12 字段 camelCase）；`mihomo/controller.rs` 新增独立流式客户端 `stream_http`（`no_proxy`、不跟随重定向、仅 800 ms 连接超时）与 `open_traffic_stream()`（`GET /traffic` Bearer，401/403 → `Unauthorized`）；`traffic/service.rs`（`TrafficManager` / `TrafficRuntime`、`parse_traffic_tick` 白名单 4 数值字段、`minute_start_ms`、`local_day_start_ms` Windows 经 `GetLocalTime` + `days_from_civil` + 分钟取整消除系统调用抖动、`apply_tick` 写库并更新实时态（写库失败保留实时速率并在 `message` 提示）、`get_state` 合并实时 + 今日日桶 + 最近 30 分钟桶缺零、`mark_stream_connected` / `mark_stream_down` / `mark_not_running` / `reset_runtime`、`spawn_sampler` 后台循环：500 ms 轮询核心、连接前清理 24 h 前分钟行、3 s 无 tick 超时、断流 400 ms 重连）；`commands/traffic.rs::get_traffic_state` + `lib.rs` 注册 `TrafficManager`、`setup` 启动采样、命令 71 → **72**；`reset_app_data("all")` 成功后 `reset_runtime`；`Cargo.toml` `windows-sys` 追加 `Win32_System_SystemInformation`。
- **前端**：`types/traffic.ts`、`services/tauri.ts::getTrafficState`、`hooks/use-traffic.ts`（`["traffic","state"]`，1 s 轮询、`staleTime: 0`、`retry: false`）、`utils/format.ts` 新增 `formatTrafficBytes` / `formatByteRate`；`components/layout/TopBar.tsx` 顶栏流量指示（就绪 `topbar-upload-rate` / `topbar-download-rate` 带 ↑/↓；否则 `topbar-traffic-idle`「流量采样中」/「流量未采样」；`title` 含本次核心与今日累计）；`features/dashboard/TrafficCard.tsx`（状态徽标、最近采样毫秒、消息条、4 项指标（实时下行 / 上行速率、本次核心累计、今日累计）、最近 30 分钟上下行双柱趋势（悬停 title 含时间与字节数）、刷新、骨架 / 错误态）+ `DashboardPage.tsx` 接入与页头 / 路线文案更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **333 passed / 0 failed**（新增 7 项：`database::traffic` 2、`traffic::service` 5；并行全量时既有回环桩 `profiles::remote` / `profiles::service` 失败 2 项、单线程全量时 `mihomo::proxies::tests::stub_batch_limits_concurrency_and_isolates_failures` 失败 1 项，均单独复跑通过，I-019）；`pnpm typecheck` / `pnpm build` 通过；桌面端 CDP + 真实 Mihomo v1.19.35 + 本地 HTTP 源站 `127.0.0.1:19210` 端到端 **22 / 22 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-e2e/`，`results.json`、`e2e.out`、`server.log`、截图 01–08）：核心未运行初始态（`流量未采样` / `核心未运行` / 0 B/s / 30 根零柱）→ 导入启用（真实 `mihomo -t`）→ 预置 25 h 前分钟行（111/222）与昨日日行（333/444）→ 启动核心流连通、空闲 0 tick 且清理过期分钟行保留日行、最近采样每 1.7 s 前进 → 经混合端口 7893 限速下载 3 MB（源站 400 KB/s）：采样峰值下行 409600 B/s、上行非零、界面顶栏 / 卡片实时非零、分钟柱出现；结束回落 0，`sessionDownloadBytes = todayDownloadBytes = 3145921` 与 SQLite 日行 / 分钟行 / 最近 30 分钟合计一致 → 限速上传 2 MB（300 KB/s）：采样峰值上行 524288 B/s、源站收 2097152 字节、今日上行 2097435 与日行一致 → 停止核心：速率 0、ready false、session 0、今日与历史保留（顶栏「流量未采样」、卡片「核心未运行」、今日 3.00 MB、2 根历史柱）→ 重启：session 重新从 0 开始、今日保留，再下载 1 MB 后 session 1048769 < today 4194909，界面今日 4.00 MB / 会话 1.00 MB → `reset_app_data("config")`：核心停、今日 4194909 与 SQLite 4 行（2 分钟 + 日行等）保留 → `reset_app_data("all")`：`traffic_stats` 0 行、今日 / 会话 / 速率归零、历史全 0 并显示「最近 30 分钟暂无流量记录」。
- **边界**（I-033）：`/traffic` 为每秒快照式增量（非连接级流量，UDP / 短连接可能只体现在秒级 tick 聚合中）；核心未运行 / 未就绪 / 流断开时不伪造速率且会话累计清零；3 s 无 tick 判定超时并自动重连；今日按本机本地自然日划分（时区 / 夏令时切换后旧日桶仍保留但不计入新「今日」）；分钟明细仅保留最近 24 h、日桶无限保留（长期增长仅每日本地一行）；`traffic_stats` 仅存聚合字节、无连接 / 域名 / 进程明细；`reset_app_data("config")` 保留流量统计、`all` 清空。
- **清理与恢复**：真实用户 AppData 16 文件先复制备份并原目录暂存，测试后移除测试 AppData 并恢复暂存目录，逐文件 SHA-256 与 `backup-manifest.json` 一致（16 / 16，`diffs=[]`，`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-e2e/cleanup-report.json`）；系统代理 5 键与 `original-proxy.json` 一致、Run 无 `LanBridge`、`StartupApproved\Run` 无 `LanBridge`；测试应用 / mihomo / Vite / 源站已停止，端口 1420 / 9222 / 7890 / 7891 / 7893 / 9090 / 19210 全部空闲（用户 `clash-verge` / `verge-mihomo` 未触碰）；临时启动器 `src-tauri/examples/`、`target/debug/examples/` 已删除。下一步：P4 整体验收（P4-ACCEPT）。

## P4 验收实际结果（2026-12-27）

- **结论**：通过。P4-001 ~ P4-005 任务卡与实际结果、`.agent` 文档一致；无业务代码缺陷与变更；全链路在干净隔离数据目录中真实跑通，真实用户数据已原样恢复。任务卡 `.agent/tasks/P4-acceptance.md`（5 项验收标准全部勾选）。
- **自动化检查**：`pnpm typecheck` exit 0；`pnpm build` exit 0（仅 chunk 提示）；`cargo check --lib` 0 warning；`cargo test --lib` **333 passed / 0 failed**（21.03 s；I-019 未复现）。日志 `E:/WorkBuddy/2026-12-22-16-51-19/p4-accept-{typecheck,build,cargo-check,cargo-test}.log`。
- **桌面端端到端**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-accept-e2e/`，`results.json`、`e2e-run7.log`、截图 `01` ~ `12`）：**25 / 25 通过、0 控制台错误**（7 轮脚本迭代，问题均在脚本断言 / 桩，产品代码未改）。A 基线与初始态（A1–A3）→ B 订阅启用（真实 `mihomo -t`、DPAPI、URL 脱敏）+ 链路「验收链路」（relay-a → relay-b → exit-node）+ 规则 `DOMAIN,chain.test,链式代理 · 验收链路` + 真实核心（7893、1 个 mihomo）+ 经 7893 两次访问 `http://chain.test:18299/accept-1|2` 返回 `200 ORIGIN-OK` 且桩按序 `hop1 → hop2 → exit → origin`（spare 零命中）+ UI 链路诊断「诊断通过」（3 跳 TCP / 前缀 / DNS / TLS 204 / 经链 `203.0.113.13` ≠ 直连 `60.167.105.252`、无副作用）+ 出口 IP 卡片 `.11` → `.13`（B1–B6）→ C DNS 诊断：核心未运行临时核心 `www.example.test → 10.0.0.1`、Fake-IP 实测 `198.18.0.4`；运行中 `a.policy.test → 10.0.0.2` 命中 `+.policy.test → 127.0.0.1:15385` 仅 stubB；`filtered.test → 10.0.0.9` 不接管；均无副作用（C1–C4）→ D 连接监控：4 行（2 条 `curl.exe` 用户连接 + 2 条核心原生 `kind=Inner` 链内部 dialer 连接）、搜索 `chain.test` → 1 行、二次确认关闭直连（curl 码 18，剩 3 行）→ 关闭经链回空态、schema 5 无连接表（D1–D5）→ E 流量统计：采样就绪、限速下载 2 MB（2097152 B / 5.88 s、采样峰值 360448 B/s、界面下行 `144 KB/s` 带 `/s`）、回落 `0 B/s`、`session=2105895` / `today=2106376` 与 SQLite 日行（up 582 / down 2106376）逐字节一致、分钟行与最近 30 分钟合计均 2106376、停止核心后保留今日 `2.01 MB` 且顶栏「流量未采样」（E1–E5）→ F 未接管系统代理 / Run，Z 0 控制台错误。
- **清理与恢复**：真实用户 AppData 16 / 16 逐文件 SHA-256 恢复一致（`diffs=[]`、`backupIntact=true`、`cleanup-report.json`）；系统代理 5 键 / Run / `StartupApproved\Run` 与基线一致；无 `lanbridge` / `launch_debug` / `mihomo` 残留进程与测试端口占用（用户 `clash-verge` 27080 / `verge-mihomo` 49888 未触碰）；临时启动器 `src-tauri/examples/`、`target/debug/examples/` 已删除；Vite 与桩已停止。
- **验收观察**：I-034（连接页展示核心原生 `Inner` 链内部连接，数据真实、低）；`sessionDownloadBytes` 为采样会话累计（首采样基线起算），与今日累计差值来自基线前既有流量，属设计语义。其余遗留见 I-029 ~ I-033。下一步：P5 发布与稳定性。

## 穿插修复 FIX-001 实际结果（2026-12-27）

- **任务卡**：`.agent/tasks/FIX-001-stale-labels-diagnostics-autostart.md`（关闭 I-027 / I-025 / I-023，见 D-043）。
- **修改**：`models/app_info.rs` 阶段 `P4 · 特色功能`；`Sidebar.tsx` 改由 `useAppInfo()` 驱动（展开「阶段 P4 · 特色功能」/ 折叠 `P4`）；`maintenance/diagnostics.rs` 日志消息折叠 `\r` / `\n` / `\t` 后渲染单行，开机启动行加「已被启动应用禁用=」；`system/autostart.rs` 读取 / 写入 `StartupApproved\Run` 12 字节 `REG_BINARY`（首字节奇数 = 禁用），`AutostartStatus.startupApprovedDisabled`，`set_enabled(true)` 写回 `[0x02,0,…]` 并校验；`basic/service.rs` 提示；`BasicSettingsSection.tsx` 警告块 `autostart-startup-approved-warning`、按钮 `autostart-reenable`、徽标「已被启动应用禁用」。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **326 passed / 0 failed**（新增 6 项；期间既有 `mihomo::proxies` 回环桩偶发失败一次，复跑通过）；`pnpm typecheck` / `pnpm build` 通过；桌面端真实 CDP 端到端 **13 / 13 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/fix-001-e2e/`）：阶段标签展开 / 折叠、诊断导出字段、启用 → 模拟 StartupApproved 禁用 → UI 警告与按钮 → 重新启用写回偶数首字节 → 关闭并清理；真实 AppData 16 / 16 哈希还原、Run / StartupApproved / 系统代理基线一致、无残留。

## P4-001 实际结果（2026-12-26）

- **后端**：迁移 `0004_chain_configs.sql`（schema version 4）与 `database/chains.rs`（`list_chain_configs` / `replace_chain_configs` 单事务整表替换，损坏定义不回显原始 JSON）；`clear_config_data` 同时清空 `chain_configs`；`models/chain.rs`、`AppError::Chain`、`chain/validate.rs`、`chain/materialize.rs`（`plan_chains`：派生节点副本 + `dialer-proxy` 串接 + `select` 链组 `链式代理 · <名称>`；停用 / 引用缺失 / 派生名冲突跳过并返回 `ChainStatus{effective,warning,missing_refs}`）、`chain/service.rs`（`compose_candidate_with_chains(db, source, override_text, secret)`、`commit_chains` 与 5 个命令）、`commands/chain.rs`（5 命令注册于 `lib.rs`，共 66 命令）；profiles / rules / dns / tun / maintenance::restore 全部运行配置合成路径统一叠加链；`override_lock()` + 仅运行配置变化时真实 `mihomo -t` + 事务 / 文件失败回滚；链路不写 `override.yaml`、不修改原节点。
- **前端**：`types/chain.ts`、`services/tauri.ts` 5 函数、`hooks/use-chains.ts`（`["chains","state"]` 8 s 轮询）、`features/chains/ChainsPage.tsx` 重写占位页（概览与需重启 /「重启核心」、新建 / 编辑表单含上游有序列表与出口选择、链路列表含生效 / 跳过 warning、缺失引用与二次确认删除、空 / 加载 / 错误态）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **290 passed / 0 failed**（链相关新增 14 项）；`pnpm typecheck` / `pnpm build` 通过；桌面端 CDP + 真实 Mihomo v1.19.35 + 本地订阅（2 份）/ 源站 / 4 个 HTTP 代理桩端到端 **34 / 34 通过、0 控制台错误**、截图 01–13（`E:/WorkBuddy/2026-12-22-16-51-19/p4-001-e2e/`）：真实多跳转发顺序 `hop1(19101) → hop2(19102) → exit(19103) → origin`、规则策略与代理页展示、运行中换序需重启且重启后新顺序生效、规则引用时重命名 / 停用被真实 `-t` 拦截（零副作用）、订阅切换缺节点时链跳过并返回 warning / missingRefs（停用允许 / 启用被拒）、重命名 / 删除 / 重启持久化 / `config` 重置清空链。
- **边界**：规则仍引用 `链式代理 · <名称>` 时重命名 / 停用链路或切换到缺节点配置会被真实 `mihomo -t` 以策略不存在拒绝（需先停用 / 删除引用规则）；备份包 v1 不含链定义（恢复后链定义保留、运行配置按目标配置重新物化）；详见任务卡与 I-029。下一步：P4-002 链路诊断与出口 IP 检测（开工前细化任务卡）。

## P4-002 实际结果（2026-12-26）

- **后端**：`models/chain.rs` 诊断与出口 IP 模型（`ChainDiagnosis`、`ChainDiagHop` / `Dns` / `Tls` / `ExitIp` / `LogEntry` 等）、`models/mihomo.rs::DnsQueryOutcome`、`mihomo/controller.rs::query_dns`（`GET /dns/query`，非 200 脱敏截断，`DnsQueryFailed`）、`chain/diagnose.rs`（`diagnose_chain`：`override_lock()` 内读取 + `plan_chains` 判定生效，停用 / 缺失 / 冲突返回 `inactive_diagnosis` 不启动进程；逐跳直连 TCP 3 s 并行；`<app_data>/mihomo/diag/<uuid>/` 独立临时配置（仅派生节点副本 + 链组 + 每上游 `listeners[]` 前缀监听 + `MATCH,<链组>` + 复制 / 最小 `dns` 强制启用并移除 `listen` + 随机回环端口 / 新 Secret）+ `geodata::ensure_installed` + 隐藏窗口真实 `mihomo.exe` 轮询 `/version` 6 s + `DiagCore` Drop 终止并删除目录；逐跳前缀 HTTP、DNS、TLS、经链 vs 直连出口 IP 对照（`ipinfo.io` → `ip-api.com` → `api.ipify.org`，`parse_ip_echo`）；`ok` 与可读 `summary` / `logs`；`detect_exit_ip`（核心就绪经 mixed 端口 `core`，否则直连 `direct` 并说明）；不改 `config.yaml` / `override.yaml` / DB、不要求主核心运行）；`commands/chain.rs` 新增 async `diagnose_chain`、`detect_exit_ip`，`lib.rs` 共 **68** 命令。
- **前端**：`types/chain.ts`、`services/tauri.ts` 2 函数、`hooks/use-chains.ts::useDiagnoseChain`、`hooks/use-exit-ip.ts`（`["exit-ip"]` 60 s 轮询 / 30 s stale）、`use-mihomo-control.ts` 启停后失效 `exit-ip`；`features/chains/ChainDiagnosisPanel.tsx` + `ChainsPage.tsx`「诊断」入口（`chain-diagnose-<id>`、`diag-*`）；`features/dashboard/ExitIpCard.tsx` + `DashboardPage.tsx` 仪表盘「当前出口 IP」卡片（IP、来源徽标、端点 / 耗时 / 时间、说明、手动刷新；`exit-ip-*`）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **296 passed / 0 failed**（诊断新增 6 项；首次全量 294 + 2 既有回环桩偶发 I-019，复跑通过）；`pnpm typecheck` / `pnpm build` 通过；桌面端 CDP + 真实 Mihomo + 本地订阅 / 4 个支持 CONNECT 的代理节点桩端到端 **21 / 21 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-e2e/`，截图 01–05）：真实逐跳 / 前缀 / DNS / TLS 与经链出口 IP `203.0.113.13` vs 直连真实公网 IP `differs=true`、主核心 PID 与配置零影响、停出口桩结构化失败与 UI、仪表盘出口 IP 随节点切换 `.11` / `.12` / `.13` 并停止核心后切直连标注、链路跳过时结构化失败且零副作用。
- **边界**：UDP / 协议矩阵未自动验证；出口 IP 依赖公网回显端点，失败自动回退；DNS 诊断页属 P4-003。
- **清理与恢复**：真实用户 AppData 已从回收站完整恢复并核对 6 项与基线一致（清理时 `Remove-Item` 同前缀误删备份，详见任务卡 / completed）；系统代理 / Run / 端口 / 进程无残留；`src-tauri/examples`、调试缓存已清理。下一步：P4-003 DNS 诊断（开工前细化任务卡）。

## P4-004 实际结果（2026-12-27）

- **后端**：`models/connections.rs`（`ConnectionView` 22 字段 + `ConnectionsState`，camelCase）；`mihomo/controller.rs` 新增 `ConnectionEntry` / `ConnectionsSnapshot` / `get_connections()`（`GET /connections` 白名单反序列化，端口兼容字符串 / 数字，`connections: null` → 空列表，响应体上限 4 MiB）/ `close_connection(id)`（`DELETE /connections/{id}`，路径段编码，2xx 成功 / 401·403 `Unauthorized` / 其余 `HttpStatus`，不读响应体），`read_limited_body(response, limit)` 参数化；`mihomo/proxies.rs::resolve_client` 提升 `pub(crate)`；`connections/{mod,service}.rs`：`get_connections_state`（未运行不请求；投影：`sanitize_log_line` + `truncate_chars` 单行化、`network` 小写、端口非法为 0、`chains` 前 8 项过滤空串、`start` 经 `parse_rfc3339_ms` 解析为 `startedAtMs` / 失败保留 `startedAtText`、最多 2000 条并在 `message` 说明截断；失败复查进程状态）、`close_connection`（id trim 后非空、≤128 字符、无空白 / 控制字符；核心未运行报错；映射 `AppError::Connection`）；`core/error.rs` 新增 `Connection`（「连接错误：…」）；`commands/connections.rs` 2 命令注册于 `lib.rs`（命令 69 → **71**）。不写 SQLite、不落盘、不改配置、不重启核心；不修改诊断导出。
- **前端**：`types/connections.ts`；`services/tauri.ts` `getConnectionsState` / `closeConnection`；`hooks/use-connections.ts`（`CONNECTIONS_STATE_KEY = ["connections","state"]`，2 s 轮询、`staleTime: 0`、`retry: false`；`useCloseConnection` `onSettled` invalidate）；`features/connections/ConnectionsPage.tsx` 重写占位页（页头 + 刷新、概览 5 格、未运行 / 未就绪不可用卡片、截断提示、无连接空态、关键词 / 网络类型 / 命中策略筛选与匹配计数、表格行（目标 / 地址 / 网络 / 类型 / 嗅探域名 / 来源 / 进程或「核心未提供」/ 规则 / 策略 / 反转链路 `策略 → … → 末端节点` / 上下行 / 开始时间 / 持续时长 / 状态 / 关闭）、行内二次确认（确认关闭 / 取消）、提示条、筛选无匹配空态与清空筛选、加载 / 错误态）；`nav-items.ts` 描述更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **320 passed / 0 failed**（新增 7 项：`connections::service` 5、`mihomo::controller` 2；全量期间既有 `profiles::service` 回环桩偶发失败一次，单独复跑通过后全量通过，I-019）；`pnpm typecheck` / `pnpm build` 通过；桌面端 CDP + 真实 Mihomo v1.19.35 + 本地持有连接服务 `127.0.0.1:19200/19201` + 本地上游 HTTP 代理桩 `127.0.0.1:19202` 端到端 **22 / 22 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-e2e/`，`results.json`、`e2e.log`、`stubs.log`、`vite.log`、截图 01–08）：空基线 → 未运行不可用态 → 导入启用（`find-process-mode: always`，真实 `mihomo -t`）→ 启动核心空态；3 条真实长连接（2 条直连 + 1 条经 `E2E-NODE` 上游代理）自动出现且字段完整（`DstPort, 19200` / `DIRECT`、`DstPort, 19201` / `PROXY → E2E-NODE`、进程 `curl.exe` + 真实路径、上下行、开始时间 / 已持续 1 秒）；2 s 自动轮询推进与累计 `260 B / 12.2 KB`；搜索 `19201` / `E2E-NODE` / `curl.exe` / 无结果空态 + 清空；UDP / TCP 与 PROXY / DIRECT 筛选及匹配计数；行内二次确认与取消零副作用；关闭 DIRECT 连接（curl 退出码 18，其余存活，累计不减少）；IPC 关闭不存在 id 返回成功且不误关；空 / 含空白 id 返回「连接 ID 不能为空」/「含非法字符」；关闭 PROXY 连接后上游代理桩记录 `stubProxy closed`；关闭最后一条回到空态且 3 个 curl 全部异常退出；全程 db / -wal / -shm 哈希与 `config.yaml` 哈希不变、表清单无连接表、无 override 变化、核心 PID 不变且仅 1 个 mihomo、系统代理与原始快照一致、无 `system_proxy_state.json`；停止核心自动回到未运行态、端口释放。首轮 20/22 为断言问题（被断开连接的 curl 为非 0 退出而非 502），修正脚本断言后 22/22。
- **边界**（I-032）：核心对不存在 / 非法 id 的关闭请求也返回 204 视为成功；持续时长与最近刷新基于 2 s 轮询快照；`chains` ≤8、连接 ≤2000 条（截断提示）；进程信息依赖核心 `find-process-mode`（默认可能为空并标注「核心未提供」）；UDP 连接未建立端到端样本（UDP 筛选空态经真实 TCP 连接反向验证）。
- **清理与恢复**：真实用户 AppData 测试前备份、结束后原样恢复并逐文件 SHA-256 与 `backup-manifest.json` 比对一致（16 / 16，ALL_MATCH），备份副本已删除；系统代理 5 键与 `original-proxy.json` 一致、Run 10 项与 `original-run.json` 一致（无 `LanBridge`）；应用 / Vite / 流量桩已停止，无 `lanbridge` / 测试 `mihomo` 进程、测试端口空闲（用户 `verge-mihomo.exe` 未触碰）；临时启动器 `src-tauri/examples/`、`target/debug/examples/` 已删除。下一步：P4-005 流量统计（开工前细化任务卡）。

## P4-003 实际结果（2026-12-27）

- **后端**：`models/dns.rs` 诊断模型（`DnsDiagSource`、`DnsAnswerRecord`、`DnsPolicyHit`、`DnsFakeIpInfo`、`DnsDiagnosisContext`、`DnsDiagnosisReport`，camelCase）；`models/mihomo.rs` `DnsQueryRecord` / `DnsQueryReply`；`mihomo/controller.rs` 抽出 `fetch_dns_json`、新增 `query_dns_records` / `parse_dns_reply`（`query_dns` 行为保持兼容）；`dns/validate.rs::normalize_diagnosis_input`；新增 `dns/diagnose.rs`：`DnsDiagnosisStore`、`parse_effective_dns`、`pattern_matches` / `match_policy`（精确 > `*.` > `+.` / 前导 `.` 后缀，同类最长后缀；`geosite:` / `rule-set:` 不可静态匹配仅标注）、Fake-IP 静态判定与 UDP A 实测（DNS 报文编解码含压缩指针 / 环检测 / 截断安全，2 s 超时）、临时诊断核心（`<app_data>/mihomo/diag/dns-<uuid>/`、随机回环 TCP / UDP 端口与随机 Secret、复制并改写 `dns` 段、`geodata::ensure_installed`、隐藏窗口真实 `mihomo.exe`、`/version` 6 s、`Drop` 停进程并删目录）、`diagnose_dns` 入口；核心运行中 `config.yaml` 启动后被改写时从启动后最早一份 `mihomo/backups/config-<ms>.yaml` 恢复运行中核心实际加载的配置做静态判定（`restartRequired=true`，`note` 说明基于当前运行配置），无法恢复时回退当前文件；`commands/dns.rs` async `diagnose_dns` + `lib.rs` 注册 `DnsDiagnosisStore`（命令 68 → **69**）；`maintenance/diagnostics.rs` 导出新增 `[DNS 诊断]` 区块（最近一次 / 未执行；不导出策略服务器列表、DNS 服务器地址与 Secret）。
- **前端**：`types/dns.ts` 诊断类型；`services/tauri.ts::diagnoseDns`；`hooks/use-dns.ts::useDiagnoseDns`；新增 `features/settings/DnsDiagnosisSection.tsx`（概览来源 / 模式 / 监听 / Fake-IP 网段 / 策略条数 / 核心状态 / 需重启警示；域名 + 记录类型表单；结果徽标、摘要、状态码、核心查询耗时、执行方式、配置快照、答案列表、命中策略与说明、Fake-IP 判定与实测、失败原因；DNS 状态签名变化时清空旧结果 + `dns-diag-stale`；全部 `dns-diag-*` testid）；`SettingsPage.tsx` 在 `DnsSettingsSection` 后接入并更新描述 / 徽标。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **313 passed / 0 failed**（新增 17 项：`models::dns` 1、`mihomo::controller` 2、`dns::validate` 2、`dns::diagnose` 12）；`pnpm typecheck` / `pnpm build` 通过；桌面端端到端 **25 / 25 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-e2e/`，截图 01–10）：临时诊断核心（A 10.0.0.1、Fake-IP 实测 198.18.*、无残留）、运行中核心（策略 `+.policy.test → 127.0.0.1:15354` 由 stubB 应答 10.0.0.2、精确策略优先、`filtered.test` 命中 `fake-ip-filter` 实测 10.0.0.9、AAAA、NODATA / NXDOMAIN / 非法输入）、保存 / 关闭覆写后旧结果清空与 stale、运行中未重启诊断基于核心实际加载的旧配置且重启后新策略生效、核心停止后清空并走临时核心、无 DNS 订阅结构化失败且不启临时核心、诊断导出 `[DNS 诊断]` 不含策略服务器 / Secret。
- **边界**：`geosite:` / `rule-set:` 仅标注不可静态匹配；Fake-IP 实测仅回环 UDP A；运行中核心被外部改写且无备份时静态判定回退当前 `config.yaml`（仍提示需重启）；强杀应用可能残留临时诊断目录；诊断历史不持久化（I-031）。
- **清理与恢复**：真实用户 AppData 备份后测试、结束后原样恢复并逐文件 SHA-256 比对一致（16 文件，diff=0），备份副本已删除；系统代理 5 键与 `original-proxy.json` 一致、Run 基线一致（无 `LanBridge`）、无 `system_proxy_state.json`；无 `lanbridge` / `mihomo*` 进程、测试端口空闲、`diag` 目录为空；`src-tauri/examples/`、`target/debug/examples` 已清理。下一步：P4-004 连接监控（开工前细化任务卡）。

## 专项验证（2026-12-26）：导入订阅 / 选择代理 / 切换节点真实生效

- 任务卡：`.agent/tasks/VERIFY-subscription-proxy-switch.md`（用户指定重点验证；未改产品代码）。
- 结果：**22 / 22 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/verify-proxy-switch/`：`e2e.mjs`、`stubs.mjs`、`results.json`、`e2e.out`、`stubs.log`、截图 01–10）。
- 要点：界面导入远程订阅（真实订阅桩 `GET /sub`，URL 脱敏、凭据已存）→ 界面启用（真实 `mihomo -t`、`config.yaml` 含 4 节点 / `PROXY(select)` / 规则 / `store-selected: true`，`override.yaml` 为空）→ 启动核心后代理页展示真实 `PROXY` 组与 4 个 `Http` 节点（`now=HK-01`）→ 界面点击切换 `JP-02` / `SG-03` / `DIRECT` / 切回 `HK-01`：提示、API `now`、页面按下态与经 7893 的真实流量走向完全一致（桩日志仅命中当前选中节点；`DIRECT` 时任何代理桩均无命中、源站直连成功）→ 重启核心 / 重启应用后 `store-selected` 保持 `JP-02` 且流量仍经 `JP-02` → 非法目标 / 不存在组返回可读错误且零副作用。
- 结论：订阅导入、代理组选择与节点切换真实生效且持久化正常，未发现缺陷。真实用户 AppData 已恢复，系统代理 / Run / 进程端口 / 临时文件已清理核对。

## P3 任务拆分与进度

| 编号 | 名称 | 依赖 | 核心交付 | 状态 |
|---|---|---|---|---|
| P3-001 | 规则管理（Rules） | P2-001 ~ P2-004 | SQLite 规则表与物化 `override.yaml`、规则 CRUD / 启停 / 排序 / 策略选择 / 导入导出、三层合并（用户 `MATCH` 恒最后且不硬编码默认兜底）、真实 `mihomo -t` 校验与备份、规则页 | ✅ 完成（2026-12-24） |
| P3-002 | DNS 与 Fake-IP 设置 | P3-001 等 | DNS 覆写（nameserver / fallback / fake-ip / nameserver-policy）、真实 `mihomo -t` 校验与应用、设置页网络区块；DNS 诊断 P4 | ✅ 完成（2026-12-24） |
| P3-003 | 进程分流 | 前置 P3 | `process_rules` 表、本机进程枚举与选择、`PROCESS-NAME` / `PROCESS-PATH` 规则生成与规则页联动 | ✅ 完成（2026-12-24） |
| P3-004 | TUN 模式 | 前置 P3 | Wintun 与权限检查、明确授权的最小权限提权启动、TUN 配置生成与启停、异常退出 / 网络恢复与故障诊断提示 | ✅ 完成（2026-12-25） |
| P3-005 | 开机启动与关闭行为 | 前置 P3 | 当前用户 Run 注册表开机启动（stale 修复 / 损坏修复）、启动参数 `--autostart` / `--minimized`、关闭行为 `exit` / `minimize`（SQLite 持久化 + 窗口关闭事件）、设置页基础设置区块；最小化到托盘留给 P3-006 | ✅ 完成（2026-12-25） |
| P3-006 | 系统托盘 | 前置 P3 | 托盘图标与菜单（显示隐藏主窗口、启停核心 / 代理、核心状态、退出清理流程）、关闭到托盘 | ✅ 完成（2026-12-25） |
| P3-007 | 备份恢复与数据维护 | 前置 P3 | **A（✅ 2026-12-25）**：配置备份包 v1 与本地版本目录（保留 10 份 / 32 MiB / 严格文件名 / 只读导出）、诊断信息只读文本导出（白名单 + 二次脱敏 + `%USERPROFILE%`）、设置页「数据与维护」区块（数据目录 / 备份版本 / 诊断预览复制下载）；**B（✅ 2026-12-26）**：从版本 / 文件恢复（整体替换 / 合并、先校验、`pre_restore` 快照、真实 `mihomo -t`、失败回滚、凭据 / TUN 警告、核心运行中重启提示）、分级重置（`config` 快照 + 保留 / `all` 不建快照清空全部，停核心前恢复 TUN / 系统代理，`MaintenanceGuard` 并发拒止） | ✅ 完成（2026-12-26；端到端阶段 A 32/32 + 阶段 B 27/27、单测 276 passed） |
| P3 验收 | 整体验收 | P3-001 ~ P3-007 | 域名与进程规则真实生效、TUN / 系统代理状态验证、退出后系统网络恢复 | ✅ 完成（2026-12-26；端到端 42/42、0 控制台错误；单测 276 passed） |

任务卡：`.agent/tasks/P3-001-rules-management.md`、`.agent/tasks/P3-002-dns-network.md`、`.agent/tasks/P3-003-process-routing.md`、`.agent/tasks/P3-004-tun-mode.md`、`.agent/tasks/P3-005-autostart-close.md`、`.agent/tasks/P3-006-system-tray.md`、`.agent/tasks/P3-007-backup-maintenance.md` 与 `.agent/tasks/P3-acceptance.md`（✅ 实际结果均已记录）。

## P3 验收实际结果（2026-12-26）

- **结论**：通过。P3-001 ~ P3-007 任务卡与实际结果、`.agent` 文档一致；无业务代码变更；全链路在干净隔离数据目录中真实跑通。任务卡复核：P3-001 ~ P3-003 实际结果为列表格式（第 3 行未标 ✅，属格式差异，内容完整）；P3-004 ~ P3-007 均标 ✅；`architecture.md` 无需变更。
- **自动化检查**：`pnpm typecheck` exit 0、`pnpm build` exit 0（仅 chunk 提示）、`cargo check --lib` 0 warning、`cargo test --lib` **276 passed / 0 failed**（I-019 本轮未复现）。日志：`E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-{e2e-typecheck,e2e-build,cargo-test}.log`。
- **桌面端端到端**（`E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e/`，`results.json`、`run.out`、`stubs.log`、`baseline.json`、截图 01–08）：**42 / 42 通过、0 控制台错误**。覆盖 A0–A8（远程订阅 + 规则 + 进程分流真实生效、redir-host / fake-ip DNS、托盘启用系统代理 + `.NET` 真实请求 204）、B0–B8（TUN 确认 / 适配器 / 默认路由 / helper 独立进程 / 固定段与日志 / DNS 劫持与流量 / 规则与系统代理兼容 / 关闭恢复与配置清理）、C1–C8（Run 开机启动 / `minimize_to_tray` 隐藏 / 托盘左键恢复 / 托盘退出恢复 `127.0.0.1:7897` / `--autostart` 最小化与恢复 / 关闭开机启动）、D0–D9（备份 / 诊断 / 整体替换恢复 + `pre_restore` 快照与缺凭据警告 / 托盘启核心 + 系统代理 / `config` 重置 / `all` 重置 / 重置后启停核心 / 正常退出）、Z / FINAL 最终核对。
- **脚本修正**：仅修正端到端脚本断言（D1 / D4 / D4b / C7），产品代码未改；第 3 次 39/42 → 第 5 次 42/42。
- **验收观察**：I-027 侧边栏阶段标签仍为「P2 · 基础代理」（低）；I-028 `--autostart` 启动初期约 1–2 s 内托盘左键恢复延迟约 2–4 s（低，空闲态即时）。
- **清理与恢复**：真实用户 AppData 已原样恢复（6 项：`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`，已核对非测试数据）；Vite、临时启动器与缓存已清理；无残留进程 / 适配器；系统代理 5 键、Run 注册表、默认路由均与基线一致。

## 订阅导入可用性修复（2026-12-25，修复 I-015）

- **根因**：用户反馈的真实订阅下载与结构校验成功，但启用时含 `GEOIP,CN,DIRECT` 规则触发 Mihomo 联网下载 `geoip.metadb`（被阻断）→ 约 40 s 后仅报「校验超时」。
- **修复**：内置官方 `geoip.metadb` / `geosite.dat`（`src-tauri/resources/geodata/`，`geodata.rs` 编译进二进制并在 `mihomo -t` 与启动核心前幂等写入 / 修复工作目录）；`validate.rs` 专用 `GeodataUnavailable` 可读错误；`remote.rs` UA 兼容 `clash.meta; mihomo`、gzip / deflate 手动解压与大小限制、HTTP 状态原因映射、系统代理连接失败时直连回退一次、URL 校验与错误不回显凭据；`service.rs` 去 BOM / 空白并识别 HTML / 节点链接列表 / Base64 节点列表 / JSON 错误（提取脱敏服务端说明）。
- **验证**：`cargo test --lib` **203 passed**；`pnpm typecheck` / `pnpm build` 通过；桌面端 + CDP + 真实核心 + 真实订阅端到端 **49 / 49**、0 控制台错误（`E:/WorkBuddy/2026-12-22-16-51-19/sub-import-e2e/results.json`）：真实订阅导入 6.5 s / 启用 5.6 s / 立即更新 6.5 s、127 节点 / 12 组 / 5384 规则、状态展示与全部错误分支、备份与切换、系统代理原值未变；测试后用户原有 AppData 已原样恢复。详见 D-034 与 `.agent/completed.md`。

## P3-007-B 实际结果（2026-12-26）

- **后端**：`maintenance/restore.rs`（`RestoreMode::{Replace, Merge}`、`restore_config`：先 `validate_bundle_content` 全量校验后写入，不看数据 / 不建快照；`compose_candidate` + 真实 `mihomo -t`（`prepare_validated_candidate`），失败「运行配置校验未通过，未执行恢复：…」；通过后 `create_version_with_source(..., pre_restore)` 快照 → 单事务 `Database::apply_config_state` → 原子写原文 / 删目录 / 写删 `override.yaml` → `install_validated_candidate`，失败 `rollback_restore` 回滚 DB 与文件；replace 成功清理旧凭据密文；`warnings` 含凭据不可恢复 / 原文缺失 / TUN 段移除 / 合并保留项；`restartRequired = core_running && runtime_config_changed`）；`maintenance/reset.rs`（`ResetScope::{Config, All}`、`reset_app_data`：`MaintenanceGuard` → 核心运行中 `clear_tun_config_on_core_stop` → 条件 `proxy.restore_before_core_stop()`（冲突 / 损坏 / 失败记 warning）→ `manager.stop()`（失败中止不改数据）→ 核心未运行也条件恢复代理 → `notice.clear()` → 最小配置真实 `-t`（`config` 复用 Secret / `all` 新 Secret）→ 仅 `config` 建 `pre_reset` 快照 → `clear_config_data` + 删 `profiles` / `secrets` / `custom`；`all` 额外 `clear_logs` 并删 `backups/`、`mihomo/{backups,logs,cache.db,config.yaml,config.yaml.tmp,tun-helper-*}`、`system_proxy_state.json`，保留 GeoData；`config` 走 `install_validated_candidate`，`all` 直接 rename 候选）；`database/restore.rs`（`ConfigDbState`、`apply_config_state`、`clear_config_data`）；`rules/service.rs`（`render_override_from_existing`、`validate_rule_tables`）；`mihomo/process.rs::clear_logs` / `mihomo/logs.rs::LogStore::clear`；`profiles/service.rs` 维护期间拒止刷新 / 自动更新；`maintenance/mod.rs`（`MaintenanceGuard` / `is_maintenance_active`、`SNAPSHOT_SOURCE_*`、上限常量、`message_of`）；`models/maintenance.rs`（`RestoreConfigRequest`、`ConfigRestoreOutcome`、`AppResetResult`）；`commands/maintenance.rs` 新增 `restore_config_from_backup`、`reset_app_data`（成功后同步 `BasicSettingsManager`）并注册 `lib.rs`（共 61 命令）；无新依赖 / capabilities / 迁移。
- **前端**：`types/maintenance.ts`、`services/tauri.ts` 2 函数、`hooks/use-maintenance.ts`（`syncAfterConfigMutation` / `useRestoreConfigFromBackup` / `useResetAppData`）、`features/settings/DataMaintenanceSection.tsx`（版本项「恢复」选择；`restore-block`：方式单选、版本 / 文件来源（`<input type="file">` 读取前 32 MiB / 空内容预检）、确认面板四条警告、失败与结果面板、`restartRequired` 时一键重启核心；`reset-block` 危险区：`config` 二次确认、`all` 勾选复选框后确认、结果面板区分快照 / 未创建）、`SettingsPage.tsx` 页头描述与徽标。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **276 passed / 0 failed**（阶段 B 新增 16 项）；`pnpm typecheck` / `pnpm build` 通过；桌面端 CDP + 真实 Mihomo `-t` + 真实注册表 + 本地订阅 / 代理桩端到端 **27 / 27 通过**、0 控制台错误（`E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/e2e-phase-b.mjs`、`results-phase-b.json`、`run-phase-b.out`、截图 `b01`–`b12`）：合并 / 整体替换 / 含 `tun:` 文件恢复、坏文件与 33 MiB 超限拦截、IPC 20 例非法请求零副作用、核心运行中恢复与一键重启、`config` 重置（真实系统代理恢复、快照、保留项）、`all` 重置（不可恢复确认、全部删除、新 Secret、GeoData 保留、可再次启停核心）；真实用户 AppData 已原样恢复并逐项核对、系统代理与 Run 注册表与基线一致、无残留。
- **遗留 / 边界**：凭据不可恢复（远程订阅需重新导入 URL）；合并 / 替换后 `override.yaml` 重写不保留注释且移除 `tun` 段；核心运行中恢复不自动重启；`all` 不可恢复；`MaintenanceGuard` 仅进程内。详见任务卡与 D-038。

## P3-007-A 实际结果（2026-12-25）

- **后端**：`AppError::Maintenance`（「维护错误：…」）；`database/settings.rs` 新增 `SettingRow` / `list_settings_by_keys`（白名单参数化查询）、`Database::schema_version()`；`models/maintenance.rs`（`ConfigSummary`、`ConfigVersionEntry`、`ConfigBackupCreateResult`、`ConfigBackupExport`、`MaintenanceState`、`DiagnosticsExport`）；`maintenance/{mod,bundle,service,diagnostics}.rs`：备份包 v1（`format=lanbridge-config-backup`、`formatVersion=1`，含白名单设置 `basic_settings`、profiles 元数据 + `hasCredential` + `sourceUrl` 脱敏 + `sourceYaml` 原文 / null、路由规则、进程规则、`overrideYaml`；不含 `credentialRef` / DPAPI 密文 / 完整订阅 URL / Controller Secret / 运行配置 / 缓存 / 日志 / 系统代理状态 / 非白名单设置）；版本目录 `<app_data>/backups/config-versions/`（`config-version-<ms>.json` + `.meta.json`，保留最近 10 份、单包 32 MiB、严格文件名、原子写 + meta 失败回滚、列表容错取实际大小倒序、只读导出返回稳定 `downloadName`、二次确认删除包与 meta）；诊断只读纯文本（固定分节：头部 / 应用数据 / 核心 / 系统代理 / TUN / DNS 摘要 / 规则摘要 / 配置统计 / 基础设置与托盘 / 最近 100 条核心日志 / 说明，`render_diagnostics` 白名单 + `redact_user_path` → `%USERPROFILE%` + 自由文本与日志行二次 `sanitize_log_line`，不落盘）；`commands/maintenance.rs` 5 命令（`get_maintenance_state`、`create_config_backup`、`export_config_backup`、`delete_config_backup`、`export_diagnostics`）注册于 `lib.rs`；`security/redact.rs` 补齐中文全角标点边界（修复「密码：xxx」类漏脱敏）。未改动运行配置备份（5 份），无新依赖 / capabilities / 迁移（schema 仍为 3）。
- **前端**：`types/maintenance.ts`、`services/tauri.ts` 5 函数、`hooks/use-maintenance.ts`（不轮询，mutation 写回状态）、`features/settings/DataMaintenanceSection.tsx`（数据目录只读 + 复制路径；配置备份摘要 / 明文警示 / 创建 / 导出面板 + `Blob` 下载 / 版本列表 + 二次确认删除；诊断生成 / `<pre>` 预览 / 下载 / 复制文本）；`SettingsPage.tsx` 移除「数据与维护」占位并在 TUN 后接入。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **260 passed / 0 failed**（新增 27）；`pnpm typecheck` / `pnpm build` 通过；桌面端 CDP + 真实核心 + 本地订阅 / 代理桩端到端 **32 / 32 通过**、0 控制台错误（`E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/results.json`、`run4.out`，截图 01–06）：备份包内容 / 排除项、导出只读与下载触发、保留 10 份与 canary 保留、删除二次确认与路径穿越拒绝、诊断未运行 / 运行态内容与 sentinel 排除、生成前后文件哈希与核心 PID 不变、强杀重启后版本与导出内容一致；测试后系统代理 / Run 注册表与原始快照一致、真实用户 AppData 已恢复并 `diff -rq` 校验、临时文件已清理。已知低优先边界：日志消息内嵌换行导致诊断日志条目续行（I-025）。
- **后续（阶段 B 已完成，见上方 P3-007-B 实际结果）**：P3-007 整卡于 2026-12-26 完成；下一步 P3 整体验收。

## P3-006 实际结果（2026-12-25）

- **依赖 / 模型**：`tauri` 启用 `tray-icon` + `image-png` features；`models/basic.rs` `CloseBehavior` 增 `MinimizeToTray`（`minimize_to_tray`，旧值兼容、未知值回退 `exit`）；`models/tray.rs` `TraySnapshot`；`basic/service.rs` `CloseAction::{Exit, Minimize, HideToTray}`、`resolve_close_action(behavior, tray_available, explicit_exit)`（显式退出优先；`MinimizeToTray` 托盘不可用回退 `Minimize`）、`get_state(..., tray_available)` 真实值与回退提示；`commands/tray.rs` `get_tray_state`；`commands/basic.rs` 读取 `State<TrayState>::is_available()`。
- **托盘（`system/tray.rs`）**：`TrayState`（available / explicit_exit / action_in_flight / last_error / handles）；纯函数 `parse_menu_action`、`truncate_chars`、`menu_error_label`（恒显示「最近托盘操作：正常」或截断「上次操作失败：…」）、`build_snapshot`（核心已停止 / 运行中（启动中）/ 运行中（就绪）；系统代理未接管 / 已接管 / 存在冲突 / 平台不支持；tooltip 与操作项启用状态）；`init` 用 `TrayIconBuilder` + 原生菜单（左键仅显示主窗口、右键弹菜单，仅 Windows，失败不阻断）；动作复用 `start_mihomo` / `stop_mihomo` / `enable_system_proxy` / `disable_system_proxy`（防重入、实时状态决策、成功清错 / 失败写错并立即刷新）；`spawn_sync_loop` 1.5 s 内容去重同步（`run_on_main_thread`）。
- **运行时 / 前端**：`lib.rs` `manage(TrayState)` → `tray::init` → `spawn_sync_loop`，`on_window_event` 按 `resolve_close_action` 分支 `Exit` 放行 / `Minimize` 最小化 / `HideToTray` 隐藏，`--autostart` / `--minimized` 语义不变；`BasicSettingsSection.tsx` 第三项「最小化到系统托盘」（不可用禁用 + 回退说明）、真实托盘就绪文案、移除 P3-006 占位；`types/basic.ts` 更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **233 passed / 0 failed**（新增 11 项：`models::basic` 1、`basic::service` 2、`system::tray` 8）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP + 真实 Mihomo + 真实注册表 + 真实托盘图标 / 原生菜单端到端 **23 / 23 通过**、0 控制台错误、截图 01–03（`E:/WorkBuddy/2026-12-22-16-51-19/p3-006-e2e/results.json`、`run7.out`）：左键 / 右键菜单读取与逐项点击（启动 / 停止核心、启用 / 关闭系统代理、显示主窗口、退出 LanBridge）、`minimize_to_tray` 隐藏（`IsWindowVisible=false`）与恢复、退出清理、重启持久化、冲突不覆盖与提示、端口占用失败 `lastError` 及清除、`minimize` / `exit` / `--minimized` 回归、`WM_ENDSESSION(1)` 关机模拟（向 `Tauri Window` 与 `Tao Thread Event Target` 投递，进程退出、核心随 Job Object 终止）；测试后系统代理与 Run 注册表原值一致、真实用户 AppData 已恢复并逐文件比对、缓存与临时文件已清理。详见任务卡与 D-036；I-024 关闭，I-023 保留 OPEN（低）；下一步 P3-007 备份恢复与数据维护（随后 P3 整体验收）。

## P3-005 实际结果（2026-12-25）

- **系统层 / 基础设置**：`system/autostart.rs`（`AutostartBackend`、`WindowsRunBackend` 经 Win32 Registry API 读写删 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下值 `LanBridge`，`"<exe>" --autostart`；`status` 返回 enabled / matchesCurrent / stale / entryCommand / expectedCommand / error；写入回读校验、删除回读确认；读取失败 / 类型损坏仍尝试覆盖修复；`FakeBackend` + 临时注册表键测试）；`basic/launch.rs`（`LaunchOptions` 解析 `--autostart` / `--minimized`，`supported_args()`）；`basic/service.rs`（`BasicSettingsManager` + `get_state` / `save_settings` / `set_autostart`；`app_settings` key `basic_settings`，`deny_unknown_fields` 非法内容回退 `exit`；`trayAvailable=false`）；`database/settings.rs`；`models/basic.rs`；`AppError::Basic`；`commands/basic.rs` 3 命令（`get_basic_settings_state` / `save_basic_settings` / `set_autostart_enabled`）。
- **运行时**：`lib.rs` 创建应用前解析启动参数；`setup` 托管 `BasicSettingsManager`，`--autostart` / `--minimized` 时最小化 `main` 窗口（未就绪重试）；`on_window_event` 主窗口 `CloseRequested`：`minimize` → `prevent_close()` + `window.minimize()`（保持应用 / 核心 / 系统代理 / TUN 运行），`exit` → 放行沿用 `RunEvent::Exit` 清理。
- **前端**：`types/basic.ts`、`services/tauri.ts` 3 函数、`hooks/use-basic-settings.ts`、`features/settings/BasicSettingsSection.tsx`（开机启动状态 / 注册表位置 / 当前值 / 期望命令、启用 / 修复 / 关闭、stale / 读取失败 / 不支持提示、关闭行为两个选项、本次启动与启动参数表、P3-006 托盘说明）、`SettingsPage.tsx` 接入并移除基础设置占位、`nav-items.ts`。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **222 passed / 0 failed**（+19）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP + 真实注册表 + 真实 Mihomo 端到端 **19 / 19 通过**、0 控制台错误、截图 01–05（`E:/WorkBuddy/2026-12-22-16-51-19/p3-005-e2e/results.json`）：Run 值写入 / 删除 / stale 修复 / DWORD 损坏覆盖修复、关闭行为 minimize 关闭窗口 `IsIconic=true` 且核心同 PID 继续运行 / 恢复窗口、强杀重启持久化、exit 关闭退出清理核心无残留、`--autostart` / `--minimized` 最小化启动且不自动启动核心、系统代理原值不变、Run 值还原、用户 AppData 原样恢复。详见任务卡与 D-035；限制登记 I-023 / I-024；下一步 P3-006 系统托盘（并扩展关闭行为与显式退出通道）。

## P3-004 实际结果（2026-12-25）

- **系统层**：`system/elevation.rs`（`is_elevated()` TokenElevation；`launch_elevated()` `ShellExecuteExW("runas")` + `SEE_MASK_NOCLOSEPROCESS`，取消映射 `Cancelled`）；`system/tun.rs`（`GetAdaptersAddresses` + `GetIpForwardTable2`、`inspect_wintun()`）；**仅匹配 `OperStatus == Up` 适配器**（`select_tun_adapter`：别名 `LanBridge` 优先、描述 `Meta Tunnel` 次选），过滤本机历史 `Not Present` Wintun 幽灵设备并新增 2 项纯函数单测。
- **提权 helper / 进程**：`mihomo/elevated.rs`（`--lanbridge-tun-helper <spec>` 在 `lib.rs::run` 创建 Tauri 前处理；spec / 状态文件 `tun-helper-spec.json` / `tun-helper-status.json`；工作目录限定 `%APPDATA%\com.lanbridge.desktop\mihomo`；固定校验核心 `-d/-f` 启动，输出追加 `logs/core.log`；Job Object + 150 ms 监视 UI 进程句柄 / 命名停止事件，UI 强杀或崩溃时终止核心）；`mihomo/process.rs` `Backend::Direct | Elevated`、`start_elevated`、`is_elevated_backend()`；`mihomo/config.rs` `yaml_tun_enabled` / `runtime_tun_enabled`；`start_mihomo` 运行配置启用 TUN 时自动走提权后端。
- **TUN 服务 / 命令**：`tun/validate.rs`（固定段 `enable / stack: system / device: LanBridge / auto-route / auto-detect-interface / dns-hijack`）；`tun/service.rs`（共用 `override_lock()`；`enable_tun` 校验 → 真实 `mihomo -t` → 写覆写并安装 → 停旧核心 → `start_elevated` → `wait_tun_ready` 20 s（核心存活 + 日志无 `Start TUN listening error` + 适配器 Up + 默认路由）；失败回滚并恢复旧核心；`disable_tun` 停提权核心 → 原本运行时重启普通核心回收权限 → 5 s 内轮询适配器 / 路由消失；`clear_tun_config_on_core_stop` / `clear_tun_on_exit` / `recover_on_startup` / `detect_tun_startup_error` / `TunNoticeState`）；`commands/tun.rs` 3 个 async 命令；`models/tun.rs`；`AppError::Tun`（「TUN 错误：…」）。
- **前端**：`types/tun.ts`、`services/tauri.ts` 3 函数、`hooks/use-tun.ts`（3 s 轮询；启停 mutation `onSuccess` 写回状态、`onSettled` invalidate TUN / 核心状态 / 运行状态 / 日志 / 系统代理）、`features/settings/TunSettingsSection.tsx`（徽标摘要、可关闭恢复提示横幅、启用前确认面板（UAC / helper / 适配器 / DNS 劫持 / `mihomo -t` 与回滚 / 关闭回收权限）、启停按钮禁用规则、错误与刷新、残留告警、8 项详情、Wintun 与权限说明）、`SettingsPage.tsx` 接入、`nav-items.ts` 描述更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **190 passed / 0 failed**（新增 17 项，含真实 `mihomo -t` 固定 TUN 段校验；全量期间 I-019 偶发复跑通过）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP 真实 Mihomo v1.19.35 + 真实 Wintun 端到端 **37 / 37 通过**、0 控制台错误、截图 01–06（`E:/WorkBuddy/2026-12-22-16-51-19/p3-004-e2e/results.json`）：真实 `LanBridge`（Up、198.18.0.1/30）+ 默认路由 + helper 独立进程（核心父进程 = helper、状态文件 `running`）+ `override.yaml` / `config.yaml` 固定段 + Controller `tun.enable=true`（`stack: "System"`）+ `logs/core.log` 命中 + `Resolve-DnsName tun.test = 198.18.0.12` + curl 204 / `CONNECT tun.test:80`；关闭回收权限与网络恢复；端口占用失败回滚；强杀 UI 后 helper 清理核心；重启应用自动清理残留并展示可关闭恢复提示；`stop_mihomo` 清 TUN；正常退出清理 `override.yaml` 并由 reconcile 清 `config.yaml` 残留；全程系统代理原值未变、无残留。详见任务卡与 D-033。

## P3-001 实际结果（2026-12-24）

- **数据层**：`0002_routing_rules.sql` + `database/rules.rs`；`routing_rules` 表 CHECK 约束与单 `MATCH` 部分唯一索引；`models/rule.rs`、`AppError::Rule`（「规则错误：…」）。
- **校验 / 服务**：`rules/validate.rs`（9 类规则的纯函数校验、导入解析带行号与上限、规则行渲染）；`rules/service.rs`（全局 `rules_lock`、变更 → 排序规范化 → 校验 → 合成 → 真实 `mihomo -t` → DB 事务 → 原子写 `override.yaml`（保留其它键）→ 备份并替换 `config.yaml`，失败回滚）；策略建议来自运行配置代理组 / 节点名 + 内置策略；`get_rules_state.restartRequired` 比较期望合成与现有配置。
- **合并语义**：`profiles/compose.rs` 生效顺序 = 用户普通规则 → 订阅规则 → 用户 `MATCH`；存在用户 `MATCH` 时过滤订阅 `MATCH`；无用户 `MATCH` 不注入默认兜底；无启用配置时 `disable_profile` / `delete_profile` / `reconcile_startup_config` 仍合成 `override.yaml` 覆写层。
- **命令 / 前端**：`commands/rules.rs` 9 个命令 + `lib.rs` 注册；`types/rule.ts`、`services/tauri.ts` 9 个函数、`hooks/use-rules.ts`、`RulesPage.tsx` 重写（状态概览、表单、列表启停 / 排序 / 编辑 / 二次确认删除、兜底策略卡片、导入导出、只读订阅规则、校验配置、重启核心提示）；`nav-items.ts` 更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **142 passed / 0 failed**（新增 20 项，含真实 `mihomo -t` 成功 / 失败路径）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP 真实核心与本地订阅 / 源站桩端到端 **43 / 43 通过**、0 控制台错误、截图 01–04（`E:/WorkBuddy/2026-12-22-16-51-19/p3-001-e2e/`）：域名 REJECT / DIRECT 真实生效、用户规则优先、用户 `MATCH,REJECT` 拦截未知流量、失败安全、UI 排序 / 导入 / 导出 / 校验 / 删除、重启持久化、系统代理原值未变。详见任务卡与 D-030。

## P3-003 实际结果（2026-12-24）

- **数据层**：`migrations/0003_process_rules.sql`（version 3：`process_rules` 表、迁入旧 `routing_rules` 进程类型行并双表 `ROW_NUMBER()` 重排 `sort_order`）；`database/process_rules.rs`（`list/insert/replace_process_rules`、`replace_rule_tables` 单事务双表替换）；`models/process.rs`（`ProcessRule`、`LocalProcess`、`LocalProcessList`）；`RulesState` 扩展 `processRules` / `processFindMode`（缺省 `strict`）/ `processRuleLimit`（200）；`AppError::Process`。
- **校验 / 枚举**：`process/validate.rs`（`MAX_PROCESS_RULES=200`、名称 ≤260 / 路径 ≤512、`PROCESS-NAME` 禁止路径分隔符、`PROCESS-PATH` 必须反斜杠 Windows 路径、策略沿用规则校验）；`rules/validate.rs` 同步收紧 `PROCESS-PATH` 正斜杠提示；`process/enumerate.rs`（Toolhelp32 + `QueryFullProcessImageNameW` 真实枚举，去重排序，受保护进程 `path: None`，非 Windows 空列表占位）；`Cargo.toml` `windows-sys` 增加 `Win32_System_Diagnostics_ToolHelp`。
- **服务 / 统一提交**：`process/service.rs` 6 个操作经 `rules/service.rs::commit_rule_tables`（`RuleTables { routing, process }`、共享 `profiles::service::override_lock`、两表同事务替换、仅运行配置差异变化才真实 `mihomo -t`、失败回滚两表与旧覆写并清理候选）；生效顺序 = 启用的进程规则 → 用户普通规则 → 订阅规则 → 用户 `MATCH`；`import_routing_rules` 按类型分流两表、`export_routing_rules` 按生效顺序导出（进程规则在前）；`validate_rules_config` 基于两表。`commands/process.rs` 6 命令注册于 `lib.rs`。
- **前端**：`types/process.ts`、`services/tauri.ts` 6 函数、`hooks/use-process-rules.ts`（本机进程查询仅面板打开时启用、不轮询；mutation `onSettled` invalidate `["rules"]`）、`features/rules/ProcessRulesSection.tsx`（进程分流区块：数量 / 上限、`find-process-mode: off` 告警、本机进程选择面板含搜索 / 刷新 / 路径不可用提示、匹配方式 / 策略 / 启用、列表启停 / 上下移 / 编辑 / 删除二次确认、空状态与重试）、`RulesPage.tsx` 接入并把手动规则类型中的进程类型移除、`nav-items.ts` 更新。端到端发现并修复：新增 / 编辑 mutation 失败后错误残留 → 增加 `resetFormMutations()` 在打开选择器 / 选择进程 / 进入编辑 / 取消编辑时重置。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **168 passed / 0 failed**（新增 15 项）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP 真实 Mihomo v1.19.35 端到端 **39 / 39 通过**、0 控制台错误、截图 01–05（`E:/WorkBuddy/2026-12-22-16-51-19/p3-003-e2e/results.json`）：真实枚举 121 进程（11 个受保护路径不可用）、选择 `node.exe` 生成 `PROCESS-NAME,node.exe,REJECT` → 真实 Node 502 / curl 200、`PROCESS-PATH` 生成与命中、停用恢复 200、排序上移真实生效、非法策略新增 / 编辑被真实 `-t` 拒绝并回滚、应用层校验正斜杠与带路径进程名、编辑 `REJECT → DIRECT` 生效、删除二次确认、与 DNS 覆写共存（`a.test=10.10.0.1`）、`find-process-mode: off` 告警与恢复 `strict`、导出 4 条启用规则与重导入跳过、导入含进程规则文本分流、IPC 不含 Secret / token、重启应用持久化并启动核心仍生效、系统代理原值全程 `127.0.0.1:7897`。详见任务卡与 D-032。

## P3-002 实际结果（2026-12-24）

- **Rust**：`models/dns.rs`（`DnsPolicyEntry` / `DnsSettings` / `DnsState` / `DnsSaveResult`）；`dns/validate.rs`（模式 / 仅回环监听 / 服务器列表 1–32、0–16、0–32 与协议 / `fake-ip-range` CIDR / `fake-ip-filter` / 域名模式 `nameserver-policy` 校验，拒绝 `geosite:` / `rule-set:`，规范化去空行、小写、去重）；`dns/service.rs`（与规则共用 `profiles::service::override_lock`；`get_dns_state` / `save_dns_settings` / `clear_dns_override`；`commit_dns` 校验 → 合成 → 仅在运行配置变化时真实 `mihomo -t` → 原子写 `override.yaml` 保留 `rules` 与未知子键 → 安装备份替换 `config.yaml`，失败回滚；强制 `fallback-filter.geoip: false`；关闭覆写仅移除 `dns` 段、无剩余键删除文件；无启用配置仍生效）；`AppError::Dns`；`commands/dns.rs` 3 命令；`rules/service.rs` 改用共享锁。
- **前端**：`types/dns.ts`、`services/tauri.ts` 3 函数、`hooks/use-dns.ts`（8 s 轮询 + 保存 / 关闭 mutation `onSettled` invalidate）、`features/settings/DnsSettingsSection.tsx`（来源徽标、启用覆写开关与意向、模式 / 监听 / IPv6 / 网段、默认 DNS / Nameserver / Fallback / 过滤文本域、策略动态行、保存 / 关闭覆写、提示、需重启横幅与「重启核心」、说明）、`SettingsPage.tsx` 接入并移除网络设置占位、`nav-items.ts` 描述更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **153 passed / 0 failed**（新增 11 项含真实 `mihomo -t` 失败回滚、与规则共存、无启用配置、未知子键保留）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP 真实核心 + 本地 DNS UDP 桩端到端 **30 / 30 通过**、0 控制台错误、截图 01–06（`E:/WorkBuddy/2026-12-22-16-51-19/p3-002-e2e/`）：UI 保存 redir-host → 真实 `-t` / 备份 / 共存 → 重启核心 → 1053 真实查询 `a.test=10.10.0.1`、`x.example.com=10.30.0.3`（仅策略上游 15355）→ 切换 fake-ip 后 `b.test=198.18.0.4` → 非法监听 / 空 nameserver / `geosite:` 可读错误文件不变 → 注入 `MATCH,GhostPolicy` 触发真实 `-t` 失败回滚 → 关闭覆写保留规则且 1053 不再监听 → 再次保存后重启应用持久化 → 系统代理原值全程未变。详见任务卡与 D-031。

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

## P2 验收与 P1-006 实际结果（2026-12-24）

- **P2 验收**（`.agent/tasks/P2-acceptance.md`）：通过。`pnpm typecheck` / `pnpm build`、`cargo check --lib` 0 warning、`cargo test --lib` 122 passed；桌面端真实核心 + 真实系统代理整体验收 **37 / 37 通过**（`E:/WorkBuddy/2026-12-22-16-51-19/p2-accept-e2e/`，截图 `01-profiles` ~ `08-dashboard-stopped`），覆盖：空数据 → 非法 YAML 拒绝 → 远程订阅（DPAPI 密文 + 无明文 token）→ 本地导入 → 启用（真实 `mihomo -t`、7893 + 随机 Secret）→ 更新 / 备份 → 核心就绪 → 单点延迟 / 超时 / 批量 / Selector 切换 / UI 测速 → 系统代理启用（注册表 7893 + 状态文件）→ `.NET` 识别 + 真实 HTTP 经核心转发返回 204 → 设置页 / 仪表盘状态 → 关闭恢复原始快照 → 停止核心 → 正常退出。测试后本机系统代理原值 `127.0.0.1:7897` 已恢复，无残留进程与测试数据。
- **验收中发现并修复 I-020**：安全控件在刷新后向 `ProxyOverride` 追加 `windows10.microdone.cn`，原严格相等判定误报冲突；`matches_applied` 改为绕过项集合包含判定（追加容忍、缺项仍冲突、关闭仍精确恢复），新增 2 项单测（D-028）。
- **P1-006（修复 I-017，`.agent/tasks/P1-006-sidecar-orphan-job-object.md`）**：`mihomo/job.rs` 使用 Windows Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`），首次启动创建、每次 `spawn()` 后绑定核心 PID，应用无论被强杀 / 崩溃都会触发内核终止核心。`cargo check --lib` 0 warning、`cargo test --lib` 122 passed（新增 2 项 `mihomo::job` 测试）、桌面端端到端 **14 / 14 通过**（`E:/WorkBuddy/2026-12-22-16-51-19/p1-006-e2e/`）：强杀后核心退出、端口释放、重启应用崩溃恢复系统代理并可直接再次启动核心；停止核心 / 正常退出恢复不回归。
- **I-018 已关闭**：用户手动清理回收站后 D 盘可用约 23.6 GB；构建全部使用 E 盘默认 target。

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
- I-017：✅ 已关闭（P1-006 Job Object 守护；强杀后核心随应用退出，重启可直接启动核心）。
- I-018：✅ 已关闭（用户手动清理回收站后 D 盘可用约 23.6 GB，E 盘默认 target 构建正常）。
- I-020：✅ 已关闭（P2 验收修复 ProxyOverride 集合包含匹配，见 D-028）。
- I-019：既有本地回环桩单测在全量运行时偶发 `error sending request`（单独运行通过；P2 验收、P3-003、P3-004 全量期间再次复现，P3-004 最终 190 passed / 0 failed）；非新任务引入，待专项排查测试桩。
- I-022：本机桌面会话为管理员令牌且 `ConsentPromptBehaviorAdmin=0`，`enable_tun` 的「UI 普通权限、仅 helper 提权」与 UAC 取消 / 拒绝分支无法本机端到端复现（由 `system::elevation` 单测与 `get_tun_state.uiElevated` 真实判定覆盖）；本机 PnP 残留 `Not Present` 的 Wintun 幽灵设备（`SWD\WINTUN`，非 Up，已被 `select_tun_adapter` 过滤，不影响网络；如需清理可用管理员身份在设备管理器移除）。
- I-015：✅ 已关闭（2026-12-25 内置 `geoip.metadb` / `geosite.dat` 与订阅下载兼容修复，端到端 49/49）。
- I-016：父进程环境中的 `HTTP_PROXY` 等代理变量会影响核心测速请求（Agent 探测/脚本启动核心前需清除）；从桌面正常启动应用不受影响。
- I-021：TanStack Query 默认在窗口失焦时暂停 `refetchInterval`（全站轮询统一行为）；P3-001 端到端确认外部 IPC 写入规则后，失焦的规则页需等待聚焦轮询或点击「刷新」才展示。应用内所有变更经 UI mutation 即时刷新，不受影响；按需在后续任务评估是否统一开启 `refetchIntervalInBackground`。
- I-025：诊断导出的 `[最近核心日志]` 中，核心日志消息若内嵌换行（`sanitize_log_line` 不折叠 `\n`）会在诊断文本产生续行（无日志前缀、已二次脱敏）；低优先级，后续在 `render_diagnostics` 输出前折叠换行。
- I-026：P3-007-B 恢复 / 重置的已知边界（凭据不可恢复需重新导入 URL、覆写注释不保留、恢复移除 `tun` 段、维护锁仅进程内、`all` 不可恢复）——已写入 UI 说明与结果警告。
- I-027：侧边栏底部阶段标签仍显示「P2 · 基础代理」（`Sidebar.tsx` 静态文案，P3 验收发现；低）。
- I-028：`--autostart` 启动后约 1–2 s 内点托盘左键，窗口恢复可能延迟约 2–4 s（空闲态即时；P3 验收发现；低）。
- I-032：P4-004 连接监控已知边界（不存在 / 非法 id 关闭视为成功、持续时长与刷新为 2 s 轮询精度、连接 ≤2000 / 链路 ≤8 项截断、进程信息依赖核心 `find-process-mode`、UDP 无端到端样本；低）。
- I-033：P4-005 流量统计已知边界（`/traffic` 为秒级快照增量而非连接级、3 s 无 tick 超时重连且流断开仅状态提示、今日按本地自然日 / 时区变更不迁移、分钟明细 24 h 而日桶无限保留、仅聚合字节；`config` 重置保留 / `all` 清空；失焦暂停轮询；低）。
- I-034：P4 验收观察：使用链式代理时连接页展示核心原生报告的 `kind=Inner` 链内部 dialer 连接（无 host / 进程 / 规则，关闭经链用户连接后随之消失）；数据真实、低，后续可评估折叠或加注说明。

## 清理约定

- 工作目录（2026-12-23 起）：`E:\project\loom_pc`（原 `D:\project\loom_pc` 已迁移并删除）；cargo 构建 / 测试使用 E 盘默认 `src-tauri/target`（原 `C:/lanbridge-target` 已删除）。
- 关闭验证用应用后，只删除 `src-tauri/target/debug/incremental` 与 `src-tauri/target/debug/build/lanbridge`，保留依赖缓存；不再整体 `cargo clean`。
- 环境注意：`reg.exe` 被本机安全策略拦截，注册表读写用系统 API / 脚本宿主；`HTTP_PROXY` 等变量需在跑全量测试前清除（I-016 / I-019），pnpm 安装网络慢 / 卡住时同样清除；桌面端调试二进制位于 `src-tauri/target/debug/lanbridge.exe`。
- D 盘释放：项目已迁至 E 盘；旧项目副本与历史构建缓存删除后进入回收站（`D:\$RECYCLE.BIN` 约 21.19 GB 可释放），**清空回收站需用户明确确认**（I-018）。

## 清理约定

- 工作目录（2026-12-23 起）：`E:\project\loom_pc`（原 `D:\project\loom_pc` 已迁移并删除）；cargo 构建 / 测试使用 E 盘默认 `src-tauri/target`（原 `C:/lanbridge-target` 已删除；D 盘已由用户清理回收站，可用约 23.6 GB）。
- 关闭验证用应用后，只删除 `src-tauri/target/debug/incremental` 与 `src-tauri/target/debug/build/lanbridge`，保留依赖缓存；不再整体 `cargo clean`。
- 环境注意：`reg.exe` 被本机安全策略拦截，注册表读写用系统 API / 脚本宿主；全量测试与 pnpm / cargo 网络请求前清除 `HTTP_PROXY` / `HTTPS_PROXY` 等变量（I-016 / I-019）；桌面端调试二进制位于 `src-tauri/target/debug/lanbridge.exe`，桌面会话启动可用临时启动器 exe（设置 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` 后经 `explorer.exe` 启动），验证后删除临时启动器。
- 系统代理验证前后必须核对本机原值（`original-proxy.json`：`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、完整原始 `ProxyOverride` 含 `windows10.microdone.cn`、无 `AutoConfigURL`）；本机 `ProxyOverride` 可能在 WinINet 刷新后被安全控件追加 `windows10.microdone.cn`（已由 D-028 兼容）。

## 下一步

**P3 专业功能全部完成并通过整体验收：**

1. P3-001 规则管理 ✅ 完成并记录（2026-12-24）。
2. P3-002 DNS 与 Fake-IP 设置 ✅ 完成并记录（2026-12-24）。
3. P3-003 进程分流 ✅ 完成并记录（2026-12-24）。
4. P3-004 TUN 模式 ✅ 完成并记录（2026-12-25）。
5. P3-005 开机启动与关闭行为 ✅ 完成并记录（2026-12-25）。
6. P3-006 系统托盘 ✅ 完成并记录（2026-12-25，提交 `163626e`）。
7. P3-007 备份恢复与数据维护 ✅ 完成（2026-12-26，阶段 A + B）：配置备份包 v1 / 本地版本、诊断导出、配置恢复（替换 / 合并）、分级重置、设置页数据与维护区块（单测 276 passed、端到端阶段 A 32/32 + 阶段 B 27/27），已写入 `.agent/completed.md`。
8. **P3 整体验收 ✅ 完成（2026-12-26）**：复核 P3-001 ~ P3-007 任务卡与文档一致；`pnpm typecheck` / `pnpm build`、`cargo check --lib` 0 warning、`cargo test --lib` 276 passed；桌面端整体端到端 **42 / 42 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e/`，截图 01–08），覆盖规则 / 进程分流 / DNS / 系统代理 / TUN / 托盘 / 开机启动 / 备份恢复 / 重置 / 退出后网络恢复；真实用户 AppData / 注册表 / 路由基线已核对恢复，产物与缓存已清理。
9. **P4 特色功能 ✅ 全部完成并通过整体验收（2026-12-27）**：P4-001 链式代理与多级链路 ✅ 完成（2026-12-26，端到端 34/34、单测 290 passed）；P4-002 链路诊断与出口 IP 检测 ✅ 完成（2026-12-26，端到端 21/21、单测 296 passed）；P4-003 DNS 诊断 ✅ 完成（2026-12-27，端到端 25/25、单测 313 passed、69 命令）；P4-004 连接监控 ✅ 完成（2026-12-27，端到端 22/22、单测 320 passed、71 命令）；P4-005 流量统计 ✅ 完成（2026-12-27，端到端 22/22、单测 333 passed、72 命令、schema 5）；P4-ACCEPT 整体验收 ✅ 完成（2026-12-27，端到端 25/25、0 控制台错误、单测 333 passed、72 命令、schema 5；任务卡 `.agent/tasks/P4-acceptance.md`）。
10. **P5 发布与稳定性进行中**：P5-001 品牌图标、版本信息与安装包基础配置 ✅ 完成（2026-12-27，品牌图标 + 元数据 + NSIS currentUser / 简中 + MSI zh-CN；`pnpm tauri build` exit 0）；P5-002 安装 / 升级 / 卸载生命周期 ✅ 完成（2026-12-28，端到端 28/28、0 控制台错误、单测 342 passed，交付包重新构建并同步；任务卡 `.agent/tasks/P5-002-install-lifecycle.md`）；下一步 **P5-003 自动更新（应用 + 核心）与完整性校验**（Tauri updater 签名密钥 / 更新端点可配置、检查更新 / 下载 / 签名校验 / 安装重启、核心在线更新与固定 SHA-256 校验（I-006）、失败提示与回滚）。
11. 可选遗留：I-009 核心优雅关闭；I-019 既有回环桩测试偶发失败（P5-001 全量首轮复现于 `profiles::remote::enforces_size_limit_after_decompression`，单独与全量复跑通过）；I-021 失焦轮询暂停评估；I-022 权限 / UAC 分支与幽灵设备清理；I-028 自动启动初期托盘恢复延迟；I-029 链式代理引用边界；I-030 链路诊断边界；I-031 DNS 诊断边界；I-032 连接监控边界；I-033 流量统计边界；I-034 连接页展示链内部 `Inner` 连接；I-035 MSI 卸载残留开机启动项且无删除应用数据选项（已知边界，NSIS 已完整清理）（均为低优先）。I-023 / I-025 / I-027 已由 FIX-001 关闭。
12. 回归方式：`pnpm check:version`、`pnpm typecheck`、`pnpm build`、`cargo check --lib`、`cargo test --lib`，桌面会话 + CDP 端到端（参考 `E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e/`、`p3-001-e2e/` ~ `p3-007-e2e/`、`p4-003-e2e/`、`p4-004-e2e/`、`p4-005-e2e/`、`p4-accept-e2e/`、`p5-001/`、`p5-002/`、`p2-accept-e2e/`）。
