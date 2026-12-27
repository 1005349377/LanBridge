import type { ReactNode } from "react";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  CircleAlert,
  CircleCheck,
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
import { useTrafficState } from "@/hooks/use-traffic";
import type { TrafficBucket, TrafficState } from "@/types/traffic";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatByteRate, formatTime, formatTrafficBytes } from "@/utils/format";

/**
 * 仪表盘「流量统计」卡片（P4-005）：
 * 实时上下行速率与本次核心累计来自运行中核心 `/traffic` 每秒推送；
 * 今日累计与最近 30 分钟趋势来自本地 SQLite `traffic_stats`（分钟 / 本地自然日聚合）。
 */
export function TrafficCard() {
  const traffic = useTrafficState();
  const refreshing = traffic.isFetching;

  return (
    <Card className="lg:col-span-3" data-testid="traffic-card">
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex items-center gap-2 text-base">
              <Activity className="size-4 text-primary" aria-hidden />
              流量统计
            </CardTitle>
            <CardDescription>
              实时上行 / 下行速率来自运行中 Mihomo Controller
              <code className="mx-1 rounded bg-muted px-1 py-0.5 font-mono text-[11px]">/traffic</code>
              每秒推送；今日累计与最近 30 分钟趋势按分钟 / 本地自然日聚合持久化在本地
              <code className="mx-1 rounded bg-muted px-1 py-0.5 font-mono text-[11px]">traffic_stats</code>
              （仅保存字节数，不记录连接明细）。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新流量统计"
            data-testid="traffic-refresh"
            disabled={refreshing}
            onClick={() => void traffic.refetch()}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-4 text-sm">
        {traffic.isPending && (
          <div className="space-y-3" aria-busy="true" aria-label="正在读取流量统计">
            <Skeleton className="h-6 w-64" />
            <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
              {Array.from({ length: 4 }).map((_, index) => (
                <Skeleton key={index} className="h-20 w-full" />
              ))}
            </div>
            <Skeleton className="h-20 w-full" />
          </div>
        )}

        {traffic.isError && (
          <div
            data-testid="traffic-error"
            className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-3"
          >
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-xs">
                <div className="font-medium">无法读取流量统计</div>
                <p className="break-words leading-relaxed text-muted-foreground">
                  {getErrorMessage(
                    traffic.error,
                    "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void traffic.refetch()}
                disabled={refreshing}
              >
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                重新读取
              </Button>
            </div>
          </div>
        )}

        {traffic.isSuccess && <TrafficDetails data={traffic.data} />}
      </CardContent>
    </Card>
  );
}

function statusOf(data: TrafficState): {
  label: string;
  tone: "success" | "warning" | "neutral";
} {
  if (data.running && data.ready) return { label: "实时采样中", tone: "success" };
  if (data.running) return { label: "等待采样", tone: "warning" };
  return { label: "核心未运行", tone: "neutral" };
}

const STATUS_CLASS: Record<"success" | "warning" | "neutral", string> = {
  success: "border-status-success/40 bg-status-success/10 text-status-success",
  warning: "border-status-warning/40 bg-status-warning/10 text-status-warning",
  neutral: "border-border bg-muted/40 text-muted-foreground",
};

function TrafficDetails({ data }: { data: TrafficState }) {
  const status = statusOf(data);
  const sampleText =
    data.lastSampleAtMs != null ? formatTime(data.lastSampleAtMs, true) : "尚未收到";
  const hasHistory = data.recentMinutes.some(
    (bucket) => bucket.uploadBytes > 0 || bucket.downloadBytes > 0,
  );

  return (
    <>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-xs">
        <span
          data-testid="traffic-status"
          className={cn(
            "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 font-medium",
            STATUS_CLASS[status.tone],
          )}
        >
          {status.tone === "success" ? (
            <CircleCheck className="size-3.5" aria-hidden />
          ) : status.tone === "warning" ? (
            <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
          ) : (
            <Activity className="size-3.5" aria-hidden />
          )}
          {status.label}
        </span>
        <span className="text-muted-foreground">
          最近采样：
          <span data-testid="traffic-updated-at" className="font-mono text-foreground/85">
            {sampleText}
          </span>
        </span>
        <span className="text-muted-foreground">
          页面每 1 秒读取后端状态
        </span>
      </div>

      {data.message && (
        <div
          role="status"
          data-testid="traffic-message"
          className="rounded-lg border border-border bg-muted/25 px-3 py-2 text-xs leading-relaxed text-muted-foreground"
        >
          {data.message}
        </div>
      )}

      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <MetricTile
          tone="download"
          icon={<ArrowDown className="size-4" aria-hidden />}
          label="实时下行速率"
          value={formatByteRate(data.downloadRateBytesPerSec)}
          valueTestId="traffic-download-rate"
          hint="核心 /traffic 每秒推送"
        />
        <MetricTile
          tone="upload"
          icon={<ArrowUp className="size-4" aria-hidden />}
          label="实时上行速率"
          value={formatByteRate(data.uploadRateBytesPerSec)}
          valueTestId="traffic-upload-rate"
          hint="核心 /traffic 每秒推送"
        />
        <div className="space-y-2 rounded-lg border border-border bg-background/40 p-3">
          <div className="text-xs text-muted-foreground">本次核心累计</div>
          <div className="space-y-1 font-mono text-sm">
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
                <ArrowDown className="size-3.5 text-status-success" aria-hidden />
                下行
              </span>
              <span data-testid="traffic-session-download" className="font-medium text-foreground/90">
                {formatTrafficBytes(data.sessionDownloadBytes)}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
                <ArrowUp className="size-3.5 text-status-info" aria-hidden />
                上行
              </span>
              <span data-testid="traffic-session-upload" className="font-medium text-foreground/90">
                {formatTrafficBytes(data.sessionUploadBytes)}
              </span>
            </div>
          </div>
          <p className="text-[11px] leading-relaxed text-muted-foreground">
            核心自启动以来（upTotal / downTotal），停止核心后清零
          </p>
        </div>
        <div className="space-y-2 rounded-lg border border-border bg-background/40 p-3">
          <div className="text-xs text-muted-foreground">今日累计（已持久化）</div>
          <div className="space-y-1 font-mono text-sm">
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
                <ArrowDown className="size-3.5 text-status-success" aria-hidden />
                下行
              </span>
              <span data-testid="traffic-today-download" className="font-medium text-foreground/90">
                {formatTrafficBytes(data.todayDownloadBytes)}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
                <ArrowUp className="size-3.5 text-status-info" aria-hidden />
                上行
              </span>
              <span data-testid="traffic-today-upload" className="font-medium text-foreground/90">
                {formatTrafficBytes(data.todayUploadBytes)}
              </span>
            </div>
          </div>
          <p className="text-[11px] leading-relaxed text-muted-foreground">
            按本地自然日聚合，重启应用后保留
          </p>
        </div>
      </div>

      <div className="space-y-2 rounded-lg border border-border bg-background/40 p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2 text-xs">
            <span className="font-medium text-foreground/90">最近 30 分钟</span>
            <span className="inline-flex items-center gap-1 text-muted-foreground">
              <span className="inline-block size-2 rounded-sm bg-chart-1" aria-hidden />
              下行
            </span>
            <span className="inline-flex items-center gap-1 text-muted-foreground">
              <span className="inline-block size-2 rounded-sm bg-chart-2" aria-hidden />
              上行
            </span>
          </div>
          <span className="text-[11px] text-muted-foreground">
            {hasHistory ? "按分钟聚合，悬停查看每分钟上下行" : "最近 30 分钟暂无流量记录"}
          </span>
        </div>
        <HistoryBars buckets={data.recentMinutes} />
      </div>

      <p className="text-xs leading-relaxed text-muted-foreground">
        实时速率与本次核心累计来自运行中 Mihomo Controller 的
        <code className="mx-1 rounded bg-muted px-1 py-0.5 font-mono text-[11px]">/traffic</code>
        每秒推送（字节/秒）；核心未运行时不会伪造速率，仅保留今日累计与历史。分钟明细保留最近 24
        小时，日汇总长期保留，均只包含聚合字节数。
      </p>
    </>
  );
}

function MetricTile({
  tone,
  icon,
  label,
  value,
  valueTestId,
  hint,
}: {
  tone: "download" | "upload";
  icon: ReactNode;
  label: string;
  value: string;
  valueTestId: string;
  hint: string;
}) {
  return (
    <div className="space-y-2 rounded-lg border border-border bg-background/40 p-3">
      <div className="flex items-center gap-1.5 text-xs text-muted-foreground">
        <span
          className={cn(
            "inline-flex size-6 items-center justify-center rounded-md",
            tone === "download"
              ? "bg-status-success/10 text-status-success"
              : "bg-status-info/10 text-status-info",
          )}
        >
          {icon}
        </span>
        {label}
      </div>
      <div
        data-testid={valueTestId}
        className="font-mono text-xl leading-tight font-semibold text-foreground"
      >
        {value}
      </div>
      <p className="text-[11px] leading-relaxed text-muted-foreground">{hint}</p>
    </div>
  );
}

function HistoryBars({ buckets }: { buckets: TrafficBucket[] }) {
  const maxValue = Math.max(
    1,
    ...buckets.map((bucket) => Math.max(bucket.uploadBytes, bucket.downloadBytes)),
  );
  const first = buckets[0];
  const last = buckets[buckets.length - 1];

  return (
    <div className="space-y-1.5">
      <div
        data-testid="traffic-history"
        className="flex h-20 items-end gap-[2px] rounded-md bg-muted/20 px-2 pt-2 pb-1"
      >
        {buckets.map((bucket) => {
          const downPct = Math.round((bucket.downloadBytes / maxValue) * 100);
          const upPct = Math.round((bucket.uploadBytes / maxValue) * 100);
          const label = `${formatTime(bucket.periodStartMs).slice(0, 5)} 下行 ${formatTrafficBytes(bucket.downloadBytes)} · 上行 ${formatTrafficBytes(bucket.uploadBytes)}`;
          return (
            <div
              key={bucket.periodStartMs}
              data-testid="traffic-history-bar"
              title={label}
              aria-label={label}
              className="flex h-full min-w-0 flex-1 items-end justify-center gap-[1px]"
            >
              <span
                className="w-1/3 max-w-[6px] rounded-t-[2px] bg-chart-1"
                style={{
                  height: bucket.downloadBytes > 0 ? `${Math.max(downPct, 4)}%` : "0%",
                }}
              />
              <span
                className="w-1/3 max-w-[6px] rounded-t-[2px] bg-chart-2"
                style={{
                  height: bucket.uploadBytes > 0 ? `${Math.max(upPct, 4)}%` : "0%",
                }}
              />
            </div>
          );
        })}
      </div>
      {first && last && (
        <div className="flex items-center justify-between font-mono text-[10px] text-muted-foreground">
          <span>{formatTime(first.periodStartMs).slice(0, 5)}</span>
          <span>{formatTime(last.periodStartMs).slice(0, 5)}</span>
        </div>
      )}
    </div>
  );
}
