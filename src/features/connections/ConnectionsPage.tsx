import { useEffect, useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  Cable,
  CircleAlert,
  CircleCheck,
  CircleSlash,
  Info,
  LoaderCircle,
  RefreshCw,
  Search,
  X,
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
import { PageHeader } from "@/components/common/PageHeader";
import { CONNECTIONS_STATE_KEY, useCloseConnection, useConnectionsState } from "@/hooks/use-connections";
import type { ConnectionView } from "@/types/connections";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatDateTime, formatUptime } from "@/utils/format";

const SELECT_CLASS =
  "h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30";

type NoticeTone = "success" | "warning";

/** 命中策略 = 链路最后一项（Mihomo `chains` 顺序：末端节点 → … → 命中策略组） */
function policyOf(connection: ConnectionView): string {
  return connection.chains.length > 0 ? connection.chains[connection.chains.length - 1] : "";
}

/** 链路展示为 策略组 → … → 末端节点；直连为 `DIRECT` */
function chainText(connection: ConnectionView): string {
  return connection.chains.length > 0 ? [...connection.chains].reverse().join(" → ") : "—";
}

/** 目标主标题：域名优先，其次嗅探域名，最后目标 IP */
function targetTitle(connection: ConnectionView): string {
  return connection.host || connection.sniffHost || connection.destinationIp || "—";
}

function ruleText(connection: ConnectionView): string {
  if (connection.rule && connection.rulePayload) {
    return `${connection.rule}, ${connection.rulePayload}`;
  }
  return connection.rule || connection.rulePayload || "—";
}

function formatAddress(ip: string, port: number): string {
  if (!ip && !port) return "—";
  if (!port) return ip || "—";
  return ip.includes(":") ? `[${ip}]:${port}` : `${ip}:${port}`;
}

function connectionHaystack(connection: ConnectionView): string {
  return [
    connection.host,
    connection.sniffHost ?? "",
    connection.destinationIp,
    String(connection.destinationPort),
    formatAddress(connection.destinationIp, connection.destinationPort),
    connection.sourceIp,
    String(connection.sourcePort),
    connection.process ?? "",
    connection.processPath ?? "",
    connection.rule,
    connection.rulePayload,
    connection.chains.join(" "),
    connection.network,
    connection.kind,
  ]
    .join("\n")
    .toLowerCase();
}

function NoticeBanner({
  tone,
  text,
  onClose,
}: {
  tone: NoticeTone;
  text: string;
  onClose: () => void;
}) {
  return (
    <div
      role={tone === "warning" ? "alert" : "status"}
      data-testid="connections-notice"
      className={cn(
        "mb-4 flex items-start justify-between gap-3 rounded-lg border px-4 py-3 text-sm",
        tone === "warning"
          ? "border-status-warning/40 bg-status-warning/10 text-status-warning"
          : "border-status-success/40 bg-status-success/10 text-status-success",
      )}
    >
      <div className="flex min-w-0 items-start gap-2.5">
        {tone === "warning" ? (
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
        ) : (
          <CircleCheck className="mt-0.5 size-4 shrink-0" aria-hidden />
        )}
        <span className="min-w-0 break-words">{text}</span>
      </div>
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        className="shrink-0"
        aria-label="关闭提示"
        onClick={onClose}
      >
        <X aria-hidden />
      </Button>
    </div>
  );
}

function OverviewStat({
  label,
  value,
  hint,
  testId,
}: {
  label: string;
  value: string;
  hint?: string;
  testId: string;
}) {
  return (
    <div className="rounded-md border border-border/70 bg-muted/20 px-3 py-2">
      <div className="text-[11px] text-muted-foreground">{label}</div>
      <div className="mt-0.5 truncate text-sm font-medium tabular-nums" data-testid={testId} title={value}>
        {value}
      </div>
      {hint && <div className="mt-0.5 truncate text-[11px] text-muted-foreground">{hint}</div>}
    </div>
  );
}

function ConnectionsLoading() {
  return (
    <div className="space-y-4" data-testid="connections-loading">
      <Skeleton className="h-20 w-full" />
      <Skeleton className="h-16 w-full" />
      <Skeleton className="h-56 w-full" />
    </div>
  );
}

export function ConnectionsPage() {
  const queryClient = useQueryClient();
  const stateQuery = useConnectionsState();
  const state = stateQuery.data;
  const closeMutation = useCloseConnection();

  const [keyword, setKeyword] = useState("");
  const [networkFilter, setNetworkFilter] = useState("all");
  const [policyFilter, setPolicyFilter] = useState("all");
  const [confirmingId, setConfirmingId] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ tone: NoticeTone; text: string } | null>(null);

  const connections = useMemo(() => state?.ready ? state.connections : [], [state]);
  const refreshing = stateQuery.isFetching;

  const policyOptions = useMemo(() => {
    const names = new Set<string>();
    for (const connection of connections) {
      const policy = policyOf(connection);
      if (policy) names.add(policy);
    }
    return Array.from(names).sort((a, b) => a.localeCompare(b, "zh-CN"));
  }, [connections]);

  // 选中的策略不在当前列表中（连接已关闭）时回到「全部」，下拉框始终展示有效值
  const activePolicy =
    policyFilter === "all" || policyOptions.includes(policyFilter) ? policyFilter : "all";

  const filtered = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return connections.filter((connection) => {
      if (networkFilter !== "all" && connection.network !== networkFilter) return false;
      if (activePolicy !== "all" && policyOf(connection) !== activePolicy) return false;
      if (!kw) return true;
      return connectionHaystack(connection).includes(kw);
    });
  }, [connections, keyword, networkFilter, activePolicy]);

  const hasActiveFilter =
    keyword.trim() !== "" || networkFilter !== "all" || activePolicy !== "all";

  // 待确认关闭的连接已消失（已被关闭 / 核心停止）时退出确认态
  useEffect(() => {
    if (confirmingId && !connections.some((connection) => connection.id === confirmingId)) {
      setConfirmingId(null);
    }
  }, [confirmingId, connections]);

  // 核心停止 / 不可用时清空确认态与提示，避免对不存在的连接操作
  useEffect(() => {
    if (!state?.ready) {
      setConfirmingId(null);
      setNotice(null);
    }
  }, [state?.ready]);

  const clearFilters = () => {
    setKeyword("");
    setNetworkFilter("all");
    setPolicyFilter("all");
  };

  const handleClose = async (connection: ConnectionView) => {
    const target = targetTitle(connection);
    try {
      await closeMutation.mutateAsync(connection.id);
      setConfirmingId(null);
      setNotice({ tone: "success", text: `已关闭到 ${target} 的连接。` });
    } catch (error) {
      setConfirmingId(null);
      setNotice({
        tone: "warning",
        text: `关闭连接失败：${getErrorMessage(error, "请稍后重试")}`,
      });
    }
  };

  return (
    <>
      <PageHeader
        title="连接"
        description="实时展示运行中 Mihomo 核心的活跃连接：目标、来源、进程（核心提供时）、命中规则、策略链路、上下行流量与持续时间。数据来自核心 Connections API，每 2 秒自动刷新，不写入 SQLite；关闭连接会立即断开该会话。"
        badge={<Badge variant="secondary">P4 · 连接监控</Badge>}
        actions={
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="connections-refresh"
            onClick={() => void queryClient.invalidateQueries({ queryKey: CONNECTIONS_STATE_KEY })}
            disabled={refreshing}
          >
            <RefreshCw className={cn(refreshing && "animate-spin")} aria-hidden />
            刷新
          </Button>
        }
      />

      {notice && (
        <NoticeBanner tone={notice.tone} text={notice.text} onClose={() => setNotice(null)} />
      )}

      {stateQuery.isPending && <ConnectionsLoading />}

      {stateQuery.isError && (
        <Card data-testid="connections-error">
          <CardContent className="flex flex-col gap-3 p-5">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取连接状态</div>
                <p className="text-muted-foreground">
                  {getErrorMessage(
                    stateQuery.error,
                    "未获取到 IPC 响应，请确认桌面应用正在运行。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => void stateQuery.refetch()}
              >
                <RefreshCw aria-hidden />
                重试
              </Button>
            </div>
          </CardContent>
        </Card>
      )}

      {state && (
        <div className="space-y-4">
          <Card data-testid="connections-overview">
            <CardContent className="grid gap-3 p-4 sm:grid-cols-2 lg:grid-cols-5">
              <OverviewStat
                label="核心状态"
                value={
                  state.ready
                    ? "运行中 · 已就绪"
                    : state.running
                      ? "运行中 · 未就绪"
                      : "未运行"
                }
                testId="connections-core-status"
              />
              <OverviewStat
                label="活跃连接"
                value={state.ready ? `${state.connections.length} 条` : "—"}
                hint={state.ready && hasActiveFilter ? `匹配 ${filtered.length} 条` : undefined}
                testId="connections-count"
              />
              <OverviewStat
                label="核心累计上行（自启动起）"
                value={formatBytes(state.totalUploadBytes)}
                testId="connections-total-upload"
              />
              <OverviewStat
                label="核心累计下行（自启动起）"
                value={formatBytes(state.totalDownloadBytes)}
                testId="connections-total-download"
              />
              <OverviewStat
                label="最近刷新"
                value={formatDateTime(state.updatedAtMs)}
                hint="每 2 秒自动刷新"
                testId="connections-updated-at"
              />
            </CardContent>
          </Card>

          {!state.ready && (
            <Card data-testid="connections-unavailable">
              <CardContent className="flex flex-col gap-3 p-5">
                <div className="flex items-start gap-2.5">
                  {state.running ? (
                    <LoaderCircle className="mt-0.5 size-4 shrink-0 animate-spin text-status-warning" aria-hidden />
                  ) : (
                    <CircleSlash className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
                  )}
                  <div className="space-y-1 text-sm">
                    <div className="font-medium" data-testid="connections-unavailable-title">
                      {state.running ? "核心运行中，但暂时无法读取连接列表" : "Mihomo 核心未运行"}
                    </div>
                    <p className="break-words text-muted-foreground" data-testid="connections-unavailable-message">
                      {state.message ?? "未获取到核心 Connections API 的响应。"}
                    </p>
                  </div>
                </div>
                <p className="text-xs text-muted-foreground">
                  {state.running
                    ? "请确认核心已完成启动；页面每 2 秒自动重试，也可以点击右上角「刷新」。"
                    : "请先在仪表盘启动核心；核心就绪后本页会自动显示实时连接（每 2 秒刷新），无需手动导入或伪造数据。"}
                </p>
              </CardContent>
            </Card>
          )}

          {state.ready && state.message && (
            <div
              role="status"
              data-testid="connections-truncated"
              className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-3 py-2 text-xs text-status-warning"
            >
              <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
              <span className="min-w-0 break-words">{state.message}</span>
            </div>
          )}

          {state.ready && connections.length === 0 && (
            <Card data-testid="connections-empty">
              <CardContent className="flex flex-col items-center gap-2 px-6 py-10 text-center">
                <Cable className="size-6 text-muted-foreground" aria-hidden />
                <div className="text-sm font-medium">当前没有活跃连接</div>
                <p className="max-w-md text-xs text-muted-foreground">
                  通过系统代理、TUN 或混合端口产生流量后，核心的实时连接会出现在这里；页面每 2 秒自动刷新。
                </p>
              </CardContent>
            </Card>
          )}

          {state.ready && connections.length > 0 && (
            <>
              <Card>
                <CardHeader className="pb-3">
                  <CardTitle className="flex items-center gap-2 text-base">
                    <Search className="size-4 text-muted-foreground" aria-hidden />
                    搜索与筛选
                  </CardTitle>
                  <CardDescription>
                    关键词匹配目标域名 / IP / 端口、来源、进程名与路径、命中规则、策略链路；关闭连接前会要求二次确认。
                  </CardDescription>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_150px_170px_auto] sm:items-end">
                    <div className="space-y-1">
                      <label htmlFor="connections-search" className="text-xs text-muted-foreground">
                        关键词
                      </label>
                      <Input
                        id="connections-search"
                        data-testid="connections-search"
                        value={keyword}
                        onChange={(event) => setKeyword(event.target.value)}
                        placeholder="搜索域名 / IP / 端口 / 进程 / 规则 / 策略"
                        autoComplete="off"
                        spellCheck={false}
                      />
                    </div>
                    <div className="space-y-1">
                      <label
                        htmlFor="connections-filter-network"
                        className="text-xs text-muted-foreground"
                      >
                        网络类型
                      </label>
                      <select
                        id="connections-filter-network"
                        data-testid="connections-filter-network"
                        className={SELECT_CLASS}
                        value={networkFilter}
                        onChange={(event) => setNetworkFilter(event.target.value)}
                      >
                        <option value="all">全部网络</option>
                        <option value="tcp">TCP</option>
                        <option value="udp">UDP</option>
                      </select>
                    </div>
                    <div className="space-y-1">
                      <label
                        htmlFor="connections-filter-policy"
                        className="text-xs text-muted-foreground"
                      >
                        命中策略
                      </label>
                      <select
                        id="connections-filter-policy"
                        data-testid="connections-filter-policy"
                        className={SELECT_CLASS}
                        value={activePolicy}
                        onChange={(event) => setPolicyFilter(event.target.value)}
                      >
                        <option value="all">全部策略</option>
                        {policyOptions.map((policy) => (
                          <option key={policy} value={policy}>
                            {policy}
                          </option>
                        ))}
                      </select>
                    </div>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      data-testid="connections-clear-filters"
                      onClick={clearFilters}
                      disabled={!hasActiveFilter}
                    >
                      <X aria-hidden />
                      清空筛选
                    </Button>
                  </div>
                  <div className="text-xs text-muted-foreground" data-testid="connections-match-count">
                    匹配 {filtered.length} 条 / 共 {connections.length} 条活跃连接
                  </div>
                </CardContent>
              </Card>

              {filtered.length === 0 ? (
                <Card data-testid="connections-empty-filtered">
                  <CardContent className="flex flex-col items-center gap-2 px-6 py-8 text-center">
                    <Search className="size-5 text-muted-foreground" aria-hidden />
                    <div className="text-sm font-medium">没有匹配当前搜索或筛选条件的连接</div>
                    <p className="text-xs text-muted-foreground">
                      调整关键词、网络类型或命中策略，或清空筛选查看全部活跃连接。
                    </p>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      data-testid="connections-empty-clear"
                      onClick={clearFilters}
                    >
                      清空筛选
                    </Button>
                  </CardContent>
                </Card>
              ) : (
                <Card>
                  <CardHeader className="pb-0">
                    <CardTitle className="flex items-center gap-2 text-base">
                      <Activity className="size-4 text-muted-foreground" aria-hidden />
                      活跃连接
                    </CardTitle>
                    <CardDescription>
                      核心返回的连接列表（仅白名单字段）；「核心未提供」表示核心本次未返回进程信息。
                    </CardDescription>
                  </CardHeader>
                  <CardContent className="px-0 pb-0">
                    <div className="overflow-x-auto">
                      <table
                        className="w-full min-w-[1120px] border-collapse text-left text-sm"
                        data-testid="connections-table"
                      >
                        <thead>
                          <tr className="border-y border-border bg-muted/30 text-xs text-muted-foreground">
                            <th className="px-3 py-2 font-medium">目标</th>
                            <th className="px-3 py-2 font-medium">来源</th>
                            <th className="px-3 py-2 font-medium">进程</th>
                            <th className="px-3 py-2 font-medium">命中规则</th>
                            <th className="px-3 py-2 font-medium">策略与链路</th>
                            <th className="px-3 py-2 font-medium">流量</th>
                            <th className="px-3 py-2 font-medium">连接时间</th>
                            <th className="px-3 py-2 font-medium">状态</th>
                            <th className="px-3 py-2 font-medium">操作</th>
                          </tr>
                        </thead>
                        <tbody>
                          {filtered.map((connection) => {
                            const confirming = confirmingId === connection.id;
                            const closing =
                              closeMutation.isPending && closeMutation.variables === connection.id;
                            const duration =
                              connection.startedAtMs !== null
                                ? formatUptime(
                                    Math.max(0, state.updatedAtMs - connection.startedAtMs) / 1000,
                                  )
                                : null;
                            const showSniff =
                              connection.sniffHost !== null &&
                              connection.host !== "" &&
                              connection.sniffHost !== connection.host;
                            return (
                              <tr
                                key={connection.id}
                                data-testid="connection-row"
                                data-connection-id={connection.id}
                                className="border-b border-border/70 align-top last:border-b-0 hover:bg-muted/20"
                              >
                                <td className="px-3 py-3">
                                  <div className="flex max-w-[240px] flex-col gap-1">
                                    <div className="flex flex-wrap items-center gap-1.5">
                                      <span
                                        className="break-all font-medium"
                                        data-testid="conn-target-host"
                                      >
                                        {targetTitle(connection)}
                                      </span>
                                      <Badge
                                        variant="outline"
                                        className="uppercase"
                                        data-testid="conn-network"
                                      >
                                        {connection.network || "—"}
                                      </Badge>
                                      {connection.kind && (
                                        <Badge variant="secondary" data-testid="conn-kind">
                                          {connection.kind}
                                        </Badge>
                                      )}
                                    </div>
                                    <span
                                      className="break-all text-xs text-muted-foreground"
                                      data-testid="conn-target-addr"
                                    >
                                      {formatAddress(
                                        connection.destinationIp,
                                        connection.destinationPort,
                                      )}
                                    </span>
                                    {showSniff && (
                                      <span
                                        className="break-all text-[11px] text-muted-foreground"
                                        data-testid="conn-sniff-host"
                                      >
                                        嗅探：{connection.sniffHost}
                                      </span>
                                    )}
                                  </div>
                                </td>
                                <td className="px-3 py-3">
                                  <span
                                    className="break-all text-xs text-muted-foreground"
                                    data-testid="conn-source-addr"
                                  >
                                    {formatAddress(connection.sourceIp, connection.sourcePort)}
                                  </span>
                                </td>
                                <td className="px-3 py-3">
                                  {connection.process || connection.processPath ? (
                                    <div className="flex max-w-[190px] flex-col gap-0.5">
                                      <span
                                        className="truncate text-xs font-medium"
                                        title={connection.process ?? undefined}
                                        data-testid="conn-process-name"
                                      >
                                        {connection.process ?? "—"}
                                      </span>
                                      {connection.processPath && (
                                        <span
                                          className="truncate text-[11px] text-muted-foreground"
                                          title={connection.processPath}
                                          data-testid="conn-process-path"
                                        >
                                          {connection.processPath}
                                        </span>
                                      )}
                                    </div>
                                  ) : (
                                    <span
                                      className="text-xs text-muted-foreground"
                                      title="核心本次未返回进程信息；核心配置启用 find-process-mode: always 后可提供进程名与路径"
                                      data-testid="conn-process-empty"
                                    >
                                      核心未提供
                                    </span>
                                  )}
                                </td>
                                <td className="px-3 py-3">
                                  <span
                                    className="block max-w-[200px] break-all font-mono text-[11px] leading-relaxed"
                                    data-testid="conn-rule-text"
                                  >
                                    {ruleText(connection)}
                                  </span>
                                </td>
                                <td className="px-3 py-3">
                                  <div className="flex max-w-[190px] flex-col items-start gap-1">
                                    {policyOf(connection) && (
                                      <Badge variant="secondary" data-testid="conn-policy-name">
                                        {policyOf(connection)}
                                      </Badge>
                                    )}
                                    <span
                                      className="break-all text-[11px] text-muted-foreground"
                                      data-testid="conn-policy-chain"
                                    >
                                      {chainText(connection)}
                                    </span>
                                  </div>
                                </td>
                                <td className="px-3 py-3">
                                  <div className="flex flex-col gap-1 text-xs tabular-nums">
                                    <span className="flex items-center gap-1">
                                      <ArrowUp className="size-3 text-status-warning" aria-hidden />
                                      <span data-testid="conn-upload">
                                        {formatBytes(connection.uploadBytes)}
                                      </span>
                                    </span>
                                    <span className="flex items-center gap-1">
                                      <ArrowDown className="size-3 text-status-success" aria-hidden />
                                      <span data-testid="conn-download">
                                        {formatBytes(connection.downloadBytes)}
                                      </span>
                                    </span>
                                  </div>
                                </td>
                                <td className="px-3 py-3">
                                  <div className="flex flex-col gap-0.5 text-xs">
                                    <span data-testid="conn-start-time">
                                      {connection.startedAtMs !== null
                                        ? formatDateTime(connection.startedAtMs)
                                        : connection.startedAtText || "—"}
                                    </span>
                                    {duration && (
                                      <span
                                        className="text-[11px] text-muted-foreground"
                                        data-testid="conn-duration"
                                      >
                                        已持续 {duration}
                                      </span>
                                    )}
                                  </div>
                                </td>
                                <td className="px-3 py-3">
                                  <Badge
                                    variant="outline"
                                    className="border-status-success/40 bg-status-success/10 text-status-success"
                                    data-testid="conn-status"
                                  >
                                    活跃
                                  </Badge>
                                </td>
                                <td className="px-3 py-3">
                                  {confirming ? (
                                    <div
                                      className="flex w-[150px] flex-col gap-1.5 rounded-md border border-status-warning/40 bg-status-warning/5 p-2"
                                      data-testid="conn-confirm-panel"
                                    >
                                      <span className="text-[11px] leading-snug text-status-warning">
                                        确认立即断开该连接？
                                      </span>
                                      <div className="flex items-center gap-1.5">
                                        <Button
                                          type="button"
                                          variant="destructive"
                                          size="xs"
                                          data-testid="conn-confirm"
                                          onClick={() => void handleClose(connection)}
                                          disabled={closing}
                                        >
                                          {closing && (
                                            <LoaderCircle className="animate-spin" aria-hidden />
                                          )}
                                          确认关闭
                                        </Button>
                                        <Button
                                          type="button"
                                          variant="ghost"
                                          size="xs"
                                          data-testid="conn-cancel"
                                          onClick={() => setConfirmingId(null)}
                                          disabled={closing}
                                        >
                                          取消
                                        </Button>
                                      </div>
                                    </div>
                                  ) : (
                                    <Button
                                      type="button"
                                      variant="outline"
                                      size="xs"
                                      data-testid="conn-close"
                                      onClick={() => {
                                        setNotice(null);
                                        setConfirmingId(connection.id);
                                      }}
                                      disabled={closeMutation.isPending}
                                    >
                                      <CircleSlash aria-hidden />
                                      关闭
                                    </Button>
                                  )}
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>
                  </CardContent>
                </Card>
              )}
            </>
          )}

          <p className="text-xs text-muted-foreground" data-testid="connections-footnote">
            实时连接仅来自运行中核心的 Connections API，不持久化到 SQLite；关闭连接会立即断开对应的客户端会话；核心停止后列表自动清空。
          </p>
        </div>
      )}
    </>
  );
}
