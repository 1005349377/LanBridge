//! 应用与核心在线更新服务（P5-003）。
//!
//! 设计要点：
//! - **签名清单**：更新源提供 `latest.json` 与 `latest.json.sig`（Tauri signer / Minisign 签名）；
//!   清单签名校验失败直接拒绝，不解析任何字段（防止伪造清单引导下载任意文件）；
//! - **应用更新**：清单比较版本（不提供降级）→ 下载 NSIS 安装包（流式进度事件）→ 校验大小、
//!   SHA-256 与安装包 Minisign 签名 → 执行前再次校验 → 以 `/S /UPDATE /R` 启动安装程序，
//!   由 P5-002 安装器钩子通知当前实例正常退出（恢复系统代理 / 清理 TUN / 停止核心）并在安装完成后重启；
//! - **核心更新**：清单 `core` 提供版本、SHA-256（大小可选）与镜像列表；按顺序回退尝试镜像，
//!   下载后严格比对 SHA-256 与大小，再以 `-v` 探测候选核心版本；校验通过后先停止核心、
//!   在同目录原子替换并回读校验，失败自动回滚旧核心；校验通过记录绑定当前应用版本的
//!   `core_state.json`（应用升级后自动失效，回到随包核心常量）；
//! - **失败保留**：任何一步失败都保留旧版本与旧核心，不执行未验证的二进制；
//! - **状态广播**：每次阶段变化通过 `update://state` 事件推送完整 `UpdateState`，命令返回最新状态。

mod core_update;
mod manifest;
mod verify;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};

use crate::core::error::{AppError, AppResult};
use crate::core::paths::default_app_data_dir;
use crate::core::time::now_ms;
use crate::database::{settings as settings_db, Database};
use crate::mihomo::binary;
use crate::mihomo::config;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::mihomo::{MihomoCoreInfo, MihomoCoreStatus};
use crate::models::update::{
    AppUpdateState, AvailableAppUpdate, AvailableCoreUpdate, CoreUpdateState, UpdatePhase,
    UpdateProgress, UpdateSettings, UpdateState, DEFAULT_UPDATE_ENDPOINT,
};
use crate::profiles::ProfilePaths;
use crate::system::proxy::SystemProxyManager;
use crate::tun::service as tun_service;

pub use manifest::UpdateManifest;

/// `app_settings` 中保存更新设置的键。
pub const UPDATE_SETTINGS_KEY: &str = "update_settings";
/// 更新状态广播事件名。
pub const UPDATE_STATE_EVENT: &str = "update://state";
/// 暂存目录名（位于应用数据目录下）。
const STAGING_DIR: &str = "updates";
/// 清单响应最大字节数（1 MiB）。
const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
/// 签名响应最大字节数（16 KiB）。
const MAX_SIGNATURE_BYTES: usize = 16 * 1024;
/// 清单请求超时（秒）。
const MANIFEST_TIMEOUT_SECS: u64 = 20;
/// 下载超时（秒）。
const DOWNLOAD_TIMEOUT_SECS: u64 = 1800;
/// 下载进度事件最小间隔（毫秒），避免高频 IPC。
const PROGRESS_EMIT_INTERVAL_MS: u128 = 120;
/// 安装包 / 核心文件硬上限（1 GiB），防御异常大响应。
const MAX_DOWNLOAD_BYTES: u64 = 1024 * 1024 * 1024;
/// 自动检查延迟（秒）：等待窗口与各托管状态就绪。
const AUTO_CHECK_DELAY_SECS: u64 = 6;

/// 已下载并通过校验的应用更新包。
#[derive(Debug, Clone)]
struct DownloadedApp {
    path: PathBuf,
    version: String,
    sha256: String,
    signature: String,
}

struct Inner {
    state: UpdateState,
    /// 最近一次通过签名校验的更新清单（下载 / 安装仅使用该清单内容）
    manifest: Option<UpdateManifest>,
    downloaded_app: Option<DownloadedApp>,
    busy_check: bool,
    busy_app_download: bool,
    busy_core_download: bool,
    busy_install: bool,
}

/// 更新管理器（Tauri 托管状态）。
pub struct UpdateManager {
    inner: Mutex<Inner>,
}

impl UpdateManager {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 以持久化的更新设置构造管理器（初始核心信息来自缓存的 `inspect_core`）。
    pub fn new(settings: UpdateSettings) -> Self {
        let core_info = binary::inspect_core();
        let state = UpdateState {
            app: AppUpdateState {
                current_version: env!("CARGO_PKG_VERSION").to_string(),
                phase: UpdatePhase::Idle,
                available: None,
                progress: None,
                message: None,
                error: None,
                last_checked_at_ms: None,
                auto_check: settings.auto_check,
            },
            core: core_state_from_info(&core_info),
            settings,
        };
        Self {
            inner: Mutex::new(Inner {
                state,
                manifest: None,
                downloaded_app: None,
                busy_check: false,
                busy_app_download: false,
                busy_core_download: false,
                busy_install: false,
            }),
        }
    }

    /// 是否启用启动后自动检查。
    pub fn auto_check_enabled(&self) -> bool {
        self.lock().state.settings.auto_check
    }

}

fn core_state_from_info(info: &MihomoCoreInfo) -> CoreUpdateState {
    CoreUpdateState {
        installed_version: info.version.clone(),
        installed_sha256: info.sha256.clone(),
        expected_version: info.expected_version.clone(),
        phase: UpdatePhase::Idle,
        available: None,
        progress: None,
        message: None,
        error: None,
        last_checked_at_ms: None,
    }
}

fn apply_core_info(core: &mut CoreUpdateState, info: &MihomoCoreInfo) {
    core.installed_version = info.version.clone();
    core.installed_sha256 = info.sha256.clone();
    core.expected_version = info.expected_version.clone();
}

fn emit_state(app: &AppHandle, state: &UpdateState) {
    let _ = app.emit(UPDATE_STATE_EVENT, state);
}

/// 广播当前内存状态（不触发核心重新探测）。
fn emit_current(app: &AppHandle, manager: &UpdateManager) {
    let state = manager.lock().state.clone();
    emit_state(app, &state);
}

/// 读取持久化的更新设置；缺失、损坏或端点无效时回退默认设置。
pub fn load_settings(db: &Database) -> UpdateSettings {
    let stored = settings_db::get_setting(db, UPDATE_SETTINGS_KEY)
        .ok()
        .flatten();
    let mut settings: UpdateSettings = stored
        .as_deref()
        .and_then(|raw| serde_json::from_str::<UpdateSettings>(raw).ok())
        .unwrap_or_default();
    if manifest::validate_url(&settings.endpoint).is_err() {
        settings.endpoint = DEFAULT_UPDATE_ENDPOINT.to_string();
    }
    settings
}

/// 清理更新暂存目录（`<数据目录>/updates`）内的所有文件与子目录。
///
/// 已下载更新包与候选核心只对当前进程会话有效，升级重启或异常退出后不再可用，
/// 启动时统一清理，避免安装包副本长期占用用户数据目录。
fn cleanup_staging_dir(staging: &Path) {
    if staging.exists() {
        if let Err(err) = std::fs::remove_dir_all(staging) {
            eprintln!("[lanbridge] 清理更新暂存目录失败：{err}");
        }
    }
}

/// 启动时清理上次会话遗留的更新暂存（失败仅记录日志，不影响启动）。
pub fn cleanup_stale_staging() {
    let Some(data_dir) = default_app_data_dir() else {
        return;
    };
    cleanup_staging_dir(&data_dir.join(STAGING_DIR));
}

/// 当前完整更新状态（同时刷新核心已安装版本 / 哈希）。
pub fn snapshot(manager: &UpdateManager) -> UpdateState {
    let info = binary::inspect_core();
    let mut inner = manager.lock();
    apply_core_info(&mut inner.state.core, &info);
    inner.state.clone()
}

/// 保存更新设置；端点变化时清空已获取的清单与已下载状态（需重新检查）。
pub fn save_settings(
    db: &Database,
    app: &AppHandle,
    manager: &UpdateManager,
    settings: UpdateSettings,
) -> AppResult<UpdateState> {
    let endpoint = settings.endpoint.trim().to_string();
    manifest::validate_url(&endpoint).map_err(|err| AppError::Update(format!("更新端点无效：{err}")))?;
    let normalized = UpdateSettings {
        endpoint,
        auto_check: settings.auto_check,
    };
    let raw = serde_json::to_string(&normalized)
        .map_err(|err| AppError::Update(format!("更新设置序列化失败：{err}")))?;
    settings_db::set_setting(db, UPDATE_SETTINGS_KEY, &raw)?;

    {
        let mut inner = manager.lock();
        let endpoint_changed = inner.state.settings.endpoint != normalized.endpoint;
        inner.state.settings = normalized.clone();
        inner.state.app.auto_check = normalized.auto_check;
        if endpoint_changed {
            inner.manifest = None;
            inner.downloaded_app = None;
            reset_app_state(&mut inner.state.app);
            reset_core_state(&mut inner.state.core);
        }
        let state = inner.state.clone();
        drop(inner);
        emit_state(app, &state);
    }
    Ok(snapshot(manager))
}

fn reset_app_state(app: &mut AppUpdateState) {
    app.phase = UpdatePhase::Idle;
    app.available = None;
    app.progress = None;
    app.message = None;
    app.error = None;
    app.last_checked_at_ms = None;
}

fn reset_core_state(core: &mut CoreUpdateState) {
    core.phase = UpdatePhase::Idle;
    core.available = None;
    core.progress = None;
    core.message = None;
    core.error = None;
    core.last_checked_at_ms = None;
}

/// 检查应用与核心更新（获取签名清单 → 验签 → 解析 → 比较版本）。
pub async fn check_updates(
    app: &AppHandle,
    manager: &UpdateManager,
    db: &Database,
) -> AppResult<UpdateState> {
    let settings = {
        let mut inner = manager.lock();
        if inner.busy_check || inner.busy_app_download || inner.busy_core_download || inner.busy_install
        {
            return Err(AppError::Update("已有更新操作正在进行，请稍候".to_string()));
        }
        inner.busy_check = true;
        inner.state.app.phase = UpdatePhase::Checking;
        inner.state.app.error = None;
        inner.state.app.progress = None;
        inner.state.app.message = Some("正在检查更新…".to_string());
        inner.state.settings.clone()
    };
    emit_current(app, manager);

    let fetched = fetch_manifest(&settings.endpoint).await;
    // 以数据库中的最新设置为准（避免检查期间设置被修改后仍提示旧端点）
    let latest_settings = load_settings(db);
    let now = now_ms();

    let state = {
        let mut inner = manager.lock();
        inner.busy_check = false;
        inner.state.settings = latest_settings;
        inner.state.app.auto_check = inner.state.settings.auto_check;
        inner.state.app.last_checked_at_ms = Some(now);
        inner.state.core.last_checked_at_ms = Some(now);
        match fetched {
            Err(error) => {
                inner.manifest = None;
                inner.downloaded_app = None;
                let current = env!("CARGO_PKG_VERSION");
                inner.state.app.phase = UpdatePhase::Error;
                inner.state.app.available = None;
                inner.state.app.error = Some(error.clone());
                inner.state.app.message = Some(format!("当前版本 v{current}"));
                inner.state.core.phase = UpdatePhase::Error;
                inner.state.core.available = None;
                inner.state.core.progress = None;
                inner.state.core.error = Some("未获取到更新清单，暂时无法检查核心更新".to_string());
                inner.state.core.message = None;
            }
            Ok(manifest) => inner.apply_manifest(manifest, now),
        }
        inner.state.clone()
    };
    emit_state(app, &state);
    Ok(snapshot(manager))
}

impl Inner {
    fn apply_manifest(&mut self, manifest: UpdateManifest, _now: u64) {
        let current = env!("CARGO_PKG_VERSION").to_string();

        // ---------- 应用更新 ----------
        {
            let app = &mut self.state.app;
            app.progress = None;
            if manifest::is_newer(&manifest.version, &current) {
                match manifest.windows_asset() {
                    Ok(asset) => {
                        let available = AvailableAppUpdate {
                            version: manifest.version.clone(),
                            notes: manifest.notes.clone(),
                            pub_date: manifest.pub_date.clone(),
                            file_name: manifest::asset_file_name(&asset.url, &manifest.version),
                            size: asset.size,
                            sha256: asset
                                .sha256
                                .clone()
                                .unwrap_or_default()
                                .to_ascii_lowercase(),
                        };
                        let keep_ready = self
                            .downloaded_app
                            .as_ref()
                            .map(|downloaded| {
                                downloaded.version == available.version
                                    && downloaded.sha256.eq_ignore_ascii_case(&available.sha256)
                                    && downloaded.path.is_file()
                            })
                            .unwrap_or(false);
                        app.available = Some(available);
                        app.error = None;
                        if keep_ready {
                            app.phase = UpdatePhase::Ready;
                            app.message =
                                Some("更新包已下载并通过签名校验，可安装".to_string());
                        } else {
                            self.downloaded_app = None;
                            app.phase = UpdatePhase::Available;
                            app.message =
                                Some(format!("发现新版本 v{}（当前 v{current}）", manifest.version));
                        }
                    }
                    Err(error) => {
                        self.downloaded_app = None;
                        app.available = None;
                        app.phase = UpdatePhase::Error;
                        app.error = Some(error);
                        app.message = None;
                    }
                }
            } else {
                self.downloaded_app = None;
                app.available = None;
                app.phase = UpdatePhase::UpToDate;
                app.error = None;
                app.message = Some(format!("当前已是最新版本（v{current}）"));
            }
        }

        // ---------- 核心更新 ----------
        let core_info = binary::inspect_core();
        {
            let core = &mut self.state.core;
            apply_core_info(core, &core_info);
            core.progress = None;
            match &manifest.core {
                None => {
                    core.available = None;
                    core.phase = UpdatePhase::UpToDate;
                    core.error = None;
                    core.message = Some("更新源未提供核心更新信息".to_string());
                }
                Some(release) => match release.validate() {
                    Err(error) => {
                        core.available = None;
                        core.phase = UpdatePhase::Error;
                        core.error = Some(format!("核心更新信息无效：{error}"));
                        core.message = None;
                    }
                    Ok(()) => {
                        let installed_sha = core_info.sha256.clone().unwrap_or_default();
                        if installed_sha.eq_ignore_ascii_case(&release.sha256) {
                            core.available = None;
                            core.phase = UpdatePhase::UpToDate;
                            core.error = None;
                            core.message = Some(format!("核心已是最新（{}）", release.version));
                        } else {
                            core.available = Some(AvailableCoreUpdate {
                                version: release.version.clone(),
                                notes: release.notes.clone(),
                                sha256: release.sha256.to_ascii_lowercase(),
                                size: release.size,
                                mirror_count: release.urls.len() as u32,
                            });
                            core.phase = UpdatePhase::Available;
                            core.error = None;
                            core.message = Some(format!(
                                "发现核心更新 {}（当前 {}）",
                                release.version,
                                core_info
                                    .version
                                    .clone()
                                    .unwrap_or_else(|| "未知".to_string())
                            ));
                        }
                    }
                },
            }
        }

        self.manifest = Some(manifest);
    }
}

/// 获取清单与签名并完成验签、解析。
async fn fetch_manifest(endpoint: &str) -> Result<UpdateManifest, String> {
    let manifest_url = manifest::validate_url(endpoint).map_err(|err| format!("更新端点无效：{err}"))?;
    let signature_url = manifest::signature_url(&manifest_url)?;
    let client = manifest::build_client(&manifest_url, Duration::from_secs(MANIFEST_TIMEOUT_SECS))?;
    let raw = fetch_limited(&client, manifest_url.as_str(), MAX_MANIFEST_BYTES)
        .await
        .map_err(|err| format!("无法获取更新清单：{err}"))?;
    let sig_raw = fetch_limited(&client, signature_url.as_str(), MAX_SIGNATURE_BYTES)
        .await
        .map_err(|err| format!("无法获取更新清单签名：{err}"))?;
    let sig_text = String::from_utf8(sig_raw).map_err(|_| "更新清单签名不是有效的 UTF-8 文本".to_string())?;
    verify::verify_bytes(verify::UPDATER_PUBKEY, &raw, &sig_text)
        .map_err(|_| "更新清单签名校验失败，已拒绝该更新源".to_string())?;
    manifest::parse_manifest(&raw).map_err(|err| format!("更新清单格式无效：{err}"))
}

/// 读取受限大小的响应体。
async fn fetch_limited(
    client: &reqwest::Client,
    url: &str,
    limit: usize,
) -> Result<Vec<u8>, String> {
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|err| describe_reqwest_error(&err))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("服务器返回 HTTP {}", status.as_u16()));
    }
    if let Some(length) = response.content_length() {
        if length > limit as u64 {
            return Err(format!("响应过大（上限 {limit} 字节）"));
        }
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| describe_reqwest_error(&err))?
    {
        if body.len() + chunk.len() > limit {
            return Err(format!("响应过大（上限 {limit} 字节）"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// 将网络错误映射为简短可读原因（不拼接内部细节与 URL）。
fn describe_reqwest_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "请求超时".to_string()
    } else if err.is_connect() {
        "无法连接服务器".to_string()
    } else if err.is_redirect() {
        "重定向次数过多".to_string()
    } else if err.is_decode() {
        "响应解码失败".to_string()
    } else {
        "网络请求失败".to_string()
    }
}

fn percent_of(downloaded: u64, total: Option<u64>) -> Option<u8> {
    total.filter(|value| *value > 0).map(|value| {
        let ratio = (downloaded.min(value) as f64 / value as f64).clamp(0.0, 1.0);
        (ratio * 100.0).floor() as u8
    })
}

fn set_app_progress(
    app: &AppHandle,
    manager: &UpdateManager,
    downloaded: u64,
    total: Option<u64>,
    message: Option<String>,
) {
    let mut inner = manager.lock();
    if message.is_some() {
        inner.state.app.message = message;
    }
    inner.state.app.progress = Some(UpdateProgress {
        downloaded_bytes: downloaded,
        total_bytes: total,
        percent: percent_of(downloaded, total),
        source_index: None,
        source_total: None,
    });
    let state = inner.state.clone();
    drop(inner);
    emit_state(app, &state);
}

fn set_core_progress(
    app: &AppHandle,
    manager: &UpdateManager,
    downloaded: u64,
    total: Option<u64>,
    source_index: u32,
    source_total: u32,
) {
    let mut inner = manager.lock();
    inner.state.core.progress = Some(UpdateProgress {
        downloaded_bytes: downloaded,
        total_bytes: total,
        percent: percent_of(downloaded, total),
        source_index: Some(source_index),
        source_total: Some(source_total),
    });
    let state = inner.state.clone();
    drop(inner);
    emit_state(app, &state);
}

/// 下载应用更新包（流式进度 + 大小 / SHA-256 / Minisign 签名校验）。
pub async fn download_app_update(app: &AppHandle, manager: &UpdateManager) -> AppResult<UpdateState> {
    let data_dir = default_app_data_dir()
        .ok_or_else(|| AppError::Update("无法解析应用数据目录".to_string()))?;
    let (asset, available) = {
        let mut inner = manager.lock();
        if inner.busy_check || inner.busy_app_download || inner.busy_core_download || inner.busy_install
        {
            return Err(AppError::Update("已有更新操作正在进行，请稍候".to_string()));
        }
        let Some(manifest) = inner.manifest.clone() else {
            return Err(AppError::Update("请先检查更新".to_string()));
        };
        let Some(available) = inner.state.app.available.clone() else {
            return Err(AppError::Update("当前没有可用的应用更新".to_string()));
        };
        if inner.state.app.phase == UpdatePhase::Ready
            && inner
                .downloaded_app
                .as_ref()
                .map(|downloaded| downloaded.path.is_file())
                .unwrap_or(false)
        {
            return Ok(inner.state.clone());
        }
        let asset = manifest.windows_asset().map_err(AppError::Update)?.clone();
        inner.busy_app_download = true;
        inner.downloaded_app = None;
        inner.state.app.phase = UpdatePhase::Downloading;
        inner.state.app.error = None;
        inner.state.app.message = Some(format!("正在下载 v{}…", available.version));
        inner.state.app.progress = Some(UpdateProgress {
            downloaded_bytes: 0,
            total_bytes: available.size,
            percent: Some(0),
            source_index: None,
            source_total: None,
        });
        (asset, available)
    };
    emit_current(app, manager);

    let result = download_and_verify_app(app, manager, &data_dir, &asset, &available).await;
    let state = {
        let mut inner = manager.lock();
        inner.busy_app_download = false;
        match result {
            Ok(downloaded) => {
                inner.state.app.phase = UpdatePhase::Ready;
                inner.state.app.progress = None;
                inner.state.app.error = None;
                inner.state.app.message = Some(format!(
                    "v{} 更新包已下载并通过签名校验，可安装",
                    downloaded.version
                ));
                inner.downloaded_app = Some(downloaded);
            }
            Err(error) => {
                inner.downloaded_app = None;
                inner.state.app.phase = UpdatePhase::Error;
                inner.state.app.progress = None;
                inner.state.app.error = Some(error);
            }
        }
        inner.state.clone()
    };
    emit_state(app, &state);
    Ok(snapshot(manager))
}

async fn download_and_verify_app(
    app: &AppHandle,
    manager: &UpdateManager,
    data_dir: &Path,
    asset: &manifest::PlatformAsset,
    available: &AvailableAppUpdate,
) -> Result<DownloadedApp, String> {
    use std::io::Write;

    let url = manifest::validate_url(&asset.url).map_err(|err| format!("安装包下载地址无效：{err}"))?;
    let client = manifest::build_client(&url, Duration::from_secs(DOWNLOAD_TIMEOUT_SECS))?;
    let dir = data_dir.join(STAGING_DIR).join("app");
    std::fs::create_dir_all(&dir).map_err(|err| format!("无法创建更新暂存目录：{err}"))?;
    let final_path = dir.join(&available.file_name);
    let part_path = dir.join(format!("{}.part", available.file_name));
    let _ = std::fs::remove_file(&part_path);

    let outcome: Result<DownloadedApp, String> = async {
        let mut response = client
            .get(url.as_str())
            .send()
            .await
            .map_err(|err| format!("无法连接下载服务器：{}", describe_reqwest_error(&err)))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("下载服务器返回 HTTP {}", status.as_u16()));
        }
        let declared_size = available.size;
        let total = response.content_length().or(declared_size);
        if let Some(size) = total {
            if size > MAX_DOWNLOAD_BYTES {
                return Err(format!("安装包大小超过上限（{size} 字节）"));
            }
        }

        let mut file =
            std::fs::File::create(&part_path).map_err(|err| format!("无法创建暂存文件：{err}"))?;
        let mut hasher = Sha256::new();
        let mut downloaded = 0u64;
        let mut last_emit = Instant::now();
        let mut last_emitted_percent: Option<u8> = None;

        loop {
            let chunk = response
                .chunk()
                .await
                .map_err(|err| format!("下载中断：{}", describe_reqwest_error(&err)))?;
            let Some(chunk) = chunk else { break };
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            if downloaded > MAX_DOWNLOAD_BYTES {
                return Err("安装包大小超过上限，已中止下载".to_string());
            }
            if let Some(expected) = declared_size {
                if downloaded > expected {
                    return Err(format!(
                        "安装包大小超过清单声明（预期 {expected} 字节），已中止下载"
                    ));
                }
            }
            hasher.update(&chunk);
            file.write_all(&chunk)
                .map_err(|err| format!("写入暂存文件失败：{err}"))?;

            let percent = percent_of(downloaded, total);
            if last_emit.elapsed().as_millis() >= PROGRESS_EMIT_INTERVAL_MS
                && percent != last_emitted_percent
            {
                set_app_progress(app, manager, downloaded, total, None);
                last_emit = Instant::now();
                last_emitted_percent = percent;
            }
        }
        let _ = file.sync_all();
        drop(file);
        set_app_progress(app, manager, downloaded, total, None);

        if let Some(expected) = declared_size {
            if downloaded != expected {
                return Err(format!(
                    "安装包大小与清单不一致（预期 {expected} 字节，实际 {downloaded} 字节），已拒绝该更新包"
                ));
            }
        }
        let digest = format!("{:x}", hasher.finalize());
        if !digest.eq_ignore_ascii_case(&available.sha256) {
            return Err("安装包 SHA-256 与清单不一致，已拒绝该更新包".to_string());
        }

        {
            let mut inner = manager.lock();
            inner.state.app.phase = UpdatePhase::Verifying;
            inner.state.app.progress = None;
            inner.state.app.message = Some("正在校验更新包签名与完整性…".to_string());
            let state = inner.state.clone();
            drop(inner);
            emit_state(app, &state);
        }

        let bytes = std::fs::read(&part_path).map_err(|err| format!("无法读取更新包：{err}"))?;
        verify::verify_bytes(verify::UPDATER_PUBKEY, &bytes, &asset.signature)
            .map_err(|_| "安装包签名校验失败，已拒绝该更新包".to_string())?;

        if final_path.exists() {
            std::fs::remove_file(&final_path)
                .map_err(|err| format!("无法清理旧更新包：{err}"))?;
        }
        std::fs::rename(&part_path, &final_path)
            .map_err(|err| format!("无法保存更新包：{err}"))?;
        // 清理旧版本安装包（仅保留本次校验通过的包）
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path != final_path && path.is_file() {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Ok(DownloadedApp {
            path: final_path,
            version: available.version.clone(),
            sha256: available.sha256.clone(),
            signature: asset.signature.clone(),
        })
    }
    .await;

    if outcome.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    outcome
}

/// 执行前再次校验已下载的更新包（文件存在、SHA-256、签名均一致）。
fn verify_downloaded_app(downloaded: &DownloadedApp) -> Result<(), String> {
    let bytes = std::fs::read(&downloaded.path)
        .map_err(|_| "更新包已不存在，请重新下载".to_string())?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    if !digest.eq_ignore_ascii_case(&downloaded.sha256) {
        return Err("更新包内容已变化（SHA-256 不匹配），已拒绝执行".to_string());
    }
    verify::verify_bytes(verify::UPDATER_PUBKEY, &bytes, &downloaded.signature)
        .map_err(|_| "更新包签名校验失败，已拒绝执行".to_string())?;
    Ok(())
}

/// 启动 NSIS 安装程序：`/S` 静默、`/UPDATE` 更新模式（保留开机启动与快捷方式）、`/R` 安装后重启应用。
fn spawn_installer(path: &Path) -> Result<std::process::Child, String> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(path);
    command
        .args(["/S", "/UPDATE", "/R"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NEW_PROCESS_GROUP：安装器独立于当前进程组，主进程退出后继续完成安装
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    command.spawn().map_err(|err| err.to_string())
}

/// 安装已下载并校验通过的应用更新：再次校验后启动安装程序。
///
/// 当前实例由安装器 `PREINSTALL` 钩子（`--installer-cleanup` 命名事件）通知正常退出，
/// 安装完成后安装器通过 `/R` 重新启动新版本；若安装程序异常退出，应用保持当前版本并恢复可操作状态。
pub fn install_app_update(app: &AppHandle, manager: &UpdateManager) -> AppResult<UpdateState> {
    let downloaded = {
        let mut inner = manager.lock();
        if inner.busy_install {
            return Err(AppError::Update("更新安装已在进行中".to_string()));
        }
        if inner.busy_check || inner.busy_app_download || inner.busy_core_download {
            return Err(AppError::Update("已有更新操作正在进行，请稍候".to_string()));
        }
        let Some(downloaded) = inner.downloaded_app.clone() else {
            return Err(AppError::Update("请先下载更新包并通过校验".to_string()));
        };
        if inner.state.app.phase != UpdatePhase::Ready {
            return Err(AppError::Update(
                "更新包尚未就绪，请先完成下载与校验".to_string(),
            ));
        }
        inner.busy_install = true;
        inner.state.app.phase = UpdatePhase::Installing;
        inner.state.app.error = None;
        inner.state.app.progress = None;
        inner.state.app.message = Some(format!(
            "正在启动安装程序，将升级到 v{}…",
            downloaded.version
        ));
        downloaded
    };
    emit_current(app, manager);

    if let Err(error) = verify_downloaded_app(&downloaded) {
        let _ = std::fs::remove_file(&downloaded.path);
        let state = {
            let mut inner = manager.lock();
            inner.busy_install = false;
            inner.downloaded_app = None;
            inner.state.app.phase = UpdatePhase::Error;
            inner.state.app.error = Some(error);
            inner.state.app.message = None;
            inner.state.clone()
        };
        emit_state(app, &state);
        return Ok(snapshot(manager));
    }

    let mut child = match spawn_installer(&downloaded.path) {
        Ok(child) => child,
        Err(error) => {
            let state = {
                let mut inner = manager.lock();
                inner.busy_install = false;
                inner.state.app.phase = UpdatePhase::Error;
                inner.state.app.error = Some(format!("无法启动安装程序：{error}"));
                inner.state.app.message = None;
                inner.state.clone()
            };
            emit_state(app, &state);
            return Ok(snapshot(manager));
        }
    };

    // 监视安装进程：成功时正常情况下已由安装器钩子通知退出（这里兜底确保退出）；
    // 安装程序失败时恢复状态，应用继续以当前版本运行。
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let waited = tauri::async_runtime::spawn_blocking(move || child.wait()).await;
        match waited {
            Ok(Ok(status)) if status.success() => {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                handle.exit(0);
            }
            Ok(Ok(status)) => {
                let code = status
                    .code()
                    .map_or_else(|| "未知".to_string(), |code| code.to_string());
                let Some(manager) = handle.try_state::<UpdateManager>() else {
                    return;
                };
                let state = {
                    let mut inner = manager.lock();
                    inner.busy_install = false;
                    inner.state.app.phase = UpdatePhase::Error;
                    inner.state.app.error = Some(format!(
                        "安装程序异常退出（退出码 {code}），升级未完成，当前版本保持不变"
                    ));
                    inner.state.app.message = None;
                    inner.state.clone()
                };
                emit_state(&handle, &state);
            }
            _ => {}
        }
    });

    Ok(snapshot(manager))
}

/// 下载核心更新（多镜像顺序回退 + SHA-256 校验 + 候选探测 + 原子替换 / 回滚）。
pub async fn download_core_update(
    app: &AppHandle,
    manager: &UpdateManager,
    process: &MihomoProcessManager,
    proxy: &SystemProxyManager,
    db: &Database,
) -> AppResult<UpdateState> {
    let data_dir = default_app_data_dir()
        .ok_or_else(|| AppError::Update("无法解析应用数据目录".to_string()))?;
    let release = {
        let mut inner = manager.lock();
        if inner.busy_check || inner.busy_app_download || inner.busy_core_download || inner.busy_install
        {
            return Err(AppError::Update("已有更新操作正在进行，请稍候".to_string()));
        }
        let Some(manifest) = inner.manifest.clone() else {
            return Err(AppError::Update("请先检查更新".to_string()));
        };
        let Some(available) = inner.state.core.available.clone() else {
            return Err(AppError::Update("当前没有可用的核心更新".to_string()));
        };
        let Some(release) = manifest.core.clone() else {
            return Err(AppError::Update("更新清单未提供核心更新".to_string()));
        };
        release.validate().map_err(AppError::Update)?;
        if release.version != available.version
            || !release.sha256.eq_ignore_ascii_case(&available.sha256)
        {
            return Err(AppError::Update(
                "核心更新信息已变化，请重新检查更新".to_string(),
            ));
        }
        inner.busy_core_download = true;
        inner.state.core.phase = UpdatePhase::Downloading;
        inner.state.core.error = None;
        inner.state.core.message = Some(format!("正在下载核心 {}…", release.version));
        inner.state.core.progress = Some(UpdateProgress {
            downloaded_bytes: 0,
            total_bytes: release.size,
            percent: Some(0),
            source_index: Some(1),
            source_total: Some(release.urls.len() as u32),
        });
        release
    };
    emit_current(app, manager);

    let candidate = match download_core_from_mirrors(app, manager, &data_dir, &release).await {
        Ok(candidate) => candidate,
        Err(error) => {
            let state = {
                let mut inner = manager.lock();
                inner.busy_core_download = false;
                inner.state.core.phase = UpdatePhase::Error;
                inner.state.core.progress = None;
                inner.state.core.error = Some(error);
                inner.state.core.message = None;
                inner.state.clone()
            };
            emit_state(app, &state);
            return Ok(snapshot(manager));
        }
    };

    {
        let state = {
            let mut inner = manager.lock();
            inner.state.core.phase = UpdatePhase::Verifying;
            inner.state.core.progress = None;
            inner.state.core.message = Some("正在校验候选核心…".to_string());
            inner.state.clone()
        };
        emit_state(app, &state);
    }

    // 候选核心必须先可执行且版本与清单一致（不执行未通过校验的二进制；此处仅对已匹配 SHA-256 的候选执行 -v）
    let probe = binary::probe_binary_version(&candidate);
    let probe_ok = matches!(&probe, Ok(version) if *version == release.version);
    if !probe_ok {
        let _ = std::fs::remove_file(&candidate);
        let message = match probe {
            Ok(version) => format!(
                "候选核心版本与清单不一致（清单 {}，实际 {}），已放弃更新，原核心保持不变",
                release.version, version
            ),
            Err(error) => format!(
                "候选核心无法通过版本探测（{error}），已放弃更新，原核心保持不变"
            ),
        };
        let state = {
            let mut inner = manager.lock();
            inner.busy_core_download = false;
            inner.state.core.phase = UpdatePhase::Error;
            inner.state.core.progress = None;
            inner.state.core.error = Some(message);
            inner.state.core.message = None;
            inner.state.clone()
        };
        emit_state(app, &state);
        return Ok(snapshot(manager));
    }

    {
        let state = {
            let mut inner = manager.lock();
            inner.state.core.phase = UpdatePhase::Installing;
            inner.state.core.message = Some("正在替换核心文件…".to_string());
            inner.state.clone()
        };
        emit_state(app, &state);
    }

    let install_result =
        apply_core_candidate(&data_dir, &candidate, &release, process, proxy, db);
    let _ = std::fs::remove_file(&candidate);

    let state = {
        let mut inner = manager.lock();
        inner.busy_core_download = false;
        inner.state.core.progress = None;
        match install_result {
            Ok(message) => {
                inner.state.core.phase = UpdatePhase::Updated;
                inner.state.core.available = None;
                inner.state.core.error = None;
                inner.state.core.message = Some(message);
                inner.state.core.installed_version = Some(release.version.clone());
                inner.state.core.installed_sha256 = Some(release.sha256.to_ascii_lowercase());
                inner.state.core.expected_version = release.version.clone();
            }
            Err(error) => {
                inner.state.core.phase = UpdatePhase::Error;
                inner.state.core.error = Some(error);
                inner.state.core.message = None;
            }
        }
        inner.state.clone()
    };
    emit_state(app, &state);
    Ok(snapshot(manager))
}

fn core_file_token(version: &str) -> String {
    version
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// 按清单镜像顺序下载核心，失败 / 大小不符 / SHA-256 不匹配时自动切换到下一个镜像。
async fn download_core_from_mirrors(
    app: &AppHandle,
    manager: &UpdateManager,
    data_dir: &Path,
    release: &manifest::CoreRelease,
) -> Result<PathBuf, String> {
    let dir = data_dir.join(STAGING_DIR).join("core");
    std::fs::create_dir_all(&dir).map_err(|err| format!("无法创建核心暂存目录：{err}"))?;
    let token = core_file_token(&release.version);
    let candidate = dir.join(format!("mihomo-{token}.exe"));
    let part = dir.join(format!("mihomo-{token}.exe.part"));
    let total = release.urls.len() as u32;
    let mut failures: Vec<String> = Vec::new();

    for (index, raw_url) in release.urls.iter().enumerate() {
        let source_index = (index + 1) as u32;
        set_core_progress(app, manager, 0, release.size, source_index, total);
        let _ = std::fs::remove_file(&part);
        match download_single_core(
            app,
            manager,
            raw_url,
            &part,
            release,
            source_index,
            total,
        )
        .await
        {
            Ok(()) => {
                if candidate.exists() {
                    let _ = std::fs::remove_file(&candidate);
                }
                std::fs::rename(&part, &candidate)
                    .map_err(|err| format!("无法保存候选核心：{err}"))?;
                return Ok(candidate);
            }
            Err(reason) => {
                let _ = std::fs::remove_file(&part);
                failures.push(format!("镜像 {source_index}/{total}：{reason}"));
            }
        }
    }
    Err(format!(
        "核心更新下载失败：{} 个镜像均不可用或校验不匹配（{}）",
        total,
        failures.join("；")
    ))
}

async fn download_single_core(
    app: &AppHandle,
    manager: &UpdateManager,
    raw_url: &str,
    part_path: &Path,
    release: &manifest::CoreRelease,
    source_index: u32,
    source_total: u32,
) -> Result<(), String> {
    use std::io::Write;

    let url = manifest::validate_url(raw_url).map_err(|err| err.to_string())?;
    let client = manifest::build_client(&url, Duration::from_secs(DOWNLOAD_TIMEOUT_SECS))?;
    let mut response = client
        .get(url.as_str())
        .send()
        .await
        .map_err(|err| describe_reqwest_error(&err))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    let total = response.content_length().or(release.size);
    if let Some(size) = total {
        if size > MAX_DOWNLOAD_BYTES {
            return Err("文件大小超过上限".to_string());
        }
    }

    let mut file =
        std::fs::File::create(part_path).map_err(|err| format!("无法创建暂存文件：{err}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();

    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|err| describe_reqwest_error(&err))?;
        let Some(chunk) = chunk else { break };
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_DOWNLOAD_BYTES {
            return Err("文件大小超过上限".to_string());
        }
        if let Some(expected) = release.size {
            if downloaded > expected {
                return Err("下载内容超过清单声明大小".to_string());
            }
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .map_err(|err| format!("写入暂存文件失败：{err}"))?;
        if last_emit.elapsed().as_millis() >= PROGRESS_EMIT_INTERVAL_MS {
            set_core_progress(app, manager, downloaded, total, source_index, source_total);
            last_emit = Instant::now();
        }
    }
    let _ = file.sync_all();
    drop(file);
    set_core_progress(app, manager, downloaded, total, source_index, source_total);

    if let Some(expected) = release.size {
        if downloaded != expected {
            return Err(format!(
                "大小与清单不一致（预期 {expected} 字节，实际 {downloaded} 字节）"
            ));
        }
    }
    let digest = format!("{:x}", hasher.finalize());
    if !digest.eq_ignore_ascii_case(&release.sha256) {
        return Err("SHA-256 与清单不一致".to_string());
    }
    Ok(())
}

/// 替换核心文件并回读校验；失败回滚到原核心并尽量恢复原运行状态。
fn apply_core_candidate(
    data_dir: &Path,
    candidate: &Path,
    release: &manifest::CoreRelease,
    process: &MihomoProcessManager,
    proxy: &SystemProxyManager,
    db: &Database,
) -> Result<String, String> {
    let target = binary::resolve_binary_path()
        .ok_or_else(|| "未找到当前核心文件位置，无法应用核心更新".to_string())?;
    if !target.is_file() {
        return Err("当前核心文件不存在，无法备份与替换".to_string());
    }

    let was_running = process.status().running;
    if was_running {
        let paths = ProfilePaths::new(data_dir.to_path_buf());
        if let Err(err) = tun_service::clear_tun_config_on_core_stop(&paths, db) {
            eprintln!("[lanbridge] 核心更新前清理 TUN 配置失败：{err}");
        }
        if let Some(message) = proxy.restore_before_core_stop().message() {
            eprintln!("[lanbridge] 核心更新前系统代理处理：{message}");
        }
        if let Err(err) = process.stop() {
            return Err(format!("无法停止正在运行的核心，已放弃更新：{err}"));
        }
        // 等待进程句柄完全释放后再替换文件
        std::thread::sleep(Duration::from_millis(200));
    }

    if let Err(error) = core_update::apply_candidate(&target, candidate) {
        let _ = restart_core(data_dir, process, was_running);
        return Err(error);
    }

    if let Err(error) = binary::save_core_override(data_dir, &release.version, &release.sha256) {
        if let Err(rollback_err) = core_update::rollback(&target) {
            eprintln!("[lanbridge] 核心更新回滚失败：{rollback_err}");
        }
        binary::clear_core_override(data_dir);
        binary::invalidate_core_cache();
        let _ = restart_core(data_dir, process, was_running);
        return Err(format!("无法保存核心更新状态，已回滚：{error}"));
    }

    binary::invalidate_core_cache();
    let info = binary::inspect_core();
    let installed_ok = info.status == MihomoCoreStatus::Ready
        && info.checksum_ok
        && info
            .version
            .as_deref()
            .map(|version| version == release.version)
            .unwrap_or(false)
        && info
            .sha256
            .as_deref()
            .map(|sha| sha.eq_ignore_ascii_case(&release.sha256))
            .unwrap_or(false);
    if !installed_ok {
        if let Err(rollback_err) = core_update::rollback(&target) {
            eprintln!("[lanbridge] 核心更新回滚失败：{rollback_err}");
        }
        binary::clear_core_override(data_dir);
        binary::invalidate_core_cache();
        let _ = restart_core(data_dir, process, was_running);
        return Err("更新后的核心未通过完整性校验，已回滚到原核心".to_string());
    }

    core_update::finalize(&target);
    binary::invalidate_core_cache();
    let _ = binary::inspect_core();

    let mut message = format!("核心已更新到 {} 并通过 SHA-256 与版本校验", release.version);
    match restart_core(data_dir, process, was_running) {
        Ok(true) => message.push_str("，已重新启动核心"),
        Ok(false) => {}
        Err(error) => message.push_str(&format!("；核心重启失败（{error}），请手动启动核心")),
    }
    Ok(message)
}

/// 核心更新前处于运行状态时，替换完成后按原路径重新启动核心（TUN 配置仍按运行配置判断）。
fn restart_core(
    data_dir: &Path,
    process: &MihomoProcessManager,
    was_running: bool,
) -> Result<bool, String> {
    if !was_running {
        return Ok(false);
    }
    let working_dir = data_dir.join(config::WORKING_DIR_NAME);
    let ports = crate::models::mihomo::MihomoPorts::default();
    let result = if config::runtime_tun_enabled(&working_dir) {
        process.start_elevated(working_dir, &ports)
    } else {
        process.start(working_dir, &ports)
    };
    match result {
        Ok(status) if status.running => Ok(true),
        Ok(_) => Err("核心进程未处于运行状态".to_string()),
        Err(err) => Err(err.to_string()),
    }
}

/// 启动后延迟自动检查更新（仅当设置开启；失败仅记录日志，不打断启动）。
pub fn spawn_auto_check(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(AUTO_CHECK_DELAY_SECS)).await;
        let Some(manager) = app.try_state::<UpdateManager>() else {
            return;
        };
        if !manager.auto_check_enabled() {
            return;
        }
        let Some(db) = app.try_state::<Database>() else {
            return;
        };
        if let Err(err) = check_updates(&app, &manager, &db).await {
            eprintln!("[lanbridge] 启动自动检查更新失败：{err}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_settings_falls_back_to_default_on_missing_or_invalid() {
        let dir = crate::database::unique_temp_dir("update-settings");
        let db = Database::open(&dir).expect("open db");

        // 未保存 → 默认设置
        let defaults = load_settings(&db);
        assert_eq!(defaults.endpoint, DEFAULT_UPDATE_ENDPOINT);
        assert!(!defaults.auto_check);

        // 保存合法设置 → 读取一致
        settings_db::set_setting(
            &db,
            UPDATE_SETTINGS_KEY,
            r#"{"endpoint":"http://127.0.0.1:18080/latest.json","autoCheck":true}"#,
        )
        .expect("seed settings");
        let loaded = load_settings(&db);
        assert_eq!(loaded.endpoint, "http://127.0.0.1:18080/latest.json");
        assert!(loaded.auto_check);

        // 非回环 HTTP 端点不合法 → 回退默认端点，保留 autoCheck 字段
        settings_db::set_setting(
            &db,
            UPDATE_SETTINGS_KEY,
            r#"{"endpoint":"http://example.com/latest.json","autoCheck":true}"#,
        )
        .expect("seed invalid endpoint");
        let fallback = load_settings(&db);
        assert_eq!(fallback.endpoint, DEFAULT_UPDATE_ENDPOINT);

        // 损坏 JSON → 默认设置
        settings_db::set_setting(&db, UPDATE_SETTINGS_KEY, "{broken").expect("seed broken");
        let broken = load_settings(&db);
        assert_eq!(broken, UpdateSettings::default());

        // 兼容层（P5-005）：更高版本写入的未知字段被忽略，已知字段照常读取
        settings_db::set_setting(
            &db,
            UPDATE_SETTINGS_KEY,
            r#"{"endpoint":"http://127.0.0.1:18080/latest.json","autoCheck":true,"futurePolicy":"notify"}"#,
        )
        .expect("seed future settings");
        let future = load_settings(&db);
        assert_eq!(future.endpoint, "http://127.0.0.1:18080/latest.json");
        assert!(future.auto_check);

        // 缺失字段使用默认值（endpoint 缺失 → 默认端点；autoCheck 缺失 → false）
        settings_db::set_setting(&db, UPDATE_SETTINGS_KEY, r#"{"futurePolicy":"notify"}"#)
            .expect("seed missing fields");
        let missing = load_settings(&db);
        assert_eq!(missing, UpdateSettings::default());

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn percent_of_clamps_and_handles_unknown_total() {
        assert_eq!(percent_of(0, Some(100)), Some(0));
        assert_eq!(percent_of(50, Some(100)), Some(50));
        assert_eq!(percent_of(100, Some(100)), Some(100));
        assert_eq!(percent_of(120, Some(100)), Some(100));
        assert_eq!(percent_of(10, None), None);
        assert_eq!(percent_of(10, Some(0)), None);
    }

    #[test]
    fn cleanup_staging_dir_removes_leftover_updates_only_when_present() {
        let dir = crate::database::unique_temp_dir("update-staging");
        let staging = dir.join("updates");
        // 目录不存在时静默返回，不创建任何内容
        cleanup_staging_dir(&staging);
        assert!(!staging.exists());

        // 存在遗留安装包 / 候选核心时整体清理，但保留数据目录下的其它文件
        std::fs::create_dir_all(staging.join("app")).expect("create app staging");
        std::fs::create_dir_all(staging.join("core")).expect("create core staging");
        std::fs::write(staging.join("app").join("setup.exe"), b"stale").expect("write app");
        std::fs::write(staging.join("core").join("mihomo.exe.part"), b"stale").expect("write core");
        std::fs::write(dir.join("lanbridge.db"), b"keep").expect("write sibling");
        cleanup_staging_dir(&staging);
        assert!(!staging.exists());
        assert!(dir.join("lanbridge.db").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn core_file_token_is_sanitized() {
        assert_eq!(core_file_token("v1.19.35"), "v1.19.35");
        assert_eq!(core_file_token("v1.20/../x"), "v1.20_.._x");
        assert_eq!(core_file_token("v2 beta"), "v2_beta");
    }
}
