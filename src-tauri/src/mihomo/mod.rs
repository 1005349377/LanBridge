//! Mihomo 核心集成层（P1 阶段实现）。
//!
//! 模块规划：
//! - `binary`：Sidecar 定位、SHA-256 完整性校验、版本探测（P1-001 已完成）；
//! - `config`：运行配置生成、随机 Secret、原子写入（P1-002 已完成）；
//! - `ports`：端口冲突检查（P1-002 已完成）；
//! - `process`：进程生命周期、输出采集、异常退出记录（P1-003 已完成）；
//! - Controller API 客户端（P1-004）；
//! - 核心日志采集与脱敏（P1-005）。
//!
//! 约束：前端不得绕过 Rust 直接访问 Controller；Controller 只监听 `127.0.0.1` 并使用随机 Secret。

pub mod binary;
pub mod config;
pub mod ports;
pub mod process;
