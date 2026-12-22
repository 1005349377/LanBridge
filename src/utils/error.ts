/** 将 Tauri IPC 抛出的错误（字符串或 Error）转为可读文本 */
export function getErrorMessage(error: unknown, fallback = "操作失败，请重试"): string {
  if (error instanceof Error && error.message) {
    return error.message;
  }
  if (typeof error === "string" && error.trim()) {
    return error.trim();
  }
  return fallback;
}
