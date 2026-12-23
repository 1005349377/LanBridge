/** Windows 系统代理当前状态（对应 Rust `SystemProxyStatus`，P2-004） */
export interface SystemProxyStatus {
  /** 当前平台是否支持系统代理管理（Windows 为 true） */
  platformSupported: boolean;
  /** 是否存在本应用写入的接管状态文件（含冲突 / 损坏状态文件） */
  managedByApp: boolean;
  /** 当前注册表 `ProxyEnable` 是否启用 */
  enabled: boolean;
  /** 当前注册表是否仍等于本应用上次写入的接管值 */
  appliedActive: boolean;
  /** 当前注册表 `ProxyServer` 原值（Rust 侧已截断、脱敏） */
  currentProxyServer: string | null;
  /** 本应用上次应用的地址（`127.0.0.1:<mixed>`） */
  appliedAddress: string | null;
  /** 上次启用系统代理的时间（Unix 毫秒） */
  appliedAtMs: number | null;
  /** 原始设置快照采集时间（Unix 毫秒） */
  snapshotAtMs: number | null;
  /** 检测到外部修改或状态文件损坏；此时不自动覆盖当前系统设置 */
  conflict: boolean;
  /** 当前注册表是否存在 `AutoConfigURL`（PAC）；不返回原文 */
  hasAutoConfigUrl: boolean;
  /** 原始 PAC 在接管期间被临时清空 */
  disabledAutoConfig: boolean;
  /** 核心 Controller 是否已就绪 */
  coreReady: boolean;
  /** 核心进程是否存活 */
  coreRunning: boolean;
  /** 当前是否可执行「启用系统代理」 */
  canEnable: boolean;
  /** 当前是否可执行「关闭系统代理」 */
  canDisable: boolean;
  /** 状态说明或冲突 / 警告提示（已脱敏） */
  message: string | null;
}
