# P1-006 · 强制终止应用时防止 Sidecar 孤儿进程（Windows Job Object）

| 项 | 内容 |
|---|---|
| 编号 | P1-006 |
| 阶段 | P1 · Mihomo 核心集成（补充修复 I-017） |
| 状态 | ✅ 已完成（2026-12-24） |
| 依赖 | P1-003（进程生命周期） |
| 开始日期 | 2026-12-24 |

## 目标

修复 I-017：应用被强制结束（`taskkill /F`、任务管理器结束进程、崩溃）时，Mihomo sidecar 子进程不再成为孤儿继续占用 `7890 / 7891 / 7893 / 9090`，重启应用后可以直接再次启动核心。

## 范围

- 做：
  - `src-tauri/src/mihomo/job.rs`（新）：Windows Job Object 封装（`CreateJobObjectW` + `SetInformationJobObject(JobObjectExtendedLimitInformation, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)` + `AssignProcessToJobObject`；`Drop` 关闭句柄；非 Windows 平台为空操作；失败返回可读错误字符串，不阻断核心启动只记录日志）。
  - `Cargo.toml`：`windows-sys` 新增 `Win32_System_JobObjects`、`Win32_System_Threading`。
  - `mihomo/process.rs`：`MihomoProcessManager` 在首次启动时创建 Job；每次 `spawn()` 后立即把子进程（通过 `OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE)` 得到的句柄）加入 Job；作业句柄随管理器存活，应用进程无论正常退出还是被强杀，内核关闭最后一个句柄时自动终止 Job 内全部进程。
  - 测试：`job.rs` 单元测试（创建 Job → 启动真实子进程 → 加入 Job → 释放 Job 句柄 → 子进程被终止）；确认既有 `mihomo::process` 测试全部通过；桌面端真实强杀应用后核对 core 进程退出、端口释放，重启应用可以正常启动核心并启用系统代理。
- 不做：
  - 不改 `stop_mihomo` / `shutdown` 的正常停止流程（仍显式 `kill` + `wait`）。
  - 不引入新的 crate / 服务 / 驱动的进程守护机制。

## 验收标准

- [x] `job.rs` 单元测试通过：Job 句柄关闭时被加入 Job 的子进程被系统终止
- [x] `cargo check --lib` 0 warning、`cargo test --lib` 全量通过
- [x] 桌面端：启动核心 → 强制结束 `lanbridge.exe` → `mihomo*` 进程随之退出、7890/7891/7893/9090 无监听（I-017 场景修复）→ 重启应用可直接启动核心
- [x] 正常停止核心 / 正常退出应用 / 系统代理恢复行为不回归（系统代理原值 `127.0.0.1:7897` 保持）
- [x] 文档更新（`issues.md` 关闭 I-017、`decisions.md` 记录 Job Object 决策、`architecture.md`、`completed.md`、`current-task.md`）

## 测试命令

```bash
cd /e/project/loom_pc/src-tauri
env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY cargo test --lib -- mihomo::job
env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY cargo test --lib -- mihomo::process
cd /e/project/loom_pc/src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY cargo check --lib && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY cargo test --lib
```


---

## 实际结果（2026-12-24）

### 实现

- `src-tauri/src/mihomo/job.rs`（新）：`ChildJobGuard`：
  - `create()`：`CreateJobObjectW(null, null)` 创建匿名 Job，`SetInformationJobObject(JobObjectExtendedLimitInformation, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)`；失败时关闭句柄并返回可读错误字符串。
  - `assign(pid)`：`OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid)` → `AssignProcessToJobObject(job, process)` → 关闭临时进程句柄；失败返回中文错误（含 PID 与错误码）。
  - `Drop`：`CloseHandle(job)`，释放句柄时若仍有关联子进程由内核终止；`unsafe impl Send for ChildJobGuard`（句柄由 `Mutex<Inner>` 保护）；非 Windows 平台空操作实现。
- `src-tauri/Cargo.toml`：`windows-sys 0.101.0` 增加 `Win32_System_JobObjects`、`Win32_System_Threading`（`JOBOBJECT_EXTENDED_LIMIT_INFORMATION` 依赖 Threading 的 `IO_COUNTERS`）。
- `src-tauri/src/mihomo/process.rs`：`Inner` 新增 `job: Option<ChildJobGuard>`；首次 `start()` 时创建 Job，此后每次 `spawn()` 得到 PID 后立即 `assign(pid)`（失败仅 `eprintln!` 记录并继续启动，不阻断核心启动）；Job 句柄随管理器存活到进程退出。正常 `stop()` / `shutdown()` 仍沿用显式 `kill + wait` 并记录退出信息，行为不变。
- `src-tauri/src/mihomo/mod.rs`：注册 `pub mod job;` 并更新模块说明。

### 测试

- 新增 2 项 `mihomo::job::tests`（真实子进程 `ping`）：`closing_job_handle_terminates_assigned_child`（加入 Job 后子进程保持运行；释放 Job 句柄后系统终止子进程）、`assigning_invalid_pid_reports_error`。
- `cargo test --lib -- mihomo::job --test-threads=1`：2 passed。
- `cargo test --lib -- mihomo::process::tests --test-threads=1`：5 passed（原有启停、端口占用、非预期退出、日志落盘测试无回归）。
- `cargo check --lib`：0 warning；`cargo test --lib -- --test-threads=1`：**122 passed / 0 failed**（全量串行干净通过）。

### 桌面端端到端（真实核心 + 真实系统代理，桌面会话 + CDP）

- 脚本与产物：`E:/WorkBuddy/2026-12-22-16-51-19/p1-006-e2e/e2e.mjs`、`results.json`、`cargo-test-final.log`。
- 结果：**14 / 14 通过，0 控制台错误**。
  - 基线：系统代理为原始快照、无 `mihomo*` 进程与端口监听。
  - 启动真实核心（PID 记录一致）→ 启用系统代理（`ProxyServer=127.0.0.1:7893`、状态文件存在）。
  - **强制结束 `lanbridge.exe`（`Stop-Process -Force`）**：核心进程 `mihomo*` 随之退出（进程数为 0），`7890 / 7891 / 7893 / 9090` 无监听；系统代理仍为 `7893`、状态文件保留（待下次启动崩溃兜底恢复）。
  - 重启应用：`setup.startup_recovery()` 恢复系统代理为原始 `127.0.0.1:7897` 并清除状态文件；**无需手工清理即可直接再次 `start_mihomo` 成功并运行就绪**（I-017 修复验证）。
  - 回归：再次启用后 `stop_mihomo` 在终止前恢复原值并清状态；再次启用后正常关闭窗口退出（`RunEvent::Exit`）恢复原值、核心退出、端口释放。
  - 最终：本机系统代理为原始快照（`ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`、完整原始 `ProxyOverride`、无 PAC），`clash-verge` / `verge-mihomo` 正常运行。

### 清理

- 已删除临时启动器 `src-tauri/examples/launch_debug.rs`；已清理应用测试数据目录；已停止 Vite 与测试桩；无残留 `lanbridge` / `mihomo*` 进程。
