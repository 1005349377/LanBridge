//! 启动参数解析（P3-005）。
//!
//! 仅识别本应用的业务启动参数，其余参数（WebView / 运行时参数、未知参数）忽略：
//! - `--autostart`：由当前用户 Run 注册表开机启动传入，启动应用并最小化主窗口；
//! - `--minimized`：手动以最小化主窗口方式启动。
//!
//! `--lanbridge-tun-helper` 在 `lib.rs::run` 创建 Tauri 应用前即被处理，不进入本解析器。

use std::ffi::OsString;

use crate::models::basic::{LaunchInfo, StartupArgInfo};

/// 开机启动参数（Run 注册表值中的参数）。
pub const ARG_AUTOSTART: &str = "--autostart";
/// 最小化启动参数。
pub const ARG_MINIMIZED: &str = "--minimized";

/// 本次进程的业务启动选项。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    /// 是否由开机启动拉起
    pub autostart: bool,
    /// 是否显式传入 `--minimized`
    pub minimized: bool,
    /// 实际识别到的业务参数（规范化为小写常量形式，按出现顺序去重）
    pub flags: Vec<String>,
}

impl LaunchOptions {
    /// 从完整命令行参数（首项为程序路径）解析业务启动参数。
    pub fn from_args<I>(args: I) -> Self
    where
        I: IntoIterator<Item = OsString>,
    {
        let mut options = Self::default();
        for arg in args.into_iter().skip(1) {
            let Some(text) = arg.to_str() else {
                continue;
            };
            if text.eq_ignore_ascii_case(ARG_AUTOSTART) {
                options.autostart = true;
                options.record_flag(ARG_AUTOSTART);
            } else if text.eq_ignore_ascii_case(ARG_MINIMIZED) {
                options.minimized = true;
                options.record_flag(ARG_MINIMIZED);
            }
        }
        options
    }

    fn record_flag(&mut self, flag: &str) {
        if !self.flags.iter().any(|existing| existing == flag) {
            self.flags.push(flag.to_string());
        }
    }

    /// 启动时是否应最小化主窗口（`--autostart` 或 `--minimized`）。
    pub fn minimized_on_launch(&self) -> bool {
        self.autostart || self.minimized
    }

    /// 转为 IPC 返回视图。
    pub fn launch_info(&self) -> LaunchInfo {
        LaunchInfo {
            launched_via_autostart: self.autostart,
            started_minimized: self.minimized_on_launch(),
            launch_flags: self.flags.clone(),
        }
    }
}

/// 支持的启动参数说明（供设置页展示，与解析器保持一致）。
pub fn supported_args() -> Vec<StartupArgInfo> {
    vec![
        StartupArgInfo {
            flag: ARG_AUTOSTART.to_string(),
            description: "由开机启动的 Run 注册表项传入：启动应用并最小化主窗口（不自动启动核心或接管系统代理）".to_string(),
        },
        StartupArgInfo {
            flag: ARG_MINIMIZED.to_string(),
            description: "手动以最小化主窗口方式启动".to_string(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_flags_defaults_to_normal_launch() {
        let options = LaunchOptions::from_args(args(&[r"C:\LanBridge\lanbridge.exe"]));
        assert!(!options.autostart);
        assert!(!options.minimized);
        assert!(!options.minimized_on_launch());
        assert!(options.flags.is_empty());
        let info = options.launch_info();
        assert!(!info.launched_via_autostart);
        assert!(!info.started_minimized);
        assert!(info.launch_flags.is_empty());
    }

    #[test]
    fn autostart_flag_implies_minimized_and_is_reported() {
        let options = LaunchOptions::from_args(args(&[
            r"C:\LanBridge\lanbridge.exe",
            "--autostart",
        ]));
        assert!(options.autostart);
        assert!(!options.minimized);
        assert!(options.minimized_on_launch());
        assert_eq!(options.flags, vec!["--autostart".to_string()]);
        let info = options.launch_info();
        assert!(info.launched_via_autostart);
        assert!(info.started_minimized);
        assert_eq!(info.launch_flags, vec!["--autostart".to_string()]);
    }

    #[test]
    fn minimized_flag_alone_minimizes_without_autostart_marker() {
        let options = LaunchOptions::from_args(args(&[
            r"C:\LanBridge\lanbridge.exe",
            "--minimized",
        ]));
        assert!(!options.autostart);
        assert!(options.minimized);
        assert!(options.minimized_on_launch());
        let info = options.launch_info();
        assert!(!info.launched_via_autostart);
        assert!(info.started_minimized);
        assert_eq!(info.launch_flags, vec!["--minimized".to_string()]);
    }

    #[test]
    fn flags_parse_case_insensitively_and_unknown_args_are_ignored() {
        let options = LaunchOptions::from_args(args(&[
            r"C:\LanBridge\lanbridge.exe",
            "--AUTOSTART",
            "--unknown",
            "positional",
            "--autostart",
            "--Minimized",
        ]));
        assert!(options.autostart);
        assert!(options.minimized);
        assert_eq!(
            options.flags,
            vec!["--autostart".to_string(), "--minimized".to_string()]
        );
    }

    #[test]
    fn supported_args_lists_both_flags_with_descriptions() {
        let items = supported_args();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].flag, "--autostart");
        assert_eq!(items[1].flag, "--minimized");
        assert!(items.iter().all(|item| !item.description.is_empty()));
    }
}
