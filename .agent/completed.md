# 已完成任务

> 按时间倒序追加。每条包含：编号、日期、范围、结果、验证方式、遗留项。

---

## v0.1.1 MSI 资产刷新（I-035 构建） · 2026-12-29 · 仅替换 Release MSI 并更新正文 / 交付包 / 文档

- **任务卡 / 决策 / 问题**：`.agent/tasks/RELEASE-v0.1.1.md`「v0.1.1 MSI 刷新」、`.agent/tasks/I-035-msi-cleanup.md`、D-055；I-035 仍 CLOSED。
- **范围**：GitHub Release `v0.1.1` 仅替换 `LanBridge_0.1.1_x64_zh-CN.msi` 为新构建（33,284,096 B `8f0cf24c98afdd9562663eb1af2e955682e5ef710aa9a755288301f9a6d7c5f0`，资产 id `965216509`），PATCH Release 正文为更新的 `release-notes/v0.1.1.md`；setup / `latest.json` / `.sig` 原样不动；`package/`（MSI + `SHA256SUMS.txt`）、`dist-release/v0.1.1/`、`README.md`、`release-notes/v0.1.1.md`、`.agent` 文档同步；`tag v0.1.1` 前移至最新提交（D-055）；版本仍 0.1.1，未改代码、未重新构建。
- **验证**：Release 回读 4 资产 `state=uploaded`、大小与摘要一致；匿名独立校验 **7 / 7**（`release-0.1.1/verify-release.json`：`releases/latest`、四资产摘要、tag → 最新提交、`latest.json` / `.sig` 字节一致、Release 正文一致、匿名下载新 MSI 哈希与 `package/` 字节一致）；沿用 i-035 新 MSI 的 13 / 13 端到端证据（含旧版 v0.1.1 MSI → 新 MSI 升级）。
- **遗留 / 边界**：新 NSIS（22,903,599 B `913d11ae…0a2`）未发布；`latest.json` 未重签（离线口令未使用、自动更新链路不变）；已下载旧 MSI 的用户需重新下载。

## I-035 · 2026-12-29 · MSI（perMachine）卸载清理开机启动项与「删除应用数据」

- **任务卡**：`.agent/tasks/I-035-msi-cleanup.md`；**决策**：D-054；**问题**：I-035 → CLOSED。
- **范围**：`src-tauri/src/system/installer.rs` 辅助模式新增 `--remove-app-data`（删除 `%APPDATA%\com.lanbridge.desktop` 与 `%LOCALAPPDATA%\com.lanbridge.desktop`，与 NSIS `/DELETEAPPDATA` 同范围，`NotFound` 幂等、单项失败不阻断其余）与 `--log-temp`（`%TEMP%\LanBridge-installer-cleanup.log`，deferred 动作不展开 `[TEMP]`）；新增 `src-tauri/wix/lifecycle.wxs`（`Property REMOVEAPPDATA`、3 个 deferred `CustomAction`：`--installer-cleanup --log-temp` / `--purge-autostart --log-temp` / `--remove-app-data --log-temp`、`InstallExecuteSequence` 条件 `REMOVE~="ALL"` / `AND NOT UPGRADINGPRODUCTCODE` / `AND REMOVEAPPDATA="1"`、`ComponentGroup LanBridgeMsiLifecycle` 标记组件）；`src-tauri/tauri.conf.json` `bundle.windows.wix` 增加 `fragmentPaths` 与 `componentGroupRefs`；`README.md` MSI 说明更新。
- **验证**：`pnpm check:version` / `typecheck` / `build` 通过；`cargo check --lib` 0 warning；`cargo test --lib` **387 passed / 0 failed**（第 3 轮 4 失败为 panic hook / 回环 stub 高并发偶发，重跑通过；新增 1、扩展 1）；`pnpm tauri build` exit 0；dark 反编译核对 MSI 内 3 个自定义动作（`--log-temp`）、`REMOVEAPPDATA` 属性、3 条序列与标记组件；真实端到端 **13 / 13 PASS、0 控制台错误、无 FATAL**（`i-035/results.json` / `logs/e2e-round3.log`，3 轮迭代）：运行中卸载 / 默认卸载 / `REMOVEAPPDATA=1` / 已发布 v0.1.1 MSI→新 MSI 升级 / NSIS 回归 / 最终基线；`cleanup.mjs` `CLEANUP OK`（真实 Roaming 15/15 文件哈希一致、Local 恢复、代理与注册表回基线、Clash 进程完好）。
- **产物**：新 MSI 33,284,096 B SHA-256 `8f0cf24c98afdd9562663eb1af2e955682e5ef710aa9a755288301f9a6d7c5f0`、新 NSIS 22,903,599 B SHA-256 `913d11ae7b6de04b2122efd8b5e16bedd4802bad8ed26deb9d5c4c7872efd0a2`（MSI 内嵌 exe `9bbb758f…1f80`）；**发布状态（2026-12-29 更新，D-055）**：MSI 已刷新到 GitHub Release `v0.1.1` 与 `package/`（见上条），NSIS 新构建未发布，版本仍 0.1.1。
- **遗留 / 边界**：应用运行中卸载时 Restart Manager 先关闭应用（辅助日志 `signaled=false`），系统代理由辅助模式步骤 4 `startup_recovery()` 恢复（实测生效）；升级不执行清理动作、保留开机启动；不提供 MSI 图形卸载复选框，删除数据通过 `REMOVEAPPDATA=1`；I-039 ~ I-044 不变。

## 版本发布 v0.1.1 · 2026-12-29 · 发布构建（崩溃诊断 / 配置迁移 / 安全加固 + 侧边栏版本号修正）

- **任务卡**：`.agent/tasks/RELEASE-v0.1.1.md`；**发布说明**：`release-notes/v0.1.1.md`；**决策**：D-053。
- **范围**：三处版本号 `0.1.0 → 0.1.1`（`package.json` / `src-tauri/tauri.conf.json` / `src-tauri/Cargo.toml`，`src-tauri/Cargo.lock` 同步）；`src/components/layout/Sidebar.tsx` 底部版本号由硬编码 `v0.1.0` 改为读取 `get_app_info` 的真实 `version`（无版本数据时显示 `—`）；新增 `release-notes/v0.1.1.md`；`README.md` 当前版本 / 下载表 / 发布说明链接更新为 `v0.1.1`；重新构建 NSIS + MSI 并替换 `package/` 与 `SHA256SUMS.txt`；`scripts/publish-release.mjs --publish` 发布 GitHub Release `v0.1.1`。相对 `v0.1.0` Release（`a185fd1`）的内容：P5-004 崩溃日志与稳定诊断、P5-005 配置迁移与升级兼容、P5-006 安全审查与加固、P5-ACCEPT 验收文档，加本次 Sidebar 版本号修正。
- **验证**：`pnpm check:version`（0.1.1 三处一致）、`pnpm typecheck`、`pnpm build`、`cargo check --lib`（0 warning）通过；`cargo test --lib` **386 passed / 0 failed**（前两轮出现 I-019 偶发 `mihomo::proxies::tests::stub_batch_limits_concurrency_and_isolates_failures` 及一次 `crash::tests::installed_panic_hook_records_a_sanitized_panic` 并发锁竞争，单独运行通过、第三轮全量通过）；`pnpm tauri build` exit 0（release 4m 37s，NSIS + MSI）；`FileVersion 0.1.1` / `ProductVersion 0.1.1` / `ProductName LanBridge`（安装器与 `lanbridge.exe`）。真实运行冒烟 **8 / 8 通过、0 控制台错误、`restoreOk=true`**（`release-0.1.1/logs/smoke.log`：真实 AppData Roaming 15 文件 + Local 1,036 文件备份 / 暂存 / 还原，全新数据标记 `appVersion=0.1.1`，最小 capabilities、CSP 拦截、自定义 IPC、系统代理不变）。
- **产物**：`LanBridge_0.1.1_x64-setup.exe` 22,904,355 B SHA-256 `a0b8b59364d3bccad265b65e2f906ff4e96644dd9a3920e7fd196127555db9c9`；`LanBridge_0.1.1_x64_zh-CN.msi` 33,275,904 B SHA-256 `bc9c4b22fb68f19a60f483573fb5ccac28db2f02d0c1403c3242aa98259cbd0b`；`latest.json` 902 B、`latest.json.sig` 396 B（Minisign key id `ce7a9ee38596fe70`）；`package/` 与 `SHA256SUMS.txt` 已替换。
- **发布**：GitHub Release [`v0.1.1`](https://github.com/1005349377/LanBridge/releases/tag/v0.1.1)（非草稿、非预发布、latest，tag 指向 `06ef50e`）。首轮上传 MSI 时遇 HTTP 408（上传正文超时，setup 已上传），`--replace` 重试成功（删除并重传 4 资产；`latest.json` / `.sig` 与线上一致、线上安装包完整下载 SHA-256 与大小一致，`release-0.1.1/logs/publish.log` / `publish-round2.log`）。独立匿名校验 **6 / 6**（`release-0.1.1/verify-release.json` / `logs/verify-release.log`：`releases/latest` 为 `v0.1.1`、4 资产 `state=uploaded` 且大小一致、tag 指向发布提交、匿名下载 `latest.json` / `.sig` 字节一致、Release 正文与 `release-notes/v0.1.1.md` 一致；首次校验 `latest.json` 偶发不一致，立即重跑一致且直接 curl 对比一致）。发布后 0.1.0 用户默认更新端点将发现应用更新 `v0.1.1`。
- **遗留**：I-035、I-039 ~ I-044 不变（I-043 仍未做 Authenticode 签名，v0.1.1 安装包同样未签名）；构建稳定性观察：`crash` panic hook 单测在高并发下偶发（与 I-019 同类的测试环境时序问题，未改产品代码），后续可选评估测试串行化。

## P5 验收（P5-ACCEPT）· 2026-12-29 · 发布与稳定性整体验收

- **任务卡**：`.agent/tasks/P5-acceptance.md`
- **范围**：复核 P5-001 ~ P5-006 任务卡、`.agent/security-review.md` 与 `.agent` 文档一致；自动化基线检查；使用交付目录最终构建（P5-006 的 `LanBridge_0.1.0_x64-setup.exe` / `.msi`，未重新打包）在真实 Windows 10 10.0.19045 桌面上跑通跨阶段端到端（全新安装 → 首次启动与安全探测 → 配置 / 规则 / 关闭行为 / 开机启动 → 核心与系统代理接管 → 运行中退出恢复 → 单实例覆盖安装 → 旧版 schema 2 数据迁移前备份与 v2→v5 升级 → 核心异常退出崩溃记录与诊断导出脱敏 → 更新清单验签 → 运行中卸载 → 重装复用 → `/DELETEAPPDATA` 卸载 → 基线核对）；`PROJECT_SPEC.md` §12 发布验收清单 15 项逐项对照；不新增功能、不改业务代码、不重新发布 GitHub Release `v0.1.0`。
- **验证**：端到端 **21 / 21 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-accept/results.json` / `logs/e2e-round2.log`，截图 `01-ui-dashboard-fresh.png` / `02-ui-settings-configured.png`；2 轮，首轮失败均为脚本自身问题——卸载项引号、`StartupApproved` 断言、`waitCoreReady` 返回值、跨盘 `EXDEV`，产品代码零修改）；发布验收清单 **15 / 15** ✅（证据表见任务卡）；自动化基线 `pnpm check:version` / `typecheck` / `build` 通过、`cargo check --lib` 0 warning、`cargo test --lib` **386 passed / 0 failed**（`p5-accept/logs/baseline-*.log`）；交付包大小与 SHA-256 与 P5-006 构建一致（setup 22,897,827 B `6cb30a46…c8576f0`、MSI 33,275,904 B `a567f5d0…415f92b`）。
- **清理与还原**：`p5-accept/cleanup-report.json` `ok:true`（`CLEANUP OK hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`）；真实 Roaming 15 / 15 文件 SHA-256 一致、Local 1,036 文件数一致、系统代理 5 项回基线、无测试安装 / 注册表 / 快捷方式 / 进程 / 端口残留、用户 Clash 进程 `clash-verge:3176` / `verge-mihomo:12520` 完好；验收前 `E:\LanBridge` 已不存在，验收后保持不存在。
- **遗留**：新增 I-044（Windows 11 未在本机实测，依 Tauri 2 / WebView2 / NSIS 同源框架说明兼容，提示）；既有 I-035、I-039 ~ I-043 为已记录边界 / 接受项；未重跑 MSI 端到端与 P5-003 应用 / 核心下载替换全链路（由 P5-002 / P5-003 证据覆盖）；GitHub Release `v0.1.0` 仍为 P5-003 构建，后续发版使用 `package/` 当前构建。决策 D-052。

## P5-006 · 2026-12-29 · 安全审查

- **任务卡**：`.agent/tasks/P5-006-security-review.md`；**审查报告**：`.agent/security-review.md`（副本 `E:/WorkBuddy/2026-12-22-16-51-19/p5-006/security-review.md`）
- **范围**：
  - 修复：`src-tauri/capabilities/default.json` 由 `core:default` 收窄为 `["core:event:allow-listen", "core:event:allow-unlisten"]`；`src-tauri/src/update/manifest.rs` 新增 `redirect_policy()` / `validate_redirect_target`（≤5 次重定向，仅 HTTPS 或回环 HTTP）、`is_safe_version_text`（`[A-Za-z0-9.+-]`、≤64）并接入 `validate_version_string` 与 `CoreRelease::validate`；`src-tauri/tauri.conf.json` 生产 `csp` 增补 `object-src 'none'` / `base-uri 'self'` / `frame-ancestors 'none'`。
  - 审计（只读）：81 IPC 命令与入参校验、无插件、`withGlobalTauri=false`、生产 CSP 响应头与脚本注入拦截、DPAPI 凭据与引用名白名单、`sanitize_log_line` 与崩溃 / 诊断脱敏、文件 / 路径校验、更新签名 / 哈希 / 密钥管理、系统代理与提权 helper、安装器清理、依赖审计（pnpm / Cargo.lock→OSV）、Git 工作树与历史密钥扫描。
  - 文档：`.agent/security-review.md`（新增）、`README.md`「安全审查」小节、`architecture.md` 安全配置、`decisions.md` D-051、`issues.md` I-041 ~ I-043。
- **验证**：真实运行冒烟 **8 / 8 通过、0 控制台错误、`restore.ok=true`**（`p5-006/smoke-report.json` / `logs/smoke-round3.log`）：全新数据启动、`plugin:event|listen` / `plugin:event|unlisten` 可用、`plugin:window|is_fullscreen` / `window|minimize` / `path|resolve_directory` / `app|version` 均 `not allowed by ACL`、自定义 IPC（`get_update_state` / `get_maintenance_state`）正常、CSP 响应头含 `default-src 'self'` / `script-src 'self' 'sha256-…'` / `object-src 'none'` / `base-uri 'self'` / `frame-ancestors 'none'` 且无 `unsafe-eval`、内联 / data: 脚本被拦截、标记 `dataVersion=1` / `schemaVersion=5` / `appVersion=0.1.0`、无 `crash.log`、系统代理不变；真实 AppData 备份 → 暂存 → 还原并核对（Roaming 15 / 15 哈希一致、Local 1036 文件数一致、无残留进程 / 端口 / 安装目录）。
- **基线**：`pnpm audit` 全量 174 包 **0 漏洞**（生产 89 包 0）；Cargo.lock 442 包 → OSV **1 条 informational**（`RUSTSEC-2024-0449` `unsafe-libyaml 0.2.11` unmaintained，经 `serde_yaml_ng 0.10.0`）；`cargo check --lib` 0 warning；`cargo test --lib` **386 passed / 0 failed**（新增 2：`update::manifest::tests::rejects_version_tokens_with_path_or_unusual_characters`、`redirect_targets_must_stay_https_or_loopback`；首轮 384 passed / 2 failed 为既有偶发 I-019，重跑通过）；`pnpm check:version` / `typecheck` / `build` 通过；`pnpm tauri build` exit 0。
- **产物**：新安装包 `LanBridge_0.1.0_x64-setup.exe` 22,897,827 B SHA-256 `6cb30a46342188214e0091909b85901eadab3b2d8d51d00bdd9ce777bc8576f0`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,275,904 B SHA-256 `a567f5d0840db8004bf651b326030dabda072368d2b92bbf3418e05b4415f92b`；同步 `p5-006/install/` 与 `package/`；GitHub Release `v0.1.0` 未改动。
- **遗留**：I-041（`unsafe-libyaml` 未维护公告，接受，后续评估替换）、I-042（订阅 `http://` 明文令牌边界，接受并文档化）、I-043（未做 Authenticode 签名）；未重新执行 P5-005 的 39 项安装级端到端（相关逻辑未改动）；下一步 P5 整体验收。

## P5-005 · 2026-12-28 · 配置迁移与升级兼容

- **任务卡**：`.agent/tasks/P5-005-config-migration.md`
- **范围**：
  - 新增 `src-tauri/src/compat/mod.rs`：`<app_data>/data_version.json` 数据版本标记（`DataVersionMarker { dataVersion, schemaVersion, appVersion, updatedAtMs }`，`CURRENT_DATA_VERSION = 1`，不拒绝未知字段）；`read_marker` / `MarkerState { Missing, Valid, Corrupt }`；`prepare_startup(data_dir)`（`Database::open` 之前）：更高数据版本 / 损坏标记 → 直接中止且不写任何数据 / 不写崩溃日志；全新安装不备份；需迁移时先创建 `<app_data>/backups/migrations/pre-migration-<毫秒>/`（复制 `lanbridge.db`[+-wal/-shm] 与 `custom/override.yaml`，写 `manifest.json`，保留最近 3 份，失败清半成品并中止）；`DATA_MIGRATIONS` 步骤表（`0001_base` 空操作占位）与 `run_data_migrations_until`（失败即停）；`finalize_startup(data_dir, schema_version)` 仅在需要变化时原子写回标记（重启不重写）。
  - `lib.rs`：`setup` 在 `crash::set_runtime_base_dir` 后、`Database::open` 前调用 `compat::prepare_startup`；`NewerData | InvalidMarker` 打印 `[lanbridge] 启动中止：{err}` 并以退出码 1 退出；备份 / 迁移失败记录 `startup_failure`（阶段 `"data_migration"`）并退出；`Database::open` 成功后调用 `finalize_startup`（失败仅打印）。
  - `database/migrations.rs`：新增 `latest_supported_version` / `applied_schema_version` / `pending_versions`；`basic/service.rs`：`parse_stored_settings` 宽容解析（未知字段忽略、缺失 / null → 默认、原始记录不改写；`load_settings` 与恢复校验共用）；`database/chains.rs`：`UnsupportedChain`、`list_chain_configs_with_unsupported`、高版本行跳过上报（原因不含原始 JSON / 节点名 / 未知字段）且 `replace_chain_configs` 原样保留；`models/chain.rs` `UnsupportedChainView` / `ChainState.unsupportedChains`；`chain/service.rs` 填充并保持运行配置只用可解析链路；`system/proxy.rs`：`UnsupportedVersion(u32)`（`status` conflict + 不可启停；`enable` / `disable` / 恢复 / 启动恢复返回对应结果且不改注册表、不删文件；仅 `forget` 清除）；`maintenance/restore.rs`：备份包先按原始 JSON 校验 `formatVersion`（`>1` 升级提示 / `<1` / 缺失分别报错）再解析结构，`basic_settings` 改用宽容解析；`maintenance/reset.rs`：代理恢复 warning 纳入 `UnsupportedVersion`，`all` 删除整个 `backups/`；`maintenance/diagnostics.rs`：`[应用数据]` 新增「数据版本」「迁移前备份」两行；`update/mod.rs` 补未知字段忽略 / 缺失默认回归断言。
  - 前端：`src/types/chain.ts` 新增 `UnsupportedChainView` 与 `ChainState.unsupportedChains`；`src/features/chains/ChainsPage.tsx` 概览卡片新增高版本链路警告块（`data-testid="chain-unsupported-warning"`，`role="status"`）。
- **验证**：真实端到端 **39 / 39 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-005/results.json` / `logs/e2e-round2.log`）：全新数据写标记 / 不备份 / 重启不重写；无标记 v5 数据升级备份 + 保留；旧 schema v2 → v5（备份 manifest、`r-proc` 迁入 `process_rules`、旧设置键保留）；三种降级保护（`dataVersion=2` / 损坏 JSON / 字段非法）零写入退出码 1；高版本链路跳过保留 + 链路页警告块 + 编辑其他链路后原行字节不变；`basic_settings` / `update_settings` 未知字段兼容与原文保留；高版本代理状态不可启停、可放弃接管且注册表不变；备份包 `formatVersion` 2 / 0 / 缺失 / v1 带未知字段恢复；迁移前备份保留 3 份、`reset all` 清空 `backups/` 保留标记、辅助模式不写标记不备份；诊断导出新增两行且脱敏。`pnpm check:version`（0.1.0）、`pnpm typecheck`、`pnpm build`、`cargo check --lib` 0 warning、`cargo test --lib` **384 passed / 0 failed**（基线 372 + 新增 12：`compat::tests` 8、`basic::service` 1、`database::chains` 1、`system::proxy` 1、`maintenance::restore` 1）、`pnpm tauri build` exit 0。
- **端到端发现并修复**：首轮 37 / 39，`F2` / `F3` 失败——`lib.rs` `InvalidMarker` 分支只打印内部原因，缺少「无法识别应用数据版本标记（…）…」上下文；合并 `NewerData | InvalidMarker` 分支统一使用 `StartupError` 的 `Display` 打印，重建安装包后二轮 39 / 39。
- **真实安装隔离保护**：本机存在用户自行安装的 `E:\LanBridge`（旧 0.1.0）；验收前备份 `E:\LanBridge` 整目录 + 注册表递归 JSON + 移出快捷方式，`e2e.mjs` 安装使用 `/S /D=...AppData\Local\LanBridge` 独立目录，不触碰 `E:\LanBridge`；收尾 `cleanup.mjs` 后由 `restore-real-install.ps1` 还原注册表与快捷方式并核对（`real-install-restore-report.json` `ok:true`）。`prep.mjs` 的 `clean.ok=false` 仅因真实安装预先存在。
- **清理与还原**：`cleanup-report.json` `ok:true`（`hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`）；真实 Roaming 15 / 15 文件 SHA-256 一致、Local 完整、系统代理 5 项回基线、无测试安装 / 注册表 / 进程 / 端口残留、用户 Clash 进程未受影响；首轮结束后 `restash.mjs` 再次暂存后二轮。
- **产物**（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换 P5-004 旧构建）：`LanBridge_0.1.0_x64-setup.exe` 22,900,422 B SHA-256 `e7c5882816069ba1a5e69d30865f976c3b424f37355c23476e83e78ec4cf81cf`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,280,000 B SHA-256 `5e09de23690a8dc7d28e8ac636a1dd9e5959c641d3e82fc4f356ab918057f5d0`。GitHub Release `v0.1.0` 未改动（仍为 P5-003 构建；README 下载表保留其校验值并注明）。
- **遗留**：I-039（高版本数据在旧版本的可用性边界）、I-040（`DATA_MIGRATIONS` 仅 `0001_base` 占位；迁移前备份无界面恢复入口；导入的 v1 备份包不执行数据迁移）；下一步 P5-006 安全审查。

## P5-004 · 2026-12-28 · 崩溃日志与稳定诊断

- **任务卡**：`.agent/tasks/P5-004-crash-diagnostics.md`
- **范围**：
  - 新增 `src-tauri/src/crash/mod.rs`：`<app_data>/logs/crash.log` JSON Lines（`CrashRecord`：`timestampMs/kind/source/appVersion/summary/location/detail`，camelCase）；512 KiB 轮转 `crash.log.1`（仅 1 份）、单条 ≤32 KiB、摘要 ≤400 / 位置 ≤240 / 详情 ≤3000 字符、读取上限 4 MiB；写入前 `sanitize_log_line`（去 ANSI + 凭据键值 / URL 凭据 / Bearer 脱敏）+ 截断，读取时 `normalize_record` 幂等脱敏；`read_report`（默认 50 / 上限 200、时间倒序、`truncated` / `invalidLines` / `readError`）；`clear_logs`（删除当前与备份 + 重置前端限流器）；`FrontendRateLimiter`（同 `kind|summary` 10 秒去重、会话 20 条上限、非法类型 / 空消息拒绝）；`install_panic_hook`（`PANIC_RECORDING` 重入保护、`WRITE_LOCK.try_lock()` 非阻塞、辅助模式不安装）；`set_runtime_base_dir`。
  - 记录来源：`rust_panic`；`startup_failure`（`Database::open` 失败 `location = "启动阶段：open_database"`、数据目录解析失败继承默认路径）；`core_unexpected_exit`（`mihomo/process.rs::finish_process` 非用户主动停止时写入，含「退出码：」与退出前最近核心日志；手动 `stop_mihomo` 不写）；前端 `frontend_error` / `frontend_rejection` / `frontend_render_error` / `frontend_bootstrap_error`。
  - 新增 `src-tauri/src/models/crash.rs`、`src-tauri/src/commands/crash.rs`（`get_crash_log_report` / `clear_crash_log` / `record_frontend_crash`，共 81 命令）；`lib.rs` 安装 panic hook、登记运行期数据目录、启动失败记录后以退出码 1 退出（不返回 `setup` Err，避免 Tauri setup panic 再记一条 `rust_panic`）；`maintenance/diagnostics.rs` 新增 `[崩溃与稳定性]` 段（第 10 段，路径 `%USERPROFILE%` 替换、计数、最近 10 条、详情单行 / 脱敏 / 截断 300 字）；`maintenance/reset.rs` `all` 删除 `logs/`（`config` 保留）。
  - 前端：`types/crash.ts`、`services/tauri.ts` 3 函数、`utils/crash.ts`、`utils/crash-reporter.ts`（全局 `error` / `unhandledrejection`、渲染 / 启动失败上报，前端去重 10 s + 会话 30 条，发送失败静默）、`hooks/use-crash-log.ts`、`components/ErrorBoundary.tsx`（`ErrorFallback` + 全局错误边界「界面渲染出现异常」）、`components/RouteErrorBoundary.tsx`（路由 `errorElement`「页面渲染出现异常」+ 上报 `frontend_render_error`）、`app/router.tsx`、`main.tsx`（全局监听安装、`#root` 缺失 / 渲染抛错 → 上报 `bootstrap_error` 并在 `body` / 容器渲染静态回退页，不重抛）、`features/logs/CrashLogSection.tsx`（日志页「崩溃与稳定性」区块：条目 / 类型与来源徽章 / 版本 / 位置 / 可展开详情、空态、刷新、清空二次确认 8 秒自动收起、统计与限额说明）、`LogsPage.tsx`、`nav-items.ts`、`SettingsPage.tsx`、`DataMaintenanceSection.tsx`、`README.md`。
- **验证**：真实端到端 **24 / 24 通过、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-004/results.json` / `logs/e2e.log`）：真实未捕获错误 / 未处理拒绝 / 页面渲染异常（路由错误边界）/ `#root` 缺失启动失败（静态回退页且仅 1 条记录）、IPC 校验与脱敏 / 截断、前端会话上限与清空重置、强杀核心记 `core_unexpected_exit` 而 `stop_mihomo` 不记、诊断导出 `[崩溃与稳定性]`、日志页展示 / 展开 / 刷新 / 清空二次确认、`config` 重置保留 / `all` 重置清空、辅助模式不写日志、损坏数据库启动失败仅记 `startup_failure` 且重启后保留。`pnpm check:version`（0.1.0）、`pnpm typecheck`、`pnpm build` 通过；`cargo check --lib` 0 warning；`cargo test --lib` **372 passed / 0 failed**（基线 363 + 新增 9：`crash::tests`）。
- **端到端发现并修复**：`main.tsx` `#root` 缺失时重复抛出导致一次启动失败记两条且无回退页；`lib.rs` 数据库打开失败返回 `setup` Err 触发 panic 多记一条 `rust_panic`（改为记录后退出码 1）。修复后重建安装包并重跑通过。
- **清理与还原**：`cleanup-report.json` `ok:true`（`hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`）；真实 Roaming 16 / 16 文件 SHA-256 一致、Local 完整、系统代理 5 项回基线、无安装 / 注册表 / 进程 / 端口残留、用户 Clash 进程未受影响。
- **产物**（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换 P5-003 旧构建）：`LanBridge_0.1.0_x64-setup.exe` 22,874,925 B SHA-256 `9f9a8e2d10b5b1c38e892ce246db692f73cfe2ffc67376c1615e450a8be3c261`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,251,328 B SHA-256 `e162a8d24d9af200b00fe4070bae9f606fa2725a002cb8036a05f96f4b03ef63`。GitHub Release `v0.1.0` 未改动（仍为 P5-003 构建；README 下载表保留其校验值并注明后续版本发布）。
- **遗留**：I-011 保留（应用操作日志未实现）；崩溃日志覆盖边界（无原生崩溃 Dump / 辅助模式不写 / 前端限流丢弃不落盘 / 崩溃区块不自动轮询）；下一步 P5-005 配置迁移与升级兼容。

## 公开发布 v0.1.0 · 2026-12-28 · 仓库公开、MIT 许可、README 与发布脚本、GitHub Release

- **范围**：仓库 `1005349377/LanBridge` 由 private 转 public；新增 `LICENSE`（MIT，Copyright 2026 LanBridge Contributors），`package.json` / `src-tauri/Cargo.toml` 加 `license = "MIT"`；README 重写为面向用户 + 开发者（下载与安装 / 0.1.0 哈希 / SmartScreen 提示 / 快速上手 / 页面说明 / 自动更新 / 已知限制 / 数据与隐私 / 开发与发布 / 目录结构 / 许可与第三方 / 免责声明）；`release-notes/v0.1.0.md`；`scripts/publish-release.mjs`（版本校验、安装包与清单签名、key id 校验、`latest.json` / `latest.json.sig`、GitHub Release 创建与资产上传、线上链路下载校验、`--replace` / `--core` / `--proxy` / `--extra-asset`）；`.gitignore` 增加 `dist-release/`。
- **验证**：发布前用应用真实代码（临时单测，已还原）校验生成的 `latest.json` 签名、安装包签名与清单解析通过；`publish-release.mjs --publish` 创建 Release `v0.1.0`（4 资产 `uploaded`），自动校验 `releases/latest/download/latest.json(.sig)` 与本地字节一致、安装包完整下载 SHA-256 与大小一致；匿名 API / 网页 / 下载 200 校验通过；0.1.0 安装版经 Windows 系统代理与默认 GitHub 端点真实检查更新 **7/7 通过、0 控制台错误、4,541 ms**（应用 up_to_date「当前已是最新版本（v0.1.0）」、核心「更新源未提供核心更新信息」、设置页展示正常、无横向溢出）；`cleanup.mjs` `CLEANUP OK hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true` 还原真实数据。
- **产物**：`https://github.com/1005349377/LanBridge/releases/tag/v0.1.0`：`LanBridge_0.1.0_x64-setup.exe` 22,866,767 B `3ee8cbbb5b05056e45b952fb27d0c62eb4a3a9e67015f016bef637853ddb19b4`、`LanBridge_0.1.0_x64_zh-CN.msi` 33,222,656 B `eb1e5383a269c17ce6d1f564353badd7ddef36b03a0a4cd1062c3322f739220f`、`latest.json` 1,001 B、`latest.json.sig` 396 B。
- **决策 / 问题**：D-048；新增 I-037（默认更新源位于 GitHub，检查更新依赖系统代理，网络受限时可能失败，低）。下一步 P5-004 崩溃日志与稳定诊断。

## P5-003 · 2026-12-28 · 自动更新（应用 + 核心）与完整性校验

- **任务卡**：`.agent/tasks/P5-003-auto-update.md`
- **范围**：
  - 新增 `src-tauri/src/update/{mod.rs,manifest.rs,verify.rs,core_update.rs}`：Minisign 验签（公钥 `src-tauri/keys/updater.pubkey` 入库，私钥离线不入库）；签名清单 `latest.json` + 同址 `.sig`（仅 HTTPS、回环允许 HTTP 且 `no_proxy`，`{version, notes?, pubDate?, platforms: {"windows-x86_64": {url, signature, sha256?, size?}}, core?: {version, notes?, urls[], sha256, size?}}`）；设置持久化 `update_settings`（`endpoint` 默认 GitHub Releases `latest.json`、`autoCheck` 默认 false，启动延迟约 6 s 自动检查）；`check_updates`（验签 / 解析 / 比较，失败时核心阶段置 Error）；`download_app_update`（`updates\app\*.part` → rename、进度事件 `update://state`、上限 1 GiB、大小 + SHA-256 + 签名校验、失败清理暂存、同文件幂等）；`install_app_update`（再次校验后 `spawn <file> /S /UPDATE /R`、等待退出码、成功延时退出、非 0 → Error）；`download_core_update`（`core.urls` 镜像回退并汇总逐镜像原因、大小 + SHA-256 + `probe_binary_version`、替换前清 TUN / 恢复代理 / 停核心、`.p5-003.new` / `.p5-003.bak` 原子替换、`core_state.json {version, sha256, appVersion}`、重检不通过则回滚并清 override、成功重启核心）；启动清理遗留 `updates/`（`cleanup_stale_staging`）。
  - `mihomo/binary.rs`：核心 override（`core_state.json`）仅当 `appVersion == CARGO_PKG_VERSION` 生效；哈希不符时 `inspect_core_resolved` 早退为 `checksum_mismatch`（`checksumOk=false`、`available=false`、`version=null`、不执行该文件）；`probe_binary_version`；新增 2 项单测。
  - `models/update.rs`、`commands/update.rs`（6 命令，共 78 命令）、`core/paths.rs`、`AppError::Update`（「更新错误：…」）、`lib.rs`（设置加载、启动清理、`UpdateManager`、自动检查、命令注册）、`src-tauri/keys/updater.pubkey`、`src-tauri/tests/fixtures/update/*`、`.gitignore`（忽略 `src-tauri/keys/*.key`、`*.key.sig`）。
  - 前端：`types/update.ts`、`services/tauri.ts`（6 函数）、`hooks/use-update.ts`、`features/settings/AppUpdateSection.tsx`（更新源 / 自动检查、应用更新卡片、核心更新卡片、进度、错误提示、守卫按钮）、`SettingsPage.tsx`、`TopBar.tsx`（更新入口与提示点）。
  - 决策 D-047；问题 I-006 关闭，新增 I-036。
- **验证**：真实端到端 **49 / 49 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-003/results.json`、`logs/e2e.log`）：签名清单拒绝（错密钥 / 篡改签名 / 畸形 JSON / 缺平台 / 无核心）、应用更新（SHA / 签名 / 大小不符、进度、幂等、下载后篡改 / 删除被拒）、真实 NSIS 升级 0.1.0 → 0.1.1（代理恢复、配置与 DB 保留、新版本清理暂存）、核心镜像回退（404 / 坏哈希 / 截断）、版本探测不符放弃、正常核心更新落盘 + override + 核心重启、跨重启持久、`appVersion` 变更后 `checksum_mismatch` 不执行、自动检查。`pnpm check:version`（0.1.0）、`pnpm typecheck`、`pnpm build` 通过；`cargo check --lib` 0 warning；`cargo test --lib` **363 passed / 0 failed**（基线 342 + 新增 21）。
- **清理与还原**：`cleanup-report.json` `ok:true`；真实 Roaming 16 / 16 文件 SHA-256 与清单一致、Local 完整、备份副本完整；系统代理 5 项回基线、Run / StartupApproved / 卸载项 / `Software\LanBridge` / 快捷方式 / 安装目录无残留；无 `lanbridge` / `mihomo` 进程与测试端口占用；用户 Clash 进程未受影响。
- **产物**（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换 P5-002 旧构建）：`LanBridge_0.1.0_x64-setup.exe` 22,866,767 B SHA-256 `3ee8cbbb5b05056e45b952fb27d0c62eb4a3a9e67015f016bef637853ddb19b4`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,222,656 B SHA-256 `eb1e5383a269c17ce6d1f564353badd7ddef36b03a0a4cd1062c3322f739220f`；0.1.1 测试包仅留验收目录 `p5-003/pkgs/011/`。
- **遗留**：I-036（核心在线更新 override 绑定应用版本，应用升级后需再次执行核心更新或随包收录该核心）；无 Authenticode 代码签名（承 P5-001 边界，P5-006 审查）；下一步 P5-004 崩溃日志与稳定诊断。

## P5-002 · 2026-12-28 · 安装 / 升级 / 卸载生命周期

- **任务卡**：`.agent/tasks/P5-002-install-lifecycle.md`
- **范围**：
  - 新增 `src-tauri/src/system/installer.rs`：无界面辅助模式 `lanbridge.exe --installer-cleanup [--purge-autostart] [--log-file <path>]`（触发命名事件 `Local\LanBridge.ShutdownRequest` → 等待其它 `lanbridge.exe` ≤10 s 与 `<自身目录>\mihomo.exe` ≤4 s，超时强杀兜底 → `startup_recovery()` 仅按 `system_proxy_state.json` 还原仍等于接管值的代理 + `clear_tun_on_exit` → 可选 `autostart::purge_entry` 删除 Run / StartupApproved 并回读 → 逐行日志、退出码 0/1）；`lib.rs` 在创建 Tauri 前处理该参数并在 `setup` 注册 `spawn_shutdown_listener`（收到事件后 `app.exit(0)` 走正常退出）。
  - `system/autostart.rs`：`AutostartBackend::delete_approved_state`、`purge_entry`（Run + StartupApproved 删除并回读校验）；`registry_impl::delete_binary_value` 转正式实现。
  - 新增 `src-tauri/nsis/installer-hooks.nsh` 并在 `tauri.conf.json` 配置 `bundle.windows.nsis.installerHooks`：`NSIS_HOOK_PREINSTALL`（停止实例 + 恢复代理，保留开机启动）；`NSIS_HOOK_PREUNINSTALL`（停止实例 + 恢复代理 + 清理 Run / StartupApproved 及空键 + 原生 `DeleteRegValue` 兜底）；`NSIS_HOOK_POSTUNINSTALL`（非更新卸载清理 `HKCU\Software\LanBridge\LanBridge` 与空键）；卸载默认保留 AppData，`/DELETEAPPDATA` 删除。
  - 修复 `mihomo/binary.rs::resolve_binary_path` 优先级缺陷：改为「当前可执行文件同目录 `mihomo.exe` → 同目录 triple 名 → 源码目录」，并新增 2 项单测（原实现使构建机上安装版加载源码目录核心、核心进程名与安装目录不一致）。
  - 决策 D-046；问题 I-035（MSI 卸载边界）。
- **验证**：真实安装端到端 **28 / 28 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-002/e2e-run2.log` / `results.json`）：NSIS 全新静默安装、启动（真实安装目录 exe + CDP）、写入配置 / 开机启动 / 系统代理、运行中静默升级 0.1.0 → 0.1.1（代理恢复基线、配置与开机启动保留）、辅助模式幂等、静默降级被拒、运行中静默卸载（恢复代理、清理安装产物 / 快捷方式 / 卸载项 / 软件键 / Run / StartupApproved 空键、数据保留）、重装复用数据、`/S /DELETEAPPDATA` 删除两处 AppData；MSI perMachine 安装 / 运行 / 正常退出 / 卸载实测（快捷方式为公共桌面 / 公共开始菜单）。`pnpm check:version`（0.1.0）、`pnpm typecheck`、`pnpm build` 通过；`cargo check --lib` 0 warning；`cargo test --lib` **342 passed / 0 failed**（基线 333 + 新增 9）。
- **清理与还原**：`cleanup-report.json` `ok:true`；真实 Roaming 16/16 文件 SHA-256 与清单一致、Local `EBWebView` 完整、备份副本完整、系统代理 5 项回到 10:12 基线、无残留进程 / 端口 / 注册表项 / 快捷方式 / 安装目录、用户 Clash 进程未受影响（备注：Roaming 暂存目录收尾期间缺失，由 prep 校验过的备份副本还原）。
- **产物**（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换）：`LanBridge_0.1.0_x64-setup.exe` 22,774,917 B SHA-256 `111df53b5e26d03bf4a409773f5be533b30d28e45024ca3213cf001b1a4e1856`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,095,680 B SHA-256 `1fc9cac1aeff2d3324fbf352d3fa56fb84dcf31faedc62e19fb2cb91aa887875`；0.1.1 测试包仅留验收目录 `pkgs/011/`。
- **遗留**：I-035（MSI 模板无钩子：卸载残留 `Run\LanBridge` / `StartupApproved\Run\LanBridge`，无删除应用数据选项；NSIS 已完整处理）；下一步 P5-003 自动更新（应用 + 核心）与完整性校验（含 I-006）。

## P5-001 · 2026-12-27 · 品牌图标、版本信息与安装包基础配置

- **任务卡**：`.agent/tasks/P5-001-icon-version-bundle.md`
- **范围**：
  - 新增 `assets/brand/app-icon.svg`（1024×1024 品牌图标：蓝色渐变圆角方底 + 白色拱桥 / 吊杆 / 桥面 / 桥墩 / 水面），`pnpm tauri icon` 重新生成 `src-tauri/icons/` 全量桌面图标（32 / 64 / 128 / 128@2x、`icon.ico` 6 尺寸、`icon.icns`、`icon.png`、`Square*Logo`、`StoreLogo`；移除 `android/`、`ios/`）。
  - 新增 `scripts/check-version.mjs` 与 `package.json` 的 `check:version` 脚本（三处版本 semver + 一致性校验）。
  - `src-tauri/tauri.conf.json`：`bundle` 增加 `publisher / copyright / category / shortDescription / longDescription`；`windows.allowDowngrades=false`、`webviewInstallMode=downloadBootstrapper(silent)`；`nsis`：`currentUser`、`[SimpChinese, English]`、`displayLanguageSelector=false`、`installerIcon` / `uninstallerIcon=icons/icon.ico`、`startMenuFolder=LanBridge`；`wix.language=zh-CN`。
  - 阶段标签切换 P5：`models/app_info.rs::AppInfo.phase = "P5 · 发布与稳定性"`、`Sidebar.tsx` 兜底常量、`lib.rs` 文档；决策记录 D-045。
- **验证**：`pnpm check:version` 通过（一致 exit 0、人为不一致 exit 1）；`pnpm typecheck` / `pnpm build` exit 0；`cargo check --lib` 0 warning；`cargo test --lib` **333 passed / 0 failed**（首轮 `profiles::remote::enforces_size_limit_after_decompression` 偶发失败 I-019，单独与全量复跑通过）；`pnpm tauri build` exit 0（release 4m08s、总计 5m28s）：`lanbridge.exe` 版本资源 ProductName / CompanyName `LanBridge`、LegalCopyright `Copyright © 2026 LanBridge`、FileVersion / ProductVersion `0.1.0`；生成的 `installer.nsi` 核验 `INSTALLMODE currentUser`、`RequestExecutionLevel user`、`MUI_LANGUAGE SimpChinese/English`、`MUI_ICON`/`MUI_UNICON` 指向新 `icon.ico`、`STARTMENUFOLDER LanBridge`；`main.wxs` 核验 `Manufacturer=LanBridge`、`Version=0.1.0`、`ProductIcon` 为新 `icon.ico`。
- **产物**：`E:/WorkBuddy/2026-12-22-16-51-19/package/LanBridge_0.1.0_x64-setup.exe`（22,770,154 B，SHA-256 `f1ea25e290bb375100e17d40e9cb3986b5645c89f9666d09d0b855450e7546ac`）、`LanBridge_0.1.0_x64_zh-CN.msi`（33,091,584 B，SHA-256 `7d2ce16738950c309c723387b52a34542fc78ddd4f837a8dd5625f45b719671d`）；旧 `_en-US.msi` 与旧 setup 已替换；日志 `E:/WorkBuddy/2026-12-22-16-51-19/p5-001/`。
- **遗留**：无阻断项；安装 / 升级 / 卸载生命周期与代理 / 开机启动清理留给 P5-002；代码签名与自动更新留给 P5-003；下一步 P5-002 安装 / 升级 / 卸载生命周期。

## P4-ACCEPT · 2026-12-27 · P4 整体验收

- **任务卡**：`.agent/tasks/P4-acceptance.md`
- **结论**：通过。P4-001 ~ P4-005 任务卡与实际结果、`.agent` 文档一致；无业务代码缺陷与变更；P4 全链路在干净隔离数据目录中真实跑通，真实用户数据原样恢复。
- **自动化基线**：`pnpm typecheck` exit 0；`pnpm build` exit 0（仅 chunk 提示）；`cargo check --lib` 0 warning；`cargo test --lib` **333 passed / 0 failed**（21.03 s；I-019 本轮未复现）。
- **端到端**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-accept-e2e/`，`results.json`、`e2e-run7.log`、截图 `01` ~ `12`）：干净数据目录 + 真实 Mihomo v1.19.35（普通核心 + 临时诊断核心）+ 真实 SQLite + 本地订阅 / 源站 / 4 个代理节点桩 / 2 个 UDP DNS 上游，**25 / 25 通过、0 控制台错误**（7 轮脚本迭代，均为脚本断言 / 桩问题，产品代码未改）。覆盖 A 基线与初始态（A1–A3）→ B 订阅启用 / 链路生效 / 真实逐跳转发（`hop1 → hop2 → exit → origin`、spare 零命中）/ 链路诊断通过且无副作用 / 出口 IP 卡片随节点切换 `.11` / `.13`（B1–B6）→ C 临时诊断核心 / 运行中核心策略命中 `+.policy.test → 127.0.0.1:15385`（仅 stubB）/ `fake-ip-filter` 不接管（C1–C4）→ D 连接监控 4 行（2 用户连接 + 2 条核心原生 `Inner`）/ 搜索 / 行内二次确认关闭直连（剩 3 行）/ 关闭经链回到空态 + schema 5 无连接表（D1–D5）→ E 流量采样就绪 / 限速下载 2 MB（峰值 360448 B/s）/ 界面实时刷新 / 结束后回落 0 且今日 2106376 与 SQLite 日行逐字节一致 / 停止核心保留今日（E1–E5）→ F 未接管系统代理与 Run、Z 0 控制台错误。
- **清理与恢复**：`cleanup.mjs` 移除测试 AppData 并恢复真实暂存目录，16 / 16 文件 SHA-256 一致（`diffs=[]`、`backupIntact=true`、`cleanup-report.json`）；系统代理 5 键 / Run / `StartupApproved\Run` 与基线一致；无 `lanbridge` / `launch_debug` / `mihomo` 残留进程与测试端口占用（用户 `clash-verge` / `verge-mihomo` 未触碰）；临时启动器 `src-tauri/examples/` 与 `target/debug/examples/` 已删除；Vite 与桩服务已停止。
- **遗留**：I-034（连接页展示链内部 `Inner` 连接，验收观察，低）；其余边界见 I-029 ~ I-033。下一步 P5 发布与稳定性（未开始，待用户确认）。

## P4-005 · 2026-12-27 · 流量统计

- **任务卡**：`.agent/tasks/P4-005-traffic-stats.md`
- **范围**：
  - 真实 Mihomo `/traffic` 前置实验（v1.19.35，`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-experiment/`）：Bearer 鉴权、chunked 每秒一行 `{"up","down","upTotal","downTotal"}`、空闲仍推 0、多流并发、核心退出流断开。
  - 后端：迁移 `0005_traffic_stats.sql`（schema 4 → 5，`traffic_stats` 仅分钟 / 日聚合字节 + 唯一索引）；`database/traffic.rs`（`add_traffic` 单事务两行 UPSERT、`day_totals`、`minute_rows_since`、`prune_minute_rows`）；`database/restore.rs::clear_data_for_reset(include_traffic)`（`config` 保留 / `all` 清空）；`models/traffic.rs`；`mihomo/controller.rs` `stream_http` + `open_traffic_stream()`；`traffic/service.rs`（`TrafficManager`、`parse_traffic_tick`、本地自然日 `local_day_start_ms`、`apply_tick`、`get_state`、`mark_*` / `reset_runtime`、`spawn_sampler` 500 ms 轮询 / 24 h 过期分钟清理 / 3 s 空闲超时 / 断流重连）；`commands/traffic.rs::get_traffic_state` + `lib.rs` 接入（命令 71 → 72）；`reset_app_data("all")` 后 `reset_runtime`。
  - 前端：`types/traffic.ts`、`services/tauri.ts::getTrafficState`、`hooks/use-traffic.ts`（1 s 轮询）、`utils/format.ts`（`formatTrafficBytes` / `formatByteRate`）、`TopBar.tsx` 顶栏流量指示（就绪显示 ↑/↓ 速率、未运行「流量未采样」、悬停含本次核心 / 今日累计）、`features/dashboard/TrafficCard.tsx`（状态、消息、实时速率、本次核心累计、今日累计、最近 30 分钟上下行双柱、刷新、骨架 / 错误）+ `DashboardPage.tsx` 接入与文案更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **333 passed / 0 failed**（新增 7 项：`database::traffic` 2、`traffic::service` 5；并行 / 单线程全量期间既有回环桩偶发失败，单独复跑均通过，I-019）；`pnpm typecheck` / `pnpm build` 通过；桌面端 CDP + 真实 Mihomo v1.19.35 + 本地 HTTP 源站 `127.0.0.1:19210` 端到端 **22 / 22 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-e2e/`，`results.json`、`e2e.out`、`server.log`、截图 01–08）：未运行初始态 → 导入启用 → 预置 25 h 前分钟行 / 昨日日行 → 启动核心流连通并清理过期分钟行（保留日行）→ 空闲 0 tick 与采样时间推进 → 限速下载 3 MB（采样峰值 409600 B/s、顶栏 / 卡片 / 分钟柱实时非零、结束回落 0、今日 / 会话 / SQLite 日行与分钟行一致）→ 限速上传 2 MB（峰值上行 524288 B/s、源站收 2097152 字节、今日上行一致）→ 停止核心保留今日与历史、会话 / 速率清零 → 重启会话重新开始、今日继续累加（再下 1 MB：会话 1.00 MB / 今日 4.00 MB）→ `reset_app_data("config")` 保留流量 → `reset_app_data("all")` 清空并显示「最近 30 分钟暂无流量记录」。
- **清理与恢复**：真实用户 AppData 16 / 16 逐文件 SHA-256 还原一致；系统代理与 `original-proxy.json` 一致、Run 无 `LanBridge`、`StartupApproved\Run` 无 `LanBridge`；无残留进程，1420 / 9222 / 7890 / 7891 / 7893 / 9090 / 19210 空闲；临时启动器已删除。
- **遗留**：I-033（秒级快照增量、3 s 空闲超时重连、本地自然日、分钟 24 h / 日桶长期保留、仅聚合字节等已知边界）；下一步 P4 整体验收（P4-ACCEPT）。

## FIX-001 · 2026-12-27 · 修复 I-027 / I-025 / I-023

- **任务卡**：`.agent/tasks/FIX-001-stale-labels-diagnostics-autostart.md`
- **修改**：
  - I-027：`models/app_info.rs` 阶段改为 `P4 · 特色功能`；`components/layout/Sidebar.tsx` 改为 `useAppInfo()` 驱动（兜底常量同值），展开显示「阶段 P4 · 特色功能」（`sidebar-phase-label`）、折叠显示 `P4`、悬停 title 为完整阶段。
  - I-025：`maintenance/diagnostics.rs` 新增 `single_line_log_message`（`\r\n` → 单空格、`\r` / `\n` / `\t` → 空格），`[最近核心日志]` 每条渲染前折叠；新增单测。
  - I-023：`models/basic.rs::AutostartStatus` 新增 `startupApprovedDisabled`；`system/autostart.rs` 读取 `HKCU\...\Explorer\StartupApproved\Run` 同名 12 字节 `REG_BINARY`（首字节奇数 = 禁用）、`AutostartBackend` 新增默认实现 `read_approved_state` / `write_approved_state`、`WindowsRunBackend` 真实 `REG_BINARY` 读写、`set_enabled(true)` 发现被禁用时写回 `[0x02,0,…]` 并回读校验（失败返回可读错误）；`basic/service.rs::get_state` 追加提示；`maintenance/diagnostics.rs` 开机启动行新增「已被启动应用禁用=」；`types/basic.ts`、`BasicSettingsSection.tsx` 新增警告块 `autostart-startup-approved-warning`、「重新启用开机启动」按钮 `autostart-reenable` 与徽标 / 摘要「已被启动应用禁用」。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **326 passed / 0 failed**（新增 6 项；全量中 `mihomo::proxies` 2 项既有回环桩偶发失败一次，复跑通过，I-019）；`pnpm typecheck` / `pnpm build` 通过；桌面端真实 CDP 端到端 **13 / 13 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/fix-001-e2e/`，`results.json`、截图 01–03）：阶段标签展开 / 折叠、诊断导出启动行与日志占位、启用 → 模拟任务管理器禁用（12 字节 `[3,0,…]`）→ 状态 / 提示 / 诊断导出 / 设置页警告与按钮 → 点击重新启用写回 `[2,0,…]` → 关闭并清理恢复基线。
- **清理与恢复**：真实用户 AppData 16 / 16 哈希还原（ALL_MATCH），Run 10 项 / `StartupApproved\Run` 0 值 / 系统代理 `127.0.0.1:7897` 核对一致；无残留进程，1420 / 9222 空闲，临时启动器已删除。
- **遗留**：I-023 / I-025 / I-027 已关闭；下一步仍为 P4-005 流量统计。

## P4-004 · 2026-12-27 · 连接监控

- **任务卡**：`.agent/tasks/P4-004-connections.md`
- **前置实验**：真实 Mihomo v1.19.35 + 本地持有连接 TCP 服务 + 本地上游 HTTP 代理桩（`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-experiment/`）：`/connections` 需 Bearer（无鉴权 401）；默认 `find-process-mode` 下 `process` / `processPath` 为空，`find-process-mode: always` 返回 `curl.exe` + `C:\Windows\System32\curl.exe`；`chains` 顺序 `["TEST-NODE","PROXY"]`（末端节点在前、策略组在后），直连 `["DIRECT"]`；`start` 为 7 位小数 + 时区偏移 RFC3339；`uploadTotal` / `downloadTotal` 为自启动累计且关闭连接后不减少；`DELETE /connections/{id}` 对存在 / 不存在 / 非法 / 超长 id 均 204，关闭后连接立即消失、客户端连接被断开。
- **后端**：`models/connections.rs`（`ConnectionView`、`ConnectionsState`，camelCase）；`mihomo/controller.rs` 新增 `ConnectionEntry` / `ConnectionsSnapshot` / `get_connections()`（`GET /connections`，白名单反序列化，端口兼容字符串 / 数字，`connections: null` → 空列表，响应体上限 4 MiB）/ `close_connection(id)`（`DELETE /connections/{id}`，路径段编码，2xx 成功 / 401·403 `Unauthorized` / 其余 `HttpStatus`），`read_limited_body(response, limit)` 参数化；`mihomo/proxies.rs::resolve_client` 提升 `pub(crate)`；`connections/{mod,service}.rs`：`get_connections_state`（未运行不请求 → `running=false, ready=false`；`ConnectionView` 投影：`sanitize_log_line` + `truncate_chars`、单行化、`network` 小写、端口非法为 0、`chains` 取前 8 项并过滤空串、`start` 经 `parse_rfc3339_ms`（小数秒、`Z` / `±HH:MM`、闰年）解析、最多 2000 条并在 `message` 说明截断；失败复查进程状态）、`close_connection`（id trim 后非空、≤128 字符、无空白 / 控制字符；核心未运行报错；映射 `AppError::Connection`）；`core/error.rs` 新增 `Connection`（「连接错误：…」）；`commands/connections.rs` 2 命令注册于 `lib.rs`（命令 69 → **71**）。
- **前端**：`types/connections.ts`；`services/tauri.ts` `getConnectionsState` / `closeConnection`；`hooks/use-connections.ts`（`["connections","state"]`，2 s 轮询、`staleTime: 0`、`retry: false`；`useCloseConnection` `onSettled` invalidate）；`features/connections/ConnectionsPage.tsx` 重写占位页（概览 5 格、未运行 / 未就绪不可用卡片、截断提示、无连接空态、关键词 / 网络类型 / 命中策略筛选与匹配计数、表格行（目标 / 地址 / 网络 / 类型 / 嗅探域名 / 来源 / 进程或「核心未提供」/ 规则 / 策略 / 反转链路 / 上下行 / 开始时间 / 持续时长 / 状态 / 关闭）、行内二次确认、提示条、无匹配空态与清空筛选、加载 / 错误态）；`nav-items.ts` 更新。
- **测试**：`cargo check --lib` 0 warning；`cargo test --lib` **320 passed / 0 failed**（新增 7 项：`connections::service` 5、`mihomo::controller` 2；全量期间既有 `profiles::service` 回环桩偶发失败一次，单独复跑通过后全量通过，I-019）；`pnpm typecheck` / `pnpm build` 通过。
- **桌面端端到端**（桌面会话 + 临时调试启动器 + CDP + 真实 Mihomo v1.19.35 + 本地持有连接服务 `127.0.0.1:19200/19201` + 本地上游 HTTP 代理桩 `127.0.0.1:19202`；`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-e2e/`：`stubs.mjs`、`e2e.mjs`、`results.json`、`e2e.log`、`stubs.log`、`vite.log`、`original-proxy.json`、`original-run.json`、`backup-manifest.json`、截图 `01`–`08`）：**22 / 22 通过、0 控制台错误**。覆盖：空基线 → 未运行不可用态 → 导入启用（`find-process-mode: always`，真实 `mihomo -t`）→ 启动核心空态；3 条真实长连接（2 条直连 + 1 条经 `E2E-NODE` 上游代理）在轮询周期内出现且字段完整（规则 `DstPort, 19200` / `19201`、策略 `DIRECT`（2）与 `PROXY → E2E-NODE`（1）、进程 `curl.exe` + 真实路径、上下行、开始时间与时长）；2 秒自动轮询推进与累计流量；关键词 `19201` / `E2E-NODE` / `curl.exe` / 无结果空态 + 清空；UDP / TCP 与 PROXY / DIRECT 策略筛选与匹配计数；行内二次确认与取消零副作用；确认关闭 DIRECT 后连接断开（curl 退出码 18）且列表 / 计数同步、累计不减少；IPC 关闭不存在 id 成功且不误关；空 / 含空白 id 返回可读「连接错误」；关闭 PROXY 连接后上游代理桩记录 `stubProxy closed`；关闭最后一条回到空态；全程 SQLite（db / wal / shm）哈希与 `config.yaml` 哈希不变、表清单无连接表；核心 PID 不变、系统代理与原始快照一致、无 `system_proxy_state.json`；停止核心自动回到未运行态、端口释放；0 控制台错误。首轮 20/22 为脚本断言问题（被断开连接的 curl 以非 0 退出而非 502），修正断言后 22/22。
- **已知边界**（I-032）：核心对不存在 id 的关闭请求也返回 204 视为成功；持续时长基于最近一次 2 s 轮询快照；`chains` 最多 8 项、连接最多 2000 条（截断时说明）；进程信息依赖核心 `find-process-mode`（默认可能显示「核心未提供」）；UDP 连接未建立端到端样本。
- **清理与恢复**：真实用户 AppData 测试前备份、结束后从 `backup-user-data` 原样恢复并逐文件 SHA-256 比对 **16 / 16 一致**，备份副本与临时启动器 `src-tauri/examples/`、`target/debug/examples/` 已删除；系统代理 5 键与 `original-proxy.json` 一致、Run 10 项与 `original-run.json` 一致；无 `lanbridge` / 测试 `mihomo` 进程，测试端口空闲（用户 `verge-mihomo.exe` 未触碰）。
- **下一步**：P4-005 流量统计（开工前细化任务卡）。

---

## P4-003 · 2026-12-27 · DNS 诊断

- **任务卡**：`.agent/tasks/P4-003-dns-diagnosis.md`
- **前置实验**：真实 Mihomo v1.19.35 + 本地 UDP DNS 桩（`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-experiment/`）验证 `/dns/query` 返回 `Status` 与 `Answer[]{name,type,TTL,data}`、不走 Fake-IP、遵循 `nameserver-policy`（精确 / `+.` / `*.` 语义）；核心 DNS 监听（`dns.listen` UDP）在 fake-ip 模式返回 `198.18.x.x`，命中 `fake-ip-filter` 返回真实地址，AAAA 返回空答案。
- **后端**：`models/dns.rs` 诊断模型（`DnsDiagSource` / `DnsAnswerRecord` / `DnsPolicyHit` / `DnsFakeIpInfo` / `DnsDiagnosisContext` / `DnsDiagnosisReport`，camelCase）；`models/mihomo.rs` `DnsQueryRecord` / `DnsQueryReply`；`mihomo/controller.rs` 抽出 `fetch_dns_json`，新增 `query_dns_records` / `parse_dns_reply`（`query_dns` 兼容）；`dns/validate.rs::normalize_diagnosis_input`（纯域名规范化与 A / AAAA / CNAME / TXT / MX / NS 白名单）；`dns/diagnose.rs`：`DnsDiagnosisStore`、`parse_effective_dns`、域名模式匹配 / 具体度选择（`pattern_matches` / `match_policy`）、Fake-IP 静态判定与说明、DNS UDP 查询 / 响应解析（压缩指针、环检测、截断安全）与回环监听实测（2 s）、临时诊断核心（独立 `<app_data>/mihomo/diag/dns-<uuid>/`、随机回环 TCP / UDP 端口与 Secret、复制并改写 `dns` 段（`enable: true`、`listen` 替换）、`geodata::ensure_installed`、隐藏窗口真实 `mihomo.exe`、`/version` 6 s 就绪、`Drop` 停进程并删目录）、`diagnose_dns` 入口；核心运行中 `config.yaml` 在启动后被改写时，从启动后最早一份 `mihomo/backups/config-<ms>.yaml` 恢复运行中核心实际加载的配置做命中策略 / Fake-IP 静态判定（`restartRequired=true` + `note` 说明），避免与 `/dns/query` 真实应答不一致；`commands/dns.rs` async `diagnose_dns` + `DnsDiagnosisStore` 注册（命令 68 → **69**）；`maintenance/diagnostics.rs` 诊断导出在 `[DNS 摘要]` 后新增 `[DNS 诊断]` 区块（最近一次诊断或未执行；不输出策略服务器列表 / DNS 服务器地址 / Secret）。
- **前端**：`types/dns.ts` 诊断类型；`services/tauri.ts::diagnoseDns`；`hooks/use-dns.ts::useDiagnoseDns`；新增 `features/settings/DnsDiagnosisSection.tsx`（概览：来源 / 模式 / 监听 / Fake-IP 网段 / 策略条数 / 核心状态 / 需重启警示；域名 + 记录类型表单；结果：徽标、摘要、状态码、核心查询耗时、执行方式、配置快照、答案列表、命中策略与说明、Fake-IP 判定与实测、失败原因；DNS 状态签名变化时清空旧结果并提示 `dns-diag-stale`；全部约定 `dns-diag-*` testid）；`SettingsPage.tsx` 接入并更新描述 / 徽标。
- **测试**：`cargo check --lib` 0 warning；`cargo test --lib` **313 passed / 0 failed**（新增 17 项：`models::dns` 1、`mihomo::controller` 2、`dns::validate` 2、`dns::diagnose` 12）；`pnpm typecheck` / `pnpm build` 通过。
- **桌面端端到端**（桌面会话 + 临时调试启动器 + CDP + 真实 Mihomo v1.19.35 + 本地订阅桩 + 两个本地 UDP DNS 上游 stubA 15353 / stubB 15354；`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-e2e/`：`stubs.mjs`、`e2e.mjs`、`results.json`、`e2e.out`、`diagnostics-export.txt`、`stubs.log`、截图 `01-ui-temp-core-success.png` ~ `10-ui-dns-disabled.png`）：**25 / 25 通过、0 控制台错误**。覆盖：主核心未运行 → 独立临时诊断核心（答案 A 10.0.0.1 TTL 30、`NOERROR（0）`、耗时、Fake-IP 实测 `198.18.*` 落在网段、无残留进程 / 端口 / 目录、`config.yaml` / `override.yaml` 逐字节未变）；主核心运行 → 经运行中核心诊断（命中 `+.policy.test → 127.0.0.1:15354`，stubB 应答 10.0.0.2 且 stubA 未收到该查询；精确 `exact.policy.test` 优先；`filtered.test` 命中 `fake-ip-filter` 实测返回真实 10.0.0.9；AAAA 2001:db8::1；NODATA、NXDOMAIN、非法输入可读失败且无副作用）；核心运行中保存覆写 → 返回 `restartRequired=true`、UI 旧结果清空 + `dns-diag-stale` + 需重启警示，重启前诊断基于运行中核心实际加载的旧配置（不误报新策略），重启后命中新策略 `+.override.test → 10.0.0.2`；核心运行中关闭覆写 → 旧结果清空，未重启时仍按旧覆写命中、磁盘候选已恢复订阅 DNS；核心停止 → UI 旧结果清空，临时核心按候选配置诊断；无 DNS 订阅 → 结构化失败「未启用核心 DNS」且不启动临时核心、零上游查询；`export_diagnostics` 的 `[DNS 诊断]` 含完整摘要、`命中策略：+.policy.test（服务器列表不导出）`、不含 `127.0.0.1:15354` 与订阅 token。
- **已知边界**：`geosite:` / `rule-set:` 等模式仅标注不可静态匹配；Fake-IP 实测仅回环 UDP A 查询；运行中核心被外部修改 `config.yaml` 且无启动后备份时静态判定回退当前 `config.yaml`（仍提示 `restartRequired=true`）；强杀应用可能残留临时诊断目录；诊断历史不持久化（见 I-031）。
- **清理与恢复**：真实用户 AppData 备份后测试、结束后原样恢复并逐文件 SHA-256 比对一致（16 文件，diff=0），备份副本已删除；系统代理 5 键与 `original-proxy.json` 一致、无 `system_proxy_state.json`；Run 基线一致（无 `LanBridge`）；应用已关闭，无 `lanbridge` / `mihomo*` 进程，测试端口空闲，`diag` 目录为空；临时启动器 `src-tauri/examples/`、`target/debug/examples` 与临时数据已清理。
- **下一步**：P4-004 连接监控（开工前细化任务卡）。

---

## P4-002 · 2026-12-26 · 链路诊断与出口 IP 检测

- **任务卡**：`.agent/tasks/P4-002-chain-diagnosis-exit-ip.md`
- **前置实验**：真实 Mihomo v1.19.35 验证 `listeners[].proxy` 逐跳前缀监听、`/dns/query`（需 `dns.enable: true`，`dns.listen` 与主核心冲突须移除）、临时目录需 `geodata::ensure_installed`（`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-experiment/`）。
- **后端**：`models/chain.rs` 诊断与出口 IP 模型（`ChainDiagnosis`、`ChainDiagHop` / `Dns` / `Tls` / `ExitIp` / `LogEntry`、`ExitIpReport` 等）；`models/mihomo.rs::DnsQueryOutcome`；`mihomo/controller.rs::query_dns`（`GET /dns/query?name=&type=`，仅回环 + Bearer，解析 `Status` / `Answer[].data`，非 200 读取受限响应体 `message` 脱敏截断，`DnsQueryFailed`）；`chain/diagnose.rs`：`diagnose_chain(paths, db, chain_id)`（`override_lock()` 读取链路与基础候选，对强制启用副本执行 `plan_chains` 判定生效；停用 / 引用缺失 / 派生名冲突 → `inactive_diagnosis` 结构化失败且不启动进程；逐跳直连 TCP 并行 3 s；在 `<app_data>/mihomo/diag/<uuid>/` 写独立临时配置：仅该链派生节点副本 + 链组 + 每上游一个 `listeners[]`（`mixed` / `127.0.0.1` / 第 i 跳派生名）+ `MATCH,<链组>` + 复制或最小 `dns`（强制 `enable: true`、移除 `listen`）+ 随机回环端口与新 Secret，`geodata::ensure_installed`，隐藏窗口启动真实 `mihomo.exe`，轮询 `/version` 6 s 就绪，`DiagCore` 的 `Drop` 保证终止进程并删除目录；逐跳前缀 / 出口 HTTP `http://www.gstatic.com/generate_204`、DNS `/dns/query www.gstatic.com A`、TLS `https://www.gstatic.com/generate_204`、出口 IP 经链 vs 直连并行（`https://ipinfo.io/ip` → `http://ip-api.com/json/?fields=query` → `https://api.ipify.org/?format=json`，`parse_ip_echo`，`differs = 两者均成功且不同`）；`ok = 逐跳 TCP 全部成功 && 逐跳前缀路径全部成功 && DNS ok && TLS ok && 经链出口 IP ok`；`summary` / `logs` 可读且不含凭据 / Secret；不改 `config.yaml` / `override.yaml` / DB，不要求主核心运行）；`detect_exit_ip` / `detect_exit_ip_with_manager`（核心就绪经 `127.0.0.1:<mixed_port>` `source = "core"`，否则直连 `source = "direct"` 并在 `message` 说明）；`chain/mod.rs` 暴露 `diagnose`；`commands/chain.rs` 新增 async `diagnose_chain`、`detect_exit_ip` 并注册 `lib.rs`（共 **68** 命令）。
- **前端**：`types/chain.ts` 类型扩展；`services/tauri.ts` 2 函数；`hooks/use-chains.ts::useDiagnoseChain`；新增 `hooks/use-exit-ip.ts`（`["exit-ip"]`，`staleTime 30_000`、`refetchInterval 60_000`、`retry: false`、`refetchOnWindowFocus: false`）；`use-mihomo-control.ts` 启停核心 `onSettled` 失效 `["exit-ip"]`；新增 `features/chains/ChainDiagnosisPanel.tsx` 并接入 `ChainsPage.tsx` 每条链路「诊断」按钮（`chain-diagnose-<id>`，删除链路自动收起）；新增 `features/dashboard/ExitIpCard.tsx` 并接入 `DashboardPage.tsx`（IP、来源徽标「经核心当前出口」/「直连检测（未经核心）」、端点 / 耗时 / 时间、说明、手动重新检测；`exit-ip-*`）。
- **测试**：`cargo check --lib` 0 warning；`chain/diagnose.rs` 新增 6 项单测；`cargo test --lib` 首次全量 294 passed / 2 failed（既有 `profiles::service` 回环桩偶发，单独重跑通过，I-019），复跑 **296 passed / 0 failed**；`pnpm typecheck` / `pnpm build` 通过。
- **桌面端端到端**（桌面会话 + 临时调试启动器 + CDP + 真实 Mihomo v1.19.35 + 本地订阅（2 份）/ 源站 / 4 个支持 CONNECT 的 HTTP 代理节点桩；`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-e2e/`：`stubs.mjs`、`e2e.mjs`、`read-proxy.ps1`、`original-proxy.json`、`results.json`、`e2e.out`、`stubs.log`、截图 `01-ui-diagnosis-passed.png` ~ `05-ui-diagnosis-inactive.png`）：**21 / 21 通过、0 控制台错误**。覆盖：创建「诊断链路」`relay-a → relay-b → exit-node` + 规则、启动核心；结构化 `diagnose_chain` `ok=true`、3 跳 TCP / 前缀 HTTP 204、DNS / TLS 成功、经链出口 IP `203.0.113.13` 与直连真实公网 IP 不同、日志 16+ 条含逐跳与清理标签；诊断期间 `config.yaml` / `override.yaml` 逐字节未变、主核心 PID 不变、`diag` 目录为空、仅 1 个 mihomo 进程、桩日志顺序 `hop1 → hop2 → exit` 且 `spare` 零命中；UI 面板逐跳 / DNS / TLS / 出口 IP / 日志、重新诊断与关闭；停 `exit` 桩后 `ok=false`（第 3 跳 TCP 拒绝 / 路径 502、TLS / 经链 IP 失败，DNS 与直连 IP 仍成功）、无副作用、UI「存在问题」、恢复后通过；仪表盘 `exit-ip-value` 随 `select_proxy` 切换 `.11` / `.12` / `.13` 变化、来源「经核心当前出口」，停核心后直连真实公网 IP、来源「直连检测（未经核心）」、`exit-ip-message` 含「核心未运行」；删除规则 + 启用 `/sub2` 使链跳过（`effective=false`、`missingRefs` 3 项）→ 结构化失败「诊断未通过：链路未生效：…」、全部跳「引用缺失」、无临时进程 / 目录、桩零命中、UI「存在问题」且日志含「未启动临时诊断核心」；系统代理 5 键与 `original-proxy.json` 一致、无 `system_proxy_state.json`、无残留进程 / 端口、`diag` 空。
- **已知边界**：UDP / 协议矩阵未自动验证；出口 IP 依赖公网回显端点（失败自动回退下一端点）；DNS 诊断页属 P4-003（详见 I-030）。
- **清理与恢复**：测试 AppData 已清理；清理阶段 `Remove-Item` 因 `com.lanbridge.desktop` 前缀同时将真实用户 AppData 备份送入回收站，已从回收站（`$RYY8PVO.desktop`）完整恢复真实用户 AppData，核对 6 项与基线一致（`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`；`config.yaml` 无测试标记、无 `diag` 目录）；系统代理 / Run / 端口 / 进程基线一致；`src-tauri/examples`、`target/debug/{examples,incremental,build/lanbridge}` 已清理。
- **下一步**：P4-003 DNS 诊断（开工前细化任务卡）。

---

## VERIFY · 2026-12-26 · 专项验证：导入订阅、选择代理、切换代理节点真实生效

- **任务卡**：`.agent/tasks/VERIFY-subscription-proxy-switch.md`（用户指定重点验证；未修改产品代码）。
- **环境**：真实桌面应用（debug + 临时调试启动器 + CDP 9222）+ 真实 Mihomo v1.19.35 + 本地桩（订阅 `18776` 提供 4 个 HTTP 节点 / `PROXY(select)` + `DIRECT` / `MATCH,PROXY`；源站 `18100`；代理节点桩 `19111–19114` = HK-01 / JP-02 / SG-03 / US-04）；隔离 `%APPDATA%\com.lanbridge.desktop` 并备份恢复真实用户数据（`E:/WorkBuddy/2026-12-22-16-51-19/verify-proxy-switch/`：`e2e.mjs`、`stubs.mjs`、`results.json`、`e2e.out`、`stubs.log`、截图 01–10）。
- **结果**：**22 / 22 通过、0 控制台错误**。
  - 界面导入远程订阅成功（真实 `GET /sub`，列表显示远程订阅 / 已保存凭据 / 未启用；`sourceUrl` 脱敏为 `token=***`，完整 token 不入配置）。
  - 界面启用成功（真实 `mihomo -t` 通过；`config.yaml` 含 4 个 HTTP 节点、`PROXY(select)` 成员顺序、`DOMAIN-SUFFIX,direct.test,DIRECT` + `MATCH,PROXY`、`profile.store-selected: true`、`mode: rule`；`override.yaml` 为空）。
  - 核心未运行时提示不展示任何条目；`select_proxy` 返回「代理错误：Mihomo 核心未运行，请先启动核心」。启动后代理页来自真实 Controller：`PROXY(Selector, now=HK-01)`、4 个 `Http` 节点含真实 `127.0.0.1:19111–19114`。
  - 真实流量：初始 `/initial-hk` 仅经 `HK-01`；UI 切换 `JP-02` → `/after-jp` 仅经 `JP-02(19112)`；切换 `SG-03` → `/after-sg` 仅经 `SG-03(19113)`；切换 `DIRECT` → 直连源站、代理桩零命中；切回 `HK-01` 恢复。界面提示、API `now`、页面按下态与桩日志四者一致。
  - 持久化：选中 `JP-02` 后停止 / 启动核心 → `now` 仍 `JP-02`、流量仍经 `JP-02(19112)`；优雅关闭并重启应用后再次启动核心 → 配置仍启用、`now` 仍 `JP-02`、流量仍经 `JP-02(19112)`。
  - 负向：切换到组外节点 / 不存在组返回可读错误（`不在代理组「PROXY」的可选列表中` / `未找到代理组「NO-SUCH-GROUP」`），`now` 与流量均不受影响。
  - 收尾：应用与核心退出、无核心端口监听；全程未启用系统代理（注册表与基线一致、无接管状态文件）；控制台 0 错误。
- **缺陷 / 遗留**：未发现产品缺陷，无新增问题项。
- **清理与恢复**：测试 AppData 已删除，真实用户数据原样恢复并核对 6 项（`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`）；系统代理基线 `127.0.0.1:7897`、Run 无 `LanBridge`、无残留进程 / 端口；临时启动器 `src-tauri/examples`、`target/debug/{examples,incremental,build/lanbridge}` 已清理；Vite 与桩后台任务已停止。

---

## P4-001 · 2026-12-26 · 链式代理与多级链路

- **任务卡**：`.agent/tasks/P4-001-chain-proxy.md`
- **前置实验**：真实 Mihomo v1.19.35 `dialer-proxy` 多级链路最小实验（3 个派生节点副本 + `select` 链组 + `DOMAIN,chain.test,...`；桩日志证明 `hop1 → hop2 → exit → origin`，`E:/WorkBuddy/2026-12-22-16-51-19/p4-001-experiment/`）。
- **后端**：迁移 `0004_chain_configs.sql`（schema version 4）与 `database/chains.rs`（`list_chain_configs` / `replace_chain_configs` 单事务整表替换，损坏定义不回显原始 JSON）；`clear_config_data` 同时清空 `chain_configs`；`models/chain.rs`、`AppError::Chain`、`chain/validate.rs`（名称 / 节点名规范化、1–8 上游与重复校验、派生名 `链式代理 · <名称>` / `<名称> · 上游{i}` / `<名称> · 出口`）、`chain/materialize.rs`（`plan_chains` 纯函数：派生节点副本 + `dialer-proxy` 串接 + `select` 链组；首跳移除原 `dialer-proxy`；停用 / 引用缺失 / 派生名冲突跳过并返回 `ChainStatus`）、`chain/service.rs`（`compose_candidate_with_chains(db, source, override_text, secret)`、`commit_chains`、`get_chains_state` / `create_chain` / `update_chain` / `delete_chain` / `set_chain_enabled`）、`commands/chain.rs`（5 命令注册于 `lib.rs`，共 66 命令）；profiles / rules / dns / tun / maintenance::restore 全部运行配置合成路径统一叠加链；提交沿用 `override_lock()` → 规范化校验 → 合成候选 → 仅运行配置变化时真实 `mihomo -t` → `replace_chain_configs` 事务 → 备份替换 `config.yaml`，失败回滚数据库与候选；链路不写 `override.yaml`、不修改原节点；`restartRequired = core_running && (runtime_config_changed || config_modified_after_start)`。
- **前端**：`types/chain.ts`、`services/tauri.ts` 5 函数、`hooks/use-chains.ts`（`["chains","state"]` 8 s 轮询、mutation `onSettled` 失效链与规则状态）、`features/chains/ChainsPage.tsx` 重写占位页（P4 徽标页头与刷新、链路概览与需重启 /「重启核心」、新建 / 编辑表单（名称、上游有序列表添加 / 上移 / 下移 / 移除、出口下拉、启用开关、链路预览、无可用节点提示）、链路列表（启停、已跳过 warning、缺失引用、时间线、编辑、二次确认删除）、空 / 加载 / 错误态；`data-testid` / `aria-label`）。
- **测试**：`cargo check --lib` 0 warning；`cargo test --lib` **290 passed / 0 failed**（链相关新增 14 项）；`pnpm typecheck`、`pnpm build` 通过。
- **桌面端端到端**（桌面会话 + 临时调试启动器 + CDP + 真实 Mihomo v1.19.35 + 本地订阅（2 份）/ 源站 / 4 个 HTTP 代理桩；`E:/WorkBuddy/2026-12-22-16-51-19/p4-001-e2e/`：`results.json`、`e2e.out`、`stubs.log`、截图 `01-chains-initial.png` ~ `13-reset-empty.png`）：**34 / 34 通过、0 控制台错误**。覆盖：UI 创建「公司链路」`relay-a → relay-b → exit-node` 与运行配置派生节点 / `dialer-proxy` / `select` 链组结构；规则页策略建议与规则顺序；核心启动后经 7893 访问 `http://chain.test:18099` 两次 200 `ORIGIN-OK` 且桩日志顺序 `hop1(19101) → hop2(19102) → exit(19103) → origin`；代理页展示链组与派生出口节点；规则引用时重命名 / 停用被真实 `-t` 拦截且零副作用；运行中换序后 `restartRequired=true`、重启前仍走旧顺序、点击「重启核心」后新顺序 `hop2 → hop1 → exit` 生效；订阅切换（规则引用时被拦截；删除规则后切换，链路保持启用但跳过并返回 `引用的节点不存在：relay-b、relay-a、exit-node`、`missingRefs=3`；缺失时停用允许、启用被拒；切回后手动启用恢复并真实生效）；重命名整体替换派生名、二次确认删除、重启应用持久化、`config` 分级重置清空链路。
- **边界**：规则仍引用 `链式代理 · <名称>` 时重命名 / 停用链路或切换缺节点配置被真实 `mihomo -t` 以策略不存在拒绝（零副作用，需先停用 / 删除引用规则）；备份包 v1 不含链定义（`chain_configs`），恢复后链定义保留、运行配置按目标配置重新物化（缺失引用跳过）；派生节点复制原节点定义进入运行配置，IPC 仅返回节点名称与类型；无新增依赖 / capabilities。详见 I-029。
- **清理与恢复**：真实用户 AppData 已原样恢复并核对 6 项（`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`）；系统代理 5 键与基线一致、Run 无 `LanBridge` 项、无 `system_proxy_state.json`；无 lanbridge / mihomo / Vite / 桩残留进程与端口；临时启动器 `src-tauri/examples`、`target/debug/{examples,incremental,build/lanbridge}` 已清理。
- **遗留 / 下一步**：I-029（已知边界，提示）；下一步 P4-002 链路诊断与出口 IP 检测（开工前细化任务卡）。

---

## P3-ACCEPT · 2026-12-26 · P3 专业功能整体验收

- **任务卡**：`.agent/tasks/P3-acceptance.md`
- **结论**：通过。P3-001 ~ P3-007 验收项与实际结果、`.agent` 文档一致；无业务代码变更；P3 全链路在干净隔离数据目录中真实跑通。
- **自动化检查**：`pnpm typecheck` exit 0；`pnpm build` exit 0；`cargo check --lib` 0 warning；`cargo test --lib` **276 passed / 0 failed**（I-019 本轮未复现）。
- **桌面端端到端**（桌面会话 + CDP + 真实 Mihomo v1.19.35 `-t` / 普通核心 / TUN 提权 helper + 真实 Wintun 适配器与默认路由 + 真实注册表 + 真实托盘与原生菜单 + 本地订阅 / 代理节点 / 源站 / DNS UDP 桩；`E:/WorkBuddy/2026-12-22-16-51-19/p3-accept-e2e/`）：**42 / 42 通过、0 控制台错误**（`results.json`、`run.out`、`stubs.log`、`baseline.json`、截图 `01-rules-and-process.png` ~ `08-reset-all-result.png`），覆盖 A0–A8（远程订阅 / 规则 / 进程分流 / redir-host 与 fake-ip DNS / 托盘系统代理 + `.NET` 真实请求）、B0–B8（TUN 确认 / 适配器 / 默认路由 / helper 独立进程 / 固定段与日志 / DNS 劫持与流量 / 规则与系统代理兼容 / 关闭恢复与配置清理）、C1–C8（开机启动 Run / `minimize_to_tray` / 托盘左键恢复 / 托盘退出恢复 `127.0.0.1:7897` / `--autostart` / 关闭开机启动）、D0–D9（备份 / 诊断 / 修改 / 整体替换恢复 + `pre_restore` 快照与凭据警告 / 托盘启核心 + 系统代理 / `config` 重置 / `all` 重置 / 重置后启停核心 / 正常退出）、Z 与 FINAL 最终核对。
- **脚本修正**：第 3 次运行 39/42，仅测试脚本断言修正（D1 备份含 `sourceYaml` 原文节点密码；D4 / D4b 整体替换清理密文并产生缺凭据警告；C7 左键恢复延迟生效，断言最终状态并放宽至 9 s），第 5 次 42/42；产品代码未改。
- **验收观察**：登记 I-027（侧边栏阶段标签仍为 P2，低）、I-028（`--autostart` 启动初期托盘左键恢复延迟数秒，低），均不阻塞验收。
- **清理与数据恢复**：真实用户 AppData 已原样恢复并核对 6 项（`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`）；测试数据 / 临时启动器 / 构建缓存 / Vite 已清理；无残留进程 / 适配器；系统代理 5 键、Run 注册表、默认路由均与基线一致。
- **遗留**：I-002、I-004 ~ I-006、I-009 ~ I-012、I-016、I-019、I-021 ~ I-023、I-025 ~ I-028 保留 OPEN；P3 阶段全部完成，下一步 P4（待用户确认）。

---

## P3-007 · 2026-12-26 · 备份恢复与数据维护（阶段 A + B）

- **任务卡**：`.agent/tasks/P3-007-backup-maintenance.md`
- **阶段 A（2026-12-25）**：逻辑配置备份包 v1（`format=lanbridge-config-backup`、`formatVersion=1`，含白名单设置 `basic_settings`、profiles 元数据与 `source.yaml` 原文、路由 / 进程规则、`override.yaml` 原文；排除 `credentialRef` / DPAPI 密文 / 完整订阅 URL / Controller Secret / 运行配置 / 缓存 / 日志 / 系统代理状态）；本地版本目录 `<app_data>/backups/config-versions/`（`config-version-<ms>.json` + `.meta.json`，保留最近 10 份、单包 32 MiB、严格文件名、原子写 + meta 失败回滚、列表容错倒序、只读导出返回稳定下载名、二次确认删除）；诊断信息只读文本导出（固定分节、字段白名单、`%USERPROFILE%` 替换、自由文本与日志行二次脱敏、不落盘）；设置页「数据与维护」区块（数据目录只读 + 复制路径、备份摘要与明文警示、创建 / 导出 / 删除 / 版本列表、诊断生成 / 预览 / 下载 / 复制）；`security/redact.rs` 补齐中文全角标点键值边界。验证：单测 260 passed（+27）、端到端 32/32。
- **阶段 B（2026-12-26）**：配置恢复 `restore_config_from_backup`（本地版本 / 备份文件两种来源；`replace` 整体替换 / `merge` 合并；先全量结构校验与真实 `mihomo -t` 候选校验，失败零副作用；通过后创建 `pre_restore` 快照 → `Database::apply_config_state` 单事务替换 → 原子写原文 / 覆写 → `install_validated_candidate`，失败 `rollback_restore` 回滚数据库与文件；凭据不可恢复 / TUN 段移除 / 合并保留项以 `warnings` 返回；核心运行中不自动重启，返回 `restartRequired` 由 UI 一键重启核心）；分级重置 `reset_app_data`（`config` 清空配置数据并在清理前创建 `pre_reset` 快照、保留本地版本 / 运行配置备份 / 日志 / 缓存 / GeoData；`all` 不建快照、额外清空本地版本 / 运行配置备份 / 日志 / `cache.db` / `config.yaml` / TUN helper 残留 / `system_proxy_state.json`、生成新 Secret 最小配置并保留 GeoData；两者均按「清 TUN 段 → 条件恢复系统代理 → 停止核心」顺序执行并真实 `mihomo -t` 校验最小配置）；进程内 `MaintenanceGuard` 拒绝维护期间的后台订阅刷新 / 自动更新；前端「配置恢复」区块（方式单选、版本 / 文件来源、确认面板、结果与重启核心）与危险区「重置」区块（`config` 二次确认、`all` 复选框强确认、结果面板）。
- **Rust**：`models/maintenance.rs` 新增 `RestoreConfigRequest`、`ConfigRestoreOutcome`、`AppResetResult`；`maintenance/{mod,service,restore,reset}.rs`（`MaintenanceGuard` / `is_maintenance_active` / `message_of`、`create_version_with_source`、`RestoreMode`、`validate_bundle_content`、`restore_config`、`merge_*`、`rollback_restore`、`ResetScope`、`reset_app_data`）；`database/restore.rs`（`ConfigDbState`、`apply_config_state`、`clear_config_data`）；`rules/service.rs`（`render_override_from_existing`、`validate_rule_tables`）；`mihomo/process.rs::clear_logs` 与 `mihomo/logs.rs::LogStore::clear`；`profiles/service.rs` 维护标记检查；`commands/maintenance.rs` 新增 2 命令并注册于 `lib.rs`（共 61 个命令）。无新依赖 / capabilities / 迁移（schema 仍为 3）。
- **前端**：`types/maintenance.ts`、`services/tauri.ts` 2 函数、`hooks/use-maintenance.ts`（`syncAfterConfigMutation`、`useRestoreConfigFromBackup`、`useResetAppData`）、`features/settings/DataMaintenanceSection.tsx`（配置恢复区块 + 重置区块）、`SettingsPage.tsx` 页头描述与徽标。
- **测试**：`cargo check --lib` 0 warning；`cargo test --lib` **276 passed / 0 failed**（阶段 B 新增 16 项）；`pnpm typecheck`、`pnpm build` 通过。
- **桌面端整体验证**（桌面会话 + CDP + 真实 Mihomo v1.19.35 `-t` + 真实注册表 + 本地订阅 / 代理桩，`E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/`）：**阶段 A 32 / 32、阶段 B 27 / 27 通过**、0 控制台错误（`results.json` / `results-phase-b.json`、`run-phase-b.out`、截图 `b01-merge-confirm.png` ~ `b12-reset-all-result.png`）。阶段 B 覆盖：合并恢复（保留当前额外配置 / 规则 / `hosts` 覆写键、备份优先、`pre_restore` 快照）、整体替换（清除备份外配置与旧凭据密文、DNS / 设置 / 覆写回备份）、含 `tun:` 备份文件恢复（警告移除、运行配置未变时无重启提示）、`formatVersion=2` 与 33 MiB 超限前端拦截、IPC 20 例非法请求零副作用（含 `GhostPolicy` 真实 `-t` 拒绝）、核心运行中恢复（PID 不变、重启提示、点击重启核心新 PID 就绪）、真实系统代理启用后 `config` 重置（核心停止、注册表恢复基线、`pre_reset` 快照、保留版本 / 运行配置备份 / 日志 / 缓存 / GeoData、复用原 Secret）、`all` 重置（复选框门控、全部删除、新 Secret、GeoData 哈希不变、可再次启动 / 停止核心）、无残留进程且注册表与基线一致。
- **遗留 / 边界**：凭据不可恢复（远程订阅恢复后需重新导入 URL）；合并 / 替换后 `override.yaml` 经序列化重写不保留原始注释且一律移除 `tun` 段；核心运行中恢复需用户点击「重启核心」；`all` 重置不可恢复；`MaintenanceGuard` 仅进程内有效、无跨进程文件锁；下载仍为 `Blob` 机制（端到端以拦截 anchor 验证）。I-019（既有回环桩偶发）、I-023、I-025 保留 OPEN（低）。

---

## P3-006 · 2026-12-25 · 系统托盘

- **任务卡**：`.agent/tasks/P3-006-system-tray.md`
- **范围**：Tauri 2 原生系统托盘（仅 Windows）与右键原生菜单（显示主窗口、核心状态与启停、系统代理状态与启停、最近托盘操作错误项、退出 LanBridge）；关闭行为扩展 `minimize_to_tray`（占隐藏到托盘，托盘不可用回退最小化）与 `resolve_close_action`；托盘显式退出标志通道（退出不被关闭拦截、走 `RunEvent::Exit` 清理）；托盘状态 1.5 s 同步去重与 `get_tray_state` 只读诊断；系统关机 / 注销沿用 tao `WM_ENDSESSION → process::exit(0)` 语义并端到端验证（关闭 I-024）。
- **Rust**：`Cargo.toml` `tauri` 启用 `tray-icon` / `image-png`；`models/basic.rs` `CloseBehavior::MinimizeToTray`；`models/tray.rs` `TraySnapshot`；`basic/service.rs` `CloseAction` / `resolve_close_action` / `get_state(..., tray_available)` 回退提示；`system/tray.rs`（`TrayState`、菜单 id 常量、`parse_menu_action`、`truncate_chars`、`menu_error_label`、`build_snapshot`、`init` / `init_windows`、`show_main_window`、`request_exit`、`run_tray_action` / `execute_action` 复用 `start_mihomo` / `stop_mihomo` / `enable_system_proxy` / `disable_system_proxy`、`read_snapshot` / `refresh_and_apply`、`spawn_sync_loop`、`apply_snapshot`）；`commands/tray.rs` `get_tray_state`；`commands/basic.rs` 取 `State<TrayState>::is_available()`；`lib.rs` 托管 `TrayState`、初始化托盘与同步循环（失败不阻断）、`on_window_event` 按 `resolve_close_action` 分支 `Exit` / `Minimize` / `HideToTray`、注册 `get_tray_state`。
- **前端**：`types/basic.ts` `CloseBehavior` 增 `minimize_to_tray`；`features/settings/BasicSettingsSection.tsx` 关闭行为第三项「最小化到系统托盘」（`sm:grid-cols-3`、托盘不可用禁用并说明回退、`close-option-minimize_to_tray`）、真实托盘状态说明并移除 P3-006 占位。
- **测试**：`cargo check --lib` 0 warning；`cargo test --lib` **233 passed / 0 failed**（新增 11 项：`models::basic` 1、`basic::service` 2、`system::tray` 8）；`pnpm typecheck`、`pnpm build` 通过。
- **桌面端整体验证**（桌面会话 + CDP + 真实 Mihomo v1.19.35 + 真实注册表 + 真实托盘图标 / 原生菜单，`E:/WorkBuddy/2026-12-22-16-51-19/p3-006-e2e/results.json`、`run7.out`）：**23 / 23 通过**、0 控制台错误、截图 01–03：`trayAvailable=true` 与第三项可选 → 右键托盘原生菜单（`WM_USER_TRAYICON + WM_RBUTTONUP` + `MN_GETHMENU` 读项）→ 点击「启动核心」真实就绪且菜单 / tooltip 更新 → 点击「启用系统代理」真实写入 `127.0.0.1:7893` 且状态文件一致 → 点击「关闭系统代理」按原始快照恢复并删状态文件 → 设置页保存 `minimize_to_tray` → 关闭窗口隐藏（`IsWindowVisible=false`）、应用 / 核心同 PID 就绪、代理仍接管 → 隐藏态左键托盘 / 菜单「显示主窗口」恢复可见并前台 → 隐藏 + 接管中托盘「退出 LanBridge」应用退出、核心终止、代理恢复、无残留 → 重启持久化且窗口正常可见 → 接管中外部改代理显示冲突 / 禁用并提示设置页、不覆盖外部值 → 冲突清理后回到未接管 → 端口 7890 被占点击「启动核心」失败：`lastError` 可读、菜单错误项「上次操作失败：…」禁用、不写注册表 / 状态文件；释放后成功清除错误 → `minimize` / `exit` / `--minimized` 行为回归 → 向 `Tauri Window` 与 `Tao Thread Event Target` 投递 `WM_ENDSESSION(1)`（`posted=2`）进程直接退出、核心随 Job Object 终止、无残留 → 无进程、Run 无残留、系统代理与原始快照一致。测试后真实用户 AppData 已恢复并逐文件比对一致；缓存与临时启动器 / 探测脚本已清理。
- **遗留 / 限制**：`tray.error` 因 muda 无 `set_visible` 恒显示为只读状态项（正常 / 截断失败）；`--autostart` / `--minimized` 不自动进托盘；系统关机清理依赖下次启动恢复（未 hook WndProc）；I-023（StartupApproved 未检测）仍 OPEN（低）；I-019 仍 OPEN（低）。

---

## P3-005 · 2026-12-25 · 开机启动与关闭行为

- **任务卡**：`.agent/tasks/P3-005-autostart-close.md`
- **范围**：当前用户 Run 注册表开机启动（写入 / 读取 / 删除 / 路径比对与修复 / 损坏类型覆盖修复）；启动参数 `--autostart` / `--minimized` 解析与最小化启动；关闭行为 `exit` / `minimize` 持久化与主窗口关闭事件处理；设置页基础设置区块。按范围决策不提前实现托盘（最小化到托盘留给 P3-006，`trayAvailable=false` 并在界面说明），关闭行为 `minimize` 当前最小化到任务栏保持后台运行。
- **Rust**：`system/autostart.rs`（`AutostartBackend` trait、`WindowsRunBackend` Win32 Registry API、`expected_command`、`status`、`set_enabled`、`system_backend`；FakeBackend 单测 + 临时注册表键 `HKCU\Software\LanBridge\TestAutostart` 真实读写删测试）；`basic/launch.rs`（`LaunchOptions::from_args`、`minimized_on_launch`、`launch_info`、`supported_args`）；`basic/service.rs`（`BasicSettingsManager`、`load_settings`、`get_state`、`save_settings`、`set_autostart`、`BASIC_SETTINGS_KEY="basic_settings"`）；`database/settings.rs`（`get_setting` / `set_setting` UPSERT）；`models/basic.rs`（`CloseBehavior`、`BasicSettings`、`AutostartStatus`、`StartupArgInfo`、`LaunchInfo`、`BasicSettingsState`）；`AppError::Basic`；`commands/basic.rs` 3 命令；`lib.rs`（创建前解析启动参数、`setup` 托管管理器并按需最小化窗口、`on_window_event` 处理 `CloseRequested`）。
- **前端**：`types/basic.ts`、`services/tauri.ts` 3 函数、`hooks/use-basic-settings.ts`（10 s 轮询 + mutation）、`features/settings/BasicSettingsSection.tsx`（开机启动状态徽标 / 注册表位置 / 当前值 / 期望命令、启用 / 修复 / 关闭按钮、stale / 读取失败 / 不支持和操作错误提示、关闭行为两个可点选项卡、本次启动信息、支持的启动参数表、P3-006 托盘说明）、`SettingsPage.tsx` 接入并移除「基础设置」占位、`nav-items.ts` 描述更新。
- **测试**：`cargo check --lib` 0 warning；`cargo test --lib` **222 passed / 0 failed**（新增 19 项）；`pnpm typecheck`、`pnpm build` 通过。
- **桌面端整体验证**（桌面会话 + CDP + 真实 Run 注册表 + 真实 Mihomo v1.19.35，`E:/WorkBuddy/2026-12-22-16-51-19/p3-005-e2e/results.json`）：**19 / 19 通过**、0 控制台错误、截图 01–05：初始未启用 / exit / 手动启动 → 启用开机启动写入真实 REG_SZ `"E:\...\lanbridge.exe" --autostart` 且状态 / UI 一致 → 关闭删除值 → 外部旧路径识别需修复 / 显示旧值与期望命令 → 修复更新为当前路径 → DWORD 损坏值读取报可读错误且可覆盖写入修复 → 关闭行为 minimize 保存 → 关闭窗口后应用存活、窗口 `IsIconic=true`、核心同 PID 保持就绪、无退出清理 → `ShowWindow` 恢复窗口 → 强杀重启后仍为 minimize → 改回 exit 并启动核心，关闭窗口后应用真正退出、核心终止无残留、运行配置保留 → `--autostart` 启动窗口最小化、状态 `launchedViaAutostart=true / startedMinimized=true / launchFlags=["--autostart"]`、不自动启动核心 / 无系统代理接管、设置页展示启动方式与参数 → `--minimized` 启动窗口最小化且非开机启动标记 → 全程系统代理注册表与原快照一致、Run 注册表无残留、无测试进程；测试后用户 AppData 原样恢复（逐文件比对一致）。
- **遗留 / 限制**：最小化到系统托盘与托盘退出 / 显式退出标志留待 P3-006（I-024）；未检测任务管理器 StartupApproved 禁用状态（I-023）；开机启动不自动启动核心 / 接管系统代理 / 开启 TUN；`cargo test --lib` 全量仍偶发 I-019（本轮未复现）。

---

## 订阅导入可用性修复 · 2026-12-25 · 内置 GeoData / 下载兼容 / 格式识别与错误提示（修复 I-015）

- **任务来源**：用户反馈真实订阅地址无法导入（无独立任务卡，问题驱动）。
- **根因**：订阅下载与 YAML 结构校验均成功；启用时真实 `mihomo -t` 遇到 `GEOIP,CN,DIRECT` 规则，因工作目录缺少 `geoip.metadb` 尝试联网下载（本机被阻断）约 40 s 后失败，应用仅返回「校验超时」（I-015）。附带问题：通用 UA 可能导致按 UA 返回非 Clash 格式；未声明 / 未处理 gzip 与 deflate；HTTP 状态错误缺少说明；系统代理不可用时无直连回退；HTML / 节点列表 / Base64 / JSON 错误页仅得到底层 YAML 错误；本地导入不剥离 BOM。
- **Rust**：新增 `src-tauri/resources/geodata/{geoip.metadb,geosite.dat}` 与 `src-tauri/src/geodata.rs`（`include_bytes!`、`ensure_installed` 幂等写入 / 修复截断文件）；`profiles/validate.rs`（校验前安装 geodata；新增 `ValidateError::Geodata` / `GeodataUnavailable`；超时与非成功路径识别 geodata 下载失败特征并给出可操作提示）；`mihomo/process.rs::prepare_core` 与 `commands/mihomo.rs::prepare_mihomo_config` 启动前安装 geodata；`profiles/remote.rs` 重写下载层（`User-Agent: LanBridge/<ver> (clash.meta; mihomo)`、`Accept`、gzip / deflate 解压与解压后大小上限、不支持编码 / 损坏 / 空响应可读错误、HTTP 状态原因映射、URL 校验拒绝无主机名如 `http:///path`、错误永不回显 URL / 凭据、先系统代理后连接失败时直连回退一次）；`profiles/service.rs`（`validate_import_content` 去 BOM / 空白，识别 HTML / 明文节点链接 / Base64 节点列表 / JSON 错误并提取脱敏截断的服务端说明）；`Cargo.toml` 新增 `flate2 = "1"`、`base64 = "0.22"`。
- **测试**：`cargo check --lib` 0 warning；`cargo test --lib` **203 passed / 0 failed**（新增 / 扩展 geodata 2、validate 2、remote 15、service 2 等）；`pnpm typecheck`、`pnpm build` 通过。
- **桌面端整体验证**（桌面会话 + CDP + 真实 Mihomo v1.19.35 + 真实订阅 + 本地订阅桩，`E:/WorkBuddy/2026-12-22-16-51-19/sub-import-e2e/results.json`）：**49 / 49 通过**、0 控制台错误、截图 01 / 03–06：真实订阅 UI 导入 6.5 s → 启用 5.6 s（此前 40 s 超时失败）且写入 geodata（8,595,934 / 4,395,398 字节）→ 立即更新 6.5 s → 启动核心就绪、版本 v1.19.35、127 节点 / 12 策略组 / 5384 规则且含 `GeoIP,cn,DIRECT`、日志无 geodata 下载、无 token → 配置 / 代理 / 规则（订阅规则只读 5384 条）/ 日志 / 设置（DNS、TUN 未启用、系统代理原值）状态展示 → 本地导入（BOM / HTML 拒绝 / 非法 YAML 拒绝 / 漏引用配置启用被真实 `-t` 拒绝并保留旧配置与备份）→ 远程错误（HTML / Base64 / 链接列表 / JSON 错误含 `token expired` / 404 / 403 / 非 http(s) / 缺少主机名）提示可读且不回显 token、失败不落库 → gzip / deflate / UA 兼容导入成功 → 配置切换生成 2 份备份并切回 → 停止核心后无残留；全程系统代理注册表未变。测试使用临时隔离数据目录并在结束后清理，原用户数据已原样恢复（逐文件比对一致）。
- **遗留**：I-015 关闭；I-019（既有偶发回环桩超时）仍 OPEN；`source_url` 路径 token 在配置页仍可见（既有脱敏范围限制，未改）；非 Clash 响应的 Base64 识别依赖内容为节点分享链接列表（普通随机 Base64 可能仍落入 YAML 解析错误）；`import_remote_profile` 尚未从 `Content-Disposition` 推导默认名称（保持用户填写）。构建产物因内置 geodata 增大约 13 MB。

---

## P3-004 · 2026-12-25 · TUN 模式

- **任务卡**：`.agent/tasks/P3-004-tun-mode.md`
- **系统层**：`system/elevation.rs`（`is_elevated()` 查 `TokenElevation`；`launch_elevated()` 经 `ShellExecuteExW("runas")` + `SEE_MASK_NOCLOSEPROCESS`，取消授权映射 `Cancelled`，非 Windows 返回 `Unsupported`）；`system/tun.rs`（`GetAdaptersAddresses` + `GetIpForwardTable2` 探测适配器与 IPv4 默认路由，`inspect_wintun()` 检查 `System32\drivers\wintun.sys`）；`Cargo.toml` `windows-sys` 增加 `Win32_UI_Shell`、`Win32_NetworkManagement_IpHelper` / `Ndis`、`Win32_Networking_WinSock`、`Win32_UI_WindowsAndMessaging` 等 features。
- **实测修正（Wintun 幽灵设备）**：首版适配器探测把本机历史 Probe 遗留的 `SWD\WINTUN` 非 Present 设备（`GetAdaptersAddresses` 仍返回 `friendly=LanBridgeProbe / desc=Meta Tunnel / up=false / ifIndex=26`）误判为残留并阻止启用。改为 `select_tun_adapter` **仅匹配 `OperStatus == Up`** 的适配器（别名 `LanBridge` 优先、描述 `Meta Tunnel` 次选），`system::tun::tests` 新增 2 项纯函数单测。
- **提权 helper 与进程管理**：`mihomo/elevated.rs`（`lib.rs::run` 参数检测 `--lanbridge-tun-helper <spec>` 先于 Tauri 创建处理；spec / 状态文件 `mihomo/logs/tun-helper-spec.json` / `tun-helper-status.json`（`starting/running/failed/stopped + corePid/exitCode/message`）；helper 校验工作目录规范化 `%APPDATA%\com.lanbridge.desktop\mihomo`、固定校验核心后 `-d/-f` 启动、输出追加 `logs/core.log`、Job Object `KILL_ON_JOB_CLOSE` 守护、150 ms 检查 UI 进程句柄 / 命名停止事件 / 核心退出，UI 崩溃或强杀时自动终止核心；`read_log_report` 尾部读取并脱敏）；`mihomo/process.rs` 增加 `Backend::Direct | Elevated`、`start_elevated`、`is_elevated_backend()`，`stop` / `shutdown` 对 Elevated 置停止事件并等待终态（8 s / 3 s）；`mihomo/config.rs` 新增 `yaml_tun_enabled` / `runtime_tun_enabled`；`start_mihomo` 在运行配置启用 TUN 时自动走 `start_elevated`。
- **TUN 服务与命令**：`tun/validate.rs`（固定段 `enable / stack: system / device: LanBridge / auto-route / auto-detect-interface / dns-hijack [any:53, tcp://any:53]`；读改写仅替换 / 移除 `tun` 段并保留其它顶层键，空映射删文件）；`tun/service.rs`（共用 `profiles::service::override_lock()`；`get_tun_state`；`enable_tun`：校验 → 合成 → 真实 `mihomo -t` → 写覆写并安装 → 停旧核心 → `start_elevated` → `wait_tun_ready`（核心存活 + 日志无 `Start TUN listening error` + 适配器 Up + 默认路由指向 TUN，20 s），失败回滚覆写 / 运行配置并尽力重启旧核心；`disable_tun`：移除 `tun` 并安装 → 停提权核心 → 原本运行时重启普通核心 → 5 s 内轮询适配器 / 路由消失（超时合并 warning）；`clear_tun_config_on_core_stop`、`clear_tun_on_exit`（`RunEvent::Exit` 静默移除 `override.yaml` 的 `tun` 段）、`recover_on_startup`（清理遗留 `tun` 并生成恢复提示；`reconcile_startup_config` 在运行配置仍含 TUN 时继续合成以清 `config.yaml` 残留）、`detect_tun_startup_error`、`TunNoticeState`）；`commands/tun.rs` 3 个 **async** 命令；`models/tun.rs`（`WintunStatus` / `TunState`，camelCase，不含 Secret / 配置原文）；`AppError::Tun`。
- **前端**：`types/tun.ts`、`services/tauri.ts` 3 函数、`hooks/use-tun.ts`（3 s 轮询；启停 mutation `onSuccess` 写回返回状态，`onSettled` invalidate TUN / 核心状态 / 运行状态 / 日志 / 系统代理）、`features/settings/TunSettingsSection.tsx`（徽标与摘要、可关闭恢复提示横幅、启用前明确确认面板（UAC 授权 / helper 托管 / 适配器与 DNS 劫持 / `mihomo -t` 与回滚 / 关闭回收权限与异常退出说明）、启用 / 关闭按钮与禁用规则、错误与刷新、残留告警、8 项状态详情（TUN 状态 / 核心进程 / 适配器 / 默认路由 / 权限与授权 / Wintun 驱动 / 固定参数 / 更新时间）、Wintun 与权限说明）、`SettingsPage.tsx` 接入（SystemProxy → Dns → Tun → 其余）、`nav-items.ts` 描述更新。
- **验证**：
  - `cargo check --lib`：0 warning；`cargo test --lib`：**190 passed / 0 failed**（新增 17 项：`models::tun` 1、`system::tun` 2、`mihomo::elevated` 5、`mihomo::config` 1、`tun::validate` 5、`tun::service` 6，含真实 `mihomo -t` 校验固定 TUN 段；全量期间再次偶发 I-019 既有回环桩失败，复跑最终 190 passed）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话 + CDP 真实 Mihomo v1.19.35 + 真实 Wintun 端到端 **37 / 37 通过**、0 控制台错误、截图 01–06（`E:/WorkBuddy/2026-12-22-16-51-19/p3-004-e2e/results.json`）：确认面板 / 取消无副作用 → 启用后真实 `LanBridge`（Meta Tunnel、Up、198.18.0.1/30）+ 默认路由 `0.0.0.0/0 → 198.18.0.2 metric 0`、helper 独立进程托管核心（核心父进程 = helper、状态文件 `running / corePid` 一致）、`override.yaml` / `config.yaml` 固定 `tun` 段且 `mihomo -t` 通过、Controller `/configs` `tun.enable=true`（`stack: "System"`）、IPC 读 `logs/core.log` 含 `Tun adapter listening at: LanBridge`、`Resolve-DnsName tun.test = 198.18.0.12`、`curl --noproxy http://tun.test/` 204 且代理桩收到 `CONNECT tun.test:80` → 关闭后适配器 / 路由 / helper 消失、配置清理、核心新 PID 普通权限重启（helper 状态 `stopped`）、本地代理仍可用 → 模拟 7890 占用触发启动失败可读错误、`override.yaml` / `config.yaml` 精确回滚、无残留 → 强杀 UI 后 helper 自动终止核心、适配器 / 路由恢复、遗留 `tun` 配置保留 → 重启应用自动清理 `override.yaml` / `config.yaml` 的 `tun` 并展示可关闭的「已从异常退出中恢复」横幅（3 s 轮询不重复弹出）、启动普通核心直连 → `stop_mihomo` 运行中先移除 TUN 配置再停提权核心 → TUN 生效中正常关闭窗口：退出清理 `override.yaml` 的 `tun`、停止提权核心、网络恢复，重启后 reconcile 清理 `config.yaml` 残留且无恢复提示 → 全程系统代理注册表原值 `127.0.0.1:7897` 未变、无残留进程 / 适配器 / 路由。
- **遗留**：本机桌面会话为管理员令牌（`uiElevated=true`，`ConsentPromptBehaviorAdmin=0`），「UI 普通权限、仅 helper 提权」与 UAC 取消 / 拒绝分支无法本机端到端复现（由 `system::elevation` 单测与 `get_tun_state.uiElevated` 真实判定覆盖，登记 I-022）；本机 PnP 残留 `Not Present` Wintun 幽灵设备（已被过滤，不影响网络）；I-019 偶发持续；I-009 / I-015 / I-021 仍 OPEN。

## P3-003 · 2026-12-24 · 进程分流

- **任务卡**：`.agent/tasks/P3-003-process-routing.md`
- **Rust**：`migrations/0003_process_rules.sql`（`process_rules` 表 + 迁移旧 `routing_rules` 进程类型行并双表 `ROW_NUMBER()` 重排 `sort_order`，version 3）；`database/process_rules.rs`（`list/insert/replace_process_rules`、`replace_rule_tables` 单事务双表替换）；`models/process.rs`（`ProcessRule`、`LocalProcess`、`LocalProcessList`）；`RulesState` 扩展 `processRules` / `processFindMode`（缺省 `strict`）/ `processRuleLimit`（200）；`AppError::Process`；`process/validate.rs`（名称 / 路径 / 策略校验，`PROCESS-PATH` 必须 Windows 反斜杠路径、`PROCESS-NAME` 禁止路径分隔符）；`process/enumerate.rs`（Toolhelp32 + `QueryFullProcessImageNameW` 真实枚举，去重排序、受保护进程 `path: None`）；`process/service.rs`（6 个业务操作，经 `rules/service.rs` 统一 `commit_rule_tables`：共享 `override_lock`、两表同事务、仅运行配置变化才真实 `mihomo -t`、失败回滚）；生效顺序 = 进程规则 → 用户普通规则 → 订阅规则 → 用户 `MATCH`；导入分流两表、导出按生效顺序（进程在前）；`commands/process.rs` 6 命令注册于 `lib.rs`；`Cargo.toml` `windows-sys` 增加 `Win32_System_Diagnostics_ToolHelp`。
- **前端**：`types/process.ts`、`services/tauri.ts` 6 函数、`hooks/use-process-rules.ts`（本机进程按需查询不轮询、进程 mutation invalidate `["rules"]`）、`features/rules/ProcessRulesSection.tsx`（进程分流区块、本机进程选择面板含搜索 / 刷新 / 路径不可用提示、匹配方式 / 策略 / 启用、列表启停 / 排序 / 编辑 / 删除二次确认、`find-process-mode: off` 告警）、`RulesPage.tsx` 接入并移除手动规则中的进程类型、`nav-items.ts` 更新；端到端中发现并修复 mutation 错误残留（`resetFormMutations()`）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **168 passed / 0 failed**（新增 15 项）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP 真实 Mihomo v1.19.35 端到端 **39 / 39 通过**、0 控制台错误、截图 01–05（`E:/WorkBuddy/2026-12-22-16-51-19/p3-003-e2e/results.json`）：真实枚举 121 进程、选择 `node.exe` 生成 `PROCESS-NAME` / `PROCESS-PATH`、真实 Node 502 / curl 200、停用与排序真实生效、非法策略真实 `-t` 失败回滚、应用层校验、DNS 覆写共存、`find-process-mode: off` 告警、导入导出往返、IPC 脱敏、重启应用持久化、系统代理原值 `127.0.0.1:7897` 全程未变。
- **遗留**：`find-process-mode` 仅读取提示由用户配置决定；受保护进程仅支持按名称匹配；I-019 既有偶发仍存在（最终全量 168 passed）。

## P3-002 · 2026-12-24 · DNS 与 Fake-IP 设置

- **任务卡**：`.agent/tasks/P3-002-dns-network.md`
- **Rust**：`models/dns.rs`（`DnsPolicyEntry` / `DnsSettings` / `DnsState` / `DnsSaveResult`）；`dns/validate.rs`（模式仅 `fake-ip / redir-host / normal`、监听仅 `127.0.0.1:<port>`、服务器列表 1–32 / 0–16 / 0–32 与 `udp:// tcp:// tls:// https:// quic:// system:// dhcp:// rcode://` / IP / `system` / `#hint`、`fake-ip-range` IPv4 CIDR、`fake-ip-filter` ≤200、`nameserver-policy` ≤200 条域名模式并拒绝 `geosite:` / `rule-set:`、规范化去空行 / 小写 / 去重）；`dns/service.rs`（与规则共用 `profiles::service::override_lock`；`get_dns_state` / `save_dns_settings` / `clear_dns_override`；`commit_dns` 校验 → 合成 → 仅配置变化时真实 `mihomo -t` → 原子写 `override.yaml` 保留 `rules` 与未知子键 → 备份替换 `config.yaml`，失败回滚；显式 `fallback-filter.geoip: false`；关闭覆写仅移除 `dns` 段、无剩余键删文件；无启用配置仍生效）；`AppError::Dns`；`commands/dns.rs` 3 命令注册于 `lib.rs`；`rules/service.rs` 重构复用共享锁。
- **前端**：`types/dns.ts`、`services/tauri.ts` 3 函数、`hooks/use-dns.ts`（8 s 轮询，保存 / 关闭 `onSettled` invalidate）、`features/settings/DnsSettingsSection.tsx`（来源徽标、启用覆写开关意向、模式 / 监听 / IPv6 / 网段、默认 DNS / Nameserver / Fallback / Fake-IP 过滤文本域、Nameserver 策略动态行、保存 / 关闭覆写、提示、需重启横幅与「重启核心」、说明）、`SettingsPage.tsx` 接入并移除网络设置占位、`nav-items.ts` 更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **153 passed / 0 failed**（新增 11 项，含真实 `mihomo -t` 失败回滚、与规则共存、无启用配置 + 未知子键保留、订阅 DNS 检测）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP 真实核心 + 本地 UDP DNS 桩端到端 **30 / 30 通过**、0 控制台错误、截图 01–06（`E:/WorkBuddy/2026-12-22-16-51-19/p3-002-e2e/results.json`）：UI 保存 redir-host → 真实 `-t` / 备份 / 双向共存 → 重启核心 → 1053 真实查询 `a.test=10.10.0.1`、`x.example.com=10.30.0.3`（仅策略上游 15355）→ fake-ip 后 `b.test=198.18.0.4` → 非法监听 / 空 nameserver / `geosite:` 可读错误文件不变 → 注入 `MATCH,GhostPolicy` 触发真实 `-t` 回滚 → 关闭覆写保留规则且 1053 不再监听 → 再次保存后重启应用持久化 → 系统代理原值全程未变（`127.0.0.1:7897`）。
- **实测 / 遗留**：`dns.fallback` 非空且 `fallback-filter.geoip` 默认 `true` 时 `mihomo -t` 会尝试联网下载 `geoip.metadb`（离线约 10–13 s 失败，I-015 同源），保存时强制 `geoip: false`；`geosite:` 策略键触发 `GeoSite.dat` 下载，应用层直接拒绝；`listen: 0.0.0.0` 核心可接受但应用层仅允许回环。清理：停止 Vite / 桩、删除临时启动器 `src-tauri/examples`、`target/debug/{incremental,build/lanbridge,examples}`、测试数据与探测目录 `p3-002-probe`；无新增未解决问题。

## P3-001 · 2026-12-24 · 规则管理（Rules）

- **任务卡**：`.agent/tasks/P3-001-rules-management.md`
- **数据层**：`migrations/0002_routing_rules.sql`（`routing_rules` 表：9 类 `rule_type` CHECK、`payload` / `policy` / `no_resolve` 约束、`MATCH` 部分唯一索引、`(sort_order, created_at)` 索引）+ `database/migrations.rs` 注册 version 2；`database/rules.rs`（`list_routing_rules`、`replace_routing_rules` 单事务全量替换并重写排序）；`models/rule.rs`（`RuleType`、`RoutingRule`、`RulesState`、各结果模型，camelCase）；`AppError::Rule`（「规则错误：…」）。
- **校验 / 服务**：`rules/validate.rs`（`normalize_rule` / `render_rule` / `parse_rule_line` / `parse_import_text`：逗号 / 换行 / 控制字符禁止、策略非空 ≤120、域名与 CIDR / GEOIP / PROCESS 类型专属校验、`no-resolve` 仅 `IP-CIDR / IP-CIDR6 / GEOIP`、`MATCH` 无 payload、导入 BOM / 注释 / `rules:` / `- ` 前缀 / 引号 / 行号错误 / 512 KiB 与 5000 行上限）；`rules/service.rs`（`rules_lock` 互斥；写路径：DB → 变更 → 排序规范 → 业务校验（重复 / 单 MATCH / 上限）→ 合成候选 → 真实 `mihomo -t`（`config.yaml.candidate`）→ DB 事务替换 → 原子写 `override.yaml`（保留其它顶层键；用户普通规则在前、用户 MATCH 恒最后；无内容删除）→ 备份并原子替换 `config.yaml`，失败回滚；`restartRequired = core_running && (运行配置变化 || config 修改晚于启动)`；策略建议 = 运行配置代理组 / 节点名 + 内置 `DIRECT / REJECT / REJECT-DROP / PASS / COMPATIBLE`；`get_rules_state` / `validate_rules_config` / `export_routing_rules` / `import_routing_rules`）。
- **合并语义（`profiles/compose.rs`）**：生效顺序 = 用户启用普通规则（`sort_order`）→ 订阅规则 → 用户启用 `MATCH`；存在用户 `MATCH` 时过滤订阅 `MATCH`；无用户 `MATCH` 时不硬编码默认兜底（订阅 `MATCH` 保留）；`disable_profile` / `delete_profile_with_files` / `reconcile_startup_config` 无启用配置时也保留 `override.yaml` 覆写层；`profiles/service.rs` 相关函数 `pub(crate)` 复用。
- **命令与前端**：`commands/rules.rs` 9 个命令（`get_rules_state`、`create_routing_rule`、`update_routing_rule`、`delete_routing_rule`、`set_routing_rule_enabled`、`reorder_routing_rules`、`import_routing_rules`、`export_routing_rules`、`validate_rules_config`）注册于 `lib.rs`；`types/rule.ts`、`services/tauri.ts` 9 个函数、`hooks/use-rules.ts`、`RulesPage.tsx` 重写（状态概览、新增 / 编辑表单与策略 datalist、规则列表启停 / 上移下移 / 编辑 / 二次确认删除、最终兜底策略卡片、导入导出（粘贴 / 文件、复制 / 下载 .yaml）、订阅规则只读、校验配置、需重启提示与「重启核心」按钮）；`nav-items.ts` 描述更新。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **142 passed / 0 failed**（新增 20 项：models 3、database/rules 3、validate 6、compose 2、service 6，含真实 `mihomo -t` 成功 / 失败路径）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP 真实 Mihomo + 本地订阅 / 源站桩端到端 **43 / 43 通过**、0 控制台错误、截图 01–04（`E:/WorkBuddy/2026-12-22-16-51-19/p3-001-e2e/results.json`）：基线空状态、非法 `IP-CIDR` 校验、远程订阅启用后订阅规则只读与策略建议、`allowed.test` REJECT 502 / DIRECT 200、用户规则优先于订阅规则（`order.test`）、复选框停用恢复、用户 `MATCH,REJECT` 取代订阅 `MATCH,DIRECT`（`unknown.test` 200 → 502）、重复规则与不存在策略失败安全、UI 排序、UI 导入含非法行整批拒绝与合法导入跳过重复、导出 4 条启用规则、校验配置、二次确认删除、IPC 无 Secret / token、重启持久化、最终系统代理原值 `127.0.0.1:7897` 未变。
- **实测 / 遗留**：Mihomo v1.19.35 `-t` 不校验重复或位置错误的 `MATCH`（应用层保证）；不存在的策略被 `-t` 拒绝；GEOIP 缺 geodata 时 `-t` 联网下载约 10 s 失败（I-015 仍 OPEN）；新增 I-021（TanStack Query 失焦暂停轮询，规则页外部 IPC 变更需聚焦或手动刷新，应用内 UI 变更即时刷新）；规则集（rule-providers）、进程自动发现（P3-003）、DNS / TUN 覆写界面留后续任务。

## P1-006 · 2026-12-24 · 强制结束应用时防止 Sidecar 孤儿进程（Windows Job Object，修复 I-017）

- **任务卡**：`.agent/tasks/P1-006-sidecar-orphan-job-object.md`
- **范围**：新增 `src-tauri/src/mihomo/job.rs`（`CreateJobObjectW` + `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` + `AssignProcessToJobObject`，RAII 关闭句柄，非 Windows 空操作）；`Cargo.toml` `windows-sys` 增加 `Win32_System_JobObjects` / `Win32_System_Threading`；`mihomo/process.rs` 首次启动创建 Job、每次 `spawn()` 后立即把子进程 PID 加入 Job（失败仅记录不阻断启动）；`mihomo/mod.rs` 注册 `job`。
- **行为**：应用被强杀 / 崩溃时内核随最后一个 Job 句柄关闭终止 Job 内全部进程（核心），不再遗留占用 `7890 / 7891 / 7893 / 9090` 的孤儿进程；正常 `stop()` / `shutdown()` 仍显式 `kill + wait`；系统代理崩遗恢复仍由下次 `setup.startup_recovery()` 完成。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **122 passed / 0 failed**（新增 2 项 `mihomo::job` 测试，`mihomo::process` 5 项无回归）；桌面会话 + CDP 真实核心端到端 **14 / 14 通过**（`E:/WorkBuddy/2026-12-22-16-51-19/p1-006-e2e/`）：启动核心 → 启用系统代理 → `Stop-Process -Force` 结束应用 → 核心进程自动退出、端口全部释放 → 重启应用崩溃恢复系统代理并可直接再次启动核心 → 停止核心 / 正常退出恢复原值不回归；测试后本机系统代理为原始快照 `127.0.0.1:7897`。详见任务卡与 D-029。

## P2 验收 · 2026-12-24 · P2 基础代理整体验收（含 ProxyOverride 兼容修复）

- **任务卡**：`.agent/tasks/P2-acceptance.md`
- **对账**：P2-001 ~ P2-004 任务卡验收项全部完成；工作区在新路径 `E:\project\loom_pc` 使用 E 盘默认 target 复核。
- **自动化检查**：`pnpm typecheck`、`pnpm build` 通过；`cargo check --lib` 0 warning；`cargo test --lib` 最终 **122 passed / 0 failed**（验收期间再次出现 I-019 既有回环桩测试偶发 `error sending request`，单独运行通过）。
- **桌面首轮发现并修复**：本机安全控件在 WinINet 刷新后向 `ProxyOverride` 追加 `windows10.microdone.cn`，原严格相等判定导致误报冲突；`system/proxy.rs` 的 `matches_applied` 改为绕过项集合包含判定（额外追加不影响接管、移除 / 替换仍判冲突），新增 2 项单测（见 D-028 / I-020）。
- **桌面端整体验收**（真实核心 + 真实系统代理，桌面会话 + CDP，`E:/WorkBuddy/2026-12-22-16-51-19/p2-accept-e2e/`）：**37 / 37 通过**、0 控制台错误、截图 `01-profiles` ~ `08-dashboard-stopped`：初始空数据 → 非法 YAML 拒绝 → 远程订阅导入（DPAPI 密文、`sourceUrl` 脱敏、全目录无明文 token）→ 本地导入 → 启用（真实 `mihomo -t`、运行配置 7893 + 随机 Secret）→ 更新 / 备份列表 → 启动核心就绪 → 单点真实延迟 / 超时 / 批量 / Selector 切换与 UI 测速 → 系统代理启用（注册表 7893 + 状态文件）→ `.NET` 识别 + 真实 HTTP 经核心 CONNECT 转发返回 204 → 仪表盘 / 设置页状态 → 关闭恢复原始快照 → 停止核心 → 正常关闭应用退出；测试后系统代理原值恢复（`127.0.0.1:7897`，Clash Verge 正常）、无残留进程与测试数据。
- **结论**：P2 基础代理通过验收。

## P2-004 · 2026-12-23 · Windows 系统代理管理与恢复

- **任务卡**：`.agent/tasks/P2-004-system-proxy.md`
- **范围**：
  - `src-tauri/src/system/proxy.rs`（新）：`ProxySettingsBackend` 可替换后端 + 真实 `WindowsRegistryBackend`（`windows-sys`：`HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` 的 `ProxyEnable` DWORD / `ProxyServer` / `ProxyOverride` / `AutoConfigURL` SZ，区分值存在 / 不存在；写后 `InternetSetOptionW(INTERNET_OPTION_SETTINGS_CHANGED)` + `(INTERNET_OPTION_REFRESH)`；RAII 关闭句柄；非 Windows `UnsupportedBackend`）；`SystemProxyManager`（`status` / `enable` / `disable` / `forget` / `restore_before_core_stop` / `restore_on_exit` / `startup_recovery`）；状态文件 `<app_data>/system_proxy_state.json`（原子写，`version: 1`、`backup` 记录 4 键原值与存在性、`applied { proxyServer, proxyOverride, disabledAutoConfig, proxyEnable: 1 }`、`appliedAtMs`、`snapshotAtMs`）；`ProxyEnable` 仅接受 DWORD、其余仅接受 SZ，类型异常可读报错；`ProxyOverride = localhost;127.*;<local>`；写失败回滚原值，回滚失败保留快照并提示重试 / 重启恢复；`sanitize_proxy_server_text` 脱敏凭据并截断 ≤256 字符。
  - `src-tauri/src/models/system.rs`（新）：`SystemProxyStatus`（16 字段，任务卡字段 + `appliedActive` / `disabledAutoConfig`）；`core/error.rs` 新增 `AppError::System`（「系统错误：…」）。
  - `src-tauri/src/commands/system.rs`（新）：`get_system_proxy_status`、`enable_system_proxy`、`disable_system_proxy`、`forget_system_proxy_management`；`core_availability` 复用 `runtime::query_runtime` 取真实核心运行 / 就绪与运行时 `mixedPort`（回退 `MihomoPorts::default().mixed = 7893`），目标 `127.0.0.1:<mixed>`。
  - 生命周期：`commands/mihomo.rs::stop_mihomo` 在终止核心前调用 `restore_before_core_stop()`；`lib.rs` 的 `setup` 打开数据库 / 配置对账后创建 `SystemProxyManager` 并执行 `startup_recovery()`、`app.manage`；`RunEvent::Exit` 在 `MihomoProcessManager::shutdown()` 前调用 `restore_on_exit()`；`invoke_handler` 注册 4 个命令。
  - `Cargo.toml`：`windows-sys` 增加 `Win32_System_Registry`、`Win32_Networking_WinInet`。
  - 前端：`types/system.ts`、`services/tauri.ts` 4 个 IPC 函数、`utils/system-proxy.ts`（徽标语义 / 禁用原因）、`hooks/use-system-proxy.ts`（状态 2.5s 轮询，enable/disable/forget mutation，`onSuccess` 写回状态、`onSettled` invalidate 状态与核心 status/runtime-status）、`hooks/use-mihomo-control.ts` 刷新时同时 invalidate 系统代理状态；`SettingsPage.tsx` 占位替换为真实「系统代理」区块（状态徽标、当前系统代理 / 本应用应用地址 / 原始设置快照 / 核心状态、启用 / 关闭按钮禁用与原因、PAC 接管提示、冲突面板「放弃接管」/「重试」、错误提示、其余设置 P3 占位卡片）；新增 `features/dashboard/SystemProxyCard.tsx`（仪表盘状态与快捷启停，冲突时引导到设置处理）；`DashboardPage.tsx`、`nav-items.ts` 文案更新。
- **关键行为**：
  - 启用要求核心运行且 Controller 就绪；首次接管先写快照状态文件再写注册表；重复启用且注册表仍等于 applied 幂等（不改 `appliedAtMs` / 文件 / 注册表）；目标端口变化时更新 applied 并保留原快照；外部已把注册表恢复为备份原值时沿用原快照重新接管。
  - 外部修改（既不等于 applied 也不等于备份）时：启用被拒；关闭不覆盖且返回 `conflict=true`；状态文件保留；状态文件损坏时禁止启用 / 关闭；`forget`（放弃接管）仅清状态文件、从不写注册表。
  - PAC：快照记录 `AutoConfigURL` 存在性；原本存在则启用期间临时删除并记 `disabledAutoConfig=true`，关闭 / 停止核心 / 退出时写回；原本不存在则恢复时保持删除。状态只返回 `hasAutoConfigUrl` 布尔，从不返回 PAC 原文。
  - 恢复条件严格：仅当前注册表等于 applied 时才按快照精确恢复（写回存在的原值、删除原本不存在的键、恢复 DWORD / SZ 类型）；正常退出由 `RunEvent::Exit`、异常退出由下次 `setup` 的 `startup_recovery` 兜底；外部修改或损坏状态在启动时仅释放状态文件不覆盖。
- **验证**：
  - `cargo check --lib` 0 warning；`cargo test --lib` **118 passed**（新增 12 项 `system::proxy::tests`：FakeBackend 状态机全套 + 临时注册表键适配器真实读写/删除/类型校验并清理；自动测试不触碰真实 `Internet Settings`）；`pnpm typecheck`、`pnpm build` 通过。
  - 桌面会话 + CDP 真实核心 + 真实系统代理端到端 **51 / 51 通过**、0 控制台错误、截图 01–09（`E:/WorkBuddy/2026-12-22-16-51-19/p2-004-e2e/results.json`）：设置页启用 → 注册表 `ProxyEnable=1` / `ProxyServer=127.0.0.1:7893`（实际 mixedPort）/ `ProxyOverride=localhost;127.*;<local>`、状态文件结构正确；`.NET GetSystemWebProxy().GetProxy` 指向 7893，真实 HTTP 请求经核心转发到本地代理桩返回 204；重复启用幂等；外部修改冲突（UI + IPC 均不覆盖，`forget` 仅清状态）；`stop_mihomo` 前恢复；正常关闭窗口退出恢复；强杀重启崩溃兜底恢复；强杀 + 外部修改重启仅释放；注入 PAC 后启用临时清空并可关闭恢复；外部带凭据 `ProxyServer` 脱敏；IPC 不泄露 PAC 原文。
  - **本机原值已恢复**：`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、完整原始 `ProxyOverride`（含 `windows10.microdone.cn`）、`AutoConfigURL` / `AutoDetect` 不存在；Clash Verge 运行正常；无遗留测试进程 / 数据目录。
- **遗留 / 后续**：I-017（强杀应用后 sidecar mihomo 成为孤儿进程占用端口，需在进程管理器侧修复）；I-018（本机 D 盘耗尽，构建改用 `--target-dir C:/lanbridge-target`）；I-019（既有回环桩单测在全量运行时偶发失败，最终 118 passed）；I-014 已关闭。

---

## P2-003 · 2026-12-23 · 代理组与节点运行时、真实延迟测试与切换（Proxies）

- **任务卡**：`.agent/tasks/P2-003-proxies-delay-switch.md`
- **实现前实测**：使用真实 Mihomo v1.19.35 探测 `/proxies` 字段、`/proxies/{name}/delay` 对节点 / Selector 组 / URLTest 组的行为（统一 `200 {"delay":N}`，组取最优）、超时 `504`、连接失败 `503`、未知节点 `404`、缺/非法 url `503`、非整数 timeout `400`、未授权 `401`；`PUT /proxies/{name}` 必须 `Content-Type: application/json` + UTF-8 body（中文目标否则 `400 proxy not exist`），成功 `204`，非 Selector `400 Must be a Selector`，非成员 `400 Selector update error: proxy not exist`，未知组 `404`；`store-selected: true` 时重启核心后选择保持（`cache.db`）。探测发现父进程 `HTTP_PROXY` 等环境变量会劫持核心测速请求（I-016）。
- **范围**：
  - `mihomo/controller.rs`：`ControllerClient` 可克隆；`get_proxies`（白名单字段反序列化，名称排序）、`get_delay`、`update_selector`；`proxy_url` 用 `reqwest::Url` path segment 自动 percent-encode；PUT 使用 UTF-8 JSON；delay 总超时 `timeoutMs + 3000ms`；`ControllerError` 新增 `ProxyNotFound` / `SwitchRejected` / `DelayTimeout` / `DelayFailed` / `DelayRejected`；非 2xx 不读取响应体。
  - `mihomo/proxies.rs`（新）：`load_static_endpoints`（只解析 `mihomo/config.yaml` 静态 `proxies` 的 `name/server/port`）；`classify_entries`（排除 `GLOBAL` 与内置策略/类型；仅 `Selector` 可切换；`delayMs` 取 `history` 最后一项且 >0）；`query_proxies`（`tokio::join!` `/proxies` + `/configs`；未运行/未就绪返回空视图 + `message`）；`normalize_test_url` / `normalize_timeout_ms`；`test_delay`（单节点/组真实测速，失败 `ok=false` + 可读 error）；`test_batch_delays`（1–200 名称，`Semaphore(4)` + `JoinSet`，顺序落位、失败隔离）；`select_proxy`（校验组存在/Selector/成员 → PUT → 重读确认 `now` 并返回最新视图）。
  - `models/mihomo.rs`：`MihomoProxiesView`、`ProxyGroupView`、`ProxyNodeView`、`ProxyDelayResult`、`ProxyDelayBatchResult`（camelCase）。
  - `core/error.rs`：`AppError::Proxy`（「代理错误：…」）。
  - `commands/mihomo.rs` + `lib.rs`：`get_mihomo_proxies`、`test_proxy_delay`、`test_proxies_delay`、`select_proxy` 注册；`mihomo/runtime.rs::parse_loopback_port` 改 `pub(crate)`。
  - 前端：`types/proxy.ts`、`services/tauri.ts` 新增 4 个 IPC 函数、`hooks/use-proxies.ts`（视图 3s 轮询、单测/批测 mutation、切换 mutation 刷新视图与运行状态）、`features/proxies/ProxiesPage.tsx` 重写（未运行/未就绪/骨架/失败重试/空配置引导/正常；代理组卡片与 Selector 点击切换、非 Selector 只读；节点搜索、协议筛选、按延迟排序、单测/批量测速、延迟语义分档、未测试不显示 0 ms）、`nav-items.ts` 描述更新。
- **关键行为**：
  - 节点凭据与 Secret 不进入任何视图、IPC 或错误文本；节点端点仅来自静态 `proxies`，provider 节点为空。
  - 批量测速并发上限 4、单次上限 200，单项超时/失败不影响其余且结果顺序与输入一致。
  - Selector 切换持久化完全交给 Mihomo `profile.store-selected: true`，本应用不写 SQLite。
- **验证**：
  - `cargo check --lib` 0 warning；`cargo test --lib` **106 passed**（新增 10 项：controller 3 + proxies 7，含真实 Mihomo 端到端读取/测速/超时/失败/批量/切换/重启持久化/停止与最小配置空视图）。
  - `pnpm typecheck`、`pnpm build` 通过。
  - 桌面会话 + WebView2 CDP 端到端（真实应用 + 真实核心 + 本地代理/挂起桩 + 从配置页导入启用的测试配置）：**38 / 38 通过**，无控制台异常，截图 01–11；覆盖未运行状态、视图白名单与凭据扫描、搜索/筛选/排序、单测成功/失败/超时（5152 ms）、批量 2 成功 3 失败、非法参数拒绝、切换 `PROXY` 与含空格斜杠的 `测试 组/一`、停止与重启后选择保持、重启后真实测速可用。验证后已关闭应用与桩、清理测试数据目录、临时启动器与构建缓存。
- **遗留 / 后续**：I-016（父进程环境代理变量影响核心测速）；自定义默认测速 URL / 并发数未做（P2 范围外）；下一步 P2-004（Windows 系统代理管理与恢复）。

---

## P2-002 · 2026-12-23 · 订阅 / 本地配置导入、合并与备份（Profiles）

- **任务卡**：`.agent/tasks/P2-002-profiles-import-merge.md`
- **范围**：
  - 依赖：`serde_yaml_ng 0.10.0`（有序 YAML 解析 / 输出）、`windows-sys 0.101.0`（DPAPI 最小 feature）、`reqwest 0.12` 增加 `system-proxy`。
  - 安全：`security/credentials.rs`（当前用户 DPAPI `CryptProtectData` / `CryptUnprotectData` + `CRYPTPROTECT_UI_FORBIDDEN`，密文 `secrets/<ref>.bin` 原子写，明文 ≤8 KiB / 密文 ≤64 KiB，ref 校验）；`redact::sanitize_url`（userinfo / 敏感查询参数 / 敏感 fragment → `***`）。
  - 配置域：`profiles/{mod,compose,validate,backup,remote,service}.rs`；`models/profile.rs` 新增 `ProfileMutationResult`、`ConfigBackupEntry`、`ConfigRestoreResult` 与 `DeletedProfile.restart_required`；`AppError::Profile`；`mihomo/config.rs` 复用合并器并新增 `ensure_runtime_config`（启动不覆盖合并配置）。
  - 命令（`commands/profiles.rs` 重写并注册）：`list_profiles`、`rename_profile`、`delete_profile`、`import_local_profile`、`import_remote_profile`、`enable_profile`、`disable_profile`、`refresh_profile`、`list_config_backups`、`restore_config_backup`（移除 `set_enabled_profile`）。
  - 启动与后台：`lib.rs` 启动对账 `reconcile_startup_config` + `auto_update_loop`（60 s，首 tick 跳过）。
  - 前端：`types/profile.ts`、`services/tauri.ts`、`hooks/use-profiles.ts`、`features/profiles/ProfilesPage.tsx` 重写（导入 / 列表 / 启用停用 / 立即更新 / 重命名 / 删除二次确认 / 备份恢复 / 状态横幅）；`Sidebar` 阶段 `P2`、`nav-items.ts` 配置页描述更新。
- **关键行为**：
  - 合并优先级：应用托管参数 > `custom/override.yaml` > `source.yaml`；托管键（端口、allow-lan、bind-address、`external-controller*`、secret、mode、log-level、profile）恒为应用值；订阅 `tun` / `listeners` 剥离；`rules` = override 在前 + 订阅在后；输出 `profile.store-selected: true`；无启用配置回退 P1 最小配置。
  - 启用 / 恢复 / 停用 / 删除：候选写 `mihomo/config.yaml.candidate` → 真实 `mihomo -t`（`VALIDATE_TIMEOUT = 40s`）→ 通过后备份当前 `config.yaml`（`mihomo/backups/config-<ms>.yaml`，≤5 份）→ 原子 rename；失败保留旧配置并返回脱敏的关键错误行；核心运行中变更返回 `restartRequired`，不自动重启。
  - 远程订阅：仅 http/https，URL ≤2048，响应 ≤5 MiB（Content-Length 预检 + 流式计数），重定向 ≤5，连接 10s / 总 40s；完整 URL 经 DPAPI 加密保存，仅脱敏 URL 进 DB / IPC / 界面；错误与 `last_error` 脱敏且不含 URL。
  - 刷新：单飞守卫防并发；启用配置刷新成功且运行配置变化时更新 `source.yaml` 与 `config.yaml`（安装失败回滚 `source.yaml`），失败保留旧源文件与旧配置并写脱敏 `lastError`。
  - 自动更新：仅 `remote + enabled + interval > 0`；以 `max(updated_at, last_updated_at)` 起算，失败后从 `updated_at` 重新计时；写 `lastError` 后按间隔重试。
- **验证**：
  - `cargo check --lib`：0 warning；`cargo test --lib`：**96 passed**（新增 43 项，含真实 `mihomo -t` 与真实 `mihomo` 进程用例）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话 + WebView2 CDP 端到端（真实应用 + 真实核心 + 本地 stub 订阅服务，43 项断言 42 通过，唯一未计数项为脚本错误文案断言过严，拒绝行为正确）：本地合法 / 非法 / 残缺配置导入与 `mihomo -t` 拒绝；远程订阅导入脱敏、HTTP 500 / 非法协议失败不落库；启用生成合并运行配置并启动核心（`v1.19.35`，`ready=true`，`mode=rule/allowLan=false/mixedPort=7893`）；核心运行中更新提示重启并同步 `source.yaml` / `config.yaml`；本地配置启用、备份（≤5 份）与 UI 恢复；UI 停用回退最小配置；UI 删除清理源目录、密文与记录；无明文 token、无控制台异常。
  - 补充验收 11/11：真实 `custom/override.yaml` 合并（非托管键生效、规则前置、托管键不可覆写、更新订阅后 override 保留）；`secrets/sub-*.bin` 为 DPAPI 密文且全数据目录（15 文件）无明文 token；删除后密文清理。
  - 自动更新真实循环实测（`p2-002-e2e/auto-update-live.mjs`，pass）：间隔 60 s 的启用远程订阅前 8 s 不立即触发，启用后约 92 s 由后台循环自动刷新 1 次（stub 请求 +1），`lastUpdatedAt` 更新、`lastError=null`，运行配置仍有效、备份保持 5 份；验证后清理成功。
- **未做/遗留**：`override.yaml` 无编辑 UI（P3）；订阅含 GEOIP 规则且无本地 geodata 时校验会联网下载失败（I-015）；配置 diff / 剪贴板导入未做。

---

## P2-001 · 2026-12-23 · 配置元数据与 SQLite 数据层

- **任务卡**：`.agent/tasks/P2-001-config-database.md`
- **范围**：
  - 依赖：`rusqlite 0.44.0`（`bundled`）、`uuid 1.30.0`（`v4`）；未引入 `tauri-plugin-sql`。
  - `src-tauri/migrations/0001_init.sql`（新）：`schema_migrations`、`profiles`、`app_settings`；`profiles` 含 `source_type`/`enabled`/`name` CHECK、部分唯一索引 `idx_profiles_single_enabled ... WHERE enabled = 1`、`created_at` 索引。
  - `src-tauri/src/database/`：`database/mod.rs`（`Database` 包装 `Mutex<Connection>`，`foreign_keys=ON`、WAL、`busy_timeout=5s`，`DatabaseError` 映射约束冲突/输入校验/未找到/高版本数据库）、`migrations.rs`（内嵌迁移、逐版本事务、幂等、拒绝高版本 DB）、`profiles.rs`（`NewProfile`、名称规范化、`insert/get/list/rename/delete/set_enabled/update_source_state/update_file_path`）。
  - `src-tauri/src/models/profile.rs`（新）：`ProfileSourceType`、`ProfileRecord`、`ProfileSummary`（camelCase、`hasCredential`、不含 `credential_ref`）、`DeletedProfile`。
  - `src-tauri/src/core/time.rs`（新）：统一 `now_ms()`，替换 `mihomo/{logs,process,runtime}.rs` 三处重复实现；`core/error.rs` 新增 `AppError::Database`。
  - `src-tauri/src/commands/profiles.rs`（新）：`list_profiles`、`rename_profile`、`set_enabled_profile`、`delete_profile`；`lib.rs` 在 `setup` 打开 `Database`（失败中止启动，不回退临时目录）并注册 4 个命令。
  - 前端：`pnpm remove cn` 移除未使用的 `cn 0.5.2`（`package.json` / `pnpm-lock.yaml`）；源码未改。
- **验证**：
  - `cargo check --lib`：通过，0 error / 0 warning。
  - `cargo test --lib`：**53 passed**（新增 19 项：迁移 4、仓储 12、模型 3）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话启动实测：`%APPDATA%\com.lanbridge.desktop\lanbridge.db` 自动创建；只读查询 `journal_mode=wal`、三张表、两个索引、`schema_migrations=[(1,'0001_init',1798025156178)]`；重启后 `applied_at` 不变、仅 1 行。
  - WebView2 CDP 实测：`list_profiles` → `[]`；改名空名 / 超长 / 不存在 id、启停与删除不存在 id 均返回可读「数据错误：…」；未知命令返回 `Command ... not found`（对照）。
- **未做/遗留**：Profiles 页与导入 / 合并 / 自动更新 / 凭据在 P2-002；`insert_profile`、`update_profile_source_state`、`update_profile_file_path` 暂带 `#[allow(dead_code)]` 预留调用。

---

## P1-005 · 2026-12-23 · 核心日志采集与前端集成

- **任务卡**：`.agent/tasks/P1-005-core-logs-frontend.md`
- **范围**：
  - `security/redact.rs`（新）：`sanitize_log_line` / `truncate_chars`，无新增依赖的手写脱敏（ANSI / 控制字符、已知 Secret、URL 用户信息与敏感查询参数、敏感键值 / JSON、Authorization / Bearer 令牌、单行 2000 字符截断）。
  - `mihomo/logs.rs`（新）：`LogStore` 内存缓冲 500 条 + `mihomo/logs/core.log` 追加落盘、2 MiB 轮转 `core.log.1`、失败降级记录 `logFileError`。
  - `models/mihomo.rs`：`MihomoLogStream`、`MihomoLogEntry`、`MihomoLogsReport`；`mihomo/process.rs`：读取线程接入 `security::redact` + `LogStore`，新增 `logs(limit)`；命令 `get_mihomo_logs(limit?)` 注册。
  - 前端：类型 / 服务 / hooks（status、runtime、logs、control）；仪表盘新增「核心控制」「最近核心日志」；`LogsPage` 重写为真实核心日志页；TopBar / Sidebar / nav-items 文案更新。
  - `.gitignore`：`logs` → `/logs`，修复 `src/features/logs/` 被误忽略导致日志页未入库的问题。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**34 passed**（新增 10 项：脱敏 7、日志存储 3；另有真实 Mihomo 日志采集与落盘测试）。
  - `pnpm typecheck`、`pnpm build`：通过（JS 442.61 kB / CSS 45.73 kB）；`cargo build`：通过。
  - 桌面会话 + WebView2 CDP 端到端：启动 → Controller 就绪 → 日志页真实日志（core.log 1001 B）→ 过滤 → 停止（手动退出记录）→ 外部 taskkill（异常退出记录）→ 最终启停正常；截图核对界面，无控制台异常（仅既有 favicon 404）。
  - 环境说明：WorkBuddy 会话沙盒内由工具直接启动的 `lanbridge.exe` 所有子进程以退出码 5 退出；从桌面会话启动正常，非应用缺陷（I-012）。
- **未做/遗留**：应用日志 / 操作日志、级别筛选、清空与导出（I-011）；历史日志仅落盘、界面只读当前会话缓冲。

---

## P1-004 · 2026-12-23 · Controller API 客户端

- **任务卡**：`.agent/tasks/P1-004-controller-api.md`
- **范围**：恢复 `reqwest 0.12`（`json` + `rustls-tls`）；新增 `mihomo/controller.rs`（`ControllerClient`、`ControllerError`）、`mihomo/runtime.rs`（`query_runtime`）；`models/mihomo.rs` 新增 `ControllerVersion`、`MihomoRuntimeConfig`、`MihomoRuntimeStatus`；`process.rs` 新增 `controller_credentials()`；`AppError::Controller`；命令 `get_mihomo_runtime_status`（async）并注册；前端未改动。
- **关键行为**：
  - 客户端仅接受端口 + Secret，基址固定 `127.0.0.1`；Bearer 头鉴权、`no_proxy()`、不跟随重定向、超时、响应体上限 1 MiB；`/configs` 只解析白名单字段。
  - 运行状态 `ready` = 进程存活 && `/version` 成功 && `/configs` 成功；进程未运行时不发 HTTP；失败后复查进程状态；返回值/错误/提示均不含 Secret。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**24 passed**（新增 5 项：真实 Mihomo 端到端读取 `/version`（`v1.19.35`）与 `/configs`（端口/allow-lan/bind-address/mode/log-level/ipv6）并断言运行状态与错误 Secret → 401 不泄密、停止后未运行；桩服务校验 Bearer 头与 HTTP 500/401/非法 JSON 分类；不可达与未运行场景；非法端口；回环地址解析）。
  - `cargo build`：通过（24.28 s）；直接启动 `lanbridge.exe` 窗口 `LanBridge` 正常、`Responding=True`，验证后已清理且无残留进程。
- **未做/遗留**：前端接入 `get_mihomo_runtime_status`（P1-005）；业务接口（`/proxies` 等）按 P2+ 扩展；运行配置 Secret 明文落盘记为 I-010。

---

## P1-003 · 2026-12-22 · Mihomo 进程生命周期与异常退出处理

- **任务卡**：`.agent/tasks/P1-003-process-lifecycle.md`
- **范围**：`models/mihomo.rs` 增加 `MihomoStatus`、`MihomoExitInfo`；新增 `mihomo/process.rs`（`MihomoProcessManager`：`start`/`stop`/`status`/`shutdown`，后台监控线程，stdout/stderr 读取线程，脱敏日志环形缓冲）；命令 `start_mihomo`、`stop_mihomo`、`get_mihomo_status`；`lib.rs` 托管状态与 `RunEvent::Exit` 清理。
- **关键行为**：
  - `start` 严格串行：核心校验 → 写配置（复用 Secret）→ 端口检查 → 隐藏窗口启动 `mihomo -d <dir> -f <config>` → 500 ms 存活确认（立即退出返回带脱敏日志的错误）；运行中重复启动被拒绝；新运行清空上次退出记录。
  - 输出由独立线程读取并写入 500 行环形缓冲（去 ANSI、替换已知 Secret、单行截断 2000 字符），`lastExit.recentLogs` 返回最近 8 条。
  - 后台监控线程每 200 ms 轮询子进程；外部结束/崩溃记录 `unexpected = true`、退出码与最后日志摘要；用户 `stop` 或应用退出记录 `unexpected = false`。
  - 状态/错误/退出信息均不含 Secret（测试断言日志片段不含 Secret）。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test --lib`：**19 passed**（新增 5 项：真实启动/停止并验证 Controller 端口监听与释放、外部 taskkill 后意外退出记录与日志脱敏、端口占用拒绝启动、重复启动拒绝与停止后重启、脱敏函数）。
  - `pnpm tauri dev`：应用重新编译并启动成功（窗口 `LanBridge`，`Responding=True`，Vite 1420 正常；未自动启动 Mihomo 子进程，验证后已关闭）。
- **未做/遗留**：前端尚未接入启停与状态（P1-005）；`stop` 为强制终止，无优雅信号（见 I-009、D-020）；Controller API 请求属 P1-004。

---

## P1-002 · 2026-12-22 · 运行配置生成与端口冲突检查

- **任务卡**：`.agent/tasks/P1-002-config-ports.md`
- **范围**：`models/mihomo.rs`（`MihomoPorts` 默认 7890/7891/7893/9090、`PortRole`、`PortCheckItem`、`PortCheckReport`、`MihomoConfigInfo`）；`mihomo/ports.rs` 真实 `TcpListener::bind(127.0.0.1:port)` 端口检查（占用/重复/0 端口/无权限可读原因）；`mihomo/config.rs` 生成最小可运行 `config.yaml`（仅回环监听、`allow-lan: false`、32 位十六进制随机 Secret、复用已有合法 Secret、写临时文件后原子替换）；命令 `get_mihomo_ports` / `check_mihomo_ports` / `prepare_mihomo_config`；新增依赖 `getrandom 0.2`。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test`：14 passed（新增 10 项：端口占用/重复/0/空闲；配置渲染、Secret 生成、Secret 复用与无变更跳过写入、端口变化保留 Secret、损坏 Secret 重建；**真实 `mihomo -t` 校验生成的 config.yaml 通过**）。
  - `cargo build`：通过（6.26 s 增量）。
- **说明**：本任务只提供后端能力，尚未在界面暴露（P1-005 统一集成）；`prepare_mihomo_config` 的运行目录取 Tauri `app_data_dir()/mihomo/`，测试通过临时目录覆盖。
- **遗留**：I-006（核心在线更新下载链路）、I-008（等待用户配置提交身份与远程地址）。

---

## P1-001 · 2026-12-22 · Mihomo Sidecar 二进制与核心信息检测

- **任务卡**：`.agent/tasks/P1-001-sidecar-binary.md`
- **范围**：固定 Mihomo v1.19.35（windows-amd64-v1）到 `src-tauri/binaries/`；`tauri.conf.json` 声明 `externalBin`；`mihomo/binary.rs` 实现路径解析 / SHA-256 / `-v` 探测；新增 `get_mihomo_core_info` 与模型；仪表盘 Mihomo 卡片展示真实二进制状态。
- **验证**：
  - 二进制 `-v`：`Mihomo Meta v1.19.35 windows amd64 with go1.26.12 ...`，SHA-256 `ae3ac5ffb692123e0ab06a0a2620a73381d945a5222ed9c3a843038e0c203db0`。
  - `cargo check`：0 warning；`cargo test`：4 passed。
  - `pnpm typecheck`、`pnpm build`：通过（JS 420.27 kB，CSS 40.27 kB）。
  - `pnpm tauri dev`：启动成功，窗口 Responding=True；界面未做像素级核验。
- **遗留**：I-006（镜像下载来源）、I-007（二进制版本管理方式）。

---

## P0-001 · 2026-12-22 · P0 工程初始化

- **任务卡**：`.agent/tasks/P0-001-init.md`
- **范围**：
  - 环境检查与工具链补齐（用户批准）：pnpm 10.26.0（corepack）、Rust 1.100.1 stable-x86_64-pc-windows-msvc（rustup）、用户级 cargo 镜像 `~/.cargo/config.toml`（rsproxy）。
  - Tauri 2 + React 19.3 + TypeScript 6.0（strict）+ Vite 8.4 工程初始化（`create-tauri-app@4.7.5` react-ts 模板改造）。
  - Tailwind CSS 4.3 + shadcn/ui（new-york / neutral / 蓝色强调）+ Lucide；8 个基础 UI 组件。
  - 目录结构：`src/{app,components/{ui,layout,common,charts},features/*,hooks,stores,services,types,utils}`、`src-tauri/{binaries,capabilities,migrations,src/{commands,core,mihomo,system,chain,database,security,models}}`。
  - 主窗口布局（AppShell = Sidebar + TopBar + 主内容区）、Hash 路由（8 模块 + 404）、明暗主题（默认深色）、可折叠侧边栏（Zustand persist）。
  - Rust 模块边界 + `get_app_info` / `get_backend_health` 两个真实 IPC 命令；仪表盘"桌面后端"卡片展示真实返回值与运行时长，其余模块为零演示数据占位页。
  - `tauri.conf.json`：窗口 1280×800（最小 1024×680）、显式 `csp`/`devCsp`；`capabilities/default.json` 仅 `core:default`；移除 `tauri-plugin-opener`。
  - 文档：`AGENTS.md`、`README.md`、`.agent/{project,architecture,decisions,current-task,completed,issues}.md`、`.agent/tasks/P0-001-init.md`。
- **验证**：
  - `pnpm install`：成功（pnpm 10.26.0）。
  - `pnpm typecheck`：通过（tsc 6.0.3，strict）。
  - `pnpm build`：通过，产出 `dist/index.html`（0.43 kB）、CSS 37.98 kB（gzip 7.47 kB）、JS 415.91 kB（gzip 131.65 kB）。
  - `cargo check`：通过（首次 2m31s，0 error / 0 warning；含清理 `reqwest` 未使用告警与 `AppError` 预留变体告警后复跑 17s）。
  - `cargo build`：通过（2m25s，MSVC 链接成功，生成 `lanbridge.exe` / `lanbridge_lib`）。
  - `pnpm tauri dev`：通过 —— Vite `http://localhost:1420` 返回 200；`lanbridge.exe` 窗口标题 `LanBridge`、`Responding=True`、工作集约 73 MB、WebView2 子进程 6 个；验证后已手动结束进程。
  - 工具链补充：用户手动安装 Visual Studio 生成工具 2022（17.14.47）于 `D:\mvs\buildtools`（MSVC 14.44.35207 + Windows SDK 10.0.26100），rustc 自动发现，无需额外链接器配置。
- **遗留**：I-002（crates.io 镜像为机器级配置）、I-004（shadcn CLI 生成 `cn` 导入需手工修正）、I-005（3 个未使用 UI 组件）。P0 验收完成。
