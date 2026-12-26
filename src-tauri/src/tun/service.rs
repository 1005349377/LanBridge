//! TUN 模式生命周期服务（P3-004）。
//!
//! 关键约束：
//! - TUN 配置物化在 `custom/override.yaml` 的 `tun` 段（固定安全默认值），与规则 / DNS
//!   共用 `profiles::service::override_lock`；合成候选经真实 `mihomo -t` 通过后才写入覆写并
//!   备份替换 `config.yaml`，失败回滚。
//! - 启用 TUN 时通过明确授权（UAC）提权启动 helper 托管核心（UI 保持原权限）；启动后轮询
//!   核心存活、日志中的 TUN 错误、系统适配器与默认路由，就绪才返回成功。
//! - 任何失败路径：停止提权核心 → 恢复旧覆写与旧运行配置 → 原本在运行的核心尽力恢复普通启动，
//!   并返回可操作的修复指引。
//! - 关闭 TUN：移除配置 → 停止提权核心 → 若原本在运行则重启普通核心以回收管理员权限 →
//!   确认适配器与默认路由消失。
//! - 应用异常退出：helper 监视 UI 进程退出并终止核心，网络自动恢复；下次启动清理遗留 `tun`
//!   段并给出恢复提示。

use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::Database;
use crate::mihomo::binary;
use crate::mihomo::config as core_config;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::mihomo::{MihomoLogEntry, MihomoPorts};
use crate::models::tun::{TunState, WintunStatus};
use crate::profiles::service as profile_service;
use crate::profiles::{self, ProfilePaths};
use crate::system::elevation;
use crate::system::tun as system_tun;

use super::validate;

/// 等待 TUN 适配器 / 默认路由就绪的超时。
const TUN_READY_TIMEOUT: Duration = Duration::from_secs(20);
/// 触发修复指引的统一后缀。
const REPAIR_HINT: &str = "修复建议：确认在 UAC 中允许管理员授权、关闭其他代理软件的 TUN 模式后重试；如仍失败，请查看核心日志（logs/core.log）或重启系统恢复网络。";

fn tun_err(message: impl Into<String>) -> AppError {
    AppError::Tun(message.into())
}

fn map_profile_err(err: AppError) -> AppError {
    match err {
        AppError::Profile(message) => AppError::Tun(message),
        other => other,
    }
}

fn err_text(err: AppError) -> String {
    match err {
        AppError::Tun(message) => message,
        other => other.to_string(),
    }
}

/// 启动时恢复提示（进程内会话级状态，不落盘）。
pub struct TunNoticeState {
    notice: Mutex<Option<String>>,
}

impl TunNoticeState {
    pub fn new() -> Self {
        Self {
            notice: Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<String>> {
        self.notice.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn set(&self, message: String) {
        *self.lock() = Some(message);
    }

    pub fn get(&self) -> Option<String> {
        self.lock().clone()
    }

    pub fn clear(&self) {
        *self.lock() = None;
    }
}

impl Default for TunNoticeState {
    fn default() -> Self {
        Self::new()
    }
}

fn read_override_raw(paths: &ProfilePaths) -> AppResult<Option<String>> {
    let text = profiles::read_optional_text(&paths.override_path())
        .map_err(|err| tun_err(format!("读取用户覆写配置失败：{err}")))?;
    Ok(text.filter(|value| !value.trim().is_empty()))
}

fn write_optional_file(path: &Path, content: Option<&str>) -> io::Result<()> {
    match content {
        Some(text) => profiles::write_text_atomic(path, text),
        None => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        },
    }
}

fn write_override_text(paths: &ProfilePaths, content: Option<&str>) -> io::Result<()> {
    write_optional_file(&paths.override_path(), content)
}

fn restore_runtime_config(working_dir: &Path, previous: Option<&str>) -> Result<(), String> {
    let config_path = working_dir.join(core_config::RUNTIME_CONFIG_FILE);
    match previous {
        Some(text) => profiles::write_text_atomic(&config_path, text)
            .map_err(|err| format!("恢复运行配置失败：{err}")),
        None => match fs::remove_file(&config_path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("清理运行配置失败：{err}")),
        },
    }
}

/// 读取当前启用配置的源文件文本（无启用配置时返回 None）。
fn load_active_source(paths: &ProfilePaths, db: &Database) -> AppResult<Option<String>> {
    let Some(record) = db
        .list_profiles()
        .map_err(AppError::from)?
        .into_iter()
        .find(|record| record.enabled)
    else {
        return Ok(None);
    };
    if !profiles::is_safe_profile_id(&record.id) {
        return Err(tun_err("当前启用配置的标识无效"));
    }
    match profiles::read_optional_text(&paths.source_path(&record.id)) {
        Ok(Some(text)) => Ok(Some(text)),
        Ok(None) => Err(tun_err(
            "当前启用配置缺少源配置文件，请重新导入或更新该配置",
        )),
        Err(err) => Err(tun_err(format!("读取启用配置源文件失败：{err}"))),
    }
}

fn wintun_status() -> WintunStatus {
    let inspection = system_tun::inspect_wintun();
    let message = if !cfg!(windows) {
        "当前平台不支持 Wintun 驱动检查".to_string()
    } else if inspection.driver_installed {
        "已检测到系统 Wintun 驱动（wintun.sys）；核心内置 Wintun 运行时，无需额外的 wintun.dll".to_string()
    } else {
        "未检测到系统 Wintun 驱动（wintun.sys）：启用 TUN 时核心将在管理员授权下尝试自动安装；若安装失败请重启系统后重试".to_string()
    };
    WintunStatus {
        driver_installed: inspection.driver_installed,
        driver_path: inspection.driver_path,
        message,
    }
}

/// 从核心日志中识别 TUN 启动错误（Mihomo 在 TUN 创建失败时不会退出，只记录 error 日志）。
pub(crate) fn detect_tun_startup_error(entries: &[MihomoLogEntry]) -> Option<String> {
    let line = entries
        .iter()
        .rev()
        .map(|entry| entry.message.as_str())
        .find(|message| {
            let lower = message.to_ascii_lowercase();
            lower.contains("start tun listening error")
                || lower.contains("configure tun interface")
                || lower.contains("start tun error")
        })?;
    let lower = line.to_ascii_lowercase();
    if lower.contains("access is denied") {
        Some(
            "核心无法创建 Wintun 适配器（Access is denied）：管理员授权未生效或被系统策略拦截；请确认 UAC 授权并关闭其他代理软件的 TUN 模式"
                .to_string(),
        )
    } else if lower.contains("cannot create a file when that file already exists")
        || line.contains("已存在")
    {
        Some(
            "同名 TUN 适配器（LanBridge）已存在或冲突：请先关闭其他代理软件的 TUN 模式或重启系统"
                .to_string(),
        )
    } else {
        Some(format!(
            "核心报告 TUN 启动错误：{}",
            crate::security::redact::truncate_chars(line, 200)
        ))
    }
}

/// 构造当前 TUN 状态视图。
pub fn build_state(
    paths: &ProfilePaths,
    manager: &MihomoProcessManager,
    notice: &TunNoticeState,
) -> AppResult<TunState> {
    let raw = read_override_raw(paths)?;
    let configured = validate::has_enabled_tun(raw.as_deref());
    let status = manager.status();
    let core_running = status.running;
    let core_elevated = manager.is_elevated_backend();
    let snap = system_tun::snapshot(validate::TUN_DEVICE);
    let active = configured
        && core_running
        && core_elevated
        && snap.adapter_present
        && snap.adapter_matches_device
        && snap.adapter_up
        && snap.route_active;
    let residual_detected = !active && (snap.adapter_present || snap.route_active);
    let core_info = binary::inspect_core();
    let wintun = wintun_status();
    let platform_supported = cfg!(windows);

    let mut message = None;
    if !platform_supported {
        message = Some("当前平台不支持 TUN 模式（仅支持 Windows x64）".to_string());
    } else if let Some(err) = snap.error.as_ref() {
        message = Some(format!(
            "系统 TUN 状态探测失败：{err}；请检查系统网络服务后重试"
        ));
    } else if residual_detected {
        message = Some(
            "检测到残留的 TUN 适配器或默认路由：请确认没有其他代理软件正在使用 TUN；如网络异常，请重新启用并关闭 TUN 模式，或重启系统恢复网络"
                .to_string(),
        );
    } else if configured && !core_running {
        message = Some(
            "TUN 模式已配置为启用，但核心未运行：可点击「启用 TUN 模式」重新启动提权核心，或先关闭 TUN 模式"
                .to_string(),
        );
    } else if configured && core_running && !core_elevated {
        message = Some(
            "TUN 已配置但当前核心不是提权 TUN 会话：请关闭 TUN 模式后重新启用"
                .to_string(),
        );
    } else if configured && core_running && core_elevated && !active {
        message = Some(
            "提权核心已启动，但 TUN 适配器 / 默认路由尚未就绪：请稍后刷新，若持续如此请关闭后重新启用"
                .to_string(),
        );
    } else if !configured && core_running && !core_elevated {
        message = None;
    }

    Ok(TunState {
        platform_supported,
        configured,
        active,
        core_running,
        core_elevated,
        adapter_present: snap.adapter_present,
        adapter_if_index: snap.adapter_if_index,
        route_active: snap.route_active,
        residual_detected,
        ui_elevated: elevation::is_elevated(),
        can_request_elevation: platform_supported,
        device_name: validate::TUN_DEVICE.to_string(),
        stack: validate::TUN_STACK.to_string(),
        dns_hijack: validate::DNS_HIJACK.iter().map(|item| item.to_string()).collect(),
        core_available: core_info.available,
        wintun,
        recovery_notice: notice.get(),
        message,
        updated_at_ms: now_ms(),
    })
}

/// 查询 TUN 状态（只读，不修改配置或系统状态）。
pub fn get_tun_state(
    paths: &ProfilePaths,
    manager: &MihomoProcessManager,
    notice: &TunNoticeState,
) -> AppResult<TunState> {
    build_state(paths, manager, notice)
}

/// 等待提权核心的 TUN 就绪：核心存活 + 无 TUN 错误日志 + 适配器与默认路由出现。
fn wait_tun_ready(manager: &MihomoProcessManager, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    let mut last_snapshot_error: Option<String> = None;
    loop {
        let status = manager.status();
        if !status.running {
            return Err(match status.last_exit {
                Some(exit) => format!("提权核心已退出：{}", exit.message),
                None => "提权核心已退出".to_string(),
            });
        }
        let logs = manager.logs(40);
        if let Some(error) = detect_tun_startup_error(&logs.entries) {
            return Err(error);
        }
        let snap = system_tun::snapshot(validate::TUN_DEVICE);
        if snap.adapter_present
            && snap.adapter_matches_device
            && snap.adapter_up
            && snap.route_active
        {
            return Ok(());
        }
        if let Some(err) = snap.error {
            last_snapshot_error = Some(err);
        }
        if Instant::now() >= deadline {
            let suffix = last_snapshot_error
                .map(|err| format!("；探测错误：{err}"))
                .unwrap_or_default();
            return Err(format!(
                "等待 TUN 适配器与默认路由就绪超时（{} 秒）{suffix}",
                timeout.as_secs()
            ));
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// 失败回滚：恢复旧覆写与旧运行配置；原本在运行的核心尽力恢复，并返回可读说明。
fn rollback_after_failed_start(
    paths: &ProfilePaths,
    manager: &MihomoProcessManager,
    ports: &MihomoPorts,
    old_override: Option<&str>,
    old_runtime: Option<&str>,
    was_running: bool,
) -> String {
    let working_dir = paths.working_dir();
    let mut notes: Vec<String> = Vec::new();
    if let Err(err) = write_override_text(paths, old_override) {
        notes.push(format!("恢复覆写配置失败：{err}"));
    }
    if let Err(err) = restore_runtime_config(&working_dir, old_runtime) {
        notes.push(err);
    }
    if was_running {
        let old_has_tun = old_runtime
            .map(core_config::yaml_tun_enabled)
            .unwrap_or(false);
        let started = if old_has_tun {
            manager
                .start_elevated(working_dir.clone(), ports)
                .map(|_| ())
        } else {
            start_direct_with_retry(manager, &working_dir, ports)
        };
        match started {
            Ok(_) => notes.push("已恢复原运行配置并重新启动核心".to_string()),
            Err(err) => notes.push(format!(
                "已恢复原运行配置，但重新启动核心失败（{}）；请在仪表盘手动启动核心",
                err_text(err)
            )),
        }
    } else {
        notes.push("已恢复原运行配置，核心保持未运行状态".to_string());
    }
    notes.join("；")
}

/// 重启普通核心（短时间内重试，避免刚停止的监听端口尚未完全释放）。
fn start_direct_with_retry(
    manager: &MihomoProcessManager,
    working_dir: &Path,
    ports: &MihomoPorts,
) -> AppResult<()> {
    let mut last_err = None;
    for attempt in 0..3 {
        match manager.start(working_dir.to_path_buf(), ports) {
            Ok(_) => return Ok(()),
            Err(err) => {
                last_err = Some(err);
                if attempt < 2 {
                    thread::sleep(Duration::from_millis(250));
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| AppError::Internal("重启 Mihomo 核心失败".to_string())))
}

/// 启用 TUN 模式：校验 → 写配置（真实 `mihomo -t`）→ 停止旧核心 → 明确授权提权启动 →
/// 校验适配器 / 默认路由就绪；任一步失败回滚并恢复旧核心。
pub fn enable_tun(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    notice: &TunNoticeState,
) -> AppResult<TunState> {
    if !cfg!(windows) {
        return Err(tun_err("当前平台不支持 TUN 模式（仅支持 Windows x64）"));
    }
    let _guard = profile_service::override_lock();
    let working_dir = paths.working_dir();
    let ports = MihomoPorts::default();

    let core_info = binary::inspect_core();
    if !core_info.available {
        return Err(tun_err(format!(
            "Mihomo 核心未就绪，无法启用 TUN：{}",
            core_info
                .message
                .unwrap_or_else(|| "未知原因".to_string())
        )));
    }

    let old_override = read_override_raw(paths)?;
    let old_runtime = profile_service::read_current_config(&working_dir).map_err(map_profile_err)?;
    let core_status = manager.status();
    let already_configured = validate::has_enabled_tun(old_override.as_deref());
    let elevated_backend = manager.is_elevated_backend();

    let snap_before = system_tun::snapshot(validate::TUN_DEVICE);
    if already_configured
        && core_status.running
        && elevated_backend
        && snap_before.adapter_present
        && snap_before.adapter_matches_device
        && snap_before.adapter_up
        && snap_before.route_active
    {
        notice.clear();
        return build_state(paths, manager, notice);
    }

    if snap_before.adapter_present && !elevated_backend {
        return Err(tun_err(
            "检测到残留或冲突的 TUN 适配器（LanBridge）：请先关闭其他代理软件的 TUN 模式，或重启系统后再启用 TUN 模式",
        ));
    }

    // 配置物化与真实校验（在停止现有核心之前完成，校验失败不影响运行中的核心）
    let source = load_active_source(paths, db)?;
    let secret = profile_service::current_or_new_secret(&working_dir);
    let new_override = validate::render_override(old_override.as_deref(), true)?;
    let candidate =
        crate::chain::service::compose_candidate_with_chains(
            db,
            source.as_deref(),
            new_override.as_deref(),
            &secret,
        )
            .map_err(map_profile_err)?;
    let existing_config = old_runtime.clone();
    let candidate_path = if existing_config.as_deref() != Some(candidate.as_str()) {
        Some(
            profile_service::prepare_validated_candidate(&working_dir, &candidate)
                .map_err(map_profile_err)?,
        )
    } else {
        None
    };

    let was_running = core_status.running;
    if was_running {
        let _ = manager.stop();
    }

    let override_changed = old_override != new_override;
    if override_changed {
        if let Err(err) = write_override_text(paths, new_override.as_deref()) {
            if let Some(path) = &candidate_path {
                let _ = fs::remove_file(path);
            }
            let rollback = rollback_after_failed_start(
                paths,
                manager,
                &ports,
                old_override.as_deref(),
                old_runtime.as_deref(),
                was_running,
            );
            return Err(tun_err(format!(
                "写入 TUN 覆写配置失败：{err}；{rollback}"
            )));
        }
    }
    if let Some(path) = candidate_path.as_deref() {
        if let Err(err) = profile_service::install_validated_candidate(
            &working_dir,
            path,
            &candidate,
            existing_config.as_deref(),
        ) {
            if override_changed {
                let _ = write_override_text(paths, old_override.as_deref());
            }
            let _ = fs::remove_file(path);
            let rollback = rollback_after_failed_start(
                paths,
                manager,
                &ports,
                old_override.as_deref(),
                old_runtime.as_deref(),
                was_running,
            );
            return Err(tun_err(format!(
                "安装 TUN 运行配置失败：{}；{rollback}",
                map_profile_err(err)
            )));
        }
    }

    if let Err(err) = manager.start_elevated(working_dir.clone(), &ports) {
        let detail = err_text(err);
        let rollback = rollback_after_failed_start(
            paths,
            manager,
            &ports,
            old_override.as_deref(),
            old_runtime.as_deref(),
            was_running,
        );
        return Err(tun_err(format!("{detail}；{rollback}")));
    }

    if let Err(reason) = wait_tun_ready(manager, TUN_READY_TIMEOUT) {
        let _ = manager.stop();
        let rollback = rollback_after_failed_start(
            paths,
            manager,
            &ports,
            old_override.as_deref(),
            old_runtime.as_deref(),
            was_running,
        );
        return Err(tun_err(format!(
            "TUN 启动失败：{reason}；{rollback}。{REPAIR_HINT}"
        )));
    }

    notice.clear();
    build_state(paths, manager, notice)
}

/// 关闭 TUN 模式：移除配置（真实 `mihomo -t`）→ 停止提权核心 → 若原本在运行则重启普通核心 →
/// 确认适配器与默认路由释放。
pub fn disable_tun(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    notice: &TunNoticeState,
) -> AppResult<TunState> {
    if !cfg!(windows) {
        return Err(tun_err("当前平台不支持 TUN 模式（仅支持 Windows x64）"));
    }
    let _guard = profile_service::override_lock();
    let working_dir = paths.working_dir();
    let ports = MihomoPorts::default();

    let old_override = read_override_raw(paths)?;
    let old_runtime = profile_service::read_current_config(&working_dir).map_err(map_profile_err)?;
    let has_tun_key = validate::has_tun_key(old_override.as_deref());
    let core_status = manager.status();
    let was_running = core_status.running;
    let was_elevated = manager.is_elevated_backend();

    if !has_tun_key && !was_elevated {
        notice.clear();
        return build_state(paths, manager, notice);
    }

    let source = load_active_source(paths, db)?;
    let secret = profile_service::current_or_new_secret(&working_dir);
    let new_override = validate::render_override(old_override.as_deref(), false)?;
    let candidate =
        crate::chain::service::compose_candidate_with_chains(
            db,
            source.as_deref(),
            new_override.as_deref(),
            &secret,
        )
            .map_err(map_profile_err)?;
    let existing_config = old_runtime.clone();
    let candidate_path = if existing_config.as_deref() != Some(candidate.as_str()) {
        Some(
            profile_service::prepare_validated_candidate(&working_dir, &candidate)
                .map_err(map_profile_err)?,
        )
    } else {
        None
    };

    if was_running {
        let _ = manager.stop();
    }

    let override_changed = old_override != new_override;
    if override_changed {
        if let Err(err) = write_override_text(paths, new_override.as_deref()) {
            if let Some(path) = &candidate_path {
                let _ = fs::remove_file(path);
            }
            let rollback = rollback_after_failed_start(
                paths,
                manager,
                &ports,
                old_override.as_deref(),
                old_runtime.as_deref(),
                was_running,
            );
            return Err(tun_err(format!(
                "移除 TUN 覆写配置失败：{err}；{rollback}"
            )));
        }
    }
    if let Some(path) = candidate_path.as_deref() {
        if let Err(err) = profile_service::install_validated_candidate(
            &working_dir,
            path,
            &candidate,
            existing_config.as_deref(),
        ) {
            if override_changed {
                let _ = write_override_text(paths, old_override.as_deref());
            }
            let _ = fs::remove_file(path);
            let rollback = rollback_after_failed_start(
                paths,
                manager,
                &ports,
                old_override.as_deref(),
                old_runtime.as_deref(),
                was_running,
            );
            return Err(tun_err(format!(
                "恢复普通运行配置失败：{}；{rollback}",
                map_profile_err(err)
            )));
        }
    }

    let mut warning: Option<String> = None;
    if was_running {
        if let Err(err) = start_direct_with_retry(manager, &working_dir, &ports) {
            warning = Some(format!(
                "TUN 已关闭，但普通核心重启失败（{}）；请在仪表盘手动启动核心",
                err_text(err)
            ));
        }
    }

    if was_elevated || validate::has_enabled_tun(old_override.as_deref()) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snap = system_tun::snapshot(validate::TUN_DEVICE);
            if !snap.adapter_present && !snap.route_active {
                break;
            }
            if Instant::now() >= deadline {
                warning = Some(match warning {
                    Some(prev) => format!(
                        "{prev}；仍检测到残留 TUN 适配器或默认路由，请稍后刷新或重启系统"
                    ),
                    None => "TUN 已关闭，但仍检测到残留的 TUN 适配器或默认路由：请稍后刷新，如网络异常请重启系统".to_string(),
                });
                break;
            }
            thread::sleep(Duration::from_millis(200));
        }
    }

    notice.clear();
    let mut state = build_state(paths, manager, notice)?;
    if let Some(warning) = warning {
        state.message = Some(match state.message.take() {
            Some(existing) => format!("{existing}；{warning}"),
            None => warning,
        });
    }
    Ok(state)
}

/// 停止核心前调用：若运行配置启用了 TUN，则移除 `tun` 段并应用无 TUN 的运行配置，
/// 避免停止核心后再次启动时意外重新请求提权。
pub fn clear_tun_config_on_core_stop(paths: &ProfilePaths, db: &Database) -> AppResult<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    let _guard = profile_service::override_lock();
    let old_override = read_override_raw(paths)?;
    if !validate::has_tun_key(old_override.as_deref()) {
        return Ok(());
    }
    let working_dir = paths.working_dir();
    let source = load_active_source(paths, db)?;
    let secret = profile_service::current_or_new_secret(&working_dir);
    let new_override = validate::render_override(old_override.as_deref(), false)?;
    let candidate =
        crate::chain::service::compose_candidate_with_chains(
            db,
            source.as_deref(),
            new_override.as_deref(),
            &secret,
        )
            .map_err(map_profile_err)?;
    let existing_config = profile_service::read_current_config(&working_dir).map_err(map_profile_err)?;
    let candidate_path = if existing_config.as_deref() != Some(candidate.as_str()) {
        Some(
            profile_service::prepare_validated_candidate(&working_dir, &candidate)
                .map_err(map_profile_err)?,
        )
    } else {
        None
    };

    let override_changed = old_override != new_override;
    if override_changed {
        if let Err(err) = write_override_text(paths, new_override.as_deref()) {
            if let Some(path) = &candidate_path {
                let _ = fs::remove_file(path);
            }
            return Err(tun_err(format!("移除 TUN 覆写配置失败：{err}")));
        }
    }
    if let Some(path) = candidate_path.as_deref() {
        if let Err(err) = profile_service::install_validated_candidate(
            &working_dir,
            path,
            &candidate,
            existing_config.as_deref(),
        ) {
            if override_changed {
                let _ = write_override_text(paths, old_override.as_deref());
            }
            let _ = fs::remove_file(path);
            return Err(map_profile_err(err));
        }
    }
    Ok(())
}

/// 启动时恢复：清理上次异常退出遗留的 `override.yaml` `tun` 段并返回恢复提示。
///
/// 不删除其它覆写键（规则 / DNS 等）；随后由 `reconcile_startup_config` 重新合成运行配置。
pub fn recover_on_startup(paths: &ProfilePaths) -> Option<String> {
    let raw = profiles::read_optional_text(&paths.override_path())
        .ok()
        .flatten()
        .filter(|text| !text.trim().is_empty())?;
    if !validate::has_tun_key(Some(&raw)) {
        return None;
    }
    let enabled = validate::has_enabled_tun(Some(&raw));
    let new_override = match validate::render_override(Some(&raw), false) {
        Ok(value) => value,
        Err(err) => {
            return Some(format!(
                "检测到上次遗留的 TUN 配置，但覆写文件无法解析，未能自动清理：{err}"
            ))
        }
    };
    if let Err(err) = write_override_text(paths, new_override.as_deref()) {
        return Some(format!(
            "检测到上次遗留的 TUN 配置，但自动清理失败：{err}；请检查 {}/custom/override.yaml",
            paths.data_dir().display()
        ));
    }
    if enabled {
        Some(
            "检测到上次 TUN 模式未正常关闭（应用异常退出），已自动移除遗留 TUN 配置并恢复普通运行模式；网络适配器与默认路由随提权核心退出自动恢复。"
                .to_string(),
        )
    } else {
        None
    }
}

/// 应用正常退出时调用：仅清理遗留 `tun` 段（不触发真实校验，不改动其它覆写键）。
pub fn clear_tun_on_exit(paths: &ProfilePaths) -> AppResult<()> {
    let raw = read_override_raw(paths)?;
    if !validate::has_tun_key(raw.as_deref()) {
        return Ok(());
    }
    let new_override = validate::render_override(raw.as_deref(), false)?;
    write_override_text(paths, new_override.as_deref())
        .map_err(|err| tun_err(format!("退出时清理 TUN 配置失败：{err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::unique_temp_dir;
    use crate::models::mihomo::MihomoLogStream;

    fn log_entry(message: &str) -> MihomoLogEntry {
        MihomoLogEntry {
            seq: 1,
            timestamp_ms: 1,
            stream: MihomoLogStream::Stderr,
            message: message.to_string(),
        }
    }

    #[test]
    fn detects_access_denied_tun_error() {
        let entries = vec![
            log_entry(r#"level=info msg="Mixed(http+socks) proxy listening at: 127.0.0.1:7893""#),
            log_entry(r#"level=error msg="Start TUN listening error: configure tun interface: Access is denied.""#),
        ];
        let error = detect_tun_startup_error(&entries).expect("应识别 TUN 错误");
        assert!(error.contains("Access is denied"));
        assert!(error.contains("UAC"));
        assert!(error.contains("其他代理软件"));
    }

    #[test]
    fn detects_adapter_conflict_and_generic_tun_errors() {
        let conflict = vec![log_entry(
            r#"level=error msg="Start TUN listening error: configure tun interface: Cannot create a file when that file already exists.""#,
        )];
        let error = detect_tun_startup_error(&conflict).unwrap();
        assert!(error.contains("LanBridge"));
        assert!(error.contains("重启系统"));

        let generic = vec![log_entry(
            r#"level=error msg="Start TUN listening error: configure tun interface: some other failure""#,
        )];
        let error = detect_tun_startup_error(&generic).unwrap();
        assert!(error.contains("核心报告 TUN 启动错误"));
        assert!(detect_tun_startup_error(&[log_entry("normal log line")]).is_none());
        assert!(detect_tun_startup_error(&[]).is_none());
    }

    #[test]
    fn startup_recovery_removes_stale_tun_and_sets_notice() {
        let dir = unique_temp_dir("tun-recover");
        let paths = ProfilePaths::new(&dir);
        let override_path = paths.override_path();
        fs::create_dir_all(override_path.parent().unwrap()).unwrap();
        fs::write(
            &override_path,
            "rules:\n  - MATCH,DIRECT\n",
        )
        .unwrap();
        assert!(recover_on_startup(&paths).is_none(), "无 TUN 时不应产生恢复操作");

        // 仅含 TUN 段：清理后覆写文件被删除
        fs::write(&override_path, "tun:\n  enable: true\n  device: LanBridge\n").unwrap();
        let notice = recover_on_startup(&paths).expect("应返回恢复提示");
        assert!(notice.contains("异常退出"));
        assert!(notice.contains("tun") || notice.contains("TUN"));
        assert!(!override_path.exists(), "仅剩 tun 段时覆写文件应被删除");

        // 含其它键：仅移除 tun，保留规则 / DNS
        fs::write(
            &override_path,
            "rules:\n  - MATCH,DIRECT\ndns:\n  enable: true\ntun:\n  enable: true\n  stack: gvisor\n",
        )
        .unwrap();
        let notice2 = recover_on_startup(&paths).expect("应再次返回恢复提示");
        assert!(notice2.contains("异常退出"));
        let remaining = fs::read_to_string(&override_path).unwrap();
        assert!(remaining.contains("rules:"));
        assert!(remaining.contains("dns:"));
        assert!(!remaining.contains("tun:"));
        assert!(!validate::has_tun_key(Some(&remaining)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_tun_on_exit_is_silent_and_preserves_other_keys() {
        let dir = unique_temp_dir("tun-exit");
        let paths = ProfilePaths::new(&dir);
        let override_path = paths.override_path();
        fs::create_dir_all(override_path.parent().unwrap()).unwrap();
        fs::write(
            &override_path,
            "rules:\n  - MATCH,DIRECT\ntun:\n  enable: true\n",
        )
        .unwrap();
        clear_tun_on_exit(&paths).expect("清理失败");
        let remaining = fs::read_to_string(&override_path).unwrap();
        assert!(remaining.contains("rules:"));
        assert!(!remaining.contains("tun:"));
        // 无 tun 时幂等
        clear_tun_on_exit(&paths).expect("幂等清理失败");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_reports_platform_and_notice_without_touching_system() {
        let dir = unique_temp_dir("tun-state");
        let paths = ProfilePaths::new(&dir);
        let manager = MihomoProcessManager::new();
        let notice = TunNoticeState::new();
        notice.set("测试恢复提示".to_string());
        let state = build_state(&paths, &manager, &notice).expect("构造状态失败");
        assert_eq!(state.platform_supported, cfg!(windows));
        assert!(!state.configured);
        assert!(!state.active);
        assert!(!state.core_running);
        assert!(!state.core_elevated);
        assert_eq!(state.device_name, "LanBridge");
        assert_eq!(state.stack, "system");
        assert_eq!(state.dns_hijack, vec!["any:53", "tcp://any:53"]);
        assert_eq!(state.recovery_notice.as_deref(), Some("测试恢复提示"));
        assert!(state.wintun.message.contains("Wintun"));
        notice.clear();
        let cleared = build_state(&paths, &manager, &notice).unwrap();
        assert!(cleared.recovery_notice.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tun_section_passes_real_mihomo_config_test() {
        let dir = unique_temp_dir("tun-real-validate");
        let paths = ProfilePaths::new(&dir);
        let working_dir = paths.working_dir();
        fs::create_dir_all(&working_dir).unwrap();
        fs::create_dir_all(paths.override_path().parent().unwrap()).unwrap();
        let override_text = validate::render_override(None, true).unwrap().unwrap();
        fs::write(paths.override_path(), &override_text).unwrap();
        let secret = profile_service::current_or_new_secret(&working_dir);
        let candidate = profile_service::compose_candidate(None, Some(&override_text), &secret)
            .expect("合成 TUN 配置失败");
        assert!(candidate.contains("device: LanBridge"));
        assert!(candidate.contains("auto-route: true"));
        assert!(candidate.contains("dns-hijack:"));
        let candidate_path = profile_service::prepare_validated_candidate(&working_dir, &candidate)
            .expect("带固定 TUN 段的配置应通过真实 mihomo -t");
        assert!(candidate_path.is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
