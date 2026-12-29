# 技术决策记录（ADR 摘要）

> 格式：编号 · 日期 · 决策 · 理由 · 影响/备选。新决策追加在末尾，不删除历史。

---

## D-001 · 2026-12-22 · 基础工程采用 Tauri 2 官方 react-ts 模板为基线

- **决策**：使用 `create-tauri-app@4.7.5`（`--template react-ts --manager pnpm --identifier com.lanbridge.desktop`）生成基线，再改造为项目结构；保留其图标、`tauri.conf.json` 骨架、`.gitignore` 约定。
- **理由**：保证 Tauri 2 配置格式、capabilities、build.rs、图标资源与当前 CLI 完全匹配，避免手写配置偏差。
- **实际版本**：React 19.3.1、Vite 8.4.5、TypeScript 6.0.3、`@tauri-apps/cli` 2.13.1、`@tauri-apps/api` 2.13.0。

## D-002 · 2026-12-22 · Tailwind CSS v4（`@tailwindcss/vite`）+ shadcn/ui new-york

- **决策**：使用 Tailwind v4 的 Vite 插件与 CSS-first 配置（`src/index.css` 中 `@theme inline` + oklch 语义变量），不生成 `tailwind.config.js`；shadcn/ui 通过 CLI 添加（components.json：new-york、neutral、CSS 变量、lucide）。
- **主题**：默认深色（`index.html` 的 `<html class="dark">` + store 默认 `theme: "dark"`），提供浅色变量；主色为蓝色（`--primary`），状态色 `--status-success/warning/danger/info/neutral` 供全站复用。
- **偏差说明**：`cn` 工具放在 `src/utils/cn.ts`（按 PROJECT_SPEC 第 7 节目录结构使用 `utils/`，而非 shadcn 默认的 `lib/utils`）。shadcn CLI 读取到 `"utils": "@/utils/cn"` 时会把生成组件的导入错误写成 `from "cn"`，已在 P0 手工修正 8 个组件。
- **后续注意**：每次 `pnpm dlx shadcn@latest add <component>` 后，检查 `src/components/ui/*.tsx` 的 `cn` 导入并改为 `@/utils/cn`。

## D-003 · 2026-12-22 · 路由使用 `createHashRouter`

- **决策**：React Router v7（`react-router-dom` 7.18.8）声明式路由 + Hash 路由。
- **理由**：Tauri 生产环境以自定义协议加载静态资源，Hash 路由无需额外回退规则即可支持任意路由直达与刷新。
- **影响**：地址形如 `/#/dashboard`；后续如需深链（如托盘唤起指定页面）通过 `router.navigate` 实现。

## D-004 · 2026-12-22 · 状态层分工：Zustand 管 UI 偏好，TanStack Query 管后端数据

- **决策**：Zustand（`persist`，key `lanbridge-ui`）仅存 `theme`、`sidebarCollapsed`；所有 Rust IPC 数据经 TanStack Query 缓存，默认 `retry: false`、`refetchOnWindowFocus: false`。
- **理由**：遵循规格的状态选型，避免在前端复制运行状态；IPC 失败时立即呈现错误态而不是静默重试。
- **影响**：后续新增查询统一放 `src/hooks/`，`queryKey` 按 `["模块", "资源"]` 命名。

## D-005 · 2026-12-22 · 前端不保留官方 opener 插件，最小权限 + 显式 CSP

- **决策**：移除模板自带的 `tauri-plugin-opener` 及其权限；`capabilities/default.json` 仅保留 `core:default`；在 `tauri.conf.json` 中配置生产 `csp` 与开发 `devCsp`（仅放行自身资源、IPC 与本地 Vite 开发服务）。
- **理由**：规格要求最小权限能力配置；后续需要打开外部链接时再评估白名单化的最小能力。
- **风险**：`devCsp` 与 Vite HMR 的兼容性需在 `pnpm tauri dev` 中实测（见 issues.md）。

## D-006 · 2026-12-22 · Rust 依赖预置运行时基础，业务实现严格后置

- **决策**：`Cargo.toml` 采用 edition 2021；引入 `thiserror 2`、`tokio 1`（rt-multi-thread/macros/sync/time）、`reqwest 0.12`（`json` + `rustls-tls`，不启用默认特性）。
- **理由**：符合技术栈（Rust + Tokio + Reqwest + Serde）；rustls 避免 Windows 上 OpenSSL 交叉编译问题。P0 仅用 `thiserror`，tokio/reqwest 预留给 P1 Controller API 与端口/网络检测。
- **未引入**：`rusqlite` 等 SQLite 依赖推迟到数据库模块真正启用时（避免 P0 编译无用 C 依赖）。

## D-007 · 2026-12-22 · 占位页"零演示数据"准则

- **决策**：除仪表盘的"桌面后端"卡片展示真实 IPC 返回值外，其余模块只渲染 `ModulePlaceholder`：写明计划阶段与来自规格的计划能力，并声明无模拟数据。
- **理由**：规格明确禁止用模拟数据冒充完成；同时保持路由、侧边栏、顶部状态栏可导航、可验收。

## D-008 · 2026-12-22 · 开发工具链安装方式（本机环境补齐）

- **背景**：本机初始无 pnpm、Rust、MSVC Build Tools / Windows SDK。
- **决策**（经用户批准）：
  - pnpm：`corepack enable pnpm` + `corepack prepare pnpm@10.26.0 --activate`（用户级）。
  - Rust：rustup-init 用户级安装 stable `x86_64-pc-windows-msvc`，`--profile minimal`。
  - MSVC：Visual Studio 2022 Build Tools，工作负载 `Microsoft.VisualStudio.Workload.VCTools`（含推荐组件：MSVC v143 + Windows SDK）。
- **过程记录**：官方引导器 `vs_BuildTools.exe` 在当前会话中自解压后以 `0x80070642`（"User may have declined UAC prompt"）退出；改用 7-Zip 解出内部 `vs_setup_bootstrapper.exe` 直接运行后正常进入安装流程。

## D-009 · 2026-12-22 · 包管理器锁定 pnpm 10

- **决策**：项目使用 pnpm（`pnpm-lock.yaml` 入库）；`package.json` 不写 `packageManager` 字段以免与 corepack 激活方式冲突。
- **备注**：pnpm 10 默认忽略依赖的 postinstall 构建脚本；当前依赖（Vite 8 / Rolldown、Tailwind v4、esbuild）未出现需要手动 approve 的构建脚本告警。

## D-010 · 2026-12-22 · 本机 Cargo 源使用 rsproxy 稀疏镜像（用户级配置）

- **背景**：本机直连 `static.crates.io` 不可用（`transfer too slow`，0 字节传输超时）；`pnpm` / npm 源可用。
- **决策**：在用户级 `~/.cargo/config.toml` 配置 `source.crates-io.replace-with = "rsproxy-sparse"`（`sparse+https://rsproxy.cn/index/`），不写入项目仓库；`Cargo.lock` 提交入库以保证依赖版本可复现。
- **验证**：配置后 `cargo check` 可在约 35 秒内完成全部依赖下载与索引，随后在链接阶段因缺少 MSVC 报错（见 issues.md I-001）。
- **备注**：`git-fetch-with-cli = true` 一并启用；如后续 CI 网络正常，可不使用该镜像。

## D-011 · 2026-12-22 · P0 收尾：条件启用 reqwest，预留错误变体显式标注

- **背景**：MSVC 就绪后 `cargo check` / `cargo build` 通过，但产生两条告警：`unused dependency reqwest`、`AppError::{NotImplemented, Internal}` 从未构造。
- **决策**：
  - `src-tauri/Cargo.toml` 中暂时注释 `reqwest`，保留一行注释说明将在 P1 接入 Controller API / 端口检查时恢复，避免 P0 携带无用依赖与告警。
  - `AppError` 加 `#[allow(dead_code)]` 并注明 P1+ 预留，保留统一错误类型的完整设计。
- **验证**：处理后 `cargo check` 输出 0 error / 0 warning。
- **影响**：P1 首个任务需恢复 `reqwest` 依赖并更新 `Cargo.lock`（依赖已有本机缓存）。

## D-012 · 2026-12-22 · MSVC 工具链位于非默认路径时的处理

- **背景**：用户将 VS 生成工具 2022 安装到 `D:/mvs/buildtools` 而非 `Program Files`。
- **决策**：不做额外项目配置；依赖 rustc / `cc` 通过 Setup Configuration 枚举 VS 实例自动定位 `link.exe` 与 Windows SDK。
- **验证**：`cargo build` 与 `pnpm tauri dev` 在 Git Bash 下（PATH 中存在 `/usr/bin/link.exe`）直接成功，未出现 GNU link 冲突。

## D-013 · 2026-12-22 · Mihomo Sidecar 固定版本 + 启动前完整性校验

- **决策**：
  - 固定 Mihomo `v1.19.35`（资产 `mihomo-windows-amd64-v1.19.35.zip` 内的 `mihomo-windows-amd64.exe`），存放为 `src-tauri/binaries/mihomo-x86_64-pc-windows-msvc.exe`，并在 `tauri.conf.json` 的 `bundle.externalBin` 中声明。
  - 常量 `EXPECTED_VERSION`、`EXPECTED_SHA256`、`RELEASE_URL` 写入 `src-tauri/src/mihomo/binary.rs`；探测流程为「定位 → 流式 SHA-256 → 仅校验一致时执行 `-v` → 解析版本」，校验失败不执行该文件。
  - 探测结果用 `OnceLock` 在进程内缓存；返回结构化 `status`（`ready` / `missing` / `checksum_mismatch` / `version_mismatch` / `probe_failed`）而不是直接用 `Err`，便于前端展示可操作提示。
  - 进程调用统一通过 `hidden_command`（`CREATE_NO_WINDOW`）避免 GUI 启动控制台子进程时闪黑窗。
- **路径解析顺序**：`CARGO_MANIFEST_DIR/binaries/mihomo-x86_64-pc-windows-msvc.exe`（开发/构建）→ `<exe 同目录>/mihomo.exe`（Tauri 打包后 externalBin 位置）→ `<exe 同目录>/mihomo-x86_64-pc-windows-msvc.exe`。
- **新增依赖**：`sha2 0.10`（纯 Rust 实现，无本地 C 依赖）。
- **影响**：升级核心时必须同步更新版本/哈希常量与 `.agent` 文档；缓存目前无失效入口，后续核心在线更新需改为可刷新结构。

## D-014 · 2026-12-22 · 核心二进制经镜像下载但以哈希校验为准

- **背景**：本机直连 GitHub Release 极慢（22 MB 文件 180 秒仅 359 KB）。
- **决策**：仅本次下载使用 gh-proxy 镜像（6 并发分片），获取后校验 zip 完整性，并以官方 release 里约定的固定 SHA-256 作为唯一信任依据；Rust 校验逻辑不感知下载来源。
- **风险**：镜像属第三方通道；SHA-256 常量来自本次下载计算，建议后续在可信网络下用官方渠道复核一次（见 issues I-006）。

## D-015 · 2026-12-22 · Sidecar 二进制使用 Git LFS 管理

- **决策**：按用户选择，项目初始化 Git 仓库（`main`）并使用 Git LFS 跟踪 `src-tauri/binaries/*.exe`（`.gitattributes`：`filter=lfs diff=lfs merge=lfs -text`）。
- **执行**：将 Git LFS 3.8.1 安装到 WorkBuddy 内置 PortableGit 的 `mingw64/bin`；`git lfs install --local` 写入仓库级 filter 配置与钩子。
- **验证**：暂存区中 `mihomo-x86_64-pc-windows-msvc.exe` 为 LFS 指针（`oid sha256:ae3ac5ff…`，`size 61185024`），`git lfs ls-files` 正常。
- **影响**：其他机器/CI 克隆后需 `git lfs install` 才会拉取真实二进制；首次提交等待用户配置 `user.name` / `user.email`（I-008）。

## D-016 · 2026-12-22 · 运行配置：随机 Secret、回环监听、原子写入与端口探测

- **配置位置**：`<app_data_dir>/mihomo/config.yaml`（Windows 为 `%APPDATA%\com.lanbridge.desktop\mihomo\config.yaml`），同时作为 Mihomo `-d` 工作目录。
- **内容**：`port: 7890`、`socks-port: 7891`、`mixed-port: 7893`、`allow-lan: false`、`bind-address: 127.0.0.1`、`mode: rule`、`log-level: info`、`ipv6: false`、`external-controller: 127.0.0.1:<controller>`、`secret: '<32 hex>'`。P1 阶段不写入任何订阅/节点信息（P2 通过独立合并机制补充）。
- **Secret**：`getrandom 0.2` 16 字节 → 32 位十六进制；已有配置的合法 Secret 会复用（避免每次准备配置轮换导致运行中 Controller 失配）；损坏时重新生成；不通过任何 IPC 返回值暴露，仅存在于本机配置文件。
- **写入**：内容变化时写 `config.yaml.tmp` 再 `fs::rename` 原子替换；内容不变不写盘。
- **端口检查**：对四个端口逐一 `TcpListener::bind(127.0.0.1:port)`，成功即释放；重复端口、0 端口、占用、无权限各有独立可读原因。检查属启动前提示，存在 TOCTOU，P1-003 启动阶段仍需处理实际绑定失败。
- **命令**：`get_mihomo_ports`、`check_mihomo_ports`、`prepare_mihomo_config`（返回 configPath/workingDir/generated/ready/ports/controllerListen/mode/logLevel/portCheck/message，不含 Secret）。
- **验证**：`cargo test` 14 passed，其中生成的配置已通过真实 `mihomo -t` 校验。

## D-017 · 2026-12-22 · 撤销 Git LFS，Sidecar 二进制不入库改为脚本下载（取代 D-015）

- **背景**：用户询问能否不用 Git LFS 直接提交到 GitHub，权衡仓库膨胀 / LFS 依赖 / 克隆便利性后选择「二进制不入库 + 脚本下载」。
- **决策**：
  - 撤销 `.gitattributes` 与仓库级 `filter.lfs` 配置，`git rm --cached` 移除二进制；`.gitignore` 增加 `src-tauri/binaries/*.exe`。
  - 新增 `scripts/fetch-mihomo.ps1`（`pnpm fetch:mihomo`）：固定 `v1.19.35`，下载 release zip → 校验 zip SHA-256（`802bfedf75c9ae55dbf8140941467dffb38750e802a2332dc3f6ad66fc436a18`）→ 解压 `mihomo-windows-amd64.exe` → 校验 exe SHA-256（`ae3ac5ff…`）→ 写入 `src-tauri/binaries/mihomo-x86_64-pc-windows-msvc.exe`；已存在且哈希一致时直接跳过。
  - 支持 `-Mirror`（代理前缀，应对直连 GitHub 慢）、`-ZipPath`（复用本地已下载 zip）、`-Force`。
  - 脚本与 `src-tauri/src/mihomo/binary.rs` 中的版本/哈希常量保持同步；以后升级核心需同时改两处。
- **验证**：默认路径已有二进制时脚本直接通过；用本地缓存 zip 端到端重解压到临时目标哈希一致；错误 zip 被哈希校验拒绝（exit 1）；`pnpm fetch:mihomo` 调用正常。
- **影响**：克隆后首次 `pnpm tauri dev` / 打包前需执行 `pnpm fetch:mihomo`；仓库克隆不再需要 git-lfs。本机 PortableGit 中安装的 git-lfs 保留，但仓库不再依赖。

## D-018 · 2026-12-22 · GitHub 远程推送经本机 Clash 代理（仅命令行参数，不入库）

- **背景**：首次推送时 `github.com` 直连超时，会话沙盒代理返回 `CONNECT 502`；`api.github.com` 直连可用。
- **处置**：发现本机常驻 Clash 代理 `127.0.0.1:7897`（verge-mihomo），以一次性参数 `git -c http.proxy=http://127.0.0.1:7897 -c http.version=HTTP/1.1 push` 推送成功（约 10 s），并 `git push -u origin main` 建立跟踪。
- **决策**：不把代理写入仓库或全局 git 配置，避免影响其他环境；凭据由 Git Credential Manager 保存（用户已完成浏览器认证）。
- **结果**：`origin/main = 67a83b2`，I-008 关闭。

## D-019 · 2026-12-22 · 进程管理器：单例托管状态 + 轮询监控 + 管道读取线程

- **结构**：`MihomoProcessManager`（`Arc<Mutex<Inner>>`）通过 `tauri::Builder::manage` 注册为托管状态，命令通过 `AppHandle`/`State` 访问；`Mutex` 采用 `unwrap_or_else(|p| p.into_inner())`，避免监控线程 panic 导致整体不可用。
- **启动顺序**：核心校验（`inspect_core` 缓存）→ `write_runtime_config` → `check_ports` → `hidden_command` + 管道 → 500 ms 存活确认。整个 `start` 持锁执行，避免并发启动竞争；端口检查失败或核心未就绪不会改变 `lastExit`。
- **子进程监控**：不把 `Child` 移交给等待线程（否则无法 `kill`），而是由后台 `mihomo-monitor` 线程每 200 ms `try_wait()`（空闲 500 ms）；`get_mihomo_status` 也顺带 `try_wait` 一次降低状态滞后。检测到退出后 join 输出读取线程，确保日志摘要完整。
- **输出采集**：stdout/stderr 各一个读取线程持续排空管道（防止子进程因管道写满阻塞），写入 500 行环形缓冲；`lastExit.recentLogs` 附带最近 8 条。日志脱敏：去 ANSI CSI/OSC 序列与控制字符、精确替换已知 Secret 为 `***`、单行截断 2000 字符；P1-005 再做持久化与更完整的脱敏规则。
- **退出记录**：`lastExit` 包含 `timestampMs` / `exitCode` / `unexpected` / `message` / `recentLogs`；`stop`/应用退出为 `unexpected = false`，监控线程发现或启动确认失败为 `true`。新一次 `start` 成功后清空上一次记录（启动失败保留历史）。
- **清理**：`RunEvent::Exit` 调用 `shutdown()`，并在 `Drop` 中兜底；`exit_code` 在被强制终止时通常为 1（Windows `TerminateProcess` 语义），不据此判断是否异常，而以 `unexpected` 为准。
- **验证**：真实进程测试 5 项全部通过（含 taskkill 外部结束 → 200–500 ms 内状态更新）。

## D-020 · 2026-12-22 · P1-003 停止策略：强制终止（优雅关闭延后）

- **背景**：计划中 stop 为「优雅退出 + 超时强杀」，但 Windows 下 Mihomo 是 `CREATE_NO_WINDOW` 的独立控制台子进程，没有可用的关闭通道：
  - `taskkill` 不加 `/F` 对无窗口控制台进程无效；
  - `GenerateConsoleCtrlEvent` 需先 `AttachConsole`/`FreeConsole` 并临时屏蔽自身 Ctrl 处理，在 GUI 宿主与 `cargo test` 控制台环境下副作用大、易误伤自身进程；
  - Mihomo Controller API 没有 shutdown 端点（P1-004 接入后仍无此能力）。
- **决策**：P1-003 的 `stop_mihomo` 使用 `Child::kill()`（`TerminateProcess`）+ `wait()`，标记为手动停止；当前阶段未启用系统代理/TUN，强杀不会留下系统级残留。若后续需要优雅关闭（例如 P2 系统代理清理前），再单独设计（通用信号辅助进程或控制器扩展），记录为 I-009。
- **接口影响**：`MihomoExitInfo.unexpected` 区分“谁结束的”；被强杀退出码可能为 1，界面应以 `unexpected` 而非退出码判断异常退出。

## D-021 · 2026-12-23 · Controller API 客户端：固定回环基址、Bearer 头鉴权、白名单字段

- **依赖**：恢复 `reqwest 0.12`（`default-features = false`，`json` + `rustls-tls`）；`cargo check` 0 warning；`Cargo.lock` 新增 34 个传递依赖（rustls / ring / hyper-rustls 等）。
- **客户端（`mihomo/controller.rs`）**：
  - 仅由 `controller_port` + Secret 构造，基址固定 `http://127.0.0.1:<port>`，不接受任意主机，避免把 Secret 发往非回环地址；
  - Secret 通过 `Authorization: Bearer` 请求头传递（不拼进 URL / 查询参数）；`no_proxy()` 防止回环请求被系统代理或环境变量代理劫持；不跟随重定向；连接超时 800 ms、总超时 3 s；响应体上限 1 MiB；非 2xx 不读取响应体；
  - `ControllerError` 分类：`Unreachable`（连接失败/超时/读失败）、`Unauthorized(401|403)`、`HttpStatus`、`InvalidResponse`、`ClientBuild`；错误信息不回显响应体，reqwest 错误经 `without_url()` 处理；`ControllerClient` 不实现 `Debug`；
  - `/version` → `ControllerVersion { meta, version }`；`/configs` 仅反序列化白名单字段（`port`、`socks-port`、`mixed-port`、`allow-lan`、`bind-address`、`mode`、`log-level`、`ipv6`）并转为 camelCase 的 `MihomoRuntimeConfig`，核心即使返回额外字段（含敏感字段）也不会被读取或转发。
- **Secret 来源**：`MihomoProcessManager::controller_credentials()`（`pub(crate)`）返回运行期监听地址与启动时实际使用的 Secret；进程未运行/已退出时 Secret 为 `None`。不从配置文件重复读取、不进入任何 IPC 返回值。
- **运行状态编排（`mihomo/runtime.rs`）**：`query_runtime` 产出 `MihomoRuntimeStatus`：
  - 进程未运行 → `ready=false`、`message="Mihomo 核心未运行"`，**不发起 HTTP 请求**；
  - `ready = 进程存活 && /version 成功 && /configs 成功`；`controllerReachable = /version 成功`；`versionMatchesExpected = Controller 版本 == EXPECTED_VERSION`；
  - `/version` 成功但 `/configs` 失败时 `controllerReachable=true`、`ready=false` 并通过 `message` 给出原因；
  - 失败后复查一次进程状态，若核心已退出则以退出信息说明；任何失败都走 `message`，不向 IPC 抛错。
- **命令**：`get_mihomo_runtime_status`（`async fn`，通过 `AppHandle` 取托管状态，已注册 `lib.rs`）；前端接入留待 P1-005，本轮 `src/` 未改动。
- **验证**：`cargo test --lib` 24 passed（新增 5 项，含真实 Mihomo 的 `/version`、`/configs`、运行状态、错误 Secret → 401、停止后回到未运行，以及桩服务对 Bearer 头与错误分类的断言）；运行状态 JSON 与错误文本均断言不含 Secret。

## D-022 · 2026-12-23 · 核心日志：`security::redact` 统一脱敏 + `LogStore` 缓冲/落盘 + 前端轮询集成

- **脱敏位置与规则**：落在 `security/redact.rs`（原 `process.rs` 内的简单脱敏移出），所有核心日志在进入内存缓冲、落盘与 IPC 之前统一经过 `sanitize_log_line(raw, known_secrets)`：
  - 去除 ANSI（CSI / OSC）与控制字符（保留 `\t`），行尾 trim，单行截断 2000 字符；
  - 精确替换已知 Secret（仅长度 ≥ 4，避免误伤）；当前仅 Controller Secret；
  - URL 用户信息 `scheme://user:pass@host` → `scheme://***@host`；
  - 敏感键值（`token/access_token/refresh_token/id_token/auth/authorization/proxy-authorization/key/api_key/secret/client_secret/password/passwd/pwd/pass/sign/signature/credential/session/sessionid/cookie` 等，键名去 `_`/`-` 小写归一化）覆盖 `key=value`、`key: value`、引号包裹、JSON `"key":"value"` 与 URL 查询参数；认证类键保留方案名（`Bearer ***` / `Basic ***`）；独立 `Bearer <token>` 同样脱敏；
  - 采用无依赖的手写扫描器（按字符索引），不引入 `regex`；对正常核心日志（`time=... level=info msg=...` 等）保持原样，有单测保证。
- **日志存储（`mihomo/logs.rs`）**：
  - `LogStore` = `VecDeque<MihomoLogEntry>`（500 条）+ 追加文件句柄；每条含 `seq`（每次核心运行从 1 起）、`timestampMs`（Rust 采集时间）、`stream`（`stdout`/`stderr`）、`message`；
  - 落盘路径 `<app_data>/mihomo/logs/core.log`；写入采用 `File` 直接追加（无用户态缓冲，便于实时查看）；文件超过 2 MiB 时关闭句柄 → 删除旧 `core.log.1` → 重命名为 `core.log.1` → 重新打开 `core.log`；轮转 / 写入失败记录 `logFileError`，轮转失败尽量回退原文件、写入失败停止落盘，均不影响内存缓冲采集；
  - `prepare_for_run` 在每次成功 spawn 核心后调用：清空内存缓冲、重置序号、重新打开文件（历史文件继续追加，不截断）；
  - `lastExit.recentLogs` 由缓冲最近 8 条文本生成，保持 P1-003 契约不变。
- **查询命令**：`get_mihomo_logs(limit?)` → `MihomoLogsReport`；`limit` 省略或 0 → 200，上限 500（等于缓冲容量）；返回 `entries`、`totalBuffered`、`limit`、`logFilePath`、`logFileSizeBytes`、`logFileError`、`capturedAtMs`，不含 Secret。
- **前端集成**：
  - 只通过 `services/tauri.ts` 调用命令；TanStack Query 轮询：`status` 2 s、`runtime` 2.5 s、`logs` 2–3 s（日志页可暂停）；启停 mutation `onSettled` 只失效 `["mihomo","status"|"runtime-status"|"logs"]`，**不失效** `["mihomo","core-info"]`（避免重复计算 61 MB 二进制的 SHA-256）；
  - 仪表盘「核心控制」只在运行中展示 Controller 查询字段，避免停止后的短暂缓存滞后；异常退出（`unexpected=true`）使用危险色与 `异常` 徽标，手动停止使用中性样式；
  - 日志页当前仅展示核心日志（单会话缓冲），关键词过滤为前端对已获取条目的本地过滤；明确标注应用 / 操作日志、级别筛选、清空与导出留给后续阶段（I-011）；
  - 产品文案不再出现「P1 计划」「核心集成中」，侧边栏阶段更新为 P1 · 核心集成。
- **`.gitignore`**：原 `logs` 规则会匹配任意层级的 `logs` 目录，导致 `src/features/logs/` 从未入库；改为 `/logs` 仅忽略仓库根目录。
- **环境备注**：WorkBuddy 会话沙盒内由工具启动的 `lanbridge.exe` 所有子进程以退出码 5 立即退出（含 `cmd /c echo`、`mihomo -v`），因此无法在该上下文验证真实启停；改用桌面会话启动 + WebView2 远程调试（`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`）完成端到端验证，该限制不属于应用代码（I-012）。

## D-023 · 2026-12-23 · SQLite 数据层：rusqlite bundled + 内嵌迁移 + 单连接互斥 + 唯一启用双保险

- **依赖选型**：
  - `rusqlite 0.44`（`features = ["bundled"]`）：内置 SQLite 随应用编译，不依赖用户机器上的 sqlite3.dll；经 rsproxy 拉取，首次 `cargo check` 约 2m29s，后续增量秒级。
  - `uuid 1.30`（`v4`）：配置主键使用 UUID v4 文本。
  - **不引入 `tauri-plugin-sql`**：避免把通用 SQL 执行能力暴露给前端；数据访问只经 Rust 白名单命令（`commands/profiles.rs`）与仓储方法，前端仍只通过 `services/tauri.ts` 调用。
  - 前端顺带 `pnpm remove cn`（未使用的 `cn 0.5.2`，与 shadcn 的 `@/utils/cn` 无关，见 I-004）。
  - 注：rusqlite 0.44 的 `ToSql` trait 已改为 `to_sql(&self, Assign)` 形态；本项目未实现自定义 rusqlite 类型映射，`source_type` 以字符串绑定、读取时转 `ProfileSourceType`，避免绑定到该版本内部 API。
- **数据目录与打开方式**：
  - 数据库文件固定为 `<app_data_dir>/lanbridge.db`（`%APPDATA%\com.lanbridge.desktop\lanbridge.db`），由 `tauri::Builder::setup` 解析 `app_data_dir` 并 `Database::open`，再 `app.manage` 注入。
  - 数据目录解析或打开 / 迁移失败时**中止启动**并给出可读错误，不静默回退临时目录（防止用户配置“消失”）。
  - 连接参数：`PRAGMA foreign_keys = ON`、`journal_mode = WAL`、`busy_timeout = 5s`；进程内以 `Mutex<Connection>` 串行访问（桌面单用户、低并发），锁中毒沿用 `unwrap_or_else(|p| p.into_inner())`。
- **迁移**：
  - `src-tauri/migrations/0001_init.sql` 通过 `include_str!` 内嵌，`MIGRATIONS: &[(version, name, sql)]` 按版本升序追加；已发布脚本不可修改。
  - `migrations::run` 先确保 `schema_migrations` 存在，读取已应用版本；每个未应用版本在独立事务中执行 SQL 并写入版本记录；重复打开幂等。
  - 若数据库中最大版本高于当前应用支持的最大版本，返回 `SchemaTooNew` 拒绝打开（避免旧版本应用读写新结构）。
- **profiles 表与「最多 1 个启用」**：
  - 列：`id`(UUID 文本主键)、`name`（CHECK trim 非空且 ≤120）、`source_type`（`local`/`remote`/`merge` CHECK）、`source_url`（脱敏展示 URL）、`credential_ref`（预留 DPAPI 引用名）、`file_path`（相对 app data）、`enabled`(0/1)、`auto_update_interval`(秒，0=关闭)、`last_updated_at`、`last_error`、`created_at`、`updated_at`。
  - 启用：`set_profile_enabled(true)` 在单个事务内先 `UPDATE ... SET enabled = 0 WHERE enabled = 1 AND id <> ?` 再启用目标；停用直接置 0；目标不存在则回滚并报 `NotFound`。
  - 兜底：部分唯一索引 `idx_profiles_single_enabled ON profiles(enabled) WHERE enabled = 1`；即使绕过仓储直接 SQL 也无法出现两个启用行（有单测）。
  - 列表排序 `ORDER BY created_at ASC, rowid ASC`（同一毫秒内保持插入顺序）。
  - `delete_profile` 只删元数据并返回 `file_path`，磁盘文件清理留给 P2-002（避免 P2-001 越界操作）；本任务没有写入 / 导入命令。
- **IPC 摘要与错误**：
  - `ProfileSummary`（camelCase）：`id/name/sourceType/sourceUrl/filePath/enabled/autoUpdateInterval/lastUpdatedAt/lastError/createdAt/updatedAt/hasCredential`；**不包含 `credential_ref` 实体值**，`ProfileRecord` 不直接序列化给前端；`hasCredential` 仅表示引用是否存在且非空白。
  - `DeletedProfile { id, filePath }` 作为 `delete_profile` 返回值。
  - `AppError::Database(String)` 统一前缀「数据错误：」；约束冲突映射为「数据约束冲突：…」（SQLite 约束错误文本只含表 / 列 / 约束名，不含绑定参数）；名称校验给出「配置名称不能为空」「配置名称不能超过 120 个字符」；全部 SQL 参数化。
  - 前端可读错误示例：`数据错误：未找到配置：<id>`。
- **`core/time.rs`**：统一 `now_ms()`，`mihomo/{logs,process,runtime}.rs` 与数据库共用，移除三处重复实现。
- **预留未调用项**：`NewProfile`、`NewProfile::new`、`insert_profile`、`update_profile_source_state`、`update_profile_file_path`、`ProfileSourceType::as_str` 在 P2-001 非测试构建中暂无调用方，暂以 `#[allow(dead_code)]` 标注并注明 P2-002 使用；P2-002 接入后应移除标注。
- **验证**：`cargo test --lib` 53 passed；`pnpm typecheck` / `pnpm build` 通过；桌面会话启动后真实 DB 文件、WAL、表、索引、迁移记录与重启幂等均已实测（CDP 实测 4 个命令与错误文本）。

## D-024 · 2026-12-23 · P2-002 配置导入、三层合并、真实校验与凭据保护

- **YAML 库选型**：`serde_yaml_ng 0.10.0`（`serde_yaml` 停更后的维护分支；`Mapping` 为有序映射，保留顶层键顺序；解析错误通过 `location()` 提供行列）。注意其 `to_string` 对普通字符串不再加引号，`mihomo/config.rs` 的 `secret: <value>` 测试断言同步调整；YAML 内容按字符串原样保存，不做回写。
- **三层合并（`profiles/compose.rs`）**：
  - 优先级（高 → 低）：应用托管运行参数 → `custom/override.yaml` → 启用配置 `source.yaml`。
  - 托管键集合 `MANAGED_KEYS`：`port`、`socks-port`、`mixed-port`、`allow-lan`、`bind-address`、`external-controller`（及 `external-controller*` 前缀）、`secret`、`mode`、`log-level`、`profile`；始终由应用值写入，订阅 / override 中的同名键被忽略。`ipv6` 仅在合并层无显式值时才写入托管默认值（避免覆盖合法显式配置）。
  - 订阅与 override 中 `tun` / `listeners` 一律剥离（P3 前不允许经订阅启用入站 / TUN）。
  - 非托管顶层键：override 覆盖同名键（大小写不敏感匹配），未提及的保留；`rules` 单独合并为 override 规则在前 + 订阅规则在后（用户规则优先）；`profile.store-selected: true` 固定写入；输出带中文说明头注释。
  - 无启用配置或源为空时回退最小托管配置，兼容 P1 测试；`mihomo/config.rs::render_config` 与 `ensure_runtime_config` 复用同一合并器，`process.rs` / `prepare_mihomo_config` 启动前不再覆盖已有合法合并配置。
  - 结构校验 `validate_structure` 在导入时执行（顶层映射、`rules` 字符串列表、`proxies` / `proxy-groups` 项非空 `name`、已知段类型等）；语义合法性交给真实 `mihomo -t`。
- **校验与替换**：候选写入 `mihomo/config.yaml.candidate` → `mihomo -t -d <working_dir> -f <candidate>`（隐藏窗口、并发读取输出、25 ms 轮询、`VALIDATE_TIMEOUT = 40s`）→ 失败删除候选并保留旧 `config.yaml`，汇总 error 关键行（≤5 行、每行 ≤300 字符、统一脱敏）；成功后备份当前 `config.yaml` 到 `mihomo/backups/config-<ms>.yaml`（保留最新 5 份）→ 原子 rename。恢复备份走同一校验流程，先备份当前配置再替换；内容相同则跳过替换。
- **超时取 40s 的原因**：Mihomo 在配置含 `GEOIP` / `GEOSITE` 等规则且本地缺少 geodata 时，`-t` 阶段会尝试联网下载 geodata，单次连接超时约 20 s；20 s 上限会得到笼统的「校验超时」且存在竞态，40 s 可返回 Mihomo 的真实错误行（如 `rules[...] error: can't download MMDB`）。离线环境该配置仍会校验失败，这是 Mihomo 自身行为（I-015 / I-006）。
- **凭据保护**：`security/credentials.rs` 使用 Windows DPAPI 当前用户范围 + `CRYPTPROTECT_UI_FORBIDDEN`；明文上限 8 KiB、密文文件上限 64 KiB；引用名 `sub-<uuid.simple()>` 仅允许 `[A-Za-z0-9_-]{1,64}`；密文 `secrets/<ref>.bin` 通过 `.tmp` 原子写；错误不含明文。完整订阅 URL 只存在于内存与密文文件中，`source_url` 仅存 `sanitize_url` 结果；`credential_ref` 不进入 IPC / 日志。
- **URL 脱敏**：`sanitize_url` 保留 scheme/host/path，authority 中 `userinfo@` 替换为 `***@`，敏感查询参数（复用 `SENSITIVE_KEYS`）值替换为 `***`，含敏感键值的 fragment 整体替换；非 URL 或解析失败文本截断兜底。
- **远程下载**：`reqwest 0.12` 开启 `system-proxy`（仍保留 rustls 证书校验）；仅 http/https，URL ≤2048 字符，响应 ≤5 MiB（Content-Length 预检 + 流式累计），重定向 ≤5，连接 10s / 总 40s，UA `LanBridge/<version>`；非 2xx 返回状态码错误；空响应体、非法 UTF-8、超限均分类报错；错误构造经 `without_url()` + 脱敏，测试断言错误不含 URL / token；下载成功先做结构校验再入库，失败清理目录 / 凭据 / 记录。
- **刷新与自动更新**：
  - 单飞：`OnceLock<Mutex<HashSet<String>>>` + RAII `FlightGuard`，同一配置并发刷新直接返回「该配置正在更新中」。
  - 刷新成功更新 `source.yaml`；启用配置还需重新合成 + `mihomo -t` + 替换 `config.yaml`（先写源再安装，安装失败回滚源文件）；任一步失败保留旧源与旧配置，`last_error` 记录脱敏摘要（`sanitize_log_line`，≤500 字符），`last_updated_at` 保持旧值；成功后清空 `last_error` 并写 `last_updated_at`。
  - 到期判定 `is_auto_update_due`：仅 `source_type = remote`、`enabled` 且 `auto_update_interval > 0`；以 `max(updated_at, last_updated_at)` 为上次尝试时间，失败后从 `updated_at` 重算重试窗口；间隔校验 0 或 60 s–30 天。
  - 后台循环 `auto_update_loop` 每 60 s 检查（tokio interval 首次 tick 立即完成，先消费一次避免启动即触发）；`auto_update_tick` 为同步测试入口；核心运行状态只影响结果语义（核心运行中不自动重启核心，仅更新文件，由界面提示重启）。
  - 删除启用配置时先回退最小托管配置再删记录并清理 `profiles/<id>` 与 `secrets/<ref>.bin`。
- **启动对账**：`lib.rs` 打开数据库后调用 `reconcile_startup_config`，存在启用配置时尽力重新合成 `config.yaml`（失败不阻断启动，沿用旧文件）。
- **前端**：TanStack Query 键 `["profiles","list"]`（5 s，感知后台自动更新与 `lastError`）与 `["profiles","backups"]`（15 s）；所有写操作 `onSettled` 同时刷新两类查询（含失败：可能已部分生效）；`useProfileMutation` 错误类型定为 `Error` 以便 JSX 渲染。`restartRequired` 仅在页面顶部 warning 横幅提示到仪表盘停止并重启核心，不自动重启；备份恢复与删除均需二次确认；`ErrorBanner` 使用 `role="alert"`。
- **未做**：`override.yaml` 编辑 UI 属 P3；配置 diff、多配置并行、剪贴板导入暂不做。

## D-025 · 2026-12-23 · P2-003 代理运行时：真实 Mihomo 行为实测、白名单读取、延迟测试与 Selector 切换

- **真实 Mihomo v1.19.35 实测结论（以真实核心为准，不按记忆硬编码）**：
  - `GET /proxies`：`{ proxies: { <name>: { name, type, now?, all?, history?: [{ time, delay }], alive?, udp? } } }`；组类型 `Selector` / `URLTest` / `Fallback` / `LoadBalance` / `Relay`，节点类型 `Http` / `Socks5` / `Direct` / `Reject` 等；内置项 `GLOBAL`（Selector）、`COMPATIBLE`、`DIRECT`、`REJECT`、`REJECT-DROP`、`PASS`、`PASS-RULE`；节点历史 `delay: 0` 表示失败。
  - `GET /proxies/{name}/delay?timeout=<ms>&url=<encoded>`：成功 `200 {"delay": N}`（整数毫秒）；**普通节点、Selector 组、URLTest 组均返回同一结构**（组内测速取最优）；超时 `504 {"message":"Timeout"}`（约 `timeout + 150 ms` 后返回）；节点连接被拒绝 / 不可达 `503 {"message":"An error occurred in the delay test"}`；未知节点 `404 {"message":"Resource not found"}`；缺失 / 非法 url `503`；非整数或缺失 timeout `400 {"message":"Body invalid"}`；无 / 错 Authorization `401`；目标返回 200 而非 204 仍成功；允许 `127.0.0.1` 等回环 URL。未使用 `/group/{name}/delay`（返回成员→毫秒映射，界面需求不需要）。
  - `PUT /proxies/{name}`：请求体 `{"name":"<target>"}`，**必须带 `Content-Type: application/json` 且 UTF-8 编码**（curl 默认无头 / Latin-1 编码中文时返回 `400 proxy not exist`）；成功 `204` 空体；目标不可选 / 非 Selector 组 `400 {"message":"Selector update error: proxy not exist"}`；对节点 PUT `400 {"message":"Must be a Selector"}`；未知组 `404`；非 JSON `400`；无 / 错鉴权 `401`。`reqwest` 的 `.json()` 满足该要求。
  - 持久化：`profile.store-selected: true` 时核心在工作目录写入 `cache.db`，重启核心后 `now` 保持。应用不写 SQLite 保存选择。
- **探测注意点（I-016）**：若启动核心的父进程环境带有 `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` 等代理变量，Mihomo 延迟测试请求会被环境代理劫持导致全部 `503`；清除变量后正常。正常从桌面启动应用不带这些变量；Agent 探测 / 端到端脚本应清除代理环境后再启动核心。
- **Controller 扩展（`mihomo/controller.rs`）**：
  - `ControllerClient` 增加 `#[derive(Clone)]` 以支持批量并发任务。
  - `proxy_url(&[segments])` 通过 `reqwest::Url::parse(base)` + `path_segments_mut().pop_if_empty().push(segment)` 生成路径，自动 percent-encode 中文 / 空格 / `/`，禁止字符串拼接。
  - `get_proxies` 只反序列化白名单字段（`name/type/now/all/history/alive/udp`），映射为 `ProxyEntry` 并按名称 `BTreeMap` 排序；`history` 只取最后一项 `delay`。
  - `get_delay`：GET `/proxies/{name}/delay?timeout=&url=`，`query_pairs_mut().append_pair` 编码；`reqwest` 总超时 `timeoutMs + 3000 ms`；2xx 要求 `delay > 0` 否则 `InvalidResponse`；非 2xx 按状态码映射 `400 DelayRejected` / `401|403 Unauthorized` / `404 ProxyNotFound` / `503 DelayFailed` / `504 DelayTimeout`，其余 `HttpStatus`；**不读取非 2xx 响应体**，避免原始响应泄露。
  - `update_selector`：PUT `/proxies/{group}` + `.json({"name": target})`；2xx 成功；400 `SwitchRejected`、401|403 `Unauthorized`、404 `ProxyNotFound(group)`、其余 `HttpStatus`。
- **视图与白名单（`mihomo/proxies.rs`）**：
  - 静态端点仅用 `serde_yaml_ng` 读取运行配置 `proxies` 的 `name/server/port`（`#[serde(default)]` 容忍缺失），其它键（password / uuid / sni / ws-opts 等）一律不声明、不解析；`proxy-providers` 节点无静态端点 → `server/port = null`，界面标注来源限制而不伪造。
  - 过滤内置项：组排除 `GLOBAL`；节点排除内置名（`DIRECT`/`REJECT`/`REJECT-DROP`/`PASS`/`PASS-RULE`/`COMPATIBLE`）与内置类型（Direct/Reject/RejectDrop/Pass/PassRule/Compatible）；组判定 `is_group_type(kind) || !all.is_empty()`；`selectable` 仅 `Selector`（大小写不敏感）。
  - `delayMs` 仅取 `history` 最后一项且 `> 0`；否则 `null`（界面显示「未测试」或不可用，不显示 0 ms）。
  - `query_proxies` 同时读取 `/proxies` 与 `/configs` 获取 `mode`；进程未运行 → 不发任何请求，直接 `unavailable_view`；运行中但无 Secret / 端口非回环 / Controller 请求失败 → 复查进程状态后返回 `running` + `ready=false` + 脱敏 `message`，组与节点均为空。
  - `resolve_client` 复用 `parse_loopback_port`（改 `pub(crate)`），保证基址固定回环、仅 Rust 内部持有 Secret。
  - 测速参数：`url` 仅 http/https、≤2048 字符、无空白/控制字符、主机非空、禁止内嵌 userinfo，默认 `http://www.gstatic.com/generate_204`；`timeoutMs` 1000–10000 默认 5000。非法参数在 Rust 侧返回 `AppError::Proxy`，前端 `getErrorMessage` 展示。
  - 批量测速：`BATCH_CONCURRENCY = 4`（`tokio::sync::Semaphore`）+ `JoinSet`，结果按输入索引落位；`MAX_BATCH_TEST_NAMES = 200`；单项测速失败只体现在该项 `ok=false/error`，任务异常兜底为可读错误。
  - `select_proxy`：校验组存在 → 必须 Selector（否则「不支持手动切换」）→ 目标必须在 `all` 中（否则「不在…可选列表中」）→ 若 `now` 已等于目标则跳过 PUT → 重新 `query_proxies` 并确认 `now == target` 后返回最新视图；核心拒绝 / 确认不一致返回可读错误。
- **错误模型**：`AppError::Proxy(String)` 统一前缀「代理错误：」；`ControllerError` 文案不含 Secret、节点凭据或原始响应体；`ProxyDelayResult.error` 来自已分类的 `ControllerError` 文本。
- **前端**：`PROXIES_VIEW_KEY = ["proxies","view"]`，`useMihomoProxies` 3 s 轮询、`staleTime: 0`、`retry: false`；测速 mutation `onSettled` 刷新视图；切换 mutation `onSuccess` 直接写入返回视图、`onSettled` 刷新视图 + 运行状态；页面本地 `testResults` / `testingNames` 仅在 `ready` 时有效，未就绪清空；延迟显示优先级：测速中 > 当前会话测速结果 > 核心视图延迟 / 不可用 > 未测试；语义分档 `<200 success` / `<500 warning` / 其余 `danger`；按延迟排序把未测 / 失败排后（中文名称次序兜底）。
- **验证**：见任务卡与 `completed.md` P2-003；`cargo test --lib` 106 passed，桌面端到端 38/38。
- **未做**：自定义默认测速 URL / 并发数设置项（后续阶段）；延迟历史曲线；节点自定义排序。

## D-026 · 2026-12-23 · P2-004 系统代理：windows-sys 适配器、存在性快照、冲突不覆盖与 PAC 临时清空

- **依赖与适配器**：复用既有 `windows-sys 0.101.0`（P2-002 引入 DPAPI），新增 `Win32_System_Registry`、`Win32_Networking_WinInet` feature；不引入 `winreg` 等额外 crate。`WindowsRegistryBackend` 直接调用 `RegOpenKeyExW` / `RegQueryValueExW` / `RegCreateKeyExW` / `RegSetValueExW` / `RegDeleteValueW`（`RegKey` RAII Drop 关闭），写后调用两次 `InternetSetOptionW(NULL, INTERNET_OPTION_SETTINGS_CHANGED / INTERNET_OPTION_REFRESH)` 使设置生效；关闭通知失败仅忽略（不因通知失败回滚已完成写入）。`reg.exe` 被本机安全策略拦截，探测/测试辅助一律使用系统自带脚本宿主或 Rust 注册表 API。
- **状态机与后端解耦**：`SystemProxyManager` 持有 `Box<dyn ProxySettingsBackend>` + 状态文件路径 + `platform_supported`；逻辑测试全部使用 `FakeBackend`（内存 `BTreeMap`，可控写失败），**不触碰真实 Internet Settings**；真实适配器只在 `#[cfg(test)]` 下用临时键 `HKCU\Software\LanBridge\TestProxySettings` 做读写/删除/类型拒绝验证并清理，测试结束删除临时键。非 Windows 编译 `UnsupportedBackend`，`new()` 按平台 cfg 选择。
- **状态文件**：`<app_data>/system_proxy_state.json`，`version: 1`，`serde(rename_all = "camelCase")`、临时文件 + rename 原子写。`backup` 每个键记录 `{ exists, value? }`（`value` 仅在存在时序列化），从而精确区分「原本不存在」与「空串」；`applied` 记录 `{ proxyServer, proxyOverride, disabledAutoConfig, proxyEnable: 1 }`；`appliedAtMs` 为最近一次写入 applied 的时间，`snapshotAtMs` 为原始快照采集时间（任务卡返回字段 `snapshotAtMs` 取此值）。状态文件 `is_valid()` 校验版本、备份一致性、`proxyEnable == 1`、`proxyOverride == PROXY_OVERRIDE_VALUE`、`proxyServer` 非空、`disabledAutoConfig == backup.pac_existed()`；不合法视为损坏（禁止启用 / 关闭，仅允许放弃接管）。
- **状态判定**：`applied_active = matches_applied(current, applied)`（`ProxyEnable==1`、`ProxyServer==applied.proxyServer`、`ProxyOverride` 常量、`AutoConfigURL` 不存在）；`backup_current = matches_backup(current, backup)`（逐键按存在性与原值匹配）；`conflict = !applied_active && !backup_current`（仅在存在受管状态时）。`canEnable = supported && core.ready && !conflict && !applied_active`（未受管时 `supported && core.ready`）；`canDisable = supported && !conflict`（仅受管状态）。`SystemProxyStatus` 追加 `appliedActive` 与 `disabledAutoConfig` 供前端区分「本应用已开启 / 外部开启 / PAC 接管中」；`currentProxyServer` 脱敏后返回（按 `;` 分段，`@` 前若为 `scheme=` 形式保留协议前缀 `http=***@host`，否则 `***@host`；控制字符转空格；总长 ≤256 字符含省略号）；`AutoConfigURL` 原文永不出现在状态 / 错误 / 日志（可能含凭据）。
- **启用 / 关闭 / 冲突策略**：启用前校验平台、核心运行、Controller 就绪、回环地址格式（`127.0.0.1:<1-65535>`）；首次接管先原子写状态文件再写注册表；重复启用且 applied 完全一致直接幂等返回（不重写、不改时间戳）；目标地址变化时更新 applied 与 `appliedAtMs`、保留原始快照；若外部已把注册表恢复为备份原值则复用快照重新接管；外部修改时拒绝覆盖并返回含「其他程序」的可读错误。关闭仅在 `applied_active` 时按快照精确恢复并删状态文件；`backup_current` 时只删状态文件；外部修改时不写注册表、返回 `conflict=true` 状态（命令不报错，由 UI 展示冲突）；状态文件损坏时关闭返回错误并引导放弃接管。`forget` 仅删状态文件。写注册表失败回滚：写失败后尝试恢复原始值，回滚成功删状态文件并在错误中提示失败原因，回滚失败保留状态文件与快照并在错误中说明可重试或重启恢复。
- **PAC 策略**：接管时仅在快照中 `autoConfigUrl.exists == true` 才删除 `AutoConfigURL` 并置 `disabledAutoConfig=true`；关闭 / 停止 / 退出按快照写回（原本不存在则保持删除）；状态消息提示「原始 PAC 在接管期间已临时清空，关闭 / 停止核心 / 退出时恢复」。不生成 PAC、不解析 PAC 内容。
- **生命周期集成点**：不在 `MihomoProcessManager` 内反向依赖系统代理模块，改由命令层与 `lib.rs` 编排：`stop_mihomo` 在 `manager.stop()` 前调用 `restore_before_core_stop()`，`RunEvent::Exit` 在 `shutdown()` 前调用 `restore_on_exit()`（两者都只在注册表仍等于 applied 时恢复，外部修改不覆盖且保留状态文件，日志通过 `eprintln!("[lanbridge] …")` 记录结论，不阻断停止 / 退出）；`setup` 在数据库与配置对账后构建 `SystemProxyManager` 执行 `startup_recovery()`（匹配 applied → 恢复并清状态；已修改 / 损坏 → 仅清状态不写注册表；无文件 → 不动作）并 `app.manage`。这使强制终止核心前也一定先恢复，不依赖 I-009 的优雅关闭。
- **命令层端口来源**：`enable_system_proxy` 通过 `core_availability` 调用 `runtime::query_runtime`（与状态 / 运行时查询同源）取 `running/ready` 与 `config.mixed_port`，取不到或为 0 时回退 `MihomoPorts::default().mixed`（7893）；`status` 命令同样由该结果填充 `coreRunning/coreReady`，保证按钮可用性与真实核心状态一致。
- **前端**：状态查询键 `["system","proxy","status"]`，2.5s 轮询（`retry:false`、`staleTime:0`、`refetchOnWindowFocus:false`）；enable / disable / forget mutation `onSuccess` 直接写入返回状态、`onSettled` invalidate 系统代理状态 + `["mihomo","status"]` + `["mihomo","runtime-status"]`；`use-mihomo-control` 启停核心后也 invalidate 系统代理状态。按钮禁用条件直接用后端 `canEnable` / `canDisable`，并在 UI 由 `systemProxyEnableHint` / `systemProxyDisableHint` 给出原因（核心未运行 / 未就绪 / 已开启 / 冲突 / 未接管）；冲突时设置页提供「放弃接管」「重试」，仪表盘卡片仅提示并链接到设置页，不提供覆盖按钮。
- **测试与实测经验**：
  - 本机真实系统代理由常驻 Clash Verge 占用（`127.0.0.1:7897`）；端到端前用只读脚本记录 `original-proxy.json`，测试注入 PAC 等操作后逐项恢复并最终核对原值完全一致。强杀应用后 sidecar `mihomo-x86_64-pc-windows-msvc.exe` 不会随父进程退出（需手工清理才能再次启动核心），登记 I-017。
  - 本机 D 盘测试期间近满（约 12 MB，收尾复核约 5.58 GB），默认 target 链接报 `LNK1318`；改用 `--target-dir "C:/lanbridge-target"` 完成构建与全部测试（登记 I-018）。
  - 全量 `cargo test --lib` 前清除 `HTTP_PROXY` / `HTTPS_PROXY` 等环境变量（订阅下载测试使用 reqwest system-proxy，见 I-016）；既有回环桩测试在全量运行中偶发 `error sending request`（单独运行通过，最终全量 118 passed），登记 I-019，不计入 P2-004 回归。

## D-027 · 2026-12-23 · 工作区由 D:\project\loom_pc 迁移至 E:\project\loom_pc

- **背景**：D 盘 73.26 GB 仅剩 5.58 GB（旧 `src-tauri/target` 约 2.6 GB、项目整体 2.9 GB）；E 盘 476.92 GB 剩余 356.62 GB。经用户指示迁移整个项目根目录至 `E:\project` 下继续开发。
- **迁移方式**：保留目录名 `loom_pc` → `E:\project\loom_pc`；robocopy 复制源码、`.git`、`.agent`、`src-tauri/binaries`（sidecar 58 MB）等，**排除 `node_modules` 与 `src-tauri/target`**（含 Windows junction / 旧构建缓存，路径变化后应重建）；`D:\project\loom` 与 `loom_ios` 未动。逐目录文件数核对一致（`.git` 226、`src` 55、`src-tauri` 68、`.agent` 16、`scripts` 1），Git 历史与远端不变；旧 D 目录改名 `.moving_old` 验证后删除。
- **重建验证**：`E:\.pnpm-store\v10` 已有 pnpm store；清除 `HTTP_PROXY` 等环境变量后 `pnpm install --frozen-lockfile --prefer-offline` 29s 完成（此前带本地代理环境时最后一个包下载卡住 7 分钟）；`pnpm typecheck`、`pnpm build` 通过。`cargo test --lib` 使用 E 盘默认 target 重新编译通过（0 warning，116/118 passed，两个失败为既有本地回环桩偶发，单独重跑通过，见 I-019）；旧 `C:/lanbridge-target` 已删除。
- **文档**：5 个历史任务卡的验证命令 `cd /d/project/loom_pc` 更新为 `cd /e/project/loom_pc`；`current-task`、`project`、`issues` 与本决策更新路径 / target / 回收站约定。
- **回收站**：删除旧项目副本与历史缓存后进入 Windows 回收站（未即时释放 D 盘空间）：`D:\$RECYCLE.BIN` 约 21.19 GB（12,477 项）、`C:\$Recycle.Bin` 约 6.88 GB（6,845 项），均为本机本用户回收站；**清空需用户明确确认**，清空后 D 盘预计可用约 27 GB。
- **环境注意**：WorkBuddy 会话 / IDE 需重新打开 `E:\project\loom_pc` 作为工作区；旧 `D:\project\loom_pc` 已不存在。pnpm / cargo 的网络请求同样受 `HTTP_PROXY` 环境变量影响。

## D-028 · 2026-12-24 · P2 验收：ProxyOverride 匹配改为绕过项集合包含判定

- **背景**：P2 整体验收（桌面端真实系统代理）发现：启用系统代理并触发 WinINet 刷新后，本机安全控件（代理绕过项 `windows10.microdone.cn` 的来源）会自动向 `HKCU\...\Internet Settings\ProxyOverride` 追加自己的域名，实际值变为 `localhost;127.*;<local>;windows10.microdone.cn`。原 `matches_applied` 要求当前值与 `applied.proxyOverride` 字符串完全相等，导致 `appliedActive=false` → `conflict=true`：设置页误报接管冲突、`disable_system_proxy` 拒绝恢复（且重复启用被拒）。
- **决策**：`matches_applied` 对 `ProxyOverride` 使用 `override_covers_applied(current, applied)`：将当前值与 `applied` 值均按 `;` 拆分、去空项与首尾空白、不区分大小写比较；只要 `applied` 的每个绕过项仍存在于当前值，即视为本应用接管仍生效（额外追加的绕过项不影响系统代理指向本应用端口）。
  - `ProxyEnable`、`ProxyServer`、`AutoConfigURL` 仍要求精确匹配（`ProxyEnable == 1`、`ProxyServer == applied.proxyServer`、`AutoConfigURL` 不存在）。
  - 删除 / 替换本应用写入的绕过项（`applied` 条目缺失）仍判定为外部修改 → `conflict=true`，不覆盖、不恢复。
  - 关闭 / 停止核心 / 退出 / 崩溃恢复仍按原始快照精确恢复（写回原始 `ProxyOverride`，包含原本存在的第三方绕过项；原本不存在的则删除 / 恢复为本应用写入的原始值语义），因此不会丢失安全控件条目。
  - `matches_backup` 保持逐键精确（原始快照匹配），用于判断「外部已恢复原值」或「外部修改」。
- **测试**：`system::proxy::tests` 新增 `applied_override_tolerates_extra_bypass_entries_from_other_software`（追加后仍 appliedActive、重复启用幂等、关闭精确恢复原始值）、`override_missing_applied_entries_is_still_a_conflict`（缺项 → 冲突、关闭不覆盖、启用拒绝）；`cargo test --lib` 122 passed；桌面验收 37/37 通过。登记 I-020（已关闭）。
- **备注**：验收脚本中断言启用后的 `ProxyOverride` 接受 `localhost;127.*;<local>` 或其追加扩展（比较前三段并记录实际值），同时校验状态文件 `applied.proxyOverride` 仍为常量。

## D-029 · 2026-12-24 · P1-006：用 Windows Job Object（KILL_ON_JOB_CLOSE）防止 Sidecar 孤儿进程

- **背景**：I-017——强杀 `lanbridge.exe` 后 sidecar `mihomo-x86_64-pc-windows-msvc.exe` 成为孤儿继续占用 7890/7891/7893/9090，重启应用无法直接再次启动核心。原方案依赖应用主动 `shutdown()`，强杀 / 崩溃时无机会执行。
- **决策**：新增 `src-tauri/src/mihomo/job.rs::ChildJobGuard`：
  - 首次启动核心时 `CreateJobObjectW(null, null)` 创建匿名 Job，并用 `SetInformationJobObject(JobObjectExtendedLimitInformation, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)` 启用「最后一个句柄关闭即终止 Job 内全部进程」。
  - 每次 `spawn()` 后立即 `OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid)` + `AssignProcessToJobObject`（随后关闭临时进程句柄）；加入动作在管道读取线程创建前完成，尽量缩小竞态窗口。`ChildJobGuard` 存于 `MihomoProcessManager::Inner`，随管理器存活且 `Drop` 时 `CloseHandle`。
  - 应用正常退出、被 `taskkill /F` / 任务管理器结束、崩溃等任意方式终止时，内核关闭其持有的 Job 句柄并终止 Job 内核心进程；不依赖 `RunEvent::Exit` 或 `shutdown()` 被调用。
  - 绑定失败（如受限环境 `AssignProcessToJobObject` 失败）仅 `eprintln!` 记录，不阻断核心启动；非 Windows 平台 `ChildJobGuard` 为空操作（首期仅 Windows）。
  - 正常 `stop()` / `shutdown()` 仍保持显式 `child.kill()` + `wait()` 与退出记录，不改为 `TerminateJobObject`（避免作业终止后复用语义不确定，且现有测试依赖退出码 / 日志收集）。
  - 系统代理崩遗恢复仍由下次 `setup.startup_recovery()` 负责（强杀后注册表保留 `7893` 与状态文件，重启应用即恢复为原始快照 `127.0.0.1:7897`）。
- **依赖**：`windows-sys 0.101.0` 新增 `Win32_System_JobObjects`、`Win32_System_Threading` feature，不引入新 crate。
- **验证**：`mihomo::job::tests`（真实 `ping` 子进程：Job 句柄释放即被终止；无效 PID 报错）；`mihomo::process::tests` 无回归；桌面端强杀应用后核心进程自动退出、端口释放，重启应用可直接再次启动核心（14/14 通过）；全量 `cargo test --lib` 122 passed。
- **后续**：若未来核心会派生子进程，Job 会一并管理；如需要更早绑定可考虑 `CREATE_SUSPENDED` + 主线程恢复（当前无必要）。

## D-030 · 2026-12-24 · P3-001 规则：SQLite 为事实源并物化到 override.yaml，用户 MATCH 恒最后且不硬编码默认兜底

- **背景**：P3 首项需要用户可管理的分流规则（CRUD / 启停 / 排序 / 策略 / 导入导出 / 真实校验），同时保持 P2 的三层合并（应用托管参数 > `custom/override.yaml` > `source.yaml`）与 P2-002 的真实 `mihomo -t` 校验、备份替换机制。
- **决策**：
  - 新增 `routing_rules` 表（`0002_routing_rules.sql`）作为规则事实源，`sort_order` 由服务层按当前列表规范化并在单事务内全量替换；部分唯一索引 `WHERE rule_type = 'MATCH'` 保证最多一条 `MATCH`，服务层再做业务校验（仅启用规则参与重复判定，`MATCH` 按策略判定重复）。
  - 变更后先由 `rules/service.rs` 将“启用普通规则 + 用户 `MATCH`（恒最后）”写入 `override.yaml` 的 `rules` 段（保留其它顶层键；无启用规则则移除 `rules` 段 / 文件），再合成候选调用真实 `mihomo -t`，通过后才提交 DB 并备份 / 原子替换 `config.yaml`；任何一步失败回滚 DB 与覆写文件，保留旧运行配置。
  - 合并语义：`compose.rs` 输出顺序 = 用户启用普通规则（`sort_order`）→ 订阅规则 → 用户启用 `MATCH`；存在用户 `MATCH` 时过滤订阅中的 `MATCH`（保证用户显式兜底真实生效）；**不存在用户 `MATCH` 时不注入任何默认策略**（不硬编码 `DIRECT` / `PROXY`，订阅 `MATCH` 原样保留在订阅规则末尾）。未知流量交给 Mihomo 默认行为，界面持续提示未配置兜底。
  - 无启用配置时规则仍可生效：`disable_profile` / `delete_profile_with_files` / `reconcile_startup_config` 合成都保留 `override.yaml` 覆写层；因此无启用配置时规则也可物化并写入运行配置。
  - `no-resolve` 仅允许 `IP-CIDR / IP-CIDR6 / GEOIP`（DB CHECK + 校验层）；`MATCH` 无 payload；策略名必须真实存在于运行配置（代理组 / 节点名）或内置 `DIRECT / REJECT / REJECT-DROP / PASS / COMPATIBLE`，最终仍由 `mihomo -t` 把关。
  - 校验 / 回滚 / 备份全部复用 `profiles/service.rs` 的合成、候选、`mihomo -t` 与备份替换能力（相关函数提升为 `pub(crate)`），`rules_lock` 为进程内单飞互斥；`get_rules_state.restartRequired` 用“当前期望合成结果 vs 现有 `config.yaml`”与 `core_running` 判定，而非仅看时间戳。
  - 导入整批校验（任一非法行整批拒绝并返回行号），重复规则与多余 `MATCH` 计数跳过；导出仅包含已启用规则、按生效顺序并带可再导入的头部注释。
- **理由**：保持 SQLite 单一事实源 + YAML 物化的一致性，复用既有成熟校验 / 备份链路；用户 `MATCH` 恒在订阅规则之后才能真正兜底未知流量；不硬编码默认策略符合“用户显式配置、不伪造状态”的原则。
- **影响 / 备选**：规则变更在核心运行时仅标记 `restartRequired`（不自动重启核心，由用户点击「重启核心」）；规则集（`rule-providers`）与规则命中统计不在本任务。Mihomo `-t` 不校验重复或位置错误的 `MATCH`，由应用层保证；不存在的策略由 `-t` 拒绝（实测 `proxy [X] not found`）。
- **运维 / 测试注意**：TanStack Query 默认在窗口失焦时暂停 `refetchInterval`，端到端中通过外部 IPC 写入规则后需点击「刷新」或等待聚焦轮询才能看到新状态（登记 I-021；应用内 UI 操作自身 `invalidateQueries` 即时刷新）。

## D-031 · 2026-12-24 · P3-002 DNS 与 Fake-IP：共用覆写层 / 互斥锁、强制关闭 fallback-filter.geoip、策略键仅域名模式、监听仅回环

- **背景**：设置页需要可编辑并安全落盘的 DNS 覆写（模式 / 监听 / Nameserver / Fallback / Fake-IP / 策略），与 P3-001 规则共用 `custom/override.yaml` 且不得互相覆盖；同时离线 / 无 geodata 环境下真实 `mihomo -t` 会因默认 `fallback-filter.geoip: true` 或 `geosite:` 策略键触发联网下载（I-015）。
- **决策**：
  - **共用覆写层与进程锁**：DNS 设置写入 `override.yaml` 的 `dns` 段，规则写入 `rules` 段，各自只替换 / 移除自己的顶层键并保留其余顶层键及 `dns` 内非表单管理的未知子键（`hosts`、`respect-rules`、`proxy-server-nameserver`、`fallback-filter` 其它键等）；将 `rules` 本地锁提升为 `profiles::service::override_lock()`（`OnceLock<Mutex<()>>`），规则与 DNS 读改写串行，防止丢键。
  - **校验 + 真实校验双保险**：`dns/validate.rs` 做应用层校验（模式白名单、监听仅 `127.0.0.1:<1-65535>`、服务器列表上限与协议 / IP 语法、`default-nameserver` 仅 IP[:port]、`fake-ip-range` IPv4 CIDR、`fake-ip-filter` 上限、策略键域名模式且拒绝 `geosite:` / `rule-set:`、控制字符 / 空白 / 逗号 / 引号拒绝、可读中文错误）；`commit_dns` 仅在期望合成与现有 `config.yaml` 不同时调用真实 `mihomo -t`（候选文件 `config.yaml.candidate`），通过后才原子写 `override.yaml` 并安装（备份替换 `config.yaml`），校验或写入失败回滚覆写 / 清理候选，旧运行配置不变；无启用配置时仍通过覆写层生效。
  - **强制 `fallback-filter.geoip: false`**：实测 `dns.enable: true` 且 `fallback` 非空时缺省 `geoip: true` 会触发 `geoip.metadb` 下载（离线 10–13 s 后失败）；`dns_value` 恒写 `fallback-filter.geoip: false` 并保留用户其它 `fallback-filter` 键（如 `ipcidr`），`fallback` 仍生效。
  - **监听仅回环**：核心接受 `0.0.0.0:1053` 但本应用出于最小暴露原则仅允许 `127.0.0.1:<port>`；前端说明并由后端强制校验。
  - **关闭覆写语义**：`clear_dns_override` 仅移除 `dns` 段；`override.yaml` 仍有 `rules` 或其它键时保留，否则删除文件；不影响用户规则与订阅配置。
  - **来源视图与重启提示**：`get_dns_state` 返回 `overrideEnabled`、`settings`、`activeProfileName`、`subscriptionDnsPresent`、`coreRunning`、`restartRequired`（核心运行且期望合成 ≠ 现有配置或配置修改晚于启动）；未启用覆写时返回标准默认表单值且前端明确标注「不代表当前生效配置 / 内核默认 DNS / 跟随订阅 DNS / DNS 覆写生效」。前端保存 / 关闭 mutation 的 `onSettled` 刷新状态，核心运行中保存后展示需重启横幅与「重启核心」按钮（不自动重启）。
  - **`system://` 特殊形式**：校验允许无后续地址的 `system://`（与裸 `system` 等价），其余带协议形式要求协议后非空。
- **影响 / 测试注意**：`mihomo -t` 对 `GEOIP` / `geosite:` 的联网下载限制仍属 I-015；表单策略行完全空白时视为未填写跳过；`listen` 修改为合法但核心运行中需重启后新端口监听生效；DNS 诊断（延迟 / 污染 / 出口解析）留 P4。单测 + 端到端覆盖详见任务卡 `P3-002-dns-network.md`。

## D-032 · 2026-12-24 · P3-003 进程分流：独立 process_rules 表、统一双表提交、进程规则最先匹配

- **背景**：P3 需要可管理、可真实生效的进程分流规则（`PROCESS-NAME` / `PROCESS-PATH`），并在规则页提供本机运行进程选择；同时保持既有规则（`routing_rules`）、`override.yaml` 物化、真实 `mihomo -t` 校验与备份替换机制，以及与 DNS 覆写共存。
- **决策**：
  - **独立 `process_rules` 表（迁移 `0003_process_rules.sql`，version 3）**：`rule_type` 仅允许 `PROCESS-NAME` / `PROCESS-PATH`，含 `process_name` / `process_path`（`PROCESS-NAME` 要求名称非空、`PROCESS-PATH` 要求路径非空）、`policy`、`enabled`、`sort_order`、时间戳与 `(sort_order, created_at)` 索引；迁移将既有 `routing_rules` 中进程类型行搬入并删除，两表分别按原 `(sort_order, created_at, id)` 用 `ROW_NUMBER()` 重排，保持相对顺序。普通规则表继续拒绝进程类型，进程服务也拒绝非进程类型；两表合计上限 2000、进程规则上限 200。
  - **统一提交 `rules/service.rs::commit_rule_tables`**：进程与普通规则共用 `RuleTables { routing, process }`、共享 `profiles::service::override_lock()` 与同一事务（`database::replace_rule_tables` 同时全量替换两表）；流程为变更 → 排序规范化（进程规则保持自身顺序重编号；普通规则在前、用户 `MATCH` 恒最后）→ 业务校验（类型、重复、上限）→ 渲染 `override.yaml`（进程规则在前，保留 `dns` 与其它顶层键；无内容则移除对应段 / 文件）→ 合成候选 → **仅当运行配置与现有 `config.yaml` 有差异时**才执行真实 `mihomo -t`（纯停用或无变化编辑不触发，字段本身仍经应用层校验）→ 单事务替换两表 → 原子写覆写 → 安装候选（备份替换 `config.yaml`）；任何失败回滚两表、旧覆写并清理候选。进程服务统一把错误映射为 `AppError::Process`。
  - **生效顺序**：启用的进程规则（`sort_order`）→ 用户启用的普通规则（`sort_order`）→ 订阅规则 → 用户启用的 `MATCH`（存在用户 `MATCH` 时过滤订阅 `MATCH`，不存在不硬编码兜底，沿用 D-030）。`export_routing_rules` 按该顺序导出（`PROCESS-NAME` / `PROCESS-PATH` 可直接重新导入）；`import_routing_rules` 解析后按类型分流写入两表。
  - **校验规则**：`PROCESS-NAME` 仅接受进程名（禁止 `/`、`\`、逗号、控制字符），`process_path` 仅作展示信息；`PROCESS-PATH` 必须为 Windows 反斜杠路径（含 `\` 且不含 `/`），实测 Mihomo 只匹配反斜杠完整路径且大小写不敏感，正斜杠永不命中；`PROCESS-NAME` 带完整路径能通过 `-t` 但永不命中，应用层禁止；策略不得为空 / 含逗号 / 控制字符且 ≤120，最终仍由真实 `-t` 校验策略存在性。`process/validate.rs` 与 `rules/validate.rs` 同步收紧。
  - **本机进程枚举**：`process/enumerate.rs` 使用 `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` + `Process32FirstW/NextW` 取名字 / PID，`OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW` 取完整路径；受保护进程打不开时 `path: None`（前端提示路径不可用并禁用「按完整路径匹配」，仍可按进程名创建）；按 `(小写名称, 小写路径)` 去重后按名称 / 路径排序；枚举失败返回可读错误、不伪造列表；非 Windows 返回空列表占位；`windows-sys` 增加 `Win32_System_Diagnostics_ToolHelp`。
  - **`find-process-mode`**：Mihomo v1.19.35 实测未配置（默认 `strict`）与 `always` 下进程规则即生效，`off` 下不匹配，非法值被 `-t` 拒绝；`get_rules_state` 读取合成运行配置的 `find-process-mode`（缺省 `strict`）返回 `processFindMode`，前端 `off` 时展示告警但不改写用户配置（由用户/订阅决定）。
  - **前端**：`ProcessRulesSection.tsx` 在规则页提供进程分流区块与本机进程选择面板；手动规则类型列表移除进程类型（由该区块统一管理）；本机进程查询仅在面板打开时发起（`staleTime/gcTime: 0`、不轮询），进程 mutation `onSettled` invalidate `["rules"]`；新增 / 编辑 mutation 失败后由 `resetFormMutations()` 重置，避免旧错误在重新打开表单时残留。
- **理由**：进程匹配字段与普通规则差异较大（名称 + 展示路径、路径约束不同），独立表更清晰并可用 CHECK 约束保护；集中到 `commit_rule_tables` 可保证两表一致性与共用的校验 / 备份 / 回滚语义；进程规则优先于域名规则符合「按进程定向分流」的直觉。
- **影响 / 备用方案**：受保护进程路径不可读仅能按名称匹配（不从其他渠道提权读取）；`find-process-mode` 变更界面（本任务只读提示）与进程流量统计留后续；`stop_mihomo` 仍为强制终止（I-009）；`-t` 仅在运行配置变化时执行，因此停用规则时不会暴露策略名错误，这是设计要求，编辑启用规则仍会真实校验。

## D-033 · 2026-12-25 · P3-004 TUN 模式：明确授权的最小权限提权 helper 托管核心、固定 TUN 段 + 真实 `-t` 校验、仅 Up 适配器判据

- **背景**：TUN 需要管理员权限创建 Wintun 适配器 / 写入路由；项目约束「不以管理员权限长期运行 UI」「系统代理 / TUN 变更前记录原始状态，退出或失败时恢复」。同时需与既有规则 / DNS 共用 `custom/override.yaml` 与真实 `mihomo -t` 校验回滚机制，并在异常退出 / 网络恢复时给出可读诊断。
- **决策**：
  - **提权 helper 模式**：UI 进程保持原权限，仅在用户于设置页明确确认后经 `ShellExecuteExW("runas")` 启动独立 `lanbridge.exe --lanbridge-tun-helper <spec>`（`lib.rs::run` 在创建 Tauri 应用前处理该参数）。spec 与状态文件位于 `<app_data>/mihomo/logs/`（`tun-helper-spec.json` / `tun-helper-status.json`，含 `state: starting/running/failed/stopped`、`corePid`、`exitCode`、`message`）。helper 校验工作目录必须为 `%APPDATA%\com.lanbridge.desktop\mihomo`，固定以 `binary::inspect_core()` 校验通过的 Mihomo 以 `-d/-f` 启动，stdout/stderr 追加写入 `logs/core.log`；helper 以 Job Object（`KILL_ON_JOB_CLOSE`）守护核心，并每 150 ms 检查 UI 进程句柄、命名停止事件与核心退出——UI 被强杀或崩溃时 helper 自动终止核心并写 `stopped`。取消 / 拒绝 UAC 映射为 `ElevationError::Cancelled`，提示用户手动授权或取消。
  - **核心进程双后端**：`mihomo/process.rs` 增加 `Backend::Direct | Elevated`、`start_elevated`、`is_elevated_backend()`；`stop` / `shutdown` 对 Elevated 置停止事件并等待 helper 终态（8 s / 3 s）；`start_mihomo` 在运行配置启用 TUN 时自动走提权后端；`status` / `poll_exit` / `logs` 统一读取两种后端（两者日志归入同一 `logs/core.log`）。
  - **固定 TUN 参数**：`tun/validate.rs` 只物化固定段 `enable: true / stack: system / device: LanBridge / auto-route: true / auto-detect-interface: true / dns-hijack: [any:53, tcp://any:53]`，不向前端暴露 `stack` / `mtu` / 设备名修改；读改写仅替换 / 移除 `tun` 段并保留其它顶层键与未知子键，空映射删除 `override.yaml`。实测 Controller `/configs` 返回 `stack: "System"`（大小写规范化），不做 `PATCH /configs`。
  - **启用 / 关闭 / 恢复编排（`tun/service.rs`）**：与规则 / DNS 共用 `profiles::service::override_lock()`。`enable_tun`：前置校验 → 合成 → 真实 `mihomo -t` → 写覆写并安装 → 停旧核心 → `start_elevated` → `wait_tun_ready`（20 s：核心存活 + 最近日志无 `Start TUN listening error` + 适配器 Up + 默认路由指向 TUN）；任一步失败 `rollback_after_failed_start` 恢复旧覆写 / 旧运行配置并尽力重启旧核心（普通直连重试 3 次，旧配置启用 TUN 时提权重启），等待失败附修复指引。`disable_tun`：移除 `tun` 并校验安装 → 停止提权核心 → 原本运行时重启普通核心（回收管理员权限）→ 5 s 内轮询适配器 / 路由消失（超时合并 warning）。`stop_mihomo` 停止前提权核心前由服务层移除 TUN 配置；`RunEvent::Exit` 静默移除 `override.yaml` 的 `tun` 段（不执行 `mihomo -t`，避免阻塞退出），`config.yaml` 中的 TUN 残留由下次启动 `reconcile_startup_config`（在运行配置仍含 TUN 时继续合成）清理；`setup` 的 `recover_on_startup` 清理遗留 `tun` 并生成 `TunNoticeState` 恢复提示（前端可关闭，3 s 轮询不重复弹出）。
  - **非管理员核心不退出只记错误**：`detect_tun_startup_error` 区分 `Access is denied` / 同名适配器冲突 / 通用错误，结合日志与适配器 / 路由双条件判定就绪；`enable_tun` / `disable_tun` / `get_tun_state` 为 async 命令，避免等待期间阻塞 Tauri 主线程与 UI 轮询。
  - **Wintun 适配器判据**：`system::tun::select_tun_adapter` 只匹配 `OperStatus == Up` 的适配器（别名 `LanBridge` 优先、描述 `Meta Tunnel` 次选）。本机历史 Probe 遗留的 `SWD\WINTUN` 非 Present 设备虽仍由 `GetAdaptersAddresses` 返回（`friendly=LanBridgeProbe、up=false`），但 `Get-NetAdapter` / `Get-NetIPInterface` 均不显示，必须忽略，否则误报残留并阻止启用。
  - **安全视图**：`models/tun.rs` 的 `TunState` / `WintunStatus` 仅返回状态、适配器 / 路由探测、权限（`uiElevated` / `coreElevated` / `helperRunning`）、Wintun 驱动检查、固定参数与恢复提示，不含 Secret 与配置原文。
- **理由**：满足最小权限与明确授权要求（UI 不提权、提权范围限定在 helper 托管核心），异常 / 强杀时依靠 helper 内的 Job Object 与 UI 进程句柄监视保证核心与应用同生共死；沿用「真实 `mihomo -t` → 备份替换 → 失败回滚」的一致路径；固定参数降低误配置面。
- **影响 / 备选**：控制器 `PATCH /configs` 可在线改 TUN 但实测不如重启核心可控，不采用；退出阶段不执行 `mihomo -t` 换来快速退出，代价是 `config.yaml` 残留由下次启动清理；本机 UI 已是管理员令牌（`ConsentPromptBehaviorAdmin=0`），普通权限分支与 UAC 取消仅由单测 / 真实 `uiElevated` 判定覆盖（I-022）。
- **运维 / 测试注意**：桌面端 TUN 端到端需清理 `HTTP_PROXY` 等环境变量并在管理员桌面会话验证；测试后核对 `Get-Adapters` 无 `LanBridge`、默认路由恢复、无 helper / 核心残留、系统代理注册表原值 `127.0.0.1:7897` 未变、`%APPDATA%\com.lanbridge.desktop` 测试数据已删除。

## D-034 · 2026-12-25 · 内置 GeoData 修复 I-015；远程下载兼容（UA / gzip / 直连回退）与非 Clash 内容识别

- **背景**：用户反馈真实订阅（`https://s.youyun666.site/link/<token>?clash=1`）「无法导入」。复现确认：订阅可经系统代理 / 直连下载，YAML 结构与 `import_remote_profile` 均成功；真正失败发生在**启用**阶段——该订阅含 5384 条规则（含 `GEOIP,CN,DIRECT` 与 116 条 `PROCESS-NAME`），缺少 `geoip.metadb` 时 Mihomo v1.19.35 在 `mihomo -t` 尝试联网从 GitHub 下载（本机被阻断 / 超时），约 40 s 后应用仅返回笼统的「校验超时」，属 I-015。同时下载链路存在若干健壮性缺口：通用 UA 可能让按 UA 区分格式的机场返回 Base64 节点列表；reqwest 未启用 gzip / deflate 自动解压；HTTP 错误仅展示状态码；系统代理不可用时无直连回退；HTML / 节点链接 / Base64 / JSON 错误页得到难以理解的 YAML 解析错误；本地导入不剥离 BOM / 首尾空行。
- **决策**：
  - **内置 GeoData**：新增 `src-tauri/resources/geodata/{geoip.metadb,geosite.dat}`（MetaCubeX/meta-rules-dat `release` 分支，随二进制编译，约 8.60 MB + 4.40 MB）；`src-tauri/src/geodata.rs` 用 `include_bytes!` 打包，`ensure_installed(working_dir)` 幂等写入（已存在且大小一致跳过；大小不一致视为上次中止留下的不完整文件并原子覆盖修复），在 `profiles/validate.rs::validate_with_mihomo`（每次真实 `mihomo -t` 前）与 `mihomo/process.rs::prepare_core` / `commands/mihomo.rs::prepare_mihomo_config`（启动核心前）调用。校验输出仍出现 geodata 下载失败特征时返回专用 `ValidateError::GeodataUnavailable`（含可操作建议），不再只报 40 s 超时；超时路径同样读取部分输出分类。
  - **远程下载增强（`profiles/remote.rs`）**：`User-Agent` 改为 `LanBridge/<version> (clash.meta; mihomo)` 并声明 `Accept: application/yaml, text/yaml, text/plain, */*`；显式 `Accept-Encoding: gzip, deflate` 后用 `flate2` 手动解压（zlib / 原始 deflate 兼容，解压后同样执行 5 MiB 上限），不支持的编码（如 br）给出明确提示；默认客户端沿用系统 / 环境代理，**仅在连接阶段失败**（`Connect` / `ConnectTimeout`）时用 `.no_proxy()` 直连重试一次，两者均失败给出合并说明；HTTP 状态映射为可读原因（400/401/403/404/408/429/5xx）；URL 校验明确拒绝无主机名（含 `http:///path` 被 `Url::parse` 误解析为主机的情形）且错误消息永不回显 URL / 凭据。新增 `decode_base64_text` 供内容识别复用。
  - **内容格式识别（`profiles/service.rs::validate_import_content`）**：先去除 BOM 与首尾空白；识别 HTML 网页（登录 / 错误页）、明文代理链接列表（`ss://` / `vmess://` / `vless://` / `trojan://` 等）、Base64 编码的节点列表，以及顶层仅含 `error/message/msg/code/detail` 等键的 JSON 错误响应，均返回可操作中文提示（指出可能为服务不可用 / 需切换 Clash 订阅格式 / 地址失效等）且不回显原文；JSON 错误会提取服务端说明（脱敏、压缩空白并截断 160 字符）作为附加信息。
  - **依赖**：`Cargo.toml` 新增 `flate2 = "1"`、`base64 = "0.22"`（离线缓存均已有，`Cargo.lock` 仅新增直接依赖声明）。
- **理由**：geodata 是核心功能（GEOIP / GEOSITE 规则与大量机场订阅标配）的离线前置数据，随应用分发可从根上消除不稳定外网下载与超时；先系统代理后直连回退兼顾「需经现有代理拉取」与「系统代理残留 / 不可用」两种场景；格式识别把 YAML 解析器的底层报错转换为用户可执行的下一步。
- **影响 / 备选**：二进制体积增加约 13 MB（debug 构建 58 MB → 约 71 MB）；工作目录已有同名文件但内容不同且大小恰好一致的极端情况不会覆盖（可手动删除后重启触发重写）；`.github` 外网下载方案因本机不可达且离线不可用不采用。订阅地址路径中的 token 仍按既有 `sanitize_url` 规则展示（仅遮蔽 userinfo / 敏感查询参数 / fragment），界面与 IPC 展示 `source_url` 的路径 token 属既有限制，不在本次变更范围。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **203 passed / 0 failed**（新增 / 扩展：geodata 2、validate 2、remote 15、service 2、BOM 等）；`pnpm typecheck`、`pnpm build` 通过；桌面会话 + CDP + 真实 Mihomo + 真实订阅端到端 **49 / 49 通过**、0 控制台错误（`E:/WorkBuddy/2026-12-22-16-51-19/sub-import-e2e/results.json`）：真实订阅导入 6.5 s、启用（含 `GEOIP,CN,DIRECT`）5.6 s（此前 40 s 超时失败）、立即更新 6.5 s、核心加载 127 节点 / 12 组（含兼容组）/ 5384 规则且 `GeoIP,cn,DIRECT` 在列、核心日志无 geodata 下载记录、配置 / 规则 / 代理 / 日志 / 设置页面状态展示、备份切换（2 份）、错误格式与 HTTP / URL 校验提示、gzip / deflate / UA 兼容、本地 BOM 导入、非法引用配置启用被真实 `-t` 拒绝并保留旧运行配置；测试后系统代理原值未变、测试数据目录已清理并还原用户原有数据。

## D-035 · 2026-12-25 · P3-005 当前用户 Run 开机启动、启动参数与关闭行为（最小化到托盘留给 P3-006）

- **背景**：P3-005 要求当前用户 Run 注册表开机启动、关闭行为 / 最小化到托盘设置与启动参数处理。系统托盘图标、托盘菜单与「关闭到托盘」在 P3-006 才引入；若在 P3-005 直接让关闭按钮隐藏窗口到托盘，托盘不存在时用户将无法从界面恢复窗口，只能杀进程，属于不可接受的中间状态。
- **决策**：
  - **开机启动**：只读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下值 `LanBridge`，数据为 `"<当前 exe 完整路径>" --autostart`（引号支持空格）；不写 `HKLM`、不创建计划任务 / 服务、不需要管理员权限；不使用被本机拦截的 `reg.exe`，全部经 Win32 Registry API。每次查询都读取真实注册表并与当前程序路径比对（大小写不敏感），不一致标记 `stale` 并支持「修复开机启动」；启用写入后回读校验、禁用删除后回读确认；读取失败（含值类型损坏，如 DWORD）时仍尝试覆盖写入修复，写入 / 回读失败返回可读错误且不破坏既有值。后端经 `AutostartBackend` trait 解耦，单元测试使用 `FakeBackend` 与临时键 `HKCU\Software\LanBridge\TestAutostart`，不触碰真实 Run 项。
  - **启动参数**：在 helper 分支之后、创建 Tauri 前解析 `--autostart` / `--minimized`（ASCII 大小写不敏感，忽略未知参数）；`--autostart` 表示由 Run 项拉起并隐式最小化。`setup` 中按需最小化 `main` 窗口（窗口未就绪时每 80 ms 重试，最多 20 次）。开机启动只拉起应用并最小化主窗口，**不自动启动核心、不接管系统代理、不开启 TUN**，避免未经本次会话明确授权的网络接管；安全约束（不以管理员常驻、系统网络变更可恢复）不被绕过。
  - **关闭行为**：持久化到 SQLite `app_settings` key `basic_settings`，JSON `{ "closeBehavior": "exit" | "minimize" }`（`deny_unknown_fields`，非法 / 未知值回退默认 `exit`）；`save_basic_settings` 先写 DB 成功后更新进程内 `BasicSettingsManager`；`on_window_event` 对主窗口 `CloseRequested`：`minimize` → `prevent_close()` + `window.minimize()`（最小化到任务栏，保持应用 / 核心 / 系统代理 / TUN 运行，可恢复），`exit` → 放行并沿用既有 `RunEvent::Exit` 清理（恢复系统代理、清理 TUN 覆写、`shutdown()` 核心）。
  - **最小化到托盘不提前实现**：`BasicSettingsState.trayAvailable` 当前恒 `false`，界面明确说明「最小化主窗口保留在任务栏；最小化到系统托盘将在 P3-006 接入后开放」，不提供无效托盘开关。P3-006 将扩展 `CloseBehavior`（如 `minimize_to_tray`）并在 `on_window_event` 中改为隐藏窗口 + 托盘图标恢复，同时需要显式退出标志避免托盘退出被关闭拦截。
- **理由**：Run 项是 Windows 当前用户自启的标准、最小权限方式；`"exe" --autostart` 由应用自身解析参数，行为可测试且不依赖外部快捷键 / 启动文件夹；把「能立刻验证且不困住用户」的关闭行为先落地，把托盘留给 P3-006，保持一项任务一个完整可用的交付。
- **影响 / 备选**：未检测任务管理器「启动应用」禁用状态（`StartupApproved\Run`，登记 I-023）；`minimize` 行为与系统关机 / 托盘退出通道需在 P3-006 一并处理（I-024）；调试构建与安装版路径不同，应用移动 / 升级后旧 Run 值会显示「需修复」，需用户点修复（或将来安装器更新）。未采用计划任务 / 服务方式（超出当前用户权限范围与需求）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **222 passed**（新增 19 项）；`pnpm typecheck` / `pnpm build` 通过；桌面端 + CDP + 真实注册表 + 真实核心端到端 **19 / 19 通过**、0 控制台错误（`E:/WorkBuddy/2026-12-22-16-51-19/p3-005-e2e/results.json`、截图 01–05）：Run 值写入 / 删除 / stale 修复 / DWORD 损坏修复、最小化关闭保持核心与窗口 `IsIconic`、恢复窗口、强杀重启持久化、退出行为关闭清理、`--autostart` / `--minimized` 最小化启动且不自动启动核心；测试后 Run 键原无值已还原、系统代理原值未变、用户 AppData 原样恢复。

## D-036 · 2026-12-25 · P3-006 系统托盘：Tauri 原生托盘与菜单、复用既有命令、关闭行为 `minimize_to_tray` 与显式退出、关机沿用 tao 语义

- **背景**：P3-005 已落地关闭行为 `exit` / `minimize` 与开机启动，但最小化到托盘、核心 / 系统代理的托盘快捷控制与「退出且不被关闭拦截」的通道缺失（I-024）；系统关机 / 注销时的处理语义需评估并验证。托盘能力必须继续遵守「不以管理员权限常驻、系统代理 / TUN 变更可恢复、业务不变量不绕过」。
- **决策**：
  - **Tauri 原生托盘（仅 Windows）**：`tauri` 启用 `tray-icon` + `image-png` features（`tray-icon 0.27.0` / `muda 0.22.3`），不引第三方托盘插件、不新增 npm 依赖 / capabilities 权限；`system/tray.rs::init` 用 `TrayIconBuilder::with_id("main")` + 编译期嵌入 `icons/32x32.png` 创建托盘，图标创建失败仅 `eprintln!` 并置 `available=false`，不阻断应用启动；非 Windows 返回不支持。左键 `TrayIconEvent::Click { Left, Up }` 仅显示 / 恢复主窗口（`show_menu_on_left_click(false)`），右键弹原生菜单（`show_menu_on_right_click(true)`）。
  - **菜单范围（用户确认 4 点）**：固定 id 的菜单项按顺序为 `tray.show`（显示主窗口）、`tray.core.status`（只读禁用：核心：已停止 / 运行中（启动中）/ 运行中（就绪））、`tray.core.toggle`（启动核心 / 停止核心）、`tray.proxy.status`（只读禁用：未接管 / 已接管 / 存在冲突 / 当前平台不支持）、`tray.proxy.toggle`（启用系统代理 / 关闭系统代理 / 冲突时禁用并提示到设置页 / 不可用）、`tray.error`（只读禁用状态项）、分隔线、`tray.exit`（退出 LanBridge）。不提供放弃接管 / 修复开机启动 / 系统通知等其他入口；冲突或损坏只在托盘提示到设置页处理，不覆盖注册表。
  - **`tray.error` 恒显示**：muda `MenuItem` 无 `set_visible`，错误项作为只读状态项常驻：无错误显示「最近托盘操作：正常」，失败显示单行化并截断（48 字符）的「上次操作失败：…」，完整错误经 `get_tray_state.lastError` 读取；下次托盘操作成功后清除。不弹系统通知、不崩溃。
  - **动作复用既有命令、不复制业务逻辑**：托盘动作在 `tauri::async_runtime::spawn` 中执行并用 `action_in_flight` 防重入；执行时重新读取实时 `SystemProxyStatus` 决定目标：核心运行则 `commands::mihomo::stop_mihomo`（先恢复系统代理 / 清 TUN 配置），否则 `start_mihomo`（启用 TUN 配置时走既有提权 helper 分支）；代理按 `can_disable` → `disable_system_proxy`（仅注册表等于应用写入值才按原始快照恢复），否则 `can_enable` → `enable_system_proxy`，冲突 / 不支持 / 未就绪返回可读错误且不写注册表；失败文案写入 `lastError`，动作完成后立即刷新菜单与 tooltip。
  - **状态同步**：`spawn_sync_loop` 每 1.5 s 调用 `get_system_proxy_status` 构建 `TraySnapshot`，将 `updatedAtMs` 置 0 后与上次内容比较，仅变化时经 `app.run_on_main_thread(apply_snapshot)` 更新 tooltip（`LanBridge · {核心状态} · {系统代理状态}`，截断 120 字符）与菜单项文本 / 启用状态；托盘不可用或已显式退出时退出循环。`get_tray_state` 实时计算快照（只读、无敏感数据）供诊断 / 端到端使用，前端不新增轮询 hook。
  - **关闭行为扩展 `minimize_to_tray`**：`CloseBehavior` 增 `MinimizeToTray`（序列化 `minimize_to_tray`，旧值 `exit` / `minimize` 兼容、未知值回退默认 `exit`）；纯函数 `resolve_close_action(behavior, tray_available, explicit_exit) -> CloseAction::{Exit, Minimize, HideToTray}`：`explicit_exit` 最高优先放行；`Exit` 放行；`Minimize` 最小化到任务栏；`MinimizeToTray && tray_available` 隐藏主窗口（`prevent_close` + `window.hide()`，窗口从任务栏与 Alt-Tab 移除，核心 / 系统代理 / TUN 继续运行）；托盘不可用回退 `Minimize`（不出现无入口的隐藏窗口）并在设置页状态 `message` 提示。`--autostart` / `--minimized` 语义保持最小化到任务栏，不自动隐藏到托盘（用户确认）。
  - **显式退出通道**：托盘「退出 LanBridge」先 `mark_explicit_exit()` → `app.exit(0)`；`on_window_event` 中 `explicit_exit` 使 `CloseRequested` 一律放行，`app.exit(0)` 触发 `RunEvent::Exit` 既有清理（系统代理 `restore_on_exit` → TUN `clear_tun_on_exit` → `MihomoProcessManager::shutdown`）；置位后忽略后续托盘动作。解决 I-024。
  - **系统关机 / 注销（用户确认）**：沿用 tao 0.38 行为（实测源码：不处理 `WM_QUERYENDSESSION`；收到 `WM_ENDSESSION(TRUE)` 直接 `std::process::exit(0)`，不经过 `CloseRequested` 与 `RunEvent::Exit`），不额外 hook WndProc。因此「关闭到托盘」不阻塞系统关机 / 注销，但关机不会执行退出清理，依赖既有启动恢复（`SystemProxyManager::startup_recovery`、`tun::service::recover_on_startup`）与 Job Object（核心随进程终止）。端到端向 `Tauri Window` 与隐藏的 `Tao Thread Event Target` 两个顶层窗口投递 `WM_ENDSESSION(1)` 验证不被关闭拦截、进程退出、核心终止。
- **理由**：托盘与菜单必须在 Rust 侧才能直接复用既有命令与不变量、避免前端绕过；原生托盘避免新增权限与插件；显式退出标志让「关闭到托盘」与「真正退出」互不干扰；托盘不可用回退最小化保证用户始终有入口；关机语义沿用框架既有行为，避免为清理强插 Win32 hook 带来阻塞关机风险。
- **影响 / 备选**：托盘错误项因 muda 限制无法隐藏（恒显示状态文案）；悬停 tooltip 为 1.5 s 同步粒度；`--autostart` 不自动进托盘；本机端到端为触发真实原生菜单采用 Win32 `WM_USER_TRAYICON (6002)` + `WM_RBUTTONUP` + `ForceForeground` 与 `MN_GETHMENU` 读取（未依赖 UIA 定位通知区域图标）；调试构建下托盘图标与路径同正式打包。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **233 passed / 0 failed**（新增 11 项）；`pnpm typecheck` / `pnpm build` 通过；桌面会话 + CDP + 真实核心 + 真实注册表 + 真实托盘图标 / 原生菜单端到端 **23 / 23 通过**、0 控制台错误、截图 01–03（`E:/WorkBuddy/2026-12-22-16-51-19/p3-006-e2e/results.json`）：真实托盘菜单读取与逐项点击（启动核心 / 启用 / 关闭系统代理 / 退出）、关闭行为 `minimize_to_tray` 隐藏与托盘左键 / 菜单恢复、退出清理、重启持久化、冲突不覆盖、端口占用失败 `lastError` 与清除、`minimize` / `exit` / `--minimized` 回归、`WM_ENDSESSION` 关机模拟、无残留且系统代理与 Run 注册表原值一致、真实用户 AppData 已恢复并逐文件比对。

## D-037 · 2026-12-25 · P3-007-A 数据与维护：逻辑配置备份包 v1 + 本地版本目录、只读诊断文本导出、应用数据目录只读展示

- **背景**：P3-007 拆为 A（本轮：配置备份与版本管理、诊断信息导出、设置页「数据与维护」区块）与 B（后续：配置 / 数据恢复与重置）。既有 `profiles/backup.rs` 只备份最终运行配置 `config.yaml`（5 份，不含规则 / 设置 / 配置原文）；应用尚无应用级日志（I-011），诊断仅能聚合只读状态与核心日志。需求要求沿用现有「先生成内容再由前端 Blob 下载」交互，不新增文件系统 / 对话框插件、capabilities 权限或依赖，且不得泄露订阅 URL / 凭据 / Controller Secret。
- **决策**：
  - **备份包格式 v1（`maintenance/bundle.rs`）**：单文件 JSON（`serde_json::to_string_pretty`，camelCase），`format = "lanbridge-config-backup"`、`formatVersion = 1`、`appVersion`、`createdAtMs`、`source = "manual"`、`settings`（仅白名单键 `EXPORTED_SETTING_KEYS = ["basic_settings"]`，含 `key / valueJson / updatedAtMs`）、`profiles`（元数据 + `sourceUrl` 脱敏值 + `hasCredential` + `sourceYaml` 原文或 `null`）、`routingRules`、`processRules`、`overrideYaml` 原文；**明确排除** `credential_ref` / DPAPI 密文、完整订阅 URL、Controller Secret、运行配置 `mihomo/config.yaml`、缓存 / GeoData / 日志、`system_proxy_state.json` 与未列白名单的设置（如 `dns`）。规则使用备份自有结构（`ruleType` 字符串）与内部枚举解耦。单个原文读取 / 解码失败不中止备份，计入 `summary.missingSourceCount`。未来新增设置键必须显式加入 `EXPORTED_SETTING_KEYS`，否则不会进入备份（单测 / 评审关注）。
  - **本地版本（`maintenance/service.rs`）**：目录 `<app_data>/backups/config-versions/`（与运行配置备份目录分离，不改动 `list_config_backups` / `restore_config_backup`）；每版本 `config-version-<ms>.json` + `config-version-<ms>.meta.json`（`ConfigVersionEntry`）；严格文件名 `^config-version-[0-9]{1,20}\.json$`，导出 / 删除拒绝路径分隔符、`..`、`.meta.json` 与无效名且错误文本不回显原始输入以外的内容；保留 `MAX_CONFIG_VERSIONS = 10`，创建成功后仅清理超出上限且严格命名的最旧包与 meta（其它文件不动）；单包上限 `MAX_CONFIG_BACKUP_BYTES = 32 MiB` 在写盘前校验。写入顺序：收集 → 序列化 / 大小校验 → 时间戳碰撞递增 → 原子写包 → 原子写 meta（失败删包回滚）→ 清理过期。列表容错：忽略损坏 meta / 缺失包 / 越界命名，`sizeBytes` 取包实际元数据（不信任 meta），按 `createdAtMs` 倒序，不解析完整备份内容。导出只读，`downloadName = lanbridge-config-backup-<UTC YYYYMMDD-HHMMSS>.json`。
  - **不新增 SQLite 迁移**：版本元数据不写入数据库（数据库损坏时仍可列出 / 导出 / 交给阶段 B 恢复）；数据库只读新增 `list_settings_by_keys` 与 `Database::schema_version`（`MAX(version) FROM schema_migrations`）。本轮不做自动快照，仅用户手动创建；阶段 B 在恢复 / 导入 / 重置前自动创建当前备份可复用同一目录与格式。
  - **诊断导出（`maintenance/diagnostics.rs`）**：只读聚合现有只读查询与内存状态，生成纯文本 `lanbridge-diagnostics-<UTC YYYYMMDD-HHMMSS>.txt`（末尾换行），直接返回 `DiagnosticsExport { fileName, content, byteSize, lineCount, generatedAtMs }`，**不落盘**；固定分节：头部（格式版本 / 生成时间 / 应用版本 / 构建类型 / 平台 / 后端运行时长）→ `[应用数据]` → `[核心]` → `[系统代理]` → `[TUN]` → `[DNS 摘要]` → `[规则摘要]` → `[配置统计]` → `[基础设置与托盘]` → `[最近核心日志]`（最近 100 条，每条再次 `sanitize_log_line(line, &[])`；无日志输出占位）→ `[说明]`。**字段白名单**：`render_diagnostics` 为纯函数，只显式取白名单字段，不做整结构 `Debug` / 序列化，避免模型新增字段泄露；所有自由文本先 `sanitize_log_line(raw, &[])`，路径再经 `redact_user_path`（大小写不敏感地把 `USERPROFILE` 前缀替换为 `%USERPROFILE%`）；不输出订阅 URL、凭据、Controller Secret、配置 / 规则原文、DNS 服务器与策略域名、`currentProxyServer` 与 `AutoConfigURL` 原文、自动启动命令 / 路径、托盘原始错误以外的敏感值（`lastError` 亦经脱敏）。
  - **共享脱敏补齐（`security/redact.rs`）**：`is_boundary` / `is_value_delimiter` 增加中文全角标点（`：；，。、（）【】「」『』“”‘’` 等），修复「密码：xxx」类全角分隔的键值漏脱敏；新增单测 `redacts_sensitive_keys_after_fullwidth_punctuation`。**已知边界**：`sanitize_log_line` 保留 `\t` 且不折叠内嵌 `\n`，核心日志消息含换行时诊断日志条目会产生续行（仍逐行脱敏、无伪造前缀）；登记 I-025，后续在诊断输出时折叠换行。
  - **前端**：新增 `types/maintenance.ts`、`hooks/use-maintenance.ts`（`["maintenance","state"]`，`staleTime: 0`、不轮询；创建 / 删除 `onSuccess` 写回后端返回的最新状态，导出 / 诊断 mutation 每次重置避免旧结果残留）、`features/settings/DataMaintenanceSection.tsx`（数据目录只读 + 复制路径；配置备份与版本：当前摘要、`override.yaml` 存在徽标、原文缺失提示、含明文节点信息与「不含订阅 URL 与凭据密文」警示、创建、导出结果面板与下载、版本列表倒序 / 时间 / 大小 / 摘要 / 导出 / 二次确认删除、空状态；诊断：生成、行数与字节数、`<pre>` 预览、下载、复制文本）；`SettingsPage.tsx` 移除「数据与维护」占位并在 TUN 后接入该区块。下载均为 `Blob` + `<a download>`，复制为 `navigator.clipboard.writeText`，无新插件 / 权限 / 依赖。
- **理由**：备份「逻辑配置」（SQLite 中的元数据 + 原文 + 规则 + 覆写）而非数据库文件，避免把 DPAPI 密文与运行态带入可移植文件；版本放独立目录可在数据库损坏时仍提供恢复素材；诊断用白名单纯函数 + 二次脱敏 + 用户目录替换，确保只读导出不成为新的泄露面；沿用现有导出交互满足最小权限约束。
- **影响 / 备选**：备份文件含 `source.yaml` / `override.yaml` 明文（节点地址、密码等），已在 UI 显著提示，用户需妥善保管；阶段 B 恢复后远程订阅需重新导入 URL。创建备份不与后台规则 / 自动更新写路径共锁，极端并发下可能出现轻微版本不一致，恢复时以真实 `mihomo -t` 兜底。诊断仅覆盖核心日志（应用日志 I-011 仍 OPEN），且各节为顺序读取的瞬时快照。WebView2 下载由浏览器 Blob 机制决定，端到端通过拦截 anchor.click 验证 `download` 与 `blob:` href 而非实际写 `Downloads`。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **260 passed / 0 failed**（新增 27 项）；`pnpm typecheck` / `pnpm build` 通过；桌面会话 + CDP + 真实核心 + 本地订阅 / 代理桩端到端 **32 / 32**、0 控制台错误（`E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/results.json`、`run4.out`，截图 01–06）；测试后系统代理 / Run 注册表与原始快照一致、真实用户 AppData 已恢复并 `diff -rq` 校验、临时文件已清理。阶段 A 完成但 P3-007 仍为「进行中」，未写入 `completed.md`；下一步阶段 B（恢复 / 重置，需单独细化）。

## D-038 · 2026-12-26 · P3-007-B 配置恢复与数据重置：先校验后写入、真实 `mihomo -t` 候选校验、快照与回滚、重置顺序与数据库替换

- **背景**：P3-007 阶段 B 需提供从本地版本或备份文件恢复配置（整体替换 / 合并）与分级重置（清空配置数据 / 全部应用数据）。约束：恢复 / 重置不得破坏现有配置（失败必须可回退）、系统代理与 TUN 必须按既有顺序在停核心前恢复、凭据不进入备份因此不能伪造恢复、后台订阅自动更新不得在维护期间并发写入、新增能力不引入新依赖 / 权限 / 迁移。
- **决策**：
  - **先校验后写入，任何非法请求零副作用**：`maintenance/restore.rs::validate_bundle_content` 在读取来源后、创建快照与任何写入前完成全部校验（JSON 解析只报行列；`format` / `formatVersion == 1` / `appVersion` / `source`；`settings` 仅 `EXPORTED_SETTING_KEYS` 且 `basic_settings` 可反序列化；`profiles` ≤200、id 安全且不重复、`filePath` 必须为 `profiles/<id>/source.yaml`、启用配置必须带原文且最多 1 个；`routingRules` 禁进程类型、`processRules` 仅进程类型，均经 `normalize_*` 与 `validate_rule_tables`；`overrideYaml` ≤2 MiB 且顶层映射）。版本来源严格校验 `config-version-<数字>.json` 并复用阶段 A 文件名校验；文件来源由前端 `<input type="file">` 读取文本（`fileName` 仅展示、脱敏截断），统一 32 MiB 上限。错误不修改数据库、文件、运行配置、版本列表，也不创建快照。
  - **真实核心校验 + 原子安装**：目标启用配置原文 + 目标覆写文本 → `compose_candidate` → `config.yaml.candidate` → 真实 `mihomo -t`（`prepare_validated_candidate`）；失败返回「运行配置校验未通过，未执行恢复：…」。通过后才创建 `pre_restore` 快照（`create_version_with_source`，计入 10 份保留），再按 `Database::apply_config_state`（单事务整表替换 profiles / routing_rules / process_rules + 白名单设置 UPSERT / DELETE）→ 原子写需要更新的 `source.yaml` → 删除应移除的旧目录 → 写 / 删 `override.yaml` → `install_validated_candidate` 顺序应用；数据库写入前保存旧原文 / 旧覆写 / 旧表与设置，任一文件或安装步骤失败经 `rollback_restore` 回滚数据库与文件并返回附「；已回滚本次恢复」的错误（保留快照供再次恢复或导出）。
  - **整体替换（replace）vs 合并（merge）**：replace 目标状态完全等于备份（profiles / 规则表 / 白名单设置 / 覆写以备份为基底重建），成功后清理备份中不存在的 profile 目录与旧凭据密文（`credentials::remove`，尽力而为）；merge 按 id 覆盖同 id 并追加新 id、保留当前额外 profile / 规则 / 覆写顶层键（备份出现的顶层键大小写不敏感覆盖当前同名键），保留同 id 远程 profile 的 `credentialRef` 使已有订阅可继续刷新；备份含启用配置时仅该配置启用、其余停用；备份 `sourceYaml = null` 时保留当前同 id 原文；合并后规则统一规范化、去重（备份优先，备份含 `MATCH` 时移除当前 `MATCH`）并经 `validate_rule_tables` 校验。备份中的 `tun:` 段在两种模式下均移除（TUN 必须由用户显式启用并确认 UAC）；覆写文本由 `rules/service.rs::render_override_from_existing` 序列化重建（原始注释不保留）。
  - **凭据与重启语义**：备份不含 DPAPI 密文与完整订阅 URL，恢复后远程订阅需重新导入（结果 `warnings` 明确列出缺少凭据 / 原文缺失 / TUN 段移除 / 合并保留项）；核心运行中恢复不停止、不重启核心，`restart_required = core_running && runtime_config_changed` 由 UI 提示并提供「重启核心」（`stop` + `start` 核心）按钮；运行配置未变化时返回 `runtimeConfigChanged=false` 且不提示重启。
  - **重置顺序（`maintenance/reset.rs`）**：`config` 与 `all` 均进入 `MaintenanceGuard` 并按与 `stop_mihomo` 一致的顺序：核心运行中先 `clear_tun_config_on_core_stop`（尽力，失败仅 warning）→ `proxy.restore_before_core_stop()`（仅冲突 / 损坏 / 失败计入 warnings，不改写外部值）→ `manager.stop()`（失败返回「停止核心失败，未执行重置：…」，数据未动）；核心未运行时同样执行条件恢复（幂等）。随后生成最小配置 `compose_candidate(None, None, secret)` 并真实 `mihomo -t` 校验（`config` 复用当前 Secret，`all` 生成新 Secret），校验失败不改动任何数据。
  - **重置范围**：`config` 仅创建 `pre_reset` 快照（计入版本列表）后清空配置数据（数据库四表 + `profiles/`、`secrets/`、`custom/`），最小运行配置走 `install_validated_candidate`（旧运行配置进入 `mihomo/backups`）；保留本地配置版本、运行配置备份、核心日志与缓存、GeoData。`all` **不创建快照**（快照也会被清除，UI 要求勾选确认并明示不可恢复），额外调用 `manager.clear_logs()`（释放日志文件句柄并清空内存缓冲）并删除 `backups/`、`mihomo/backups/`、`mihomo/logs/`、`mihomo/{cache.db,config.yaml,config.yaml.tmp,tun-helper-spec.json,tun-helper-status.json}` 与 `<data_dir>/system_proxy_state.json`（保留内置 `geoip.metadb` / `geosite.dat`），最小运行配置直接 rename 候选文件（不保留旧配置备份）。
  - **维护并发保护**：进程内 `MaintenanceGuard`（RAII 计数 / 标记）在恢复 / 重置期间置位，`profiles/service.rs::refresh_profile` 返回「正在执行配置恢复或重置操作，请稍后重试」，`auto_update_tick` 跳过；写路径同时持有 `profiles::service::override_lock()`（与规则 / DNS / TUN 的 `override.yaml` 读改写互斥）。不引入跨进程锁：若进程在数据库提交与文件安装之间被强杀，依赖 `pre_restore` / `pre_reset` 快照恢复。
  - **命令与模型**：`models/maintenance.rs` 新增 `RestoreConfigRequest`、`ConfigRestoreOutcome`、`AppResetResult`；`commands/maintenance.rs` 新增 `restore_config_from_backup`（名称避免与既有运行配置恢复 `restore_config_backup` 冲突）与 `reset_app_data`（无效 scope 返回 `AppError::Maintenance("重置范围无效（仅支持 config / all）")`），成功后命令层同步 `BasicSettingsManager` 的关闭行为；无新依赖 / capabilities / 迁移（schema 仍为 3）。
  - **前端**：`DataMaintenanceSection.tsx` 在备份版本区块下新增「配置恢复」（方式单选、本地版本 / 备份文件两种来源、文件读取前 32 MiB 与空内容预检、确认面板列明自动快照 / 凭据不可恢复 / 不自动重启 / 替换范围、结果面板含警告与重启核心按钮）与危险区样式「重置」（`config` 二次确认；`all` 需勾选复选框才可确认，结果面板区分「快照」与「未创建快照」）；恢复 / 重置 mutation `onSuccess` 写回维护状态并 invalidate `["profiles"]`、`["rules"]`、`["dns"]`、`["basic"]`、`["tun"]`、`["system"]`、`["proxies"]`、`["mihomo","status"|"runtime-status"|"logs"]`；危险操作进行中禁用全部恢复 / 重置控件。
- **理由**：恢复与重置会同时改动 SQLite、多份原文文件、覆写层与运行配置，必须先把所有校验与真实 `mihomo -t` 前置，再以快照 + 事务 + 文件回滚保证「失败不破坏现有可用配置」；重置必须先恢复系统代理 / TUN 再停核心（与日常停止核心一致），避免停核心后注册表仍指向本应用端口；`all` 不建快照并在 UI 强制勾选，避免给用户「可回退」的错误预期；合并保留本机 `credentialRef` 与额外配置，符合「增量恢复」直觉。
- **影响 / 边界**：凭据不可恢复（远程订阅需重新导入 URL）；合并 / 替换移除 `tun` 段且重写 `override.yaml` 不保留注释；核心运行中恢复不自动重启；`all` 不可恢复；维护标记仅进程内有效；无跨进程文件锁。前端无新依赖 / 权限（继续使用 `<input type="file">` 与 `Blob` 下载模式）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **276 passed / 0 failed**（阶段 B 新增 16 项）；`pnpm typecheck` / `pnpm build` 通过；桌面会话 + CDP + 真实 Mihomo `-t` + 真实注册表 + 本地订阅 / 代理桩端到端 **27 / 27**、0 控制台错误（`E:/WorkBuddy/2026-12-22-16-51-19/p3-007-e2e/results-phase-b.json`、`run-phase-b.out`、截图 `b01`–`b12`）：合并 / 整体替换 / 文件恢复 / TUN 段警告 / 坏文件与 33 MiB 超限 / 20 例非法请求零副作用 / 核心运行中恢复与一键重启 / `config` 重置（真实系统代理恢复、快照、保留项）/ `all` 重置（不建快照、全部删除、新 Secret、GeoData 保留、可再次启动核心）/ 无残留；真实用户 AppData 已原样恢复并逐项核对，注册表系统代理与 Run 原值一致。

## D-039 · 2026-12-26 · P4-001 链式代理：派生节点副本 + 真实 `dialer-proxy` + `select` 链组、三层合并之后物化、真实 `-t` 提交

- **背景**：P4 特色功能首项要求链式代理真实生效（多级上游 + 出口），不得仅保存表单；需与既有 `override.yaml` 共用锁、三层合并、真实 `mihomo -t`、备份替换及重置 / 恢复语义兼容。
- **实测依据**：真实 Mihomo v1.19.35 + 本地 HTTP 代理桩验证：从原节点复制 3 个派生节点（后两跳与出口 `dialer-proxy` 指向上一跳，首跳移除 `dialer-proxy`），追加 `select` 链组 `链式代理 · <名称>`（成员仅出口派生节点）及规则 `DOMAIN,chain.test,链式代理 · <名称>`；`mihomo -t` 通过，经 mixed 端口请求返回 `ORIGIN-OK`，桩日志顺序 `hop1 CONNECT 127.0.0.1:19102 → hop2 CONNECT 127.0.0.1:19103 → exit CONNECT chain.test:18099 → origin GET`（两次一致）；Controller `/proxies` 可见链组与派生节点；中文名与 `·` 分隔符可用。
- **决策**：
  - **物化位置**：链路存 SQLite `chain_configs`（`config_json = {"version":1,"hops":[...],"exitNode":"..."}`，`name` 唯一 NOCASE），**不写入** `override.yaml`；所有运行配置合成路径（profiles / rules / dns / tun / maintenance::restore）在原有三层合并结果之后调用 `chain::service::compose_candidate_with_chains(db, source, override_text, secret)` 叠加 `plan_chains` 生成的派生节点与链组。未配置链时原样返回原候选（不重写 YAML）；有链写入时重新序列化并带统一头部。
  - **命名与校验**：链组 `链式代理 · {name}`、上游 `{name} · 上游{i}`（i 从 1）、出口 `{name} · 出口`；名称 1–60 字符、禁控制字符与逗号，节点名 1–120 字符；链路 ≤32、上游 1–8 个、`hops + exit` 不重复；引用必须为当前基础配置 `proxies` 中的节点；保存 / 启用时校验引用存在且派生名不与现有节点 / 代理组 / 其它链派生名冲突；停用 / 删除不因引用失效阻止。
  - **跳过而非阻断**：合成阶段对停用、引用缺失（如订阅切换 / 更新后节点消失）或派生名冲突的链跳过，不写其派生内容，并在 `ChainState` 返回 `effective=false`、`warning`、`missingRefs` 供界面提示；不阻断其它链与基础配置生成。
  - **提交语义**：`override_lock()` 互斥 → 读旧链与基础候选 → 内存修改 → 规范化 / 校验 → 合成候选（含链）→ 仅当 `config.yaml` 内容变化时写 `config.yaml.candidate` 并执行真实 `mihomo -t` → 单事务 `replace_chain_configs` → 备份替换 `config.yaml`；文件替换失败回滚数据库（旧链）并清理候选。`restart_required = core_running && (runtime_config_changed || config_modified_after_start)`；核心运行中变更不自动重启，由界面提示一键「重启核心」。
  - **命令与状态**：`get_chains_state` / `create_chain` / `update_chain` / `delete_chain` / `set_chain_enabled`（`AppError::Chain`「链式代理错误：…」）；`ChainState` 暴露 `chains`（含 `groupName` / `effective` / `warning` / `missingRefs`）、`availableProxies`（仅 `name` + `kind`，不含节点凭据 / 原始定义）、`activeProfileName`、`coreRunning`、`restartRequired`、`chainLimit`、`maxHops`。迁移 `0004_chain_configs.sql` 使 schema version = 4；`clear_config_data` 同时清空 `chain_configs`；备份包 v1 暂不含链定义。
  - **真实校验的连带行为**：规则（普通 / 进程 / MATCH）引用 `链式代理 · <名称>` 后，重命名 / 停用该链或切换到缺节点配置会因候选配置缺少该策略被真实 `mihomo -t` 拒绝（零副作用，错误显示「链式代理错误：…」）；这是有意保持的真实校验，不绕过。
- **理由**：实测证明派生节点 + `dialer-proxy` + `select` 链组可在不改原节点、不污染覆写层的前提下让规则 / 代理页自然选中链路；把链物化放在三层合并之后并统一经 `compose_candidate_with_chains`，避免各入口重复逻辑并保证规则 / DNS / TUN / 恢复 / 重置路径一致；复用 `override_lock()` 与「先真实 `-t` 再提交」保证失败不破坏现有可用配置。
- **影响 / 边界**：规则引用链组时需先停用 / 删除引用规则再重命名 / 停用 / 切换缺节点配置；备份包 v1 不含链定义，从备份恢复时当前链定义保留、运行配置按恢复后的配置重新物化（缺失引用跳过）；派生节点定义进入 `config.yaml`（运行配置本就包含节点凭据），IPC 不回显凭据；无新依赖 / capabilities。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **290 passed / 0 failed**（链相关新增 14 项）；`pnpm typecheck` / `pnpm build` 通过；桌面端 + CDP + 真实 Mihomo + 本地订阅 / 源站 / 4 个 HTTP 代理桩端到端 **34 / 34**、0 控制台错误（`E:/WorkBuddy/2026-12-22-16-51-19/p4-001-e2e/results.json`、`e2e.out`、`stubs.log`、截图 01–13）：真实多跳转发顺序、规则引用 / 顺序、代理页展示、换序重启生效、负向零副作用、订阅切换跳过与恢复、重命名 / 删除 / 重启持久化 / `config` 重置清空；真实用户 AppData 与系统代理 / Run 基线已恢复。

## D-040 · 2026-12-26 · P4-002 链路诊断与出口 IP 检测：独立临时核心 + `listeners[].proxy` 逐跳前缀 + `/dns/query` + 出口 IP 对照

- **背景**：`PROJECT_SPEC.md` 4.5 要求链路连通性测试、DNS / TCP / TLS 检测与出口 IP 检测，展示每一跳状态、失败原因与诊断日志，并以出口 IP 或独立方式验证链路真实生效；4.1 要求仪表盘当前出口 IP 由真实检测请求获取。诊断不得影响运行中的主核心与运行配置，也不得写入假数据。
- **实测依据**（真实 Mihomo v1.19.35）：诊断配置中为每个上游前缀添加 `type: mixed`、`listen: 127.0.0.1`、`proxy: <第 i 跳派生节点>` 的 `listeners[]` 后，经对应端口只命中该前缀（上游 2 前缀命中 `hop1 → hop2`，出口前缀命中完整链路），经 mixed + `MATCH,<链组>` 命中完整链路；`GET /dns/query?name=&type=` 仅在 `dns.enable: true` 时返回 DNS JSON（未启用 `500 DNS section is disabled`，超时 `500 context deadline exceeded`），`dns.listen` 与主核心共用会端口冲突须移除；临时工作目录缺 `geoip.metadb` 会尝试联网下载失败，须 `geodata::ensure_installed`；出口 IP 回显端点可达性随本机网络变化，需要多端点回退。
- **决策**：
  - 诊断由 `chain/diagnose.rs` 独立完成：`override_lock()` 内读取链路与基础候选后立即释放，对强制启用副本执行 `plan_chains` 判定链路是否生效（不改 DB / 文件）；未生效（停用 / 引用缺失 / 派生名冲突）直接返回结构化失败并说明原因，不启动任何进程。
  - 每次诊断在 `<app_data>/mihomo/diag/<uuid>/` 生成独立临时配置（仅该链派生节点副本 + 链组 + 每上游 `listeners[]` + `MATCH,<链组>` + 复制或最小 `dns`（强制启用、移除 `listen`）+ 随机回环端口与新 Secret），`geodata::ensure_installed` 后隐藏窗口启动真实 `mihomo.exe`，轮询 `/version` 就绪（6 s 上限）；`DiagCore` 的 `Drop` 保证任何路径都终止进程并删除临时目录。不碰主核心、不写 `config.yaml` / `override.yaml` / 数据库，不要求主核心运行。
  - 探测内容：逐跳直连 TCP（3 s，并行）；逐跳前缀与出口 HTTP `http://www.gstatic.com/generate_204`；DNS 经临时核心 `/dns/query` 查询 `www.gstatic.com` A；TLS 经出口 `https://www.gstatic.com/generate_204`；出口 IP 经链与直连并行，依次回退 `https://ipinfo.io/ip`、`http://ip-api.com/json/?fields=query`、`https://api.ipify.org/?format=json`（固定地址，不接受前端任意 URL）。
  - `ok = 逐跳 TCP 全部成功 && 逐跳前缀路径全部成功 && DNS ok && TLS ok && 经链出口 IP ok`；直连 IP 失败不改变 `ok` 但记录原因；`differs = 两者均成功且不同`；`summary` 与 `logs` 全程可读、不含凭据 / Secret。
  - 仪表盘 `detect_exit_ip`：`runtime::query_runtime` 得 `mixed_port` 且核心就绪时经 `127.0.0.1:<mixed_port>` 探测（`source = "core"`）；否则直连检测（`source = "direct"`，`message` 说明「核心未运行」/「核心未就绪」）；前端 `useExitIp`（60 s 轮询）在启停核心后失效重查。
  - 安全与并发：经 `override_lock()` 读取快照避免与保存竞争；临时配置含派生节点定义（运行配置本就包含）且结束后删除；错误使用脱敏文本，日志不输出 Secret / 凭据 / 完整配置。
- **理由**：`listeners[].proxy` 能按前缀隔离真实转发路径，直接验证每一跳是否生效；独立临时核心与随机端口避免干扰主核心与配置，Drop 守卫保证失败也清理；多端点回退与「经链 vs 直连」对照使出口 IP 结论可独立验证且不依赖单一公网服务。
- **影响 / 边界**：UDP / 不同协议矩阵未自动验证；出口 IP 依赖公网回显端点与本机网络；临时目录在强杀应用时可能残留（不参与运行配置）；DNS 完整诊断页属 P4-003；无新增依赖 / capabilities / 迁移（schema 仍为 4，命令共 68）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **296 passed / 0 failed**（诊断新增 6 项；首次全量 294 + 2 既有回环桩偶发 I-019）；`pnpm typecheck` / `pnpm build` 通过；桌面端端到端 **21 / 21 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-002-e2e/`，截图 01–05）：真实逐跳 / DNS / TLS / 出口 IP 对照、停出口桩失败、切换节点后仪表盘出口 IP 变化、停止核心后直连标注、链路跳过时零副作用结构化失败；真实用户 AppData 已恢复并核对。

## D-041 · 2026-12-27 · P4-003 DNS 诊断：运行中核心 / 独立临时核心双路径、运行配置备份恢复、策略静态匹配 + 回环实测

- **背景**：`PROJECT_SPEC.md` 4.8 要求设置页提供 DNS 诊断（记录类型、耗时、结果 / 命中策略 / fake-ip，与当前 DNS 覆写联动），并纳入诊断导出；诊断必须来自真实核心，不伪造数据，不影响主核心、运行配置或数据库，且输出不含 Secret / 凭据 / 完整配置。
- **实测依据**（真实 Mihomo v1.19.35 + 本地 UDP DNS 桩，`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-experiment/`）：`GET /dns/query?name=&type=` 返回 `{"Status":0,"Answer":[{"name":...,"type":1,"TTL":30,"data":"10.0.0.1"}]}`，不走 Fake-IP、遵循 `nameserver-policy`，`dns.enable: false` 时 500 `DNS section is disabled`；`nameserver-policy` 模式：精确仅自身，`+.x` 匹配自身与所有子域，`*.x` 仅单层子域；核心 DNS 监听（UDP，fake-ip 模式）对未过滤 A 返回 `198.18.x.x`，命中 `fake-ip-filter` 返回真实地址，AAAA 返回空答案。
- **决策**：
  - **双路径**：主核心运行且 Controller 就绪时经运行中核心 `query_dns_records`（`/dns/query`）查询；主核心未运行时以当前保存的候选配置（三层合并 + 链 + 权限 / TUN 等既有合成）的 `dns` 段生成独立临时诊断核心（`<app_data>/mihomo/diag/dns-<uuid>/`：仅最小配置 + 复制的 `dns` 段，强制 `enable: true`、`listen` 替换为随机回环 UDP 端口，独立随机回环 TCP 端口 / 随机 Secret、`MATCH,DIRECT`，`geodata::ensure_installed`，隐藏窗口真实 `mihomo.exe`，`/version` 6 s 就绪，`Drop` 终止并删除目录）；`dns` 段缺失或 `enable: false` 直接返回结构化失败，不启动临时进程。诊断只读配置快照（`override_lock()` 内读取后立即释放），不写 `config.yaml` / `override.yaml` / 数据库。
  - **运行中核心的配置一致性**：`save_dns_settings` / `clear_dns_override` 在核心运行中会立即替换磁盘 `config.yaml`（并返回 `runtimeConfigChanged=true`、`restartRequired=true`），而运行中核心仍使用启动时加载的配置。若诊断直接读当前 `config.yaml` 做静态命中策略 / Fake-IP 判定，会与 `/dns/query` 真实应答不一致。因此当 `config_modified_after_start` 为真时，取启动时刻之后最早一份 `mihomo/backups/config-<ms>.yaml`（即第一次改写前、核心实际加载的配置）做静态判定；无法恢复时回退当前文件。诊断结果 `context.restartRequired=true` 且 `note` 说明「基于当前运行配置，重启核心后将以最新设置诊断」。
  - **命中策略**：纯函数 `pattern_matches` 与 `match_policy` 按实测语义匹配（精确 3 > `*.` 2 > `+.` / 前导 `.` 后缀 1，同类最长后缀优先）；`*` 匹配全部；`geosite:` / `rule-set:` 等带 `:` 模式返回 `None`（不可静态匹配），`policyNote` 明确标注、以实测答案为准。`/dns/query` 返回的真实上游结果作为答案与状态依据。
  - **Fake-IP 判定 + 实测**：按生效 `dns` 配置静态判定 `modeEnabled` / `appliesToQuery`（仅 fake-ip 且 A 记录且未命中 `fake-ip-filter`）/ `filterPattern`；同时向回环 `dns.listen` 发送一次手写 UDP A 查询（2 s 超时，响应解析支持压缩指针 / 环检测 / 截断安全），观察首个 A 是否落在 `fake-ip-range`；返回 `observedIp` / `observedInRange` / `probeChecked` / `probeError` / `note`。Fake-IP 判定与真实查询答案分开呈现（`/dns/query` 不走 Fake-IP）。
  - **输入校验**：`normalize_diagnosis_input` 将域名 trim / 小写 / 去末尾单点，拒绝协议 / 路径 / 端口 / 通配符 / 空白 / 控制字符 / 非 ASCII（提示 Punycode）/ 非法标签 / 总长 >253；记录类型白名单 A / AAAA / CNAME / TXT / MX / NS（缺省 A）。
  - **导出**：`DnsDiagnosisStore` 仅保存会话内最近一次诊断；`export_diagnostics` 读取并在 `[DNS 摘要]` 后渲染 `[DNS 诊断]`（未执行明确说明；已执行输出域名、类型、时间、结果、执行方式、配置来源、状态码、耗时、最多 10 条答案、命中策略仅模式（服务器列表不导出）、Fake-IP 判定与实测、失败原因、结论、配置说明）；不输出策略服务器 / DNS 服务器地址 / Secret。
  - **前端联动**：`DnsDiagnosisSection` 复用 `useDnsState()` 概览；对 DNS 状态（覆写开关、保存内容、是否需重启、核心运行状态）生成签名，签名变化时清空旧诊断结果并显示 `dns-diag-stale` 提示重新诊断；诊断结果为配置快照（来源、模式、是否需重启、监听、说明）；全部约定 `dns-diag-*` testid。
- **理由**：`/dns/query` 返回真实解析结果且遵循 `nameserver-policy`，适合作为答案与状态来源；Fake-IP 仅在核心 DNS 监听路径对 A 记录生效，用一次真实 UDP 查询即可验证而无需抓包；独立临时核心让主核心未运行时也能真实诊断且不污染运行配置；运行配置备份恢复避免「磁盘已是新配置、核心仍是旧配置」时的误判。
- **影响 / 边界**：`geosite:` / `rule-set:` 仅标注；Fake-IP 实测仅 A 记录；外部改写且无备份时静态判定回退当前 `config.yaml`；诊断历史不持久化；强杀应用可能残留临时目录；无新依赖 / capabilities / 迁移（schema 仍为 4，命令共 **69**）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **313 passed / 0 failed**（新增 17 项：`models::dns` 1、`mihomo::controller` 2、`dns::validate` 2、`dns::diagnose` 12）；`pnpm typecheck` / `pnpm build` 通过；桌面端端到端 **25 / 25 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-e2e/`，截图 01–10）：临时诊断核心 / 运行中核心、策略命中与精确优先、fake-ip-filter、AAAA、NODATA / NXDOMAIN / 非法输入、保存 / 关闭覆写与核心停止后的旧结果清空 + 需重启提示、运行中未重启基于旧配置且重启后新策略生效、无 DNS 订阅结构化失败、诊断导出 `[DNS 诊断]` 不含策略服务器与 Secret；真实用户 AppData / 系统代理 / Run 基线已恢复、无残留。

## D-042 · 2026-12-27 · P4-004 连接监控：`/connections` 白名单投影 + 2 秒轮询 + 行内二次确认 `DELETE /connections/{id}`，不写 SQLite

- **背景**：`PROJECT_SPEC.md` 4.6 要求连接页经 Mihomo Connections API 展示来源、目标、进程（若可提供）、命中规则、代理 / 策略组、上下行流量、连接时间与状态，支持关闭指定连接、搜索与筛选；实时连接信息**不写入 SQLite**；关闭连接属第 11 节高风险操作，需清晰确认。
- **实测依据**（真实 Mihomo v1.19.35 + 本地持有连接服务 + 本地上游代理桩，`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-experiment/`、`p4-004-e2e/`）：`GET /connections` 需 Bearer，返回 `uploadTotal` / `downloadTotal` 与 `connections`（无连接时为 `null`）；连接字段 `id`、`metadata.{network,type,sourceIP,sourcePort,destinationIP,destinationPort,host,sniffHost,process,processPath}`、`upload`、`download`、`start`（RFC3339 带小数秒与时区）、`chains`（顺序为末端节点在前、策略组在后；直连 `["DIRECT"]`）、`rule`、`rulePayload`；端口为字符串；默认 `find-process-mode` 下进程字段为空串，`always` 时返回进程名与完整路径；`DELETE /connections/{id}` 对存在 / 不存在 / 非法 / 超长 id 均 204，被关闭连接立即从列表消失、客户端请求异常断开（curl 退出码 18）；关闭后累计流量不减少；`POST /connections` → 405。
- **决策**：
  - **数据源与模型**：Controller 新增 `get_connections()`（`GET /connections`，回环 + Bearer + `no_proxy`，`read_limited_body` 上限 4 MiB）与 `close_connection(id)`（`DELETE /connections/{id}`，id 路径段编码，不读响应体）；白名单反序列化，仅读取 `id`、`metadata.{network,type,sourceIP,sourcePort,destinationIP,destinationPort,host,sniffHost,process,processPath}`、`upload`、`download`、`start`、`chains`、`rule`、`rulePayload`、`uploadTotal`、`downloadTotal`，其余字段（`providerChains`、`sourceGeoIP`、`destinationGeoIP`、`uid`、`dscp` 等）不读取、不转发；端口字段兼容字符串 / 数字，`connections: null` → 空列表。
  - **投影与上限**：`ConnectionView` 字段全部先 `sanitize_log_line` 再 `truncate_chars` 单行化截断；`network` 小写、端口解析失败置 0；空进程 / 嗅探字段转 `None`；`chains` 取前 8 项并过滤空串（保留核心顺序，前端展示时反转为 `策略 → … → 末端节点`）；`start` 经纯函数 `parse_rfc3339_ms` 解析（支持小数秒、`Z` / `±HH:MM`、闰年，拒绝无时区 / 非法日期），失败保留原文 `startedAtText`；最多 2000 条并在 `message` 说明截断。
  - **状态与可用性**：`get_connections_state` 核心未运行不请求，返回 `running=false, ready=false, connections=[]` 与可读 `message`（前端显示不可用卡片而非表格）；Controller 失败后复查进程状态以区分核心刚退出与接口异常。
  - **关闭指定连接**：`close_connection` 先本地校验 id（trim 后非空、≤128 字符、无空白 / 控制字符）与核心运行状态，再发 `DELETE /connections/{id}`；成功即 `onSettled` 失效 `["connections","state"]` 并提示，失败脱敏为 `AppError::Connection`（「连接错误：…」）；不提供「关闭全部连接」，不重启核心、不改配置。界面每行「关闭」需行内二次确认（「确认立即断开该连接？」确认关闭 / 取消），取消不发起请求。
  - **前端**：`useConnectionsState` 2 s 轮询（`staleTime: 0`、`retry: false`）；搜索匹配目标 / 地址 / 来源 / 进程 / 规则 / 策略与链路文本；网络类型（全部 / TCP / UDP）与命中策略（`chains` 末项 `policyOf`，选项来自当前列表，选中策略消失回退全部）筛选；匹配计数与空态区分「无活跃连接」与「筛选无匹配」，可清空筛选。
  - **只读边界**：实时连接只存在于 Controller 响应、Rust 栈内存与 TanStack Query 缓存；不写 SQLite（端到端核对 db / -wal / -shm 哈希不变、表清单无连接表）、不落盘、不修改 `config.yaml` / `override.yaml`、不重启核心；本任务不修改诊断导出（连接为瞬时数据，避免导出含实时目标信息）。
- **理由**：`/connections` 是核心对当前活跃连接的真实视图，直接白名单投影即可满足展示与筛选需求；关闭单个连接用核心 `DELETE` 不触碰核心进程与配置，失败安全；不落库符合规范中「实时连接信息不写入 SQLite」的明确约束，避免高频写入与隐私面扩大。
- **影响 / 边界**：核心对不存在 id 也返回 204，工具层视为成功（I-032）；持续时长依赖 2 s 轮询快照；`chains` ≤8、连接 ≤2000 条；进程信息依赖核心 `find-process-mode` 配置，缺失时明确标注「核心未提供」；UDP 连接无端到端样本；无新依赖 / capabilities / 迁移（schema 仍为 4，命令共 **71**）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **320 passed / 0 failed**（新增 7 项）；`pnpm typecheck` / `pnpm build` 通过；桌面端端到端 **22 / 22 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-004-e2e/`，截图 01–08）：未运行态、真实 3 条连接自动出现与完整字段、2 s 轮询推进、搜索 / 网络 / 策略筛选与空态、二次确认取消无副作用、关闭 DIRECT / PROXY 连接真实断开（含上游代理桩 `stubProxy closed`）、IPC 关闭不存在 id 不误关、非法 id 可读错误、全程 SQLite / 配置哈希不变与核心 PID 不变、停止核心回到未运行态；真实用户 AppData 16 / 16 哈希还原、系统代理与 Run 基线一致、无残留。

## D-043 · 2026-12-27 · FIX-001 低优先级缺陷修复：阶段标签同源 + 诊断日志单行折叠 + `StartupApproved\Run` 禁用检测

- **背景**：`.agent/issues.md` 中 I-027（侧边栏阶段标签仍写死「P2 · 基础代理」）、I-025（诊断导出核心日志可能因消息内嵌换行产生续行）、I-023（开机启动未检测任务管理器「启动应用」禁用状态）为低优先级已知缺陷；本轮集中修复（不改变 P4 路线，下一步仍为 P4-005）。
- **决策**：
  - **阶段标签同源（I-027）**：`models/app_info.rs::AppInfo::current().phase` 更新为 `"P4 · 特色功能"`；`Sidebar.tsx` 通过 `useAppInfo()` 读取真实 `phase` 展示（`阶段 P4 · 特色功能`），折叠状态取 `phase` 中 `·` 前代码 `P4`，后端未返回时使用与 Rust 一致的兜底常量；仪表盘「当前阶段」随 `AppInfo` 同步更新。
  - **诊断日志单行（I-025）**：`maintenance/diagnostics.rs` 新增 `single_line_log_message`（`\r\n` → 单个空格，`\r` / `\n` / `\t` → 空格），`[最近核心日志]` 每条日志渲染前折叠再经 `sanitize_log_line` 脱敏，保证每条仅占一行且 `- <UTC>（Unix 毫秒：N）[stdout|stderr]` 前缀完整；不改动全局 `sanitize_log_line` 行为（日志页等不受影响）。
  - **StartupApproved 检测与重新启用（I-023）**：按 Windows 任务管理器「启动应用」格式读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run` 下同名 12 字节 `REG_BINARY`（首字节偶数 = 启用、奇数 = 禁用；缺失 / 无记录视为未禁用）。`AutostartBackend` 增加带默认实现的 `read_approved_state` / `write_approved_state`（默认无记录 / 忽略，不破坏既有测试桩）；`WindowsRunBackend` 增加 `approved_subkey` 与真实 `REG_BINARY` 读写；`AutostartStatus` 新增 `startupApprovedDisabled`；读取失败并入 `error` 而不伪造禁用；`set_enabled(true)`（启用 / 修复 / 重新启用）在 Run 值一致但被禁用时写回启用值 `[0x02, 0×11]` 并回读校验，写入 / 校验失败返回可读错误；`set_enabled(false)` 仍仅删除 Run 值、不改 StartupApproved。
  - **前端 / 诊断 / 提示**：`types/basic.ts` 同步字段；`BasicSettingsSection.tsx` 摘要 / 徽标「已被启动应用禁用」（warning），新增警告块 `autostart-startup-approved-warning` 与「重新启用开机启动」按钮 `autostart-reenable`（`enabled && matchesCurrent && startupApprovedDisabled` 时显示）；`basic/service.rs::get_state` 追加可读提示；诊断导出开机启动行新增「已被启动应用禁用=」。
- **理由**：阶段标签与日志单行化均在既有返回 / 渲染边界修正，改动最小且可单测回归；StartupApproved 采用 Windows 原生格式直接读写并回读校验，避免「Run 值存在但登录不会自启」的状态误报，重新启用复用既有 `set_autostart_enabled(true)` 通道，不新增 IPC 命令、不引入新依赖、命令数保持 **71**。
- **影响 / 边界**：仅 Windows 当前用户 Run + StartupApproved\Run；`StartupApproved` 写入按系统格式写 `0x02` + 11 个 0；端到端用脚本写入 `[3,0,…]` 模拟任务管理器禁用（注册表格式与真实禁用一致，未重启系统验证登录拉起）；诊断导出真实端到端场景无核心日志时仅验证占位行，含换行日志的单行折叠由单测覆盖。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **326 passed / 0 failed**（新增 6 项：`system::autostart` 3 + 临时注册表读写往返扩展覆盖缺失 / 禁用 / 重新启用、`basic::service` 1、`maintenance::diagnostics` 2）；`pnpm typecheck` / `pnpm build` 通过；桌面端真实 CDP 端到端 **13 / 13 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/fix-001-e2e/`）：阶段标签展开 / 折叠、AppInfo phase、诊断导出启动行、启用 → 模拟禁用 → 状态 / 提示 / 诊断导出 / 设置页警告与按钮 → 点击写回 `[2,0,…]` → 关闭与清理、刷新徽标未启用；真实 AppData 16 / 16 哈希还原、Run 10 项 / StartupApproved 0 值 / 系统代理基线一致、无残留进程与端口。


## D-044 · 2026-12-27 · P4-005 流量统计：核心 `/traffic` 流式采样 + 分钟 / 本地自然日聚合 `traffic_stats` + 顶栏 / 仪表盘 1 秒轮询

- **背景**：`PROJECT_SPEC.md` 4.1 仪表盘要求展示实时上行 / 下行速率与累计流量，第 6 节建议业务表 `traffic_stats`（`id`, `period_start`, `period_type`, `upload_bytes`, `download_bytes`），P4 验收要求「流量数据有真实来源」；禁止伪造流量 / 状态，且不保存连接级明细。
- **实测依据**（真实 Mihomo v1.19.35，`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-experiment/`）：`GET /traffic` 需 Bearer（无鉴权 401 `{"message":"Unauthorized"}`）；成功为 `200 application/json`、`Transfer-Encoding: chunked`，约每 1000 ms 推送一行 `{"up":0,"down":0,"upTotal":0,"downTotal":0}`；`up` / `down` 为上一秒上行 / 下行字节数（B/s，空闲为 0），`upTotal` / `downTotal` 为核心自启动累计且与 `/connections` 的 `uploadTotal` / `downloadTotal` 一致（限速下载 512 KiB 实测 `downTotal=524455`，含协议开销）；多流并发各自收到 tick；核心退出流立即断开；无核心连接被拒。环境 `NO_PROXY=127.0.0.1,…` 会让本机 HTTP 客户端绕过混合端口，实验与端到端需清除代理变量并 `--noproxy ""`。
- **决策**：
  - **数据源**：`mihomo/controller.rs` 新增独立流式 reqwest 客户端 `stream_http`（`no_proxy`、不跟随重定向、仅 800 ms 连接超时、无总超时）与 `open_traffic_stream()`（`GET {base_url}/traffic` + Bearer；401/403 → `Unauthorized`，其余非 2xx → `HttpStatus`，不读错误响应体）；普通请求继续用 3 s 超时客户端。
  - **持久化模型**：迁移 `0005_traffic_stats.sql`（schema 4 → **5**）：`traffic_stats(id AUTOINCREMENT, period_start INTEGER, period_type TEXT CHECK IN ('minute','day'), upload_bytes INTEGER DEFAULT 0 CHECK >=0, download_bytes INTEGER DEFAULT 0 CHECK >=0)` + 唯一索引 `(period_type, period_start)`；只存聚合字节，不存连接 / 域名 / 进程 / 凭据。`database/traffic.rs::add_traffic` 单事务对 `minute` 与 `day` 两行 `ON CONFLICT DO UPDATE` 累加；`day_totals`、`minute_rows_since`（升序）、`prune_minute_rows(before)` 仅删 `period_type='minute' AND period_start < ?`。
  - **采样循环**：`traffic/service.rs::spawn_sampler`（`setup` 启动，随应用退出结束）每 500 ms 检查核心：未运行 → `mark_not_running`（速率 / 本次核心累计清零、`message`「Mihomo 核心未运行」，今日与历史仍从数据库读取）；运行中 → `resolve_client` → 清理 24 h 前分钟行 → 打开 `/traffic` 流 → `mark_stream_connected` → 以 `tokio::time::timeout(3 s, response.chunk())` 读取 chunk、按行 `parse_traffic_tick`（`u64` 白名单 4 字段，忽略未知字段，超长 / 非 JSON / 缺字段 / 负数 / 小数返回 None 丢弃，行缓冲上限 8192 字节）→ `apply_tick`；流断开 / 读取错误 / 超时 → `mark_stream_down`（`ready=false`、速率清零、`message` 原因）→ 400 ms 后重连。
  - **实时状态与汇总口径**：`TrafficManager`（`Mutex<TrafficRuntime>`）保存本次核心实时速率、本次核心累计（复用 tick 的 `upTotal` / `downTotal`）、最近采样时间与可读消息；`apply_tick` 先写库再更新内存，写库失败时仍更新实时速率 / 本次核心累计并在 `message` 标注「流量汇总写入数据库失败：…」，下一次成功自动清除；`get_traffic_state`（`get_state`）合并实时态 + 今日 `day` 行 + 最近 30 个分钟桶（含当前分钟，缺省补 0）。
  - **本地自然日**：`local_day_start_ms` 在 Windows 上经 `GetLocalTime`（`windows-sys` 追加 `Win32_System_SystemInformation` feature）取本地日期时间、与同一时刻 UTC 计算偏移并四舍五入到整分钟（消除两次系统调用毫秒抖动）再求本地 00:00 起点；非 Windows / 异常回退 UTC 日。仅用于流量分桶，不参与安全判断。
  - **重置语义**：`database/restore.rs::clear_config_data` 替换为 `clear_data_for_reset(include_traffic: bool)`（单事务清配置表，`include_traffic` 时同事务清 `traffic_stats`）；`maintenance/reset.rs` 对 `ResetScope::All` 传 `true`、`Config` 传 `false`；`commands/maintenance.rs::reset_app_data` 在 `all` 成功后 `traffic_service::reset_runtime(&TrafficManager)`。`config` 视为配置重置保留流量统计（与日志 / 缓存一致），`all` 清空统计与内存态。
  - **前端**：顶栏与仪表盘共用 `useTrafficState`（`["traffic","state"]`，1 s 轮询、`staleTime: 0`、`retry: false`、`refetchOnWindowFocus: false`）；`TopBar.tsx` 就绪时显示 `topbar-upload-rate` / `topbar-download-rate`（↑/↓ 图标），未运行显示 `topbar-traffic-idle`「流量未采样」，采样中「流量采样中」；`title` 含实时速率 / 本次核心累计 / 今日累计或原因；`TrafficCard.tsx` 展示状态徽标、消息、实时速率、本次核心累计、今日累计、最近 30 分钟上下行双柱（title 含 `HH:mm 下行 … · 上行 …`）、最近采样毫秒、刷新、骨架 / 错误重试；`formatTrafficBytes` / `formatByteRate` 统一字节与速率格式。
- **理由**：`/traffic` 是核心原生实时流量推送，直接采信即可满足「真实来源」且无需自建抓包 / 计数；分钟 + 自然日双桶在同一事务中累加，读取简单且能支撑今日累计与最近 30 分钟趋势；触达数据库前不记录连接明细，避免隐私面扩大；流式独立客户端避免长连接被普通请求超时误杀，空闲 3 s 超时 + 自动重连让核心异常退出 / 卡死可自愈。
- **影响 / 边界**：`/traffic` 为每秒快照式增量（非连接级）；核心未运行 / 流断开不伪造速率、会话累计清零；3 s 无 tick 视为超时；今日按本地自然日，时区变更不迁移旧日桶；分钟行保留 24 h、日行无限保留；`traffic_stats` 仅聚合字节；不新增第三方依赖 / capabilities；新增迁移使 schema 为 5，命令共 **72**。详见 I-033。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **333 passed / 0 failed**（新增 7 项：`database::traffic` 2、`traffic::service` 5；全量期间既有回环桩偶发失败，单独复跑均通过）；`pnpm typecheck` / `pnpm build` 通过；桌面端真实 CDP 端到端 **22 / 22 通过、0 控制台错误**（`E:/WorkBuddy/2026-12-22-16-51-19/p4-005-e2e/`）：真实 `/traffic` 速率与累计、下载 3 MB / 上传 2 MB 限速流量、SQLite 日行 / 分钟行与 IPC 完全一致、24 h 清理预置行且保留日行、停止 / 重启核心、`config` 保留与 `all` 清空；真实用户 AppData 16 / 16 还原、系统代理 / Run 无变化、无残留。

## D-045 · 2026-12-27 · P5-001 品牌图标与安装包基础策略：SVG 单一源 `tauri icon` 生成、NSIS currentUser / 简中优先、MSI zh-CN、版本三处一致校验

- **背景**：P0 阶段沿用 Tauri 脚手架默认图标与最小 `bundle` 配置；P5 要求 Windows 安装包、图标、版本信息完整，且需免管理员即可安装（不以管理员权限长期运行 UI、普通用户可自装）并面向中文用户。
- **决策**：
  - **图标单一源**：`assets/brand/app-icon.svg`（1024×1024，圆角方底 + 白色拱桥几何，透明外缘）为唯一设计源，经 `pnpm tauri icon assets/brand/app-icon.svg -o src-tauri/icons` 生成全量桌面图标（32 / 64 / 128 / 128@2x、`icon.ico` 6 尺寸、`icon.icns`、`icon.png`、`Square*Logo`、`StoreLogo`）；不保留 `android/`、`ios/` 输出；托盘（内嵌 `icons/32x32.png`）、窗口、安装器 / 卸载器、MSI ARP 图标全部随之更新；`bundle.icon` 保持原有 5 项（Windows 实际使用 `icon.ico`）。
  - **版本 SSOT 与校验**：版本号仍以三处（`package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`）分别被生态工具读取的现实为准，新增 `scripts/check-version.mjs`（`pnpm check:version`）逐段解析并做 semver + 一致性校验，发布前 / 构建前执行；本次不改版本号（0.1.0）。
  - **安装包基础配置**：`nsis.installMode = currentUser`（`RequestExecutionLevel user`，安装到 `%LOCALAPPDATA%\LanBridge`，HKCU 注册卸载信息）；`languages = [SimpChinese, English]` 且不弹语言选择（中文系统自动简体中文界面，其他系统回退英文）；安装 / 卸载器图标显式指向 `icons/icon.ico`；开始菜单文件夹 `LanBridge`；`windows.allowDowngrades = false`（静默 / 更新模式拒绝降级，交互安装可由用户先卸载再装）；`webviewInstallMode = downloadBootstrapper (silent)` 显式固定；MSI `wix.language = zh-CN`（Tauri 2.13.1 支持，产出 `_zh-CN.msi`）。
  - **发布元数据**：`publisher = LanBridge`、`copyright = Copyright © 2026 LanBridge`、`category = Utility`、`shortDescription` / `longDescription` 中文描述；`.exe` 版本资源随 tauri-build 写入（FileDescription / ProductName / CompanyName / LegalCopyright / FileVersion / ProductVersion）。
  - **交付目录**：同版本号旧产物（`_en-US.msi` 与旧 setup）被新 build 覆盖 / 移除，避免同一版本号存在不同语言 / 不同元数据的安装包；交付文件记 SHA-256。
- **理由**：当前用户安装符合「不以管理员权限长期运行 UI」且普通用户可直接安装；中文优先语言与 zh-CN MSI 匹配产品定位；图标 SVG 入库让后续改版可重复生成且无需手工维护 16 份位图；版本一致性校验避免三处漂移导致安装包与界面版本不符。
- **影响 / 边界**：安装包未做代码签名（`certificateThumbprint` / `signCommand` 未配置，SmartScreen 可能提示未知发布者）；安装 / 升级 / 卸载时的代理恢复、核心停止、开机启动清理等生命周期行为尚未接入（P5-002）；MSI 默认按机器安装（需管理员）并沿用 Tauri 默认目录，与 NSIS 的 currentUser 行为不同（P5-002 记录并核对）；未生成 updater 产物（P5-003 设置 `createUpdaterArtifacts` 与签名密钥）。
- **验证**：`pnpm check:version`（一致 0 / 不一致 1）；`pnpm typecheck` / `pnpm build` / `cargo check --lib`（0 warning）/ `cargo test --lib` 333 passed（首轮 I-019 偶发失败，单独与全量复跑通过）；`pnpm tauri build` exit 0；`.exe` 版本资源与生成的 `installer.nsi` / `main.wxs` 核验一致；交付产物 `LanBridge_0.1.0_x64-setup.exe`（22,770,154 B，`f1ea25e2…7546ac`）与 `LanBridge_0.1.0_x64_zh-CN.msi`（33,091,584 B，`7d2ce167…19671d`）。

## D-046 · 2026-12-28 · P5-002 安装 / 升级 / 卸载生命周期：`--installer-cleanup` 辅助模式 + 命名事件正常退出 + NSIS 钩子 + 核心定位优先级修正

- **背景**：安装 / 升级 / 卸载发生时应用可能正在运行且已接管系统代理、启动了核心并写入开机启动项。需要安装器在不依赖 UI 交互的前提下让运行中实例走正常退出路径、恢复系统代理、停止核心，并在卸载时清理开机启动项；升级必须保留用户配置与开机启动设置；Tauri MSI 模板无自定义钩子。
- **决策**：
  - **辅助模式**：`lanbridge.exe --installer-cleanup [--purge-autostart] [--log-file <path>]`，在 `lib.rs::run` 创建 Tauri 前同步执行并退出（0 成功 / 1 失败），未知参数忽略；日志逐行追加到 `--log-file` 指定文件。
  - **退出通道**：主实例 `setup` 中 `installer::spawn_shutdown_listener` 创建手动重置命名事件 `Local\LanBridge.ShutdownRequest` 并 `WaitForSingleObject(INFINITE)`，被触发后 `app.exit(0)` 走既有 `RunEvent::Exit`（`restore_on_exit` + `clear_tun_on_exit` + `mihomo.shutdown()`）；事件名限定 `Local\` 当前会话。
  - **兜底与顺序**：辅助模式先触发事件 → 轮询等待其它 `lanbridge.exe`（排除自身 PID，≤10 s）→ 超时逐个 `TerminateProcess`；再等待路径等于 `<自身目录>\mihomo.exe` 的进程（≤4 s）→ 超时终止（只按安装目录路径匹配，不误伤 Clash 等其它 mihomo 进程）；随后若 `%APPDATA%\com.lanbridge.desktop` 存在则 `SystemProxyManager::startup_recovery()`（仅注册表仍等于本应用接管值时还原，不覆盖外部修改）+ `tun::service::clear_tun_on_exit`；`--purge-autostart` 时 `autostart::purge_entry`（删除 `Run\LanBridge` 与 `StartupApproved\Run\LanBridge` 并回读确认，后者由 `delete_approved_state` 删除）。
  - **NSIS 钩子**（`src-tauri/nsis/installer-hooks.nsh`，`tauri.conf.json` → `bundle.windows.nsis.installerHooks`）：`PREINSTALL` 在旧 exe 存在时调用 `--installer-cleanup`（不带 `--purge-autostart` → 升级 / 覆盖安装保留开机启动）；`PREUNINSTALL` 调用 `--installer-cleanup --purge-autostart` 并以原生 `DeleteRegValue` 兜底删除 Run / StartupApproved 两项、清理空的 `StartupApproved\Run` 键；`POSTUNINSTALL` 在 `$UpdateMode <> 1` 时清理 `HKCU\Software\LanBridge\LanBridge` 的安装位置默认值与 `Installer Language` 及空键。数据目录仍由模板处理：默认保留，`/DELETEAPPDATA` 删除。
  - **MSI**：不修改 Tauri 生成的 WiX 模板（无生命周期钩子）；实测边界登记 I-035；NSIS 为推荐分发格式。
  - **核心定位优先级修正（P5-002 端到端发现并修复）**：`mihomo/binary.rs::resolve_binary_path` 候选顺序改为「当前可执行文件同目录 `mihomo.exe` → 同目录带 triple 名 → 编译期源码目录 `binaries/`」；确保安装版始终加载随包核心、核心进程路径与安装目录一致（`--installer-cleanup` 与清理逻辑按安装目录识别核心）。
- **理由**：复用应用既有退出清理路径避免两套代理恢复逻辑；「先事件 → 再等待 → 后强杀」兼顾正常退出与超时兜底；核心按安装目录路径精确匹配避免误伤用户其它 mihomo 系进程；钩子只做编排与兜底，业务逻辑留在 Rust 侧便于单测；升级不带 `--purge-autostart`、卸载带 `--purge-autostart` 区分「保留用户设置」与「卸载清理」。
- **影响 / 边界**：NSIS 钩子把日志写到 `%TEMP%\LanBridge-installer-cleanup.log`；辅助模式失败时退出码 1 但安装器按模板继续；卸载清理 Run / StartupApproved 仅 NSIS 生效（MSI 残留见 I-035）；核心在线更新不在本次范围（P5-003）；安装包仍无代码签名（P5-003 / 后续）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **342 passed / 0 failed**（新增 9：`system::installer` 5、`system::autostart` 2、`mihomo::binary` 2）；真实端到端 **28 / 28 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-002/`）；收尾 `cleanup-report.json` `ok:true`；交付包 `LanBridge_0.1.0_x64-setup.exe` 22,774,917 B `111df53b…4e1856`、`LanBridge_0.1.0_x64_zh-CN.msi` 33,095,680 B `1fc9cac1…887875`。

## D-047 · 2026-12-28 · P5-003 自动更新：Minisign 签名清单 `latest.json` + `.sig`、应用 `/S /UPDATE /R` 复用安装器钩子、核心镜像回退 + SHA-256 + 版本探测 + `core_state.json` override、启动清理暂存

- **背景**：需要在不引入 `tauri-plugin-updater` 运行时与额外 capabilities 的前提下，为应用与 Mihomo 核心提供可验证来源的更新通道；应用升级须复用 P5-002 的安装器钩子与正常退出路径；核心二进制来源不可靠（I-006：GitHub 直连极慢，第三方镜像可能被篡改），绝不能仅凭下载成功就执行；升级后随包核心与在线更新核心的基准关系需要明确安全语义。
- **决策**：
  - **签名与信任根**：Minisign（Tauri signer 兼容）自研验签（`minisign-verify = "0.3"`），公钥 `src-tauri/keys/updater.pubkey` 入库并 `include_str!` 编译进二进制；私钥 `p5-003/keys/updater.key`（带口令）仅离线保存、不入库（`.gitignore` 忽略 `src-tauri/keys/*.key`、`*.key.sig`）。签名对象：清单 `latest.json`（同址追加 `.sig`）与应用安装包（清单字段 `signature`）。不启用 `tauri-plugin-updater` 与 `createUpdaterArtifacts`，避免新增运行时插件、capability 与打包耦合。
  - **清单契约**：`{version, notes?, pubDate?, platforms: {"windows-x86_64": {url, signature, sha256?, size?}}, core?: {version, notes?, urls[], sha256, size?}}`；获取（大小 / 超时上限）→ 取 `.sig` → 验签 → 解析；失败即拒绝更新源，核心阶段置 `Error`。
  - **端点策略**：仅 HTTPS；仅回环地址（`localhost` / `127.0.0.1` / `::1`）允许 HTTP 且 `no_proxy()`，便于本地 / 内网更新源与验收；默认端点 `https://github.com/1005349377/LanBridge/releases/latest/download/latest.json`；设置持久化于 SQLite（`update_settings`：`endpoint`、`autoCheck` 默认 false；启动后延迟约 6 s 自动检查一次）。
  - **应用更新**：仅当清单版本 semver 大于当前版本才可用；下载到 `updates/app/<file>.part` → 原子 rename；进度事件 `update://state`（约 120 ms 节流）；上限 1 GiB；严格比对声明大小、SHA-256、Minisign 签名；失败清理暂存；安装前再次校验（存在性 / 大小 / SHA-256 / 签名），防下载后被替换或删除；`spawn <file> /S /UPDATE /R`，当前实例由安装器 `PREINSTALL` 钩子（`--installer-cleanup` 命名事件）正常退出，安装完成后 `/R` 重启；等待安装器退出码，非 0 → Error，成功延时后 `handle.exit(0)`。新版本启动时清理遗留 `updates/`（`cleanup_stale_staging`）。
  - **核心更新**：仅当 `installed_sha256 != core.sha256` 才可用；按 `core.urls` 顺序逐个尝试（失败继续下一镜像，全部失败汇总逐镜像原因）；每个候选必须同时通过大小、官方 SHA-256 与 `probe_binary_version == 清单版本` 才可进入替换；候选暂存 `updates/core/mihomo-<token>.exe`（`.part` 中转），进度含 `sourceIndex/sourceTotal`；替换流程：清 TUN → 恢复系统代理 → 停止核心 → `.p5-003.new` / `.p5-003.bak` 原子替换 → 写 `core_state.json` → 失效缓存并 `inspect_core()` 必须 `Ready` 且版本 / 哈希匹配，否则 `rollback` + 清除 override + 重新探测 + 重启核心；成功后 `finalize` 删除备份并重启核心。
  - **override 绑定应用版本**：`core_state.json = {version, sha256, appVersion}`；仅当 `appVersion == CARGO_PKG_VERSION` 时作为核心期望哈希来源；应用升级后旧 override 自动失效、随包核心重新成为基准；磁盘核心哈希与期望不符时 `inspect_core_resolved` 在 checksum 阶段早退为 `checksum_mismatch`（`checksumOk=false`、`available=false`、`version=null`、不执行该文件）并给出期望哈希与安全说明。
- **理由**：Minisign + SHA-256 + 版本探测三重校验且「未通过校验绝不执行」，满足 I-006 的安全要求；复用 NSIS `/S /UPDATE /R` 与 `--installer-cleanup` 钩子，使应用自更新与手动升级走同一条经验证的路径（代理恢复、核心停止、配置保留、`/R` 重启）；override 绑定应用版本使「应用升级后随包核心重新成为可信基准」，避免在线替换过的旧核心在应用升级后继续被信任，同时绝不静默执行与基准不符的二进制；启动清理暂存避免升级包长期占用磁盘。
- **影响 / 边界**：详见 I-036（应用升级后旧 override 失效 → 若磁盘仍为在线更新核心则判 `checksum_mismatch`，需再次执行核心更新或新版随包收录该核心）；无 Authenticode 代码签名（仅 Minisign 更新签名）；替换过程中断可能残留 `.p5-003.new` / `.p5-003.bak`，不自动回滚；核心更新只重启核心不重启应用；清单与应用安装包 URL 为单一地址（仅核心二进制有镜像回退）；新增 `minisign-verify` 依赖，命令 72 → **78**。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **363 passed / 0 failed**（新增 21：`update::verify` 5、`update::manifest` 7、`update::mod` 4、`update::core_update` 3、`mihomo::binary` 2）；`pnpm typecheck` / `pnpm build` 通过；真实端到端 **49 / 49 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-003/`）：签名清单拒绝、应用更新校验拒绝与进度 / 幂等、真实 0.1.0 → 0.1.1 自更新、核心镜像回退与版本探测、override 持久与失效判定、自动检查；收尾 `cleanup-report.json` `ok:true`、真实数据 16 / 16 哈希一致；交付包 `LanBridge_0.1.0_x64-setup.exe` 22,866,767 B `3ee8cbbb…19b4`、`LanBridge_0.1.0_x64_zh-CN.msi` 33,222,656 B `eb1e5383…220f`。

## D-048 · 2026-12-28 · 公开发布 v0.1.0：仓库转公开 + MIT LICENSE + 用户向 README、发布脚本 `scripts/publish-release.mjs`、GitHub Release 发布约定

- **背景**：需要让其他人可以直接从 GitHub 下载安装；自动更新默认端点指向本仓库 `releases/latest/download/latest.json`，必须建立可重复的签名清单生成与 Release 发布流程；仓库此前为 private、无 LICENSE、README 为开发进度流水。
- **决策**：
  - **仓库与许可**：仓库 `1005349377/LanBridge` 转为 public；源代码采用 **MIT**（`LICENSE`，Copyright 2026 LanBridge Contributors；`package.json` / `src-tauri/Cargo.toml` 补 `license = "MIT"`）；随安装包分发的 Mihomo 核心按 **GPL-3.0** 作为独立可执行程序（sidecar）分发，README 写明其许可证与源码地址；免责声明注明合法合规使用与订阅来源责任。
  - **README**：重写为「用户 + 开发者」双入口：下载与安装（0.1.0 包大小 / SHA-256、系统要求、未签名 SmartScreen 提示、安装与数据位置）、快速上手、页面说明、自动更新机制、已知限制（仅 Windows x64、无 Authenticode、MSI 差异、核心更新绑定应用版本、应用操作日志未实现）、数据与隐私、开发与发布流程、目录结构与许可。
  - **发布脚本**（`scripts/publish-release.mjs`，无第三方依赖，Node 22）：三处版本一致性校验 → 安装包复制到 `dist-release/<tag>/` 并由 Tauri CLI signer 签名 → 校验 `.sig` 的 Minisign key id 与内置公钥 `src-tauri/keys/updater.pubkey` 一致（防止签出应用不认的清单）→ 生成 `latest.json`（`version` / `notes` / `pubDate` / `platforms.windows-x86_64{url, signature, sha256, size}` / 可选 `core`）与 `latest.json.sig` → 写 `release-meta.json` 与 `release-body.md` → `--publish` 通过 GitHub REST API（curl，token 经 `-K -` stdin 传入，不出现在命令行）创建 Release（非 draft、非 prerelease、`make_latest=true`，tag 指向与 `origin/main` 一致的 HEAD）并上传 4 个资产 → 校验 Release 状态与资产，随后从 `releases/latest/download/latest.json(.sig)` 与清单内安装包地址下载并比对本地字节 / SHA-256 / 大小；`--replace` 支持更新正文并替换同名资产；`--core <json>` 支持核心更新清单；`--proxy` 供网络受限环境。
  - **Release 约定**：Release tag `v<version>`、标题 `LanBridge v<version>`、正文 `release-notes/v<version>.md`；必须非 prerelease（否则 `releases/latest` 不指向它，默认更新端点 404）；首发同时上传 NSIS 与 MSI，README / Release 正文注明 MSI 已知限制并推荐 NSIS；私钥、口令仅经环境变量 / 参数传入，不入库、不落盘，须离线备份。
- **理由**：发布产物（清单、签名、资产）与仓库提交一一对应、可复现；发布前用应用同一套验签代码校验，发布后做线上下载完整校验与安装版真实检查更新，覆盖「生成 → 上传 → GitHub 302 链路 → 应用验签解析」全链路；把 key id 校验前置，避免用错私钥签出无法验证的清单。
- **影响 / 边界**：`.agent/`、`AGENTS.md`、`PROJECT_SPEC.md` 等内部文档随仓库公开（含本机路径与内部验收记录，已确认无私钥 / 口令 / token）；发布脚本以本机已安装的 `node_modules/@tauri-apps/cli`、`curl`、`git` 为前提；无 Authenticode 代码签名仍为已知限制；应用检查更新依赖 Windows 系统代理（reqwest `system-proxy`）访问 GitHub，网络受限时失败并提示错误（I-037）。
- **验证**：发布前临时单测（已还原）通过 `verify_bytes` / `parse_manifest` / `windows_asset` 校验 `latest.json` 清单签名与安装包签名；`node scripts/publish-release.mjs ... --publish` 成功创建 Release `v0.1.0`（4 资产 `uploaded`，线上下载清单与安装包 SHA-256 / 大小一致）；匿名 API / 网页 / 下载 200 验证通过；0.1.0 安装版经默认端点真实检查更新 **7/7 通过、0 控制台错误、4,541 ms**（`p5-003/release/verify-release.json`：应用 up_to_date、核心「更新源未提供核心更新信息」、设置页展示正常）；`cleanup.mjs` `CLEANUP OK` 数据还原；提交 `58b0e51`、`a185fd1` 已推送。

## D-049 · 2026-12-28 · P5-004 崩溃日志：`<app_data>/logs/crash.log` JSONL + 脱敏限额轮转、panic hook / 启动失败 / 核心异常退出 / 前端上报、错误边界 + 静态回退页、诊断导出 `[崩溃与稳定性]`、`all` 重置清 `logs/`

- **背景**：闪退、启动失败、核心意外退出与 WebView 前端白屏需要可追溯的本地记录，且不能泄露凭据 / 用户路径，也不能因日志写盘失败或异常本身再次崩溃。
- **决策**：
  - **存储**：`<app_data>/logs/crash.log` JSON Lines（`CrashRecord`：`timestampMs/kind/source/appVersion/summary/location/detail`，camelCase，白名单序列化）；单文件超过 512 KiB 时轮转为 `crash.log.1`，仅保留 1 份（先删旧备份再 rename）；单条 ≤32 KiB，`summary` ≤400（单行化）/ `location` ≤240 / `detail` ≤3000 字符；读取上限 4 MiB。写入前 `sanitize_log_line`（去 ANSI、凭据键值 / URL 凭据 / Bearer 脱敏）再截断，读取时 `normalize_record` 再做一次幂等脱敏，手改 / 旧文件同样安全。
  - **记录来源与时机**：Rust panic hook 在辅助模式分支之后、`tauri::Builder` 之前安装（辅助模式不安装，避免卸载清理 / 提权 helper 写用户数据目录）；`PANIC_RECORDING` 原子标记防重入，`WRITE_LOCK.try_lock()` 非阻塞（panic 期间不阻塞）；`set_runtime_base_dir` 由 `setup` 登记运行期数据目录，未登记时核心退出不写。启动失败：数据目录解析失败写默认目录、`Database::open` 失败写 `startup_failure`（`location = "启动阶段：open_database"`）；**记录后打印可读错误并以退出码 1 结束，不返回 `setup` Err**（否则 Tauri 触发 setup panic 又被 panic hook 记为 `rust_panic`，一次失败两条记录）。核心异常退出：`mihomo/process.rs::finish_process` 仅在非用户主动停止时写 `core_unexpected_exit`，`detail` 含「退出码：…」与脱敏后的退出前最近核心日志；手动 `stop_mihomo` 不写。
  - **前端上报**：全局 `error` → `frontend_error`、`unhandledrejection` → `frontend_rejection`、错误边界 → `frontend_render_error`、bootstrap 挂载 / 渲染失败 → `frontend_bootstrap_error`（source `webview`）。后端 `FrontendRateLimiter`：同 `kind|summary` 10 秒内去重、单会话 20 条上限、非法类型 / 空消息拒绝、`clear_logs` 重置；前端侧另有 10 s 去重 + 30 条轻量上限，发送失败静默（日志上报失败不影响应用）。
  - **界面兜底**：`ErrorBoundary`（「界面渲染出现异常」可重试渲染 / 重新加载）包裹 `App`；根路由 `errorElement = RouteErrorBoundary`（「页面渲染出现异常」并上报 `frontend_render_error`）；`main.tsx` 中 `#root` 缺失或 `createRoot().render` 抛错时上报 `bootstrap_error` 并渲染不依赖 React / 样式的静态回退页（`#root` 缺失时挂到 `document.body` 下 `div#lanbridge-bootstrap-fallback`，含 `data-testid="bootstrap-fallback"` / `[data-bootstrap-message]`），**不再重新抛出**（避免被全局 `error` 监听重复记录为 `frontend_error`）。
  - **展示 / 诊断 / 重置**：日志页「崩溃与稳定性」区块（`get_crash_log_report`，默认 50 / 上限 200，时间倒序、`truncated` / `invalidLines` / `readError`）；清空需二次确认（8 秒自动收起），`clear_crash_log` 同时重置限流器；区块按设计不自动轮询（进入页面 / 点击刷新时读取）。`export_diagnostics` 第 10 段 `[崩溃与稳定性]`：路径替换 `%USERPROFILE%`、计数、类型 / 来源中文标签、最近 10 条（详情单行 + 脱敏 + 截断 300 字）。`reset_app_data("all")` 删除 `logs/`，`config` 保留。
- **理由**：JSONL 追加写 + 单备份轮转实现简单、崩溃时低风险；写前 + 读后双重脱敏保证任何落盘 / 手改内容不外泄；启动失败以退出码 1 结束既避免 Tauri setup panic 造成重复记录，也让用户 / 安装器明确感知启动失败；静态回退页不依赖 React，保证前端框架自身失败时仍有可读界面；后端限流为主、前端限流为辅，防止错误风暴写满日志；不轮询避免日志页持续读盘。
- **影响 / 边界**：详见 I-038 与任务卡 §9（无原生崩溃 Dump、辅助模式不写、限流丢弃不落盘、不自动轮询）；命令 78 → **81**（`get_crash_log_report` / `clear_crash_log` / `record_frontend_crash`）；新增 `crash/` 模块与 `commands/crash.rs`；`maintenance/diagnostics.rs` 段序顺延（核心日志第 11 段、说明第 12 段）；版本保持 0.1.0，新构建已替换交付目录但未重新发布 Release（README 下载表保留已发布 v0.1.0 的校验值并加注说明）。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **372 passed / 0 failed**（新增 9：`crash::tests`）；`pnpm typecheck` / `pnpm build` 通过；真实端到端 **24 / 24 通过、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-004/`）：前端错误 / 拒绝 / 渲染错误 / 启动失败上报与限流、渲染与启动失败回退界面、强杀核心记录与手动停止不记、诊断导出、日志页展示 / 刷新 / 清空二次确认、`config` / `all` 重置、辅助模式不写、损坏数据库启动失败仅记 `startup_failure`；端到端发现并修复 `main.tsx` 重复上报与 `lib.rs` setup panic 重复记录；收尾 `cleanup-report.json` `ok:true`、真实数据 16 / 16 哈希一致；交付包 `LanBridge_0.1.0_x64-setup.exe` 22,874,925 B `9f9a8e2d…c261`、`LanBridge_0.1.0_x64_zh-CN.msi` 33,251,328 B `e162a8d2…3ef63`。

## D-050 · 2026-12-28 · P5-005 配置迁移与升级兼容：`data_version.json` 数据版本标记 + 拒绝降级启动、迁移前备份保留 3 份、`DATA_MIGRATIONS` 步骤表、宽容读取兼容层（`basic_settings` / 高版本链 / 代理状态 / 备份包 `formatVersion`）、诊断导出新增两行

- **背景**：应用发布后需要保证旧数据升级不丢配置、新版本写入的数据不被旧版本误改，并且面对未来字段 / 链路定义 / 代理状态 / 备份包格式演进而旧版本仍能安全读取；`schema_migrations` 已覆盖表结构迁移，但缺少数据版本语义、迁移前备份与配置层的向前兼容策略。
- **决策**：
  - **数据版本标记**：`<app_data>/data_version.json`（`{ dataVersion, schemaVersion, appVersion, updatedAtMs }`，camelCase，反序列化不拒绝未知字段）；`CURRENT_DATA_VERSION = 1`（与 0.1.0 数据布局一致）。启动时在 `Database::open` 之前由 `compat::prepare_startup` 校验：`dataVersion > 1` → `NewerData`，标记不存在之外无法解析 / 取值非法（`dataVersion=0`、`schemaVersion<0`、`appVersion` 空 / >64 字符 / 含控制字符）→ `InvalidMarker`；两者均 `eprintln!` + `exit(1)`，**不写任何数据、不写崩溃日志、不建备份**。`Database::open` 成功后 `compat::finalize_startup` 仅在 `dataVersion` / `schemaVersion` / `appVersion` 与有效标记有差异时原子写回（`.tmp` → rename），否则不重写（重启 `updatedAtMs` 不变）；写失败仅打印不阻断启动。
  - **迁移前备份**：需迁移（存在待执行 schema 迁移或 `dataVersion < 1`）且非全新安装（无标记且无 `lanbridge.db`）时，在 `Database::open` 之前创建 `<app_data>/backups/migrations/pre-migration-<毫秒>/`（同毫秒冲突递增）：复制 `lanbridge.db`（存在 `-wal` / `-shm` 一并复制）与 `custom/override.yaml`（存在才复制），写 `manifest.json`（`fromDataVersion` / `toDataVersion` / `fromSchemaVersion` / `toSchemaVersion` / `appVersion` / `createdAtMs` / `files`）；写失败删除半成品目录并中止启动（`lib.rs` 记 `startup_failure` 阶段 `"data_migration"`）；仅保留最近 3 份（`MAX_MIGRATION_BACKUPS = 3`，按目录名时间戳倒序清理）；全新安装不创建备份目录。`reset_app_data("all")` 清空整个 `backups/`，保留 `data_version.json`。
  - **迁移步骤表**：`DATA_MIGRATIONS: &[DataMigration { to_version, name, apply }]`，按 `to_version` 严格升序；当前仅有 `0001_base` 空操作占位（仅补写标记）；执行器 `run_data_migrations_until` 从 `max(标记数据版本, 0)` 起逐步执行，失败即停并返回 `MigrationFailed { step, message }`；每个步骤必须幂等。数据库 schema 迁移仍由内嵌 SQL + `Database::open` 事务完成（`migrations.rs` 新增 `latest_supported_version` / `applied_schema_version` / `pending_versions` 供启动检查复用）。
  - **兼容层——宽容读取，不改写旧记录**：`basic_settings` 用 `parse_stored_settings`（顶层非对象 → 无效；`closeBehavior` 缺失 / `null` → 默认 `exit`；未知字段忽略；非法值 → 无效回退默认；**不回写原始记录**）；`save_basic_settings` 仍写严格 `BasicSettings`（`deny_unknown_fields`）；`update_settings` 既有 `#[serde(default)]` 保持，补回归测试。链 `chain_configs.config_json` 严格解析失败且原始 `version > 1` → 跳过并在 `ChainState.unsupportedChains` 上报 `UnsupportedChain { id, name, version, reason }`（原因含「链路由更新版本的 LanBridge 写入（定义版本 N，当前仅支持版本 1）」与升级提示，不暴露原始 JSON / 节点名 / 未知字段），`replace_chain_configs` 在事务内原样保留不可解析行（不删除不覆盖），运行配置合成不使用它们；链路页展示警告块（`chain-unsupported-warning`）。`system_proxy_state.json` 原始 `version > 1` → `UnsupportedVersion`：`status` 为 `managedByApp=true, conflict=true, canEnable=false, canDisable=false` + 升级说明；`enable` / `disable` / 恢复 / 启动恢复均返回 `UnsupportedVersion` 且不改注册表、不删文件；只有 `forget_system_proxy_management` 可显式放弃接管。配置备份包先校验原始 `formatVersion`：`>1` 提示由更新版本创建并请升级应用，`<1` 提示不支持，缺失 / 非整数提示缺少有效格式版本；`formatVersion == 1` 再解析结构，`basic_settings` 用宽容解析（带未知字段的 v1 备份可恢复且原文入库）。
  - **诊断与重置**：`export_diagnostics` 的 `[应用数据]` 段新增「数据版本：N（本版本支持最高 1）」「迁移前备份：N 份（最多保留 3 份）」（位于「数据库 schema 版本」之后、「配置备份版本」之前）；`reset_app_data("all")` 随 `backups/` 清空迁移前备份，`config` 不触碰 `backups/`；`reset` 后 `finalize_startup` 不重写标记。
  - **不改变**：`custom/override.yaml`、`core_state.json`、`logs/crash.log`、数据库 schema（版本 5）与 `CHAIN_DEFINITION_VERSION = 1`；IPC 命令保持 81 个（未新增命令）。
- **理由**：在数据库打开之前完成版本判定与备份，避免旧版本 / 异常标记在打开阶段就改写新版本数据；「未知字段忽略 + 缺失用默认 + 原始记录不改写」让旧版本可以安全读取新版本写入的配置而不破坏未来版本的数据；对无法安全解释的结构化数据（高版本链、高版本代理状态、高版本备份包）选择跳过并保留 / 拒绝并提示，而非猜测或丢弃；迁移前备份独立于配置备份版本目录（`backups/migrations/`），只在真正需要迁移时创建且限制 3 份，避免全新安装与常规升级占用磁盘。
- **影响 / 边界**：详见 I-039、I-040 与任务卡 §9（`dataVersion > 1` 拒绝启动；高版本链不可管理；高版本代理状态仅可放弃接管；高版本备份包拒绝恢复；`DATA_MIGRATIONS` 目前仅占位；迁移前备份无界面恢复入口；导入的 v1 备份包不自动迁移）。构建 / 验收注意：安装器默认会按注册表旧安装位置覆盖升级，真实端到端若本机已有真实安装须 `/D=` 指定独立目录并在收尾还原注册表 / 快捷方式。
- **验证**：`cargo check --lib` 0 warning；`cargo test --lib` **384 passed / 0 failed**（新增 12：`compat::tests` 8、`basic::service` 1、`database::chains` 1、`system::proxy` 1、`maintenance::restore` 1）；`pnpm check:version` / `pnpm typecheck` / `pnpm build` 通过；真实端到端 **39 / 39 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-005/`）；首轮 `F2` / `F3` 发现并修复 `lib.rs` `InvalidMarker` 文案缺少上下文（统一使用 `StartupError` `Display`）；收尾 `cleanup-report.json` `ok:true`、真实数据 15 / 15 哈希一致、`real-install-restore-report.json` `ok:true`；交付包 `LanBridge_0.1.0_x64-setup.exe` 22,900,422 B `e7c58828…4cf81cf`、`LanBridge_0.1.0_x64_zh-CN.msi` 33,280,000 B `5e09de23…057f5d0`。

## D-051 · 2026-12-29 · P5-006 安全审查：capabilities 收窄到事件监听、更新重定向防 HTTPS 降级、版本号字符白名单、CSP 增补，依赖公告与残余风险接受

- **背景**：P5 发布前需要一次覆盖 IPC 权限、CSP、凭据与脱敏、更新供应链、依赖与安装残留的安全审查，并在不改变功能与命令数的前提下修复可加固项。
- **决策**：
  - **F-1 capabilities 最小化**：`capabilities/default.json` 的 `permissions` 由 `["core:default"]` 改为 `["core:event:allow-listen", "core:event:allow-unlisten"]`。前端唯一使用的 core API 是 `@tauri-apps/api/event` 的 `listen`（卸载时 `unlisten`）；其余业务全部调用应用自定义 IPC 命令（自定义命令不受 capabilities 限制，但每条命令内部校验入参与路径）。不开放 window / webview / path / app / image / resources / menu / tray 等默认权限。
  - **F-2 更新重定向策略**：`update/manifest.rs::build_client` 使用 `Policy::custom`：重定向次数上限 5，且每次目标必须通过 `validate_redirect_target`（仅 `https` 或回环 `http`，回环判定复用 `is_loopback_host`）；拒绝 HTTPS → 远程 HTTP 降级、ftp / file 与伪造回环域名。保留回环 HTTP 供本地发布验收（P5-003 e2e 使用 `http://127.0.0.1`）。
  - **F-3 版本号白名单**：`manifest::is_safe_version_text` 限定 `[A-Za-z0-9.+-]` 且 ≤64 字符；`validate_version_string` 与 `CoreRelease::validate` 复用（纵深防御：即使签名清单被误填异常版本号也不会进入 `updates/app` 暂存文件名）。
  - **F-4 CSP 增补**：生产 `csp` 追加 `object-src 'none'; base-uri 'self'; frame-ancestors 'none'`；保持 `default-src 'self'`、`style-src` 的 `'unsafe-inline'`（React 内联样式所需）、`connect-src 'self' ipc: http://ipc.localhost`；不加 `'unsafe-eval'`、不为脚本开放 `'unsafe-inline'`（Tauri 注入的启动脚本由构建期哈希放行）。
  - **依赖与残余风险接受**：`RUSTSEC-2024-0449`（`unsafe-libyaml 0.2.11` unmaintained，经 `serde_yaml_ng 0.10.0`）记录 I-041 接受（无 CVE，解析输入均为本机用户导入内容，进程为普通用户权限），后续评估替换 YAML 解析器；订阅 `http://` 允许带来的明文令牌风险记录 I-042 并在 README / 错误提示提示使用 HTTPS；未做 Authenticode 签名记录 I-043（SmartScreen / UAC 未知发布者，更新链路由 Minisign + SHA-256 保障）。
  - **不做**：不改数据库 schema（5）、不改 IPC 命令数（81）、不改版本号（0.1.0）、不更换 YAML 解析依赖、不引入代码签名证书、不重新发布 GitHub Release `v0.1.0`。
- **理由**：审查确认当前架构（无插件 + 81 条校验命令 + 内置公钥验签）无远程可利用的高危 / 中危问题；上述 4 项以极小代码面进一步缩小 WebView 权限面、关闭更新链路唯一的协议降级缺口、消除版本号进入本地路径的可能、补齐 CSP 防御指令；其余风险要么依赖系统级信任根（代码签名）或较大依赖迁移，记录为已知边界更合适。
- **影响 / 边界**：前端若后续新增 `getCurrentWindow()` 等 core API 调用需同步在 `capabilities/default.json` 增补对应权限（当前无）；更新若改用本地 HTTP 测试需使用回环地址；高版本 / 旧版数据兼容不受影响；已知边界见 I-041 ~ I-043、I-010、I-030、I-035。
- **验证**：`cargo test --lib` **386 passed / 0 failed**（新增 2：`update::manifest::tests::rejects_version_tokens_with_path_or_unusual_characters`、`redirect_targets_must_stay_https_or_loopback`；首轮 384 passed / 2 failed 为 I-019 既有偶发，重跑通过）；`cargo check --lib` 0 warning；`pnpm check:version` / `typecheck` / `build` 通过；`pnpm tauri build` exit 0；`pnpm audit` 0 漏洞（174 包）；OSV 442 包 1 条 informational；真实运行冒烟 **8 / 8 通过、0 控制台错误、`restore.ok=true`**（`p5-006/smoke-report.json`：全新数据启动、listen / unlisten 可用、4 个未授权 core 命令被 ACL 拒绝、自定义 IPC 正常、CSP 响应头四条关键指令且内联 / data: 脚本被拦截、数据标记正确、无 `crash.log`、系统代理不变；真实 AppData 15 / 15 哈希一致、Local 1036 文件一致）。

## D-052 · 2026-12-29 · P5 整体验收：以交付包最终构建做跨阶段端到端验收，发布验收清单 15/15，Windows 10 实测 / Windows 11 说明，不重新打包与不重新发布 Release

- **背景**：P5-001 ~ P5-006 均已完成，需要在发布前做一次跨六张任务卡的整体验收：确认文档 / 任务卡 / 审查报告一致，确认自动化基线，并用**交付目录中的最终安装包**在真实桌面会话跑通「安装 → 运行 → 配置 → 代理接管 → 退出恢复 → 升级 → 旧数据迁移 → 崩溃诊断 → 更新验签 → 卸载 / 重装 / 删除数据卸载」，同时逐项核对 `PROJECT_SPEC.md` §12 发布验收清单。
- **决策**：
  - **验收对象**：直接使用 `package/` 中 P5-006 最终构建（setup 22,897,827 B `6cb30a46…c8576f0`、MSI 33,275,904 B `a567f5d0…415f92b`），**不重新打包**；验收期间不改业务代码（本轮未发现业务缺陷）。
  - **不重新发布 Release**：GitHub Release `v0.1.0` 保持 P5-003 构建（README 已注明 main 含未发布改进与最终构建哈希去向）；后续发版按 `README.md`「发布版本」重新生成资产并更新校验值。
  - **验收环境与隔离**：Windows 10 专业版 10.0.19045；NSIS `currentUser` 静默安装到 `C:\Users\Administrator\AppData\Local\LanBridge`（`/S /D=`）；真实用户数据逐文件 SHA-256 备份并原名暂存（Roaming 15 文件 / Local 1,036 文件），测试后还原并核对；真实安装基线为「`E:\LanBridge` 不存在」，验收后核对保持不存在；用户 Clash 进程不触碰。
  - **端到端范围**：21 项（A 基线、B 安装、C 首次运行与安全探测 / 配置 / 核心与系统代理、D 运行中退出、E 覆盖安装与旧库 v2→v5 迁移、F 崩溃记录 / 诊断导出 / 清空、G 更新清单验签拒绝与发现、H 运行中卸载 / 重装复用 / 删除数据卸载、Z 最终基线与 0 控制台错误）。不重跑 MSI 端到端与 P5-003 应用 / 核心下载替换全链路（由 P5-002 / P5-003 任务卡证据覆盖，相关代码自 P5-006 后未变更）。
  - **平台口径**：Windows 10 实测，Windows 11 依 Tauri 2 / WebView2 / NSIS 同源框架与未变更的公开接口作**说明性兼容**，登记 I-044（OPEN 提示），建议后续在 Windows 11 补测，不阻断发布。
  - **验收判定**：P5-001 ~ P5-006 任务卡 / 审查报告 / 实际结果 / `.agent` 文档一致；自动化基线通过；端到端 21/21、0 控制台错误、无 FATAL；§12 清单 15/15；PL 清理还原 `CLEANUP OK`。
- **理由**：用最终交付包而非重构建验收，才能覆盖用户实际拿到的二进制；不重新打包 / 不重新发布避免在无代码变更时产生与 Release 资产不一致的新校验值；把 Windows 11 明确定位为说明性兼容并登记问题，比不说明更诚实且符合 `PROJECT_SPEC.md` §12 口径。
- **影响 / 边界**：本轮无代码变更、无新命令 / schema 变更（81 命令、schema 5、数据版本 1 不变）；遗留 I-044 与既有 I-035、I-039 ~ I-043 均为已记录边界 / 接受项；GitHub Release `v0.1.0` 仍为 P5-003 构建；后续发版时交付包内容与 Release 需同步更新。
- **验证**：`pnpm check:version` / `typecheck` / `build` 通过；`cargo check --lib` 0 warning；`cargo test --lib` **386 passed / 0 failed**（31.30 s）；端到端 **21 / 21 通过、0 控制台错误、无 FATAL**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-accept/results.json`、`logs/e2e-round2.log`、截图 `01-ui-dashboard-fresh.png` / `02-ui-settings-configured.png`；2 轮，首轮失败均为脚本自身问题）；发布验收清单 **15 / 15**（任务卡对照表）；`cleanup-report.json` `ok:true`（`CLEANUP OK hashes=true backupCopy=true proxy=true run=true startupApproved=true userProcs=true`；真实 Roaming 15 / 15 哈希一致、Local 1,036 文件一致、代理 / 注册表 / 快捷方式 / 进程 / 端口无残留、Clash 进程完好）。

## D-053 · 2026-12-29 · 发布 v0.1.1：以 P5 最终代码发布新版本、侧边栏版本号改为读取后端、README 下载表切到 v0.1.1、MSI 上传超时用 `--replace` 重试

- **背景**：P5 整体验收完成且交付包已验证；GitHub Release `v0.1.0` 仍停留在 P5-003 构建，缺少 P5-004（崩溃日志与稳定诊断）、P5-005（配置迁移与升级兼容）、P5-006（安全加固）。需要按验收结论发布 `v0.1.1`。
- **决策**：
  - **版本**：三处版本号 `0.1.0 → 0.1.1`（`package.json` / `src-tauri/tauri.conf.json` / `src-tauri/Cargo.toml`，`src-tauri/Cargo.lock` 同步），tag `v0.1.1`。
  - **发布前修正**：`Sidebar.tsx` 底部版本号为硬编码 `v0.1.0`，升级后展示会滞后 → 改为读取 `useAppInfo()` 的 `version`（未加载时显示 `—`）。这是 v0.1.1 唯一产品代码改动（4 行），不改变 IPC、schema、数据版本。
  - **发布内容**：`release-notes/v0.1.1.md` 作为 Release 正文（本版本更新、下载与 SHA-256、已知限制）；`README.md` 当前版本 / 下载表 / 说明切到 `v0.1.1`；`latest.json` 的 `notes` 为「v0.1.1：崩溃日志与稳定诊断、配置迁移与升级兼容、安全加固与侧边栏版本号修正」；不包含核心在线更新清单（`--core` 未提供，核心保持随包 Mihomo v1.19.35）。
  - **发布流程**：`pnpm tauri build`（NSIS + MSI）→ 更新 `package/` 与 `SHA256SUMS.txt` → 真实运行冒烟（`release-0.1.1/smoke.mjs`，8/8）→ 提交并推送（发布脚本要求工作区干净且 `HEAD == origin/main`）→ `node scripts/publish-release.mjs --notes … --notes-file release-notes/v0.1.1.md --extra-asset <MSI> --publish --proxy http://127.0.0.1:7897`。
  - **上传重试**：首轮上传 MSI（33.3 MB）经代理时 GitHub 返回 HTTP 408「Upload body timed out due to inactivity」，Release 已创建且 setup 已上传 → 使用 `--replace` 重跑（更新正文、删除并重传 4 资产）成功；脚本本身未改。
  - **不做**：不改功能 / IPC 命令数（81）/ schema（5）/ 数据版本（1）；不做 Authenticode 签名（I-043 仍开放）；不删除 `v0.1.0` Release 与其资产（保留历史版本）；未重跑安装级端到端（产品改动仅 Sidebar 展示 + 版本号，以冒烟 8/8 与构建版本资源核验覆盖）。
- **理由**：用户实际拿到的是 Release 资产，v0.1.1 必须由当前 main（含 P5 全部改进）构建；发布前修掉可见的版本号硬编码，避免新版本界面显示旧版本号；保留 v0.1.0 便于回退与对照。
- **影响 / 边界**：发布后默认更新端点 `releases/latest/download/latest.json` 指向 v0.1.1，0.1.0 应用「检查更新」将发现 `v0.1.1` 并可按既有流程下载 / 验签 / 安装；核心更新仍为「更新源未提供核心更新信息」。因签名私钥仍为本机离线 `p5-003/keys/updater.key`（与内置公钥 key id `ce7a9ee38596fe70` 匹配），后续发版沿用同一密钥。
- **验证**：`pnpm check:version` 0.1.1 / `typecheck` / `build` / `cargo check --lib` 0 warning / `cargo test --lib` **386 passed**（前两轮 I-019 与 panic hook 并发锁偶发，第三轮全量通过；日志 `release-0.1.1/logs/`）；`pnpm tauri build` exit 0；`FileVersion 0.1.1` / `ProductVersion 0.1.1`；冒烟 **8 / 8**（`restoreOk=true`）；发布脚本 `--replace` 成功（`PUBLISH_EXIT=0`，4 资产 + 线上校验通过）；独立匿名校验 **6 / 6**（`verify-release.json`）；发布提交 `06ef50e`，工作区干净。

## D-054 · 2026-12-29 · I-035：MSI 通过 WiX 片段自定义动作补齐卸载清理与「删除应用数据」（`REMOVEAPPDATA=1`），以 `ComponentGroupRef` 链接片段，辅助模式新增 `--remove-app-data` 与 `--log-temp`

- **背景**：Tauri 生成的 perMachine MSI 无任何卸载 / 升级生命周期钩子：卸载后 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\LanBridge` 与 `StartupApproved\Run\LanBridge` 残留，运行中卸载不恢复系统代理、不停止核心，且没有删除应用数据选项（I-035）。P5-002 曾决定不改 MSI 模板、仅记录边界；本轮在辅助模式与 WiX 片段层面补齐，不引入新依赖、不改版本号与已发布交付包。
- **决策**：
  - **辅助模式**：`lanbridge.exe --installer-cleanup` 新增 `--remove-app-data`（在停止实例 → `startup_recovery` / `clear_tun_on_exit` → 清理开机启动之后，删除 `%APPDATA%\com.lanbridge.desktop` 与 `%LOCALAPPDATA%\com.lanbridge.desktop`，范围与 NSIS `/DELETEAPPDATA` 一致；`NotFound` 视为成功、单个失败不阻断其余并汇总报错，退出码 0/1）；新增 `--log-temp`（写 `%TEMP%\LanBridge-installer-cleanup.log`），因 MSI deferred 自定义动作不展开 `[TEMP]` / `[APPDATA]` 等属性，`--log-file` 由 NSIS 钩子继续使用。
  - **MSI 自定义动作**（`src-tauri/wix/lifecycle.wxs`，WiX 3.14.1 schema，由 `bundle.windows.wix.fragmentPaths` 引入）：`Property REMOVEAPPDATA`（`Secure="yes"`）；3 个 deferred、`Impersonate="yes"`、`Return="ignore"`、`FileKey="Path"` 的自定义动作（`--installer-cleanup --log-temp`、`--purge-autostart --log-temp`、`--remove-app-data --log-temp`），序列 `After="InstallInitialize"`，条件依次 `REMOVE~="ALL"`、`REMOVE~="ALL" AND NOT UPGRADINGPRODUCTCODE`、`REMOVE~="ALL" AND NOT UPGRADINGPRODUCTCODE AND REMOVEAPPDATA="1"`。升级（major upgrade 旧产品卸载）满足 `UPGRADINGPRODUCTCODE`，不执行清理，保留用户数据与开机启动。
  - **片段链接**：仅 `fragmentPaths` 时 candle 会编译片段但 light 丢弃未被引用的内容；片段内提供 `ComponentGroup LanBridgeMsiLifecycle`（唯一组件 `LanBridgeMsiLifecycleMarker`，`HKLM\Software\LanBridge\LanBridge` 的 `Lifecycle Component=1` 为 KeyPath，入库 `INSTALLDIR`）并在 `tauri.conf.json` 用 `componentGroupRefs: ["LanBridgeMsiLifecycle"]` 引用；该注册值卸载时由 MSI 组件移除，`HKLM\Software\LanBridge` 空键随之清理。
  - **默认保留数据**：MSI 不提供图形界面复选框；删除数据通过公开属性 `msiexec /x <msi> /qn REMOVEAPPDATA=1`（或命令行 `REMOVEAPPDATA=1`）。`README` 同步说明，仍推荐 NSIS 作为日常分发格式（应用内自动更新按 NSIS 设计）。
  - **不做**：不改 NSIS 模板 / 钩子语义；不改版本号（保持 0.1.1）；不替换 `package/` 已发布 v0.1.1 交付包、不改 GitHub Release `v0.1.1`（新构建作为下一版本候选）；不实现 MSI 自定义卸载 UI 复选框。
- **理由**：用 `FileKey="Path"` 直接执行已安装的 `lanbridge.exe` 复用既有辅助模式（停止实例 / 恢复代理 / 清 TUN / 清开机启动 / 删数据），不新增二进制、不新增加固件依赖；用 `UPGRADINGPRODUCTCODE` 区分真卸载与升级，避免升级时误删用户开机启动；用 `--log-temp` 绕开 deferred 动作属性不展开的平台限制，让 MSI 与 NSIS 日志落到同一 `%TEMP%` 便于排查与验收；`ComponentGroupRef` 是让 WiX 片段进入 Tauri 构建链的最小侵入方式。
- **影响 / 边界**：MSI 卸载 / 升级行为与 NSIS 对齐（运行中卸载经 Restart Manager 先关闭应用、辅助模式步骤 4 `startup_recovery` 恢复代理并清 TUN；此时 `signaled=false` 属正常）；日志写入 `%TEMP%\LanBridge-installer-cleanup.log`（每次调用追加，含 `purge_autostart` / `remove_app_data` / `signaled` / `result`）；新 MSI 增加一个 HKLM 注册值（卸载自动移除，不新增命令 / schema / 数据版本变更）；新行为仅在下一次发布构建中交付给用户。
- **验证**：`cargo test --lib` **387 passed / 0 failed**（`i-035/logs/cargo-test-r4.log`；第 3 轮 4 个失败为 panic hook / 回环 stub 高并发偶发，重跑通过）；`cargo check --lib` 0 warning；`pnpm check:version` / `typecheck` / `build` 通过；`pnpm tauri build` exit 0（MSI 33,284,096 B `8f0cf24c…c5f0`、NSIS 22,903,599 B `913d11ae…0a2`，MSI 内嵌 exe `9bbb758f…1f80`）；dark 反编译核对 3 个自定义动作（`--log-temp`）、`REMOVEAPPDATA`、3 条序列与 `LanBridgeMsiLifecycleMarker`；真实端到端 **13 / 13 PASS、0 控制台错误、无 FATAL**（`i-035/results.json` / `logs/e2e-round3.log`：运行中卸载 / 默认卸载 / `REMOVEAPPDATA=1` / 旧版 v0.1.1 MSI→新 MSI 升级 / NSIS 回归 / 最终基线）；`cleanup.mjs` `CLEANUP OK`（真实 Roaming 15/15 文件哈希一致、Local 恢复、代理与注册表回基线、Clash 进程完好）。

## D-055 · 2026-12-29 · 刷新 `v0.1.1` Release 的 MSI 资产为含 I-035 修复的最新构建（仅替换 MSI；setup / 更新清单 / 版本号不变；`tag v0.1.1` 前移）

- **背景**：I-035 修复已提交 `f0bda10` 并产出新 MSI（33,284,096 B `8f0cf24c…c5f0`，已通过 13 / 13 真实端到端与旧版 v0.1.1 MSI → 新 MSI 升级验证），但已发布 `v0.1.1` 的 MSI 仍是不含卸载清理 / `REMOVEAPPDATA=1` 的旧构建（33,275,904 B `bc9c4b22…9bd0b`）。用户要求把 `v0.1.1` 的 MSI 升级到最新版。更新签名私钥口令不落盘（`LANBRIDGE_UPDATER_KEY_PASSWORD` 为离线口令），无法用 `publish-release.mjs --replace` 重签 `latest.json`；而 `latest.json` 指向 NSIS `setup.exe`，本不应随 MSI 变化。
- **决策**：
  - **仅替换 MSI 资产**：删除 GitHub Release `v0.1.1` 的旧 `LanBridge_0.1.1_x64_zh-CN.msi`，上传新构建（SHA-256 `8f0cf24c98afdd9562663eb1af2e955682e5ef710aa9a755288301f9a6d7c5f0`，33,284,096 B）；`LanBridge_0.1.1_x64-setup.exe`（22,904,355 B `a0b8b593…db9c9`）、`latest.json`（`67535b25…`）、`latest.json.sig`（`5c9fde8a…`）保持原字节与上传时间不变，应用内自动更新链路不受影响。
  - **正文与文档同步**：更新 Release 正文（MSI 行大小 / SHA-256、MSI 卸载清理与 `REMOVEAPPDATA=1` 说明、已知限制）与 `release-notes/v0.1.1.md` 保持一致；`README.md` 下载表、数据位置、验收记录与已知限制同步更新。
  - **交付目录同步**：`package/LanBridge_0.1.1_x64_zh-CN.msi` 与 `SHA256SUMS.txt`、`dist-release/v0.1.1/`（MSI 副本、`release-meta.json`、`release-body.md`）更新为新 MSI；`setup.exe` 与清单不变。
  - **版本号不变**：仍为 0.1.1（三处版本号、`Cargo.lock` 均未改）；本 MSI 使用 i-035 已验证的同一构建产物字节，不重新构建。新 NSIS（22,903,599 B `913d11ae…0a2`，仅辅助模式新增参数、NSIS 行为无差异）不发布，待下一版本随发布流程统一构建。
  - **标签**：轻量标签 `v0.1.1` 从 `06ef50e` 前移到包含 I-035 代码与本记录的提交，使 Release 标签源码与 MSI 内容一致。
- **理由**：只替换 MSI 是满足「v0.1.1 的 MSI 升级到含 I-035 修复的最新构建」的最小改动；避免重新签名清单造成 0.1.0 → 0.1.1 自动更新的无意义字节变化，也不需要离线私钥口令；同版本 MSI 覆盖安装（major upgrade）已在 S3 实测通过。
- **影响 / 边界**：已下载旧 `v0.1.1` MSI 的用户需重新下载（Release 的 MSI 摘要已变化，旧哈希 `bc9c4b22…` 失效）；`v0.1.1` 新 MSI 覆盖安装旧版会保留数据与开机启动并替换为含生命周期动作的版本；本记录之后 `v0.1.1` 的 MSI 与 NSIS 构建来源不同（MSI = `f0bda10` 代码构建，NSIS = `06ef50e` 代码构建），下一版本发布将恢复一致。
- **验证**：Release 线上 `LanBridge_0.1.1_x64_zh-CN.msi` 为 33,284,096 B、`sha256:8f0cf24c…c5f0`、`state=uploaded`；setup / `latest.json` / `.sig` 大小与摘要不变；匿名下载新 MSI 完整比对 SHA-256 与大小一致；`releases/latest` 仍为 `v0.1.1`；Release 正文与 `release-notes/v0.1.1.md` 一致；`tag v0.1.1` 指向最新提交；`package/` 与线上摘要一致；`release-0.1.1/verify-release.json` **7 / 7**。
