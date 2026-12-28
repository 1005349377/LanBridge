import { useEffect, useMemo, useRef, useState } from "react";
import {
  CircleAlert,
  Pause,
  Play,
  RefreshCw,
  ScrollText,
  Search,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardHeader,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { PageHeader } from "@/components/common/PageHeader";
import { CrashLogSection } from "@/features/logs/CrashLogSection";
import { useMihomoLogs } from "@/hooks/use-mihomo-logs";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatDateTime, formatTime } from "@/utils/format";

const LOG_QUERY_LIMIT = 500;

export function LogsPage() {
  const [autoRefresh, setAutoRefresh] = useState(true);
  const [keyword, setKeyword] = useState("");
  const logs = useMihomoLogs({
    limit: LOG_QUERY_LIMIT,
    refetchInterval: autoRefresh ? 2000 : false,
  });
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const report = logs.data;
  const entries = report?.entries ?? [];
  const filtered = useMemo(() => {
    const query = keyword.trim().toLowerCase();
    if (!query) return entries;
    return entries.filter((entry) => entry.message.toLowerCase().includes(query));
  }, [entries, keyword]);

  const lastSeq = entries.length > 0 ? entries[entries.length - 1].seq : 0;
  useEffect(() => {
    if (!autoRefresh || !scrollRef.current) return;
    scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
  }, [autoRefresh, lastSeq, entries.length]);

  return (
    <>
      <PageHeader
        title="日志"
        description="Mihomo 核心进程的 stdout / stderr 实时输出，以及本地崩溃与稳定性记录。核心日志与崩溃日志均在 Rust 侧完成脱敏后落盘，前端仅通过 IPC 读取。"
        badge={<Badge variant="secondary">P1 · 核心日志 / P5 · 崩溃与稳定性</Badge>}
        actions={
          <>
            <Button
              variant="outline"
              size="sm"
              aria-pressed={autoRefresh}
              onClick={() => setAutoRefresh((value) => !value)}
            >
              {autoRefresh ? <Pause aria-hidden /> : <Play aria-hidden />}
              {autoRefresh ? "暂停自动刷新" : "开启自动刷新"}
            </Button>
            <Button
              variant="outline"
              size="sm"
              onClick={() => void logs.refetch()}
              disabled={logs.isFetching}
            >
              <RefreshCw className={cn(logs.isFetching && "animate-spin")} aria-hidden />
              刷新
            </Button>
          </>
        }
      />

      <Card>
        <CardHeader className="gap-3">
          <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div className="relative w-full sm:max-w-sm">
              <Search
                className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                aria-hidden
              />
              <Input
                value={keyword}
                onChange={(event) => setKeyword(event.target.value)}
                placeholder="按关键词过滤当前日志…"
                aria-label="按关键词过滤日志"
                className="pl-8"
              />
            </div>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
              {report && (
                <>
                  <span>缓冲 {report.totalBuffered} 条</span>
                  <span>当前显示 {filtered.length} 条</span>
                  <span>{autoRefresh ? "每 2 秒自动刷新" : "已暂停自动刷新"}</span>
                </>
              )}
            </div>
          </div>
          {report?.logFilePath && (
            <div className="text-xs text-muted-foreground">
              落盘路径：
              <span className="font-mono break-all text-foreground/75">
                {report.logFilePath}
              </span>
              {report.logFileSizeBytes != null && (
                <span>（{formatBytes(report.logFileSizeBytes)}）</span>
              )}
            </div>
          )}
        </CardHeader>
        <CardContent className="space-y-3">
          {logs.isPending && (
            <div className="space-y-2.5" aria-busy="true" aria-label="正在读取核心日志">
              {Array.from({ length: 10 }).map((_, index) => (
                <Skeleton
                  key={index}
                  className={cn("h-4", index % 3 === 0 ? "w-11/12" : index % 3 === 1 ? "w-4/5" : "w-2/3")}
                />
              ))}
            </div>
          )}

          {logs.isError && (
            <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
              <div className="flex items-start gap-2.5">
                <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                <div className="space-y-1 text-sm">
                  <div className="font-medium">无法读取核心日志</div>
                  <p className="text-muted-foreground">
                    {getErrorMessage(
                      logs.error,
                      "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。",
                    )}
                  </p>
                </div>
              </div>
              <div>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => void logs.refetch()}
                  disabled={logs.isFetching}
                >
                  <RefreshCw className={cn("size-3.5", logs.isFetching && "animate-spin")} />
                  重新检测
                </Button>
              </div>
            </div>
          )}

          {report?.logFileError && (
            <div className="flex items-start gap-2.5 rounded-lg border border-status-warning/25 bg-status-warning/5 p-3 text-xs">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-0.5">
                <div className="font-medium text-foreground">日志落盘异常</div>
                <p className="leading-relaxed text-muted-foreground">{report.logFileError}</p>
              </div>
            </div>
          )}

          {report && entries.length === 0 && (
            <div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border px-4 py-12 text-center">
              <ScrollText className="size-8 text-muted-foreground/60" aria-hidden />
              <div className="text-sm font-medium">当前会话暂无核心日志</div>
              <p className="max-w-lg text-xs leading-relaxed text-muted-foreground">
                在仪表盘启动 Mihomo 后，核心的 stdout / stderr 输出会经过脱敏并实时显示在这里。
                {report.logFilePath ? `历史日志保存在 ${report.logFilePath}。` : ""}
              </p>
            </div>
          )}

          {report && entries.length > 0 && filtered.length === 0 && (
            <div className="rounded-lg border border-dashed border-border px-4 py-10 text-center text-xs text-muted-foreground">
              没有匹配“{keyword.trim()}”的日志，共 {entries.length} 条。
            </div>
          )}

          {report && filtered.length > 0 && (
            <div
              ref={scrollRef}
              className="max-h-[560px] overflow-auto rounded-lg border border-border bg-background/60"
            >
              <ul className="divide-y divide-border/60 font-mono text-xs">
                {filtered.map((entry) => (
                  <li
                    key={entry.seq}
                    className="flex gap-2.5 px-3 py-1.5 leading-relaxed hover:bg-muted/40"
                  >
                    <span
                      className="shrink-0 text-muted-foreground"
                      title={formatDateTime(entry.timestampMs)}
                    >
                      {formatTime(entry.timestampMs, true)}
                    </span>
                    <span
                      className={cn(
                        "w-11 shrink-0 uppercase",
                        entry.stream === "stderr" ? "text-status-warning" : "text-status-info",
                      )}
                    >
                      {entry.stream}
                    </span>
                    <span className="min-w-0 flex-1 break-all whitespace-pre-wrap text-foreground/90">
                      {entry.message}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          )}

          <p className="text-xs leading-relaxed text-muted-foreground">
            当前仅采集 Mihomo 核心日志：单次会话内存缓冲上限 500 条，落盘文件超过 2 MB 自动轮转并保留
            1 份历史文件。应用操作日志与级别筛选尚未实现；崩溃与稳定性记录见下方区块。
          </p>
        </CardContent>
      </Card>

      <div className="mt-4">
        <CrashLogSection />
      </div>
    </>
  );
}
