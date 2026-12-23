import { Link } from "react-router-dom";
import {
  ArrowRight,
  CircleAlert,
  CircleCheck,
  Globe,
  LoaderCircle,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  ShieldCheck,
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
import {
  useDisableSystemProxy,
  useEnableSystemProxy,
  useSystemProxyStatus,
} from "@/hooks/use-system-proxy";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import {
  SYSTEM_PROXY_TONE_CLASS,
  summarizeSystemProxy,
  systemProxyEnableHint,
} from "@/utils/system-proxy";

/**
 * 仪表盘系统代理概览卡片（数据与设置页共用同一 `get_system_proxy_status` 查询，约 2.5 秒轮询）。
 * 启停按钮仅在 Rust 返回可执行条件时可用；冲突时不提供覆盖入口，引导到设置页确认后放弃接管。
 */
export function SystemProxyCard() {
  const status = useSystemProxyStatus();
  const enable = useEnableSystemProxy();
  const disable = useDisableSystemProxy();

  const data = status.data;
  const summary = data ? summarizeSystemProxy(data) : null;
  const busy = enable.isPending || disable.isPending;
  const refreshing = status.isFetching;
  const actionError = enable.error ?? disable.error;
  const actionErrorTitle = enable.isError ? "启用系统代理失败" : "关闭系统代理失败";
  const enableHint = data ? systemProxyEnableHint(data) : null;

  return (
    <Card className="lg:col-span-3">
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex items-center gap-2 text-base">
              <Globe className="size-4 text-primary" aria-hidden />
              系统代理
            </CardTitle>
            <CardDescription>
              Windows 当前用户系统代理的真实状态与快捷启停；启用前先记录原始设置，关闭、停止核心、正常退出或下次启动时按条件恢复。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新仪表盘系统代理状态"
            disabled={refreshing}
            onClick={() => void status.refetch()}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-3 text-sm">
        {status.isPending && (
          <div className="space-y-3" aria-busy="true" aria-label="正在读取系统代理状态">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <Skeleton className="h-6 w-56" />
              <Skeleton className="h-8 w-48" />
            </div>
            <Skeleton className="h-4 w-2/3" />
          </div>
        )}

        {status.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-3">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-xs">
                <div className="font-medium">无法读取系统代理状态</div>
                <p className="break-words leading-relaxed text-muted-foreground">
                  {getErrorMessage(
                    status.error,
                    "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void status.refetch()}
                disabled={refreshing}
              >
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                重新检测
              </Button>
            </div>
          </div>
        )}

        {status.isSuccess && data && summary && (
          <>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2 text-xs">
                <span
                  className={cn(
                    "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 font-medium",
                    SYSTEM_PROXY_TONE_CLASS[summary.tone],
                  )}
                >
                  {summary.tone === "success" ? (
                    <CircleCheck className="size-3.5" aria-hidden />
                  ) : summary.tone === "danger" ? (
                    <CircleAlert className="size-3.5" aria-hidden />
                  ) : summary.tone === "warning" ? (
                    <ShieldAlert className="size-3.5" aria-hidden />
                  ) : (
                    <Globe className="size-3.5" aria-hidden />
                  )}
                  {summary.label}
                </span>

                <span className="text-muted-foreground">
                  当前系统代理：
                  <span className={data.enabled ? "text-status-success" : "text-foreground/80"}>
                    {data.enabled ? "已开启" : "未开启"}
                  </span>
                  {data.currentProxyServer != null && (
                    <span className="ml-1.5 font-mono break-all text-foreground/85">
                      {data.currentProxyServer || "（空）"}
                    </span>
                  )}
                </span>

                <span className="text-muted-foreground">
                  本应用地址：
                  <span className="font-mono text-foreground/85">
                    {data.appliedAddress ?? "尚未接管"}
                  </span>
                </span>

                {(data.hasAutoConfigUrl || data.disabledAutoConfig) && (
                  <Badge variant="outline" className="text-[10px]">
                    PAC {data.disabledAutoConfig ? "接管中（临时清空）" : "已配置"}
                  </Badge>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  aria-label="仪表盘启用系统代理"
                  disabled={!data.canEnable || busy}
                  onClick={() => enable.mutate()}
                >
                  {enable.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <ShieldCheck aria-hidden />
                  )}
                  {enable.isPending ? "正在启用…" : "启用系统代理"}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  aria-label="仪表盘关闭系统代理"
                  disabled={!data.canDisable || busy}
                  onClick={() => disable.mutate()}
                >
                  {disable.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <RotateCcw aria-hidden />
                  )}
                  {disable.isPending ? "正在关闭…" : "关闭系统代理"}
                </Button>
                <Link
                  to="/settings"
                  className="inline-flex items-center gap-1 text-xs text-primary hover:underline"
                >
                  系统代理设置
                  <ArrowRight className="size-3" aria-hidden />
                </Link>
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

            {data.conflict ? (
              <div
                role="alert"
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-status-danger/35 bg-status-danger/5 p-3 text-xs"
              >
                <div className="flex min-w-0 items-start gap-2.5">
                  <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                  <p className="min-w-0 break-words leading-relaxed text-muted-foreground">
                    <span className="font-medium text-foreground">系统代理冲突：</span>
                    {data.message ??
                      "检测到系统代理被其他程序修改或状态文件异常，本应用未覆盖当前设置。"}
                  </p>
                </div>
                <Link
                  to="/settings"
                  className="inline-flex shrink-0 items-center gap-1 text-primary hover:underline"
                >
                  前往设置处理
                  <ArrowRight className="size-3" aria-hidden />
                </Link>
              </div>
            ) : (
              <>
                {data.message && (
                  <div
                    role="status"
                    className={cn(
                      "rounded-lg border px-3 py-2 text-xs leading-relaxed text-muted-foreground",
                      data.disabledAutoConfig
                        ? "border-status-warning/30 bg-status-warning/5"
                        : "border-border bg-muted/25",
                    )}
                  >
                    {data.message}
                  </div>
                )}
                {enableHint && (
                  <p className="text-xs leading-relaxed text-muted-foreground">{enableHint}</p>
                )}
              </>
            )}
          </>
        )}
      </CardContent>
    </Card>
  );
}
