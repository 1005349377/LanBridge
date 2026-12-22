import type { ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  Activity,
  CircleAlert,
  CircleCheck,
  History,
  LoaderCircle,
  Play,
  Power,
  RefreshCw,
  Square,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useMihomoRuntimeStatus } from "@/hooks/use-mihomo-runtime";
import { useStartMihomo, useStopMihomo } from "@/hooks/use-mihomo-control";
import { useMihomoStatus } from "@/hooks/use-mihomo-status";
import type { MihomoExitInfo, MihomoRuntimeStatus } from "@/types/mihomo";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime, formatUptime } from "@/utils/format";

const TONE_CLASS = {
  success: "border-status-success/40 bg-status-success/10 text-status-success",
  warning: "border-status-warning/40 bg-status-warning/10 text-status-warning",
  neutral: "border-border bg-muted/30 text-muted-foreground",
} as const;

/**
 * 核心控制卡片：启动 / 停止 Mihomo 进程，并展示来自进程管理器与 Controller API 的真实状态。
 * 所有数据来自 Rust IPC，失败与异常退出均按后端返回的脱敏信息展示。
 */
export function CoreControlCard() {
  const queryClient = useQueryClient();
  const status = useMihomoStatus();
  const runtime = useMihomoRuntimeStatus();
  const startMutation = useStartMihomo();
  const stopMutation = useStopMihomo();

  const data = status.data;
  const running = data?.running ?? false;
  const busy = startMutation.isPending || stopMutation.isPending;
  const refreshing = status.isFetching || runtime.isFetching;

  // 仅运行中才展示 Controller 查询结果，避免停止后的短暂缓存滞后造成误导
  const runtimeView: MihomoRuntimeStatus | undefined = running ? runtime.data : undefined;
  const ready =
    running && runtime.data?.processRunning === true && runtime.data.ready === true;
  const runtimePending = running && runtime.isPending;
  const runtimeFailed = running && runtime.isError;
  const actionError = startMutation.error ?? stopMutation.error;
  const actionErrorTitle = startMutation.error != null ? "启动 Mihomo 失败" : "停止 Mihomo 失败";

  const banner = !running
    ? { tone: "neutral" as const, label: "核心未运行", icon: Power, spin: false }
    : ready
      ? {
          tone: "success" as const,
          label: "核心运行中 · Controller 已就绪",
          icon: CircleCheck,
          spin: false,
        }
      : runtimePending
        ? {
            tone: "warning" as const,
            label: "核心进程运行中 · 正在确认 Controller 状态…",
            icon: LoaderCircle,
            spin: true,
          }
        : runtimeFailed
          ? {
              tone: "warning" as const,
              label: "核心进程运行中 · Controller 状态查询失败",
              icon: CircleAlert,
              spin: false,
            }
          : {
              tone: "warning" as const,
              label: "核心进程运行中 · Controller 尚未就绪",
              icon: CircleAlert,
              spin: false,
            };
  const BannerIcon = banner.icon;

  const refresh = () => {
    void Promise.all([
      queryClient.invalidateQueries({ queryKey: ["mihomo", "status"] }),
      queryClient.invalidateQueries({ queryKey: ["mihomo", "runtime-status"] }),
      queryClient.invalidateQueries({ queryKey: ["mihomo", "logs"] }),
    ]);
  };

  const runtimeMessage = runtimeFailed
    ? getErrorMessage(runtime.error)
    : running && !ready && !runtimePending && runtime.data?.message
      ? runtime.data.message
      : null;

  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex items-center gap-2 text-base">
              <Activity className="size-4 text-primary" aria-hidden />
              核心控制
            </CardTitle>
            <CardDescription>
              启动 / 停止 Mihomo 进程，并展示来自进程管理器与 Controller API 的真实运行状态。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新核心状态"
            disabled={refreshing}
            onClick={refresh}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>
      <CardContent className="space-y-4 text-sm">
        {status.isPending && (
          <div className="space-y-4" aria-busy="true" aria-label="正在读取核心状态">
            <div className="flex items-center justify-between gap-3">
              <Skeleton className="h-9 w-56" />
              <Skeleton className="h-8 w-24" />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              {Array.from({ length: 4 }).map((_, index) => (
                <div key={index} className="space-y-1.5">
                  <Skeleton className="h-3 w-16" />
                  <Skeleton className="h-4 w-32" />
                </div>
              ))}
            </div>
          </div>
        )}

        {status.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取核心状态</div>
                <p className="text-muted-foreground">
                  {getErrorMessage(status.error, "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。")}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void status.refetch()}
                disabled={status.isFetching}
              >
                <RefreshCw className={cn("size-3.5", status.isFetching && "animate-spin")} />
                重新检测
              </Button>
            </div>
          </div>
        )}

        {status.isSuccess && data && (
          <>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div
                className={cn(
                  "flex min-w-0 items-center gap-2 rounded-lg border px-3 py-2 text-xs font-medium",
                  TONE_CLASS[banner.tone],
                )}
              >
                <BannerIcon
                  className={cn("size-4 shrink-0", banner.spin && "animate-spin")}
                  aria-hidden
                />
                <span>{banner.label}</span>
              </div>
              <div className="flex items-center gap-2">
                {running ? (
                  <Button
                    variant="destructive"
                    size="sm"
                    onClick={() => stopMutation.mutate()}
                    disabled={busy}
                  >
                    {stopMutation.isPending ? (
                      <LoaderCircle className="animate-spin" aria-hidden />
                    ) : (
                      <Square aria-hidden />
                    )}
                    {stopMutation.isPending ? "正在停止…" : "停止核心"}
                  </Button>
                ) : (
                  <Button size="sm" onClick={() => startMutation.mutate()} disabled={busy}>
                    {startMutation.isPending ? (
                      <LoaderCircle className="animate-spin" aria-hidden />
                    ) : (
                      <Play aria-hidden />
                    )}
                    {startMutation.isPending ? "正在启动…" : "启动核心"}
                  </Button>
                )}
              </div>
            </div>

            {actionError != null && (
              <div
                role="alert"
                className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3"
              >
                <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                <div className="min-w-0 space-y-1 text-xs">
                  <div className="font-medium text-foreground">{actionErrorTitle}</div>
                  <p className="break-words leading-relaxed text-muted-foreground">
                    {getErrorMessage(actionError)}
                  </p>
                </div>
              </div>
            )}

            {runtimeMessage && (
              <div className="rounded-lg border border-status-warning/25 bg-status-warning/5 px-3 py-2 text-xs leading-relaxed text-muted-foreground">
                {runtimeMessage}
              </div>
            )}

            <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
              <CoreInfoRow
                label="进程 PID"
                value={running && data.pid != null ? String(data.pid) : "—"}
                mono
              />
              <CoreInfoRow
                label="运行时长"
                value={
                  running && data.uptimeSecs != null ? formatUptime(data.uptimeSecs) : "—"
                }
              />
              <CoreInfoRow
                label="Controller"
                value={data.controllerListen}
                mono
                trailing={
                  running ? (
                    runtimeView?.controllerReachable ? (
                      <span className="text-status-success">可达</span>
                    ) : (
                      <span className="text-muted-foreground">待确认</span>
                    )
                  ) : undefined
                }
              />
              <CoreInfoRow
                label="核心版本"
                value={runtimeView?.version ?? "—"}
                mono
                trailing={
                  runtimeView?.versionMatchesExpected === true ? (
                    <span className="text-status-success">版本一致</span>
                  ) : runtimeView?.versionMatchesExpected === false ? (
                    <span className="text-status-warning">与预期版本不一致</span>
                  ) : undefined
                }
              />
              <CoreInfoRow label="代理模式" value={runtimeView?.config?.mode ?? "—"} mono />
              <CoreInfoRow label="日志等级" value={runtimeView?.config?.logLevel ?? "—"} mono />
              <CoreInfoRow
                label="代理端口"
                value={
                  runtimeView?.config
                    ? `HTTP ${runtimeView.config.port} · SOCKS ${runtimeView.config.socksPort} · Mixed ${runtimeView.config.mixedPort}`
                    : "—"
                }
                mono
              />
              <CoreInfoRow
                label="监听地址"
                value={
                  runtimeView?.config
                    ? `${runtimeView.config.bindAddress || "—"}${runtimeView.config.allowLan ? "（允许局域网）" : "（仅本机）"}`
                    : "—"
                }
                mono
              />
            </dl>

            {data.configPath && (
              <div className="space-y-0.5 text-xs">
                <div className="text-muted-foreground">运行配置路径</div>
                <div className="font-mono break-all text-foreground/80">{data.configPath}</div>
              </div>
            )}

            {data.lastExit && <LastExitBlock exit={data.lastExit} />}
          </>
        )}
      </CardContent>
    </Card>
  );
}

function CoreInfoRow({
  label,
  value,
  mono,
  trailing,
}: {
  label: string;
  value: string;
  mono?: boolean;
  trailing?: ReactNode;
}) {
  return (
    <div className="min-w-0 space-y-0.5">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="flex min-w-0 flex-wrap items-center gap-1.5">
        <span className={cn("break-all text-foreground/90", mono && "font-mono text-xs")}>
          {value}
        </span>
        {trailing && <span className="text-[11px]">{trailing}</span>}
      </dd>
    </div>
  );
}

/** 最近一次退出记录：异常退出用危险色突出，并展示脱敏后的日志片段 */
function LastExitBlock({ exit }: { exit: MihomoExitInfo }) {
  return (
    <div
      className={cn(
        "space-y-2 rounded-lg border p-3",
        exit.unexpected
          ? "border-status-danger/35 bg-status-danger/5"
          : "border-border bg-muted/20",
      )}
    >
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <History
          className={cn("size-3.5", exit.unexpected ? "text-status-danger" : "text-muted-foreground")}
          aria-hidden
        />
        <span
          className={cn(
            "font-medium",
            exit.unexpected ? "text-status-danger" : "text-foreground",
          )}
        >
          {exit.unexpected ? "上次意外退出" : "上次退出记录"}
        </span>
        <Badge
          variant={exit.unexpected ? "destructive" : "secondary"}
          className="text-[10px]"
        >
          {exit.unexpected ? "异常" : "手动停止"}
        </Badge>
        <span className="ml-auto font-mono text-[11px] text-muted-foreground">
          {formatDateTime(exit.timestampMs)}
        </span>
      </div>
      <p className="text-xs leading-relaxed break-words text-foreground/85">
        {exit.message}
        {exit.exitCode != null && !exit.message.includes("退出码") && (
          <span className="ml-1 font-mono text-muted-foreground">（退出码 {exit.exitCode}）</span>
        )}
      </p>
      {exit.recentLogs.length > 0 && (
        <div className="space-y-1">
          <div className="text-[11px] text-muted-foreground">退出前后日志片段（已脱敏）</div>
          <pre className="max-h-40 overflow-auto rounded-md border border-border bg-background/70 p-2 font-mono text-[11px] leading-relaxed break-all whitespace-pre-wrap text-foreground/80">
            {exit.recentLogs.join("\n")}
          </pre>
        </div>
      )}
    </div>
  );
}
