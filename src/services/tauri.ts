import { invoke } from "@tauri-apps/api/core";
import type { AppInfo, BackendHealth } from "@/types/app";
import type { MihomoCoreInfo } from "@/types/mihomo";

/**
 * 前端访问 Rust 后端的唯一入口。
 * 约定：前端不得绕过 Rust 直接访问 Mihomo Controller 或系统能力，
 * 所有 IPC 命令都在 Rust 侧白名单注册（见 src-tauri/src/commands）。
 */

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error("当前处于浏览器环境，未连接 Tauri 桌面后端");
  }
  return invoke<T>(command, args);
}

export function getAppInfo(): Promise<AppInfo> {
  return call<AppInfo>("get_app_info");
}

export function getBackendHealth(): Promise<BackendHealth> {
  return call<BackendHealth>("get_backend_health");
}

/** 读取 Mihomo Sidecar 二进制的真实校验与版本探测结果 */
export function getMihomoCoreInfo(): Promise<MihomoCoreInfo> {
  return call<MihomoCoreInfo>("get_mihomo_core_info");
}
