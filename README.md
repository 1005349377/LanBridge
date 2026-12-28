# LanBridge（岚桥）

面向 Windows 10/11 x64 的网络代理桌面客户端，基于 **Tauri 2 + React 19 + Rust** 构建，内置代理核心为 [Mihomo](https://github.com/MetaCubeX/mihomo)。

> 当前版本 **v0.1.0（抢先体验）**。功能范围与已知限制见下文，使用前请阅读「已知限制」与「免责声明」。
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
- **应用与核心更新**：Minisign 签名清单与安装包校验、应用内下载 / 校验 / 静默安装重启；核心在线更新（镜像回退 + SHA-256 + 版本探测 + 自动回滚）。详见「自动更新」。

## 下载与安装

前往仓库的 [Releases](https://github.com/1005349377/LanBridge/releases) 页面下载安装包。**推荐使用 NSIS 安装包**：

| 文件 | 大小 | SHA-256 |
|---|---|---|
| `LanBridge_0.1.0_x64-setup.exe`（NSIS，当前用户安装，推荐） | 22,866,767 B | `3ee8cbbb5b05056e45b952fb27d0c62eb4a3a9e67015f016bef637853ddb19b4` |
| `LanBridge_0.1.0_x64_zh-CN.msi`（MSI，简体中文） | 33,222,656 B | `eb1e5383a269c17ce6d1f564353badd7ddef36b03a0a4cd1062c3322f739220f` |

- **系统要求**：Windows 10 / 11 x64；WebView2 Runtime（Windows 11 自带；Windows 10 通常已随 Edge 安装，缺失时安装器会尝试联网安装）。
- **安装位置**：NSIS 安装包安装到 `%LOCALAPPDATA%\LanBridge`（无需管理员权限）；MSI 为系统级安装。
- **未做代码签名**：当前安装包没有 Authenticode 签名，首次运行时 Windows SmartScreen 可能提示「Windows 已保护你的电脑 / 未知发布者」，点击「更多信息 → 仍要运行」即可继续。
- **数据位置**：`%APPDATA%\com.lanbridge.desktop`（SQLite 数据库 `lanbridge.db` 等）；卸载默认保留应用数据。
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
| 日志 | **Mihomo 核心日志**（实时轮询、关键词筛选、暂停 / 刷新） |
| 设置 | 基础设置（开机启动 / 关闭行为 / 托盘）、系统代理、DNS 与 Fake-IP、TUN、DNS 诊断、数据与维护、配置恢复、危险区重置、应用与核心更新 |

> 说明：日志页目前展示的是核心日志；**应用操作日志**（操作审计、日志级别筛选 / 清空 / 导出）尚未实现，计划在后续版本补齐。

## 自动更新

- **入口**：设置页「应用与核心更新」区块与顶栏更新入口。
- **更新源**：默认指向本仓库 Release 的 `latest.json`（`https://github.com/1005349377/LanBridge/releases/latest/download/latest.json`），同址 `.sig` 为 Minisign 签名。可在设置页修改（仅接受 HTTPS；`localhost` / `127.0.0.1` / `::1` 等本机回环地址允许 HTTP，便于自建或测试，且回环地址会绕过系统代理）。更新设置保存在本机数据库。
- **自动检查**：默认**关闭**；开启后每次启动约 6 秒自动检查一次。
- **应用更新**：下载到 `%APPDATA%\com.lanbridge.desktop\updates\app\`，依次校验清单签名、安装包大小、SHA-256 与安装包签名（均由内置公钥验证），全部通过后才允许安装；安装时再次校验后以 `/S /UPDATE /R` 静默升级并自动重启。校验失败或中断不会执行安装包，暂存文件会被清理；新版本首次启动时会清理遗留暂存目录。
- **核心更新**：按清单提供的镜像地址依次尝试下载，要求同时通过大小、官方 SHA-256 与 `-v` 版本探测（必须与清单版本一致），才会替换核心；替换前会清理 TUN 配置、恢复系统代理并停止核心，失败自动回滚并保持原核心。核心更新记录保存在 `core_state.json` 并绑定当前应用版本。
- **安全承诺**：任何未通过完整性校验或版本探测的二进制都不会被执行。
- **网络提示**：更新检查与下载通过 Windows 系统代理访问 GitHub Release；如网络受限导致检查失败，设置页会显示错误提示（不影响代理等其它功能），可稍后重试或换用可访问的官方清单镜像（清单与 `.sig` 必须与内置公钥匹配）。

## 已知限制

- **平台**：仅支持 Windows 10 / 11 x64；不支持 macOS、Linux、ARM64。
- **安装包签名**：未做 Authenticode 代码签名（见「下载与安装」）。
- **MSI 与 NSIS 差异**：MSI 卸载后可能残留开机启动登记项（NSIS 安装包已完整清理）；应用内自动更新按 NSIS 安装包设计，**MSI 用户建议手工下载新版安装包覆盖安装**，不建议依赖应用内自更新。日常使用推荐 NSIS 安装包。
- **核心更新与版本绑定**：核心在线更新记录绑定当前应用版本。应用升级后若新版本随包核心与已更新核心哈希不同，会按随包核心重新判定基准；此时旧的在线更新记录不再生效，需重新执行「检查更新 → 核心更新」或使用新版本随包核心。
- **应用操作日志**：未实现（见「页面说明」）。
- **首次启动**：不会自动启动核心或开启系统代理，需手动操作；自动检查更新默认关闭。

## 数据与隐私

- 所有配置、规则、链路、备份版本与流量聚合数据均保存在本机 `%APPDATA%\com.lanbridge.desktop`；订阅 URL 以 Windows DPAPI 加密保存。
- 除用户主动发起的订阅拉取、检查 / 下载更新、出口 IP 与 DNS / 链路诊断（会访问相应的订阅源、更新源或公网回显端点）外，应用不会向外部服务上传数据。
- 导出的诊断信息为只读文本，已对订阅地址、DNS 服务器、Controller Secret 等字段脱敏，不会自动上传。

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
