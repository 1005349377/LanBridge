//! TUN 模式（P3-004）。
//!
//! - `validate`：`override.yaml` `tun` 段生成 / 移除与判定（纯函数）；
//! - `service`：状态视图、启用 / 关闭（提权启动、适配器与路由校验、失败回滚）、启动恢复与退出清理。
//!
//! 约束：只有 TUN 会话的核心由提权 helper 托管；UI 保持普通权限；系统级变更需用户明确授权。

pub mod service;
pub mod validate;
