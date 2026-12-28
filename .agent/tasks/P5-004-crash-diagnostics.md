# P5-004 · 崩溃日志与稳定诊断

- **阶段**：P5 发布与稳定性（第 4 项）
- **状态**：✅ 完成（2026-12-28；真实端到端 24/24、无 FATAL；单测 372 passed；命令 78 → 81）
- **依赖**：P1-005（核心日志与前端集成）、P3-007-A（诊断导出白名单与 `%USERPROFILE%` 替换）
- **关联需求**：`PROJECT_SPEC.md` P5「崩溃日志与稳定性诊断」；I-011（应用操作日志尚未实现，本任务先接入崩溃与稳定性记录）。

## 1. 目标

1. **崩溃日志存储（JSON Lines，脱敏、限额、轮转）**
   - 位置：`<app_data>/logs/crash.log`，每行一条 `CrashRecord`（camelCase）：`timestampMs / kind / source / appVersion / summary / location / detail`。
   - 轮转：`crash.log` 超过 512 KiB（`MAX_CRASH_LOG_BYTES`）时轮转为 `crash.log.1`，仅保留 1 份备份（`rotate_logs`，先删旧备份再 rename）。
   - 单条限额：`summary` ≤ 400 字符（单行化）、`location` ≤ 240 字符、`detail` ≤ 3000 字符、整条 ≤ 32 KiB；读取上限 4 MiB。
   - 脱敏：写入前 `sanitize_log_line`（去 ANSI、凭据键值 / URL 凭据 / Bearer Token 脱敏）再截断；`normalize_record` 对读取结果再做幂等脱敏与限额，旧 / 手改文件也安全。
2. **记录来源**
   - `rust_panic`（source `rust`）：`crash::install_panic_hook()` 在 `lib.rs::run` 辅助模式分支之后、`tauri::Builder` 之前安装；`PANIC_RECORDING` 原子保护防重入，`WRITE_LOCK.try_lock()` 非阻塞（panic 期间不阻塞）；超长 payload 安全截断；辅助模式（`--installer-cleanup` / `--lanbridge-tun-helper`）不安装 hook、不写崩溃记录。
   - `startup_failure`（source `rust`）：数据目录解析失败 → `record_startup_failure_default`（沿用默认目录）；`Database::open` 失败 → `record_startup_failure(&data_dir, "open_database", &err)`，`location = "启动阶段：open_database"`。
   - `core_unexpected_exit`（source `core`）：`mihomo/process.rs::finish_process` 检测到非用户主动停止的退出时调用 `crash::record_core_unexpected_exit`；`summary` 含退出说明，`detail = "退出码：N（或 无（被强制终止））" + "\n退出前最近日志：\n- …"`（读取 `mihomo/core.log` 末尾若干行并脱敏）；手动 `stop_mihomo` 不记录；`RUNTIME_BASE` 未登记（辅助模式等）不记录。
   - 前端（source `webview`）：`window` `error` → `frontend_error`；`unhandledrejection` → `frontend_rejection`；React 错误边界 / 路由错误边界 → `frontend_render_error`；bootstrap 挂载 / 渲染失败 → `frontend_bootstrap_error`。
3. **前端上报与限流**
   - `crash::FrontendRateLimiter`：同 `kind|summary` 10 秒内重复 → 丢弃（`recorded=false`，`reason="相同错误在短时间内重复出现，已忽略"`）；单次应用会话上限 20 条 → 丢弃并给出原因；非法 kind → `不支持的前端错误类型`；空消息 → `错误消息为空`；`clear_logs` 重置限流器。
   - 前端 `crash-reporter.ts` 侧另有轻量去重（10 s 同签名）与会话上限 30 条、`sendReport` 失败静默；`installGlobalCrashHandlers()` 幂等且仅 Tauri 运行时生效。
4. **界面**
   - 日志页新增崩溃区块 `CrashLogSection`：条目（时间、类型 / 来源徽章、版本、摘要、位置、可展开详情）、空态、清空（二次确认、8 秒自动收起、空态禁用）、手动刷新、`readError` / `truncated` / `invalidLines` 提示、限额说明。
   - 全局 `ErrorBoundary`（「界面渲染出现异常」，重试渲染 / 重新加载界面）与路由 `RouteErrorBoundary`（`errorElement`，捕获页面组件 / loader 渲染异常并上报 `frontend_render_error`，展示「页面渲染出现异常」）。
   - `main.tsx` 启动失败：`#root` 缺失 → 上报 `frontend_bootstrap_error` 并在 `body` 渲染静态回退页（`data-testid="bootstrap-fallback"`、`#lanbridge-bootstrap-fallback`），不再重抛（避免重复记录为 `frontend_error`）；`createRoot().render` 抛错 → 上报并在容器内渲染回退页。
5. **诊断导出与重置**
   - `export_diagnostics` 新增第 10 段 `[崩溃与稳定性]`：路径（`%USERPROFILE%` 替换）、计数、文件大小 / 备份 / 上限、各类型计数、最近 10 条记录（时间、类型中文标签、来源中文标签、版本、摘要、位置、详情单行化 + 脱敏 + 用户路径替换 + 截断 300 字）；`DIAGNOSTIC_CRASH_LIMIT = 10`；原「最近核心日志」顺延第 11 段、「[说明]」第 12 段。
   - `reset_app_data("all")` 删除 `logs/`（含 `crash.log` / `crash.log.1`）；`reset_app_data("config")` 保留崩溃日志。
   - 新增 3 个 IPC 命令：`get_crash_log_report`、`clear_crash_log`、`record_frontend_error`（命令 78 → 81）。

## 2. 范围

- 做：`src-tauri/src/crash/mod.rs`（新增）、`models/crash.rs`（新增）、`commands/crash.rs`（新增 3 命令）、`lib.rs`（模块、panic hook 安装、`set_runtime_base_dir`、命令注册）、`mihomo/process.rs`（核心异常退出记录）、`maintenance/diagnostics.rs`（第 10 段）、`maintenance/reset.rs`（`all` 清 `logs/`）、`core/error.rs`（如有新增变体）；前端 `types/crash.ts`、`services/tauri.ts`（3 函数）、`utils/crash.ts`、`utils/crash-reporter.ts`、`hooks/use-crash-log.ts`、`components/ErrorBoundary.tsx`、`components/RouteErrorBoundary.tsx`、`app/router.tsx`、`main.tsx`、`features/logs/CrashLogSection.tsx`、`LogsPage.tsx`、`components/layout/nav-items.ts`、`features/settings/SettingsPage.tsx`、`features/settings/DataMaintenanceSection.tsx`；`README.md`；验收产物（`E:/WorkBuddy/2026-12-22-16-51-19/p5-004/`）；文档更新与提交。
- 不做：应用操作日志（I-011 仍保留）、崩溃报告远程上传 / 遥测、符号化原生栈、P5-005 配置迁移、P5-006 安全审查；不改版本号（保持 0.1.0）。

## 3. 实施方案

1. `models/crash.rs`：`CrashRecord` / `CrashLogReport` / `FrontendErrorInput` / `RecordFrontendOutcome` 等白名单序列化模型（camelCase）。
2. `crash/mod.rs`：常量、`sanitize_log_line`、`normalize_record`、`panic_record`、`startup_failure_record`、`core_exit_record`、`frontend_record`、`record_frontend_error_with_limiter`、`record_*`、`append_record` / `append_record_with`、`rotate_logs`、`read_report`（`DEFAULT_REPORT_LIMIT = 50`、`MAX_REPORT_LIMIT = 200`，时间倒序，`truncated` / `invalidLines` / `readError`）、`clear_logs`、`install_panic_hook` / `build_panic_hook`、`set_runtime_base_dir`、`FrontendRateLimiter`。
3. `commands/crash.rs`：`get_crash_log_report(limit)`（默认 50、上限 200）、`clear_crash_log`、`record_frontend_error(input)`（前端 API kind：`error` / `unhandled_rejection` / `render_error` / `bootstrap_error`）。
4. `lib.rs`：安装 panic hook；`crash::set_runtime_base_dir(data_dir)`；`Database::open` 失败写入 `startup_failure`；注册 3 命令。
5. `mihomo/process.rs`：`finish_process` 对非手动停止记录 `core_unexpected_exit`。
6. `maintenance/diagnostics.rs`：`DiagnosticsInput.crash_log`、`[崩溃与稳定性]` 段；`maintenance/reset.rs`：`all` 清 `logs/`。
7. 前端：类型 / 服务 / 工具 / hooks / 错误边界 / 路由 `errorElement` / `main.tsx` 启动兜底 / 日志页崩溃区块 / 导航与设置页文案 / README。
8. 自动化基线：`pnpm check:version`、`pnpm typecheck`、`pnpm build`、`cargo check --lib`（0 warning）、`cargo test --lib`（基线 363 → 372）。
9. 打包 0.1.0（NSIS + MSI）→ 同步交付目录。
10. 真实端到端（`p5-004/e2e.mjs`，`prep.mjs` / `restash.mjs` / `cleanup.mjs`）：A~N + Z 共 22 项检查 + 截图。
11. 清理恢复 → 文档 → 提交推送。

## 4. 验收标准

- [x] 崩溃日志位于 `<app_data>/logs/crash.log`（JSONL），写入前脱敏、单条与文件限额、512 KiB 轮转 1 份备份。
- [x] Rust panic、启动失败（数据库打开失败）、核心异常退出（非手动停止）均写入对应记录；手动停止与辅助模式不写入。
- [x] 前端未捕获错误、未处理 Promise 拒绝、组件渲染错误、启动失败均上报；同签名 10 s 去重、会话上限生效且可解释。
- [x] 全局错误边界与路由错误边界捕获渲染异常并展示可读回退界面，应用不白屏；`#root` 缺失时渲染静态回退页。
- [x] 日志页展示 / 展开 / 刷新 / 清空崩溃记录（二次确认）；诊断导出包含 `[崩溃与稳定性]` 段且不含用户路径与凭据；`config` 重置保留、`all` 重置清空。
- [x] 单测、类型检查、构建、打包与清理还原全部通过。

## 5. 单测（新增 9 项，共 372 passed / 0 failed）

- `crash::tests`（9）：记录规范化与限额（摘要单行化、位置 / 详情截断、空字段）、脱敏（ANSI 清除、凭据键值 / URL 凭据 / Bearer）、`normalize_record` 幂等、JSONL 追加与损坏行统计（`invalidLines`）、读取上限与 `limit` 行为（时间倒序、`truncated`、`totalEntries`）、`clear_logs` 删除当前与备份并重置限流器、轮转（512 KiB 限制、仅保留 1 份 `crash.log.1`：第 3 条轮转 → 第 4 条不轮转 → 第 5 条再轮转淘汰旧备份，`read_report` 返回 3 条倒序）、前端限流（同签名 10 s 去重、20 条会话上限、非法类型 / 空消息拒绝、清空后重置）、panic 记录构造与重入 / 非阻塞锁。
- 既有测试更新：`maintenance::diagnostics::tests` 期望字符串适配新段（详情脱敏后缩进保留为 2 空格）。

## 6. 端到端验收（2026-12-28，`p5-004/`）

- **结果**：**24 / 24 通过、0 失败、无 FATAL**（`p5-004/results.json`、`logs/e2e.log`；最终运行使用修复后重新构建的 0.1.0 安装包，setup 22,874,925 B SHA-256 `9f9a8e2d…c261`）。
- **真实环境**：真实 NSIS 0.1.0 静默安装 → 全新测试 AppData → 真实 Mihomo v1.19.35 核心 → 真实系统代理基线（`127.0.0.1:7897`）→ 结束后卸载并 `cleanup.mjs` 还原真实用户数据与系统代理。
- **用例分组**：
  - **A 基线**（1 项）：无 `lanbridge` / `mihomo` 进程、核心端口与 9222 空闲、无安装目录 / 快捷方式、测试 AppData 全新（真实数据已暂存）。
  - **B 安装**（1 项）：静默安装 0.1.0（含 P5-004），版本资源 `0.1.0`。
  - **C 崩溃记录与前端上报**（8 项）：首次启动 `get_crash_log_report` 路径 `<app_data>\logs\crash.log`、0 条、无落盘文件（C1）；日志页「崩溃与稳定性」空态、路径、总数 0 条、清空按钮禁用、无横向溢出（C2）；真实 `setTimeout` 抛错 → `frontend_error`/`webview`，摘要脱敏 `token=***`、原始文件无明文（C3）；真实未处理 Promise 拒绝 → `frontend_rejection`，摘要「未处理的 Promise 拒绝：…」且 `password` 脱敏（C4）；10 秒内重复拒绝被前端 + 后端去重，总数保持 2（C5）；直接 IPC 上报校验：位置拼接 `source:line:column`、栈脱敏、重复被拒、非法类型「不支持的前端错误类型」、空消息「错误消息为空」、超长消息 / 栈截断（摘要 401 字符 / 详情 2001 字符上限内）、原始文件无明文（C6）；真实页面渲染异常（运行时覆盖 `Date.prototype.getFullYear` 抛错后导航到日志页 → `CrashLogSection` 渲染 `formatDateTime` 抛错）→ 路由错误边界展示「页面渲染出现异常」回退界面 + 上报 `frontend_render_error`（摘要「组件渲染失败：E2E模拟页面渲染异常」、详情含「组件栈：」与路由边界说明），恢复原型并 `Page.reload` 后应用恢复正常（C7）；真实启动失败（`Page.addScriptToEvaluateOnNewDocument` 持续删除 `#root`）→ 仅新增 1 条 `frontend_bootstrap_error`（摘要「前端启动失败（mount）：未找到挂载节点 #root，无法启动 LanBridge 前端」、`location=null`、详情含消息），body 渲染静态回退页 `[data-testid="bootstrap-fallback"]`「LanBridge 界面启动失败」+ `[data-bootstrap-message]` 完整消息；移除注入刷新后恢复（C8）。
  - **D 核心异常退出与手动停止**（2 项）：导入 profile（`mixed-port: 7893`、`log-level: info`、`find-process-mode: always`）→ 启用 → 启动核心就绪 → 强杀 `mihomo` → 新增 `core_unexpected_exit`/`core`、`appVersion=0.1.0`、详情以「退出码：」开头且核心日志非空时含「退出前最近日志：」（D1）；重启后 `stop_mihomo` 手动停止不新增记录（7 → 7），首条仍为核心异常退出（D2）。
  - **E 诊断导出**（1 项）：`export_diagnostics` 含 `[崩溃与稳定性]`、路径替换为 `%USERPROFILE%\AppData\Roaming\com.lanbridge.desktop\logs\crash.log`、`崩溃记录总数：7`、「最近记录（按时间倒序）：」、五类中文标签（前端未捕获错误 / 未处理 Promise 拒绝 / 前端渲染错误 / 前端启动失败 / 核心异常退出）、`详情=退出码：`、不含 `C:/Users/Administrator` 与全部测试凭据。
  - **F 日志页真实数据**（1 项）：点击「刷新」后条目数 = 接口返回数 = 7、总数字样「7 条」、展示日志路径；首条核心异常退出（警示标签 + `Mihomo 核心` + `v0.1.0`）；前端错误 / 拒绝 / 渲染错误 / 启动失败均按中文标签展示；展开详情可见「退出码：」；无横向溢出；截图 `03-ui-logs-crash-entries.png`。
  - **G / H 重置与清空**（2 项）：`reset_app_data("config")` 保留 7 条与 `logs/crash.log`（G1）；日志页清空二次确认：首次点击出现「确认清空 / 取消」，取消不清空（仍 7 条）；再次点击并确认后 UI 空态与 0 条、接口 0 条、`crash.log` / `crash.log.1` 均删除（H1；截图 `04-ui-logs-crash-cleared.png`）。
  - **I 前端会话上限与清空重置限流器**（2 项）：清空后连续 21 条不同错误前 20 条 `recorded=true`、第 21 条 `recorded=false` 且原因含「上限」「20」、文件 20 条且无 `capsecret` 明文（I1）；`clear_crash_log` 返回 0 条并重置限流器，之后再次上报 `recorded=true`、总数 1（I2）。
  - **J 全部重置**（1 项）：`reset_app_data("all")` 后接口 0 条、`crash.log` / `crash.log.1` 不存在；重置后新上报 `recorded=true`、总数 1、文件重建；限流器随清空重置（J1）。
  - **K 辅助模式不写崩溃日志**（1 项）：`--installer-cleanup` 关闭应用后进程 / 端口释放；再次以辅助模式运行退出码 0，`crash.log` 大小 / mtime / 条数均不变（K1）。
  - **L 启动失败写盘**（1 项）：写入损坏 `lanbridge.db`（非 SQLite 文本含 `startupsecret`）并删除 `-wal` / `-shm` → 启动退出码非 0（1）；仅新增 1 条 `startup_failure`/`rust`、`location=启动阶段：open_database`、摘要非空、`detail=null`、原始文件无 `startupsecret` 且无 `rust_panic`。
  - **M 删除损坏 DB 后重启**（1 项）：全新数据库正常启动；崩溃日志保留 2 条（`startup_failure` + 重置后 `frontend_error`）；日志页 2 条、首条「启动失败」「Rust 后端」、总数 2 条、无横向溢出（截图 `05-ui-logs-crash-startup-failure.png`）。
  - **N / Z**：关闭应用无残留进程 / 端口、系统代理回到基线（N1）；测试期间页面异常计数 5 条（均为故意触发的脚本错误 / 拒绝 / 渲染错误 / 启动失败，Z1 预期 `>= 2`）。
- **截图**（5 张）：`01-ui-logs-crash-empty.png`、`02-ui-render-error-fallback.png`、`03-ui-logs-crash-entries.png`、`04-ui-logs-crash-cleared.png`、`05-ui-logs-crash-startup-failure.png`。
- **端到端发现并修复**：
  1. **产品缺陷（`main.tsx`）**：`#root` 缺失时 `bootstrap()` 上报 `bootstrap_error` 后又 `throw error`，同一启动失败被全局 `error` 监听记为第二条 `frontend_error`，且页面空白。修复：不再重抛；`renderBootstrapFallback` 在 `#root` 缺失时把静态回退页挂到 `document.body`（`div#lanbridge-bootstrap-fallback`，含 `data-testid="bootstrap-fallback"` / `[data-bootstrap-message]`）。修复后 C8 通过。
  2. **产品缺陷（`lib.rs` 启动失败重复记录）**：`Database::open` 失败时写入 `startup_failure` 后向 Tauri `setup` 返回 `Err`，Tauri 触发 setup panic 被 panic hook 再记为一条 `rust_panic`（同一次启动失败 2 条记录 + panic 堆栈输出）。修复：数据目录解析 / 数据库打开失败时记录 `startup_failure` 后 `eprintln!` 可读错误并以退出码 1 结束进程（不返回 `Err` 触发 panic）；同时移除不再使用的 `AppError` 导入。修复后 L1 / M1 通过。
  3. **验收脚本**：`D2` 之后记录数应为 7（D1 新增 1 条）而脚本沿用 6；J1 在断言时（已重新上报后）才检查 `crash.log` 不存在（应提前捕获）；F1 未刷新——崩溃区块按设计不自动轮询，已改为先点击「刷新」按钮再校验（同时验证手动刷新）。均为脚本修正。
- **清理与还原**：`cleanup-report.json` `ok:true`（`hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`）；真实 Roaming 16 / 16 文件 SHA-256 与清单一致、Local 完整；系统代理 5 项回基线、Run / StartupApproved / 卸载项 / `Software\LanBridge` / 快捷方式 / 安装目录均无残留；无 `lanbridge` / `mihomo` 进程与端口占用；用户 Clash 进程 `clash-verge:27080`、`verge-mihomo:49888` 未受影响。

## 7. 自动化基线（最终代码状态）

- `pnpm check:version`：三处 0.1.0 一致（`baseline-check-version.log`）。
- `pnpm typecheck` exit 0（`baseline-typecheck.log`）；`pnpm build` exit 0（`baseline-frontend.log`）。
- `cargo check --lib` exit 0、0 warning（`baseline-cargo-check.log`）。
- `cargo test --lib` **372 passed / 0 failed**（`baseline-cargo-test.log`，57.06 s）。
- `pnpm tauri build`（0.1.0，NSIS + MSI）exit 0（`build.log`）。

## 8. 交付产物（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换 P5-003 旧构建）

- `LanBridge_0.1.0_x64-setup.exe` 22,874,925 B SHA-256 `9f9a8e2d10b5b1c38e892ce246db692f73cfe2ffc67376c1615e450a8be3c261`
- `LanBridge_0.1.0_x64_zh-CN.msi` 33,251,328 B SHA-256 `e162a8d24d9af200b00fe4070bae9f606fa2725a002cb8036a05f96f4b03ef63`
- 验收目录 `p5-004/` 另含：`prep.mjs` / `restash.mjs` / `cleanup.mjs` / `e2e.mjs` / `read-proxy.ps1`、`install/`、`logs/`、截图、基线日志、`results.json`、`cleanup-report.json`。
- **未重新发布**：GitHub Release `v0.1.0` 仍为 P5-003 构建（README 下载表保留其校验值并已注明）；新构建待后续版本发布，或经确认后覆盖 Release 资产 / 新建 Release。

## 9. 边界与遗留

- **I-011**：应用操作日志（操作审计、日志级别筛选 / 导出）仍未实现；日志页已接入崩溃与稳定性记录。
- **崩溃日志覆盖范围**：Rust 侧仅覆盖 panic hook、启动失败（数据目录 / 数据库）、Mihomo 核心非手动退出、前端主动上报；不捕获原生崩溃（Dump / WER）、不覆盖辅助模式（`--installer-cleanup` / `--lanbridge-tun-helper`）与安装 / 卸载过程；不做远程上传。
- **前端上报限流**：同 `kind|summary` 10 秒去重 + 单会话 20 条（后端）与前端 30 条轻量上限；被丢弃的上报不落盘，仅返回原因。
- **崩溃区块不自动轮询**：按设计仅在进入页面与点击「刷新」时读取，清空需二次确认（8 秒自动收起）。
- **启动失败退出方式**：数据目录 / 数据库失败时写入 `startup_failure` 后直接以退出码 1 结束（不弹界面、不触发 Tauri 退出清理），避免二次 panic 记录；安装器仅感知非 0 退出。
- **崩溃日志读取**：单文件上限 4 MiB 读取，超过时回报 `readError` 而不加载；损坏行计入 `invalidLines` 并跳过。
- **诊断导出**：崩溃段仅含最近 10 条（详情单行、脱敏、`%USERPROFILE%` 替换、截断 300 字），不导出完整文件。
- **下一次发布**：需重新生成 `latest.json` 并发布新版本（含本构建）；`README` 下载表哈希届时同步更新。
