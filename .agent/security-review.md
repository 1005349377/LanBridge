# LanBridge 安全审查报告（P5-006）

- **审查日期**：2026-12-28
- **审查对象**：LanBridge v0.1.0（提交 `2cd746f` 基线 + 本轮加固修改；Tauri 2.13.1 / wry 0.58.2 / React 19 / Rust stable）
- **审查范围**：Tauri 能力与 IPC、WebView / CSP、凭据与敏感数据、日志与诊断脱敏、文件与路径处理、自动更新与供应链、网络出站、提权与系统集成、依赖审计、仓库与发布卫生
- **结论摘要**：未发现可被远程利用的高危 / 中危缺陷；确认 4 项低风险加固点并已完成修复（最小化 capabilities、更新重定向防降级、版本号字符白名单、CSP 增补指令），重新构建安装包并通过真实运行冒烟验证（8 / 8）；记录 3 项残余风险与接受理由（依赖公告、HTTP 订阅边界、未做 Authenticode 签名）。依赖审计：pnpm 174 个包 0 漏洞；Rust 442 个包 1 条 `unmaintained` 公告（非漏洞）。

## 1. 审查方法

1. **静态审查**：逐项阅读 `src-tauri/src/**`（命令层、更新、凭据、脱敏、备份恢复、系统代理、提权 helper、安装器清理）、`src/**`（前端 IPC 封装、事件监听、启动回退页）、`tauri.conf.json`、`capabilities/default.json`、`nsis/installer-hooks.nsh`、`scripts/publish-release.mjs`。
2. **自动化扫描**：IPC 命令清单与注册一致性（81 条）、前端危险 API 扫描（`dangerouslySetInnerHTML` / `innerHTML` / `eval` / `localStorage` / 外链 / `console.*`）、Rust 进程与 shell 调用排查、仓库与 Git 历史密钥扫描。
3. **依赖审计**：`pnpm audit`（含 dev，经 npm registry）；`Cargo.lock` 全量 442 个 crate 经 OSV 批量查询（`https://api.osv.dev/v1/querybatch`，对应 RustSec 公告库）。
4. **运行时验证**：重新构建发布产物后，以全新数据目录直接启动 `target/release/lanbridge.exe`，通过 WebView2 远程调试（CDP）探测 capabilities 实际授权结果与 CSP 响应头 / 拦截行为；真实 AppData 采用「备份 → 暂存 → 还原 → 逐文件哈希核对」保护。

## 2. 威胁模型与信任边界

| 边界 | 说明 | 结论 |
|---|---|---|
| 本机单用户桌面应用 | 应用以当前用户普通权限运行；同一用户下的其它进程视为可信（可读用户 AppData、可调试本进程） | 符合预期；SECRET / 配置不以同用户攻击者为防护目标 |
| 提权边界（TUN helper） | UI 进程保持普通权限，启用 TUN 时经 UAC 明确授权，以 `lanbridge.exe --lanbridge-tun-helper <spec>` 启动 helper | 设计符合最小权限；helper 校验工作目录固定为 `%APPDATA%\com.lanbridge.desktop\mihomo`、核心二进制固定由应用解析与校验、配置固定为工作目录下 `config.yaml`（见 §3.8） |
| 不可信网络输入 | 订阅源响应、更新清单 / 安装包 / 核心下载、诊断用公网回显、导入的本地 YAML / 备份 JSON | 均受大小上限、超时、重定向上限、严格解析 / 签名 / 哈希校验与错误文案收敛约束 |
| 更新签名信任根 | 编译期内置 Minisign 公钥 `src-tauri/keys/updater.pubkey`；私钥离线保管、不入库、不在历史中 | 清单与安装包 / 核心均需通过内置公钥验签，未签名或签名不符一律拒绝 |

## 3. 逐项审查结果

### 3.1 Tauri 权限与 IPC

| 检查项 | 结论 | 依据 |
|---|---|---|
| 插件面 | 未引入任何 `tauri-plugin-*`（无 shell / fs / http / dialog / process 等插件） | `src-tauri/Cargo.toml` 无插件依赖；`package.json` 仅 11 个运行依赖（React / TanStack / Radix / Lucide 等） |
| capabilities 最小权限 | **已加固**：由 `core:default`（含 window / webview / path / app / image / resources / menu / tray 默认权限）收窄为仅 `core:event:allow-listen`、`core:event:allow-unlisten`（前端实际只用 `listen` / `unlisten`） | `src-tauri/capabilities/default.json`；运行时探测：事件监听 / 取消监听可用，`plugin:window|is_fullscreen` / `window|minimize` / `path|resolve_directory` / `app|version` 全部返回 `not allowed by ACL` |
| 全局 Tauri 注入 | `withGlobalTauri` 未开启（默认 false）；运行时 `typeof window.__TAURI__ === "undefined"` | `tauri.conf.json`；运行时探测 |
| 自定义命令面 | 81 条 `#[tauri::command]`，注册与定义完全一致（无遗漏、无多余）；仅 6 条接受 `String` 入参且均经业务层校验 | 脚本比对 `generate_handler!` 与 `#[tauri::command]` |
| 命令参数校验 | `file_name` 走 `is_valid_bundle_file_name`（仅 `config-version-<数字>.json` 等模式）；`id` 走 `is_safe_profile_id`（`[A-Za-z0-9-]{1,64}`）；`scope` 仅 `config` / `all`；测速 URL 仅 http/https 且不可内嵌凭据、超时 1000–30000 ms（不在范围内拒绝）；测速代理名经 `proxy_url` 路径分段编码（`url.path_segments_mut().push`，`/`、`?`、`#` 均被编码）；订阅 URL 校验 scheme / 主机名 / 长度 ≤ 2048 | `maintenance/service.rs`、`profiles/mod.rs`、`mihomo/proxies.rs`、`mihomo/controller.rs`、`profiles/remote.rs` |
| SQL 注入 | 全部查询使用参数绑定（`params!`），仅有固定列名 / 表名拼接 | `database/*.rs` |
| 前端权限 | 仅导入 `@tauri-apps/api/core` 与 `@tauri-apps/api/event`；无 `eval` / `new Function` / 动态脚本；无外链 `target="_blank"` / `window.open` / `location.href` 赋值 | 源码扫描 |

### 3.2 WebView 与内容安全策略（CSP）

生产 CSP 由运行时文档响应头实际下发（已通过 CDP Network 捕获）：

```
img-src 'self' data:; default-src 'self'; object-src 'none'; font-src 'self' data:;
style-src 'self' 'unsafe-inline'; connect-src 'self' ipc: http://ipc.localhost;
script-src 'self' 'sha256-Ybw0QZ1gn3hggbGIakqnEwCNz3A5L03lNj34I3roWpA='; base-uri 'self';
frame-ancestors 'none'
```

| 检查项 | 结论 | 依据 |
|---|---|---|
| 脚本来源 | 仅 `'self'` + Tauri 注入的内联启动脚本哈希；无 `'unsafe-inline'` / `'unsafe-eval'` | 响应头；页内注入 `<script>` 文本与 `<script src="data:...">` 均被拦截（`ran:false`） |
| 指令完整性 | **已加固**：在既有 `default-src 'self'` 基础上增补 `object-src 'none'`、`base-uri 'self'`、`frame-ancestors 'none'` | `tauri.conf.json` |
| 内联样式 | `style-src 'self' 'unsafe-inline'`（React 内联 `style` 属性所需），不构成脚本执行面 | 响应头 |
| 连接目标 | 仅 `'self'`、`ipc:`、`http://ipc.localhost`；无远程 connect 目标，外发网络请求全部由 Rust 侧发起 | 响应头 |
| DOM 注入 | 全仓库仅 `src/main.tsx` 使用 `innerHTML`，写入内容为**静态常量** `BOOTSTRAP_FALLBACK_HTML`；动态错误消息一律经 `textContent` 写入 | 源码扫描 |
| 本地存储 | 未使用 `localStorage` / `sessionStorage` / `IndexedDB`；应用状态不落 WebView 存储 | 源码扫描 |
| 控制台输出 | 前端无 `console.*` 调用（便于「0 控制台错误」验收，也避免敏感信息进入日志） | 源码扫描 |
| 开发 CSP | `devCsp` 仅 `pnpm tauri dev` 生效（含 `unsafe-eval` 与本地 dev server），不影响发布包 | `tauri.conf.json` |

### 3.3 凭据与敏感数据

| 检查项 | 结论 | 依据 |
|---|---|---|
| 订阅 URL 凭据 | 完整 URL 仅在 `%APPDATA%\com.lanbridge.desktop\secrets\<ref>.bin` 以 **DPAPI 当前用户范围**（`CRYPTPROTECT_UI_FORBIDDEN`，无 UI 提示）加密保存；数据库只存脱敏 `source_url` 与随机引用名；`validate_reference` 限定 `[A-Za-z0-9_-]` 且长度受限，杜绝路径穿越 | `security/credentials.rs`；`database/profiles.rs` |
| IPC 返回与错误 | 命令返回值均为 `ProfileSummary` 等脱敏结构，不含 `credential_ref` / 完整 URL / 凭据；错误描述不回显原始 YAML / JSON 或 secret | `commands/profiles.rs`、`profiles/service.rs`、`database/chains.rs` |
| 备份包导出 | 包含配置原文（订阅 YAML 含节点密码，为 Mihomo 运行所必需）；**不包含** DPAPI 密文与系统代理原始值；恢复后凭据需重新填写（I-026） | `maintenance/service.rs`、`maintenance/restore.rs` |
| 运行配置 | `mihomo/config.yaml` 含节点凭据与 Controller Secret（明文，位于用户 AppData，同用户可读）——已知边界 I-010；Secret 为 OS CSPRNG（`getrandom`）随机生成，仅用于 `127.0.0.1` 本机 Controller | `mihomo/config.rs`、`profiles/service.rs`、I-010 |
| 诊断导出 | 只读文本、不落盘；订阅地址脱敏、Controller Secret 替换为 `***`、用户目录替换为 `%USERPROFILE%`、不含配置原文 | `maintenance/diagnostics.rs`（含单测） |

### 3.4 日志、崩溃记录与脱敏

| 检查项 | 结论 | 依据 |
|---|---|---|
| 统一脱敏函数 | `security::redact::sanitize_log_line`：去除 ANSI / 控制字符、精确替换已知 secret（≥4 字符）、`scheme://user:pass@host` → `***@`、敏感键值（token / secret / password / api_key / authorization / cookie / sign 等，覆盖 `k=v`、`k: v`、JSON、URL 参数、`Authorization: Bearer`）→ `***`、单行截断 2000 字符 | `security/redact.rs`（含 20+ 单测） |
| 崩溃日志 | 写入前对摘要 / 详情 / 位置全部脱敏并截断（单条 ≤32 KiB、文件 512 KiB 轮转 1 份、读取上限 4 MiB）；前端上报按签名 10 秒去重且单会话 ≤20 条；仅本机保存、不上传 | `crash/mod.rs` |
| 核心日志 | 进入内存缓冲与 IPC 前逐行脱敏（Controller Secret 精确替换 + 通用规则） | `mihomo/logs.rs`、`mihomo/elevated.rs::read_log_report` |
| Rust 控制台输出 | `eprintln!` 仅用于启动中止 / 迁移 / 清理 / 启动失败等固定文案或脱敏后的路径，不含配置内容或 secret | 全量 `eprintln!` 审阅 |
| 错误提示收敛 | 更新 / 订阅 / 路径类错误统一映射为简短中文原因（如「无法连接服务器」「重定向次数过多」），不拼接原始 URL / 响应体 / 原始 JSON | `update/mod.rs::describe_reqwest_error`、`profiles/remote.rs`、`database/chains.rs` |

### 3.5 文件与路径处理

| 入口 | 校验 | 结论 |
|---|---|---|
| 配置（profile）ID → `profiles/<id>/source.yaml`、密文引用 | `[A-Za-z0-9-]{1,64}`；删除 / 启用 / 停用 / 刷新 / 恢复路径均先校验 | 通过 |
| 本地版本 / 导出 / 删除 / 恢复 `file_name` | 仅 `config-version-<数字>.json`（数字 ≤20 位、纯 ASCII 数字）；`file` 来源的展示名仅用于结果标签，不参与路径拼接 | 通过 |
| 配置备份文件（`configs/config-*.yaml`） | 文件名由程序生成，仅 `数字` 时间戳；恢复时只接受列出的备份名 | 通过 |
| 更新安装包保存名 | `asset_file_name`：仅取 URL 末段且白名单 `[A-Za-z0-9._-]`、不以 `.` 开头、≤120 字符，否则回退 `LanBridge_<version>_x64-setup.exe` | 通过（加固见 F-3） |
| 核心更新文件名 | `core_file_token` 将非 `[A-Za-z0-9._-]` 字符替换为 `_` | 通过 |
| 更新清单版本号 | **已加固**：版本号（应用与核心）限定 `[A-Za-z0-9.+-]` 且 ≤64 字符（纵深防御，避免异常版本号进入暂存文件名） | 通过 |
| TUN helper 工作目录 | 规范化后必须等于 `%APPDATA%\com.lanbridge.desktop\mihomo`；配置必须为该目录下存在的 `config.yaml` | 通过 |
| 提权 helper 参数 | 停止事件名必须为 `Local\LanBridgeTunStop-` 前缀且长度受限；UI PID 非 0；参数以引号包裹路径传递，无 shell 拼接 | 通过 |
| 迁移前备份目录 | 目录名由程序生成（`pre-migration-<毫秒>`，冲突递增），不读取用户输入 | 通过 |
| 安装器清理日志 `--log-file` | 以追加方式写入调用方给出的路径（仅同一用户权限，不创建父目录、不涉及提权；未知参数忽略）；属可接受边界 | 通过 |
| 原子写 | 关键配置 / 数据库 / 标记 / 崩溃状态文件均使用同目录临时文件 + rename | 通过 |

### 3.6 自动更新与供应链

| 检查项 | 结论 | 依据 |
|---|---|---|
| 清单验签 | `latest.json` 与同址 `.sig`（大小上限 1 MiB / 16 KiB）→ 用编译期内置公钥验签，失败即拒绝整个更新源；版本号白名单 + 必须严格高于当前版本（不提供降级） | `update/manifest.rs`、`update/verify.rs`、`update/mod.rs::fetch_manifest` |
| 安装包校验链 | 大小（≤1 GiB，声明大小严格比对）→ SHA-256 → Minisign 签名；全部通过才从 `.part` 重命名为最终文件并清理旧包；`install_app_update` 执行前**再次**校验文件存在、SHA-256、签名 | `update/mod.rs::download_and_verify_app`、`verify_downloaded_app` |
| 安装启动参数 | 固定 `/S /UPDATE /R`，无用户可控参数；`CREATE_NEW_PROCESS_GROUP` | `update/mod.rs::spawn_installer` |
| 更新地址策略 | 仅 HTTPS；仅回环主机（`localhost` / `127.0.0.1` / `[::1]`）允许 HTTP 且强制 `no_proxy` 直连；非回环 HTTP / file / ftp 拒绝 | `validate_url`（含单测） |
| 重定向降级 | **已加固**：自定义重定向策略，最多 5 次且每次目标必须通过 `validate_redirect_target`（仅 HTTPS 或回环 HTTP），阻断 HTTPS → 远程 HTTP 降级与 ftp / file 跳转 | `manifest.rs::redirect_policy`、`validate_redirect_target`（新增单测） |
| 核心在线更新 | 仅接受已签名清单中的镜像地址（同一 `validate_url` / 重定向策略）；大小 + 官方 SHA-256 + `mihomo -v` 版本探测均通过后才原子替换，失败回滚；记录绑定应用版本 | `update/mod.rs::download_core_mirrors`、`core_update.rs` |
| 签名密钥管理 | 公钥入库（`src-tauri/keys/updater.pubkey`），私钥仅离线保存（`p5-003/keys/updater.key`）；`.gitignore` 忽略 `src-tauri/keys/*.key`；发布脚本校验 key id 与内置公钥一致、私钥 / 口令仅经环境变量或参数传入不落盘；Git 全历史扫描未发现私钥 / token | `.gitignore`、`scripts/publish-release.mjs`、密钥扫描 |
| 安装包签名 | 未做 Authenticode 代码签名（SmartScreen 提示未知发布者）——已文档化；本地完整性与来源由 Minisign + SHA-256 + GitHub HTTPS 保障 | README「下载与安装」；I-043 |
| WebView2 运行时 | `downloadBootstrapper`：仅当系统缺少 WebView2 时由微软官方 HTTPS 下载引导器安装（未固定哈希，依赖微软 TLS PKI） | `tauri.conf.json`；残余风险 §7 |

### 3.7 网络出站

| 目标 | 约束 | 结论 |
|---|---|---|
| Mihomo Controller | 固定 `http://127.0.0.1:<port>`；不跟随重定向（`Policy::none()`）；Bearer Secret 仅发往回环；不读取 / 回显响应体原文 | 通过 |
| 订阅下载 | http / https（见 I-042 边界）；长度 ≤2048、总超时 / 连接超时、最多 5 次重定向、流式累计 ≤5 MiB（先检查 Content-Length）、gzip / deflate 超限保护；先走系统代理、仅连接失败时回退直连一次；错误不含完整 URL | 通过 |
| 更新下载 | 见 §3.6；清单 1 MiB / 签名 16 KiB / 安装包与核心 ≤1 GiB；清单 20 s、下载 1800 s 超时；回环直连、其余走系统代理；证书校验不关闭 | 通过 |
| 链路 / DNS 诊断 | 固定公共回显与探测端点（gstatic 204、ipinfo.io、ip-api.com、ipify.org）；请求不携带用户凭据；诊断临时目录含派生节点配置的边界见 I-030 | 通过（边界已记录） |
| 系统代理 | 只写 `HKCU\...\Internet Settings`（`ProxyEnable` / `ProxyServer` / `ProxyOverride` 及临时 PAC 清空后的恢复），启用前记录原始快照；关闭 / 退出 / 卸载时**仅当注册表仍等于本应用写入值**才恢复，外部修改不覆盖并报冲突 | `system/proxy.rs`（含单测） |
| 提权 helper 停止 / 状态 | 命名对象 `Local\LanBridgeTunStop-<随机>`，仅当前会话 | 通过 |

### 3.8 提权与系统集成

| 检查项 | 结论 |
|---|---|
| UI 权限 | 桌面进程始终普通权限；仅 TUN 需要时通过 `ShellExecuteExW("runas")` 触发 UAC（`SEE_MASK_NOCLOSEPROCESS`、无 UI 标志仅用于错误码判断）；取消授权返回可操作提示 |
| helper 约束 | 不信任 spec 中的可执行文件路径：二进制固定由 `binary::resolve_binary_path()` + `inspect_core()` 校验；工作目录与配置文件位置强校验；核心加入 `KILL_ON_JOB_CLOSE` Job Object，UI 退出 / 崩溃 / 被强杀时终止核心，防止残留 TUN 与路由 |
| 命名退出事件 | `Local\LanBridge.ShutdownRequest` 仅本会话可见；安装器清理辅助进程只触发正常退出流程（恢复系统代理、清理 TUN 覆写、停止核心），超时才兜底结束同名进程 |
| 卸载清理 | NSIS `PREUNINSTALL` 以 `--installer-cleanup --purge-autostart` 运行，并原生兜底删除 `HKCU\...\Run\LanBridge` 与 `StartupApproved\Run\LanBridge`；安装 / 升级（`$UpdateMode`）不删除开机启动项；卸载默认保留用户数据，`/DELETEAPPDATA` 或勾选时清理；MSI（perMachine）残留开机启动项为已知问题 I-035 |
| 开机启动 | 仅写 `HKCU`，命令行 `"<exe>" --autostart`（引号包裹）；检测并展示任务管理器「启动应用」禁用状态（FIX-001） |

### 3.9 依赖审计

| 生态 | 工具 / 数据源 | 结果 |
|---|---|---|
| npm（前端） | `pnpm audit --json`（全量，含 dev） | **0 漏洞**（174 个包：info 0 / low 0 / moderate 0 / high 0 / critical 0） |
| npm（生产） | `pnpm audit --prod --json` | **0 漏洞**（89 个包） |
| crates.io（Rust） | `Cargo.lock` 442 个包 → OSV `querybatch`（RustSec 公告库） | **1 条公告**：`RUSTSEC-2024-0449` — `unsafe-libyaml 0.2.11` *unmaintained*（信息性，无 CVE、无已知漏洞利用；来源：直接依赖 `serde_yaml_ng 0.10.0`）→ 记录为 I-041 |

关键组件版本：`tauri 2.13.1`、`tauri-runtime-wry 2.14.0`、`wry 0.58.2`、`reqwest 0.12.28`（rustls，无 native-tls）、`rusqlite 0.44.0`（bundled）、`minisign-verify 0.3.2`、`serde_yaml_ng 0.10.0`。

### 3.10 仓库与发布卫生

| 检查项 | 结论 |
|---|---|
| 密钥 / 凭据入库 | `git grep` 扫描私钥 / GitHub token / AWS key / `ghp_` / minisign 私钥等模式：仅命中测试夹具公钥 `src-tauri/tests/fixtures/update/test.pubkey`（公开测试密钥，非生产密钥）；`git log --all -S` 历史扫描无私钥 / token |
| 跟踪文件类型 | 无 `.exe` / `.msi` / `.dll` / `.db` / `.log` / `.zip` 入库；`src-tauri/binaries/*.exe`、`src-tauri/keys/*.key`、`dist-release/` 均忽略 |
| `.agent/` 内部文档 | 随公开仓库发布，包含本机路径与验收记录，已确认不含密钥、口令或私钥；发布前的验收明细记录在仓库外的 `E:/WorkBuddy/.../p5-00x/` 目录 |
| 发布脚本 | 校验三处版本一致 → 校验签名 key id 与内置公钥一致 → 生成签名清单到 `dist-release/`（不入库）→ 上传 Release → 回下载核对 `latest.json(.sig)` 与安装包 SHA-256 / 大小；私钥仅经环境变量 / 参数传入，不落盘 |

## 4. 本轮修复项（已完成并验证）

| 编号 | 位置 | 修改 | 验证 |
|---|---|---|---|
| F-1 | `src-tauri/capabilities/default.json` | `permissions` 由 `["core:default"]` 收窄为 `["core:event:allow-listen", "core:event:allow-unlisten"]`（前端只使用事件 listen / unlisten；业务操作经 81 个应用自定义 IPC 命令，命令内校验参数） | 运行时探测：listen / unlisten 成功；`window|is_fullscreen`、`window|minimize`、`path|resolve_directory`、`app|version` 均 `not allowed by ACL`；`get_update_state` / `get_maintenance_state` 正常 |
| F-2 | `src-tauri/src/update/manifest.rs` | `build_client` 改用自定义重定向策略 `redirect_policy()`：最多 5 次，且每次目标通过 `validate_redirect_target`（仅 HTTPS 或回环 HTTP），拒绝 HTTPS → 远程 HTTP 降级与其它协议 | 新增单测 `redirect_targets_must_stay_https_or_loopback` 通过；既有循环回环清单 / 下载测试与构建通过 |
| F-3 | `src-tauri/src/update/manifest.rs` | 新增 `is_safe_version_text`（`[A-Za-z0-9.+-]`，≤64 字符），应用 `validate_version_string` 与 `CoreRelease::validate` 复用；防止异常版本号进入暂存文件名（纵深防御） | 新增单测 `rejects_version_tokens_with_path_or_unusual_characters` 通过 |
| F-4 | `src-tauri/tauri.conf.json` | 生产 `csp` 增补 `object-src 'none'; base-uri 'self'; frame-ancestors 'none'` | 运行时响应头确认包含三条指令，且无 `unsafe-eval` / 脚本 `unsafe-inline`；页内 `<script>` 文本与 `data:` 脚本均被拦截 |

## 5. 发现项与处置

| 编号 | 级别 | 描述 | 处置 |
|---|---|---|---|
| F-1 ~ F-4 | 低（加固） | 见 §4 | **已修复**并重新构建验证 |
| I-041 | 低 / 提示 | `unsafe-libyaml 0.2.11`（经 `serde_yaml_ng 0.10.0`）被上游归档，RustSec 标记 `unmaintained`（无 CVE）。YAML 解析输入来自用户导入的配置 / 订阅 / 覆写文件，解析在本应用普通权限进程内完成 | **接受**（记录 I-041）：无已知漏洞利用；持续跟进 `serde_yaml_ng` 上游；后续评估迁移至维护中的 YAML 解析器（改动面大，不在 P5-006 内切换） |
| I-042 | 低 / 提示 | 订阅链接允许 `http://`：若用户使用非 HTTPS 订阅地址，订阅令牌与节点配置将明文传输（本地回环测试与自建源需要 http） | **接受并文档化**（记录 I-042）：README 与错误提示建议使用 HTTPS；后续可评估「仅回环允许 HTTP」的选项 |
| I-043 | 提示 | 发布安装包未做 Authenticode 代码签名：SmartScreen 显示未知发布者；下载后的完整性与来源由 Minisign 清单 + 安装包 / 核心验签 + GitHub HTTPS 保障；提权 TUN helper 的 UAC 对话框同样显示未知发布者 | **接受并文档化**（记录 I-043）：建议后续购买代码签名证书，同时改进 UAC 提示可信度 |
| I-010（已有） | 低 | Mihomo 运行配置中的 Controller Secret 明文落盘（同用户可读，仅回环使用） | 已记录，保留 |
| I-030（已有） | 提示 | 链路诊断临时目录含派生节点配置 | 已记录，保留 |
| I-035（已有） | 低 | MSI（perMachine）卸载不清理开机启动项 | 已记录，保留 |
| I-019（已有） | 低 | 全量单测并行运行时本地回环桩 / panic hook 测试偶发失败（本轮首轮 `cargo test --lib` 复现 2 项，重跑 386 passed） | 已记录，保留 |

## 6. 验证记录

| 项目 | 结果 | 产物 |
|---|---|---|
| `cargo check --lib` | 0 warning，退出码 0 | `p5-006/logs/cargo-check.log` |
| `cargo test --lib` | 首轮 384 passed / 2 failed（既有偶发：panic hook 写入计数、loopback redirect stub，见 I-019）；重跑 **386 passed / 0 failed**（新增 2 项）；`update::manifest` 9 passed | `logs/cargo-test.log`、`logs/cargo-test-rerun.log` |
| `pnpm check:version` | 三处版本一致 0.1.0 | `logs/check-version.log` |
| `pnpm typecheck` | 通过 | `logs/typecheck.log` |
| `pnpm build` | 通过（dist 生成） | `logs/frontend-build.log` |
| `pnpm tauri build` | 退出码 0；NSIS 22,897,827 B / MSI 33,275,904 B | `logs/tauri-build.log`、`install/` |
| `pnpm audit`（全量） | 0 漏洞 | `logs/pnpm-audit-all.json`、`logs/pnpm-audit-prod.json` |
| OSV Cargo 批量查询 | 442 包 / 1 条 informational（RUSTSEC-2024-0449） | `osv-cargo.json` |
| 真实运行冒烟（`smoke.mjs`） | **8 / 8 通过**、0 控制台错误、`restore.ok=true`：全新数据启动（标记 `dataVersion=1`、`schemaVersion=5`、`appVersion=0.1.0`、无 `crash.log`、系统代理未变）；事件监听可用；4 个未授权 core 命令均被 ACL 拒绝；自定义 IPC 正常；CSP 响应头含四条关键指令且内联 / data: 脚本被拦截；无 `window.__TAURI__` | `smoke-report.json`、`logs/smoke-round3.log`、`smoke-01-dashboard.png` |
| 真实数据保护 | 冒烟前备份真实 AppData（Roaming 15 文件 SHA-256 + Local 1036 文件整目录备份）→ 暂存 → 冒烟 → 还原并核对：15 / 15 文件哈希一致、Local 文件数一致、无残留进程 / 端口、系统代理不变 | `smoke-report.json` 的 `restore`、`appdata-manifest.json`、`backup/` |

> 说明：P5-005 的 39 项安装级端到端未重复执行（其覆盖的数据版本 / 迁移 / 兼容逻辑本轮未改动）；本轮改动集中在 capabilities、CSP 与更新下载策略，故以发布产物直接启动的冒烟（含权限与 CSP 实测）配合全量单测 / 构建作为验证。

## 7. 残余风险与建议

1. **代码签名**：为 NSIS / MSI 与 `lanbridge.exe` 增加 Authenticode 签名（EV 或 OV 证书），降低 SmartScreen 警告并提升 UAC 提示可信度（I-043）。
2. **YAML 解析依赖**：评估将 `serde_yaml_ng` 迁移到维护中的解析器（如 `serde-saphyr` / `saphyr`），消除 `unsafe-libyaml` 的未维护公告（I-041）；迁移需覆盖覆写 / 合并 / 校验全链路回归。
3. **订阅强制 HTTPS**：可考虑默认仅允许 HTTPS 订阅，HTTP 仅限回环 / 需显式确认，降低令牌明文风险（I-042）。
4. **WebView2 引导器**：离线环境缺少 WebView2 时安装包需联网下载引导器（微软官方 HTTPS），可提供离线安装包选项。
5. **Controller Secret 与运行配置**：属同用户可读的既知边界（I-010）；如未来支持多用户共享或服务化部署需改为更严格的 ACL / 集中管理。
6. **默认更新源单一**：默认依赖 GitHub Release，网络受限地区可能检查失败；可保持「用户可配置 HTTPS 镜像」的现状（I-037）。

## 8. 交付物

- 新安装包（重建后）：
  - `LanBridge_0.1.0_x64-setup.exe` — 22,897,827 B，SHA-256 `6cb30a46342188214e0091909b85901eadab3b2d8d51d00bdd9ce777bc8576f0`
  - `LanBridge_0.1.0_x64_zh-CN.msi` — 33,275,904 B，SHA-256 `a567f5d0840db8004bf651b326030dabda072368d2b92bbf3418e05b4415f92b`
  - `SHA256SUMS.txt`
- 仓库文档：`.agent/security-review.md`（本报告）、`.agent/tasks/P5-006-security-review.md`（任务卡）、`README.md`、`.agent/architecture.md`、`.agent/decisions.md`（D-051）、`.agent/issues.md`（I-041 ~ I-043）。
- 未更新 GitHub Release `v0.1.0`（仍为 P5-003 构建）；待 P5 整体验收后再决定是否发布新版本。
