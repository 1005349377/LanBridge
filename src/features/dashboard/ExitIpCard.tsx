import {
  Activity,
  CircleAlert,
  CircleCheck,
  Globe,
  LoaderCircle,
  RefreshCw,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useExitIp } from "@/hooks/use-exit-ip";
import type { ExitIpReport } from "@/types/chain";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime } from "@/utils/format";

/**
 * 仪表盘「当前出口 IP」卡片：数据来自 Rust 侧真实请求（`detect_exit_ip`）。
 * 核心就绪时经核心混合端口探测（遵循当前规则与所选节点），否则直连并明确标注。
 */
export function ExitIpCard() {
  const exitIp = useExitIp();
  const refreshing = exitIp.isFetching;

  return (
    <Card className="lg:col-span-3">
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex items-center gap-2 text-base">
              <Activity className="size-4 text-primary" aria-hidden />
              当前出口 IP
            </CardTitle>
            <CardDescription>
              通过真实请求检测当前出口 IP：核心运行中就绪时经核心混合端口（遵循当前规则与所选节点），核心未运行或未就绪时直连检测并明确标注；每分钟自动刷新，也可手动重新检测。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="重新检测当前出口 IP"
            data-testid="exit-ip-refresh"
            disabled={refreshing}
            onClick={() => void exitIp.refetch()}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-3 text-sm">
        {exitIp.isPending && (
          <div className="space-y-3" aria-busy="true" aria-label="正在检测当前出口 IP">
            <Skeleton className="h-9 w-48" />
            <Skeleton className="h-4 w-2/3" />
          </div>
        )}

        {exitIp.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-3">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-xs">
                <div className="font-medium">无法检测当前出口 IP</div>
                <p className="break-words leading-relaxed text-muted-foreground">
                  {getErrorMessage(
                    exitIp.error,
                    "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void exitIp.refetch()}
                disabled={refreshing}
              >
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                重新检测
              </Button>
            </div>
          </div>
        )}

        {exitIp.isSuccess && <ExitIpDetails report={exitIp.data} refreshing={refreshing} />}
      </CardContent>
    </Card>
  );
}

function ExitIpDetails({
  report,
  refreshing,
}: {
  report: ExitIpReport;
  refreshing: boolean;
}) {
  const viaCore = report.source === "core";
  const hasIp = report.ip != null;

  return (
    <>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <div className="flex min-w-0 items-center gap-3">
          <Globe
            className={cn(
              "size-7 shrink-0",
              hasIp ? "text-primary" : "text-status-danger",
            )}
            aria-hidden
          />
          <div className="min-w-0 space-y-0.5">
            <div className="text-[11px] text-muted-foreground">检测到的出口 IP</div>
            <div
              data-testid="exit-ip-value"
              className={cn(
                "font-mono text-lg leading-tight font-semibold break-all",
                hasIp ? "text-foreground" : "text-status-danger",
              )}
            >
              {report.ip ?? "未检测到"}
            </div>
          </div>
        </div>

        <span
          data-testid="exit-ip-source"
          className={cn(
            "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium",
            viaCore
              ? "border-status-success/40 bg-status-success/10 text-status-success"
              : "border-status-warning/40 bg-status-warning/10 text-status-warning",
          )}
        >
          {hasIp ? (
            <CircleCheck className="size-3.5" aria-hidden />
          ) : (
            <CircleAlert className="size-3.5" aria-hidden />
          )}
          {viaCore ? "经核心当前出口" : "直连检测（未经核心）"}
        </span>

        <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
          {refreshing && <LoaderCircle className="size-3.5 animate-spin" aria-hidden />}
          {refreshing ? "正在刷新…" : `检测时间 ${formatDateTime(report.checkedAtMs)}`}
        </span>
      </div>

      <dl className="flex flex-wrap gap-x-6 gap-y-1.5 text-xs">
        <div className="flex items-baseline gap-1.5">
          <dt className="text-muted-foreground">检测端点</dt>
          <dd className="font-mono break-all text-foreground/85">
            {report.target ?? "—"}
          </dd>
        </div>
        <div className="flex items-baseline gap-1.5">
          <dt className="text-muted-foreground">耗时</dt>
          <dd className="font-mono text-foreground/85">
            {report.latencyMs != null ? `${report.latencyMs} ms` : "—"}
          </dd>
        </div>
      </dl>

      <p
        data-testid="exit-ip-message"
        className={cn(
          "rounded-lg border px-3 py-2 text-xs leading-relaxed text-muted-foreground",
          hasIp
            ? "border-border bg-muted/25"
            : "border-status-warning/30 bg-status-warning/5",
        )}
      >
        {report.message ??
          (viaCore
            ? "已通过运行中的核心混合端口经当前规则与所选节点完成真实请求。"
            : "核心未运行或未就绪，当前显示直连出口 IP。")}
      </p>
    </>
  );
}
