//! 统一时间来源：Unix 毫秒时间戳。
//!
//! 各模块（日志、进程状态、运行状态、数据库）共享同一实现，避免重复定义。

use std::time::{SystemTime, UNIX_EPOCH};

/// 返回当前 Unix 毫秒时间戳；系统时钟早于 Unix 纪元时返回 0。
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
