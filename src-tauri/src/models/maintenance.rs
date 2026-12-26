//! 数据与维护模型（P3-007-A）：配置备份包 / 本地版本与诊断信息导出。
//!
//! - 配置备份为单文件 JSON（`format = lanbridge-config-backup`，`formatVersion = 1`），
//!   只包含白名单设置、配置元数据与原文、路由 / 进程规则、`override.yaml` 原文；
//!   不包含订阅完整 URL、DPAPI 凭据密文 / 引用名、Controller Secret 与运行配置；
//! - 所有结构使用 camelCase 序列化，返回内容均不含 Secret 或凭据。

use serde::{Deserialize, Serialize};

/// 配置备份包的内容摘要（用于版本列表与当前配置概览）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSummary {
    /// 配置（profile）数量
    pub profile_count: u32,
    /// 用户普通路由规则数量
    pub routing_rule_count: u32,
    /// 进程规则数量
    pub process_rule_count: u32,
    /// `custom/override.yaml` 是否存在
    pub override_present: bool,
    /// `source.yaml` 原文缺失 / 不可读的配置数量
    pub missing_source_count: u32,
}

/// 本地配置备份版本条目（同时作为 `.meta.json` 文件内容）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigVersionEntry {
    /// 备份包文件名 `config-version-<毫秒>.json`
    pub file_name: String,
    /// 版本创建时间（Unix 毫秒，与文件名时间戳一致）
    pub created_at_ms: u64,
    /// 备份包字节数（列表以磁盘实际大小为准）
    pub size_bytes: u64,
    /// 创建时的应用版本
    pub app_version: String,
    /// 内容摘要
    pub summary: ConfigSummary,
}

/// 创建配置备份版本的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackupCreateResult {
    /// 新创建的版本条目
    pub version: ConfigVersionEntry,
    /// 创建后的最新维护状态
    pub state: MaintenanceState,
}

/// 导出一个本地版本的结果（只读，不修改磁盘）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackupExport {
    /// 本地版本文件名
    pub file_name: String,
    /// 建议下载文件名 `lanbridge-config-backup-<UTC>.json`
    pub download_name: String,
    /// 备份包完整 JSON 文本（与磁盘包文件一致）
    pub content: String,
    /// 备份包字节数
    pub size_bytes: u64,
    /// 版本创建时间（Unix 毫秒）
    pub created_at_ms: u64,
    /// 内容摘要（来自版本元数据）
    pub summary: ConfigSummary,
}

/// 数据与维护状态（`get_maintenance_state` 与变更命令的共同返回视图）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceState {
    /// 应用数据目录
    pub app_data_dir: String,
    /// 配置版本目录（`<app_data>/backups/config-versions`）
    pub config_version_dir: String,
    /// 本地配置版本保留上限
    pub max_config_versions: usize,
    /// 单个配置备份包大小上限（字节）
    pub max_config_backup_bytes: usize,
    /// 当前配置摘要（不读取原文内容）
    pub current_summary: ConfigSummary,
    /// 本地版本列表（最新在前，最多保留上限份）
    pub versions: Vec<ConfigVersionEntry>,
    /// 本次查询时间（Unix 毫秒）
    pub updated_at_ms: u64,
}

/// 配置恢复请求（`restore_config_from_backup`，P3-007-B）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreConfigRequest {
    /// 恢复来源类型：`version`（本地版本）或 `file`（上传 / 粘贴的备份文本）
    pub source_kind: String,
    /// `version` 来源的版本文件名；`file` 来源的展示文件名（可选，仅用于结果展示）
    pub file_name: Option<String>,
    /// `file` 来源的备份 JSON 文本（`version` 来源忽略）
    pub content: Option<String>,
    /// 恢复方式：`replace`（整体替换）或 `merge`（合并）
    pub mode: String,
}

/// 配置恢复结果（`restore_config_from_backup` 返回值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigRestoreOutcome {
    /// 恢复来源展示名（版本文件名或上传文件名，已脱敏截断）
    pub source_label: String,
    /// 恢复方式：`replace` / `merge`
    pub mode: String,
    /// 恢复前自动创建的当前配置快照（本地版本，计入版本列表）
    pub snapshot: ConfigVersionEntry,
    /// 恢复后的当前配置摘要
    pub summary: ConfigSummary,
    /// 恢复提示（凭据不可恢复 / 原文缺失 / TUN 段移除等）
    pub warnings: Vec<String>,
    /// 运行配置（`mihomo/config.yaml`）是否发生变化
    pub runtime_config_changed: bool,
    /// 核心运行中且运行配置发生变化：需要重启核心后生效（不自动重启）
    pub restart_required: bool,
    /// 恢复后的最新维护状态
    pub state: MaintenanceState,
    /// 恢复完成时间（Unix 毫秒）
    pub restored_at_ms: u64,
}

/// 应用数据重置结果（`reset_app_data` 返回值，P3-007-B）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppResetResult {
    /// 重置范围：`config`（清空配置数据）或 `all`（清空全部应用数据）
    pub scope: String,
    /// 重置前自动创建的配置快照（仅 `config`；`all` 会同时删除快照故不创建）
    pub snapshot: Option<ConfigVersionEntry>,
    /// 重置前核心是否在运行并被停止
    pub core_stopped: bool,
    /// 重置后的最新维护状态
    pub state: MaintenanceState,
    /// 提示 / 警告（如系统代理冲突未覆盖）
    pub warnings: Vec<String>,
    /// 完成时间（Unix 毫秒）
    pub completed_at_ms: u64,
}

/// 诊断信息导出结果（纯文本，只读生成、不落盘）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsExport {
    /// 建议下载文件名 `lanbridge-diagnostics-<UTC>.txt`
    pub file_name: String,
    /// 完整诊断文本（已脱敏）
    pub content: String,
    /// 文本字节数
    pub byte_size: u64,
    /// 行数
    pub line_count: usize,
    /// 生成时间（Unix 毫秒）
    pub generated_at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_summary() -> ConfigSummary {
        ConfigSummary {
            profile_count: 2,
            routing_rule_count: 3,
            process_rule_count: 1,
            override_present: true,
            missing_source_count: 1,
        }
    }

    #[test]
    fn config_version_entry_serializes_camel_case_and_round_trips() {
        let entry = ConfigVersionEntry {
            file_name: "config-version-1700000000000.json".to_string(),
            created_at_ms: 1_700_000_000_000,
            size_bytes: 123,
            app_version: "0.1.0".to_string(),
            summary: sample_summary(),
        };
        let value = serde_json::to_value(&entry).unwrap();
        let obj = value.as_object().unwrap();
        for key in ["fileName", "createdAtMs", "sizeBytes", "appVersion", "summary"] {
            assert!(obj.contains_key(key), "缺少字段 {key}");
        }
        for key in [
            "profileCount",
            "routingRuleCount",
            "processRuleCount",
            "overridePresent",
            "missingSourceCount",
        ] {
            assert!(
                value["summary"].as_object().unwrap().contains_key(key),
                "summary 缺少字段 {key}"
            );
        }
        let back: ConfigVersionEntry = serde_json::from_value(value).unwrap();
        assert_eq!(back, entry);
    }

    #[test]
    fn maintenance_state_and_exports_serialize_expected_fields() {
        let state = MaintenanceState {
            app_data_dir: "C:\\Users\\Alice\\AppData\\Roaming\\com.lanbridge.desktop".to_string(),
            config_version_dir: "C:\\Users\\Alice\\AppData\\Roaming\\com.lanbridge.desktop\\backups\\config-versions"
                .to_string(),
            max_config_versions: 10,
            max_config_backup_bytes: 32 * 1024 * 1024,
            current_summary: sample_summary(),
            versions: vec![],
            updated_at_ms: 1,
        };
        let value = serde_json::to_value(&state).unwrap();
        let obj = value.as_object().unwrap();
        for key in [
            "appDataDir",
            "configVersionDir",
            "maxConfigVersions",
            "maxConfigBackupBytes",
            "currentSummary",
            "versions",
            "updatedAtMs",
        ] {
            assert!(obj.contains_key(key), "缺少字段 {key}");
        }

        let export = ConfigBackupExport {
            file_name: "config-version-1700000000000.json".to_string(),
            download_name: "lanbridge-config-backup-20231114-221320.json".to_string(),
            content: "{}".to_string(),
            size_bytes: 2,
            created_at_ms: 1_700_000_000_000,
            summary: sample_summary(),
        };
        let value = serde_json::to_value(&export).unwrap();
        for key in [
            "fileName",
            "downloadName",
            "content",
            "sizeBytes",
            "createdAtMs",
            "summary",
        ] {
            assert!(value.as_object().unwrap().contains_key(key), "缺少字段 {key}");
        }

        let diagnostics = DiagnosticsExport {
            file_name: "lanbridge-diagnostics-20231114-221320.txt".to_string(),
            content: "diag\n".to_string(),
            byte_size: 5,
            line_count: 1,
            generated_at_ms: 1_700_000_000_000,
        };
        let value = serde_json::to_value(&diagnostics).unwrap();
        for key in ["fileName", "content", "byteSize", "lineCount", "generatedAtMs"] {
            assert!(value.as_object().unwrap().contains_key(key), "缺少字段 {key}");
        }
    }

    #[test]
    fn restore_request_and_results_serialize_expected_fields() {
        let request: RestoreConfigRequest = serde_json::from_value(serde_json::json!({
            "sourceKind": "version",
            "fileName": "config-version-1700000000000.json",
            "mode": "replace"
        }))
        .expect("deserialize version request");
        assert_eq!(request.source_kind, "version");
        assert_eq!(
            request.file_name.as_deref(),
            Some("config-version-1700000000000.json")
        );
        assert!(request.content.is_none());
        assert_eq!(request.mode, "replace");

        let file_request: RestoreConfigRequest = serde_json::from_value(serde_json::json!({
            "sourceKind": "file",
            "fileName": "backup.json",
            "content": "{}",
            "mode": "merge"
        }))
        .expect("deserialize file request");
        assert_eq!(file_request.source_kind, "file");
        assert_eq!(file_request.content.as_deref(), Some("{}"));

        let entry = ConfigVersionEntry {
            file_name: "config-version-1700000000000.json".to_string(),
            created_at_ms: 1_700_000_000_000,
            size_bytes: 10,
            app_version: "0.1.0".to_string(),
            summary: sample_summary(),
        };
        let outcome = ConfigRestoreOutcome {
            source_label: "config-version-1700000000000.json".to_string(),
            mode: "replace".to_string(),
            snapshot: entry.clone(),
            summary: sample_summary(),
            warnings: vec!["警告".to_string()],
            runtime_config_changed: true,
            restart_required: false,
            state: MaintenanceState {
                app_data_dir: "C:\\data".to_string(),
                config_version_dir: "C:\\data\\backups\\config-versions".to_string(),
                max_config_versions: 10,
                max_config_backup_bytes: 1024,
                current_summary: sample_summary(),
                versions: vec![entry.clone()],
                updated_at_ms: 5,
            },
            restored_at_ms: 5,
        };
        let value = serde_json::to_value(&outcome).unwrap();
        for key in [
            "sourceLabel",
            "mode",
            "snapshot",
            "summary",
            "warnings",
            "runtimeConfigChanged",
            "restartRequired",
            "state",
            "restoredAtMs",
        ] {
            assert!(value.as_object().unwrap().contains_key(key), "缺少字段 {key}");
        }

        let reset = AppResetResult {
            scope: "all".to_string(),
            snapshot: None,
            core_stopped: true,
            state: outcome.state.clone(),
            warnings: vec![],
            completed_at_ms: 9,
        };
        let value = serde_json::to_value(&reset).unwrap();
        for key in ["scope", "snapshot", "coreStopped", "state", "warnings", "completedAtMs"] {
            assert!(value.as_object().unwrap().contains_key(key), "缺少字段 {key}");
        }
        assert!(value["snapshot"].is_null());
    }
}
