import { useEffect, useState } from "react";
import {
  CircleAlert,
  HeartPulse,
  LoaderCircle,
  RefreshCw,
  ShieldCheck,
  Trash2,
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
import { useClearCrashLog, useCrashLogReport } from "@/hooks/use-crash-log";
import type { CrashRecord } from "@/types/crash";
import { cn } from "@/utils/cn";
import { crashKindLabel, crashSourceLabel, isBackendCrashKind } from "@/utils/crash";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatDateTime } from "@/utils/format";

/** 清空操作的二次确认在 8 秒内未确认则自动收起 */
const CONFIRM_TIMEOUT_MS = 8000;

function CrashEntry({ entry }: { entry: CrashRecord }) {
  return (
    <li
      data-testid="crash-log-entry"
      data-kind={entry.kind}
      data-source={entry.source}
      className="space-y-1.5 rounded-lg border border-border bg-background/60 p-3"
    >
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs">
        <span className="font-mono text-muted-foreground">
          {formatDateTime(entry.timestampMs)}
        </span>
        <Badge
          variant="outline"
          className={cn(
            "text-[10px]",
            isBackendCrashKind(entry.kind)
              ? "border-status-danger/35 text-status-danger"
              : "text-muted-foreground",
          )}
        >
          {crashKindLabel(entry.kind)}
        </Badge>
        <span className="text-muted-foreground">{crashSourceLabel(entry.source)}</span>
        <span className="font-mono text-[11px] text-muted-foreground/80">
          v{entry.appVersion || "未知版本"}
        </span>
      </div>

      <p className="text-sm leading-relaxed break-words whitespace-pre-wrap text-foreground/90">
        {entry.summary}
      </p>

      {entry.location && (
        <div className="font-mono text-[11px] leading-relaxed break-all text-muted-foreground">
          位置：{entry.location}
        </div>
      )}

      {entry.detail && (
        <details className="group text-xs">
          <summary className="w-fit cursor-pointer text-muted-foreground select-none hover:text-foreground">
            查看详情
          </summary>
          <pre
            data-testid="crash-log-detail"
            className="mt-1.5 max-h-64 overflow-auto rounded-md border border-border bg-muted/35 p-2.5 font-mono text-[11px] leading-relaxed break-all whitespace-pre-wrap text-foreground/85"
          >
            {entry.detail}
          </pre>
        </details>
      )}
    </li>
  );
}

/**
 * 「崩溃与稳定性」区块（P5-004）：展示 `<app_data>/logs/crash.log` 中的脱敏崩溃记录。
 * 数据全部来自 Rust `get_crash_log_report`；清空通过 `clear_crash_log` 完成（需二次确认）。
 */
export function CrashLogSection() {
  const report = useCrashLogReport();
  const clear = useClearCrashLog();
  const [confirming, setConfirming] = useState(false);

  const data = report.data;
  const entries = data?.entries ?? [];
  const totalEntries = data?.totalEntries ?? 0;
  const busy = report.isFetching || clear.isPending;

  useEffect(() => {
    if (!confirming) return;
    const timer = window.setTimeout(() => setConfirming(false), CONFIRM_TIMEOUT_MS);
    return () => window.clearTimeout(timer);
  }, [confirming]);

  const handleClear = () => {
    if (clear.isPending) return;
    if (!confirming) {
      setConfirming(true);
      return;
    }
    clear.mutate(undefined, {
      onSettled: () => setConfirming(false),
    });
  };

  return (
    <Card data-testid="crash-log-section">
      <CardHeader>
        <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="space-y-1.5">
            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
              <HeartPulse className="size-4 text-primary" aria-hidden />
              崩溃与稳定性
              <Badge variant="outline" className="text-[10px]">
                P5 · 崩溃记录
              </Badge>
            </CardTitle>
            <CardDescription>
              Rust 异常（panic）、启动失败、Mihomo 核心异常退出以及 WebView 前端未捕获错误会在脱敏后记录到本地崩溃日志，用于排查闪退、白屏与核心意外退出。手动停止核心不会记录。
            </CardDescription>
          </div>
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              data-testid="crash-log-refresh"
              onClick={() => void report.refetch()}
              disabled={busy}
            >
              <RefreshCw className={cn(report.isFetching && "animate-spin")} aria-hidden />
              刷新
            </Button>
            {confirming && (
              <Button
                variant="ghost"
                size="sm"
                data-testid="crash-log-clear-cancel"
                onClick={() => setConfirming(false)}
                disabled={clear.isPending}
              >
                取消
              </Button>
            )}
            <Button
              variant={confirming ? "destructive" : "outline"}
              size="sm"
              data-testid={confirming ? "crash-log-clear-confirm" : "crash-log-clear"}
              aria-label={confirming ? "确认清空崩溃日志" : "清空崩溃日志"}
              onClick={handleClear}
              disabled={clear.isPending || (!confirming && (totalEntries === 0 || data == null))}
            >
              {clear.isPending ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <Trash2 aria-hidden />
              )}
              {clear.isPending ? "正在清空…" : confirming ? "确认清空" : "清空崩溃日志"}
            </Button>
          </div>
        </div>
      </CardHeader>

      <CardContent className="space-y-4 text-sm">
        {report.isPending && (
          <div className="space-y-3" aria-busy="true" aria-label="正在读取崩溃日志">
            <div className="grid gap-3 sm:grid-cols-2">
              {Array.from({ length: 4 }).map((_, index) => (
                <div key={index} className="space-y-1.5">
                  <Skeleton className="h-3 w-16" />
                  <Skeleton className="h-4 w-40" />
                </div>
              ))}
            </div>
            <Skeleton className="h-16 w-full" />
            <Skeleton className="h-16 w-full" />
          </div>
        )}

        {report.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取崩溃日志</div>
                <p className="break-words text-muted-foreground">
                  {getErrorMessage(
                    report.error,
                    "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void report.refetch()}
                disabled={report.isFetching}
              >
                <RefreshCw className={cn("size-3.5", report.isFetching && "animate-spin")} />
                重新检测
              </Button>
            </div>
          </div>
        )}

        {report.isSuccess && data && (
          <>
            {data.readError && (
              <div className="flex items-start gap-2.5 rounded-lg border border-status-warning/25 bg-status-warning/5 p-3 text-xs">
                <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                <div className="min-w-0 space-y-0.5">
                  <div className="font-medium text-foreground">崩溃日志读取异常</div>
                  <p className="break-words leading-relaxed text-muted-foreground">
                    {data.readError}
                  </p>
                </div>
              </div>
            )}

            <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
              <div className="space-y-1 sm:col-span-2">
                <dt className="text-xs text-muted-foreground">崩溃日志文件</dt>
                <dd
                  className="font-mono text-xs leading-relaxed break-all text-foreground/85"
                  data-testid="crash-log-path"
                >
                  {data.filePath}
                </dd>
              </div>
              <div className="space-y-1">
                <dt className="text-xs text-muted-foreground">当前文件大小</dt>
                <dd className="text-sm text-foreground/90">
                  {formatBytes(data.fileSizeBytes)}
                  <span className="text-xs text-muted-foreground">
                    {" "}
                    / 单文件上限 {formatBytes(data.maxFileBytes)}
                  </span>
                </dd>
              </div>
              <div className="space-y-1">
                <dt className="text-xs text-muted-foreground">轮转备份</dt>
                <dd className="text-sm text-foreground/90">
                  {formatBytes(data.backupSizeBytes)}
                  <span className="text-xs text-muted-foreground">
                    {" "}
                    · 最多保留 {data.maxBackups} 份（crash.log.1）
                  </span>
                </dd>
              </div>
              <div className="space-y-1">
                <dt className="text-xs text-muted-foreground">记录总数</dt>
                <dd className="text-sm text-foreground/90" data-testid="crash-log-total">
                  {totalEntries} 条
                  {data.invalidLines > 0 && (
                    <span className="text-xs text-status-warning">
                      {" "}
                      · {data.invalidLines} 行无法解析
                    </span>
                  )}
                </dd>
              </div>
              <div className="space-y-1">
                <dt className="text-xs text-muted-foreground">最近读取</dt>
                <dd className="text-sm text-foreground/90">
                  {formatDateTime(data.updatedAtMs)}
                </dd>
              </div>
            </dl>

            {data.truncated && (
              <p className="rounded-lg border border-border bg-muted/20 px-3 py-2 text-xs leading-relaxed text-muted-foreground">
                仅展示最近 {entries.length} 条，共 {totalEntries} 条记录；更早的记录仍保存在崩溃日志文件中。
              </p>
            )}

            {clear.isError && (
              <div
                role="alert"
                className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3 text-xs"
              >
                <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                <div className="min-w-0 space-y-0.5">
                  <div className="font-medium text-foreground">清空崩溃日志失败</div>
                  <p className="break-words leading-relaxed text-muted-foreground">
                    {getErrorMessage(clear.error)}
                  </p>
                </div>
              </div>
            )}

            {entries.length === 0 ? (
              <div
                data-testid="crash-log-empty"
                className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border px-4 py-10 text-center"
              >
                <ShieldCheck className="size-8 text-status-success/70" aria-hidden />
                <div className="text-sm font-medium">暂无崩溃或未捕获错误记录</div>
                <p className="max-w-lg text-xs leading-relaxed text-muted-foreground">
                  应用运行稳定。若出现 Rust 异常、启动失败、核心异常退出或前端未捕获错误，会自动脱敏记录在这里。
                </p>
              </div>
            ) : (
              <ul className="space-y-2" data-testid="crash-log-list">
                {entries.map((entry, index) => (
                  <CrashEntry
                    key={`${entry.timestampMs}-${entry.kind}-${index}`}
                    entry={entry}
                  />
                ))}
              </ul>
            )}
          </>
        )}

        <p className="text-xs leading-relaxed text-muted-foreground">
          崩溃日志以 JSON Lines 格式保存在应用数据目录的 logs/crash.log，超过 512 KB 自动轮转为
          crash.log.1（仅保留 1 份）；写入前会去除 ANSI 转义并脱敏凭据、Token、URL 凭据与用户目录。
          WebView 前端同类错误 10 秒内只记录一次，单次会话最多记录 20 条。「设置 → 数据与维护」的诊断导出会附带最近崩溃摘要，「重置全部数据」会同时清空崩溃日志。
        </p>
      </CardContent>
    </Card>
  );
}
