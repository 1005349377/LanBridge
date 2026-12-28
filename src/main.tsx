import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "@/app/App";
import { ErrorBoundary } from "@/components/ErrorBoundary";
import { installGlobalCrashHandlers, reportBootstrapError } from "@/utils/crash-reporter";
import "@/index.css";

// 尽早安装全局 error / unhandledrejection 监听（仅 Tauri 运行时生效）
installGlobalCrashHandlers();

/** 启动阶段失败时的静态回退页面（不依赖 React / 样式变量，保证任何情况下都能渲染） */
const BOOTSTRAP_FALLBACK_HTML = [
  '<div data-testid="bootstrap-fallback" style="box-sizing:border-box;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px;background:#fafafa;color:#18181b;font-family:system-ui,-apple-system,\'Segoe UI\',sans-serif;">',
  '<div style="box-sizing:border-box;width:100%;max-width:520px;border:1px solid #e4e4e7;border-radius:12px;padding:24px;background:#ffffff;">',
  '<h1 style="margin:0 0 8px;font-size:16px;font-weight:600;">LanBridge 界面启动失败</h1>',
  '<p style="margin:0 0 12px;font-size:13px;line-height:1.6;color:#52525b;">前端在初始化阶段遇到错误，已尝试写入本地崩溃日志。请重新启动应用；若问题持续出现，可在应用数据目录的 logs/crash.log 查看记录。</p>',
  '<pre data-bootstrap-message style="margin:0;padding:12px;border-radius:8px;background:#f4f4f5;font-size:12px;line-height:1.6;white-space:pre-wrap;word-break:break-all;">未知错误</pre>',
  "</div>",
  "</div>",
].join("");

function renderBootstrapFallback(message: string): void {
  if (typeof document === "undefined") return;
  const container = document.getElementById("root");
  if (!container) {
    // #root 缺失时直接挂到 body，避免只剩空白页面
    if (!document.body) return;
    const wrapper = document.createElement("div");
    wrapper.id = "lanbridge-bootstrap-fallback";
    wrapper.innerHTML = BOOTSTRAP_FALLBACK_HTML;
    document.body.appendChild(wrapper);
    const target = wrapper.querySelector("[data-bootstrap-message]");
    if (target) target.textContent = message;
    return;
  }
  container.innerHTML = BOOTSTRAP_FALLBACK_HTML;
  const target = container.querySelector("[data-bootstrap-message]");
  if (target) target.textContent = message;
}

function bootstrap(): void {
  const container = document.getElementById("root");
  if (!container) {
    const error = new Error("未找到挂载节点 #root，无法启动 LanBridge 前端");
    reportBootstrapError(error, "mount");
    renderBootstrapFallback(error.message);
    // 不再重新抛出：避免同一启动失败再触发 window error 监听而被重复记录为前端未捕获错误
    return;
  }

  try {
    createRoot(container).render(
      <StrictMode>
        <ErrorBoundary>
          <App />
        </ErrorBoundary>
      </StrictMode>,
    );
  } catch (error) {
    reportBootstrapError(error, "render");
    renderBootstrapFallback(error instanceof Error ? error.message : String(error));
  }
}

bootstrap();
