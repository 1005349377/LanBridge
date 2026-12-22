/** Rust 后端返回的应用信息（对应 `get_app_info` 命令） */
export interface AppInfo {
  name: string;
  version: string;
  phase: string;
  os: string;
  arch: string;
  debug: boolean;
}

/** Rust 后端健康检查结果（对应 `get_backend_health` 命令） */
export interface BackendHealth {
  status: "ok";
  service: string;
  uptimeSecs: number;
}

export type ThemeMode = "dark" | "light";
