import type { SystemProxyStatus } from "@/types/system";

export type SystemProxyTone = "success" | "warning" | "danger" | "neutral";

/** 系统代理状态徽标语义色调（静态类名，供 Tailwind 扫描） */
export const SYSTEM_PROXY_TONE_CLASS: Record<SystemProxyTone, string> = {
  success: "border-status-success/40 bg-status-success/10 text-status-success",
  warning: "border-status-warning/40 bg-status-warning/10 text-status-warning",
  danger: "border-status-danger/40 bg-status-danger/10 text-status-danger",
  neutral: "border-border bg-muted/30 text-muted-foreground",
};

export interface SystemProxySummary {
  label: string;
  tone: SystemProxyTone;
}

/**
 * 由真实状态字段归纳徽标文案：
 * 冲突 > 本应用已开启（appliedActive）> 外部开启 > 未开启。
 */
export function summarizeSystemProxy(status: SystemProxyStatus): SystemProxySummary {
  if (!status.platformSupported) {
    return { label: "当前平台不支持", tone: "neutral" };
  }
  if (status.conflict) {
    return { label: "接管冲突", tone: "danger" };
  }
  if (status.appliedActive) {
    return { label: "本应用已开启", tone: "success" };
  }
  if (status.enabled) {
    return { label: "外部开启", tone: "warning" };
  }
  return { label: "未开启", tone: "neutral" };
}

/** 启用按钮不可用的原因（可启用或无必要解释时返回 null）。 */
export function systemProxyEnableHint(status: SystemProxyStatus): string | null {
  if (!status.platformSupported) {
    return "当前平台不支持 Windows 系统代理管理。";
  }
  if (status.conflict) {
    return "检测到系统代理被外部修改或状态文件异常；请先确认当前设置并处理冲突，再启用系统代理。";
  }
  if (status.appliedActive) {
    return "系统代理已由本应用开启；如需更换端口，请先关闭系统代理后重新启用。";
  }
  if (!status.coreRunning) {
    return "核心未运行，请先在仪表盘启动 Mihomo 核心并等待就绪。";
  }
  if (!status.coreReady) {
    return "核心运行中但 Controller 尚未就绪，请稍候重试。";
  }
  if (!status.canEnable) {
    return status.message ?? "当前状态无法启用系统代理。";
  }
  return null;
}

/** 关闭按钮不可用的原因（可关闭时返回 null）。 */
export function systemProxyDisableHint(status: SystemProxyStatus): string | null {
  if (!status.platformSupported) {
    return "当前平台不支持 Windows 系统代理管理。";
  }
  if (status.conflict) {
    return "当前系统代理已被其他程序修改或状态文件异常，本应用不会覆盖；请确认后选择“放弃接管”。";
  }
  if (!status.managedByApp) {
    return "当前系统代理未由本应用接管，无需关闭。";
  }
  if (!status.canDisable) {
    return status.message ?? "当前状态无法关闭系统代理。";
  }
  return null;
}
