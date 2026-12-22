# P1-002 · 运行配置生成与端口冲突检查

| 项 | 内容 |
|---|---|
| 编号 | P1-002 |
| 阶段 | P1 · Mihomo 核心集成 |
| 状态 | ✅ 完成（2026-12-22） |
| 开始日期 | 2026-12-22 |

## 目标

为 Mihomo 生成最小可运行配置（含随机 Controller Secret），并在启动前对端口做真实占用检查，为 P1-003 的进程启动提供安全输入。

## 范围

- 做：
  - `models/mihomo.rs` 增加 `MihomoPorts`（HTTP 7890 / SOCKS 7891 / Mixed 7893 / Controller 9090）、`PortCheckReport`、`MihomoConfigInfo` 等模型；
  - `mihomo/ports.rs`：基于真实 `TcpListener::bind(127.0.0.1:port)` 的端口检查，处理重复端口与无效端口；
  - `mihomo/config.rs`：在应用数据目录 `mihomo/` 下生成 `config.yaml`（`allow-lan: false`、`bind-address: 127.0.0.1`、随机 Secret、Controller 仅 `127.0.0.1`），已有合法 Secret 时复用，临时文件 + 原子替换写入；
  - 命令：`get_mihomo_ports`、`check_mihomo_ports`、`prepare_mihomo_config`（返回配置路径、工作目录、端口检查结果；**不返回 Secret**）；
  - 使用真实 Mihomo `-t` 校验生成配置的语法有效性。
- 不做：启动/停止进程（P1-003）、Controller API（P1-004）、前端展示（P1-005）、节点/订阅合并（P2）。

## 验收标准

- [x] 生成的 `config.yaml` 通过真实 `mihomo -t` 校验
- [x] 端口占用时检查结果给出明确角色与可读原因
- [x] 重复调用保留已生成的 Secret，不重复随机化
- [x] 返回结构不包含 Secret；配置监听地址仅 `127.0.0.1`
- [x] `cargo test` / `cargo check` 通过

## 测试命令

```bash
cd src-tauri && cargo test
cd src-tauri && cargo check
```
