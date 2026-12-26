# P3-007 备份恢复与数据维护

- 阶段：P3 专业功能（✅ 完成：阶段 A 2026-12-25；阶段 B 2026-12-26）
- 依赖：P2-001（SQLite 数据层 / `app_settings`）、P2-002（配置 `source.yaml` / `override.yaml` / 运行配置自动备份与校验）、P3-001 / P3-003（规则与进程规则数据）、P3-002 / P3-004 / P3-006（DNS / TUN / 托盘状态可只读查询）、P3-005（基础设置）
- 目标：配置备份增强与版本管理（本轮：本地版本 + 导出文件）、应用数据目录展示与诊断信息导出（本轮）；配置 / 数据恢复与重置流程（后续阶段 B，另行确认）
- 实施与验收标准：开工前细化为下方范围决策与待确认点；完成后补充「实际结果」并同步 `.agent` 文档。

## 背景与现状（2026-12-26）

- 已有**运行配置备份**（P2-002）：`profiles/backup.rs` 在每次替换 `mihomo/config.yaml` 前自动写入 `<app_data>/mihomo/backups/config-<毫秒>.yaml`，最多保留 5 份；配置页只支持列出与恢复这些**运行配置**（`list_config_backups` / `restore_config_backup`）。它只含最终 YAML，不包含 SQLite 中的规则 / 设置 / 配置元数据，不含配置原文，且没有用户可管理的版本视图。
- 用户可编辑配置分散在：SQLite `app_settings`（`basic_settings`）、`profiles` 元数据、`profiles/<id>/source.yaml` 原文、`routing_rules`、`process_rules`、`custom/override.yaml`（规则 / DNS / TUN 物化段与用户额外覆写键）。
- 敏感数据现状：订阅完整 URL 仅在 `<app_data>/secrets/<ref>.bin`（DPAPI 当前用户密文），`profiles.credential_ref` 为引用名；`mihomo/config.yaml` 含 Controller Secret；`source.yaml` 与 `override.yaml` 为明文（节点信息 / 节点凭据存在于 `source.yaml`）。
- 脱敏与安全基础设施：`security/redact.rs::sanitize_log_line`（ANSI / 控制字符 / 已知秘密 / 敏感键值 / URL 凭据）、`sanitize_url`、`truncate_chars`；核心日志在进入内存 / 落盘前已脱敏（`mihomo/logs.rs`）。
- 已有导出交互模式（无文件系统 / 对话框插件、无新增 capabilities）：规则页「生成导出内容」→ 前端 `Blob` + `<a download>`（`RulesPage.tsx`），导入用 `<input type="file">` 读文本后经 IPC 传入。当前无应用级日志模块（I-011 仍 OPEN），诊断只能包含核心日志。
- 现有只读状态查询命令可复用：`get_app_info` / `get_backend_health` / `get_mihomo_core_info` / `check_mihomo_ports` / `get_mihomo_status` / `get_mihomo_runtime_status` / `get_mihomo_logs` / `get_system_proxy_status` / `get_tun_state` / `get_dns_state` / `get_rules_state` / `get_basic_settings_state` / `get_tray_state` / `list_profiles`。
- 设置页现状：`SettingsPage.tsx` 底部「其余设置（未开放）」占位卡含「数据与维护」占位项；基础设置、系统代理、DNS、TUN 区块已接入。

## 范围拆分（本轮 A / 后续 B）

- **P3-007-A（本轮，用户指令「配置备份和诊断导出先做」）**：
  1. 配置备份与版本管理：把当前**逻辑配置**收集为版本化 JSON 备份包；本地版本目录支持创建、列表（摘要 / 大小 / 时间）、导出为文件、删除与保留上限（最近 10 份）；沿用现有「先生成内容、再下载文件」交互，不新增插件 / 权限 / 依赖。
  2. 数据与维护区块：设置页只读展示应用数据目录（可复制路径）；移除「数据与维护」占位条目；现有配置页「运行配置备份（5 份）」保持不变并明确区分。
  3. 诊断信息导出：只读汇总应用 / 核心 / 端口 / 运行时 / 日志文件与最近核心日志 / 系统代理 / TUN / DNS 摘要 / 规则与进程规则计数 / 配置统计 / 基础设置与托盘快照，生成脱敏文本，支持预览、复制、下载；不落盘、不修改任何配置。
- **P3-007-B（后续阶段，本轮不实现，完成后单独细化/确认）**：
  - 配置与数据恢复：从备份文件或本地版本恢复（校验 format / version / 大小 / 结构；恢复前自动创建当前快照；恢复策略：整体替换 vs 合并、恢复后重建运行配置并进行真实 `mihomo -t` 校验与失败回滚；凭据不可恢复的明确提示；核心运行中需重启）。
  - 重置流程：清空配置数据 / 全部应用数据（分级、二次确认、关闭核心与恢复系统代理 / TUN 的顺序约束、保留或清理日志 / 缓存）。
  - P3-007 整体完成需 A + B；本轮完成后 P3-007 保持「进行中」，随后按确认推进 B 或先做 P3 整体验收。

## 范围决策（2026-12-26 细化）

### 配置备份包（格式 v1）

- 单文件 JSON（UTF-8，`serde_json::to_string_pretty`，camelCase 字段），扩展名 `.json`，文件头自描述：

  ```json
  {
    "format": "lanbridge-config-backup",
    "formatVersion": 1,
    "appVersion": "0.1.0",
    "createdAtMs": 1798223456789,
    "source": "manual",
    "settings": [
      { "key": "basic_settings", "valueJson": "{\"closeBehavior\":\"minimize_to_tray\"}", "updatedAtMs": 1798220000000 }
    ],
    "profiles": [
      {
        "id": "…", "name": "…", "sourceType": "local | remote | merge",
        "sourceUrl": "脱敏 URL 或 null", "filePath": "profiles/<id>/source.yaml",
        "enabled": true, "autoUpdateInterval": 0,
        "lastUpdatedAt": 0, "lastError": null, "createdAt": 0, "updatedAt": 0,
        "hasCredential": false, "sourceYaml": "原文…（原文缺失 / 不可读时为 null）"
      }
    ],
    "routingRules": [
      { "id": "…", "ruleType": "DOMAIN", "payload": "…", "policy": "…", "enabled": true,
        "noResolve": false, "sortOrder": 0, "createdAt": 0, "updatedAt": 0 }
    ],
    "processRules": [
      { "id": "…", "ruleType": "PROCESS-NAME", "processName": "…", "processPath": "",
        "policy": "…", "enabled": true, "sortOrder": 0, "createdAt": 0, "updatedAt": 0 }
    ],
    "overrideYaml": "custom/override.yaml 原文或 null"
  }
  ```

- **包含**：白名单设置（当前仅 `basic_settings`，`EXPORTED_SETTING_KEYS` 常量显式枚举，未来新增设置项须显式加入）、`profiles` 元数据（不含 `credential_ref`）与原文、全部路由规则、全部进程规则、`override.yaml` 原文。
- **明确排除**：SQLite 数据库文件本身、`mihomo/config.yaml`（运行配置，含 Controller Secret，可由应用重新生成）、`mihomo/cache.db`、`geoip.metadb` / `geosite.dat`、`mihomo/logs/*`、`secrets/*` 与完整订阅 URL、`system_proxy_state.json`（本机瞬时接管状态，不应跨机 / 跨快照迁移）、缓存与托盘 / TUN 运行态。
- **凭据边界**：不导出 DPAPI 密文与完整订阅 URL，仅保留脱敏 `sourceUrl` 与 `hasCredential` 标记；因此后续阶段 B 恢复后，远程订阅无法刷新，需用户重新导入订阅 URL（本轮 UI 与文档明确说明）。
- **原文缺失 / 不可读**：单个 `source.yaml` 读取或 UTF-8 解码失败不中止整体备份，该 profile 的 `sourceYaml = null` 并计入摘要 `missingSourceCount`；UI 在摘要 / 版本条目提示「含 N 个原文缺失的配置」。
- **大小上限**：`MAX_CONFIG_BACKUP_BYTES = 32 * 1024 * 1024`（序列化后的 JSON 字节数）；超限时返回可读错误且不写任何文件（先序列化校验、后写盘）。
- **敏感提示**：备份包包含 `source.yaml`（节点地址 / 密码等明文）与 `override.yaml`；本地数据目录中它们本就是明文，但导出文件可能被复制 / 发送，UI 必须显著提示「备份文件含配置原文与节点信息，请妥善保管；不含订阅 URL 与凭据密文」。
- **规则字段使用备份自有结构**（`ruleType` 存字符串），与内部枚举解耦，避免格式版本随内部模型变化；本轮只保证严格序列化与反序列化往返（为阶段 B 导入打基础），不做导入 / 迁移。

### 本地版本存储与版本管理

- 目录：`<app_data>/backups/config-versions/`（与现有 `<app_data>/mihomo/backups/` 运行配置备份分开，不改动后者）。
- 每个版本两个文件：`config-version-<createdAtMs>.json`（备份包）与 `config-version-<createdAtMs>.meta.json`（`ConfigVersionEntry` 元数据：`fileName` / `createdAtMs` / `sizeBytes` / `appVersion` / `summary`）。
- **严格文件名校验**：仅接受 `^config-version-[0-9]+\.json$`（包）与对应 `.meta.json`；导出 / 删除 / 清理均先校验，拒绝路径分隔符、`..`、非数字 / 额外后缀（如 `.meta.json` 不能作为包导出 / 删除）；所有读写限定在版本目录内，不触碰目录外文件。
- **保留策略**：`MAX_CONFIG_VERSIONS = 10`；创建成功后自动清理最旧的多余版本（只删除同时符合命名的包与 meta 文件；目录中不匹配命名的文件不动）。列表按 `createdAtMs` 倒序，最多展示 10 份。
- **原子写入与失败回滚**：复用 `profiles::write_bytes_atomic`（先写临时文件后 rename）；顺序为：收集 → 序列化 / 大小校验 → 写包 → 写 meta → 清理过期；写 meta 失败时删除刚写的包并返回错误；时间戳碰撞时 `createdAtMs` 递增直到文件名空闲（避免同毫秒覆盖）。
- **列表容错**：目录不存在返回空列表；meta 解析失败、包文件缺失或越界命名的条目忽略；包大小以实际文件元数据为准（不信任 meta 中的 size）；列表不解析完整备份包，保证快速。
- **本轮不自动快照**：版本仅由用户手动点击「创建配置备份」生成，不在每次规则 / 设置 / 配置变更加自动快照（避免高频写盘与历史膨胀）；阶段 B 在恢复 / 导入 / 重置前自动创建当前配置备份（复用同一格式与目录）。
- 不新增 SQLite 迁移；不在数据库保存版本元数据（备份存储独立于数据库，数据库损坏时仍可列出 / 导出 / 交给后续恢复）；数据库只读新增 `app_settings` 白名单查询辅助。

### 导出交互

- 沿用规则页模式：版本列表每项提供「导出」→ Rust `export_config_backup` 返回 `content` 与 `downloadName` → 页面出现导出结果面板（文件名、大小、生成时间）与「下载备份文件」按钮 → 前端 `Blob`（`application/json`）+ `<a download>` 触发下载；不新增文件系统 / 对话框插件、不调用 Shell、不新增 capabilities 权限。
- `downloadName = lanbridge-config-backup-<UTC yyMMdd-HHmmss>.json`（由版本 `createdAtMs` 生成，纯 Rust UTC 格式化辅助复用）；生成导出内容本身不修改版本文件、不新增版本。
- 每次「创建配置备份」都新增一个版本（不静默去重）；重复创建由保留策略兜底。

### 应用数据目录

- 在「数据与维护」区块只读展示 `app_data_dir` 路径（本地界面展示原路径，与现有基础设置展示 exe 路径一致），提供「复制路径」按钮；不新增「打开文件夹」能力（避免新增 Shell / 进程启动面）。

### 诊断信息导出

- 生成单文件纯文本（UTF-8、LF），`fileName = lanbridge-diagnostics-<UTC yyMMdd-HHmmss>.txt`；命令直接返回内容与元数据（`fileName` / `byteSize` / `lineCount` / `generatedAtMs`），不落盘；前端提供结果面板（行数 / 大小 + 限高滚动预览）与「下载诊断文件」「复制文本」按钮。
- 内容按固定分节输出：
  1. 头部：标题 `LanBridge 诊断信息`、格式版本 `1`、生成时间（UTC + Unix 毫秒）、应用版本、构建类型（debug / release 构建）、平台 `os / arch`、后端运行时长（`get_backend_health`）。
  2. 应用数据：应用数据目录（用户目录前缀替换为 `%USERPROFILE%`）、数据库 schema 版本（`schema_migrations` 最大 version）、配置版本数量 / 上限、运行配置备份数量。
  3. 核心：二进制检测（状态 / 期望版本 / 实际版本 / 校验通过 / 路径脱敏 / 大小 / SHA-256 / 错误说明）、端口检查结果（各角色 / 端口 / 是否可用 / 说明）、进程状态（运行 / PID / 运行时长 / Controller 监听 / 最近退出：时间 / 退出码 / 是否意外 / 说明）、运行时状态（`processRunning` / `ready` / `controllerReachable` / 版本 / `versionMatchesExpected` / 白名单运行配置字段 / 说明）、日志落盘信息（路径脱敏 / 大小 / 写入错误）。
  4. 系统代理：平台支持 / 接管状态 / `appliedActive` / `conflict` / PAC 标记 / 核心状态 / 可启用 / 可关闭 / 提示（**不输出注册表原始 `currentProxyServer` 值**与 `AutoConfigURL` 原文）。
  5. TUN：平台支持 / 已配置 / 生效中 / 核心运行与提权 / 适配器存在 / 默认路由 / 残留检测 / UI 提权与可请求提权 / 核心可用 / Wintun 驱动已安装 / 固定设备名与栈 / DNS 劫持 / 恢复提示 / 说明（不输出适配器接口索引等无关细节）。
  6. DNS 摘要：是否启用覆写 / 模式 / 监听地址 / 各部配置条数（default-nameserver、nameserver、fallback、fake-ip-filter、nameserver-policy）/ 订阅自带 DNS / 核心运行 / 需重启 / 提示；**不输出具体 DNS 服务器地址、策略域名与过滤域名列表**。
  7. 规则摘要：用户普通规则总数 / 启用数、进程规则总数 / 启用数 / 上限、订阅规则条数、策略建议条数、进程匹配模式（`find-process-mode`）、核心运行 / 需重启；**不输出任何规则内容、域名、IP 或策略原文**。
  8. 配置统计：profile 总数 / 本地 / 远程 / 合并数 / 启用数 / 开启自动更新数 / 存在错误的配置数；**不输出配置名称、ID、脱敏 URL、文件路径、错误文本**。
  9. 基础设置与托盘：关闭行为、开机启动布尔状态（`enabled` / `matchesCurrent` / `stale` / `error` 说明，不输出注册表值 / 当前 exe / 期望命令路径）、本次启动信息（`launchedViaAutostart` / `startedMinimized` / 识别参数）、`trayAvailable`、托盘快照状态文案 / 可用性 / 最近错误（`lastError` 脱敏）、基础设置提示文本（脱敏）。
  10. 最近核心日志：最多最近 100 条（`DIAGNOSTIC_LOG_LIMIT`），每条 `时间（UTC 毫秒 + UTC 时间） [stdout|stderr] 消息`；无日志输出「（暂无核心日志）」；输出前再次经 `sanitize_log_line(line, &[])` 处理（二次防线；进入日志存储前已用真实 Secret 脱敏）。
  11. 页脚说明：本报告自动脱敏，不包含订阅 URL、节点凭据、Controller Secret、配置 / 规则原文与系统代理原始注册表值；仅含核心日志（应用日志模块尚未实现，I-011）。
- **字段白名单渲染**：`render_diagnostics(&DiagnosticsInput, user_profile)` 是纯函数，只按上述字段显式取值输出（不 `Debug` / 整结构序列化现有模型，防止模型未来新增字段导致泄露）；所有自由文本字段先经 `sanitize_log_line(raw, &[])` 单行化脱敏；路径再经 `redact_user_path`（ASCII 大小写不敏感替换 `USERPROFILE` 前缀为 `%USERPROFILE%`）；数据库 / 规则 / 配置原文永不进入 `DiagnosticsInput`。
- 生成全程只读：只调用现有只读状态查询与内存 / 文件读取，不写文件、不改配置、不启动 / 停止核心、不触碰注册表写操作。
- 复用现有命令收集状态：`get_app_info`、`get_backend_health`、`get_mihomo_core_info`、`check_mihomo_ports`、`get_mihomo_status`、`get_mihomo_runtime_status`、`get_mihomo_logs(Some(100))`、`get_system_proxy_status`、`get_tun_state`、`get_dns_state`、`get_rules_state`、`get_basic_settings_state`、`get_tray_state`、`list_profiles`、`service::list_config_backups`、版本目录计数；不复制业务逻辑。

## 阶段 B 细化（2026-12-26）：配置恢复与数据重置

### 范围与边界

- **恢复（`restore_config_from_backup`）**：从本地版本（`config-version-<ms>.json`）或导出的备份文件文本恢复；两种方式（`replace` 整体替换 / `merge` 合并）；恢复前自动创建当前快照（`pre_restore`，写入同一版本目录并计入 10 份保留）；恢复后重建 `custom/override.yaml` 与 `mihomo/config.yaml` 并经真实 `mihomo -t` 校验；凭据不恢复并在结果中以警告列出；核心运行中不自动重启，返回 `restartRequired` 由 UI 提示并可一键重启核心。
- **重置（`reset_app_data`，`scope = config | all`）**：
  - `config`（清空配置数据）：**先停止核心（顺序：清理 TUN 覆写段 → 按原始快照恢复系统代理 → 停止核心 / 提权 helper）**，再创建重置前快照（`pre_reset`），清空配置（profiles / 原文 / 凭据 / 路由规则 / 进程规则 / 白名单设置 / `override.yaml`），应用已校验的最小运行配置；**保留**本地配置版本（含快照与历史版本）、运行配置备份（5 份）、核心日志与缓存、内置 GeoData。
  - `all`（清空全部应用数据）：同样先按顺序停止核心并恢复系统代理；**不创建快照**（快照本身也会被清除，UI 明确提示不可恢复；需要可回退请先使用「清空配置数据」或导出备份）；清空同一组配置数据，并删除本地配置版本目录 `backups/`、运行配置备份 `mihomo/backups/`、核心日志 `mihomo/logs/`（磁盘 + 内存缓冲）、`mihomo/cache.db`、`mihomo/config.yaml`、TUN helper 残留文件、`system_proxy_state.json`；数据库仅清空数据表（保留 `schema_migrations`，schema 仍为 3）；保留内置 `geoip.metadb` / `geosite.dat` 副本（内置资源，下次启动会重新释放）；之后生成全新 Controller Secret 的最小运行配置。
- **不实现 / 不做**：不替换 SQLite 数据库文件本身、不删除 `profiles/` 之外的用户文件；不恢复系统代理 / TUN 运行态（仍由用户显式操作）；不自动重启核心；不导出 / 恢复订阅凭据。

### 恢复语义

- **来源与大小**：`sourceKind = "version"` 严格校验 `config-version-<数字>.json` 文件名（复用阶段 A 校验与错误文案），读取前先检查文件大小；`sourceKind = "file"` 使用前端 `<input type="file">` 读取的 UTF-8 文本，`fileName` 仅作展示（脱敏并截断 80 字符）。统一上限 32 MiB，超限 / 空内容 / 非 UTF-8 返回可读错误且不改动任何数据。
- **结构校验（先全部校验，后做任何写入 / 快照）**：
  - JSON 解析失败仅报告行列（不回显内容）；`format` 必须为 `lanbridge-config-backup`；`formatVersion` 必须为 `1`（其它版本明确提示不支持）；`appVersion` ≤ 64 字符且无控制字符；`source` 仅允许字母数字 / `-` / `_` 且 ≤ 40 字符。
  - `settings`：仅允许 `EXPORTED_SETTING_KEYS`（当前 `basic_settings`）；键不重复；`valueJson` ≤ 64 KiB 且为合法 JSON；`basic_settings` 必须能反序列化为 `BasicSettings`（`deny_unknown_fields`）。
  - `profiles`：数量 ≤ 200；`id` 安全标识（字母数字 / `-`，UUID 形式）且不重复；`name` 去空白非空 ≤ 120 字符且无控制字符；`sourceType ∈ {local, remote, merge}`；`sourceUrl` ≤ 2048 字符且无控制字符；`filePath` 必须等于 `profiles/<id>/source.yaml`；`autoUpdateInterval` 为 0 或 60–2592000；`lastError` ≤ 2000 字符；`sourceYaml` 非空时经 `validate_import_content`（≤ 5 MiB、YAML 结构合法）；**启用的配置必须带原文**；最多 1 个启用配置。
  - `routingRules`：`ruleType` 可解析且不得为 `PROCESS-NAME` / `PROCESS-PATH`；`id` 为非空 ≤ 64 的字母数字 / `-` / `_` 且不重复；字段经 `rules::validate::normalize_rule` 规范化；`processRules` 同理经 `process::validate::normalize_process_rule` 规范化；合计经 `rules::service::validate_rule_tables`（单 `MATCH`、无重复规则、上限 2000 / 进程 200、MATCH 置末尾）。
  - `overrideYaml`：≤ 2 MiB；非空时顶层须为映射并通过结构校验（`tun` 段允许存在，随后移除）。
- **整体替换（replace）**：
  - 目标 profiles = 备份 profiles（`credentialRef` 置空、`filePath` 由 id 生成）；当前多余 profile 的 `profiles/<id>` 目录与对应 `secrets/<ref>.bin` 在成功后清理；
  - 目标规则表 = 备份规则表；目标白名单设置 = 备份设置（备份中不存在的白名单键从 `app_settings` 删除，非白名单键不动）；
  - `override.yaml` 以备份 `overrideYaml` 为基底，移除 `tun` 段，再按目标规则表重新物化 `rules` 段并保留其它键。
- **合并（merge）**：
  - profiles 按 `id` 合并：同 id 用备份元数据 / 原文覆盖（保留本机 `credentialRef`（仅远程类型），从而保留已有订阅凭据）；新 id 追加（无凭据）；未在备份中的当前 profile 保留；若备份含启用配置，则仅该配置启用、其余全部停用；备份无启用配置时保留当前启用状态（同 id 被备份覆盖为停用则随之停用）；
  - 规则按 `id` 合并：同 id 被备份覆盖、新 id 追加；当前规则若与备份规则语义重复（规范化后类型 / 内容 / 策略 / no-resolve 相同）则移除当前项（备份优先）；备份含 `MATCH` 时移除当前 `MATCH`（备份 `MATCH` 生效），合并后统一规范化排序并做全部校验；
  - 白名单设置仅覆盖备份中存在的键；`overrideYaml` 顶层键合并（备份出现的顶层键覆盖当前同名键（大小写不敏感），当前其它键保留；备份无 `overrideYaml` 时保留当前覆写），再移除 `tun` 段并按合并后的规则表重新物化 `rules` 段；
  - 备份中某 profile 的 `sourceYaml = null` 时保留当前同 id 的原文文件（不写入、不删除；若当前也没有则记为原文缺失）。
- **候选运行配置校验**：目标启用配置原文（合并时若来自当前磁盘原文则读取当前文件）+ 目标覆写文本 → `compose_candidate` → 写入 `mihomo/config.yaml.candidate` 并真实 `mihomo -t`；失败返回「运行配置校验未通过，未执行恢复：…」，不改动数据库 / 原文 / 覆写 / 运行配置，也不创建快照。
- **快照、应用与回滚**：
  - 校验通过后创建 `pre_restore` 快照（`create_version_with_source`，计入当前版本列表并触发保留策略；失败则删除候选文件、不做任何改动）；
  - 应用顺序：单事务 `Database::apply_config_state`（整表替换 profiles / routing_rules / process_rules + 白名单设置 UPSERT / DELETE）→ 原子写需要更新的 `source.yaml` → 删除应移除的旧目录 → 写 / 删 `override.yaml` → `install_validated_candidate`（备份旧 `config.yaml` 并替换）；
  - 数据库写入前先保存当前 profile 原文（有 / 无文件）、`override.yaml` 原始字节、旧三表与旧白名单设置；任一文件步骤或运行配置安装失败时回滚数据库与文件（原文写回或删除新目录、覆写写回或删除）并返回错误（快照保留，可用于再次恢复或导出）；
  - 替换模式成功后再清理旧 profile 的凭据密文（`credentials::remove`，尽力而为；失败不影响结果）。
- **结果（`ConfigRestoreOutcome`）**：`sourceLabel`、`mode`、`snapshot`、`summary`、`warnings`（凭据不可恢复 / 原文缺失 / TUN 段移除）、`runtimeConfigChanged`、`restartRequired`（核心运行中且运行配置变化）、`state`、`restoredAtMs`。恢复 / 重置成功后命令层同步 `BasicSettingsManager` 的关闭行为（按恢复后的 `basic_settings` 或默认值）。

### 重置语义与顺序约束

- 进入恢复 / 重置时设置进程内 `MaintenanceGuard`（RAII），并拒止并发的后台订阅自动更新（`refresh_profile` 返回「正在执行配置恢复或重置操作，请稍后重试」，`auto_update_tick` 跳过）；写路径同时持有 `profiles::service::override_lock()`。
- 停止核心顺序与 `stop_mihomo` 一致：核心运行中时先 `clear_tun_config_on_core_stop`（尽力）→ `proxy.restore_before_core_stop()`（仅当注册表仍等于本应用写入值时恢复；冲突 / 损坏 / 失败不改注册表并作为 `warnings` 返回）→ `manager.stop()`（失败返回错误并中止重置，数据未改动）；随后清理 `TunNoticeState`。核心未运行时仍执行系统代理条件恢复（幂等）。
- 最小运行配置：`compose_candidate(None, None, secret)`（`config` 复用当前 Secret，`all` 生成新 Secret）→ `prepare_validated_candidate` 真实 `mihomo -t`（失败则不改动任何数据）；清空数据库（`Database::clear_config_data` 单事务删除 profiles / routing_rules / process_rules / app_settings）与文件后安装：`config` 走 `install_validated_candidate`（旧运行配置进入 `mihomo/backups`，5 份上限）；`all` 先移除日志句柄并清空内存日志（新增 `MihomoProcessManager::clear_logs()`），删除旧 `config.yaml` 后直接 rename 候选文件（不产生旧配置备份）。
- 文件清理：两种范围均删除 `profiles/`、`secrets/`、`custom/` 目录；`all` 额外删除 `backups/`、`mihomo/backups/`、`mihomo/logs/`、`mihomo/cache.db`、`mihomo/config.yaml`、`mihomo/tun-helper-spec.json`、`mihomo/tun-helper-status.json`、`system_proxy_state.json`、`mihomo/config.yaml.tmp`（保留 `mihomo/config.yaml.candidate` 至 rename 完成及 `geoip.metadb` / `geosite.dat`）。
- **重置结果（`AppResetResult`）**：`scope`、`snapshot`（`all` 为 null）、`coreStopped`、`state`、`warnings`、`completedAtMs`。

### 后端接口与模块

- `models/maintenance.rs`：新增 `RestoreConfigRequest`（`sourceKind` / `fileName` / `content` / `mode`）、`ConfigRestoreOutcome`、`AppResetResult`。
- `maintenance/mod.rs`：新增常量 `SNAPSHOT_SOURCE_PRE_RESTORE = "pre_restore"`、`SNAPSHOT_SOURCE_PRE_RESET = "pre_reset"`、`MAX_RESTORE_OVERRIDE_BYTES = 2 MiB`、`MAX_RESTORE_PROFILES = 200`；`MaintenanceGuard` / `is_maintenance_active()`；`message_of(&AppError)`（提取内部可读消息，避免嵌套前缀）；`pub mod restore; pub mod reset;`。
- `maintenance/service.rs`：`collect_bundle_with_source`、`create_version_with_source`（`source` 参数，旧函数委托 `manual`）；`current_summary`、`invalid_name_error` 提升为 `pub(crate)`；`maintenance_err` 统一来自 `mod.rs`。
- `database/restore.rs`（新建）：`ConfigDbState`、`Database::apply_config_state`（单事务整表替换 profiles / routing_rules / process_rules + 白名单设置 UPSERT / DELETE）、`Database::clear_config_data`（单事务清空四表）；`database/process_rules.rs::insert_process_rules` 提升为 `pub(super)`；`database/mod.rs` 注册模块。
- `rules/service.rs`：拆分 `render_override_from_existing(existing: Option<&str>, tables)`（纯函数，供恢复流程使用）；新增 `validate_rule_tables(routing, process)`（规范排序 + 全部校验）。
- `maintenance/restore.rs`（新建）：`RestoreMode`、`RestoreConfigOutcome` 构建、`restore_config`、`validate_bundle_content`、`merge_rule_tables`、`merge_override_text`、`rollback_restore`、`load_source` 等；全部读写限定在 `MaintenancePaths` 与 `ProfilePaths` 内。
- `maintenance/reset.rs`（新建）：`ResetScope`、`reset_app_data`（顺序控制、快照、最小配置校验、数据库与文件清空、结果汇总）。
- `mihomo/process.rs`：新增 `MihomoProcessManager::clear_logs()`；`mihomo/logs.rs`：`LogStore::clear()`（清空缓冲与序号并释放日志文件句柄，删除文件前调用避免 Windows 占用）。
- `profiles/service.rs`：`refresh_profile` 开头与 `auto_update_tick` 检查 `maintenance::is_maintenance_active()`。
- `commands/maintenance.rs`：新增 `restore_config_from_backup(app, db, basic, request)`（名称避免与既有运行配置恢复命令 `restore_config_backup` 冲突）、`reset_app_data(app, db, basic, scope)`；成功后更新 `BasicSettingsManager`；`lib.rs` 注册 2 个命令并更新注释。
- 不新增 crate / npm 依赖、capabilities 或迁移（schema 仍为 3）。

### 前端（React / TypeScript）

- `types/maintenance.ts`：`RestoreMode`、`RestoreConfigRequest`、`ConfigRestoreOutcome`、`ResetScope`、`AppResetResult`。
- `services/tauri.ts`：`restoreConfigFromBackup(request)`、`resetAppData(scope)`。
- `hooks/use-maintenance.ts`：`useRestoreConfigFromBackup`、`useResetAppData`（`onSuccess` 以返回 `state` 写回维护状态并刷新受影响查询：`["profiles"]`、`["rules"]`、`["dns"]`、`["basic"]`、`["tun"]`、`["system-proxy"]`、`["mihomo","status"]`、`["mihomo","runtime-status"]`）；维护页不轮询。
- `features/settings/DataMaintenanceSection.tsx`：
  - 版本项新增「恢复」按钮（`aria-label="恢复配置备份 <fileName>"`、`data-testid="restore-config-backup-<fileName>"`）与「导出」「删除」并列；
  - **备份恢复区块**（`data-testid="restore-block"`）：恢复方式二选一（整体替换 / 合并，说明各自语义与风险）；从本地版本恢复（点版本项「恢复」）与从备份文件恢复（`<input type="file">` 读取文本，`data-testid="restore-file-input"`，展示文件名 / 大小 / 移除）；确认面板（`restore-confirm-panel`）展示来源、方式、警告（自动创建快照、凭据不可恢复、核心运行中需重启、整体替换会删除备份中不存在的项目），「确认恢复」（`confirm-restore-config`）/「取消」（`cancel-restore-config`）；失败 `restore-config-error`；结果面板（`restore-result-panel`）展示来源、方式、快照版本、警告列表、`restartRequired` 时显示「重启核心」按钮（`restart-core-after-restore`，复用于停止 + 启动核心并刷新查询）与提示；成功后清空已选文件与确认态。
  - **重置区块**（`data-testid="reset-block"`，危险区样式）：两项分级重置：
    - 清空配置数据（保留本地备份 / 日志 / 缓存）：说明会自动停止核心并恢复系统代理、先创建重置前快照；二次确认面板（`reset-config-confirm-panel`）「确认清空配置数据」（`confirm-reset-config`）/ 取消；
    - 清空全部应用数据（含本地配置版本 / 日志 / 缓存，不可恢复）：说明不创建快照；二次确认面板（`reset-all-confirm-panel`）需勾选确认复选框（`reset-all-ack`）后才能点击「确认清空全部数据」（`confirm-reset-all-data`）/ 取消；
    - 错误 `reset-error`；结果面板（`reset-result-panel`）展示范围、是否停止核心、快照（`config`）、警告与「已清空」说明；成功后刷新状态并清空确认态。
  - 原「恢复功能将在后续阶段提供」文案更新为支持从版本 / 文件恢复。
- `features/settings/SettingsPage.tsx`：页头描述与徽标补充「恢复 / 重置」。

### 阶段 B 验收标准

- 恢复：版本 / 文件两种来源、整体替换与合并语义正确；校验失败（格式 / 版本 / 结构 / 非法字段 / 多启用 / 缺原文启用 / 非法规则 / 非法 override / 超限 / 路径穿越 / 缺少版本）返回可读错误且不改动数据库、文件、运行配置与版本列表；真实 `mihomo -t` 失败不改动数据且不创建快照；成功后快照 + 结果 + 警告正确；`restartRequired` 在核心运行且配置变化时为 true；核心运行中恢复不自动停止核心。
- 重置：`config` 与 `all` 的清理范围、快照策略、最小运行配置、数据库 schema 保留、内存 / 磁盘日志清理、核心停止与系统代理恢复顺序正确；全部操作后 `get_maintenance_state` 摘要为 0；不残留候选文件。
- 质量：`cargo check --lib` 0 warning；`cargo test --lib` 全量通过；`pnpm typecheck` / `pnpm build`；桌面会话 + CDP + 真实核心端到端通过、0 控制台错误，截图与 `results.json` 保存 `E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/`（含阶段 B 脚本与结果）；文档同步、提交推送 `origin/main`；P3-007 整卡完成后写入 `.agent/completed.md`。

## 实施方案

### 后端（Rust）

- **`core/error.rs`**：新增 `AppError::Maintenance(String)` → `#[error("维护错误：{0}")]`（消息已脱敏 / 仅含路径安全文本）；核对既有穷举匹配（如有）并补充错误展示单测（如无则保持 `Serialize` 走 `to_string`）。
- **`database/settings.rs`**：新增 `SettingRow { key, value_json, updated_at_ms }` 与 `list_settings_by_keys(db, keys: &[&str]) -> DbResult<Vec<SettingRow>>`（参数化占位符查询，按 key 排序；不存在返回空）；单测覆盖白名单只返回存在的键、未请求键不返回。
- **`models/maintenance.rs`（新建，camelCase）**：
  - `ConfigSummary { profileCount, routingRuleCount, processRuleCount, overridePresent, missingSourceCount }`（`Serialize, Deserialize, PartialEq`）。
  - `ConfigVersionEntry { fileName, createdAtMs, sizeBytes, appVersion, summary }`（同上；meta 文件即此结构）。
  - `ConfigBackupCreateResult { version: ConfigVersionEntry, state: MaintenanceState }`。
  - `ConfigBackupExport { fileName, downloadName, content, sizeBytes, createdAtMs, summary }`。
  - `MaintenanceState { appDataDir, configVersionDir, maxConfigVersions, maxConfigBackupBytes, currentSummary, versions: Vec<ConfigVersionEntry>, updatedAtMs }`。
  - `DiagnosticsExport { fileName, content, byteSize, lineCount, generatedAtMs }`。
- **`maintenance/mod.rs`（新建）**：常量 `BACKUPS_DIR_NAME="backups"`、`CONFIG_VERSIONS_DIR_NAME="config-versions"`、`VERSION_FILE_PREFIX="config-version-"`、`MAX_CONFIG_VERSIONS=10`、`MAX_CONFIG_BACKUP_BYTES=32*1024*1024`、`BUNDLE_FORMAT="lanbridge-config-backup"`、`BUNDLE_FORMAT_VERSION=1`、`EXPORTED_SETTING_KEYS=["basic_settings"]`、`DIAGNOSTIC_FORMAT_VERSION=1`、`DIAGNOSTIC_LOG_LIMIT=100`；`MaintenancePaths::new(data_dir)`（`config_versions_dir()`）；`format_utc(ms)` 纯函数（无 chrono，输出 `YYYY-MM-DD HH:MM:SS UTC` 与文件名用 `YYYYMMDD-HHMMSS`；单测：0、1700000000000、闰年 / 跨日边界）；`pub mod bundle; pub mod service; pub mod diagnostics;`。
- **`maintenance/bundle.rs`（新建）**：
  - 备份自有结构：`ConfigBackupBundle`、`ConfigBackupSetting`、`ConfigBackupProfile`、`BackupRoutingRule`、`BackupProcessRule`；`build_bundle(...) -> ConfigBackupBundle` 与 `summarize(&bundle) -> ConfigSummary` 纯函数（缺失原文由调用方在 profile 读取后置 `sourceYaml=None`，summary 统计 `sourceYaml.is_none()`）；`serialize_bundle(&bundle) -> AppResult<String>`（pretty JSON）。
  - 单测：规则映射字段完整、summary 计数、序列化 JSON 结构 / camelCase / `format` / `formatVersion`、`serde_json` 往返一致、确认序列化文本不含 `credentialRef` 字段。
- **`maintenance/service.rs`（新建）**：
  - `collect_bundle(paths, db, now_ms, app_version) -> AppResult<ConfigBackupBundle>`：白名单 settings（`list_settings_by_keys`）；`db.list_profiles()` + 逐个读 `paths.source_path(id)`（`fs::read` + `String::from_utf8`，失败置 `None`，路径严格 `profiles/<id>/source.yaml` 且 `is_safe_profile_id` 校验）；`db.list_routing_rules()`、`db.list_process_rules()` 映射为备份结构；读 `paths.override_path()`（不存在 → `None`）。
  - `get_state(paths, db) -> AppResult<MaintenanceState>`：当前摘要（计数 + `override.yaml` 是否存在 + profile 原文是否缺失；不读原文内容）、列表、上限常量、`app_data_dir` / 版本目录字符串、`now_ms`。
  - `create_backup(paths, db) -> AppResult<ConfigVersionEntry>`（内部 `create_version_with_limit` 供单测注入上限与时间）：收集 → 序列化 → 字节数 ≤ 上限（否则 `AppError::Maintenance` 可读说明含实际 / 上限字节数，不写盘）→ 确保目录 → 时间戳去重 → `write_bytes_atomic` 写包 → `write_bytes_atomic` 写 meta（`ConfigVersionEntry`，`sizeBytes = content.len()`）→ 失败回滚删除包 → `prune_versions(paths, MAX_CONFIG_VERSIONS)` → 返回条目。
  - `list_versions(dir) -> Vec<ConfigVersionEntry>`：扫描 `config-version-<digits>.meta.json`，严格解析文件名与 meta、核对对应包存在；按 `createdAtMs` 倒序；`sizeBytes` 取包文件元数据；忽略无效条目。
  - `export_version(paths, file_name) -> AppResult<ConfigBackupExport>`：校验 `is_valid_bundle_file_name` → 读取包（不存在返回「未找到配置备份版本」）→ 大小 ≤ 上限 → UTF-8 文本 → 读对应 meta（缺失 / 无效返回可读错误）→ 组装 `downloadName`（`lanbridge-config-backup-<compact UTC>.json`）与返回；不修改磁盘。
  - `delete_version(paths, file_name) -> AppResult<()>`：校验文件名 → 包不存在返回「未找到配置备份版本」→ 删除包与对应 meta（meta 已缺失不报错）。
  - `prune_versions(paths, keep) -> usize`：保留最新 `keep` 个有效版本，超出者删除其包与 meta（只删严格命名文件）。
  - 文件名辅助纯函数：`is_valid_bundle_file_name`、`is_valid_meta_file_name`、`parse_version_timestamp`、`bundle_file_name(ms)`、`meta_file_name(ms)`。
  - 单测（临时目录）：种子 DB（profile 含远程 `credential_ref` + 本地 / 远程原文、覆盖 / 缺失原文、规则含 `MATCH`、进程规则、`basic_settings` 与一个未在白名单的 `secret_other` 设置、`override.yaml` 含 sentinel 文本）→ 包内容断言包含项与排除项（无 `credential_ref` / 密文 / 未白名单设置 / 运行配置与 Controller Secret）；缺失原文成功且 `missingSourceCount=1`；12 次创建（不同毫秒）后仅最新 10 份且最旧包 + meta 被删、目录内非匹配 canary 保留；`list_versions` 倒序与忽略损坏 meta；`export_version` 内容与磁盘一致、`downloadName` 稳定、对 `.meta.json` / `../lanbridge.db` / 不存在文件返回可读错误；`delete_version` 删除两文件、缺失报错；超小上限拒绝且不落盘；时间戳碰撞递增。
- **`maintenance/diagnostics.rs`（新建）**：
  - `DiagnosticsInput`（持有模型 / 统计 + `schema_version` + 备份计数 + 生成时间等）。
  - `pub async fn export_diagnostics(app: &AppHandle) -> AppResult<DiagnosticsExport>`：从 `app` 取状态 / DB / 路径，依次调用上述只读命令（`State` 通过 `app.state::<T>()` 传入；跨 `.await` 不持锁）组装 `DiagnosticsInput` → `render(&input, env USERPROFILE)` → 计算 `lineCount` / `byteSize` / `fileName`。
  - `render_diagnostics(input: &DiagnosticsInput, user_profile: Option<&str>) -> String` 纯函数；`redact_user_path(path, profile) -> String`；`safe_field(raw) -> String`（`sanitize_log_line(raw, &[])`）；`format_utc` 复用。
  - 单测：样例输入（含各状态分支）断言全部分节标题与关键行；在不应输出的字段放入 sentinel（`rules.payload="RULE_SENTINEL"`、DNS nameserver `"10.9.8.7"`、nameserverPolicy 域名、`SystemProxyStatus.current_proxy_server="corp-proxy:8080"`、自动启动 `currentExe / entryCommand / expectedCommand` 含用户名路径、`override` 内容不进入输入）→ 输出均不含这些值；`core_info.path` / 数据目录含 `C:\Users\Alice\...` → 输出 `%USERPROFILE%` 且无 `Alice`；日志含 `token=abc123` / `password: hunter2` / ANSI → 输出脱敏为 `***`、控制字符被清理；无日志输出占位；`current_proxy_server` 不输出；`downloadName` 与 `generatedAt` 一致。
- **`commands/maintenance.rs`（新建）**：
  - `get_maintenance_state(app, db) -> AppResult<MaintenanceState>`（同步）。
  - `create_config_backup(app, db) -> AppResult<ConfigBackupCreateResult>`（同步；成功返回新条目 + 最新 state，失败返回可读错误）。
  - `export_config_backup(app, file_name: String) -> AppResult<ConfigBackupExport>`（同步只读）。
  - `delete_config_backup(app, file_name: String) -> AppResult<MaintenanceState>`（同步；成功后返回最新 state）。
  - `#[tauri::command] pub async fn export_diagnostics(app: AppHandle) -> AppResult<DiagnosticsExport>`（async）。
  - 路径 helper 同现有命令（`app.path().app_data_dir()` → `MaintenancePaths::new`）。
- **`commands/mod.rs` / `models/mod.rs` / `lib.rs`**：注册 `maintenance` 模块与 5 个命令（`get_maintenance_state`、`create_config_backup`、`export_config_backup`、`delete_config_backup`、`export_diagnostics`），更新 `lib.rs` 头部命令清单注释。
- **不改动**：`profiles/backup.rs`、`list_config_backups` / `restore_config_backup` 运行配置备份行为、`mihomo/config.yaml` 生成逻辑、系统代理 / TUN / DNS / 规则写路径；无新 crate 依赖、无新 capabilities、无新迁移脚本。

### 前端（React / TypeScript）

- **`src/types/maintenance.ts`（新建）**：与 Rust 模型对应的 `ConfigSummary`、`ConfigVersionEntry`、`MaintenanceState`、`ConfigBackupCreateResult`、`ConfigBackupExport`、`DiagnosticsExport`（全部 camelCase；注释说明凭据排除与保留策略）。
- **`src/services/tauri.ts`**：新增 `getMaintenanceState()`、`createConfigBackup()`、`exportConfigBackup(fileName)`、`deleteConfigBackup(fileName)`、`exportDiagnostics()`。
- **`src/hooks/use-maintenance.ts`（新建）**：
  - `useMaintenanceState()`：query key `["maintenance","state"]`，`staleTime: 0`、`retry: false`、不轮询（本地目录只随本页操作变化）；页面提供「刷新」手动刷新。
  - `useCreateConfigBackup()` / `useDeleteConfigBackup()`：mutation，`onSuccess` 以返回的 `state` `setQueryData` 更新列表；失败保留原列表并展示错误。
  - `useExportConfigBackup()` / `useExportDiagnostics()`：mutation 生成导出 / 诊断内容后由组件保存到本地状态用于结果面板与下载；每次新操作 / 关闭结果面板时重置 mutation 错误与旧结果（避免旧数据残留）。
- **`src/features/settings/DataMaintenanceSection.tsx`（新建）**：设置页底部「数据与维护」卡片（标题 + 说明 + 刷新按钮 `aria-label="刷新数据与维护"`），含三个子区块，全部操作按钮带 `aria-label` / `data-testid`，错误用 `role="alert"` 风格提示，加载用 Skeleton：
  1. **应用数据目录**：`data-testid="data-dir-path"` 只读展示 `data.appDataDir`；「复制路径」按钮（`navigator.clipboard.writeText`，成功 / 失败提示）；说明配置、缓存与备份所在目录（只读展示，不提供打开目录）。
  2. **配置备份与版本**：
     - 当前摘要：`当前配置：N 个配置 · M 条路由规则 · K 条进程规则` + `override.yaml` 是否存在徽标 + 若 `missingSourceCount > 0` 提示「N 个配置原文缺失」。
     - 警示条：备份文件包含配置原文（节点地址 / 密码等）与 `override.yaml`，不含订阅 URL 与 DPAPI 凭据；请妥善保管；保留最近 10 份，超出自动清理最旧；恢复功能将在后续阶段提供。
     - 「创建配置备份」（`data-testid="create-config-backup"`，`aria-label="创建配置备份"`；pending 时「备份中…」并禁用）；成功提示新版本时间 / 大小，失败显示错误 banner（如超限）。
     - 版本列表（`data-testid="config-version-list"`）：最新在前；每项显示时间（`formatDateTime`）、大小（`formatBytes`）、摘要徽标（配置数 / 路由规则数 / 进程规则数 / 是否含覆写 / 原文缺失提示）、文件名；操作「导出」（`aria-label="导出配置备份 <fileName>"`）与「删除」（`aria-label="删除配置备份 <fileName>"`）：
       - 「导出」→ 调 `exportConfigBackup(fileName)` → 成功展示导出结果面板（`data-testid="config-backup-export-panel"`：下载文件名、字节数、时间 + 「下载备份文件」按钮 `aria-label="下载配置备份文件"` + 关闭按钮）；点击下载用 `Blob(type: "application/json")` + `<a download={downloadName}>`；失败显示错误 banner。
       - 「删除」→ 行内二次确认（第一次点击变为「确认删除」`aria-label="确认删除配置备份 <fileName>"` + 「取消」；确认后调用删除，pending 禁用；取消恢复）；成功后列表刷新并提示；失败显示错误 banner。切换确认目标或刷新列表时重置确认状态。
       - 空状态：「暂无配置备份版本，点击『创建配置备份』生成第一份本地版本」。
  3. **诊断信息导出**：
     - 说明：只读生成包含应用 / 核心 / 系统代理 / TUN / DNS / 规则计数 / 基础设置与最近核心日志的诊断文本；自动脱敏（用户目录显示为 `%USERPROFILE%`），不包含订阅 URL、凭据、Controller Secret、配置与规则原文；不落盘。
     - 「生成诊断信息」（`data-testid="generate-diagnostics"`，`aria-label="生成诊断信息"`；pending「生成中…」）；失败错误 banner。
     - 结果面板（`data-testid="diagnostics-panel"`）：文件名、行数、字节数、生成时间；只读预览区（`<pre>` 限高滚动，`data-testid="diagnostics-preview"`）；「下载诊断文件」（`Blob(type: "text/plain;charset=utf-8")`，`download=fileName`）、「复制文本」（`navigator.clipboard.writeText(content)`，成功 / 失败提示）、「关闭」按钮；重新生成 / 关闭时清旧结果与错误。
- **`src/features/settings/SettingsPage.tsx`**：移除 `PLANNED_SETTINGS` 中「数据与维护」占位项，保留「代理与核心设置」占位并说明其余项随阶段开放；在 `TunSettingsSection` 之后渲染 `<DataMaintenanceSection />`；更新页头 `description`（补充数据与维护 / 诊断导出）与 `badge`（如 `P2 · 系统代理 / P3 · 基础 / DNS / TUN / 数据维护`）。
- **`src/utils/format.ts`**：复用现有 `formatBytes`、`formatDateTime`；如 UTC 文件名由 Rust 返回则前端无需新增时间格式化。

## 验收标准

- **配置备份包**：
  - 创建成功生成一个本地版本（包 + meta），包含白名单 `app_settings`、全部 profile 元数据与 `source.yaml` 原文、路由规则、进程规则、`override.yaml` 原文；序列化 JSON 含 `format` / `formatVersion` / `appVersion` / `createdAtMs` / `source` 且可反序列化往返；
  - 包中不包含 `credential_ref`、DPAPI 密文内容、完整订阅 URL、Controller Secret、运行配置 `mihomo/config.yaml` 内容、未列入白名单的 `app_settings`、日志或缓存；
  - 单个原文缺失仍成功且摘要 `missingSourceCount` 正确；超过 32 MiB 上限返回可读错误且不写文件；凭据排除与明文提示在 UI 可见。
- **版本管理与安全边界**：
  - 创建后列表按时间倒序显示时间 / 大小 / 摘要；最多保留 10 份，第 11 份创建后最旧包与 meta 被清理、目录中其他文件不受影响；
  - 导出返回与磁盘一致的备份包内容与稳定下载名；导出 / 删除只接受严格版本文件名，`../`、`.meta.json`、不存在版本返回可读错误且不影响任何其它文件；
  - 删除二次确认后包与 meta 同时删除，取消不删；版本元数据损坏 / 包缺失的条目在列表中被忽略；重启后版本仍在并可导出；
  - 不新增 npm / cargo 依赖，不新增 capabilities 权限，不修改运行配置备份（5 份）行为。
- **诊断信息**：
  - 生成返回非空文本（分节齐全、行数 / 字节数 / 文件名 / 生成时间一致），UI 可预览、下载、复制；
  - 输出不包含 sentinel 凭据 / 订阅 URL / Controller Secret / 规则与配置原文 / 注册表原始代理地址 / 自动启动路径，用户目录替换为 `%USERPROFILE%`，日志行经二次脱敏；
  - 生成只读：不修改配置 / 规则 / 备份文件，不改变核心运行与系统代理状态；
  - 空日志 / 核心未运行 / TUN 未启用 / 代理冲突等分支均有可读输出。
- **质量**：
  - `cargo check --lib` 0 warning；`cargo test --lib` 全量通过（当前基线 233 passed，本任务预计新增 20+ 项；全量前清除代理环境变量，I-019 仍可能偶发既有回环桩失败，复跑确认并如实记录）；
  - `pnpm typecheck`、`pnpm build` 通过；
  - 桌面会话 + CDP + 真实核心 + 真实文件 / 注册表端到端通过、0 控制台错误；截图与 `results.json` 保存在 `E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/`；
  - 文档同步：任务卡「实际结果」、D-037、`architecture.md`、`current-task.md` / `completed.md`（若仅阶段 A 完成则 current-task 保持进行中并写明 A 完成 / B 待做）、`project.md`、`AGENTS.md`、`README.md` 与工作区 memory；提交并推送 `origin/main`。

## 端到端验证方案（工作区 `E:\WorkBuddy\2026-12-22-16-51-19\p3-007-e2e\`）

- 沿用 P3-006 方式：临时 `src-tauri/examples/launch_debug.rs` + `launch-args.txt` 注入 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`，PowerShell `Start-Process explorer.exe -ArgumentList '"...launch_debug.exe"'` 启动；后台 Vite（`pnpm dev`，监听 `localhost:1420`）；CDP `Runtime.evaluate` 调 `window.__TAURI_INTERNALS__.invoke` 与页面 DOM 操作 / 截图；PowerShell 读写文件 / 注册表；清除 `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY`（大小写）。
- 数据隔离：开始前备份并移走真实 `%APPDATA%\com.lanbridge.desktop`（`userdata-backup`，结束后恢复并 `diff -rq`）；记录系统代理原值与 Run 原值（`original-proxy.json`），测试不启用真实系统代理 / TUN，结束核对原值一致；测试目录内准备本地 HTTP 桩作为订阅源（URL 带 token，验证完整 URL 与密文不进入备份 / 诊断），本地 YAML 导入含节点密码 sentinel；`override.yaml` 由真实 DNS 覆写保存（真实 `mihomo -t` 校验）生成并注入额外 sentinel 键（仅验证备份包含、诊断排除）。
- 场景清单（实施时按实际补充并记录断言数）：
  - T0 基线：干净测试数据目录启动；设置页出现「数据与维护」区块，数据目录路径正确、版本列表为空、当前摘要为 0，原「数据与维护」占位项已移除；截图 01。
  - T1 造数据：导入本地配置（原文含 `NODE_SECRET_SENTINEL`）、导入本地桩远程订阅（URL 含 `SUB_TOKEN_SENTINEL`，生成 `secrets/`）、新增路由规则与进程规则、保存 DNS 覆写生成 `override.yaml`、修改关闭行为；刷新维护状态 → 当前摘要与预期一致。
  - T2 UI 创建备份：点击「创建配置备份」→ 版本出现在列表（时间 / 大小 / 摘要），磁盘存在包 + meta；读取包内容断言包含 settings / profile 原文 sentinel / 规则 / 进程规则 / override sentinel；不包含 `credentialRef`、完整 URL `SUB_TOKEN_SENTINEL`、`secrets/` 密文内容、`mihomo/config.yaml` 中 Controller Secret 与运行配置内容、未白名单设置；截图 02。
  - T3 导出版本：点击列表「导出」→ 结果面板显示下载名 / 大小；IPC `export_config_backup` 返回内容与磁盘一致；尝试 CDP 下载并核对文件（若 WebView2 下载路径受限则如实记录，仅以 IPC + 面板 + 下载触发无报错验证）；导出不新增版本；截图 03。
  - T4 保留上限：IPC 连续创建至超过 10 份（含目录内放置的 canary 文件）→ 列表为最新 10 份、最旧包与 meta 已删除、canary 保留；刷新 UI 列表一致。
  - T5 删除与安全：UI 删除二次确认（取消不删、确认删除包与 meta）；IPC 用 `../lanbridge.db`、`config-version-1.meta.json`、不存在文件名调用导出 / 删除 → 返回可读错误、`lanbridge.db` 与有效版本未受影响。
  - T6 诊断导出（核心未运行与核心运行两种状态）：先核心未运行点击「生成诊断信息」→ 面板预览、行数 / 大小、无日志占位；通过 IPC 启动真实核心并等待就绪 → 重新生成 → 包含运行时 ready / 版本与最近核心日志；内容断言不含 `NODE_SECRET_SENTINEL`、`SUB_TOKEN_SENTINEL`、Controller Secret、规则 sentinel、override sentinel、DNS 策略域名、`C:\Users\Administrator`（用户目录应为 `%USERPROFILE%`）；包含关键分节与状态行；下载 / 复制（剪贴板验证可行则验证，否则记录边界）；截图 04–05。
  - T7 只读与只影响预期：生成诊断前后对比 `profiles/*/source.yaml`、`custom/override.yaml`、`mihomo/config.yaml`、`secrets/*`、`config-versions/*` 文件列表与哈希一致；`export_config_backup` 不新增版本；核心保持运行（由测试 `stop_mihomo` 清理）。
  - T8 重启持久化：退出并重新启动应用（保持隔离数据目录）→ 版本列表仍存在、导出内容与重启前一致、诊断可生成；刷新 UI 截图 06（可选）。
  - T9 最终核对：关闭应用 / 结束核心；恢复真实 AppData 并 `diff -rq` 一致、删除备份副本；系统代理与 Run 注册表与原始记录完全一致；无 `lanbridge` / `mihomo` 进程残留；清理临时 `src-tauri/examples`、`target/debug/{incremental,build/lanbridge,examples}`、Vite 与桩进程、测试脚本临时探测文件；保留 `e2e.mjs`、辅助 PowerShell、`results.json`、`runN.out`、截图、`original-proxy.json`。

## 风险与边界

- **备份含明文节点信息**：`source.yaml` / `override.yaml` 原文进入备份文件，已用 UI 警示；如安全要求变化可改为「不含原文的元数据备份」，但将无法用于恢复配置。
- **凭据不可恢复**：订阅完整 URL / DPAPI 密文不导出；阶段 B 恢复后远程订阅需重新导入 URL，界面与文档明确。
- **白名单设置键**：当前仅 `basic_settings`；未来新增设置键时必须加入 `EXPORTED_SETTING_KEYS`，否则不会进入备份（单测 / 代码评审关注）。
- **一致性与并发**：创建备份时不同步锁定后台自动更新 / 规则写入，可能在极端并发下出现元数据与原文版本轻微不一致；文件均原子替换不会读到半截内容，阶段 B 恢复后必须经 `mihomo -t` 校验兜底。
- **诊断只覆盖核心日志**：应用 / 操作日志模块未实现（I-011），诊断中的日志仅为当前会话核心日志（最多 100 条）与落盘信息；不导出历史 `core.log` 全文（仅输出路径 / 大小与内存最近条目）。
- **只读状态快照**：诊断由多个只读查询顺序拼接，生成瞬间核心 / 代理状态可能变化，各节反映读取时刻状态；不额外冻结系统。
- **大包 IPC**：导出 / 备份上限 32 MiB，经 IPC 返回字符串；在限制内可接受（导入本地配置已使用 5 MiB 文本 IPC）。
- **不引入 Shell / 对话框**：不提供打开目录 / 另存为对话框，下载经浏览器 Blob；若 WebView2 下载行为在不同环境不同，E2E 以 IPC 内容与 UI 触发为准并如实记录边界。
- **阶段 B 依赖**：恢复逻辑需设计整体替换 / 合并策略、数据库事务与文件回滚、凭据缺失提示、`mihomo -t` 校验与核心重启提示，不在本轮实现，避免半成品入口。

## 待确认点（开工前）

1. **本轮范围**：P3-007 拆为 A（本轮：配置备份 / 版本管理 + 诊断导出 + 数据目录只读展示）与 B（后续：配置与数据恢复 + 重置流程）；本轮完成后 P3-007 保持进行中，待 B 完成后整体收尾。
2. **配置备份**：单文件 JSON（`format=lanbridge-config-backup`, `formatVersion=1`），包含基础设置、配置元数据与 `source.yaml` 原文、路由 / 进程规则、`override.yaml`；不包含订阅完整 URL / DPAPI 凭据、Controller Secret、运行配置 / 缓存 / GeoData / 日志 / 系统代理状态。本地版本存 `<app_data>/backups/config-versions/`，手动创建，保留最近 10 份，单包上限 32 MiB；版本列表可导出 / 二次确认删除，恢复留阶段 B；现有运行配置备份（5 份）不变。备份含明文节点信息需显著提示。
3. **诊断导出**：只读生成脱敏纯文本（`lanbridge-diagnostics-<UTC>.txt`，不落盘），含各状态分节与最近 100 条核心日志；不含配置 / 规则原文、DNS 策略与服务器明细、订阅 URL、凭据、Controller Secret、注册表原始代理地址、自动启动命令路径；用户目录替换为 `%USERPROFILE%`；支持预览 / 复制 / 下载。
4. **交互与边界**：设置页新增「数据与维护」区块并移除占位项；导出沿用「先生成内容、再下载 / 复制」模式，不新增文件系统 / 对话框插件、capabilities 权限或 npm / cargo 依赖；数据目录仅只读展示 + 复制路径，不做打开目录。

## 实际结果

### 阶段 B（2026-12-26 完成）

- **后端（Rust）**：
  - `models/maintenance.rs`：新增 `RestoreConfigRequest`（`sourceKind` / `fileName` / `content` / `mode`）、`ConfigRestoreOutcome`（`sourceLabel` / `mode` / `snapshot` / `summary` / `warnings` / `runtimeConfigChanged` / `restartRequired` / `state` / `restoredAtMs`）、`AppResetResult`（`scope` / `snapshot` / `coreStopped` / `state` / `warnings` / `completedAtMs`）。
  - `maintenance/mod.rs`：常量 `SNAPSHOT_SOURCE_PRE_RESTORE = "pre_restore"`、`SNAPSHOT_SOURCE_PRE_RESET = "pre_reset"`、`MAX_RESTORE_OVERRIDE_BYTES = 2 MiB`、`MAX_RESTORE_PROFILES = 200`；`MaintenanceGuard`（RAII 进程内维护标记，`Drop` 复位）与 `is_maintenance_active()`；`message_of` 提取内部错误文案；`pub mod restore; pub mod reset;`。
  - `maintenance/service.rs`：`collect_bundle_with_source`、`create_version_with_source`（`source` 参数；既有 `create_backup` 委托 `manual`）；`current_summary`、`invalid_name_error` 提升 `pub(crate)`。
  - `database/restore.rs`（新建）：`ConfigDbState`、`Database::apply_config_state`（单事务整表替换 profiles / routing_rules / process_rules + 白名单设置 UPSERT / DELETE）、`Database::clear_config_data`（单事务清空 profiles / routing_rules / process_rules / app_settings，保留 `schema_migrations`）；`database/process_rules.rs::insert_process_rules` 提升 `pub(super)`；`database/mod.rs` 注册。
  - `rules/service.rs`：`render_override_from_existing(existing, tables)`（纯函数，供恢复流程在既有覆写文本上重写 `rules` 段）与 `validate_rule_tables(routing, process)`（合并后统一规范排序 + 全部业务校验）。
  - `maintenance/restore.rs`（新建）：`RestoreMode::{Replace, Merge}`、`restore_config`、`validate_bundle_content`（先于任何写入 / 快照：JSON 解析只报行列；`format` / `formatVersion == 1` / `appVersion` / `source` / 安全 profile id / `filePath` 匹配 / `sourceUrl` 无控制字符长度 / 启用配置必须带原文且最多 1 个 / `routingRules` 禁进程类型并规范化 / `processRules` 规范化 / 目标规则表联合校验 / `overrideYaml` ≤ 2 MiB 且顶层映射）；`compose_candidate` + `prepare_validated_candidate`（真实 `mihomo -t`，失败「运行配置校验未通过，未执行恢复：…」，不改任何数据、不建快照）；`create_version_with_source(..., pre_restore)` 创建恢复前快照；`db.apply_config_state` → 原子写原文 / 删除多余目录 / 写或删 `override.yaml` → `install_validated_candidate`；`rollback_restore` 在数据库写入后的任一文件 / 安装失败时回滚 DB、原文文件与覆写并返回附带「；已回滚本次恢复」的错误（快照保留）；replace 成功后 `credentials::remove` 尽力清理旧凭据密文；警告（TUN 段已移除 / 原始原文缺失 / 远程订阅缺少凭据 / 合并模式保留当前额外配置与覆写键等）；`restart_required = core_running && runtime_config_changed`（不自动停止或重启核心）。
  - `maintenance/reset.rs`（新建）：`ResetScope::{Config, All}`、`reset_app_data`：进入 `MaintenanceGuard` → 核心运行中先 `clear_tun_config_on_core_stop`（失败仅 warning）→ `proxy.restore_before_core_stop()`（仅 `ConflictPreserved` / `CorruptState` / `Failed` 计入 warnings）→ `manager.stop()`（失败返回「停止核心失败，未执行重置：…」，数据未改动）→ 核心未运行时同样条件恢复系统代理 → `notice.clear()` → 最小配置 `compose_candidate(None, None, secret)`（`config` 复用当前 Secret，`all` 生成新 Secret）+ 真实 `mihomo -t` → 仅 `config` 创建 `pre_reset` 快照 → `db.clear_config_data()` + 删除 `profiles/`、`secrets/`、`custom/` → `all` 额外 `manager.clear_logs()` 并删除 `backups/`、`mihomo/backups/`、`mihomo/logs/`、`mihomo/{cache.db,config.yaml,config.yaml.tmp,tun-helper-spec.json,tun-helper-status.json}` 与 `<data_dir>/system_proxy_state.json`（保留 `geoip.metadb` / `geosite.dat`）→ `config` 走 `install_validated_candidate`（旧配置入 `mihomo/backups`），`all` 直接 rename 候选文件（不产生旧配置备份）；结果含 `snapshot`（`all` 为 null）、`coreStopped`、`warnings`。
  - `mihomo/process.rs`：新增 `MihomoProcessManager::clear_logs()`；`mihomo/logs.rs`：`LogStore::clear()` 清空内存缓冲并释放日志文件句柄（删除前避免 Windows 占用）。
  - `profiles/service.rs`：`refresh_profile` 开头与 `auto_update_tick` 检查 `maintenance::is_maintenance_active()`（维护期间拒绝 / 跳过后台订阅更新）。
  - `commands/maintenance.rs`：新增 `restore_config_from_backup(app, db, basic, request)` 与 `reset_app_data(app, db, basic, scope)`（成功 / 失败后同步 `BasicSettingsManager` 关闭行为；无效 scope 返回 `AppError::Maintenance("重置范围无效（仅支持 config / all）")`）；`lib.rs` 注册 2 个命令并更新命令清单注释（IPC 共 61 个命令）。无新 crate / npm 依赖、无新 capabilities、无新迁移（schema 仍为 3）。
- **前端**：
  - `types/maintenance.ts`：`RestoreMode`、`RestoreConfigRequest`、`ConfigRestoreOutcome`、`ResetScope`、`AppResetResult`。
  - `services/tauri.ts`：`restoreConfigFromBackup(request)`、`resetAppData(scope)`。
  - `hooks/use-maintenance.ts`：`syncAfterConfigMutation`（写回 `MAINTENANCE_STATE_KEY` 并 invalidate `["profiles"]` / `["rules"]` / `["dns"]` / `["basic"]` / `["tun"]` / `["system"]` / `["proxies"]` / `["mihomo","status"|"runtime-status"|"logs"]`）；`useRestoreConfigFromBackup()`、`useResetAppData()`。
  - `features/settings/DataMaintenanceSection.tsx`（扩展，约 1100 行）：版本项新增「恢复」按钮（`restore-config-backup-<fileName>`，选中后高亮并在恢复区显示来源）；新增「配置恢复」区块（`restore-block`）：恢复方式二选一（`restore-mode-replace` / `restore-mode-merge` + 语义说明）、从本地版本或备份文件恢复（`restore-file-input` 隐藏 `<input type="file" accept=".json,application/json">` + `choose-restore-file`，读取前校验 32 MiB 上限 / 空内容 / `file.text()` 失败，选中后显示文件名与大小 + `remove-restore-file`）、确认面板（`restore-confirm-panel`：来源 / 方式 / 四条风险说明（自动快照、凭据不可恢复、核心运行中不自动重启、整体替换会删除备份中不存在的项目）、`confirm-restore-config` / `cancel-restore-config`）、失败面板、结果面板（`restore-result-panel`：来源 / 摘要 / 快照 / 运行配置是否更新 / 警告列表 / `restartRequired` 时 `restore-restart-hint` + `restart-core-after-restore`（执行 `stop` + `start` 核心并刷新查询）/ 运行配置未变时的 `restore-runtime-hint` / 重启后的 `restore-restarted-hint`）；新增危险区样式「重置」区块（`reset-block`）：`open-reset-config` → `reset-config-confirm-panel`（`confirm-reset-config` / `cancel-reset-config`）、`open-reset-all` → `reset-all-confirm-panel`（需勾选 `reset-all-ack` 才启用 `confirm-reset-all-data`，说明不创建快照且不可恢复 / `cancel-reset-all-data`）、`reset-result-panel`（范围 / 核心与系统代理说明 / 快照或未创建 / 警告 / `close-reset-result`）；操作中 `fieldset[disabled]` 与 `actionBusy` 禁用全部危险操作。
  - `features/settings/SettingsPage.tsx`：页头描述与徽标补充「配置恢复 / 分级重置」。
- **验证**：
  - `cargo check --lib` 0 warning；全量 `cargo test --lib` **276 passed / 0 failed**（新增 16 项：恢复请求 / 结果序列化、备份包校验各分支、整体替换 / 合并规则与覆写合并、数据库 `apply_config_state` / `clear_config_data`、重置范围解析、恢复与重置前置校验等；全量偶发项未再出现）。
  - `pnpm typecheck`、`pnpm build` 通过。
  - 桌面会话 + CDP + 真实 Mihomo v1.19.35 `-t` + 真实注册表系统代理 + 本地订阅 / 代理桩端到端 **27 / 27 通过**、0 控制台错误：脚本 `E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/e2e-phase-b.mjs`、结果 `results-phase-b.json`、输出 `run-phase-b.out`、基线 `baseline-phase-b.json`、截图 `b01-merge-confirm.png` ~ `b12-reset-all-result.png`、夹具 `phase-b-fixtures/`。覆盖：B0 UI 基线；B1 造数据并创建备份 v1；B2 构造 S1（第二扩展配置、路由规则、进程规则、关闭行为 `minimize`、override 追加 `hosts` 顶层键）；B3 合并恢复确认 / 取消 / 确认 → 备份项覆盖、当前额外规则 / 配置与 `hosts` 保留、`pre_restore` 快照、`override.yaml` 重写（B3a–B3c）；B4 整体替换（警告含缺少订阅凭据、清理旧凭据密文与多余目录、DNS / 设置 / 覆写回到备份、快照记录 S2，B4a–B4c）；B5 上传含 `tun:` 段的备份文件（选中 / 移除 / 重新选择 / 恢复、警告 TUN 已移除、运行配置未变化时无重启提示）；B6a UI 坏文件 `formatVersion=2` 错误「不支持的配置备份格式版本：2」且指纹不变；B6b UI 33 MiB 超限文件在读取前被拒；B6c IPC 20 例非法请求（非 JSON / 空内容 / format / formatVersion / 未知设置项 / 基础设置内容无效 / 两个启用配置 / 启用缺原文 / 路径穿越 id / 原文路径不匹配 / 非法 YAML / 普通规则混入进程类型 / 重复规则 id / 覆写非法 YAML / `GhostPolicy` 真实 `-t` 拒绝 / 不存在版本 / 非法版本名 / 非法方式 / 非法来源类型 / 缺少文件内容）全部返回可读错误且无数据 / 快照变化；B7 核心运行中恢复（真实 DNS 保存使 `config.yaml` 含 9.9.9.9 且 `restartRequired`）→ 核心 PID 不变、显示重启提示、点击「重启核心」后新 PID 就绪；B8 启用真实系统代理后清空配置数据（取消无副作用；确认后核心停止、注册表按原始快照恢复、状态文件删除、配置 / 规则 / DNS / 基础设置清空、`pre_reset` 快照存在且记录原关闭行为、版本目录 / 运行配置备份 / 日志 / `cache.db` / GeoData 保留、最小配置复用原 Secret，B8a–B8c）；B9 清空全部应用数据（未勾选复选框禁用；确认后版本目录 / 运行配置备份 / 日志 / `cache.db` / 临时文件 / `profiles` / `secrets` / `custom` / `system_proxy_state.json` 全部不存在、新 Secret ≠ 旧、GeoData 哈希不变、可再次启动 / 停止核心，B9a–B9d）；B10 无残留进程、系统代理与 Run 注册表与基线一致。
  - 测试后隔离测试 AppData 删除；真实用户 `%APPDATA%\com.lanbridge.desktop` 先整体备份为 `com.lanbridge.desktop.p3-007b-userbak`，结束后移回并核对 20 项逐项一致；清理临时启动器 `src-tauri/examples`、`target/debug/{examples,incremental,build/lanbridge}`、Vite 与桩进程；系统代理注册表为 `ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、`ProxyOverride` 原值、无 `AutoConfigURL` / `AutoDetect`，Run 无 `LanBridge`。
- **已知边界（阶段 B 如实记录）**：
  - 凭据不可恢复：备份不含 DPAPI 密文与完整订阅 URL，恢复后远程订阅需重新导入 URL（结果警告列出）。
  - 备份中的 `tun:` 段在恢复 / 合并时一律移除（TUN 仍需用户在设置页显式启用并确认 UAC）。
  - 合并恢复保留当前配置中未被备份覆盖的非规则 / 非 DNS / 非 TUN 顶层覆写键（实测保留 `hosts`）；`override.yaml` 由 `render_override_from_existing` 序列化重建，原始注释行不保留；合并时 `dns` 段来自备份覆写文本。
  - 核心运行中恢复 / 重置不自动重启核心：恢复返回 `restartRequired` 由 UI 提供一键重启；`all` 范围清空后核心保持停止状态。
  - 清空全部应用数据不创建快照（不可恢复，需勾选确认）；`config` 范围创建的 `pre_reset` 快照可再次用于恢复。
  - 维护期间后台订阅刷新 / 自动更新被拒绝或跳过（进程内 `MaintenanceGuard`，非跨进程锁）；合并 / 替换在数据库写入后才保存旧文件并支持失败回滚，若进程在写入与安装之间被强杀，快照仍可用于再次恢复。

### 阶段 A（2026-12-25 完成）

- **后端（Rust）**：
  - `core/error.rs`：新增 `AppError::Maintenance(String)` → `#[error("维护错误：{0}")]`。
  - `database/settings.rs`：新增 `SettingRow { key, value_json, updated_at_ms }` 与 `list_settings_by_keys(db, keys)`（参数化 `IN`、`ORDER BY key ASC`、空列表返回空）；新增单测。
  - `database/mod.rs`：`Database::schema_version()`（`MAX(version) FROM schema_migrations`，缺省 0）。
  - `models/maintenance.rs`：`ConfigSummary`、`ConfigVersionEntry`、`ConfigBackupCreateResult`、`ConfigBackupExport`、`MaintenanceState`、`DiagnosticsExport`（camelCase）。
  - `maintenance/mod.rs`：常量（`backups/config-versions`、`config-version-<ms>.json` / `.meta.json`、保留 10 份、单包 32 MiB、`lanbridge-config-backup` v1、`EXPORTED_SETTING_KEYS = ["basic_settings"]`、诊断格式版本 1、日志上限 100）、`MaintenancePaths`、纯函数 UTC 格式化（无 chrono）。
  - `maintenance/bundle.rs`：备份自有结构（`ConfigBackupBundle` 等）与 `build_bundle` / `summarize` / `serialize_bundle`（pretty JSON；不含 `credentialRef` / 密文 / 完整 URL / Secret / 运行配置）。
  - `maintenance/service.rs`：收集当前逻辑配置（白名单设置、profiles 元数据与 `source.yaml` 原文（缺失置 `null` 并计入 `missingSourceCount`）、路由 / 进程规则、`override.yaml` 原文）→ 序列化校验 ≤32 MiB → 原子写包与 meta（meta 失败删包回滚）→ 清理超出 10 份的最旧版本（仅严格命名文件）；`get_state`、`create_backup`、`list_versions`（严格命名、容错忽略损坏 / 越界条目、`sizeBytes` 取实际文件大小、按 `createdAtMs` 倒序）、`export_version`（只读、返回 `content` 与稳定 `downloadName = lanbridge-config-backup-<UTC YYYYMMDD-HHMMSS>.json`）、`delete_version`（删包与对应 meta；严格校验文件名并拒绝 `../` / `.meta.json` / 不存在版本）。
  - `maintenance/diagnostics.rs`：`export_diagnostics(app)` 只读汇总（`get_app_info` / `get_backend_health` / 核心信息 / 端口 / 状态 / 运行时 / 最近 100 条日志 / 系统代理 / TUN / DNS / 规则 / 配置统计 / 基础设置与托盘 / 版本计数），`render_diagnostics` 字段白名单纯函数、`redact_user_path` → `%USERPROFILE%`、所有自由文本二次 `sanitize_log_line`；`fileName = lanbridge-diagnostics-<UTC YYYYMMDD-HHMMSS>.txt`，不落盘；不输出订阅 URL / 凭据 / Controller Secret / 配置与规则原文 / DNS 服务器与策略域名 / `currentProxyServer` 与 `AutoConfigURL` 原文 / 自动启动命令与路径。
  - `commands/maintenance.rs`：`get_maintenance_state`、`create_config_backup`、`export_config_backup`、`delete_config_backup`、`export_diagnostics`（async）；`commands/mod.rs`、`models/mod.rs`、`lib.rs` 注册。
  - `security/redact.rs`：`is_boundary` / `is_value_delimiter` 补齐中文全角标点（`:；，。、（）【】「」『』“”‘’` 等），避免全角标点后敏感键值漏脱敏；新增单测 `redacts_sensitive_keys_after_fullwidth_punctuation`。
  - 未改动 `profiles/backup.rs` 与运行配置备份（5 份）行为；无新 crate / npm 依赖、无新 capabilities、无新迁移脚本（schema 仍为 3）、无新插件。
- **前端**：
  - `src/types/maintenance.ts`、`services/tauri.ts` 5 个函数（`getMaintenanceState` / `createConfigBackup` / `exportConfigBackup` / `deleteConfigBackup` / `exportDiagnostics`）；`hooks/use-maintenance.ts`（`["maintenance","state"]`，`staleTime: 0`、不轮询；创建 / 删除 `onSuccess` 写回状态，导出 / 诊断 mutation 每次重置）。
  - `features/settings/DataMaintenanceSection.tsx`（新建）：应用数据目录只读展示 + 复制路径；配置备份与版本（当前摘要、含明文节点信息警示、保留 10 份 / 单包 32 MiB 上限说明、「恢复功能将在后续阶段提供」、创建、导出结果面板与「下载备份文件」、版本列表倒序含时间 / 大小 / 摘要徽标 / 导出 / 二次确认删除、空状态）；诊断信息导出（生成、预览 `<pre>`、下载、复制文本、关闭）。下载经 `Blob` + `<a download>`，复制经 `navigator.clipboard`，不新增插件 / 权限 / 依赖。
  - `features/settings/SettingsPage.tsx`：移除「数据与维护」占位（占位卡仅剩「代理与核心设置」），在 TUN 区块后接入 `DataMaintenanceSection`，更新页头描述与徽标。
- **验证**：
  - `cargo check --lib` 0 warning；全量 `cargo test --lib` **260 passed / 0 failed**（新增 27 项：错误 / 设置仓储白名单查询 / schema 版本 / 时间格式化 / 备份包结构与脱敏字段 / 版本创建 / 列表 / 导出 / 删除 / 保留上限 / 文件名校验 / 超限拒绝 / 时间戳碰撞 / 诊断渲染与全字段脱敏 / 路径替换 / 全角标点脱敏等）。
  - `pnpm typecheck`、`pnpm build` 通过。
  - 桌面会话 + CDP + 真实 Mihomo v1.19.35 + 本地订阅 / 代理桩端到端 **32 / 32 通过**、0 控制台错误：标准输出 `E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/run4.out`、结果 `results.json`、截图 `01-maintenance-initial.png` ~ `06-after-restart.png`（同目录）。覆盖：隔离数据目录基线（目录路径、摘要 0、空版本、占位移除）；导入本地（含节点密码 sentinel）与远程订阅（URL 带 token、生成 DPAPI 密文）并启用、新增路由规则与进程规则、保存 DNS 覆写（`override.yaml` 含 `dns` + `rules`）、注入覆写 sentinel；UI 创建备份 → 包 / meta 一致、内容含白名单设置与原文 / 规则 / `override.yaml`，不含 `credentialRef` / token / 密文 / Controller Secret / 运行配置 / `dns` 设置；导出返回内容与磁盘一致且只读、下载按钮被拦住验证 `download` 文件名与 `blob:` href；连续创建至 12 份 → 仅保留最新 10 份、最旧包与 meta 删除、目录内 canary 保留；二次确认取消不删 / 确认同时删除包与 meta；`../lanbridge.db` / `.meta.json` / 不存在版本返回可读错误且文件哈希不变；核心未运行时诊断含各分节 / `进程状态：已停止` / `（暂无核心日志）`、不含全部 sentinel 与 `C:\Users\`、用户目录显示 `%USERPROFILE%`、复制经 `Get-Clipboard` 读回一致；启动真实核心后诊断含运行态 / 运行时配置 / 真实最近核心日志且仍无敏感值；生成诊断前后配置 / 覆写 / 运行配置 / 密文 / 备份文件哈希与核心 PID 不变；强杀后核心随 Job Object 终止、重启应用版本与导出内容一致；结束无残留进程，系统代理注册表与 Run 键与原始快照一致，真实用户 `%APPDATA%\com.lanbridge.desktop` 已原样恢复并 `diff -rq` 一致。
- **已知边界（阶段 A 范围内如实记录）**：
  - `sanitize_log_line` 保留 `\t` 且不折叠 `\n`：核心日志消息若本身内嵌换行，诊断 `[最近核心日志]` 中该条会输出额外续行（每行均经二次脱敏、无伪造前缀）；登记为 I-025（低），后续可在诊断输出时折叠换行。
  - 备份创建时不与后台自动更新 / 规则写入共用全局锁（极端并发下包内元数据与原文版本可能轻微不一致；文件均原子替换；阶段 B 恢复已通过真实 `mihomo -t` 校验兜底，并新增维护标记拒止恢复 / 重置期间的后台订阅更新）。
  - 阶段 A 交付时恢复 / 重置未实现；阶段 B 已补齐（见上方「阶段 B（2026-12-26 完成）」），UI 不再显示「恢复功能将在后续阶段提供」。
  - 端到端下载通过拦截 `HTMLAnchorElement.prototype.click` 验证 `download` 属性与 `blob:` href（不实际写入用户 `Downloads`）；真实保存对话框 / 默认下载目录行为由浏览器 Blob 下载机制决定，不在本轮验证范围。
