import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import {
  ArrowUpDown,
  Check,
  CircleAlert,
  CircleCheck,
  Layers,
  LoaderCircle,
  Play,
  PowerOff,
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
import {
  PROXIES_VIEW_KEY,
  useMihomoProxies,
  useSelectProxy,
  useTestProxiesDelay,
  useTestProxyDelay,
} from "@/hooks/use-proxies";
import type { ProxyDelayResult, ProxyGroupView, ProxyNodeView } from "@/types/proxy";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatTime } from "@/utils/format";

/** 与后端 `MAX_BATCH_TEST_NAMES` 保持一致 */
const MAX_BATCH_TEST = 200;
const DEFAULT_TEST_URL = "http://www.gstatic.com/generate_204";

type NoticeTone = "success" | "warning";

interface Notice {
  tone: NoticeTone;
  text: string;
}

type DelayDisplay =
  | { kind: "untested" }
  | { kind: "testing" }
  | { kind: "ok"; delayMs: number }
  | { kind: "failed"; error: string };

type Switching = { group: string; name: string } | null;

const GROUP_TYPE_LABELS: Record<string, string> = {
  selector: "手动选择",
  urltest: "自动测速",
  fallback: "故障转移",
  loadbalance: "负载均衡",
  relay: "链式代理",
  smart: "智能选择",
  compatible: "兼容",
};

const NODE_TYPE_LABELS: Record<string, string> = {
  http: "HTTP",
  https: "HTTPS",
  socks5: "SOCKS5",
  shadowsocks: "Shadowsocks",
  ss: "Shadowsocks",
  vmess: "VMess",
  vless: "VLESS",
  trojan: "Trojan",
  hysteria: "Hysteria",
  hysteria2: "Hysteria2",
  tuic: "TUIC",
  wireguard: "WireGuard",
  ssh: "SSH",
  snell: "Snell",
  mieru: "Mieru",
  anytls: "AnyTLS",
  direct: "DIRECT",
  reject: "REJECT",
};

const MODE_LABELS: Record<string, string> = {
  rule: "规则",
  global: "全局",
  direct: "直连",
};

function formatGroupType(type: string): string {
  return GROUP_TYPE_LABELS[type.toLowerCase()] ?? type;
}

function formatNodeType(type: string): string {
  return NODE_TYPE_LABELS[type.toLowerCase()] ?? type;
}

function formatMode(mode: string | null): string {
  if (!mode) return "未知";
  return MODE_LABELS[mode.toLowerCase()] ?? mode;
}

function formatEndpoint(node: ProxyNodeView): string {
  const host = node.server;
  const port = node.port;
  if (host && port != null) {
    return host.includes(":") && !host.startsWith("[") ? `[${host}]:${port}` : `${host}:${port}`;
  }
  if (host) return `${host}（端口未知）`;
  if (port != null) return `端口 ${port}（地址未知）`;
  return "服务器信息不可用（来自代理提供方或未配置静态节点）";
}

function delayToneClass(delayMs: number): string {
  if (delayMs < 200) return "border-status-success/40 bg-status-success/10 text-status-success";
  if (delayMs < 500) return "border-status-warning/40 bg-status-warning/10 text-status-warning";
  return "border-status-danger/40 bg-status-danger/10 text-status-danger";
}

/** 合并「本次会话测速结果」与「核心视图中的延迟 / 可用状态」，未测节点不显示任何延迟数值 */
function resolveDelayDisplay(
  name: string,
  node: ProxyNodeView | undefined,
  testingNames: ReadonlySet<string>,
  testResults: Readonly<Record<string, ProxyDelayResult>>,
): DelayDisplay {
  if (testingNames.has(name)) return { kind: "testing" };
  const result = testResults[name];
  if (result) {
    if (result.ok && result.delayMs != null) return { kind: "ok", delayMs: result.delayMs };
    return { kind: "failed", error: result.error ?? "测速失败" };
  }
  if (node?.delayMs != null) return { kind: "ok", delayMs: node.delayMs };
  if (node?.alive === false) {
    return {
      kind: "failed",
      error: "核心报告该节点当前不可用（最近一次测速失败或未通过健康检查）",
    };
  }
  return { kind: "untested" };
}

function DelayBadge({ display }: { display: DelayDisplay }) {
  const base = "gap-1 tabular-nums";
  if (display.kind === "testing") {
    return (
      <Badge variant="outline" className={cn(base, "border-border bg-muted/40 text-muted-foreground")}>
        <LoaderCircle className="animate-spin" aria-hidden />
        测速中
      </Badge>
    );
  }
  if (display.kind === "untested") {
    return (
      <Badge variant="outline" className={cn(base, "border-border text-muted-foreground")}>
        未测试
      </Badge>
    );
  }
  if (display.kind === "ok") {
    return (
      <Badge
        variant="outline"
        className={cn(base, delayToneClass(display.delayMs))}
        title={`核心实测延迟 ${display.delayMs} ms`}
      >
        {display.delayMs} ms
      </Badge>
    );
  }
  const label = display.error.includes("超时") ? "超时" : "失败";
  return (
    <Badge
      variant="outline"
      className={cn(base, "border-status-danger/40 bg-status-danger/10 text-status-danger")}
      title={display.error}
    >
      {label}
    </Badge>
  );
}

function AliveBadge({ alive }: { alive: boolean | null }) {
  if (alive === true) {
    return (
      <Badge
        variant="outline"
        className="border-status-success/35 text-status-success"
        title="核心通过 /proxies 报告的可用状态（alive）"
      >
        可用
      </Badge>
    );
  }
  if (alive === false) {
    return (
      <Badge
        variant="outline"
        className="border-status-danger/40 bg-status-danger/10 text-status-danger"
        title="核心报告该节点当前不可用（alive=false）"
      >
        不可用
      </Badge>
    );
  }
  return (
    <Badge variant="outline" className="border-border text-muted-foreground">
      状态未知
    </Badge>
  );
}

function memberKindLabel(member: string, groupNames: ReadonlySet<string>): string {
  if (member === "DIRECT") return "内置策略 · 直连";
  if (member === "REJECT" || member === "REJECT-DROP") return "内置策略 · 拒绝";
  if (groupNames.has(member)) return "代理组";
  return "内置策略";
}

interface ProxyGroupCardProps {
  group: ProxyGroupView;
  nodeByName: ReadonlyMap<string, ProxyNodeView>;
  groupNames: ReadonlySet<string>;
  testingNames: ReadonlySet<string>;
  testResults: Readonly<Record<string, ProxyDelayResult>>;
  switching: Switching;
  onSelect: (group: string, name: string) => void;
}

function ProxyGroupCard({
  group,
  nodeByName,
  groupNames,
  testingNames,
  testResults,
  switching,
  onSelect,
}: ProxyGroupCardProps) {
  return (
    <Card className="gap-4 py-5">
      <CardHeader className="gap-2 px-5">
        <div className="flex flex-wrap items-center gap-1.5">
          <CardTitle className="text-base break-all">{group.name}</CardTitle>
          <Badge variant="secondary" title={`Mihomo 类型：${group.type}`}>
            {formatGroupType(group.type)}
          </Badge>
          {group.selectable ? (
            <Badge variant="outline" className="border-status-info/40 text-status-info">
              可手动切换
            </Badge>
          ) : (
            <Badge variant="outline" className="border-border text-muted-foreground">
              由核心自动选择
            </Badge>
          )}
        </div>
        <CardDescription className="text-xs">
          当前选择：
          <span className="font-medium break-all text-foreground">{group.now ?? "—"}</span>
          {!group.selectable && (
            <span className="ml-1">（该类型组由核心自动选择，不可手动切换）</span>
          )}
        </CardDescription>
      </CardHeader>
      <CardContent className="px-5">
        {group.all.length === 0 ? (
          <p className="rounded-lg border border-dashed border-border px-3 py-4 text-center text-xs text-muted-foreground">
            该组没有可选成员
          </p>
        ) : (
          <ul className="divide-y divide-border/60 overflow-hidden rounded-lg border border-border/70">
            {group.all.map((member) => {
              const node = nodeByName.get(member);
              const isCurrent = group.now === member;
              const isSwitchingThis =
                switching?.group === group.name && switching.name === member;
              const display = node
                ? resolveDelayDisplay(member, node, testingNames, testResults)
                : null;
              const content = (
                <>
                  <span className="min-w-0 flex-1 space-y-0.5">
                    <span className="flex min-w-0 flex-wrap items-center gap-1.5">
                      <span className={cn("text-sm break-all", isCurrent && "font-semibold")}>
                        {member}
                      </span>
                      {isCurrent && (
                        <Check className="size-3.5 shrink-0 text-status-success" aria-hidden />
                      )}
                    </span>
                    <span className="block text-xs break-all text-muted-foreground">
                      {node
                        ? `${formatNodeType(node.type)} · ${formatEndpoint(node)}`
                        : memberKindLabel(member, groupNames)}
                    </span>
                  </span>
                  {node && display && <DelayBadge display={display} />}
                  {group.selectable && !isCurrent && (
                    <span
                      className={cn(
                        "shrink-0 text-xs",
                        isSwitchingThis ? "text-status-info" : "text-primary",
                      )}
                    >
                      {isSwitchingThis ? "切换中…" : "切换"}
                    </span>
                  )}
                </>
              );

              if (!group.selectable) {
                return (
                  <li
                    key={member}
                    className={cn(
                      "flex items-center gap-3 px-3 py-2",
                      isCurrent && "bg-status-success/5",
                    )}
                  >
                    {content}
                  </li>
                );
              }

              return (
                <li key={member}>
                  <button
                    type="button"
                    aria-label={`将代理组 ${group.name} 切换到 ${member}`}
                    aria-pressed={isCurrent}
                    disabled={isCurrent || switching !== null}
                    onClick={() => onSelect(group.name, member)}
                    className={cn(
                      "flex w-full items-center gap-3 px-3 py-2 text-left transition-colors",
                      "hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none",
                      "disabled:cursor-default disabled:hover:bg-transparent",
                      isCurrent && "bg-status-success/5",
                    )}
                  >
                    {content}
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}

interface NodeRowProps {
  node: ProxyNodeView;
  display: DelayDisplay;
  anyTesting: boolean;
  onTest: (name: string) => void;
}

function NodeRow({ node, display, anyTesting, onTest }: NodeRowProps) {
  const isTesting = display.kind === "testing";
  const failed = display.kind === "failed";
  return (
    <li className="flex flex-col gap-2 rounded-lg border border-border/70 px-3 py-2.5 sm:flex-row sm:items-center sm:justify-between">
      <div className="min-w-0 space-y-1">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-sm font-medium break-all">{node.name}</span>
          <Badge variant="secondary">{formatNodeType(node.type)}</Badge>
          {node.udp === true && (
            <Badge variant="outline" className="border-border text-muted-foreground">
              UDP
            </Badge>
          )}
          <AliveBadge alive={node.alive} />
        </div>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
          <span className="font-mono break-all">{formatEndpoint(node)}</span>
          {failed && <span className="break-words text-status-danger">{display.error}</span>}
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-2 self-start sm:self-center">
        <DelayBadge display={display} />
        <Button
          variant="outline"
          size="xs"
          aria-label={`测试节点 ${node.name}`}
          disabled={anyTesting}
          onClick={() => onTest(node.name)}
        >
          {isTesting ? (
            <LoaderCircle className="animate-spin" aria-hidden />
          ) : (
            <Play aria-hidden />
          )}
          {isTesting ? "测速中" : "测速"}
        </Button>
      </div>
    </li>
  );
}

export function ProxiesPage() {
  const queryClient = useQueryClient();
  const proxies = useMihomoProxies();
  const singleTest = useTestProxyDelay();
  const batchTest = useTestProxiesDelay();
  const selectMutation = useSelectProxy();

  const [notice, setNotice] = useState<Notice | null>(null);
  const [keyword, setKeyword] = useState("");
  const [typeFilter, setTypeFilter] = useState("all");
  const [sortByDelay, setSortByDelay] = useState(false);
  const [testResults, setTestResults] = useState<Record<string, ProxyDelayResult>>({});
  const [testingNames, setTestingNames] = useState<Set<string>>(() => new Set());
  const [switching, setSwitching] = useState<Switching>(null);

  const view = proxies.data;
  const ready = view?.ready === true;
  const groups = useMemo(() => view?.groups ?? [], [view]);
  const nodes = useMemo(() => view?.nodes ?? [], [view]);
  const nodeByName = useMemo(
    () => new Map(nodes.map((node) => [node.name, node])),
    [nodes],
  );
  const groupNames = useMemo(() => new Set(groups.map((group) => group.name)), [groups]);

  // 核心未就绪时清空本次会话的测速结果与切换状态，避免展示过期数据
  useEffect(() => {
    if (!ready) {
      setTestingNames(new Set());
      setTestResults({});
      setSwitching(null);
    }
  }, [ready]);

  const nodeTypes = useMemo(() => {
    const unique = Array.from(new Set(nodes.map((node) => node.type)));
    return unique.sort((a, b) => formatNodeType(a).localeCompare(formatNodeType(b), "zh-CN"));
  }, [nodes]);

  useEffect(() => {
    if (typeFilter !== "all" && !nodeTypes.includes(typeFilter)) {
      setTypeFilter("all");
    }
  }, [nodeTypes, typeFilter]);

  const filteredNodes = useMemo(() => {
    const query = keyword.trim().toLowerCase();
    const filtered = nodes.filter((node) => {
      if (typeFilter !== "all" && node.type !== typeFilter) return false;
      if (!query) return true;
      const endpoint = `${node.server ?? ""}:${node.port ?? ""}`.toLowerCase();
      return node.name.toLowerCase().includes(query) || endpoint.includes(query);
    });
    if (!sortByDelay) return filtered;
    const effectiveDelay = (node: ProxyNodeView): number | null => {
      const result = testResults[node.name];
      if (result) return result.ok ? result.delayMs : null;
      return node.delayMs;
    };
    return [...filtered].sort((left, right) => {
      const leftDelay = effectiveDelay(left);
      const rightDelay = effectiveDelay(right);
      if (leftDelay == null && rightDelay == null) {
        return left.name.localeCompare(right.name, "zh-CN");
      }
      if (leftDelay == null) return 1;
      if (rightDelay == null) return -1;
      return leftDelay - rightDelay;
    });
  }, [nodes, keyword, typeFilter, sortByDelay, testResults]);

  const anyTesting = testingNames.size > 0 || batchTest.isPending;
  const refreshing = proxies.isFetching;

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: PROXIES_VIEW_KEY });
  };

  const clearFilters = () => {
    setKeyword("");
    setTypeFilter("all");
  };

  const handleTestNode = async (name: string) => {
    if (anyTesting) return;
    setTestingNames(new Set([name]));
    try {
      const result = await singleTest.mutateAsync({ name });
      setTestResults((prev) => ({ ...prev, [result.name]: result }));
    } catch (error) {
      setNotice({ tone: "warning", text: `测速失败：${getErrorMessage(error)}` });
    } finally {
      setTestingNames((prev) => {
        if (!prev.has(name)) return prev;
        const next = new Set(prev);
        next.delete(name);
        return next;
      });
    }
  };

  const handleBatchTest = async () => {
    if (anyTesting || filteredNodes.length === 0) return;
    const targets = filteredNodes.slice(0, MAX_BATCH_TEST);
    const names = targets.map((node) => node.name);
    const truncated = filteredNodes.length > targets.length;
    setTestingNames(new Set(names));
    try {
      const batch = await batchTest.mutateAsync({ names });
      setTestResults((prev) => {
        const next = { ...prev };
        for (const result of batch.results) {
          next[result.name] = result;
        }
        return next;
      });
      const okCount = batch.results.filter((result) => result.ok).length;
      const failedCount = batch.results.length - okCount;
      const suffix = truncated
        ? `；当前筛选共 ${filteredNodes.length} 个节点，单次最多测试 ${MAX_BATCH_TEST} 个，已测试前 ${targets.length} 个`
        : "";
      setNotice({
        tone: failedCount > 0 ? "warning" : "success",
        text: `批量测速完成：成功 ${okCount} 个，失败 ${failedCount} 个${failedCount > 0 ? "（超时或不可达的项已在列表中标注）" : ""}${suffix}`,
      });
    } catch (error) {
      setNotice({ tone: "warning", text: `批量测速失败：${getErrorMessage(error)}` });
    } finally {
      setTestingNames(new Set());
    }
  };

  const handleSelect = async (group: string, name: string) => {
    if (switching) return;
    setSwitching({ group, name });
    try {
      const updated = await selectMutation.mutateAsync({ group, name });
      const now = updated.groups.find((item) => item.name === group)?.now ?? name;
      setNotice({ tone: "success", text: `已切换「${group}」当前节点为「${now}」` });
    } catch (error) {
      setNotice({ tone: "warning", text: `切换失败：${getErrorMessage(error)}` });
    } finally {
      setSwitching(null);
    }
  };

  return (
    <>
      <PageHeader
        title="代理"
        description="代理组、节点、真实延迟测试与 Selector 切换。数据全部来自运行中的 Mihomo Controller API（经 Rust 白名单转发，不暴露 Secret 与节点凭据）；延迟由核心发起真实请求测得。"
        badge={<Badge variant="secondary">P2 · 代理组与延迟测试</Badge>}
        actions={
          <Button variant="outline" size="sm" onClick={refresh} disabled={refreshing}>
            <RefreshCw className={cn(refreshing && "animate-spin")} aria-hidden />
            刷新
          </Button>
        }
      />

      {notice && (
        <div
          role="status"
          className={cn(
            "mb-6 flex items-start justify-between gap-3 rounded-lg border px-4 py-3 text-sm",
            notice.tone === "warning"
              ? "border-status-warning/40 bg-status-warning/10 text-status-warning"
              : "border-status-success/40 bg-status-success/10 text-status-success",
          )}
        >
          <div className="flex min-w-0 items-start gap-2.5">
            {notice.tone === "warning" ? (
              <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
            ) : (
              <CircleCheck className="mt-0.5 size-4 shrink-0" aria-hidden />
            )}
            <span className="min-w-0 break-words">{notice.text}</span>
          </div>
          <Button
            variant="ghost"
            size="icon-sm"
            className="shrink-0"
            aria-label="关闭提示"
            onClick={() => setNotice(null)}
          >
            <X className="size-3.5" aria-hidden />
          </Button>
        </div>
      )}

      {proxies.isPending && !view && (
        <div className="space-y-6" aria-busy="true" aria-label="正在读取代理数据">
          <div className="space-y-2">
            <Skeleton className="h-5 w-24" />
            <Skeleton className="h-3 w-80 max-w-full" />
          </div>
          <div className="grid gap-4 xl:grid-cols-2">
            {Array.from({ length: 2 }).map((_, index) => (
              <Skeleton key={index} className="h-48 w-full rounded-xl" />
            ))}
          </div>
          <div className="space-y-2">
            <Skeleton className="h-5 w-20" />
            {Array.from({ length: 4 }).map((_, index) => (
              <Skeleton key={index} className="h-14 w-full rounded-lg" />
            ))}
          </div>
        </div>
      )}

      {proxies.isError && !view && (
        <Card>
          <CardContent className="flex flex-col gap-3">
            <div
              role="alert"
              className="flex items-start gap-2.5 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4 text-sm"
            >
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1">
                <div className="font-medium">无法读取代理数据</div>
                <p className="text-muted-foreground">
                  {getErrorMessage(proxies.error, "未获取到 IPC 响应，请确认桌面后端已启动。")}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void proxies.refetch()}
                disabled={proxies.isFetching}
              >
                <RefreshCw
                  className={cn("size-3.5", proxies.isFetching && "animate-spin")}
                  aria-hidden
                />
                重试
              </Button>
            </div>
          </CardContent>
        </Card>
      )}

      {proxies.isError && view && (
        <div
          role="alert"
          className="mb-6 flex items-start gap-2.5 rounded-lg border border-status-warning/30 bg-status-warning/5 px-4 py-3 text-sm text-status-warning"
        >
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <span className="min-w-0 break-words">
            刷新代理数据失败：{getErrorMessage(proxies.error)}
          </span>
        </div>
      )}

      {view && !view.running && (
        <Card>
          <CardContent className="flex flex-col items-center justify-center gap-3 py-10 text-center">
            <div className="flex size-12 items-center justify-center rounded-xl bg-muted text-muted-foreground">
              <PowerOff className="size-6" aria-hidden />
            </div>
            <div className="space-y-1">
              <h2 className="text-base font-semibold">Mihomo 核心未运行</h2>
              <p className="mx-auto max-w-xl text-sm text-muted-foreground">
                {view.message ??
                  "请先在仪表盘启动核心，再回到此页查看代理组、测试延迟并切换节点。"}
              </p>
              <p className="mx-auto max-w-xl text-xs text-muted-foreground">
                核心未运行时不展示任何代理条目，也不会向 Controller 发起请求或测速。
              </p>
            </div>
            <div className="flex flex-wrap items-center justify-center gap-2">
              <Button asChild size="sm">
                <Link to="/dashboard">前往仪表盘启动核心</Link>
              </Button>
              <Button variant="outline" size="sm" onClick={refresh} disabled={refreshing}>
                <RefreshCw
                  className={cn("size-3.5", refreshing && "animate-spin")}
                  aria-hidden
                />
                重新检测
              </Button>
            </div>
          </CardContent>
        </Card>
      )}

      {view && view.running && !view.ready && (
        <Card>
          <CardContent className="flex flex-col items-center justify-center gap-3 py-10 text-center">
            <div className="flex size-12 items-center justify-center rounded-xl bg-status-warning/10 text-status-warning">
              <CircleAlert className="size-6" aria-hidden />
            </div>
            <div className="space-y-1">
              <h2 className="text-base font-semibold">核心运行中，但暂时无法读取代理数据</h2>
              <p role="alert" className="mx-auto max-w-xl text-sm text-status-warning">
                {view.message ?? "Controller 尚未就绪或请求失败。"}
              </p>
              <p className="mx-auto max-w-xl text-xs text-muted-foreground">
                请稍候重试；若持续失败，请到仪表盘停止并重新启动核心（可能是 Controller
                尚未就绪或 Secret 不一致）。
              </p>
            </div>
            <Button variant="outline" size="sm" onClick={refresh} disabled={refreshing}>
              <RefreshCw
                className={cn("size-3.5", refreshing && "animate-spin")}
                aria-hidden
              />
              重新检测
            </Button>
          </CardContent>
        </Card>
      )}

      {view && view.ready && groups.length === 0 && nodes.length === 0 && (
        <Card>
          <CardContent className="flex flex-col items-center justify-center gap-3 py-10 text-center">
            <div className="flex size-12 items-center justify-center rounded-xl bg-muted text-muted-foreground">
              <Layers className="size-6" aria-hidden />
            </div>
            <div className="space-y-1">
              <h2 className="text-base font-semibold">暂无可用的代理组与节点</h2>
              <p className="mx-auto max-w-xl text-sm text-muted-foreground">
                当前运行配置只包含内置的直连 / 拒绝策略。请到「配置」导入本地 YAML
                或远程订阅并启用，再回到这里测速与切换节点。
              </p>
            </div>
            <Button asChild size="sm">
              <Link to="/profiles">前往配置</Link>
            </Button>
          </CardContent>
        </Card>
      )}

      {view && view.ready && (groups.length > 0 || nodes.length > 0) && (
        <>
          {groups.length > 0 && (
            <section className="mb-6 space-y-3" aria-label="代理组">
              <div className="flex flex-wrap items-end justify-between gap-2">
                <div className="space-y-0.5">
                  <h2 className="text-base font-semibold">代理组</h2>
                  <p className="text-xs text-muted-foreground">
                    Selector 组可点击成员切换当前节点；其余类型组由核心自动选择，仅只读展示。
                    运行模式：{formatMode(view.mode)}。
                  </p>
                </div>
                <span className="text-xs text-muted-foreground">
                  共 {groups.length} 个组 · 更新于 {formatTime(view.updatedAtMs)}
                </span>
              </div>
              <div className="grid gap-4 xl:grid-cols-2">
                {groups.map((group) => (
                  <ProxyGroupCard
                    key={group.name}
                    group={group}
                    nodeByName={nodeByName}
                    groupNames={groupNames}
                    testingNames={testingNames}
                    testResults={testResults}
                    switching={switching}
                    onSelect={(groupName, member) => void handleSelect(groupName, member)}
                  />
                ))}
              </div>
            </section>
          )}

          <section aria-label="节点" className="space-y-3">
            <div className="flex flex-wrap items-end justify-between gap-2">
              <div className="space-y-0.5">
                <h2 className="text-base font-semibold">节点</h2>
                <p className="text-xs text-muted-foreground">
                  展示全部真实节点（不含内置策略与代理组）。服务器地址与端口来自运行配置静态
                  proxies；代理提供方节点无法补充。
                </p>
              </div>
            </div>

            <Card>
              <CardHeader className="gap-3">
                <div className="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
                  <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center">
                    <div className="relative w-full sm:w-60">
                      <Search
                        className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                        aria-hidden
                      />
                      <Input
                        value={keyword}
                        onChange={(event) => setKeyword(event.target.value)}
                        placeholder="搜索节点名称或服务器…"
                        aria-label="搜索节点名称或服务器"
                        className="pl-8"
                      />
                    </div>
                    <select
                      value={typeFilter}
                      onChange={(event) => setTypeFilter(event.target.value)}
                      aria-label="按协议筛选节点"
                      className="h-9 rounded-md border border-input bg-transparent px-2.5 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 dark:bg-input/30"
                    >
                      <option value="all">全部协议</option>
                      {nodeTypes.map((type) => (
                        <option key={type} value={type}>
                          {formatNodeType(type)}
                        </option>
                      ))}
                    </select>
                    <Button
                      variant={sortByDelay ? "default" : "outline"}
                      size="sm"
                      aria-pressed={sortByDelay}
                      onClick={() => setSortByDelay((value) => !value)}
                    >
                      <ArrowUpDown aria-hidden />
                      {sortByDelay ? "按延迟排序：开" : "按延迟排序"}
                    </Button>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => void handleBatchTest()}
                    disabled={filteredNodes.length === 0 || anyTesting}
                  >
                    {anyTesting ? (
                      <LoaderCircle className="animate-spin" aria-hidden />
                    ) : (
                      <Play aria-hidden />
                    )}
                    {anyTesting ? "测速中…" : "测速当前结果"}
                  </Button>
                </div>
                <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
                  <span>共 {nodes.length} 个节点</span>
                  <span>当前显示 {filteredNodes.length} 个</span>
                  <span>
                    排序：{sortByDelay ? "延迟升序（未测 / 失败在后）" : "核心返回名称顺序"}
                  </span>
                  {(keyword.trim() !== "" || typeFilter !== "all") && (
                    <button
                      type="button"
                      className="text-primary underline-offset-2 hover:underline"
                      onClick={clearFilters}
                    >
                      清除筛选
                    </button>
                  )}
                </div>
              </CardHeader>
              <CardContent className="space-y-3">
                {nodes.length === 0 ? (
                  <p className="rounded-lg border border-dashed border-border px-3 py-8 text-center text-xs text-muted-foreground">
                    运行配置中没有可测速的节点。
                  </p>
                ) : filteredNodes.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-border px-3 py-8 text-center text-xs text-muted-foreground">
                    没有匹配当前筛选条件的节点。
                    <button
                      type="button"
                      className="ml-1 text-primary underline-offset-2 hover:underline"
                      onClick={clearFilters}
                    >
                      清除筛选
                    </button>
                  </div>
                ) : (
                  <ul className="space-y-2">
                    {filteredNodes.map((node) => (
                      <NodeRow
                        key={node.name}
                        node={node}
                        display={resolveDelayDisplay(node.name, node, testingNames, testResults)}
                        anyTesting={anyTesting}
                        onTest={(name) => void handleTestNode(name)}
                      />
                    ))}
                  </ul>
                )}
              </CardContent>
            </Card>
          </section>

          <p className="mt-6 text-xs leading-relaxed text-muted-foreground">
            延迟由运行中的 Mihomo 核心发起真实 HTTP 请求测得（默认目标{" "}
            <span className="font-mono">{DEFAULT_TEST_URL}</span>
            ），需要节点可用且本机网络可达；超时或失败如实标注「超时 / 失败」，未测节点显示「未测试」而不显示
            0 ms。批量测速由 Rust 侧限制并发（最多 4 个并发请求、单次最多 {MAX_BATCH_TEST}{" "}
            个节点），单项失败不影响其余项。延迟颜色分档：&lt;200 ms / &lt;500 ms / ≥500
            ms。Selector 组的切换由核心持久化（profile.store-selected），重启核心后保持；其余类型组由核心自动选择。
            节点数据经 Rust 白名单读取，不包含节点凭据与 Controller Secret。
          </p>
        </>
      )}
    </>
  );
}
