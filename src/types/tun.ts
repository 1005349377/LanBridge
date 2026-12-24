/** Wintun 依赖检查结果（对应 Rust `WintunStatus`，P3-004） */
export interface WintunStatus {
  /** 是否检测到系统驱动文件 `System32\drivers\wintun.sys` */
  driverInstalled: boolean;
  /** 驱动文件路径（未检测到时为 null） */
  driverPath: string | null;
  /** 面向用户的说明（已脱敏） */
  message: string;
}

/** TUN 模式状态（对应 Rust `TunState`，P3-004） */
export interface TunState {
  /** 当前平台是否支持 TUN（仅 Windows x64 为 true） */
  platformSupported: boolean;
  /** 覆写层是否启用了 `tun` 段（用户开关意向） */
  configured: boolean;
  /** TUN 是否真实生效（提权核心 + 适配器 + 默认路由全部就绪） */
  active: boolean;
  /** 核心进程是否存活 */
  coreRunning: boolean;
  /** 核心是否由提权 helper 托管 */
  coreElevated: boolean;
  /** 是否检测到 TUN 适配器（别名 `LanBridge`） */
  adapterPresent: boolean;
  /** 适配器接口索引（存在时） */
  adapterIfIndex: number | null;
  /** 是否存在指向 TUN 适配器的 IPv4 默认路由 */
  routeActive: boolean;
  /** 是否检测到残留的 TUN 适配器 / 默认路由 */
  residualDetected: boolean;
  /** 当前 UI 进程是否具备管理员权限 */
  uiElevated: boolean;
  /** 是否可通过明确授权（UAC）请求提权 */
  canRequestElevation: boolean;
  /** 适配器别名 */
  deviceName: string;
  /** TUN 协议栈 */
  stack: string;
  /** DNS 劫持配置 */
  dnsHijack: string[];
  /** 核心二进制是否可用 */
  coreAvailable: boolean;
  /** Wintun 依赖检查 */
  wintun: WintunStatus;
  /** 启动时清理上次异常退出遗留 TUN 配置的恢复提示 */
  recoveryNotice: string | null;
  /** 状态说明、警告或修复指引 */
  message: string | null;
  /** 本次查询时间（Unix 毫秒） */
  updatedAtMs: number;
}
