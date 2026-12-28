import { useEffect, useMemo } from "react";
import { useRouteError } from "react-router-dom";
import { ErrorFallback } from "@/components/ErrorBoundary";
import { describeUnknownError, reportRenderError } from "@/utils/crash-reporter";

function isRouteErrorResponse(error: unknown): error is { status: number; statusText: string } {
  return (
    typeof error === "object" &&
    error !== null &&
    "status" in error &&
    typeof (error as { status: unknown }).status === "number"
  );
}

/**
 * 路由级渲染错误边界（P5-004）：替代 React Router 默认英文错误页，
 * 捕获页面组件渲染 / loader 抛出的真实页面错误 → 上报崩溃日志并展示可读回退界面。
 */
export function RouteErrorBoundary() {
  const error = useRouteError();

  const message = useMemo(() => {
    if (isRouteErrorResponse(error)) {
      return `${error.status} ${error.statusText || ""}`.trim();
    }
    return describeUnknownError(error).message;
  }, [error]);

  useEffect(() => {
    reportRenderError(
      error instanceof Error ? error : new Error(message),
      "路由渲染边界（页面组件或 loader 抛出异常）",
    );
  }, [error, message]);

  return (
    <ErrorFallback
      title="页面渲染出现异常"
      message={message}
      description="当前页面在渲染过程中遇到未处理的错误，错误摘要已尝试写入本地崩溃日志。你可以重新加载界面恢复使用；若仅个别页面异常，重新加载后请避免再次进入同一操作路径。"
    />
  );
}
