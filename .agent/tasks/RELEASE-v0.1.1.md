# RELEASE · v0.1.1 版本发布

| 项 | 内容 |
|---|---|
| 编号 | RELEASE-v0.1.1 |
| 阶段 | 发布（基于 P5 发布与稳定性整体验收） |
| 状态 | ✅ 完成（2026-12-29；GitHub Release `v0.1.1` 已发布，匿名校验 6/6；2026-12-29 MSI 资产刷新为含 I-035 修复的新构建，D-055，匿名校验 7/7） |
| 依赖 | P5-004、P5-005、P5-006、P5-ACCEPT（全部 ✅） |
| 决策 | D-053；MSI 刷新 D-055 |

## 目标

把 P5 整体验收通过的当前代码发布为 GitHub Release `v0.1.1`（`v0.1.0` Release 仍停留在 P5-003 构建），并同步交付目录、README 与发布记录。

## 范围

- 做：
  - 三处版本号 `0.1.0 → 0.1.1`（`package.json` / `src-tauri/tauri.conf.json` / `src-tauri/Cargo.toml`，`src-tauri/Cargo.lock` 同步）。
  - 修复 `src/components/layout/Sidebar.tsx` 底部版本号硬编码 `v0.1.0` → 读取 `get_app_info` 的 `version`（未加载时显示 `—`）。
  - 新增 `release-notes/v0.1.1.md`（Release 正文）；更新 `README.md` 当前版本、下载表（v0.1.1 大小 / SHA-256）与说明。
  - `pnpm check:version`、`pnpm typecheck`、`pnpm build`、`cargo check --lib`、`cargo test --lib`、`pnpm tauri build`。
  - 真实运行冒烟（`E:/WorkBuddy/2026-12-22-16-51-19/release-0.1.1/smoke.mjs`，直接运行 0.1.1 构建产物，全新数据 + 真实 AppData 备份还原）。
  - 替换 `package/`（NSIS + MSI）与 `SHA256SUMS.txt`。
  - `scripts/publish-release.mjs --publish`（带 `--extra-asset` MSI、`--notes-file`、`--proxy`）发布 Release，随后匿名独立校验。
  - 更新 `.agent` 文档（current-task、completed、decisions D-053、project、AGENTS）与工作区记忆。
- 不做：
  - 不改功能、IPC 命令数（81）、schema（5）、数据版本（1）；不新增依赖。
  - 不做 Authenticode 签名（I-043 仍开放）；不提供核心在线更新（`--core` 未传）。
  - 不删除 `v0.1.0` Release 与其资产。

## 命令（可复用）

```bash
export PATH="/c/Users/Administrator/.workbuddy/binaries/node/versions/22.23.4-6:$PATH"
cd /e/project/loom_pc
env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy sh -c 'pnpm check:version && pnpm typecheck && pnpm build'
(cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo check --lib)
(cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo test --lib)
env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy pnpm tauri build
# 提交并推送（发布脚本要求工作区干净且 HEAD == origin/main）后发布：
env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy \
  LANBRIDGE_UPDATER_KEY="E:/WorkBuddy/2026-12-22-16-51-19/p5-003/keys/updater.key" \
  LANBRIDGE_UPDATER_KEY_PASSWORD="<离线口令>" \
  node scripts/publish-release.mjs \
    --notes "v0.1.1：崩溃日志与稳定诊断、配置迁移与升级兼容、安全加固与侧边栏版本号修正" \
    --notes-file release-notes/v0.1.1.md \
    --extra-asset "src-tauri/target/release/bundle/msi/LanBridge_0.1.1_x64_zh-CN.msi" \
    --publish --replace --proxy http://127.0.0.1:7897
```

产物位置：`src-tauri/target/release/bundle/nsis/LanBridge_0.1.1_x64-setup.exe`、`src-tauri/target/release/bundle/msi/LanBridge_0.1.1_x64_zh-CN.msi`；脚本输出 `dist-release/v0.1.1/`（不入库）。

## 实际结果（2026-12-29）

- **构建**（`release-0.1.1/logs/`）：`check:version` / `typecheck` / `frontend-build` / `cargo-check`（0 warning）exit 0；`cargo test --lib` 386 passed（前两轮各 1 ~ 2 失败为 I-019 偶发 `stub_batch_limits_concurrency_and_isolates_failures` 与一次 `crash::tests::installed_panic_hook_records_a_sanitized_panic` 并发锁竞争，单独运行通过、第三轮全量 386 passed）；`pnpm tauri build` exit 0（release 4m 37s）。安装器 / `lanbridge.exe`：`FileVersion 0.1.1`、`ProductVersion 0.1.1`、`ProductName LanBridge`。
- **产物**：setup `LanBridge_0.1.1_x64-setup.exe` 22,904,355 B SHA-256 `a0b8b59364d3bccad265b65e2f906ff4e96644dd9a3920e7fd196127555db9c9`；MSI `LanBridge_0.1.1_x64_zh-CN.msi` 33,275,904 B SHA-256 `bc9c4b22fb68f19a60f483573fb5ccac28db2f02d0c1403c3242aa98259cbd0b`；`package/` 已替换并写入 `SHA256SUMS.txt`。
- **冒烟**（`release-0.1.1/logs/smoke.log`）：**8 / 8 通过、0 控制台错误、`restoreOk=true`**（S1 真实 AppData 备份暂存 15 / 1,036 文件；S2 挂载与无 `window.__TAURI__`；S3 事件监听可用；S4 4 个未授权 core 命令被拒；S5 自定义 IPC 正常；S6 CSP 响应头与脚本拦截；S7 数据标记 `dataVersion=1 / schemaVersion=5 / appVersion=0.1.1`、无 `crash.log`、系统代理不变；S8 无控制台错误；真实数据还原）。
- **发布**：Release [`v0.1.1`](https://github.com/1005349377/LanBridge/releases/tag/v0.1.1)（非草稿、非预发布、latest；tag 指向 `06ef50e`）；4 资产：setup 22,904,355 B、MSI 33,275,904 B、`latest.json` 902 B、`latest.json.sig` 396 B（key id `ce7a9ee38596fe70`）。首轮 `publish.log` 上传 MSI 遇 HTTP 408（正文超时；setup 已上传），`--replace` 重试成功（`publish-round2.log`：删除并重传 4 资产，`latest.json` / `.sig` 与线上字节一致、线上安装包完整下载 SHA-256 与大小一致，`PUBLISH_EXIT=0`）。
- **匿名独立校验**（`release-0.1.1/verify-release.json` / `logs/verify-release.log`，**6 / 6**）：R1 `releases/latest` = `v0.1.1` 非草稿非预发布；R2 四资产 `state=uploaded` 且大小一致；R3 tag `v0.1.1` → `06ef50e`；R4 匿名下载 `latest.json` 与本地字节一致（`67535b25…`）；R5 `.sig` 字节一致；R6 Release 正文与 `release-notes/v0.1.1.md` 一致。首次校验 R4 偶发不一致，重跑一致且 curl 直下比对一致。
- **提交**：`06ef50e`（版本号、Sidebar 版本号修复、release notes、README）→ 发布记录提交（已推送 `origin/main`）。
- **后续**：0.1.0 用户默认更新端点将发现 `v0.1.1`；遗留 I-035、I-039 ~ I-044 不变；后续发版沿用同一流程（三处版本号 → `release-notes/v<版本>.md` → README 下载表 → 提交推送 → 构建 → `publish-release.mjs --publish`）。

## v0.1.1 MSI 刷新（2026-12-29，D-055）

- **触发**：I-035 修复完成并产出新 MSI 后，用户要求「把 v0.1.1 的 MSI 升级到最新版」。
- **做法**：仅替换 Release `v0.1.1` 的 `LanBridge_0.1.1_x64_zh-CN.msi`（旧 33,275,904 B `bc9c4b22…9bd0b` → 新 33,284,096 B `8f0cf24c98afdd9562663eb1af2e955682e5ef710aa9a755288301f9a6d7c5f0`，资产 id `965216509`）；`LanBridge_0.1.1_x64-setup.exe`（22,904,355 B `a0b8b593…db9c9`）、`latest.json`（902 B `67535b25…`）、`latest.json.sig`（396 B `5c9fde8a…`）保持原字节与上传时间不变；Release 正文更新为新的 `release-notes/v0.1.1.md`（MSI 行、MSI 卸载清理 / `REMOVEAPPDATA=1` 说明、已知限制）。脚本 `release-0.1.1/msi-refresh/refresh.mjs`（日志 `msi-refresh/refresh.log`、结果 `msi-refresh/release-after.json`：首轮 PATCH 以命令行内联 JSON 在 Windows 下被 GitHub 判「Problems parsing JSON」→ 改为临时文件 `--data-binary @file`；MSI 上传首轮 HTTP 408、第 2 次成功）。
- **同步**：`package/LanBridge_0.1.1_x64_zh-CN.msi` 与 `SHA256SUMS.txt`、`dist-release/v0.1.1/`（MSI、`release-meta.json`、`release-body.md`）、`release-notes/v0.1.1.md`、`README.md`、`.agent` 文档；MSI 沿用 i-035 已验证的同一构建产物字节（`8f0cf24c…c5f0`），未重新构建。
- **标签**：轻量标签 `v0.1.1` 由 `06ef50e` 前移至包含 I-035 与刷新记录的提交（Release 源码与 MSI 一致）。
- **匿名独立校验**（`release-0.1.1/verify-release.json` / `logs/verify-release-msi-refresh.log`，**7 / 7**）：R1 `releases/latest` = `v0.1.1` 非草稿非预发布；R2 四资产 `state=uploaded`、大小与 `digest` 全部一致（setup / `latest.json` / `.sig` 摘要不变，MSI 为新摘要）；R3 tag `v0.1.1` → 最新提交；R4 / R5 匿名下载 `latest.json` / `.sig` 与本地字节一致；R6 Release 正文与 `release-notes/v0.1.1.md` 一致；R7 匿名下载新 MSI 33,284,096 B、SHA-256 `8f0cf24c…c5f0` 且与 `package/` 字节一致。
- **边界**：版本号仍 0.1.1（三处版本号与 `Cargo.lock` 未改）；新 NSIS 构建（22,903,599 B `913d11ae…0a2`）未发布；未重新构建 / 未重新签名 `latest.json`（离线私钥口令未使用）；旧版 v0.1.1 MSI 用户安装新版 MSI 即可升级（S3 实测）。
