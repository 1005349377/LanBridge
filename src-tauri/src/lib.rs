//! LanBridge Rust 桌面服务层入口。
//!
//! 分层职责（见 PROJECT_SPEC.md 2.1）：
//! - 前端只通过本层注册的 Tauri Commands 获取数据与触发操作；
//! - 本层统一封装 Mihomo 生命周期、配置生成、Controller API、系统代理、TUN、SQLite、安全与日志。
//!
//! 当前阶段：P5 发布与稳定性进行中（P5-001 品牌图标 / 版本信息 / 安装包基础配置；
//! P5-002 安装 / 升级 / 卸载生命周期辅助；P1 ~ P4 全部完成并验收）。
//! 已提供应用信息 / 健康检查、核心二进制信息查询、运行配置准备、端口检查、进程启动 / 停止 / 状态查询、
//! Controller API 运行状态查询、核心日志查询（脱敏后缓冲与落盘）、代理组 / 节点查询 / 延迟测试 / 切换，
//! 配置元数据与订阅导入 / 启用 / 备份恢复命令（列表、重命名、删除、本地 / 远程导入、启用 / 停用、
//! 立即更新、备份列表与恢复）、系统代理状态查询 / 启用 / 关闭 / 放弃接管命令，以及规则状态查询、
//! 规则增删改 / 启停 / 排序 / 导入 / 导出 / 真实配置校验命令（P3-001），
//! DNS 与 Fake-IP 覆写状态查询 / 保存（真实 `mihomo -t` 校验后落盘）/ 关闭覆写命令（P3-002），
//! 本机进程枚举、进程规则增删改 / 启停 / 排序命令（P3-003），
//! TUN 状态查询 / 明确授权提权启用 / 关闭命令（P3-004），
//! 基础设置状态查询 / 关闭行为保存 / 当前用户 Run 开机启动启停命令（P3-005）与
//! 托盘状态查询命令（P3-006）与数据维护状态 / 配置备份版本 / 诊断导出命令（P3-007-A）、配置恢复与
//! 应用数据重置命令（P3-007-B），链式代理状态查询 / 创建 / 编辑 / 删除 / 启停命令（P4-001），
//! 以及链路诊断与仪表盘当前出口 IP 检测命令（P4-002）、连接监控与关闭连接命令（P4-004）、
//! 流量统计状态查询命令（P4-005，后台按核心 `/traffic` 每秒推送写入 `traffic_stats`）；
//! Windows 托盘图标 / 右键菜单（显示主窗口、核心与系统代理启停、退出）在
//! `setup` 中创建，失败不阻断启动（`trayAvailable=false`）。
//! `--lanbridge-tun-helper` 参数进入提权 helper 模式（在创建 Tauri 应用前处理）；
//! `--installer-cleanup` 参数进入安装 / 升级 / 卸载清理辅助模式（P5-002：通知运行中实例正常退出、
//! 兜底结束残留实例与核心、恢复系统代理并可选清理开机启动项，在创建 Tauri 应用前处理）；
//! `--autostart` / `--minimized` 启动参数在创建应用前解析，启动后最小化主窗口（P3-005）。
//! 崩溃与稳定性记录（P5-004）：安装 Rust panic hook，启动失败、核心异常退出与 WebView 前端未捕获
//! 错误经脱敏后写入 `<app_data>/logs/crash.log`（512 KiB 轮转保留 1 份备份），诊断导出包含其摘要。
//! 配置迁移与升级兼容（P5-005）：`<app_data>/data_version.json` 数据版本标记；启动时（打开数据库前）
//! 检测到由更新版本创建的数据则拒绝启动且不写任何数据；需要迁移时先备份数据库与 `custom/override.yaml`
//! 到 `<app_data>/backups/migrations/pre-migration-<毫秒>/`，再按版本执行数据迁移；数据库打开成功后写回标记。

use tauri::Manager;

mod basic;
mod chain;
mod commands;
mod compat;
mod connections;
mod core;
mod crash;
mod database;
mod dns;
mod geodata;
mod maintenance;
mod mihomo;
mod models;
mod process;
mod profiles;
mod rules;
mod security;
mod system;
mod traffic;
mod tun;
mod update;

use crate::basic::launch::LaunchOptions;
use crate::basic::service::{resolve_close_action, BasicSettingsManager, CloseAction};
use crate::database::Database;
use crate::dns::diagnose::DnsDiagnosisStore;
use crate::mihomo::elevated;
use crate::mihomo::process::MihomoProcessManager;
use crate::profiles::service as profile_service;
use crate::profiles::ProfilePaths;
use crate::system::installer;
use crate::system::proxy::SystemProxyManager;
use crate::system::tray::{self, TrayState};
use crate::traffic::service::TrafficManager;
use crate::tun::service::TunNoticeState;

/// 启动时最小化主窗口（`--autostart` / `--minimized`）。
///
/// 若窗口尚未创建完成则短暂异步重试，避免因窗口初始化时序导致最小化失效。
fn minimize_main_window_when_ready(handle: tauri::AppHandle, remaining_attempts: u8) {
    if let Some(window) = handle.get_webview_window("main") {
        if let Err(err) = window.minimize() {
            eprintln!("[lanbridge] 启动时最小化主窗口失败：{err}");
        }
        return;
    }
    if remaining_attempts > 0 {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            minimize_main_window_when_ready(handle, remaining_attempts - 1);
        });
    }
}

pub fn run() {
    // 提权 TUN helper 模式：不启动 WebView / Tauri，仅托管核心生命周期后退出
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args
        .get(1)
        .map(|arg| arg.as_os_str() == std::ffi::OsStr::new(elevated::HELPER_FLAG))
        .unwrap_or(false)
    {
        let code = elevated::run_helper_from_args(&args[2..]);
        std::process::exit(code);
    }

    // 安装 / 升级 / 卸载清理辅助模式（P5-002）：不启动 Tauri / WebView，完成清理后退出
    if args
        .get(1)
        .map(|arg| arg.as_os_str() == std::ffi::OsStr::new(installer::INSTALLER_CLEANUP_FLAG))
        .unwrap_or(false)
    {
        let code = installer::run_cleanup_from_args(&args[1..]);
        std::process::exit(code);
    }

    // 崩溃与稳定性（P5-004）：在主应用启动前安装 Rust panic hook（辅助模式不安装，
    // 避免卸载清理 / 提权 helper 在卸载 / 签名验证场景写入用户数据目录）。
    crash::install_panic_hook();

    // 业务启动参数：--autostart（开机启动，隐式最小化）/ --minimized（最小化启动）
    let launch_options = LaunchOptions::from_args(args.iter().cloned());

    let app = tauri::Builder::default()
        .manage(MihomoProcessManager::new())
        .manage(DnsDiagnosisStore::new())
        .manage(TrafficManager::new())
        .setup(move |app| {
            // 数据目录解析或数据库初始化失败时直接中止启动并给出可读错误，
            // 不静默回退到临时目录（避免用户数据与配置“消失”）；失败时写入启动失败记录（P5-004）。
            // 记录后以退出码 1 结束进程，而不是向 Tauri 返回 setup 错误（那会触发 setup panic，
            // 被 panic hook 再记为一条 rust_panic，导致同一次启动失败写入两条记录）。
            let data_dir = match app.path().app_data_dir() {
                Ok(dir) => dir,
                Err(err) => {
                    let message = format!("无法解析应用数据目录：{err}");
                    crash::record_startup_failure_default("resolve_data_dir", &message);
                    eprintln!("[lanbridge] 启动失败：{message}");
                    std::process::exit(1);
                }
            };
            // 登记运行期数据目录，供 panic hook / 核心异常退出 / 前端上报写入崩溃日志使用
            crash::set_runtime_base_dir(data_dir.clone());
            // 配置迁移与升级兼容（P5-005）：在打开数据库前检查数据版本标记。
            // - 数据由更新版本创建 / 标记无法识别：拒绝启动且不写任何数据（不迁移、不备份、不写崩溃日志）；
            // - 需要迁移：先创建迁移前备份（失败则中止启动），再执行数据迁移步骤；
            // - 数据库 schema 迁移仍由 Database::open 在事务中完成，成功后写回版本标记。
            match compat::prepare_startup(&data_dir) {
                Ok(report) => {
                    if let Some(backup) = &report.pre_migration_backup {
                        eprintln!(
                            "[lanbridge] 已创建数据迁移前备份：{}（数据版本 {} → {}，schema {} → {}）",
                            backup.path.display(),
                            report.data_version_before,
                            compat::CURRENT_DATA_VERSION,
                            report.schema_version_before,
                            crate::database::migrations::latest_supported_version()
                        );
                    }
                }
                Err(err @ (compat::StartupError::NewerData { .. } | compat::StartupError::InvalidMarker(_))) => {
                    // 不写任何数据（包括崩溃日志），避免旧版本改写较新版本的数据目录
                    eprintln!("[lanbridge] 启动中止：{err}");
                    std::process::exit(1);
                }
                Err(err) => {
                    let message = format!("数据迁移准备失败：{err}");
                    crash::record_startup_failure(&data_dir, "data_migration", &message);
                    eprintln!("[lanbridge] 启动失败：{message}");
                    std::process::exit(1);
                }
            }
            let database = match Database::open(&data_dir) {
                Ok(database) => database,
                Err(err) => {
                    let message = format!("数据库初始化失败：{err}");
                    crash::record_startup_failure(&data_dir, "open_database", &message);
                    eprintln!("[lanbridge] 启动失败：{message}");
                    std::process::exit(1);
                }
            };
            // 数据迁移完成：写回数据版本标记（内容未变化时不重写；失败仅告警，不阻断启动）
            let schema_version = database
                .schema_version()
                .unwrap_or_else(|_| crate::database::migrations::latest_supported_version());
            if let Err(err) = compat::finalize_startup(&data_dir, schema_version) {
                eprintln!("[lanbridge] 写入数据版本标记失败：{err}");
            }
            let paths = ProfilePaths::new(data_dir.clone());

            // 基础设置（P3-005）：加载关闭行为并记录本次启动参数；窗口关闭事件实时读取关闭行为
            let basic_manager = BasicSettingsManager::load(&database, launch_options);
            let startup_minimized = basic_manager.minimized_on_launch();
            app.manage(basic_manager);

            // 启动恢复：清理上次异常退出遗留的 TUN 覆写段并记录恢复提示，再同步运行配置
            let notice = TunNoticeState::new();
            if let Some(message) = tun::service::recover_on_startup(&paths) {
                eprintln!("[lanbridge] 启动 TUN 恢复：{message}");
                notice.set(message);
            }
            app.manage(notice);

            // 启动时尽力让运行配置与当前启用配置一致（失败不阻断启动，保留原配置）
            profile_service::reconcile_startup_config(&paths, &database);
            // 自动更新设置（P5-003）：在数据库托管前读取，供 UpdateManager 初始化
            let update_settings = update::load_settings(&database);
            // 清理上次会话遗留的更新暂存（已下载更新包 / 核心候选不跨进程保留）
            update::cleanup_stale_staging();
            app.manage(database);

            // 系统代理崩溃兜底恢复：仅当存在上次异常退出残留的状态文件且注册表仍等于本应用
            // 写入值时恢复原始设置；已被外部修改 / 文件损坏时放弃接管且不改写注册表。
            let proxy_manager = SystemProxyManager::new(&data_dir);
            if let Some(message) = proxy_manager.startup_recovery().message() {
                eprintln!("[lanbridge] 启动系统代理恢复：{message}");
            }
            app.manage(proxy_manager);

            // 安装 / 升级 / 卸载生命周期（P5-002）：监听安装器退出事件，收到后走正常退出清理
            installer::spawn_shutdown_listener(app.handle().clone());

            // 自动更新（P5-003）：托管更新状态；按设置延迟自动检查一次
            let update_manager = update::UpdateManager::new(update_settings);
            let auto_check_update = update_manager.auto_check_enabled();
            app.manage(update_manager);

            // 系统托盘（P3-006）：托管状态后创建托盘图标与原生菜单；失败不阻断启动，
            // 仅记录日志并保持 trayAvailable=false（关闭行为 minimize_to_tray 回退为最小化到任务栏）。
            app.manage(TrayState::default());
            match tray::init(app.handle()) {
                Ok(()) => tray::spawn_sync_loop(app.handle().clone()),
                Err(err) => eprintln!("[lanbridge] 系统托盘不可用：{err}"),
            }

            // 流量统计（P4-005）：后台采样任务按核心 `/traffic` 每秒推送累计每分钟 / 每日字节数
            traffic::service::spawn_sampler(app.handle().clone());

            // 后台自动更新：每 60 秒检查一次到期的远程订阅（失败记录 last_error 并按间隔重试）
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                profile_service::auto_update_loop(handle).await;
            });

            // 应用自动更新（P5-003）：仅在设置开启时延迟检查一次（不阻断启动）
            if auto_check_update {
                update::spawn_auto_check(app.handle().clone());
            }

            // 启动参数要求最小化（--autostart / --minimized）：窗口就绪后最小化主窗口
            if startup_minimized {
                minimize_main_window_when_ready(app.handle().clone(), 20);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // 关闭行为（P3-005 / P3-006）：主窗口收到关闭请求时按当前设置决定退出、最小化到任务栏或隐藏到托盘；
            // 托盘「退出 LanBridge」已置显式退出标志，关闭请求一律放行以执行既有退出清理。
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let manager = window.state::<BasicSettingsManager>();
                let tray = window.state::<TrayState>();
                let action = resolve_close_action(
                    manager.close_behavior(),
                    tray.is_available(),
                    tray.is_explicit_exit(),
                );
                match action {
                    CloseAction::Exit => {}
                    CloseAction::Minimize => {
                        api.prevent_close();
                        if let Err(err) = window.minimize() {
                            eprintln!("[lanbridge] 关闭主窗口时最小化失败：{err}");
                        }
                    }
                    CloseAction::HideToTray => {
                        api.prevent_close();
                        if let Err(err) = window.hide() {
                            eprintln!("[lanbridge] 关闭主窗口时隐藏到托盘失败：{err}");
                        }
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::app::get_backend_health,
            commands::basic::get_basic_settings_state,
            commands::basic::save_basic_settings,
            commands::basic::set_autostart_enabled,
            commands::tray::get_tray_state,
            commands::mihomo::get_mihomo_core_info,
            commands::mihomo::get_mihomo_ports,
            commands::mihomo::check_mihomo_ports,
            commands::mihomo::prepare_mihomo_config,
            commands::mihomo::start_mihomo,
            commands::mihomo::stop_mihomo,
            commands::mihomo::get_mihomo_status,
            commands::mihomo::get_mihomo_runtime_status,
            commands::mihomo::get_mihomo_logs,
            commands::mihomo::get_mihomo_proxies,
            commands::mihomo::test_proxy_delay,
            commands::mihomo::test_proxies_delay,
            commands::mihomo::select_proxy,
            commands::profiles::list_profiles,
            commands::profiles::rename_profile,
            commands::profiles::delete_profile,
            commands::profiles::import_local_profile,
            commands::profiles::import_remote_profile,
            commands::profiles::enable_profile,
            commands::profiles::disable_profile,
            commands::profiles::refresh_profile,
            commands::profiles::list_config_backups,
            commands::profiles::restore_config_backup,
            commands::system::get_system_proxy_status,
            commands::system::enable_system_proxy,
            commands::system::disable_system_proxy,
            commands::system::forget_system_proxy_management,
            commands::rules::get_rules_state,
            commands::rules::create_routing_rule,
            commands::rules::update_routing_rule,
            commands::rules::delete_routing_rule,
            commands::rules::set_routing_rule_enabled,
            commands::rules::reorder_routing_rules,
            commands::rules::import_routing_rules,
            commands::rules::export_routing_rules,
            commands::rules::validate_rules_config,
            commands::dns::get_dns_state,
            commands::dns::save_dns_settings,
            commands::dns::clear_dns_override,
            commands::dns::diagnose_dns,
            commands::process::list_local_processes,
            commands::process::create_process_rule,
            commands::process::update_process_rule,
            commands::process::delete_process_rule,
            commands::process::set_process_rule_enabled,
            commands::process::reorder_process_rules,
            commands::tun::get_tun_state,
            commands::tun::enable_tun,
            commands::tun::disable_tun,
            commands::maintenance::get_maintenance_state,
            commands::maintenance::create_config_backup,
            commands::maintenance::export_config_backup,
            commands::maintenance::delete_config_backup,
            commands::maintenance::export_diagnostics,
            commands::maintenance::restore_config_from_backup,
            commands::maintenance::reset_app_data,
            commands::chain::get_chains_state,
            commands::chain::create_chain,
            commands::chain::update_chain,
            commands::chain::delete_chain,
            commands::chain::set_chain_enabled,
            commands::chain::diagnose_chain,
            commands::chain::detect_exit_ip,
            commands::connections::get_connections_state,
            commands::connections::close_connection,
            commands::traffic::get_traffic_state,
            commands::update::get_update_state,
            commands::update::save_update_settings,
            commands::update::check_updates,
            commands::update::download_app_update,
            commands::update::install_app_update,
            commands::update::download_core_update,
            commands::crash::get_crash_log_report,
            commands::crash::report_frontend_crash,
            commands::crash::clear_crash_log
        ])
        .build(tauri::generate_context!())
        .expect("LanBridge 桌面应用启动失败");

    app.run(|app_handle, event| {
        // 应用退出时先按条件恢复本应用接管的系统代理，清理 TUN 覆写段，再确保不遗留核心 / helper 进程
        if let tauri::RunEvent::Exit = event {
            let proxy = app_handle.state::<SystemProxyManager>();
            if let Some(message) = proxy.restore_on_exit().message() {
                eprintln!("[lanbridge] 应用退出系统代理处理：{message}");
            }
            if let Ok(data_dir) = app_handle.path().app_data_dir() {
                if let Err(err) = tun::service::clear_tun_on_exit(&ProfilePaths::new(data_dir)) {
                    eprintln!("[lanbridge] 应用退出清理 TUN 配置：{err}");
                }
            }
            app_handle.state::<MihomoProcessManager>().shutdown();
        }
    });
}
