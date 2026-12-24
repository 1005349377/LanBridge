//! 进程分流规则字段校验、规范化与规则行渲染（纯函数，P3-003）。
//!
//! 约定：
//! - 仅接受 `PROCESS-NAME`（按进程名）与 `PROCESS-PATH`（按完整 Windows 路径）；
//! - `PROCESS-NAME` 不允许 `/` / `\`（完整路径必须使用 `PROCESS-PATH`）；
//! - `PROCESS-PATH` 必须使用 Windows 反斜杠路径（实测 Mihomo 只匹配反斜杠形式，正斜杠永不命中）；
//! - 另一字段仅作为展示信息保存（例如按进程名匹配时同时记录枚举到的完整路径），可为空；
//! - 所有文本禁止逗号（规则语法分隔符）与换行 / 控制字符；错误消息为可读中文。

use crate::models::process::ProcessRule;
use crate::models::rule::RuleType;
use crate::rules::validate as rule_validate;

/// 进程规则数量上限（含禁用规则）
pub const MAX_PROCESS_RULES: usize = 200;
/// 进程名最大字符数
pub const MAX_PROCESS_NAME_CHARS: usize = 260;
/// 进程完整路径最大字符数（展示信息同样受限）
pub const MAX_PROCESS_PATH_CHARS: usize = 512;

/// 规范化后的进程规则字段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedProcessRule {
    pub rule_type: RuleType,
    pub process_name: String,
    pub process_path: String,
    pub policy: String,
}

impl NormalizedProcessRule {
    /// 用于生成规则行的匹配内容（`PROCESS-NAME` 取进程名，`PROCESS-PATH` 取完整路径）。
    pub fn payload(&self) -> &str {
        match self.rule_type {
            RuleType::ProcessPath => &self.process_path,
            _ => &self.process_name,
        }
    }

    /// 渲染为 Mihomo 规则行（如 `PROCESS-NAME,node.exe,PROXY`）。
    pub fn render(&self) -> String {
        format!(
            "{},{},{}",
            self.rule_type.as_str(),
            self.payload(),
            self.policy
        )
    }
}

fn validate_info_name(name: &str) -> Result<(), String> {
    if name.chars().count() > MAX_PROCESS_NAME_CHARS {
        return Err(format!(
            "进程名不能超过 {MAX_PROCESS_NAME_CHARS} 个字符"
        ));
    }
    if name.chars().any(char::is_control) {
        return Err("进程名不能包含换行或控制字符".to_string());
    }
    Ok(())
}

fn validate_info_path(path: &str) -> Result<(), String> {
    if path.chars().count() > MAX_PROCESS_PATH_CHARS {
        return Err(format!(
            "进程路径不能超过 {MAX_PROCESS_PATH_CHARS} 个字符"
        ));
    }
    if path.chars().any(char::is_control) {
        return Err("进程路径不能包含换行或控制字符".to_string());
    }
    Ok(())
}

/// 校验并规范化一条进程规则字段。
pub fn normalize_process_rule(
    rule_type: RuleType,
    process_name: &str,
    process_path: &str,
    policy: &str,
) -> Result<NormalizedProcessRule, String> {
    let name = process_name.trim();
    let path = process_path.trim();
    let policy = policy.trim();

    match rule_type {
        RuleType::ProcessName => {
            // 复用规则校验：进程名非空、≤260、禁止 / \、逗号、控制字符；策略非空、≤120、无逗号
            let normalized =
                rule_validate::normalize_rule(RuleType::ProcessName, name, policy, false)?;
            validate_info_path(path)?;
            Ok(NormalizedProcessRule {
                rule_type,
                process_name: normalized.payload,
                process_path: path.to_string(),
                policy: normalized.policy,
            })
        }
        RuleType::ProcessPath => {
            // 复用规则校验：路径非空、≤512、必须含 \ 且不含 /、无逗号 / 控制字符；策略校验同上
            let normalized =
                rule_validate::normalize_rule(RuleType::ProcessPath, path, policy, false)?;
            validate_info_name(name)?;
            Ok(NormalizedProcessRule {
                rule_type,
                process_name: name.to_string(),
                process_path: normalized.payload,
                policy: normalized.policy,
            })
        }
        other => Err(format!(
            "仅支持 PROCESS-NAME / PROCESS-PATH 进程规则，实际为 {}",
            other.as_str()
        )),
    }
}

/// 校验并渲染一条持久化的进程规则记录。
pub fn render_process_rule(rule: &ProcessRule) -> Result<String, String> {
    let normalized = normalize_process_rule(
        rule.rule_type,
        &rule.process_name,
        &rule.process_path,
        &rule.policy,
    )?;
    Ok(normalized.render())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_name_and_path_rules_with_readable_syntax() {
        let name_rule = normalize_process_rule(
            RuleType::ProcessName,
            "  node.exe ",
            r" C:\Program Files\nodejs\node.exe ",
            " My Group ",
        )
        .expect("valid name rule");
        assert_eq!(name_rule.rule_type, RuleType::ProcessName);
        assert_eq!(name_rule.process_name, "node.exe");
        assert_eq!(name_rule.process_path, r"C:\Program Files\nodejs\node.exe");
        assert_eq!(name_rule.policy, "My Group");
        assert_eq!(name_rule.payload(), "node.exe");
        assert_eq!(name_rule.render(), "PROCESS-NAME,node.exe,My Group");

        let path_rule = normalize_process_rule(
            RuleType::ProcessPath,
            "chrome.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            "REJECT",
        )
        .expect("valid path rule");
        assert_eq!(path_rule.process_name, "chrome.exe");
        assert_eq!(path_rule.payload(), r"C:\Program Files\Google\Chrome\Application\chrome.exe");
        assert_eq!(
            path_rule.render(),
            r"PROCESS-PATH,C:\Program Files\Google\Chrome\Application\chrome.exe,REJECT"
        );

        // 展示信息可空
        let name_only = normalize_process_rule(RuleType::ProcessName, "curl.exe", "", "DIRECT")
            .expect("name only");
        assert_eq!(name_only.process_path, "");
        let path_only =
            normalize_process_rule(RuleType::ProcessPath, "", r"C:\Windows\System32\curl.exe", "DIRECT")
                .expect("path only");
        assert_eq!(path_only.process_name, "");
        assert_eq!(path_only.render(), r"PROCESS-PATH,C:\Windows\System32\curl.exe,DIRECT");
    }

    #[test]
    fn rejects_invalid_types_fields_and_policy() {
        assert!(normalize_process_rule(RuleType::Domain, "node.exe", "", "DIRECT")
            .unwrap_err()
            .contains("仅支持 PROCESS-NAME / PROCESS-PATH"));
        assert!(normalize_process_rule(RuleType::Match, "", "", "DIRECT")
            .unwrap_err()
            .contains("仅支持 PROCESS-NAME / PROCESS-PATH"));

        assert!(normalize_process_rule(RuleType::ProcessName, "", "", "DIRECT")
            .unwrap_err()
            .contains("必须填写匹配内容"));
        assert!(normalize_process_rule(RuleType::ProcessName, r"C:\node.exe", "", "DIRECT")
            .unwrap_err()
            .contains("PROCESS-PATH"));
        assert!(normalize_process_rule(RuleType::ProcessName, "bad,name.exe", "", "DIRECT")
            .unwrap_err()
            .contains("逗号"));
        assert!(normalize_process_rule(RuleType::ProcessName, "node.exe", &format!("C:\\{}", "a".repeat(600)), "DIRECT")
            .unwrap_err()
            .contains("路径"));
        assert!(normalize_process_rule(RuleType::ProcessName, &"a".repeat(261), "", "DIRECT")
            .unwrap_err()
            .contains("260"));

        assert!(normalize_process_rule(RuleType::ProcessPath, "", "", "DIRECT")
            .unwrap_err()
            .contains("必须填写匹配内容"));
        assert!(normalize_process_rule(RuleType::ProcessPath, "", "node.exe", "DIRECT")
            .unwrap_err()
            .contains("完整路径"));
        assert!(normalize_process_rule(
            RuleType::ProcessPath,
            "",
            "C:/Windows/System32/curl.exe",
            "DIRECT"
        )
        .unwrap_err()
        .contains("反斜杠"));
        assert!(normalize_process_rule(
            RuleType::ProcessPath,
            "",
            r"C:\Windows\System32\bad,name.exe",
            "DIRECT"
        )
        .unwrap_err()
        .contains("逗号"));
        assert!(normalize_process_rule(RuleType::ProcessPath, &format!("x{}", "a".repeat(260)), r"C:\a.exe", "DIRECT")
            .unwrap_err()
            .contains("260"));

        assert!(normalize_process_rule(RuleType::ProcessName, "node.exe", "", " ")
            .unwrap_err()
            .contains("策略不能为空"));
        assert!(normalize_process_rule(RuleType::ProcessName, "node.exe", "", "A,B")
            .unwrap_err()
            .contains("逗号"));
        assert!(normalize_process_rule(RuleType::ProcessName, "node.exe", "", &"p".repeat(121))
            .unwrap_err()
            .contains("120"));
    }

    #[test]
    fn renders_persisted_process_rule_records() {
        let rule = ProcessRule {
            id: "p1".to_string(),
            rule_type: RuleType::ProcessPath,
            process_name: "node.exe".to_string(),
            process_path: r"C:\Program Files\nodejs\node.exe".to_string(),
            policy: "DIRECT".to_string(),
            enabled: true,
            sort_order: 0,
            created_at: 1,
            updated_at: 1,
        };
        assert_eq!(
            render_process_rule(&rule).unwrap(),
            r"PROCESS-PATH,C:\Program Files\nodejs\node.exe,DIRECT"
        );
        let bad = ProcessRule {
            process_path: "C:/bad/path.exe".to_string(),
            ..rule
        };
        assert!(render_process_rule(&bad).unwrap_err().contains("反斜杠"));
    }
}
