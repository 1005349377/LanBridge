//! LanBridge Rust 桌面服务层入口。
//!
//! 分层职责（见 PROJECT_SPEC.md 2.1）：
//! - 前端只通过本层注册的 Tauri Commands 获取数据与触发操作；
//! - 本层统一封装 Mihomo 生命周期、配置生成、Controller API、系统代理、TUN、SQLite、安全与日志。
//!
//! 当前阶段：P2 基础代理（P2-001 配置元数据与 SQLite 数据层）。已提供应用信息 / 健康检查、
//! 核心二进制信息查询、运行配置准备、端口检查、进程启动 / 停止 / 状态查询、Controller API 运行状态查询、
//! 核心日志查询（脱敏后缓冲与落盘），以及配置元数据命令（列表、重命名、启用 / 停用、删除）。

use tauri::Manager;

mod chain;
mod commands;
mod core;
mod database;
mod mihomo;
mod models;
mod security;
mod system;

use crate::core::error::AppError;
use crate::database::Database;
use crate::mihomo::process::MihomoProcessManager;

pub fn run() {
    let app = tauri::Builder::default()
        .manage(MihomoProcessManager::new())
        .setup(|app| {
            // 数据目录解析或数据库初始化失败时直接中止启动并给出可读错误，
            // 不静默回退到临时目录（避免用户数据与配置“消失”）。
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))?;
            let database = Database::open(&data_dir)?;
            app.manage(database);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::app::get_backend_health,
            commands::mihomo::get_mihomo_core_info,
            commands::mihomo::get_mihomo_ports,
            commands::mihomo::check_mihomo_ports,
            commands::mihomo::prepare_mihomo_config,
            commands::mihomo::start_mihomo,
            commands::mihomo::stop_mihomo,
            commands::mihomo::get_mihomo_status,
            commands::mihomo::get_mihomo_runtime_status,
            commands::mihomo::get_mihomo_logs,
            commands::profiles::list_profiles,
            commands::profiles::rename_profile,
            commands::profiles::set_enabled_profile,
            commands::profiles::delete_profile
        ])
        .build(tauri::generate_context!())
        .expect("LanBridge 桌面应用启动失败");

    app.run(|app_handle, event| {
        // 应用退出时确保不遗留 Mihomo 子进程
        if let tauri::RunEvent::Exit = event {
            app_handle.state::<MihomoProcessManager>().shutdown();
        }
    });
}
