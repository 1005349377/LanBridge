# 问题与风险清单

> 状态：OPEN / MITIGATED / CLOSED。新问题追加在"当前问题"；已解决项移入"已关闭"。

## 当前问题

### ~~I-001 · 阻塞 P0 验收~~ → 已关闭（2026-12-22）

- 用户已手动安装 Visual Studio 生成工具 2022（17.14.47），安装路径 `D:\mvs\buildtools`；MSVC 14.44.35207 + Windows SDK 10.0.26100 就绪。
- 复验结果：`cargo check` 通过（2m31s，0 error）；`cargo build` 链接成功；`pnpm tauri dev` 窗口启动。详见"已关闭"。
- 经验：安装路径不在默认 `C:\Program Files` 时无需额外配置，rustc / cc crate 通过 vswhere 枚举实例自动发现；Git Bash 的 `/usr/bin/link.exe` 未造成冲突。

### I-002 · OPEN（低）· crates.io 直连下载超时

- **现象**：`cargo check` / `pnpm tauri dev` 直接访问 `static.crates.io` 时大量 `spurious network error: transfer too slow` 超时。
- **临时处置**：已在用户级 `~/.cargo/config.toml` 配置 `source.crates-io.replace-with = "rsproxy-sparse"`（`sparse+https://rsproxy.cn/index/`），依赖已完整下载到本机 registry 缓存，`Cargo.lock` 已生成。
- **风险**：更换机器/CI 时如网络正常无需该配置；该配置不在仓库内，需要在 `README`/交接中说明。可选择在项目 `.cargo/config.toml` 固化（待决策，未擅自添加）。

### I-003 · CLOSED（2026-12-22）· `pnpm tauri dev` 运行时验证

- 验证方式：启动 `pnpm tauri dev` 后检查进程与窗口状态。
  - Vite 开发服务 `http://localhost:1420` 返回 200，页面标题/根节点正常返回。
  - `lanbridge.exe` 进程存活、`Responding=True`、`MainWindowTitle=LanBridge`、工作集约 73 MB，WebView2 子进程 6 个，说明 WebView 正常初始化并加载页面。
- 备注：当前会话的截图 API 被安全策略拦截，未对渲染像素做逐一确认；界面视觉细节请用户在窗口中目视确认。`devCsp` 未观察到阻断 HMR/IPC 的现象。

### I-004 · OPEN（低）· shadcn CLI 生成的 `cn` 导入路径错误

- **现象**：`components.json` 的 `aliases.utils = "@/utils/cn"` 导致 `shadcn add` 生成的组件写成 `import { cn } from "cn"`。P0 已手动修正 8 个组件。
- **后续**：每次新增 shadcn 组件后必须检查并修正；或改为 shadcn 默认的 `src/lib/utils.ts`（与 PROJECT_SPEC 目录结构不一致，暂不采用）。
- **P2-001 补充**：`package.json` / `pnpm-lock.yaml` 中误装的 `cn 0.5.2` 已通过 `pnpm remove cn` 移除（与本问题无关的 CLI 导入路径问题仍待后续新增组件时注意）。

### I-005 · OPEN（提示）· 同时引入了未使用的 shadcn 组件

- `input` 已在 P1-005 日志页（关键词过滤）使用；`scroll-area`、`tooltip` 仍未使用（`tooltip` 需要 `TooltipProvider` 包裹才能使用，尚未挂载）。不影响构建，后续模块按需接入。

### I-006 · CLOSED（2026-12-28）· GitHub Release 直连下载极慢，核心二进制经第三方镜像获取

- **现象**：P1-001 下载 `mihomo-windows-amd64-v1.19.35.zip`（22.4 MB）时，GitHub 直连 180 秒仅 359 KB；多个常见镜像不可用或限速，最终经 `gh-proxy.com` 6 并发分片下载完成。
- **处置**：对 zip 做了完整性校验（`unzip -t` 通过），并固定了内部 exe 的 SHA-256（`ae3ac5ff…`）写入 Rust 常量；解压后再次核对一致。
- **P5-003 关闭**：核心在线更新（`update::download_core_update`）按清单 `core.urls` 顺序回退尝试多镜像，每个候选必须同时通过大小、清单固定的官方 SHA-256 与 `-v` 版本探测（必须等于清单版本）才允许替换；未通过校验的二进制绝不执行（详见 D-047、任务卡 `P5-003-auto-update.md`）。端到端已验证 3 镜像回退（404 → 坏哈希 → 成功）、截断 / 超限 / 哈希不符全部拒绝且原核心不变。默认更新清单端点仍为 GitHub Releases（下载清单本身可能受网络环境限制，属部署配置项，可通过设置页更换为可用镜像 / 自建源）。

### I-007 · CLOSED（2026-12-22）· Sidecar 二进制不入库，改为脚本按固定版本 + SHA-256 下载

- 曾短暂采用 Git LFS（见 decisions D-015），随后用户改为选择 **方案 B：二进制不入库**。已撤销 LFS：
  - 删除 `.gitattributes` 与 `filter.lfs` 配置，`git rm --cached` 移除暂存区中的 exe 条目；`.gitignore` 增加 `src-tauri/binaries/*.exe`。
  - 本机已安装的 git-lfs 3.8.1（PortableGit 内）保留不影响使用，仓库不再依赖它，克隆端无需安装。
- 替代方案：新增 `scripts/fetch-mihomo.ps1`（`pnpm fetch:mihomo`），按固定版本 `v1.19.35` 下载 release zip，校验 zip SHA-256（`802bfedf…`）→ 解压 → 校验 exe SHA-256（`ae3ac5ff…`）→ 放到 `src-tauri/binaries/mihomo-x86_64-pc-windows-msvc.exe`。支持 `-Mirror <代理前缀>`、`-ZipPath <本地 zip>`、`-Force`。
- 验证：脚本对已有有效二进制直接通过；用本地缓存 zip 重新解压到临时目标校验一致；错误 zip 被 SHA-256 拒绝（exit 1）。
- 注意：克隆仓库后、首次 `pnpm tauri dev` / 打包前需先运行一次 `pnpm fetch:mihomo`（二进制当前仍保留在本机磁盘上）。

### I-008 · CLOSED（2026-12-22）· 仓库已提交并推送至 GitHub

- **身份/远程**：仓库级 `user.name=黎振宇`、`user.email=1005349377@qq.com`；`origin = https://github.com/1005349377/LanBridge.git`（GitHub 空仓库，推送时确认存在且需认证）。
- **提交**：`fbaffba chore: P0 初始化与 P1-001/P1-002 Mihomo 核心集成基础`（102 文件，不含 exe）、`67a83b2 docs: 记录首次提交完成与推送受阻`；`git push -u origin main` 成功，远端 `refs/heads/main = 67a83b2`。
- **网络说明**：会话沙盒环境对 `github.com` 直连超时、会话代理（50423）报 502；改用本机常驻 Clash 代理 `http://127.0.0.1:7897`（`git -c http.proxy=... -c http.version=HTTP/1.1`）后推送成功（约 10 s）。该代理为一次性命令行参数，未写入仓库配置。
- **凭据**：用户在浏览器完成 GitHub 认证（"Authentication Succeeded"），Git Credential Manager 已保存凭据。

### I-009 · OPEN（低）· `stop_mihomo` 为强制终止，未实现优雅关闭

- **现状**：`src-tauri/src/mihomo/process.rs` 的 `stop()` 使用 `Child::kill()`（Windows `TerminateProcess`）+ `wait()`，退出码通常为 1；通过 `unexpected=false` 标记为手动停止。
- **原因**：Windows 无窗口控制台子进程缺少可靠关闭信号通道，详见 D-020。
- **影响**：当前未启用系统代理/TUN，强杀无系统级残留；P1-004 Controller API 无 shutdown 端点。
- **后续**：若 P2 启用系统代理后需要确保退出前恢复系统设置，应先在应用层恢复代理再终止子进程，或设计独立的优雅关闭通道。
- **P2-004 现状（2026-12-23）**：系统代理恢复已接入应用层：`stop_mihomo` 在终止核心前调用 `restore_before_core_stop()`，`RunEvent::Exit` 在 `shutdown()` 前调用 `restore_on_exit()`（仅注册表仍等于本应用写入值时恢复，外部修改不覆盖）；核心仍为强制终止（退出码 1），优雅关闭通道未实现，I-009 保留 OPEN（影响仅为核心自身缓存 / 落盘状态，不再影响系统代理恢复）。

### I-010 · OPEN（低）· Mihomo 运行配置中的 Controller Secret 为明文落盘

- **现状**：`%APPDATA%\com.lanbridge.desktop\mihomo\config.yaml` 中的 `secret` 为 32 位十六进制明文（Mihomo 启动时必须读取，无法直接以 DPAPI 加密该文件）。
- **现有保护**：仅监听 `127.0.0.1`；Secret 不进入 IPC 返回值、错误文本、日志与 SQLite；仅存在于当前用户目录下的运行配置。
- **后续**：P2 接入凭据管理时评估收紧配置文件 ACL（仅当前用户可读写）或启动时使用临时配置/受限句柄，避免长期明文留存。

### I-011 · OPEN（提示）· 日志模块当前仅覆盖核心日志与崩溃 / 稳定性记录

- **现状**：P1-005 落地了 Mihomo 核心 stdout / stderr 的脱敏、内存缓冲（500 条）、落盘（`mihomo/logs/core.log`，2 MiB 轮转保留 1 份）与查询命令；日志页支持关键词过滤、自动刷新与刷新。
- **未实现**：应用日志、系统操作日志、错误日志聚合；日志级别筛选；清空与导出；跨会话历史日志的界面读取（历史文件保留在 `core.log` / `core.log.1`，但查询只读本次会话内存缓冲）。
- **P5-004 更新（2026-12-28）**：日志页新增「崩溃与稳定性」区块，覆盖 Rust panic、启动失败、Mihomo 核心异常退出与 WebView 前端未捕获错误 / 未处理拒绝 / 渲染错误 / 启动失败（脱敏、512 KiB 轮转 1 份、查看 / 展开 / 手动刷新 / 二次确认清空、诊断导出附带最近 10 条）。**仍未实现**：应用操作日志 / 操作审计、日志级别筛选与日志导出（核心日志与崩溃日志分离，崩溃区块不自动轮询）。
- **后续**：接入应用操作日志时补齐该部分，继续统一走 `security::redact` / `crash::sanitize_log_line`。

### I-012 · OPEN（提示）· WorkBuddy 会话沙盒内应用子进程被限制

- **现象**：在 WorkBuddy 会话的工具进程（沙盒）中启动 `lanbridge.exe` 后，应用内所有子进程（`mihomo -v`、`mihomo -t`、`cmd.exe /c echo` 等）均以退出码 5 立即退出且无输出；从桌面会话（Explorer）启动则完全正常。
- **定位**：同参数的 `mihomo` 由独立探针进程或直接命令行启动均正常，说明不是命令参数、配置或应用代码问题；`cargo test --lib` 与桌面会话 CDP 端到端验证均通过（见 D-022 / P1-005）。
- **影响**：仅影响 Agent 在会话沙盒内直接启动应用做启停验证；用户正常双击/从桌面启动不受影响。后续 Agent 验证启停请使用桌面会话启动，或直接以 `cargo test` 覆盖。
- **后续**：若后续自动化测试需要 GUI 级验证，可改用桌面会话启动 + 远程调试，不再依赖会话沙盒内的子进程创建。

### ~~I-013 · 已关闭（2026-12-23）· 订阅 URL 凭据落地 DPAPI，禁止明文入库~~

- **已完成（P2-002）**：`security/credentials.rs` 使用当前用户范围 DPAPI（`CryptProtectData` / `CryptUnprotectData` + `CRYPTPROTECT_UI_FORBIDDEN`）加密完整订阅 URL，密文写入 `<app_data>/secrets/sub-<uuid>.bin`（仅当前用户可解密）；`profiles.source_url` 只存 `sanitize_url` 后的脱敏地址，`credential_ref` 仅内部使用，`ProfileSummary` 只返回 `hasCredential`。
- **验证**：`cargo test --lib` 覆盖 DPAPI 往返、密文文件不含明文、敏感 URL 脱敏、刷新失败 `last_error` 不含 URL；桌面端到端扫描 `%APPDATA%\com.lanbridge.desktop` 全部 15 个文件（DB / WAL / 密文 / 配置 / 日志 / 备份）无明文 token，IPC 列表与界面仅展示 `token=***`，删除配置后密文同步清理。详见任务卡 P2-002 与 D-024。

### I-015 · CLOSED（2026-12-25 修复）· 含 GEOIP / GEOSITE 规则的配置在缺少 geodata 时校验与启动需联网下载

- **现象**：`mihomo -t` 或启动核心时，若配置包含 `GEOIP` / `GEOSITE` 规则且 `mihomo/` 工作目录下缺少 `geoip.metadb` / `geosite.dat`，Mihomo 会尝试从 GitHub 下载；本机对 GitHub 直连超时（同 I-006），约 20 s 后失败并报 `rules[...] error: can't download MMDB`。
- **当前处置**：`VALIDATE_TIMEOUT` 设为 40 s，使该失败返回 Mihomo 的真实错误行而不是笼统的「校验超时」；校验失败保留旧运行配置。含此类规则的订阅在离线环境无法启用 / 启动核心，属核心自身依赖。
- **后续**：后续阶段可考虑在设置中提供 geodata 预置 / 镜像下载（固定哈希校验）并放入 `mihomo/` 工作目录，或提示用户缺少 geodata；不在 P2 范围。
- **P3-001 补充（2026-12-24）**：实测 `GEOIP` 规则经真实 `mihomo -t` 会先尝试下载 `geoip.metadb`，约 10 s 后失败并返回核心错误行；规则表单允许录入 `GEOIP` 但离线校验会失败（不改变旧配置）。仍待后续 geodata 预置 / 镜像或用户导入方案。
- **P3-002 补充（2026-12-24）**：实测 `dns.enable: true` 且 `fallback` 非空时，缺省 `fallback-filter.geoip: true` 会让 `mihomo -t` 尝试下载 `geoip.metadb`（离线约 10–13 s 失败）；应用层已在保存 DNS 覆写时强制写入 `fallback-filter.geoip: false` 规避（`fallback` 仍生效，保留其它 `fallback-filter` 子键）；`nameserver-policy` 键使用 `geosite:...` / `rule-set:...` 会触发 `GeoSite.dat` 下载，已被校验层明确拒绝。含 `GEOIP` 规则或需 geosite 策略的场景仍受本问题限制。
- **解决（2026-12-25）**：应用内置官方 `geoip.metadb`（8,595,934 字节）与 `geosite.dat`（4,395,398 字节）并经 `geodata::ensure_installed` 在每次 `mihomo -t` 与启动核心前幂等写入 `mihomo/` 工作目录（大小不一致视为不完整文件覆盖修复）；校验 / 启动输出若仍出现 geodata 下载失败特征，返回专用可读错误 `GeodataUnavailable` 而非笼统超时。真实订阅（含 `GEOIP,CN,DIRECT`）启用由 40 s 超时失败变为 5.6 s 通过，核心日志无下载记录，详见 D-034。

### I-016 · OPEN（低）· 父进程环境中的系统代理变量会影响核心测速请求

- **现象**：P2-003 探测时若启动 Mihomo 的进程环境存在 `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` 等变量（例如 WorkBuddy 会话工具进程注入），Mihomo 的 `GET /proxies/{name}/delay` 测速请求会被该环境代理转发，导致本地测试目标全部返回 `503`（`An error occurred in the delay test`）；清除这些变量后测速正常。
- **影响**：仅影响 Agent 探测 / 自动化脚本启动核心的环境；用户从桌面正常启动应用（Explorer / 快捷方式）不带这些变量。应用本身未修改 / 清理环境变量。
- **处置**：P2-003 探测与桌面端到端脚本启动核心前清除 `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY` 及小写形式，已记录于 D-025；应用代码保持原样。
- **后续**：若后续需要支持「核心走系统代理出站」等场景，可在设置中显式配置并说明与延迟测试的相互影响；或在启动核心时评估是否剥离继承的代理环境变量（需避免影响用户预期，待产品决策）。

### ~~I-014 · 已关闭（2026-12-23）· P2-004 真实系统代理写操作影响当前用户环境~~

- **已完成（P2-004）**：
  - 自动测试完全不修改真实 `Internet Settings`：状态机测试使用 `FakeBackend` + 临时目录；真实注册表适配器仅在 `HKCU\Software\LanBridge\TestProxySettings` 验证读写 / 删除 / 类型校验并在测试结束清理。
  - 桌面会话真实端到端（需用户知情）前用只读脚本采集 `original-proxy.json`（本机原值：`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、完整 `ProxyOverride`、`AutoConfigURL` / `AutoDetect` 不存在，常驻 Clash Verge 使用 7897）；测试中注入外部修改 / PAC / 带凭据地址后逐项恢复，测试结束核对该快照完全一致，Clash Verge 与 7897 监听正常，无残留 `lanbridge.exe` / `mihomo*.exe` 与测试数据。
  - 端到端 **51 / 51 通过**：设置页启用写入 `127.0.0.1:7893`（实际 mixedPort）、`.NET GetSystemWebProxy()` 识别并真实 HTTP 经核心转发至本地桩返回 204；冲突不覆盖、`forget` 仅清状态；`stop_mihomo` / 正常退出 / 强杀重启崩溃兜底三种路径恢复原值；PAC 临时清空并恢复；凭据脱敏。详见 P2-004 任务卡、D-026 与 `E:/WorkBuddy/2026-12-22-16-51-19/p2-004-e2e/results.json`。

### ~~I-017 · 已关闭（2026-12-24）· 强制结束应用后 Mihomo sidecar 成为孤儿进程~~

- **现象**：`taskkill /F` / `Stop-Process -Force` 结束 `lanbridge.exe` 后，由应用启动的 sidecar 进程（实际进程名 `mihomo-x86_64-pc-windows-msvc.exe`）不会随父进程退出，继续监听 7890 / 7891 / 7893 / 9090；重启应用后 `start_mihomo` 因端口被占用失败（「端口 7890 / 7891 / 7893 / 9090 已被其他程序占用」），需手工结束孤儿进程后才能再次启动核心。正常退出应用时 `shutdown()` 会终止 sidecar（端到端 G3 已验证）。
- **影响**：仅强杀 / 崩溃场景；系统代理本身仍由 `setup` 崩溃兜底恢复（H2 / I1 已验证），但用户强杀后重启应用无法立即启动核心。属 P1-003 进程生命周期遗留缺口。
- **当前处置**：P2-004 端到端在强杀后记录并手工清理孤儿进程后继续测试；应用代码未改进程管理。
- **后续**：在 `mihomo/process.rs` 使用 Windows Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）或将 sidecar 绑定到父进程生命周期，或在启动对账时按 PID / 端口识别并清理本应用遗留的 sidecar；需在 P1-003 范围补测试。
- **✅ 2026-12-24 修复（P1-006）**：`mihomo/job.rs` 使用 Windows Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`），核心 `spawn()` 后立即加入 Job，Job 句柄随进程存活；应用被强杀 / 崩溃时内核关闭句柄并终止核心。桌面端强杀验证：核心进程随之退出、7890/7891/7893/9090 端口释放，重启应用后可直接再次启动核心（`p1-006-e2e` 14/14 通过）；新增 2 项 `mihomo::job` 单测，全量 `cargo test --lib` 122 passed。详见 D-029。


### ~~I-018 · 已关闭（2026-12-24）· 本机 D 盘空间耗尽导致默认 target 链接失败~~

- **现象**：本机 `D:` 约 74 GB 已用满（P2-004 构建/测试期间仅剩约 12 MB），`cargo build` 链接阶段报 `LNK1318: 非意外的 PDB 错误: FILE_SYSTEM`；删除仓库内自有构建产物后空间几乎不回收（D 盘还有用户自有数据，未清理）。收尾复核时 D 盘可用约 5.58 GB（空间有回收，但仍偏低，后续可再确认是否恢复默认 target）。
- **当前处置**：本轮全部构建 / 测试改用 `--target-dir "C:/lanbridge-target"`（C 盘约 39 GB 可用），产物约 3.8 GB，保留以加速后续构建（位于仓库外，可安全删除）；调试可执行文件位于 `C:/lanbridge-target/debug/lanbridge.exe`。
- **影响**：后续任务若直接运行 `cargo check/test/build` 仍会在 D 盘链接失败；桌面端验证启动器需指向 C 盘 target 产物。
- **后续**：释放 D 盘空间（至少数 GB）后恢复默认 target；或在用户确认后统一配置 `CARGO_TARGET_DIR` / `.cargo/config.toml`；建议定期清理 D 盘非本项目大文件但不得在未确认时删除。
- **2026-12-23 迁移处置**：项目已迁至 `E:\project\loom_pc`（保留源码、`.git`、sidecar；排除并重建 `node_modules` 与 `target`），`pnpm typecheck/build` 与 `cargo test --lib` 在 E 盘默认 target 重新编译通过；旧 `C:/lanbridge-target` 已删除。旧项目副本（约 2.88 GB）与历史构建缓存删除后进入 Windows 回收站：`D:\$RECYCLE.BIN` 约 21.19 GB、`C:\$Recycle.Bin` 约 6.88 GB（未擅自清空，待用户确认后清空以释放 D 盘空间）。迁移后 D 盘可用暂仍约 5.59 GB；清空 D 盘回收站预计约 27 GB。
- **✅ 2026-12-24 关闭**：用户已手动清空回收站并删除相关内容；复核 `D:` 可用约 **23.6 GB**（C 约 41 GB、E 约 349 GB）。项目位于 E 盘且使用 E 盘默认 `src-tauri/target` 构建正常，不再依赖 `C:/lanbridge-target`；P2 验收与 P1-006 的 `cargo check/test/build` 均在 E 盘默认 target 通过。


### I-019 · OPEN（低）· 既有本地回环桩单测在全量运行时偶发 `error sending request`

- **现象**：2026-12-23 运行 `cargo test --lib` 全量（默认并行与 `--test-threads=1` 均出现过）时，偶尔有 1–2 个既有测试失败且每次不同：`mihomo::proxies::tests::stub_batch_limits_concurrency_and_isolates_failures`（`slow-*` 请求 `error sending request` 或并发时序断言）、`profiles::service::tests::refresh_updates_source_and_reports_failure_without_corrupting_state` / `refresh_of_enabled_profile_updates_runtime_config_and_backs_up`（`订阅下载失败：请求失败（error sending request）`）。单独运行对应测试均通过；P2-004 新增 12 项测试每次全量均通过；最终全量运行 **118 passed / 0 failed**。
- **排查**：相关客户端已 `.no_proxy()`（Controller 与测试桩客户端）；失败集中在本地 `127.0.0.1` 临时端口桩服务，疑为 Windows 回环临时端口 / 监听冲突或桩服务端并发接受 / 关闭时序；非 P2-004 引入。全量测试前需清除 `HTTP_PROXY` 等环境变量（订阅下载使用 system-proxy，见 I-016）。
- **后续**：后续专项排查测试桩（监听独占标志 / 端口重试 / 服务端响应写完后的关闭时序），或为易受时序影响的桩测试增加单测重试；不影响应用功能与系统代理验收。
- **2026-12-24 更新**：P3-003 全量 `cargo test --lib` 期间再次偶发 1 项失败（`profiles::service::tests::remote_import_protects_url_and_hides_credentials_everywhere`，`订阅下载失败：请求失败（error sending request）`），单独重跑通过；清理代理环境变量后复跑全量 **168 passed / 0 failed**。仍未定位根因，保持 OPEN（低）。
- **2026-12-25 更新**：P3-004 全量 `cargo test --lib` 期间再次偶发若干项（`remote_import_failure_leaves_no_trace`、`refresh_of_enabled_profile_updates_runtime_config_and_backs_up` 等，每次不同，单独运行通过）；复跑最终 **190 passed / 0 failed**。仍未定位根因，保持 OPEN（低）。
- **2026-12-26 更新**：P4-002 全量 `cargo test --lib` 期间再次偶发 2 项（`auto_update_tick_refreshes_due_profiles_then_waits_for_interval`、`refresh_of_enabled_profile_updates_runtime_config_and_backs_up`，首次 294 passed / 2 failed），单独重跑通过，清理代理环境变量后复跑 **296 passed / 0 failed**。仍未定位根因，保持 OPEN（低）。

### ~~I-020 · 已关闭（2026-12-24）· 第三方安全控件追加 ProxyOverride 绕过项导致系统代理误判冲突~~

- **现象**：P2 验收桌面会话中，启用系统代理并刷新 WinINet 后，`ProxyOverride` 被追加 `windows10.microdone.cn`（本机原值本身包含该项，安全控件在设置变更后会重新追加）。原 `matches_applied` 要求字符串完全相等，导致状态 `appliedActive=false / conflict=true`，设置页误报冲突、关闭被拒。
- **修复**：`system/proxy.rs` 改为按绕过项集合包含匹配（本应用写入的绕过项全部存在即视为 applied）；删除 / 替换本应用条目仍判冲突；关闭按原始快照精确恢复。新增 2 项单测；验收端到端 37/37 通过。详见 D-028。


### I-021 · OPEN（低）· TanStack Query 默认失焦暂停轮询，外部 IPC 变更后规则页需聚焦或手动刷新

- **现象**：P3-001 端到端在桌面会话中（应用窗口未获得焦点）通过 IPC 直接创建规则后，规则页 8 s 轮询未在预期时间刷新，页面仍展示旧列表；点击页面「刷新」按钮（`invalidateQueries`）后立即更新。经实测 `useRulesState` 的 `refetchInterval` 受 TanStack Query 默认 `refetchIntervalInBackground: false` 控制，与全站其他轮询（`use-mihomo-status`、`use-profiles` 等）行为一致。
- **影响**：仅影响应用失焦时由「UI 之外」触发的状态变化（如端到端脚本直接调用 IPC、未来托盘 / 后台操作）；用户应用内所有写操作经 mutation `onSettled`/`onSuccess` 即时刷新，不受影响；规则页亦提供「刷新」按钮。
- **后续**：P3 后续任务涉及托盘 / 后台变更或全局状态时需要统一评估是否为关键轮询开启 `refetchIntervalInBackground: true`（会增加失焦时的 IPC 频率）；当前保持现状并记录。

### I-022 · OPEN（提示）· P3-004 本机无法端到端复现「普通权限 UI + UAC 取消 / 拒绝」与残留 Wintun 幽灵设备

- **现象 / 限制**：本机桌面会话本身为管理员令牌（`get_tun_state.uiElevated=true`，管理员账户登录且 `ConsentPromptBehaviorAdmin=0` 无交互弹窗），因此「UI 普通权限、仅 helper 以 `runas` 提权」分支与本机 UAC 取消 / 拒绝授权分支无法端到端验证。前者由 `get_tun_state.uiElevated` / `can_request_elevation` 的真实令牌判定与 UI 文案分支覆盖，后者由 `system::elevation` 的 `ElevationError::Cancelled` 单测覆盖。
- **另**：本机 PnP 保留若干 `Not Present` 的 Wintun 历史幽灵设备（`SWD\WINTUN`，如 `LanBridgeProbe` / `Meta Tunnel`，`GetAdaptersAddresses` 仍返回且 `up=false`；`Get-NetAdapter` / `Get-NetIPInterface` 不显示）。`system::tun::select_tun_adapter` 已仅匹配 `OperStatus == Up` 并新增 2 项单测，不影响网络与 TUN 启停；如需彻底清理，可用管理员身份在设备管理器手动移除这些隐藏设备。
- **后续**：在普通用户账户 + 默认 UAC 提示的机器上做一次「启用 TUN 请求授权 / 取消授权 / 接受授权」桌面端验证；不阻塞 P3 后续任务。

### ~~I-023 · 已关闭（2026-12-27 · FIX-001）· 开机启动未检测任务管理器「启动应用」禁用状态（StartupApproved）~~

- **现象 / 限制**：P3-005 仅读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `LanBridge` 值；若用户在任务管理器「启动应用」中将其禁用，Windows 会把状态写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run`，Run 值本身仍存在，因此应用状态会显示「已启用」但实际登录不会自动拉起。
- **影响**：仅在用户手动在任务管理器禁用后提示不准确；不影响 Run 值写入 / 删除 / 路径修复本身。
- **后续**：可解析 `StartupApproved\Run` 二进制值（首字节启用 / 禁用标记）并在状态中提示「已被 Windows 启动应用设置禁用」，或提供重新启用；当前记录为已知限制，不阻塞 P3-006。
- **✅ 2026-12-27 修复（FIX-001）**：`system/autostart.rs` 读取 `HKCU\...\Explorer\StartupApproved\Run` 同名 12 字节 `REG_BINARY`（首字节奇数 = 被任务管理器「启动应用」禁用），`AutostartStatus` 新增 `startupApprovedDisabled`；`set_enabled(true)` 发现被禁用时写回启用值 `[0x02, 0, …]` 并回读校验（失败返回可读错误）；设置页新增「已被启动应用禁用」徽标 / 警告块与「重新启用开机启动」按钮（`autostart-reenable`），诊断导出开机启动行新增「已被启动应用禁用=」。单测 `cargo test --lib` 326 passed（含真实注册表临时键读写往返），桌面端端到端 13/13 通过（真实 IPC + PowerShell 模拟数值 `[3,0,…]` → 警告 / 按钮 → 点击写回 `[2,0,…]` 恢复），真实基线已恢复，详见任务卡 `FIX-001` 与 D-043。

### ~~I-024 · 已关闭（2026-12-25）· 关闭行为=最小化主窗口待 P3-006 补充托盘与显式退出通道~~

- **现象 / 限制（P3-005 时）**：`closeBehavior=minimize` 把主窗口最小化到任务栏（保持应用、核心、系统代理与 TUN 运行），不隐藏到托盘（托盘在 P3-006）。该行为下应用没有「一键退出且不被关闭拦截」的通道，且尚未区分用户点击关闭按钮与 Windows 关机 / 注销。
- **修复（P3-006）**：新增系统托盘图标与原生菜单（显示主窗口 / 核心状态与启停 / 系统代理状态与启停 / 退出）；`CloseBehavior` 扩展 `minimize_to_tray`（关闭隐藏到托盘，托盘不可用回退最小化，`resolve_close_action` 覆盖全组合）；托盘「退出 LanBridge」先置 `explicit_exit` 再 `app.exit(0)`，`on_window_event` 对显式退出放行并沿用 `RunEvent::Exit` 清理（恢复系统代理 / 清 TUN / 停止核心）；系统关机 / 注销沿用 tao `WM_ENDSESSION(TRUE) → process::exit(0)`（不被关闭拦截、不阻塞关机、清理由下次启动恢复兜底），端到端模拟 `WM_ENDSESSION` 投递到 `Tauri Window` 与 `Tao Thread Event Target` 验证通过。详见 D-036 与 `.agent/tasks/P3-006-system-tray.md`。
- **验证**：`cargo test --lib` 233 passed；桌面端端到端 23/23（含隐藏后托盘退出清理、`--minimized` 回归、关机模拟无残留），系统代理与 Run 注册表恢复原值。

### ~~I-025 · 已关闭（2026-12-27 · FIX-001）· 诊断导出的最近核心日志条目可能因消息内嵌换行产生续行~~

- **现象**：`security/redact::sanitize_log_line` 仅去除控制字符与 ANSI（保留 `\t`），不折叠消息内的 `\n`；核心日志本身按行采集，但 Mihomo 个别日志消息可能包含内嵌换行（端到端中 `[最近核心日志]` 实测出现一次），导致 `render_diagnostics` 中该条日志在诊断文本里占多行，续行没有 `- <UTC>（Unix 毫秒：N）[stdout|stderr]` 前缀。
- **影响**：仅影响诊断文本的观感与行计数；所有内容仍经二次 `sanitize_log_line` 脱敏，无敏感信息泄露，也不影响配置 / 版本 / 备份功能。
- **后续**：在 `render_diagnostics` 输出日志消息前将 `\r` / `\n` / `\t` 折叠为空格（或单行截断），并在单测中覆盖；当前记录为已知低优先级边界，不阻塞 P3 整体验收。
- **✅ 2026-12-27 修复（FIX-001）**：`maintenance/diagnostics.rs` 新增 `single_line_log_message`（`\r\n` 折叠为单个空格，`\r` / `\n` / `\t` → 空格），`[最近核心日志]` 每条渲染前折叠后再脱敏；新增单测 `render_keeps_each_recent_log_entry_on_one_line` 验证含换行 / 制表符消息只占一行且前缀完整、不拼接文本。详见任务卡 `FIX-001` 与 D-043。

### I-026 · OPEN（提示）· P3-007-B 恢复 / 重置的已知边界（凭据不可恢复、覆写注释不保留、维护锁仅进程内）

- **现象 / 边界**：
  - 配置备份包按设计不含订阅凭据密文与完整 URL，恢复后远程配置保留「缺少凭据」状态，需要用户重新导入订阅 URL；恢复结果的 `warnings` 会列出。
  - 恢复（整体替换 / 合并）与 `config` 重置会经 `rules/service.rs::render_override_from_existing` 重新序列化 `custom/override.yaml`，原文件中的注释行不保留；恢复时备份中的 `tun:` 段一律移除（TUN 需在设置页显式启用并确认 UAC）；合并模式下未被备份覆盖的当前额外配置 / 规则 / 覆写顶层键保留（实测保留 `hosts`），`dns` 段以备份覆写为准。
  - `MaintenanceGuard` 仅在当前进程内拒止后台订阅刷新 / 自动更新，不是跨进程文件锁；若进程恰在数据库提交与文件安装之间被强杀，需借助 `pre_restore` / `pre_reset` 快照恢复。
  - 核心运行中恢复 / 重置不自动重启核心；`all` 重置不创建快照（不可恢复，UI 以复选框强制确认）；`all` 清空后核心保持停止、系统代理保持恢复后的未接管状态。
- **影响**：均为已写入 UI 说明与结果警告的预期边界，不影响恢复 / 重置的正确性与失败回滚。
- **后续**：如用户需要保留覆写注释，可在恢复流程中改为按段文本替换；凭据恢复需另行设计加密备份口令方案（当前明确不导出凭据）。不阻塞 P3 整体验收。

### ~~I-027 · 已关闭（2026-12-27 · FIX-001）· 侧边栏底部阶段标签仍显示「P2 · 基础代理」~~

- **现象**：P3 全部完成后，主界面侧边栏底部仍显示「阶段 P2 · 基础代理」（`src/components/layout/Sidebar.tsx` 中 `P2 基础代理` / `阶段 P2 · 基础代理` 静态文案，未随 P3 更新）。
- **来源**：P3 整体验收截图检查时发现；仅 UI 文案滞后，不影响任何功能。
- **影响**：视觉 / 信息展示不一致，低优先级。
- **后续**：统一阶段标签（或改为由应用信息 / 阶段常量驱动），随下一轮 UI / P4 任务顺手修复。
- **✅ 2026-12-27 修复（FIX-001）**：`models/app_info.rs::AppInfo::current().phase` 更新为 `P4 · 特色功能`；`Sidebar.tsx` 改为 `useAppInfo()` 驱动（兜底常量与 Rust 一致），展开显示 `阶段 P4 · 特色功能`、折叠显示 `P4`；仪表盘「当前阶段」同源更新。桌面端端到端验证通过（含折叠 / 展开）。详见任务卡 `FIX-001` 与 D-043。

### I-028 · OPEN（低）· `--autostart` 启动初期托盘左键恢复窗口存在数秒延迟

- **现象**：以 `--autostart` 启动后约 1–2 s 内模拟左键点击托盘图标，窗口需约 2–4 s 才从最小化恢复（应用启动完成后空闲态左键恢复即时；恢复后可见、非最小化、前台）。
- **原因推测**：启动初期主线程 / 托盘事件处理短暂繁忙，托盘左键事件被延迟处理；非功能失效。
- **影响**：仅开机自启动后立即点击托盘恢复时可能感觉略慢；不阻塞 P3 验收，端到端 C7 已按最终恢复状态断言通过。
- **后续**：如优化启动流程可复查主线程阻塞点（如 `reconcile_startup_config` 等同步初始化）。

### I-029 · OPEN（提示）· P4-001 链式代理已知边界（规则引用链组时的真实校验拦截、备份包不含链定义）

- **现象**：规则（普通 / 进程 / MATCH）引用 `链式代理 · <名称>` 后，重命名 / 停用该链或切换到缺少链节点的配置会被真实 `mihomo -t` 以策略不存在拒绝（返回「链式代理错误：…」，数据库与运行配置零副作用）；订阅切换后启用链被跳过并提示 `引用的节点不存在：…`，但已有引用规则仍需先停用 / 删除才能完成切换。配置备份包 v1 不含 `chain_configs`，从备份恢复后链定义保留而运行配置按目标配置重新物化（缺失引用跳过）。
- **影响**：符合「真实校验、失败不破坏现有可用配置」的约束，但用户需先清理引用规则再重命名 / 停用 / 切换配置；备份包跨设备恢复不包含链定义。
- **后续**：如需求增强，可在 UI 对引用链组的规则给出跳转提示，或在备份格式后续版本中纳入链定义；暂不阻塞 P4-001。
### I-030 · OPEN（提示）· P4-002 链路诊断已知边界（UDP / 协议矩阵未自动验证、出口 IP 依赖公网回显端点、临时诊断目录含派生节点定义、DNS 诊断页属 P4-003）

- **现象 / 边界**：
  - 链路诊断以真实 `mihomo -t` + 独立临时核心验证逐跳 TCP / 前缀 HTTP / DNS / TLS / 出口 IP；UDP 与不同协议 / 节点类型组合未自动逐一验证（兼容性由 Mihomo `dialer-proxy` 与节点定义决定）。
  - 出口 IP 检测依赖公网回显端点（依次 `https://ipinfo.io/ip`、`http://ip-api.com/json/?fields=query`、`https://api.ipify.org/?format=json`），本机网络阻断全部端点时返回可读失败原因；`ok` 要求逐跳 TCP / 前缀路径 / DNS / TLS / 经链出口 IP 全部成功。
  - 临时诊断目录 `<app_data>/mihomo/diag/<uuid>/` 含该链派生节点定义（运行配置本就包含），诊断结束即删除；强杀应用时可能残留目录，不参与运行配置。
  - 完整 DNS 诊断页（记录类型 / 命中策略 / fake-ip / 与 DNS 覆写联动 / 诊断导出纳入）属 P4-003。
- **影响**：均为已知边界，不影响诊断真实性、主核心与运行配置安全。
- **后续**：随 P4-003 完成 DNS 诊断页；如需协议矩阵可在后续任务补充参数化端到端。

### I-031 · OPEN（提示）· P4-003 DNS 诊断已知边界（不可静态匹配的策略模式、回退配置、实测范围、诊断历史）

- **现象 / 边界**：
  - `nameserver-policy` / `fake-ip-filter` 中的 `geosite:`、`rule-set:` 等非域名模式无法静态匹配，仅给出「存在不可静态匹配的模式，实际上游以解析结果为准」的标注；命中策略只对 exact / `+.` / `*.` / 前导 `.` / `*` 做确定性匹配。
  - 核心运行中保存或关闭 DNS 覆写会立即替换磁盘 `config.yaml`，而运行中核心继续使用启动时加载的配置。诊断在检测到 `config.yaml` 启动后被改写时，从启动后最早一份 `mihomo/backups/config-<ms>.yaml` 恢复运行中核心实际加载的配置用于静态判定；若备份缺失 / 不可读（例如外部程序改写且无备份）则回退当前 `config.yaml`，同时仍给出 `restartRequired=true` 提示。
  - Fake-IP 实测仅向回环 `dns.listen` 发送一次 UDP A 查询（2 s 超时）；AAAA / TXT 等非 A 记录按生效配置做静态判定并说明；`dns.listen` 未启用回环地址时无法实测，报告 `probeChecked=false` 与原因。
  - 诊断历史不持久化：仅 `DnsDiagnosisStore` 保存本次会话最近一次结果供诊断导出使用，应用重启或重置后为空（导出显示「未执行」）。
  - 主核心未运行时启动的独立临时诊断核心位于 `<app_data>/mihomo/diag/dns-<uuid>/`，正常 / 失败路径均由 `Drop` 终止进程并删除目录；强杀应用时可能残留目录（不参与运行配置，可在下次启动清理或手动删除）。
- **影响**：均为已知边界，不影响真实解析结果、Fake-IP 实测结论与只读约束（不写 `config.yaml` / `override.yaml` / 数据库）。
- **后续**：如需支持更多记录类型实测或持久化诊断历史，可在后续任务扩展；`geosite:` 等模式的真实命中以核心返回为准。

### I-032 · OPEN（提示）· P4-004 连接监控已知边界（不存在 id 关闭视为成功、依赖轮询的持续时长、列表 / 链路上限、进程信息依赖核心模式、UDP 样本）

- **现象 / 边界**：
  - 核心对 `DELETE /connections/{id}` 的**不存在 / 非法 / 超长 id** 也返回 `204`（实测），因此经 IPC 关闭一个不存在的 id 会返回成功且不误关任何连接；真正的 id 校验只在前端传入本地校验（非空、≤128 字符、无空白 / 控制字符）。
  - 页面每 2 秒轮询 `/connections`；「已持续」与「最近刷新」基于最近一次快照计算，精度约 2 s；序列中的连接若在下一次轮询前断开，该行自然消失且不提示具体原因。
  - 单次最多展示 2000 条连接（按核心返回顺序截取），截断时 `message` 与页面提示说明；每行 `chains` 仅保留前 8 项且过滤空串。
  - 进程名 / 路径依赖核心 `find-process-mode` 配置：默认（`strict` 等）下 `process` / `processPath` 可能为空，界面明确标注「核心未提供」；本端到端配置 `find-process-mode: always` 验证了真实进程展示。
  - UDP 连接未建立端到端样本（核心 `metadata.network` 为 `udp` 时映射为 `UDP` 且可被网络类型筛选，已由 TCP 连接反向验证筛选空态）。
- **影响**：均为已知边界，不影响连接数据真实性、关闭指定连接的精确性与只读约束（不写 SQLite / 文件 / 配置）。
- **后续**：如需关闭前存在性校验可在后端先读 `/connections` 比对 id；如需更高刷新频率或基于连接起始时间的精确持续时长，可在 P4-005 流量统计中统一评估轮询策略。

### I-033 · OPEN（提示）· P4-005 流量统计已知边界（秒级快照增量、3 s 空闲超时重连、本地自然日、日桶无限保留、仅聚合字节）

- **现象 / 边界**：
  - `/traffic` 只给出每秒的 `up` / `down` 与核心自启动累计 `upTotal` / `downTotal`（非连接级流量）；采样任务把每个 tick 写入分钟 + 本地自然日桶，UDP / 极短连接可能只体现在秒级 tick 聚合中，应用未运行或核心未运行期间没有流量记录。
  - 核心运行中但 Controller 未就绪 / 不可达 / 3 s 内无 tick 时 `ready=false`、速率为 0 并给出原因，采样任务每 400 ms 自动重连；流断开是状态性提示（`message`），下一次成功 tick 自动清除；速率是「上一秒」快照，空闲 tick 为 0。
  - 今日累计按本机**本地自然日**划分（`GetLocalTime` 取本地日期与 UTC 偏移，取整到分钟）；时区 / 夏令时变更后旧日桶保留在 `traffic_stats` 但不计入新的「今日」，不会合并或迁移。
  - 分钟明细只保留最近 24 小时（每次建立 `/traffic` 流前清理更早分钟行），日桶无限长期保留（长期每天最多新增一行日桶 + 当日分钟行）；`traffic_stats` 只包含 `period_start` / `period_type` / `upload_bytes` / `download_bytes`，不保存连接、域名、进程或凭据明细。
  - `reset_app_data("config")` 视为配置重置，保留 `traffic_stats` 与内存采样态（核心被停止后速率 / 会话清零、今日与历史保留）；`reset_app_data("all")` 同事务清空 `traffic_stats` 并重置内存采样态。
  - 顶栏与仪表盘共用 1 秒轮询的 TanStack Query；窗口失焦时轮询按全局约定暂停（I-021），重新聚焦后继续刷新。
- **影响**：均为已知边界，不影响流量数据真实来源（真实 Mihomo `/traffic` 与 SQLite 汇总）、核心未运行时不伪造速率与只读约束（采样不修改配置 / 系统代理 / 注册表）。
- **后续**：如需连接级流量明细可在后续任务按需扩展；如需跨时区一致的固定日界可增加时区设置项。

### I-034 · OPEN（低）· P4 验收观察：连接页展示核心报告的链内部 dialer 连接（`kind=Inner`）

- **现象**：使用链式代理时，Mihomo `/connections` 除用户连接外还会报告多跳链内部的 dialer 连接（`kind=Inner`、无 host / 进程 / 规则、`chains` 为派生节点如 `验收链路 · 上游1 / 上游2`、目标为上游代理回环地址）；Connections 页按核心数据原样展示（P4 验收长连接阶段为 4 行 = 2 条 `curl.exe` 用户连接 + 2 条 `Inner`，关闭经链用户连接后 `Inner` 随之消失）。另 `sessionDownloadBytes` 为采样会话累计（首采样基线起算），与今日累计的差值来自采样基线前的既有流量属设计语义。
- **影响**：数据真实、与 `/connections` 一致，不影响关闭指定连接 / 筛选 / 计数；仅对普通用户可能造成理解成本。
- **后续**：如需可在后续任务评估将 `Inner` 行折叠到「显示链内部连接」开关或加注说明（本阶段不改动产品代码）。

### I-035 · CLOSED（2026-12-29）· MSI（perMachine）卸载不清理开机启动项，且无「删除应用数据」选项

- **现象**：P5-002 实测（`E:/WorkBuddy/2026-12-22-16-51-19/p5-002/msi-residuals.json`）：用 `LanBridge_0.1.0_x64_zh-CN.msi` 安装到 `C:\Program Files\LanBridge` 后启用开机启动（写入 `Run\LanBridge = "C:\Program Files\LanBridge\lanbridge.exe" --autostart` 与 `StartupApproved\Run\LanBridge`），应用经辅助模式正常退出（系统代理已恢复基线），再 `msiexec /x PKG /qn` 卸载：安装目录、HKLM 卸载项、公共桌面 / 公共开始菜单快捷方式、`HKLM\Software\LanBridge` 均清理完整，用户数据保留；但 `Run\LanBridge` 与 `StartupApproved\Run\LanBridge` 残留。Tauri 生成的 WiX 模板无自定义生命周期钩子：卸载不会停止正在运行的实例、不会清理开机启动，也没有删除应用数据的选项。
- **影响**：仅影响以 MSI 安装的用户（NSIS 为推荐分发格式，已通过钩子完整清理 Run / StartupApproved / 安装器注册表项并支持 `/DELETEAPPDATA`）；残留为一个指向已删除 exe 的登录启动项（Windows 登录时静默失败，无 UI 报错），不遗留核心进程或错误代理状态（前提：卸载前应用已正常退出；实测经辅助模式退出后代理已恢复）。
- **关闭（2026-12-29，任务卡 `.agent/tasks/I-035-msi-cleanup.md`、D-054）**：
  - **实现**：`src-tauri/src/system/installer.rs` 辅助模式新增 `--remove-app-data`（删除 `%APPDATA%\com.lanbridge.desktop` 与 `%LOCALAPPDATA%\com.lanbridge.desktop`，与 NSIS `/DELETEAPPDATA` 同范围，`NotFound` 幂等）与 `--log-temp`（deferred 自定义动作不展开 `[TEMP]`，改用 `std::env::temp_dir()` 写 `LanBridge-installer-cleanup.log`）；新增 `src-tauri/wix/lifecycle.wxs`（`Property REMOVEAPPDATA` + 3 个 deferred `CustomAction`：`--installer-cleanup --log-temp` / `--purge-autostart --log-temp` / `--remove-app-data --log-temp`，条件 `REMOVE~="ALL"`、`AND NOT UPGRADINGPRODUCTCODE`、`AND REMOVEAPPDATA="1"`；`ComponentGroup LanBridgeMsiLifecycle` 使 light 链接片段）并由 `tauri.conf.json` `bundle.windows.wix.fragmentPaths` + `componentGroupRefs` 接入。
  - **验证**：`cargo test --lib` **387 passed / 0 failed**（新增 1 项、扩展 1 项；第 3 轮 4 失败为 panic hook / 回环 stub 高并发偶发，重跑通过）；`pnpm tauri build` exit 0，dark 反编译确认 3 个自定义动作（`--log-temp`）、`REMOVEAPPDATA` 属性、3 条序列与标记组件进入 MSI；真实端到端 **13 / 13 PASS、0 控制台错误、无 FATAL**（`i-035/results.json` / `logs/e2e-round3.log`）：运行中 `msiexec /x` 卸载后系统代理恢复基线、状态文件清除、`Run` / `StartupApproved` 清除、安装残留清理、数据保留；默认卸载保留数据；`REMOVEAPPDATA=1` 删除 Roaming / Local；旧版已发布 v0.1.1 MSI → 新 MSI 升级保留数据与开机启动、exe 替换为 MSI 内嵌版本；NSIS 运行中卸载与 `/DELETEAPPDATA` 回归通过；`cleanup.mjs` `CLEANUP OK`（真实 Roaming 15/15 文件哈希一致、Local 恢复、代理 / 注册表 / 进程 / 端口回基线、用户 Clash 进程未受影响）。
  - **行为与边界**：应用运行中卸载时，Windows Installer Restart Manager 会在自定义动作前关闭应用（辅助日志 `signaled=false`），系统代理恢复依赖辅助模式步骤 4 的 `startup_recovery()`（实测生效）；RM 结束时尝试重启但 exe 已删除不产生进程；升级（major upgrade）不执行清理动作，不删除开机启动；不提供 MSI 图形卸载复选框，以公开属性 `REMOVEAPPDATA=1` 提供删除数据。2026-12-29 已刷新发布（D-055）：GitHub Release `v0.1.1` 的 MSI 资产与 `package/` 已替换为新构建（33,284,096 B `8f0cf24c…c5f0`，版本号仍 0.1.1），NSIS 新构建未发布；旧版 v0.1.1 MSI 用户下载新版 MSI 覆盖安装即可升级到该构建。

### I-036 · OPEN（低）· 核心在线更新的 override 绑定应用版本：应用升级后旧 override 失效，磁盘核心会被判 `checksum_mismatch`（不执行）

- **现象**：`core_state.json`（`version` / `sha256` / `appVersion`）仅当 `appVersion == CARGO_PKG_VERSION` 时作为核心期望哈希。P5-003 实测：0.1.1 上在线更新核心到 `mihomo-padded`（`6b77673d…`）后，把 `core_state.json.appVersion` 改为 0.1.0（等价于「更新核心后应用再升级」）并重启 → `inspect_core` 返回 `status: "checksum_mismatch"`、`checksumOk=false`、`available=false`、`version=null`、`expectedVersion=v1.19.35`（随包基准）、`sha256=6b77673d…`（实际）、`binarySizeBytes=61185067`，消息提示期望哈希（随包 `ae3ac5ff…`）与「出于安全考虑未执行该文件」；核心不会启动。恢复 override（appVersion 匹配）后重启即恢复 `ready`。
- **原因（设计语义，非缺陷）**：应用升级后随包核心重新作为可信基准；在线替换过的核心在应用升级后不经校验不能继续被信任。见 D-047。
- **影响**：用户在 0.1.1 上在线更新过核心、之后再升级到 0.1.2 时，若 0.1.2 安装包仍随包旧核心且更新源未提供对应核心清单，核心会因 `checksum_mismatch` 拒绝运行，需在设置页重新执行核心更新（或发布新版本时把该核心收录进安装包 / 在新版本清单中提供同哈希核心，且 `core.urls` 可达）。不会执行未验证二进制，属安全保守行为。
- **后续**：发布流程约定「核心有在线更新后，新版本安装包收录该核心，或新版本清单的 `core` 与随包核心哈希保持一致」；如需更平滑，可在应用升级后核心 `checksum_mismatch` 时于 UI 明确引导「一键重新下载 / 更新核心」并自动检查（当前仅展示原因文案与核心更新入口）。

### I-037 · OPEN（低）· 默认更新源位于 GitHub：检查更新依赖系统代理，网络受限时可能失败

- **现象**：默认更新端点为 `https://github.com/1005349377/LanBridge/releases/latest/download/latest.json`；`update::manifest::build_client` 对非回环地址使用默认客户端（reqwest 启用 `system-proxy`，读取 Windows 系统代理 / 环境变量），回环地址强制直连。公开发布验证（2026-12-28，`p5-003/release/verify-release.json`）：Windows 系统代理 `127.0.0.1:7897`、清空代理环境变量启动 0.1.0 安装版，默认端点检查更新 4,541 ms 成功（应用 up_to_date、核心「更新源未提供核心更新信息」）。若用户未开启可用的系统代理或 GitHub 访问受限，检查更新会失败并在设置页显示错误（总超时内未完成同样按失败处理），不影响代理核心等其它功能。
- **影响**：仅影响应用内自动 / 手动检查更新与核心在线更新（清单与安装包为 GitHub Release 单一地址；核心二进制已有 `core.urls` 镜像回退）；应用其它功能完全离线可用（核心与 GeoData 随包）。
- **后续**：可在设置页把更新源改为可访问的官方清单镜像（清单与 `.sig` 需与内置公钥匹配）；后续版本可评估在清单内为应用安装包增加镜像列表或更明确的网络受限提示。

### I-038 · OPEN（提示）· P5-004 崩溃日志覆盖边界（无原生崩溃 Dump、辅助模式不写、前端限流丢弃不落盘、崩溃区块不自动轮询）

- **现象 / 设计边界**：崩溃日志只覆盖 Rust panic hook、启动失败（数据目录 / 数据库）、Mihomo 核心非手动退出、WebView 前端主动上报；原生崩溃（访问冲突 / Dump / WER）、`--installer-cleanup` / `--lanbridge-tun-helper` 辅助模式与安装 / 卸载过程不写崩溃日志；前端同签名 10 秒去重与会话 20 条上限（前端另有 30 条轻量上限）丢弃的上报不落盘（仅返回原因）；日志页崩溃区块按设计不自动轮询，需进入页面或点击「刷新」；损坏行计入 `invalidLines` 并跳过，单文件超过 4 MiB 读取上限回报 `readError`；诊断导出只含最近 10 条。
- **影响**：低。极端原生崩溃或辅助模式异常无崩溃记录；页面已挂载期间发生的新崩溃需手动刷新；被限流丢弃的重复前端错误不计入日志。主体诊断能力（panic / 启动失败 / 核心异常退出 / 前端错误 / 日志页与诊断导出）已验证（端到端 24/24）。
- **后续**：如需覆盖原生崩溃，可接入 Windows WER / minidump 并在启动时汇总；可将崩溃区块改为切换页面 / 窗口重新聚焦时轻量重取；保持辅助模式不写用户数据目录的约束优先。

### I-039 · OPEN（低）· P5-005 高版本数据在旧版本的可用性边界（拒绝启动 / 跳过保留 / 拒绝恢复）

- **现象 / 设计边界**：`data_version.json` 记录的数据版本高于当前应用支持（`dataVersion > 1`）时，应用拒绝启动并提示升级（退出码 1、零写入）；标记损坏 / 字段非法同样拒绝启动并原样保留文件（需手工修复或检查数据目录）。由更新版本写入的单条数据结构在旧版本中只做安全降级：`chain_configs.config_json` 定义版本更高 → 跳过并在 `unsupportedChains` 提示、原行保留但不可编辑 / 删除；`system_proxy_state.json` `version > 1` → 仅可查看冲突说明或放弃接管，不能启用 / 关闭 / 自动恢复系统代理；配置备份包 `formatVersion > 1` → 拒绝恢复并提示升级应用。
- **影响**：低。均为「不猜测、不覆盖、不删除」的保守行为，避免旧版本损坏新版本数据；用户升级到写入这些数据的新版本后即可正常管理。降级安装 / 回退到旧版本前需先备份并升级回新版本处理高版本数据。
- **后续**：如需要，可在旧版本为 `unsupportedChains` 提供只读详情、在系统设置页提供「检查更新 / 升级」直达入口；备份包 / 代理状态的高版本处理若未来格式跨越多个版本，可在 `formatVersion` / `version` 分级提示中给出最低支持版本。

### I-040 · OPEN（提示）· P5-005 迁移前备份与数据迁移步骤表的边界

- **现象 / 设计边界**：`DATA_MIGRATIONS` 目前仅 `0001_base` 空操作占位（`CURRENT_DATA_VERSION = 1`，与 0.1.0 数据布局一致，首次升级只补写标记与创建迁移前备份，不改写业务数据）；后续版本出现不兼容数据变更时必须按序追加步骤并保持幂等。迁移前备份保存在 `<app_data>/backups/migrations/pre-migration-<毫秒>/`（仅保留最近 3 份，全新安装不创建），目前没有界面恢复入口（仅诊断导出显示份数，需手工替换数据目录恢复）；`reset_app_data("all")` 会一并清除 `backups/` 并保留 `data_version.json`。导入的 v1 配置备份包不执行数据迁移，仅按当前格式校验恢复。
- **影响**：低。当前版本尚无破坏性数据变更，备份存在且可用（单测与端到端均验证可读）。一旦出现真实数据迁移步骤，应同步评估备份保留份数 / UI 恢复入口，并确保导入旧版备份包与数据迁移步骤的先后关系。
- **后续**：在首个非空 `DATA_MIGRATIONS` 步骤落地时，补充备份恢复入口或文档说明；若备份体积增长明显可评估压缩或按迁移类型区分保留策略。

### I-041 · OPEN（低）· `unsafe-libyaml 0.2.11` 未被维护（RUSTSEC-2024-0449）

- **来源**：P5-006 依赖审计（Cargo.lock 442 个包经 OSV 批量查询，命中 1 条 informational）。
- **现状**：应用直接依赖 `serde_yaml_ng 0.10.0`，其底层 YAML 解析使用 `unsafe-libyaml 0.2.11`（上游仓库 2024-03-25 归档，RustSec 标记 unmaintained；无 CVE、无已知漏洞利用、数据为 `informational`）。
- **风险边界**：YAML 解析输入来自用户导入的本地配置 / 订阅响应 / 用户覆写；解析在普通权限应用进程内完成，同用户进程本就可读写用户数据；主要影响是未来若 `unsafe` 翻译代码存在内存安全问题将不会获得上游修复。
- **处置**：接受并记录；持续关注 `serde_yaml_ng` 上游；后续版本评估迁移到维护中的 YAML 解析器（如 `serde-saphyr` / `saphyr`），需覆盖三层合并、校验与覆写全链路回归。

### I-042 · OPEN（低）· 订阅链接允许 `http://` 时令牌明文传输

- **来源**：P5-006 网络出站审查。
- **现状**：`profiles/remote.rs::validate_url` 允许 `http://` 与 `https://`（本地回环测试与自建局域网源需要 http，且部分服务商仅提供 http）。若用户使用远程 `http://` 订阅，URL 中的订阅令牌与返回的节点配置会明文经过网络。
- **处置**：接受并文档化（README 安全 / 已知限制建议使用 HTTPS 订阅链接）；不改变现有行为以免破坏本地回环与自建源；后续可评估「非回环默认仅 HTTPS / 需显式确认」的选项。

### I-043 · OPEN（提示）· 发布安装包未做 Authenticode 代码签名

- **来源**：P5-006 安装包与提权边界审查。
- **现状**：NSIS / MSI 与 `lanbridge.exe` 未签名，SmartScreen 显示未知发布者；TUN helper 经 `ShellExecuteExW("runas")` 触发 UAC 时同样显示未知发布者。来源与完整性当前由 GitHub HTTPS + 内置公钥验证 Minisign 清单 + 安装包 / 核心 SHA-256 与签名保障（见 README）。
- **处置**：接受并文档化；建议后续购买并配置 Authenticode 代码签名证书（同时提升 SmartScreen 与 UAC 提示可信度）；在此之前提醒用户仅从官方 Release 下载并核对 SHA-256。

### I-044 · OPEN（提示）· Windows 11 未在本机端到端实测（仅 Windows 10 10.0.19045 实测）

- **来源**：P5 整体验收（`PROJECT_SPEC.md` §12 发布验收口径为「Windows 10 实测，Windows 11 说明」）。
- **现状**：P5 整体验收的 21 项端到端（安装 / 首次运行 / 安全探测 / 配置 / 核心与系统代理 / 退出恢复 / 覆盖升级 / 旧数据迁移 / 崩溃诊断 / 更新验签 / 卸载 / 重装 / 删除数据卸载）全部在 Windows 10 专业版 10.0.19045 x64 完成；未在 Windows 11 本机或虚拟机复跑。项目依赖的 Tauri 2、WebView2 Runtime（Windows 11 自带）与 NSIS / MSI 安装器均在 Windows 11 上受支持，且代码不含 Windows 10 独有 API 分支。
- **风险边界**：Windows 11 上可能存在的差异主要在安装器 UI / 权限提示、WebView2 版本、托盘与开机启动（`StartupApproved` / `Run`）行为细节；核心功能路径（Mihomo 核心、系统代理注册表、Job Object）与 Windows 10 共用同一实现。
- **处置**：以说明性兼容记录，不阻断发布；建议后续在 Windows 11 机器上补跑一次 P5-ACCEPT 等价端到端（`p5-accept/e2e.mjs` 可直接复用，仅需确认安装目录与系统代理基线），或按真实用户反馈跟进。

## 已关闭

| 编号 | 问题 | 处理 | 关闭日期 |
|---|---|---|---|
| — | 本机无 pnpm | corepack 启用 pnpm 10.26.0 | 2026-12-22 |
| — | 本机无 Rust 工具链 | rustup 安装 stable-msvc 1.100.1 | 2026-12-22 |
| I-001 | 缺少 MSVC Build Tools，cargo 链接失败 | 用户手动安装 VS 2022 Build Tools 17.14.47 到 `D:\mvs\buildtools`；`cargo check`/`cargo build`/`tauri dev` 全部通过 | 2026-12-22 |
| I-003 | dev 运行验证 | 窗口启动、进程响应、WebView2 加载正常（未截图，建议目视确认） | 2026-12-22 |
| — | `reqwest` 未使用告警 | P0 阶段在 Cargo.toml 中注释保留，P1 接入 Controller API 时恢复 | 2026-12-22 |
| — | `AppError` 两个变体 dead_code 告警 | 加 `#[allow(dead_code)]` 并注明 P1+ 预留 | 2026-12-22 |
| — | TS 6 报 `baseUrl` 已弃用（TS5101） | 移除 `baseUrl`，仅保留相对 `paths` | 2026-12-22 |
| — | Vite 8 提示 `__dirname` 不再受原生配置加载支持 | 改为 `import.meta.dirname` | 2026-12-22 |
| — | `TopBar` 未使用变量导致 TS6133 | 移除未使用的 `useAppInfo()` 调用 | 2026-12-22 |
| I-007 | 61 MB Sidecar 二进制管理 | 最终方案：不入库，`scripts/fetch-mihomo.ps1` 按固定版本 + SHA-256 下载 | 2026-12-22 |
| I-008 | 首次提交与推送 GitHub | 设置身份与 origin，提交 `fbaffba`/`67a83b2`，经本机 7897 代理推送成功 | 2026-12-22 |
| — | `.gitignore` 的 `logs` 规则误忽略 `src/features/logs/` | 改为 `/logs`（仅忽略仓库根目录），日志页在 P1-005 首次入库 | 2026-12-23 |
| — | P1-005 退出记录退出码重复显示 | 前端在 `message` 已含「退出码」时不再追加 | 2026-12-23 |
| — | `package.json` 误装未使用的 `cn` 依赖 | P2-001 执行 `pnpm remove cn`，`typecheck` / `build` 复验通过 | 2026-12-23 |
| I-013 | 订阅 URL 凭据未落地 DPAPI | P2-002 落地 DPAPI 密文 + URL 脱敏；测试与桌面端到端全文件扫描确认无明文 token | 2026-12-23 |
| I-014 | P2-004 真实系统代理写操作影响当前用户环境 | P2-004 实测完成：自动测试不触碰真实 Internet Settings（FakeBackend + 临时键）；桌面端到端 51/51，本机原值（Clash Verge 127.0.0.1:7897）已核对恢复，详见任务卡 / D-026 | 2026-12-23 |
| I-017 | 强制结束应用后 Mihomo sidecar 成为孤儿进程占用核心端口 | P1-006：Windows Job Object（KILL_ON_JOB_CLOSE）守护核心进程，强杀应用时内核终止核心；桌面端验证强杀后核心退出 / 端口释放 / 重启可直接启动核心，单测与全量测试通过 | 2026-12-24 |
| I-018 | 本机 D 盘空间耗尽导致默认 target 链接失败 | 项目迁至 `E:\project\loom_pc`；用户手动清理回收站后 D 盘可用约 23.6 GB；后续构建均使用 E 盘默认 target，不再需要 `C:/lanbridge-target` | 2026-12-24 |
| I-020 | 第三方安全控件追加 ProxyOverride 绕过项导致系统代理误判冲突 | P2 验收中发现并修复：`matches_applied` 改为绕过项集合包含判定；新增 2 项单测，验收 37/37 通过，详见 D-028 | 2026-12-24 |
| I-024 | 关闭行为=最小化主窗口缺少托盘与显式退出通道 | P3-006：新增系统托盘与原生菜单、`minimize_to_tray` 关闭行为与托盘不可用回退、托盘退出显式标志通道、`WM_ENDSESSION` 关机语义验证；单测 233 passed、端到端 23/23，详见 D-036 | 2026-12-25 |
| I-023 | 开机启动未检测任务管理器「启动应用」禁用状态（StartupApproved） | FIX-001：读取 `StartupApproved\Run` 12 字节二进制（首字节奇数 = 禁用），`AutostartStatus.startupApprovedDisabled` + 设置页警告 /「重新启用开机启动」按钮 + 诊断导出字段；`set_enabled(true)` 写回 `0x02` 并校验；端到端 13/13、单测 326 passed，详见 D-043 | 2026-12-27 |
| I-025 | 诊断导出日志消息内嵌换行产生续行 | FIX-001：`single_line_log_message` 将 `\r` / `\n` / `\t` 折叠为空格后再渲染，单测覆盖；端到端 13/13，详见 D-043 | 2026-12-27 |
| I-027 | 侧边栏底部阶段标签仍显示「P2 · 基础代理」 | FIX-001：`AppInfo.phase` = `P4 · 特色功能`，侧边栏由 `useAppInfo()` 驱动（折叠显示 `P4`），仪表盘同源；端到端 13/13，详见 D-043 | 2026-12-27 |
| I-006 | GitHub Release 直连下载极慢，核心二进制经第三方镜像获取 | P5-003：核心在线更新多镜像回退 + 清单固定 SHA-256 + 版本探测，未通过校验绝不执行；端到端 49/49（3 镜像回退、坏哈希 / 截断 / 超限拒绝），详见 D-047 | 2026-12-28 |
| I-035 | MSI（perMachine）卸载不清开机启动项、无删除应用数据选项 | I-035：辅助模式 `--remove-app-data` / `--log-temp` + WiX 片段 `wix/lifecycle.wxs`（`REMOVEAPPDATA` 属性、卸载清理 + 真卸载清开机启动、升级跳过）+ `componentGroupRefs`；端到端 13/13、单测 387 passed、真实数据还原 `CLEANUP OK`，详见 D-054 | 2026-12-29 |
