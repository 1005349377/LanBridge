//! 进程分流规则服务（P3-003）。
//!
//! 关键约束：
//! - 进程规则保存在 SQLite `process_rules`，与普通规则共同由 `rules::service::commit_rule_tables`
//!   物化到 `custom/override.yaml`（进程规则在前，普通规则 / 订阅规则 / MATCH 在后）；
//! - 每次写操作沿用统一提交流程：字段校验 → 合成候选 → 真实 `mihomo -t` → 单事务替换两表 →
//!   写覆写 → 备份替换运行配置；失败回滚，错误统一映射为「进程错误」；
//! - 本机进程枚举失败不伪造列表；受保护进程路径不可读时 `path = None`。

use uuid::Uuid;

use crate::core::error::{AppError, AppResult};
use crate::core::time::now_ms;
use crate::database::Database;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::process::{LocalProcessList, ProcessRule};
use crate::models::rule::{RuleChangeResult, RuleType};
use crate::profiles::ProfilePaths;
use crate::rules::service as rules_service;

use super::enumerate;
use super::validate::{self as process_validate, NormalizedProcessRule};

fn process_err(message: impl Into<String>) -> AppError {
    AppError::Process(message.into())
}

/// 共享提交流程中的规则错误统一呈现为「进程错误」。
fn map_rule_err(err: AppError) -> AppError {
    match err {
        AppError::Rule(message) => AppError::Process(message),
        other => other,
    }
}

fn parse_process_type(rule_type: &str) -> AppResult<RuleType> {
    let kind = RuleType::parse(rule_type).ok_or_else(|| {
        process_err(format!(
            "不支持的进程规则类型：{}（仅支持 PROCESS-NAME / PROCESS-PATH）",
            rule_type.trim()
        ))
    })?;
    if !matches!(kind, RuleType::ProcessName | RuleType::ProcessPath) {
        return Err(process_err(format!(
            "不支持的进程规则类型：{}（仅支持 PROCESS-NAME / PROCESS-PATH）",
            kind.as_str()
        )));
    }
    Ok(kind)
}

fn normalized_from_input(
    rule_type: &str,
    process_name: &str,
    process_path: &str,
    policy: &str,
) -> AppResult<NormalizedProcessRule> {
    let kind = parse_process_type(rule_type)?;
    process_validate::normalize_process_rule(kind, process_name, process_path, policy)
        .map_err(process_err)
}

fn is_duplicate(
    rules: &[ProcessRule],
    normalized: &NormalizedProcessRule,
    exclude_id: Option<&str>,
) -> bool {
    rules.iter().any(|rule| {
        Some(rule.id.as_str()) != exclude_id
            && rule.rule_type == normalized.rule_type
            && rule.payload() == normalized.payload()
            && rule.policy == normalized.policy
    })
}

/// 枚举本机当前运行进程（真实系统进程，去重排序）。
pub fn list_local_processes() -> AppResult<LocalProcessList> {
    let processes = enumerate::enumerate_local_processes().map_err(process_err)?;
    Ok(LocalProcessList {
        processes,
        scanned_at_ms: now_ms(),
    })
}

/// 新增进程规则（追加到进程规则末尾；随普通规则一起先经真实 `mihomo -t` 校验）。
pub fn create_process_rule(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    rule_type: &str,
    process_name: &str,
    process_path: &str,
    policy: &str,
    enabled: bool,
) -> AppResult<RuleChangeResult> {
    let normalized = normalized_from_input(rule_type, process_name, process_path, policy)?;
    let result = rules_service::commit_rule_tables(paths, db, manager, |tables| {
        if is_duplicate(&tables.process, &normalized, None) {
            return Err(process_err(format!(
                "已存在相同进程规则：{}",
                normalized.render()
            )));
        }
        if tables.process.len() >= process_validate::MAX_PROCESS_RULES {
            return Err(process_err(format!(
                "进程规则数量不能超过 {} 条",
                process_validate::MAX_PROCESS_RULES
            )));
        }
        let now = now_ms();
        tables.process.push(ProcessRule {
            id: Uuid::new_v4().to_string(),
            rule_type: normalized.rule_type,
            process_name: normalized.process_name.clone(),
            process_path: normalized.process_path.clone(),
            policy: normalized.policy.clone(),
            enabled,
            sort_order: 0,
            created_at: now,
            updated_at: now,
        });
        Ok(())
    });
    result.map_err(map_rule_err)
}

/// 编辑进程规则（可修改匹配方式、进程信息、策略与启用状态）。
pub fn update_process_rule(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
    rule_type: &str,
    process_name: &str,
    process_path: &str,
    policy: &str,
    enabled: bool,
) -> AppResult<RuleChangeResult> {
    let normalized = normalized_from_input(rule_type, process_name, process_path, policy)?;
    let result = rules_service::commit_rule_tables(paths, db, manager, |tables| {
        let index = tables
            .process
            .iter()
            .position(|rule| rule.id == id)
            .ok_or_else(|| process_err("未找到要编辑的进程规则，请刷新后重试"))?;
        if is_duplicate(&tables.process, &normalized, Some(id)) {
            return Err(process_err(format!(
                "已存在相同进程规则：{}",
                normalized.render()
            )));
        }
        let rule = &mut tables.process[index];
        rule.rule_type = normalized.rule_type;
        rule.process_name = normalized.process_name.clone();
        rule.process_path = normalized.process_path.clone();
        rule.policy = normalized.policy.clone();
        rule.enabled = enabled;
        rule.updated_at = now_ms();
        Ok(())
    });
    result.map_err(map_rule_err)
}

/// 删除进程规则。
pub fn delete_process_rule(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
) -> AppResult<RuleChangeResult> {
    let result = rules_service::commit_rule_tables(paths, db, manager, |tables| {
        let before = tables.process.len();
        tables.process.retain(|rule| rule.id != id);
        if tables.process.len() == before {
            return Err(process_err("未找到要删除的进程规则，请刷新后重试"));
        }
        Ok(())
    });
    result.map_err(map_rule_err)
}

/// 启用 / 停用进程规则。
pub fn set_process_rule_enabled(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    id: &str,
    enabled: bool,
) -> AppResult<RuleChangeResult> {
    let result = rules_service::commit_rule_tables(paths, db, manager, |tables| {
        let rule = tables
            .process
            .iter_mut()
            .find(|rule| rule.id == id)
            .ok_or_else(|| process_err("未找到该进程规则，请刷新后重试"))?;
        rule.enabled = enabled;
        rule.updated_at = now_ms();
        Ok(())
    });
    result.map_err(map_rule_err)
}

/// 调整进程规则顺序（必须提交当前全部进程规则 id）。
pub fn reorder_process_rules(
    paths: &ProfilePaths,
    db: &Database,
    manager: &MihomoProcessManager,
    ids: &[String],
) -> AppResult<RuleChangeResult> {
    let result = rules_service::commit_rule_tables(paths, db, manager, |tables| {
        use std::collections::HashSet;
        let unique: HashSet<&str> = ids.iter().map(String::as_str).collect();
        if ids.len() != tables.process.len()
            || unique.len() != ids.len()
            || !tables
                .process
                .iter()
                .all(|rule| unique.contains(rule.id.as_str()))
        {
            return Err(process_err("排序列表与当前进程规则不一致，请刷新后重试"));
        }
        let mut ordered = Vec::with_capacity(tables.process.len());
        for id in ids {
            if let Some(rule) = tables.process.iter().find(|rule| &rule.id == id) {
                ordered.push(rule.clone());
            }
        }
        tables.process = ordered;
        Ok(())
    });
    result.map_err(map_rule_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    use serde_yaml_ng::Value;

    use crate::database::unique_temp_dir;
    use crate::profiles::service as profile_svc;
    use crate::rules::service as rule_svc;

    const SOURCE: &str = r#"
proxies:
  - name: "Node A"
    type: http
    server: 127.0.0.1
    port: 9
proxy-groups:
  - name: "My Group"
    type: select
    proxies:
      - "Node A"
      - DIRECT
rules:
  - DOMAIN-SUFFIX,sub.example,DIRECT
  - MATCH,DIRECT
"#;

    struct TestEnv {
        dir: PathBuf,
        db: Database,
        paths: ProfilePaths,
        manager: MihomoProcessManager,
    }

    impl TestEnv {
        fn new(tag: &str) -> Self {
            let dir = unique_temp_dir(&format!("process-svc-{tag}"));
            let db = Database::open(&dir).expect("open temp db");
            let paths = ProfilePaths::new(&dir);
            Self {
                dir,
                db,
                paths,
                manager: MihomoProcessManager::new(),
            }
        }

        fn with_enabled_profile(tag: &str) -> Self {
            let env = Self::new(tag);
            let summary = profile_svc::import_local_profile(&env.paths, &env.db, "测试配置", SOURCE)
                .expect("import local profile");
            profile_svc::enable_profile(&env.paths, &env.db, &summary.id, false)
                .expect("enable profile");
            env
        }

        fn runtime_config(&self) -> String {
            fs::read_to_string(self.paths.runtime_config_path()).unwrap_or_default()
        }

        fn override_text(&self) -> Option<String> {
            fs::read_to_string(self.paths.override_path()).ok()
        }

        fn state(&self) -> crate::models::rule::RulesState {
            rule_svc::get_rules_state(&self.paths, &self.db, &self.manager).expect("state")
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn config_rules(config: &str) -> Vec<String> {
        let value: Value = serde_yaml_ng::from_str(config).expect("config yaml");
        value
            .as_mapping()
            .and_then(|map| map.get("rules"))
            .and_then(Value::as_sequence)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn lists_real_local_processes() {
        let list = list_local_processes().expect("list processes");
        assert!(!list.processes.is_empty());
        assert!(list.scanned_at_ms > 0);
    }

    #[test]
    fn process_rule_crud_materializes_before_user_and_subscription_rules() {
        let env = TestEnv::with_enabled_profile("crud");
        rule_svc::create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN",
            "user.example",
            "My Group",
            true,
            false,
        )
        .expect("create routing rule");

        let created = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "process-name",
            " node.exe ",
            r" C:\Program Files\nodejs\node.exe ",
            "My Group",
            true,
        )
        .expect("create process name rule");
        assert!(created.runtime_config_changed);
        assert_eq!(created.state.process_rules.len(), 1);
        assert_eq!(created.state.process_rules[0].rule_type, RuleType::ProcessName);
        assert_eq!(created.state.process_rules[0].process_name, "node.exe");
        assert_eq!(
            created.state.process_rules[0].process_path,
            r"C:\Program Files\nodejs\node.exe"
        );
        assert_eq!(created.state.process_rule_limit, 200);
        assert_eq!(created.state.process_find_mode, "strict");
        assert_eq!(
            config_rules(&env.runtime_config()),
            vec![
                "PROCESS-NAME,node.exe,My Group",
                "DOMAIN,user.example,My Group",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,DIRECT",
            ]
        );
        let override_text = env.override_text().expect("override exists");
        assert!(override_text.contains("PROCESS-NAME,node.exe,My Group"));
        assert!(!override_text.contains("sub.example"));
        assert!(!override_text.contains("MATCH"));

        let second = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-PATH",
            "curl.exe",
            r"C:\Windows\System32\curl.exe",
            "REJECT",
            true,
        )
        .expect("create process path rule");
        assert_eq!(second.state.process_rules.len(), 2);
        assert_eq!(
            config_rules(&env.runtime_config()),
            vec![
                "PROCESS-NAME,node.exe,My Group",
                r"PROCESS-PATH,C:\Windows\System32\curl.exe,REJECT",
                "DOMAIN,user.example,My Group",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,DIRECT",
            ]
        );

        // 重复进程规则（同类型 + 同进程 + 同策略）被拒绝
        let duplicate = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-NAME",
            "node.exe",
            "",
            "My Group",
            true,
        );
        assert!(duplicate.unwrap_err().to_string().contains("已存在相同进程规则"));

        // 编辑：改策略 / 匹配方式 / 进程
        let first_id = second.state.process_rules[0].id.clone();
        let second_id = second.state.process_rules[1].id.clone();
        let edited = update_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            &first_id,
            "PROCESS-PATH",
            "node.exe",
            r"C:\Program Files\nodejs\node.exe",
            "DIRECT",
            true,
        )
        .expect("edit process rule");
        assert_eq!(edited.state.process_rules[0].rule_type, RuleType::ProcessPath);
        assert_eq!(edited.state.process_rules[0].policy, "DIRECT");
        assert!(config_rules(&env.runtime_config())[0]
            .starts_with(r"PROCESS-PATH,C:\Program Files\nodejs\node.exe,DIRECT"));

        // 停用第一条 → 运行配置只剩第二条进程规则
        let disabled = set_process_rule_enabled(
            &env.paths,
            &env.db,
            &env.manager,
            &first_id,
            false,
        )
        .expect("disable process rule");
        assert!(!disabled.state.process_rules[0].enabled);
        assert_eq!(
            config_rules(&env.runtime_config()),
            vec![
                r"PROCESS-PATH,C:\Windows\System32\curl.exe,REJECT",
                "DOMAIN,user.example,My Group",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,DIRECT",
            ]
        );

        // 启用并重排：第二条移到第一条之前
        set_process_rule_enabled(&env.paths, &env.db, &env.manager, &first_id, true)
            .expect("enable process rule");
        let reordered = reorder_process_rules(
            &env.paths,
            &env.db,
            &env.manager,
            &[second_id.clone(), first_id.clone()],
        )
        .expect("reorder process rules");
        assert_eq!(reordered.state.process_rules[0].id, second_id);
        assert_eq!(reordered.state.process_rules[1].id, first_id);
        assert_eq!(
            reordered.state.process_rules[0].sort_order,
            0,
            "重排后应重写 sort_order"
        );
        assert_eq!(
            config_rules(&env.runtime_config())[0],
            r"PROCESS-PATH,C:\Windows\System32\curl.exe,REJECT"
        );
        assert!(config_rules(&env.runtime_config())[1]
            .starts_with("PROCESS-PATH,C:\\Program Files\\nodejs\\node.exe,DIRECT"));

        // 非法排序列表被拒绝
        assert!(reorder_process_rules(
            &env.paths,
            &env.db,
            &env.manager,
            &[first_id.clone()],
        )
        .is_err());
        assert!(reorder_process_rules(
            &env.paths,
            &env.db,
            &env.manager,
            &[first_id.clone(), first_id.clone()],
        )
        .is_err());

        // 删除第二条；不存在的 id 被拒绝
        let after_delete =
            delete_process_rule(&env.paths, &env.db, &env.manager, &second_id)
                .expect("delete process rule");
        assert_eq!(after_delete.state.process_rules.len(), 1);
        assert_eq!(after_delete.state.process_rules[0].id, first_id);
        assert!(delete_process_rule(&env.paths, &env.db, &env.manager, &second_id).is_err());
    }

    #[test]
    fn invalid_process_input_and_real_mihomo_failure_keep_old_state() {
        let env = TestEnv::with_enabled_profile("rollback");
        let baseline_config = env.runtime_config();
        assert!(env.override_text().is_none());

        // 字段校验失败：正斜杠路径 / 空进程名 / 非进程类型
        let bad_path = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-PATH",
            "",
            "C:/Windows/System32/curl.exe",
            "DIRECT",
            true,
        );
        assert!(bad_path.unwrap_err().to_string().contains("反斜杠"));
        let empty_name = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-NAME",
            "  ",
            "",
            "DIRECT",
            true,
        );
        assert!(empty_name.unwrap_err().to_string().contains("必须填写匹配内容"));
        let wrong_type = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN",
            "node.exe",
            "",
            "DIRECT",
            true,
        );
        assert!(wrong_type.unwrap_err().to_string().contains("仅支持 PROCESS-NAME"));
        assert_eq!(env.runtime_config(), baseline_config);
        assert!(env.override_text().is_none());
        assert!(env.state().process_rules.is_empty());

        // 路由规则命令不允许直接创建进程类型
        let wrong_command = rule_svc::create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-NAME",
            "node.exe",
            "DIRECT",
            true,
            false,
        );
        assert!(wrong_command.unwrap_err().to_string().contains("进程分流"));

        // 策略不存在：由真实 mihomo -t 拒绝，且数据库 / 覆写 / 运行配置均不变
        let missing_policy = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-NAME",
            "node.exe",
            "",
            "GhostPolicy",
            true,
        );
        assert!(missing_policy.is_err());
        assert!(env.state().process_rules.is_empty());
        assert_eq!(env.runtime_config(), baseline_config);
        assert!(env.override_text().is_none());

        // 成功创建后再制造真实校验失败（编辑为不存在策略），旧规则与旧配置保留
        let ok = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-NAME",
            "node.exe",
            "",
            "DIRECT",
            true,
        )
        .expect("valid process rule");
        let rule_id = ok.state.process_rules[0].id.clone();
        let config_with_rule = env.runtime_config();
        let override_with_rule = env.override_text().expect("override exists");
        let bad_update = update_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            &rule_id,
            "PROCESS-NAME",
            "node.exe",
            "",
            "GhostPolicy",
            true,
        );
        assert!(bad_update.is_err());
        assert_eq!(env.state().process_rules[0].policy, "DIRECT");
        assert_eq!(env.runtime_config(), config_with_rule);
        assert_eq!(env.override_text(), Some(override_with_rule));
    }

    #[test]
    fn process_rules_coexist_with_routing_rules_and_dns_override() {
        let env = TestEnv::new("coexist");
        crate::profiles::write_text_atomic(
            &env.paths.override_path(),
            "dns:\n  enable: true\n  nameserver:\n    - 127.0.0.1:15353\n",
        )
        .expect("seed dns override");

        create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-NAME",
            "node.exe",
            r"C:\Tools\node.exe",
            "DIRECT",
            true,
        )
        .expect("create process rule with dns override");
        let text = env.override_text().expect("override");
        assert!(text.contains("dns:"), "DNS 覆写应保留：{text}");
        assert!(text.contains("127.0.0.1:15353"));
        assert!(text.contains("PROCESS-NAME,node.exe,DIRECT"));

        rule_svc::create_routing_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "DOMAIN",
            "rule.example",
            "DIRECT",
            true,
            false,
        )
        .expect("create routing rule");
        let text = env.override_text().expect("override after routing rule");
        assert!(text.contains("dns:"));
        assert!(text.contains("PROCESS-NAME,node.exe,DIRECT"));
        assert!(text.contains("DOMAIN,rule.example,DIRECT"));
        assert_eq!(
            config_rules(&env.runtime_config()),
            vec!["PROCESS-NAME,node.exe,DIRECT", "DOMAIN,rule.example,DIRECT"]
        );

        // 删除进程规则：DNS 覆写与普通规则保留
        let state = env.state();
        let process_id = state.process_rules[0].id.clone();
        delete_process_rule(&env.paths, &env.db, &env.manager, &process_id)
            .expect("delete process rule");
        let text = env.override_text().expect("override after delete");
        assert!(text.contains("dns:"));
        assert!(text.contains("DOMAIN,rule.example,DIRECT"));
        assert!(!text.contains("PROCESS-NAME"));
    }

    #[test]
    fn reports_find_process_mode_from_merged_config() {
        let env = TestEnv::new("find-mode");
        assert_eq!(env.state().process_find_mode, "strict");

        crate::profiles::write_text_atomic(
            &env.paths.override_path(),
            "find-process-mode: off\n",
        )
        .expect("seed find-process-mode off");
        assert_eq!(env.state().process_find_mode, "off");

        // off 模式下仍可保存进程规则（真实 -t 接受），重启后提醒由状态字段承载
        let created = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-NAME",
            "node.exe",
            "",
            "DIRECT",
            true,
        )
        .expect("create under off mode");
        assert_eq!(created.state.process_find_mode, "off");
        assert!(env.override_text().unwrap().contains("find-process-mode: off"));
    }

    #[test]
    fn import_export_round_trip_includes_process_rules() {
        let env = TestEnv::with_enabled_profile("import-export");
        let content = "# 混合规则\n- PROCESS-NAME,node.exe,My Group\n- DOMAIN-SUFFIX,user.example,DIRECT\n- PROCESS-PATH,C:\\Windows\\System32\\curl.exe,REJECT\n- PROCESS-NAME,node.exe,My Group\n- PROCESS-PATH,C:/bad/slash.exe,DIRECT\n";
        let bad = import_process_or_fail(&env, content);
        assert!(bad.unwrap_err().to_string().contains("第 6 行"));

        let valid = "# 混合规则\n- PROCESS-NAME,node.exe,My Group\n- DOMAIN-SUFFIX,user.example,DIRECT\n- PROCESS-PATH,C:\\Windows\\System32\\curl.exe,REJECT\n- PROCESS-NAME,node.exe,My Group\n- MATCH,REJECT\n";
        let imported = rule_svc::import_routing_rules(&env.paths, &env.db, &env.manager, valid)
            .expect("import mixed rules");
        assert_eq!(imported.imported, 4);
        assert_eq!(imported.skipped, 1);
        assert_eq!(imported.state.process_rules.len(), 2);
        assert_eq!(imported.state.rules.len(), 2, "DOMAIN + MATCH");
        assert_eq!(
            config_rules(&env.runtime_config()),
            vec![
                "PROCESS-NAME,node.exe,My Group",
                r"PROCESS-PATH,C:\Windows\System32\curl.exe,REJECT",
                "DOMAIN-SUFFIX,user.example,DIRECT",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,REJECT",
            ]
        );

        let exported = rule_svc::export_routing_rules(&env.db).expect("export");
        assert_eq!(exported.rule_count, 4);
        assert!(exported.content.contains("- PROCESS-NAME,node.exe,My Group\n"));
        assert!(exported.content.contains("- PROCESS-PATH,C:\\Windows\\System32\\curl.exe,REJECT\n"));
        assert!(exported.content.find("PROCESS-NAME").unwrap() < exported.content.find("DOMAIN-SUFFIX").unwrap());
        assert!(exported.content.find("DOMAIN-SUFFIX").unwrap() < exported.content.find("MATCH,REJECT").unwrap());

        let reimport = rule_svc::import_routing_rules(&env.paths, &env.db, &env.manager, &exported.content)
            .expect("reimport");
        assert_eq!(reimport.imported, 0);
        assert_eq!(reimport.skipped, 4);
        assert_eq!(reimport.state.process_rules.len(), 2);
    }

    fn import_process_or_fail(
        env: &TestEnv,
        content: &str,
    ) -> AppResult<crate::models::rule::RuleImportResult> {
        rule_svc::import_routing_rules(&env.paths, &env.db, &env.manager, content)
    }

    #[test]
    fn process_rules_apply_without_profile_and_persist_across_reopen() {
        let env = TestEnv::new("persist");
        let created = create_process_rule(
            &env.paths,
            &env.db,
            &env.manager,
            "PROCESS-NAME",
            "node.exe",
            "",
            "DIRECT",
            true,
        )
        .expect("create without profile");
        assert!(created.state.active_profile_name.is_none());
        assert_eq!(config_rules(&env.runtime_config()), vec!["PROCESS-NAME,node.exe,DIRECT"]);

        // 重新打开数据库后规则仍在
        let reopened = Database::open(&env.dir).expect("reopen db");
        let persisted = reopened.list_process_rules().expect("list persisted");
        assert_eq!(persisted.len(), 1);
        assert_eq!(persisted[0].process_name, "node.exe");
        assert_eq!(persisted[0].created_at, created.state.process_rules[0].created_at);

        // 启用配置后进程规则仍位于订阅规则之前
        let summary = profile_svc::import_local_profile(&env.paths, &env.db, "配置", SOURCE)
            .expect("import profile");
        profile_svc::enable_profile(&env.paths, &env.db, &summary.id, false).expect("enable");
        assert_eq!(
            config_rules(&env.runtime_config()),
            vec![
                "PROCESS-NAME,node.exe,DIRECT",
                "DOMAIN-SUFFIX,sub.example,DIRECT",
                "MATCH,DIRECT",
            ]
        );

        // 删除最后一条进程规则：覆写文件移除
        let state = env.state();
        let id = state.process_rules[0].id.clone();
        delete_process_rule(&env.paths, &env.db, &env.manager, &id).expect("delete");
        assert!(env.override_text().is_none());
    }
}
