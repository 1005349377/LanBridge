//! 统一错误类型。
//!
//! 约定：
//! - 所有 Tauri 命令返回 `AppResult<T>`；
//! - `Serialize` 输出仅包含可安全展示给用户的错误描述，不包含凭据、Secret、完整订阅 URL 等敏感信息。

use serde::ser::{Serialize, Serializer};

use crate::database::DatabaseError;
use crate::mihomo::controller::ControllerError;

#[allow(dead_code)] // NotImplemented / Internal 为 P1+ 预留，P0 阶段仅用到 Io
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// 明确尚未实现的能力（占位，避免静默返回假数据）
    #[error("功能尚未实现：{0}")]
    NotImplemented(&'static str),

    /// 内部错误（消息在产生处已完成脱敏）
    #[error("内部错误：{0}")]
    Internal(String),

    /// Mihomo Controller API 请求失败（消息已脱敏，不包含 Secret）
    #[error("Controller 错误：{0}")]
    Controller(String),

    /// 标准 IO 错误
    #[error("IO 错误：{0}")]
    Io(#[from] std::io::Error),

    /// 配置（profile）导入 / 合并 / 校验 / 备份恢复失败（消息已脱敏，不含完整 URL 或凭据）
    #[error("配置错误：{0}")]
    Profile(String),

    /// 规则错误（消息已脱敏，不含 Secret 或凭据）
    #[error("规则错误：{0}")]
    Rule(String),

    /// DNS 与 Fake-IP 设置校验 / 物化 / 应用失败（消息不含 Secret 或凭据）
    #[error("DNS 错误：{0}")]
    Dns(String),

    /// 进程分流规则校验 / 枚举 / 物化 / 应用失败（消息不含 Secret 或凭据）
    #[error("进程错误：{0}")]
    Process(String),

    /// TUN 模式权限 / Wintun / 提权启动 / 启停 / 恢复失败（消息不含 Secret 或凭据）
    #[error("TUN 错误：{0}")]
    Tun(String),

    /// 基础设置（开机启动 / 关闭行为 / 启动参数）读写失败（消息不含凭据）
    #[error("基础设置错误：{0}")]
    Basic(String),

    /// 链式代理校验 / 物化 / 应用失败（消息不含节点凭据或 Secret）
    #[error("链式代理错误：{0}")]
    Chain(String),

    /// 数据与维护（配置备份 / 本地版本 / 诊断导出）失败（消息已脱敏，不含 Secret 或凭据）
    #[error("维护错误：{0}")]
    Maintenance(String),

    /// 实时连接监控（查询 / 关闭指定连接）失败（消息不含 Secret 或凭据）
    #[error("连接错误：{0}")]
    Connection(String),

    /// 代理组 / 节点查询、延迟测试与切换失败（消息已脱敏，不含 Secret 或节点凭据）
    #[error("代理错误：{0}")]
    Proxy(String),

    /// Windows 系统代理读取 / 修改 / 恢复失败（消息不含任何凭据或 Secret）
    #[error("系统错误：{0}")]
    System(String),

    /// 应用 / 核心在线更新失败（消息不含凭据、Secret 或签名私钥）
    #[error("更新错误：{0}")]
    Update(String),

    /// 本地数据层错误（消息由数据层生成，不包含 SQL 参数值或凭据）
    #[error("数据错误：{0}")]
    Database(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl From<ControllerError> for AppError {
    fn from(err: ControllerError) -> Self {
        AppError::Controller(err.to_string())
    }
}

impl From<DatabaseError> for AppError {
    fn from(err: DatabaseError) -> Self {
        AppError::Database(err.to_string())
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}
