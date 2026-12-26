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

export interface ChainState {
  chains: ChainView[];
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
