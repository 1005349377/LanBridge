//! 将 Mihomo 核心子进程绑定到 Windows Job Object，防止应用被强制结束 / 崩溃后遗留孤儿进程。
//!
//! 原理：
//! - 启动核心前创建匿名 Job Object，并设置 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`；
//! - 每次 `spawn()` 后立即将子进程加入该 Job；
//! - 应用无论正常退出、被 `taskkill /F` 结束还是崩溃，进程退出时内核会关闭其持有的最后一个 Job 句柄，
//!   随即终止 Job 内全部进程（即 Mihomo 核心），不再占用 `7890 / 7891 / 7893 / 9090`；
//! - 正常停止核心仍沿用显式 `kill + wait` 流程，Job 仅作为生命周期兜底。
//!
//! 非 Windows 平台为空操作（首期仅支持 Windows）。

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    /// 持有核心进程所属 Job 的句柄；`Drop` 关闭句柄（若仍有核心进程在 Job 中会被系统终止）。
    pub struct ChildJobGuard {
        job: HANDLE,
    }

    // Windows 句柄是进程级内核对象引用，可安全在线程间移动；由 `MihomoProcessManager` 的互斥锁保护访问。
    unsafe impl Send for ChildJobGuard {}

    impl ChildJobGuard {
        /// 创建匿名 Job 并启用「最后一个句柄关闭即终止 Job 内进程」限制。
        pub fn create() -> Result<Self, String> {
            // SAFETY: 传入空安全属性与匿名名称创建无名称 Job，失败返回空句柄。
            let job = unsafe { CreateJobObjectW(null(), null()) };
            if job.is_null() {
                return Err(format!(
                    "CreateJobObjectW 失败（错误码 {}）",
                    std::io::Error::last_os_error()
                ));
            }

            // SAFETY: JOBOBJECT_EXTENDED_LIMIT_INFORMATION 为 POD，全零初始化合法。
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: 结构体类型与长度与 JobObjectExtendedLimitInformation 对应。
            let ok = unsafe {
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                let err = std::io::Error::last_os_error();
                // SAFETY: job 为有效句柄，此处关闭避免泄漏。
                unsafe { CloseHandle(job) };
                return Err(format!("SetInformationJobObject 失败（错误码 {err}）"));
            }
            Ok(Self { job })
        }

        /// 将指定 PID 的进程加入 Job（需要 `PROCESS_SET_QUOTA | PROCESS_TERMINATE` 权限）。
        pub fn assign(&mut self, pid: u32) -> Result<(), String> {
            // SAFETY: 打开目标进程，失败返回空句柄。
            let process = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
            if process.is_null() {
                return Err(format!(
                    "OpenProcess 失败（PID {pid}，错误码 {}）",
                    std::io::Error::last_os_error()
                ));
            }
            // SAFETY: 两个句柄均有效且属于当前进程。
            let ok = unsafe { AssignProcessToJobObject(self.job, process) };
            let fail = if ok == 0 {
                Some(std::io::Error::last_os_error())
            } else {
                None
            };
            // SAFETY: process 为 OpenProcess 返回的有效句柄。
            unsafe { CloseHandle(process) };
            match fail {
                Some(err) => Err(format!(
                    "AssignProcessToJobObject 失败（PID {pid}，错误码 {err}）"
                )),
                None => Ok(()),
            }
        }
    }

    impl Drop for ChildJobGuard {
        fn drop(&mut self) {
            if !self.job.is_null() {
                // SAFETY: job 由 create 返回且只在此处关闭一次。
                unsafe { CloseHandle(self.job) };
                self.job = null_mut();
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    /// 非 Windows 平台占位：不提供 Job 语义。
    pub struct ChildJobGuard;

    impl ChildJobGuard {
        pub fn create() -> Result<Self, String> {
            Ok(Self)
        }

        pub fn assign(&mut self, _pid: u32) -> Result<(), String> {
            Ok(())
        }
    }
}

pub use imp::ChildJobGuard;

#[cfg(all(test, windows))]
mod tests {
    use super::ChildJobGuard;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// 启动一个不主动退出的真实系统进程（`ping` 约 30 秒）作为被守护目标。
    fn spawn_long_running_child() -> Child {
        Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .expect("启动 ping 子进程失败")
    }

    fn wait_exit(child: &mut Child, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if child.try_wait().ok().flatten().is_some() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn closing_job_handle_terminates_assigned_child() {
        let mut guard = ChildJobGuard::create().expect("创建 Job Object 失败");
        let mut child = spawn_long_running_child();
        let pid = child.id();
        guard.assign(pid).expect("将子进程加入 Job 失败");

        // 加入 Job 后子进程应继续运行
        thread::sleep(Duration::from_millis(300));
        assert!(
            child.try_wait().expect("try_wait 失败").is_none(),
            "被守护子进程在 Job 句柄关闭前应保持运行"
        );

        // 关闭唯一 Job 句柄：等价于应用进程被强制结束时内核关闭句柄
        drop(guard);

        let exited = wait_exit(&mut child, Duration::from_secs(5));
        if !exited {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert!(exited, "Job 句柄关闭后子进程应被系统终止（KILL_ON_JOB_CLOSE）");
    }

    #[test]
    fn assigning_invalid_pid_reports_error() {
        let mut guard = ChildJobGuard::create().expect("创建 Job Object 失败");
        assert!(
            guard.assign(u32::MAX).is_err(),
            "不存在的 PID 应返回可读错误"
        );
    }
}
