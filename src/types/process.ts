/**
 * 进程分流相关类型，与 Rust `models/process.rs` 序列化结构一一对应（P3-003）。
 * 进程规则保存在 SQLite `process_rules`，在用户普通规则之前生效；本机进程来自真实系统枚举。
 */

export type ProcessMatchType = "PROCESS-NAME" | "PROCESS-PATH";

export interface ProcessRule {
  id: string;
  ruleType: ProcessMatchType;
  /** 进程名（如 node.exe）；PROCESS-PATH 规则中仅作展示，可为空字符串 */
  processName: string;
  /** 进程完整 Windows 路径；PROCESS-NAME 规则中仅作展示，可为空字符串 */
  processPath: string;
  policy: string;
  enabled: boolean;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
}

/** 本机当前运行进程（按进程名 + 路径去重） */
export interface LocalProcess {
  name: string;
  /** 完整路径；受保护进程或权限不足时为 null（仅可按进程名匹配） */
  path: string | null;
  pid: number;
}

export interface LocalProcessList {
  processes: LocalProcess[];
  scannedAtMs: number;
}

export interface ProcessRuleInput {
  ruleType: ProcessMatchType;
  processName: string;
  processPath: string;
  policy: string;
  enabled: boolean;
}
