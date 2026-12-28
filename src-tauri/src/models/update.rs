//! 应用 / 核心自动更新状态模型（P5-003）。
//!
//! 这些结构体直接序列化给前端；字段均为状态描述，不包含更新包暂存路径或任何凭据。

use serde::{Deserialize, Serialize};

/// 默认更新清单地址（项目 GitHub Release 的 `latest.json`）；可在设置页修改。
pub const DEFAULT_UPDATE_ENDPOINT: &str =
    "https://github.com/1005349377/LanBridge/releases/latest/download/latest.json";

/// 更新设置（持久化于 SQLite `app_settings` 的 `update_settings` 键）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateSettings {
    /// 更新清单地址（必须为 HTTPS；本机回环地址允许 HTTP 以便本地验收）
    pub endpoint: String,
    /// 启动后自动检查一次更新（默认关闭，避免无提示联网）
    pub auto_check: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_UPDATE_ENDPOINT.to_string(),
            auto_check: false,
        }
    }
}

/// 更新阶段（应用与核心共用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdatePhase {
    /// 尚未检查
    Idle,
    /// 正在获取并校验更新清单
    Checking,
    /// 已是最新（或更新源未提供该项更新）
    UpToDate,
    /// 发现可用更新
    Available,
    /// 正在下载
    Downloading,
    /// 正在校验（SHA-256 / 签名 / 候选核心探测）
    Verifying,
    /// 应用更新包已下载并校验通过，可安装
    Ready,
    /// 正在安装（启动安装程序 / 替换核心）
    Installing,
    /// 核心已更新并通过校验
    Updated,
    /// 失败（错误信息见 `error`）
    Error,
}

/// 可用的应用更新信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableAppUpdate {
    pub version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    /// 安装包本地文件名（由清单 URL 推导并净化）
    pub file_name: String,
    pub size: Option<u64>,
    /// 清单声明的安装包 SHA-256（小写十六进制）
    pub sha256: String,
}

/// 可用的核心更新信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableCoreUpdate {
    pub version: String,
    pub notes: Option<String>,
    pub sha256: String,
    pub size: Option<u64>,
    /// 清单提供的镜像数量（按顺序回退尝试）
    pub mirror_count: u32,
}

/// 下载进度。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    /// 0–100；总大小未知时为 `None`
    pub percent: Option<u8>,
    /// 核心更新当前尝试的镜像序号（从 1 开始）
    pub source_index: Option<u32>,
    /// 核心更新镜像总数
    pub source_total: Option<u32>,
}

/// 应用更新状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateState {
    pub current_version: String,
    pub phase: UpdatePhase,
    pub available: Option<AvailableAppUpdate>,
    pub progress: Option<UpdateProgress>,
    /// 面向用户的状态说明（如「发现新版本 v0.1.1」「当前已是最新版本」）
    pub message: Option<String>,
    /// 失败原因（面向用户、已脱敏）
    pub error: Option<String>,
    pub last_checked_at_ms: Option<u64>,
    pub auto_check: bool,
}

/// 核心更新状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreUpdateState {
    /// 当前核心文件探测到的版本（未探测到时为 `None`）
    pub installed_version: Option<String>,
    /// 当前核心文件 SHA-256
    pub installed_sha256: Option<String>,
    /// 当前期望版本（项目固定值或已通过校验的核心更新记录）
    pub expected_version: String,
    pub phase: UpdatePhase,
    pub available: Option<AvailableCoreUpdate>,
    pub progress: Option<UpdateProgress>,
    pub message: Option<String>,
    pub error: Option<String>,
    pub last_checked_at_ms: Option<u64>,
}

/// 一次返回给前端的完整更新状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub app: AppUpdateState,
    pub core: CoreUpdateState,
    pub settings: UpdateSettings,
}
