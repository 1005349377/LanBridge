//! Tauri Commands 白名单。
//!
//! 约定：
//! - 每个命令都必须注册在 `lib.rs` 的 `invoke_handler` 中，未注册的命令不可从前端调用；
//! - 命令参数与返回值通过 `models` 中的 Serde 结构体传递；
//! - 错误统一返回 `core::error::AppError`，消息中不得包含凭据、Secret 或代理密码。

pub mod app;
pub mod basic;
pub mod chain;
pub mod connections;
pub mod crash;
pub mod dns;
pub mod maintenance;
pub mod mihomo;
pub mod process;
pub mod profiles;
pub mod rules;
pub mod system;
pub mod traffic;
pub mod tray;
pub mod tun;
pub mod update;
