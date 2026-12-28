//! 数据与维护（P3-007-A / P3-007-B）：配置备份、本地版本存储、恢复与重置、诊断信息导出。
//!
//! 模块划分：
//! - `bundle`：配置备份包（单文件 JSON，`format = lanbridge-config-backup`，`formatVersion = 1`）结构、
//!   映射与摘要；
//! - `service`：本地版本目录 `<app_data>/backups/config-versions/` 的创建、列表、导出、删除与保留策略；
//! - `diagnostics`：只读收集现有状态并生成脱敏纯文本诊断报告（不落盘）；
//! - `restore`：从本地版本 / 备份文件恢复逻辑配置（整体替换 / 合并、自动快照、真实校验与失败回滚）；
//! - `reset`：分级重置配置数据 / 全部应用数据（先停止核心并恢复系统代理，再清空数据与重建最小运行配置）。
//!
//! 与现有运行配置备份（`<working_dir>/backups/config-*.yaml`，最多 5 份）互相独立、互不修改。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::core::error::{AppError, AppResult};

pub mod bundle;
pub mod diagnostics;
pub mod reset;
pub mod restore;
pub mod service;

/// 备份根目录名（位于应用数据目录下）
pub const BACKUPS_DIR_NAME: &str = "backups";
/// 本地配置版本目录名（位于备份根目录下）
pub const CONFIG_VERSIONS_DIR_NAME: &str = "config-versions";
/// 版本备份包文件名前缀 `config-version-<毫秒>.json`
pub const VERSION_FILE_PREFIX: &str = "config-version-";
/// 版本备份包文件名后缀
pub const VERSION_FILE_SUFFIX: &str = ".json";
/// 版本元数据文件名后缀（`config-version-<毫秒>.meta.json`）
pub const VERSION_META_FILE_SUFFIX: &str = ".meta.json";
/// 保留的本地版本数量上限
pub const MAX_CONFIG_VERSIONS: usize = 10;
/// 单个配置备份包大小上限（32 MiB）
pub const MAX_CONFIG_BACKUP_BYTES: usize = 32 * 1024 * 1024;
/// 配置备份包格式标识
pub const BUNDLE_FORMAT: &str = "lanbridge-config-backup";
/// 配置备份包格式版本
pub const BUNDLE_FORMAT_VERSION: u32 = 1;
/// 导出白名单设置键（新增设置项须显式加入，否则不会进入备份）
pub const EXPORTED_SETTING_KEYS: &[&str] = &["basic_settings"];
/// 诊断信息格式版本
pub const DIAGNOSTIC_FORMAT_VERSION: u32 = 1;
/// 诊断信息中最多输出的最近核心日志条数
pub const DIAGNOSTIC_LOG_LIMIT: u32 = 100;
/// 诊断信息中最多列出的最近崩溃记录条数（P5-004）
pub const DIAGNOSTIC_CRASH_LIMIT: u32 = 10;
/// 恢复前自动创建的当前配置快照来源标记
pub const SNAPSHOT_SOURCE_PRE_RESTORE: &str = "pre_restore";
/// 重置（清空配置数据）前自动创建的当前配置快照来源标记
pub const SNAPSHOT_SOURCE_PRE_RESET: &str = "pre_reset";
/// 恢复时允许的 `override.yaml` 原文上限（2 MiB）
pub const MAX_RESTORE_OVERRIDE_BYTES: usize = 2 * 1024 * 1024;
/// 备份包中允许的配置（profile）数量上限
pub const MAX_RESTORE_PROFILES: usize = 200;

/// 构造维护错误（统一前缀「维护错误：」，消息不得包含凭据或 Secret）。
pub(crate) fn maintenance_err(message: impl Into<String>) -> AppError {
    AppError::Maintenance(message.into())
}

/// 提取可读错误消息（不含「XX 错误：」外层前缀，便于嵌套说明）。
pub(crate) fn error_message(err: &AppError) -> String {
    match err {
        AppError::NotImplemented(message) => (*message).to_string(),
        AppError::Internal(message)
        | AppError::Controller(message)
        | AppError::Profile(message)
        | AppError::Rule(message)
        | AppError::Dns(message)
        | AppError::Process(message)
        | AppError::Tun(message)
        | AppError::Basic(message)
        | AppError::Maintenance(message)
        | AppError::Proxy(message)
        | AppError::System(message)
        | AppError::Database(message) => message.clone(),
        other => other.to_string(),
    }
}

/// 恢复 / 重置操作进行中标记（阻止后台订阅自动更新并发写入）。
static MAINTENANCE_ACTIVE: AtomicBool = AtomicBool::new(false);

/// 恢复 / 重置操作互斥守卫：同一时刻仅允许一个恢复或重置流程执行，离开作用域自动释放。
pub struct MaintenanceGuard;

impl MaintenanceGuard {
    /// 进入恢复 / 重置流程；已有流程进行中时返回可读错误。
    pub fn enter() -> AppResult<Self> {
        if MAINTENANCE_ACTIVE
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(maintenance_err("正在执行恢复或重置操作，请稍后重试"));
        }
        Ok(Self)
    }
}

impl Drop for MaintenanceGuard {
    fn drop(&mut self) {
        MAINTENANCE_ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// 当前是否有恢复 / 重置操作进行中（供后台自动更新与刷新入口检查）。
pub fn is_maintenance_active() -> bool {
    MAINTENANCE_ACTIVE.load(Ordering::SeqCst)
}

/// 单元测试中需要独占维护标记 / 覆写锁的用例串行执行（避免并行测试互相拒绝）。
#[cfg(test)]
pub(crate) fn test_serial_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 应用数据目录下的数据与维护路径解析。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintenancePaths {
    data_dir: PathBuf,
}

impl MaintenancePaths {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    /// 应用数据目录
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// 配置备份根目录 `<app_data>/backups`
    pub fn backups_dir(&self) -> PathBuf {
        self.data_dir.join(BACKUPS_DIR_NAME)
    }

    /// 本地配置版本目录 `<app_data>/backups/config-versions`
    pub fn config_versions_dir(&self) -> PathBuf {
        self.backups_dir().join(CONFIG_VERSIONS_DIR_NAME)
    }
}

/// 将 Unix 毫秒格式化为 UTC 日期时间 `YYYY-MM-DD HH:MM:SS UTC`。
pub fn format_utc(ms: u64) -> String {
    let (year, month, day, hour, minute, second) = utc_parts(ms);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

/// 将 Unix 毫秒格式化为紧凑 UTC 时间 `YYYYMMDD-HHMMSS`（用于下载文件名）。
pub fn format_utc_compact(ms: u64) -> String {
    let (year, month, day, hour, minute, second) = utc_parts(ms);
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

/// 将 Unix 毫秒拆解为 UTC (年, 月, 日, 时, 分, 秒)。
fn utc_parts(ms: u64) -> (i64, u32, u32, u32, u32, u32) {
    let total_secs = (ms / 1000) as i64;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400) as u32;
    let (year, month, day) = civil_from_days(days);
    (
        year,
        month,
        day,
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60,
    )
}

/// Howard Hinnant 的 `civil_from_days` 算法：自 1970-01-01 起的天数 → (年, 月, 日)。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_utc_handles_epoch_and_known_timestamps() {
        assert_eq!(format_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_utc_compact(0), "19700101-000000");
        assert_eq!(format_utc(1_700_000_000_000), "2023-11-14 22:13:20 UTC");
        assert_eq!(format_utc_compact(1_700_000_000_000), "20231114-221320");
        assert_eq!(format_utc(999), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_utc_compact(999), "19700101-000000");
    }

    #[test]
    fn format_utc_handles_leap_year_and_day_boundaries() {
        assert_eq!(format_utc(1_709_164_799_000), "2024-02-28 23:59:59 UTC");
        assert_eq!(format_utc(1_709_164_800_000), "2024-02-29 00:00:00 UTC");
        assert_eq!(format_utc(1_709_251_200_000), "2024-03-01 00:00:00 UTC");
        assert_eq!(format_utc(1_709_251_199_999), "2024-02-29 23:59:59 UTC");
        assert_eq!(format_utc(1_709_251_200_000), "2024-03-01 00:00:00 UTC");
        // 2000 年为闰年（能被 400 整除）
        assert_eq!(format_utc(951_782_400_000), "2000-02-29 00:00:00 UTC");
        assert_eq!(format_utc(4_107_542_400_000), "2100-03-01 00:00:00 UTC");
    }

    #[test]
    fn maintenance_paths_resolve_under_app_data_dir() {
        let paths = MaintenancePaths::new("C:\\data");
        assert_eq!(paths.data_dir(), Path::new("C:\\data"));
        assert_eq!(paths.backups_dir(), PathBuf::from("C:\\data/backups"));
        assert_eq!(
            paths.config_versions_dir(),
            PathBuf::from("C:\\data/backups/config-versions")
        );
        assert_eq!(MAX_CONFIG_VERSIONS, 10);
        assert_eq!(MAX_CONFIG_BACKUP_BYTES, 32 * 1024 * 1024);
        assert_eq!(EXPORTED_SETTING_KEYS, &["basic_settings"]);
        assert_eq!(DIAGNOSTIC_LOG_LIMIT, 100);
    }
}
