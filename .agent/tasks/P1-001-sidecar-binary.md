# P1-001 · Mihomo Sidecar 二进制与核心信息检测

| 项 | 内容 |
|---|---|
| 编号 | P1-001 |
| 阶段 | P1 · Mihomo 核心集成 |
| 状态 | ✅ 完成（2026-12-22） |
| 开始日期 | 2026-12-22 |

## 目标

以 Sidecar 方式引入真实的 Mihomo Windows amd64 二进制，建立「定位 → 校验 → 版本探测」的最小链路，并通过 Tauri 命令把真实核心信息暴露给前端。

## 范围

- 做：下载并固定 Mihomo 版本（v1.19.35，windows-amd64-v1）；放置在 `src-tauri/binaries/`；记录 SHA-256 与来源；`tauri.conf.json` 声明 `externalBin`；Rust `mihomo::binary` 实现路径解析、哈希校验、`mihomo -v` 版本探测；新增 `get_mihomo_core_info` 命令与模型；仪表盘「Mihomo 核心」卡片展示真实二进制状态（版本、路径、校验结果），不含任何模拟运行状态。
- 不做：生成配置、端口检查、启动/停止进程、Controller API、日志采集（后续 P1-002 ~ P1-005）。

## 验收标准

- [x] 二进制文件存在、可执行，`mihomo -v` 输出 `v1.19.35`
- [x] SHA-256 与本机记录一致，Rust 侧启动探测时校验
- [x] `get_mihomo_core_info` 返回真实版本、路径、校验状态；找不到/版本不符时返回结构化状态（`status`/`available`/`message`）
- [x] 仪表盘卡片显示真实核心信息，不伪造运行状态
- [x] `cargo check`（含单元测试）与 `pnpm typecheck && pnpm build` 通过

## 测试命令

```bash
src-tauri/binaries/mihomo-x86_64-pc-windows-msvc.exe -v
cd src-tauri && cargo test
pnpm typecheck && pnpm build
```
