# 当前任务

## 状态：P1 Mihomo 核心集成进行中（P1-001、P1-002 已完成，下一步 P1-003）

- **阶段**：P1 · Mihomo 核心集成
- **更新日期**：2026-12-22
- **版本管理**：已 `git init -b main`；Sidecar 二进制不入库，由 `scripts/fetch-mihomo.ps1` 下载（`.gitignore` 忽略 `*.exe`）；102 个文件已暂存，**尚未提交**（缺 `user.name` / `user.email` 与 `git remote`，见 issues I-008）。

## P1 任务拆分（小任务推进）

| 编号 | 名称 | 状态 | 说明 |
|---|---|---|---|
| P1-001 | Sidecar 二进制与核心信息检测 | ✅ 完成 | v1.19.35 固定版本 + SHA-256 校验 + `get_mihomo_core_info` + 仪表盘核心卡片 |
| P1-002 | 运行配置生成与端口冲突检查 | ✅ 完成 | `config.yaml` 生成（随机 Secret、仅回环）、端口真实 bind 探测、`prepare_mihomo_config` 等命令，**真实 `mihomo -t` 校验通过** |
| P1-003 | Mihomo 进程生命周期与异常退出 | 下一步 | 启动/停止/状态命令、隐藏控制台、捕获输出、意外退出记录与清理 |
| P1-004 | Controller API 客户端 | 待开始 | 恢复 `reqwest`；`/version`、`/configs` 等真实请求；状态/运行时长 |
| P1-005 | 核心日志采集与前端集成 | 待开始 | 日志落盘与脱敏、最近日志查询、仪表盘快捷启停与状态展示（含错误记录） |

## P1-002 实际结果

- **新模型**（`models/mihomo.rs`）：`MihomoPorts`（http 7890 / socks 7891 / mixed 7893 / controller 9090）、`PortRole`、`PortCheckItem`、`PortCheckReport`、`MihomoConfigInfo`。
- **端口检查**（`mihomo/ports.rs`）：对 `127.0.0.1:port` 真实 `TcpListener::bind`；占用 / 重复 / 0 端口 / 无权限分别返回可读原因。
- **配置生成**（`mihomo/config.rs`）：在 `<app_data_dir>/mihomo/config.yaml` 写入最小可运行配置（`allow-lan: false`、`bind-address: 127.0.0.1`、`external-controller: 127.0.0.1:9090`、32 位十六进制随机 Secret 使用 `getrandom 0.2`）；已有合法 Secret 复用；内容不变不重写；临时文件 + `fs::rename` 原子替换。Secret 不出现在任何 IPC 返回值中。
- **新命令**（`commands/mihomo.rs`）：`get_mihomo_ports`、`check_mihomo_ports`、`prepare_mihomo_config(AppHandle)`（返回配置路径/工作目录/是否写入/ready/端口检查等，不含 Secret）。
- **验证**：
  - `cargo check`：通过，0 warning。
  - `cargo test`：14 passed（新增 10 项；其中 `generated_config_passes_real_mihomo_config_test` 调用真实 Mihomo `-t` 校验生成配置通过）。
  - `cargo build`：通过（增量 6.26 s）。
- **未做**：界面尚未调用这些命令（P1-005 统一集成）；配置尚未被真正用于启动进程（P1-003）。

## 验证命令

```bash
cd src-tauri && cargo test && cargo check
```

## 当前未解决问题

- **I-002**：crates.io 直连超时，依赖用户级 rsproxy 镜像。
- **I-006**：GitHub Release 直连极慢；后续核心在线更新需设计可靠下载 + 校验链路。
- **I-008**：Git 仓库已初始化并暂存，等待用户配置提交身份与远程地址后首次提交并推送。
- **I-004 / I-005**：shadcn `cn` 导入需手工修正；3 个 UI 组件暂未使用。

## 下一步（P1-003）

实现 Mihomo 进程生命周期：`start`（校验二进制 → 准备配置 → 端口检查 → 以 `-d <working_dir> -f <config>` 启动隐藏进程）、`stop`（优雅退出，超时强制结束）、`status`（PID/运行时长/退出信息）、异步监控子进程意外退出并记录错误；同时把启动/停止/状态接到仪表盘。
