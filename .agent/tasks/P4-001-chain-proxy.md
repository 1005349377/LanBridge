# P4-001 链式代理与多级链路（Chain Proxy）

- 阶段：P4 特色功能 · 第 1 项
- 依赖：P2-002（三层合并 / 真实 `mihomo -t` / 备份替换）、P3-001 ~ P3-003（`override.yaml` 共用锁与规则合并）、P3-004（固定 `tun` 段共存）、P3-007-B（重置范围 / 恢复语义）
- 目标：用户可在应用内创建、编辑、启停、删除链式代理（多级上游节点 + 出口节点），链路真实写入运行配置并经 Mihomo `dialer-proxy` 生效，能够通过规则策略 / 代理页选择实际使用；校验失败不破坏现有配置。
- 状态：✅ 已完成（2026-12-26；桌面端端到端 34/34、单测 290 passed）

## 范围

- **真实 Mihomo 实验（前置，已完成）**：
  - 使用固定版本 Mihomo v1.19.35 + 本地 HTTP 代理桩（hop1 19101 / hop2 19102 / exit 19103 / origin 18099）编写最小配置：3 个节点副本依次 `dialer-proxy` 指向上一跳，`proxy-groups` 生成 `select` 链组 `链式代理 · chain-demo`，规则 `DOMAIN,chain.test,链式代理 · chain-demo`。
  - 实测结果：`mihomo -t` exit 0；经 mixed 端口访问 `http://chain.test:18099/chain-hop-test` 返回 200 `ORIGIN-OK`；桩日志顺序 `hop1 CONNECT 127.0.0.1:19102` → `hop2 CONNECT 127.0.0.1:19103` → `exit CONNECT chain.test:18099` → `origin GET /chain-hop-test`（两次请求均一致）；Controller `/proxies` 中存在链组（`type: Selector`、`now: chain-demo · 出口`）与 3 个派生节点。
  - 结论：**派生节点副本 + `dialer-proxy` + `select` 链代理组** 的多级链路方案可行；中文名称与 `·` 分隔符可用；脚本与日志留存于 `E:/WorkBuddy/2026-12-22-16-51-19/p4-001-experiment/`。

- **数据库（migration 0004）**：新增 `0004_chain_configs.sql`（`chain_configs`：`id`、`name`、`enabled`、`config_json`、`created_at`、`updated_at`；`name` 唯一索引；`config_json` 存 `{"version":1,"hops":["..."],"exitNode":"..."}`）；`database/migrations.rs` 注册；`database/chains.rs` 提供 `list_chain_configs` / `replace_chain_configs`（单事务整表替换）；`database/restore.rs::clear_config_data` 同时清空 `chain_configs`（`config` / `all` 重置与清空一致）；不改已发布迁移 `0001`–`0003`。

- **模型与错误**：`models/chain.rs`（`ChainConfig`、`ChainProxyOption`、`ChainView`、`ChainState`、`ChainChangeResult`）；`AppError::Chain`（「链式代理错误：…」）。

- **链路模型与校验（`chain/validate.rs`）**：
  - `ChainDefinition { hops: Vec<String>, exit_node: String }`；要求：链路名称 1–60 字符、去首尾空白、不允许控制字符与逗号；链路数量上限 32；上游节点 1–8 个；节点名 1–120 字符；`hops + exit_node` 不允许重复；链路名称去重（大小写不敏感）。
  - 引用解析：上游与出口节点必须是当前合成配置 `proxies`（节点列表）中的节点；不允许使用代理组、内置策略或派生名称。
  - 派生与冲突：链组名 `链式代理 · {name}`、上游节点派生名 `{name} · 上游{i}`（从 1 开始）、出口派生名 `{name} · 出口`；保存时校验这些名称不与现有节点 / 代理组 / 其它链路派生名冲突。
  - 只做结构 / 引用校验的入口与禁用场景分离：创建 / 编辑 / 启用时校验引用存在；停用 / 删除不因引用失效而阻止。

- **合成与物化（`chain/mod.rs` + `chain/service.rs`）**：
  - 新增纯函数 `plan_chains(base_candidate, chains) -> Result<ChainPlan, String>`：解析三层合并后的候选配置，按其 `proxies` 派生节点并追加 `dialer-proxy`（首跳派生节点移除原 `dialer-proxy`），追加 `proxy-groups` 中的 `select` 链组（成员仅出口派生节点）；配置未被链引用时原样返回。
  - 引用缺失（如切换 / 更新订阅后节点消失）或名称冲突的链路在合成阶段**跳过**，不阻断运行配置；`ChainState` 对每条链路返回 `missingRefs` / `warning` 供界面提示。
  - 集成所有运行配置合成路径：`profiles/service.rs`（启用 / 停用 / 删除 / 刷新更新 / 启动同步）、`rules/service.rs`（规则 / 进程规则 / 校验）、`dns/service.rs`（DNS 覆写）、`tun/service.rs`（TUN 覆写）、`maintenance/restore.rs`（恢复）；`maintenance/reset.rs` 与 `config` 重置清空链路配置。通过 `chain::service::compose_candidate_with_chains(db, source, override_text, secret)` 统一执行「三层合并 → 链物化」。

- **提交语义（`chain/service.rs`）**：
  - 沿用规则提交模式：持有 `override_lock()` → 读取旧链路 → 内存修改 → 规范化 / 校验 → 合成候选（含链）→ 仅当运行配置内容变化时写 `config.yaml.candidate` 并真实 `mihomo -t` → 单事务 `replace_chain_configs` → 备份替换 `config.yaml`；文件替换失败回滚数据库与候选文件。`override.yaml` 不需改动（链路不写入覆写层）。
  - `restart_required = core_running && (runtime_config_changed || 运行配置修改时间晚于核心启动)`；核心运行中变更不自动重启，由界面提示「重启核心」。
  - 状态 `ChainState`：`chains: Vec<ChainView>`（含 `groupName`、`effective`、`warning`、`missingRefs`、`updatedAt` 等）、`availableProxies`（节点名 + 类型，来自当前合成配置 `proxies`，不含凭据）、`activeProfileName`、`coreRunning`、`restartRequired`、`chainLimit`、`maxHops`、`updatedAtMs`。
  - 命令（`commands/chain.rs`，注册于 `lib.rs`）：`get_chains_state`、`create_chain`、`update_chain`、`delete_chain`、`set_chain_enabled`（共 5 个）。

- **前端**：`types/chain.ts`、`services/tauri.ts` 5 函数、`hooks/use-chains.ts`（`["chains","state"]` 8 s 轮询、mutation 成功写回 / `onSettled` 失效）、`features/chains/ChainsPage.tsx` 重写占位页：
  - 页头（P4 徽标）与概览卡片（活动链路数 / 核心状态 / 需重启提示与「重启核心」按钮 / 使用说明：链组出现在代理页，规则策略选择 `链式代理 · <名称>` 即可让匹配流量走链路）。
  - 新建 / 编辑面板：链路名称、上游节点有序列表（下拉添加、上移 / 下移 / 移除）、出口节点下拉、启用开关；未启用配置 / 无可用节点时给出说明并禁用提交；后端校验错误直接展示。
  - 链路列表：名称、启停按钮、链路可视化（`上游1 → 上游2 → 出口：节点`）、对应链组名、生效 / 跳过原因（missingRefs / 冲突）、编辑、二次确认删除。
  - 空状态、加载骨架、错误重试；`aria-label` / `data-testid` 便于端到端定位。

- **非目标（后续 P4 任务）**：链路连通性测试 / 逐跳 TCP / TLS / DNS 检测、出口 IP 检测（P4-002）；DNS 诊断（P4-003）；连接监控（P4-004）；流量统计（P4-005）；备份包包含链式代理配置（沿用 P3-007 备份包 v1 格式，恢复后保留当前链路配置，引用缺失时跳过并提示）。

## 关键约束与安全

- 前端不直接访问 Controller / 文件；所有链物化、校验、落盘在 Rust。
- 派生节点复制原节点定义进入运行配置 `config.yaml`（运行配置本就含节点凭据）；IPC 返回不包含节点凭据 / 密码 / 完整节点定义，`availableProxies` 仅名称与类型。
- 任何链变更失败时保留旧数据库、旧 `config.yaml` 与备份；`mihomo -t` 真实校验。
- 不新增权限 / capabilities / 依赖（迁移仅新增 SQL 与内嵌注册）。

## 验收标准

- [x] 真实 `mihomo -t` 通过；多级链路（≥2 上游 + 出口）在真实核心下流量按跳序转发并被独立桩日志证明
- [x] 链式代理页可创建 / 编辑 / 启停 / 删除链路；上游排序与出口选择生效；错误输入有可读提示且不破坏现有配置
- [x] 规则页策略列表包含链代理组，选择后匹配流量真实走链路；代理页可见链组与派生节点
- [x] 核心运行中变更提示需重启，重启后持久生效；重启应用配置保持；订阅切换 / 节点缺失时链被跳过并提示
- [x] 自动化：`cargo check --lib` 0 warning、`cargo test --lib` 全量通过；`pnpm typecheck` / `pnpm build` 通过
- [x] 桌面端端到端通过（0 控制台错误、截图）；测试后环境清理、真实用户 AppData 与系统代理 / Run 注册表恢复基线

## 测试命令

- `pnpm typecheck`、`pnpm build`
- `cargo check --lib`、`cargo test --lib`
- 桌面端 + CDP + 真实 Mihomo + 本地链式代理桩端到端（`E:/WorkBuddy/2026-12-22-16-51-19/p4-001-e2e/`）

## 实际结果（2026-12-26）

- **状态**：✅ 完成。`cargo check --lib` 0 warning；`cargo test --lib` **290 passed / 0 failed**（链相关新增 14 项）；`pnpm typecheck` / `pnpm build` 通过；桌面端真实核心端到端 **34 / 34 通过、0 控制台错误**（截图 01–13）。
- **前置实验**：见上方「真实 Mihomo 实验」（Mihomo v1.19.35 `dialer-proxy` 多级链路，`E:/WorkBuddy/2026-12-22-16-51-19/p4-001-experiment/`）。
- **后端实现**（命名以实际为准）：
  - 迁移 `0004_chain_configs.sql` 与 `database/migrations.rs`（schema version 4）；`database/chains.rs`：`list_chain_configs`（`created_at ASC, id ASC`）、`replace_chain_configs`（单事务整表替换；同批重名回滚且保留旧数据；损坏定义返回可读错误且不回显原始 JSON）；`database/mod.rs`（表存在断言、`SchemaTooNew` 测试按 `MIGRATIONS.len()`）；`database/restore.rs::clear_config_data` 同时清空 `chain_configs`；`database/restore.rs` 测试按 `MIGRATIONS.len()`；`maintenance/reset.rs` 测试断言 schema 4。
  - `models/chain.rs`（`CHAIN_DEFINITION_VERSION=1`、`MAX_CHAIN_HOPS=8`、`MAX_CHAINS=32`、`ChainConfig`、`ChainDefinition`、`ChainProxyOption`、`ChainView`、`ChainState`、`ChainChangeResult`）；`AppError::Chain`（「链式代理错误：…」）。
  - `chain/validate.rs`（`derived_names`、`normalize_chain_name`、`normalize_node_name`、`normalize_structure`）；`chain/materialize.rs`（`plan_chains(base_candidate, chains) -> Result<ChainPlan, String>`：解析基础候选 → 收集原有节点定义与保留名 → 逐链计算 `missing_refs`，停用 / 引用缺失 / 派生名冲突跳过并给出 `ChainStatus`；否则生成派生节点副本（首跳移除 `dialer-proxy`，第 i 跳 `dialer-proxy` 指向上一跳派生名，出口指向最后一个上游派生名）并追加 `select` 链组 `链式代理 · <名称>`（成员仅出口派生节点）；全部追加到 `proxies` / `proxy-groups`；没有任何新增时原样返回基础候选）；`chain/service.rs`（`compose_candidate_with_chains(db, source, override_text, secret)`、`load_base`、`config_inventory`、`normalize_and_validate`、`commit_chains`、`get_chains_state`、`create_chain`、`update_chain`、`delete_chain`、`set_chain_enabled`）；`commands/chain.rs` 5 命令注册于 `lib.rs`（共 66 命令）；`chain/mod.rs` 导出 `materialize / service / validate`；`profiles/compose.rs::CONFIG_HEADER` 改为 `pub(crate)`。
  - 所有运行配置合成路径统一经 `compose_candidate_with_chains` 叠加链：`profiles/service.rs`（`enable_profile` / `disable_profile` / `delete_profile_with_files` / `reconcile_startup_config` / `apply_refreshed_source`，后者新增 `db` 参数）、`rules/service.rs`（`build_selection`）、`dns/service.rs`（`get_dns_state` / `commit_dns`）、`tun/service.rs`（3 处候选合成）、`maintenance/restore.rs`（恢复候选）；`maintenance/reset.rs` 的最小配置 `compose_candidate(None, None, secret)` 不带链（配置数据已清空）。
  - 提交语义：`override_lock()` → 规范化 / 校验 → `plan_chains` → 仅 `config.yaml` 内容变化时写 `config.yaml.candidate` 并真实 `mihomo -t` → `replace_chain_configs` 单事务 → `install_validated_candidate` 备份替换 `config.yaml`；失败回滚数据库（旧链）并清理候选。`restartRequired = core_running && (runtime_config_changed || config_modified_after_start)`。
- **前端**：`types/chain.ts`、`services/tauri.ts` 5 函数、`hooks/use-chains.ts`（`["chains","state"]` 8 s 轮询；mutation `onSettled` invalidate 链与规则状态）；`features/chains/ChainsPage.tsx` 重写占位页：P4 徽标页头 + 刷新；链路概览（当前启用配置、启用 / 生效 / 跳过计数与上限、可选节点数、单链上限、核心状态、需重启徽标与「重启核心」）；新建 / 编辑表单（链路名称、上游节点有序列表：下拉添加 / 上移 / 下移 / 移除，出口节点下拉排除上游，启用开关，无可用节点说明，链路预览，缺失引用提示）；链路列表（已启用 / 已停用 / 生效中 / 已跳过徽标、代理组名、更新时间、节点时间线、warning / 缺失引用、启用 / 停用、编辑、二次确认删除）；空 / 加载 / 错误重试；`data-testid`：`chain-count`、`chain-restart-core`、`chain-name-input`、`chain-hop-select`、`chain-hop-row-<i>`、`chain-hop-up-<i>` / `chain-hop-down-<i>` / `chain-hop-remove-<i>`、`chain-exit-select`、`chain-enabled-checkbox`、`chain-submit`、`chain-cancel-edit`、`chain-item-<id>`、`chain-toggle-<id>`、`chain-edit-<id>`、`chain-delete-<id>`、`chain-confirm-delete-<id>`、`chain-cancel-delete-<id>`、`chain-warning-<id>`。
- **桌面端端到端**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-001-e2e/`：`e2e.mjs`、`stubs.mjs`、`results.json`、`e2e.out`、`stubs.log`、`original-proxy.json`、截图 `01-chains-initial.png` ~ `13-reset-empty.png`；桌面会话 + 临时调试启动器 + CDP + 真实 Mihomo v1.19.35 + 本地订阅服务 2 份配置 / 源站 18099 / 4 个 HTTP 代理桩 19101–19104）：**34 / 34 通过、0 控制台错误**。
  - 初始空态与无可用节点提示 → 导入并启用含 4 个 HTTP 节点的订阅 → UI 添加 `relay-a`、`relay-b` 并选出口 `exit-node` 创建「公司链路」→ `config.yaml` 派生 `公司链路 · 上游1`（19101，无 `dialer-proxy`）/ `公司链路 · 上游2`（19102，`dialer-proxy: 公司链路 · 上游1`）/ `公司链路 · 出口`（19103，`dialer-proxy: 公司链路 · 上游2`）与 `select` 链组（成员 `公司链路 · 出口`），原节点无改动，`override.yaml` 不含链。
  - 规则页策略建议包含 `链式代理 · 公司链路`；UI 新增 `DOMAIN,chain.test,链式代理 · 公司链路`，运行配置规则顺序为 用户规则 → 订阅规则 `DOMAIN-SUFFIX,order.test,DIRECT` → `MATCH,DIRECT`。
  - 启动核心后经 `127.0.0.1:7893` 访问 `http://chain.test:18099/chain-e2e` 与 `/chain-e2e-2` 两次均 200 `ORIGIN-OK`，桩日志顺序 `proxy hop1 CONNECT 127.0.0.1:19102` → `proxy hop2 CONNECT 127.0.0.1:19103` → `proxy exit CONNECT chain.test:18099` → `origin GET /chain-e2e host=chain.test:18099`；代理页展示 `链式代理 · 公司链路` 与 `公司链路 · 出口`。
  - 负向：规则仍引用旧组时在编辑态重命名为「公司链路X」被真实 `mihomo -t` 拦截（表单错误含「链式代理错误」，链路仍为「公司链路」、运行配置逐字节不变）；规则仍引用链组时停用被拦截（仍启用生效、运行配置不变）。
  - 运行中调整顺序为 `relay-b → relay-a`：运行配置立即重物化（上游1=19102 无 dialer、上游2=19101 dialer=上游1、出口 dialer=上游2），提示「请重启核心后生效」且 `restartRequired=true`；重启前请求仍按旧顺序 `hop1(19101) → hop2(19102) → exit(19103)`；点击「重启核心」新 PID 就绪后请求顺序为 `hop2(19102) → hop1(19101) → exit(19103)`，`restartRequired=false`。
  - 订阅切换：删除规则后切换至仅含 `other-node` 的配置，链路保持启用但 `effective=false`、`warning=引用的节点不存在：relay-b、relay-a、exit-node`、`missingRefs=3`、运行配置无派生节点 / 链组，页面展示「已跳过」；缺失时停用允许（`warning=null`、`missingRefs` 保留 3 项），重新启用被拒（「引用的节点不存在…」，状态仍停用、运行配置不变）；规则存在时直接切换到缺节点配置被真实校验拦截且活动配置 / 运行配置不变。切回原配置后链路仍为停用，手动启用恢复并新建规则再次启动核心，流量仍按保存顺序 `relay-b → relay-a → exit-node` 生效。
  - 删除规则后 UI 重命名为「公司链路 2」→ 派生节点与链组整体改用新名称、旧派生全部移除、上游顺序保持；二次确认删除后派生全部移除；创建单上游「持久链路」（`relay-a → spare-node`）→ 重启应用后状态 / 运行配置 / 页面保持；`reset_app_data({scope:"config"})` 后链路为空、运行配置无「持久链路」派生，页面回到空状态。全程系统代理注册表与基线一致、无接管状态文件、0 控制台错误。
- **已知边界**：
  - 规则（普通 / 进程 / MATCH）引用 `链式代理 · <名称>` 时，重命名 / 停用该链或切换到缺节点配置会被真实 `mihomo -t` 以策略不存在拒绝（零副作用，错误提示「链式代理错误：…」）；需先停用 / 删除引用规则或恢复节点。这是真实校验的安全行为，已记录 I-029。
  - 备份包 v1 不包含链定义（`chain_configs`）；从备份恢复 profiles 时链定义保留，运行配置按目标配置重新物化（引用缺失的链跳过）；`config` / `all` 重置清空链。
  - 派生节点复制原节点定义进入运行配置（运行配置本身含节点凭据）；IPC 仅返回节点名称与类型。并发互斥沿用进程内 `override_lock()`。
- **清理与恢复**：真实用户 AppData 已原样恢复并核对 6 项（`lanbridge.db` / `-shm` / `-wal`、`mihomo/`、`profiles/`、`secrets/`）；系统代理 5 键与基线一致（`127.0.0.1:7897`、无 PAC）、Run 无 `LanBridge` 项、无 `system_proxy_state.json`；无 lanbridge / mihomo / Vite / 桩残留进程与端口；临时启动器 `src-tauri/examples`、`target/debug/{examples,incremental,build/lanbridge}` 已清理。
