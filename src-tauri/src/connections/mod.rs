//! 实时连接监控（P4-004）。
//!
//! 模块规划：
//! - `service`：经运行中 Mihomo `GET /connections` 读取活跃连接（白名单投影）、
//!   通过 `DELETE /connections/{id}` 关闭指定连接。
//!
//! 约束：前端只能经 `commands::connections` 访问；实时连接只存在于查询响应与内存中，
//! 不写入 SQLite、不落盘、不修改运行配置。

pub mod service;
