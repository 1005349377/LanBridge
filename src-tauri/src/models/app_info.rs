//! 应用信息与健康检查模型。

use std::sync::OnceLock;
use std::time::Instant;

use serde::Serialize;

/// 后端进程启动时间，用于计算真实运行时长。
static PROCESS_START: OnceLock<Instant> = OnceLock::new();

fn process_start() -> Instant {
    *PROCESS_START.get_or_init(Instant::now)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    /// 应用名称
    pub name: String,
    /// 应用版本（来自 Cargo.toml）
    pub version: String,
    /// 当前开发阶段
    pub phase: String,
    /// 目标操作系统
    pub os: String,
    /// 目标处理器架构
    pub arch: String,
    /// 是否为调试构建
    pub debug: bool,
}

impl AppInfo {
    pub fn current() -> Self {
        Self {
            name: env!("CARGO_PKG_NAME").to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            // 与侧边栏阶段标签同源（FIX-001 / I-027）：随阶段路线更新
            phase: "P5 · 发布与稳定性".to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            debug: cfg!(debug_assertions),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendHealth {
    pub status: &'static str,
    pub service: &'static str,
    /// 后端进程已运行秒数
    pub uptime_secs: u64,
}

impl BackendHealth {
    pub fn current() -> Self {
        Self {
            status: "ok",
            service: env!("CARGO_PKG_NAME"),
            uptime_secs: process_start().elapsed().as_secs(),
        }
    }
}
