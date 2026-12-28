/** 崩溃与稳定性记录的展示标签（与 Rust `crash_kind_label` / `crash_source_label` 保持一致） */

const CRASH_KIND_LABELS: Record<string, string> = {
  rust_panic: "Rust 异常（panic）",
  startup_failure: "启动失败",
  core_unexpected_exit: "核心异常退出",
  frontend_error: "前端未捕获错误",
  frontend_rejection: "未处理 Promise 拒绝",
  frontend_render_error: "前端渲染错误",
  frontend_bootstrap_error: "前端启动失败",
};

/** 记录类型的中文标签（未知类型回退为「其他记录」） */
export function crashKindLabel(kind: string): string {
  return CRASH_KIND_LABELS[kind] ?? "其他记录";
}

const CRASH_SOURCE_LABELS: Record<string, string> = {
  rust: "Rust 后端",
  core: "Mihomo 核心",
  webview: "WebView 前端",
};

/** 记录来源的中文标签（未知来源回退为「其他来源」） */
export function crashSourceLabel(source: string): string {
  return CRASH_SOURCE_LABELS[source] ?? "其他来源";
}

/** 后端 / 核心侧异常（Rust panic、启动失败、核心异常退出）以警示色展示 */
export function isBackendCrashKind(kind: string): boolean {
  return kind === "rust_panic" || kind === "startup_failure" || kind === "core_unexpected_exit";
}
