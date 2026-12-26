//! 链式代理纯校验与派生命名（P4-001）。
//!
//! - 链路名称：去首尾空白后 1–60 字符，不含控制字符与逗号（逗号会破坏规则 CSV 策略字段）；
//! - 上游节点 1–8 个，出口节点 1 个，节点名 1–120 字符，且 `hops + exit` 不允许重复；
//! - 派生名称确定性生成：链组 `链式代理 · {name}`、上游 `{name} · 上游{i}`、出口 `{name} · 出口`，
//!   供物化、状态展示与冲突校验共用。

use crate::models::chain::{
    MAX_CHAIN_NAME_CHARS, MAX_CHAIN_NODE_NAME_CHARS, MAX_CHAIN_HOPS,
};

/// 链代理组名前缀。
pub const CHAIN_GROUP_PREFIX: &str = "链式代理 · ";
/// 上游派生节点名中的序号前缀。
pub const CHAIN_HOP_INFIX: &str = " · 上游";
/// 出口派生节点名后缀。
pub const CHAIN_EXIT_SUFFIX: &str = " · 出口";

/// 一条链路在运行配置中使用的全部派生名称。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedNames {
    /// 链代理组名称（`select`，成员为出口派生节点）
    pub group: String,
    /// 各上游派生节点名称（与 `hops` 一一对应）
    pub hops: Vec<String>,
    /// 出口派生节点名称
    pub exit: String,
}

/// 按链路名称与上游数量生成确定性派生名称。
pub fn derived_names(chain_name: &str, hop_count: usize) -> DerivedNames {
    let hops = (1..=hop_count)
        .map(|index| format!("{chain_name}{CHAIN_HOP_INFIX}{index}"))
        .collect();
    DerivedNames {
        group: format!("{CHAIN_GROUP_PREFIX}{chain_name}"),
        hops,
        exit: format!("{chain_name}{CHAIN_EXIT_SUFFIX}"),
    }
}

/// 归一化并校验链路名称。
pub fn normalize_chain_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return Err("链路名称不能为空".to_string());
    }
    if count > MAX_CHAIN_NAME_CHARS {
        return Err(format!(
            "链路名称不能超过 {MAX_CHAIN_NAME_CHARS} 个字符（当前 {count}）"
        ));
    }
    if trimmed.chars().any(|ch| ch.is_control()) {
        return Err("链路名称不能包含换行或控制字符".to_string());
    }
    if trimmed.contains(',') || trimmed.contains('，') {
        return Err("链路名称不能包含逗号（会与规则策略字段分隔符冲突）".to_string());
    }
    Ok(trimmed.to_string())
}

/// 归一化并校验节点名称（上游 / 出口）。
pub fn normalize_node_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return Err("节点名称不能为空".to_string());
    }
    if count > MAX_CHAIN_NODE_NAME_CHARS {
        return Err(format!(
            "节点名称不能超过 {MAX_CHAIN_NODE_NAME_CHARS} 个字符（当前 {count}）"
        ));
    }
    if trimmed.chars().any(|ch| ch.is_control()) {
        return Err("节点名称不能包含换行或控制字符".to_string());
    }
    Ok(trimmed.to_string())
}

/// 当归一化的链路结构不合法时返回可读错误（引用存在性与名称冲突由服务层校验）。
pub fn normalize_structure(
    name: &str,
    hops: &[String],
    exit_node: &str,
) -> Result<(String, Vec<String>, String), String> {
    let name = normalize_chain_name(name)?;
    if hops.is_empty() {
        return Err(format!("链路「{name}」至少需要 1 个上游节点"));
    }
    if hops.len() > MAX_CHAIN_HOPS {
        return Err(format!(
            "链路「{name}」最多允许 {MAX_CHAIN_HOPS} 个上游节点（当前 {}）",
            hops.len()
        ));
    }
    let mut normalized_hops = Vec::with_capacity(hops.len());
    for (index, raw) in hops.iter().enumerate() {
        let hop = normalize_node_name(raw)
            .map_err(|err| format!("链路「{name}」第 {} 个上游节点无效：{err}", index + 1))?;
        normalized_hops.push(hop);
    }
    let exit_node = normalize_node_name(exit_node)
        .map_err(|err| format!("链路「{name}」出口节点无效：{err}"))?;

    let mut seen = std::collections::HashSet::new();
    for node in normalized_hops.iter().chain(std::iter::once(&exit_node)) {
        if !seen.insert(node.as_str()) {
            return Err(format!("链路「{name}」中节点「{node}」重复出现（上游与出口不能使用同一节点）"));
        }
    }
    Ok((name, normalized_hops, exit_node))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_stable_names_for_multi_hop_chain() {
        let names = derived_names("公司链路", 2);
        assert_eq!(names.group, "链式代理 · 公司链路");
        assert_eq!(names.hops, vec!["公司链路 · 上游1", "公司链路 · 上游2"]);
        assert_eq!(names.exit, "公司链路 · 出口");
    }

    #[test]
    fn normalizes_and_validates_chain_name() {
        assert_eq!(normalize_chain_name("  公司链路  ").unwrap(), "公司链路");
        assert!(normalize_chain_name("").unwrap_err().contains("不能为空"));
        assert!(normalize_chain_name("   ").unwrap_err().contains("不能为空"));
        assert!(normalize_chain_name("a\nb").unwrap_err().contains("控制字符"));
        assert!(normalize_chain_name("a,b").unwrap_err().contains("逗号"));
        assert!(normalize_chain_name("a，b").unwrap_err().contains("逗号"));
        let long = "链".repeat(MAX_CHAIN_NAME_CHARS + 1);
        assert!(normalize_chain_name(&long).unwrap_err().contains("不能超过"));
        let exact = "链".repeat(MAX_CHAIN_NAME_CHARS);
        assert_eq!(normalize_chain_name(&exact).unwrap(), exact);
    }

    #[test]
    fn validates_structure_hops_and_duplicates() {
        assert!(normalize_structure("链路", &[], "E").unwrap_err().contains("至少需要 1 个上游节点"));
        let too_many: Vec<String> = (0..=MAX_CHAIN_HOPS).map(|i| format!("N{i}")).collect();
        assert!(normalize_structure("链路", &too_many, "E").unwrap_err().contains("最多允许"));

        let (name, hops, exit) =
            normalize_structure(" 链路 ", &[" A ".to_string(), "B".to_string()], " C ").unwrap();
        assert_eq!(name, "链路");
        assert_eq!(hops, vec!["A", "B"]);
        assert_eq!(exit, "C");

        let dup = normalize_structure("链路", &["A".to_string()], " A ").unwrap_err();
        assert!(dup.contains("重复出现"), "message: {dup}");
        let dup2 = normalize_structure("链路", &["A".to_string(), " A".to_string()], "C").unwrap_err();
        assert!(dup2.contains("重复出现"), "message: {dup2}");
        assert!(normalize_structure("链路", &["A".to_string()], "  ").unwrap_err().contains("出口节点无效"));
        assert!(normalize_node_name(&"x".repeat(MAX_CHAIN_NODE_NAME_CHARS + 1)).unwrap_err().contains("不能超过"));
    }
}
