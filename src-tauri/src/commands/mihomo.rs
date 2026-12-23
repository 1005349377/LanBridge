//! Mihomo 核心相关命令。
//!
//! 当前提供：
//! - 核心二进制信息查询（P1-001）；
//! - 端口配置读取、端口冲突检查、运行配置准备（P1-002）；
//! - Mihomo 进程启动、停止、状态查询（P1-003）；
//! - Controller API 运行状态查询（P1-004）；
//! - 核心日志查询（P1-005）。
//!
//! 所有返回值与错误信息均不包含 Controller Secret。

use tauri::Manager;

use crate::core::error::{AppError, AppResult};
use crate::mihomo::logs;
use crate::mihomo::process::MihomoProcessManager;
use crate::mihomo::{binary, config, ports, runtime};
use crate::models::mihomo::{
    MihomoConfigInfo, MihomoCoreInfo, MihomoLogsReport, MihomoPorts, MihomoRuntimeStatus,
    MihomoStatus, PortCheckReport,
};

/// 返回 Mihomo Sidecar 二进制的真实信息：定位路径、SHA-256 校验、`-v` 版本探测。
/// 找不到文件、校验失败或探测失败时仍返回 `Ok`，由 `status` / `available` / `message` 描述，
/// 便于前端展示可操作的错误提示。
#[tauri::command]
pub fn get_mihomo_core_info() -> MihomoCoreInfo {
    binary::inspect_core()
}

/// 返回当前端口配置（P1 阶段固定为默认值，P2 设置页接入可修改配置）。
#[tauri::command]
pub fn get_mihomo_ports() -> MihomoPorts {
    MihomoPorts::default()
}

/// 对默认端口配置执行真实的 `127.0.0.1` 绑定探测。
#[tauri::command]
pub fn check_mihomo_ports() -> PortCheckReport {
    ports::check_ports(&MihomoPorts::default())
}

/// 在应用数据目录生成（或更新）Mihomo 运行配置，并返回端口检查结果。
///
/// 返回值不包含 Controller Secret；配置未就绪（端口冲突等）时 `ready = false` 并给出说明。
#[tauri::command]
pub fn prepare_mihomo_config(app: tauri::AppHandle) -> AppResult<MihomoConfigInfo> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))?;
    let working_dir = data_dir.join(config::WORKING_DIR_NAME);
    let ports_config = MihomoPorts::default();

    let outcome = config::ensure_runtime_config(&working_dir, &ports_config)
        .map_err(|err| AppError::Internal(format!("写入 Mihomo 运行配置失败：{err}")))?;

    let port_check = ports::check_ports(&ports_config);
    let ready = port_check.all_available;
    let message = if ready {
        None
    } else {
        Some("有端口已被占用、重复或无效，请释放对应端口后重试；当前配置尚未用于启动核心。".to_string())
    };

    Ok(MihomoConfigInfo {
        config_path: outcome.path.display().to_string(),
        working_dir: working_dir.display().to_string(),
        generated: outcome.changed,
        ready,
        ports: ports_config,
        controller_listen: format!("127.0.0.1:{}", ports_config.controller),
        mode: "rule".to_string(),
        log_level: "info".to_string(),
        port_check,
        message,
    })
}

/// 启动 Mihomo 核心进程。
///
/// 使用应用数据目录下的 `mihomo/` 作为工作目录（`-d`）与运行配置位置（`-f`）。
/// 依次校验核心二进制、写入运行配置、检查端口，再以隐藏窗口方式启动；
/// 若进程在启动确认窗口内立即退出，返回包含脱敏日志片段的错误。
#[tauri::command]
pub fn start_mihomo(app: tauri::AppHandle) -> AppResult<MihomoStatus> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))?;
    let working_dir = data_dir.join(config::WORKING_DIR_NAME);
    let manager = app.state::<MihomoProcessManager>();
    manager.start(working_dir, &MihomoPorts::default())
}

/// 停止 Mihomo 核心进程（幂等：未运行时直接返回当前状态）。
#[tauri::command]
pub fn stop_mihomo(manager: tauri::State<'_, MihomoProcessManager>) -> AppResult<MihomoStatus> {
    manager.stop()
}

/// 返回 Mihomo 进程当前状态与最近一次退出记录。
#[tauri::command]
pub fn get_mihomo_status(manager: tauri::State<'_, MihomoProcessManager>) -> MihomoStatus {
    manager.status()
}

/// 查询核心真实运行状态：进程状态 + Controller API（`/version`、`/configs`）。
///
/// - 进程未运行时不会发起 HTTP 请求，`ready = false`，`message` 说明原因；
/// - 运行中时由 Rust 侧携带 Secret 访问回环 Controller，返回值与错误均不含 Secret；
/// - 任何失败都通过 `message` 返回，不向 IPC 抛出异常。
#[tauri::command]
pub async fn get_mihomo_runtime_status(app: tauri::AppHandle) -> MihomoRuntimeStatus {
    let manager = app.state::<MihomoProcessManager>();
    runtime::query_runtime(&manager).await
}

/// 查询本次会话采集到的核心日志（最近的 `limit` 条）与落盘信息。
///
/// - `limit` 省略或为 0 时返回默认 200 条，超过 500 条按 500 条截断；
/// - 返回值均已在 Rust 侧完成脱敏，不包含 Controller Secret 或 ANSI 控制序列；
/// - 未启动核心或尚无日志时返回空数组，落盘失败通过 `logFileError` 描述。
#[tauri::command]
pub fn get_mihomo_logs(
    limit: Option<u32>,
    manager: tauri::State<'_, MihomoProcessManager>,
) -> MihomoLogsReport {
    manager.logs(limit.unwrap_or(logs::DEFAULT_QUERY_LIMIT))
}
