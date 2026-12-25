//! 系统托盘（P3-006）：托盘图标、原生菜单、状态同步与显式退出。
//!
//! - 左键单击托盘图标显示 / 恢复主窗口；右键弹出原生菜单；
//! - 菜单动作复用既有命令实现（核心启停、系统代理启停、显示主窗口、退出），不绕过业务不变量；
//! - 后台约 1.5 s 同步一次核心与系统代理状态，仅在快照变化时更新 tooltip 与菜单项；
//! - 「退出 LanBridge」先置显式退出标志再 `app.exit(0)`，由 `RunEvent::Exit` 执行既有清理，
//!   避免被「关闭到托盘」再次拦截；
//! - 菜单动态项无法隐藏（muda 未提供 set_visible），`tray.error` 恒显示为禁用的
//!   「最近托盘操作：正常」/「上次操作失败：…」状态项。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::core::time::now_ms;
use crate::models::system::SystemProxyStatus;
use crate::models::tray::TraySnapshot;

pub const TRAY_ID: &str = "main";
pub const MENU_SHOW: &str = "tray.show";
pub const MENU_CORE_STATUS: &str = "tray.core.status";
pub const MENU_CORE_TOGGLE: &str = "tray.core.toggle";
pub const MENU_PROXY_STATUS: &str = "tray.proxy.status";
pub const MENU_PROXY_TOGGLE: &str = "tray.proxy.toggle";
pub const MENU_ERROR: &str = "tray.error";
pub const MENU_EXIT: &str = "tray.exit";

/// 状态同步周期（毫秒）。
const SYNC_INTERVAL_MS: u64 = 1500;
/// tooltip 最大字符数（Windows 托盘提示上限 128 字符，留余量）。
const TOOLTIP_MAX_CHARS: usize = 120;
/// 菜单错误项最大字符数（过长截断，完整错误见 `get_tray_state`）。
const MENU_ERROR_MAX_CHARS: usize = 48;
/// 托盘图标（32x32 PNG，编译期嵌入）。
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../icons/32x32.png");

struct TrayHandles {
    tray: TrayIcon<Wry>,
    core_status: MenuItem<Wry>,
    core_toggle: MenuItem<Wry>,
    proxy_status: MenuItem<Wry>,
    proxy_toggle: MenuItem<Wry>,
    error_item: MenuItem<Wry>,
}

/// 托盘运行时状态（Tauri managed state）。
#[derive(Default)]
pub struct TrayState {
    available: AtomicBool,
    explicit_exit: AtomicBool,
    action_in_flight: AtomicBool,
    last_error: Mutex<Option<String>>,
    handles: Mutex<Option<TrayHandles>>,
}

impl TrayState {
    /// 托盘图标是否创建就绪。
    pub fn is_available(&self) -> bool {
        self.available.load(Ordering::SeqCst)
    }

    /// 是否已请求显式退出（托盘「退出 LanBridge」已触发）。
    pub fn is_explicit_exit(&self) -> bool {
        self.explicit_exit.load(Ordering::SeqCst)
    }

    /// 标记显式退出，`on_window_event` 对后续关闭请求一律放行。
    pub fn mark_explicit_exit(&self) {
        self.explicit_exit.store(true, Ordering::SeqCst);
    }

    /// 最近一次托盘操作失败的可读错误（成功后清除）。
    pub fn last_error(&self) -> Option<String> {
        self.last_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_last_error(&self, message: String) {
        *self
            .last_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(message);
    }

    fn clear_last_error(&self) {
        *self
            .last_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    fn enter_action(&self) -> bool {
        self.action_in_flight
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    fn leave_action(&self) {
        self.action_in_flight.store(false, Ordering::SeqCst);
    }
}

/// 托盘菜单中可触发的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    ToggleCore,
    ToggleProxy,
    Exit,
}

/// 将菜单项 id 映射为可执行动作（只读状态项 / 错误项 / 未知 id 返回 `None`）。
pub fn parse_menu_action(id: &str) -> Option<TrayAction> {
    match id {
        MENU_SHOW => Some(TrayAction::ShowWindow),
        MENU_CORE_TOGGLE => Some(TrayAction::ToggleCore),
        MENU_PROXY_TOGGLE => Some(TrayAction::ToggleProxy),
        MENU_EXIT => Some(TrayAction::Exit),
        _ => None,
    }
}

/// 按字符截断文本；超长时以省略号结尾且总长度不超过 `max_chars`。
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = text.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_none() {
        return taken;
    }
    let mut out: String = taken.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// 将多行错误压成单行，便于菜单项 / tooltip 展示。
fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 菜单错误状态项文案：无错误时显示「最近托盘操作：正常」，有错误时截断显示。
pub fn menu_error_label(last_error: Option<&str>) -> String {
    match last_error {
        Some(err) => format!(
            "上次操作失败：{}",
            truncate_chars(&single_line(err), MENU_ERROR_MAX_CHARS)
        ),
        None => "最近托盘操作：正常".to_string(),
    }
}

/// 由核心 / 系统代理真实状态生成托盘快照（纯函数，不触碰 Tauri）。
pub fn build_snapshot(
    status: &SystemProxyStatus,
    last_error: Option<&str>,
    available: bool,
    updated_at_ms: u64,
) -> TraySnapshot {
    let (core_status_label, core_action_label) = match (status.core_running, status.core_ready) {
        (true, true) => ("核心：运行中（就绪）", "停止核心"),
        (true, false) => ("核心：运行中（启动中）", "停止核心"),
        (false, _) => ("核心：已停止", "启动核心"),
    };
    let core_action_enabled = available;

    let (proxy_status_label, proxy_action_label, proxy_action_enabled) =
        if !status.platform_supported {
            ("系统代理：当前平台不支持", "系统代理不可用", false)
        } else if status.conflict {
            (
                "系统代理：存在冲突",
                "系统代理冲突，请到设置页处理",
                false,
            )
        } else if status.applied_active {
            (
                "系统代理：已接管",
                "关闭系统代理",
                status.can_disable && available,
            )
        } else if status.managed_by_app {
            (
                "系统代理：未接管",
                "关闭系统代理",
                status.can_disable && available,
            )
        } else {
            (
                "系统代理：未接管",
                "启用系统代理",
                status.can_enable && available,
            )
        };

    let tooltip = if available {
        truncate_chars(
            &format!("LanBridge · {core_status_label} · {proxy_status_label}"),
            TOOLTIP_MAX_CHARS,
        )
    } else {
        "LanBridge（系统托盘不可用）".to_string()
    };

    TraySnapshot {
        available,
        tooltip,
        core_status_label: core_status_label.to_string(),
        core_action_label: core_action_label.to_string(),
        core_action_enabled,
        proxy_status_label: proxy_status_label.to_string(),
        proxy_action_label: proxy_action_label.to_string(),
        proxy_action_enabled,
        last_error: last_error.map(single_line),
        updated_at_ms,
    }
}

/// 创建托盘图标与原生菜单；失败返回可读错误（调用方记录日志，不阻断启动）。
pub fn init(app: &AppHandle) -> Result<(), String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        return Err("当前平台暂不支持系统托盘".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        init_windows(app).map_err(|err| format!("创建系统托盘失败：{err}"))
    }
}

#[cfg(target_os = "windows")]
fn init_windows(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, MENU_SHOW, "显示主窗口", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let core_status =
        MenuItem::with_id(app, MENU_CORE_STATUS, "核心：读取中…", false, None::<&str>)?;
    let core_toggle =
        MenuItem::with_id(app, MENU_CORE_TOGGLE, "启动核心", true, None::<&str>)?;
    let proxy_status =
        MenuItem::with_id(app, MENU_PROXY_STATUS, "系统代理：读取中…", false, None::<&str>)?;
    let proxy_toggle =
        MenuItem::with_id(app, MENU_PROXY_TOGGLE, "启用系统代理", false, None::<&str>)?;
    let error_item =
        MenuItem::with_id(app, MENU_ERROR, menu_error_label(None), false, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let exit = MenuItem::with_id(app, MENU_EXIT, "退出 LanBridge", true, None::<&str>)?;

    let menu = MenuBuilder::new(app)
        .item(&show)
        .item(&sep1)
        .item(&core_status)
        .item(&core_toggle)
        .item(&proxy_status)
        .item(&proxy_toggle)
        .item(&error_item)
        .item(&sep2)
        .item(&exit)
        .build()?;

    let icon = Image::from_bytes(TRAY_ICON_PNG)?;
    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("LanBridge")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .show_menu_on_right_click(true)
        .on_menu_event(|app, event| {
            let id: &str = event.id().as_ref();
            handle_menu_event(app, id);
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    let state = app.state::<TrayState>();
    *state
        .handles
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(TrayHandles {
        tray,
        core_status,
        core_toggle,
        proxy_status,
        proxy_toggle,
        error_item,
    });
    state.available.store(true, Ordering::SeqCst);
    Ok(())
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    let Some(action) = parse_menu_action(id) else {
        return;
    };
    match action {
        TrayAction::ShowWindow => show_main_window(app),
        TrayAction::Exit => request_exit(app),
        TrayAction::ToggleCore | TrayAction::ToggleProxy => run_tray_action(app, action),
    }
}

/// 显示并恢复主窗口（隐藏 / 最小化状态均可），置于前台。
pub fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        eprintln!("[lanbridge] 托盘显示主窗口失败：未找到 main 窗口");
        return;
    };
    if let Err(err) = window.show() {
        eprintln!("[lanbridge] 托盘显示主窗口（show）失败：{err}");
    }
    if let Err(err) = window.unminimize() {
        eprintln!("[lanbridge] 托盘恢复主窗口（unminimize）失败：{err}");
    }
    if let Err(err) = window.set_focus() {
        eprintln!("[lanbridge] 托盘聚焦主窗口失败：{err}");
    }
}

/// 显式退出：置标志后请求退出，关闭拦截会放行，沿用 `RunEvent::Exit` 清理。
fn request_exit(app: &AppHandle) {
    let state = app.state::<TrayState>();
    if state.is_explicit_exit() {
        return;
    }
    state.mark_explicit_exit();
    app.exit(0);
}

fn run_tray_action(app: &AppHandle, action: TrayAction) {
    let state = app.state::<TrayState>();
    if state.is_explicit_exit() || !state.is_available() {
        return;
    }
    if !state.enter_action() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let outcome = execute_action(&app, action).await;
        {
            let state = app.state::<TrayState>();
            match outcome {
                Ok(()) => state.clear_last_error(),
                Err(message) => state.set_last_error(message),
            }
        }
        refresh_and_apply(&app).await;
        app.state::<TrayState>().leave_action();
    });
}

async fn execute_action(app: &AppHandle, action: TrayAction) -> Result<(), String> {
    match action {
        TrayAction::ToggleCore => {
            let status = crate::commands::system::get_system_proxy_status(app.clone()).await;
            if status.core_running {
                crate::commands::mihomo::stop_mihomo(app.clone())
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            } else {
                crate::commands::mihomo::start_mihomo(app.clone())
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
        }
        TrayAction::ToggleProxy => {
            let status = crate::commands::system::get_system_proxy_status(app.clone()).await;
            if status.can_disable {
                crate::commands::system::disable_system_proxy(app.clone())
                    .await
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            } else if status.can_enable {
                crate::commands::system::enable_system_proxy(app.clone())
                    .await
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            } else if status.conflict {
                Err("系统代理存在冲突，请到设置页确认后处理".to_string())
            } else if !status.platform_supported {
                Err("当前平台不支持系统代理管理".to_string())
            } else {
                Err("系统代理当前不可操作：请先启动核心并等待就绪".to_string())
            }
        }
        TrayAction::ShowWindow | TrayAction::Exit => Ok(()),
    }
}

/// 实时计算托盘快照（读取核心与系统代理真实状态 + 最近错误 + 托盘可用性）。
pub async fn read_snapshot(app: &AppHandle) -> TraySnapshot {
    let status = crate::commands::system::get_system_proxy_status(app.clone()).await;
    let state = app.state::<TrayState>();
    let available = state.is_available();
    let last_error = state.last_error();
    build_snapshot(&status, last_error.as_deref(), available, now_ms())
}

async fn refresh_and_apply(app: &AppHandle) {
    let snapshot = read_snapshot(app).await;
    let app_ui = app.clone();
    let _ = app.run_on_main_thread(move || apply_snapshot(&app_ui, &snapshot));
}

/// 在主线程中把快照应用到托盘 tooltip 与菜单项。
fn apply_snapshot(app: &AppHandle, snapshot: &TraySnapshot) {
    let state = app.state::<TrayState>();
    let handles = {
        let guard = state
            .handles
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.as_ref().map(|handles| {
            (
                handles.tray.clone(),
                handles.core_status.clone(),
                handles.core_toggle.clone(),
                handles.proxy_status.clone(),
                handles.proxy_toggle.clone(),
                handles.error_item.clone(),
            )
        })
    };
    let Some((tray, core_status, core_toggle, proxy_status, proxy_toggle, error_item)) = handles
    else {
        return;
    };

    if let Err(err) = tray.set_tooltip(Some(snapshot.tooltip.as_str())) {
        eprintln!("[lanbridge] 更新托盘提示失败：{err}");
    }
    if let Err(err) = core_status.set_text(&snapshot.core_status_label) {
        eprintln!("[lanbridge] 更新托盘核心状态项失败：{err}");
    }
    if let Err(err) = core_toggle.set_text(&snapshot.core_action_label) {
        eprintln!("[lanbridge] 更新托盘核心操作项失败：{err}");
    }
    if let Err(err) = core_toggle.set_enabled(snapshot.core_action_enabled) {
        eprintln!("[lanbridge] 更新托盘核心操作项可用性失败：{err}");
    }
    if let Err(err) = proxy_status.set_text(&snapshot.proxy_status_label) {
        eprintln!("[lanbridge] 更新托盘系统代理状态项失败：{err}");
    }
    if let Err(err) = proxy_toggle.set_text(&snapshot.proxy_action_label) {
        eprintln!("[lanbridge] 更新托盘系统代理操作项失败：{err}");
    }
    if let Err(err) = proxy_toggle.set_enabled(snapshot.proxy_action_enabled) {
        eprintln!("[lanbridge] 更新托盘系统代理操作项可用性失败：{err}");
    }
    if let Err(err) = error_item.set_text(menu_error_label(snapshot.last_error.as_deref())) {
        eprintln!("[lanbridge] 更新托盘错误状态项失败：{err}");
    }
}

/// 后台状态同步循环：仅在快照内容变化时在主线程更新托盘。
pub fn spawn_sync_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(SYNC_INTERVAL_MS));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_content: Option<TraySnapshot> = None;
        loop {
            interval.tick().await;
            {
                let state = app.state::<TrayState>();
                if !state.is_available() || state.is_explicit_exit() {
                    break;
                }
            }
            let snapshot = read_snapshot(&app).await;
            let mut content = snapshot.clone();
            content.updated_at_ms = 0;
            if last_content.as_ref() == Some(&content) {
                continue;
            }
            last_content = Some(content);
            let app_ui = app.clone();
            let snapshot_ui = snapshot.clone();
            if let Err(err) = app.run_on_main_thread(move || apply_snapshot(&app_ui, &snapshot_ui))
            {
                eprintln!("[lanbridge] 调度托盘状态更新失败：{err}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_status() -> SystemProxyStatus {
        SystemProxyStatus {
            platform_supported: true,
            managed_by_app: false,
            enabled: false,
            applied_active: false,
            current_proxy_server: None,
            applied_address: None,
            applied_at_ms: None,
            snapshot_at_ms: None,
            conflict: false,
            has_auto_config_url: false,
            disabled_auto_config: false,
            core_ready: false,
            core_running: false,
            can_enable: false,
            can_disable: false,
            message: None,
        }
    }

    #[test]
    fn parse_menu_action_maps_only_actionable_items() {
        assert_eq!(parse_menu_action(MENU_SHOW), Some(TrayAction::ShowWindow));
        assert_eq!(parse_menu_action(MENU_CORE_TOGGLE), Some(TrayAction::ToggleCore));
        assert_eq!(parse_menu_action(MENU_PROXY_TOGGLE), Some(TrayAction::ToggleProxy));
        assert_eq!(parse_menu_action(MENU_EXIT), Some(TrayAction::Exit));
        assert_eq!(parse_menu_action(MENU_CORE_STATUS), None);
        assert_eq!(parse_menu_action(MENU_PROXY_STATUS), None);
        assert_eq!(parse_menu_action(MENU_ERROR), None);
        assert_eq!(parse_menu_action("unknown"), None);
    }

    #[test]
    fn truncate_chars_respects_limit_and_unicode() {
        assert_eq!(truncate_chars("abcdef", 6), "abcdef");
        assert_eq!(truncate_chars("abcdef", 4), "abc…");
        assert_eq!(truncate_chars("核心：运行中", 4), "核心：…");
        assert_eq!(truncate_chars("核心：运行中", 6), "核心：运行中");
        assert_eq!(truncate_chars("", 4), "");
        assert_eq!(truncate_chars("abc", 0), "");
        assert!(truncate_chars("abcdefghij", 1).chars().count() <= 1);
    }

    #[test]
    fn menu_error_label_formats_single_line_and_truncates() {
        assert_eq!(menu_error_label(None), "最近托盘操作：正常");
        let err = format!("系统错误：第一行\n第二行 {}", "x".repeat(80));
        let label = menu_error_label(Some(&err));
        assert!(label.starts_with("上次操作失败：系统错误：第一行 第二行 "));
        assert!(!label.contains('\n'));
        // 前缀 7 个字符 + 截断后的 48 个字符
        assert_eq!(label.chars().count(), "上次操作失败：".chars().count() + MENU_ERROR_MAX_CHARS);
        assert!(label.ends_with('…'));
    }

    #[test]
    fn build_snapshot_reports_stopped_core_and_idle_proxy() {
        let status = base_status();
        let snapshot = build_snapshot(&status, None, true, 123);
        assert!(snapshot.available);
        assert_eq!(snapshot.core_status_label, "核心：已停止");
        assert_eq!(snapshot.core_action_label, "启动核心");
        assert!(snapshot.core_action_enabled);
        assert_eq!(snapshot.proxy_status_label, "系统代理：未接管");
        assert_eq!(snapshot.proxy_action_label, "启用系统代理");
        assert!(!snapshot.proxy_action_enabled);
        assert_eq!(
            snapshot.tooltip,
            "LanBridge · 核心：已停止 · 系统代理：未接管"
        );
        assert!(snapshot.last_error.is_none());
        assert_eq!(snapshot.updated_at_ms, 123);
    }

    #[test]
    fn build_snapshot_reports_running_core_and_enableable_proxy() {
        let mut status = base_status();
        status.core_running = true;
        status.core_ready = true;
        status.can_enable = true;
        let snapshot = build_snapshot(&status, Some("系统错误：\n核心尚未就绪"), true, 1);
        assert_eq!(snapshot.core_status_label, "核心：运行中（就绪）");
        assert_eq!(snapshot.core_action_label, "停止核心");
        assert!(snapshot.core_action_enabled);
        assert_eq!(snapshot.proxy_status_label, "系统代理：未接管");
        assert_eq!(snapshot.proxy_action_label, "启用系统代理");
        assert!(snapshot.proxy_action_enabled);
        assert_eq!(snapshot.last_error.as_deref(), Some("系统错误： 核心尚未就绪"));
        let label = menu_error_label(snapshot.last_error.as_deref());
        assert!(label.starts_with("上次操作失败：系统错误："));
    }

    #[test]
    fn build_snapshot_reports_starting_core_and_active_proxy() {
        let mut status = base_status();
        status.core_running = true;
        status.core_ready = false;
        status.managed_by_app = true;
        status.applied_active = true;
        status.can_disable = true;
        let snapshot = build_snapshot(&status, None, true, 1);
        assert_eq!(snapshot.core_status_label, "核心：运行中（启动中）");
        assert_eq!(snapshot.core_action_label, "停止核心");
        assert_eq!(snapshot.proxy_status_label, "系统代理：已接管");
        assert_eq!(snapshot.proxy_action_label, "关闭系统代理");
        assert!(snapshot.proxy_action_enabled);
        assert!(snapshot.tooltip.contains("系统代理：已接管"));
    }

    #[test]
    fn build_snapshot_reports_managed_inactive_and_conflict_proxy() {
        let mut managed_inactive = base_status();
        managed_inactive.managed_by_app = true;
        managed_inactive.can_disable = true;
        let snapshot = build_snapshot(&managed_inactive, None, true, 1);
        assert_eq!(snapshot.proxy_status_label, "系统代理：未接管");
        assert_eq!(snapshot.proxy_action_label, "关闭系统代理");
        assert!(snapshot.proxy_action_enabled);

        let mut conflict = base_status();
        conflict.core_running = true;
        conflict.core_ready = true;
        conflict.managed_by_app = true;
        conflict.conflict = true;
        conflict.can_enable = false;
        conflict.can_disable = false;
        let snapshot = build_snapshot(&conflict, None, true, 1);
        assert_eq!(snapshot.proxy_status_label, "系统代理：存在冲突");
        assert_eq!(snapshot.proxy_action_label, "系统代理冲突，请到设置页处理");
        assert!(!snapshot.proxy_action_enabled);
    }

    #[test]
    fn build_snapshot_handles_unsupported_platform_and_unavailable_tray() {
        let mut unsupported = base_status();
        unsupported.platform_supported = false;
        let snapshot = build_snapshot(&unsupported, None, true, 1);
        assert_eq!(snapshot.proxy_status_label, "系统代理：当前平台不支持");
        assert_eq!(snapshot.proxy_action_label, "系统代理不可用");
        assert!(!snapshot.proxy_action_enabled);

        let mut ready = base_status();
        ready.core_running = true;
        ready.core_ready = true;
        ready.can_enable = true;
        let snapshot = build_snapshot(&ready, None, false, 1);
        assert!(!snapshot.available);
        assert_eq!(snapshot.tooltip, "LanBridge（系统托盘不可用）");
        assert!(!snapshot.core_action_enabled);
        assert!(!snapshot.proxy_action_enabled);
    }
}
