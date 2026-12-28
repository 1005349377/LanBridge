//! Windows 系统集成层。
//!
//! 已实现：
//! - 系统代理：读取 / 启用 / 关闭 / 原始设置快照与恢复 / 外部修改检测 / 崩溃恢复（P2-004，`proxy`）；
//! - TUN 提权启动与状态检查：`runas` 明确授权的最小权限提权、适配器 / 默认路由 / Wintun 驱动探测（P3-004，`elevation` / `tun`）；
//! - 开机启动：当前用户 Run 注册表值读取 / 写入 / 删除与路径比对（P3-005，`autostart`）；
//! - 系统托盘：托盘图标 / 原生菜单 / 状态同步与显式退出（P3-006，`tray`）；
//! - 安装器生命周期辅助：正常退出命名事件监听、安装 / 升级 / 卸载前的实例与核心清理、
//!   系统代理与开机启动项残留恢复（P5-002，`installer`）。
//!
//! 约束：不以管理员权限长期运行整个 UI；系统级写操作需用户明确授权。

pub mod autostart;
pub mod elevation;
pub mod installer;
pub mod proxy;
pub mod tray;
pub mod tun;
