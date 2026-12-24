//! 进程分流模块（P3-003）。
//!
//! - `validate`：进程规则字段校验、规范化与规则行渲染（纯函数）；
//! - `enumerate`：本机运行进程枚举（Windows ToolHelp + 查询完整路径，去重排序）；
//! - `service`：进程规则 CRUD（走 `rules::service::commit_rule_tables` 的统一锁、校验、
//!   真实 `mihomo -t` 与事务提交流程）与本机进程列表查询。

pub mod enumerate;
pub mod service;
pub mod validate;
