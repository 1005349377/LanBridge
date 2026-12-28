# P5-005 · 配置迁移与升级兼容

- **阶段**：P5 发布与稳定性（第 5 项）
- **状态**：✅ 完成（2026-12-28；真实端到端 39/39、0 控制台错误、无 FATAL；单测 384 passed；命令 81 不变）
- **依赖**：P2-001（SQLite 数据层与内嵌迁移）、P3-007（备份恢复与数据维护）、P5-002（安装 / 升级 / 卸载生命周期）
- **关联需求**：`PROJECT_SPEC.md` P5「配置迁移与升级兼容」；`AGENTS.md` 6.3「重要配置变更前备份，校验失败保留上一个可用版本」

## 1. 目标

1. **数据版本标记**：`<app_data>/data_version.json`（camelCase，反序列化不拒绝未知字段）：`dataVersion`（u32）、`schemaVersion`（i64）、`appVersion`、`updatedAtMs`；`CURRENT_DATA_VERSION = 1`。启动时在 `Database::open` 之前校验：`dataVersion > 1` → 拒绝启动并退出码 1（提示升级，**不写任何数据 / 不写崩溃日志 / 不备份**）；`dataVersion == 0`、`schemaVersion < 0`、`appVersion` 为空 / >64 字符 / 含控制字符、非 JSON、未知字段类型错误 → 视为损坏标记，同样拒绝启动且原样保留文件；文件不存在视为旧版数据。
2. **迁移前备份**：需要迁移（存在待执行 schema 迁移或 `dataVersion < 1`）且非全新安装（无标记且无 `lanbridge.db`）时，在 `Database::open` 之前创建 `<app_data>/backups/migrations/pre-migration-<毫秒>/`（同毫秒冲突递增）：复制 `lanbridge.db`（存在 `-wal` / `-shm` 一并复制）与 `custom/override.yaml`，写 `manifest.json`（`fromDataVersion` / `toDataVersion` / `fromSchemaVersion` / `toSchemaVersion` / `appVersion` / `createdAtMs` / `files`）；写失败清理半成品并中止启动（记录 `startup_failure`，阶段 `data_migration`）；仅保留最近 3 份（`MAX_MIGRATION_BACKUPS = 3`，按目录名时间戳倒序清理）；全新安装不创建备份目录。
3. **数据迁移步骤表**：`DATA_MIGRATIONS: &[DataMigration]`（`to_version` / `name` / `apply: fn(&Path) -> Result<(), String>`），当前 `0001_base` 为空操作占位（数据布局与 0.1.0 一致，仅补写标记）；`run_data_migrations_until` 按 `to_version` 严格递增执行、失败即停并返回 `MigrationFailed { step, message }`；步骤要求幂等。数据库 schema 迁移仍由 `Database::open` 事务执行（`migrations::pending_versions` / `applied_schema_version` / `latest_supported_version` 供启动检查复用）。
4. **写回标记 `compat::finalize_startup(data_dir, schema_version)`**：仅当 `dataVersion` / `schemaVersion` / `appVersion` 与现有有效标记不同（或标记缺失 / 损坏）时原子写（`data_version.json.tmp` → rename）；不满足时**不重写**（重启 `updatedAtMs` 不变）；写入失败仅 `eprintln!`，不阻断启动。
5. **兼容层（前进兼容 / 宽容读取，不改写旧记录）**
   - `basic_settings`：`basic::service::parse_stored_settings` 顶层非对象 → `None`；`closeBehavior` 缺失 / `null` → 默认 `exit`；未知字段忽略且**不改写原始记录**；`closeBehavior` 非法 → `None`（回退默认）。`save_basic_settings` 仍写严格 `BasicSettings`（`deny_unknown_fields`）。
   - `update_settings`：已有 `#[serde(default)]`，补充未知字段忽略、缺失字段用默认的回归测试。
   - 链 `chain_configs.config_json`：严格解析失败且原始 `version > CHAIN_DEFINITION_VERSION(1)` → 跳过并上报 `UnsupportedChain { id, name, version, reason }`（原因含「链路由更新版本的 LanBridge 写入（定义版本 N，当前仅支持版本 1）」与升级提示，**不含原始 JSON / 节点名 / 未知字段**）；`list_chain_configs_with_unsupported()` 返回可解析与不可解析两组；`replace_chain_configs` 在事务内把不可解析行原样写回（`config_json` 字节不变、不删除）；`ChainState.unsupportedChains` 返回给前端；运行配置合成仍只用可解析链路。
   - `system_proxy_state.json`：原始 `version > STATE_VERSION(1)` → `StateLoad::UnsupportedVersion`（不当作损坏）；`status` 返回 `managedByApp=true, conflict=true, canEnable=false, canDisable=false` 与可读提示（含「由更新版本的 LanBridge 创建（版本 N，当前仅支持版本 1）」）；`enable` / `disable` / `restore_before_core_stop` / `restore_on_exit` / `startup_recovery` 均返回 `UnsupportedVersion` 且不改写系统注册表、不删文件；仅 `forget_system_proxy_management` 可显式清除文件；`maintenance/reset.rs::proxy_restore_warning` 纳入 warning。
   - 配置备份包：`validate_bundle_content` 先解析原始 JSON：`format != BUNDLE_FORMAT` 拒绝；`formatVersion == 1` 继续；`> 1` 提示「不支持的配置备份格式版本：N（由更新版本的 LanBridge 创建，请升级应用后再恢复；当前仅支持格式版本 1）」；`< 1` 提示「不支持的配置备份格式版本：N（当前仅支持格式版本 1）」；缺失 / 非整数提示「备份文件格式无效：缺少有效的格式版本（formatVersion）」；之后 `from_value::<ConfigBackupBundle>` 失败提示「备份文件格式无效：内容结构与格式版本 1 不符」；`basic_settings` 校验改用 `parse_stored_settings`（带未知字段的 v1 备份可恢复且原文入库）。
6. **诊断导出与重置**：`DiagnosticsInput` 新增 `data_version` / `migration_backup_count`；`[应用数据]` 段新增「数据版本：N（本版本支持最高 1）」「迁移前备份：N 份（最多保留 3 份）」（位于「数据库 schema 版本」之后、「配置备份版本」之前）；`reset_app_data("all")` 删除整个 `backups/`（含迁移前备份），保留 `data_version.json`，`config` 不触碰 `backups/`。
7. **前端**：`types/chain.ts` 新增 `UnsupportedChainView { id, name, version, reason }`，`ChainState.unsupportedChains`；`ChainsPage.tsx` 概览卡片新增警告块 `data-testid="chain-unsupported-warning"`（`role="status"`）：标题「检测到 N 条由更新版本写入的链路，当前版本已跳过并保留原数据（不参与运行配置）。」+ 列表「{name}：{reason}」。
8. **保持不改**：`custom/override.yaml` 格式、`core_state.json`、`logs/crash.log`、数据库 schema（版本 5）与 IPC 命令数（81）。

## 2. 范围

- 做：`src-tauri/src/compat/mod.rs`（新增）；`src-tauri/src/lib.rs`（`mod compat`、启动准备 / 写回标记 / 文案打印）；`src-tauri/src/database/migrations.rs`（`latest_supported_version` / `applied_schema_version` / `pending_versions`）；`src-tauri/src/basic/service.rs`；`src-tauri/src/database/chains.rs`；`src-tauri/src/models/chain.rs`；`src-tauri/src/chain/service.rs`；`src-tauri/src/system/proxy.rs`；`src-tauri/src/maintenance/restore.rs`、`reset.rs`、`diagnostics.rs`；`src-tauri/src/update/mod.rs`（补测试）；前端 `src/types/chain.ts`、`src/features/chains/ChainsPage.tsx`；`README.md`；验收产物（`E:/WorkBuddy/2026-12-22-16-51-19/p5-005/`）；文档更新与提交。
- 不做：新增 IPC 命令（保持 81）；修改数据库 schema / 新增 SQL 迁移；修改 `override.yaml` / `core_state.json` / `crash.log` 格式；配置备份包格式升级（仍为 `formatVersion 1`）；自动更新逻辑变更；P5-006 安全审查；不改版本号（保持 0.1.0）。

## 3. 实施方案

1. `compat/mod.rs`：常量（`DATA_VERSION_FILE_NAME` / `CURRENT_DATA_VERSION = 1` / `MIGRATIONS_BACKUP_DIR_NAME` / `PRE_MIGRATION_DIR_PREFIX` / `MANIFEST_FILE_NAME` / `MAX_MIGRATION_BACKUPS = 3`）；模型（`DataVersionMarker` / `MarkerState { Missing, Valid, Corrupt }` / `MigrationBackupManifest` / `MigrationBackup` / `StartupReport` / `StartupError`）；`read_marker`；`data_version_path` / `migrations_backup_root`；`prepare_startup(data_dir)`（读标记 → 补写 schema 状态 → 全新安装直接返回 → 需迁移时先备份 → 执行数据迁移步骤）；`finalize_startup(data_dir, schema_version)`；`run_data_migrations_until`；`prune_pre_migration_backups` / `count_migration_backups`；`write_backup_contents`（失败删除半成品目录）。
2. `lib.rs`：`setup` 在 `crash::set_runtime_base_dir` 之后、`Database::open` 之前调用 `compat::prepare_startup`：成功且有备份时打印路径与版本；`NewerData` / `InvalidMarker` 打印 `[lanbridge] 启动中止：{Display}` 并 `exit(1)`（不写任何数据）；`BackupFailed` / `MigrationFailed` 记录 `startup_failure`（阶段 `data_migration`）并 `exit(1)`。`Database::open` 成功后调用 `finalize_startup`，失败仅打印。
3. 各兼容层改造（见 §1.5 / §1.6 / §1.7）与回归测试。
4. 自动化基线：`cargo check --lib`（0 warning）、`cargo test --lib`（372 → 384）、`pnpm typecheck`、`pnpm build`、`pnpm check:version`。
5. 打包 0.1.0（NSIS + MSI）→ 同步交付目录。
6. 真实端到端（`p5-005/e2e.mjs`，`prep.mjs` / `restash.mjs` / `cleanup.mjs` + `restore-real-install.ps1`）。
7. 清理恢复 → 文档 → 提交推送。

## 4. 验收标准

- [x] 全新安装首次启动写入 `data_version.json`（`dataVersion=1`、`schemaVersion=5`、`appVersion=0.1.0`、`updatedAtMs>0`，仅 4 字段），不创建 `backups/`；再次启动字节不变（不重写）。
- [x] 无标记的现有 v5 数据启动：创建 1 份迁移前备份（`manifest.json` 记录 `fromDataVersion=0 → 1`、`fromSchemaVersion=5 → 5`、`files` 与实际一致、备份的 `override.yaml` 与现网一致），数据完整保留并写回标记。
- [x] 旧 schema（v2）数据启动：先备份（`fromSchemaVersion=2 → toSchemaVersion=5`）再完成 schema 迁移，配置 / 规则 / 设置 / 原文 / `override.yaml` 全部保留，`r-proc` 由 `routing_rules` 迁入 `process_rules`，`future_module` 等旧设置键原样保留。
- [x] 降级保护：`dataVersion=2`、损坏 JSON、字段非法（如 `appVersion=""`）三种标记均退出码 1 且整目录零写入（无崩溃日志、无新备份、无残留进程 / 端口），stderr 给出可读原因与升级提示。
- [x] 更高版本链路：不报错、不进入运行配置、`unsupportedChains` 上报（原因不含原始 JSON / 未知字段 / secret）；编辑其他链路后原行字节不变；链路页展示警告块且无横向溢出。
- [x] 未知字段兼容：`basic_settings` 带未知字段 / 缺失 `closeBehavior` 读取正常且原始记录不被改写；`update_settings` 忽略未知字段、保存后规范化；v1 备份包中带未知字段的 `basic_settings` 恢复成功且原文入库。
- [x] `system_proxy_state.json` 更高版本：不改写注册表、文件保留；状态 conflict 且不可启停；`enable` / `disable` 返回可读错误；`forget` 可清除；启动恢复不处理该文件。
- [x] 备份包 `formatVersion=2` / `0` / 缺失分别给出对应错误且数据不变；`max` 保留 3 份迁移前备份；`reset all` 清空 `backups/` 并保留标记、重启不重建备份；`--installer-cleanup` 辅助模式不写标记不建备份。
- [x] 诊断导出含数据版本与迁移前备份份数、路径脱敏；单测、类型检查、构建、打包与清理还原全部通过。

## 5. 单测（新增 12 项，共 384 passed / 0 failed）

- `compat::tests`（8）：`fresh_install_skips_backup_and_writes_marker_once`、`legacy_database_upgrade_creates_backup_then_applies_schema_migration`、`legacy_schema_data_is_preserved_across_upgrade_to_current`、`current_marker_with_pending_schema_still_backs_up_but_skips_data_steps`、`newer_data_version_blocks_startup_without_writing_anything`、`corrupt_or_invalid_marker_blocks_startup_without_writing_anything`、`backup_retention_keeps_latest_three`、`migration_runner_applies_steps_in_order_and_stops_on_failure`。
- `basic::service::tests`（1）：`compatible_reader_ignores_unknown_fields_and_fills_missing_with_defaults`（原 `corrupt_or_unknown_stored_settings_fall_back_to_exit` 更名并覆盖 `parse_stored_settings` 非法输入）。
- `database::chains::tests`（1）：`newer_version_rows_are_skipped_reported_and_preserved_on_replace`。
- `system::proxy::tests`（1）：`newer_state_version_is_preserved_and_blocks_management`。
- `maintenance::restore::tests`（1）：`newer_bundle_format_is_rejected_with_upgrade_hint_and_future_settings_are_accepted`。
- `update::tests`：`load_settings_falls_back_to_default_on_missing_or_invalid` 追加未知字段忽略、缺失字段用默认断言（非新增用例）。

## 6. 真实端到端（`p5-005/e2e.mjs`，39 / 39 通过）

- **两轮**：首轮 37 / 39（`F2`、`F3` 失败）；二轮 39 / 39、0 控制台错误、无 FATAL（`results.json` / `logs/e2e.log`，`logs/results-round1.json` 保留首轮记录）。
- **首轮失败原因（产品缺陷，已修复并重建）**：`lib.rs` `InvalidMarker` 分支只打印内部原因（如「不是有效的 JSON：…」「字段取值无效」），缺少「无法识别应用数据版本标记（…）；…请升级 LanBridge 或检查应用数据目录」上下文；`NewerData` 分支硬编码完整文案。修复：合并为 `Err(err @ (NewerData | InvalidMarker)) => eprintln!("[lanbridge] 启动中止：{err}")`，统一使用 `StartupError` 的 `Display`。修复后重建安装包并二轮全通过。
- **覆盖场景**：A1 干净基线（真实数据已由 `prep` 暂存、真实快捷方式移出）→ B1 静默安装 0.1.0 到独立测试目录（`/S /D=C:\Users\Administrator\AppData\Local\LanBridge`）→ C 全新数据首启写标记 / 不建备份 / 重启不重写 / 写入旧数据形态 → D 无标记旧数据升级（备份 manifest 与实际文件一致、备份库可用、数据保留、写回标记；创建可解析链路通过真实 `mihomo -t`）→ F 降级保护 3 种（v2 / 损坏 JSON / 字段非法）零写入 → G 高版本链路跳过保留 + 链路页警告块与改名后仍保留 + 数据库字节不变 → H 未知字段兼容（`basic_settings` / `update_settings` + 原始记录不改写）→ I 高版本代理状态（不改注册表、不可启停、可 forget）+ 启动恢复不处理 → J 备份包 `formatVersion` 2 / 0 / 缺失 / v1 带未知字段恢复（`app_settings` 原文入库、高版本链行仍保留）→ K 诊断导出新增两行与脱敏 → L 辅助模式不写标记、缺标记再启动备份 #2 / #3 / #4 保留最近 3 份、`reset all` 清空 `backups/` 保留标记、重启不重建 → M1 收尾无进程 / 端口 / 代理基线 / 崩溃日志 → E1~E3 旧 schema v2 升级（备份 manifest、进程规则迁移、数据 / 设置完整、写回标记）→ M2 真实安装目录 `E:\LanBridge` 逐文件 SHA-256 与验收前一致 → Z1 页面异常 0。
- **截图**：`01-ui-chains-unsupported-warning.png`、`02-ui-chains-updated-with-warning.png`。

## 7. 清理与还原（真实安装隔离保护）

- 验收前发现本机存在用户自行安装的 LanBridge（`E:\LanBridge`：`lanbridge.exe` / `mihomo.exe` / `uninstall.exe`，卸载注册表项、`HKCU\Software\LanBridge\LanBridge`、桌面与开始菜单快捷方式）。安装器默认会按注册表旧安装位置覆盖安装，因此采取隔离：
  1. `backup/real-install/LanBridge-dir/` 完整副本（哈希与原件一致）；`backup/real-install/registry-dump.json` 递归导出注册表值（含类型）；桌面 / 开始菜单快捷方式移至 `backup/real-install/originals/`（哈希核对一致）。
  2. `e2e.mjs` `B1` 显式 `/D=<测试目录>`，测试安装只写 `AppData\Local\LanBridge`，不触碰 `E:\LanBridge`。
  3. 收尾 `cleanup.mjs` 清除测试安装 / 注册表 / 快捷方式并还原真实 AppData（`CLEANUP OK hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`，真实 Roaming 15 / 15 文件哈希一致、Local 完整）；随后 `restore-real-install.ps1` 还原 `E:\LanBridge` 的卸载项 / `HKCU\Software\LanBridge\LanBridge` 与两个快捷方式并核对（`real-install-restore-report.json` `ok:true`：注册表递归匹配、快捷方式哈希一致、真实安装三文件与备份一致、测试目录不存在）。
  4. 用户 Clash 进程（`clash-verge:27080`、`verge-mihomo:49888`）全程未受影响。
- **说明**：`prep.mjs` 的 `baseline-clean.json` 中 `clean.ok=false` 仅因真实安装预先存在（`uninstallKeyExists` / `softwareKeyExists` / `desktopLnkExists` 为 true），属预期基线；`real-install-protection.md` 记录了完整基线。
- **二轮**：首轮收尾后 `restash.mjs` 再次暂存真实 AppData，未重跑 `prep.mjs`。

## 8. 自动化基线与交付产物

- `pnpm check:version`（三处 0.1.0 一致，`baseline-check-version.log`）、`pnpm typecheck`、`pnpm build`、`cargo check --lib` 0 warning、`cargo test --lib` **384 passed / 0 failed**（`baseline-*.log`）；`pnpm tauri build` exit 0（`baseline-tauri-build.log`）。
- 安装包（`p5-005/install/`，`SHA256SUMS.txt`）：
  - `LanBridge_0.1.0_x64-setup.exe` 22,900,422 B SHA-256 `e7c5882816069ba1a5e69d30865f976c3b424f37355c23476e83e78ec4cf81cf`
  - `LanBridge_0.1.0_x64_zh-CN.msi` 33,280,000 B SHA-256 `5e09de23690a8dc7d28e8ac636a1dd9e5959c641d3e82fc4f356ab918057f5d0`
- 交付目录 `E:/WorkBuddy/2026-12-22-16-51-19/package/` 已用该新构建替换 P5-004 旧构建；**未重新发布** GitHub Release `v0.1.0`（README 下载表保留已发布 Release 校验值并注明 main 分支改进）。

## 9. 边界与遗留

- I-039（低）：高版本数据在旧版本的可用性边界——`dataVersion > 1` 拒绝启动；高版本链仅跳过保留不可管理；高版本 `system_proxy_state.json` 仅可放弃接管；高版本备份包拒绝恢复；均需升级应用。
- I-040（提示）：`DATA_MIGRATIONS` 目前仅 `0001_base` 空操作占位（当前无破坏性数据变更）；迁移前备份无界面恢复入口（仅在磁盘保留最近 3 份并在诊断导出显示份数，恢复需手工替换数据目录）；导入的 v1 备份包不执行数据迁移，仅按当前支持格式恢复。
- 未做：P5-006 安全审查；Release 重新发布 / 版本号递增（仍 0.1.0）。

## 10. 相关决策

- D-050：数据版本标记 + 拒绝降级启动、迁移前备份（最近 3 份）、`DATA_MIGRATIONS` 步骤表、宽容读取兼容层、高版本链跳过保留、代理状态 `UnsupportedVersion`、备份包 `formatVersion` 分派、诊断导出新增两行、全新安装不备份。
