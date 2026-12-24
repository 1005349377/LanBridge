//! 进程分流规则与本机进程列表模型（P3-003）。
//!
//! - 进程规则保存在 SQLite `process_rules` 表，由规则服务物化到 `custom/override.yaml`
//!   的 `rules` 段（位于用户普通规则之前）；
//! - `ProcessRule.rule_type` 仅允许 `PROCESS-NAME`（按进程名）或 `PROCESS-PATH`（按完整路径），
//!   `process_name` / `process_path` 同时保存可展示信息，渲染规则行时按类型取对应字段；
//! - `LocalProcess` 为本机当前枚举到的真实进程（去重后），`path` 在权限不足时为 `None`。

use serde::Serialize;

use crate::models::rule::RuleType;

/// 进程规则（`process_rules` 表的一条记录）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessRule {
    pub id: String,
    /// 仅 `PROCESS-NAME` / `PROCESS-PATH`
    pub rule_type: RuleType,
    /// 进程名（如 `chrome.exe`）；`PROCESS-PATH` 规则中仅作展示，可为空
    pub process_name: String,
    /// 进程完整 Windows 路径；`PROCESS-NAME` 规则中仅作展示，可为空
    pub process_path: String,
    pub policy: String,
    pub enabled: bool,
    pub sort_order: u32,
    pub created_at: u64,
    pub updated_at: u64,
}

impl ProcessRule {
    /// 用于生成规则行的匹配内容：按类型取进程名或完整路径。
    pub fn payload(&self) -> &str {
        match self.rule_type {
            RuleType::ProcessPath => &self.process_path,
            _ => &self.process_name,
        }
    }
}

/// 本机枚举到的进程（按进程名 + 路径去重）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalProcess {
    /// 可执行文件名（如 `node.exe`）
    pub name: String,
    /// 完整路径；无法读取（受保护进程 / 权限不足）时为 None
    pub path: Option<String>,
    /// 首个匹配到的进程 PID
    pub pid: u32,
}

/// `list_local_processes` 返回值。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalProcessList {
    /// 真实运行进程（去重后，按进程名 / 路径排序）
    pub processes: Vec<LocalProcess>,
    pub scanned_at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_process_serializes_camel_case() {
        let list = LocalProcessList {
            processes: vec![
                LocalProcess {
                    name: "node.exe".to_string(),
                    path: Some(r"C:\Program Files\nodejs\node.exe".to_string()),
                    pid: 1234,
                },
                LocalProcess {
                    name: "System".to_string(),
                    path: None,
                    pid: 4,
                },
            ],
            scanned_at_ms: 1_700_000_000_000,
        };
        let value = serde_json::to_value(&list).unwrap();
        assert_eq!(value["scannedAtMs"], 1_700_000_000_000u64);
        assert_eq!(value["processes"][0]["name"], "node.exe");
        assert_eq!(value["processes"][0]["path"], r"C:\Program Files\nodejs\node.exe");
        assert_eq!(value["processes"][0]["pid"], 1234);
        assert!(value["processes"][1]["path"].is_null());
    }

    #[test]
    fn process_rule_serializes_camel_case_and_payload_uses_match_field() {
        let rule = ProcessRule {
            id: "p1".to_string(),
            rule_type: RuleType::ProcessName,
            process_name: "node.exe".to_string(),
            process_path: r"C:\Tools\node.exe".to_string(),
            policy: "DIRECT".to_string(),
            enabled: true,
            sort_order: 2,
            created_at: 1,
            updated_at: 2,
        };
        let value = serde_json::to_value(&rule).unwrap();
        let object = value.as_object().unwrap();
        for key in [
            "id",
            "ruleType",
            "processName",
            "processPath",
            "policy",
            "enabled",
            "sortOrder",
            "createdAt",
            "updatedAt",
        ] {
            assert!(object.contains_key(key), "缺少字段 {key}");
        }
        assert_eq!(value["ruleType"], "PROCESS-NAME");
        assert_eq!(rule.payload(), "node.exe");

        let path_rule = ProcessRule {
            rule_type: RuleType::ProcessPath,
            process_path: r"C:\Tools\node.exe".to_string(),
            ..rule
        };
        assert_eq!(path_rule.payload(), r"C:\Tools\node.exe");
        assert_eq!(serde_json::to_value(&path_rule).unwrap()["ruleType"], "PROCESS-PATH");
    }
}
