//! 安全与凭据模块（随 P1 / P2 阶段逐步实现）。
//!
//! 已实现：
//! - `redact`：日志脱敏（ANSI 清理、已知 Secret 替换、URL 凭据与查询参数、
//!   敏感键值、Authorization / Bearer 令牌、单行截断）与 `sanitize_url`（展示用脱敏 URL）；
//! - `credentials`：Windows DPAPI（当前用户范围、禁止 UI 提示）密文保存订阅 URL 等凭据，
//!   数据库仅保存引用名（`credential_ref`）。
//!
//! 计划职责：
//! - Controller 随机 Secret 的安全存储与配置文件权限收紧。

pub mod credentials;
pub mod redact;
