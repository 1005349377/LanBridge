//! 安全与凭据模块（随 P1 / P2 阶段逐步实现）。
//!
//! 已实现：
//! - `redact`：日志脱敏（ANSI 清理、已知 Secret 替换、URL 凭据与查询参数、
//!   敏感键值、Authorization / Bearer 令牌、单行截断），供核心日志采集与后续日志模块复用。
//!
//! 计划职责：
//! - Windows DPAPI / Credential Manager 封装，用于保存订阅凭据、代理密码等秘密；
//! - Controller 随机 Secret 的安全存储与配置文件权限收紧。

pub mod redact;
