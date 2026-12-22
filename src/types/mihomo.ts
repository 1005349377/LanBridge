/** Mihomo 核心二进制检测状态（对应 Rust `MihomoCoreStatus`） */
export type MihomoCoreStatus =
  | "ready"
  | "missing"
  | "checksum_mismatch"
  | "version_mismatch"
  | "probe_failed";

/** Rust 后端返回的核心二进制信息（对应 `get_mihomo_core_info` 命令） */
export interface MihomoCoreInfo {
  status: MihomoCoreStatus;
  available: boolean;
  expectedVersion: string;
  version: string | null;
  versionLine: string | null;
  tags: string | null;
  path: string | null;
  binarySizeBytes: number | null;
  sha256: string | null;
  checksumOk: boolean;
  sourceUrl: string;
  message: string | null;
}
