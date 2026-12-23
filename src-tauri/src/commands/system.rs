//! Windows 系统代理相关命令（P2-004）。
//!
//! - `get_system_proxy_status`：只读查询当前用户系统代理与本应用接管状态；
//! - `enable_system_proxy`：核心运行且 Controller 就绪时，记录原始值并接管系统代理；
//! - `disable_system_proxy`：在注册表仍等于本应用写入值时按原始快照恢复（冲突不覆盖）；
//! - `forget_system_proxy_management`：仅清除接管状态文件（用于外部修改 / 状态文件损坏后由用户确认）。
//!
//! 返回值均不包含 `AutoConfigURL` 原文、节点凭据或 Controller Secret。

use tauri::{AppHandle, Manager};

use crate::core::error::AppResult;
use crate::mihomo::process::MihomoProcessManager;
use crate::mihomo::runtime;
use crate::models::mihomo::MihomoPorts;
use crate::models::system::SystemProxyStatus;
use crate::system::proxy::{CoreAvailability, SystemProxyManager};

/// 查询核心真实运行状态，并附带运行配置中的实际 Mixed 端口（就绪时可用）。
async fn core_availability(app: &AppHandle) -> (CoreAvailability, Option<u16>) {
    let manager = app.state::<MihomoProcessManager>();
    let runtime = runtime::query_runtime(&manager).await;
    let core = CoreAvailability {
        running: runtime.process_running,
        ready: runtime.ready,
    };
    let mixed_port = runtime
        .config
        .as_ref()
        .map(|config| config.mixed_port)
        .filter(|port| *port != 0);
    (core, mixed_port)
}

/// 查询当前 Windows 系统代理状态（只读，不修改注册表或状态文件）。
#[tauri::command]
pub async fn get_system_proxy_status(app: AppHandle) -> SystemProxyStatus {
    let (core, _) = core_availability(&app).await;
    app.state::<SystemProxyManager>().status(core)
}

/// 启用系统代理：要求核心运行且 Controller 就绪；首次接管先记录原始设置快照。
///
/// 目标地址为 `127.0.0.1:<核心实际 Mixed 端口>`（优先来自 Controller `/configs`，取不到时用当前默认端口）。
#[tauri::command]
pub async fn enable_system_proxy(app: AppHandle) -> AppResult<SystemProxyStatus> {
    let (core, mixed_port) = core_availability(&app).await;
    let mixed = mixed_port.unwrap_or_else(|| MihomoPorts::default().mixed);
    let address = format!("127.0.0.1:{mixed}");
    app.state::<SystemProxyManager>().enable(&address, core)
}

/// 关闭系统代理：仅在当前注册表仍等于本应用写入值时按原始快照恢复；外部修改时不覆盖并返回冲突状态。
#[tauri::command]
pub async fn disable_system_proxy(app: AppHandle) -> AppResult<SystemProxyStatus> {
    let (core, _) = core_availability(&app).await;
    app.state::<SystemProxyManager>().disable(core)
}

/// 放弃系统代理接管：只清除状态文件，不修改当前注册表（用于外部修改或状态文件损坏后由用户确认）。
#[tauri::command]
pub async fn forget_system_proxy_management(app: AppHandle) -> AppResult<SystemProxyStatus> {
    let (core, _) = core_availability(&app).await;
    app.state::<SystemProxyManager>().forget(core)
}
