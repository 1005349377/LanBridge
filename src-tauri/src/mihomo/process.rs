//! Mihomo 进程生命周期管理（启动 / 停止 / 状态 / 异常退出记录）。
//!
//! 设计要点：
//! - 进程以 `CREATE_NO_WINDOW` 启动（`binary::hidden_command`），不弹控制台；
//! - 启动前依次校验二进制、写入运行配置、真实检查端口；
//! - stdout / stderr 由独立读取线程持续排空（防止管道写满阻塞子进程），
//!   经 `security::redact` 统一脱敏后写入内存环形缓冲并落盘（`mihomo/logs/core.log`），
//!   最近日志随退出信息返回；
//! - 后台监控线程轮询子进程：非用户停止导致的退出记录为 `unexpected = true`，
//!   附带退出码与脱敏日志片段；
//! - 应用退出或管理器 Drop 时终止子进程，避免孤儿进程；
//! - 任何返回值、错误信息均不包含 Controller Secret。

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::mihomo::job::ChildJobGuard;
use crate::mihomo::logs::{self, LogStore};
use crate::mihomo::{binary, config, ports};
use crate::models::mihomo::{
    MihomoExitInfo, MihomoLogStream, MihomoLogsReport, MihomoPorts, MihomoStatus,
};
use crate::security::redact;

/// 运行中轮询间隔
const RUNNING_POLL_INTERVAL: Duration = Duration::from_millis(200);
/// 空闲轮询间隔
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(500);
/// 启动后存活确认窗口
const STARTUP_GRACE: Duration = Duration::from_millis(500);
/// 启动确认轮询步长
const STARTUP_STEP: Duration = Duration::from_millis(50);
/// 退出信息附带的最近日志条数
const RECENT_LOG_LIMIT: usize = 8;

/// 进程管理器：作为 Tauri 托管状态在应用生命周期内唯一存在。
pub struct MihomoProcessManager {
    inner: Arc<Mutex<Inner>>,
}

struct Inner {
    child: Option<Child>,
    pid: Option<u32>,
    started_at: Option<Instant>,
    started_at_ms: Option<u64>,
    working_dir: Option<PathBuf>,
    config_path: Option<PathBuf>,
    /// 运行期间持有的 Controller Secret：用于日志脱敏与 Rust 内部 Controller API 鉴权，
    /// 退出即清空，不返回给前端
    secret: Option<String>,
    controller_listen: String,
    /// 内存环形缓冲 + 落盘日志（两个读取线程共享）
    logs: Arc<Mutex<LogStore>>,
    reader_threads: Vec<JoinHandle<()>>,
    last_exit: Option<MihomoExitInfo>,
    monitor_started: bool,
    /// Windows Job Object（KILL_ON_JOB_CLOSE）：应用被强制结束 / 崩溃时由内核终止核心子进程
    job: Option<ChildJobGuard>,
}

fn lock_inner(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn lock_logs(logs: &Mutex<LogStore>) -> MutexGuard<'_, LogStore> {
    logs.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl MihomoProcessManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                child: None,
                pid: None,
                started_at: None,
                started_at_ms: None,
                working_dir: None,
                config_path: None,
                secret: None,
                controller_listen: format!("127.0.0.1:{}", MihomoPorts::default().controller),
                logs: Arc::new(Mutex::new(LogStore::new(
                    logs::MAX_BUFFER_LINES,
                    logs::MAX_LOG_FILE_BYTES,
                ))),
                reader_threads: Vec::new(),
                last_exit: None,
                monitor_started: false,
                job: None,
            })),
        }
    }

    /// 启动 Mihomo 进程。
    ///
    /// 步骤：核心二进制校验 → 写入运行配置 → 真实端口检查 → 隐藏窗口启动 →
    /// 短暂存活确认（立即退出则返回带日志片段的错误）。
    pub fn start(&self, working_dir: PathBuf, ports: &MihomoPorts) -> AppResult<MihomoStatus> {
        let mut inner = lock_inner(&self.inner);

        if let Some(pid) = inner.pid {
            return Err(AppError::Internal(format!(
                "Mihomo 核心已在运行（PID {pid}），请先停止后再启动"
            )));
        }

        // 1. 核心二进制就绪校验（缓存结果；校验失败不执行该文件）
        let core = binary::inspect_core();
        if !core.available {
            return Err(AppError::Internal(format!(
                "Mihomo 核心未就绪，无法启动：{}",
                core.message.unwrap_or_else(|| "未知原因".to_string())
            )));
        }
        let binary_path = binary::resolve_binary_path()
            .ok_or_else(|| AppError::Internal("未找到 Mihomo 核心二进制文件".to_string()))?;

        // 2. 确保运行配置存在（已有配置——含启用配置合并结果——原样复用；缺失时写入最小托管配置）
        let config_outcome = config::ensure_runtime_config(&working_dir, ports)
            .map_err(|err| AppError::Internal(format!("写入 Mihomo 运行配置失败：{err}")))?;
        let secret = config::read_secret(&working_dir);

        // 3. 端口检查（真实 bind 探测；失败时给出逐项原因）
        let port_report = ports::check_ports(ports);
        if !port_report.all_available {
            let reasons: Vec<String> = port_report
                .items
                .iter()
                .filter(|item| !item.available)
                .map(|item| {
                    item.message
                        .clone()
                        .unwrap_or_else(|| format!("端口 {} 不可用", item.port))
                })
                .collect();
            return Err(AppError::Internal(format!(
                "端口检查未通过，无法启动 Mihomo：{}",
                reasons.join("；")
            )));
        }

        // 4. 启动子进程（隐藏控制台；stdout/stderr 用管道捕获）
        let dir_arg = working_dir.to_string_lossy().into_owned();
        let config_arg = config_outcome.path.to_string_lossy().into_owned();
        let mut command = binary::hidden_command(
            &binary_path,
            &["-d", dir_arg.as_str(), "-f", config_arg.as_str()],
        );
        command.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = command.spawn().map_err(|err| {
            AppError::Internal(format!("启动 Mihomo 进程失败：{err}"))
        })?;
        let pid = child.id();

        // 4.1 尽早把核心进程加入 Job Object：此后即使应用被强制结束 / 崩溃，内核也会随最后一个
        // Job 句柄关闭而终止核心进程，避免孤儿进程继续占用端口（失败仅记录，不阻断启动）
        if inner.job.is_none() {
            match ChildJobGuard::create() {
                Ok(job) => inner.job = Some(job),
                Err(err) => eprintln!(
                    "[lanbridge] 创建核心进程 Job Object 失败（强制结束应用时可能遗留核心进程）：{err}"
                ),
            }
        }
        if let Some(job) = inner.job.as_mut() {
            if let Err(err) = job.assign(pid) {
                eprintln!(
                    "[lanbridge] 将核心进程（PID {pid}）绑定到 Job Object 失败（强制结束应用时可能遗留核心进程）：{err}"
                );
            }
        }

        // 5. 读取线程：持续排空管道，脱敏后写入内存缓冲并落盘
        lock_logs(&inner.logs).prepare_for_run(&working_dir);
        let mut reader_threads = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            reader_threads.push(spawn_reader(
                "mihomo-stdout",
                stdout,
                MihomoLogStream::Stdout,
                Arc::clone(&inner.logs),
                secret.clone(),
            ));
        }
        if let Some(stderr) = child.stderr.take() {
            reader_threads.push(spawn_reader(
                "mihomo-stderr",
                stderr,
                MihomoLogStream::Stderr,
                Arc::clone(&inner.logs),
                secret.clone(),
            ));
        }

        inner.child = Some(child);
        inner.pid = Some(pid);
        // 新一次运行开始，清空上一次退出记录（启动失败时不改动历史记录）
        inner.last_exit = None;
        inner.started_at = Some(Instant::now());
        inner.started_at_ms = Some(now_ms());
        inner.working_dir = Some(working_dir);
        inner.config_path = Some(config_outcome.path);
        inner.secret = secret;
        inner.reader_threads = reader_threads;
        inner.controller_listen = format!("127.0.0.1:{}", ports.controller);

        if !inner.monitor_started {
            inner.monitor_started = spawn_monitor(Arc::clone(&self.inner));
        }

        // 6. 启动确认：若进程在很短时间内就退出，立即返回可读错误
        let deadline = Instant::now() + STARTUP_GRACE;
        loop {
            let exited = inner
                .child
                .as_mut()
                .and_then(|child| child.try_wait().ok().flatten());
            if let Some(status) = exited {
                let info = finish_process(&mut inner, Some(status), true, None);
                return Err(AppError::Internal(format!(
                    "Mihomo 启动后立即退出：{}",
                    info.message
                )));
            }
            if Instant::now() >= deadline {
                break;
            }
            thread::sleep(STARTUP_STEP);
        }

        Ok(snapshot(&inner))
    }

    /// 停止 Mihomo 进程（终止并等待退出）。未运行时幂等返回当前状态。
    pub fn stop(&self) -> AppResult<MihomoStatus> {
        let mut inner = lock_inner(&self.inner);
        let Some(mut child) = inner.child.take() else {
            return Ok(snapshot(&inner));
        };

        let pid = child.id();
        // 先尝试终止；若进程恰好已自行退出，kill 会报错但 wait 仍能拿到退出状态
        let _ = child.kill();
        let wait_result = child.wait();

        match wait_result {
            Ok(status) => {
                finish_process(
                    &mut inner,
                    Some(status),
                    false,
                    Some(format!("已手动停止 Mihomo 核心（PID {pid}）")),
                );
            }
            Err(err) => {
                finish_process(
                    &mut inner,
                    None,
                    false,
                    Some(format!(
                        "已请求停止 Mihomo 核心（PID {pid}），但等待退出时出错：{err}"
                    )),
                );
            }
        }

        Ok(snapshot(&inner))
    }

    /// 返回当前状态；顺带检查一次子进程是否已退出，缩短状态滞后。
    pub fn status(&self) -> MihomoStatus {
        let mut inner = lock_inner(&self.inner);
        poll_exit(&mut inner);
        snapshot(&inner)
    }

    /// 查询本次会话采集到的核心日志（最近的 `limit` 条）及落盘信息。
    pub fn logs(&self, limit: u32) -> MihomoLogsReport {
        let logs = {
            let inner = lock_inner(&self.inner);
            Arc::clone(&inner.logs)
        };
        let report = lock_logs(&logs).report(limit);
        report
    }

    /// 供 Rust 内部 Controller 客户端使用：返回监听地址与运行期 Secret。
    ///
    /// 仅限本 crate 使用，**不得**放入任何 IPC 返回值；未运行或已退出时 Secret 为 `None`。
    pub(crate) fn controller_credentials(&self) -> (String, Option<String>) {
        let inner = lock_inner(&self.inner);
        (inner.controller_listen.clone(), inner.secret.clone())
    }

    /// 应用退出时清理子进程（避免孤儿进程）。
    pub fn shutdown(&self) {
        let mut inner = lock_inner(&self.inner);
        let Some(mut child) = inner.child.take() else {
            return;
        };
        let pid = child.id();
        let _ = child.kill();
        let wait_result = child.wait();
        let message = format!("应用退出，已停止 Mihomo 核心（PID {pid}）");
        match wait_result {
            Ok(status) => {
                finish_process(&mut inner, Some(status), false, Some(message));
            }
            Err(_) => {
                finish_process(&mut inner, None, false, Some(message));
            }
        }
    }
}

impl Default for MihomoProcessManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for MihomoProcessManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn snapshot(inner: &Inner) -> MihomoStatus {
    let running = inner.child.is_some();
    MihomoStatus {
        running,
        pid: if running { inner.pid } else { None },
        started_at_ms: if running { inner.started_at_ms } else { None },
        uptime_secs: if running {
            inner.started_at.map(|started| started.elapsed().as_secs())
        } else {
            None
        },
        working_dir: inner
            .working_dir
            .as_ref()
            .map(|path| path.display().to_string()),
        config_path: inner
            .config_path
            .as_ref()
            .map(|path| path.display().to_string()),
        controller_listen: inner.controller_listen.clone(),
        last_exit: inner.last_exit.clone(),
    }
}

fn spawn_reader<R: Read + Send + 'static>(
    name: &str,
    reader: R,
    stream: MihomoLogStream,
    logs: Arc<Mutex<LogStore>>,
    secret: Option<String>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            let secrets: Vec<&str> = secret.as_deref().into_iter().collect();
            let buffered = BufReader::new(reader);
            for line in buffered.lines() {
                let Ok(raw) = line else { break };
                let clean = redact::sanitize_log_line(&raw, &secrets);
                if clean.is_empty() {
                    continue;
                }
                lock_logs(&logs).record(stream, clean);
            }
        })
        .expect("启动 Mihomo 输出读取线程失败")
}

/// 启动后台监控线程，轮询子进程退出并记录意外退出信息。
fn spawn_monitor(inner: Arc<Mutex<Inner>>) -> bool {
    thread::Builder::new()
        .name("mihomo-monitor".to_string())
        .spawn(move || loop {
            let (had_child, still_running) = {
                let mut guard = lock_inner(&inner);
                let had = guard.child.is_some();
                if had {
                    poll_exit(&mut guard);
                }
                (had, guard.child.is_some())
            };
            let interval = if had_child && still_running {
                RUNNING_POLL_INTERVAL
            } else {
                IDLE_POLL_INTERVAL
            };
            thread::sleep(interval);
        })
        .is_ok()
}

/// 非阻塞检查子进程是否已退出；若已退出则按「意外退出」收尾。
fn poll_exit(inner: &mut Inner) {
    if inner.child.is_none() {
        return;
    }
    let exited = inner
        .child
        .as_mut()
        .and_then(|child| child.try_wait().ok().flatten());
    if let Some(status) = exited {
        finish_process(inner, Some(status), true, None);
    }
}

/// 收尾一次进程退出：结束读取线程、收集日志片段、写入 `last_exit` 并清理运行字段。
fn finish_process(
    inner: &mut Inner,
    status: Option<ExitStatus>,
    unexpected: bool,
    message_override: Option<String>,
) -> MihomoExitInfo {
    inner.child = None;

    let handles = std::mem::take(&mut inner.reader_threads);
    for handle in handles {
        let _ = handle.join();
    }

    let recent_logs = lock_logs(&inner.logs).tail_texts(RECENT_LOG_LIMIT);
    let exit_code = status.and_then(|status| status.code());

    let message = match message_override {
        Some(message) => message,
        None => {
            let base = match exit_code {
                Some(code) => format!("Mihomo 进程意外退出（退出码 {code}）"),
                None => "Mihomo 进程意外退出（被系统强制终止）".to_string(),
            };
            match recent_logs.iter().rev().find(|line| !line.trim().is_empty()) {
                Some(last) => format!("{base}；最后日志：{}", redact::truncate_chars(last, 240)),
                None => base,
            }
        }
    };

    let info = MihomoExitInfo {
        timestamp_ms: now_ms(),
        exit_code,
        unexpected,
        message,
        recent_logs,
    };

    inner.pid = None;
    inner.started_at = None;
    inner.started_at_ms = None;
    inner.secret = None;
    inner.last_exit = Some(info.clone());
    info
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::net::{SocketAddrV4, TcpListener, TcpStream};
    use std::path::Path;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-process-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 申请 4 个当前空闲的本地端口并释放，尽量降低与默认端口/其他测试冲突的概率。
    fn free_ports() -> MihomoPorts {
        let mut listeners = Vec::new();
        let mut chosen = Vec::new();
        for _ in 0..4 {
            let listener = TcpListener::bind(SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 0))
                .expect("申请临时端口失败");
            chosen.push(listener.local_addr().unwrap().port());
            listeners.push(listener);
        }
        drop(listeners);
        MihomoPorts {
            http: chosen[0],
            socks: chosen[1],
            mixed: chosen[2],
            controller: chosen[3],
        }
    }

    fn tcp_open(port: u16) -> bool {
        let addr = SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, port);
        TcpStream::connect_timeout(&addr.into(), Duration::from_millis(250)).is_ok()
    }

    fn wait_tcp(port: u16, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if tcp_open(port) {
                return true;
            }
            thread::sleep(Duration::from_millis(80));
        }
        false
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn starts_real_mihomo_and_stops_it() {
        let dir = unique_temp_dir("start-stop");
        let ports = free_ports();
        let manager = MihomoProcessManager::new();

        let status = manager.start(dir.clone(), &ports).expect("启动 Mihomo 失败");
        assert!(status.running, "启动后应处于运行状态");
        assert!(status.pid.is_some(), "运行中应有 PID");
        assert_eq!(status.uptime_secs, Some(0));
        assert_eq!(status.controller_listen, format!("127.0.0.1:{}", ports.controller));
        assert!(status.last_exit.is_none());

        assert!(
            wait_tcp(ports.controller, Duration::from_secs(8)),
            "Controller 端口未在预期时间内监听（Mihomo 可能未真正启动）"
        );

        let running = manager.status();
        assert!(running.running);
        assert!(running.uptime_secs.is_some());
        assert_eq!(
            running.working_dir.as_deref(),
            Some(dir.display().to_string().as_str())
        );
        let config_path = running.config_path.clone().expect("应记录配置路径");
        assert!(config_path.ends_with("config.yaml"), "配置路径异常: {config_path}");

        let stopped = manager.stop().expect("停止 Mihomo 失败");
        assert!(!stopped.running);
        assert!(stopped.pid.is_none());
        let exit = stopped.last_exit.expect("停止后应有退出记录");
        assert!(!exit.unexpected, "手动停止不应标记为意外退出");
        assert!(exit.message.contains("手动停止"), "message: {}", exit.message);
        assert!(exit.exit_code.is_some(), "应记录到退出码");

        // 端口应已释放
        thread::sleep(Duration::from_millis(300));
        assert!(!tcp_open(ports.controller), "停止后 Controller 端口仍可连接");

        cleanup(&dir);
    }

    #[test]
    fn records_unexpected_exit_with_sanitized_logs() {
        let dir = unique_temp_dir("unexpected");
        let ports = free_ports();
        let manager = MihomoProcessManager::new();

        let status = manager.start(dir.clone(), &ports).expect("启动 Mihomo 失败");
        let pid = status.pid.expect("应有 PID");
        assert!(wait_tcp(ports.controller, Duration::from_secs(8)));
        let secret = config::read_secret(&dir).expect("配置中应有 Secret");

        // 模拟崩溃/被外部结束（taskkill 强制终止）
        let output = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output()
            .expect("调用 taskkill 失败");
        assert!(
            output.status.success(),
            "taskkill 失败：{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        // 状态应在轮询周期内更新为未运行，并记录意外退出
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut current = manager.status();
        while Instant::now() < deadline {
            if !current.running && current.last_exit.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
            current = manager.status();
        }

        assert!(!current.running, "进程结束后状态应为未运行");
        let exit = current.last_exit.expect("应记录退出信息");
        assert!(exit.unexpected, "外部结束应标记为意外退出");
        assert!(exit.message.contains("意外退出"), "message: {}", exit.message);
        assert!(
            exit.exit_code.is_some(),
            "意外退出应包含退出码"
        );
        assert!(
            !exit.recent_logs.is_empty(),
            "应采集到 Mihomo 输出日志片段（stdout/stderr）"
        );
        for line in &exit.recent_logs {
            assert!(
                !line.contains(&secret),
                "日志片段泄露了 Controller Secret: {line}"
            );
            assert!(!line.contains('\u{1b}'), "日志应去除 ANSI 序列: {line}");
        }

        cleanup(&dir);
    }

    #[test]
    fn rejects_start_when_port_is_occupied() {
        let dir = unique_temp_dir("port-busy");
        let mut ports = free_ports();
        let blocker = TcpListener::bind(SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        ports.mixed = blocker.local_addr().unwrap().port();

        let manager = MihomoProcessManager::new();
        let err = manager
            .start(dir.clone(), &ports)
            .expect_err("端口被占用时应拒绝启动");
        let text = err.to_string();
        assert!(text.contains("端口"), "错误信息应说明端口问题: {text}");
        assert!(text.contains("占用"), "错误信息应说明被占用: {text}");

        let status = manager.status();
        assert!(!status.running);
        assert!(status.last_exit.is_none(), "未真正启动不应产生退出记录");

        drop(blocker);
        cleanup(&dir);
    }

    #[test]
    fn rejects_second_start_and_allows_restart_after_stop() {
        let dir = unique_temp_dir("restart");
        let ports = free_ports();
        let manager = MihomoProcessManager::new();

        let first = manager.start(dir.clone(), &ports).expect("首次启动失败");
        assert!(first.running);

        let err = manager
            .start(dir.clone(), &ports)
            .expect_err("运行中再次启动应失败");
        assert!(err.to_string().contains("已在运行"), "错误信息异常: {err}");

        manager.stop().expect("停止失败");
        assert!(!manager.status().running);

        let second = manager.start(dir.clone(), &ports).expect("停止后重新启动失败");
        assert!(second.running);
        assert!(second.last_exit.is_none(), "重新启动应清空本次运行的状态");
        manager.stop().expect("第二次停止失败");

        cleanup(&dir);
    }

    #[test]
    fn collects_and_persists_real_mihomo_logs() {
        let dir = unique_temp_dir("logs");
        let ports = free_ports();
        let manager = MihomoProcessManager::new();

        manager.start(dir.clone(), &ports).expect("启动 Mihomo 失败");
        let secret = config::read_secret(&dir).expect("配置中应有 Secret");
        assert!(wait_tcp(ports.controller, Duration::from_secs(8)));

        // 等待读取线程采集到至少一条日志
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut report = manager.logs(100);
        while report.entries.is_empty() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
            report = manager.logs(100);
        }
        assert!(!report.entries.is_empty(), "应采集到真实核心日志");
        assert_eq!(report.limit, 100);
        assert_eq!(report.total_buffered, report.entries.len());
        assert!(report.log_file_error.is_none(), "不应有落盘错误");

        let log_path = report.log_file_path.clone().expect("应记录日志文件路径");
        assert!(
            log_path.replace('\\', "/").ends_with("logs/core.log"),
            "日志路径异常: {log_path}"
        );
        for entry in &report.entries {
            assert!(entry.seq >= 1);
            assert!(entry.timestamp_ms > 0);
            assert!(
                !entry.message.contains(&secret),
                "日志条目泄露 Secret: {}",
                entry.message
            );
            assert!(!entry.message.contains('\u{1b}'), "日志应去除 ANSI 序列");
        }

        // 单条查询上限生效
        let limited = manager.logs(1);
        assert_eq!(limited.limit, 1);
        assert_eq!(limited.entries.len(), 1);
        assert!(limited.total_buffered >= 1);

        manager.stop().expect("停止 Mihomo 失败");

        // 读取线程已结束，落盘文件内容完整可读且已脱敏
        let content = fs::read_to_string(&log_path).expect("读取核心日志文件失败");
        assert!(!content.trim().is_empty(), "日志文件不应为空");
        assert!(!content.contains(&secret), "日志文件泄露 Secret");
        assert!(!content.contains('\u{1b}'), "日志文件应去除 ANSI 序列");

        // 停止后内存缓冲仍可查询，便于界面回看本次运行日志
        let after_stop = manager.logs(100);
        assert!(!after_stop.entries.is_empty());
        assert_eq!(
            after_stop.log_file_path.as_deref(),
            Some(log_path.as_str())
        );

        cleanup(&dir);
    }
}
