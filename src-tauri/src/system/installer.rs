//! 安装 / 升级 / 卸载生命周期辅助（P5-002）。
//!
//! 背景：Windows 安装器（NSIS）在升级 / 卸载前需要确保运行中的 LanBridge 实例与 Mihomo 核心
//! 已经停止，并且不能让系统代理停留在指向已停止核心的状态；卸载还应清理开机启动项。
//!
//! 设计：
//! - **正常退出通道**：应用运行期间创建当前会话命名事件 `Local\LanBridge.ShutdownRequest` 并监听；
//!   安装器钩子以 `lanbridge.exe --installer-cleanup [--purge-autostart]` 启动无界面辅助进程，
//!   辅助进程触发该事件，主实例随即走既有 `app.exit(0)` → `RunEvent::Exit` 流程（恢复系统代理、
//!   清理 TUN 覆写、停止核心），保留用户数据的原子写入语义；
//! - **兜底终止**：若主实例在超时内未退出（例如未运行监听线程的旧实例 / 卡死），辅助进程
//!   结束同名的其它 `lanbridge.exe` 进程（核心由主实例 / 提权 helper 的 Job Object 兜底终止），
//!   并结束同安装目录下残留的 `mihomo.exe`；
//! - **残留恢复**：无论通过正常退出还是兜底终止，辅助进程都按 `system_proxy_state.json`
//!   执行与启动时一致的恢复（仅当注册表仍等于本应用写入值时还原，不覆盖外部修改），
//!   清理 TUN 覆写残留；
//! - **开机启动清理**：`--purge-autostart` 删除 `HKCU\...\Run\LanBridge` 与
//!   `StartupApproved\Run\LanBridge`（升级时不带该参数，保留用户开机启动设置）；
//! - **删除应用数据**：`--remove-app-data` 在停止实例与恢复系统代理之后删除
//!   `%APPDATA%\com.lanbridge.desktop` 与 `%LOCALAPPDATA%\com.lanbridge.desktop`
//!   （与 NSIS 模板「删除应用数据」/ `/DELETEAPPDATA` 范围一致；默认不删除）；
//! - 辅助进程不初始化 Tauri / WebView，也不依赖运行中的主实例；重复执行幂等。
//!
//! 退出码：0 表示清理完成（无操作也算成功）；1 表示存在失败步骤（安装器钩子仍会继续兜底清理）。

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::profiles::ProfilePaths;
use crate::system::autostart;
use crate::system::proxy::{RecoveryOutcome, SystemProxyManager};

/// 进入安装器清理辅助模式的参数。
pub const INSTALLER_CLEANUP_FLAG: &str = "--installer-cleanup";
/// 同时清理开机启动项（卸载时使用；升级时保留）。
pub const PURGE_AUTOSTART_FLAG: &str = "--purge-autostart";
/// 卸载后同时删除应用数据目录（`%APPDATA%` 与 `%LOCALAPPDATA%` 下的应用目录；默认保留）。
pub const REMOVE_APP_DATA_FLAG: &str = "--remove-app-data";
/// 追加清理日志到指定文件（可选，安装器钩子写入 `%TEMP%` 便于排查）。
pub const LOG_FILE_FLAG: &str = "--log-file";
/// 将清理日志写入临时目录（`%TEMP%\LanBridge-installer-cleanup.log`；MSI 自定义动作使用）。
pub const LOG_TEMP_FLAG: &str = "--log-temp";
/// `--log-temp` 使用的默认日志文件名。
pub const DEFAULT_LOG_FILE_NAME: &str = "LanBridge-installer-cleanup.log";

/// 应用数据目录标识（与 `tauri.conf.json` 的 identifier 一致；辅助模式无 Tauri 上下文时使用）。
pub const APP_IDENTIFIER: &str = "com.lanbridge.desktop";
/// 应用主程序进程名。
pub const APP_PROCESS_NAME: &str = "lanbridge.exe";
/// 随安装包分发的核心进程名（与主程序同目录）。
pub const CORE_PROCESS_NAME: &str = "mihomo.exe";
/// 安装器请求运行中实例正常退出的命名事件（仅当前用户会话内可见）。
pub const SHUTDOWN_EVENT_NAME: &str = "Local\\LanBridge.ShutdownRequest";

/// 等待运行中主实例正常退出的最长时间（正常退出需完成系统代理恢复与核心停止）。
const WAIT_APP_EXIT: Duration = Duration::from_secs(10);
/// 兜底终止后等待进程消失的最长时间。
const WAIT_FORCE_EXIT: Duration = Duration::from_secs(3);
/// 等待同目录核心进程随主实例退出的最长时间。
const WAIT_CORE_EXIT: Duration = Duration::from_secs(4);
/// 轮询步长。
const POLL_STEP: Duration = Duration::from_millis(100);

/// 解析后的清理选项。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupOptions {
    pub purge_autostart: bool,
    pub remove_app_data: bool,
    pub log_temp: bool,
    pub log_file: Option<PathBuf>,
}

/// 解析 `--installer-cleanup` 之后的参数（未知参数忽略，避免安装器透传参数导致失败）。
pub fn parse_cleanup_args(args: &[OsString]) -> CleanupOptions {
    let mut options = CleanupOptions::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let text = arg.to_string_lossy();
        if text == PURGE_AUTOSTART_FLAG {
            options.purge_autostart = true;
        } else if text == REMOVE_APP_DATA_FLAG {
            options.remove_app_data = true;
        } else if text == LOG_TEMP_FLAG {
            options.log_temp = true;
        } else if text == LOG_FILE_FLAG {
            if let Some(value) = iter.next() {
                let path = PathBuf::from(value);
                if !path.as_os_str().is_empty() {
                    options.log_file = Some(path);
                }
            }
        } else if let Some(value) = text.strip_prefix(&format!("{LOG_FILE_FLAG}=")) {
            if !value.is_empty() {
                options.log_file = Some(PathBuf::from(value));
            }
        }
    }
    options
}

/// 清理执行报告（用于退出码与日志；不包含任何凭据）。
#[derive(Debug, Default)]
pub struct CleanupReport {
    /// 是否成功触发命名退出事件（主实例存在且已创建事件时为 true）。
    pub signaled: bool,
    /// 等待正常退出期间仍在运行的其它主进程 PID。
    pub waited_app_processes: Vec<u32>,
    /// 超时后被兜底终止的主进程 PID。
    pub forced_app_processes: Vec<u32>,
    /// 被兜底终止的同目录核心进程 PID。
    pub forced_core_processes: Vec<u32>,
    /// 系统代理恢复说明（无接管状态时为 None）。
    pub proxy_message: Option<String>,
    /// TUN 覆写清理失败说明（成功或无需清理时为 None）。
    pub tun_error: Option<String>,
    /// 开机启动清理结果（未要求清理时为 None）。
    pub autostart_result: Option<Result<(), String>>,
    /// 应用数据目录删除结果（未要求删除时为 None；`Ok` 为实际删除的目录列表）。
    pub app_data_result: Option<Result<Vec<PathBuf>, String>>,
    /// 失败步骤列表；为空表示清理成功。
    pub errors: Vec<String>,
}

impl CleanupReport {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// 默认应用数据目录：`%APPDATA%\com.lanbridge.desktop`（与 Tauri `app_data_dir()` 一致）。
fn default_app_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|base| PathBuf::from(base).join(APP_IDENTIFIER))
}

/// 应用数据目录全集：`%APPDATA%\com.lanbridge.desktop` 与 `%LOCALAPPDATA%\com.lanbridge.desktop`
/// （与 NSIS 模板删除应用数据的范围一致；环境变量缺失或为空时跳过对应项）。
fn app_data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for key in ["APPDATA", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(key) {
            if !base.is_empty() {
                dirs.push(PathBuf::from(base).join(APP_IDENTIFIER));
            }
        }
    }
    dirs
}

/// 删除应用数据目录：不存在视为成功；单个目录失败不阻止其余目录删除，返回实际删除的目录列表。
fn remove_app_data_dirs(dirs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut removed = Vec::new();
    let mut errors = Vec::new();
    for dir in dirs {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => removed.push(dir.clone()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => errors.push(format!("{}（{err}）", dir.display())),
        }
    }
    if errors.is_empty() {
        Ok(removed)
    } else {
        Err(errors.join("；"))
    }
}

/// 执行安装器清理流程（可重复调用，幂等）。
pub fn run_cleanup(options: &CleanupOptions) -> CleanupReport {
    let mut report = CleanupReport::default();
    let self_pid = std::process::id();

    // 1. 请求运行中的主实例正常退出；没有实例时事件不存在，直接进入后续步骤
    report.signaled = platform::signal_shutdown_event(SHUTDOWN_EVENT_NAME);

    // 2. 等待其它 lanbridge.exe 进程退出，超时后兜底终止（跳过辅助进程自身）
    let app_ids = platform::list_process_ids(APP_PROCESS_NAME, self_pid);
    if !app_ids.is_empty() {
        report.waited_app_processes = app_ids;
        let remaining = wait_until_gone(WAIT_APP_EXIT, || {
            platform::list_process_ids(APP_PROCESS_NAME, self_pid)
        });
        for pid in remaining {
            match platform::terminate_process(pid) {
                Ok(()) => report.forced_app_processes.push(pid),
                Err(err) => report
                    .errors
                    .push(format!("终止运行中实例失败（PID {pid}）：{err}")),
            }
        }
        if !report.forced_app_processes.is_empty() {
            let _ = wait_until_gone(WAIT_FORCE_EXIT, || {
                platform::list_process_ids(APP_PROCESS_NAME, self_pid)
            });
        }
    }

    // 3. 兜底终止同安装目录下残留的核心进程（正常退出与 Job Object 会先回收，通常为空）
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        let core_path = exe_dir.join(CORE_PROCESS_NAME);
        let core_ids = platform::list_process_ids_by_path(&core_path);
        if !core_ids.is_empty() {
            let remaining = wait_until_gone(WAIT_CORE_EXIT, || {
                platform::list_process_ids_by_path(&core_path)
            });
            for pid in remaining {
                match platform::terminate_process(pid) {
                    Ok(()) => report.forced_core_processes.push(pid),
                    Err(err) => report
                        .errors
                        .push(format!("终止核心进程失败（PID {pid}）：{err}")),
                }
            }
        }
    }

    // 4. 恢复系统代理（仅当状态文件存在且注册表仍等于本应用写入值时）并清理 TUN 覆写残留
    if let Some(data_dir) = default_app_data_dir() {
        if data_dir.is_dir() {
            let outcome = SystemProxyManager::new(&data_dir).startup_recovery();
            if let RecoveryOutcome::Failed(err) = &outcome {
                report
                    .errors
                    .push(format!("恢复系统代理失败：{err}"));
            }
            report.proxy_message = outcome.message();

            if let Err(err) =
                crate::tun::service::clear_tun_on_exit(&ProfilePaths::new(data_dir))
            {
                report.tun_error = Some(err.to_string());
                report.errors.push(format!("清理 TUN 覆写失败：{err}"));
            }
        }
    }

    // 5. 卸载时清理开机启动项（Run 值与任务管理器「启动应用」记录）
    if options.purge_autostart {
        let result = autostart::purge_entry(autostart::system_backend().as_ref());
        if let Err(err) = &result {
            report
                .errors
                .push(format!("清理开机启动项失败：{err}"));
        }
        report.autostart_result = Some(result);
    }

    // 6. 卸载时删除应用数据目录（在系统代理恢复与 TUN 清理之后执行，避免读写残缺）
    if options.remove_app_data {
        let result = remove_app_data_dirs(&app_data_dirs());
        if let Err(err) = &result {
            report
                .errors
                .push(format!("删除应用数据失败：{err}"));
        }
        report.app_data_result = Some(result);
    }

    report
}

/// 轮询直到 `list` 为空或超时，返回最后一次列出的剩余 PID。
fn wait_until_gone<F>(timeout: Duration, mut list: F) -> Vec<u32>
where
    F: FnMut() -> Vec<u32>,
{
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = list();
        if remaining.is_empty() || Instant::now() >= deadline {
            return remaining;
        }
        std::thread::sleep(POLL_STEP);
    }
}

/// 辅助模式入口：解析选项、执行清理、可选写日志，返回进程退出码。
pub fn run_cleanup_from_args(args: &[OsString]) -> i32 {
    let options = parse_cleanup_args(args);
    let report = run_cleanup(&options);
    let log_path = options.log_file.clone().or_else(|| {
        options
            .log_temp
            .then(|| std::env::temp_dir().join(DEFAULT_LOG_FILE_NAME))
    });
    if let Some(path) = &log_path {
        append_log(path, &format_report(&options, &report));
    }
    if report.ok() {
        0
    } else {
        1
    }
}

/// 将报告渲染为多行文本（仅用于可选日志文件）。
fn format_report(options: &CleanupOptions, report: &CleanupReport) -> String {
    let mut lines = vec![format!(
        "[lanbridge] installer-cleanup purge_autostart={} remove_app_data={} signaled={}",
        options.purge_autostart, options.remove_app_data, report.signaled
    )];
    if !report.waited_app_processes.is_empty() {
        lines.push(format!(
            "[lanbridge] waited app pids: {:?}",
            report.waited_app_processes
        ));
    }
    if !report.forced_app_processes.is_empty() {
        lines.push(format!(
            "[lanbridge] force-terminated app pids: {:?}",
            report.forced_app_processes
        ));
    }
    if !report.forced_core_processes.is_empty() {
        lines.push(format!(
            "[lanbridge] force-terminated core pids: {:?}",
            report.forced_core_processes
        ));
    }
    if let Some(message) = &report.proxy_message {
        lines.push(format!("[lanbridge] system proxy: {message}"));
    }
    if let Some(err) = &report.tun_error {
        lines.push(format!("[lanbridge] tun cleanup error: {err}"));
    }
    match &report.autostart_result {
        Some(Ok(())) => lines.push("[lanbridge] autostart entries removed".to_string()),
        Some(Err(err)) => lines.push(format!("[lanbridge] autostart cleanup error: {err}")),
        None => {}
    }
    match &report.app_data_result {
        Some(Ok(removed)) => {
            let list = removed
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("[lanbridge] app data removed: {list}"));
        }
        Some(Err(err)) => lines.push(format!("[lanbridge] app data cleanup error: {err}")),
        None => {}
    }
    for err in &report.errors {
        lines.push(format!("[lanbridge] error: {err}"));
    }
    if report.ok() {
        lines.push("[lanbridge] result: ok".to_string());
    } else {
        lines.push("[lanbridge] result: failed".to_string());
    }
    lines.join("\n") + "\n"
}

fn append_log(path: &Path, text: &str) {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(text.as_bytes());
    }
}

/// 在主实例启动时注册命名退出事件并监听；收到安装器请求后走正常退出流程。
///
/// 创建事件失败（极少数受限环境）时只记录日志，安装器仍可通过兜底终止 + 残留恢复完成清理。
pub fn spawn_shutdown_listener(app: tauri::AppHandle) {
    #[cfg(windows)]
    match platform::ShutdownEvent::create(SHUTDOWN_EVENT_NAME) {
        Some(event) => {
            let spawn_result = std::thread::Builder::new()
                .name("lanbridge-shutdown-listener".to_string())
                .spawn(move || {
                    event.wait();
                    eprintln!("[lanbridge] 收到安装器退出请求，执行正常退出清理");
                    app.exit(0);
                });
            if let Err(err) = spawn_result {
                eprintln!("[lanbridge] 启动安装器退出监听线程失败：{err}");
            }
        }
        None => {
            eprintln!("[lanbridge] 创建安装器退出事件失败，安装 / 升级前将使用兜底终止");
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
}

// ---------------------------------------------------------------------------
// Windows 实现（ToolHelp 枚举、事件、终止进程）
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod platform {
    use std::mem::size_of;
    use std::path::Path;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, HANDLE,
        INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, OpenEventW, OpenProcess, QueryFullProcessImageNameW, SetEvent,
        TerminateProcess, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn os_error(code: u32) -> String {
        std::io::Error::from_raw_os_error(code as i32).to_string()
    }

    /// 当前会话命名事件句柄（可跨线程移动；`Drop` 关闭句柄）。
    pub struct ShutdownEvent(HANDLE);

    // 命名事件句柄属于内核对象引用，跨线程传递只用于等待。
    unsafe impl Send for ShutdownEvent {}

    impl ShutdownEvent {
        /// 创建（或打开同名）手动重置命名事件，初始未触发。
        pub fn create(name: &str) -> Option<Self> {
            let wide_name = wide(name);
            let handle = unsafe { CreateEventW(null(), 1, 0, wide_name.as_ptr()) };
            if handle.is_null() {
                None
            } else {
                Some(Self(handle))
            }
        }

        /// 阻塞等待事件被触发（`INFINITE`；等待失败时直接返回，避免空转）。
        pub fn wait(self) {
            let _ = unsafe { WaitForSingleObject(self.0, INFINITE) };
        }

        /// 触发当前会话内已存在的同名事件；事件不存在返回 false。
        pub fn signal(name: &str) -> bool {
            let wide_name = wide(name);
            let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide_name.as_ptr()) };
            if handle.is_null() {
                return false;
            }
            let ok = unsafe { SetEvent(handle) };
            unsafe {
                CloseHandle(handle);
            }
            ok != 0
        }
    }

    impl Drop for ShutdownEvent {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: 句柄由 create 返回且只在此处关闭一次。
                unsafe {
                    CloseHandle(self.0);
                }
                self.0 = null_mut();
            }
        }
    }

    /// 触发安装器退出事件（薄封装，便于测试与替换）。
    pub fn signal_shutdown_event(name: &str) -> bool {
        ShutdownEvent::signal(name)
    }

    fn read_process_path(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let mut buffer = vec![0u16; 32768];
        let mut len = buffer.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len) };
        unsafe {
            CloseHandle(handle);
        }
        if ok == 0 || len == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        let trimmed = path.trim().to_string();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    /// 列出进程快照中满足条件的进程 `(pid, 进程名)`。
    fn snapshot_entries() -> Vec<(u32, String)> {
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
        let mut entries = Vec::new();
        while ok != 0 {
            let end = entry
                .szExeFile
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            entries.push((entry.th32ProcessID, name));
            ok = unsafe { Process32NextW(snapshot, &mut entry) };
        }
        unsafe {
            CloseHandle(snapshot);
        }
        entries
    }

    /// 按进程名（不区分大小写）列出 PID，排除 `exclude_pid`。
    pub fn list_process_ids(name: &str, exclude_pid: u32) -> Vec<u32> {
        snapshot_entries()
            .into_iter()
            .filter(|(pid, entry_name)| {
                *pid != 0 && *pid != exclude_pid && entry_name.eq_ignore_ascii_case(name)
            })
            .map(|(pid, _)| pid)
            .collect()
    }

    fn normalize_path(text: &str) -> String {
        text.trim().replace('/', "\\").to_ascii_lowercase()
    }

    /// 列出可执行文件完整路径等于 `target` 的进程 PID。
    pub fn list_process_ids_by_path(target: &Path) -> Vec<u32> {
        let target_norm = normalize_path(&target.to_string_lossy());
        snapshot_entries()
            .into_iter()
            .filter(|(pid, entry_name)| {
                *pid != 0
                    && pid != &std::process::id()
                    && entry_name.eq_ignore_ascii_case("mihomo.exe")
            })
            .filter_map(|(pid, _)| read_process_path(pid).filter(|p| normalize_path(p) == target_norm).map(|_| pid))
            .collect()
    }

    /// 结束指定 PID；进程已不存在（OpenProcess 返回 ERROR_INVALID_PARAMETER）视为成功。
    pub fn terminate_process(pid: u32) -> Result<(), String> {
        let handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
        if handle.is_null() {
            let code = unsafe { GetLastError() };
            if code == ERROR_INVALID_PARAMETER || code == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            return Err(format!(
                "OpenProcess 失败（PID {pid}，错误码 {code}：{}）",
                os_error(code)
            ));
        }
        let ok = unsafe { TerminateProcess(handle, 1) };
        let fail_code = if ok == 0 {
            Some(unsafe { GetLastError() })
        } else {
            None
        };
        unsafe {
            CloseHandle(handle);
        }
        match fail_code {
            Some(code) => Err(format!(
                "TerminateProcess 失败（PID {pid}，错误码 {code}：{}）",
                os_error(code)
            )),
            None => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------
// 非 Windows 占位（当前仅支持 Windows，保持 lib 可跨平台编译）
// ---------------------------------------------------------------------------

#[cfg(not(windows))]
mod platform {
    use std::path::Path;

    pub fn signal_shutdown_event(_name: &str) -> bool {
        false
    }

    pub fn list_process_ids(_name: &str, _exclude_pid: u32) -> Vec<u32> {
        Vec::new()
    }

    pub fn list_process_ids_by_path(_target: &Path) -> Vec<u32> {
        Vec::new()
    }

    pub fn terminate_process(_pid: u32) -> Result<(), String> {
        Err("当前平台不支持进程终止".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_cleanup_options() {
        assert_eq!(
            parse_cleanup_args(&os(&[INSTALLER_CLEANUP_FLAG])),
            CleanupOptions::default()
        );
        let full = parse_cleanup_args(&os(&[
            INSTALLER_CLEANUP_FLAG,
            PURGE_AUTOSTART_FLAG,
            REMOVE_APP_DATA_FLAG,
            LOG_FILE_FLAG,
            r"C:\Temp\cleanup.log",
        ]));
        assert!(full.purge_autostart);
        assert!(full.remove_app_data);
        assert_eq!(
            full.log_file.as_deref(),
            Some(Path::new(r"C:\Temp\cleanup.log"))
        );
        let inline = parse_cleanup_args(&os(&[
            PURGE_AUTOSTART_FLAG,
            "--log-file=C:\\Temp\\inline.log",
            "--unknown",
        ]));
        assert!(inline.purge_autostart);
        assert!(!inline.remove_app_data);
        assert_eq!(
            inline.log_file.as_deref(),
            Some(Path::new(r"C:\Temp\inline.log"))
        );
        // 仅删除应用数据（不带 --purge-autostart）也应被识别
        let remove_only = parse_cleanup_args(&os(&[INSTALLER_CLEANUP_FLAG, REMOVE_APP_DATA_FLAG]));
        assert!(remove_only.remove_app_data);
        assert!(!remove_only.purge_autostart);
        assert!(!remove_only.log_temp);
        assert_eq!(remove_only.log_file, None);
        // MSI 自定义动作使用 --log-temp（不依赖 [TEMP] 属性格式化）
        let temp_log = parse_cleanup_args(&os(&[INSTALLER_CLEANUP_FLAG, LOG_TEMP_FLAG]));
        assert!(temp_log.log_temp);
        assert_eq!(temp_log.log_file, None);
        // `--log-file` 缺省值时不产生日志路径
        assert_eq!(parse_cleanup_args(&os(&["--log-file"])).log_file, None);
    }

    #[test]
    fn removes_app_data_dirs_idempotently() {
        let root = std::env::temp_dir().join(format!(
            "lanbridge-installer-test-{}-{}",
            std::process::id(),
            crate::core::time::now_ms()
        ));
        let roaming = root.join("roaming").join(APP_IDENTIFIER);
        let local = root.join("local").join(APP_IDENTIFIER);
        let unrelated = root.join("local").join("keep-me");
        std::fs::create_dir_all(roaming.join("profiles")).expect("创建测试数据目录");
        std::fs::write(roaming.join("profiles").join("a.yaml"), "x").expect("写入测试文件");
        std::fs::create_dir_all(&local).expect("创建 Local 测试目录");
        std::fs::write(local.join("cache.bin"), "y").expect("写入测试文件");
        std::fs::create_dir_all(&unrelated).expect("创建无关目录");

        let dirs = vec![roaming.clone(), local.clone()];
        let removed = remove_app_data_dirs(&dirs).expect("删除应成功");
        assert_eq!(removed, dirs);
        assert!(!roaming.exists(), "Roaming 应用目录应被删除");
        assert!(!local.exists(), "Local 应用目录应被删除");
        assert!(unrelated.exists(), "同级其它目录不应被删除");

        // 目录已不存在时视为成功且不产生删除项（幂等）
        let again = remove_app_data_dirs(&dirs).expect("重复执行应成功");
        assert!(again.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn report_ok_reflects_errors() {
        let mut report = CleanupReport::default();
        assert!(report.ok());
        report.errors.push("模拟失败".to_string());
        assert!(!report.ok());
    }

    #[cfg(windows)]
    #[test]
    fn named_event_signal_wakes_waiter() {
        let name = format!("Local\\LanBridge.Test.Shutdown.{}", std::process::id());
        let event = platform::ShutdownEvent::create(&name).expect("创建命名事件");
        let waiter = std::thread::spawn(move || {
            let start = Instant::now();
            event.wait();
            start.elapsed()
        });
        std::thread::sleep(Duration::from_millis(80));
        assert!(platform::signal_shutdown_event(&name), "事件应可被触发");
        let elapsed = waiter.join().expect("等待线程应正常结束");
        assert!(elapsed < Duration::from_secs(5), "事件触发后应尽快被唤醒");
    }

    #[cfg(windows)]
    #[test]
    fn signaling_missing_event_returns_false() {
        let name = format!(
            "Local\\LanBridge.Test.Missing.{}",
            std::process::id()
        );
        assert!(!platform::signal_shutdown_event(&name));
    }

    #[cfg(windows)]
    #[test]
    fn process_list_contains_current_process() {
        let current = std::env::current_exe().expect("当前可执行文件路径");
        let name = current
            .file_name()
            .and_then(|n| n.to_str())
            .expect("当前进程名");
        let ids = platform::list_process_ids(name, 0);
        assert!(
            ids.contains(&std::process::id()),
            "按进程名应能枚举到当前进程自身"
        );
        let excluded = platform::list_process_ids(name, std::process::id());
        assert!(
            !excluded.contains(&std::process::id()),
            "排除自身后不应包含当前 PID"
        );
    }
}
