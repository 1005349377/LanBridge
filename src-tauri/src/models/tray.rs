//! 系统托盘状态模型（P3-006）。
//!
//! `TraySnapshot` 为托盘菜单 / tooltip 与 `get_tray_state` 命令的共同视图，只包含可展示的
//! 状态文案与操作可用性，不包含凭据或敏感信息。

use serde::Serialize;

/// 托盘当前状态快照（菜单项文案 / 可用性、tooltip 与最近一次托盘操作错误）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraySnapshot {
    /// 托盘图标是否已创建就绪（Windows 且创建成功为 true）
    pub available: bool,
    /// 托盘图标悬停提示（长度受限）
    pub tooltip: String,
    /// 核心状态只读项文案（核心：运行中（就绪）/ 运行中（启动中）/ 已停止）
    pub core_status_label: String,
    /// 核心操作项文案（启动核心 / 停止核心）
    pub core_action_label: String,
    /// 核心操作项是否可用
    pub core_action_enabled: bool,
    /// 系统代理状态只读项文案（已接管 / 未接管 / 存在冲突 / 当前平台不支持）
    pub proxy_status_label: String,
    /// 系统代理操作项文案（启用系统代理 / 关闭系统代理 / 冲突提示 / 不可用）
    pub proxy_action_label: String,
    /// 系统代理操作项是否可用
    pub proxy_action_enabled: bool,
    /// 最近一次托盘操作失败的可读错误（成功后清除）
    pub last_error: Option<String>,
    /// 本次快照生成时间（Unix 毫秒）
    pub updated_at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_snapshot_serializes_camel_case_fields() {
        let snapshot = TraySnapshot {
            available: true,
            tooltip: "LanBridge · 核心：已停止 · 系统代理：未接管".to_string(),
            core_status_label: "核心：已停止".to_string(),
            core_action_label: "启动核心".to_string(),
            core_action_enabled: true,
            proxy_status_label: "系统代理：未接管".to_string(),
            proxy_action_label: "启用系统代理".to_string(),
            proxy_action_enabled: false,
            last_error: None,
            updated_at_ms: 1,
        };
        let value = serde_json::to_value(&snapshot).unwrap();
        let obj = value.as_object().unwrap();
        for key in [
            "available",
            "tooltip",
            "coreStatusLabel",
            "coreActionLabel",
            "coreActionEnabled",
            "proxyStatusLabel",
            "proxyActionLabel",
            "proxyActionEnabled",
            "lastError",
            "updatedAtMs",
        ] {
            assert!(obj.contains_key(key), "缺少字段 {key}");
        }
        assert_eq!(value["coreActionEnabled"], true);
        assert!(value["lastError"].is_null());
    }
}
