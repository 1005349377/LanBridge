/**
 * 链式代理（Chains）相关类型，与 Rust `models/chain.rs` 的序列化结构一一对应（P4-001）。
 * 链路 = 有序上游节点（至少 1 个）+ 出口节点；运行配置中会派生节点（dialer-proxy）与
 * `select` 链代理组 `链式代理 · <名称>`，可在规则页作为策略选用。
 */

export interface ChainProxyOption {
  name: string;
  kind: string;
}

export interface ChainView {
  id: string;
  name: string;
  enabled: boolean;
  /** 上游节点（从近到远） */
  hops: string[];
  exitNode: string;
  /** 对应链代理组名称（`链式代理 · <名称>`） */
  groupName: string;
  /** 当前是否真实写入运行配置（启用、引用完整且无名称冲突） */
  effective: boolean;
  /** 启用但被跳过时的原因 */
  warning: string | null;
  /** 当前缺失的引用节点 */
  missingRefs: string[];
  createdAt: number;
  updatedAt: number;
}

/** 当前版本无法解析、已跳过并保留原数据的链路（P5-005 兼容层：由更新版本写入） */
export interface UnsupportedChainView {
  id: string;
  name: string;
  /** 原始 config_json 中声明的定义版本（无法读取时为 null） */
  version: number | null;
  /** 面向界面的说明（不含原始 JSON 或节点名称） */
  reason: string;
}

export interface ChainState {
  chains: ChainView[];
  /** 当前版本无法解析、已跳过并保留原数据的链路（正常为空数组） */
  unsupportedChains: UnsupportedChainView[];
  /** 当前启用配置中可选的节点（名称 + 协议类型） */
  availableProxies: ChainProxyOption[];
  activeProfileName: string | null;
  coreRunning: boolean;
  /** 核心运行中且运行配置与期望不一致：需重启核心生效 */
  restartRequired: boolean;
  chainLimit: number;
  maxHops: number;
  updatedAtMs: number;
}

export interface ChainChangeResult {
  state: ChainState;
  /** 本次操作是否已替换 mihomo/config.yaml（真实 mihomo -t 校验并备份旧配置） */
  runtimeConfigChanged: boolean;
  restartRequired: boolean;
}

export interface ChainInput {
  name: string;
  hops: string[];
  exitNode: string;
  enabled: boolean;
}

/* ------------------------- 链路诊断与出口 IP（P4-002） ------------------------- */

/** 诊断单步结果（TCP 直连 / 前缀路径 HTTP 探测等） */
export interface ChainDiagStep {
  ok: boolean;
  /** 耗时（毫秒）；失败且未得到响应时为 null */
  latencyMs: number | null;
  /** HTTP 状态码（得到响应时） */
  status: number | null;
  /** 失败原因（已脱敏） */
  error: string | null;
}

export type ChainDiagHopRole = "upstream" | "exit";

/** 单跳诊断：直连 TCP + 经此前缀的 HTTP 探测 */
export interface ChainDiagHop {
  /** 从 1 开始的跳序号（出口为 hops.length + 1） */
  index: number;
  role: ChainDiagHopRole;
  node: string;
  derivedName: string;
  kind: string | null;
  server: string | null;
  port: number | null;
  tcp: ChainDiagStep;
  path: ChainDiagStep;
}

export interface ChainDiagDns {
  ok: boolean;
  query: string;
  recordType: string;
  latencyMs: number | null;
  answers: string[];
  error: string | null;
}

export interface ChainDiagTls {
  ok: boolean;
  target: string;
  status: number | null;
  latencyMs: number | null;
  error: string | null;
}

export interface ChainDiagIpProbe {
  ok: boolean;
  ip: string | null;
  latencyMs: number | null;
  /** 成功返回 IP 的回显端点主机名 */
  target: string | null;
  error: string | null;
}

export interface ChainDiagExitIp {
  viaChain: ChainDiagIpProbe;
  direct: ChainDiagIpProbe;
  differs: boolean;
}

export type ChainDiagLogLevel = "info" | "warn" | "error";

export interface ChainDiagLogEntry {
  timeMs: number;
  level: ChainDiagLogLevel;
  message: string;
}

/** `diagnose_chain` 返回的完整诊断结果 */
export interface ChainDiagnosis {
  chainId: string;
  chainName: string;
  groupName: string;
  checkedAtMs: number;
  durationMs: number;
  ok: boolean;
  summary: string;
  hops: ChainDiagHop[];
  dns: ChainDiagDns;
  tls: ChainDiagTls;
  exitIp: ChainDiagExitIp;
  logs: ChainDiagLogEntry[];
}

/** `detect_exit_ip` 返回的当前出口 IP 检测结果 */
export interface ExitIpReport {
  ip: string | null;
  /** `core`：经运行中核心混合端口；`direct`：核心未运行 / 未就绪时直连检测 */
  source: "core" | "direct";
  target: string | null;
  latencyMs: number | null;
  checkedAtMs: number;
  message: string | null;
}
