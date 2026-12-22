//! LanBridge Rust 桌面服务层入口。
//!
//! 分层职责（见 PROJECT_SPEC.md 2.1）：
//! - 前端只通过本层注册的 Tauri Commands 获取数据与触发操作；
//! - 本层统一封装 Mihomo 生命周期、配置生成、Controller API、系统代理、TUN、SQLite、安全与日志。
//!
//! 当前阶段：P1 Mihomo 核心集成（P1-005 收尾）。已提供应用信息 / 健康检查、核心二进制信息查询、
//! 运行配置准备、端口检查、进程启动 / 停止 / 状态查询、Controller API 运行状态查询，
//! 以及核心日志查询（脱敏后缓冲与落盘）。

use tauri::Manager;

mod chain;
mod commands;
mod core;
mod database;
mod mihomo;
mod models;
mod security;
mod system;

use mihomo::process::MihomoProcessManager;

pub fn run() {
    let app = tauri::Builder::default()
        .manage(MihomoProcessManager::new())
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
            commands::mihomo::get_mihomo_logs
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
