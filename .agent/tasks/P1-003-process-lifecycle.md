# P1-003 · Mihomo 进程生命周期与异常退出处理

| 项 | 内容 |
|---|---|
| 编号 | P1-003 |
| 阶段 | P1 · Mihomo 核心集成 |
| 状态 | ✅ 完成（2026-12-22） |
| 开始日期 | 2026-12-22 |

## 目标

基于 P1-001 的二进制校验与 P1-002 的运行配置，真实启动 / 停止 Mihomo 子进程，持续采集其输出（不阻塞子进程、做基础脱敏），并在进程意外退出时记录可读原因，供后续 Controller API（P1-004）与界面（P1-005）使用。

## 范围

- 做：
  - `models/mihomo.rs`：`MihomoStatus`、`MihomoExitInfo` 等状态/退出信息模型（不含 Secret）；
  - `mihomo/process.rs`：`MihomoProcessManager`（Tauri 托管状态）：
    - `start`：校验核心就绪 → 生成/更新运行配置 → 真实端口检查 → 隐藏控制台启动 `mihomo -d <working_dir> -f <config.yaml>` → 捕获 stdout/stderr → 启动后短暂存活确认（立即退出则返回带日志片段的错误）；
    - `stop`：终止进程并等待退出，记录为「手动停止」；
    - `status`：运行状态、PID、启动时间、运行时长、工作目录/配置路径、最近一次退出信息；
    - 后台监控线程轮询子进程，**意外退出**时记录退出码、时间、脱敏后的最近日志片段；
    - 输出读取线程持续排空管道，避免子进程因管道写满阻塞；日志环形缓冲（进程内，供 P1-005 使用）；脱敏（去除 ANSI 控制序列、替换已知 Controller Secret）；
    - 应用退出时清理子进程（避免孤儿进程）；`Drop` 同样清理。
  - 命令：`start_mihomo`、`stop_mihomo`、`get_mihomo_status`，并在 `lib.rs` 注册托管状态与命令；
  - 测试：真实启动/停止、意外退出记录（外部强制结束进程）、端口被占用拒绝启动、重复启动拒绝、停止后可重启、日志脱敏。
- 不做：Controller API 请求（P1-004）、日志持久化/完整脱敏规则与界面集成（P1-005）、节点/订阅/系统代理/TUN（P2+）、优雅信号关闭（见决策记录）。

## 验收标准

- [x] `start_mihomo` 真实启动 Mihomo，进程存活且 Controller 端口可建立 TCP 连接
- [x] `stop_mihomo` 后进程退出、端口释放，`lastExit.unexpected = false`
- [x] 外部杀死进程后，状态在 ~1 秒内反映为未运行，`lastExit.unexpected = true` 且带退出码与脱敏日志片段
- [x] 端口被占用时拒绝启动并给出可读原因
- [x] 已运行时重复启动返回明确错误
- [x] 任何状态/错误信息不包含 Controller Secret
- [x] `cargo check` 0 warning，`cargo test` 全部通过
- [x] 文档更新（task card / completed / decisions / architecture / current-task / issues）

## 测试命令

```bash
cd src-tauri && cargo check
cd src-tauri && cargo test
```
