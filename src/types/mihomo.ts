/** Mihomo 核心二进制检测状态（对应 Rust `MihomoCoreStatus`） */
export type MihomoCoreStatus =
  | "ready"
  | "missing"
  | "checksum_mismatch"
  | "version_mismatch"
  | "probe_failed";

/** Rust 后端返回的核心二进制信息（对应 `get_mihomo_core_info` 命令） */
export interface MihomoCoreInfo {
  status: MihomoCoreStatus;
  available: boolean;
  expectedVersion: string;
  version: string | null;
  versionLine: string | null;
  tags: string | null;
  path: string | null;
  binarySizeBytes: number | null;
  sha256: string | null;
  checksumOk: boolean;
  sourceUrl: string;
  message: string | null;
}

/** Mihomo 端口配置（对应 Rust `MihomoPorts`） */
export interface MihomoPorts {
  http: number;
  socks: number;
  mixed: number;
  controller: number;
}

/** 最近一次 Mihomo 进程退出记录（对应 Rust `MihomoExitInfo`，不含 Secret） */
export interface MihomoExitInfo {
  /** 退出被记录的时间（Unix 毫秒） */
  timestampMs: number;
  /** 退出码；被系统强制终止且无退出码时为 null */
  exitCode: number | null;
  /** true = 意外退出（崩溃、被外部结束等）；false = 用户手动停止 */
  unexpected: boolean;
  /** 已脱敏的可读说明 */
  message: string;
  /** 退出前后若干条脱敏日志片段 */
  recentLogs: string[];
}

/** Mihomo 进程当前状态（对应 `get_mihomo_status` 命令） */
export interface MihomoStatus {
  running: boolean;
  pid: number | null;
  startedAtMs: number | null;
  uptimeSecs: number | null;
  workingDir: string | null;
  configPath: string | null;
  controllerListen: string;
  lastExit: MihomoExitInfo | null;
}

/** Controller `/configs` 的白名单运行配置子集（不含 Secret） */
export interface MihomoRuntimeConfig {
  port: number;
  socksPort: number;
  mixedPort: number;
  allowLan: boolean;
  bindAddress: string;
  mode: string;
  logLevel: string;
  ipv6: boolean;
}

/** 核心真实运行状态（对应 `get_mihomo_runtime_status` 命令） */
export interface MihomoRuntimeStatus {
  processRunning: boolean;
  ready: boolean;
  controllerReachable: boolean;
  pid: number | null;
  uptimeSecs: number | null;
  controllerListen: string;
  version: string | null;
  meta: boolean | null;
  versionMatchesExpected: boolean | null;
  config: MihomoRuntimeConfig | null;
  checkedAtMs: number;
  message: string | null;
}

/** 核心日志来源流 */
export type MihomoLogStream = "stdout" | "stderr";

/** 单条已脱敏核心日志（对应 Rust `MihomoLogEntry`） */
export interface MihomoLogEntry {
  seq: number;
  timestampMs: number;
  stream: MihomoLogStream;
  message: string;
}

/** 核心日志查询结果（对应 `get_mihomo_logs` 命令） */
export interface MihomoLogsReport {
  entries: MihomoLogEntry[];
  totalBuffered: number;
  limit: number;
  logFilePath: string | null;
  logFileSizeBytes: number | null;
  logFileError: string | null;
  capturedAtMs: number;
}
