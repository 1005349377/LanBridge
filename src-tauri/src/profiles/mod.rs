//! 配置（profile）导入、三层合并、真实校验、备份与运行配置应用（P2-002）。
//!
//! 模块划分：
//! - `compose`：纯函数合并器（应用托管运行参数 → 用户覆写 `custom/override.yaml` → 启用配置的 `source.yaml`）；
//! - `validate`：调用真实 `mihomo -t` 校验候选运行配置；
//! - `backup`：运行配置备份（最多 5 份）与恢复读取；
//! - `remote`：远程订阅下载（仅 http/https、大小 / 重定向 / 超时限制，错误不含完整 URL）；
//! - `service`：导入、更新、启用 / 停用、删除、备份恢复与自动更新调度。
//!
//! 磁盘布局（位于应用数据目录）：
//! ```text
//! profiles/<id>/source.yaml        订阅 / 本地导入原文（原子写）
//! custom/override.yaml             用户自定义覆写（全局一层，与配置解耦）
//! secrets/<ref>.bin                订阅完整 URL 的 DPAPI 密文
//! mihomo/config.yaml               最终运行配置（合并 + 校验通过后写入）
//! mihomo/backups/config-<毫秒>.yaml 运行配置历史备份（最多 5 份）
//! ```

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::mihomo::config;
pub mod backup;
pub mod compose;
pub mod remote;
pub mod service;
pub mod validate;

/// 配置原文目录名
pub const PROFILES_DIR_NAME: &str = "profiles";
/// 配置原文文件名
pub const SOURCE_FILE_NAME: &str = "source.yaml";
/// 用户覆写目录名
pub const CUSTOM_DIR_NAME: &str = "custom";
/// 用户覆写文件名
pub const OVERRIDE_FILE_NAME: &str = "override.yaml";
/// 导入配置内容上限（字节）：本地导入与远程下载共用
pub const MAX_PROFILE_CONTENT_BYTES: usize = 5 * 1024 * 1024;
/// 自动更新间隔下限（秒）；0 表示关闭
pub const MIN_AUTO_UPDATE_INTERVAL_SECS: u64 = 60;
/// 自动更新间隔上限（秒，30 天）
pub const MAX_AUTO_UPDATE_INTERVAL_SECS: u64 = 30 * 24 * 3600;
/// 后台自动更新检查周期（秒）
pub const AUTO_UPDATE_CHECK_INTERVAL_SECS: u64 = 60;
/// 订阅凭据引用名前缀（`<prefix><uuid>`）
pub const CREDENTIAL_REF_PREFIX: &str = "sub-";

/// 应用数据目录下的配置相关路径解析。
#[derive(Debug, Clone)]
pub struct ProfilePaths {
    data_dir: PathBuf,
}

impl ProfilePaths {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    /// 应用数据目录
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Mihomo 工作目录（运行配置与备份所在目录）
    pub fn working_dir(&self) -> PathBuf {
        self.data_dir.join(config::WORKING_DIR_NAME)
    }

    /// 运行配置路径
    pub fn runtime_config_path(&self) -> PathBuf {
        self.working_dir().join(config::RUNTIME_CONFIG_FILE)
    }

    /// 用户覆写文件路径
    pub fn override_path(&self) -> PathBuf {
        self.data_dir.join(CUSTOM_DIR_NAME).join(OVERRIDE_FILE_NAME)
    }

    /// 某个配置的原文目录 `profiles/<id>`
    pub fn profile_dir(&self, id: &str) -> PathBuf {
        self.data_dir.join(PROFILES_DIR_NAME).join(id)
    }

    /// 某个配置的原文文件绝对路径
    pub fn source_path(&self, id: &str) -> PathBuf {
        self.profile_dir(id).join(SOURCE_FILE_NAME)
    }

    /// 某个配置原文的数据库相对路径 `profiles/<id>/source.yaml`
    pub fn relative_source_path(id: &str) -> String {
        format!("{PROFILES_DIR_NAME}/{id}/{SOURCE_FILE_NAME}")
    }
}

/// 校验配置 id 可作为目录名（UUID 文本：字母、数字、连字符，1–64 字符）。
pub fn is_safe_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// 原子写文本文件（UTF-8 字节）。
pub fn write_text_atomic(path: &Path, content: &str) -> io::Result<()> {
    write_bytes_atomic(path, content.as_bytes())
}

/// 原子写字节文件：创建父目录 → 写同目录临时文件 → rename 替换。
pub fn write_bytes_atomic(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let tmp_path = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".{file_name}.tmp"));
    fs::write(&tmp_path, content)?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

/// 读取可选文本文件：文件不存在返回 `Ok(None)`。
pub fn read_optional_text(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}
