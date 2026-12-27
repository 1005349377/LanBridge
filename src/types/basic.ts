/** 基础设置类型（对应 Rust `models/basic.rs`，P3-005） */

/** 关闭主窗口时的行为（minimize_to_tray：隐藏到系统托盘，托盘不可用时实际按 minimize 处理） */
export type CloseBehavior = "exit" | "minimize" | "minimize_to_tray";

/** 当前用户 Run 注册表开机启动状态 */
export interface AutostartStatus {
  /** 当前平台是否支持开机启动（仅 Windows 为 true） */
  supported: boolean;
  /** 注册表中是否存在本应用的开机启动值 */
  enabled: boolean;
  /** 注册表值是否与「当前程序路径 + --autostart」一致 */
  matchesCurrent: boolean;
  /** 存在开机启动值但指向其他路径 / 参数（需要修复） */
  stale: boolean;
  /** 任务管理器「启动应用」（StartupApproved\Run）是否已禁用本启动项 */
  startupApprovedDisabled: boolean;
  /** 写入的注册表值名称 */
  valueName: string;
  /** 注册表位置（展示文本） */
  registryKey: string;
  /** 注册表中当前值（不存在时为 null） */
  entryCommand: string | null;
  /** 期望写入的启动命令 */
  expectedCommand: string;
  /** 当前运行程序完整路径 */
  currentExe: string;
  /** 开机启动参数 */
  startupArg: string;
  /** 读取注册表失败时的可读错误 */
  error: string | null;
}

/** 支持的启动参数说明 */
export interface StartupArgInfo {
  flag: string;
  description: string;
}

/** 本次进程启动信息 */
export interface LaunchInfo {
  /** 是否由开机启动拉起 */
  launchedViaAutostart: boolean;
  /** 启动时是否最小化主窗口 */
  startedMinimized: boolean;
  /** 本次识别到的业务启动参数 */
  launchFlags: string[];
}

/** 基础设置状态（get_basic_settings_state / 保存 / 切换开机启动的共同返回值） */
export interface BasicSettingsState {
  closeBehavior: CloseBehavior;
  autostart: AutostartStatus;
  launch: LaunchInfo;
  startupArgs: StartupArgInfo[];
  /** 系统托盘是否已就绪（Windows 且托盘图标创建成功） */
  trayAvailable: boolean;
  /** 状态说明或警告 */
  message: string | null;
  /** 本次查询时间（Unix 毫秒） */
  updatedAtMs: number;
}

/** 可保存的基础设置 */
export interface BasicSettings {
  closeBehavior: CloseBehavior;
}
