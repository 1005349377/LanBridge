# P3-003 进程分流

- 阶段：P3 专业功能 · 第 3 项
- 依赖：P2-002（`custom/override.yaml` 三层合并、真实 `mihomo -t` 校验、备份替换）、P2-004（核心生命周期）、P3-001（规则物化 `override.yaml` 的 `rules` 段、规则页与真实 `mihomo -t` 校验）、P3-002（与 DNS 覆写段共存）
- 目标：新增 SQLite `process_rules` 表与进程规则服务，枚举本机真实运行中的进程并在规则页提供选择器，生成 `PROCESS-NAME` / `PROCESS-PATH` 规则；进程规则在用户规则中优先匹配，与规则页共享同一套物化、校验、备份与重启提示；Mihomo 默认 `find-process-mode` 下真实进程分流生效。

## 实测依据（真实 Mihomo v1.19.35，Windows 10 19045 x64）

探查目录 `E:\WorkBuddy\2026-12-22-16-51-19\p3-003-probe`（`probe.mjs` 驱动真实核心 `-t` 与启动，Node 客户端经 HTTP 代理 `127.0.0.1:17891` 访问本地目标 `127.0.0.1:18080`，curl.exe 作为对照进程）：

- 未配置 `find-process-mode` 时，规则 `PROCESS-NAME,node.exe,REJECT` + `MATCH,DIRECT`：Node 请求返回 `502`，核心日志 `[TCP] 127.0.0.1:59635(node.exe) --> 127.0.0.1:18080 match ProcessName(node.exe) using REJECT`；curl.exe 请求命中下一条 `Match using DIRECT` 并成功。说明默认模式即会为进程规则执行进程识别。
- `find-process-mode: always` 行为相同；`find-process-mode: off` 时进程规则不匹配（Node 返回 `200`，日志无 `(node.exe)`）；`find-process-mode: bogus` 被真实 `mihomo -t` 拒绝（`Parse config error: invalid find process mode`）。
- `PROCESS-NAME,NODE.EXE,REJECT` 仍命中 `node.exe`（进程名大小写不敏感）。
- `PROCESS-PATH,<node.exe 完整路径>,REJECT` 命中；路径全大写（`C:\USERS\...\NODE.EXE`）仍命中（路径大小写不敏感）；路径使用正斜杠 `/` 时**不命中**（Mihomo 记录的是 Windows 反斜杠路径）→ 应用层要求 `PROCESS-PATH` 使用反斜杠 Windows 路径。
- `PROCESS-NAME,<完整路径>,REJECT` 能通过 `-t` 但永不命中 → 应用层继续禁止 `PROCESS-NAME` 含 `/` 或 `\`。
- `PROCESS-NAME,,REJECT` 被真实 `mihomo -t` 拒绝（`missing subsequent parameters: PROCESS-NAME`）。
- 本机枚举使用 Windows 原生 `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` + `Process32FirstW/Process32NextW` 取 PID / 进程名，`OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW` 取完整路径；受保护进程可能无法打开 → `path` 为 `null`（仍可按进程名建立规则）。

## 范围

- **数据库迁移 `0003_process_rules.sql`**（新增版本，不修改已发布迁移）：
  - 新建 `process_rules`：`id`、`rule_type`（CHECK `PROCESS-NAME` / `PROCESS-PATH`）、`process_name`、`process_path`、`policy`（非空 ≤120）、`enabled`、`sort_order`、`created_at`、`updated_at`；`PROCESS-NAME` 要求 `process_name` 非空，`PROCESS-PATH` 要求 `process_path` 非空；索引 `(sort_order, created_at)`；
  - 将既有 `routing_rules` 中 `PROCESS-NAME` / `PROCESS-PATH` 行迁入 `process_rules` 并从 `routing_rules` 删除；两表分别按原 `(sort_order, created_at, id)` 重排 `sort_order`（保持相对顺序）。
- **模型 `models/process.rs`**：
  - `ProcessRule { id, rule_type: RuleType（仅 PROCESS-NAME / PROCESS-PATH）, process_name, process_path, policy, enabled, sort_order, created_at, updated_at }`（camelCase）；
  - `LocalProcess { name, path: Option<String>, pid }`、`LocalProcessList { processes, scanned_at_ms }`（camelCase）；
  - `RulesState` 扩展：`process_rules: Vec<ProcessRule>`、`process_find_mode: String`（合并后运行配置的 `find-process-mode`，缺省按 Mihomo 默认 `strict`）、`process_rule_limit: u32`。
- **数据层 `database/process_rules.rs`**：`list_process_rules`、`replace_process_rules`、`replace_rule_tables(routing, process)`（单事务同时全量替换两表，保证一致性）；既有 `replace_routing_rules` 保留给既有测试 / 单独路由表场景。
- **进程校验 `process/validate.rs`（纯函数）**：
  - `MAX_PROCESS_RULES = 200`，单条进程名 ≤260 字符、路径 ≤512 字符、策略 ≤120 字符；
  - 仅接受 `PROCESS-NAME` / `PROCESS-PATH`；
  - `PROCESS-NAME`：`process_name` trim 非空、无 `/` / `\`、无逗号 / 控制字符；`process_path` 仅作展示信息（可空，trim，≤512，无控制字符）；
  - `PROCESS-PATH`：`process_path` trim 非空、必须为 Windows 反斜杠路径（含 `\` 且不含 `/`）、无逗号 / 控制字符；`process_name` 仅展示（可空，≤260，无控制字符）；
  - 策略沿用规则校验（非空、≤120、无逗号 / 控制字符）；错误为可读中文；
  - 同步收紧 `rules/validate.rs`：`PROCESS-PATH` 拒绝正斜杠并给出 Windows 反斜杠提示（`PROCESS-NAME` 维持禁止路径分隔符）。
- **本机进程枚举 `process/enumerate.rs`**：
  - Windows API 枚举全部进程，按 `(小写进程名, 小写路径)` 去重（保留首个 PID 与路径大小写），按进程名 / 路径排序；跳过空名 / PID 0；
  - 路径不可读时不失败，`path: None`；枚举失败返回可读 `AppError::Process`；
  - 非 Windows 平台提供返回空列表的占位（仅保证编译）。
- **进程规则服务 `process/service.rs`**：
  - `list_local_processes() -> AppResult<LocalProcessList>`；
  - `create_process_rule` / `update_process_rule` / `delete_process_rule` / `set_process_rule_enabled` / `reorder_process_rules`：通过规则服务统一的 `commit_rule_tables` 完成（同一把 `override_lock`、同一事务性提交流程），错误映射为 `AppError::Process`；
  - 新规则追加到进程规则末尾；重排须提交当前全部进程规则 id；创建 / 编辑先规范化字段并拒绝重复（同类型 + 同进程 + 同策略）；单条校验失败不改库不改文件。
- **规则服务与物化 `rules/service.rs`**：
  - `RuleTables { routing, process }` 快照；`commit_rule_tables` 统一执行：读取旧表与旧覆写 → 变更 → 规范化顺序（进程规则保持顺序并重编号；路由普通规则在前、MATCH 恒最后）→ 校验（路由表拒绝 `PROCESS-NAME` / `PROCESS-PATH`，进程表按进程校验；合计 ≤2000 条、进程规则 ≤200 条；无重复）→ 渲染 `override.yaml`（保留 `dns` 与其它顶层键）→ 合成候选 → 仅当运行配置变化才真实 `mihomo -t` → 单事务替换两表 → 写好覆写文件 → 安装已校验候选（备份替换 `config.yaml`）；任一步失败回滚两表与旧覆写并清理候选；
  - 生效顺序：启用的进程规则（`sort_order`）→ 用户启用的普通规则（`sort_order`）→ 订阅规则 → 用户启用的 `MATCH`（订阅 `MATCH` 过滤规则保持 P3-001）；
  - `get_rules_state` 返回进程规则、总表规则、`process_find_mode`（解析合成运行配置中的 `find-process-mode`，缺省 `strict`）与 `process_rule_limit`；
  - `import_routing_rules`：解析文本后按类型分流，进程类型写入 `process_rules`，其余写入 `routing_rules`；重复 / 多余 MATCH 跳过计数；`export_routing_rules`：按生效顺序导出全部启用规则（进程规则在前，`PROCESS-NAME` / `PROCESS-PATH` 可直接重新导入）；
  - `validate_rules_config` 基于两表共同物化校验。
- **错误**：`AppError::Process(String)`（「进程错误：…」）；进程服务把共享提交流程的规则错误统一映射为进程错误。
- **命令 `commands/process.rs`**（注册于 `lib.rs`）：`list_local_processes`、`create_process_rule`、`update_process_rule`、`delete_process_rule`、`set_process_rule_enabled`、`reorder_process_rules`。
- **前端**：
  - `types/process.ts`（`ProcessMatchType`、`ProcessRule`、`LocalProcess`、`LocalProcessList`）；`types/rule.ts` 扩展 `RulesState`；
  - `services/tauri.ts` 6 个函数；`hooks/use-process-rules.ts`（本机进程查询 `["process","local"]` 按需刷新、进程规则 mutation `onSettled` invalidate `["rules","state"]`）；
  - 新组件 `features/rules/ProcessRulesSection.tsx`：规则页「进程分流」区块 —— 数量 / 上限徽标、`find-process-mode: off` 警告、本机进程选择面板（搜索、刷新、进程名 + 路径 + PID 列表，路径不可用时禁用按路径匹配并提示权限不足）、匹配方式（`PROCESS-NAME` 按进程名 / `PROCESS-PATH` 按完整路径）、策略（复用规则页策略 datalist）、启用勾选、添加；进程规则列表（序号、匹配方式徽标、规则语法、路径说明、启停、上移 / 下移、编辑、删除二次确认）；编辑可改匹配方式 / 策略 / 启停；空状态与失败重试；全部操作带 `aria-label` 便于端到端；
  - `features/rules/RulesPage.tsx`：接入 `ProcessRulesSection`（位于概览与「新增规则」之间）；手动规则类型移除 `PROCESS-NAME` / `PROCESS-PATH`（由进程分流区块管理）；概览计入进程规则数并更新说明；导入导出说明补充进程规则；`RuleFormCard` / `FallbackCard` 等分组结构保持；
  - `types/rule.ts` 的 `RuleType` 仍保留两个进程类型用于进程规则展示；`RULE_TYPE_OPTIONS` 仅保留手动规则类型。
- **文档与测试**：迁移 / 校验 / 枚举 / 服务 / 真实 `mihomo -t` 单测；桌面端 + CDP 真实核心端到端（选择本机进程 → 生成规则 → 真实 `mihomo -t` → 启动 / 重启核心 → 真实 HTTP 代理请求验证 `PROCESS-NAME` 与 `PROCESS-PATH` 命中与停用、非法策略真实 `-t` 失败回滚、与普通规则 / DNS 覆写共存、导出内容、重启应用持久化、系统代理原值不变）；更新 `.agent` 文档并提交推送。

## 非目标

- 域名 / IP 规则类型扩展（`RULE-SET`、`PROCESS-NAME-REGEX` 等）、按 UID / DSCP / 网络类型分流。
- 进程流量统计、进程详细信息（命令行 / 用户 / 图标）、提权读取受保护进程路径。
- 订阅自动包含进程规则或订阅规则自动转进程规则（仅导入文本可含进程规则）。
- TUN 模式与进程分流的额外联动（TUN 属 P3-004）。

## 验收标准

- 规则页可打开本机进程选择器并列出真实运行进程（含可读路径与权限不足提示），选择进程后按进程名或完整路径生成 `PROCESS-NAME` / `PROCESS-PATH` 规则；支持启停、排序、编辑策略、删除二次确认。
- 任意进程规则写操作仅在字段校验 + 真实 `mihomo -t` 通过后写入 SQLite、`override.yaml`（保留 `dns`）与运行配置；失败不改变数据库、`override.yaml`、`config.yaml` 或备份。
- 生效顺序正确：进程规则 → 用户普通规则 → 订阅规则 → 用户 `MATCH`；导出 / 导入可往返且进程规则落回 `process_rules`。
- 核心运行中变更提示重启；重启 / 启动核心后，真实 HTTP 代理流量命中 `PROCESS-NAME` / `PROCESS-PATH`（`REJECT` 返回 502，其他进程走后续规则），停用或删除后不再命中。
- 迁移 `0003` 将旧 `routing_rules` 进程类型迁入 `process_rules` 且相对顺序保留；`find-process-mode: off` 时状态返回告警字段（前端提示）。
- `cargo check --lib`（0 warning）、`cargo test --lib`、`pnpm typecheck`、`pnpm build` 通过；桌面端真实端到端通过；系统代理原值全程不变。

## 实际结果

- **数据层**：新增 `migrations/0003_process_rules.sql`（version 3）：建 `process_rules`（`rule_type` CHECK 仅 `PROCESS-NAME` / `PROCESS-PATH`、名称 / 路径非空约束、策略非空 ≤120、`enabled`、`sort_order`、时间戳、`(sort_order, created_at)` 索引），迁入旧 `routing_rules` 中的进程类型行并从原表删除，两表分别按原 `(sort_order, created_at, id)` 用 `ROW_NUMBER()` 重排 `sort_order`；`database/migrations.rs` 登记 version 3；`database/mod.rs` 注册 `process_rules`；`database/process_rules.rs` 提供 `list_process_rules`、`insert_process_rules`、`replace_process_rules`、`replace_rule_tables(routing, process)`（单事务同时替换两表）；`database/rules.rs` 的 `insert_routing_rules` 提升 `pub(super)`。
- **模型 / 错误**：新增 `models/process.rs`（`ProcessRule` 含 `payload()`、`LocalProcess { name, path: Option<String>, pid }`、`LocalProcessList`）；`models/rule.rs` 的 `RulesState` 扩展 `processRules`、`processFindMode`（合并运行配置的 `find-process-mode`，缺省 `strict`）、`processRuleLimit`（200）；`AppError::Process(String)`（「进程错误：…」）。
- **校验**：新增 `process/validate.rs`（`MAX_PROCESS_RULES=200`、`MAX_PROCESS_NAME_CHARS=260`、`MAX_PROCESS_PATH_CHARS=512`、`NormalizedProcessRule`、`normalize_process_rule`、`render_process_rule`：`PROCESS-NAME` 禁止 `/`、`\`、逗号与控制字符；`PROCESS-PATH` 必须含 `\` 且不得含 `/`；策略沿用规则校验；可读中文错误）；`rules/validate.rs` 同步收紧 `PROCESS-PATH` 正斜杠提示（要求 Windows 反斜杠路径）。
- **本机进程枚举**：新增 `process/enumerate.rs`（Windows 原生 `CreateToolhelp32Snapshot` + `Process32FirstW/NextW` + `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW`；按 `(小写进程名, 小写路径)` 去重并保留首个 PID / 路径大小写、排序、跳过空名与 PID 0；受保护进程路径不可读时 `path: None` 不失败；非 Windows 返回空列表占位）；`Cargo.toml` 的 `windows-sys` 增加 `Win32_System_Diagnostics_ToolHelp`。
- **服务与统一提交**：新增 `process/service.rs`（`list_local_processes`、`create_process_rule`、`update_process_rule`、`delete_process_rule`、`set_process_rule_enabled`、`reorder_process_rules`，错误统一映射为 `AppError::Process`）；`rules/service.rs` 重构为共享 `RuleTables { routing, process }` + `commit_rule_tables(paths, db, manager, mutate)`：沿用 `profiles::service::override_lock()` 同一把锁，变更 → 两表排序规范化（进程规则保持顺序重编号；普通规则在前、用户 `MATCH` 恒最后）→ 校验（进程类型不得走普通规则入口、合计 ≤2000、进程规则 ≤200、无重复）→ 渲染 `override.yaml`（进程规则最先，保留其它顶层键与 `dns` 段）→ 合成候选 → 仅当运行配置差异变化时真实 `mihomo -t` → 单事务替换两表 → 写 `override.yaml` → 安装候选（备份替换 `config.yaml`），任一步失败回滚两表、旧覆写并清理候选；`get_rules_state` 返回新字段；`import_routing_rules` 按类型分流写入两表；`export_routing_rules` 按生效顺序导出（进程规则在前，可重新导入）；`validate_rules_config` 基于两表校验。
- **命令**：新增 `commands/process.rs` 6 命令（`list_local_processes`、`create_process_rule`、`update_process_rule`、`delete_process_rule`、`set_process_rule_enabled`、`reorder_process_rules`），在 `lib.rs` 注册并更新文件头。
- **前端**：新增 `types/process.ts`、`hooks/use-process-rules.ts`（本机进程查询 `["process","local"]` 仅面板打开时启用、`staleTime: 0`、`gcTime: 0`、不轮询；进程规则 mutation `onSettled` invalidate `["rules"]`）、`features/rules/ProcessRulesSection.tsx`（进程分流区块：数量 / 上限、`find-process-mode: off` 告警、本机进程选择面板含搜索 / 刷新 / 进程名 + 路径 + PID、路径不可用禁用按路径匹配并提示、匹配方式、策略 datalist、启用勾选、列表启停 / 上下移 / 编辑 / 删除二次确认、空状态 / 失败重试）；`RulesPage.tsx` 接入并把手动规则类型中的 `PROCESS-NAME` / `PROCESS-PATH` 移除，统计含进程规则；`services/tauri.ts` 6 函数；`types/rule.ts` 扩展 `RulesState`；`nav-items.ts` 描述更新。
- **端到端中发现并修复的 UI 缺陷**：进程规则新增 / 编辑 mutation 失败后错误缓存在 mutation 状态中，重新打开选择器 / 进入编辑 / 取消编辑时旧错误残留且取消按钮异常；`ProcessRulesSection.tsx` 增加 `resetFormMutations()`（`createMutation.reset()` / `updateMutation.reset()`）并在 `openPicker`、`selectProcess`、`startEdit` 与取消编辑按钮调用，`pnpm typecheck` 与重新 `pnpm build` 后修复验证通过。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **168 passed / 0 failed**（新增 15 项：`database::process_rules` 2、`process::validate` 3、`process::enumerate` 1、`process::service` 7、`rules::validate` ~2；含 0003 迁移搬迁、双表原子替换与约束回滚、真实 `mihomo -t` 失败保留旧状态、无启用配置生效、与普通规则 / DNS 共存、`find-process-mode` 读取）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP 真实 Mihomo v1.19.35 端到端 **39 / 39 通过**、0 控制台错误、截图 `01-rules-initial.png` ~ `05-rules-relaunched.png`（`E:/WorkBuddy/2026-12-22-16-51-19/p3-003-e2e/results.json`）：真实枚举 121 进程（11 个受保护路径不可用）、搜索过滤、选择 `node.exe` 生成 `PROCESS-NAME,node.exe,REJECT`、启用订阅并启动核心、生效顺序（进程 → 普通 → 订阅 → 用户 `MATCH`）、重启核心、真实 Node 502 / curl 200、生成并启用 `PROCESS-PATH` 命中（502）、停用后 200、非法策略 `GhostPolicy` 新增 / 编辑均被真实 `-t` 拒绝且库 / 覆写 / 配置 / 备份数不变、应用层拒绝正斜杠路径与带路径进程名、编辑 `REJECT → DIRECT` 生效（Node 200）、上移 `PROCESS-PATH` 真实改变优先级（Node 502）、删除二次确认、与 DNS 覆写共存（`dns` 段完整保留、UDP 1053 解析 `a.test=10.10.0.1`）、`find-process-mode: off` 告警与恢复 `strict`、导出 4 条启用规则且重导入全部跳过、导入含进程规则文本分流写入两表、IPC 无 Secret / token、正常退出重启应用持久化并启动核心后规则仍生效。
- **清理**：已停止后台 Vite 与本地桩、删除临时启动器 `src-tauri/examples`、`target/debug/{examples,examples 产物,incremental,build/lanbridge}`、探测目录 `p3-003-probe`、桌面测试数据 `%APPDATA%\com.lanbridge.desktop` 与临时日志；确认无 `lanbridge.exe` / `mihomo.exe` 残留、相关端口空闲、系统代理原值全程保持 `127.0.0.1:7897`（无 PAC、无状态文件）。
- **遗留**：`find-process-mode` 由用户配置（订阅 / 覆写）决定，本任务仅读取并提示（`off` 时进程规则不生效）；受保护进程路径读取失败仅提供按进程名匹配；I-019 既有回环桩测试在全量运行时仍偶发（本任务一次全量 167 passed / 1 failed 后单独通过，最终 168 passed / 0 failed），未引入新问题。
