# P5-003 · 自动更新（应用 + 核心）与完整性校验

- **阶段**：P5 发布与稳定性（第 3 项）
- **状态**：✅ 完成（2026-12-28；真实端到端 49/49、0 控制台错误、无 FATAL；单测 363 passed；命令 72 → 78）
- **依赖**：P5-001（版本 / 打包基础配置）、P1-001（I-006 核心二进制来源与哈希固定）、P5-002（安装 / 升级生命周期：`--installer-cleanup` 钩子与 `/S /UPDATE /R` 升级通道）
- **关联需求**：`PROJECT_SPEC.md` P5「自动更新（应用 + 核心）」与 I-006「核心在线更新需要更可靠的下载与校验设计（镜像回退 + 官方哈希 / 签名校验），不得仅凭下载成功就执行二进制」。

## 1. 目标

1. **签名密钥与信任根**
   - 更新清单与更新包均须通过内置公钥（Minisign / Tauri signer 兼容 Ed25519）验签；公钥 `src-tauri/keys/updater.pubkey` 入库（`include_str!` 编译进二进制），私钥离线保存于验收目录 `keys/updater.key`（带口令，不入库，`.gitignore` 忽略 `src-tauri/keys/*.key`、`*.key.sig`）。
   - 签名对象：`latest.json`（清单）→ `latest.json.sig`；应用安装包（内嵌于清单 `platforms.windows-x86_64.signature` 并由 `download_app_update` 再次调用 `verify_bytes` 校验同一下载字节）。
2. **更新端点可配置与检查更新**
   - 设置项持久化于 SQLite（`update_settings`）：`endpoint`（默认 `DEFAULT_UPDATE_ENDPOINT = https://github.com/1005349377/LanBridge/releases/latest/download/latest.json`）与 `autoCheck`（默认 `false`，启动后延迟约 6 s 自动检查一次）。
   - 端点校验：仅 HTTPS；仅本机回环（`localhost` / `127.0.0.1` / `::1`）允许 HTTP 且绕过系统代理（`no_proxy()`），便于本地更新源与内网镜像。
   - 清单格式 `{ version, notes?, pubDate?, platforms: { "windows-x86_64": { url, signature, sha256?, size? } }, core?: { version, notes?, urls[], sha256, size? } }`；获取（大小上限、超时）→ 取同地址 `.sig` → Minisign 验签 → 解析；任一失败拒绝更新源并给出可读原因（错密钥、签名篡改、畸形 JSON、缺平台等），核心阶段置 `Error`（不再伪装「尚未检查」）。
   - 清单比较：应用 `semver` 大于当前版本才可用；核心仅当 `installed_sha256 != core.sha256` 才可用（版本相同哈希不同也算可用）；清单无 `core` 时核心 `up_to_date` 并说明「更新源未提供核心更新信息」。
3. **应用更新（下载进度 → 校验 → 安装重启）**
   - `download_app_update`：经回环检查的 HTTP 客户端下载到 `%APPDATA%\com.lanbridge.desktop\updates\app\<file>.part`，完成后原子 rename 为最终文件名；进度事件 `update://state`（节流约 120 ms）；上限 1 GiB；声明大小严格比对；计算 SHA-256 并与清单 / 清单字段比对；对下载字节执行 Minisign 验签；任何一步失败删除暂存并保留原版本。
   - 幂等：同一文件已就绪且哈希一致时直接返回就绪（不重复下载）。
   - `install_app_update`：再次校验暂存文件存在 / 大小 / SHA-256 / 签名（防下载后被替换或删除），通过后以 `CREATE_NEW_PROCESS_GROUP` 启动 `<file> /S /UPDATE /R`；当前实例由安装器 `PREINSTALL` 钩子调用 `lanbridge.exe --installer-cleanup` 经命名事件正常退出（恢复系统代理、清理 TUN、停止核心），安装完成后 `/R` 重启新版本；后台 `child.wait()` 等待安装器退出，非 0 退出码 → `Error`「安装程序异常退出（退出码 N），升级未完成，当前版本保持不变」；成功则延时后 `handle.exit(0)`。
   - 新版本启动时清理遗留暂存目录 `updates/`（`cleanup_stale_staging`，在 `update::load_settings` 之后、托管数据库之前调用；失败仅记录），避免旧安装包长期驻留。
4. **核心在线更新（镜像回退 + 固定校验 + 原子替换 / 回滚）**
   - `download_core_update`：按 `core.urls` 顺序逐个尝试（请求失败、大小不符、SHA-256 不符、版本探测不符均继续下一镜像），所有镜像失败时汇总「核心更新下载失败：N 个镜像均不可用或校验不匹配（镜像 i/N：原因；…）」；候选文件 `updates\core\mihomo-<token>.exe`（`.part` 中转），进度事件含 `sourceIndex` / `sourceTotal`；校验大小 + 官方 SHA-256 + 探测候选版本 `probe_binary_version` 必须等于清单版本；**未通过校验的二进制绝不执行、绝不替换**。
   - 替换：当前核心为安装目录 `<INSTDIR>\mihomo.exe`；核心运行中先 `clear_tun_config_on_core_stop` → `proxy.restore_before_core_stop()` → 停止核心（200 ms 稳定）→ `core_update::apply_candidate`（`mihomo.exe.p5-003.new` / 旧核心 `mihomo.exe.p5-003.bak`）→ 写入 `core_state.json` override（`version / sha256 / appVersion`，camelCase）→ 失效缓存并重新 `inspect_core()`，必须 `Ready` 且版本 / SHA 匹配，否则 `rollback` + 清除 override + 重新探测 + 重启核心；成功则 `finalize`（删除 `.bak`）并重启核心。成功消息「核心已更新到 {ver} 并通过 SHA-256 与版本校验，已重新启动核心」。
   - override 绑定应用版本：仅当 `core_state.json.appVersion == CARGO_PKG_VERSION` 时生效；应用升级后旧 override 失效、随包核心重新成为基准，此时若磁盘核心仍是旧在线更新文件，`inspect_core_resolved` 判为 `checksum_mismatch`（`checksumOk=false`、`available=false`、`version=null`、`sha256`=实际哈希、`message` 说明期望哈希与「出于安全考虑未执行该文件」），不会执行未验证二进制。
5. **界面入口与失败提示**
   - 设置页「应用与核心更新」区块（`AppUpdateSection.tsx`）：更新源（端点输入 + 恢复默认 + 启动后自动检查开关 + 保存）、当前版本 / 最近检查、应用更新卡片（状态徽章、版本 / 发布日期 / 更新说明 / 文件名 / 大小 / SHA-256、检查 / 下载 / 安装按钮与进度条、错误提示）、核心更新卡片（当前核心版本与 SHA-256、可用版本 / 摘要 / 镜像数 / 大小 / SHA-256、下载并替换核心按钮、进度（含镜像 i/N）、结果与失败说明）；所有操作失败均以 `update-action-error` 展示；顶栏更新入口与提示点（`topbar-update-entry` / `topbar-update-dot`）。
   - 并发保护：任意更新操作进行中再次调用 → `AppError::Update("已有更新操作正在进行，请稍候")`；错误统一序列化为「更新错误：…」。
   - 操作守卫：未检查 / 不可用时下载被拒「请先检查更新」/「当前没有可用的应用更新」/「当前没有可用的核心更新」；未就绪时安装被拒「请先下载更新包并通过校验」。
6. **真实端到端验收（本地签名更新源 + 真实安装器）**：生成签名清单夹具与「正确 / 篡改 / 错密钥」更新包与核心镜像，起本地 HTTP 更新源，安装 0.1.0 → 启动 → 检查 / 下载 / 安装 0.1.1 → 升级后校验代理恢复与配置保留 → 核心镜像回退与替换 / 回滚 → 跨重启持久 → 旧 override 失效回退 checksum_mismatch → 自动检查；结束后卸载、还原真实用户 AppData 与系统代理基线。

## 2. 范围

- 做：`src-tauri/src/update/{mod.rs,manifest.rs,verify.rs,core_update.rs}`（新增）、`models/update.rs`（新增）、`commands/update.rs`（新增 6 命令）、`core/paths.rs`（新增应用数据目录解析）、`core/error.rs`（`Update` 变体）、`mihomo/binary.rs`（核心 override / 有效期望 / `checksum_mismatch` 判定 / `probe_binary_version`）、`lib.rs`（模块、设置加载、启动清理、`UpdateManager`、自动检查、命令注册）、`src-tauri/keys/updater.pubkey`、`src-tauri/tests/fixtures/update/*`（验签 / 清单解析测试夹具）、`.gitignore`；前端 `types/update.ts`、`services/tauri.ts`（6 函数）、`hooks/use-update.ts`、`features/settings/AppUpdateSection.tsx`、`SettingsPage.tsx`、`components/layout/TopBar.tsx`；验收产物（`E:/WorkBuddy/2026-12-22-16-51-19/p5-003/`）；文档更新与提交。
- 不做：P5-004 崩溃日志、P5-005 配置迁移、P5-006 安全审查；不接代码签名（Authenticode）；不实现增量 / 差分更新与后台静默安装；核心更新不含 GeoData（另行按需安装）；不改版本号（最终 0.1.0），0.1.1 仅作临时测试包（不入库、不入交付）。

## 3. 实施方案

1. `update/verify.rs`：`UPDATER_PUBKEY`（`include_str!("../../keys/updater.pubkey")`）、`verify_text` / `verify_bytes`（Minisign 验签，失败映射为可读错误）；测试夹具验签通过 / 篡改拒绝 / 错误密钥拒绝。
2. `update/manifest.rs`：`UpdateManifest` / `PlatformAsset` / `CoreManifest` 白名单解析与校验（版本 semver、URL 仅 HTTPS 或回环 HTTP、必需字段、大小上限），字段错误可读提示；测试。
3. `update/mod.rs`：`UpdateSettings` / `UpdateManager` / `UpdateState` 状态机（`AppUpdateState` / `CoreUpdateState` / `UpdatePhase` / `UpdateProgress`），设置读写（DB）、端点校验、清单获取与比较、应用下载 / 校验 / 安装、核心下载（镜像回退）/ 校验 / 替换（调用 `core_update`）/ 回滚、`snapshot`、`spawn_auto_check`、`cleanup_stale_staging`；单测含端点校验、比较规则、清理暂存等。
4. `update/core_update.rs`：`apply_candidate`（`.p5-003.new` → 原子替换、旧文件 `.p5-003.bak`）、`rollback`、`finalize`（删除 `.bak`）与失败不破坏现有核心的单测。
5. `mihomo/binary.rs`：`CORE_STATE_FILE = core_state.json`、`CoreStateOverride`、`effective_expectation`（仅同应用版本生效）、`inspect_core_resolved` 在 checksum 不符时早退为 `checksum_mismatch`、`probe_binary_version`；新增单测。
6. 前端：类型 / 服务 / Query hooks（`["update","state"]` 轮询 + `update://state` 事件订阅合并）/ 设置页区块 / 顶栏入口。
7. 自动化基线：`pnpm check:version`、`pnpm typecheck`、`pnpm build`、`cargo check --lib`（0 warning）、`cargo test --lib`（基线 342 + 新增 21 = 363）。
8. 打包：0.1.0 全量（NSIS + MSI）→ 同步交付目录；临时 0.1.1 构建 NSIS 测试包并签名 → 恢复 0.1.0 与 `Cargo.lock` → 重跑夹具生成。
9. 真实端到端（`p5-003/e2e.mjs`，`prep.mjs` / `restash.mjs` / `make-fixtures.mjs` / `server.mjs` / `cleanup.mjs`）：49 项检查 + 截图。
10. 清理恢复 → 文档 → 提交推送。

## 4. 验收标准

- [x] 更新源仅接受经内置公钥验签的清单；错密钥 / 篡改签名 / 畸形 JSON / 缺平台均拒绝且不产生任何下载或安装副作用。
- [x] 更新端点仅 HTTPS、回环允许 HTTP；端点与自动检查开关持久化；启动自动检查生效。
- [x] 应用更新包校验 SHA-256 + 大小 + Minisign 签名；任一不符拒绝；下载后篡改或删除的暂存文件在安装前被拒。
- [x] 应用更新经真实 NSIS 安装程序完成 0.1.0 → 0.1.1 升级重启；代理恢复基线、配置 / 开机启动保留、暂存目录被新版本启动清理。
- [x] 核心更新按镜像顺序回退；全部失败给出逐镜像原因且原核心 / 进程 / 代理不变；版本探测不符放弃更新；成功替换落盘、override 生效、核心重启、代理恢复。
- [x] 核心在线更新跨重启持久；应用版本变化后旧 override 失效并按随包基准判为 `checksum_mismatch` 且不执行该文件。
- [x] 单测、类型检查、构建、打包与清理还原全部通过。

（以上均已在 2026-12-28 真实验收中通过，见下）

## 5. 单测（新增 21 项，共 363 passed / 0 failed）

- `update::verify`（5）：合法清单 / 安装包验签通过、内容篡改拒绝、错误公钥 / 错误密钥签名拒绝、空签名拒绝。
- `update::manifest`（7）：完整清单解析、缺失字段、非法版本、非 HTTPS 非回环 URL、缺平台 / 缺核心字段、大小上限、可选字段缺省。
- `update::mod`（4）：默认设置与端点回退、端点校验（HTTPS / 回环 HTTP / 非法 scheme / 非法 URL）、版本比较与核心哈希比较规则、`cleanup_staging_dir_removes_leftover_updates_only_when_present`（不存在时静默、存在时整体删除且保留兄弟文件）。
- `update::core_update`（3）：`apply_then_finalize_replaces_core_and_removes_backup`、`rollback_restores_previous_core`、`apply_failure_leaves_existing_core_untouched`。
- `mihomo::binary`（8，含 P5-002 新增 2）：override 生效与失效、`checksum_mismatch` 判定（含版本为 null / 不执行）、路径优先级、版本探测等。

## 6. 端到端验收（2026-12-28，`p5-003/`）

- **结果**：**49 / 49 通过、0 控制台错误、无 FATAL**（`p5-003/results.json`、`logs/e2e.log`；二轮最终运行，使用修复后重新构建的 0.1.0 与 0.1.1 测试包）。
- **夹具**（`make-fixtures.mjs` → `fixtures/`）：真实随包 `mihomo.exe` 末尾追加 `P5-003-CORE-UPDATE-FIXTURE-PAYLOAD-v1.19.35` 得到 `mihomo-padded.exe`（61,185,067 B、SHA-256 `6b77673d…c464f799`、`-v` 输出 `Mihomo Meta v1.19.35`，与随包 `ae3ac5ff…` 不同）；`mihomo-padded-b.exe`（同大小不同哈希）、`bogus-core.bin`、0.1.1 安装包副本 / 篡改副本；12 个场景清单（`ok` / `up-to-date-011` / `up-to-date-no-core` / `missing-windows` / `app-sha-mismatch` / `app-sig-mismatch` / `app-size-mismatch` / `core-all-fail` / `core-version-mismatch` / `wrong-key` / `bad-json` / `tampered-sig`），全部经 `updater.key` 或 `fixture.key` Minisign 签名；本地更新源 `server.mjs`（端口 18080，限速 + 截断 + 404 镜像 + 请求日志）。
- **用例分组**：
  - **A 基线**（1 项）：无进程、端口空闲、无安装目录 / 快捷方式 / 卸载项 / Run 值、测试 AppData 全新（真实数据已暂存）、系统代理基线一致。
  - **B 安装基线**（1 项）：静默安装 0.1.0，版本资源与卸载项 0.1.0。
  - **C 启动与设置**（7 项）：启动 + 事件探针；初始状态（默认端点、Idle、核心随包哈希、无 `core_state.json`）；未检查守卫文案；端点校验 3 种非法输入；保存回环端点并持久化 SQLite；配置 / 启动核心 / 开机启动 / 代理接管；UI 初始态（徽章、顶栏点无、无横向溢出）。
  - **D 签名清单拒绝**（7 项）：`wrong-key`（含 `.sig` 请求记录、核心阶段 Error「未获取到更新清单，暂时无法检查核心更新」、下载被拒「请先检查更新」）；UI 失败面板；`tampered-sig`；`bad-json`；`missing-windows`；`up-to-date-no-core`（应用「当前已是最新版本（v0.1.0）」且消息仅 1 条、核心「更新源未提供核心更新信息」）；环境未变。
  - **E 应用更新**（10 项）：`ok` 清单可用（v0.1.1 / notes / pubDate / 文件名 / 大小 / SHA-256、核心 v1.19.35 / 哈希 / 3 镜像）；UI 可用（顶栏点出现、无兜底重复消息）；SHA 不一致拒绝「安装包 SHA-256 与清单不一致，已拒绝该更新包」；签名不一致拒绝「安装包签名校验失败，已拒绝该更新包」；大小不一致拒绝「安装包大小与清单不一致（预期 N+100 字节，实际 N 字节），已拒绝该更新包」；下载进度（轮询 + 事件含 downloading 与 0<percent<100）；就绪（文件大小 / SHA 一致、幂等且只请求 1 次）；UI 就绪；篡改已下载文件后安装被拒「更新包内容已变化（SHA-256 不匹配），已拒绝执行」且文件删除、未安装；删除已下载文件后安装被拒「更新包已不存在，请重新下载」→ 重下就绪。
  - **F 应用安装升级**（5 项）：`install_app_update` → 0.1.1、单一进程、无调试端口、安装器清理日志 `purge_autostart=false signaled=true` / `result: ok` / 无强杀；代理回基线、状态文件清除、卸载项 0.1.1、Run 保留、配置与订阅文件哈希不变、DB 保留；新版本启动清理 `updates/` 且无 `core_state.json`；调试启动 0.1.1 复检（配置保留、核心回随包基准、`coreInfo.status=ready`）；UI 正常。
  - **G 核心在线更新与持久化**（16 项）：启动核心 + 代理接管；`core-all-fail`（3 镜像依次「HTTP 404」「SHA-256 与清单不一致」「大小与清单不一致（预期 61185067，实际 524288）」，原核心 / 进程 / 代理不变、无残留）；UI 失败；`core-version-mismatch`（清单 v1.19.36 / 实际 v1.19.35 →「候选核心版本与清单不一致…已放弃更新，原核心保持不变」）；UI 可用；正常更新（镜像 1/2 各 1 次失败、镜像 3 成功；进度 `sourceIndexesSeen=[1,2,3]`、`sourceTotal=3`；事件含 downloading / updated）；落盘（Updated、`installedVersion/installedSha256/expectedVersion`、消息「核心已更新到 v1.19.35 并通过 SHA-256 与版本校验，已重新启动核心」、`core_state.json={version:"v1.19.35",sha256:paddedSha,appVersion:"0.1.1"}`、无 `.p5-003.bak/.new`、暂存空、`inspect_core` ready / checksumOk / 版本 / 哈希 / 大小一致）；核心重启（1 进程、ready、4 端口、代理回基线、状态文件删）；UI 已更新（核心消息仅 1 条）；再次检查均 UpToDate 且守卫文案正确；UI 均最新；重启后 override 持久（Idle、ready、paddedSha、staging 清理、`core_state.json` 在）；`start_mihomo` 后 ready、四端口、UI 显示 paddedSha；把 `core_state.json` 的 `appVersion` 改为 0.1.0 重启 → `checksum_mismatch`（`checksumOk=false`、`available=false`、`expectedVersion=v1.19.35`、`sha256=paddedSha`、`version=null`、`binarySizeBytes=PADDED_SIZE`、消息含期望哈希与安全说明）；恢复 override 后 ready；`autoCheck=true` 重启后初始 `lastCheckedAtMs=null`、≤25 s 内自动请求 `/latest.json` + `.sig` 并 UpToDate（v0.1.1 / v1.19.35）、UI 自动变已最新、勾选保持、顶栏点不显示；关闭应用后回基线（0.1.1、mihomo.exe=paddedSha）。
  - **Z**：全程 0 控制台错误（Runtime.exceptionThrown / console.error）。
- **截图**（10 张）：初始设置、坏签名失败、发现更新、更新就绪、升级后设置、核心失败、核心可用、核心已更新、核心重启后设置、自动检查已是最新。
- **首轮发现并修复**：(1) `up_to_date` 阶段应用区块同时渲染专属消息与兜底消息（重复两条）→ 兜底排除 `up_to_date` / `available`，端到端新增 `appMessageCount` / `coreMessageCount` 断言；(2) 核心更新说明含字面量反引号 `` `-v` `` → 改为纯文本 `-v`。修复后重建 0.1.0 与 0.1.1 并重跑，49/49 通过。
- **清理与还原**：`cleanup-report.json` `ok:true`；真实 Roaming 16 / 16 文件 SHA-256 与 `appdata-manifest.json` 一致、Local 完整、备份副本完整；系统代理 5 项回到基线、Run / StartupApproved（空键）/ HKCU·HKLM 卸载项 / `Software\LanBridge` / 快捷方式 / 安装目录均无残留；无 `lanbridge` / `mihomo` 进程与测试端口占用；用户 Clash 进程 `clash-verge:27080`、`verge-mihomo:49888` 未受影响；恢复数据中无 `core_state.json` 与 `updates/` 暂存。

## 7. 自动化基线（最终代码状态）

- `pnpm check:version`：三处 0.1.0 一致（0.1.1 仅临时构建时出现，已恢复；`Cargo.lock` 无 0.1.1 残留）。
- `pnpm typecheck` exit 0；`pnpm build` exit 0（`baseline-frontend.log`）。
- `cargo check --lib` exit 0、0 warning（`baseline-cargo-check.log`）。
- `cargo test --lib` **363 passed / 0 failed**（`baseline-cargo-test.log`）。
- `pnpm tauri build`（0.1.0，NSIS + MSI）exit 0（`tauri-build-010.log`）；临时 0.1.1 NSIS 构建 exit 0（`tauri-build-011.log`）。

## 8. 交付产物（`E:/WorkBuddy/2026-12-22-16-51-19/package/`，已替换 P5-002 旧构建）

- `LanBridge_0.1.0_x64-setup.exe` 22,866,767 B SHA-256 `3ee8cbbb5b05056e45b952fb27d0c62eb4a3a9e67015f016bef637853ddb19b4`
- `LanBridge_0.1.0_x64_zh-CN.msi` 33,222,656 B SHA-256 `eb1e5383a269c17ce6d1f564353badd7ddef36b03a0a4cd1062c3322f739220f`
- 0.1.1 测试包仅存验收目录 `p5-003/pkgs/011/`（22,853,883 B，SHA-256 `8d6e6ff6…4d4a37`，不入库、不入交付）。
- 验收目录另含：`prep.mjs` / `restash.mjs` / `make-fixtures.mjs` / `server.mjs` / `e2e.mjs` / `cleanup.mjs`、`keys/`（私钥，不入库）、`fixtures/`、`logs/`、截图、各基线日志。

## 9. 边界与遗留

- **I-036**：核心在线更新以 `core_state.json` 绑定应用版本；应用后续升级后该 override 失效，随包核心重新作为基准，若磁盘仍是在线更新过的核心，`inspect_core` 会判为 `checksum_mismatch`（不执行），需再次执行核心更新（或新版本安装包直接收录该核心）。实际发布时应在清单 `core` 与新版本随包核心之间保持一致，或新版本发布同时提供同哈希核心清单。
- **无 Authenticode 代码签名**：安装包仅有 Minisign 更新签名（Tauri updater 校验），SmartScreen 仍可能提示未知发布者（承 P5-001 边界，P5-006 审查范围）。
- **核心更新原子性边界**：替换过程中断电 / 强杀可能残留 `.p5-003.new` / `.p5-003.bak`；下次 `inspect_core` 以实际 `mihomo.exe` 哈希判定，校验不符则拒绝执行而不自动回滚（需重新获取）。
- **更新清单来源**：默认端点指向 GitHub Releases 最新 `latest.json`，清单与更新包的实际下载受 I-006 所述网络环境限制；镜像回退仅用于核心二进制 `core.urls`，应用安装包 URL 为单一地址。
- **核心更新不重启应用**：仅重启核心；若系统代理原由本应用接管，替换期间先恢复再在核心重启后由既有逻辑重新接管（端到端已验证代理回基线 / 重新接管）。
