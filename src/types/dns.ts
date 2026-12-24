/**
 * DNS 与 Fake-IP 设置相关类型，与 Rust `models/dns.rs` 的序列化结构一一对应（P3-002）。
 * 设置保存在 `custom/override.yaml` 的 `dns` 段；`overrideEnabled=false` 时 `settings` 仅为默认表单值。
 */

export type DnsEnhancedMode = "fake-ip" | "redir-host" | "normal";

/** `nameserver-policy` 单条策略：域名模式 → DNS 服务器列表 */
export interface DnsPolicyEntry {
  domain: string;
  servers: string[];
}

export interface DnsSettings {
  enhancedMode: DnsEnhancedMode;
  /** 仅允许回环监听 `127.0.0.1:<端口>` */
  listen: string;
  ipv6: boolean;
  defaultNameserver: string[];
  nameserver: string[];
  fallback: string[];
  fakeIpRange: string;
  fakeIpFilter: string[];
  nameserverPolicy: DnsPolicyEntry[];
}

export interface DnsState {
  /** `override.yaml` 是否启用了 `dns` 覆写段 */
  overrideEnabled: boolean;
  /** 当前覆写设置；未启用覆写时为默认表单值 */
  settings: DnsSettings;
  /** 当前启用配置名称；未启用配置时为 null */
  activeProfileName: string | null;
  /** 当前启用配置的订阅原文是否自带 `dns` 键 */
  subscriptionDnsPresent: boolean;
  coreRunning: boolean;
  /** 核心运行中且当前运行配置尚未加载最新 DNS 设置：需要重启核心 */
  restartRequired: boolean;
  updatedAtMs: number;
}

export interface DnsSaveResult {
  state: DnsState;
  /** 本次操作是否替换了 mihomo/config.yaml */
  runtimeConfigChanged: boolean;
  restartRequired: boolean;
}
