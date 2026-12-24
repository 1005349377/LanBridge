//! 提权 TUN 核心宿主（helper）与最小权限启动封装（P3-004）。
//!
//! 架构：
//! - UI 进程保持普通权限；启用 TUN 时通过 `ShellExecuteExW("runas")` 明确请求管理员授权，
//!   以 `lanbridge.exe --lanbridge-tun-helper <spec>` 启动提权 helper；
//! - helper 只做一件事：以应用解析并校验过的 Mihomo 二进制启动核心（`-d` 工作目录、`-f` 配置），
//!   将 stdout / stderr 追加到 `<working_dir>/logs/core.log`，并守护核心生命周期：
//!   - 收到命名停止事件 → 终止核心并写 `stopped` 状态；
//!   - 主 UI 进程退出（崩溃 / 被强杀）→ 终止核心并写 `stopped` 状态；
//!   - 核心提前退出 → 写 `failed` 状态（含退出码与说明）；
//!   - 核心加入 `KILL_ON_JOB_CLOSE` Job Object，helper 自身异常结束时内核兜底终止核心。
//! - 停核心时 TUN 适配器与默认路由随核心退出自动清理（已实测）。
//!
//! 安全约束：
//! - helper 不信任 spec 中的任意可执行文件路径：二进制固定使用 `binary::resolve_binary_path()`
//!   + `inspect_core()` 校验结果；
//! - 工作目录必须规范化为 `<APPDATA>/com.lanbridge.desktop/mihomo`；配置固定为
//!   `<working_dir>/config.yaml`，日志 / 状态 / spec 固定在工作目录 `logs/` 下；
//! - 不向任何返回值暴露 Controller Secret 或配置内容。

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::mihomo::config as core_config;
use crate::mihomo::logs::{
    DEFAULT_QUERY_LIMIT, MAX_QUERY_LIMIT,
};
use crate::mihomo::{binary, job::ChildJobGuard};
use crate::models::mihomo::{MihomoLogEntry, MihomoLogStream, MihomoLogsReport};
use crate::security::redact;
use crate::system::elevation;

/// 主程序进入 helper 模式的固定参数（必须与 `lib.rs::run` 中的判断一致）。
pub const HELPER_FLAG: &str = "--lanbridge-tun-helper";
/// 应用数据目录名（与 `tauri.conf.json` 的 `identifier` 一致）。
pub const APP_DATA_DIR_NAME: &str = "com.lanbridge.desktop";
/// helper 状态文件名（位于 `logs/`）。
pub const HELPER_STATUS_FILE: &str = "tun-helper-status.json";
/// helper 启动参数文件名（位于 `logs/`）。
pub const HELPER_SPEC_FILE: &str = "tun-helper-spec.json";
/// 停止事件名前缀（会话本地命名对象）。
pub const STOP_EVENT_PREFIX: &str = "Local\\LanBridgeTunStop-";
/// helper 状态版本号。
pub const SPEC_VERSION: u32 = 1;

const STATUS_STARTING: &str = "starting";
const STATUS_RUNNING: &str = "running";
const STATUS_FAILED: &str = "failed";
const STATUS_STOPPED: &str = "stopped";

/// 提权 helper 启动参数（写入 `logs/tun-helper-spec.json`，由 helper 读取）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperSpec {
    pub version: u32,
    pub working_dir: String,
    pub stop_event_name: String,
    pub ui_pid: u32,
}

/// helper 写入的状态文件内容（供管理器轮询与故障诊断）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperStatus {
    pub state: String,
    #[serde(default)]
    pub core_pid: Option<u32>,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub updated_at_ms: u64,
}

impl HelperStatus {
    fn is_running(&self) -> bool {
        self.state == STATUS_RUNNING && self.core_pid.is_some()
    }

    fn is_terminal(&self) -> bool {
        self.state == STATUS_FAILED || self.state == STATUS_STOPPED
    }
}

/// 工作目录下的固定路径集合。
#[derive(Debug, Clone)]
pub struct HelperPaths {
    pub logs_dir: PathBuf,
    pub log_file: PathBuf,
    pub status_file: PathBuf,
    pub spec_file: PathBuf,
    pub config_file: PathBuf,
}

impl HelperPaths {
    pub fn for_working_dir(working_dir: &Path) -> Self {
        let logs_dir = working_dir.join(crate::mihomo::logs::LOGS_DIR_NAME);
        Self {
            log_file: logs_dir.join(crate::mihomo::logs::CORE_LOG_FILE),
            status_file: logs_dir.join(HELPER_STATUS_FILE),
            spec_file: logs_dir.join(HELPER_SPEC_FILE),
            logs_dir,
            config_file: working_dir.join(core_config::RUNTIME_CONFIG_FILE),
        }
    }
}

/// 生成随机停止事件名（会话本地命名对象，不泄露敏感信息）。
fn generate_stop_event_name() -> String {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).expect("操作系统随机数生成器不可用");
    let suffix: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{STOP_EVENT_PREFIX}{suffix}")
}

/// 校验 helper spec（helper 侧入口必须调用，防止越权路径）。
pub fn validate_helper_spec(spec: &HelperSpec) -> Result<PathBuf, String> {
    if spec.version != SPEC_VERSION {
        return Err(format!("不支持的 helper 参数版本：{}", spec.version));
    }
    if spec.ui_pid == 0 {
        return Err("helper 参数缺少有效的 UI 进程 PID".to_string());
    }
    if !spec.stop_event_name.starts_with(STOP_EVENT_PREFIX)
        || spec.stop_event_name.len() <= STOP_EVENT_PREFIX.len()
        || spec.stop_event_name.len() > 160
    {
        return Err("helper 参数中的停止事件名无效".to_string());
    }

    let expected_root = expected_working_dir().ok_or_else(|| {
        "无法解析应用数据目录，拒绝启动提权 TUN 核心".to_string()
    })?;
    let supplied = PathBuf::from(&spec.working_dir);
    let supplied_canon = dunce_canonicalize(&supplied)
        .ok_or_else(|| "helper 参数中的工作目录不存在".to_string())?;
    let expected_canon = dunce_canonicalize(&expected_root)
        .ok_or_else(|| "应用数据目录中的 Mihomo 工作目录不存在".to_string())?;
    if !supplied_canon
        .to_string_lossy()
        .eq_ignore_ascii_case(&expected_canon.to_string_lossy())
    {
        return Err("helper 参数中的工作目录不在应用数据目录内，已拒绝启动".to_string());
    }
    let config_file = supplied_canon.join(core_config::RUNTIME_CONFIG_FILE);
    if !config_file.is_file() {
        return Err("helper 参数对应的运行配置文件不存在".to_string());
    }
    Ok(supplied_canon)
}

fn expected_working_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join(APP_DATA_DIR_NAME)
            .join(core_config::WORKING_DIR_NAME),
    )
}

/// 规范化路径（Windows 上 `canonicalize` 会带 `\\?\` 前缀，两侧同样处理即可比较）。
fn dunce_canonicalize(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

fn write_status(status_path: &Path, status: &HelperStatus) {
    let Ok(text) = serde_json::to_string_pretty(status) else {
        return;
    };
    let tmp = status_path.with_extension("json.tmp");
    if fs::write(&tmp, text.as_bytes()).is_ok() {
        if fs::rename(&tmp, status_path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}

/// 读取 helper 状态文件；不存在 / 损坏 / 尚未写完时返回 None。
pub fn read_status(status_path: &Path) -> Option<HelperStatus> {
    let text = fs::read_to_string(status_path).ok()?;
    serde_json::from_str(&text).ok()
}

/// 删除旧状态文件（启动新 helper 前调用，避免读到上一次会话的终态）。
pub fn clear_status(status_path: &Path) {
    match fs::remove_file(status_path) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {}
    }
}

// ============================================================================
// 提权 helper 主流程（在 `lanbridge.exe --lanbridge-tun-helper <spec>` 中运行）
// ============================================================================

/// helper 入口：参数为 spec 文件路径；返回进程退出码。
pub fn run_helper_from_args(args: &[std::ffi::OsString]) -> i32 {
    let Some(spec_arg) = args.first() else {
        return 2;
    };
    let spec_path = PathBuf::from(spec_arg);
    let text = match fs::read_to_string(&spec_path) {
        Ok(text) => text,
        Err(_) => return 2,
    };
    let spec: HelperSpec = match serde_json::from_str(&text) {
        Ok(spec) => spec,
        Err(_) => return 2,
    };
    let working_dir = match validate_helper_spec(&spec) {
        Ok(dir) => dir,
        Err(_) => return 2,
    };
    match run_helper(&spec, &working_dir) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

fn run_helper(spec: &HelperSpec, working_dir: &Path) -> Result<(), String> {
    let paths = HelperPaths::for_working_dir(working_dir);
    fs::create_dir_all(&paths.logs_dir).map_err(|err| format!("创建日志目录失败：{err}"))?;

    let status = |state: &str, core_pid: Option<u32>, exit_code: Option<i32>, message: &str| {
        HelperStatus {
            state: state.to_string(),
            core_pid,
            exit_code,
            message: (!message.is_empty()).then(|| message.to_string()),
            updated_at_ms: now_ms(),
        }
    };
    write_status(&paths.status_file, &status(STATUS_STARTING, None, None, ""));

    // 1. 停止事件与 UI 进程句柄（必须在启动核心前就绪，否则无法保证异常退出清理）
    let stop_event = match StopEventHandle::open_for_helper(&spec.stop_event_name) {
        Ok(handle) => handle,
        Err(err) => {
            write_status(
                &paths.status_file,
                &status(STATUS_FAILED, None, None, &format!("无法打开停止事件：{err}")),
            );
            return Err(err);
        }
    };
    let ui_process = match open_ui_watch_handle(spec.ui_pid) {
        Ok(handle) => handle,
        Err(err) => {
            write_status(
                &paths.status_file,
                &status(STATUS_FAILED, None, None, &format!("无法监视 UI 进程：{err}")),
            );
            return Err(err);
        }
    };

    // 2. 固定使用应用解析且校验通过的核心二进制
    let core = binary::inspect_core();
    let Some(binary_path) = binary::resolve_binary_path().filter(|_| core.available) else {
        let message = core
            .message
            .clone()
            .unwrap_or_else(|| "Mihomo 核心不可用".to_string());
        write_status(
            &paths.status_file,
            &status(STATUS_FAILED, None, None, &message),
        );
        return Err(message);
    };

    // 3. 打开追加日志文件（复用现有核心日志路径）
    let log_file = match OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.log_file)
    {
        Ok(file) => file,
        Err(err) => {
            let message = format!("打开核心日志文件失败：{err}");
            write_status(&paths.status_file, &status(STATUS_FAILED, None, None, &message));
            return Err(message);
        }
    };
    let stderr_file = match log_file.try_clone() {
        Ok(file) => file,
        Err(err) => {
            let message = format!("复制核心日志文件句柄失败：{err}");
            write_status(&paths.status_file, &status(STATUS_FAILED, None, None, &message));
            return Err(message);
        }
    };

    // 4. 启动核心（隐藏控制台，非提权 UI 无法直接创建的权限在此具备）
    let dir_arg = working_dir.to_string_lossy().into_owned();
    let config_arg = paths.config_file.to_string_lossy().into_owned();
    let mut command = binary::hidden_command(
        &binary_path,
        &["-d", dir_arg.as_str(), "-f", config_arg.as_str()],
    );
    command.stdout(Stdio::from(log_file));
    command.stderr(Stdio::from(stderr_file));
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            let message = format!("启动 Mihomo 核心失败：{err}");
            write_status(&paths.status_file, &status(STATUS_FAILED, None, None, &message));
            return Err(message);
        }
    };
    let core_pid = child.id();

    // 5. Job Object 守护：helper 异常结束时内核终止核心（避免残留 TUN 适配器与路由）
    let mut guard = match ChildJobGuard::create() {
        Ok(guard) => guard,
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            let message = format!("创建核心守护 Job 失败：{err}");
            write_status(&paths.status_file, &status(STATUS_FAILED, None, None, &message));
            return Err(message);
        }
    };
    if let Err(err) = guard.assign(core_pid) {
        let _ = child.kill();
        let _ = child.wait();
        let message = format!("绑定核心守护 Job 失败：{err}");
        write_status(&paths.status_file, &status(STATUS_FAILED, None, None, &message));
        return Err(message);
    }

    write_status(
        &paths.status_file,
        &status(STATUS_RUNNING, Some(core_pid), None, ""),
    );

    // 6. 生命周期守护循环
    let (exit_code, final_state, final_message) = loop {
        // 6.1 UI 退出：非提权 UI 崩溃 / 被强杀时也不遗留 TUN
        if ui_process.is_dead() {
            let _ = child.kill();
            let status = child.wait().ok();
            break (
                status.and_then(|status| status.code()),
                STATUS_STOPPED,
                "应用已退出，TUN 核心已终止，网络状态已恢复".to_string(),
            );
        }
        // 6.2 收到停止请求（用户关闭 TUN / 停止核心 / 应用正常退出）
        if stop_event.is_signaled() {
            let _ = child.kill();
            let status = child.wait().ok();
            break (
                status.and_then(|status| status.code()),
                STATUS_STOPPED,
                "已按停止请求终止 TUN 核心".to_string(),
            );
        }
        // 6.3 核心自行退出
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code();
                let message = match code {
                    Some(code) => format!("Mihomo 核心提前退出（退出码 {code}）"),
                    None => "Mihomo 核心提前退出（被系统强制终止）".to_string(),
                };
                break (code, STATUS_FAILED, message);
            }
            Ok(None) => {}
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                break (
                    None,
                    STATUS_FAILED,
                    format!("等待 Mihomo 核心状态失败：{err}"),
                );
            }
        }
        thread::sleep(Duration::from_millis(150));
    };

    // 7. 写入终态；随后 helper 退出，Job 句柄关闭兜底确保核心已终止
    write_status(
        &paths.status_file,
        &status(final_state, Some(core_pid), exit_code, &final_message),
    );
    drop(guard);
    Ok(())
}

#[cfg(windows)]
struct UiProcessWatch(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl UiProcessWatch {
    fn is_dead(&self) -> bool {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        // SAFETY: self.0 为有效进程句柄。
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}

#[cfg(windows)]
impl Drop for UiProcessWatch {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 句柄仅在此处关闭一次。
            unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
        }
    }
}

#[cfg(windows)]
fn open_ui_watch_handle(pid: u32) -> Result<UiProcessWatch, String> {
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
    // SAFETY: 仅请求 SYNCHRONIZE 权限用于等待进程退出。
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return Err(format!(
            "OpenProcess 失败（PID {pid}，错误码 {}）",
            std::io::Error::last_os_error()
        ));
    }
    Ok(UiProcessWatch(handle))
}

#[cfg(not(windows))]
struct UiProcessWatch;

#[cfg(not(windows))]
impl UiProcessWatch {
    fn is_dead(&self) -> bool {
        false
    }
}

#[cfg(not(windows))]
fn open_ui_watch_handle(_pid: u32) -> Result<UiProcessWatch, String> {
    Ok(UiProcessWatch)
}

// ============================================================================
// 命名停止事件（UI 创建并置位，helper 打开并轮询）
// ============================================================================

#[cfg(windows)]
mod event_imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, OpenEventW, SetEvent, EVENT_MODIFY_STATE,
    };

    const SYNCHRONIZE_ACCESS: u32 = 0x0010_0000;

    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// 命名事件句柄（Windows）。`Drop` 关闭句柄。
    pub struct StopEventHandle(HANDLE);

    unsafe impl Send for StopEventHandle {}

    impl StopEventHandle {
        /// UI 侧创建手动复位命名事件（初始未置位）。
        pub fn create(name: &str) -> Result<Self, String> {
            let name_w = wide(OsStr::new(name));
            // SAFETY: 空安全属性、有效宽字符串；失败返回空句柄。
            let handle = unsafe { CreateEventW(null_mut(), 1, 0, name_w.as_ptr()) };
            if handle.is_null() {
                return Err(format!(
                    "CreateEventW 失败（错误码 {}）",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(Self(handle))
        }

        /// helper 侧打开已存在的命名停止事件（仅请求置位 / 等待权限）。
        pub fn open_for_helper(name: &str) -> Result<Self, String> {
            let name_w = wide(OsStr::new(name));
            let access = EVENT_MODIFY_STATE | SYNCHRONIZE_ACCESS;
            // SAFETY: 有效宽字符串，不继承句柄。
            let handle = unsafe { OpenEventW(access, 0, name_w.as_ptr()) };
            if handle.is_null() {
                return Err(format!(
                    "OpenEventW 失败（错误码 {}）",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(Self(handle))
        }

        /// 置位停止事件（手动复位，保持已置位直到关闭）。
        pub fn signal(&self) -> bool {
            // SAFETY: self.0 为有效事件句柄。
            unsafe { SetEvent(self.0) != 0 }
        }

        /// 轮询事件是否已置位。
        pub fn is_signaled(&self) -> bool {
            use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
            use windows_sys::Win32::System::Threading::WaitForSingleObject;
            // SAFETY: self.0 为有效事件句柄。
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for StopEventHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: 句柄仅在此处关闭一次。
                unsafe { CloseHandle(self.0) };
                self.0 = null_mut();
            }
        }
    }
}

#[cfg(not(windows))]
mod event_imp {
    pub struct StopEventHandle;

    impl StopEventHandle {
        pub fn create(_name: &str) -> Result<Self, String> {
            Err("当前平台不支持命名停止事件".to_string())
        }
        pub fn open_for_helper(_name: &str) -> Result<Self, String> {
            Err("当前平台不支持命名停止事件".to_string())
        }
        pub fn signal(&self) -> bool {
            false
        }
        pub fn is_signaled(&self) -> bool {
            false
        }
    }
}

pub use event_imp::StopEventHandle;

// ============================================================================
// 管理器侧：提权启动与状态轮询
// ============================================================================

/// 一次提权核心会话（由进程管理器持有）。
pub struct ElevatedSession {
    paths: HelperPaths,
    stop_event: StopEventHandle,
}

impl ElevatedSession {
    /// 提权核心日志文件路径（`logs/core.log`，helper 以追加方式写入）。
    pub fn log_file(&self) -> &Path {
        &self.paths.log_file
    }

    /// 读取 helper 当前状态（文件尚未出现 / 损坏时为 None）。
    pub fn status(&self) -> Option<HelperStatus> {
        read_status(&self.paths.status_file)
    }

    /// 请求停止并等待 helper 写入终态；返回终态（超时返回 None）。
    pub fn stop_and_wait(&self, timeout: Duration) -> Option<HelperStatus> {
        self.stop_event.signal();
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.status() {
                if status.is_terminal() {
                    return Some(status);
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// helper 启动等待超时（含 UAC 确认后进程启动与核心拉起）。
const HELPER_STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
/// 启动确认轮询步长。
const HELPER_STARTUP_POLL: Duration = Duration::from_millis(100);

/// 通过明确授权（UAC）启动提权 helper 并等待核心进入运行状态。
pub fn launch_elevated_session(
    working_dir: &Path,
    config_path: &Path,
) -> AppResult<ElevatedSession> {
    if !config_path.is_file() {
        return Err(AppError::Tun(
            "运行配置文件不存在，无法启动提权 TUN 核心".to_string(),
        ));
    }
    let paths = HelperPaths::for_working_dir(working_dir);
    fs::create_dir_all(&paths.logs_dir)
        .map_err(|err| AppError::Tun(format!("创建核心日志目录失败：{err}")))?;
    clear_status(&paths.status_file);

    let stop_event_name = generate_stop_event_name();
    let stop_event = StopEventHandle::create(&stop_event_name)
        .map_err(|err| AppError::Tun(format!("创建停止事件失败：{err}")))?;

    let ui_pid = std::process::id();
    let spec = HelperSpec {
        version: SPEC_VERSION,
        working_dir: working_dir.display().to_string(),
        stop_event_name,
        ui_pid,
    };
    let spec_text = serde_json::to_string_pretty(&spec)
        .map_err(|err| AppError::Tun(format!("序列化提权启动参数失败：{err}")))?;
    fs::write(&paths.spec_file, spec_text.as_bytes())
        .map_err(|err| AppError::Tun(format!("写入提权启动参数失败：{err}")))?;

    let exe = std::env::current_exe()
        .map_err(|err| AppError::Tun(format!("解析应用可执行文件路径失败：{err}")))?;
    let params = format!(
        "{HELPER_FLAG} \"{}\"",
        paths.spec_file.display()
    );
    let _helper_pid = elevation::launch_elevated(exe.as_os_str(), OsStr::new(&params))
        .map_err(|err| AppError::Tun(err.message()))?;

    let session = ElevatedSession { paths, stop_event };

    let deadline = Instant::now() + HELPER_STARTUP_TIMEOUT;
    loop {
        if let Some(status) = session.status() {
            if status.is_running() {
                return Ok(session);
            }
            if status.is_terminal() {
                let detail = status
                    .message
                    .unwrap_or_else(|| "提权 TUN 核心启动失败".to_string());
                return Err(AppError::Tun(detail));
            }
        }
        if Instant::now() >= deadline {
            let _ = session.stop_event.signal();
            return Err(AppError::Tun(
                "等待管理员授权的 TUN 核心启动超时：请确认 UAC 授权窗口未被拦截；如已取消，请重新启用 TUN 模式并重试"
                    .to_string(),
            ));
        }
        thread::sleep(HELPER_STARTUP_POLL);
    }
}

/// 读取提权核心日志文件尾部并映射为现有日志查询结果（读取失败不伪造内容）。
pub fn read_log_report(log_path: &Path, limit: u32, secret: Option<&str>) -> MihomoLogsReport {
    let limit = if limit == 0 {
        DEFAULT_QUERY_LIMIT
    } else {
        limit.min(MAX_QUERY_LIMIT)
    };
    let mut report = MihomoLogsReport {
        entries: Vec::new(),
        total_buffered: 0,
        limit,
        log_file_path: Some(log_path.display().to_string()),
        log_file_size_bytes: None,
        log_file_error: None,
        captured_at_ms: now_ms(),
    };

    let metadata = match fs::metadata(log_path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return report,
        Err(err) => {
            report.log_file_error = Some(format!("读取核心日志文件失败：{err}"));
            return report;
        }
    };
    report.log_file_size_bytes = Some(metadata.len());

    // 最多读取末尾 512 KiB，避免超大日志占用内存
    const TAIL_BYTES: u64 = 512 * 1024;
    let mut file = match File::open(log_path) {
        Ok(file) => file,
        Err(err) => {
            report.log_file_error = Some(format!("打开核心日志文件失败：{err}"));
            return report;
        }
    };
    let file_len = metadata.len();
    let start = file_len.saturating_sub(TAIL_BYTES);
    if start > 0 {
        if let Err(err) = file.seek(SeekFrom::Start(start)) {
            report.log_file_error = Some(format!("定位核心日志文件失败：{err}"));
            return report;
        }
    }
    let mut bytes = Vec::new();
    if let Err(err) = file.read_to_end(&mut bytes) {
        report.log_file_error = Some(format!("读取核心日志文件失败：{err}"));
        return report;
    }
    let text = String::from_utf8_lossy(&bytes);
    let secrets: Vec<&str> = secret.into_iter().collect();
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        if start > 0 && lines.is_empty() {
            // 从文件中间截断时，首行可能不完整，跳过以避免展示半行
            continue;
        }
        let clean = redact::sanitize_log_line(raw, &secrets);
        if !clean.is_empty() {
            lines.push(clean);
        }
    }
    let total = lines.len();
    report.total_buffered = total;
    let skip = total.saturating_sub(limit as usize);
    let captured_at = now_ms();
    report.entries = lines
        .into_iter()
        .skip(skip)
        .enumerate()
        .map(|(index, message)| MihomoLogEntry {
            seq: (skip + index + 1) as u64,
            timestamp_ms: captured_at,
            stream: MihomoLogStream::Stdout,
            message,
        })
        .collect();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-elevated-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn helper_spec_round_trips_camel_case() {
        let spec = HelperSpec {
            version: 1,
            working_dir: r"C:\Users\A\AppData\Roaming\com.lanbridge.desktop\mihomo".to_string(),
            stop_event_name: format!("{STOP_EVENT_PREFIX}abcd"),
            ui_pid: 4242,
        };
        let value = serde_json::to_value(&spec).unwrap();
        assert_eq!(value["version"], 1);
        assert_eq!(value["workingDir"], spec.working_dir);
        assert_eq!(value["stopEventName"], spec.stop_event_name);
        assert_eq!(value["uiPid"], 4242);
        let back: HelperSpec = serde_json::from_value(value).unwrap();
        assert_eq!(back, spec);
    }

    #[test]
    fn validates_rejects_bad_version_pid_and_event_name() {
        let base = HelperSpec {
            version: SPEC_VERSION,
            working_dir: r"C:\nonexistent\lanbridge-test".to_string(),
            stop_event_name: format!("{STOP_EVENT_PREFIX}0123"),
            ui_pid: 1,
        };
        let mut bad = base.clone();
        bad.version = 9;
        assert!(validate_helper_spec(&bad).unwrap_err().contains("版本"));
        let mut bad = base.clone();
        bad.ui_pid = 0;
        assert!(validate_helper_spec(&bad).unwrap_err().contains("PID"));
        let mut bad = base.clone();
        bad.stop_event_name = "Global\\Evil".to_string();
        assert!(validate_helper_spec(&bad).unwrap_err().contains("停止事件名"));
        // 不存在的工作目录被拒绝
        assert!(validate_helper_spec(&base).unwrap_err().contains("工作目录"));
    }

    #[test]
    fn status_file_written_and_read_back() {
        let dir = temp_dir("status");
        let path = dir.join("status.json");
        assert!(read_status(&path).is_none());
        let status = HelperStatus {
            state: STATUS_RUNNING.to_string(),
            core_pid: Some(1234),
            exit_code: None,
            message: None,
            updated_at_ms: 1,
        };
        write_status(&path, &status);
        let back = read_status(&path).unwrap();
        assert_eq!(back, status);
        assert!(back.is_running());
        assert!(!back.is_terminal());
        clear_status(&path);
        assert!(read_status(&path).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_report_reads_tail_with_limit_and_sanitizes_secret() {
        let dir = temp_dir("logs");
        let log_path = dir.join("core.log");
        let secret = "0123456789abcdef0123456789abcdef";
        let mut content = String::new();
        for index in 1..=20 {
            content.push_str(&format!("line-{index} secret={secret}\n"));
        }
        fs::write(&log_path, &content).unwrap();
        let report = read_log_report(&log_path, 5, Some(secret));
        assert_eq!(report.entries.len(), 5);
        assert_eq!(report.entries.last().unwrap().seq, 20);
        assert!(report.entries[0].message.contains("line-16"));
        assert!(!report.entries[0].message.contains(secret));
        assert_eq!(report.log_file_error, None);
        assert_eq!(report.log_file_size_bytes, Some(content.len() as u64));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_report_handles_missing_file() {
        let dir = temp_dir("missing");
        let report = read_log_report(&dir.join("core.log"), 0, None);
        assert!(report.entries.is_empty());
        assert_eq!(report.log_file_error, None);
        assert_eq!(report.limit, DEFAULT_QUERY_LIMIT);
        let _ = fs::remove_dir_all(&dir);
    }
}
