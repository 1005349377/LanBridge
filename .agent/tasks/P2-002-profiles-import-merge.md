# P2-002 · 订阅 / 本地配置导入、合并与备份（Profiles）

| 项 | 内容 |
|---|---|
| 编号 | P2-002 |
| 阶段 | P2 · 基础代理 |
| 状态 | ✅ 完成（2026-12-23） |
| 依赖 | P2-001（SQLite 数据层与配置元数据） |
| 开始日期 | 2026-12-23 |

## 目标

实现真实订阅与本地 YAML 配置导入：原始内容落盘、URL 凭据用 DPAPI 保护、原始订阅 / 用户自定义覆写 / 最终运行配置三层可追踪合并、`mihomo -t` 真实校验与失败回滚、运行配置备份恢复，并接入「配置」页面。完成后导入真实配置即可为 P2-003 的节点切换与 P2-004 的系统代理提供可运行核心配置。

## 范围

- 做：
  - **凭据保护** `src-tauri/src/security/credentials.rs`：Windows DPAPI（当前用户范围，`CryptProtectData` / `CryptUnprotectData`，禁止 UI 提示），密文写入 `<app_data>/secrets/<ref>.bin`，引用名存 `profiles.credential_ref`；提供 `protect_to_file(ref, bytes)`、`unprotect_from_file(ref)`、`remove(ref)`；不向 IPC / 日志 / 错误暴露明文；长度上限（如 8 KiB）。依赖 `windows-sys` 最小 feature（Cryptography / Foundation / Memory，以实际编译为准）。
  - **URL 脱敏**：`security/redact.rs` 增加 `sanitize_url(url)`（复用现有扫描规则：userinfo → `***`、敏感查询参数值 → `***`、其余保留），用于 `source_url` 展示字段与错误信息；单测覆盖含 token 的订阅 URL、带账号密码 URL、普通 URL 不变。完整 URL（含敏感部分）仅在需要下载/更新时由 DPAPI 取回，不进数据库、不进 IPC、不进面板。
  - **文件布局**：
    - 原始配置：`<app_data>/profiles/<id>/source.yaml`（订阅/本地原文，原子写）；
    - 用户自定义覆写：`<app_data>/custom/override.yaml`（全局一层，与 profile 解耦；后续 P3 规则界面写入此文件，本任务实现合并支持与格式约定，不提供编辑 UI）；
    - 运行配置：维持 `<app_data>/mihomo/config.yaml`（与 P1 路径一致，`process.rs` 启动流程改动最小）；
    - 运行配置备份：`<app_data>/mihomo/backups/config-<timestamp>.yaml`，最多保留 5 份。
  - **导入命令**（`commands/profiles.rs` 扩展）：
    - `import_local_profile(name, content)`：前端 `<input type="file">` 读取文本传入（不依赖文件系统权限）；Rust 侧强校验大小上限（如 5 MiB）与 YAML 可解析、顶层为映射；保存原文与元数据（`source_type = local`）；YAML 格式错误返回可读位置信息。
    - `import_remote_profile(name, url, autoUpdateInterval?)`：仅允许 `http` / `https`；下载大小上限（Content-Length 预检 + 流式计数，如 5 MiB）、连接/总超时、重定向次数上限；非 2xx 状态给出可读错误且不保存半截内容；下载成功后先校验再保存；完整 URL 走 DPAPI，`source_url` 存脱敏值。**需验证**：`reqwest` 当前 `default-features = false` 下是否支持系统/环境代理（用户常需经现有代理拉取订阅）；如不支持，增加最小 feature（如 `system-proxy`，以实现时实际可用的 feature 为准），不得关闭 TLS 证书校验。
    - `refresh_profile(id)`：远程配置用 DPAPI 取回完整 URL 重新下载；成功且新运行配置合成 / 校验通过后才更新 `source.yaml` 与 `last_updated_at`、清空 `last_error`；任一步失败保留旧 `source.yaml` 与旧 `config.yaml`，写入脱敏后的 `last_error`。
    - `enable_profile` / `disable_profile`（或扩展 `set_enabled_profile`）：启用时执行合成 + `mihomo -t` 校验；校验失败回滚启用状态并返回原因（保留上一个可用运行配置）；成功返回 `restartRequired`（核心运行中时为 `true`，界面提示重启核心生效，不自动重启）。
    - 备份管理：`list_config_backups`、`restore_config_backup(fileName)`（恢复同样先校验、备份当前再替换，返回 `restartRequired`）。
  - **合并器**（`src-tauri/src/profiles/` 新模块或 `mihomo/config.rs` 扩展，二选一并在 `decisions.md` 记录）：
    - 三层优先级：① 应用托管运行参数（当前端口 / Controller 监听 / Secret，沿用 `config.rs` 复用逻辑）→ ② 当前启用 profile 的 `source.yaml` 非托管键 → ③ `custom/override.yaml`。
    - 托管键始终取应用值，订阅**不得改写**：`port`、`socks-port`、`mixed-port`、`allow-lan`、`bind-address`、`external-controller*`、`secret`、`mode`、`log-level`、`profile`；P3 之前同时剥离订阅中的 `tun`、`listeners`（避免未经授权启用入站 / TUN）。
    - `rules` 合并：`override.rules` 在前（用户规则优先）+ 订阅 `rules` 在后；其它顶层键由 override 覆盖 profile。合并结果确定性生成并写 `config.yaml`，**不回写** `source.yaml` 与 `override.yaml`——更新订阅只替换原始层，用户覆写天然保留。
    - 无启用配置时保持 P1 的最小托管配置（向后兼容，P1 测试继续通过）。
    - 写入流程：生成候选配置 → 真实 `mihomo -t -d <working_dir> -f <候选文件>` 校验（复用 `binary::hidden_command`）→ 通过后备份旧 `config.yaml`（轮替保留 5 份）→ 原子 rename；失败时保留旧配置并返回截断、脱敏后的 `mihomo -t` 关键错误行。
    - 生成的运行配置显式启用 `profile: store-selected: true`（P2-003 节点选择持久化依赖）。
  - **自动更新**：后台任务（`tauri` setup 后启动，tokio 周期检查，如每 60 秒）对 `source_type = remote`、`auto_update_interval > 0` 且已超过间隔的**已启用**配置执行刷新；与手动刷新共用同一核心逻辑并单飞（同一 profile 不并发）；失败记 `last_error` 并按间隔重试；成功且为启用配置时重新合成/校验/应用（核心运行中按 `restartRequired` 语义处理，不强制重启核心）。调度判断做成可注入时钟 / 可直接调用内部函数的纯逻辑以便测试。
  - **前端「配置」页** `src/features/profiles/ProfilesPage.tsx`（替换占位）：
    - 列表：名称、来源类型徽标（本地 / 远程）、启用状态、更新时间、自动更新间隔、上次失败原因（脱敏 `lastError`）；加载骨架 / 失败重试 / 空状态；操作后 invalidate 列表。
    - 导入本地 YAML：名称 + 文件选择（读取文本）→ `import_local_profile`，大小/格式错误如实展示。
    - 导入远程订阅：名称 + URL + 自动更新间隔（关闭 / 1h / 6h / 24h 等固定档）；提交中 / 失败原因展示。
    - 操作：启用 / 停用（pending、校验失败回滚后的错误展示）、重命名、删除（二次确认）、立即更新（pending、失败保留旧配置说明）、核心运行中变更后的“需重启核心生效”提示。
    - 运行配置备份区块：最近 5 份（时间、大小、来源文件）、恢复按钮（恢复前确认、校验失败提示）。
    - 所有数据来自命令，不展示模拟订阅。
- 不做：
  - 规则 / 策略图形化编辑（P3；仅预留 `override.yaml` 合并层）；
  - 节点切换、延迟测试（P2-003）；系统代理（P2-004）；
  - 配置内容 diff 视图、多配置并行运行、订阅剪贴板一键导入（后续按需求决定）。

## 实施方案

1. 先落 `security/credentials.rs` 与 `redact::sanitize_url`（含单测），再接导入流程，确保任何路径下凭据都不会进入 DB / IPC / 错误文本。
2. 定义 YAML 解析方式：引入维护中的 YAML 解析库（`serde_yaml` 停更，实现时优先选择 rsproxy 可用的维护分支，如 `serde_yaml_ng`；以 `Cargo.lock` 实际结果为准并在 `decisions.md` 记录）。解析为有序映射，保留顶层键顺序；区分「解析错误」（给行号/原因）与「结构错误」（顶层非映射、`rules` 非列表等）。
3. 合并器：纯函数 `compose(source: Option<&str>, override_yaml: Option<&str>, managed: &ManagedRuntime) -> Result<String>`，便于单测；`managed` 含端口、Secret、模式、日志等级、allow-lan、bind-address、store-selected 等。
4. 校验与备份：`validate_with_mihomo(dir, candidate_path)` 用真实 `mihomo -t`（捕获 stdout/stderr，拒绝超时或异常退出）；成功后备份 / 替换；失败路径全部写测试。
5. 前端：`types/profile.ts`、`services/tauri.ts`、`hooks/use-profiles.ts`、`ProfilesPage`；沿用现有 `Card` / `Badge` / `Skeleton` / 语义色规范；导航与侧边栏阶段文案在接入后更新（`nav-items.ts` 中配置页描述、阶段标签；`TopBar` / `Sidebar` 的当前阶段标识按阶段推进节奏决定是否调整）。
6. 测试：
   - DPAPI：protect → unprotect 往返一致（临时机密、临时 ref），文件内不含明文；空/超长拒绝；`sanitize_url` 规则覆盖。
   - 远程下载：本地 stub HTTP 服务测试成功、重定向限制、超时、非 2xx、超限截断、失败不落盘。
   - 合并器：订阅试图改写托管键 / `tun` / `listeners` 被覆盖或剥离；`override.rules` 始终在订阅规则之前；订阅更新后 override 保留；无启用配置回退到 P1 最小配置；`store-selected: true` 存在。
   - 真实 `mihomo -t`：合法配置通过；非法 YAML / 非法规则被拒且旧 `config.yaml` 保持不变；备份最多 5 份、恢复可用。
   - 导入流程（本地 + stub 远程）端到端：DB 元数据、`source.yaml`、`credential_ref` 密文文件、列表命令返回值不含完整 URL / 凭据。
   - 自动更新调度纯逻辑：到期 / 未到期、失败写 `last_error` 并按间隔重试、单飞。
   - 前端 `pnpm typecheck`、`pnpm build`；桌面会话启动后对页面做一次实际导入与启用验证（配合本地 YAML 测试配置）。

## 验收标准

- [x] 本地 YAML 与远程订阅均可真实导入；非法 YAML、超大内容、下载失败给出可读错误且不破坏现有配置
- [x] 订阅 URL 中的凭据与敏感查询参数不以明文出现在 SQLite、IPC 返回值、界面文案、`last_error` 与日志中；DPAPI 密文往返测试通过
- [x] 合并结果中托管键始终为应用值，订阅无法改写端口 / Controller / Secret / allow-lan / `tun` / `listeners`
- [x] 更新订阅不覆盖 `custom/override.yaml`；用户规则始终保留在合并结果中
- [x] `mihomo -t` 校验失败的配置不会替换当前 `config.yaml`，并保留上一个可用版本；备份列表与恢复可用
- [x] 启用配置后运行配置可被真实 Mihomo 启动并加载（若该配置包含真实节点，为 P2-003 提供可切换节点）
- [x] 自动更新到期间隔、失败记录与重试按规则工作
- [x] 「配置」页面加载 / 空 / 失败 / 操作 pending 状态齐全，数据全部来自后端
- [x] `cargo check` 0 warning、`cargo test --lib` 通过、`pnpm typecheck` / `pnpm build` 通过；文档更新

## 实际结果（2026-12-23）

### 依赖与模块

- 新增依赖：`serde_yaml_ng 0.10.0`（维护分支，有序 `Mapping` 保留顶层键顺序；`to_string` 对普通字符串不再加引号，`mihomo/config.rs` 断言相应调整）、`windows-sys 0.101.0`（`Win32_Security_Cryptography` / `Win32_Foundation` / `Win32_System_Memory`，DPAPI）、`reqwest 0.12` 增加 `system-proxy` feature（仍 `default-features = false` + `json` + `rustls-tls`，不关闭证书校验）。
- `src-tauri/src/security/credentials.rs`（新）：`SECRETS_DIR_NAME="secrets"`、`MAX_SECRET_BYTES=8 KiB`、`MAX_CIPHERTEXT_BYTES=64 KiB`；`protect_to_file` / `unprotect_from_file` / `remove` / `exists`；引用名 `validate_reference`（1–64 字符 `[A-Za-z0-9_-]`）；`CryptProtectData` / `CryptUnprotectData` 当前用户范围 + `CRYPTPROTECT_UI_FORBIDDEN`，密文以 `.bin.tmp` 原子写；错误不含明文。
- `security/redact.rs`：新增 `sanitize_url(raw)`：仅接受 `scheme://`；authority 中 `userinfo@` → `***@`；查询参数按 `SENSITIVE_KEYS` 值替换 `***`；fragment 含敏感键值时脱敏；普通 URL 不变；非 URL 文本截断兜底。
- `src-tauri/src/profiles/`（新）：
  - `mod.rs`：常量与 `ProfilePaths`（`data_dir`、`working_dir()`=`mihomo`、`override_path()`=`custom/override.yaml`、`profile_dir/source_path/relative_source_path`）；安全 profile id 校验；原子写文本/字节、读取可选文本、可读错误映射。
  - `compose.rs`：`ManagedRuntime`、`ComposeError`（Parse 带行列 / Structure）；`compose_runtime_config(source, override, managed)`：托管键（`port/socks-port/mixed-port/allow-lan/bind-address/external-controller* /secret/mode/log-level/profile`、`ipv6` 仅当合并层无显式值）始终取应用值；订阅中剥离 `tun`、`listeners`；`rules` = override 规则在前 + 订阅规则在后；override 覆盖同名非托管键并保留其它键顺序；显式 `profile.store-selected: true`；文件头写入中文说明注释；解析/结构错误给出「顶层必须是映射」「`proxies` 缺少 name」等可读文案。
  - `validate.rs`：`validate_with_mihomo(working_dir, candidate_path)`：先 `inspect_core().available`；隐藏窗口执行 `mihomo -t -d <working_dir> -f <candidate>`，并发读取 stdout/stderr，25 ms 轮询；`VALIDATE_TIMEOUT = 40s`（见 I-015）；失败汇总脱敏后的 error 关键行（≤5 行，每行 ≤300 字符），无 error 行时给出退出码说明。
  - `backup.rs`：`backups/` 下 `config-<unix_ms>.yaml`，最多保留 5 份（倒序裁剪）；`list_backups`、`create_backup`、`read_backup_text`、`existing_backup_path`；拒绝非法名与路径穿越；`BackupError` 可读。
  - `remote.rs`：`validate_url`（仅 http/https、≤2048 字符、无空白/控制字符、含主机且不以 `:` 开头）、`download_text`（响应 ≤5 MiB：Content-Length 预检 + 流式计数；重定向 ≤5 次；连接超时 10s、总超时 40s；非 2xx → `Status(code)`；空体 / 非法 UTF-8 / 超限分类；剥离 UTF-8 BOM；UA `LanBridge/<version>`；错误文本经 `without_url()` + 脱敏，不含 URL / token）；`reqwest` 开启 `system-proxy` 以支持经系统代理下载订阅。
  - `service.rs`：编排层（见下）。
- `models/profile.rs`：新增 `ProfileMutationResult { profile, restart_required, runtime_config_changed }`、`ConfigBackupEntry { file_name, size_bytes, created_at_ms }`、`ConfigRestoreResult { restored_from, restart_required }`；`DeletedProfile` 增加 `restart_required`；全部 camelCase 序列化。
- `core/error.rs`：新增 `AppError::Profile(String)`（前缀「配置错误：」）。
- `mihomo/config.rs`：`render_config` 改为复用 `compose_runtime_config(None, None, &ManagedRuntime::new(ports, secret))`；新增 `ensure_runtime_config(working_dir, ports)`（已有含有效 Secret 的配置原样保留，否则生成最小托管配置）；`process.rs` 与 `commands/mihomo.rs` 启动/准备配置改用该函数，避免覆盖合并后的运行配置。
- `commands/profiles.rs` 重写：`list_profiles`、`rename_profile`、`delete_profile`、`import_local_profile`、`import_remote_profile`（async）、`enable_profile`、`disable_profile`、`refresh_profile`（async）、`list_config_backups`、`restore_config_backup`；移除旧 `set_enabled_profile`；全部注册到 `lib.rs`。
- `lib.rs`：`setup` 打开数据库后调用 `reconcile_startup_config`（有启用配置时尽力重新合成 `config.yaml`，失败不阻断启动）；`tauri::async_runtime::spawn(profile_service::auto_update_loop(handle))`。
- `database/profiles.rs`：移除 `insert_profile` / `update_profile_source_state` / `update_profile_file_path` / `ProfileSourceType::as_str` 的临时 `#[allow(dead_code)]`。

### 关键行为

- **导入**：本地导入校验 5 MiB 上限、顶层映射与结构（`proxies`/`proxy-groups` 项须有非空 `name`、`rules` 为字符串列表等）；远程导入先校验 URL、下载、结构校验再入库；失败清理目录/凭据/记录，不落半截数据；远程 `credential_ref = sub-<uuid.simple()>`，完整 URL 用 DPAPI 加密后写 `secrets/<ref>.bin`，`source_url` 仅保存 `sanitize_url` 后的脱敏地址。
- **启用 / 停用**：启用 = 读取 `source.yaml` + `custom/override.yaml` + 现有 Secret → 合成候选 → 写 `mihomo/config.yaml.candidate` → 真实 `mihomo -t` 校验 → 通过后备份当前 `config.yaml`（≤5 份）→ 原子 rename 替换 → 事务设置启用状态（自动停用其它配置）；失败删除候选、保留旧配置并返回脱敏错误。停用当前启用配置时回退最小托管配置；`restart_required = core_running && runtime_config_changed`（核心运行中只提示、不自动重启）。
- **刷新订阅**：单飞表（`OnceLock<Mutex<HashSet<String>>>` + RAII `FlightGuard`，同配置并发返回「该配置正在更新中」）；远程取回并校验新原文；启用配置：合成候选 → 通过后先更新 `source.yaml` 再安装运行配置（安装失败回滚 `source.yaml`），非启用配置只更新 `source.yaml`；成功后写 `last_updated_at`、清 `last_error`；任一步失败保留旧 `source.yaml` 与旧 `config.yaml`，`last_error` 写脱敏摘要（≤500 字符，不含 URL/token），保留 `last_updated_at`。
- **自动更新**：`is_auto_update_due`（仅 remote + enabled + interval>0；`last_attempt = max(updated_at, last_updated_at)`，失败后从 `updated_at` 重新按间隔计时）、`due_profile_ids`、`auto_update_tick`（同步测试入口，返回触发刷新 id）、`auto_update_loop`（每 60 s；启动时先 `ticker.tick()` 跳过 tokio 首次立即 tick；读取托管状态决定 `core_running`）；使用最近一次已知 Secret，缺失时记 `last_error` 不发起下载。
- **备份与恢复**：`restore_config_backup` 校验文件名 + 存在性 + 真实 `mihomo -t`；内容与当前相同则跳过替换；否则先备份当前配置再原子写入，`restart_required` 同样按核心运行中且发生变化计算。
- **前端**：`src/types/profile.ts`；`services/tauri.ts` 新增 10 个配置命令封装；`hooks/use-profiles.ts`（`["profiles","list"]` 5s、`["profiles","backups"]` 15s 轮询；mutation `onSettled` 同时 invalidate 两类查询，`TError = Error`）；`ProfilesPage.tsx` 重写：导入本地/远程卡片（文件选择 `selected.text()` + 5 MB 前端预检、间隔档位 关闭/1h/6h/24h）、配置列表（骨架/错误重试/空态）、行操作（启用/停用/立即更新/重命名/删除二次确认，缺凭据与 `lastError` 提示）、运行配置备份区块（恢复二次确认、时间与大小）、页面级 success/warning 提示横幅（`restartRequired` 时提示到仪表盘停止并重启核心）、`ErrorBanner`（`role="alert"`）；`Sidebar` 阶段标签改为 `P2 / 阶段 P2 · 基础代理`，`nav-items.ts` 配置页描述更新。

### 验证

- `cargo check --lib`：通过，0 warning。
- `cargo test --lib`：**96 passed**（P2-002 新增 43 项：`redact` 4、`credentials` 3、`compose` 7、`validate` 4、`backup` 3、`remote` 8、`service` 14；其中真实 `mihomo -t` 与真实 `mihomo` 进程用例通过）。
- `pnpm typecheck`、`pnpm build`：通过（修复 `useMutation<TData, Error, TVars>` 的类型参数后 0 error；JS 463.93 kB / CSS 47.34 kB）。
- **桌面会话 + WebView2 CDP 端到端**（真实应用、真实 Mihomo 进程、本地 stub HTTP 订阅服务；`E:/WorkBuddy/2026-12-22-16-51-19/p2-002-e2e/e2e.mjs`，43 项断言 42 通过，唯一未计数项为脚本对错误文案的过严断言——`restore_config_backup("../lanbridge.db")` 实际被拒并返回「备份文件名无效：../lanbridge.db」，拒绝行为正确）：
  - 页面渲染、空态、文件选择（`DOM.setFileInputFiles` 触发真实 `<input type="file">` 读取）与导入提示；本地导入合法 / 结构非法 YAML（「顶层必须是映射」）/ 节点残缺配置；残缺配置启用被真实 `mihomo -t` 拒绝（`proxy 0 ... has unset fields`），运行配置字节级不变、无新备份、未启用；
  - 远程订阅导入（stub HTTP）成功，列表与页面仅显示 `http://127.0.0.1:18765/sub?token=***`，IPC / 页面均无明文 token；HTTP 500、非法协议（`ftp://`）失败不落库且错误不含 token / 完整 URL；
  - 启用远程配置生成 `config.yaml`（托管键 `port 7890 / socks-port 7891 / mixed-port 7893 / allow-lan false / bind-address 127.0.0.1 / mode rule / log-level info / external-controller 127.0.0.1:9090 / profile.store-selected true`；订阅注入的 `mode: global`、`allow-lan: true`、`external-controller: 0.0.0.0:9999`、`secret`、`tun`、`listeners` 被覆盖或剥离）；
  - 启动真实核心成功，Controller `/version` = `v1.19.35`、`ready=true`、`/configs` 返回 `mode=rule / allowLan=false / mixedPort=7893`；
  - 核心运行中「立即更新」：stub 第二次返回新节点，`config.yaml` 与 `source.yaml` 同步为 `订阅节点-刷新-1/2`，仍保留托管键，生成第 2 份备份，界面出现「请到仪表盘停止并重新启动核心后生效」；
  - 本地配置启用（覆盖 dns 与多条规则）、备份累积（3 份）、UI 恢复备份（二次确认，恢复后运行配置与目标备份一致，先备份当前配置，列表 4 份）、非法 / 不存在备份名被拒、UI 停用回退最小托管配置、UI 删除本地 / 远程配置（二次确认）后源目录、密文与记录清理完毕、列表为空；页面无明文 token / 密码；无控制台异常。
  - **补充验收**（`p2-002-e2e/extra.mjs`，11/11 通过）：真实写入 `custom/override.yaml`（含 `mode: global`、`allow-lan: true` 等托管键与 `unified-delay: true`、`dns`、规则）后启用本地 / 远程配置：override 非托管键生效、用户规则位于订阅规则之前、托管键仍为应用值；刷新订阅后 override 文件字节不变且合并层保留。远程配置运行期间：`secrets/sub-<uuid>.bin` 存在（278 B，DPAPI 密文）且不含明文 token（ASCII / UTF-16 / base64 检查）；扫描整个 `%APPDATA%\com.lanbridge.desktop`（15 个文件，含 DB / WAL / 密文 / 配置 / 日志 / 备份）均无明文 token；`list_profiles` 无 token 与 `credential_ref`；删除后 `secrets/` 为空。
  - **自动更新循环实测**（`p2-002-e2e/auto-update-live.mjs`，pass）：导入远程订阅（间隔 60 s）并启用后，前 8 s 未立即触发（`updatedAt` / `lastUpdatedAt` 不变、stub 无新请求）；启用后约 92 s（到期 60 s + 等待下一个 60 s 后台 tick）自动向 stub 发起 1 次刷新请求，`lastUpdatedAt` 更新、`enabled=true`、`lastError=null`，运行配置仍含订阅节点（内容相同未产生新备份，备份保持 5 份），核心未运行；随后清理配置与密文成功。

### 未做 / 遗留

- `override.yaml` 仅支持读取与合并，不提供界面编辑（P3 规则管理）；无配置内容 diff 视图、多配置并行运行、剪贴板一键导入。
- GEOIP / GEOSITE 规则在本地缺少 geodata 时，`mihomo -t` 与核心启动都会尝试联网下载 MMDB；离线 / GitHub 不可达时下载约 20 s 超时后失败（错误已可读，见 I-015 / I-006），不阻断其它配置。
- 自动更新 UI 仅提供固定档位（关闭 / 1h / 6h / 24h）；后台循环每 60 s 检查一次，实际触发时间相对到期时刻最多延迟约 60 s。

## 测试命令

```bash
cd src-tauri && cargo check && cargo test --lib
cd /d/project/loom_pc && pnpm typecheck && pnpm build
```
