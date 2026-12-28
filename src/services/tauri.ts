import { invoke } from "@tauri-apps/api/core";
import type { AppInfo, BackendHealth } from "@/types/app";
import type {
  MihomoCoreInfo,
  MihomoLogsReport,
  MihomoRuntimeStatus,
  MihomoStatus,
} from "@/types/mihomo";
import type {
  ConfigBackupEntry,
  ConfigRestoreResult,
  DeletedProfile,
  ProfileMutationResult,
  ProfileSummary,
} from "@/types/profile";
import type {
  MihomoProxiesView,
  ProxyDelayBatchResult,
  ProxyDelayResult,
} from "@/types/proxy";
import type {
  RuleChangeResult,
  RuleExportResult,
  RuleImportResult,
  RuleInput,
  RulesState,
  RuleValidationResult,
} from "@/types/rule";
import type {
  DnsDiagRecordType,
  DnsDiagnosisReport,
  DnsSaveResult,
  DnsSettings,
  DnsState,
} from "@/types/dns";
import type {
  LocalProcessList,
  ProcessRuleInput,
} from "@/types/process";
import type { SystemProxyStatus } from "@/types/system";
import type { TunState } from "@/types/tun";
import type { BasicSettings, BasicSettingsState } from "@/types/basic";
import type {
  ChainChangeResult,
  ChainDiagnosis,
  ChainInput,
  ChainState,
  ExitIpReport,
} from "@/types/chain";
import type { ConnectionsState } from "@/types/connections";
import type { TrafficState } from "@/types/traffic";
import type { UpdateSettings, UpdateState } from "@/types/update";
import type {
  CrashLogReport,
  FrontendCrashAck,
  FrontendCrashReport,
} from "@/types/crash";
import type {
  AppResetResult,
  ConfigBackupCreateResult,
  ConfigBackupExport,
  ConfigRestoreOutcome,
  DiagnosticsExport,
  MaintenanceState,
  ResetScope,
  RestoreConfigRequest,
} from "@/types/maintenance";

/**
 * 前端访问 Rust 后端的唯一入口。
 * 约定：前端不得绕过 Rust 直接访问 Mihomo Controller 或系统能力，
 * 所有 IPC 命令都在 Rust 侧白名单注册（见 src-tauri/src/commands）。
 */

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error("当前处于浏览器环境，未连接 Tauri 桌面后端");
  }
  return invoke<T>(command, args);
}

export function getAppInfo(): Promise<AppInfo> {
  return call<AppInfo>("get_app_info");
}

export function getBackendHealth(): Promise<BackendHealth> {
  return call<BackendHealth>("get_backend_health");
}

/** 读取 Mihomo Sidecar 二进制的真实校验与版本探测结果 */
export function getMihomoCoreInfo(): Promise<MihomoCoreInfo> {
  return call<MihomoCoreInfo>("get_mihomo_core_info");
}

/** 读取 Mihomo 进程当前状态与最近一次退出记录 */
export function getMihomoStatus(): Promise<MihomoStatus> {
  return call<MihomoStatus>("get_mihomo_status");
}

/** 读取核心真实运行状态（进程状态 + Controller `/version`、`/configs`） */
export function getMihomoRuntimeStatus(): Promise<MihomoRuntimeStatus> {
  return call<MihomoRuntimeStatus>("get_mihomo_runtime_status");
}

/** 启动 Mihomo 核心进程；失败时 reject 可读错误字符串（已脱敏） */
export function startMihomo(): Promise<MihomoStatus> {
  return call<MihomoStatus>("start_mihomo");
}

/** 停止 Mihomo 核心进程（幂等） */
export function stopMihomo(): Promise<MihomoStatus> {
  return call<MihomoStatus>("stop_mihomo");
}

/** 读取本次会话的核心日志（已脱敏）与落盘信息；limit 省略时后端默认返回 200 条 */
export function getMihomoLogs(limit = 200): Promise<MihomoLogsReport> {
  return call<MihomoLogsReport>("get_mihomo_logs", { limit });
}

/* ------------------------------ 配置（profile） ------------------------------ */

/** 列出全部配置（不含凭据与完整 URL） */
export function listProfiles(): Promise<ProfileSummary[]> {
  return call<ProfileSummary[]>("list_profiles");
}

/** 重命名配置 */
export function renameProfile(id: string, name: string): Promise<ProfileSummary> {
  return call<ProfileSummary>("rename_profile", { id, name });
}

/** 删除配置（清理源文件、凭据密文；启用中的配置会回退运行配置） */
export function deleteProfile(id: string): Promise<DeletedProfile> {
  return call<DeletedProfile>("delete_profile", { id });
}

/** 导入本地 YAML 文本（内容由前端读取文件后传入，后端校验大小与格式） */
export function importLocalProfile(name: string, content: string): Promise<ProfileSummary> {
  return call<ProfileSummary>("import_local_profile", { name, content });
}

/** 导入远程订阅（完整 URL 仅经 IPC 传给 Rust 并用 DPAPI 加密保存） */
export function importRemoteProfile(
  name: string,
  url: string,
  autoUpdateInterval: number,
): Promise<ProfileSummary> {
  return call<ProfileSummary>("import_remote_profile", {
    name,
    url,
    autoUpdateInterval,
  });
}

/** 启用配置（合并 + 真实 mihomo -t 校验 + 备份替换运行配置） */
export function enableProfile(id: string): Promise<ProfileMutationResult> {
  return call<ProfileMutationResult>("enable_profile", { id });
}

/** 停用配置（若为启用配置，运行配置回退为最小托管配置） */
export function disableProfile(id: string): Promise<ProfileMutationResult> {
  return call<ProfileMutationResult>("disable_profile", { id });
}

/** 立即更新远程订阅（与后台自动更新共用逻辑） */
export function refreshProfile(id: string): Promise<ProfileMutationResult> {
  return call<ProfileMutationResult>("refresh_profile", { id });
}

/** 列出运行配置备份（最新在前，最多 5 份） */
export function listConfigBackups(): Promise<ConfigBackupEntry[]> {
  return call<ConfigBackupEntry[]>("list_config_backups");
}

/** 恢复指定运行配置备份（先校验、再备份当前配置并替换） */
export function restoreConfigBackup(fileName: string): Promise<ConfigRestoreResult> {
  return call<ConfigRestoreResult>("restore_config_backup", { fileName });
}

/* ------------------------------ 代理（proxies） ------------------------------ */

/** 读取运行中核心的真实代理组与节点（核心未运行时 running=false 且不返回任何条目） */
export function getMihomoProxies(): Promise<MihomoProxiesView> {
  return call<MihomoProxiesView>("get_mihomo_proxies");
}

/** 单节点 / 代理组真实延迟测试；测速超时或失败时返回 ok=false 的结果对象 */
export function testProxyDelay(
  name: string,
  url?: string,
  timeoutMs?: number,
): Promise<ProxyDelayResult> {
  return call<ProxyDelayResult>("test_proxy_delay", {
    name,
    url: url ?? null,
    timeoutMs: timeoutMs ?? null,
  });
}

/** 批量真实延迟测试（Rust 侧并发受限，单次最多 200 个节点） */
export function testProxiesDelay(
  names: string[],
  url?: string,
  timeoutMs?: number,
): Promise<ProxyDelayBatchResult> {
  return call<ProxyDelayBatchResult>("test_proxies_delay", {
    names,
    url: url ?? null,
    timeoutMs: timeoutMs ?? null,
  });
}

/** 切换 Selector 组当前节点；返回重新读取后的最新代理视图 */
export function selectProxy(group: string, name: string): Promise<MihomoProxiesView> {
  return call<MihomoProxiesView>("select_proxy", { group, name });
}

/* ------------------------------ 系统代理（system proxy） ------------------------------ */

/** 读取当前用户系统代理与本应用接管状态（只读；不含 AutoConfigURL 原文） */
export function getSystemProxyStatus(): Promise<SystemProxyStatus> {
  return call<SystemProxyStatus>("get_system_proxy_status");
}

/** 启用系统代理（要求核心运行且 Controller 就绪；首次接管先记录原始设置快照） */
export function enableSystemProxy(): Promise<SystemProxyStatus> {
  return call<SystemProxyStatus>("enable_system_proxy");
}

/** 关闭系统代理（仅在注册表仍等于本应用写入值时按原始快照恢复；外部修改不覆盖） */
export function disableSystemProxy(): Promise<SystemProxyStatus> {
  return call<SystemProxyStatus>("disable_system_proxy");
}

/** 放弃系统代理接管（只清除状态文件，不修改当前注册表） */
export function forgetSystemProxyManagement(): Promise<SystemProxyStatus> {
  return call<SystemProxyStatus>("forget_system_proxy_management");
}

/* ------------------------------ 分流规则（rules） ------------------------------ */

/** 读取规则页状态（用户规则、订阅规则、策略建议、核心是否需要重启） */
export function getRulesState(): Promise<RulesState> {
  return call<RulesState>("get_rules_state");
}

/** 新增规则（Rust 侧真实 mihomo -t 校验通过后写入数据库、override.yaml 与运行配置） */
export function createRoutingRule(input: RuleInput): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("create_routing_rule", {
    ruleType: input.ruleType,
    payload: input.payload,
    policy: input.policy,
    enabled: input.enabled,
    noResolve: input.noResolve,
  });
}

/** 编辑规则（校验通过后才提交；失败时保持旧规则与旧运行配置） */
export function updateRoutingRule(
  id: string,
  input: RuleInput,
): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("update_routing_rule", {
    id,
    ruleType: input.ruleType,
    payload: input.payload,
    policy: input.policy,
    enabled: input.enabled,
    noResolve: input.noResolve,
  });
}

/** 删除规则 */
export function deleteRoutingRule(id: string): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("delete_routing_rule", { id });
}

/** 启用 / 停用规则 */
export function setRoutingRuleEnabled(
  id: string,
  enabled: boolean,
): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("set_routing_rule_enabled", { id, enabled });
}

/** 调整规则顺序（必须传入当前全部规则 id；MATCH 仍固定末尾） */
export function reorderRoutingRules(ids: string[]): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("reorder_routing_rules", { ids });
}

/** 批量导入规则（YAML 列表或 Clash 规则行；逐行校验，整批通过后保存） */
export function importRoutingRules(content: string): Promise<RuleImportResult> {
  return call<RuleImportResult>("import_routing_rules", { content });
}

/** 导出已启用规则（按生效顺序生成可重新导入的文本） */
export function exportRoutingRules(): Promise<RuleExportResult> {
  return call<RuleExportResult>("export_routing_rules");
}

/** 使用真实 mihomo -t 校验当前规则合成的运行配置（不修改任何文件） */
export function validateRulesConfig(): Promise<RuleValidationResult> {
  return call<RuleValidationResult>("validate_rules_config");
}

/* ------------------------------ DNS 与 Fake-IP（dns） ------------------------------ */

/** 读取 DNS 覆写状态（来源、表单值、当前启用配置、核心运行 / 是否需要重启） */
export function getDnsState(): Promise<DnsState> {
  return call<DnsState>("get_dns_state");
}

/** 保存 DNS 覆写（Rust 侧校验并经真实 mihomo -t 通过后写入 override.yaml 与运行配置） */
export function saveDnsSettings(settings: DnsSettings): Promise<DnsSaveResult> {
  return call<DnsSaveResult>("save_dns_settings", { settings });
}

/** 关闭 DNS 覆写（仅移除 override.yaml 的 dns 段，保留规则等其它键） */
export function clearDnsOverride(): Promise<DnsSaveResult> {
  return call<DnsSaveResult>("clear_dns_override");
}

/** 对指定域名与记录类型执行真实 DNS 诊断（经核心 DNS；只读配置，不写运行配置 / 数据库） */
export function diagnoseDns(
  domain: string,
  recordType: DnsDiagRecordType,
): Promise<DnsDiagnosisReport> {
  return call<DnsDiagnosisReport>("diagnose_dns", { domain, recordType });
}

/* ------------------------------ 进程分流（process） ------------------------------ */

/** 枚举本机当前运行进程（真实系统进程，去重排序；权限不足时 path 为 null） */
export function listLocalProcesses(): Promise<LocalProcessList> {
  return call<LocalProcessList>("list_local_processes");
}

/** 新增进程规则（Rust 侧校验并经真实 mihomo -t 通过后写入数据库、override.yaml 与运行配置） */
export function createProcessRule(input: ProcessRuleInput): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("create_process_rule", {
    ruleType: input.ruleType,
    processName: input.processName,
    processPath: input.processPath,
    policy: input.policy,
    enabled: input.enabled,
  });
}

/** 编辑进程规则（可修改匹配方式、进程信息、策略与启用状态） */
export function updateProcessRule(
  id: string,
  input: ProcessRuleInput,
): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("update_process_rule", {
    id,
    ruleType: input.ruleType,
    processName: input.processName,
    processPath: input.processPath,
    policy: input.policy,
    enabled: input.enabled,
  });
}

/** 删除进程规则 */
export function deleteProcessRule(id: string): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("delete_process_rule", { id });
}

/** 启用 / 停用进程规则 */
export function setProcessRuleEnabled(
  id: string,
  enabled: boolean,
): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("set_process_rule_enabled", { id, enabled });
}

/** 调整进程规则顺序（必须传入当前全部进程规则 id） */
export function reorderProcessRules(ids: string[]): Promise<RuleChangeResult> {
  return call<RuleChangeResult>("reorder_process_rules", { ids });
}

/* ------------------------------ TUN 模式（tun） ------------------------------ */

/** 查询 TUN 配置意向、核心 / 提权状态、适配器与默认路由、Wintun 检查与恢复提示 */
export function getTunState(): Promise<TunState> {
  return call<TunState>("get_tun_state");
}

/** 启用 TUN 模式（请求管理员授权的最小权限提权启动；失败回滚并返回修复指引） */
export function enableTun(): Promise<TunState> {
  return call<TunState>("enable_tun");
}

/** 关闭 TUN 模式（移除配置、停止提权核心并恢复普通核心） */
export function disableTun(): Promise<TunState> {
  return call<TunState>("disable_tun");
}

/* ------------------------------ 基础设置（basic） ------------------------------ */

/** 查询关闭行为、当前用户 Run 开机启动真实状态、本次启动信息与支持的启动参数 */
export function getBasicSettingsState(): Promise<BasicSettingsState> {
  return call<BasicSettingsState>("get_basic_settings_state");
}

/** 保存关闭行为（SQLite 持久化并即时更新窗口关闭行为） */
export function saveBasicSettings(settings: BasicSettings): Promise<BasicSettingsState> {
  return call<BasicSettingsState>("save_basic_settings", { settings });
}

/** 启用 / 修复 / 关闭当前用户开机启动（写删 HKCU Run 注册表值并回读校验） */
export function setAutostartEnabled(enabled: boolean): Promise<BasicSettingsState> {
  return call<BasicSettingsState>("set_autostart_enabled", { enabled });
}

/* ------------------------------ 数据与维护（maintenance，P3-007-A） ------------------------------ */

/** 查询数据目录、当前配置摘要与本地配置备份版本列表（只读） */
export function getMaintenanceState(): Promise<MaintenanceState> {
  return call<MaintenanceState>("get_maintenance_state");
}

/** 创建一份本地配置备份版本（含配置原文与节点信息，不含订阅 URL 与凭据；保留最近 10 份） */
export function createConfigBackup(): Promise<ConfigBackupCreateResult> {
  return call<ConfigBackupCreateResult>("create_config_backup");
}

/** 导出指定本地版本（只读，不修改版本文件、不新增版本） */
export function exportConfigBackup(fileName: string): Promise<ConfigBackupExport> {
  return call<ConfigBackupExport>("export_config_backup", { fileName });
}

/** 删除指定本地版本（备份包与元数据） */
export function deleteConfigBackup(fileName: string): Promise<MaintenanceState> {
  return call<MaintenanceState>("delete_config_backup", { fileName });
}

/** 生成脱敏诊断信息文本（只读、不落盘） */
export function exportDiagnostics(): Promise<DiagnosticsExport> {
  return call<DiagnosticsExport>("export_diagnostics");
}

/** 从本地版本或备份文件恢复配置（整体替换 / 合并；恢复前自动创建快照并经真实 mihomo -t 校验） */
export function restoreConfigFromBackup(
  request: RestoreConfigRequest,
): Promise<ConfigRestoreOutcome> {
  return call<ConfigRestoreOutcome>("restore_config_from_backup", { request });
}

/** 分级重置应用数据：`config` 清空配置数据 / `all` 清空全部应用数据（先停止核心并恢复系统代理） */
export function resetAppData(scope: ResetScope): Promise<AppResetResult> {
  return call<AppResetResult>("reset_app_data", { scope });
}


/* ------------------------------ 链式代理（chains，P4-001） ------------------------------ */

/** 查询链路列表、可选节点与核心 / 重启状态（只读） */
export function getChainsState(): Promise<ChainState> {
  return call<ChainState>("get_chains_state");
}

/** 新增链路（先经真实 mihomo -t 校验后写入数据库并替换运行配置） */
export function createChain(input: ChainInput): Promise<ChainChangeResult> {
  return call<ChainChangeResult>("create_chain", {
    name: input.name,
    hops: input.hops,
    exitNode: input.exitNode,
    enabled: input.enabled,
  });
}

/** 编辑链路（名称、上游顺序、出口节点、启用状态） */
export function updateChain(id: string, input: ChainInput): Promise<ChainChangeResult> {
  return call<ChainChangeResult>("update_chain", {
    id,
    name: input.name,
    hops: input.hops,
    exitNode: input.exitNode,
    enabled: input.enabled,
  });
}

/** 删除链路 */
export function deleteChain(id: string): Promise<ChainChangeResult> {
  return call<ChainChangeResult>("delete_chain", { id });
}

/** 启用 / 停用链路 */
export function setChainEnabled(id: string, enabled: boolean): Promise<ChainChangeResult> {
  return call<ChainChangeResult>("set_chain_enabled", { id, enabled });
}

/** 对指定链路执行真实诊断（逐跳 TCP / 前缀 HTTP / DNS / TLS / 出口 IP，独立临时核心） */
export function diagnoseChain(chainId: string): Promise<ChainDiagnosis> {
  return call<ChainDiagnosis>("diagnose_chain", { chainId });
}

/** 检测当前出口 IP（核心就绪时经核心混合端口，否则直连并标注） */
export function detectExitIp(): Promise<ExitIpReport> {
  return call<ExitIpReport>("detect_exit_ip");
}

/* ------------------------------ 连接监控（connections，P4-004） ------------------------------ */

/** 查询运行中核心的实时连接列表与累计流量（只读；核心未运行 / 未就绪时返回可读状态） */
export function getConnectionsState(): Promise<ConnectionsState> {
  return call<ConnectionsState>("get_connections_state");
}

/** 关闭指定活跃连接（经核心 `DELETE /connections/{id}`，仅关闭该连接） */
export async function closeConnection(id: string): Promise<void> {
  await call<null>("close_connection", { id });
}

/* ------------------------------ 流量统计（traffic，P4-005） ------------------------------ */

/** 查询流量统计状态：实时上下行速率、本次核心累计、今日累计与最近 30 分钟汇总（只读） */
export function getTrafficState(): Promise<TrafficState> {
  return call<TrafficState>("get_traffic_state");
}

/* ------------------------------ 自动更新（update，P5-003） ------------------------------ */

/** 查询应用与核心更新状态（只读） */
export function getUpdateState(): Promise<UpdateState> {
  return call<UpdateState>("get_update_state");
}

/** 保存更新设置（更新端点与启动自动检查） */
export function saveUpdateSettings(settings: UpdateSettings): Promise<UpdateState> {
  return call<UpdateState>("save_update_settings", { settings });
}

/** 检查应用与核心更新（获取并验证签名清单） */
export function checkUpdates(): Promise<UpdateState> {
  return call<UpdateState>("check_updates");
}

/** 下载应用更新包并校验（大小 / SHA-256 / 签名） */
export function downloadAppUpdate(): Promise<UpdateState> {
  return call<UpdateState>("download_app_update");
}

/** 安装已校验的应用更新（启动安装程序并退出重启） */
export function installAppUpdate(): Promise<UpdateState> {
  return call<UpdateState>("install_app_update");
}

/** 下载核心更新（镜像回退 + SHA-256 + 版本探测 + 替换 / 回滚） */
export function downloadCoreUpdate(): Promise<UpdateState> {
  return call<UpdateState>("download_core_update");
}

/** 读取崩溃日志报告（只读；`limit` 默认 50，最大 200） */
export function getCrashLogReport(limit?: number): Promise<CrashLogReport> {
  return call<CrashLogReport>(
    "get_crash_log_report",
    limit == null ? undefined : { limit },
  );
}

/** 上报 WebView 前端未捕获错误（脱敏、去重、会话限流后写入崩溃日志） */
export function reportFrontendCrash(
  report: FrontendCrashReport,
): Promise<FrontendCrashAck> {
  return call<FrontendCrashAck>("report_frontend_crash", { report });
}

/** 清空崩溃日志（当前文件与轮转备份），返回清空后的报告 */
export function clearCrashLog(): Promise<CrashLogReport> {
  return call<CrashLogReport>("clear_crash_log");
}
