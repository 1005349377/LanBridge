import { Link } from "react-router-dom";
import { ArrowRight, CircleAlert, RefreshCw, ScrollText } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useMihomoLogs } from "@/hooks/use-mihomo-logs";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatTime } from "@/utils/format";

/** 最近核心日志摘要：数据来自 Rust 侧脱敏后的内存缓冲，可跳转日志页查看全部 */
export function RecentLogsCard() {
  const logs = useMihomoLogs({ limit: 12, refetchInterval: 3000 });
  const report = logs.data;

  return (
    <Card>
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex items-center gap-2 text-base">
              <ScrollText className="size-4 text-primary" aria-hidden />
              最近核心日志
            </CardTitle>
            <CardDescription>核心 stdout / stderr，经 Rust 脱敏后缓冲并落盘</CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新核心日志"
            disabled={logs.isFetching}
            onClick={() => void logs.refetch()}
          >
            <RefreshCw className={cn("size-3.5", logs.isFetching && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        {logs.isPending && (
          <div className="space-y-2" aria-busy="true" aria-label="正在读取核心日志">
            {Array.from({ length: 5 }).map((_, index) => (
              <Skeleton key={index} className="h-6 w-full" />
            ))}
          </div>
        )}

        {logs.isError && (
          <div className="flex items-start gap-2.5 rounded-lg border border-status-warning/30 bg-status-warning/5 p-3">
            <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
            <div className="space-y-1 text-xs">
              <div className="font-medium text-foreground">无法读取核心日志</div>
              <p className="leading-relaxed text-muted-foreground">
                {getErrorMessage(logs.error, "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。")}
              </p>
            </div>
          </div>
        )}

        {report && report.entries.length === 0 && (
          <p className="rounded-lg border border-dashed border-border px-3 py-6 text-center text-xs leading-relaxed text-muted-foreground">
            暂无核心日志。
            <br />
            启动 Mihomo 后，核心输出会经脱敏后显示在这里。
          </p>
        )}

        {report && report.entries.length > 0 && (
          <ul className="max-h-72 space-y-1.5 overflow-y-auto pr-1">
            {report.entries.map((entry) => (
              <li
                key={entry.seq}
                className="flex gap-2 rounded-md bg-muted/30 px-2 py-1.5 font-mono text-[11px] leading-relaxed"
              >
                <span className="shrink-0 text-muted-foreground">
                  {formatTime(entry.timestampMs)}
                </span>
                <span
                  className={cn(
                    "w-6 shrink-0 font-semibold uppercase",
                    entry.stream === "stderr" ? "text-status-warning" : "text-muted-foreground",
                  )}
                  title={entry.stream}
                >
                  {entry.stream === "stderr" ? "ERR" : "OUT"}
                </span>
                <span className="line-clamp-2 min-w-0 break-all text-foreground/85" title={entry.message}>
                  {entry.message}
                </span>
              </li>
            ))}
          </ul>
        )}

        {report?.logFileError && (
          <div className="flex items-start gap-2 rounded-md border border-status-warning/25 bg-status-warning/5 px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
            <CircleAlert className="mt-0.5 size-3.5 shrink-0 text-status-warning" aria-hidden />
            <span>日志落盘异常：{report.logFileError}</span>
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2.5 text-xs text-muted-foreground">
          {report ? (
            <span
              className="min-w-0 truncate font-mono text-[11px]"
              title={report.logFilePath ?? undefined}
            >
              {report.logFilePath ? `日志文件 ${report.logFilePath}` : "日志文件未初始化"}
              {report.logFileSizeBytes != null && ` · ${formatBytes(report.logFileSizeBytes)}`}
            </span>
          ) : (
            <span />
          )}
          <Link
            to="/logs"
            className="inline-flex shrink-0 items-center gap-1 text-primary hover:underline"
          >
            查看全部日志
            <ArrowRight className="size-3" aria-hidden />
          </Link>
        </div>
      </CardContent>
    </Card>
  );
}
