//! 自动更新命令（P5-003）。
//!
//! - `get_update_state`：读取应用 / 核心更新状态与更新设置（只读）；
//! - `save_update_settings`：保存更新端点与启动自动检查（校验端点：仅 HTTPS，回环地址允许 HTTP）；
//! - `check_updates`：获取并验证签名清单，比较应用版本与核心哈希；
//! - `download_app_update`：下载安装包（进度事件）并校验大小 / SHA-256 / Minisign 签名；
//! - `install_app_update`：再次校验后以 `/S /UPDATE /R` 启动安装程序（当前实例由安装器钩子通知正常退出）；
//! - `download_core_update`：按清单镜像顺序下载核心（回退 + SHA-256 + 版本探测），原子替换并支持回滚。
//!
//! 命令层只解析状态与转发调用；业务逻辑位于 `update` 模块。返回值不包含签名私钥、暂存路径或凭据。

use tauri::{AppHandle, Manager};

use crate::core::error::AppResult;
use crate::models::update::{UpdateSettings, UpdateState};
use crate::update::{self, UpdateManager};

/// 查询应用与核心更新状态（只读）。
#[tauri::command]
pub fn get_update_state(app: AppHandle) -> UpdateState {
    let manager = app.state::<UpdateManager>();
    update::snapshot(&manager)
}

/// 保存更新设置（更新端点与启动自动检查）；端点变化会清空已下载 / 已检查状态。
#[tauri::command]
pub fn save_update_settings(
    app: AppHandle,
    settings: UpdateSettings,
) -> AppResult<UpdateState> {
    let manager = app.state::<UpdateManager>();
    let db = app.state::<crate::database::Database>();
    update::save_settings(&db, &app, &manager, settings)
}

/// 检查应用与核心更新（签名清单校验失败时拒绝更新源）。
#[tauri::command]
pub async fn check_updates(app: AppHandle) -> AppResult<UpdateState> {
    let manager = app.state::<UpdateManager>();
    let db = app.state::<crate::database::Database>();
    update::check_updates(&app, &manager, &db).await
}

/// 下载应用更新包并校验（SHA-256 + Minisign 签名 + 大小）。
#[tauri::command]
pub async fn download_app_update(app: AppHandle) -> AppResult<UpdateState> {
    let manager = app.state::<UpdateManager>();
    update::download_app_update(&app, &manager).await
}

/// 安装已下载并校验通过的应用更新（启动安装程序并退出重启）。
#[tauri::command]
pub fn install_app_update(app: AppHandle) -> AppResult<UpdateState> {
    let manager = app.state::<UpdateManager>();
    update::install_app_update(&app, &manager)
}

/// 下载核心更新（镜像回退 + SHA-256 + 版本探测 + 替换 / 回滚）。
#[tauri::command]
pub async fn download_core_update(app: AppHandle) -> AppResult<UpdateState> {
    let manager = app.state::<UpdateManager>();
    let process = app.state::<crate::mihomo::process::MihomoProcessManager>();
    let proxy = app.state::<crate::system::proxy::SystemProxyManager>();
    let db = app.state::<crate::database::Database>();
    update::download_core_update(&app, &manager, &process, &proxy, &db).await
}
