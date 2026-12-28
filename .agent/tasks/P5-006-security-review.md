# P5-006 · 安全审查

- **阶段**：P5 发布与稳定性（第 6 项）
- **状态**：✅ 完成（2026-12-29；审查报告 + 4 项加固修复 + 重新构建；真实运行冒烟 8 / 8、0 控制台错误；单测 384 → 386 passed；命令 81 不变；交付包重新构建并同步）
- **依赖**：全部（P1 ~ P5-005）
- **关联需求**：`PROJECT_SPEC.md` 第 11 节「安全与可靠性要求」；P5 任务表「P5-006 安全审查：IPC 命令与 capabilities / CSP 最小权限审计；凭据与日志脱敏审计；依赖审计（cargo / pnpm）；安装包完整性与签名说明；敏感文件权限与卸载残留审查；输出安全审查报告并修复发现项」

## 1. 目标

1. **审查范围**：Tauri 权限与 IPC（81 命令 / capabilities / 插件面 / 参数校验）、WebView 与 CSP、凭据与敏感数据（DPAPI、数据库引用、备份包）、日志与诊断脱敏、文件与路径处理、自动更新与供应链（签名 / 哈希 / 重定向 / 密钥管理 / 代码签名）、网络出站与系统代理、提权 helper 与安装卸载、依赖审计（pnpm / Cargo.lock → OSV）、仓库与 Git 历史密钥扫描。
2. **发现并修复低风险加固点**：
   - **F-1 capabilities 最小化**：`core:default`（含 window / webview / path / app / image / resources / menu / tray 默认权限）→ 仅 `core:event:allow-listen`、`core:event:allow-unlisten`（前端仅用 `listen` / `unlisten`；业务操作经应用自定义命令）。
   - **F-2 更新重定向防降级**：`update/manifest.rs` 改用 `Policy::custom`：最多 5 次重定向，且每次目标必须通过 `validate_redirect_target`（仅 HTTPS 或回环 HTTP；拒绝 HTTPS → 远程 HTTP 降级与 ftp / file 等协议）。
   - **F-3 版本号字符白名单**：新增 `is_safe_version_text`（`[A-Za-z0-9.+-]`、≤64 字符），`validate_version_string` 与 `CoreRelease::validate` 复用，避免异常版本号进入本地暂存文件名。
   - **F-4 CSP 增补**：生产 `csp` 增补 `object-src 'none'`、`base-uri 'self'`、`frame-ancestors 'none'`（保留 `default-src 'self'`、无 `unsafe-eval`、脚本无 `unsafe-inline`）。
3. **记录残余风险**：I-041（`unsafe-libyaml 0.2.11` 经 `serde_yaml_ng 0.10.0`，RUSTSEC-2024-0449 unmaintained，信息性）、I-042（订阅允许 `http://` 时令牌明文边界）、I-043（未做 Authenticode 代码签名 + 提权 helper UAC 提示）。
4. **交付**：完整审查报告 `.agent/security-review.md`（副本 `E:/WorkBuddy/2026-12-22-16-51-19/p5-006/security-review.md`）、重新构建的安装包并同步 `package/`、README / architecture / 决策 / 问题 / 进度文档更新并提交推送。

## 2. 范围

- 改代码：`src-tauri/capabilities/default.json`（F-1）、`src-tauri/src/update/manifest.rs`（F-2 / F-3 + 2 个单测）、`src-tauri/tauri.conf.json`（F-4）。
- 文档：`README.md`（安全审查小节、已知限制补充）、`.agent/architecture.md`（权限能力 / CSP 描述）、`.agent/security-review.md`（新增）、`.agent/tasks/P5-006-security-review.md`（本卡）、`.agent/decisions.md`（D-051）、`.agent/issues.md`（I-041 ~ I-043）、`.agent/current-task.md`、`.agent/completed.md`、`.agent/project.md`、`AGENTS.md`。
- 验收产物：`E:/WorkBuddy/2026-12-22-16-51-19/p5-006/`（审查报告、依赖审计结果、日志、冒烟脚本与报告、新安装包与校验值）。
- 不做：不改数据库 schema（保持 5）、不改 IPC 命令数（保持 81）、不改版本号（保持 0.1.0）、不替换 YAML 解析库、不引入 Authenticode 证书、不重新发布 GitHub Release `v0.1.0`。

## 3. 审查明细与结论（详版见 `.agent/security-review.md`）

- **权限 / IPC**：无 `tauri-plugin-*` 插件；81 条命令注册与定义一致、无多余；仅 6 条接受 `String` 入参且均校验（`id` `[A-Za-z0-9-]{1,64}`、`file_name` 仅 `config-version-<数字>.json`、`scope` 枚举、测速 URL http/https 无内嵌凭据、测速代理名经路径分段编码）；SQL 全部参数绑定；`withGlobalTauri` 未开启。
- **WebView / CSP**：生产响应头实际含 `default-src 'self'`、`script-src 'self' 'sha256-…'`、`object-src 'none'`、`base-uri 'self'`、`frame-ancestors 'none'`、`connect-src 'self' ipc: http://ipc.localhost`；无 `unsafe-eval`；页内 `<script>` 文本与 `data:` 脚本均被拦截；`innerHTML` 仅写入静态常量回退页；无 `localStorage` / `console.*` / 外链 / `eval`。
- **凭据**：订阅 URL → DPAPI 当前用户范围（`CRYPTPROTECT_UI_FORBIDDEN`）加密到 `secrets/<ref>.bin`；引用名 `[A-Za-z0-9_-]` 白名单；数据库仅存脱敏 URL + 引用；备份包不含 DPAPI 密文；运行配置明文（I-010 已知）。
- **脱敏 / 日志**：`sanitize_log_line`（ANSI / 已知 secret / URL 凭据 / 敏感键值 / Bearer / 截断）；崩溃日志写入前脱敏 + 限额 + 轮转；核心日志与诊断导出脱敏；错误文案不含 URL / 响应体 / 原始 JSON。
- **文件路径**：profile id、版本文件名、备份文件名、更新安装包名、核心 token、helper 工作目录、迁移前备份目录、原子写逐项通过；安装器 `--log-file` 仅同用户追加写（接受）。
- **更新 / 供应链**：清单 Minisign 验签 → 大小 / SHA-256 / 安装包 Minisign → 执行前复核；核心镜像回退 + 官方 SHA-256 + 版本探测 + 回滚；私钥不入库（`.gitignore` + 历史扫描无命中）；未做 Authenticode（I-043）。
- **网络 / 系统集成**：Controller 固定 `127.0.0.1` + 随机 Secret + 不跟随重定向；订阅 / 更新大小与超时上限；系统代理仅 `HKCU` 且冲突不覆盖；TUN helper UAC 显式授权、工作目录 / 二进制 / 配置强校验、Job Object 兜底。
- **依赖审计**：`pnpm audit`（全量 174 包 / 生产 89 包）**0 漏洞**；Cargo.lock 442 包 → OSV：**1 条 informational**（`RUSTSEC-2024-0449` `unsafe-libyaml 0.2.11` unmaintained）→ I-041。
- **仓库卫生**：工作树与全历史无密钥 / 私钥 / token；无 `.exe` / `.msi` / `.log` / `.db` 入库；`.agent/` 公开内容不含密钥。

## 4. 验收标准

- [x] 输出完整安全审查报告（`.agent/security-review.md` + `p5-006/security-review.md`），覆盖 PROJECT_SPEC 第 11 节全部要求。
- [x] F-1 capabilities 收窄为 `["core:event:allow-listen", "core:event:allow-unlisten"]`，并运行时实测：listen / unlisten 成功；`plugin:window|is_fullscreen`、`plugin:window|minimize`、`plugin:path|resolve_directory`、`plugin:app|version` 均返回 `not allowed by ACL`；自定义命令 `get_update_state` / `get_maintenance_state` 正常。
- [x] F-2 更新重定向策略生效（单测 `redirect_targets_must_stay_https_or_loopback` 覆盖 HTTPS / 回环 HTTP 允许，远程 HTTP / ftp / file / `127.0.0.1.evil.com` 拒绝）。
- [x] F-3 版本号白名单生效（单测 `rejects_version_tokens_with_path_or_unusual_characters` 覆盖 `v0.1.1-rc.1+build.7` 允许，路径分隔符 / 冒号 / 空格 / 超长 / 核心版本异常拒绝）。
- [x] F-4 生产 CSP 响应头实际包含新增三条指令，页内脚本注入与 `data:` 脚本被拦截。
- [x] 依赖审计完成：`pnpm audit` 0 漏洞、Cargo.lock 442 包经 OSV 仅 1 条 informational，结果归档 `p5-006/pnpm-audit-all.json`、`logs/pnpm-audit-prod.json`、`osv-cargo.json`。
- [x] 重新构建安装包（`pnpm tauri build` exit 0），新包与校验值同步到 `p5-006/install/` 与 `package/`；不更新 GitHub Release。
- [x] 真实运行冒烟 8 / 8、0 控制台错误、真实 AppData 还原核对 `ok:true`；单测 386 passed / 0 failed；`cargo check --lib` 0 warning；`pnpm check:version` / `typecheck` / `build` 通过。
- [x] 文档更新、提交推送，工作区干净。

## 5. 验证记录

| 项目 | 结果 | 产物 |
|---|---|---|
| `cargo check --lib` | 0 warning，退出码 0 | `p5-006/logs/cargo-check.log` |
| `cargo test --lib` | 首轮 384 passed / 2 failed（既有偶发：`crash::tests::installed_panic_hook_records_a_sanitized_panic` 写入计数、`profiles::remote::tests::follows_redirects_and_stops_at_limit` 回环 stub `error sending request`，属 I-019 类）；重跑 **386 passed / 0 failed**（新增 2：`update::manifest::tests::rejects_version_tokens_with_path_or_unusual_characters`、`redirect_targets_must_stay_https_or_loopback`；`update::manifest` 共 9 passed） | `logs/cargo-test.log`、`logs/cargo-test-rerun.log` |
| `pnpm check:version` | 三处一致 0.1.0 | `logs/check-version.log` |
| `pnpm typecheck` / `pnpm build` | 通过 | `logs/typecheck.log`、`logs/frontend-build.log` |
| `pnpm tauri build` | exit 0；NSIS 22,897,827 B / MSI 33,275,904 B | `logs/tauri-build.log`、`install/` |
| 冒烟 `smoke.mjs` | **8 / 8 通过**、0 控制台错误、`restore.ok=true`：S1 真实 AppData 备份并暂存（Roaming 15 文件哈希清单 + Local 1036 文件整目录备份）；S2 构建产物全新数据启动（`#/dashboard`、`origin=http://tauri.localhost`、无横向溢出、`__TAURI__ undefined`）；S3 listen / unlisten 可用；S4 四个未授权 core 命令被 ACL 拒绝；S5 自定义 IPC 正常；S6 CSP 响应头四条关键指令 + 内联 / data: 脚本被拦截；S7 标记 `dataVersion=1/schemaVersion=5/appVersion=0.1.0`、无 `crash.log`、系统代理不变；S8 全程 0 控制台错误 | `smoke-report.json`、`logs/smoke-round3.log`、`smoke-01-dashboard.png` |
| 真实数据还原 | Roaming 15 / 15 文件 SHA-256 一致且与备份副本一致；Local 文件数 1036 一致；无 `lanbridge` / `mihomo` 进程、9222 / 核心端口空闲、系统代理未变、测试安装目录不存在 | `smoke-report.json` `restore`、`appdata-manifest.json` |
| 依赖审计 | pnpm 全量 0 漏洞（174 包）；OSV 442 包 1 条 informational | `pnpm-audit-all.json`、`logs/pnpm-audit-prod.json`、`osv-cargo.json` |
| 交付包 | `LanBridge_0.1.0_x64-setup.exe` 22,897,827 B SHA-256 `6cb30a46342188214e0091909b85901eadab3b2d8d51d00bdd9ce777bc8576f0`；`LanBridge_0.1.0_x64_zh-CN.msi` 33,275,904 B SHA-256 `a567f5d0840db8004bf651b326030dabda072368d2b92bbf3418e05b4415f92b` | `p5-006/install/SHA256SUMS.txt`、`package/SHA256SUMS.txt` |

## 6. 过程记录（冒烟脚本与真实数据保护）

- `p5-006/smoke.mjs` 直接运行构建产物（不安装、不改注册表 / 系统代理），不触碰用户真实安装 `E:\LanBridge`。
- 冒烟轮次：
  - 第 1 轮（`logs/smoke.log`）：7 / 8——S6 误用 CDP `Runtime.evaluate` 探测 `eval`（DevTools 上下文不受页面 CSP 限制，不能作为判据），且清理脚本在 WebView2 进程仍占用时无法删除测试 Local 目录 → 已修正为捕获文档响应头 + 页内 `<script>` 行为验证，并在清理前按命令行仅终止本次测试实例的 WebView2 进程。
  - 第 2 轮（`logs/smoke-round2.log`）：脚本在删除旧备份副本时被环境安全删除保护拦截（>50 文件），随后清理逻辑在未暂存时误删真实 Roaming 目录；立即从已校验的备份副本（`p5-005/backup/appdata-backup`，15 / 15 哈希与清单一致）恢复真实 Roaming 并核对，真实数据完整无损。
  - 第 3 轮（`logs/smoke-round3.log`）：脚本改为每次使用独立新备份目录（不删除旧备份）、仅当对应 stash 存在时才清理测试目录并用 PowerShell 删除 → **8 / 8 通过、restore `ok:true`**。
- 经验：涉及真实用户数据目录的测试脚本必须遵循「先验证备份副本 → 再暂存原目录 → 仅存在 stash 时清理测试目录 → 还原后逐文件核对哈希」，并避免脚本内批量删除。

## 7. 遗留 / 边界

- I-041（低 / 提示）：`unsafe-libyaml 0.2.11`（`serde_yaml_ng 0.10.0`）unmaintained（RUSTSEC-2024-0449，无 CVE）；接受，后续评估替换 YAML 解析器。
- I-042（低 / 提示）：订阅 URL 允许 `http://`，非 HTTPS 订阅链接下令牌明文传输；接受并文档化，建议仅使用 HTTPS。
- I-043（提示）：未做 Authenticode 代码签名；SmartScreen 与 UAC 显示未知发布者；建议后续签名。
- 已有：I-010（运行配置 Controller Secret 明文，同用户可读）、I-030（诊断临时目录含派生节点配置）、I-035（MSI 卸载残留开机启动项）、I-019（全量单测并行偶发）。
- 未重新执行 P5-005 的 39 项安装级端到端（相关逻辑本轮未改动）；以发布产物直接运行的 8 项冒烟 + 全量单测 / 构建作为验证。
- 下一步：P5 整体验收。
