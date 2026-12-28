import { isTauriRuntime, reportFrontendCrash } from "@/services/tauri";
import type { FrontendCrashKind, FrontendCrashReport } from "@/types/crash";

/**
 * WebView 前端崩溃 / 未捕获错误上报（P5-004）。
 *
 * 仅负责采集并把错误通过 `report_frontend_crash` 交给 Rust：脱敏、截断、持久化与最终限流
 * 全部在后端完成。这里额外做一层轻量去重与会话上限，避免错误循环触发 IPC 风暴。
 * 上报流程自身的任何异常都被吞掉，绝不向错误处理路径再次抛错。
 */

const MAX_MESSAGE_CHARS = 1000;
const MAX_STACK_CHARS = 8000;
/** 与后端 `FRONTEND_DUPLICATE_WINDOW_MS` 保持一致：同类型 + 同摘要 10 秒内只发起一次 IPC */
const DEDUPE_WINDOW_MS = 10_000;
/** 前端侧会话 IPC 上限（略高于后端的 20 条记录上限，留出被后端拒绝的余量） */
const MAX_SESSION_REPORTS = 30;

let installed = false;
let sentCount = 0;
const lastSentAt = new Map<string, number>();

function truncate(text: string, max: number): string {
  return text.length <= max ? text : `${text.slice(0, max)}…`;
}

interface DescribedError {
  message: string;
  stack: string | null;
}

/** 安全地把任意抛出值转换为可读文本与堆栈（不抛错、不依赖原型链） */
export function describeUnknownError(value: unknown): DescribedError {
  if (value instanceof Error) {
    return {
      message: value.message || value.name || "未知错误",
      stack: typeof value.stack === "string" ? value.stack : null,
    };
  }
  if (typeof value === "string") {
    return { message: value || "未知错误", stack: null };
  }
  if (value == null) {
    return { message: "未知错误（空值）", stack: null };
  }
  if (typeof value === "object") {
    try {
      const json = JSON.stringify(value);
      if (json && json !== "{}") {
        return { message: json, stack: null };
      }
    } catch {
      // 循环引用等无法序列化的对象回退到 String()
    }
  }
  try {
    return { message: String(value), stack: null };
  } catch {
    return { message: "未知错误（无法转换为文本）", stack: null };
  }
}

/** 前端侧轻量限流：返回 false 表示本次不上报 */
function shouldSend(kind: FrontendCrashKind, message: string): boolean {
  if (sentCount >= MAX_SESSION_REPORTS) return false;
  const signature = `${kind}|${message}`;
  const now = Date.now();
  const last = lastSentAt.get(signature);
  if (last != null && now - last < DEDUPE_WINDOW_MS) return false;
  if (lastSentAt.size >= 64) {
    for (const [key, timestamp] of lastSentAt) {
      if (now - timestamp >= DEDUPE_WINDOW_MS) lastSentAt.delete(key);
    }
  }
  lastSentAt.set(signature, now);
  sentCount += 1;
  return true;
}

function sendReport(
  kind: FrontendCrashKind,
  rawMessage: string,
  extra?: { stack?: string | null; source?: string | null; line?: number | null; column?: number | null },
): void {
  if (typeof window === "undefined" || !isTauriRuntime()) return;
  const message = truncate(rawMessage.trim(), MAX_MESSAGE_CHARS);
  if (!message) return;
  if (!shouldSend(kind, message)) return;

  const payload: FrontendCrashReport = { kind, message };
  if (extra?.stack) payload.stack = truncate(extra.stack, MAX_STACK_CHARS);
  if (extra?.source) payload.source = truncate(extra.source, 500);
  if (extra?.line != null && Number.isFinite(extra.line) && extra.line > 0) {
    payload.line = Math.floor(extra.line);
  }
  if (extra?.column != null && Number.isFinite(extra.column) && extra.column > 0) {
    payload.column = Math.floor(extra.column);
  }

  void reportFrontendCrash(payload).catch(() => {
    // 上报失败（IPC 尚未就绪 / 后端拒绝）时保持静默，避免形成错误循环
  });
}

/** React 错误边界捕获到渲染异常时调用 */
export function reportRenderError(error: unknown, componentStack?: string | null): void {
  const described = describeUnknownError(error);
  const stackParts: string[] = [];
  if (described.stack) stackParts.push(described.stack);
  const component = typeof componentStack === "string" ? componentStack.trim() : "";
  if (component) stackParts.push(`组件栈：\n${component}`);
  sendReport("render_error", `组件渲染失败：${described.message}`, {
    stack: stackParts.length > 0 ? stackParts.join("\n") : null,
  });
}

/** 前端启动阶段失败（挂载节点缺失 / 初始渲染同步抛错）时调用 */
export function reportBootstrapError(error: unknown, stage?: string): void {
  const described = describeUnknownError(error);
  const label = stage ? `（${stage}）` : "";
  sendReport("bootstrap_error", `前端启动失败${label}：${described.message}`, {
    stack: described.stack,
  });
}

function handleWindowError(event: ErrorEvent): void {
  const thrown: unknown = event.error;
  const described = thrown != null ? describeUnknownError(thrown) : null;
  const message = described?.message || event.message;
  // 资源加载失败等 error 事件既无 error 对象也无 message，直接忽略
  if (!message) return;

  const source = typeof event.filename === "string" && event.filename ? event.filename : null;
  sendReport("error", message, {
    stack: described?.stack ?? null,
    source,
    line: event.lineno,
    column: event.colno,
  });
}

function handleUnhandledRejection(event: PromiseRejectionEvent): void {
  const reason: unknown = event.reason;
  const described = describeUnknownError(reason);
  sendReport("unhandled_rejection", `未处理的 Promise 拒绝：${described.message}`, {
    stack: described.stack,
  });
}

/**
 * 安装全局 `error` / `unhandledrejection` 监听（幂等）。
 * 非 Tauri 运行时（纯浏览器调试）不安装，避免无意义的 IPC 调用。
 */
export function installGlobalCrashHandlers(): void {
  if (installed || typeof window === "undefined" || !isTauriRuntime()) return;
  installed = true;
  window.addEventListener("error", handleWindowError);
  window.addEventListener("unhandledrejection", handleUnhandledRejection);
}
