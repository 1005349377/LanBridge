//! 链式代理模块（P4-001 / P4-002）。
//!
//! - 真实 Mihomo v1.19.35 实验已验证多级 `dialer-proxy` 链路（派生节点副本 + `select` 链代理组）；
//! - `validate`：链路名称 / 结构校验与派生命名；
//! - `materialize`：把启用链路物化进三层合并后的候选运行配置（引用缺失 / 冲突时跳过）；
//! - `service`：持久化、真实 `mihomo -t` 校验、原子提交 / 回滚与状态查询；
//! - `diagnose`：链路诊断（逐跳 TCP / 前缀 HTTP / DNS / TLS）与出口 IP 检测（P4-002）。

pub mod diagnose;
pub mod materialize;
pub mod service;
pub mod validate;

#[allow(unused_imports)]
pub use materialize::{plan_chains, ChainPlan, ChainStatus};
