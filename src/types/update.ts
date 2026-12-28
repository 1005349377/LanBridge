/** 应用与核心自动更新状态（对应 `src-tauri/src/models/update.rs`，P5-003） */

export type UpdatePhase =
  | "idle"
  | "checking"
  | "up_to_date"
  | "available"
  | "downloading"
  | "verifying"
  | "ready"
  | "installing"
  | "updated"
  | "error";

export interface UpdateProgress {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  /** 核心更新当前尝试的镜像序号（从 1 开始） */
  sourceIndex: number | null;
  sourceTotal: number | null;
}

export interface AvailableAppUpdate {
  version: string;
  notes: string | null;
  pubDate: string | null;
  fileName: string;
  size: number | null;
  sha256: string;
}

export interface AvailableCoreUpdate {
  version: string;
  notes: string | null;
  sha256: string;
  size: number | null;
  mirrorCount: number;
}

export interface AppUpdateState {
  currentVersion: string;
  phase: UpdatePhase;
  available: AvailableAppUpdate | null;
  progress: UpdateProgress | null;
  message: string | null;
  error: string | null;
  lastCheckedAtMs: number | null;
  autoCheck: boolean;
}

export interface CoreUpdateState {
  installedVersion: string | null;
  installedSha256: string | null;
  expectedVersion: string;
  phase: UpdatePhase;
  available: AvailableCoreUpdate | null;
  progress: UpdateProgress | null;
  message: string | null;
  error: string | null;
  lastCheckedAtMs: number | null;
}

export interface UpdateSettings {
  endpoint: string;
  autoCheck: boolean;
}

export interface UpdateState {
  app: AppUpdateState;
  core: CoreUpdateState;
  settings: UpdateSettings;
}

/** 与后端 `DEFAULT_UPDATE_ENDPOINT` 保持一致（仅用于「恢复默认」按钮提示） */
export const DEFAULT_UPDATE_ENDPOINT =
  "https://github.com/1005349377/LanBridge/releases/latest/download/latest.json";

/** 更新状态广播事件名（与后端 `UPDATE_STATE_EVENT` 一致） */
export const UPDATE_STATE_EVENT = "update://state";
