//! LanBridge Rust 桌面服务层入口。
//!
//! 分层职责（见 PROJECT_SPEC.md 2.1）：
//! - 前端只通过本层注册的 Tauri Commands 获取数据与触发操作；
//! - 本层统一封装 Mihomo 生命周期、配置生成、Controller API、系统代理、TUN、SQLite、安全与日志。
//!
//! 当前阶段：P1 Mihomo 核心集成（进行中）。已提供应用信息 / 健康检查与核心二进制信息查询命令；
//! 配置生成、进程生命周期、Controller API、日志等能力随后续 P1 任务接入。

mod chain;
mod commands;
mod core;
mod database;
mod mihomo;
mod models;
mod security;
mod system;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::app::get_backend_health,
            commands::mihomo::get_mihomo_core_info,
            commands::mihomo::get_mihomo_ports,
            commands::mihomo::check_mihomo_ports,
            commands::mihomo::prepare_mihomo_config
        ])
        .run(tauri::generate_context!())
        .expect("LanBridge 桌面应用启动失败");
}
