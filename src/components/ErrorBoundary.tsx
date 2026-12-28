import { Component, type ErrorInfo, type ReactNode } from "react";
import { CircleAlert, RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { reportRenderError } from "@/utils/crash-reporter";

interface ErrorFallbackProps {
  title: string;
  message: string;
  description: string;
  /** 提供时展示「重试渲染」按钮（仅错误边界可重置状态时可用） */
  onRetry?: () => void;
}

/**
 * 渲染失败时的可读回退界面（全局错误边界与路由错误边界共用）。
 * 不依赖业务组件与数据查询，避免回退界面自身再次抛错。
 */
export function ErrorFallback({ title, message, description, onRetry }: ErrorFallbackProps) {
  return (
    <div
      role="alert"
      data-testid="error-boundary-fallback"
      className="flex min-h-screen items-center justify-center bg-background px-4 py-10 text-foreground"
    >
      <div className="w-full max-w-lg space-y-4 rounded-xl border border-status-danger/30 bg-card p-6 shadow-sm">
        <div className="flex items-start gap-3">
          <CircleAlert className="mt-0.5 size-5 shrink-0 text-status-danger" aria-hidden />
          <div className="space-y-1">
            <h1 className="text-base font-semibold">{title}</h1>
            <p className="text-sm leading-relaxed text-muted-foreground">{description}</p>
          </div>
        </div>

        <div className="space-y-1">
          <div className="text-xs font-medium text-muted-foreground">错误摘要</div>
          <pre
            data-testid="error-boundary-message"
            className="max-h-40 overflow-auto rounded-lg border border-border bg-muted/40 p-3 font-mono text-xs leading-relaxed break-all whitespace-pre-wrap"
          >
            {message}
          </pre>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" onClick={() => window.location.reload()}>
            <RotateCcw aria-hidden />
            重新加载界面
          </Button>
          {onRetry && (
            <Button variant="outline" size="sm" onClick={onRetry}>
              重试渲染
            </Button>
          )}
        </div>

        <p className="text-xs leading-relaxed text-muted-foreground">
          若问题持续出现，请到「日志」页查看崩溃与稳定性记录，或在「设置 → 数据与维护」导出诊断信息。
        </p>
      </div>
    </div>
  );
}

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
}

function toError(value: unknown): Error {
  if (value instanceof Error) return value;
  if (typeof value === "string") return new Error(value);
  try {
    return new Error(JSON.stringify(value) ?? String(value));
  } catch {
    return new Error("未知渲染错误");
  }
}

/**
 * 全局渲染错误边界（P5-004）：捕获 React 渲染阶段抛出的异常，
 * 将错误摘要与组件栈上报到崩溃日志，并展示可读的回退界面，避免整个窗口白屏。
 */
export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: unknown): ErrorBoundaryState {
    return { error: toError(error) };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    reportRenderError(error, info.componentStack ?? null);
  }

  private handleReset = () => {
    this.setState({ error: null });
  };

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;

    return (
      <ErrorFallback
        title="界面渲染出现异常"
        message={error.message || error.name || "未知错误"}
        description="LanBridge 界面在渲染过程中遇到未处理的错误，错误摘要已尝试写入本地崩溃日志。你可以重试渲染，或重新加载界面恢复使用。"
        onRetry={this.handleReset}
      />
    );
  }
}
