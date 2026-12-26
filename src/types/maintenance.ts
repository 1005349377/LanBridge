/** 数据与维护类型（对应 Rust `models/maintenance.rs`，P3-007-A / P3-007-B） */

/** 配置备份包内容摘要 */
export interface ConfigSummary {
  /** 配置（profile）数量 */
  profileCount: number;
  /** 用户普通路由规则数量 */
  routingRuleCount: number;
  /** 进程规则数量 */
  processRuleCount: number;
  /** custom/override.yaml 是否存在 */
  overridePresent: boolean;
  /** source.yaml 原文缺失 / 不可读的配置数量 */
  missingSourceCount: number;
}

/** 本地配置备份版本条目 */
export interface ConfigVersionEntry {
  /** 备份包文件名 config-version-<毫秒>.json */
  fileName: string;
  /** 版本创建时间（Unix 毫秒） */
  createdAtMs: number;
  /** 备份包字节数 */
  sizeBytes: number;
  /** 创建时的应用版本 */
  appVersion: string;
  /** 内容摘要 */
  summary: ConfigSummary;
}

/** 数据与维护状态 */
export interface MaintenanceState {
  /** 应用数据目录 */
  appDataDir: string;
  /** 配置版本目录（<app_data>/backups/config-versions） */
  configVersionDir: string;
  /** 本地配置版本保留上限（10） */
  maxConfigVersions: number;
  /** 单个配置备份包大小上限（字节，32 MiB） */
  maxConfigBackupBytes: number;
  /** 当前配置摘要 */
  currentSummary: ConfigSummary;
  /** 本地版本列表（最新在前） */
  versions: ConfigVersionEntry[];
  /** 本次查询时间（Unix 毫秒） */
  updatedAtMs: number;
}

/** 创建配置备份版本的结果 */
export interface ConfigBackupCreateResult {
  version: ConfigVersionEntry;
  state: MaintenanceState;
}

/** 导出本地配置备份版本的结果（只读，不修改磁盘） */
export interface ConfigBackupExport {
  /** 本地版本文件名 */
  fileName: string;
  /** 建议下载文件名 lanbridge-config-backup-<UTC>.json */
  downloadName: string;
  /** 备份包完整 JSON 文本（含配置原文与节点信息，不含订阅 URL 与凭据） */
  content: string;
  sizeBytes: number;
  createdAtMs: number;
  summary: ConfigSummary;
}

/** 诊断信息导出结果（纯文本，只读生成、不落盘） */
export interface DiagnosticsExport {
  /** 建议下载文件名 lanbridge-diagnostics-<UTC>.txt */
  fileName: string;
  /** 完整诊断文本（已脱敏） */
  content: string;
  byteSize: number;
  lineCount: number;
  generatedAtMs: number;
}

/** 配置恢复方式（P3-007-B） */
export type RestoreMode = "replace" | "merge";

/** 配置恢复请求（`restore_config_from_backup`） */
export interface RestoreConfigRequest {
  /** 来源类型：本地版本 `version` 或上传 / 粘贴的备份文件文本 `file` */
  sourceKind: "version" | "file";
  /** `version` 为版本文件名；`file` 为展示用文件名（可选） */
  fileName?: string | null;
  /** `file` 来源的备份 JSON 文本（`version` 来源忽略） */
  content?: string | null;
  /** 恢复方式：整体替换 `replace` 或合并 `merge` */
  mode: RestoreMode;
}

/** 配置恢复结果（`restore_config_from_backup` 返回值） */
export interface ConfigRestoreOutcome {
  /** 来源标签（版本文件名或上传文件名） */
  sourceLabel: string;
  /** 实际使用的恢复方式 */
  mode: RestoreMode;
  /** 恢复前自动创建的当前配置快照（pre_restore，计入本地版本） */
  snapshot: ConfigVersionEntry;
  /** 恢复后的当前配置摘要 */
  summary: ConfigSummary;
  /** 恢复提示（凭据不可恢复 / 原文缺失 / TUN 段移除等） */
  warnings: string[];
  /** 运行配置（mihomo/config.yaml）是否发生变化 */
  runtimeConfigChanged: boolean;
  /** 核心运行中且运行配置发生变化：需要重启核心后生效（不会自动重启） */
  restartRequired: boolean;
  /** 恢复后的最新维护状态 */
  state: MaintenanceState;
  /** 恢复完成时间（Unix 毫秒） */
  restoredAtMs: number;
}

/** 重置范围：`config` 清空配置数据 / `all` 清空全部应用数据 */
export type ResetScope = "config" | "all";

/** 应用数据重置结果（`reset_app_data` 返回值） */
export interface AppResetResult {
  scope: ResetScope;
  /** 重置前自动创建的配置快照（仅 `config`；`all` 不创建快照，为 null） */
  snapshot: ConfigVersionEntry | null;
  /** 重置前核心是否在运行并被停止 */
  coreStopped: boolean;
  /** 重置后的最新维护状态 */
  state: MaintenanceState;
  /** 提示 / 警告（如系统代理冲突未覆盖、文件清理失败） */
  warnings: string[];
  /** 完成时间（Unix 毫秒） */
  completedAtMs: number;
}
