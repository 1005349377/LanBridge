/**
 * 配置（profile）相关类型，与 Rust `models/profile.rs` 的序列化结构一一对应。
 * 注意：前端永远拿不到 `credential_ref` 与完整订阅 URL。
 */

export type ProfileSourceType = "local" | "remote" | "merge";

export interface ProfileSummary {
  id: string;
  name: string;
  sourceType: ProfileSourceType;
  /** 已脱敏的订阅 URL（敏感查询参数 / 用户信息为 ***）；本地配置为 null */
  sourceUrl: string | null;
  /** 源文件相对路径，如 `profiles/<id>/source.yaml` */
  filePath: string | null;
  enabled: boolean;
  /** 自动更新间隔（秒；0 表示关闭） */
  autoUpdateInterval: number;
  /** 上次成功导入 / 下载时间（Unix 毫秒） */
  lastUpdatedAt: number | null;
  /** 上次刷新失败原因（已脱敏） */
  lastError: string | null;
  createdAt: number;
  updatedAt: number;
  /** 是否已保存 DPAPI 凭据（远程订阅为 true） */
  hasCredential: boolean;
}

export interface DeletedProfile {
  id: string;
  filePath: string | null;
  /** 删除的是启用配置且核心正在运行时为 true */
  restartRequired: boolean;
}

export interface ProfileMutationResult {
  profile: ProfileSummary;
  /** 运行配置已变更且核心正在运行：需要重启核心后生效 */
  restartRequired: boolean;
  /** 本次操作是否修改了 `mihomo/config.yaml` */
  runtimeConfigChanged: boolean;
}

export interface ConfigBackupEntry {
  fileName: string;
  sizeBytes: number;
  createdAtMs: number;
}

export interface ConfigRestoreResult {
  restoredFrom: string;
  restartRequired: boolean;
}
