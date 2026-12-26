//! 链式代理物化（P4-001）：把启用的链路写入三层合并后的候选运行配置。
//!
//! 方案（已由真实 Mihomo v1.19.35 实验验证）：
//! - 对每条启用链路，复制其上游 / 出口节点定义生成派生节点：
//!   - 第 1 跳派生节点移除 `dialer-proxy`（直接连接）；
//!   - 第 i 跳（i ≥ 2）派生节点 `dialer-proxy: <第 i-1 跳派生名>`；
//!   - 出口派生节点 `dialer-proxy: <最后一个上游派生名>`；
//! - 追加 `select` 链代理组 `链式代理 · <链路名>`，成员仅出口派生节点；
//! - 引用缺失（订阅更新 / 切换配置后节点不存在）或派生名冲突的链路在本阶段**跳过**，
//!   不阻断运行配置生成，并通过 [`ChainStatus`] 返回原因供界面提示；
//! - 不修改 `custom/override.yaml`，不修改原节点定义；订阅更新后自动按新节点重新派生。

use std::collections::{HashMap, HashSet};
use std::iter::once;

use serde_yaml_ng::{Mapping, Value};

use crate::models::chain::ChainConfig;
use crate::profiles::compose::CONFIG_HEADER;

use super::validate::derived_names;

/// 单条链路在本次物化中的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainStatus {
    pub id: String,
    /// 该链路对应的链代理组名（即使未生效也返回，供界面展示）
    pub group_name: String,
    /// 是否真实写入运行配置
    pub effective: bool,
    /// 启用但被跳过时的原因；停用或生效时为 `None`
    pub warning: Option<String>,
    /// 当前缺失的引用节点
    pub missing_refs: Vec<String>,
}

/// 物化结果：新的候选运行配置文本 + 每条链路的状态（与输入 `chains` 顺序一致）。
#[derive(Debug, Clone)]
pub struct ChainPlan {
    pub yaml: String,
    pub statuses: Vec<ChainStatus>,
}

fn find_existing_key(map: &Mapping, target: &str) -> Option<Value> {
    map.keys()
        .find(|key| {
            key.as_str()
                .map(|name| name.eq_ignore_ascii_case(target))
                .unwrap_or(false)
        })
        .cloned()
}

fn remove_key_ci(map: &mut Mapping, target: &str) {
    let keys: Vec<Value> = map
        .keys()
        .filter(|key| {
            key.as_str()
                .map(|name| name.eq_ignore_ascii_case(target))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    for key in keys {
        map.remove(&key);
    }
}

fn mapping_name(item: &Value) -> Option<&str> {
    item.as_mapping()
        .and_then(|map| map.get("name"))
        .and_then(Value::as_str)
}

/// 按当前候选运行配置与链路列表生成含派生节点 / 链代理组的运行配置。
///
/// `base_candidate` 必须是三层合并（订阅 + 用户覆写 + 托管参数）的结果，不含链式代理派生内容。
pub fn plan_chains(base_candidate: &str, chains: &[ChainConfig]) -> Result<ChainPlan, String> {
    if chains.is_empty() {
        return Ok(ChainPlan {
            yaml: base_candidate.to_string(),
            statuses: Vec::new(),
        });
    }

    let value: Value = serde_yaml_ng::from_str(base_candidate)
        .map_err(|err| format!("解析运行配置失败：{err}"))?;
    let mut doc = match value {
        Value::Mapping(map) => map,
        _ => return Err("运行配置顶层不是映射".to_string()),
    };

    let proxies_value = find_existing_key(&doc, "proxies").and_then(|key| doc.get(&key).cloned());
    let mut proxies: Vec<Value> = match proxies_value {
        Some(Value::Sequence(items)) => items,
        Some(Value::Null) | None => Vec::new(),
        Some(_) => return Err("运行配置中的 proxies 不是列表，无法物化链式代理".to_string()),
    };
    let groups_value =
        find_existing_key(&doc, "proxy-groups").and_then(|key| doc.get(&key).cloned());
    let mut groups: Vec<Value> = match groups_value {
        Some(Value::Sequence(items)) => items,
        Some(Value::Null) | None => Vec::new(),
        Some(_) => return Err("运行配置中的 proxy-groups 不是列表，无法物化链式代理".to_string()),
    };

    // 原始节点定义表（仅来自基础候选配置，不含派生节点）
    let mut proxy_defs: HashMap<String, Mapping> = HashMap::new();
    let mut reserved: HashSet<String> = HashSet::new();
    for item in &proxies {
        if let Some(map) = item.as_mapping() {
            if let Some(name) = map.get("name").and_then(Value::as_str) {
                if !name.trim().is_empty() {
                    proxy_defs.insert(name.to_string(), map.clone());
                    reserved.insert(name.to_string());
                }
            }
        }
    }
    for item in &groups {
        if let Some(name) = mapping_name(item) {
            if !name.trim().is_empty() {
                reserved.insert(name.to_string());
            }
        }
    }

    let mut added_proxies: Vec<Value> = Vec::new();
    let mut added_groups: Vec<Value> = Vec::new();
    let mut statuses: Vec<ChainStatus> = Vec::with_capacity(chains.len());

    for chain in chains {
        let derived = derived_names(&chain.name, chain.definition.hops.len());
        let mut missing_refs: Vec<String> = Vec::new();
        for node in chain
            .definition
            .hops
            .iter()
            .chain(once(&chain.definition.exit_node))
        {
            if !proxy_defs.contains_key(node) && !missing_refs.contains(node) {
                missing_refs.push(node.clone());
            }
        }

        if !chain.enabled {
            statuses.push(ChainStatus {
                id: chain.id.clone(),
                group_name: derived.group,
                effective: false,
                warning: None,
                missing_refs,
            });
            continue;
        }

        if !missing_refs.is_empty() {
            statuses.push(ChainStatus {
                id: chain.id.clone(),
                group_name: derived.group,
                effective: false,
                warning: Some(format!("引用的节点不存在：{}", missing_refs.join("、"))),
                missing_refs,
            });
            continue;
        }

        let conflict = once(&derived.group)
            .chain(derived.hops.iter())
            .chain(once(&derived.exit))
            .find(|name| reserved.contains(*name))
            .cloned();
        if let Some(name) = conflict {
            statuses.push(ChainStatus {
                id: chain.id.clone(),
                group_name: derived.group,
                effective: false,
                warning: Some(format!(
                    "派生名称「{name}」与现有代理 / 代理组或其它链路冲突，未写入运行配置"
                )),
                missing_refs: Vec::new(),
            });
            continue;
        }

        // 上游派生节点：第 1 跳移除 dialer-proxy；后续跳指向前一跳派生名
        let mut previous: Option<String> = None;
        for (index, hop) in chain.definition.hops.iter().enumerate() {
            let Some(source) = proxy_defs.get(hop) else {
                continue;
            };
            let derived_name = derived.hops[index].clone();
            let mut map = source.clone();
            map.insert(Value::from("name"), Value::from(derived_name.clone()));
            remove_key_ci(&mut map, "dialer-proxy");
            if let Some(previous_name) = &previous {
                map.insert(
                    Value::from("dialer-proxy"),
                    Value::from(previous_name.clone()),
                );
            }
            added_proxies.push(Value::Mapping(map));
            reserved.insert(derived_name.clone());
            previous = Some(derived_name);
        }
        // 出口派生节点：经最后一个上游派生节点拨号
        if let (Some(previous_name), Some(exit_source)) = (
            previous,
            proxy_defs.get(&chain.definition.exit_node),
        ) {
            let mut exit_map = exit_source.clone();
            exit_map.insert(Value::from("name"), Value::from(derived.exit.clone()));
            remove_key_ci(&mut exit_map, "dialer-proxy");
            exit_map.insert(
                Value::from("dialer-proxy"),
                Value::from(previous_name.clone()),
            );
            added_proxies.push(Value::Mapping(exit_map));
            reserved.insert(derived.exit.clone());
        }

        let mut group = Mapping::new();
        group.insert(Value::from("name"), Value::from(derived.group.clone()));
        group.insert(Value::from("type"), Value::from("select"));
        group.insert(
            Value::from("proxies"),
            Value::Sequence(vec![Value::from(derived.exit.clone())]),
        );
        added_groups.push(Value::Mapping(group));
        reserved.insert(derived.group.clone());

        statuses.push(ChainStatus {
            id: chain.id.clone(),
            group_name: derived.group,
            effective: true,
            warning: None,
            missing_refs: Vec::new(),
        });
    }

    if added_proxies.is_empty() && added_groups.is_empty() {
        return Ok(ChainPlan {
            yaml: base_candidate.to_string(),
            statuses,
        });
    }

    proxies.extend(added_proxies);
    groups.extend(added_groups);

    let proxies_key = find_existing_key(&doc, "proxies").unwrap_or_else(|| Value::from("proxies"));
    doc.insert(proxies_key, Value::Sequence(proxies));
    let groups_key = find_existing_key(&doc, "proxy-groups")
        .unwrap_or_else(|| Value::from("proxy-groups"));
    doc.insert(groups_key, Value::Sequence(groups));

    let yaml = serde_yaml_ng::to_string(&Value::Mapping(doc))
        .map_err(|err| format!("序列化运行配置失败：{err}"))?;
    Ok(ChainPlan {
        yaml: format!("{CONFIG_HEADER}{yaml}"),
        statuses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::chain::{ChainDefinition, CHAIN_DEFINITION_VERSION};

    const BASE: &str = r#"# 由 LanBridge（岚桥）自动生成，请勿手工编辑。
proxies:
  - name: 香港 01
    type: ss
    server: hk.example.com
    port: 443
  - name: 日本 02
    type: http
    server: jp.example.com
    port: 8080
    dialer-proxy: 旧值
  - name: 美国 03
    type: vmess
    server: us.example.com
    port: 443
proxy-groups:
  - name: PROXY
    type: select
    proxies:
      - 香港 01
      - 日本 02
rules:
  - MATCH,PROXY
"#;

    fn chain(id: &str, name: &str, enabled: bool, hops: &[&str], exit: &str) -> ChainConfig {
        ChainConfig {
            id: id.to_string(),
            name: name.to_string(),
            enabled,
            definition: ChainDefinition {
                version: CHAIN_DEFINITION_VERSION,
                hops: hops.iter().map(|s| s.to_string()).collect(),
                exit_node: exit.to_string(),
            },
            created_at: 1,
            updated_at: 2,
        }
    }

    fn parse(yaml: &str) -> Mapping {
        serde_yaml_ng::from_str::<Value>(yaml)
            .expect("yaml")
            .as_mapping()
            .cloned()
            .expect("mapping")
    }

    fn proxy_names(map: &Mapping) -> Vec<String> {
        map.get("proxies")
            .and_then(Value::as_sequence)
            .expect("proxies")
            .iter()
            .map(|item| item.as_mapping().unwrap().get("name").unwrap().as_str().unwrap().to_string())
            .collect()
    }

    fn proxy_map<'a>(map: &'a Mapping, name: &str) -> Mapping {
        map.get("proxies")
            .and_then(Value::as_sequence)
            .unwrap()
            .iter()
            .map(|item| item.as_mapping().unwrap())
            .find(|item| item.get("name").and_then(Value::as_str) == Some(name))
            .cloned()
            .unwrap_or_else(|| panic!("missing proxy {name}"))
    }

    #[test]
    fn materializes_multi_hop_chain_with_dialer_proxy_and_group() {
        let chains = vec![
            chain("c1", "公司链路", true, &["香港 01", "日本 02"], "美国 03"),
        ];
        let plan = plan_chains(BASE, &chains).expect("plan");
        assert!(plan.yaml.starts_with(CONFIG_HEADER), "应保留自动生成头注释");
        assert_eq!(plan.statuses.len(), 1);
        assert!(plan.statuses[0].effective);
        assert!(plan.statuses[0].warning.is_none());
        assert_eq!(plan.statuses[0].group_name, "链式代理 · 公司链路");

        let map = parse(&plan.yaml);
        let names = proxy_names(&map);
        assert_eq!(
            names,
            vec![
                "香港 01",
                "日本 02",
                "美国 03",
                "公司链路 · 上游1",
                "公司链路 · 上游2",
                "公司链路 · 出口"
            ]
        );

        // 第 1 跳：复制定义并移除原 dialer-proxy；不携带任何 dialer-proxy
        let hop1 = proxy_map(&map, "公司链路 · 上游1");
        assert_eq!(hop1.get("server").and_then(Value::as_str), Some("hk.example.com"));
        assert_eq!(hop1.get("type").and_then(Value::as_str), Some("ss"));
        assert!(hop1.get("dialer-proxy").is_none(), "第 1 跳不应有 dialer-proxy");

        // 第 2 跳：指向第 1 跳派生名，并保留原节点其它字段
        let hop2 = proxy_map(&map, "公司链路 · 上游2");
        assert_eq!(hop2.get("dialer-proxy").and_then(Value::as_str), Some("公司链路 · 上游1"));
        assert_eq!(hop2.get("port").and_then(Value::as_i64), Some(8080));

        // 出口：指向最后一个上游派生名
        let exit = proxy_map(&map, "公司链路 · 出口");
        assert_eq!(exit.get("dialer-proxy").and_then(Value::as_str), Some("公司链路 · 上游2"));
        assert_eq!(exit.get("type").and_then(Value::as_str), Some("vmess"));

        // 原节点未被修改
        assert!(proxy_map(&map, "香港 01").get("dialer-proxy").is_none());
        assert_eq!(proxy_map(&map, "日本 02").get("dialer-proxy").and_then(Value::as_str), Some("旧值"));

        // 链代理组：select，仅包含出口派生节点；原组保留
        let groups = map.get("proxy-groups").and_then(Value::as_sequence).unwrap();
        assert_eq!(groups.len(), 2);
        let chain_group = groups[1].as_mapping().unwrap();
        assert_eq!(chain_group.get("name").and_then(Value::as_str), Some("链式代理 · 公司链路"));
        assert_eq!(chain_group.get("type").and_then(Value::as_str), Some("select"));
        let members: Vec<&str> = chain_group
            .get("proxies")
            .and_then(Value::as_sequence)
            .unwrap()
            .iter()
            .map(|item| item.as_str().unwrap())
            .collect();
        assert_eq!(members, vec!["公司链路 · 出口"]);

        // 其它顶层内容保留
        assert_eq!(
            map.get("rules").and_then(Value::as_sequence).map(|items| items.len()),
            Some(1)
        );
    }

    #[test]
    fn disabled_missing_and_conflicting_chains_are_skipped_with_reasons() {
        let chains = vec![
            chain("c-off", "停用链路", false, &["香港 01"], "美国 03"),
            chain("c-missing", "缺节点", true, &["香港 01", "不存在 99"], "也不存在"),
            chain("c-conflict", "PROXY", true, &["香港 01"], "美国 03"),
            chain("c-ok", "正常链路", true, &["香港 01"], "日本 02"),
        ];
        let plan = plan_chains(BASE, &chains).expect("plan");
        assert_eq!(plan.statuses.len(), 4);

        assert!(!plan.statuses[0].effective && plan.statuses[0].warning.is_none());
        assert_eq!(plan.statuses[0].missing_refs, Vec::<String>::new());

        assert!(!plan.statuses[1].effective);
        let warning = plan.statuses[1].warning.as_deref().unwrap();
        assert!(warning.contains("引用的节点不存在"), "warning: {warning}");
        assert!(warning.contains("不存在 99") && warning.contains("也不存在"));
        assert_eq!(plan.statuses[1].missing_refs, vec!["不存在 99", "也不存在"]);

        // 链组名「链式代理 · PROXY」不与现有 PROXY 冲突，因此改为构造与现有节点同名的派生场景
        assert!(plan.statuses[2].effective, "链组名与 PROXY 不冲突，应生效");

        assert!(plan.statuses[3].effective);

        let map = parse(&plan.yaml);
        let names = proxy_names(&map);
        assert!(names.contains(&"正常链路 · 出口".to_string()));
        assert!(!names.iter().any(|name| name.starts_with("停用链路")));
        assert!(!names.iter().any(|name| name.starts_with("缺节点")));

        // 真正冲突：现有节点名 == 新链路的派生节点名
        let conflicting_base = format!(
            "proxies:\n  - name: 香港 01\n    type: http\n    server: a\n    port: 1\n  - name: 冲突链路 · 出口\n    type: http\n    server: b\n    port: 2\n"
        );
        let plan = plan_chains(
            &conflicting_base,
            &[chain("c1", "冲突链路", true, &["香港 01"], "香港 01")],
        )
        .expect("plan");
        assert!(!plan.statuses[0].effective);
        assert!(plan.statuses[0]
            .warning
            .as_deref()
            .unwrap()
            .contains("冲突"));
    }

    #[test]
    fn unchanged_candidate_is_returned_verbatim_when_nothing_applies() {
        let chains = vec![chain("c-off", "停用链路", false, &["香港 01"], "美国 03")];
        let plan = plan_chains(BASE, &chains).expect("plan");
        assert_eq!(plan.yaml, BASE, "无生效链路时不应重写配置");
        assert_eq!(plan.statuses.len(), 1);
        assert!(!plan.statuses[0].effective);

        let empty = plan_chains(BASE, &[]).expect("plan empty");
        assert_eq!(empty.yaml, BASE);
        assert!(empty.statuses.is_empty());
    }

    #[test]
    fn multiple_chains_share_reserved_names_without_collision() {
        let chains = vec![
            chain("c1", "链路 A", true, &["香港 01"], "日本 02"),
            chain("c2", "链路 B", true, &["香港 01", "日本 02"], "美国 03"),
        ];
        let plan = plan_chains(BASE, &chains).expect("plan");
        assert!(plan.statuses.iter().all(|status| status.effective));
        let map = parse(&plan.yaml);
        let names = proxy_names(&map);
        assert_eq!(names.len(), 3 + 2 + 3);
        let groups = map.get("proxy-groups").and_then(Value::as_sequence).unwrap();
        assert_eq!(groups.len(), 3);
        let exit_b = proxy_map(&map, "链路 B · 出口");
        assert_eq!(exit_b.get("dialer-proxy").and_then(Value::as_str), Some("链路 B · 上游2"));
    }

    #[test]
    fn handles_config_without_proxies_or_groups() {
        let plan = plan_chains(
            "port: 7890\nmode: rule\n",
            &[chain("c1", "空配置链路", true, &["节点"], "节点2")],
        )
        .expect("plan");
        assert!(!plan.statuses[0].effective);
        assert_eq!(plan.yaml, "port: 7890\nmode: rule\n");
    }
}
