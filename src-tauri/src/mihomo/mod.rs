//! Mihomo 核心集成层（P1 阶段实现）。
//!
//! 模块规划：
//! - `binary`：Sidecar 定位、SHA-256 完整性校验、版本探测（P1-001 已完成）；
//! - `config`：运行配置生成、随机 Secret、原子写入（P1-002 已完成）；
//! - `ports`：端口冲突检查（P1-002 已完成）；
//! - `process`：进程生命周期、输出采集、异常退出记录（P1-003 已完成）；
//! - `controller`：Controller API 客户端（回环 + Bearer Secret，P1-004 已完成）；
//! - `runtime`：进程状态 + Controller API 的运行就绪状态编排（P1-004 已完成）；
//! - `logs`：核心日志内存缓冲、落盘与轮转（P1-005 已完成，脱敏由 `security::redact` 完成）；
//! - `proxies`：代理组 / 节点查询、真实延迟测试与 Selector 切换（P2-003 已完成）；
//! - `job`：Windows Job Object 守护，防止应用被强制结束后遗留核心孤儿进程（P1-006）；
//! - `elevated`：TUN 会话的最小权限提权 helper（状态文件 / 停止事件 / 日志读取，P3-004）。
//!
//! 约束：前端不得绕过 Rust 直接访问 Controller；Controller 只监听 `127.0.0.1` 并使用随机 Secret。

pub mod binary;
pub mod config;
pub mod controller;
pub mod elevated;
pub mod job;
pub mod logs;
pub mod ports;
pub mod process;
pub mod proxies;
pub mod runtime;
