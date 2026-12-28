import { useEffect, useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  CircleAlert,
  CircleCheck,
  GitBranch,
  Info,
  LoaderCircle,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  ShieldAlert,
  Trash2,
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
  useChainsState,
  useCreateChain,
  useDeleteChain,
  useSetChainEnabled,
  useUpdateChain,
} from "@/hooks/use-chains";
import { useStartMihomo, useStopMihomo } from "@/hooks/use-mihomo-control";
import { ChainDiagnosisPanel } from "./ChainDiagnosisPanel";
import type { ChainChangeResult, ChainProxyOption, ChainState, ChainView } from "@/types/chain";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime } from "@/utils/format";

/** 与后端 `chain::validate::CHAIN_GROUP_PREFIX` 保持一致 */
const CHAIN_GROUP_PREFIX = "链式代理 · ";

const SELECT_CLASS =
  "h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30";

type NoticeTone = "success" | "warning";
type Notify = (tone: NoticeTone, text: string) => void;

function changeNotice(action: string, result: ChainChangeResult): { tone: NoticeTone; text: string } {
  if (result.restartRequired) {
    return {
      tone: "warning",
      text: `${action}：运行配置已更新并通过 mihomo -t 校验，请重启核心后生效。`,
    };
  }
  if (result.runtimeConfigChanged) {
    return { tone: "success", text: `${action}：运行配置已更新并通过 mihomo -t 校验。` };
  }
  return { tone: "success", text: `${action}（未改变当前运行配置）。` };
}

function ErrorBanner({ message }: { message: string }) {
  return (
    <div
      role="alert"
      className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-2.5 py-2 text-xs text-status-warning"
    >
      <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
      <span className="min-w-0 break-words">{message}</span>
    </div>
  );
}

export function ChainsPage() {
  const queryClient = useQueryClient();
  const stateQuery = useChainsState();
  const state = stateQuery.data;
  const [notice, setNotice] = useState<{ tone: NoticeTone; text: string } | null>(null);
  const [editingChain, setEditingChain] = useState<ChainView | null>(null);
  const [restarting, setRestarting] = useState(false);
  const stopMutation = useStopMihomo();
  const startMutation = useStartMihomo();
  const notify: Notify = (tone, text) => setNotice({ tone, text });

  // 正在编辑的链路被删除后退出编辑态
  useEffect(() => {
    if (editingChain && state && !state.chains.some((chain) => chain.id === editingChain.id)) {
      setEditingChain(null);
    }
  }, [editingChain, state]);

  const refreshing = stateQuery.isFetching;

  const handleRestartCore = async () => {
    setRestarting(true);
    try {
      await stopMutation.mutateAsync();
      await startMutation.mutateAsync();
      notify("success", "核心已重启，最新链路配置已加载。");
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["chains"] }),
        queryClient.invalidateQueries({ queryKey: ["rules", "state"] }),
      ]);
    } catch (error) {
      notify("warning", `重启核心失败：${getErrorMessage(error, "请稍后重试")}`);
    } finally {
      setRestarting(false);
    }
  };

  return (
    <>
      <PageHeader
        title="链式代理"
        description="将多个上游节点与出口节点串联成多跳链路：启用后在运行配置中派生带 dialer-proxy 的节点副本与「select」链代理组，可在规则页作为策略选用。每次保存都经真实 mihomo -t 校验后才会替换运行配置；每条链路可执行真实逐跳诊断与出口 IP 检测。"
        badge={<Badge variant="secondary">P4 · 链式代理与链路诊断</Badge>}
        actions={
          <Button
            variant="outline"
            size="sm"
            onClick={() => void queryClient.invalidateQueries({ queryKey: ["chains"] })}
            disabled={refreshing}
          >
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
            <X aria-hidden />
          </Button>
        </div>
      )}

      {stateQuery.isPending && <ChainsLoading />}

      {stateQuery.isError && (
        <Card>
          <CardContent className="flex flex-col gap-3 p-5">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取链式代理状态</div>
                <p className="text-muted-foreground">
                  {getErrorMessage(stateQuery.error, "未获取到 IPC 响应，请确认桌面应用正在运行。")}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void stateQuery.refetch()}
                disabled={stateQuery.isFetching}
              >
                <RefreshCw className={cn("size-3.5", stateQuery.isFetching && "animate-spin")} />
                重新加载
              </Button>
            </div>
          </CardContent>
        </Card>
      )}

      {state && (
        <div className="space-y-6">
          <StatusCard
            state={state}
            restarting={restarting}
            onRestart={() => void handleRestartCore()}
          />

          <ChainFormCard
            key={editingChain?.id ?? "new-chain"}
            state={state}
            editingChain={editingChain}
            onFinishEdit={() => setEditingChain(null)}
            onNotice={notify}
          />

          <ChainListCard
            state={state}
            onEditChain={(chain) => setEditingChain(chain)}
            onNotice={notify}
          />
        </div>
      )}
    </>
  );
}

function ChainsLoading() {
  return (
    <div className="space-y-6" aria-busy="true" aria-label="正在读取链式代理状态">
      {Array.from({ length: 3 }).map((_, index) => (
        <Card key={index}>
          <CardHeader>
            <Skeleton className="h-4 w-36" />
            <Skeleton className="h-3 w-72" />
          </CardHeader>
          <CardContent className="space-y-2">
            <Skeleton className="h-8 w-full" />
            <Skeleton className="h-8 w-full" />
            <Skeleton className="h-8 w-2/3" />
          </CardContent>
        </Card>
      ))}
    </div>
  );
}

/* ------------------------------- 状态摘要 ------------------------------- */

function StatusCard({
  state,
  restarting,
  onRestart,
}: {
  state: ChainState;
  restarting: boolean;
  onRestart: () => void;
}) {
  const total = state.chains.length;
  const enabledCount = state.chains.filter((chain) => chain.enabled).length;
  const effectiveCount = state.chains.filter((chain) => chain.effective).length;
  const skippedCount = state.chains.filter((chain) => chain.enabled && !chain.effective).length;

  return (
    <Card>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle className="flex items-center gap-2 text-base">
            <GitBranch className="size-4 text-primary" aria-hidden />
            链路概览
          </CardTitle>
          <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
            <span>更新于 {formatDateTime(state.updatedAtMs)}</span>
            {state.coreRunning ? (
              <Badge
                variant="outline"
                className="border-status-success/30 bg-status-success/10 text-status-success"
              >
                核心运行中
              </Badge>
            ) : (
              <Badge variant="outline">核心未运行</Badge>
            )}
            {state.restartRequired && (
              <Badge
                variant="outline"
                className="border-status-warning/30 bg-status-warning/10 text-status-warning"
              >
                需重启核心生效
              </Badge>
            )}
          </div>
        </div>
        <CardDescription>
          链路依次经过上游节点（从靠近本机的第一跳开始）到达出口节点；每个链路对应一个「{CHAIN_GROUP_PREFIX}
          名称」代理组，规则命中该组即走整条链路。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <dl className="grid gap-3 text-sm sm:grid-cols-2 lg:grid-cols-4">
          <div className="rounded-md border p-3">
            <dt className="text-xs text-muted-foreground">当前启用配置</dt>
            <dd className="mt-1 truncate font-medium">
              {state.activeProfileName ?? "未启用配置"}
            </dd>
          </div>
          <div className="rounded-md border p-3">
            <dt className="text-xs text-muted-foreground">链路（启用 / 生效）</dt>
            <dd className="mt-1 font-medium" data-testid="chain-count">
              {total} 条
              <span className="ml-1.5 text-xs font-normal text-muted-foreground">
                （启用 {enabledCount} · 生效 {effectiveCount}
                {skippedCount > 0 ? ` · 跳过 ${skippedCount}` : ""}；上限 {state.chainLimit}）
              </span>
            </dd>
          </div>
          <div className="rounded-md border p-3">
            <dt className="text-xs text-muted-foreground">可选节点</dt>
            <dd className="mt-1 font-medium">{state.availableProxies.length} 个</dd>
          </div>
          <div className="rounded-md border p-3">
            <dt className="text-xs text-muted-foreground">单链上限</dt>
            <dd className="mt-1 font-medium">最多 {state.maxHops} 个上游节点</dd>
          </div>
        </dl>

        {state.restartRequired && (
          <div className="flex flex-col gap-3 rounded-md border border-status-warning/40 bg-status-warning/10 px-3 py-2.5 text-sm text-status-warning sm:flex-row sm:items-center sm:justify-between">
            <div className="flex items-start gap-2">
              <ShieldAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
              <span>核心正在使用旧运行配置，重启核心后最新链路才会生效。</span>
            </div>
            <Button
              size="sm"
              variant="outline"
              onClick={onRestart}
              disabled={restarting}
              className="shrink-0"
              data-testid="chain-restart-core"
            >
              {restarting ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <RefreshCw aria-hidden />
              )}
              {restarting ? "重启中…" : "重启核心"}
            </Button>
          </div>
        )}
        {state.unsupportedChains.length > 0 && (
          <div
            role="status"
            data-testid="chain-unsupported-warning"
            className="flex items-start gap-2 rounded-md border border-status-warning/40 bg-status-warning/10 px-3 py-2.5 text-sm text-status-warning"
          >
            <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
            <div className="min-w-0 space-y-1">
              <p className="font-medium">
                检测到 {state.unsupportedChains.length} 条由更新版本写入的链路，当前版本已跳过并保留原数据（不参与运行配置）。
              </p>
              <ul className="space-y-0.5 text-xs">
                {state.unsupportedChains.map((item) => (
                  <li key={item.id} className="break-words">
                    {item.name}：{item.reason}
                  </li>
                ))}
              </ul>
            </div>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

/* ------------------------------- 新增 / 编辑表单 ------------------------------- */

function proxyLabel(proxy: ChainProxyOption): string {
  return `${proxy.name}（${proxy.kind}）`;
}

function ChainFormCard({
  state,
  editingChain,
  onFinishEdit,
  onNotice,
}: {
  state: ChainState;
  editingChain: ChainView | null;
  onFinishEdit: () => void;
  onNotice: Notify;
}) {
  const [name, setName] = useState(editingChain?.name ?? "");
  const [hops, setHops] = useState<string[]>(editingChain?.hops ?? []);
  const [exitNode, setExitNode] = useState(editingChain?.exitNode ?? "");
  const [enabled, setEnabled] = useState(editingChain?.enabled ?? true);
  const [localError, setLocalError] = useState<string | null>(null);
  const createMutation = useCreateChain();
  const updateMutation = useUpdateChain();
  const busy = createMutation.isPending || updateMutation.isPending;
  const editing = editingChain !== null;

  const availableByName = useMemo(() => {
    const map = new Map<string, ChainProxyOption>();
    for (const proxy of state.availableProxies) map.set(proxy.name, proxy);
    return map;
  }, [state.availableProxies]);

  const addableHops = useMemo(
    () =>
      state.availableProxies.filter(
        (proxy) => !hops.includes(proxy.name) && proxy.name !== exitNode,
      ),
    [state.availableProxies, hops, exitNode],
  );

  const exitOptions = useMemo(
    () => state.availableProxies.filter((proxy) => !hops.includes(proxy.name)),
    [state.availableProxies, hops],
  );

  // 编辑旧链路时引用的节点可能已在当前配置中缺失：保留为可选项并标注
  const missingNames = useMemo(() => {
    const names = [...hops, ...(exitNode ? [exitNode] : [])];
    return [...new Set(names)].filter((item) => !availableByName.has(item));
  }, [hops, exitNode, availableByName]);

  const resetErrors = () => {
    setLocalError(null);
    createMutation.reset();
    updateMutation.reset();
  };

  const handleAddHop = (value: string) => {
    if (!value) return;
    resetErrors();
    if (hops.includes(value) || value === exitNode) return;
    if (hops.length >= state.maxHops) {
      setLocalError(`最多允许 ${state.maxHops} 个上游节点`);
      return;
    }
    setHops([...hops, value]);
  };

  const moveHop = (index: number, direction: -1 | 1) => {
    const target = index + direction;
    if (target < 0 || target >= hops.length) return;
    resetErrors();
    const next = [...hops];
    const [moved] = next.splice(index, 1);
    next.splice(target, 0, moved);
    setHops(next);
  };

  const removeHop = (index: number) => {
    resetErrors();
    setHops(hops.filter((_, itemIndex) => itemIndex !== index));
  };

  const handleExitChange = (value: string) => {
    resetErrors();
    setExitNode(value);
    // 出口节点若之前在上游中，移除该上游项避免重复
    if (value && hops.includes(value)) {
      setHops(hops.filter((item) => item !== value));
    }
  };

  const handleSubmit = () => {
    const trimmedName = name.trim();
    if (!trimmedName) {
      setLocalError("请填写链路名称");
      return;
    }
    if (trimmedName.includes(",") || trimmedName.includes("，")) {
      setLocalError("链路名称不能包含逗号");
      return;
    }
    if (hops.length === 0) {
      setLocalError("至少需要 1 个上游节点");
      return;
    }
    if (!exitNode) {
      setLocalError("请选择出口节点");
      return;
    }
    if (hops.includes(exitNode)) {
      setLocalError("出口节点不能同时作为上游节点");
      return;
    }
    setLocalError(null);

    const input = { name: trimmedName, hops, exitNode, enabled };
    if (editingChain) {
      updateMutation.mutate(
        { id: editingChain.id, ...input },
        {
          onSuccess: (result) => {
            const next = changeNotice(`已更新链路「${trimmedName}」`, result);
            onNotice(next.tone, next.text);
            onFinishEdit();
          },
        },
      );
    } else {
      createMutation.mutate(input, {
        onSuccess: (result) => {
          const next = changeNotice(`已创建链路「${trimmedName}」`, result);
          onNotice(next.tone, next.text);
          setName("");
          setHops([]);
          setExitNode("");
          setEnabled(true);
        },
      });
    }
  };

  const error =
    localError ??
    (createMutation.error
      ? getErrorMessage(createMutation.error)
      : updateMutation.error
        ? getErrorMessage(updateMutation.error)
        : null);

  const hasProxies = state.availableProxies.length > 0;
  const previewName = name.trim() || "链路名称";

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          {editing ? (
            <Pencil className="size-4 text-primary" aria-hidden />
          ) : (
            <Plus className="size-4 text-primary" aria-hidden />
          )}
          {editing ? "编辑链路" : "新建链路"}
          {editingChain && (
            <Badge variant="outline" className="font-mono text-[10px]">
              {CHAIN_GROUP_PREFIX}
              {editingChain.name}
            </Badge>
          )}
        </CardTitle>
        <CardDescription>
          上游节点按顺序串联：流量先到达「上游 1」，再依次经后续上游到达出口节点。链路不会修改原始节点，而是在运行配置中派生出带
          dialer-proxy 的副本节点与链路代理组；保存前会执行真实 mihomo -t 校验。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        {!hasProxies && (
          <div className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-3 py-2 text-xs text-status-warning">
            <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
            <span>
              当前没有可用的代理节点：请先在「配置」页导入并启用包含节点（proxies）的订阅，或切换到一个含节点的配置。
            </span>
          </div>
        )}

        <div className="grid gap-3 sm:grid-cols-2">
          <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
            <span className="block">链路名称</span>
            <Input
              value={name}
              onChange={(event) => {
                resetErrors();
                setName(event.target.value);
              }}
              placeholder="例如 公司链路"
              disabled={busy}
              spellCheck={false}
              autoComplete="off"
              maxLength={60}
              aria-label="链路名称"
              data-testid="chain-name-input"
            />
            <span className="block text-[11px] font-normal">
              1–60 个字符，不能包含逗号；同名的链路组为「{CHAIN_GROUP_PREFIX}
              {name.trim() || "名称"}」
            </span>
          </label>

          <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
            <span className="block">出口节点</span>
            <select
              value={exitNode}
              onChange={(event) => handleExitChange(event.target.value)}
              disabled={busy}
              className={SELECT_CLASS}
              aria-label="出口节点"
              data-testid="chain-exit-select"
            >
              <option value="">请选择出口节点</option>
              {exitOptions.map((proxy) => (
                <option key={proxy.name} value={proxy.name}>
                  {proxyLabel(proxy)}
                </option>
              ))}
              {exitNode && !availableByName.has(exitNode) && (
                <option value={exitNode}>{exitNode}（当前配置中缺失）</option>
              )}
            </select>
            <span className="block text-[11px] font-normal">
              链路的最后一跳，也是实际访问目标网站的节点
            </span>
          </label>
        </div>

        <div className="space-y-2">
          <div className="flex flex-wrap items-end justify-between gap-2">
            <span className="text-xs font-medium text-muted-foreground">
              上游节点（{hops.length}/{state.maxHops}，按从近到远排序）
            </span>
            <label className="block w-full space-y-1 text-xs font-medium text-muted-foreground sm:w-72">
              <select
                value=""
                onChange={(event) => handleAddHop(event.target.value)}
                disabled={busy || addableHops.length === 0}
                className={SELECT_CLASS}
                aria-label="添加上游节点"
                data-testid="chain-hop-select"
              >
                <option value="">
                  {addableHops.length === 0 ? "没有可添加的节点" : "添加一个上游节点…"}
                </option>
                {addableHops.map((proxy) => (
                  <option key={proxy.name} value={proxy.name}>
                    {proxyLabel(proxy)}
                  </option>
                ))}
              </select>
            </label>
          </div>

          {hops.length === 0 ? (
            <div className="rounded-md border border-dashed px-3 py-4 text-center text-xs text-muted-foreground">
              尚未添加上游节点：请从右上角下拉框中选择节点，至少添加 1 个
            </div>
          ) : (
            <ol className="space-y-2" aria-label="上游节点列表">
              {hops.map((hop, index) => {
                const proxy = availableByName.get(hop);
                return (
                  <li
                    key={`${hop}-${index}`}
                    className="flex items-center gap-2 rounded-md border px-3 py-2"
                    data-testid={`chain-hop-row-${index}`}
                  >
                    <span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-secondary text-[11px] font-medium text-secondary-foreground">
                      {index + 1}
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-sm font-medium">{hop}</div>
                      <div className="text-[11px] text-muted-foreground">
                        {proxy ? `上游 ${index + 1}${index === 0 ? "（最靠近本机）" : ""} · ${proxy.kind}` : "上游节点 · 当前配置中缺失"}
                      </div>
                    </div>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`上移上游 ${index + 1}`}
                      data-testid={`chain-hop-up-${index}`}
                      onClick={() => moveHop(index, -1)}
                      disabled={busy || index === 0}
                    >
                      <ArrowUp aria-hidden />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`下移上游 ${index + 1}`}
                      data-testid={`chain-hop-down-${index}`}
                      onClick={() => moveHop(index, 1)}
                      disabled={busy || index === hops.length - 1}
                    >
                      <ArrowDown aria-hidden />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`移除上游 ${index + 1}`}
                      data-testid={`chain-hop-remove-${index}`}
                      onClick={() => removeHop(index)}
                      disabled={busy}
                    >
                      <X aria-hidden />
                    </Button>
                  </li>
                );
              })}
            </ol>
          )}
          {missingNames.length > 0 && (
            <div className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-2.5 py-2 text-xs text-status-warning">
              <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
              <span className="min-w-0 break-words">
                当前配置中不存在这些节点：{missingNames.join("、")}。启用状态的链路保存时会校验失败，请替换为可用节点或先停用。
              </span>
            </div>
          )}
        </div>

        <div className="rounded-md bg-muted/50 px-3 py-2 text-xs text-muted-foreground">
          <span className="font-medium text-foreground">链路预览：</span>
          本机 →{" "}
          {hops.length > 0 ? hops.join(" → ") : "（请添加上游节点）"} →{" "}
          {exitNode || "（请选择出口节点）"}
          <span className="ml-2 font-mono text-[11px]">
            代理组：{CHAIN_GROUP_PREFIX}
            {previewName}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-4">
          <label className="flex items-center gap-2 text-xs text-foreground">
            <input
              type="checkbox"
              className="size-4 accent-primary"
              checked={enabled}
              onChange={(event) => {
                resetErrors();
                setEnabled(event.target.checked);
              }}
              disabled={busy}
              aria-label="保存后启用"
              data-testid="chain-enabled-checkbox"
            />
            保存后启用（写入运行配置并生成链代理组）
          </label>
        </div>

        {error && <ErrorBanner message={error} />}

        <div className="flex flex-wrap items-center gap-2">
          <Button
            onClick={handleSubmit}
            disabled={busy || (!editing && !hasProxies)}
            aria-label={editing ? "保存链路修改" : "创建链路"}
            data-testid="chain-submit"
          >
            {busy ? (
              <LoaderCircle className="animate-spin" aria-hidden />
            ) : editing ? (
              <Save aria-hidden />
            ) : (
              <Plus aria-hidden />
            )}
            {busy ? "校验并保存中…" : editing ? "保存修改" : "创建链路"}
          </Button>
          {editing && (
            <Button
              variant="ghost"
              onClick={() => {
                resetErrors();
                onFinishEdit();
              }}
              disabled={busy}
              data-testid="chain-cancel-edit"
            >
              <X aria-hidden />
              取消编辑
            </Button>
          )}
        </div>
      </CardContent>
    </Card>
  );
}

/* ------------------------------- 链路列表 ------------------------------- */

function ChainTimeline({ chain }: { chain: ChainView }) {
  return (
    <div className="flex flex-wrap items-center gap-1.5 text-xs" aria-label="链路节点顺序">
      <span className="rounded bg-muted px-2 py-0.5 text-muted-foreground">本机</span>
      {chain.hops.map((hop, index) => (
        <span key={`${hop}-${index}`} className="flex items-center gap-1.5">
          <span className="text-muted-foreground" aria-hidden>
            →
          </span>
          <span
            className={cn(
              "rounded border px-2 py-0.5",
              chain.missingRefs.includes(hop)
                ? "border-status-warning/40 bg-status-warning/10 text-status-warning"
                : "bg-background",
            )}
            title={`上游 ${index + 1}`}
          >
            {hop}
          </span>
        </span>
      ))}
      <span className="text-muted-foreground" aria-hidden>
        →
      </span>
      <span
        className={cn(
          "rounded border px-2 py-0.5 font-medium",
          chain.missingRefs.includes(chain.exitNode)
            ? "border-status-warning/40 bg-status-warning/10 text-status-warning"
            : "border-primary/40 bg-primary/10 text-primary",
        )}
        title="出口节点"
      >
        {chain.exitNode}
      </span>
    </div>
  );
}

function ChainListCard({
  state,
  onEditChain,
  onNotice,
}: {
  state: ChainState;
  onEditChain: (chain: ChainView) => void;
  onNotice: Notify;
}) {
  const toggleMutation = useSetChainEnabled();
  const deleteMutation = useDeleteChain();
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [diagChainId, setDiagChainId] = useState<string | null>(null);
  const chains = state.chains;
  const busy = toggleMutation.isPending || deleteMutation.isPending;
  const actionError = toggleMutation.error ?? deleteMutation.error;

  // 被诊断的链路被删除后收起诊断面板
  useEffect(() => {
    if (diagChainId && !chains.some((chain) => chain.id === diagChainId)) {
      setDiagChainId(null);
    }
  }, [chains, diagChainId]);

  const handleToggle = (chain: ChainView) => {
    const nextEnabled = !chain.enabled;
    toggleMutation.mutate(
      { id: chain.id, enabled: nextEnabled },
      {
        onSuccess: (result) => {
          const action = nextEnabled ? `已启用链路「${chain.name}」` : `已停用链路「${chain.name}」`;
          const next = changeNotice(action, result);
          onNotice(next.tone, next.text);
        },
      },
    );
  };

  const handleDelete = (chain: ChainView) => {
    deleteMutation.mutate(chain.id, {
      onSuccess: (result) => {
        setConfirmDeleteId(null);
        const next = changeNotice(`已删除链路「${chain.name}」`, result);
        onNotice(next.tone, next.text);
      },
    });
  };

  return (
    <Card>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle className="flex items-center gap-2 text-base">
            <GitBranch className="size-4 text-primary" aria-hidden />
            链路列表
            <Badge variant="outline" className="font-normal">
              {chains.length} 条
            </Badge>
          </CardTitle>
          <span className="text-xs text-muted-foreground">
            启用后链路组可在规则页作为策略选择
          </span>
        </div>
        <CardDescription>
          停用、删除或切换配置不会破坏链路定义；启用链路的引用节点在当前配置中缺失时会自动跳过并在下方提示原因。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        {chains.length === 0 ? (
          <div className="rounded-md border border-dashed px-4 py-8 text-center text-sm text-muted-foreground">
            尚未创建链路。请在上方选择上游节点与出口节点后创建第一条链路。
          </div>
        ) : (
          <ul className="space-y-3">
            {chains.map((chain) => {
              const confirming = confirmDeleteId === chain.id;
              const pendingThis =
                (toggleMutation.isPending && toggleMutation.variables?.id === chain.id) ||
                (deleteMutation.isPending && deleteMutation.variables === chain.id);
              return (
                <li
                  key={chain.id}
                  className="space-y-3 rounded-lg border p-3.5"
                  data-testid={`chain-item-${chain.id}`}
                  data-chain-name={chain.name}
                >
                  <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="min-w-0 space-y-1.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-sm font-medium">{chain.name}</span>
                        {chain.enabled ? (
                          <Badge
                            variant="outline"
                            className="border-status-success/30 bg-status-success/10 text-status-success"
                          >
                            已启用
                          </Badge>
                        ) : (
                          <Badge variant="outline">已停用</Badge>
                        )}
                        {chain.effective ? (
                          <Badge variant="outline">生效中</Badge>
                        ) : chain.enabled ? (
                          <Badge
                            variant="outline"
                            className="border-status-warning/30 bg-status-warning/10 text-status-warning"
                          >
                            已跳过
                          </Badge>
                        ) : null}
                      </div>
                      <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                        <span className="font-mono">代理组：{chain.groupName}</span>
                        <span>·</span>
                        <span>更新于 {formatDateTime(chain.updatedAt)}</span>
                      </div>
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5">
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => handleToggle(chain)}
                        disabled={busy}
                        aria-label={chain.enabled ? `停用链路 ${chain.name}` : `启用链路 ${chain.name}`}
                        data-testid={`chain-toggle-${chain.id}`}
                      >
                        {toggleMutation.isPending && toggleMutation.variables?.id === chain.id ? (
                          <LoaderCircle className="animate-spin" aria-hidden />
                        ) : null}
                        {chain.enabled ? "停用" : "启用"}
                      </Button>
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => onEditChain(chain)}
                        disabled={busy}
                        aria-label={`编辑链路 ${chain.name}`}
                        data-testid={`chain-edit-${chain.id}`}
                      >
                        <Pencil aria-hidden />
                        编辑
                      </Button>
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() =>
                          setDiagChainId(diagChainId === chain.id ? null : chain.id)
                        }
                        disabled={busy}
                        aria-label={`诊断链路 ${chain.name}`}
                        aria-expanded={diagChainId === chain.id}
                        data-testid={`chain-diagnose-${chain.id}`}
                      >
                        <Activity aria-hidden />
                        诊断
                      </Button>
                      {confirming ? (
                        <>
                          <Button
                            variant="destructive"
                            size="sm"
                            onClick={() => handleDelete(chain)}
                            disabled={busy}
                            aria-label={`确认删除链路 ${chain.name}`}
                            data-testid={`chain-confirm-delete-${chain.id}`}
                          >
                            {deleteMutation.isPending ? (
                              <LoaderCircle className="animate-spin" aria-hidden />
                            ) : (
                              <Trash2 aria-hidden />
                            )}
                            确认删除
                          </Button>
                          <Button
                            variant="ghost"
                            size="sm"
                            onClick={() => {
                              deleteMutation.reset();
                              setConfirmDeleteId(null);
                            }}
                            disabled={busy}
                            aria-label="取消删除"
                            data-testid={`chain-cancel-delete-${chain.id}`}
                          >
                            取消
                          </Button>
                        </>
                      ) : (
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => {
                            deleteMutation.reset();
                            setConfirmDeleteId(chain.id);
                          }}
                          disabled={busy || pendingThis}
                          className="text-status-warning hover:text-status-warning"
                          aria-label={`删除链路 ${chain.name}`}
                          data-testid={`chain-delete-${chain.id}`}
                        >
                          <Trash2 aria-hidden />
                          删除
                        </Button>
                      )}
                    </div>
                  </div>

                  <ChainTimeline chain={chain} />

                  {chain.enabled && chain.warning && (
                    <div
                      role="status"
                      className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-2.5 py-2 text-xs text-status-warning"
                      data-testid={`chain-warning-${chain.id}`}
                    >
                      <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                      <span className="min-w-0 break-words">{chain.warning}</span>
                    </div>
                  )}

                  {chain.missingRefs.length > 0 && (
                    <div className="text-[11px] text-muted-foreground">
                      当前配置中缺失的引用节点：{chain.missingRefs.join("、")}
                    </div>
                  )}

                  {diagChainId === chain.id && (
                    <ChainDiagnosisPanel
                      key={chain.id}
                      chain={chain}
                      onClose={() => setDiagChainId(null)}
                    />
                  )}
                </li>
              );
            })}
          </ul>
        )}

        {actionError && <ErrorBanner message={getErrorMessage(actionError)} />}
      </CardContent>
    </Card>
  );
}
