import type { ProcessRule } from "@/types/process";

/**
 * 分流规则（Rules）相关类型，与 Rust `models/rule.rs` 的序列化结构一一对应（P3-001 / P3-003）。
 * 规则类型字符串与 Mihomo 规则语法一致；策略建议来自运行配置中的真实代理组 / 节点 / 内置策略。
 * `processRules` 为进程规则（保存在 `process_rules`，在普通规则之前生效）。
 */

export type RuleType =
  | "DOMAIN"
  | "DOMAIN-SUFFIX"
  | "DOMAIN-KEYWORD"
  | "IP-CIDR"
  | "IP-CIDR6"
  | "GEOIP"
  | "PROCESS-NAME"
  | "PROCESS-PATH"
  | "MATCH";

export interface RoutingRule {
  id: string;
  ruleType: RuleType;
  /** MATCH 规则的 payload 恒为空字符串 */
  payload: string;
  policy: string;
  enabled: boolean;
  /** 是否追加 no-resolve（仅 IP-CIDR / IP-CIDR6 / GEOIP 可为 true） */
  noResolve: boolean;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
}

export interface RulesState {
  /** 全部用户普通规则（已按生效顺序排序：普通规则在前，MATCH 兜底在最后） */
  rules: RoutingRule[];
  /** 全部进程规则（在普通规则之前生效，按 sortOrder 排序） */
  processRules: ProcessRule[];
  /** 当前启用配置中的订阅规则（只读） */
  subscriptionRules: string[];
  /** 策略建议：真实代理组 / 节点名称 + 内置策略 */
  policyOptions: string[];
  /** 当前启用配置名称；未启用配置时为 null */
  activeProfileName: string | null;
  coreRunning: boolean;
  /** 核心运行中且配置在启动后变更 / 与期望不一致：需要重启核心 */
  restartRequired: boolean;
  /** 合并后运行配置的 find-process-mode（缺省 strict；off 时进程规则不生效） */
  processFindMode: string;
  /** 进程规则数量上限（含禁用规则） */
  processRuleLimit: number;
  updatedAtMs: number;
}

export interface RuleChangeResult {
  state: RulesState;
  /** 本次操作是否已替换 mihomo/config.yaml（通过真实 mihomo -t 校验并备份旧配置） */
  runtimeConfigChanged: boolean;
  restartRequired: boolean;
}

export interface RuleImportResult {
  state: RulesState;
  runtimeConfigChanged: boolean;
  restartRequired: boolean;
  imported: number;
  skipped: number;
}

export interface RuleExportResult {
  content: string;
  ruleCount: number;
  exportedAtMs: number;
}

export interface RuleValidationResult {
  valid: boolean;
  message: string | null;
  checkedAtMs: number;
}

export interface RuleInput {
  ruleType: RuleType;
  payload: string;
  policy: string;
  enabled: boolean;
  noResolve: boolean;
}
