//! Mihomo 核心相关命令。
//!
//! 当前提供：
//! - 核心二进制信息查询（P1-001）；
//! - 端口配置读取、端口冲突检查、运行配置准备（P1-002）；
//! - Mihomo 进程启动、停止、状态查询（P1-003）；
//! - Controller API 运行状态查询（P1-004）；
//! - 核心日志查询（P1-005）；
//! - 代理组 / 节点查询、真实延迟测试与 Selector 切换（P2-003）。
//!
//! 所有返回值与错误信息均不包含 Controller Secret、节点凭据字段或原始响应体。

use tauri::Manager;

use crate::core::error::{AppError, AppResult};
use crate::database::Database;
use crate::mihomo::logs;
use crate::mihomo::process::MihomoProcessManager;
use crate::mihomo::{binary, config, ports, proxies, runtime};
use crate::models::mihomo::{
    MihomoConfigInfo, MihomoCoreInfo, MihomoLogsReport, MihomoPorts, MihomoProxiesView,
    MihomoRuntimeStatus, MihomoStatus, PortCheckReport, ProxyDelayBatchResult, ProxyDelayResult,
};
use crate::profiles::ProfilePaths;
use crate::system::proxy::SystemProxyManager;
use crate::tun::service as tun_service;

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

    crate::geodata::ensure_installed(&working_dir)
        .map_err(|err| AppError::Internal(format!("准备 GeoIP / GeoSite 数据失败：{err}")))?;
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
    // 运行配置启用 TUN 时必须走提权 helper（明确授权）；普通配置仍直接隐藏启动，不弹授权
    if config::runtime_tun_enabled(&working_dir) {
        manager.start_elevated(working_dir, &MihomoPorts::default())
    } else {
        manager.start(working_dir, &MihomoPorts::default())
    }
}

/// 停止 Mihomo 核心进程（幂等：未运行时直接返回当前状态）。
///
/// 在终止核心进程**之前**先按条件恢复本应用接管的 Windows 系统代理（仅当注册表仍等于本应用
/// 写入值时恢复；检测到外部修改时不覆盖、保留接管状态供设置页展示冲突）；恢复失败不会阻止
/// 核心停止，核心是否成功停止以返回状态为准。
///
/// 若运行配置启用了 TUN，先移除 `tun` 段并应用无 TUN 运行配置（失败仅记录），避免下次启动
/// 核心时意外再次请求管理员授权。
#[tauri::command]
pub fn stop_mihomo(app: tauri::AppHandle) -> AppResult<MihomoStatus> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))?;
    let paths = ProfilePaths::new(data_dir);
    let db = app.state::<Database>();
    if let Err(err) = tun_service::clear_tun_config_on_core_stop(&paths, &db) {
        eprintln!("[lanbridge] 停止核心前清理 TUN 配置失败：{err}");
    }
    let proxy = app.state::<SystemProxyManager>();
    if let Some(message) = proxy.restore_before_core_stop().message() {
        eprintln!("[lanbridge] 停止核心前系统代理处理：{message}");
    }
    let manager = app.state::<MihomoProcessManager>();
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

/// 查询运行中 Mihomo 的真实代理组与节点（Controller `/proxies` + 运行配置静态 `proxies` 补充 `server` / `port`）。
///
/// - 核心未运行 / 未就绪时不返回任何条目：`running` / `ready` 与 `message` 描述原因；
/// - 返回值不含 Controller Secret、节点凭据字段或配置细节；
/// - 内置 `GLOBAL` 与 `DIRECT` / `REJECT` 等伪节点不作为业务代理组 / 节点返回。
#[tauri::command]
pub async fn get_mihomo_proxies(app: tauri::AppHandle) -> MihomoProxiesView {
    let manager = app.state::<MihomoProcessManager>();
    match app.path().app_data_dir() {
        Ok(data_dir) => {
            proxies::query_proxies(&manager, &data_dir.join(config::WORKING_DIR_NAME)).await
        }
        Err(err) => {
            proxies::unavailable_view(&manager, format!("无法解析应用数据目录：{err}"))
        }
    }
}

/// 对单个节点 / 代理组发起核心侧真实延迟测试。
///
/// 参数非法或核心未运行 / 未就绪时返回可读错误；
/// 测速超时或失败时返回 `ok=false` 的结果对象（`delayMs=null` + 可读 `error`）。
#[tauri::command]
pub async fn test_proxy_delay(
    app: tauri::AppHandle,
    name: String,
    url: Option<String>,
    timeout_ms: Option<u32>,
) -> AppResult<ProxyDelayResult> {
    let manager = app.state::<MihomoProcessManager>();
    proxies::test_delay(&manager, &name, url.as_deref(), timeout_ms).await
}

/// 批量延迟测试：Rust 侧并发受限（上限 4）、单次最多 200 个节点，单项失败不影响其余，结果顺序与输入一致。
#[tauri::command]
pub async fn test_proxies_delay(
    app: tauri::AppHandle,
    names: Vec<String>,
    url: Option<String>,
    timeout_ms: Option<u32>,
) -> AppResult<ProxyDelayBatchResult> {
    let manager = app.state::<MihomoProcessManager>();
    proxies::test_batch_delays(&manager, &names, url.as_deref(), timeout_ms).await
}

/// 切换 `Selector` 组当前节点：校验组类型与目标成员后 `PUT /proxies/{group}`，
/// 重新读取 `/proxies` 确认 `now` 已变化并返回最新代理视图。
#[tauri::command]
pub async fn select_proxy(
    app: tauri::AppHandle,
    group: String,
    name: String,
) -> AppResult<MihomoProxiesView> {
    let manager = app.state::<MihomoProcessManager>();
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))?;
    proxies::select_proxy(
        &manager,
        &data_dir.join(config::WORKING_DIR_NAME),
        &group,
        &name,
    )
    .await
}
