//! 诊断信息导出（P3-007-A）：只读收集现有状态并生成脱敏后的纯文本报告（不落盘）。
//!
//! 设计要点：
//! - 报告由纯函数 [`render_diagnostics`] 按字段白名单渲染（不序列化内部模型，防止未来新增字段泄露）；
//! - 所有自由文本字段先经 [`sanitize_log_line`] 单行化脱敏；路径再把用户目录前缀替换为
//!   `%USERPROFILE%`（ASCII 大小写不敏感）；
//! - 输出不包含配置 / 规则原文、DNS 服务器地址与策略服务器列表、订阅 URL、凭据、Controller Secret、
//!   系统代理原始注册表值、自动启动命令路径或日志文件全文；`[DNS 诊断]` 仅输出用户主动诊断的
//!   域名、记录类型、答案摘要、命中策略模式（不含服务器地址）与 Fake-IP 判定；
//! - 生成过程只调用只读查询与文件读取，不修改配置、规则、备份或核心 / 系统代理状态。

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use crate::basic::service::BasicSettingsManager;
use crate::commands;
use crate::compat::{self, CURRENT_DATA_VERSION, MAX_MIGRATION_BACKUPS};
use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::crash;
use crate::database::Database;
use crate::dns::diagnose::DnsDiagnosisStore;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::app_info::{AppInfo, BackendHealth};
use crate::models::basic::{BasicSettingsState, CloseBehavior};
use crate::models::crash::CrashLogReport;
use crate::models::dns::{DnsDiagnosisReport, DnsDiagSource, DnsState};
use crate::models::maintenance::DiagnosticsExport;
use crate::models::mihomo::{
    MihomoCoreInfo, MihomoCoreStatus, MihomoLogStream, MihomoLogsReport, MihomoRuntimeStatus,
    MihomoStatus, PortCheckReport, PortRole,
};
use crate::models::profile::ProfileSummary;
use crate::models::rule::RulesState;
use crate::models::system::SystemProxyStatus;
use crate::models::tray::TraySnapshot;
use crate::models::tun::TunState;
use crate::profiles::backup::MAX_BACKUPS;
use crate::security::redact::{self, sanitize_log_line};
use crate::system::tray::TrayState;
use crate::tun::service::TunNoticeState;

use super::{
    format_utc, format_utc_compact, DIAGNOSTIC_CRASH_LIMIT, DIAGNOSTIC_FORMAT_VERSION,
    DIAGNOSTIC_LOG_LIMIT, MAX_CONFIG_VERSIONS,
};

/// 渲染诊断报告所需的全部只读输入（不包含配置 / 规则原文、DNS 明细或凭据）。
#[derive(Debug, Clone)]
pub struct DiagnosticsInput {
    pub app_info: AppInfo,
    pub backend_health: BackendHealth,
    pub data_dir: PathBuf,
    pub schema_version: i64,
    /// 数据版本标记中的 `dataVersion`（P5-005；标记缺失 / 无法读取时为 0）
    pub data_version: u32,
    /// 当前保留的迁移前备份数量（P5-005）
    pub migration_backup_count: usize,
    pub config_version_count: usize,
    pub max_config_versions: usize,
    pub runtime_backup_count: usize,
    pub core_info: MihomoCoreInfo,
    pub ports: PortCheckReport,
    pub core_status: MihomoStatus,
    pub runtime: MihomoRuntimeStatus,
    pub logs: MihomoLogsReport,
    pub system_proxy: SystemProxyStatus,
    pub tun: TunState,
    pub dns: DnsState,
    /// 本次会话最近一次 DNS 诊断结果（未执行时为 None；不含 Secret / 完整配置）
    pub dns_diagnosis: Option<DnsDiagnosisReport>,
    pub rules: RulesState,
    pub profiles: Vec<ProfileSummary>,
    pub basic: BasicSettingsState,
    pub tray: TraySnapshot,
    /// 崩溃与稳定性记录摘要（P5-004；只含脱敏摘要与最近若干条，见 `DIAGNOSTIC_CRASH_LIMIT`）
    pub crash_log: CrashLogReport,
    pub generated_at_ms: u64,
}

/// 诊断文件名 `lanbridge-diagnostics-<UTC yyMMdd-HHmmss>.txt`。
pub fn diagnostics_file_name(generated_at_ms: u64) -> String {
    format!(
        "lanbridge-diagnostics-{}.txt",
        format_utc_compact(generated_at_ms)
    )
}

/// 只读收集当前状态并生成诊断报告（不写盘、不改配置）。
pub async fn export_diagnostics(app: &AppHandle) -> AppResult<DiagnosticsExport> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|err| AppError::Internal(format!("无法解析应用数据目录：{err}")))?;
    let paths = super::MaintenancePaths::new(data_dir.clone());

    let app_info = commands::app::get_app_info();
    let backend_health = commands::app::get_backend_health()?;
    let core_info = commands::mihomo::get_mihomo_core_info();
    let ports = commands::mihomo::check_mihomo_ports();
    let core_status = commands::mihomo::get_mihomo_status(app.state::<MihomoProcessManager>());
    let logs = commands::mihomo::get_mihomo_logs(
        Some(DIAGNOSTIC_LOG_LIMIT),
        app.state::<MihomoProcessManager>(),
    );
    let dns = commands::dns::get_dns_state(
        app.clone(),
        app.state::<Database>(),
        app.state::<MihomoProcessManager>(),
    )?;
    let rules = commands::rules::get_rules_state(
        app.clone(),
        app.state::<Database>(),
        app.state::<MihomoProcessManager>(),
    )?;
    let basic = commands::basic::get_basic_settings_state(
        app.state::<BasicSettingsManager>(),
        app.state::<TrayState>(),
    )?;
    let profiles = commands::profiles::list_profiles(app.state::<Database>())?;
    let dns_diagnosis = app.state::<DnsDiagnosisStore>().latest();
    let runtime_backup_count = commands::profiles::list_config_backups(app.clone())?.len();
    let schema_version = app.state::<Database>().schema_version()?;
    let data_version = match compat::read_marker(&data_dir) {
        compat::MarkerState::Valid(marker) => marker.data_version,
        _ => 0,
    };
    let migration_backup_count = compat::count_migration_backups(&data_dir);
    let config_version_count = super::service::list_versions(&paths.config_versions_dir()).len();

    let runtime = commands::mihomo::get_mihomo_runtime_status(app.clone()).await;
    let system_proxy = commands::system::get_system_proxy_status(app.clone()).await;
    let tun = commands::tun::get_tun_state(
        app.clone(),
        app.state::<MihomoProcessManager>(),
        app.state::<TunNoticeState>(),
    )
    .await?;
    let tray = commands::tray::get_tray_state(app.clone()).await;
    let crash_log = crash::read_report(&data_dir, DIAGNOSTIC_CRASH_LIMIT);

    let input = DiagnosticsInput {
        app_info,
        backend_health,
        data_dir,
        schema_version,
        data_version,
        migration_backup_count,
        config_version_count,
        max_config_versions: MAX_CONFIG_VERSIONS,
        runtime_backup_count,
        core_info,
        ports,
        core_status,
        runtime,
        logs,
        system_proxy,
        tun,
        dns,
        dns_diagnosis,
        rules,
        profiles,
        basic,
        tray,
        crash_log,
        generated_at_ms: now_ms(),
    };
    let user_profile = std::env::var_os("USERPROFILE").map(|value| value.to_string_lossy().into_owned());
    let content = render_diagnostics(&input, user_profile.as_deref());
    let generated_at_ms = input.generated_at_ms;
    Ok(DiagnosticsExport {
        file_name: diagnostics_file_name(generated_at_ms),
        byte_size: content.len() as u64,
        line_count: content.lines().count(),
        content,
        generated_at_ms,
    })
}

/// 将消息内的换行 / 回车 / 制表符折叠为空格，保证单条日志在报告中只占一行（I-025）。
/// `\r\n` 连续序列折叠为单个空格，避免多余空白。
fn single_line_log_message(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(' ');
            }
            '\n' | '\t' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

/// 将单行 / 多行自由文本压成单行并脱敏（去除控制字符、敏感键值与 URL 凭据）。
fn safe_field(raw: &str) -> String {
    let flattened: String = raw
        .chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .collect();
    sanitize_log_line(&flattened, &[])
}

/// 可选文本字段：缺失或仅空白显示 `—`，否则脱敏展示。
fn safe_opt(raw: Option<&str>) -> String {
    match raw {
        Some(value) if !value.trim().is_empty() => safe_field(value),
        _ => "—".to_string(),
    }
}

/// 必需文本字段：空字符串显示 `—`。
fn safe_or_dash(raw: &str) -> String {
    if raw.trim().is_empty() {
        "—".to_string()
    } else {
        safe_field(raw)
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "是"
    } else {
        "否"
    }
}

fn opt_yes_no(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "是",
        Some(false) => "否",
        None => "—",
    }
}

fn opt_u64(value: Option<u64>) -> String {
    value
        .map(|number| number.to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn opt_u32(value: Option<u32>) -> String {
    value
        .map(|number| number.to_string())
        .unwrap_or_else(|| "—".to_string())
}

/// 对路径脱敏：把当前用户目录前缀替换为 `%USERPROFILE%`（ASCII 大小写不敏感，兼容 `/` 与 `\`）。
pub fn redact_user_path(path: &str, user_profile: Option<&str>) -> String {
    let Some(raw_profile) = user_profile else {
        return path.to_string();
    };
    let profile = raw_profile.trim().trim_end_matches(['\\', '/']);
    if profile.is_empty() {
        return path.to_string();
    }
    let mut result = replace_ascii_case_insensitive(path, profile, "%USERPROFILE%");
    if profile.contains('\\') {
        let forward = profile.replace('\\', "/");
        result = replace_ascii_case_insensitive(&result, &forward, "%USERPROFILE%");
    } else if profile.contains('/') {
        let backward = profile.replace('/', "\\");
        result = replace_ascii_case_insensitive(&result, &backward, "%USERPROFILE%");
    }
    result
}

fn replace_ascii_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    let hay = haystack.as_bytes();
    let pat = needle.as_bytes();
    if pat.is_empty() || hay.len() < pat.len() {
        return haystack.to_string();
    }
    let mut out: Vec<u8> = Vec::with_capacity(hay.len());
    let mut index = 0usize;
    while index < hay.len() {
        if index + pat.len() <= hay.len()
            && hay[index..index + pat.len()].eq_ignore_ascii_case(pat)
        {
            out.extend_from_slice(replacement.as_bytes());
            index += pat.len();
        } else {
            out.push(hay[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 路径类自由文本：先脱敏再替换用户目录前缀。
fn safe_path_field(raw: &str, user_profile: Option<&str>) -> String {
    redact_user_path(&safe_field(raw), user_profile)
}

fn core_status_label(status: &MihomoCoreStatus) -> &'static str {
    match status {
        MihomoCoreStatus::Ready => "就绪",
        MihomoCoreStatus::Missing => "未找到二进制文件",
        MihomoCoreStatus::ChecksumMismatch => "完整性校验不一致",
        MihomoCoreStatus::VersionMismatch => "版本与预期不一致",
        MihomoCoreStatus::ProbeFailed => "版本探测失败",
    }
}

fn port_role_label(role: PortRole) -> &'static str {
    match role {
        PortRole::Http => "HTTP",
        PortRole::Socks => "SOCKS",
        PortRole::Mixed => "Mixed",
        PortRole::Controller => "Controller",
    }
}

fn log_stream_label(stream: MihomoLogStream) -> &'static str {
    match stream {
        MihomoLogStream::Stdout => "stdout",
        MihomoLogStream::Stderr => "stderr",
    }
}

fn close_behavior_label(behavior: CloseBehavior) -> &'static str {
    match behavior {
        CloseBehavior::Exit => "exit（退出应用）",
        CloseBehavior::Minimize => "minimize（最小化主窗口）",
        CloseBehavior::MinimizeToTray => "minimize_to_tray（最小化到系统托盘）",
    }
}

/// 崩溃记录类型的中文标签（与前端 `crashKindLabel` 保持一致）。
fn crash_kind_label(kind: &str) -> &'static str {
    match kind {
        crash::KIND_RUST_PANIC => "Rust 异常（panic）",
        crash::KIND_STARTUP_FAILURE => "启动失败",
        crash::KIND_CORE_UNEXPECTED_EXIT => "核心异常退出",
        crash::KIND_FRONTEND_ERROR => "前端未捕获错误",
        crash::KIND_FRONTEND_REJECTION => "未处理 Promise 拒绝",
        crash::KIND_FRONTEND_RENDER_ERROR => "前端渲染错误",
        crash::KIND_FRONTEND_BOOTSTRAP_ERROR => "前端启动失败",
        _ => "其他记录",
    }
}

/// 崩溃记录来源的中文标签。
fn crash_source_label(source: &str) -> &'static str {
    match source {
        "rust" => "Rust 后端",
        "core" => "Mihomo 核心",
        "webview" => "WebView 前端",
        _ => "其他来源",
    }
}

/// 按字段白名单渲染诊断报告（纯函数；末尾带换行）。
/// 渲染 `[DNS 诊断]` 区块（P4-003）：仅输出用户主动诊断的摘要，不输出策略服务器 / DNS 服务器地址 / Secret。
fn render_dns_diagnosis(lines: &mut Vec<String>, report: Option<&DnsDiagnosisReport>) {
    lines.push(String::new());
    lines.push("[DNS 诊断]".to_string());
    let Some(report) = report else {
        lines.push("最近一次诊断：未执行（本次会话尚未进行 DNS 诊断）".to_string());
        return;
    };
    lines.push("最近一次诊断：已执行".to_string());
    lines.push(format!("查询域名：{}", safe_field(&report.domain)));
    lines.push(format!("记录类型：{}", safe_field(&report.record_type)));
    lines.push(format!(
        "诊断时间：{}（Unix 毫秒：{}）",
        format_utc(report.checked_at_ms),
        report.checked_at_ms
    ));
    lines.push(format!("结果：{}", if report.ok { "成功" } else { "失败" }));
    lines.push(format!(
        "执行方式：{}",
        match report.context.source {
            DnsDiagSource::RunningCore => "运行中的核心",
            DnsDiagSource::TempCore => "独立临时诊断核心",
        }
    ));
    lines.push(format!(
        "配置来源：DNS 覆写已启用={}；生效模式={}；核心运行中={}；需重启核心={}",
        yes_no(report.context.override_enabled),
        safe_or_dash(&report.context.enhanced_mode),
        yes_no(report.context.core_running),
        yes_no(report.context.restart_required)
    ));
    lines.push(format!(
        "DNS 状态：{}（{}）",
        safe_or_dash(&report.dns_status_text),
        report
            .dns_status
            .map(|status| status.to_string())
            .unwrap_or_else(|| "无响应".to_string())
    ));
    lines.push(format!(
        "耗时：解析 {}；总计 {} ms",
        report
            .query_latency_ms
            .map(|value| format!("{value} ms"))
            .unwrap_or_else(|| "无".to_string()),
        report.duration_ms
    ));
    lines.push(format!("答案条数：{}", report.answers.len()));
    for answer in report.answers.iter().take(10) {
        lines.push(format!(
            "- [{}] {}（TTL {}）",
            safe_field(&answer.record_type),
            redact::truncate_chars(&safe_field(&answer.data), 160),
            answer
                .ttl
                .map(|ttl| format!("{ttl} 秒"))
                .unwrap_or_else(|| "—".to_string())
        ));
    }
    if report.answers.len() > 10 {
        lines.push(format!(
            "- …其余 {} 条答案省略",
            report.answers.len() - 10
        ));
    }
    match &report.matched_policy {
        Some(hit) => lines.push(format!(
            "命中策略：{}（服务器列表不导出）",
            safe_field(&hit.pattern)
        )),
        None => lines.push(format!(
            "命中策略：无（{}）",
            redact::truncate_chars(&safe_field(&report.policy_note), 160)
        )),
    }
    lines.push(format!(
        "Fake-IP：Fake-IP 模式={}；本次查询接管={}；命中过滤={}；实测执行={}；实测地址={}；实测落在 Fake-IP 网段={}",
        yes_no(report.fake_ip.mode_enabled),
        yes_no(report.fake_ip.applies_to_query),
        report
            .fake_ip
            .filter_pattern
            .as_deref()
            .map(safe_field)
            .unwrap_or_else(|| "无".to_string()),
        yes_no(report.fake_ip.probe_checked),
        report
            .fake_ip
            .observed_ip
            .as_deref()
            .map(safe_field)
            .unwrap_or_else(|| "无".to_string()),
        yes_no(report.fake_ip.observed_in_range)
    ));
    lines.push(format!(
        "Fake-IP 说明：{}",
        redact::truncate_chars(&safe_field(&report.fake_ip.note), 200)
    ));
    if let Some(err) = &report.error {
        lines.push(format!(
            "失败原因：{}",
            redact::truncate_chars(&safe_field(err), 200)
        ));
    }
    lines.push(format!(
        "结论：{}",
        redact::truncate_chars(&safe_field(&report.summary), 240)
    ));
    lines.push(format!(
        "配置说明：{}",
        redact::truncate_chars(&safe_field(&report.context.note), 200)
    ));
}

pub fn render_diagnostics(input: &DiagnosticsInput, user_profile: Option<&str>) -> String {
    let mut lines: Vec<String> = Vec::new();
    let generated_at = input.generated_at_ms;

    // 1. 头部
    lines.push("LanBridge 诊断信息".to_string());
    lines.push(format!("格式版本：{DIAGNOSTIC_FORMAT_VERSION}"));
    lines.push(format!(
        "生成时间：{}（Unix 毫秒：{generated_at}）",
        format_utc(generated_at)
    ));
    lines.push(format!("应用版本：{}", safe_or_dash(&input.app_info.version)));
    lines.push(format!(
        "构建类型：{}",
        if input.app_info.debug {
            "debug 构建"
        } else {
            "release 构建"
        }
    ));
    lines.push(format!(
        "平台：{} / {}",
        safe_or_dash(&input.app_info.os),
        safe_or_dash(&input.app_info.arch)
    ));
    lines.push(format!(
        "后端运行时长：{} 秒",
        input.backend_health.uptime_secs
    ));

    // 2. 应用数据
    lines.push(String::new());
    lines.push("[应用数据]".to_string());
    lines.push(format!(
        "应用数据目录：{}",
        safe_path_field(&input.data_dir.to_string_lossy(), user_profile)
    ));
    lines.push(format!("数据库 schema 版本：{}", input.schema_version));
    lines.push(format!(
        "数据版本：{}（本版本支持最高 {CURRENT_DATA_VERSION}）",
        input.data_version
    ));
    lines.push(format!(
        "迁移前备份：{} 份（最多保留 {MAX_MIGRATION_BACKUPS} 份）",
        input.migration_backup_count
    ));
    lines.push(format!(
        "配置备份版本：{} / {}",
        input.config_version_count, input.max_config_versions
    ));
    lines.push(format!(
        "运行配置备份：{} 份（上限 {MAX_BACKUPS} 份）",
        input.runtime_backup_count
    ));

    // 3. 核心
    lines.push(String::new());
    lines.push("[核心]".to_string());
    lines.push(format!(
        "核心二进制状态：{}",
        core_status_label(&input.core_info.status)
    ));
    lines.push(format!(
        "期望版本：{}",
        safe_or_dash(&input.core_info.expected_version)
    ));
    lines.push(format!(
        "实际版本：{}",
        safe_opt(input.core_info.version.as_deref())
    ));
    lines.push(format!(
        "完整性校验：{}",
        yes_no(input.core_info.checksum_ok)
    ));
    lines.push(format!(
        "路径：{}",
        input
            .core_info
            .path
            .as_deref()
            .map(|path| safe_path_field(path, user_profile))
            .unwrap_or_else(|| "—".to_string())
    ));
    lines.push(format!(
        "文件大小：{} 字节",
        opt_u64(input.core_info.binary_size_bytes)
    ));
    lines.push(format!(
        "SHA-256：{}",
        safe_opt(input.core_info.sha256.as_deref())
    ));
    lines.push(format!(
        "说明：{}",
        safe_opt(input.core_info.message.as_deref())
    ));
    lines.push(format!(
        "端口检查：{}",
        if input.ports.all_available {
            "全部可用"
        } else {
            "存在不可用端口"
        }
    ));
    for item in &input.ports.items {
        lines.push(format!(
            "  - {}：端口 {}，{}",
            port_role_label(item.role),
            item.port,
            if item.available {
                "可用".to_string()
            } else {
                format!("不可用（{}）", safe_opt(item.message.as_deref()))
            }
        ));
    }
    lines.push(format!(
        "进程状态：{}",
        if input.core_status.running {
            "运行中"
        } else {
            "已停止"
        }
    ));
    lines.push(format!(
        "PID：{}",
        opt_u32(input.core_status.pid)
    ));
    lines.push(format!(
        "运行时长：{} 秒",
        opt_u64(input.core_status.uptime_secs)
    ));
    lines.push(format!(
        "Controller 监听：{}",
        safe_or_dash(&input.core_status.controller_listen)
    ));
    match &input.core_status.last_exit {
        None => lines.push("最近退出：无".to_string()),
        Some(exit) => lines.push(format!(
            "最近退出：时间={}（Unix 毫秒：{}）；退出码={}；是否意外={}；说明={}",
            format_utc(exit.timestamp_ms),
            exit.timestamp_ms,
            exit.exit_code
                .map(|code| code.to_string())
                .unwrap_or_else(|| "—".to_string()),
            yes_no(exit.unexpected),
            safe_opt(Some(exit.message.as_str()))
        )),
    }
    lines.push(format!(
        "运行时：进程存活={}；已就绪={}；Controller 可达={}；版本={}；版本符合预期={}；说明={}",
        yes_no(input.runtime.process_running),
        yes_no(input.runtime.ready),
        yes_no(input.runtime.controller_reachable),
        safe_opt(input.runtime.version.as_deref()),
        opt_yes_no(input.runtime.version_matches_expected),
        safe_opt(input.runtime.message.as_deref())
    ));
    match &input.runtime.config {
        Some(config) => lines.push(format!(
            "运行时配置：port={}；socksPort={}；mixedPort={}；allowLan={}；bindAddress={}；mode={}；logLevel={}；ipv6={}",
            config.port,
            config.socks_port,
            config.mixed_port,
            yes_no(config.allow_lan),
            safe_or_dash(&config.bind_address),
            safe_or_dash(&config.mode),
            safe_or_dash(&config.log_level),
            yes_no(config.ipv6)
        )),
        None => lines.push("运行时配置：未获取".to_string()),
    }
    lines.push(format!(
        "日志文件：路径={}；大小={} 字节；内存缓冲={} 条；写入错误={}",
        input
            .logs
            .log_file_path
            .as_deref()
            .map(|path| safe_path_field(path, user_profile))
            .unwrap_or_else(|| "—".to_string()),
        opt_u64(input.logs.log_file_size_bytes),
        input.logs.total_buffered,
        safe_opt(input.logs.log_file_error.as_deref())
    ));

    // 4. 系统代理（不输出注册表原始代理地址与 AutoConfigURL 原文）
    lines.push(String::new());
    lines.push("[系统代理]".to_string());
    lines.push(format!(
        "平台支持：{}",
        yes_no(input.system_proxy.platform_supported)
    ));
    lines.push(format!(
        "接管状态：{}",
        if input.system_proxy.managed_by_app {
            "已接管"
        } else {
            "未接管"
        }
    ));
    lines.push(format!(
        "应用设置仍生效（appliedActive）：{}",
        yes_no(input.system_proxy.applied_active)
    ));
    lines.push(format!(
        "存在冲突：{}",
        yes_no(input.system_proxy.conflict)
    ));
    lines.push(format!(
        "存在 AutoConfigURL（PAC）：{}",
        yes_no(input.system_proxy.has_auto_config_url)
    ));
    lines.push(format!(
        "PAC 已被临时清空：{}",
        yes_no(input.system_proxy.disabled_auto_config)
    ));
    lines.push(format!(
        "核心状态：{}",
        if input.system_proxy.core_running {
            if input.system_proxy.core_ready {
                "运行中（Controller 已就绪）"
            } else {
                "运行中（Controller 尚未就绪）"
            }
        } else {
            "未运行"
        }
    ));
    lines.push(format!(
        "可启用：{}",
        yes_no(input.system_proxy.can_enable)
    ));
    lines.push(format!(
        "可关闭：{}",
        yes_no(input.system_proxy.can_disable)
    ));
    lines.push(format!(
        "提示：{}",
        safe_opt(input.system_proxy.message.as_deref())
    ));

    // 5. TUN
    lines.push(String::new());
    lines.push("[TUN]".to_string());
    lines.push(format!(
        "平台支持：{}",
        yes_no(input.tun.platform_supported)
    ));
    lines.push(format!("已配置：{}", yes_no(input.tun.configured)));
    lines.push(format!("生效中：{}", yes_no(input.tun.active)));
    lines.push(format!("核心运行中：{}", yes_no(input.tun.core_running)));
    lines.push(format!(
        "核心提权托管：{}",
        yes_no(input.tun.core_elevated)
    ));
    lines.push(format!(
        "适配器存在：{}",
        yes_no(input.tun.adapter_present)
    ));
    lines.push(format!(
        "默认路由生效：{}",
        yes_no(input.tun.route_active)
    ));
    lines.push(format!(
        "检测到残留：{}",
        yes_no(input.tun.residual_detected)
    ));
    lines.push(format!(
        "UI 进程已提权：{}",
        yes_no(input.tun.ui_elevated)
    ));
    lines.push(format!(
        "可请求提权：{}",
        yes_no(input.tun.can_request_elevation)
    ));
    lines.push(format!(
        "核心可用：{}",
        yes_no(input.tun.core_available)
    ));
    lines.push(format!(
        "Wintun 驱动已安装：{}",
        yes_no(input.tun.wintun.driver_installed)
    ));
    lines.push(format!("设备名：{}", safe_or_dash(&input.tun.device_name)));
    lines.push(format!("协议栈：{}", safe_or_dash(&input.tun.stack)));
    lines.push(format!(
        "DNS 劫持：{}",
        if input.tun.dns_hijack.is_empty() {
            "—".to_string()
        } else {
            safe_field(&input.tun.dns_hijack.join(", "))
        }
    ));
    lines.push(format!(
        "恢复提示：{}",
        safe_opt(input.tun.recovery_notice.as_deref())
    ));
    lines.push(format!(
        "说明：{}",
        safe_opt(input.tun.message.as_deref())
    ));

    // 6. DNS 摘要（不输出 DNS 服务器地址、策略域名或过滤域名列表）
    lines.push(String::new());
    lines.push("[DNS 摘要]".to_string());
    lines.push(format!(
        "DNS 覆写已启用：{}",
        yes_no(input.dns.override_enabled)
    ));
    lines.push(format!(
        "模式：{}",
        safe_or_dash(&input.dns.settings.enhanced_mode)
    ));
    lines.push(format!(
        "监听地址：{}",
        safe_or_dash(&input.dns.settings.listen)
    ));
    lines.push(format!(
        "default-nameserver 条数：{}",
        input.dns.settings.default_nameserver.len()
    ));
    lines.push(format!(
        "nameserver 条数：{}",
        input.dns.settings.nameserver.len()
    ));
    lines.push(format!(
        "fallback 条数：{}",
        input.dns.settings.fallback.len()
    ));
    lines.push(format!(
        "fake-ip-filter 条数：{}",
        input.dns.settings.fake_ip_filter.len()
    ));
    lines.push(format!(
        "nameserver-policy 条数：{}",
        input.dns.settings.nameserver_policy.len()
    ));
    lines.push(format!(
        "订阅自带 DNS：{}",
        yes_no(input.dns.subscription_dns_present)
    ));
    lines.push(format!(
        "核心运行中：{}",
        yes_no(input.dns.core_running)
    ));
    lines.push(format!(
        "需重启核心：{}",
        yes_no(input.dns.restart_required)
    ));
    lines.push(format!(
        "说明：{}",
        if input.dns.override_enabled {
            "已启用 DNS 覆写"
        } else {
            "未启用 DNS 覆写"
        }
    ));

    // 6b. DNS 诊断（P4-003）：仅输出用户主动诊断的摘要；不输出策略服务器 / DNS 服务器地址
    render_dns_diagnosis(&mut lines, input.dns_diagnosis.as_ref());

    // 7. 规则摘要（不输出规则内容、域名、IP、策略原文或策略建议名称）
    lines.push(String::new());
    lines.push("[规则摘要]".to_string());
    let enabled_rules = input.rules.rules.iter().filter(|rule| rule.enabled).count();
    let enabled_process_rules = input
        .rules
        .process_rules
        .iter()
        .filter(|rule| rule.enabled)
        .count();
    lines.push(format!(
        "用户普通规则：{} 条（启用 {} 条）",
        input.rules.rules.len(),
        enabled_rules
    ));
    lines.push(format!(
        "进程规则：{} 条（启用 {} 条；上限 {} 条）",
        input.rules.process_rules.len(),
        enabled_process_rules,
        input.rules.process_rule_limit
    ));
    lines.push(format!("订阅规则：{} 条", input.rules.subscription_rules.len()));
    lines.push(format!("策略建议：{} 项", input.rules.policy_options.len()));
    lines.push(format!(
        "进程匹配模式：{}",
        safe_or_dash(&input.rules.process_find_mode)
    ));
    lines.push(format!(
        "核心运行中：{}",
        yes_no(input.rules.core_running)
    ));
    lines.push(format!(
        "需重启核心：{}",
        yes_no(input.rules.restart_required)
    ));

    // 8. 配置统计（不输出配置名称、ID、URL、路径或错误文本）
    lines.push(String::new());
    lines.push("[配置统计]".to_string());
    let total_profiles = input.profiles.len();
    let local_profiles = input
        .profiles
        .iter()
        .filter(|profile| profile.source_type == crate::models::profile::ProfileSourceType::Local)
        .count();
    let remote_profiles = input
        .profiles
        .iter()
        .filter(|profile| profile.source_type == crate::models::profile::ProfileSourceType::Remote)
        .count();
    let merge_profiles = input
        .profiles
        .iter()
        .filter(|profile| profile.source_type == crate::models::profile::ProfileSourceType::Merge)
        .count();
    let enabled_profiles = input.profiles.iter().filter(|profile| profile.enabled).count();
    let auto_update_profiles = input
        .profiles
        .iter()
        .filter(|profile| profile.auto_update_interval > 0)
        .count();
    let error_profiles = input
        .profiles
        .iter()
        .filter(|profile| profile.last_error.is_some())
        .count();
    lines.push(format!(
        "配置总数：{total_profiles}（本地 {local_profiles} / 远程 {remote_profiles} / 合并 {merge_profiles}）"
    ));
    lines.push(format!("启用配置：{enabled_profiles}"));
    lines.push(format!("开启自动更新：{auto_update_profiles}"));
    lines.push(format!("存在错误的配置：{error_profiles}"));

    // 9. 基础设置与托盘（不输出注册表值、当前 exe 或自动启动命令路径）
    lines.push(String::new());
    lines.push("[基础设置与托盘]".to_string());
    lines.push(format!(
        "关闭行为：{}",
        close_behavior_label(input.basic.close_behavior)
    ));
    lines.push(format!(
        "开机启动：平台支持={}；已启用={}；与当前程序一致={}；需要修复={}；已被启动应用禁用={}；错误={}",
        yes_no(input.basic.autostart.supported),
        yes_no(input.basic.autostart.enabled),
        yes_no(input.basic.autostart.matches_current),
        yes_no(input.basic.autostart.stale),
        yes_no(input.basic.autostart.startup_approved_disabled),
        safe_opt(input.basic.autostart.error.as_deref())
    ));
    lines.push(format!(
        "本次启动：由开机启动拉起={}；启动时最小化={}；识别参数={}",
        yes_no(input.basic.launch.launched_via_autostart),
        yes_no(input.basic.launch.started_minimized),
        if input.basic.launch.launch_flags.is_empty() {
            "无".to_string()
        } else {
            safe_field(&input.basic.launch.launch_flags.join(", "))
        }
    ));
    lines.push(format!(
        "托盘图标可用（基础设置）：{}",
        yes_no(input.basic.tray_available)
    ));
    lines.push(format!(
        "托盘快照：可用={}；tooltip={}；核心状态={}；核心操作={}；核心操作可用={}；系统代理状态={}；系统代理操作={}；系统代理操作可用={}；最近错误={}",
        yes_no(input.tray.available),
        safe_field(&input.tray.tooltip),
        safe_field(&input.tray.core_status_label),
        safe_field(&input.tray.core_action_label),
        yes_no(input.tray.core_action_enabled),
        safe_field(&input.tray.proxy_status_label),
        safe_field(&input.tray.proxy_action_label),
        yes_no(input.tray.proxy_action_enabled),
        safe_opt(input.tray.last_error.as_deref())
    ));
    lines.push(format!(
        "基础设置说明：{}",
        safe_opt(input.basic.message.as_deref())
    ));

    // 10. 崩溃与稳定性摘要（P5-004）：仅输出脱敏后的统计与最近记录摘要
    lines.push(String::new());
    lines.push("[崩溃与稳定性]".to_string());
    lines.push(format!(
        "崩溃日志文件：{}；当前文件={} 字节；轮转备份={} 字节（保留上限 {} 份）；单文件上限={} 字节",
        safe_path_field(&input.crash_log.file_path, user_profile),
        input.crash_log.file_size_bytes,
        input.crash_log.backup_size_bytes,
        input.crash_log.max_backups,
        input.crash_log.max_file_bytes
    ));
    lines.push(format!(
        "崩溃记录总数：{}；无法解析的行：{}；本次导出列出最近 {} 条",
        input.crash_log.total_entries,
        input.crash_log.invalid_lines,
        input.crash_log.entries.len()
    ));
    if let Some(read_error) = &input.crash_log.read_error {
        lines.push(format!(
            "读取错误：{}",
            safe_path_field(read_error, user_profile)
        ));
    }
    match input.crash_log.entries.first() {
        Some(latest) => lines.push(format!(
            "最近崩溃：{}（Unix 毫秒：{}）；类型={}（{}）；来源={}",
            format_utc(latest.timestamp_ms),
            latest.timestamp_ms,
            crash_kind_label(&latest.kind),
            safe_field(&latest.kind),
            crash_source_label(&latest.source)
        )),
        None => lines.push("最近崩溃：暂无".to_string()),
    }
    if input.crash_log.entries.is_empty() {
        lines.push("最近记录：暂无（未记录到崩溃或未捕获错误）".to_string());
    } else {
        lines.push("最近记录（按时间倒序）：".to_string());
        for record in &input.crash_log.entries {
            let mut line = format!(
                "- {}（Unix 毫秒：{}）；类型={}（{}）；来源={}；版本={}；摘要={}",
                format_utc(record.timestamp_ms),
                record.timestamp_ms,
                crash_kind_label(&record.kind),
                safe_field(&record.kind),
                crash_source_label(&record.source),
                safe_or_dash(&record.app_version),
                redact::truncate_chars(&safe_field(&record.summary), 300)
            );
            if let Some(location) = &record.location {
                line.push_str(&format!(
                    "；位置={}",
                    redact::truncate_chars(&safe_path_field(location, user_profile), 200)
                ));
            }
            if let Some(detail) = &record.detail {
                let flattened = single_line_log_message(detail);
                let safe_detail = redact_user_path(&sanitize_log_line(&flattened, &[]), user_profile);
                line.push_str(&format!(
                    "；详情={}",
                    redact::truncate_chars(&safe_detail, 300)
                ));
            }
            lines.push(line);
        }
    }
    lines.push(
        "说明：崩溃记录已脱敏并截断，仅含类型、时间、摘要与位置摘要，不包含内存转储、完整堆栈或凭据。"
            .to_string(),
    );

    // 11. 最近核心日志（最多最近 100 条，输出前再次脱敏）
    lines.push(String::new());
    lines.push("[最近核心日志]".to_string());
    let limit = DIAGNOSTIC_LOG_LIMIT as usize;
    let skip = input.logs.entries.len().saturating_sub(limit);
    let recent = &input.logs.entries[skip..];
    if recent.is_empty() {
        lines.push("（暂无核心日志）".to_string());
    } else {
        for entry in recent {
            // 先折叠消息内的换行 / 回车 / 制表符，保证每条日志只占一行且前缀完整（I-025）
            let message = single_line_log_message(&entry.message);
            let raw = format!(
                "{}（Unix 毫秒：{}）[{}] {}",
                format_utc(entry.timestamp_ms),
                entry.timestamp_ms,
                log_stream_label(entry.stream),
                message
            );
            lines.push(format!("- {}", sanitize_log_line(&raw, &[])));
        }
    }

    // 12. 页脚说明
    lines.push(String::new());
    lines.push("[说明]".to_string());
    lines.push(
        "本报告自动脱敏：不包含订阅 URL、节点凭据、Controller Secret、配置 / 规则原文与系统代理原始注册表值；包含本次会话最近的核心日志与崩溃记录摘要（崩溃记录为脱敏截断后的摘要，不是完整堆栈转储；应用操作日志尚未实现）。"
            .to_string(),
    );

    let mut output = lines.join("\n");
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::basic::{AutostartStatus, LaunchInfo};
    use crate::models::crash::CrashRecord;
    use crate::models::dns::{
        DnsAnswerRecord, DnsDiagSource, DnsDiagnosisContext, DnsDiagnosisReport, DnsFakeIpInfo,
        DnsPolicyEntry, DnsPolicyHit, DnsSettings,
    };
    use crate::models::mihomo::{
        MihomoExitInfo, MihomoLogEntry, MihomoRuntimeConfig, PortCheckItem,
    };
    use crate::models::process::ProcessRule;
    use crate::models::profile::ProfileSourceType;
    use crate::models::rule::{RoutingRule, RuleType};
    use crate::models::tun::WintunStatus;

    const USER_PROFILE: &str = "C:\\Users\\Alice";

    fn sample_dns_diagnosis() -> DnsDiagnosisReport {
        DnsDiagnosisReport {
            domain: "diag.example.test".to_string(),
            record_type: "A".to_string(),
            ok: true,
            checked_at_ms: 1_700_000_000_000,
            duration_ms: 321,
            query_latency_ms: Some(18),
            dns_status: Some(0),
            dns_status_text: "NOERROR".to_string(),
            answers: vec![DnsAnswerRecord {
                name: "diag.example.test.".to_string(),
                record_type: "A".to_string(),
                ttl: Some(30),
                data: "10.0.0.1".to_string(),
            }],
            matched_policy: Some(DnsPolicyHit {
                pattern: "+.diag-policy.test".to_string(),
                servers: vec!["10.9.8.99".to_string()],
            }),
            policy_note: "命中 nameserver-policy：+.diag-policy.test".to_string(),
            fake_ip: DnsFakeIpInfo {
                mode_enabled: true,
                applies_to_query: true,
                range: "198.18.0.1/16".to_string(),
                filter_pattern: None,
                observed_ip: Some("198.18.0.4".to_string()),
                observed_in_range: true,
                probe_checked: true,
                probe_error: None,
                note: "Fake-IP 模式：该域名的 A 查询将被 Fake-IP 接管（实测 198.18.0.4）".to_string(),
            },
            context: DnsDiagnosisContext {
                source: DnsDiagSource::RunningCore,
                override_enabled: true,
                enhanced_mode: "fake-ip".to_string(),
                listen: Some("127.0.0.1:10539".to_string()),
                fake_ip_range: "198.18.0.1/16".to_string(),
                core_running: true,
                restart_required: false,
                note: "经运行中的核心诊断：使用当前运行配置（已与最新保存的 DNS 设置一致）。".to_string(),
            },
            error: None,
            summary: "解析成功：diag.example.test A → 10.0.0.1（NOERROR，18 ms，运行中的核心）"
                .to_string(),
        }
    }

    fn sample_crash_records() -> Vec<CrashRecord> {
        vec![
            CrashRecord {
                timestamp_ms: 1_700_000_000_500,
                app_version: "0.1.0".to_string(),
                kind: "frontend_error".to_string(),
                source: "webview".to_string(),
                summary: "未捕获错误 token=crashsecret".to_string(),
                location: Some(
                    "C:\\Users\\Alice\\app\\main.tsx:12:3 api_key=crashloc".to_string(),
                ),
                detail: Some(
                    "TypeError: token=crashdetail\n  at fn (C:\\Users\\Alice\\app\\main.tsx:12:3) password: crashpw"
                        .to_string(),
                ),
            },
            CrashRecord {
                timestamp_ms: 1_700_000_000_000,
                app_version: "0.1.0".to_string(),
                kind: "rust_panic".to_string(),
                source: "rust".to_string(),
                summary: "boom token=crashpanic".to_string(),
                location: Some("C:\\Users\\Alice\\src\\main.rs:10:5".to_string()),
                detail: Some("线程：main".to_string()),
            },
        ]
    }

    fn sample_input() -> DiagnosticsInput {
        let log_entries = vec![MihomoLogEntry {
            seq: 1,
            timestamp_ms: 1_700_000_000_000,
            stream: MihomoLogStream::Stdout,
            message: "\u{1b}[32mlevel=info token=abc123 password: \"hunter2\"\u{1b}[0m".to_string(),
        }];
        DiagnosticsInput {
            app_info: AppInfo {
                name: "lanbridge".to_string(),
                version: "0.1.0".to_string(),
                phase: "P3".to_string(),
                os: "windows".to_string(),
                arch: "x86_64".to_string(),
                debug: true,
            },
            backend_health: BackendHealth {
                status: "ok",
                service: "lanbridge",
                uptime_secs: 42,
            },
            data_dir: PathBuf::from("C:\\Users\\Alice\\AppData\\Roaming\\com.lanbridge.desktop"),
            schema_version: 3,
            data_version: 1,
            migration_backup_count: 1,
            config_version_count: 2,
            max_config_versions: 10,
            runtime_backup_count: 1,
            core_info: MihomoCoreInfo {
                status: MihomoCoreStatus::Ready,
                available: true,
                expected_version: "v1.19.35".to_string(),
                version: Some("v1.19.35".to_string()),
                version_line: Some("Mihomo Meta v1.19.35".to_string()),
                tags: Some("with_gvisor".to_string()),
                path: Some(
                    "C:\\Users\\Alice\\AppData\\Roaming\\com.lanbridge.desktop\\binaries\\mihomo.exe"
                        .to_string(),
                ),
                binary_size_bytes: Some(61_185_024),
                sha256: Some("deadbeef00112233".to_string()),
                checksum_ok: true,
                source_url: "https://github.com/MetaCubeX/mihomo".to_string(),
                message: Some("api_key=coresecret".to_string()),
            },
            ports: PortCheckReport {
                all_available: true,
                items: vec![
                    PortCheckItem {
                        role: PortRole::Http,
                        port: 7890,
                        available: true,
                        message: None,
                    },
                    PortCheckItem {
                        role: PortRole::Socks,
                        port: 7891,
                        available: true,
                        message: None,
                    },
                    PortCheckItem {
                        role: PortRole::Mixed,
                        port: 7893,
                        available: true,
                        message: None,
                    },
                    PortCheckItem {
                        role: PortRole::Controller,
                        port: 9090,
                        available: true,
                        message: None,
                    },
                ],
            },
            core_status: MihomoStatus {
                running: true,
                pid: Some(4321),
                started_at_ms: Some(1_699_999_990_000),
                uptime_secs: Some(10),
                working_dir: Some("C:\\Users\\Alice\\AppData\\working\\mihomo".to_string()),
                config_path: Some("C:\\Users\\Alice\\AppData\\working\\mihomo\\config.yaml".to_string()),
                controller_listen: "127.0.0.1:9090".to_string(),
                last_exit: Some(MihomoExitInfo {
                    timestamp_ms: 1_699_999_900_000,
                    exit_code: Some(1),
                    unexpected: true,
                    message: "token=exitsecret 意外退出".to_string(),
                    recent_logs: vec!["password: exitlogsecret".to_string()],
                }),
            },
            runtime: MihomoRuntimeStatus {
                process_running: true,
                ready: true,
                controller_reachable: true,
                pid: Some(4321),
                uptime_secs: Some(10),
                controller_listen: "127.0.0.1:9090".to_string(),
                version: Some("v1.19.35".to_string()),
                meta: Some(true),
                version_matches_expected: Some(true),
                config: Some(MihomoRuntimeConfig {
                    port: 7890,
                    socks_port: 7891,
                    mixed_port: 7893,
                    allow_lan: false,
                    bind_address: "*".to_string(),
                    mode: "rule".to_string(),
                    log_level: "info".to_string(),
                    ipv6: false,
                }),
                checked_at_ms: 1_700_000_000_000,
                message: None,
            },
            logs: MihomoLogsReport {
                entries: log_entries,
                total_buffered: 1,
                limit: 100,
                log_file_path: Some(
                    "C:\\Users\\Alice\\AppData\\Roaming\\com.lanbridge.desktop\\mihomo\\logs\\core.log"
                        .to_string(),
                ),
                log_file_size_bytes: Some(2048),
                log_file_error: None,
                captured_at_ms: 1_700_000_000_000,
            },
            system_proxy: SystemProxyStatus {
                platform_supported: true,
                managed_by_app: false,
                enabled: true,
                applied_active: false,
                current_proxy_server: Some("corp-proxy:8080".to_string()),
                applied_address: Some("127.0.0.1:7893".to_string()),
                applied_at_ms: Some(1_699_999_900_000),
                snapshot_at_ms: Some(1_699_999_800_000),
                conflict: true,
                has_auto_config_url: true,
                disabled_auto_config: false,
                core_ready: true,
                core_running: true,
                can_enable: false,
                can_disable: false,
                message: Some("检测到外部修改 token=proxysecret".to_string()),
            },
            tun: TunState {
                platform_supported: true,
                configured: false,
                active: false,
                core_running: true,
                core_elevated: false,
                adapter_present: false,
                adapter_if_index: Some(26),
                route_active: false,
                residual_detected: false,
                ui_elevated: false,
                can_request_elevation: true,
                device_name: "LanBridge".to_string(),
                stack: "system".to_string(),
                dns_hijack: vec!["any:53".to_string(), "tcp://any:53".to_string()],
                core_available: true,
                wintun: WintunStatus {
                    driver_installed: true,
                    driver_path: Some("C:\\Windows\\System32\\drivers\\wintun.sys".to_string()),
                    message: "驱动就绪".to_string(),
                },
                recovery_notice: None,
                message: Some("TUN 未启用 token=tunsecret".to_string()),
                updated_at_ms: 1_700_000_000_000,
            },
            dns: DnsState {
                override_enabled: true,
                settings: DnsSettings {
                    enhanced_mode: "fake-ip".to_string(),
                    listen: "127.0.0.1:1053".to_string(),
                    ipv6: false,
                    default_nameserver: vec!["10.9.8.7".to_string()],
                    nameserver: vec!["10.9.8.8".to_string()],
                    fallback: vec!["10.9.8.9".to_string()],
                    fake_ip_range: "198.18.0.1/16".to_string(),
                    fake_ip_filter: vec!["dns-filter-sentinel.test".to_string()],
                    nameserver_policy: vec![DnsPolicyEntry {
                        domain: "+.policy-sentinel.test".to_string(),
                        servers: vec!["10.9.8.10".to_string()],
                    }],
                },
                active_profile_name: Some("DNS_PROFILE_SENTINEL".to_string()),
                subscription_dns_present: true,
                core_running: true,
                restart_required: false,
                updated_at_ms: 1_700_000_000_000,
            },
            dns_diagnosis: Some(sample_dns_diagnosis()),
            rules: RulesState {
                rules: vec![RoutingRule {
                    id: "RULE_ID_SENTINEL".to_string(),
                    rule_type: RuleType::DomainSuffix,
                    payload: "RULE_PAYLOAD_SENTINEL.test".to_string(),
                    policy: "RULE_POLICY_SENTINEL".to_string(),
                    enabled: true,
                    no_resolve: false,
                    sort_order: 0,
                    created_at: 1,
                    updated_at: 1,
                }],
                process_rules: vec![ProcessRule {
                    id: "PROCESS_ID_SENTINEL".to_string(),
                    rule_type: RuleType::ProcessName,
                    process_name: "PROCESS_NAME_SENTINEL.exe".to_string(),
                    process_path: String::new(),
                    policy: "PROCESS_POLICY_SENTINEL".to_string(),
                    enabled: true,
                    sort_order: 0,
                    created_at: 1,
                    updated_at: 1,
                }],
                subscription_rules: vec!["SUB_RULE_SENTINEL,Proxy".to_string()],
                policy_options: vec!["POLICY_OPTION_SENTINEL".to_string()],
                active_profile_name: Some("RULES_PROFILE_SENTINEL".to_string()),
                core_running: true,
                restart_required: true,
                process_find_mode: "strict".to_string(),
                process_rule_limit: 200,
                updated_at_ms: 1_700_000_000_000,
            },
            profiles: vec![ProfileSummary {
                id: "PROFILE_ID_SENTINEL".to_string(),
                name: "PROFILE_NAME_SENTINEL".to_string(),
                source_type: ProfileSourceType::Remote,
                source_url: Some("https://sub.example.com/api?token=SUB_URL_SENTINEL".to_string()),
                file_path: Some("profiles/PROFILE_FILE_SENTINEL/source.yaml".to_string()),
                enabled: true,
                auto_update_interval: 3600,
                last_updated_at: Some(1_700_000_000_000),
                last_error: Some("PROFILE_ERROR_SENTINEL".to_string()),
                created_at: 1,
                updated_at: 1,
                has_credential: true,
            }],
            basic: BasicSettingsState {
                close_behavior: CloseBehavior::MinimizeToTray,
                autostart: AutostartStatus {
                    supported: true,
                    enabled: true,
                    matches_current: false,
                    stale: true,
                    startup_approved_disabled: false,
                    value_name: "LanBridge".to_string(),
                    registry_key: "HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"
                        .to_string(),
                    entry_command: Some(
                        "\"C:\\Users\\Alice\\old\\lanbridge.exe\" --autostart".to_string(),
                    ),
                    expected_command: "\"C:\\Users\\Alice\\new\\lanbridge.exe\" --autostart".to_string(),
                    current_exe: "C:\\Users\\Alice\\new\\lanbridge.exe".to_string(),
                    startup_arg: "--autostart".to_string(),
                    error: Some("AUTOSTART_ERROR_SENTINEL".to_string()),
                },
                launch: LaunchInfo {
                    launched_via_autostart: true,
                    started_minimized: true,
                    launch_flags: vec!["--autostart".to_string()],
                },
                startup_args: vec![],
                tray_available: true,
                message: Some("基础设置提示 token=basicsecret".to_string()),
                updated_at_ms: 1_700_000_000_000,
            },
            tray: TraySnapshot {
                available: true,
                tooltip: "LanBridge · 核心：运行中（就绪） · 系统代理：已接管".to_string(),
                core_status_label: "核心：运行中（就绪）".to_string(),
                core_action_label: "停止核心".to_string(),
                core_action_enabled: true,
                proxy_status_label: "系统代理：已接管".to_string(),
                proxy_action_label: "关闭系统代理".to_string(),
                proxy_action_enabled: true,
                last_error: Some("上次操作失败：token=traysecret".to_string()),
                updated_at_ms: 1_700_000_000_000,
            },
            crash_log: CrashLogReport {
                file_path:
                    "C:\\Users\\Alice\\AppData\\Roaming\\com.lanbridge.desktop\\logs\\crash.log"
                        .to_string(),
                file_size_bytes: 2048,
                backup_size_bytes: 512,
                max_file_bytes: crash::MAX_CRASH_LOG_BYTES,
                max_backups: crash::MAX_CRASH_BACKUPS,
                total_entries: 2,
                entries: sample_crash_records(),
                truncated: false,
                invalid_lines: 0,
                read_error: None,
                updated_at_ms: 1_700_000_000_000,
            },
            generated_at_ms: 1_700_000_000_000,
        }
    }

    #[test]
    fn render_includes_all_sections_and_key_whitelisted_lines() {
        let input = sample_input();
        let output = render_diagnostics(&input, Some(USER_PROFILE));

        for expected in [
            "LanBridge 诊断信息",
            "格式版本：1",
            "生成时间：2023-11-14 22:13:20 UTC（Unix 毫秒：1700000000000）",
            "应用版本：0.1.0",
            "构建类型：debug 构建",
            "平台：windows / x86_64",
            "后端运行时长：42 秒",
            "[应用数据]",
            "应用数据目录：%USERPROFILE%\\AppData\\Roaming\\com.lanbridge.desktop",
            "数据库 schema 版本：3",
            "数据版本：1（本版本支持最高 1）",
            "迁移前备份：1 份（最多保留 3 份）",
            "配置备份版本：2 / 10",
            "运行配置备份：1 份（上限 5 份）",
            "[核心]",
            "核心二进制状态：就绪",
            "期望版本：v1.19.35",
            "实际版本：v1.19.35",
            "完整性校验：是",
            "路径：%USERPROFILE%\\AppData\\Roaming\\com.lanbridge.desktop\\binaries\\mihomo.exe",
            "文件大小：61185024 字节",
            "SHA-256：deadbeef00112233",
            "端口检查：全部可用",
            "- HTTP：端口 7890，可用",
            "- Controller：端口 9090，可用",
            "进程状态：运行中",
            "PID：4321",
            "运行时长：10 秒",
            "Controller 监听：127.0.0.1:9090",
            "最近退出：时间=2023-11-14 22:11:40 UTC（Unix 毫秒：1699999900000）；退出码=1；是否意外=是",
            "运行时：进程存活=是；已就绪=是；Controller 可达=是；版本=v1.19.35；版本符合预期=是",
            "运行时配置：port=7890；socksPort=7891；mixedPort=7893；allowLan=否；bindAddress=*；mode=rule；logLevel=info；ipv6=否",
            "日志文件：路径=%USERPROFILE%\\AppData\\Roaming\\com.lanbridge.desktop\\mihomo\\logs\\core.log；大小=2048 字节；内存缓冲=1 条",
            "[系统代理]",
            "平台支持：是",
            "接管状态：未接管",
            "应用设置仍生效（appliedActive）：否",
            "存在冲突：是",
            "存在 AutoConfigURL（PAC）：是",
            "核心状态：运行中（Controller 已就绪）",
            "可启用：否",
            "可关闭：否",
            "[TUN]",
            "平台支持：是",
            "已配置：否",
            "生效中：否",
            "核心运行中：是",
            "Wintun 驱动已安装：是",
            "设备名：LanBridge",
            "协议栈：system",
            "DNS 劫持：any:53, tcp://any:53",
            "[DNS 摘要]",
            "DNS 覆写已启用：是",
            "模式：fake-ip",
            "监听地址：127.0.0.1:1053",
            "default-nameserver 条数：1",
            "nameserver 条数：1",
            "fallback 条数：1",
            "fake-ip-filter 条数：1",
            "nameserver-policy 条数：1",
            "订阅自带 DNS：是",
            "说明：已启用 DNS 覆写",
            "[DNS 诊断]",
            "最近一次诊断：已执行",
            "查询域名：diag.example.test",
            "记录类型：A",
            "诊断时间：2023-11-14 22:13:20 UTC（Unix 毫秒：1700000000000）",
            "结果：成功",
            "执行方式：运行中的核心",
            "配置来源：DNS 覆写已启用=是；生效模式=fake-ip；核心运行中=是；需重启核心=否",
            "DNS 状态：NOERROR（0）",
            "耗时：解析 18 ms；总计 321 ms",
            "答案条数：1",
            "- [A] 10.0.0.1（TTL 30 秒）",
            "命中策略：+.diag-policy.test（服务器列表不导出）",
            "Fake-IP：Fake-IP 模式=是；本次查询接管=是；命中过滤=无；实测执行=是；实测地址=198.18.0.4；实测落在 Fake-IP 网段=是",
            "Fake-IP 说明：Fake-IP 模式：该域名的 A 查询将被 Fake-IP 接管（实测 198.18.0.4）",
            "结论：解析成功：diag.example.test A → 10.0.0.1（NOERROR，18 ms，运行中的核心）",
            "配置说明：经运行中的核心诊断：使用当前运行配置（已与最新保存的 DNS 设置一致）。",
            "[规则摘要]",
            "用户普通规则：1 条（启用 1 条）",
            "进程规则：1 条（启用 1 条；上限 200 条）",
            "订阅规则：1 条",
            "策略建议：1 项",
            "进程匹配模式：strict",
            "需重启核心：是",
            "[配置统计]",
            "配置总数：1（本地 0 / 远程 1 / 合并 0）",
            "启用配置：1",
            "开启自动更新：1",
            "存在错误的配置：1",
            "[基础设置与托盘]",
            "关闭行为：minimize_to_tray（最小化到系统托盘）",
            "开机启动：平台支持=是；已启用=是；与当前程序一致=否；需要修复=是；已被启动应用禁用=否；错误=AUTOSTART_ERROR_SENTINEL",
            "本次启动：由开机启动拉起=是；启动时最小化=是；识别参数=--autostart",
            "托盘图标可用（基础设置）：是",
            "托盘快照：可用=是；tooltip=LanBridge · 核心：运行中（就绪） · 系统代理：已接管；核心状态=核心：运行中（就绪）；核心操作=停止核心；核心操作可用=是；系统代理状态=系统代理：已接管；系统代理操作=关闭系统代理；系统代理操作可用=是；最近错误=上次操作失败：token=***",
            "基础设置说明：基础设置提示 token=***",
            "[崩溃与稳定性]",
            "崩溃日志文件：%USERPROFILE%\\AppData\\Roaming\\com.lanbridge.desktop\\logs\\crash.log；当前文件=2048 字节；轮转备份=512 字节（保留上限 1 份）；单文件上限=524288 字节",
            "崩溃记录总数：2；无法解析的行：0；本次导出列出最近 2 条",
            "最近崩溃：2023-11-14 22:13:20 UTC（Unix 毫秒：1700000000500）；类型=前端未捕获错误（frontend_error）；来源=WebView 前端",
            "最近记录（按时间倒序）：",
            "- 2023-11-14 22:13:20 UTC（Unix 毫秒：1700000000500）；类型=前端未捕获错误（frontend_error）；来源=WebView 前端；版本=0.1.0；摘要=未捕获错误 token=***；位置=%USERPROFILE%\\app\\main.tsx:12:3 api_key=***",
            "- 2023-11-14 22:13:20 UTC（Unix 毫秒：1700000000000）；类型=Rust 异常（panic）（rust_panic）；来源=Rust 后端；版本=0.1.0；摘要=boom token=***；位置=%USERPROFILE%\\src\\main.rs:10:5；详情=线程：main",
            "说明：崩溃记录已脱敏并截断，仅含类型、时间、摘要与位置摘要，不包含内存转储、完整堆栈或凭据。",
            "[最近核心日志]",
            "token=***",
            "password: \"***\"",
            "[说明]",
        ] {
            assert!(output.contains(expected), "报告缺少预期内容：{expected}\n---报告---\n{output}");
        }
        // 崩溃详情（异常栈）单行化、脱敏并替换用户目录前缀
        let crash_detail_line = output
            .lines()
            .find(|line| line.contains("摘要=未捕获错误 token=***"))
            .expect("崩溃详情行");
        assert!(
            crash_detail_line.contains(
                "详情=TypeError: token=***   at fn (%USERPROFILE%\\app\\main.tsx:12:3) password: ***"
            ),
            "崩溃详情行：{crash_detail_line}"
        );
    }

    #[test]
    fn render_excludes_sensitive_sentinels_and_redacts_user_paths() {
        let input = sample_input();
        let output = render_diagnostics(&input, Some(USER_PROFILE));

        for forbidden in [
            "RULE_ID_SENTINEL",
            "RULE_PAYLOAD_SENTINEL",
            "RULE_POLICY_SENTINEL",
            "PROCESS_ID_SENTINEL",
            "PROCESS_NAME_SENTINEL",
            "PROCESS_POLICY_SENTINEL",
            "SUB_RULE_SENTINEL",
            "POLICY_OPTION_SENTINEL",
            "RULES_PROFILE_SENTINEL",
            "DNS_PROFILE_SENTINEL",
            "PROFILE_ID_SENTINEL",
            "PROFILE_NAME_SENTINEL",
            "SUB_URL_SENTINEL",
            "PROFILE_FILE_SENTINEL",
            "PROFILE_ERROR_SENTINEL",
            "10.9.8.7",
            "10.9.8.8",
            "10.9.8.9",
            "10.9.8.10",
            "policy-sentinel.test",
            "dns-filter-sentinel.test",
            "10.9.8.99",
            "corp-proxy:8080",
            "old\\lanbridge.exe",
            "new\\lanbridge.exe",
            "Alice",
            "abc123",
            "hunter2",
            "exitsecret",
            "exitlogsecret",
            "coresecret",
            "proxysecret",
            "tunsecret",
            "basicsecret",
            "traysecret",
            "crashsecret",
            "crashloc",
            "crashdetail",
            "crashpw",
            "crashpanic",
            "working\\mihomo",
            "wintun.sys",
            "\u{1b}",
        ] {
            assert!(
                !output.contains(forbidden),
                "报告不应包含敏感内容：{forbidden}\n---报告---\n{output}"
            );
        }
        assert!(!output.contains("current_proxy_server"));
        assert!(!output.contains("currentProxyServer"));
        assert!(!output.contains("entryCommand"));
        assert!(!output.contains("expectedCommand"));
        assert!(!output.contains("currentExe"));
        assert!(!output.contains("appliedAddress"));
        assert!(!output.contains("adapterIfIndex"));
        assert!(!output.contains("lastError"));
        assert!(!output.contains("recentLogs"));
        assert!(!output.contains("sub.example.com"));
        assert!(!output.contains("secret="));

        // 用户目录前缀大小写不敏感与正斜杠兼容
        assert_eq!(
            redact_user_path("c:\\users\\alice\\AppData\\x", Some("C:\\Users\\Alice")),
            "%USERPROFILE%\\AppData\\x"
        );
        assert_eq!(
            redact_user_path("C:/Users/Alice/AppData/x", Some("C:\\Users\\Alice\\")),
            "%USERPROFILE%/AppData/x"
        );
        assert_eq!(redact_user_path("D:\\data\\x", Some("C:\\Users\\Alice")), "D:\\data\\x");
        assert_eq!(redact_user_path("C:\\Users\\Alice\\x", None), "C:\\Users\\Alice\\x");
        assert_eq!(redact_user_path("C:\\Users\\Alice\\x", Some("  ")), "C:\\Users\\Alice\\x");
    }

    #[test]
    fn render_handles_empty_logs_and_stopped_core_branches() {
        let mut input = sample_input();
        input.core_status.running = false;
        input.core_status.pid = None;
        input.core_status.uptime_secs = None;
        input.core_status.last_exit = None;
        input.runtime.process_running = false;
        input.runtime.ready = false;
        input.runtime.controller_reachable = false;
        input.runtime.version = None;
        input.runtime.version_matches_expected = None;
        input.runtime.config = None;
        input.runtime.message = Some("核心进程未运行".to_string());
        input.logs.entries.clear();
        input.logs.total_buffered = 0;
        input.logs.log_file_path = None;
        input.logs.log_file_size_bytes = None;
        input.logs.log_file_error = Some("打开核心日志文件失败：token=logfileerr".to_string());
        input.dns.override_enabled = false;
        input.dns.settings = DnsSettings::default();
        input.dns_diagnosis = None;
        input.rules.rules.clear();
        input.rules.process_rules.clear();
        input.rules.subscription_rules.clear();
        input.rules.policy_options.clear();
        input.rules.core_running = false;
        input.rules.restart_required = false;
        input.profiles.clear();
        input.tun.platform_supported = false;
        input.tun.message = None;
        input.system_proxy.message = None;
        input.basic.message = None;
        input.crash_log.entries.clear();
        input.crash_log.total_entries = 0;
        input.crash_log.file_size_bytes = 0;
        input.crash_log.backup_size_bytes = 0;
        input.crash_log.truncated = false;
        input.crash_log.invalid_lines = 0;
        input.crash_log.read_error =
            Some("读取当前日志失败：token=crashreaderr".to_string());

        let output = render_diagnostics(&input, Some(USER_PROFILE));
        for expected in [
            "进程状态：已停止",
            "PID：—",
            "运行时长：— 秒",
            "最近退出：无",
            "运行时：进程存活=否；已就绪=否；Controller 可达=否；版本=—；版本符合预期=—；说明=核心进程未运行",
            "运行时配置：未获取",
            "日志文件：路径=—；大小=— 字节；内存缓冲=0 条；写入错误=打开核心日志文件失败：token=***",
            "（暂无核心日志）",
            "说明：未启用 DNS 覆写",
            "最近一次诊断：未执行（本次会话尚未进行 DNS 诊断）",
            "用户普通规则：0 条（启用 0 条）",
            "进程规则：0 条（启用 0 条；上限 200 条）",
            "配置总数：0（本地 0 / 远程 0 / 合并 0）",
            "基础设置说明：—",
            "崩溃记录总数：0；无法解析的行：0；本次导出列出最近 0 条",
            "最近崩溃：暂无",
            "最近记录：暂无（未记录到崩溃或未捕获错误）",
            "读取错误：读取当前日志失败：token=***",
        ] {
            assert!(output.contains(expected), "缺少预期内容：{expected}\n---报告---\n{output}");
        }
        assert!(!output.contains("crashreaderr"));
    }

    #[test]
    fn render_limits_logs_to_latest_100_entries() {
        let mut input = sample_input();
        input.logs.entries = (1..=105u64)
            .map(|index| MihomoLogEntry {
                seq: index,
                timestamp_ms: 1_700_000_000_000 + index,
                stream: if index % 2 == 0 {
                    MihomoLogStream::Stderr
                } else {
                    MihomoLogStream::Stdout
                },
                message: format!("entry-{index:04}"),
            })
            .collect();
        input.logs.total_buffered = 105;
        let output = render_diagnostics(&input, Some(USER_PROFILE));

        for index in 1..=5 {
            assert!(
                !output.contains(&format!("entry-{index:04}")),
                "超过 100 条的旧日志不应输出：entry-{index:04}"
            );
        }
        for index in 6..=105 {
            assert!(
                output.contains(&format!("entry-{index:04}")),
                "缺少最近日志：entry-{index:04}"
            );
        }
        assert!(output.contains("[stderr] entry-0104"));
        assert!(output.contains("[stdout] entry-0105"));
        assert!(!output.contains("entry-0106"));
    }

    #[test]
    fn render_sanitizes_multiline_and_control_characters_in_fields() {
        let mut input = sample_input();
        input.core_info.message = Some("line1\npassword: topsecret\u{1b}[31m red".to_string());
        input.system_proxy.message = Some("GET https://bob:pw123@example.com/sub?token=t1 next=ok".to_string());
        input.rules.process_find_mode = "strict\nsecret=modesecret".to_string();
        input.basic.message = Some("first\r\nsecond token=basic2".to_string());
        let output = render_diagnostics(&input, Some(USER_PROFILE));

        assert!(!output.contains("topsecret"));
        assert!(!output.contains("pw123"));
        assert!(!output.contains("t1"));
        assert!(!output.contains("modesecret"));
        assert!(!output.contains("basic2"));
        assert!(!output.contains('\u{1b}'));
        assert!(output.contains("password: ***"), "{output}");
        assert!(output.contains("token=***"), "{output}");
        assert!(output.contains("https://***@example.com/sub?token=*** next=ok"));
        // 换行字段被压成单行，不产生额外行
        let line = output
            .lines()
            .find(|line| line.starts_with("说明：line1"))
            .expect("core message line");
        assert!(line.contains("red"), "ANSI 被去除后应保留普通文本：{line}");
    }

    #[test]
    fn render_keeps_each_recent_log_entry_on_one_line() {
        let mut input = sample_input();
        input.logs.entries = vec![
            MihomoLogEntry {
                seq: 1,
                timestamp_ms: 1_700_000_000_000,
                stream: MihomoLogStream::Stdout,
                message: "first line\r\nsecond\tpart".to_string(),
            },
            MihomoLogEntry {
                seq: 2,
                timestamp_ms: 1_700_000_000_001,
                stream: MihomoLogStream::Stderr,
                message: "third\nfourth\rfifth".to_string(),
            },
        ];
        input.logs.total_buffered = 2;
        let output = render_diagnostics(&input, Some(USER_PROFILE));
        let lines: Vec<&str> = output.lines().collect();
        let start = lines
            .iter()
            .position(|line| *line == "[最近核心日志]")
            .expect("日志区块");
        let end = lines
            .iter()
            .position(|line| *line == "[说明]")
            .expect("说明区块");
        let log_lines: Vec<&str> = lines[start + 1..end]
            .iter()
            .copied()
            .filter(|line| !line.is_empty())
            .collect();
        assert_eq!(log_lines.len(), 2, "每条日志只应占一行：{log_lines:?}");
        assert!(log_lines[0].starts_with("- "), "{log_lines:?}");
        assert!(
            log_lines[0].contains("[stdout] first line second part"),
            "{log_lines:?}"
        );
        assert!(
            log_lines[1].contains("[stderr] third fourth fifth"),
            "{log_lines:?}"
        );
        assert!(!output.contains('\t'));
        // 折叠不会把相邻文本拼接在一起
        assert!(!output.contains("first linesecondpart"));
    }

    #[test]
    fn render_reports_startup_approved_disabled_state() {
        let mut input = sample_input();
        input.basic.autostart.enabled = true;
        input.basic.autostart.matches_current = true;
        input.basic.autostart.stale = false;
        input.basic.autostart.startup_approved_disabled = true;
        input.basic.autostart.error = None;
        let output = render_diagnostics(&input, Some(USER_PROFILE));
        assert!(
            output.contains(
                "开机启动：平台支持=是；已启用=是；与当前程序一致=是；需要修复=否；已被启动应用禁用=是；错误=—"
            ),
            "{output}"
        );
    }

    #[test]
    fn diagnostics_file_name_uses_compact_utc_timestamp() {
        assert_eq!(
            diagnostics_file_name(1_700_000_000_000),
            "lanbridge-diagnostics-20231114-221320.txt"
        );
        assert_eq!(
            diagnostics_file_name(0),
            "lanbridge-diagnostics-19700101-000000.txt"
        );
    }
}
