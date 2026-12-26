import { useEffect, useRef, useState } from "react";
import type { FormEvent, ReactNode } from "react";
import {
  CircleAlert,
  CircleCheck,
  Info,
  LoaderCircle,
  Network,
  RefreshCw,
  Search,
  ShieldAlert,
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
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { useDiagnoseDns, useDnsState } from "@/hooks/use-dns";
import type {
  DnsDiagRecordType,
  DnsDiagnosisReport,
  DnsEnhancedMode,
  DnsState,
} from "@/types/dns";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime } from "@/utils/format";

const SELECT_CLASS =
  "h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30";

const RECORD_TYPES: DnsDiagRecordType[] = ["A", "AAAA", "CNAME", "TXT", "MX", "NS"];

const MODE_LABELS: Record<DnsEnhancedMode, string> = {
  "fake-ip": "fake-ip · Fake-IP 模式（返回伪 IP，按域名处理连接）",
  "redir-host": "redir-host · Redir-Host 模式（返回真实解析地址）",
  normal: "normal · Normal 模式（仅普通 DNS 解析）",
};

/**
 * DNS 状态快照签名：DNS 覆写开关 / 保存内容 / 需重启 / 核心运行状态任一变化，
 * 之前执行的诊断结果即失效（诊断基于当时的配置与核心状态）。
 */
function dnsStateSignature(data: DnsState | undefined): string | null {
  if (!data) return null;
  return JSON.stringify({
    overrideEnabled: data.overrideEnabled,
    activeProfileName: data.activeProfileName,
    subscriptionDnsPresent: data.subscriptionDnsPresent,
    coreRunning: data.coreRunning,
    restartRequired: data.restartRequired,
    settings: data.settings,
  });
}

function sourceText(data: DnsState): string {
  if (data.overrideEnabled) return "DNS 覆写生效";
  return data.subscriptionDnsPresent ? "跟随订阅 DNS" : "内核默认 DNS";
}

function executionSourceText(report: DnsDiagnosisReport): string {
  return report.context.source === "runningCore" ? "运行中的核心" : "独立临时诊断核心";
}

/** 设置页「网络设置 · DNS 诊断」区块：真实经核心 DNS 查询 + 命中策略 + Fake-IP 判定与实测 */
export function DnsDiagnosisSection() {
  const stateQuery = useDnsState();
  const diagnose = useDiagnoseDns();

  const data = stateQuery.data;
  const signature = dnsStateSignature(data);

  const [domain, setDomain] = useState("www.example.com");
  const [recordType, setRecordType] = useState<DnsDiagRecordType>("A");
  const [localError, setLocalError] = useState<string | null>(null);
  const [report, setReport] = useState<DnsDiagnosisReport | null>(null);
  const [reportSignature, setReportSignature] = useState<string | null>(null);
  const [stale, setStale] = useState(false);

  const latestSignatureRef = useRef<string | null>(signature);
  useEffect(() => {
    latestSignatureRef.current = signature;
  }, [signature]);

  // DNS 状态变化后清空旧结果并提示重新诊断
  useEffect(() => {
    if (signature === null) return;
    if (report && reportSignature !== null && signature !== reportSignature) {
      setReport(null);
      setReportSignature(null);
      setStale(true);
      diagnose.reset();
    }
  }, [signature, report, reportSignature]);

  const busy = diagnose.isPending;
  const refreshing = stateQuery.isFetching;

  const handleRun = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy) return;
    const trimmed = domain.trim();
    setLocalError(null);
    setStale(false);
    if (!trimmed) {
      setLocalError("请输入要诊断的域名（例如 www.example.com）。");
      return;
    }
    const submittedSignature = latestSignatureRef.current;
    setReport(null);
    setReportSignature(null);
    diagnose.mutate(
      { domain: trimmed, recordType },
      {
        onSuccess: (result) => {
          setReport(result);
          setReportSignature(submittedSignature);
        },
      },
    );
  };

  const errorText =
    localError ??
    (diagnose.isError
      ? getErrorMessage(diagnose.error, "DNS 诊断失败，请检查桌面应用与核心状态后重试。")
      : null);

  return (
    <Card>
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
              <Search className="size-4 text-primary" aria-hidden />
              网络设置 · DNS 诊断
              <Badge variant="secondary" className="text-[10px]">
                P4 · DNS 诊断
              </Badge>
            </CardTitle>
            <CardDescription>
              输入域名并选择记录类型，经当前核心 DNS 执行真实解析（主核心运行中时经运行中核心；未运行时以当前保存的 DNS
              配置启动独立临时诊断核心）。同时给出 nameserver-policy 命中策略与 Fake-IP 判定，并向回环 DNS
              监听实测一次 A 查询；不修改运行配置与数据库。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新 DNS 状态"
            disabled={refreshing}
            onClick={() => void stateQuery.refetch()}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-4 text-sm">
        {stateQuery.isPending && (
          <div className="space-y-3" aria-busy="true" aria-label="正在读取 DNS 状态">
            <Skeleton className="h-5 w-56" />
            <div className="grid gap-3 sm:grid-cols-3">
              <Skeleton className="h-14 w-full" />
              <Skeleton className="h-14 w-full" />
              <Skeleton className="h-14 w-full" />
            </div>
          </div>
        )}

        {stateQuery.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取 DNS 状态</div>
                <p className="break-words text-muted-foreground">
                  {getErrorMessage(
                    stateQuery.error,
                    "未获取到 IPC 响应，请确认桌面应用正在运行。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                aria-label="重新读取 DNS 状态"
                onClick={() => void stateQuery.refetch()}
                disabled={refreshing}
              >
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                重新加载
              </Button>
            </div>
          </div>
        )}

        {data && (
          <div
            data-testid="dns-diag-overview"
            className="space-y-3 rounded-lg border border-border bg-muted/20 p-3.5"
          >
            <div className="flex flex-wrap items-center gap-x-5 gap-y-2 text-xs">
              <span className="text-muted-foreground">
                当前 DNS 来源：
                <Badge
                  variant={data.overrideEnabled ? "default" : "secondary"}
                  className="ml-1 text-[10px]"
                  data-testid="dns-diag-overview-source"
                >
                  {sourceText(data)}
                </Badge>
              </span>
              <span className="text-muted-foreground">
                生效模式：
                <span
                  className="font-medium text-foreground/90"
                  data-testid="dns-diag-overview-mode"
                >
                  {MODE_LABELS[data.settings.enhancedMode]}
                </span>
              </span>
              <span className="text-muted-foreground">
                监听：
                <span className="font-mono text-[11px] text-foreground/90">
                  {data.overrideEnabled || data.subscriptionDnsPresent
                    ? data.settings.listen || "—"
                    : "—（内核默认）"}
                </span>
              </span>
              <span className="text-muted-foreground">
                Fake-IP 网段：
                <span className="font-mono text-[11px] text-foreground/90">
                  {data.settings.fakeIpRange}
                </span>
              </span>
              <span className="text-muted-foreground">
                策略条数：
                <span className="font-medium text-foreground/90">
                  {data.settings.nameserverPolicy.length}
                </span>
              </span>
              <span className="text-muted-foreground">
                核心状态：
                <span
                  className={cn(
                    "font-medium",
                    data.coreRunning ? "text-status-success" : "text-muted-foreground",
                  )}
                >
                  {data.coreRunning ? "运行中（经运行中核心诊断）" : "未运行（经临时诊断核心诊断）"}
                </span>
              </span>
            </div>

            {!data.overrideEnabled && (
              <p className="flex items-start gap-2 text-[11px] leading-relaxed text-muted-foreground">
                <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                <span>
                  当前未启用 DNS 覆写：生效 DNS 来自
                  {data.subscriptionDnsPresent ? "订阅原文的 dns 段" : "内核默认 DNS"}
                  ；上方表单值不生效。诊断命中策略与 Fake-IP 判定以核心当前生效配置为准。
                </span>
              </p>
            )}

            {data.restartRequired && (
              <div
                role="status"
                data-testid="dns-diag-overview-restart"
                className="flex items-start gap-2.5 rounded-lg border border-status-warning/35 bg-status-warning/5 p-3 text-xs"
              >
                <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                <div className="min-w-0 space-y-1">
                  <div className="font-medium text-foreground">需要重启核心</div>
                  <p className="leading-relaxed break-words text-muted-foreground">
                    运行中的核心尚未加载最新保存的 DNS 设置；此时诊断基于当前运行配置（结果附带
                    restartRequired 说明），重启核心后再诊断才会反映最新设置。
                  </p>
                </div>
              </div>
            )}
          </div>
        )}

        <form className="space-y-3" onSubmit={handleRun}>
          <div className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_180px_auto] sm:items-end">
            <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
              域名
              <Input
                data-testid="dns-diag-domain"
                aria-label="要诊断的域名"
                value={domain}
                placeholder="www.example.com"
                spellCheck={false}
                autoComplete="off"
                autoCapitalize="none"
                maxLength={253}
                disabled={busy}
                onChange={(event) => setDomain(event.target.value)}
              />
            </label>
            <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
              记录类型
              <select
                data-testid="dns-diag-type"
                aria-label="DNS 记录类型"
                className={SELECT_CLASS}
                value={recordType}
                disabled={busy}
                onChange={(event) => setRecordType(event.target.value as DnsDiagRecordType)}
              >
                {RECORD_TYPES.map((type) => (
                  <option key={type} value={type}>
                    {type}
                  </option>
                ))}
              </select>
            </label>
            <Button
              type="submit"
              data-testid="dns-diag-run"
              aria-label="开始 DNS 诊断"
              disabled={busy}
              className="sm:mb-0"
            >
              {busy ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <Search aria-hidden />
              )}
              {busy ? "诊断中…" : "开始诊断"}
            </Button>
          </div>
          <p className="text-[11px] leading-relaxed text-muted-foreground">
            仅支持纯域名（不含协议、端口、路径或通配符；国际化域名请使用 Punycode 形式）；记录类型支持 A / AAAA /
            CNAME / TXT / MX / NS。诊断只读配置并调用核心真实查询，不写运行配置或数据库。
          </p>
        </form>

        {busy && (
          <div
            role="status"
            className="flex items-center gap-2 rounded-lg border border-border bg-muted/20 px-3 py-2.5 text-xs text-muted-foreground"
          >
            <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
            <span>
              正在经核心 DNS 查询 {domain.trim() || "（空）"} 的 {recordType} 记录
              {data && !data.coreRunning ? "（主核心未运行，正在启动独立临时诊断核心并等待就绪）" : ""}
              …
            </span>
          </div>
        )}

        {errorText && !busy && (
          <div
            role="alert"
            data-testid="dns-diag-error"
            className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3 text-xs"
          >
            <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
            <div className="min-w-0 space-y-1">
              <div className="font-medium text-foreground">DNS 诊断失败</div>
              <p className="break-words leading-relaxed text-muted-foreground">{errorText}</p>
            </div>
          </div>
        )}

        {stale && (
          <div
            role="status"
            data-testid="dns-diag-stale"
            className="flex items-start gap-2.5 rounded-lg border border-status-warning/35 bg-status-warning/5 p-3 text-xs"
          >
            <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
            <p className="leading-relaxed break-words text-muted-foreground">
              DNS 设置或核心状态已变化，之前的诊断结果已失效并清空，请重新诊断。
            </p>
          </div>
        )}

        {report && (
          <section
            data-testid="dns-diag-result"
            className="space-y-4 rounded-lg border border-border p-3.5"
            aria-label="DNS 诊断结果"
          >
            <div className="flex flex-wrap items-center gap-2">
              <span
                data-testid="dns-diag-badge"
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium",
                  report.ok
                    ? "border-status-success/40 bg-status-success/10 text-status-success"
                    : "border-status-danger/40 bg-status-danger/10 text-status-danger",
                )}
              >
                {report.ok ? (
                  <CircleCheck className="size-3.5" aria-hidden />
                ) : (
                  <CircleAlert className="size-3.5" aria-hidden />
                )}
                {report.ok ? "解析成功" : "解析失败"}
              </span>
              <span className="text-xs text-muted-foreground" data-testid="dns-diag-meta">
                {report.domain} · {report.recordType} · 总耗时 {report.durationMs} ms ·{" "}
                {formatDateTime(report.checkedAtMs)}
              </span>
            </div>

            <p data-testid="dns-diag-summary" className="break-words text-sm leading-relaxed">
              {report.summary}
            </p>

            <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2 lg:grid-cols-4">
              <ResultItem label="DNS 状态码">
                <span data-testid="dns-diag-status">
                  {report.dnsStatusText}
                  {report.dnsStatus !== null ? `（${report.dnsStatus}）` : ""}
                </span>
              </ResultItem>
              <ResultItem label="核心查询耗时">
                <span data-testid="dns-diag-latency">
                  {report.queryLatencyMs !== null ? `${report.queryLatencyMs} ms` : "—（未执行查询）"}
                </span>
              </ResultItem>
              <ResultItem label="执行方式">
                <span data-testid="dns-diag-source">{executionSourceText(report)}</span>
              </ResultItem>
              <ResultItem label="配置快照">
                {report.context.overrideEnabled ? "DNS 覆写生效" : "跟随订阅 / 内核默认"} ·{" "}
                {report.context.enhancedMode}
                {report.context.restartRequired ? " · 需重启核心" : " · 已加载最新设置"}
              </ResultItem>
            </dl>

            <p
              data-testid="dns-diag-context-note"
              className="flex items-start gap-2 rounded-md border border-border bg-muted/20 px-3 py-2 text-[11px] leading-relaxed text-muted-foreground"
            >
              <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
              <span className="break-words">
                {report.context.note}
                {report.context.listen ? `（核心 DNS 监听：${report.context.listen}）` : ""}
              </span>
            </p>

            {report.error && (
              <div
                role="alert"
                className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3 text-xs"
              >
                <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                <p className="break-words leading-relaxed text-muted-foreground">{report.error}</p>
              </div>
            )}

            <div data-testid="dns-diag-answers" className="space-y-2">
              <div className="text-xs font-medium text-muted-foreground">
                解析答案（{report.answers.length} 条）
              </div>
              {report.answers.length === 0 ? (
                <p className="rounded-md border border-dashed border-border px-3 py-2.5 text-xs text-muted-foreground">
                  本次查询没有返回任何答案记录。
                </p>
              ) : (
                <ul className="space-y-1.5">
                  {report.answers.map((answer, index) => (
                    <li
                      key={`${answer.name}-${answer.recordType}-${index}`}
                      data-testid={`dns-diag-answer-${index}`}
                      className="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-md border border-border/70 bg-muted/20 px-3 py-2 font-mono text-[11px]"
                    >
                      <Badge variant="outline" className="text-[10px]">
                        {answer.recordType}
                      </Badge>
                      <span className="break-all text-foreground">{answer.data}</span>
                      <span className="text-muted-foreground">
                        TTL {answer.ttl !== null ? `${answer.ttl}s` : "—"}
                      </span>
                      <span className="break-all text-muted-foreground">{answer.name}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>

            <div data-testid="dns-diag-policy" className="space-y-1.5 rounded-md border border-border p-3">
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <span className="font-medium text-foreground">命中策略</span>
                {report.matchedPolicy ? (
                  <>
                    <Badge variant="default" className="text-[10px]">
                      {report.matchedPolicy.pattern}
                    </Badge>
                    <span className="break-all font-mono text-[11px] text-muted-foreground">
                      {report.matchedPolicy.servers.join("、")}
                    </span>
                  </>
                ) : (
                  <span className="text-muted-foreground">未命中</span>
                )}
              </div>
              <p
                data-testid="dns-diag-policy-note"
                className="text-[11px] leading-relaxed text-muted-foreground"
              >
                {report.policyNote}
              </p>
            </div>

            <div
              data-testid="dns-diag-fakeip"
              className="space-y-1.5 rounded-md border border-border p-3"
            >
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <span className="font-medium text-foreground">Fake-IP 判定</span>
                <Badge
                  variant={report.fakeIp.appliesToQuery ? "default" : "secondary"}
                  className="text-[10px]"
                >
                  {report.fakeIp.modeEnabled
                    ? report.fakeIp.appliesToQuery
                      ? "Fake-IP 会接管本次查询"
                      : "Fake-IP 不接管本次查询"
                    : "非 Fake-IP 模式"}
                </Badge>
                <span className="text-muted-foreground">
                  网段 <span className="font-mono text-[11px]">{report.fakeIp.range}</span>
                </span>
              </div>
              <dl className="grid gap-x-6 gap-y-1.5 text-[11px] text-muted-foreground sm:grid-cols-2">
                <div>
                  过滤命中：
                  <span className="text-foreground/90">
                    {report.fakeIp.filterPattern
                      ? `fake-ip-filter ${report.fakeIp.filterPattern}`
                      : "未命中 fake-ip-filter"}
                  </span>
                </div>
                <div>
                  监听实测：
                  <span className="text-foreground/90">
                    {report.fakeIp.probeChecked
                      ? report.fakeIp.observedIp
                        ? `返回 ${report.fakeIp.observedIp}（${
                            report.fakeIp.observedInRange ? "落在" : "不在"
                          } Fake-IP 网段）`
                        : "未返回 A 记录"
                      : "未执行实测"}
                  </span>
                </div>
              </dl>
              {report.fakeIp.probeError && (
                <p className="text-[11px] leading-relaxed text-status-warning">
                  未实测原因：{report.fakeIp.probeError}
                </p>
              )}
              <p
                data-testid="dns-diag-fakeip-note"
                className="text-[11px] leading-relaxed text-muted-foreground"
              >
                {report.fakeIp.note}
              </p>
            </div>
          </section>
        )}

        {!report && !busy && !errorText && !stale && data && (
          <div className="flex items-start gap-2 rounded-lg border border-dashed border-border px-3 py-3 text-xs leading-relaxed text-muted-foreground">
            <Network className="mt-0.5 size-3.5 shrink-0" aria-hidden />
            <p>
              输入域名与记录类型后点击「开始诊断」：结果包含解析答案、DNS 状态码、耗时、命中策略与 Fake-IP
              判定 / 实测，并随 DNS 设置与核心状态实时校验新鲜度。
            </p>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

function ResultItem({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="min-w-0 space-y-1">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="break-words text-sm font-medium text-foreground/90">{children}</dd>
    </div>
  );
}
