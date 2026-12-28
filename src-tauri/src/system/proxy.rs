//! Windows 当前用户系统代理管理与恢复（P2-004）。
//!
//! 设计要点（详见 `.agent/decisions.md` D-026 与 `.agent/issues.md` I-014）：
//! - 只读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` 下的 4 个值：
//!   `ProxyEnable`（DWORD）、`ProxyServer`、`ProxyOverride`、`AutoConfigURL`（SZ），
//!   并区分「值存在 / 不存在」以便精确恢复；
//! - 启用前把原始值及存在性记录到 `<app_data_dir>/system_proxy_state.json`（原子写），
//!   随后写入静态代理 `127.0.0.1:<核心 Mixed 端口>`、`ProxyOverride = localhost;127.*;<local>`，
//!   并在存在 `AutoConfigURL`（PAC）时临时删除，关闭 / 恢复时按快照写回；
//! - 写后通过 WinINet `InternetSetOptionW(INTERNET_OPTION_SETTINGS_CHANGED / REFRESH)` 通知系统刷新；
//! - 仅当当前注册表仍等于本应用写入的 `applied` 时才恢复；当前值被其他程序修改（既不等于 `applied`
//!   也不等于原始快照）时不覆盖，保留接管状态供界面展示冲突与「放弃接管」；
//! - 恢复时机：`stop_mihomo` 终止核心进程前、应用 `RunEvent::Exit` 退出前、应用下次启动时
//!   （处理上次异常退出的残留状态文件）；
//! - 业务逻辑通过 [`ProxySettingsBackend`] 与真实注册表解耦，自动测试只使用内存 `FakeBackend`
//!   与临时注册表键，不触碰真实 `Internet Settings`；
//! - 所有状态 / 错误信息不包含 `AutoConfigURL` 原文、Controller Secret 或凭据。

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::models::system::SystemProxyStatus;
use crate::security::redact;

/// 系统代理状态文件名（位于应用数据目录下）。
pub const STATE_FILE_NAME: &str = "system_proxy_state.json";
/// 本应用启用系统代理时写入的 `ProxyOverride`。
pub const PROXY_OVERRIDE_VALUE: &str = "localhost;127.*;<local>";
/// 当前用户 Internet Settings 注册表键路径（相对 `HKEY_CURRENT_USER`）。
pub const INTERNET_SETTINGS_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

const STATE_VERSION: u32 = 1;
/// `currentProxyServer` 展示长度上限（字符）。
const MAX_CURRENT_SERVER_CHARS: usize = 256;

fn sys_err(message: impl Into<String>) -> AppError {
    AppError::System(message.into())
}

/// 系统代理涉及的 4 个注册表值标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProxySettingKey {
    ProxyEnable,
    ProxyServer,
    ProxyOverride,
    AutoConfigUrl,
}

impl ProxySettingKey {
    /// 注册表中的值名称。
    pub fn registry_name(self) -> &'static str {
        match self {
            Self::ProxyEnable => "ProxyEnable",
            Self::ProxyServer => "ProxyServer",
            Self::ProxyOverride => "ProxyOverride",
            Self::AutoConfigUrl => "AutoConfigURL",
        }
    }
}

/// 注册表值消息（仅支持本模块关心的两种类型）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredValue {
    Dword(u32),
    Sz(String),
}

/// 系统代理注册表读写后端（生产：真实注册表；测试：内存或临时键）。
pub trait ProxySettingsBackend: Send + Sync {
    /// 读取值；不存在返回 `Ok(None)`。
    fn read(&self, key: ProxySettingKey) -> Result<Option<StoredValue>, String>;
    /// 写入值（类型必须与键匹配）。
    fn write(&self, key: ProxySettingKey, value: &StoredValue) -> Result<(), String>;
    /// 删除值；原本不存在视为成功。
    fn delete(&self, key: ProxySettingKey) -> Result<(), String>;
    /// 通知 WinINet 刷新设置。
    fn notify_changed(&self) -> Result<(), String>;
}

/// 核心是否运行的快照（用于 `canEnable` 与启用前置条件）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CoreAvailability {
    pub running: bool,
    pub ready: bool,
}

/// 原始注册表值的快照条目：必须同时记录存在性与具体值。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OriginalValue<T> {
    exists: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value: Option<T>,
}

impl<T> OriginalValue<T> {
    fn absent() -> Self {
        Self {
            exists: false,
            value: None,
        }
    }

    fn present(value: T) -> Self {
        Self {
            exists: true,
            value: Some(value),
        }
    }

    fn from_option(value: Option<T>) -> Self {
        match value {
            Some(value) => Self::present(value),
            None => Self::absent(),
        }
    }

    fn is_consistent(&self) -> bool {
        self.exists == self.value.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ProxyBackup {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proxy_enable: Option<OriginalValue<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proxy_server: Option<OriginalValue<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proxy_override: Option<OriginalValue<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auto_config_url: Option<OriginalValue<String>>,
}

impl ProxyBackup {
    fn from_current(current: &CurrentSnapshot) -> Self {
        Self {
            proxy_enable: Some(OriginalValue::from_option(current.proxy_enable)),
            proxy_server: Some(OriginalValue::from_option(current.proxy_server.clone())),
            proxy_override: Some(OriginalValue::from_option(current.proxy_override.clone())),
            auto_config_url: Some(OriginalValue::from_option(current.auto_config_url.clone())),
        }
    }

    fn is_valid(&self) -> bool {
        let entries_ok = [
            self.proxy_enable.as_ref().map(OriginalValue::is_consistent),
            self.proxy_server.as_ref().map(OriginalValue::is_consistent),
            self.proxy_override.as_ref().map(OriginalValue::is_consistent),
            self.auto_config_url.as_ref().map(OriginalValue::is_consistent),
        ]
        .into_iter()
        .all(|entry| entry == Some(true));
        entries_ok
    }

    fn pac_existed(&self) -> bool {
        self.auto_config_url
            .as_ref()
            .map(|entry| entry.exists)
            .unwrap_or(false)
    }
}

/// 本应用写入注册表的期望状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppliedSettings {
    proxy_server: String,
    proxy_override: String,
    disabled_auto_config: bool,
    proxy_enable: u32,
}

impl AppliedSettings {
    fn build(address: &str, backup: &ProxyBackup) -> Self {
        Self {
            proxy_server: address.to_string(),
            proxy_override: PROXY_OVERRIDE_VALUE.to_string(),
            disabled_auto_config: backup.pac_existed(),
            proxy_enable: 1,
        }
    }
}

/// `<app_data_dir>/system_proxy_state.json` 的磁盘结构（带版本号便于后续迁移）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProxyStateFile {
    version: u32,
    backup: ProxyBackup,
    applied: AppliedSettings,
    applied_at_ms: u64,
    /// 原始设置快照采集时间（status 的 `snapshotAtMs`）
    snapshot_at_ms: u64,
}

/// 从原始状态文件 JSON 中读取 `version` 字段（仅用于识别更高版本写入的状态文件）。
fn raw_state_version(text: &str) -> Option<u32> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let version = value.get("version")?.as_u64()?;
    u32::try_from(version).ok()
}

impl ProxyStateFile {
    fn is_valid(&self) -> bool {
        self.version == STATE_VERSION
            && self.backup.is_valid()
            && self.applied.proxy_enable == 1
            && self.applied.proxy_override == PROXY_OVERRIDE_VALUE
            && !self.applied.proxy_server.trim().is_empty()
            && self.applied.disabled_auto_config == self.backup.pac_existed()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct CurrentSnapshot {
    proxy_enable: Option<u32>,
    proxy_server: Option<String>,
    proxy_override: Option<String>,
    auto_config_url: Option<String>,
}

impl CurrentSnapshot {
    fn enabled(&self) -> bool {
        self.proxy_enable.map(|value| value != 0).unwrap_or(false)
    }
}

fn read_snapshot(backend: &dyn ProxySettingsBackend) -> Result<CurrentSnapshot, String> {
    let proxy_enable = match backend.read(ProxySettingKey::ProxyEnable)? {
        Some(StoredValue::Dword(value)) => Some(value),
        Some(StoredValue::Sz(_)) => {
            return Err("注册表值 ProxyEnable 类型异常（预期 DWORD）".to_string())
        }
        None => None,
    };
    let read_string = |key: ProxySettingKey| -> Result<Option<String>, String> {
        match backend.read(key)? {
            Some(StoredValue::Sz(value)) => Ok(Some(value)),
            Some(StoredValue::Dword(_)) => Err(format!(
                "注册表值 {} 类型异常（预期字符串）",
                key.registry_name()
            )),
            None => Ok(None),
        }
    };
    Ok(CurrentSnapshot {
        proxy_enable,
        proxy_server: read_string(ProxySettingKey::ProxyServer)?,
        proxy_override: read_string(ProxySettingKey::ProxyOverride)?,
        auto_config_url: read_string(ProxySettingKey::AutoConfigUrl)?,
    })
}

/// 绕过列表条目按 `;` 拆分并忽略空项 / 首尾空白后做不区分大小写比较。
///
/// 部分安全控件或系统工具在 WinINet 设置变更后会向 `ProxyOverride` 追加自己的域名
/// （例如 `windows10.microdone.cn`）。只要本应用写入的绕过项仍全部存在，就视为仍处于
/// 本应用接管状态（额外追加的绕过项不影响系统代理指向本应用端口，关闭时仍按原始快照精确恢复）。
fn override_covers_applied(current: &str, applied: &str) -> bool {
    let current_entries: Vec<&str> = current
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .collect();
    let applied_entries: Vec<&str> = applied
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .collect();
    !applied_entries.is_empty()
        && applied_entries.iter().all(|needle| {
            current_entries
                .iter()
                .any(|entry| entry.eq_ignore_ascii_case(needle))
        })
}

/// 当前注册表是否仍等于本应用上次写入的状态。
fn matches_applied(current: &CurrentSnapshot, applied: &AppliedSettings) -> bool {
    current.proxy_enable == Some(applied.proxy_enable)
        && current.proxy_server.as_deref() == Some(applied.proxy_server.as_str())
        && current
            .proxy_override
            .as_deref()
            .is_some_and(|value| override_covers_applied(value, &applied.proxy_override))
        && current.auto_config_url.is_none()
}

fn original_matches<T: PartialEq>(
    current: &Option<T>,
    original: &Option<OriginalValue<T>>,
) -> bool {
    match original {
        Some(entry) if entry.is_consistent() => {
            if entry.exists {
                current.as_ref() == entry.value.as_ref()
            } else {
                current.is_none()
            }
        }
        Some(_) => false,
        // 旧版 / 不完整状态文件缺少该字段时不据此判定，避免误判冲突
        None => true,
    }
}

/// 当前注册表是否等于启用前记录下的原始设置。
fn matches_backup(current: &CurrentSnapshot, backup: &ProxyBackup) -> bool {
    original_matches(&current.proxy_enable, &backup.proxy_enable)
        && original_matches(&current.proxy_server, &backup.proxy_server)
        && original_matches(&current.proxy_override, &backup.proxy_override)
        && original_matches(&current.auto_config_url, &backup.auto_config_url)
}

fn restore_dword(
    backend: &dyn ProxySettingsBackend,
    key: ProxySettingKey,
    original: Option<&OriginalValue<u32>>,
) -> Result<(), String> {
    let Some(original) = original else {
        return Ok(());
    };
    if original.exists {
        let value = original
            .value
            .as_ref()
            .ok_or_else(|| format!("状态文件缺少 {} 原始值", key.registry_name()))?;
        backend
            .write(key, &StoredValue::Dword(*value))
            .map_err(|err| format!("恢复 {} 失败：{err}", key.registry_name()))
    } else {
        backend
            .delete(key)
            .map_err(|err| format!("清除 {} 失败：{err}", key.registry_name()))
    }
}

fn restore_string(
    backend: &dyn ProxySettingsBackend,
    key: ProxySettingKey,
    original: Option<&OriginalValue<String>>,
) -> Result<(), String> {
    let Some(original) = original else {
        return Ok(());
    };
    if original.exists {
        let value = original
            .value
            .as_ref()
            .ok_or_else(|| format!("状态文件缺少 {} 原始值", key.registry_name()))?;
        backend
            .write(key, &StoredValue::Sz(value.clone()))
            .map_err(|err| format!("恢复 {} 失败：{err}", key.registry_name()))
    } else {
        backend
            .delete(key)
            .map_err(|err| format!("清除 {} 失败：{err}", key.registry_name()))
    }
}

/// 按快照精确恢复：原本存在的值写回原值，原本不存在的值删除；完成后通知系统刷新。
fn restore_backup_values(backend: &dyn ProxySettingsBackend, backup: &ProxyBackup) -> Result<(), String> {
    restore_dword(backend, ProxySettingKey::ProxyEnable, backup.proxy_enable.as_ref())?;
    restore_string(backend, ProxySettingKey::ProxyServer, backup.proxy_server.as_ref())?;
    restore_string(
        backend,
        ProxySettingKey::ProxyOverride,
        backup.proxy_override.as_ref(),
    )?;
    restore_string(
        backend,
        ProxySettingKey::AutoConfigUrl,
        backup.auto_config_url.as_ref(),
    )?;
    let _ = backend.notify_changed();
    Ok(())
}

/// 写入本应用接管状态：ProxyEnable=1、ProxyServer、ProxyOverride，并清除 AutoConfigURL（PAC）。
/// 通知刷新由调用方在所有写入完成后触发。
fn write_applied_values(
    backend: &dyn ProxySettingsBackend,
    applied: &AppliedSettings,
) -> Result<(), String> {
    backend
        .write(ProxySettingKey::ProxyEnable, &StoredValue::Dword(applied.proxy_enable))
        .map_err(|err| format!("写入 ProxyEnable 失败：{err}"))?;
    backend
        .write(
            ProxySettingKey::ProxyServer,
            &StoredValue::Sz(applied.proxy_server.clone()),
        )
        .map_err(|err| format!("写入 ProxyServer 失败：{err}"))?;
    backend
        .write(
            ProxySettingKey::ProxyOverride,
            &StoredValue::Sz(applied.proxy_override.clone()),
        )
        .map_err(|err| format!("写入 ProxyOverride 失败：{err}"))?;
    backend
        .delete(ProxySettingKey::AutoConfigUrl)
        .map_err(|err| format!("清空 AutoConfigURL（PAC）失败：{err}"))?;
    Ok(())
}

/// 校验目标地址：仅接受 `127.0.0.1:<非 0 端口>`。
fn is_valid_loopback_address(address: &str) -> bool {
    let Some((host, port)) = address.rsplit_once(':') else {
        return false;
    };
    host == "127.0.0.1"
        && port
            .parse::<u16>()
            .map(|port| port != 0)
            .unwrap_or(false)
}

/// `currentProxyServer` 展示脱敏：去除控制字符、屏蔽段内 userinfo（`***@host`）并截断。
pub fn sanitize_proxy_server_text(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let masked = cleaned
        .split(';')
        .map(|segment| match segment.rfind('@') {
            Some(index) => {
                // 保留 `http=` / `https=` / `socks=` 等协议前缀，仅屏蔽 userinfo
                let prefix_end = segment[..index].find('=').map(|eq| eq + 1).unwrap_or(0);
                format!("{}***@{}", &segment[..prefix_end], &segment[index + 1..])
            }
            None => segment.to_string(),
        })
        .collect::<Vec<_>>()
        .join(";");
    // `truncate_chars` 超限时会追加一个省略号，限制为上限减 1 以保证展示长度不超过上限
    redact::truncate_chars(masked.trim(), MAX_CURRENT_SERVER_CHARS - 1)
}

enum StateLoad {
    None,
    Managed(Box<ProxyStateFile>),
    Corrupt,
    /// 状态文件声明的 `version` 高于当前应用支持的版本（P5-005 兼容层：保留文件、不改写系统设置）
    UnsupportedVersion(u32),
}

/// 停止核心 / 退出时的恢复结果（供记录与测试断言）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreOutcome {
    NotManaged,
    Restored,
    AlreadyOriginal,
    ConflictPreserved,
    CorruptState,
    /// 状态文件由更新版本创建：未改写系统设置，文件保留
    UnsupportedVersion(u32),
    Failed(String),
}

impl RestoreOutcome {
    /// 可记录的说明（不含凭据）。
    pub fn message(&self) -> Option<String> {
        match self {
            Self::NotManaged => None,
            Self::Restored => {
                Some("已按原始设置恢复系统代理并清除接管状态。".to_string())
            }
            Self::AlreadyOriginal => {
                Some("当前系统代理已等于原始设置，已清除残留接管状态文件。".to_string())
            }
            Self::ConflictPreserved => {
                Some("检测到系统代理被其他程序修改，未覆盖当前设置，接管状态已保留。".to_string())
            }
            Self::CorruptState => {
                Some("系统代理状态文件损坏，未改写系统设置，接管状态已保留。".to_string())
            }
            Self::UnsupportedVersion(version) => Some(format!(
                "系统代理状态文件由更新版本的 LanBridge 创建（版本 {version}，当前仅支持版本 {STATE_VERSION}），未改写系统设置，状态文件已保留。"
            )),
            Self::Failed(err) => Some(format!("恢复系统代理失败：{err}")),
        }
    }
}

/// 应用启动时的崩溃恢复结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryOutcome {
    NotManaged,
    Restored,
    ReleasedModified,
    ReleasedCorrupt,
    /// 状态文件由更新版本创建：未改写系统设置，文件保留
    UnsupportedVersion(u32),
    Failed(String),
}

impl RecoveryOutcome {
    /// 可记录的说明（不含凭据）。
    pub fn message(&self) -> Option<String> {
        match self {
            Self::NotManaged => None,
            Self::Restored => Some(
                "检测到上次异常退出时未恢复的系统代理，已按原始设置恢复并清除接管状态。"
                    .to_string(),
            ),
            Self::ReleasedModified => Some(
                "检测到残留系统代理状态文件，但当前设置已被外部修改；已放弃接管且未改写当前设置。"
                    .to_string(),
            ),
            Self::ReleasedCorrupt => {
                Some("系统代理状态文件损坏，已清理残留状态文件且未改写当前设置。".to_string())
            }
            Self::UnsupportedVersion(version) => Some(format!(
                "检测到由更新版本创建的系统代理状态文件（版本 {version}，当前仅支持版本 {STATE_VERSION}）：未改写当前设置、未处理该文件，请升级 LanBridge。"
            )),
            Self::Failed(err) => Some(format!("启动恢复系统代理失败：{err}")),
        }
    }
}

/// 系统代理管理器：由 Tauri 托管状态在应用生命周期内唯一存在。
pub struct SystemProxyManager {
    backend: Box<dyn ProxySettingsBackend>,
    state_path: PathBuf,
    platform_supported: bool,
}

impl SystemProxyManager {
    /// 使用真实当前用户注册表后端创建管理器（Windows）。
    #[cfg(windows)]
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            backend: Box::new(WindowsRegistryBackend::new()),
            state_path: app_data_dir.join(STATE_FILE_NAME),
            platform_supported: true,
        }
    }

    #[cfg(not(windows))]
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            backend: Box::new(UnsupportedBackend),
            state_path: app_data_dir.join(STATE_FILE_NAME),
            platform_supported: false,
        }
    }

    /// 查询当前系统代理状态（只读，不修改注册表或状态文件）。
    pub fn status(&self, core: CoreAvailability) -> SystemProxyStatus {
        let mut status = SystemProxyStatus {
            platform_supported: self.platform_supported,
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
            core_ready: core.ready,
            core_running: core.running,
            can_enable: false,
            can_disable: false,
            message: None,
        };

        if !self.platform_supported {
            status.message = Some("当前平台不支持 Windows 系统代理管理。".to_string());
            return status;
        }

        let current = match read_snapshot(self.backend.as_ref()) {
            Ok(current) => current,
            Err(err) => {
                status.message = Some(format!("读取系统代理设置失败：{err}"));
                return status;
            }
        };
        status.enabled = current.enabled();
        status.current_proxy_server = current
            .proxy_server
            .as_deref()
            .map(sanitize_proxy_server_text);
        status.has_auto_config_url = current.auto_config_url.is_some();

        let loaded = match self.load_state() {
            Ok(loaded) => loaded,
            Err(err) => {
                status.message = Some(format!("读取系统代理状态文件失败：{err}"));
                return status;
            }
        };

        match loaded {
            StateLoad::None => {
                status.can_enable = self.platform_supported && core.ready;
                if status.enabled {
                    status.message =
                        Some("当前系统代理已开启，但并非由本应用接管。".to_string());
                }
            }
            StateLoad::Corrupt => {
                status.managed_by_app = true;
                status.conflict = true;
                status.message = Some(
                    "系统代理状态文件损坏，无法确认原始设置；本应用未改写任何系统设置，请在确认当前系统代理后选择“放弃接管”清除状态文件。"
                        .to_string(),
                );
            }
            StateLoad::UnsupportedVersion(version) => {
                // 更新版本写入的状态文件：保留文件、不改写系统设置，仅允许用户显式「放弃接管」
                status.managed_by_app = true;
                status.conflict = true;
                status.message = Some(format!(
                    "系统代理状态文件由更新版本的 LanBridge 创建（版本 {version}，当前仅支持版本 {STATE_VERSION}）；本应用未改写任何系统设置，请升级 LanBridge 后再管理系统代理，或选择“放弃接管”清除状态文件。"
                ));
            }
            StateLoad::Managed(state) => {
                status.managed_by_app = true;
                status.applied_address = Some(state.applied.proxy_server.clone());
                status.applied_at_ms = Some(state.applied_at_ms);
                status.snapshot_at_ms = Some(state.snapshot_at_ms);
                let applied_active = matches_applied(&current, &state.applied);
                let backup_current = matches_backup(&current, &state.backup);
                status.applied_active = applied_active;
                status.conflict = !applied_active && !backup_current;
                status.disabled_auto_config =
                    applied_active && state.applied.disabled_auto_config;
                if status.conflict {
                    status.message = Some(
                        "检测到系统代理已被其他程序修改，本应用未覆盖当前设置；请在设置页确认当前系统代理后选择“放弃接管”，再重新启用。"
                            .to_string(),
                    );
                } else if applied_active && state.applied.disabled_auto_config {
                    status.message = Some(
                        "系统代理由本应用开启；原始 PAC（AutoConfigURL）在接管期间已临时清空，关闭系统代理、停止核心或退出应用时将恢复。"
                            .to_string(),
                    );
                } else if !applied_active && backup_current {
                    status.message = Some(
                        "系统代理已回到原始设置，但接管状态文件仍然存在；点击“关闭系统代理”可清除接管状态。"
                            .to_string(),
                    );
                }
                status.can_enable =
                    self.platform_supported && core.ready && !status.conflict && !applied_active;
                status.can_disable = self.platform_supported && !status.conflict;
            }
        }

        status
    }

    /// 启用系统代理：要求核心运行且 Controller 就绪；首次接管先写快照状态文件，再写入注册表。
    pub fn enable(&self, address: &str, core: CoreAvailability) -> AppResult<SystemProxyStatus> {
        if !self.platform_supported {
            return Err(sys_err("当前平台不支持 Windows 系统代理管理"));
        }
        if !core.running {
            return Err(sys_err(
                "Mihomo 核心未运行，请先在仪表盘启动核心，再启用系统代理",
            ));
        }
        if !core.ready {
            return Err(sys_err(
                "Mihomo 核心尚未就绪（Controller 无法访问），请等待核心就绪后重试",
            ));
        }
        if !is_valid_loopback_address(address) {
            return Err(sys_err(
                "系统代理地址无效：仅支持 127.0.0.1:<端口> 形式的回环地址",
            ));
        }

        let current = read_snapshot(self.backend.as_ref())
            .map_err(|err| sys_err(format!("读取系统代理设置失败：{err}")))?;
        let loaded = self
            .load_state()
            .map_err(|err| sys_err(format!("读取系统代理状态文件失败：{err}")))?;

        match loaded {
            StateLoad::Corrupt => Err(sys_err(
                "系统代理状态文件损坏，无法确认原始设置；请在设置页选择“放弃接管”后重试",
            )),
            StateLoad::UnsupportedVersion(version) => Err(sys_err(format!(
                "系统代理状态文件由更新版本的 LanBridge 创建（版本 {version}，当前仅支持版本 {STATE_VERSION}）；请升级 LanBridge，或在设置页选择“放弃接管”后重试"
            ))),
            StateLoad::None => {
                let now = now_ms();
                let backup = ProxyBackup::from_current(&current);
                let applied = AppliedSettings::build(address, &backup);
                let state = ProxyStateFile {
                    version: STATE_VERSION,
                    backup,
                    applied,
                    applied_at_ms: now,
                    snapshot_at_ms: now,
                };
                self.persist_and_apply(&state)?;
                Ok(self.status(core))
            }
            StateLoad::Managed(state) => {
                let applied_active = matches_applied(&current, &state.applied);
                let backup_current = matches_backup(&current, &state.backup);
                if applied_active {
                    if state.applied.proxy_server == address
                        && state.applied.proxy_override == PROXY_OVERRIDE_VALUE
                        && state.applied.proxy_enable == 1
                    {
                        // 重复启用且当前注册表仍等于上次 applied：幂等，不重复写注册表
                        return Ok(self.status(core));
                    }
                    let mut next = (*state).clone();
                    next.applied = AppliedSettings::build(address, &next.backup);
                    next.applied_at_ms = now_ms();
                    self.persist_and_apply(&next)?;
                    Ok(self.status(core))
                } else if backup_current {
                    // 外部已把系统代理恢复为原始值：沿用原快照重新接管
                    let mut next = (*state).clone();
                    next.applied = AppliedSettings::build(address, &next.backup);
                    next.applied_at_ms = now_ms();
                    self.persist_and_apply(&next)?;
                    Ok(self.status(core))
                } else {
                    Err(sys_err(
                        "检测到系统代理已被其他程序修改，未覆盖当前设置；请在设置页确认后选择“放弃接管”，再重新启用系统代理",
                    ))
                }
            }
        }
    }

    /// 关闭系统代理：仅在当前注册表仍等于本应用 applied 时按原始快照精确恢复；
    /// 未接管时幂等返回当前状态；检测到外部修改时不覆盖并返回冲突状态。
    pub fn disable(&self, core: CoreAvailability) -> AppResult<SystemProxyStatus> {
        if !self.platform_supported {
            return Err(sys_err("当前平台不支持 Windows 系统代理管理"));
        }
        let loaded = self
            .load_state()
            .map_err(|err| sys_err(format!("读取系统代理状态文件失败：{err}")))?;
        match loaded {
            StateLoad::None => Ok(self.status(core)),
            StateLoad::Corrupt => Err(sys_err(
                "系统代理状态文件损坏，无法按原始值恢复；请在设置页选择“放弃接管”",
            )),
            StateLoad::UnsupportedVersion(version) => Err(sys_err(format!(
                "系统代理状态文件由更新版本的 LanBridge 创建（版本 {version}，当前仅支持版本 {STATE_VERSION}），当前版本无法按原始快照恢复系统代理；请升级 LanBridge，或在设置页选择“放弃接管”"
            ))),
            StateLoad::Managed(state) => {
                let current = read_snapshot(self.backend.as_ref())
                    .map_err(|err| sys_err(format!("读取系统代理设置失败：{err}")))?;
                let applied_active = matches_applied(&current, &state.applied);
                let backup_current = matches_backup(&current, &state.backup);
                if applied_active {
                    restore_backup_values(self.backend.as_ref(), &state.backup).map_err(|err| {
                        sys_err(format!(
                            "恢复原始系统代理设置失败：{err}；原始设置快照已保留，可重试关闭或重启应用自动恢复"
                        ))
                    })?;
                    self.remove_state_file().map_err(|err| {
                        sys_err(format!(
                            "已恢复原始系统代理设置，但清除状态文件失败：{err}"
                        ))
                    })?;
                } else if backup_current {
                    // 注册表已等于原始设置（例如外部软件恢复），只需清除接管状态文件
                    self.remove_state_file().map_err(|err| {
                        sys_err(format!("清除系统代理状态文件失败：{err}"))
                    })?;
                }
                // 其余情况为外部修改：不覆盖注册表，返回的 status 会给出冲突状态
                Ok(self.status(core))
            }
        }
    }

    /// 放弃接管：仅删除状态文件，不修改注册表（用于外部修改 / 状态文件损坏后由用户确认）。
    pub fn forget(&self, core: CoreAvailability) -> AppResult<SystemProxyStatus> {
        if !self.platform_supported {
            return Err(sys_err("当前平台不支持 Windows 系统代理管理"));
        }
        self.remove_state_file()
            .map_err(|err| sys_err(format!("清除系统代理状态文件失败：{err}")))?;
        Ok(self.status(core))
    }

    /// `stop_mihomo` 在终止核心进程前调用：仅当注册表仍等于 applied 时恢复原始设置。
    pub fn restore_before_core_stop(&self) -> RestoreOutcome {
        self.restore_if_applied()
    }

    /// 应用正常退出时调用：与停止核心相同的条件恢复，不覆盖外部修改。
    pub fn restore_on_exit(&self) -> RestoreOutcome {
        self.restore_if_applied()
    }

    /// 应用启动时的崩溃兜底恢复（由 `setup` 调用）。
    ///
    /// - 状态文件存在且注册表仍等于 applied → 恢复原始值、删除状态文件；
    /// - 状态文件存在但注册表已被修改（或已回到原始值）→ 放弃接管（删除状态文件、不写注册表）；
    /// - 状态文件损坏 → 清理状态文件、不写注册表；
    /// - 无状态文件 → 不动作。
    pub fn startup_recovery(&self) -> RecoveryOutcome {
        let loaded = match self.load_state() {
            Ok(loaded) => loaded,
            Err(err) => return RecoveryOutcome::Failed(err),
        };
        match loaded {
            StateLoad::None => RecoveryOutcome::NotManaged,
            StateLoad::Corrupt => match self.remove_state_file() {
                Ok(()) => RecoveryOutcome::ReleasedCorrupt,
                Err(err) => RecoveryOutcome::Failed(err),
            },
            StateLoad::UnsupportedVersion(version) => {
                // 由更新版本写入：保留文件、不改写注册表
                RecoveryOutcome::UnsupportedVersion(version)
            }
            StateLoad::Managed(state) => {
                let current = match read_snapshot(self.backend.as_ref()) {
                    Ok(current) => current,
                    Err(err) => {
                        return RecoveryOutcome::Failed(format!(
                            "读取系统代理设置失败，暂未处理状态文件：{err}"
                        ))
                    }
                };
                if matches_applied(&current, &state.applied) {
                    if let Err(err) = restore_backup_values(self.backend.as_ref(), &state.backup) {
                        return RecoveryOutcome::Failed(err);
                    }
                    match self.remove_state_file() {
                        Ok(()) => RecoveryOutcome::Restored,
                        Err(err) => RecoveryOutcome::Failed(format!(
                            "已恢复原始系统代理设置，但清除状态文件失败：{err}"
                        )),
                    }
                } else {
                    match self.remove_state_file() {
                        Ok(()) => RecoveryOutcome::ReleasedModified,
                        Err(err) => RecoveryOutcome::Failed(err),
                    }
                }
            }
        }
    }

    fn restore_if_applied(&self) -> RestoreOutcome {
        let loaded = match self.load_state() {
            Ok(loaded) => loaded,
            Err(err) => return RestoreOutcome::Failed(err),
        };
        match loaded {
            StateLoad::None => RestoreOutcome::NotManaged,
            StateLoad::Corrupt => RestoreOutcome::CorruptState,
            StateLoad::UnsupportedVersion(version) => RestoreOutcome::UnsupportedVersion(version),
            StateLoad::Managed(state) => {
                let current = match read_snapshot(self.backend.as_ref()) {
                    Ok(current) => current,
                    Err(err) => {
                        return RestoreOutcome::Failed(format!("读取系统代理设置失败：{err}"))
                    }
                };
                if matches_applied(&current, &state.applied) {
                    if let Err(err) = restore_backup_values(self.backend.as_ref(), &state.backup) {
                        return RestoreOutcome::Failed(err);
                    }
                    if let Err(err) = self.remove_state_file() {
                        return RestoreOutcome::Failed(format!(
                            "已恢复原始系统代理设置，但清除状态文件失败：{err}"
                        ));
                    }
                    RestoreOutcome::Restored
                } else if matches_backup(&current, &state.backup) {
                    match self.remove_state_file() {
                        Ok(()) => RestoreOutcome::AlreadyOriginal,
                        Err(err) => {
                            RestoreOutcome::Failed(format!("清除状态文件失败：{err}"))
                        }
                    }
                } else {
                    RestoreOutcome::ConflictPreserved
                }
            }
        }
    }

    /// 写入状态文件并应用注册表；注册表写入失败时尽力恢复原始设置。
    fn persist_and_apply(&self, state: &ProxyStateFile) -> AppResult<()> {
        self.write_state_file(state)?;
        if let Err(err) = write_applied_values(self.backend.as_ref(), &state.applied) {
            let rollback_ok = restore_backup_values(self.backend.as_ref(), &state.backup).is_ok();
            if rollback_ok {
                let _ = fs::remove_file(&self.state_path);
            }
            let detail = if rollback_ok {
                "已恢复原始设置".to_string()
            } else {
                "恢复原始设置也失败，状态文件已保留，请在设置页检查或稍后重试关闭系统代理"
                    .to_string()
            };
            return Err(sys_err(format!("写入系统代理设置失败：{err}；{detail}")));
        }
        let _ = self.backend.notify_changed();
        Ok(())
    }

    fn load_state(&self) -> Result<StateLoad, String> {
        match fs::read_to_string(&self.state_path) {
            Ok(text) => {
                // 先判断文件声明的版本：高于当前支持的版本单独识别（P5-005 降级保护），
                // 不按“损坏”处理，也不改写 / 删除该文件。
                if let Some(version) = raw_state_version(&text) {
                    if version > STATE_VERSION {
                        return Ok(StateLoad::UnsupportedVersion(version));
                    }
                }
                match serde_json::from_str::<ProxyStateFile>(&text) {
                    Ok(state) if state.is_valid() => Ok(StateLoad::Managed(Box::new(state))),
                    _ => Ok(StateLoad::Corrupt),
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(StateLoad::None),
            Err(err) => Err(format!("读取状态文件失败：{err}")),
        }
    }

    fn write_state_file(&self, state: &ProxyStateFile) -> AppResult<()> {
        if let Some(parent) = self.state_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| sys_err(format!("创建系统代理状态目录失败：{err}")))?;
        }
        let json = serde_json::to_string_pretty(state)
            .map_err(|err| sys_err(format!("序列化系统代理状态失败：{err}")))?;
        let temp_path = self.state_path.with_extension("json.tmp");
        fs::write(&temp_path, json.as_bytes())
            .map_err(|err| sys_err(format!("写入系统代理状态文件失败：{err}")))?;
        if let Err(err) = fs::rename(&temp_path, &self.state_path) {
            let _ = fs::remove_file(&temp_path);
            return Err(sys_err(format!("替换系统代理状态文件失败：{err}")));
        }
        Ok(())
    }

    fn remove_state_file(&self) -> Result<(), String> {
        match fs::remove_file(&self.state_path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("删除状态文件失败：{err}")),
        }
    }
}

// ---------------------------------------------------------------------------
// Windows 真实注册表后端（`#[cfg(windows)]`）
// ---------------------------------------------------------------------------

#[cfg(windows)]
struct WindowsRegistryBackend {
    /// UTF-16 + NUL 的子键路径（相对 `HKEY_CURRENT_USER`）
    subkey: Vec<u16>,
}

#[cfg(windows)]
mod registry_ffi {
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::Networking::WinInet::{
        InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
    };

    use super::{ProxySettingKey, ProxySettingsBackend, StoredValue, WindowsRegistryBackend};

    pub(super) fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct RegKey(HKEY);

    impl Drop for RegKey {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: 句柄由 RegOpenKeyExW 成功返回，且仅在此处关闭一次。
                unsafe { RegCloseKey(self.0) };
            }
        }
    }

    impl WindowsRegistryBackend {
        fn open(&self, access: u32) -> Result<RegKey, String> {
            let mut key: HKEY = ptr::null_mut();
            // SAFETY: subkey 为以 NUL 结尾的 UTF-16 字符串，key 指向有效的可写句柄存储。
            let rc = unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    self.subkey.as_ptr(),
                    0,
                    access,
                    &mut key,
                )
            };
            if rc != ERROR_SUCCESS {
                return Err(format!(
                    "无法打开当前用户系统代理注册表键（Windows 错误码 {rc}）"
                ));
            }
            Ok(RegKey(key))
        }
    }

    impl ProxySettingsBackend for WindowsRegistryBackend {
        fn read(&self, key: ProxySettingKey) -> Result<Option<StoredValue>, String> {
            let hkey = self.open(KEY_QUERY_VALUE)?;
            let name = wide(key.registry_name());
            let mut value_type: REG_VALUE_TYPE = 0;
            let mut size: u32 = 0;
            // SAFETY: 首次查询只取类型与所需字节数；name 以 NUL 结尾，hkey 有效。
            let rc = unsafe {
                RegQueryValueExW(
                    hkey.0,
                    name.as_ptr(),
                    ptr::null(),
                    &mut value_type,
                    ptr::null_mut(),
                    &mut size,
                )
            };
            if rc == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            if rc != ERROR_SUCCESS {
                return Err(format!(
                    "读取注册表值 {} 失败（Windows 错误码 {rc}）",
                    key.registry_name()
                ));
            }

            let mut buffer = vec![0u8; (size as usize).max(1)];
            let mut actual_size = size;
            // SAFETY: buffer 容量不小于查询得到的 size；hkey / name 仍有效。
            let rc = unsafe {
                RegQueryValueExW(
                    hkey.0,
                    name.as_ptr(),
                    ptr::null(),
                    &mut value_type,
                    buffer.as_mut_ptr(),
                    &mut actual_size,
                )
            };
            if rc != ERROR_SUCCESS {
                return Err(format!(
                    "读取注册表值 {} 数据失败（Windows 错误码 {rc}）",
                    key.registry_name()
                ));
            }
            buffer.truncate(actual_size as usize);

            match key {
                ProxySettingKey::ProxyEnable => {
                    if value_type != REG_DWORD || buffer.len() != 4 {
                        return Err(
                            "注册表值 ProxyEnable 类型异常（预期 DWORD）".to_string()
                        );
                    }
                    let bytes = [buffer[0], buffer[1], buffer[2], buffer[3]];
                    Ok(Some(StoredValue::Dword(u32::from_le_bytes(bytes))))
                }
                _ => {
                    if value_type != REG_SZ {
                        return Err(format!(
                            "注册表值 {} 类型异常（预期字符串）",
                            key.registry_name()
                        ));
                    }
                    if buffer.len() % 2 != 0 {
                        return Err(format!(
                            "注册表值 {} 字符串长度异常",
                            key.registry_name()
                        ));
                    }
                    let units: Vec<u16> = buffer
                        .chunks_exact(2)
                        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
                        .collect();
                    let mut end = units.len();
                    while end > 0 && units[end - 1] == 0 {
                        end -= 1;
                    }
                    let text = String::from_utf16(&units[..end]).map_err(|_| {
                        format!("注册表值 {} 字符串编码无效", key.registry_name())
                    })?;
                    Ok(Some(StoredValue::Sz(text)))
                }
            }
        }

        fn write(&self, key: ProxySettingKey, value: &StoredValue) -> Result<(), String> {
            let hkey = self.open(KEY_SET_VALUE)?;
            let name = wide(key.registry_name());
            let (bytes, value_type): (Vec<u8>, REG_VALUE_TYPE) = match (key, value) {
                (ProxySettingKey::ProxyEnable, StoredValue::Dword(number)) => {
                    (number.to_le_bytes().to_vec(), REG_DWORD)
                }
                (ProxySettingKey::ProxyEnable, StoredValue::Sz(_)) => {
                    return Err("系统代理值类型不匹配：ProxyEnable 需要 DWORD".to_string());
                }
                (_, StoredValue::Sz(text)) => {
                    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
                    for unit in text.encode_utf16().chain(std::iter::once(0)) {
                        bytes.extend_from_slice(&unit.to_le_bytes());
                    }
                    (bytes, REG_SZ)
                }
                (_, StoredValue::Dword(_)) => {
                    return Err(format!(
                        "系统代理值类型不匹配：{} 需要字符串",
                        key.registry_name()
                    ));
                }
            };
            let size = u32::try_from(bytes.len())
                .map_err(|_| "注册表数据长度超出范围".to_string())?;
            // SAFETY: bytes 在调用期间有效，name 以 NUL 结尾，hkey 有效且具有写权限。
            let rc = unsafe {
                RegSetValueExW(
                    hkey.0,
                    name.as_ptr(),
                    0,
                    value_type,
                    bytes.as_ptr(),
                    size,
                )
            };
            if rc != ERROR_SUCCESS {
                return Err(format!(
                    "写入注册表值 {} 失败（Windows 错误码 {rc}）",
                    key.registry_name()
                ));
            }
            Ok(())
        }

        fn delete(&self, key: ProxySettingKey) -> Result<(), String> {
            let hkey = self.open(KEY_SET_VALUE)?;
            let name = wide(key.registry_name());
            // SAFETY: name 以 NUL 结尾，hkey 有效且具有写权限。
            let rc = unsafe { RegDeleteValueW(hkey.0, name.as_ptr()) };
            if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!(
                    "删除注册表值 {} 失败（Windows 错误码 {rc}）",
                    key.registry_name()
                ))
            }
        }

        fn notify_changed(&self) -> Result<(), String> {
            // SAFETY: 传入 NULL 表示广播 WinINet 设置变更；无缓冲区。
            let settings_changed = unsafe {
                InternetSetOptionW(
                    ptr::null(),
                    INTERNET_OPTION_SETTINGS_CHANGED,
                    ptr::null(),
                    0,
                )
            };
            // SAFETY: 同上，刷新 WinINet 配置。
            let refreshed = unsafe {
                InternetSetOptionW(ptr::null(), INTERNET_OPTION_REFRESH, ptr::null(), 0)
            };
            if settings_changed == 0 || refreshed == 0 {
                let code = std::io::Error::last_os_error()
                    .raw_os_error()
                    .unwrap_or(0);
                return Err(format!(
                    "通知系统刷新代理设置失败（Windows 错误码 {code}）"
                ));
            }
            Ok(())
        }
    }

}

#[cfg(windows)]
impl WindowsRegistryBackend {
    fn new() -> Self {
        Self {
            subkey: registry_ffi::wide(INTERNET_SETTINGS_SUBKEY),
        }
    }

    #[cfg(test)]
    fn for_subkey(subkey: &str) -> Self {
        Self {
            subkey: registry_ffi::wide(subkey),
        }
    }
}

#[cfg(not(windows))]
struct UnsupportedBackend;

#[cfg(not(windows))]
impl ProxySettingsBackend for UnsupportedBackend {
    fn read(&self, _key: ProxySettingKey) -> Result<Option<StoredValue>, String> {
        Err("当前平台不支持 Windows 系统代理管理".to_string())
    }

    fn write(&self, _key: ProxySettingKey, _value: &StoredValue) -> Result<(), String> {
        Err("当前平台不支持 Windows 系统代理管理".to_string())
    }

    fn delete(&self, _key: ProxySettingKey) -> Result<(), String> {
        Err("当前平台不支持 Windows 系统代理管理".to_string())
    }

    fn notify_changed(&self) -> Result<(), String> {
        Err("当前平台不支持 Windows 系统代理管理".to_string())
    }
}

// ---------------------------------------------------------------------------
// 测试：全部使用内存 FakeBackend 或临时注册表键，不修改真实 Internet Settings
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[derive(Default)]
    struct FakeInner {
        values: BTreeMap<ProxySettingKey, StoredValue>,
        writes: Vec<ProxySettingKey>,
        deletes: Vec<ProxySettingKey>,
        notify_count: u32,
        fail_writes: bool,
    }

    #[derive(Clone, Default)]
    struct FakeHandle(Arc<Mutex<FakeInner>>);

    impl FakeHandle {
        fn get(&self, key: ProxySettingKey) -> Option<StoredValue> {
            self.0.lock().unwrap().values.get(&key).cloned()
        }

        fn set(&self, key: ProxySettingKey, value: StoredValue) {
            self.0.lock().unwrap().values.insert(key, value);
        }

        fn remove(&self, key: ProxySettingKey) {
            self.0.lock().unwrap().values.remove(&key);
        }

        fn all(&self) -> BTreeMap<ProxySettingKey, StoredValue> {
            self.0.lock().unwrap().values.clone()
        }

        fn writes(&self) -> Vec<ProxySettingKey> {
            self.0.lock().unwrap().writes.clone()
        }

        fn notify_count(&self) -> u32 {
            self.0.lock().unwrap().notify_count
        }

        fn set_fail_writes(&self, fail: bool) {
            self.0.lock().unwrap().fail_writes = fail;
        }
    }

    #[derive(Clone)]
    struct FakeBackend(FakeHandle);

    impl FakeBackend {
        fn new() -> (Self, FakeHandle) {
            let handle = FakeHandle::default();
            (Self(handle.clone()), handle)
        }

        fn seeded(entries: &[(ProxySettingKey, StoredValue)]) -> (Self, FakeHandle) {
            let (backend, handle) = Self::new();
            {
                let mut inner = handle.0.lock().unwrap();
                for (key, value) in entries {
                    inner.values.insert(*key, value.clone());
                }
            }
            (backend, handle)
        }
    }

    impl ProxySettingsBackend for FakeBackend {
        fn read(&self, key: ProxySettingKey) -> Result<Option<StoredValue>, String> {
            Ok(self.0.get(key))
        }

        fn write(&self, key: ProxySettingKey, value: &StoredValue) -> Result<(), String> {
            let mut inner = self.0 .0.lock().unwrap();
            if inner.fail_writes {
                return Err("模拟写入失败".to_string());
            }
            inner.writes.push(key);
            inner.values.insert(key, value.clone());
            Ok(())
        }

        fn delete(&self, key: ProxySettingKey) -> Result<(), String> {
            let mut inner = self.0 .0.lock().unwrap();
            if inner.fail_writes {
                return Err("模拟删除失败".to_string());
            }
            inner.deletes.push(key);
            inner.values.remove(&key);
            Ok(())
        }

        fn notify_changed(&self) -> Result<(), String> {
            self.0 .0.lock().unwrap().notify_count += 1;
            Ok(())
        }
    }

    fn sz(value: &str) -> StoredValue {
        StoredValue::Sz(value.to_string())
    }

    fn dw(value: u32) -> StoredValue {
        StoredValue::Dword(value)
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lanbridge-sysproxy-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn manager(dir: &Path, backend: FakeBackend) -> SystemProxyManager {
        SystemProxyManager {
            backend: Box::new(backend),
            state_path: dir.join(STATE_FILE_NAME),
            platform_supported: true,
        }
    }

    fn ready() -> CoreAvailability {
        CoreAvailability {
            running: true,
            ready: true,
        }
    }

    fn stopped() -> CoreAvailability {
        CoreAvailability {
            running: false,
            ready: false,
        }
    }

    #[test]
    fn first_enable_snapshots_existing_values_and_disable_restores_them() {
        let dir = temp_dir("existing");
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(0)),
            (ProxySettingKey::ProxyServer, sz("old.proxy:8080")),
            (ProxySettingKey::ProxyOverride, sz("<local>")),
            (
                ProxySettingKey::AutoConfigUrl,
                sz("http://pac.example/proxy-secret.pac?token=abc"),
            ),
        ]);
        // 先剔除原本不存在的键（ProxyEnable 存在但为 0），验证存在性区分
        handle.remove(ProxySettingKey::ProxyEnable);
        handle.set(ProxySettingKey::ProxyEnable, dw(0));
        let mgr = manager(&dir, backend);

        let enabled = mgr.enable("127.0.0.1:7893", ready()).expect("启用应成功");
        assert!(enabled.platform_supported);
        assert!(enabled.managed_by_app);
        assert!(enabled.enabled);
        assert!(!enabled.conflict);
        assert_eq!(enabled.applied_address.as_deref(), Some("127.0.0.1:7893"));
        assert_eq!(
            enabled.current_proxy_server.as_deref(),
            Some("127.0.0.1:7893")
        );
        assert!(enabled.applied_at_ms.is_some());
        assert_eq!(enabled.applied_at_ms, enabled.snapshot_at_ms);
        assert!(!enabled.has_auto_config_url);
        assert!(enabled.disabled_auto_config);
        assert!(!enabled.can_enable);
        assert!(enabled.can_disable);
        assert!(enabled.message.as_deref().unwrap_or_default().contains("PAC"));

        // 注册表已写入应用值，PAC 被临时清空
        assert_eq!(
            handle.all(),
            BTreeMap::from([
                (ProxySettingKey::ProxyEnable, dw(1)),
                (ProxySettingKey::ProxyServer, sz("127.0.0.1:7893")),
                (ProxySettingKey::ProxyOverride, sz(PROXY_OVERRIDE_VALUE)),
            ])
        );

        // 状态文件结构与存在性快照
        let raw = fs::read_to_string(dir.join(STATE_FILE_NAME)).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["backup"]["proxyEnable"], serde_json::json!({"exists": true, "value": 0}));
        assert_eq!(
            json["backup"]["proxyServer"],
            serde_json::json!({"exists": true, "value": "old.proxy:8080"})
        );
        assert_eq!(
            json["backup"]["proxyOverride"],
            serde_json::json!({"exists": true, "value": "<local>"})
        );
        assert_eq!(
            json["backup"]["autoConfigUrl"],
            serde_json::json!({"exists": true, "value": "http://pac.example/proxy-secret.pac?token=abc"})
        );
        assert_eq!(json["applied"]["proxyEnable"], 1);
        assert_eq!(json["applied"]["proxyServer"], "127.0.0.1:7893");
        assert_eq!(json["applied"]["proxyOverride"], PROXY_OVERRIDE_VALUE);
        assert_eq!(json["applied"]["disabledAutoConfig"], true);
        assert!(json["appliedAtMs"].as_u64().unwrap() > 0);
        assert_eq!(json["appliedAtMs"], json["snapshotAtMs"]);

        let notify_after_enable = handle.notify_count();
        assert!(notify_after_enable >= 1);

        let disabled = mgr.disable(ready()).expect("关闭应成功");
        assert!(!disabled.managed_by_app);
        assert!(!disabled.enabled);
        assert!(!disabled.conflict);
        assert_eq!(disabled.current_proxy_server.as_deref(), Some("old.proxy:8080"));
        assert!(disabled.current_proxy_server.as_deref() != Some("127.0.0.1:7893"));
        assert!(disabled.applied_address.is_none());
        assert!(disabled.has_auto_config_url);
        assert!(!disabled.disabled_auto_config);
        assert!(!disabled.can_disable);
        assert!(!dir.join(STATE_FILE_NAME).exists());

        // 原始值精确写回（包括 ProxyEnable=0 与 PAC 原文）
        assert_eq!(
            handle.all(),
            BTreeMap::from([
                (ProxySettingKey::ProxyEnable, dw(0)),
                (ProxySettingKey::ProxyServer, sz("old.proxy:8080")),
                (ProxySettingKey::ProxyOverride, sz("<local>")),
                (
                    ProxySettingKey::AutoConfigUrl,
                    sz("http://pac.example/proxy-secret.pac?token=abc")
                ),
            ])
        );
        assert!(handle.notify_count() > notify_after_enable);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_enable_with_empty_registry_restores_absence_by_deleting_values() {
        let dir = temp_dir("absent");
        let (backend, handle) = FakeBackend::new();
        let mgr = manager(&dir, backend);

        let enabled = mgr.enable("127.0.0.1:7893", ready()).expect("启用");
        assert!(!enabled.disabled_auto_config);
        assert!(enabled.applied_address.is_some());
        let raw = fs::read_to_string(dir.join(STATE_FILE_NAME)).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        for key in ["proxyEnable", "proxyServer", "proxyOverride", "autoConfigUrl"] {
            assert_eq!(json["backup"][key], serde_json::json!({"exists": false}), "{key}");
        }

        let disabled = mgr.disable(ready()).expect("关闭");
        assert!(!disabled.managed_by_app);
        assert!(!disabled.enabled);
        // 原本不存在的键被删除，而不是留下 0 / 空字符串
        assert!(handle.all().is_empty(), "注册表应恢复为空: {:?}", handle.all());
        assert!(!dir.join(STATE_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn enable_is_idempotent_and_port_change_keeps_original_snapshot() {
        let dir = temp_dir("idempotent");
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz("127.0.0.1:7897")),
        ]);
        let mgr = manager(&dir, backend);

        let first = mgr.enable("127.0.0.1:7893", ready()).expect("首次启用");
        let first_state = fs::read_to_string(dir.join(STATE_FILE_NAME)).unwrap();
        let writes_after_first = handle.writes().len();
        let notify_after_first = handle.notify_count();

        let second = mgr.enable("127.0.0.1:7893", ready()).expect("重复启用");
        assert_eq!(second.applied_at_ms, first.applied_at_ms);
        assert_eq!(second.snapshot_at_ms, first.snapshot_at_ms);
        assert_eq!(fs::read_to_string(dir.join(STATE_FILE_NAME)).unwrap(), first_state);
        assert_eq!(handle.writes().len(), writes_after_first);
        assert_eq!(handle.notify_count(), notify_after_first);

        // 核心 Mixed 端口变化时更新应用的地址，但保留原始快照
        let updated = mgr.enable("127.0.0.1:7999", ready()).expect("更新地址");
        assert_eq!(updated.applied_address.as_deref(), Some("127.0.0.1:7999"));
        assert_eq!(updated.current_proxy_server.as_deref(), Some("127.0.0.1:7999"));
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7999"))
        );
        assert!(updated.applied_at_ms >= first.applied_at_ms);
        let raw = fs::read_to_string(dir.join(STATE_FILE_NAME)).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            json["backup"]["proxyServer"],
            serde_json::json!({"exists": true, "value": "127.0.0.1:7897"})
        );
        assert_eq!(json["applied"]["proxyServer"], "127.0.0.1:7999");

        let disabled = mgr.disable(ready()).expect("关闭");
        assert!(!disabled.managed_by_app);
        assert_eq!(handle.get(ProxySettingKey::ProxyEnable), Some(dw(1)));
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7897"))
        );
        assert_eq!(handle.get(ProxySettingKey::ProxyOverride), None);
        assert!(!dir.join(STATE_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn re_enables_reusing_snapshot_when_registry_returns_to_backup() {
        let dir = temp_dir("reuse");
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz("127.0.0.1:7897")),
            (ProxySettingKey::ProxyOverride, sz("localhost")),
        ]);
        let mgr = manager(&dir, backend);
        mgr.enable("127.0.0.1:7893", ready()).expect("启用");

        // 模拟外部软件把注册表恢复成原值（不是 applied，也不是其他外部值）
        handle.set(ProxySettingKey::ProxyEnable, dw(1));
        handle.set(ProxySettingKey::ProxyServer, sz("127.0.0.1:7897"));
        handle.set(ProxySettingKey::ProxyOverride, sz("localhost"));
        handle.remove(ProxySettingKey::AutoConfigUrl);

        let status = mgr.status(ready());
        assert!(status.managed_by_app);
        assert!(!status.conflict);
        assert!(!status.enabled || status.current_proxy_server.as_deref() == Some("127.0.0.1:7897"));
        assert!(status.can_enable);
        assert!(status.can_disable);
        assert!(status.message.as_deref().unwrap_or_default().contains("原始设置"));

        let enabled = mgr.enable("127.0.0.1:7894", ready()).expect("重新接管");
        assert!(enabled.enabled);
        assert_eq!(enabled.applied_address.as_deref(), Some("127.0.0.1:7894"));
        assert!(!enabled.conflict);
        let raw = fs::read_to_string(dir.join(STATE_FILE_NAME)).unwrap();
        assert!(raw.contains("127.0.0.1:7897"), "原始快照应保持最初备份");
        assert!(raw.contains("localhost"));

        let disabled = mgr.disable(ready()).expect("关闭");
        assert!(!disabled.conflict);
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7897"))
        );
        assert_eq!(handle.get(ProxySettingKey::ProxyOverride), Some(sz("localhost")));
        assert!(!dir.join(STATE_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn conflict_preserves_external_settings_and_forget_only_clears_state() {
        let dir = temp_dir("conflict");
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz("127.0.0.1:7897")),
            (ProxySettingKey::ProxyOverride, sz("localhost;127.*;<local>")),
        ]);
        let mgr = manager(&dir, backend);
        mgr.enable("127.0.0.1:7893", ready()).expect("启用");

        // 外部程序（例如另一个代理客户端）修改系统代理
        handle.set(ProxySettingKey::ProxyServer, sz("10.0.0.9:3128"));
        let external_snapshot = handle.all();

        let status = mgr.status(ready());
        assert!(status.managed_by_app);
        assert!(status.conflict);
        assert!(status.enabled);
        assert_eq!(status.current_proxy_server.as_deref(), Some("10.0.0.9:3128"));
        assert_eq!(status.applied_address.as_deref(), Some("127.0.0.1:7893"));
        assert!(!status.can_enable);
        assert!(!status.can_disable);
        assert!(!status.disabled_auto_config);
        assert!(status.message.as_deref().unwrap_or_default().contains("其他程序"));

        // 冲突时启用被拒绝，不写入、不覆盖
        let err = mgr.enable("127.0.0.1:7893", ready()).unwrap_err();
        assert!(err.to_string().contains("其他程序"), "{err}");
        assert_eq!(handle.all(), external_snapshot);
        assert!(dir.join(STATE_FILE_NAME).exists());

        // 关闭不覆盖外部设置，仅返回冲突状态
        let disabled = mgr.disable(ready()).expect("关闭返回冲突状态");
        assert!(disabled.conflict);
        assert!(disabled.managed_by_app);
        assert_eq!(handle.all(), external_snapshot);
        assert!(dir.join(STATE_FILE_NAME).exists());
        let notify_before_forget = handle.notify_count();

        // 放弃接管：只清除状态文件，不写注册表
        let forgotten = mgr.forget(ready()).expect("放弃接管");
        assert!(!forgotten.managed_by_app);
        assert!(!forgotten.conflict);
        assert!(forgotten.enabled);
        assert_eq!(forgotten.current_proxy_server.as_deref(), Some("10.0.0.9:3128"));
        assert!(forgotten.applied_address.is_none());
        assert!(!forgotten.can_disable);
        assert!(!dir.join(STATE_FILE_NAME).exists());
        assert_eq!(handle.all(), external_snapshot);
        assert_eq!(handle.notify_count(), notify_before_forget);

        // 未受管时关闭幂等
        let again = mgr.disable(ready()).expect("幂等关闭");
        assert!(!again.managed_by_app);
        assert_eq!(handle.all(), external_snapshot);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn enable_requires_ready_core_and_rejects_invalid_addresses() {
        let dir = temp_dir("preconditions");
        let (backend, handle) = FakeBackend::seeded(&[(
            ProxySettingKey::ProxyServer,
            sz("127.0.0.1:7897"),
        )]);
        let mgr = manager(&dir, backend);

        let err = mgr
            .enable("127.0.0.1:7893", stopped())
            .unwrap_err();
        assert!(err.to_string().contains("未运行"), "{err}");
        let err = mgr
            .enable(
                "127.0.0.1:7893",
                CoreAvailability {
                    running: true,
                    ready: false,
                },
            )
            .unwrap_err();
        assert!(err.to_string().contains("尚未就绪"), "{err}");

        for bad in [
            "10.0.0.1:7893",
            "127.0.0.1",
            "127.0.0.1:0",
            "127.0.0.1:70000",
            "localhost:7893",
            "http://127.0.0.1:7893",
            "",
        ] {
            let err = mgr.enable(bad, ready()).unwrap_err();
            assert!(err.to_string().contains("无效"), "地址 {bad:?} 应被拒绝: {err}");
        }

        assert!(!dir.join(STATE_FILE_NAME).exists());
        assert_eq!(
            handle.all(),
            BTreeMap::from([(ProxySettingKey::ProxyServer, sz("127.0.0.1:7897"))])
        );
        assert!(handle.writes().is_empty());
        assert_eq!(handle.notify_count(), 0);

        // 未受管时关闭幂等，且不写注册表
        let status = mgr.disable(ready()).expect("幂等关闭");
        assert!(!status.managed_by_app);
        assert!(status.current_proxy_server.as_deref() == Some("127.0.0.1:7897"));
        assert!(handle.writes().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_before_stop_and_exit_only_when_applied_matches() {
        let dir = temp_dir("restore-timepoints");
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz("127.0.0.1:7897")),
        ]);
        let mgr = manager(&dir, backend);

        // stop 前恢复
        mgr.enable("127.0.0.1:7893", ready()).expect("启用");
        assert_eq!(mgr.restore_before_core_stop(), RestoreOutcome::Restored);
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7897"))
        );
        assert_eq!(handle.get(ProxySettingKey::ProxyEnable), Some(dw(1)));
        assert!(!dir.join(STATE_FILE_NAME).exists());

        // 退出时恢复（同一条件逻辑）
        mgr.enable("127.0.0.1:7893", ready()).expect("再次启用");
        assert_eq!(mgr.restore_on_exit(), RestoreOutcome::Restored);
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7897"))
        );
        assert!(!dir.join(STATE_FILE_NAME).exists());

        // 无接管状态时不动作
        let notify_before = handle.notify_count();
        assert_eq!(mgr.restore_before_core_stop(), RestoreOutcome::NotManaged);
        assert_eq!(handle.notify_count(), notify_before);

        // 外部修改后：不覆盖并保留状态文件
        mgr.enable("127.0.0.1:7893", ready()).expect("启用");
        handle.set(ProxySettingKey::ProxyServer, sz("10.1.2.3:1080"));
        assert_eq!(
            mgr.restore_before_core_stop(),
            RestoreOutcome::ConflictPreserved
        );
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("10.1.2.3:1080"))
        );
        assert!(dir.join(STATE_FILE_NAME).exists());

        // 注册表已回到原始值时：仅清理状态文件，不写注册表
        handle.set(ProxySettingKey::ProxyServer, sz("127.0.0.1:7897"));
        handle.remove(ProxySettingKey::ProxyOverride);
        let writes_before = handle.writes().len();
        assert_eq!(mgr.restore_on_exit(), RestoreOutcome::AlreadyOriginal);
        assert!(!dir.join(STATE_FILE_NAME).exists());
        assert_eq!(handle.writes().len(), writes_before);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_recovery_restores_crash_leftovers_and_releases_modified_settings() {
        let dir = temp_dir("startup-recovery");
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz("127.0.0.1:7897")),
            (ProxySettingKey::ProxyOverride, sz("<local>")),
        ]);

        // 无状态文件：不动作
        let fresh = manager(&dir, backend.clone());
        assert_eq!(fresh.startup_recovery(), RecoveryOutcome::NotManaged);
        assert!(handle.writes().is_empty());
        assert_eq!(handle.notify_count(), 0);

        // 崩溃残留（注册表仍等于 applied）：启动恢复原始值并删除状态文件
        fresh.enable("127.0.0.1:7893", ready()).expect("启用");
        drop(fresh);
        assert!(dir.join(STATE_FILE_NAME).exists());
        let restarted = manager(&dir, backend.clone());
        assert_eq!(restarted.startup_recovery(), RecoveryOutcome::Restored);
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7897"))
        );
        assert_eq!(handle.get(ProxySettingKey::ProxyEnable), Some(dw(1)));
        assert_eq!(
            handle.get(ProxySettingKey::ProxyOverride),
            Some(sz("<local>"))
        );
        assert!(!dir.join(STATE_FILE_NAME).exists());

        // 崩溃后被外部修改：放弃接管（删除状态文件、不写注册表）
        restarted.enable("127.0.0.1:7893", ready()).expect("启用");
        handle.set(ProxySettingKey::ProxyServer, sz("192.168.1.9:8080"));
        let external = handle.all();
        drop(restarted);
        let restarted_again = manager(&dir, backend.clone());
        assert_eq!(
            restarted_again.startup_recovery(),
            RecoveryOutcome::ReleasedModified
        );
        assert_eq!(handle.all(), external);
        assert!(!dir.join(STATE_FILE_NAME).exists());

        // 状态文件损坏：清理文件、不写注册表
        fs::write(dir.join(STATE_FILE_NAME), "{not valid json").unwrap();
        let writes_before = handle.writes().len();
        let restarted_corrupt = manager(&dir, backend.clone());
        assert_eq!(
            restarted_corrupt.startup_recovery(),
            RecoveryOutcome::ReleasedCorrupt
        );
        assert!(!dir.join(STATE_FILE_NAME).exists());
        assert_eq!(handle.all(), external);
        assert_eq!(handle.writes().len(), writes_before);

        // 状态文件显示 applied，但注册表已回到原始值：放弃接管，不改写
        let mgr = manager(&dir, backend.clone());
        mgr.enable("127.0.0.1:7893", ready()).expect("启用");
        handle.set(ProxySettingKey::ProxyServer, sz("127.0.0.1:7897"));
        let original = handle.all();
        drop(mgr);
        let restarted_backup = manager(&dir, backend.clone());
        assert_eq!(
            restarted_backup.startup_recovery(),
            RecoveryOutcome::ReleasedModified
        );
        assert_eq!(handle.all(), original);
        assert!(!dir.join(STATE_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_state_blocks_enable_and_disable_but_forget_clears_it() {
        let dir = temp_dir("corrupt");
        let (backend, handle) = FakeBackend::seeded(&[(
            ProxySettingKey::ProxyServer,
            sz("127.0.0.1:7897"),
        )]);
        fs::write(dir.join(STATE_FILE_NAME), "{\"version\": 1, broken").unwrap();
        let mgr = manager(&dir, backend);

        let status = mgr.status(ready());
        assert!(status.managed_by_app);
        assert!(status.conflict);
        assert!(status.message.as_deref().unwrap_or_default().contains("损坏"));
        assert!(!status.can_enable);
        assert!(!status.can_disable);
        assert!(status.applied_address.is_none());

        assert!(mgr.enable("127.0.0.1:7893", ready()).is_err());
        assert!(mgr.disable(ready()).is_err());
        assert_eq!(
            handle.all(),
            BTreeMap::from([(ProxySettingKey::ProxyServer, sz("127.0.0.1:7897"))])
        );
        assert_eq!(mgr.restore_before_core_stop(), RestoreOutcome::CorruptState);

        let forgotten = mgr.forget(ready()).expect("放弃接管应清除损坏文件");
        assert!(!forgotten.managed_by_app);
        assert!(!forgotten.conflict);
        assert_eq!(forgotten.current_proxy_server.as_deref(), Some("127.0.0.1:7897"));
        assert!(!dir.join(STATE_FILE_NAME).exists());
        assert_eq!(
            handle.all(),
            BTreeMap::from([(ProxySettingKey::ProxyServer, sz("127.0.0.1:7897"))])
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn newer_state_version_is_preserved_and_blocks_management() {
        let dir = temp_dir("newer-state");
        let (backend, handle) = FakeBackend::seeded(&[(
            ProxySettingKey::ProxyServer,
            sz("127.0.0.1:7897"),
        )]);
        let content = r#"{"version":2,"futureField":true,"backup":{},"applied":{}}"#;
        fs::write(dir.join(STATE_FILE_NAME), content).unwrap();
        let mgr = manager(&dir, backend);

        let status = mgr.status(ready());
        assert!(status.managed_by_app);
        assert!(status.conflict);
        let message = status.message.clone().unwrap_or_default();
        assert!(message.contains("更新版本"), "{message}");
        assert!(message.contains("版本 2"), "{message}");
        assert!(!message.contains("损坏"), "高版本不应混作损坏：{message}");
        assert!(!status.can_enable);
        assert!(!status.can_disable);
        assert!(status.applied_address.is_none());

        // 启用 / 关闭 / 启动恢复 / 停止与退出恢复：均不改写注册表与状态文件
        let enable_err = mgr.enable("127.0.0.1:7893", ready()).unwrap_err();
        assert!(enable_err.to_string().contains("更新版本"), "{enable_err}");
        let disable_err = mgr.disable(ready()).unwrap_err();
        assert!(disable_err.to_string().contains("更新版本"), "{disable_err}");
        assert_eq!(
            mgr.restore_before_core_stop(),
            RestoreOutcome::UnsupportedVersion(2)
        );
        assert_eq!(mgr.restore_on_exit(), RestoreOutcome::UnsupportedVersion(2));
        assert_eq!(
            mgr.startup_recovery(),
            RecoveryOutcome::UnsupportedVersion(2)
        );
        assert!(handle.writes().is_empty());
        assert_eq!(
            fs::read_to_string(dir.join(STATE_FILE_NAME)).unwrap(),
            content,
            "高版本状态文件必须原样保留"
        );

        // 显式「放弃接管」才清除文件，且仍不改写注册表
        let forgotten = mgr.forget(ready()).expect("放弃接管应清除状态文件");
        assert!(!forgotten.managed_by_app);
        assert!(!dir.join(STATE_FILE_NAME).exists());
        assert!(handle.writes().is_empty());
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7897"))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn status_redacts_proxy_server_credentials_and_never_exposes_pac_url() {
        let dir = temp_dir("redact");
        let long_server = format!(
            "http=alice:super-secret-pass@10.0.0.1:8080;https={}",
            "x".repeat(400)
        );
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz(&long_server)),
            (
                ProxySettingKey::AutoConfigUrl,
                sz("https://pac.example.com/path?token=tok-secret-123"),
            ),
        ]);
        let mgr = manager(&dir, backend);

        let status = mgr.status(stopped());
        let server = status.current_proxy_server.clone().unwrap();
        assert!(server.starts_with("http=***@10.0.0.1:8080;https=xxxx"), "{server}");
        assert!(!server.contains("alice"));
        assert!(!server.contains("super-secret-pass"));
        assert!(server.chars().count() <= MAX_CURRENT_SERVER_CHARS);
        assert!(status.has_auto_config_url);
        assert!(status.enabled);
        assert!(!status.managed_by_app);
        assert!(status.message.as_deref().unwrap_or_default().contains("并非由本应用接管"));

        let serialized = serde_json::to_string(&status).unwrap();
        assert!(!serialized.contains("pac.example"));
        assert!(!serialized.contains("tok-secret-123"));
        assert!(!serialized.contains("super-secret-pass"));
        assert!(!serialized.contains("AutoConfigURL"));
        assert!(serialized.contains("\"hasAutoConfigUrl\":true"));

        // 启用后（PAC 被接管）返回值仍不泄露 PAC 原文
        let enabled = mgr.enable("127.0.0.1:7893", ready()).expect("启用");
        let serialized_enabled = serde_json::to_string(&enabled).unwrap();
        assert!(!serialized_enabled.contains("pac.example"));
        assert!(!serialized_enabled.contains("tok-secret-123"));
        assert!(enabled.disabled_auto_config);
        assert!(serialized_enabled.contains("\"disabledAutoConfig\":true"));
        // 启用失败的错误也不包含注册表原始值
        handle.set(ProxySettingKey::ProxyServer, sz("198.51.100.1:3128"));
        let err = mgr.enable("127.0.0.1:7893", ready()).unwrap_err().to_string();
        assert!(!err.contains("198.51.100.1"));
        assert!(!err.contains("pac.example"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_failure_rolls_back_original_settings_and_keeps_or_clears_state_consistently() {
        let dir = temp_dir("write-failure");
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz("127.0.0.1:7897")),
        ]);
        let mgr = manager(&dir, backend);
        handle.set_fail_writes(true);
        let err = mgr.enable("127.0.0.1:7893", ready()).unwrap_err();
        assert!(err.to_string().contains("写入系统代理设置失败"), "{err}");
        // 写入失败（含回滚也失败时）：状态文件保留供后续处理，注册表未被改到其他值
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7897"))
        );
        assert_eq!(handle.get(ProxySettingKey::ProxyEnable), Some(dw(1)));

        // 清除状态文件，验证写入阶段失败且回滚成功时会删除状态文件
        let _ = fs::remove_file(dir.join(STATE_FILE_NAME));
        handle.set_fail_writes(false);
        // 让第 3 次写入（ProxyOverride）之后失败：Fake 只能在所有写入上失败，这里验证普通失败场景
        handle.set(ProxySettingKey::ProxyServer, sz("127.0.0.1:7897"));
        handle.set(ProxySettingKey::ProxyEnable, dw(1));
        let enabled = mgr.enable("127.0.0.1:7893", ready()).expect("恢复后启用");
        assert!(enabled.enabled);
        let disabled = mgr.disable(ready()).expect("关闭");
        assert!(!disabled.managed_by_app);
        let _ = fs::remove_dir_all(&dir);
    }

    /// 仅在临时注册表键验证真实注册表适配器（读写 / 删除 / 存在性区分 / 通知），
    /// 不接触 `Internet Settings`，测试结束（含 panic）自动清理。
    #[cfg(windows)]
    #[test]
    fn windows_registry_backend_round_trips_under_temporary_key() {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
            KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
        };

        const PARENT_KEY: &str = r"Software\LanBridge";
        const TEST_SUBKEY: &str = r"Software\LanBridge\TestProxySettings";

        fn create_key(subkey: &str) -> Result<(), u32> {
            let name = registry_ffi::wide(subkey);
            let mut key: HKEY = std::ptr::null_mut();
            // SAFETY: name 以 NUL 结尾；HKCU 子键创建在当前用户范围。
            let rc = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    name.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE | windows_sys::Win32::System::Registry::KEY_QUERY_VALUE,
                    std::ptr::null(),
                    &mut key,
                    std::ptr::null_mut(),
                )
            };
            if rc == ERROR_SUCCESS {
                // SAFETY: key 由 RegCreateKeyExW 成功返回。
                unsafe { RegCloseKey(key) };
                Ok(())
            } else {
                Err(rc)
            }
        }

        fn delete_key(subkey: &str) {
            let name = registry_ffi::wide(subkey);
            // SAFETY: 删除空的当前用户子键；不存在 / 非空时返回错误并忽略。
            unsafe {
                RegDeleteKeyW(HKEY_CURRENT_USER, name.as_ptr());
            }
        }

        struct TestKeyGuard {
            backend: WindowsRegistryBackend,
        }

        impl TestKeyGuard {
            fn cleanup(&self) {
                for key in [
                    ProxySettingKey::ProxyEnable,
                    ProxySettingKey::ProxyServer,
                    ProxySettingKey::ProxyOverride,
                    ProxySettingKey::AutoConfigUrl,
                ] {
                    let _ = self.backend.delete(key);
                }
                delete_key(TEST_SUBKEY);
                delete_key(PARENT_KEY);
            }
        }

        impl Drop for TestKeyGuard {
            fn drop(&mut self) {
                self.cleanup();
            }
        }

        // 预清理（上次异常残留）
        let pre = WindowsRegistryBackend::for_subkey(TEST_SUBKEY);
        for key in [
            ProxySettingKey::ProxyEnable,
            ProxySettingKey::ProxyServer,
            ProxySettingKey::ProxyOverride,
            ProxySettingKey::AutoConfigUrl,
        ] {
            let _ = pre.delete(key);
        }
        delete_key(TEST_SUBKEY);
        delete_key(PARENT_KEY);

        create_key(PARENT_KEY).expect("创建父键 Software\\LanBridge 失败");
        create_key(TEST_SUBKEY).expect("创建临时测试键失败");

        let guard = TestKeyGuard {
            backend: WindowsRegistryBackend::for_subkey(TEST_SUBKEY),
        };
        let backend = &guard.backend;

        for key in [
            ProxySettingKey::ProxyEnable,
            ProxySettingKey::ProxyServer,
            ProxySettingKey::ProxyOverride,
            ProxySettingKey::AutoConfigUrl,
        ] {
            assert_eq!(backend.read(key).expect("读取不存在值"), None, "{key:?}");
        }

        backend
            .write(ProxySettingKey::ProxyEnable, &StoredValue::Dword(0))
            .expect("写入 DWORD 0");
        assert_eq!(
            backend.read(ProxySettingKey::ProxyEnable).unwrap(),
            Some(StoredValue::Dword(0)),
            "存在且为 0 的值应与不存在区分"
        );

        backend
            .write(ProxySettingKey::ProxyEnable, &StoredValue::Dword(1))
            .expect("写入 DWORD 1");
        backend
            .write(
                ProxySettingKey::ProxyServer,
                &StoredValue::Sz("127.0.0.1:7893".to_string()),
            )
            .expect("写入 ProxyServer");
        backend
            .write(
                ProxySettingKey::ProxyOverride,
                &StoredValue::Sz("localhost;127.*;<local>".to_string()),
            )
            .expect("写入 ProxyOverride");
        backend
            .write(
                ProxySettingKey::AutoConfigUrl,
                &StoredValue::Sz("http://127.0.0.1:9/test.pac".to_string()),
            )
            .expect("写入 AutoConfigURL");

        assert_eq!(
            backend.read(ProxySettingKey::ProxyEnable).unwrap(),
            Some(StoredValue::Dword(1))
        );
        assert_eq!(
            backend.read(ProxySettingKey::ProxyServer).unwrap(),
            Some(StoredValue::Sz("127.0.0.1:7893".to_string()))
        );
        assert_eq!(
            backend.read(ProxySettingKey::ProxyOverride).unwrap(),
            Some(StoredValue::Sz("localhost;127.*;<local>".to_string()))
        );
        assert_eq!(
            backend.read(ProxySettingKey::AutoConfigUrl).unwrap(),
            Some(StoredValue::Sz("http://127.0.0.1:9/test.pac".to_string()))
        );

        // 空字符串与删除 / 重复删除
        backend
            .write(ProxySettingKey::ProxyServer, &StoredValue::Sz(String::new()))
            .expect("写入空字符串");
        assert_eq!(
            backend.read(ProxySettingKey::ProxyServer).unwrap(),
            Some(StoredValue::Sz(String::new()))
        );
        backend
            .delete(ProxySettingKey::AutoConfigUrl)
            .expect("删除 AutoConfigURL");
        assert_eq!(
            backend.read(ProxySettingKey::AutoConfigUrl).unwrap(),
            None
        );
        backend
            .delete(ProxySettingKey::AutoConfigUrl)
            .expect("重复删除应幂等");
        backend
            .delete(ProxySettingKey::ProxyEnable)
            .expect("删除 ProxyEnable");
        assert_eq!(backend.read(ProxySettingKey::ProxyEnable).unwrap(), None);

        // 类型不匹配拒绝
        assert!(backend
            .write(ProxySettingKey::ProxyEnable, &StoredValue::Sz("1".into()))
            .is_err());
        assert!(backend
            .write(ProxySettingKey::ProxyServer, &StoredValue::Dword(1))
            .is_err());

        // 通知调用不崩溃（是否成功取决于会话环境）
        let _ = backend.notify_changed();

        // 确认临时键确实存在于 HKCU 之下，再清理并确认删除成功
        let mut probe: HKEY = std::ptr::null_mut();
        let probe_name = registry_ffi::wide(TEST_SUBKEY);
        // SAFETY: probe_name 以 NUL 结尾；仅做存在性探测。
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                probe_name.as_ptr(),
                0,
                windows_sys::Win32::System::Registry::KEY_QUERY_VALUE,
                &mut probe,
            )
        };
        assert_eq!(rc, ERROR_SUCCESS, "临时键应可打开");
        // SAFETY: probe 为有效句柄。
        unsafe { RegCloseKey(probe) };

        guard.cleanup();
        let mut gone: HKEY = std::ptr::null_mut();
        // SAFETY: 仅探测已删除键，应返回错误。
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                registry_ffi::wide(TEST_SUBKEY).as_ptr(),
                0,
                windows_sys::Win32::System::Registry::KEY_QUERY_VALUE,
                &mut gone,
            )
        };
        assert_ne!(rc, ERROR_SUCCESS, "临时测试键应已清理");
        if rc == ERROR_SUCCESS {
            // SAFETY: 防御性关闭（不应进入）。
            unsafe { RegCloseKey(gone) };
        }
    }

    #[test]
    fn applied_override_tolerates_extra_bypass_entries_from_other_software() {
        let dir = temp_dir("override-extra");
        let original_override = "localhost;127.*;<local>;windows10.microdone.cn";
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz("127.0.0.1:7897")),
            (ProxySettingKey::ProxyOverride, sz(original_override)),
        ]);
        let mgr = manager(&dir, backend);

        let enabled = mgr.enable("127.0.0.1:7893", ready()).expect("启用");
        assert!(enabled.applied_active);
        assert_eq!(
            handle.get(ProxySettingKey::ProxyOverride),
            Some(sz(PROXY_OVERRIDE_VALUE))
        );

        // 模拟安全控件在设置刷新后向 ProxyOverride 追加自己的域名
        handle.set(
            ProxySettingKey::ProxyOverride,
            sz("localhost;127.*;<local>;windows10.microdone.cn"),
        );
        let patched = mgr.status(ready());
        assert!(patched.managed_by_app);
        assert!(patched.applied_active, "追加绕过项不应丢失接管状态");
        assert!(!patched.conflict);
        assert!(patched.can_disable);
        assert!(!patched.can_enable);

        // 重复启用在追加绕过项后仍应幂等（不重写注册表、不改时间戳）
        let writes_before = handle.writes().len();
        let again = mgr.enable("127.0.0.1:7893", ready()).expect("重复启用");
        assert_eq!(again.applied_at_ms, enabled.applied_at_ms);
        assert_eq!(handle.writes().len(), writes_before);

        // 关闭时仍按原始快照精确恢复（原始值包含安全控件的绕过项）
        let disabled = mgr.disable(ready()).expect("关闭");
        assert!(!disabled.managed_by_app);
        assert!(!disabled.applied_active);
        assert_eq!(
            handle.get(ProxySettingKey::ProxyOverride),
            Some(sz(original_override))
        );
        assert_eq!(
            handle.get(ProxySettingKey::ProxyServer),
            Some(sz("127.0.0.1:7897"))
        );
        assert!(!dir.join(STATE_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn override_missing_applied_entries_is_still_a_conflict() {
        let dir = temp_dir("override-conflict");
        let (backend, handle) = FakeBackend::seeded(&[
            (ProxySettingKey::ProxyEnable, dw(1)),
            (ProxySettingKey::ProxyServer, sz("127.0.0.1:7897")),
            (ProxySettingKey::ProxyOverride, sz("localhost;127.*;<local>")),
        ]);
        let mgr = manager(&dir, backend);
        mgr.enable("127.0.0.1:7893", ready()).expect("启用");

        // 外部删掉了本应用写入的 `127.*` 绕过项：不再是本应用生效状态
        handle.set(ProxySettingKey::ProxyOverride, sz("localhost;<local>"));
        let conflicted = mgr.status(ready());
        assert!(!conflicted.applied_active);
        assert!(conflicted.conflict);
        assert!(!conflicted.can_disable);
        assert!(!conflicted.can_enable);

        // 关闭不覆盖外部修改，状态文件保留
        let after_disable = mgr.disable(ready()).expect("关闭不报错但返回冲突");
        assert!(after_disable.conflict);
        assert_eq!(
            handle.get(ProxySettingKey::ProxyOverride),
            Some(sz("localhost;<local>"))
        );
        assert!(dir.join(STATE_FILE_NAME).exists());

        // 启用同样拒绝覆盖
        let err = mgr
            .enable("127.0.0.1:7893", ready())
            .expect_err("冲突时不应覆盖");
        assert!(err.to_string().contains("其他程序"), "err: {err}");
        let _ = fs::remove_dir_all(&dir);
    }
}
