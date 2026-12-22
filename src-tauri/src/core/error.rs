//! 统一错误类型。
//!
//! 约定：
//! - 所有 Tauri 命令返回 `AppResult<T>`；
//! - `Serialize` 输出仅包含可安全展示给用户的错误描述，不包含凭据、Secret、完整订阅 URL 等敏感信息。

use serde::ser::{Serialize, Serializer};

#[allow(dead_code)] // NotImplemented / Internal 为 P1+ 预留，P0 阶段仅用到 Io
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// 明确尚未实现的能力（占位，避免静默返回假数据）
    #[error("功能尚未实现：{0}")]
    NotImplemented(&'static str),

    /// 内部错误（消息在产生处已完成脱敏）
    #[error("内部错误：{0}")]
    Internal(String),

    /// 标准 IO 错误
    #[error("IO 错误：{0}")]
    Io(#[from] std::io::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}
