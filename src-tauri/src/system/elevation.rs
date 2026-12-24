//! Windows 权限检查与明确授权的最小权限提权启动（P3-004）。
//!
//! 约定：
//! - UI 进程不要求管理员权限；仅 TUN 核心宿主（`lanbridge.exe --lanbridge-tun-helper`）
//!   在用户确认 UAC 后以提权令牌启动；
//! - 使用 `ShellExecuteExW("runas")` 触发系统标准授权，取消（ERROR_CANCELLED）返回独立错误，
//!   由调用方转换为可读提示；不静默降级、不伪造授权成功。

/// 提权启动失败原因。
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // Unsupported 在非 Windows 构建中使用
pub enum ElevationError {
    /// 用户在 UAC 对话框中取消授权
    Cancelled,
    /// 当前平台不支持
    Unsupported,
    /// 其他启动失败（包含系统错误码，不含敏感信息）
    Failed(String),
}

impl ElevationError {
    pub fn message(&self) -> String {
        match self {
            Self::Cancelled => {
                "已取消管理员授权；TUN 模式未启用，原网络配置保持不变".to_string()
            }
            Self::Unsupported => "当前平台不支持提权启动 TUN 核心".to_string(),
            Self::Failed(detail) => format!("请求管理员授权失败：{detail}"),
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetProcessId, OpenProcessToken,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use super::ElevationError;

    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// 当前进程是否以管理员（提权）令牌运行。
    pub fn is_elevated() -> bool {
        // SAFETY: 获取当前进程伪句柄，不需要关闭。
        let process = unsafe { GetCurrentProcess() };
        let mut token = null_mut();
        // SAFETY: process 为有效伪句柄，token 指向可写局部变量。
        let ok = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) };
        if ok == 0 || token.is_null() {
            return false;
        }
        // SAFETY: TOKEN_ELEVATION 为 POD，零初始化合法。
        let mut elevation: TOKEN_ELEVATION = unsafe { zeroed() };
        let mut returned = 0u32;
        // SAFETY: token 由 OpenProcessToken 返回且未关闭；缓冲区大小与类型匹配。
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut TOKEN_ELEVATION as *mut core::ffi::c_void,
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut returned,
            )
        };
        // SAFETY: token 为有效句柄，此处关闭。
        unsafe { CloseHandle(token) };
        ok != 0 && elevation.TokenIsElevated != 0
    }

    /// 以 `runas` 动词启动当前可执行文件并传入参数；成功返回子进程 PID。
    pub fn launch_elevated(exe: &OsStr, params: &OsStr) -> Result<Option<u32>, ElevationError> {
        let verb = wide(OsStr::new("runas"));
        let file = wide(exe);
        let parameters = wide(params);

        // SAFETY: SHELLEXECUTEINFOW 为 POD，零初始化后按文档设置 cbSize 与掩码。
        let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        info.lpDirectory = null();
        info.nShow = SW_HIDE as i32;

        // SAFETY: info 字段指向在本函数期间存活的宽字符串缓冲区。
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            // SAFETY: 读取调用线程的 last error。
            let code = unsafe { GetLastError() };
            if code == ERROR_CANCELLED {
                return Err(ElevationError::Cancelled);
            }
            return Err(ElevationError::Failed(format!(
                "系统未完成管理员授权（错误码 {code}）"
            )));
        }

        let pid = if info.hProcess.is_null() {
            None
        } else {
            // SAFETY: hProcess 为 ShellExecuteExW 返回的有效句柄。
            let pid = unsafe { GetProcessId(info.hProcess) };
            // SAFETY: 句柄不再使用，关闭避免泄漏。
            unsafe { CloseHandle(info.hProcess) };
            (pid != 0).then_some(pid)
        };
        Ok(pid)
    }
}

#[cfg(not(windows))]
mod imp {
    use std::ffi::OsStr;

    use super::ElevationError;

    pub fn is_elevated() -> bool {
        false
    }

    pub fn launch_elevated(_exe: &OsStr, _params: &OsStr) -> Result<Option<u32>, ElevationError> {
        Err(ElevationError::Unsupported)
    }
}

pub use imp::{is_elevated, launch_elevated};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_message_is_actionable() {
        let message = ElevationError::Cancelled.message();
        assert!(message.contains("取消"));
        assert!(message.contains("TUN"));
    }

    #[test]
    fn failure_message_includes_detail() {
        let message = ElevationError::Failed("错误码 5".to_string()).message();
        assert!(message.contains("错误码 5"));
    }
}
