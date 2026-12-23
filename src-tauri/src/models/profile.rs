//! 配置（profile）元数据模型。
//!
//! - `ProfileRecord`：数据层内部记录（含 `credential_ref`，不直接返回给前端）；
//! - `ProfileSummary`：IPC 返回给前端的摘要（不含 `credential_ref` 实体值，仅 `hasCredential` 布尔标记）；
//! - `DeletedProfile`：删除操作结果（返回源文件路径供 P2-002 清理磁盘文件）。

use serde::Serialize;

/// 配置来源类型：本地文件 / 远程订阅；`Merge` 预留。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileSourceType {
    Local,
    Remote,
    Merge,
}

impl ProfileSourceType {
    /// 写入数据库 / 展示用的稳定字符串值（`profiles` 导入与仓储使用）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Remote => "remote",
            Self::Merge => "merge",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "local" => Some(Self::Local),
            "remote" => Some(Self::Remote),
            "merge" => Some(Self::Merge),
            _ => None,
        }
    }
}

/// 数据层内部的配置元数据记录（含凭据引用名，禁止直接序列化给前端）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileRecord {
    pub id: String,
    pub name: String,
    pub source_type: ProfileSourceType,
    /// 可展示的脱敏订阅 URL（不包含凭据或敏感查询参数）
    pub source_url: Option<String>,
    /// DPAPI 密文引用名（内部使用，不返回前端）
    pub credential_ref: Option<String>,
    /// 相对应用数据目录的源文件路径，如 `profiles/<id>/source.yaml`
    pub file_path: Option<String>,
    pub enabled: bool,
    /// 自动更新间隔（秒；0 = 关闭）
    pub auto_update_interval: u64,
    /// 上次成功更新（下载 / 导入）时间（Unix 毫秒）
    pub last_updated_at: Option<u64>,
    /// 上次更新失败原因（已脱敏）
    pub last_error: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

/// 返回给前端的配置摘要（camelCase）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub source_type: ProfileSourceType,
    pub source_url: Option<String>,
    pub file_path: Option<String>,
    pub enabled: bool,
    pub auto_update_interval: u64,
    pub last_updated_at: Option<u64>,
    pub last_error: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    /// 是否存在已保存的凭据引用（不暴露引用名本身）
    pub has_credential: bool,
}

impl From<&ProfileRecord> for ProfileSummary {
    fn from(record: &ProfileRecord) -> Self {
        Self {
            id: record.id.clone(),
            name: record.name.clone(),
            source_type: record.source_type,
            source_url: record.source_url.clone(),
            file_path: record.file_path.clone(),
            enabled: record.enabled,
            auto_update_interval: record.auto_update_interval,
            last_updated_at: record.last_updated_at,
            last_error: record.last_error.clone(),
            created_at: record.created_at,
            updated_at: record.updated_at,
            has_credential: record
                .credential_ref
                .as_deref()
                .map(|value| !value.trim().is_empty())
                .unwrap_or(false),
        }
    }
}

/// 删除配置的结果：返回源文件路径供上层清理磁盘文件，以及是否需要重启核心。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedProfile {
    pub id: String,
    pub file_path: Option<String>,
    /// 删除的是启用配置且核心正在运行时为 true（运行配置已回退为最小托管配置）
    pub restart_required: bool,
}

/// 启用 / 停用 / 刷新配置的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMutationResult {
    pub profile: ProfileSummary,
    /// 运行配置已变更且核心正在运行：需要重启核心后生效（不自动重启）
    pub restart_required: bool,
    /// 本次操作是否修改了 `mihomo/config.yaml`
    pub runtime_config_changed: bool,
}

/// 运行配置备份条目（`list_config_backups` 返回值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackupEntry {
    pub file_name: String,
    pub size_bytes: u64,
    pub created_at_ms: u64,
}

/// 恢复运行配置备份的结果（`restore_config_backup` 返回值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigRestoreResult {
    pub restored_from: String,
    pub restart_required: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_record(credential_ref: Option<&str>) -> ProfileRecord {
        ProfileRecord {
            id: "11111111-1111-4111-8111-111111111111".to_string(),
            name: "测试配置".to_string(),
            source_type: ProfileSourceType::Remote,
            source_url: Some("https://example.com/sub?token=***".to_string()),
            credential_ref: credential_ref.map(str::to_string),
            file_path: Some("profiles/11111111/source.yaml".to_string()),
            enabled: true,
            auto_update_interval: 3600,
            last_updated_at: Some(1_700_000_000_000),
            last_error: None,
            created_at: 1_700_000_000_000,
            updated_at: 1_700_000_000_500,
        }
    }

    #[test]
    fn summary_serializes_camel_case_and_hides_credential_ref() {
        let summary = ProfileSummary::from(&sample_record(Some("dpapi:profile-1")));
        let value = serde_json::to_value(&summary).expect("serialize summary");
        let object = value.as_object().expect("summary is object");

        for key in [
            "id",
            "name",
            "sourceType",
            "sourceUrl",
            "filePath",
            "enabled",
            "autoUpdateInterval",
            "lastUpdatedAt",
            "lastError",
            "createdAt",
            "updatedAt",
            "hasCredential",
        ] {
            assert!(object.contains_key(key), "缺少字段 {key}");
        }
        assert_eq!(object.len(), 12, "不应包含额外字段");
        assert!(!object.contains_key("credentialRef"));
        assert!(!object.contains_key("credential_ref"));
        assert_eq!(value["sourceType"], "remote");
        assert_eq!(value["hasCredential"], true);
        assert!(!value.to_string().contains("dpapi:profile-1"));
    }

    #[test]
    fn has_credential_is_false_when_reference_missing_or_blank() {
        assert!(!ProfileSummary::from(&sample_record(None)).has_credential);
        assert!(!ProfileSummary::from(&sample_record(Some("   "))).has_credential);
        assert!(ProfileSummary::from(&sample_record(Some("dpapi:x"))).has_credential);
    }

    #[test]
    fn source_type_round_trips_through_db_strings() {
        for source_type in [
            ProfileSourceType::Local,
            ProfileSourceType::Remote,
            ProfileSourceType::Merge,
        ] {
            assert_eq!(
                ProfileSourceType::from_db_str(source_type.as_str()),
                Some(source_type)
            );
        }
        assert_eq!(ProfileSourceType::from_db_str("unknown"), None);
    }
}
