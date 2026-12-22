// 发布构建下隐藏 Windows 控制台窗口，请勿移除。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    lanbridge_lib::run()
}
