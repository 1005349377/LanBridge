//! 分流规则（Rules）模块（P3-001）。
//!
//! - `validate`：规则字段校验、规范化、规则行解析与渲染（纯函数）；
//! - `service`：规则持久化（SQLite `routing_rules`）、物化到 `custom/override.yaml`、
//!   三层合并 + 真实 `mihomo -t` 校验 + 备份替换运行配置、导入 / 导出 / 校验与状态查询。

pub mod service;
pub mod validate;
