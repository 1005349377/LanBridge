//! Mihomo 核心相关数据模型。

use serde::Serialize;

/// 核心二进制检测状态（对应 `get_mihomo_core_info` 返回值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MihomoCoreStatus {
    /// 文件存在，SHA-256 与预期一致，版本探测通过
    Ready,
    /// 未找到二进制文件
    Missing,
    /// 文件存在但 SHA-256 与预期不一致（出于安全考虑不会执行该文件）
    ChecksumMismatch,
    /// 完整性校验通过，但版本与项目固定的预期版本不一致
    VersionMismatch,
    /// 无法执行 `-v` 版本探测（进程启动失败、非零退出或输出无法解析）
    ProbeFailed,
}

/// Mihomo 核心二进制信息。只描述二进制是否就绪，不包含任何运行状态。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoCoreInfo {
    pub status: MihomoCoreStatus,
    /// 二进制是否通过校验并可用于后续启动流程
    pub available: bool,
    /// 项目固定的预期版本（如 `v1.19.35`）
    pub expected_version: String,
    /// 实际探测到的版本号
    pub version: Option<String>,
    /// `mihomo -v` 输出的第一行完整文本
    pub version_line: Option<String>,
    /// 二进制构建标签（`Use tags: ...`）
    pub tags: Option<String>,
    /// 解析到的二进制绝对路径
    pub path: Option<String>,
    pub binary_size_bytes: Option<u64>,
    /// 实际计算得到的 SHA-256（小写十六进制）
    pub sha256: Option<String>,
    pub checksum_ok: bool,
    /// 固定的官方发布来源
    pub source_url: String,
    /// 面向用户的错误说明（仅在非 Ready 时出现）
    pub message: Option<String>,
}

/// Mihomo 端口配置（默认值来自 PROJECT_SPEC.md 第 3 节建议端口）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoPorts {
    /// HTTP 代理端口
    pub http: u16,
    /// SOCKS 代理端口
    pub socks: u16,
    /// 混合代理端口
    pub mixed: u16,
    /// Controller API 端口（仅绑定 127.0.0.1）
    pub controller: u16,
}

impl Default for MihomoPorts {
    fn default() -> Self {
        Self {
            http: 7890,
            socks: 7891,
            mixed: 7893,
            controller: 9090,
        }
    }
}

impl MihomoPorts {
    /// 按固定顺序返回 (端口角色, 端口号)，用于端口检查与后续配置生成。
    pub fn entries(&self) -> [PortRole; 4] {
        [
            PortRole::Http,
            PortRole::Socks,
            PortRole::Mixed,
            PortRole::Controller,
        ]
    }

    pub fn port_of(&self, role: PortRole) -> u16 {
        match role {
            PortRole::Http => self.http,
            PortRole::Socks => self.socks,
            PortRole::Mixed => self.mixed,
            PortRole::Controller => self.controller,
        }
    }
}

/// 端口角色（与 `MihomoPorts` 字段一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortRole {
    Http,
    Socks,
    Mixed,
    Controller,
}

/// 单个端口的检查结果。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortCheckItem {
    pub role: PortRole,
    pub port: u16,
    pub available: bool,
    /// 不可用时的可读原因；可用时为 None
    pub message: Option<String>,
}

/// 端口检查报告（真实对 `127.0.0.1:port` 执行 bind 探测）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortCheckReport {
    pub all_available: bool,
    pub items: Vec<PortCheckItem>,
}

/// `prepare_mihomo_config` 的返回结构。注意：不包含 Controller Secret。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoConfigInfo {
    /// 生成的运行配置路径
    pub config_path: String,
    /// Mihomo 工作目录（`-d` 参数）
    pub working_dir: String,
    /// 本次调用是否写入/更新了配置文件
    pub generated: bool,
    /// 配置已写入且全部端口可用，可供 P1-003 启动核心使用
    pub ready: bool,
    pub ports: MihomoPorts,
    /// Controller 实际监听地址，固定为 `127.0.0.1:<port>`
    pub controller_listen: String,
    pub mode: String,
    pub log_level: String,
    pub port_check: PortCheckReport,
    /// 未就绪时的可读说明
    pub message: Option<String>,
}

/// 最近一次 Mihomo 进程退出的记录（不含 Secret）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoExitInfo {
    /// 退出被记录的时间（Unix 毫秒）
    pub timestamp_ms: u64,
    /// 进程退出码；被系统强制终止且无退出码时为 None
    pub exit_code: Option<i32>,
    /// true = 非用户停止导致的退出（崩溃、被杀等）；false = 用户通过 stop 停止
    pub unexpected: bool,
    /// 面向用户的可读说明（已脱敏）
    pub message: String,
    /// 退出前后若干条脱敏日志片段（最多 8 条）
    pub recent_logs: Vec<String>,
}

/// Mihomo 进程当前状态（`get_mihomo_status` 返回值）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MihomoStatus {
    /// 进程当前是否存活
    pub running: bool,
    /// 当前进程 PID（仅在运行时存在）
    pub pid: Option<u32>,
    /// 本次启动时间（Unix 毫秒，仅在运行时存在）
    pub started_at_ms: Option<u64>,
    /// 已运行秒数（仅在运行时存在）
    pub uptime_secs: Option<u64>,
    /// 运行工作目录（`-d` 参数）；启动过至少一次后保留
    pub working_dir: Option<String>,
    /// 运行配置文件路径（`-f` 参数）；启动过至少一次后保留
    pub config_path: Option<String>,
    /// Controller 监听地址（固定回环）
    pub controller_listen: String,
    /// 最近一次退出记录；从未退出过为 None
    pub last_exit: Option<MihomoExitInfo>,
}
