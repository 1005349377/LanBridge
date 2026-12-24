# P3-001 规则管理（Rules）

- 阶段：P3 专业功能 · 第 1 项
- 依赖：P2-001（SQLite 迁移 / `Database`）、P2-002（`custom/override.yaml` 三层合并、真实 `mihomo -t` 校验、备份替换、`ProfilePaths`）、P2-003（代理组 / 节点、策略名）、P2-004（核心生命周期）
- 目标：用户可真实管理 Mihomo 分流规则（新增 / 编辑 / 删除 / 启停 / 排序 / 策略选择 / 导入 / 导出 / 真实配置校验），规则持久化在 SQLite 并物化到 `custom/override.yaml` 的 `rules` 段，经三层合并与真实 `mihomo -t` 校验后写入 `mihomo/config.yaml`（自动备份）；`MATCH` 兜底策略由用户显式配置，不硬编码为 DIRECT / PROXY。

## 范围

- 数据库迁移 `0002_routing_rules.sql`：`routing_rules` 表（`id/rule_type/payload/policy/enabled/no_resolve/sort_order/created_at/updated_at`，唯一启用型单 `MATCH` 索引、类型与 `no_resolve` 约束）；不改动已发布的 `0001`。
- Rust 领域模块 `rules/`：
  - 规则类型：`DOMAIN`、`DOMAIN-SUFFIX`、`DOMAIN-KEYWORD`、`IP-CIDR`、`IP-CIDR6`、`GEOIP`、`PROCESS-NAME`、`PROCESS-PATH`、`MATCH`；`no_resolve` 仅允许 `IP-CIDR` / `IP-CIDR6` / `GEOIP`。
  - 纯函数校验与序列化（`rules/validate.rs`）：格式 / 长度 / 类型专属校验（CIDR、GEOIP 代码、PROCESS 名称与路径）、规则行解析、YAML/行文本导入解析、规则行渲染。
  - 服务（`rules/service.rs`）：加载 / 替换全部规则（单事务）、规则物化到 `override.yaml`（保留其它用户覆写键，如后续 DNS / TUN 设置）、合并且仅在校验通过后提交（失败不改数据库 / 覆写 / 运行配置，保留旧备份）、`pendingRestart`（核心运行中且配置修改晚于启动或运行配置与期望不一致）、导入 / 导出 / 校验、单飞互斥。
  - 合并语义调整（`profiles/compose.rs`）：用户规则在前、订阅规则在后；用户 `MATCH` 恒置于最终（所有订阅规则之后），存在用户 `MATCH` 时忽略订阅中的 `MATCH`，保证用户配置的未知流量最终策略真实生效。
  - 无启用配置时也允许规则生效：`disable_profile` / `delete_profile` / `startup reconcile` 合成运行配置时包含 `override.yaml`（含规则）。
  - 策略建议：内置 `DIRECT`、`REJECT`、`REJECT-DROP`、`PASS`、`COMPATIBLE` + 运行配置里的 `proxy-groups` / `proxies` 名称（后端解析，真实存在，前端 datalist 提示）。
- Tauri 命令（`commands/rules.rs`，全部注册于 `lib.rs`）：`get_rules_state`、`create_routing_rule`、`update_routing_rule`、`delete_routing_rule`、`set_routing_rule_enabled`、`reorder_routing_rules`、`import_routing_rules`、`export_routing_rules`、`validate_rules_config`。
- 前端：`types/rule.ts`、`services/tauri.ts` 9 个函数、`hooks/use-rules.ts`、`features/rules/RulesPage.tsx`：
  - 状态摘要（用户规则数、订阅规则数、当前启用配置、核心状态、是否需重启核心）、规则保存即真实 `mihomo -t` 校验与重启核心提示（提供停止 + 启动核心按钮）；
  - 最终兜底策略（`MATCH`）卡片：当前兜底策略 / 未配置提示（不自动填充默认策略），显式选择策略后创建、启停或编辑；
  - 规则表单（类型选择、匹配内容、策略 datalist、`no-resolve`、启用）与列表（启停、上移 / 下移、编辑、删除二次确认、规则语法展示）；
  - 订阅规则只读列表（来自当前启用配置的 `source.yaml`）；
  - 导入（粘贴或选择文件：YAML 列表 / Clash 规则行，逐行校验并返回导入 / 跳过数量）与导出（仅启用规则、按生效顺序生成文本，支持复制 / 下载）；
  - 真实 `mihomo -t` 配置校验按钮；
  - 加载 / 成功 / 失败 / 空状态、核心运行中修改后的生效提示；导航描述更新。
- 文档与测试：单测（校验、合并、数据库迁移与仓储、服务流程、导入导出、原子性与失败回滚）、桌面端 + CDP 端到端（真实 Mihomo + 本地 stub 验证域名规则与用户 MATCH 真实生效、重启持久化、失败不破坏旧配置）；更新 `.agent` 文档与任务卡结果，提交推送。

## 非目标

- 进程名称 / 路径的自动发现选择器与 `process_rules` 表（P3-003 进程分流）。
- DNS / TUN 配置界面与覆写编辑（P3-002 / P3-004）。
- 规则集（`rule-providers`）编辑、规则命中统计 / 日志（后续阶段）。

## 验收标准

- 规则 CRUD / 启停 / 排序 / 策略选择 / 导入 / 导出经 IPC 全部可用，规则持久化在 SQLite 且 `custom/override.yaml` 保留其它键。
- 任意规则变更先经真实 `mihomo -t` 校验后写入 `mihomo/config.yaml`，写入前自动备份；校验失败时数据库、`override.yaml` 与运行配置均保持不变，返回可读中文错误。
- 用户 `MATCH` 位于所有订阅规则之后并可真实拦截未知流量；未配置 `MATCH` 时不硬编码默认兜底策略。
- 核心运行中规则变更返回 `restartRequired`，界面提示并可重启核心；重启后规则持久生效。
- `pnpm typecheck`、`pnpm build`、`cargo check --lib`（0 warning）、`cargo test --lib` 通过；桌面端端到端通过。

## 实际结果

- **数据层**：新增 `migrations/0002_routing_rules.sql`（`routing_rules` 表、CHECK 约束、单 `MATCH` 部分唯一索引、`(sort_order, created_at)` 索引），`database/migrations.rs` 注册 version 2；`database/rules.rs`（`list_routing_rules` 按 `sort_order, created_at, id`；`replace_routing_rules` 单事务全量替换并重写 `sort_order`）；`models/rule.rs`（`RuleType` 9 类、`RoutingRule` / `RulesState` / 结果模型，camelCase）；`AppError::Rule`（「规则错误：…」）。
- **校验与序列化（`rules/validate.rs`）**：`normalize_rule` / `render_rule` / `parse_rule_line` / `parse_import_text`；规则行禁止逗号、换行、控制字符；策略名 trim 非空 ≤120；域名规则不含空白与 `/`；`IP-CIDR` IPv4 0–32、`IP-CIDR6` IPv6 0–128 严格掩码；`GEOIP` 2–16 位字母数字下划线转大写；`PROCESS-NAME` 禁止 `/ \`，`PROCESS-PATH` 必须含路径分隔符；`no-resolve` 仅 `IP-CIDR / IP-CIDR6 / GEOIP`；`MATCH` 无 payload 且无 `no-resolve`；导入支持 BOM / 注释 / 空行 / `rules:` / `- ` 前缀 / 引号，错误带行号，上限 512 KiB 与 5000 行。
- **合并语义（`profiles/compose.rs`）**：生效顺序 = 用户启用普通规则（`sort_order`）→ 订阅规则 → 用户启用 `MATCH`；存在用户 `MATCH` 时忽略订阅中的 `MATCH`；无用户 `MATCH` 时不注入任何默认兜底（订阅 `MATCH` 原样保留）。新增 2 项单测。
- **无启用配置时覆写层仍生效（`profiles/service.rs`）**：`disable_profile` / `delete_profile_with_files` / `reconcile_startup_config` 合成候选时保留 `custom/override.yaml`（无其它覆写键时删除）；`read_override_text` / `compose_candidate` / `prepare_validated_candidate` / `install_validated_candidate` 等改为 `pub(crate)` 供规则服务复用。
- **服务（`rules/service.rs`）**：进程内全局 `rules_lock` 互斥；写路径：读 DB → 变更 → 排序规范化 → 业务校验（重复、单 `MATCH`、条数上限）→ 合成候选 → 真实 `mihomo -t`（`config.yaml.candidate`）→ 事务替换 DB → 原子写 `override.yaml`（保留其它顶层键；启用普通规则在前、用户 `MATCH` 恒最后；无启用规则时删除 `rules` 段 / 文件）→ 备份旧 `config.yaml`（≤5 份）并原子替换；失败回滚 DB 与覆写文件、清理候选。`restartRequired = core_running && (运行配置变化 || config.yaml mtime > started_at_ms)`；`get_rules_state.restartRequired` 比较当前期望合成与现有 `config.yaml`；策略建议 = 运行配置 `proxy-groups` / `proxies` 名称 + 内置 `DIRECT / REJECT / REJECT-DROP / PASS / COMPATIBLE`；`validate_rules_config` 用 `config.validate.yaml` 校验后删除、不改任何文件；导出仅启用规则按生效顺序带注释头。
- **命令（`commands/rules.rs`，全部注册于 `lib.rs`）**：`get_rules_state`、`create_routing_rule`、`update_routing_rule`、`delete_routing_rule`、`set_routing_rule_enabled`、`reorder_routing_rules`、`import_routing_rules`、`export_routing_rules`、`validate_rules_config`。
- **前端**：`types/rule.ts`、`services/tauri.ts` 9 个 IPC 函数、`hooks/use-rules.ts`（`useRulesState` 8 s 轮询、各 mutation `onSettled` invalidate）、`features/rules/RulesPage.tsx` 重写：状态概览（启用配置、用户规则数 / 启用数、订阅规则数、最终兜底策略、未配置 `MATCH` 警告、需重启横幅与「重启核心」按钮）、新增 / 编辑表单（类型、匹配内容、策略 datalist、`no-resolve`、启用）、用户规则列表（复选框启停、上移 / 下移、编辑、删除二次确认、规则语法）、最终兜底策略卡片、导入 / 导出卡片（粘贴或选择文件、生成 / 复制 / 下载 .yaml）、订阅规则只读列表、校验配置按钮、加载 / 错误 / 空状态；`nav-items.ts` 规则页描述更新。
- **验证**：
  - `cargo check --lib` 0 warning；`cargo test --lib` **142 passed / 0 failed**（新增 20 项：models 3、database/rules 3、validate 6、compose 2、service 6；含真实 `mihomo -t` 成功与失败路径）；`pnpm typecheck`、`pnpm build` 通过。
  - 桌面会话 + CDP 真实 Mihomo + 本地订阅 / 源站桩端到端 **43 / 43 通过**、0 控制台错误、截图 `01`–`04`（`E:/WorkBuddy/2026-12-22-16-51-19/p3-001-e2e/results.json`）：基线空状态 → UI 非法 `IP-CIDR` 字段校验 → 远程订阅导入 / 启用 / 启动核心（订阅规则 2 条只读、策略建议含 `本地HTTP节点`）→ 基线 `order.test` / `unknown.test` 200 → UI 新增 `allowed.test REJECT` 真实 502 且源站无请求 → 编辑 `DIRECT` 真实 200 → 同名 `order.test` 用户 `REJECT` 位于订阅 `DIRECT` 之前（502）→ UI 复选框停用恢复 200 → UI 配置 `MATCH,REJECT` 取代订阅 `MATCH,DIRECT`（`unknown.test` 200 → 502）→ 重复规则 / 不存在策略 `GhostPolicy` 失败安全（DB、覆写、运行配置均不变）→ UI 上移（越过停用规则不重写；越过启用规则重写并校验）→ UI 导入非法行第 4 行整批拒绝、合法导入新增 1 跳过 2 → `imported.test` 真实 200 → 导出 4 条启用规则顺序与复制 / 下载按钮 → 校验配置 → 二次确认删除 → IPC 响应无 Secret / token → 正常退出核心退出且端口释放 → 重启应用后规则、顺序、`MATCH`、订阅完整且 `restartRequired=false` → 最终系统代理仍为原始快照 `127.0.0.1:7897`。
  - 实测记录：真实 Mihomo v1.19.35 支持 `PROCESS-PATH`、`IP-CIDR,…,no-resolve`、`GEOIP`（缺 geodata 时 `-t` 联网下载约 10 s 后失败，仍为 I-015）；`mihomo -t` 不校验重复或位置错误的 `MATCH`（由应用层保证）；不存在的策略被 `-t` 以 `proxy [X] not found` 拒绝；经 7893 命中 `REJECT` 返回 502、命中 `DIRECT` 或未命中走订阅 `MATCH,DIRECT` 返回 200。
- **清理**：验证后已退出应用与核心、删除测试数据目录 `%APPDATA%\com.lanbridge.desktop`、临时启动器 `src-tauri/examples`、Vite 与桩后台任务、探针脚本；删除 `src-tauri/target/debug/incremental` 与 `build/lanbridge`；系统代理原值核对未变；无残留进程与端口占用。
- **遗留**：I-015（GEOIP 缺 geodata 联网失败）、I-021（TanStack Query 失焦暂停轮询，UI 依赖聚焦或手动刷新获取外部 IPC 变更；应用内 UI 变更即时刷新）；规则集（`rule-providers`）编辑、进程自动发现（P3-003）、DNS / TUN 覆写界面留后续任务。

