# LanBridge（岚桥）

面向 Windows 10/11 x64 的网络代理桌面客户端，基于 **Tauri 2 + React 19 + Rust** 构建，内置代理核心为 [Mihomo](https://github.com/MetaCubeX/mihomo)。

> 当前版本 **v0.1.1（抢先体验）**。功能范围与已知限制见下文，使用前请阅读「已知限制」与「免责声明」；本版本更新内容见 [`release-notes/v0.1.1.md`](./release-notes/v0.1.1.md)。
>
> 产品需求与技术规范见 [`PROJECT_SPEC.md`](./PROJECT_SPEC.md)；参与开发见 [`AGENTS.md`](./AGENTS.md)。

## 功能特性

- **配置与订阅**：本地 YAML / 远程订阅导入（订阅 URL 使用 Windows DPAPI 加密保存）、`source.yaml` / `custom/override.yaml` / `config.yaml` 三层合并、真实 `mihomo -t` 校验失败保留旧配置、后台自动更新。
- **节点与代理组**：读取真实代理组与节点、单节点 / 批量延迟测试、Selector 切换与重启持久化、搜索 / 协议筛选 / 延迟排序。
- **分流规则**：自定义规则增删改 / 启停 / 排序 / 导入导出、进程分流（`PROCESS-NAME` / `PROCESS-PATH`，本机进程选择），每次修改经真实 `mihomo -t` 校验。
- **DNS 与 Fake-IP**：模式、监听、Nameserver / Fallback、Fake-IP 网段与过滤等覆写；基于核心 `/dns/query` 的 DNS 诊断（策略命中与 Fake-IP 判定）。
- **TUN 模式**：Wintun 适配器与默认路由探测、明确授权后经提权 helper 托管核心、固定 TUN 段配置、异常退出 / 强杀自动清理与恢复提示。
- **系统集成**：Windows 系统代理接管与恢复（快照、冲突不覆盖、PAC 临时清空与恢复、停止核心 / 正常退出 / 强杀重启恢复）、开机启动（当前用户 Run）、关闭行为（退出 / 最小化 / 最小化到托盘）、系统托盘。
- **链式代理与诊断**：多级 `dialer-proxy` 链路、逐跳 TCP / 前缀 HTTP / DNS / TLS / 经链与直连出口 IP 对照；仪表盘当前出口 IP 检测。
- **连接监控与流量统计**：运行中核心的实时连接列表、筛选与单条关闭；实时上下行速率、本次核心累计、今日累计与最近 30 分钟趋势（仅保存分钟 / 日聚合字节）。
- **数据与维护**：本地配置备份版本（保留最近 10 份）与导出、配置恢复（整体替换 / 合并）、分级重置、脱敏诊断文本导出、数据目录定位与复制。
- **崩溃日志与稳定诊断**：Rust panic、启动失败、核心异常退出与 WebView 前端未捕获错误会脱敏后写入 `%APPDATA%\com.lanbridge.desktop\logs\crash.log`（JSON Lines，超 512 KB 轮转保留 1 份）；日志页「崩溃与稳定性」区块可查看 / 清空；诊断导出附带最近崩溃摘要。
- **数据版本与升级兼容**：应用数据目录带版本标记 `data_version.json`；旧数据升级前自动创建迁移前备份（最多保留 3 份）；检测到更新版本写入的数据会保留原数据并停止启动或跳过，不会静默覆盖。详见「数据版本、迁移与兼容」。
- **应用与核心更新**：Minisign 签名清单与安装包校验、应用内下载 / 校验 / 静默安装重启；核心在线更新（镜像回退 + SHA-256 + 版本探测 + 自动回滚）。详见「自动更新」。

## 下载与安装

前往仓库的 [Releases](https://github.com/1005349377/LanBridge/releases) 页面下载安装包。**推荐使用 NSIS 安装包**：

| 文件 | 大小 | SHA-256 |
|---|---|---|
| `LanBridge_0.1.1_x64-setup.exe`（NSIS，当前用户安装，推荐） | 22,904,355 B | `a0b8b59364d3bccad265b65e2f906ff4e96644dd9a3920e7fd196127555db9c9` |
| `LanBridge_0.1.1_x64_zh-CN.msi`（MSI，简体中文） | 33,275,904 B | `bc9c4b22fb68f19a60f483573fb5ccac28db2f02d0c1403c3242aa98259cbd0b` |

> 上表为当前已发布 Release（`v0.1.1`）安装包的校验值；`v0.1.1` 相对 `v0.1.0` 包含崩溃日志与稳定诊断、配置迁移与升级兼容、安全加固及侧边栏版本号修正（见 [`release-notes/v0.1.1.md`](./release-notes/v0.1.1.md)）。旧版本 `v0.1.0` 的安装包与校验值保留在对应 Release 页面。

- **系统要求**：Windows 10 / 11 x64；WebView2 Runtime（Windows 11 自带；Windows 10 通常已随 Edge 安装，缺失时安装器会尝试联网安装）。
- **安装位置**：NSIS 安装包安装到 `%LOCALAPPDATA%\LanBridge`（无需管理员权限）；MSI 为系统级安装。
- **未做代码签名**：当前安装包没有 Authenticode 签名，首次运行时 Windows SmartScreen 可能提示「Windows 已保护你的电脑 / 未知发布者」，点击「更多信息 → 仍要运行」即可继续。
- **数据位置**：`%APPDATA%\com.lanbridge.desktop`（SQLite 数据库 `lanbridge.db` 等）；卸载默认保留应用数据。NSIS 卸载时可勾选删除数据或使用 `/S /DELETEAPPDATA` 静默卸载删除；MSI 默认卸载保留，可用 `msiexec /x LanBridge_0.1.1_x64_zh-CN.msi /qn REMOVEAPPDATA=1` 在卸载时一并删除应用数据（main 分支新构建的 MSI 已支持，随下一版本发布的 MSI 生效；已发布 `v0.1.1` 的 MSI 仍为旧行为，详见「已知限制」）。
- 升级或卸载前请先退出正在运行的 LanBridge；安装器的清理钩子会尽力停止核心并恢复系统代理。

## 快速上手

1. 安装并启动 LanBridge（首次启动后为停止状态，不会自动启动核心）。
2. 打开 **配置** 页：填入远程订阅链接，或导入本地 YAML 文件；在配置列表中**启用**一份配置（将进行真实 `mihomo -t` 校验与三层合并）。
3. 打开 **代理** 页：选择代理组与节点，必要时先做延迟测试。
4. 在 **仪表盘** 或 **设置 → 系统代理** 中开启系统代理接管流量；需要全局接管时可使用 **设置 → TUN 模式**（需要管理员授权）。
5. 需要规则 / 进程分流、DNS 覆写、链式代理时，在对应页面配置并重启核心生效。

## 页面说明

| 页面 | 说明 |
|---|---|
| 仪表盘 | 核心启停与运行状态、系统代理状态、当前出口 IP、流量统计、最近核心日志 |
| 配置 | 本地 / 远程订阅导入、启用 / 停用、刷新、重命名 / 删除、配置备份恢复 |
| 代理 | 代理组与节点、延迟测试、Selector 切换 |
| 规则 | 自定义分流规则、进程分流规则、订阅规则只读展示、导入导出 |
| 链式代理 | 多级链路编排、链路诊断与出口 IP 对照 |
| 连接 | 实时连接监控（`GET /connections`）、筛选、关闭指定连接 |
| 日志 | **Mihomo 核心日志**（实时轮询、关键词筛选、暂停 / 刷新）；**崩溃与稳定性**（Rust panic / 启动失败 / 核心异常退出 / 前端未捕获错误记录，查看详情与清空） |
| 设置 | 基础设置（开机启动 / 关闭行为 / 托盘）、系统代理、DNS 与 Fake-IP、TUN、DNS 诊断、数据与维护、配置恢复、危险区重置、应用与核心更新 |

> 说明：日志页目前展示核心日志与崩溃 / 稳定性记录；**应用操作日志**（操作审计、日志级别筛选 / 导出）尚未实现，计划在后续版本补齐。

## 崩溃日志与诊断

- **记录位置**：`%APPDATA%\com.lanbridge.desktop\logs\crash.log`，每行一条 JSON 记录；当前文件超过 512 KB 时轮转为 `crash.log.1`（仅保留 1 份）。
- **记录范围**：
  - **Rust 异常（panic）**：Rust 侧未捕获的 panic（含消息、源码位置、线程名）。
  - **启动失败**：初始化阶段失败（如数据目录解析失败、数据库无法打开）时记录失败阶段与错误摘要。
  - **核心异常退出**：Mihomo 核心在非用户停止的情况下退出（如被强制结束、异常崩溃）时记录退出码与退出前最近的核心日志片段；手动停止核心不会记录。
  - **WebView 前端错误**：未捕获脚本错误、未处理的 Promise 拒绝、页面渲染错误（经错误边界显示可读回退界面，避免白屏）与前端启动失败。
- **脱敏与限额**：写入前去除 ANSI 转义并脱敏凭据、Token、URL 凭据与常见密钥字段，截断超长摘要 / 详情；前端同类错误 10 秒内只记录一次，单次会话最多记录 20 条。崩溃日志仅保存在本机，不会自动上传。
- **查看与清空**：在「日志」页「崩溃与稳定性」区块查看记录（时间、类型、来源、版本、摘要、位置与可展开详情）并清空（需二次确认）。
- **诊断导出**：「设置 → 数据与维护 → 生成诊断信息」会附带最近 10 条崩溃 / 稳定性摘要；用户目录路径替换为 `%USERPROFILE%`，不包含原始凭据。
- **重置**：「重置配置数据」保留崩溃日志；「重置全部数据」会连同 `logs/` 目录一起清空。

## 数据版本、迁移与兼容

- **数据版本标记**：应用数据目录下的 `data_version.json` 记录数据版本、数据库 schema 版本、应用版本与写入时间（当前数据版本为 1，与 v0.1.0 的数据布局一致），启动时由后端读取。
- **降级保护**：检测到数据由更新版本的 LanBridge 写入（数据版本更高）时，当前版本会拒绝启动并提示升级，不打开数据库、不写入或覆盖任何数据，也不会生成崩溃日志或备份；版本标记损坏时同样停止启动并提示升级或检查应用数据目录。
- **迁移前备份**：旧数据需要升级时，先在 `%APPDATA%\com.lanbridge.desktop\backups\migrations\pre-migration-<时间戳>\` 自动备份数据库（`lanbridge.db` 及存在的 `-wal` / `-shm`）与 `custom\override.yaml`，并写入 `manifest.json` 清单，再执行迁移步骤；备份失败不会继续迁移；最多保留最近 3 份。
- **宽容读取与高版本数据**：
  - 数据库中的 JSON 设置（如关闭行为）读取时忽略本版本不认识的字段，缺失或无效时回退默认值，原始记录不改写。
  - 由更新版本写入的链式代理链路会被跳过并保留原数据，不参与运行配置；链式代理页会显示警告说明数量与原因，当前版本不提供编辑、启用或删除。
  - 系统代理状态文件版本更高时，状态显示为冲突且不可启用 / 关闭，仅可「放弃接管」删除该状态文件，不会修改系统代理注册表。
  - 恢复配置备份时先校验 `formatVersion`：由更新版本创建的备份包会提示升级应用后再恢复，不会尝试解析或写入。
- **诊断与重置**：设置页「生成诊断信息」的「应用数据」段包含当前数据版本与迁移前备份数量（不含配置原文或任何凭据）。「重置配置数据」保留 `data_version.json` 与迁移前备份；「重置全部数据」会连同整个 `backups\` 目录清空，但保留 `data_version.json`。

## 自动更新

- **入口**：设置页「应用与核心更新」区块与顶栏更新入口。
- **更新源**：默认指向本仓库 Release 的 `latest.json`（`https://github.com/1005349377/LanBridge/releases/latest/download/latest.json`），同址 `.sig` 为 Minisign 签名。可在设置页修改（仅接受 HTTPS；`localhost` / `127.0.0.1` / `::1` 等本机回环地址允许 HTTP，便于自建或测试，且回环地址会绕过系统代理）。更新设置保存在本机数据库。
- **自动检查**：默认**关闭**；开启后每次启动约 6 秒自动检查一次。
- **应用更新**：下载到 `%APPDATA%\com.lanbridge.desktop\updates\app\`，依次校验清单签名、安装包大小、SHA-256 与安装包签名（均由内置公钥验证），全部通过后才允许安装；安装时再次校验后以 `/S /UPDATE /R` 静默升级并自动重启。校验失败或中断不会执行安装包，暂存文件会被清理；新版本首次启动时会清理遗留暂存目录。
- **核心更新**：按清单提供的镜像地址依次尝试下载，要求同时通过大小、官方 SHA-256 与 `-v` 版本探测（必须与清单版本一致），才会替换核心；替换前会清理 TUN 配置、恢复系统代理并停止核心，失败自动回滚并保持原核心。核心更新记录保存在 `core_state.json` 并绑定当前应用版本。
- **安全承诺**：任何未通过完整性校验或版本探测的二进制都不会被执行。
- **网络提示**：更新检查与下载通过 Windows 系统代理访问 GitHub Release；如网络受限导致检查失败，设置页会显示错误提示（不影响代理等其它功能），可稍后重试或换用可访问的官方清单镜像（清单与 `.sig` 必须与内置公钥匹配）。

## 安全审查

- 2026-12-29 完成 P5-006 安全审查（完整报告见 [`.agent/security-review.md`](.agent/security-review.md)）：覆盖 Tauri 权限与 IPC、WebView / CSP、凭据与脱敏、文件路径、自动更新与供应链、系统代理与提权 helper、依赖与仓库卫生。
- **最小权限**：主窗口能力仅开放事件监听 / 取消监听（`core:event:allow-listen` / `allow-unlisten`），不开放 window / path / app 等 core 权限与任何插件；业务操作只经后端校验参数的 IPC 命令完成。
- **内容安全策略**：生产 CSP 仅允许自身脚本与构建期注入的启动脚本哈希，禁止 `unsafe-eval`、`object`、`base` 改写与外站嵌入；所有外发网络请求由 Rust 侧发起。
- **凭据**：订阅 URL 以 Windows DPAPI（当前用户）加密保存，数据库只存脱敏地址与引用；日志、崩溃记录与诊断导出在写入 / 输出前统一脱敏。
- **更新**：清单与安装包 / 核心均由内置公钥做 Minisign 验签并校验 SHA-256；更新地址仅允许 HTTPS（本机回环地址可用 HTTP），重定向同样限制为 HTTPS 或回环，阻断协议降级。
- **依赖**：前端依赖 `pnpm audit` 0 漏洞；Rust 依赖经 OSV 查询无已知漏洞（1 条 `unsafe-libyaml` 未维护公告，见「已知限制」）。

## 验收与测试

- 2026-12-29 完成 **P5 整体验收**（任务卡 [`.agent/tasks/P5-acceptance.md`](.agent/tasks/P5-acceptance.md)）：使用交付安装包（P5-006 构建）在 Windows 10 10.0.19045 上实测「全新安装 → 首次启动与安全探测 → 配置 / 规则 / 关闭行为 / 开机启动 → 核心与系统代理接管 → 退出恢复 → 覆盖安装升级 → 旧版数据迁移 → 崩溃记录与诊断导出 → 更新清单验签 → 运行中卸载 → 重装复用 → 删除数据卸载」，端到端 21 / 21 通过、0 控制台错误；`PROJECT_SPEC.md` §12 发布验收清单 15 / 15 通过；真实用户数据与系统状态已原样恢复。
- 自动化：`cargo test --lib` 387 passed；`pnpm check:version`、`pnpm typecheck`、`pnpm build`、`cargo check --lib`（0 warning）通过；`pnpm audit` 0 漏洞。
- 2026-12-29 完成 **I-035**（MSI 卸载清理与删除应用数据，任务卡 [`.agent/tasks/I-035-msi-cleanup.md`](.agent/tasks/I-035-msi-cleanup.md)）：`cargo test --lib` 387 passed；真实端到端 13 / 13 通过、0 控制台错误（MSI 运行中卸载、默认卸载、`REMOVEAPPDATA=1`、旧版 `v0.1.1` MSI → 新 MSI 升级、NSIS 回归）；新构建未发布（版本仍 0.1.1），随下一版本交付。
- **平台实测说明**：全部端到端验收在 Windows 10 x64 上完成；Windows 11 未在本机单独实测（基于相同的 Tauri 2 / WebView2 / NSIS 框架依赖与未变更的公开接口，按说明性兼容记录，见 `.agent/issues.md` I-044）。

## 已知限制

- **平台**：仅支持 Windows 10 / 11 x64；不支持 macOS、Linux、ARM64。当前版本的端到端实测在 Windows 10 10.0.19045 完成，Windows 11 为说明性兼容（I-044）。
- **安装包签名**：未做 Authenticode 代码签名（见「下载与安装」）。
- **MSI 与 NSIS 差异**：已发布 `v0.1.1` 的 MSI 卸载后可能残留开机启动登记项（NSIS 安装包已完整清理）；main 分支新构建的 MSI 已通过 WiX 生命周期动作补齐卸载清理（停止核心 / 恢复系统代理 / 清除 `Run` 与 `StartupApproved` 开机启动项、升级保留设置）并支持 `REMOVEAPPDATA=1` 删除应用数据，随下一版本发布生效。应用内自动更新按 NSIS 安装包设计，**MSI 用户建议手工下载新版安装包覆盖安装**，不建议依赖应用内自更新。日常使用推荐 NSIS 安装包。
- **核心更新与版本绑定**：核心在线更新记录绑定当前应用版本。应用升级后若新版本随包核心与已更新核心哈希不同，会按随包核心重新判定基准；此时旧的在线更新记录不再生效，需重新执行「检查更新 → 核心更新」或使用新版本随包核心。
- **应用操作日志**：未实现（见「页面说明」）。
- **崩溃日志覆盖范围**：崩溃日志是尽力而为的本地诊断记录，不包含内存转储、完整原生堆栈或核心转储；访问冲突（Access Violation）、栈溢出、进程被任务管理器直接结束、WebView2 进程崩溃或系统断电等场景无法由当前机制捕获。Rust panic hook 在 panic 发生时异步写入，极端情况下（如写入时再次 panic、磁盘只读 / 已满）可能没有记录；核心退出前日志片段取决于核心当时的输出缓冲。
- **高版本数据边界**：降级保护覆盖数据版本标记、系统代理状态版本、配置备份 `formatVersion` 与高版本链路行等已知格式；由更新版本新增的表 / 列或未知设置字段会被保留但本版本不会使用（未知字段忽略而不是报错）。若曾用更新版本写入数据，请升级回较新版本继续使用。
- **迁移前备份**：仅在需要迁移时自动创建（最多保留最近 3 份，位于 `%APPDATA%\com.lanbridge.desktop\backups\migrations\`），只包含数据库与 `custom\override.yaml`，不含核心日志、缓存、系统代理状态与崩溃日志；它不能替代用户自己的完整数据备份，且「重置全部数据」会将其一并删除。
- **订阅链接的传输安全**：订阅地址支持 `http://` 与 `https://`；使用远程 `http://` 时订阅令牌与配置会明文传输，建议始终使用 HTTPS 订阅链接（本地回环 / 自建局域网源可用 http）。
- **YAML 解析依赖公告**：Rust 依赖经 OSV 查询无已知漏洞，但 `serde_yaml_ng` 使用的 `unsafe-libyaml 0.2.11` 已被上游归档（RustSec `unmaintained` 信息性公告，无 CVE）；解析输入仅来自你导入的本地配置 / 订阅 / 覆写，后续版本会评估替换解析器。
- **首次启动**：不会自动启动核心或开启系统代理，需手动操作；自动检查更新默认关闭。

## 数据与隐私

- 所有配置、规则、链路、备份版本、迁移前备份、数据版本标记、流量聚合数据与崩溃日志均保存在本机 `%APPDATA%\com.lanbridge.desktop`；订阅 URL 以 Windows DPAPI 加密保存。
- 除用户主动发起的订阅拉取、检查 / 下载更新、出口 IP 与 DNS / 链路诊断（会访问相应的订阅源、更新源或公网回显端点）外，应用不会向外部服务上传数据。
- 崩溃日志在写入前脱敏凭据、Token 与 URL 凭据（仍可能包含本机文件路径与应用版本信息），仅保存在本地；导出的诊断信息为只读文本，已对订阅地址、DNS 服务器、Controller Secret、用户目录路径等字段脱敏，不会自动上传。

## 开发

环境要求：

- Node.js ≥ 20（当前验证版本 v22.23.4）
- pnpm 10（通过 corepack 启用）
- Rust stable（`x86_64-pc-windows-msvc`）
- Visual Studio 2022 Build Tools（C++ 生成工具 + Windows SDK）
- WebView2 Runtime

```bash
pnpm install          # 安装依赖
pnpm fetch:mihomo     # 按固定版本 + SHA-256 下载 Mihomo 核心二进制（不入库，克隆后首次需执行）
pnpm tauri dev        # 启动桌面开发窗口
pnpm build            # 前端生产构建（tsc + vite build）
pnpm typecheck        # TypeScript 类型检查
pnpm check:version    # 校验 package.json / tauri.conf.json / Cargo.toml 三处版本一致
pnpm tauri build      # 构建安装包（产物在 src-tauri/target/release/bundle/）
cd src-tauri && cargo check      # Rust 编译检查
cd src-tauri && cargo test --lib # 运行 Rust 单元测试
```

说明：

- 仓库**不包含** Mihomo 核心二进制，请先执行 `pnpm fetch:mihomo`。
- 更新验签公钥位于 `src-tauri/keys/updater.pubkey` 并编译进二进制；对应的签名私钥不随仓库分发，贡献者无法签发自更新清单（本地测试可修改更新源与测试夹具）。
- 端到端验收记录与本机测试脚本不在仓库内，进展、决策与验收结果见 `.agent/`：`current-task.md`、`completed.md`、`decisions.md`、`issues.md`、`architecture.md`。

### 发布版本

发布由 `scripts/publish-release.mjs` 完成（需先 `pnpm install`，并持有离线保管的更新签名私钥；私钥与口令不入库）：

```bash
# 1) 更新 package.json / src-tauri/tauri.conf.json / src-tauri/Cargo.toml 三处版本号并构建安装包
# 2) 编写 Release 正文 release-notes/v<版本>.md
# 3) 生成签名清单并发布到 GitHub Release
LANBRIDGE_UPDATER_KEY=<私钥路径> LANBRIDGE_UPDATER_KEY_PASSWORD=<口令> \
  node scripts/publish-release.mjs --notes "简短版本说明" \
  --extra-asset <MSI 路径> --publish --proxy <HTTP(S) 代理，可选>
```

脚本会：校验三处版本一致 → 拷贝安装包并签名 → 校验签名 key id 与内置公钥 `src-tauri/keys/updater.pubkey` 一致 → 生成 `latest.json` / `latest.json.sig` 到 `dist-release/<tag>/`（已被 `.gitignore` 忽略）→ 创建 GitHub Release（非 draft、非 prerelease、自动设为 latest）并上传安装包、附加资产、清单与签名 → 从 `releases/latest/download/` 下载清单并完整下载安装包比对 SHA-256 与大小。已存在的 Release 可加 `--replace` 更新正文并替换同名资产；核心在线更新可用 `--core <json>` 将 `{version, notes?, urls[], sha256, size?}` 并入清单 `core` 字段；`--help` 查看全部选项。**签名私钥丢失后将无法再签发自更新清单，请离线备份；私钥泄露等同于被任意推送更新的能力。**

> 首次公开发布（v0.1.0）时使用的私钥未入库；贡献者无法为默认更新源签发自更新清单，本地测试请使用自己的密钥并修改更新源 / 测试夹具。

### 目录结构

```text
├─ PROJECT_SPEC.md          产品需求与技术规范
├─ AGENTS.md                Agent / 开发者协作规则
├─ components.json          shadcn/ui 配置
├─ src/                     前端（React 19 + TS + Tailwind v4）
│  ├─ app/                  App、Provider、Hash 路由
│  ├─ components/           ui / layout / common / charts
│  ├─ features/             dashboard / proxies / profiles / rules / chains / connections / logs / settings
│  └─ hooks/ stores/ services/ types/ utils/
├─ src-tauri/               Rust 桌面后端
│  ├─ binaries/             Mihomo sidecar（*.exe 不入库）
│  ├─ keys/                 更新验签公钥 updater.pubkey（私钥不入库）
│  ├─ migrations/           SQLite 迁移脚本
│  ├─ nsis/                 安装器生命周期钩子
│  ├─ resources/geodata/    内置 GeoIP / GeoSite 数据
│  ├─ capabilities/         Tauri 最小权限能力
│  └─ src/
│     ├─ commands/          Tauri 命令白名单
│     ├─ core/              核心基础设施（错误类型、路径）
│     ├─ models/            跨层数据模型
│     ├─ mihomo/            核心集成（启停 / Controller / 日志 / 核心定位与校验 / 提权 helper）
│     ├─ profiles/          配置导入、三层合并、真实校验、备份与自动更新
│     ├─ rules/ dns/ process/ tun/ basic/
│     ├─ chain/             链式代理与诊断
│     ├─ connections/       连接监控
│     ├─ traffic/           流量统计
│     ├─ crash/             崩溃日志（panic hook / 核心异常退出 / 前端上报 / 轮转与脱敏）
│     ├─ compat/            数据版本标记、启动兼容检查、迁移前备份与数据迁移步骤
│     ├─ update/            应用与核心自动更新、签名与完整性校验
│     ├─ system/            系统代理、开机启动、托盘、Wintun / 权限探测
│     ├─ maintenance/       备份、配置恢复、分级重置、诊断导出
│     ├─ database/          SQLite 数据层与迁移
│     └─ security/          凭据与脱敏
└─ scripts/                 check-version.mjs、fetch-mihomo.ps1
```

## 许可证与第三方组件

- 本项目源代码采用 **MIT** 许可证，详见 [`LICENSE`](./LICENSE)。
- 安装包随附的代理核心 [Mihomo](https://github.com/MetaCubeX/mihomo) 采用 **GPL-3.0** 许可证，作为独立可执行程序（sidecar）分发，其源代码与许可证以其官方仓库为准。
- 其他第三方组件（Tauri、React、WebView2 等）遵循各自的开源许可证。

## 免责声明

本项目仅供学习、研究与合法合规的网络访问用途。使用本项目提供的网络代理功能须遵守所在国家 / 地区的法律法规及网络服务提供者的相关规定；用户导入的订阅链接、配置文件及由此产生的网络行为由用户自行负责。作者不对任何滥用或由此造成的损失承担责任。
