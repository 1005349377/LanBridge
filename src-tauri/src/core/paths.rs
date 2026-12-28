//! 默认应用数据目录解析（无 `AppHandle` 场景使用）。
//!
//! 应用主体通过 Tauri `app.path().app_data_dir()` 解析数据目录；安装辅助（P5-002）、
//! 核心更新状态（P5-003）等运行在 Tauri 生命周期之外的模块需要同一路径，统一在此解析：
//! Windows 下为 `%APPDATA%\<identifier>`（与 `tauri.conf.json` 的 `identifier` 一致）。

use std::path::PathBuf;

/// 应用标识符（与 `tauri.conf.json` 的 `identifier` 保持一致）。
pub const APP_IDENTIFIER: &str = "com.lanbridge.desktop";

/// 默认应用数据目录 `%APPDATA%\com.lanbridge.desktop`；非 Windows 或环境缺失时返回 `None`。
pub fn default_app_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|base| PathBuf::from(base).join(APP_IDENTIFIER))
    }
    #[cfg(not(windows))]
    {
        None
    }
}
