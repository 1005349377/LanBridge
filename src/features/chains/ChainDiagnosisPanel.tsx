import { useEffect, useRef } from "react";
import {
  Activity,
  CircleAlert,
  CircleCheck,
  CircleX,
  LoaderCircle,
  RefreshCw,
  X,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useDiagnoseChain } from "@/hooks/use-chains";
import type {
  ChainDiagIpProbe,
  ChainDiagStep,
  ChainDiagnosis,
  ChainView,
} from "@/types/chain";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime, formatTime } from "@/utils/format";

const OK_BADGE = "border-status-success/40 bg-status-success/10 text-status-success";
const FAIL_BADGE = "border-status-danger/40 bg-status-danger/10 text-status-danger";
const WARN_BADGE = "border-status-warning/40 bg-status-warning/10 text-status-warning";

/**
 * 链路诊断面板（P4-002）：打开即执行一次真实诊断（独立临时 Mihomo 核心 + 真实 HTTP / TLS / DNS /
 * 出口 IP 请求），展示逐跳 TCP 与前缀路径、DNS / TLS / 出口 IP（经链 vs 直连）与诊断日志。
 */
export function ChainDiagnosisPanel({
  chain,
  onClose,
}: {
  chain: ChainView;
  onClose: () => void;
}) {
  const diagnosis = useDiagnoseChain();
  const startedRef = useRef<string | null>(null);
  const { mutate, isPending } = diagnosis;

  useEffect(() => {
    if (startedRef.current === chain.id) return;
    startedRef.current = chain.id;
    mutate(chain.id);
  }, [chain.id, mutate]);

  const result = diagnosis.data;

  return (
    <section
      className="space-y-4 rounded-lg border border-primary/30 bg-muted/20 p-3.5"
      aria-label={`链路诊断：${chain.name}`}
      data-testid="diag-panel"
    >
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0 space-y-1">
          <div className="flex flex-wrap items-center gap-2 text-sm font-medium">
            <Activity className="size-4 text-primary" aria-hidden />
            <span>链路诊断</span>
            <span className="text-muted-foreground">· {chain.name}</span>
            {isPending ? (
              <Badge variant="outline" data-testid="diag-badge">
                <LoaderCircle className="animate-spin" aria-hidden />
                诊断中
              </Badge>
            ) : result ? (
              <Badge
                variant="outline"
                className={result.ok ? OK_BADGE : FAIL_BADGE}
                data-testid="diag-badge"
              >
                {result.ok ? "诊断通过" : "存在问题"}
              </Badge>
            ) : null}
          </div>
          <p className="text-xs leading-relaxed text-muted-foreground">
            使用独立临时 Mihomo 核心与随机回环端口执行真实网络探测（逐跳 TCP、前缀 HTTP、DNS、TLS 与出口
            IP 对照），不修改运行配置，不影响主核心。
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <Button
            variant="outline"
            size="sm"
            onClick={() => mutate(chain.id)}
            disabled={isPending}
            data-testid="diag-rerun"
          >
            {isPending ? (
              <LoaderCircle className="animate-spin" aria-hidden />
            ) : (
              <RefreshCw aria-hidden />
            )}
            {isPending ? "诊断中…" : "重新诊断"}
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            onClick={onClose}
            aria-label="关闭诊断"
            data-testid="diag-close"
          >
            <X aria-hidden />
          </Button>
        </div>
      </div>

      {isPending && (
        <div className="space-y-3" aria-busy="true" aria-label="正在执行链路诊断">
          <Skeleton className="h-9 w-full" />
          <div className="grid gap-2 sm:grid-cols-3">
            <Skeleton className="h-20 w-full" />
            <Skeleton className="h-20 w-full" />
            <Skeleton className="h-20 w-full" />
          </div>
          <p className="text-xs text-muted-foreground">
            正在启动临时诊断核心并执行逐跳探测（通常需要数秒）…
          </p>
        </div>
      )}

      {diagnosis.isError && !isPending && (
        <div
          role="alert"
          className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-2.5 py-2 text-xs text-status-warning"
          data-testid="diag-error"
        >
          <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
          <span className="min-w-0 break-words">
            诊断失败：{getErrorMessage(diagnosis.error, "请稍后重试")}
          </span>
        </div>
      )}

      {result && !isPending && (
        <DiagnosisResult result={result} />
      )}
    </section>
  );
}

function DiagnosisResult({ result }: { result: ChainDiagnosis }) {
  return (
    <div className="space-y-3">
      <div
        role="status"
        data-testid="diag-summary"
        className={cn(
          "flex items-start gap-2 rounded-md border px-3 py-2 text-xs leading-relaxed",
          result.ok
            ? "border-status-success/40 bg-status-success/10 text-status-success"
            : "border-status-danger/40 bg-status-danger/10 text-status-danger",
        )}
      >
        {result.ok ? (
          <CircleCheck className="mt-0.5 size-4 shrink-0" aria-hidden />
        ) : (
          <CircleX className="mt-0.5 size-4 shrink-0" aria-hidden />
        )}
        <div className="min-w-0 space-y-0.5">
          <div className="break-words font-medium">{result.summary}</div>
          <div className="text-[11px] text-muted-foreground">
            代理组 <span className="font-mono">{result.groupName}</span>
            <span className="mx-1.5">·</span>
            检测于 {formatDateTime(result.checkedAtMs)}
            <span className="mx-1.5">·</span>
            耗时 {result.durationMs} ms
          </div>
        </div>
      </div>

      <ol className="space-y-2" aria-label="逐跳诊断结果">
        {result.hops.map((hop) => {
          const roleText = hop.role === "exit" ? "出口" : `上游 ${hop.index}`;
          const endpoint =
            hop.server && hop.port ? `${hop.server}:${hop.port}` : "缺少 server / port";
          return (
            <li
              key={hop.index}
              className="space-y-1.5 rounded-md border bg-background/70 px-3 py-2"
              data-testid={`diag-hop-${hop.index}`}
              data-hop-node={hop.node}
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                  <span
                    className={cn(
                      "rounded px-1.5 py-0.5 text-[11px] font-medium",
                      hop.role === "exit"
                        ? "bg-primary/10 text-primary"
                        : "bg-secondary text-secondary-foreground",
                    )}
                  >
                    第 {hop.index} 跳 · {roleText}
                  </span>
                  <span className="min-w-0 break-all text-sm font-medium">{hop.node}</span>
                  <span className="font-mono text-[11px] text-muted-foreground">
                    {hop.kind ?? "未知协议"} · {endpoint}
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  <StepBadge label="TCP" step={hop.tcp} testId={`diag-hop-tcp-${hop.index}`} />
                  <StepBadge
                    label={hop.role === "exit" ? "整链 HTTP" : "前缀 HTTP"}
                    step={hop.path}
                    testId={`diag-hop-path-${hop.index}`}
                  />
                </div>
              </div>
              {(hop.tcp.error || hop.path.error) && (
                <ul className="space-y-0.5 text-[11px] leading-relaxed text-status-danger">
                  {hop.tcp.error && <li className="break-words">TCP：{hop.tcp.error}</li>}
                  {hop.path.error && <li className="break-words">路径：{hop.path.error}</li>}
                </ul>
              )}
            </li>
          );
        })}
      </ol>

      <div className="grid gap-2 sm:grid-cols-3">
        <div
          className="space-y-1 rounded-md border bg-background/70 px-3 py-2 text-xs"
          data-testid="diag-dns"
        >
          <div className="flex items-center justify-between gap-2">
            <span className="font-medium">DNS 检测</span>
            <ResultBadge ok={result.dns.ok} okText="解析成功" failText="解析失败" />
          </div>
          <div className="text-[11px] text-muted-foreground">
            {result.dns.query} · {result.dns.recordType}
            {result.dns.latencyMs != null ? ` · ${result.dns.latencyMs} ms` : ""}
          </div>
          {result.dns.ok ? (
            <div className="break-all font-mono text-[11px] text-foreground/90">
              {result.dns.answers.join("、")}
            </div>
          ) : (
            <div className="break-words text-[11px] text-status-danger">
              {result.dns.error ?? "未知错误"}
            </div>
          )}
        </div>

        <div
          className="space-y-1 rounded-md border bg-background/70 px-3 py-2 text-xs"
          data-testid="diag-tls"
        >
          <div className="flex items-center justify-between gap-2">
            <span className="font-medium">TLS 检测</span>
            <ResultBadge ok={result.tls.ok} okText="握手成功" failText="检测失败" />
          </div>
          <div
            className="truncate font-mono text-[11px] text-muted-foreground"
            title={result.tls.target}
          >
            {result.tls.target}
          </div>
          {result.tls.ok ? (
            <div className="text-[11px] text-foreground/90">
              HTTP {result.tls.status ?? "—"}
              {result.tls.latencyMs != null ? ` · ${result.tls.latencyMs} ms` : ""}
            </div>
          ) : (
            <div className="break-words text-[11px] text-status-danger">
              {result.tls.error ?? "未知错误"}
            </div>
          )}
        </div>

        <div
          className="space-y-1.5 rounded-md border bg-background/70 px-3 py-2 text-xs"
          data-testid="diag-exit"
        >
          <div className="flex items-center justify-between gap-2">
            <span className="font-medium">出口 IP（经链 vs 直连）</span>
            {result.exitIp.viaChain.ok && result.exitIp.direct.ok ? (
              <Badge
                variant="outline"
                className={result.exitIp.differs ? OK_BADGE : WARN_BADGE}
                data-testid="diag-exit-diff"
              >
                {result.exitIp.differs ? "与直连不同" : "与直连相同"}
              </Badge>
            ) : (
              <Badge variant="outline" data-testid="diag-exit-diff">
                无法对照
              </Badge>
            )}
          </div>
          <ExitIpLine label="经链" probe={result.exitIp.viaChain} testId="diag-exit-chain" />
          <ExitIpLine label="直连" probe={result.exitIp.direct} testId="diag-exit-direct" />
        </div>
      </div>

      <div className="space-y-1.5">
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
          <span className="font-medium">诊断日志</span>
          <span className="text-[11px] text-muted-foreground">{result.logs.length} 条</span>
        </div>
        <div
          role="log"
          aria-label="诊断日志"
          data-testid="diag-logs"
          className="max-h-56 space-y-0.5 overflow-auto rounded-md border bg-background/70 p-2 font-mono text-[11px] leading-relaxed"
        >
          {result.logs.map((entry, index) => (
            <div key={`${entry.timeMs}-${index}`} className="flex gap-2">
              <span className="shrink-0 text-muted-foreground">
                {formatTime(entry.timeMs, true)}
              </span>
              <span
                className={cn(
                  "w-9 shrink-0 uppercase",
                  entry.level === "error"
                    ? "text-status-danger"
                    : entry.level === "warn"
                      ? "text-status-warning"
                      : "text-muted-foreground",
                )}
              >
                {entry.level}
              </span>
              <span className="min-w-0 break-words text-foreground/90">{entry.message}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function ResultBadge({
  ok,
  okText,
  failText,
}: {
  ok: boolean;
  okText: string;
  failText: string;
}) {
  return (
    <Badge variant="outline" className={ok ? OK_BADGE : FAIL_BADGE}>
      {ok ? okText : failText}
    </Badge>
  );
}

function StepBadge({
  label,
  step,
  testId,
}: {
  label: string;
  step: ChainDiagStep;
  testId: string;
}) {
  return (
    <span
      data-testid={testId}
      className={cn(
        "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px]",
        step.ok ? OK_BADGE : FAIL_BADGE,
      )}
    >
      {step.ok ? (
        <CircleCheck className="size-3" aria-hidden />
      ) : (
        <CircleX className="size-3" aria-hidden />
      )}
      <span>{label}</span>
      {step.latencyMs != null && <span>{step.latencyMs} ms</span>}
      {step.status != null && <span>HTTP {step.status}</span>}
    </span>
  );
}

function ExitIpLine({
  label,
  probe,
  testId,
}: {
  label: string;
  probe: ChainDiagIpProbe;
  testId: string;
}) {
  return (
    <div className="space-y-0.5" data-testid={testId}>
      <div className="flex items-baseline justify-between gap-2">
        <span className="text-[11px] text-muted-foreground">{label}</span>
        <span className="min-w-0 break-all font-mono text-[12px] font-medium">
          {probe.ok ? probe.ip : "检测失败"}
        </span>
      </div>
      <div className="text-[11px] text-muted-foreground">
        {probe.ok ? (
          <>
            {probe.target ?? "—"}
            {probe.latencyMs != null ? ` · ${probe.latencyMs} ms` : ""}
          </>
        ) : (
          <span className="break-words text-status-danger">{probe.error ?? "未知错误"}</span>
        )}
      </div>
    </div>
  );
}
