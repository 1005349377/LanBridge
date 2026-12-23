# 当前任务

## 状态：P2 基础代理任务卡已拆分（P2-001 ~ P2-004，均待开始）；下一步执行 P2-001

- **阶段**：P1 ✅ 完成并验收通过（P1-001 ~ P1-005）；P2 ⬜ 待开始（已拆分）
- **更新日期**：2026-12-23
- **版本管理**：仓库 `main` 与 `origin` 同步，最近提交 `1854c46`（P1-005）；工作区干净（本任务仅新增任务卡与文档，尚未提交）。

## 已完成阶段

| 阶段 | 状态 | 说明 |
|---|---|---|
| P0 工程初始化 | ✅ 完成 | 脚手架、布局路由、Rust 骨架、文档 |
| P1 Mihomo 核心集成 | ✅ 完成并验收（2026-12-23） | P1-001 二进制检测、P1-002 配置/端口、P1-003 进程生命周期、P1-004 Controller 客户端、P1-005 核心日志与前端集成；`cargo test --lib` 34 passed；台账见 `.agent/completed.md` |

## P2 任务拆分（待开始）

| 编号 | 名称 | 依赖 | 核心交付 | 状态 |
|---|---|---|---|---|
| P2-001 | 配置元数据与 SQLite 数据层 | P1-005 | 迁移执行器、`profiles`/`app_settings`、配置仓储与最小命令、`ProfileSummary`、清理 `cn` 依赖 | ⬜ |
| P2-002 | 订阅 / 本地配置导入、合并与备份（Profiles） | P2-001 | DPAPI URL 凭据、`source.yaml`/`override.yaml`/`config.yaml` 三层合并、`mihomo -t` 校验与备份恢复、自动更新、配置页 | ⬜ |
| P2-003 | 代理组与节点运行时、真实延迟测试与切换（Proxies） | P2-002、P1-004 | `/proxies` 白名单读取、节点 server/port 补充、真实延迟测试（单 / 批量）、Selector 切换、代理页 | ⬜ |
| P2-004 | Windows 系统代理管理与恢复 | P2-003、P1-003 | 注册表快照 / 恢复 / 外部修改冲突、PAC 处理、停核心与退出 / 崩溃恢复、设置页与仪表盘状态 | ⬜ |

任务卡（开工前已具备：编号、目标、范围、实施方案、验收标准、测试命令）：

- `.agent/tasks/P2-001-config-database.md`
- `.agent/tasks/P2-002-profiles-import-merge.md`
- `.agent/tasks/P2-003-proxies-delay-switch.md`
- `.agent/tasks/P2-004-system-proxy.md`

## P2 阶段验收目标（PROJECT_SPEC 第 9 节）

导入真实配置后能切换节点，通过系统代理访问网络；订阅更新不会破坏用户自定义配置。

- 导入与合并 → P2-002；节点 / 代理组 / 真实延迟 / 切换 → P2-003；系统代理与恢复 → P2-004；P2-004 结束后按此做阶段验收。
- 节点、延迟、可用状态与系统代理状态必须来自真实 Mihomo / 真实注册表，不得用模拟数据；未就绪、失败、冲突需如实展示。

## 跨任务约束与设计要点

1. **凭据**：订阅 URL 中的凭据 / 敏感查询参数不得以明文进入 SQLite、IPC、界面、错误与日志；P2-002 用 DPAPI（当前用户）加密后仅存引用；`source_url` 只存脱敏可展示 URL。
2. **合并安全**：托管运行参数（端口、Controller、Secret、allow-lan、bind-address、mode、log-level、profile）始终以应用值为准；P3 之前剥离订阅中的 `tun`、`listeners`；用户自定义层 `custom/override.yaml` 独立于订阅原文，更新订阅不得覆盖。
3. **配置生效**：候选配置先经真实 `mihomo -t` 校验，通过后备份旧配置再原子替换；失败保留上一个可用配置；运行中改配置不自动重启核心，返回 `restartRequired` 由界面提示。
4. **测试隔离**：P2-001 数据测试使用临时目录；P2-004 系统代理逻辑测试用内存后端，自动测试不得修改真实 `HKCU\...\Internet Settings`，真实注册表仅验证临时测试键；真实系统代理端到端验证需用户知情并确保恢复原值（见 I-014）。
5. **不提前实现**：规则管理、TUN、托盘、开机启动属 P3；链式代理 / 连接 / 统计属 P4，P2 不触碰。
6. **新增依赖**：`rusqlite`（bundled）、`uuid`（v4）→ P2-001；YAML 解析库（优先维护中的分支，以 rsproxy 可得版本为准）与 `windows-sys`（DPAPI）→ P2-002；`windows-sys` 注册表 / WinINet feature → P2-004；最终选型记入 `decisions.md`。

## 当前未解决问题（详见 `.agent/issues.md`）

- I-002：crates.io 直连超时，依赖用户级 rsproxy 镜像。
- I-004 / I-005：shadcn `cn` 导入需手工修正；`scroll-area`、`tooltip` 暂未使用。
- I-006：GitHub Release 直连极慢；后续核心在线更新需可靠下载 + 校验链路。
- I-009：`stop_mihomo` 为强制终止（无优雅关闭）；P2-004 恢复系统代理须在强杀前由应用层完成。
- I-010：运行配置 `config.yaml` 中 Controller Secret 明文落盘（仅用户目录、仅回环）。
- I-011：日志仅核心日志；应用 / 操作日志、级别筛选、清空导出后续接入。
- I-012：WorkBuddy 会话沙盒内子进程退出码 5 限制；GUI 验证用桌面会话 + CDP。
- I-013：订阅 URL 凭据尚未落地 DPAPI（必须在 P2-002 完成）。
- I-014：系统代理真实写操作影响当前用户环境（P2-004 需隔离测试 + 知情 + 恢复原值）。

## 下一步

从 **P2-001** 开始：读取 `AGENTS.md`、`.agent/project.md`、本文件与 `.agent/tasks/P2-001-config-database.md`，先接入 `rusqlite`（bundled）与迁移，再实现 `profiles` 仓储、命令与测试。
