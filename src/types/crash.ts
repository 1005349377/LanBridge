/** 崩溃与稳定性记录类型（对应 Rust `models/crash.rs`，P5-004） */

/** 单条崩溃 / 稳定性记录（`logs/crash.log` 一行） */
export interface CrashRecord {
  /** 记录时间（Unix 毫秒） */
  timestampMs: number;
  /** 应用版本 */
  appVersion: string;
  /** 类型：rust_panic / startup_failure / core_unexpected_exit / frontend_error /
   * frontend_rejection / frontend_render_error / frontend_bootstrap_error 等 */
  kind: string;
  /** 来源：rust / core / webview */
  source: string;
  /** 单行脱敏摘要 */
  summary: string;
  /** 位置（源码位置或 WebView 脚本来源:行:列） */
  location: string | null;
  /** 脱敏详情（异常栈 / 退出前日志片段，多行） */
  detail: string | null;
}

/** 崩溃日志只读报告（`get_crash_log_report` / `clear_crash_log` 返回值） */
export interface CrashLogReport {
  /** 崩溃日志文件路径（`<app_data>/logs/crash.log`） */
  filePath: string;
  /** 当前日志文件字节数 */
  fileSizeBytes: number;
  /** 轮转备份字节数 */
  backupSizeBytes: number;
  /** 单文件大小上限（字节） */
  maxFileBytes: number;
  /** 保留的轮转备份份数 */
  maxBackups: number;
  /** 记录总数（含未展示的更早记录） */
  totalEntries: number;
  /** 最近记录（按时间倒序，最多请求的 limit 条） */
  entries: CrashRecord[];
  /** 是否还有更早记录未包含在 entries 中 */
  truncated: boolean;
  /** 无法解析的损坏行数 */
  invalidLines: number;
  /** 读取错误（无错误时为 null） */
  readError: string | null;
  /** 本次读取时间（Unix 毫秒） */
  updatedAtMs: number;
}

/** 前端上报的错误类型 */
export type FrontendCrashKind =
  | "error"
  | "unhandled_rejection"
  | "render_error"
  | "bootstrap_error";

/** WebView 前端上报的未捕获错误（`report_frontend_crash` 入参） */
export interface FrontendCrashReport {
  kind: FrontendCrashKind;
  message: string;
  stack?: string | null;
  source?: string | null;
  line?: number | null;
  column?: number | null;
}

/** 前端错误上报回执 */
export interface FrontendCrashAck {
  /** 是否已写入崩溃日志（重复 / 超限 / 空消息时为 false） */
  recorded: boolean;
  /** 未写入时的原因 */
  reason: string | null;
}
