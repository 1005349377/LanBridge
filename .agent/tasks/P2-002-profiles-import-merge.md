# P2-002 · 订阅 / 本地配置导入、合并与备份（Profiles）

| 项 | 内容 |
|---|---|
| 编号 | P2-002 |
| 阶段 | P2 · 基础代理 |
| 状态 | ⬜ 待开始 |
| 依赖 | P2-001（SQLite 数据层与配置元数据） |
| 开始日期 | — |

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

- [ ] 本地 YAML 与远程订阅均可真实导入；非法 YAML、超大内容、下载失败给出可读错误且不破坏现有配置
- [ ] 订阅 URL 中的凭据与敏感查询参数不以明文出现在 SQLite、IPC 返回值、界面文案、`last_error` 与日志中；DPAPI 密文往返测试通过
- [ ] 合并结果中托管键始终为应用值，订阅无法改写端口 / Controller / Secret / allow-lan / `tun` / `listeners`
- [ ] 更新订阅不覆盖 `custom/override.yaml`；用户规则始终保留在合并结果中
- [ ] `mihomo -t` 校验失败的配置不会替换当前 `config.yaml`，并保留上一个可用版本；备份列表与恢复可用
- [ ] 启用配置后运行配置可被真实 Mihomo 启动并加载（若该配置包含真实节点，为 P2-003 提供可切换节点）
- [ ] 自动更新到期间隔、失败记录与重试按规则工作
- [ ] 「配置」页面加载 / 空 / 失败 / 操作 pending 状态齐全，数据全部来自后端
- [ ] `cargo check` 0 warning、`cargo test --lib` 通过、`pnpm typecheck` / `pnpm build` 通过；文档更新

## 测试命令

```bash
cd src-tauri && cargo check && cargo test --lib
cd /d/project/loom_pc && pnpm typecheck && pnpm build
```
