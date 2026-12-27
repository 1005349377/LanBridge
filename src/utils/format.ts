function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

/** 将秒数格式化为中文可读的运行时长 */
export function formatUptime(totalSeconds: number): string {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  if (seconds < 60) return `${seconds} 秒`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} 分 ${seconds % 60} 秒`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小时 ${minutes % 60} 分`;
  return `${Math.floor(hours / 24)} 天 ${hours % 24} 小时`;
}

/** 将字节数格式化为可读大小 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  return `${(kb / 1024).toFixed(2)} MB`;
}

const TRAFFIC_UNITS = ["KB", "MB", "GB", "TB"] as const;

/** 流量统计用字节格式化（B / KB / MB / GB / TB，自适应小数位） */
export function formatTrafficBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  let value = bytes / 1024;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < TRAFFIC_UNITS.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  const digits = value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${TRAFFIC_UNITS[unitIndex]}`;
}

/** 流量速率的可读文本（字节/秒 → `…/s`） */
export function formatByteRate(bytesPerSec: number): string {
  return `${formatTrafficBytes(bytesPerSec)}/s`;
}

/** 将 Unix 毫秒时间戳格式化为本地日期时间 `YYYY-MM-DD HH:mm:ss` */
export function formatDateTime(ms: number): string {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "—";
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${pad2(date.getHours())}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
}

/** 将 Unix 毫秒时间戳格式化为本地时间 `HH:mm:ss`（可选毫秒） */
export function formatTime(ms: number, withMillis = false): string {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "—";
  const base = `${pad2(date.getHours())}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
  return withMillis ? `${base}.${String(date.getMilliseconds()).padStart(3, "0")}` : base;
}
