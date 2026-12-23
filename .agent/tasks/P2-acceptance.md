# P2 验收 · 基础代理整体验收

| 项 | 内容 |
|---|---|
| 编号 | P2-ACCEPT |
| 阶段 | P2 · 基础代理 |
| 状态 | ✅ 已完成（2026-12-24） |
| 依赖 | P2-001 / P2-002 / P2-003 / P2-004（均 ✅） |
| 开始日期 | 2026-12-24 |

## 目标

对 P2 基础代理四个任务（SQLite 数据层与配置元数据、订阅 / 本地配置导入合并与备份、代理组 / 节点运行时与真实延迟测试切换、Windows 系统代理管理与恢复）做一次整体验收：复核各任务卡验收项与自动化测试，并在干净的桌面会话中跑通一条覆盖 P2 全链路的端到端流程：

**导入远程订阅（含 DPAPI 凭据保护）→ 导入本地配置 → 启用配置（真实 `mihomo -t` 与合并）→ 启动核心 → 代理页真实延迟测试与 Selector 切换 → 设置页启用系统代理并通过系统代理发出真实网络请求 → 关闭系统代理恢复原值 → 停止核心 → 正常退出应用**，结束时确认环境无残留、本机系统代理恢复为原始快照。

## 范围

- 做：
  - 复核 `.agent/tasks/P2-001 ~ P2-004` 勾选项、实际结果与文档一致性。
  - 在 `E:\project\loom_pc`（迁移后的新路径）跑自动化检查：`cargo check --lib`、`cargo test --lib`、`pnpm typecheck`、`pnpm build`。
  - 桌面会话 + CDP 整体验收端到端脚本（`E:/WorkBuddy/2026-12-22-16-51-19/p2-accept-e2e/`），记录结果 `results.json` 与截图。
  - 结束后关闭应用 / Vite / 测试桩，清理本次测试数据，确认系统代理原值（`127.0.0.1:7897`）已恢复、无孤儿核心进程。
- 不做：
  - 不新增功能、不改业务代码（验收中若发现问题按缺陷登记，另行修复）。
  - 不进入 P3。

## 验收标准

- [x] P2-001 ~ P2-004 任务卡验收项全部勾选且实际结果与文档一致
- [x] `cargo check --lib` 0 warning、`cargo test --lib` 全量通过（含既有 P1 测试）、`pnpm typecheck` / `pnpm build` 通过
- [x] 干净应用数据下端到端全链路通过：远程订阅（DPAPI 密文 + 无明文 token）→ 本地配置 → 启用校验与备份 → 核心运行就绪 → 代理页真实延迟与切换 → 系统代理真实启用 / 真实请求经核心 / 关闭恢复 → 停止核心 → 正常退出
- [x] 结束时注册表恢复原始快照、无残留进程 / 测试数据
- [x] 验收结论与遗留问题写入 `.agent` 文档（`current-task.md`、`completed.md`、`issues.md`、`project.md`、`AGENTS.md`、`README.md`）

## 测试命令

```bash
cd /e/project/loom_pc
pnpm typecheck && pnpm build
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo check --lib
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo test --lib
```


---

## 实际结果（2026-12-24）

### 复核对账

- P2-001 ~ P2-004 任务卡验收项均已勾选并附实际结果；P2-004 任务卡完成时遗留的 I-014 已关闭。
- 工作区已迁至 `E:\project\loom_pc`（D-027），本次全部检查与端到端均在新路径执行，使用 E 盘默认 `src-tauri/target`。

### 自动化检查

- `pnpm typecheck`：通过；`pnpm build`：通过（vite 构建成功）。
- `cargo check --lib`：0 warning。
- `cargo test --lib`：**122 passed / 0 failed**（含 P1-006 新增 2 项 Job Object 测试、P2-004 兼容修复新增 2 项系统代理测试；见 P1-006 与 D-028）。验收过程中曾再次出现 I-019 登记的两个既有回环桩测试偶发失败（`stub_batch_limits_concurrency_and_isolates_failures`、`refresh_updates_source_and_reports_failure_without_corrupting_state`，`error sending request`），单独运行均通过，最终全量串行运行 122/122 通过。

### 桌面端整体验收（真实核心 + 真实系统代理，桌面会话 + CDP）

- 脚本与产物：`E:/WorkBuddy/2026-12-22-16-51-19/p2-accept-e2e/`（`e2e.mjs`、`results.json`、`stubs.mjs`、截图 `01-profiles` ~ `08-dashboard-stopped`）。
- 结果：**37 / 37 通过，0 控制台错误**；测试后本机系统代理恢复为原始快照（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、完整原始 `ProxyOverride`、无 `AutoConfigURL`），应用 / 核心进程无残留、测试数据目录已清理。
- 覆盖链路：
  1. **P2-001 数据层**：全新数据目录初始配置列表为空；`lanbridge.db` 正常创建。
  2. **P2-002 配置导入 / 合并 / 备份**：非法本地 YAML 被拒并返回可读解析错误；远程订阅（带 token）导入成功且 `sourceUrl` 脱敏为 `?token=***`、`hasCredential=true`；本地 YAML 导入成功；DPAPI 密文 `secrets/sub-*.bin` 落盘，全数据目录扫描（ASCII / UTF-16LE / base64）无明文 token；启用远程配置通过真实 `mihomo -t` 校验并写入运行配置（`mixed-port: 7893`、随机 Secret、订阅节点、`profiles/<id>/source.yaml`）；立即更新成功；备份列表可查询；配置页展示两条配置且无 token 泄露。
  3. **P2-003 代理运行时**：启动真实核心并等待就绪；代理视图仅含订阅的 `PROXY` / `AUTO` 组与 2 个节点；单节点真实延迟成功返回毫秒；挂起节点真实超时返回失败原因；批量测速按输入顺序返回成功 + 超时；Selector 切换为挂起节点并切回生效；代理页 UI 点击单测按钮显示真实毫秒；运行状态 `ready=true` 且 `mixedPort=7893`。
  4. **P2-004 系统代理**：启用前未受管、当前系统代理 `127.0.0.1:7897`、`canEnable=true`；设置页点击「启用系统代理」→ 注册表写入 `ProxyEnable=1(DWORD)`、`ProxyServer=127.0.0.1:7893`、`ProxyOverride=localhost;127.*;<local>`、无 `AutoConfigURL`；状态文件 `version=1`、备份保留原始 4 键存在性与值、`applied`、时间戳完整；`.NET GetSystemWebProxy()` 返回 `http://127.0.0.1:7893/`，真实 HTTP 请求经核心 CONNECT 隧道转发到本地代理桩返回 `204`（桩日志新增 `CONNECT example.test:80` + `GET /p2accept`）；设置页显示「本应用已开启」、仪表盘系统代理卡片显示 `127.0.0.1:7893`；设置页点击「关闭系统代理」→ 注册表精确恢复原始快照、状态文件删除、`.NET` 回到 `127.0.0.1:7897`、状态查询回到未受管。
  5. **生命周期**：`stop_mihomo` 后系统代理保持原值且无状态文件；正常关闭窗口退出后注册表仍为原值、无 `lanbridge` / `mihomo*` 残留进程。

### 验收中发现并修复的问题

- **ProxyOverride 被第三方安全控件追加绕过项导致误判冲突（I-020）**：启用后本机安全控件（`windows10.microdone.cn` 来源的代理绕过项）在 WinINet 设置刷新后向 `ProxyOverride` 追加自己的域名（`localhost;127.*;<local>;windows10.microdone.cn`）。原 `matches_applied` 要求字符串完全相等，导致 `appliedActive=false` → 误报冲突、关闭被拒。已修复为「本应用写入的绕过项仍全部存在即视为 applied」（额外追加不影响接管，关闭仍按原始快照精确恢复；删除 / 替换本应用绕过项仍判冲突），新增 2 项单测（`applied_override_tolerates_extra_bypass_entries_from_other_software`、`override_missing_applied_entries_is_still_a_conflict`），见 D-028。修复后端到端复跑 37/37 通过。

### 验收结论

- **P2 基础代理通过验收**：数据层、订阅 / 本地配置导入合并与备份、代理组 / 节点延迟测试与切换、Windows 系统代理管理与恢复四条主链路均已真实实现并端到端验证。
- 遗留项：I-017 由 P1-006 修复；I-018 由用户手动清空回收站释放（见 issues）；I-019 仍为既有测试偶发问题，不阻塞验收；P3 专业功能未开始。
