/** 数据与维护类型（对应 Rust `models/maintenance.rs`，P3-007-A） */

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
