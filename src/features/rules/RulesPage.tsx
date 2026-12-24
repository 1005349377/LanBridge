import { useEffect, useRef, useState } from "react";
import type { ChangeEvent } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  ArrowDown,
  ArrowUp,
  Check,
  CircleAlert,
  CircleCheck,
  Copy,
  Download,
  FileText,
  Filter,
  Info,
  LoaderCircle,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  Upload,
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
import { ProcessRulesSection } from "@/features/rules/ProcessRulesSection";
import { useStartMihomo, useStopMihomo } from "@/hooks/use-mihomo-control";
import {
  useCreateRoutingRule,
  useDeleteRoutingRule,
  useExportRoutingRules,
  useImportRoutingRules,
  useReorderRoutingRules,
  useRulesState,
  useSetRoutingRuleEnabled,
  useUpdateRoutingRule,
  useValidateRulesConfig,
} from "@/hooks/use-rules";
import type {
  RuleChangeResult,
  RuleImportResult,
  RoutingRule,
  RuleType,
  RulesState,
} from "@/types/rule";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatDateTime } from "@/utils/format";

/** 与后端 `rules::validate::MAX_IMPORT_BYTES` 保持一致（512 KiB） */
const MAX_IMPORT_BYTES = 512 * 1024;

const TEXTAREA_CLASS =
  "w-full rounded-md border border-input bg-transparent px-3 py-2 font-mono text-xs leading-relaxed text-foreground shadow-xs outline-none transition-[color,box-shadow] placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30";

const SELECT_CLASS =
  "h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30";

interface RuleTypeMeta {
  value: RuleType;
  label: string;
  description: string;
  placeholder: string;
  supportsNoResolve: boolean;
}

const RULE_TYPE_OPTIONS: RuleTypeMeta[] = [
  {
    value: "DOMAIN",
    label: "DOMAIN · 完整域名",
    description: "仅匹配完全相同的域名",
    placeholder: "例如 example.com",
    supportsNoResolve: false,
  },
  {
    value: "DOMAIN-SUFFIX",
    label: "DOMAIN-SUFFIX · 域名后缀",
    description: "匹配该域名及其所有子域名",
    placeholder: "例如 example.com",
    supportsNoResolve: false,
  },
  {
    value: "DOMAIN-KEYWORD",
    label: "DOMAIN-KEYWORD · 域名关键词",
    description: "域名中包含该关键词即命中",
    placeholder: "例如 openai",
    supportsNoResolve: false,
  },
  {
    value: "IP-CIDR",
    label: "IP-CIDR · IPv4 网段",
    description: "匹配 IPv4 CIDR 网段",
    placeholder: "例如 192.168.0.0/16",
    supportsNoResolve: true,
  },
  {
    value: "IP-CIDR6",
    label: "IP-CIDR6 · IPv6 网段",
    description: "匹配 IPv6 CIDR 网段",
    placeholder: "例如 2001:db8::/32",
    supportsNoResolve: true,
  },
  {
    value: "GEOIP",
    label: "GEOIP · 国家 / 地区",
    description: "按 GeoIP 国家 / 地区代码匹配（需要本机存在 GeoIP 数据库）",
    placeholder: "例如 CN",
    supportsNoResolve: true,
  },
  {
    value: "MATCH",
    label: "MATCH · 最终兜底",
    description: "匹配所有未命中前面规则的流量，恒为最后一条",
    placeholder: "",
    supportsNoResolve: false,
  },
];

function isMatchType(ruleType: RuleType): boolean {
  return ruleType === "MATCH";
}

function typeMeta(ruleType: RuleType): RuleTypeMeta {
  return RULE_TYPE_OPTIONS.find((option) => option.value === ruleType) ?? RULE_TYPE_OPTIONS[0];
}

function ruleSyntax(rule: Pick<RoutingRule, "ruleType" | "payload" | "policy" | "noResolve">): string {
  if (rule.ruleType === "MATCH") return `MATCH,${rule.policy}`;
  return `${rule.ruleType},${rule.payload},${rule.policy}${rule.noResolve ? ",no-resolve" : ""}`;
}

type NoticeTone = "success" | "warning";
type Notify = (tone: NoticeTone, text: string) => void;

function changeNotice(action: string, result: RuleChangeResult): { tone: NoticeTone; text: string } {
  if (result.restartRequired) {
    return {
      tone: "warning",
      text: `${action}：运行配置已更新并通过 mihomo -t 校验，请重启核心后生效。`,
    };
  }
  if (result.runtimeConfigChanged) {
    return { tone: "success", text: `${action}：运行配置已更新并通过 mihomo -t 校验。` };
  }
  return { tone: "success", text: `${action}（未改变当前生效规则）。` };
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

export function RulesPage() {
  const queryClient = useQueryClient();
  const stateQuery = useRulesState();
  const state = stateQuery.data;
  const [notice, setNotice] = useState<{ tone: NoticeTone; text: string } | null>(null);
  const [editingRule, setEditingRule] = useState<RoutingRule | null>(null);
  const [restarting, setRestarting] = useState(false);
  const stopMutation = useStopMihomo();
  const startMutation = useStartMihomo();
  const validateMutation = useValidateRulesConfig();
  const notify: Notify = (tone, text) => setNotice({ tone, text });

  // 正在编辑的规则被删除后退出编辑态
  useEffect(() => {
    if (editingRule && state && !state.rules.some((rule) => rule.id === editingRule.id)) {
      setEditingRule(null);
    }
  }, [editingRule, state]);

  const refreshing = stateQuery.isFetching;
  const validating = validateMutation.isPending;

  const handleValidate = () => {
    validateMutation.mutate(undefined, {
      onSuccess: (result) => {
        if (result.valid) {
          notify("success", "真实 mihomo -t 校验通过：当前规则合成的运行配置有效。");
        } else {
          notify("warning", `配置校验失败：${result.message ?? "未知错误"}`);
        }
      },
      onError: (error) => notify("warning", getErrorMessage(error, "配置校验请求失败")),
    });
  };

  const handleRestartCore = async () => {
    setRestarting(true);
    try {
      await stopMutation.mutateAsync();
      await startMutation.mutateAsync();
      notify("success", "核心已重启，最新规则已加载。");
      await queryClient.invalidateQueries({ queryKey: ["rules", "state"] });
    } catch (error) {
      notify("warning", `重启核心失败：${getErrorMessage(error, "请稍后重试")}`);
    } finally {
      setRestarting(false);
    }
  };

  return (
    <>
      <PageHeader
        title="规则"
        description="进程规则与分流规则保存在本地数据库并物化为用户覆写层：启用的进程规则最先匹配，其次是用户普通规则、订阅规则，MATCH 兜底最后；每次保存都经真实 mihomo -t 校验后才会替换运行配置。未配置 MATCH 时不设置默认兜底策略。"
        badge={<Badge variant="secondary">P3 · 分流规则与进程分流</Badge>}
        actions={
          <>
            <Button
              variant="outline"
              size="sm"
              onClick={handleValidate}
              disabled={validating || !state}
            >
              {validating ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <ShieldCheck aria-hidden />
              )}
              {validating ? "校验中…" : "校验配置"}
            </Button>
            <Button
              variant="outline"
              size="sm"
              onClick={() => void queryClient.invalidateQueries({ queryKey: ["rules"] })}
              disabled={refreshing}
            >
              <RefreshCw className={cn(refreshing && "animate-spin")} aria-hidden />
              刷新
            </Button>
          </>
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

      {stateQuery.isPending && <RulesLoading />}

      {stateQuery.isError && (
        <Card>
          <CardContent className="flex flex-col gap-3 p-5">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取规则状态</div>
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
        <>
          <datalist id="rule-policy-options">
            {state.policyOptions.map((policy) => (
              <option key={policy} value={policy} />
            ))}
          </datalist>

          <div className="space-y-6">
            <StatusCard
              state={state}
              restarting={restarting}
              onRestart={() => void handleRestartCore()}
            />

            <ProcessRulesSection state={state} onNotice={notify} />

            <RuleFormCard
              key={editingRule?.id ?? "new-rule"}
              state={state}
              editingRule={editingRule}
              onFinishEdit={() => setEditingRule(null)}
              onNotice={notify}
            />

            <RulesListCard
              state={state}
              onEditRule={(rule) => setEditingRule(rule)}
              onNotice={notify}
            />

            <FallbackCard state={state} onNotice={notify} />

            <ImportExportCard onNotice={notify} />

            <SubscriptionRulesCard state={state} />
          </div>
        </>
      )}
    </>
  );
}

function RulesLoading() {
  return (
    <div className="space-y-6" aria-busy="true" aria-label="正在读取规则状态">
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
  state: RulesState;
  restarting: boolean;
  onRestart: () => void;
}) {
  const enabledProcessCount = state.processRules.filter((rule) => rule.enabled).length;
  const enabledCount =
    state.rules.filter((rule) => rule.enabled).length + enabledProcessCount;
  const totalRuleCount = state.rules.length + state.processRules.length;
  const matchRule = state.rules.find((rule) => rule.ruleType === "MATCH");
  const fallbackText = matchRule
    ? matchRule.enabled
      ? `MATCH,${matchRule.policy}`
      : `已停用（${matchRule.policy}）`
    : "未配置";

  return (
    <Card>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle className="flex items-center gap-2 text-base">
            <Filter className="size-4 text-primary" aria-hidden />
            生效概览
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
          启用的进程规则最先按顺序匹配，随后是普通用户规则与订阅规则；MATCH 兜底恒为最后一条。每次保存均执行真实
          mihomo -t 校验并自动备份旧运行配置。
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
            <dt className="text-xs text-muted-foreground">用户规则（含进程规则）</dt>
            <dd className="mt-1 font-medium">
              {totalRuleCount} 条
              <span className="ml-1.5 text-xs font-normal text-muted-foreground">
                （进程 {state.processRules.length} · 普通 {state.rules.length}；启用 {enabledCount} 条）
              </span>
            </dd>
          </div>
          <div className="rounded-md border p-3">
            <dt className="text-xs text-muted-foreground">订阅规则（只读）</dt>
            <dd className="mt-1 font-medium">{state.subscriptionRules.length} 条</dd>
          </div>
          <div className="rounded-md border p-3">
            <dt className="text-xs text-muted-foreground">最终兜底策略</dt>
            <dd className="mt-1 truncate font-mono text-xs font-medium">{fallbackText}</dd>
          </div>
        </dl>

        {!matchRule && (
          <div className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-3 py-2 text-xs text-status-warning">
            <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
            <span>
              尚未配置 MATCH 兜底规则：未匹配任何规则的流量将按 Mihomo 内核默认行为处理。请在下方「最终兜底策略」中明确选择。
            </span>
          </div>
        )}

        {state.restartRequired && (
          <div className="flex flex-col gap-3 rounded-md border border-status-warning/40 bg-status-warning/10 px-3 py-2.5 text-sm text-status-warning sm:flex-row sm:items-center sm:justify-between">
            <div className="flex items-start gap-2">
              <ShieldAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
              <span>核心正在使用旧运行配置，重启核心后最新规则才会生效。</span>
            </div>
            <Button
              size="sm"
              variant="outline"
              onClick={onRestart}
              disabled={restarting}
              className="shrink-0"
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
      </CardContent>
    </Card>
  );
}

/* ------------------------------- 新增 / 编辑表单 ------------------------------- */

function RuleFormCard({
  state,
  editingRule,
  onFinishEdit,
  onNotice,
}: {
  state: RulesState;
  editingRule: RoutingRule | null;
  onFinishEdit: () => void;
  onNotice: Notify;
}) {
  const [ruleType, setRuleType] = useState<RuleType>(editingRule?.ruleType ?? "DOMAIN-SUFFIX");
  const [payload, setPayload] = useState(editingRule?.payload ?? "");
  const [policy, setPolicy] = useState(editingRule?.policy ?? "");
  const [enabled, setEnabled] = useState(editingRule?.enabled ?? true);
  const [noResolve, setNoResolve] = useState(editingRule?.noResolve ?? false);
  const [localError, setLocalError] = useState<string | null>(null);
  const createMutation = useCreateRoutingRule();
  const updateMutation = useUpdateRoutingRule();
  const busy = createMutation.isPending || updateMutation.isPending;
  const meta = typeMeta(ruleType);
  const match = isMatchType(ruleType);
  const editing = editingRule !== null;

  const handleTypeChange = (next: RuleType) => {
    setRuleType(next);
    setLocalError(null);
    if (isMatchType(next)) {
      setPayload("");
      setNoResolve(false);
    } else if (next !== "IP-CIDR" && next !== "IP-CIDR6" && next !== "GEOIP") {
      setNoResolve(false);
    }
  };

  const handleSubmit = () => {
    const trimmedPolicy = policy.trim();
    const trimmedPayload = match ? "" : payload.trim();
    if (!trimmedPolicy) {
      setLocalError("请填写策略（代理组名或 DIRECT / REJECT 等内置策略）");
      return;
    }
    if (!match && !trimmedPayload) {
      setLocalError(`请填写 ${meta.value} 的匹配内容`);
      return;
    }
    setLocalError(null);
    const input = {
      ruleType,
      payload: trimmedPayload,
      policy: trimmedPolicy,
      enabled,
      noResolve: meta.supportsNoResolve ? noResolve : false,
    };

    if (editingRule) {
      updateMutation.mutate(
        { id: editingRule.id, ...input },
        {
          onSuccess: (result) => {
            const next = changeNotice("已更新规则", result);
            onNotice(next.tone, next.text);
            onFinishEdit();
          },
        },
      );
    } else {
      createMutation.mutate(input, {
        onSuccess: (result) => {
          const next = changeNotice("已添加规则", result);
          onNotice(next.tone, next.text);
          if (!match) setPayload("");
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

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          {editing ? (
            <Pencil className="size-4 text-primary" aria-hidden />
          ) : (
            <Plus className="size-4 text-primary" aria-hidden />
          )}
          {editing ? "编辑规则" : "新增规则"}
          {editing && editingRule && (
            <Badge variant="outline" className="font-mono text-[10px]">
              {ruleSyntax(editingRule)}
            </Badge>
          )}
        </CardTitle>
        <CardDescription>
          规则保存前会按当前配置重新合成运行配置并执行真实 mihomo -t
          校验；策略必须真实存在于当前运行配置（代理组 / 节点名或内置策略）。PROCESS-NAME /
          PROCESS-PATH 请在上方「进程分流」中选择本机进程创建。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
            <span className="block">规则类型</span>
            <select
              value={ruleType}
              onChange={(event) => handleTypeChange(event.target.value as RuleType)}
              disabled={busy}
              className={SELECT_CLASS}
              aria-label="规则类型"
            >
              {RULE_TYPE_OPTIONS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
            <span className="block text-[11px] font-normal">{meta.description}</span>
          </label>

          <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
            <span className="block">匹配内容</span>
            <Input
              value={payload}
              onChange={(event) => setPayload(event.target.value)}
              placeholder={match ? "MATCH 规则无需匹配内容" : meta.placeholder}
              disabled={busy || match}
              spellCheck={false}
              autoComplete="off"
              maxLength={512}
              aria-label="匹配内容"
            />
            <span className="block text-[11px] font-normal">
              {match ? "MATCH 会匹配所有未命中前面规则的流量" : "不能包含逗号与换行"}
            </span>
          </label>

          <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
            <span className="block">策略</span>
            <Input
              value={policy}
              onChange={(event) => setPolicy(event.target.value)}
              placeholder="选择或输入代理组名 / DIRECT / REJECT"
              list="rule-policy-options"
              disabled={busy}
              spellCheck={false}
              autoComplete="off"
              maxLength={120}
              aria-label="策略"
            />
            <span className="block text-[11px] font-normal">
              建议来自当前运行配置：{state.policyOptions.slice(0, 3).join("、")}
              {state.policyOptions.length > 3 ? " 等" : ""}
            </span>
          </label>
        </div>

        <div className="flex flex-wrap items-center gap-4">
          <label className="flex items-center gap-2 text-xs text-foreground">
            <input
              type="checkbox"
              className="size-4 accent-primary"
              checked={enabled}
              onChange={(event) => setEnabled(event.target.checked)}
              disabled={busy}
            />
            保存后启用
          </label>
          {meta.supportsNoResolve && (
            <label className="flex items-center gap-2 text-xs text-foreground">
              <input
                type="checkbox"
                className="size-4 accent-primary"
                checked={noResolve}
                onChange={(event) => setNoResolve(event.target.checked)}
                disabled={busy}
              />
              追加 no-resolve（不触发 DNS 解析）
            </label>
          )}
        </div>

        {error && <ErrorBanner message={error} />}

        <div className="flex flex-wrap items-center gap-2">
          <Button onClick={handleSubmit} disabled={busy}>
            {busy ? (
              <LoaderCircle className="animate-spin" aria-hidden />
            ) : editing ? (
              <Save aria-hidden />
            ) : (
              <Plus aria-hidden />
            )}
            {busy ? "校验并保存中…" : editing ? "保存修改" : "添加规则"}
          </Button>
          {editing && (
            <Button variant="ghost" onClick={onFinishEdit} disabled={busy}>
              <X aria-hidden />
              取消编辑
            </Button>
          )}
        </div>
      </CardContent>
    </Card>
  );
}

/* ------------------------------- 用户规则列表 ------------------------------- */

function RulesListCard({
  state,
  onEditRule,
  onNotice,
}: {
  state: RulesState;
  onEditRule: (rule: RoutingRule) => void;
  onNotice: Notify;
}) {
  const toggleMutation = useSetRoutingRuleEnabled();
  const reorderMutation = useReorderRoutingRules();
  const deleteMutation = useDeleteRoutingRule();
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const rules = state.rules;
  const busy = toggleMutation.isPending || reorderMutation.isPending || deleteMutation.isPending;
  const actionError = toggleMutation.error ?? reorderMutation.error ?? deleteMutation.error;

  const handleToggle = (rule: RoutingRule) => {
    const nextEnabled = !rule.enabled;
    toggleMutation.mutate(
      { id: rule.id, enabled: nextEnabled },
      {
        onSuccess: (result) => {
          const action = nextEnabled ? "已启用规则" : "已停用规则";
          const next = changeNotice(`${action} ${ruleSyntax(rule)}`, result);
          onNotice(next.tone, next.text);
        },
      },
    );
  };

  const moveRule = (rule: RoutingRule, direction: -1 | 1) => {
    const ids = rules.map((item) => item.id);
    const index = ids.indexOf(rule.id);
    const target = index + direction;
    if (index < 0 || target < 0 || target >= ids.length) return;
    const [moved] = ids.splice(index, 1);
    ids.splice(target, 0, moved);
    reorderMutation.mutate(ids, {
      onSuccess: (result) => {
        const next = changeNotice("已调整规则顺序", result);
        onNotice(next.tone, next.text);
      },
    });
  };

  const handleDelete = (rule: RoutingRule) => {
    deleteMutation.mutate(rule.id, {
      onSuccess: (result) => {
        setConfirmDeleteId(null);
        const next = changeNotice(`已删除规则 ${ruleSyntax(rule)}`, result);
        onNotice(next.tone, next.text);
      },
    });
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <Filter className="size-4 text-primary" aria-hidden />
          用户规则
          {rules.length > 0 && <Badge variant="secondary">{rules.length} 条</Badge>}
        </CardTitle>
        <CardDescription>
          普通用户规则按从上到下的顺序匹配，排在启用的进程规则之后、订阅规则之前；MATCH
          兜底始终固定在列表末尾。启停、排序与删除同样先经真实 mihomo -t 校验。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-2.5">
        {actionError && <ErrorBanner message={getErrorMessage(actionError)} />}

        {rules.length === 0 && (
          <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed px-4 py-8 text-center">
            <Filter className="size-6 text-muted-foreground" aria-hidden />
            <p className="text-sm font-medium">还没有用户规则</p>
            <p className="max-w-md text-xs text-muted-foreground">
              通过上方「新增规则」或「导入规则」添加；订阅自带规则仍会按顺序生效。
            </p>
          </div>
        )}

        {rules.map((rule, index) => {
          const previous = rules[index - 1];
          const next = rules[index + 1];
          const isMatch = rule.ruleType === "MATCH";
          const isFirst = index === 0;
          const isLast = index === rules.length - 1;
          const canMoveUp = !isFirst && !isMatch && previous?.ruleType !== "MATCH";
          const canMoveDown =
            !isLast && !isMatch && next !== undefined && next.ruleType !== "MATCH";
          const togglingThis = toggleMutation.isPending && toggleMutation.variables?.id === rule.id;
          const deletingThis =
            deleteMutation.isPending && deleteMutation.variables === rule.id;

          return (
            <div key={rule.id} className="space-y-2 rounded-md border p-3">
              <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="flex min-w-0 items-start gap-2.5">
                  <input
                    type="checkbox"
                    className="mt-1 size-4 shrink-0 accent-primary"
                    checked={rule.enabled}
                    onChange={() => handleToggle(rule)}
                    disabled={busy}
                    aria-label={`${rule.enabled ? "停用" : "启用"}规则 ${ruleSyntax(rule)}`}
                  />
                  <div className="min-w-0 space-y-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="w-5 shrink-0 text-right font-mono text-xs text-muted-foreground">
                        {index + 1}
                      </span>
                      <Badge
                        variant={isMatch ? "default" : "outline"}
                        className={cn("font-mono text-[10px]", !rule.enabled && "opacity-60")}
                      >
                        {rule.ruleType}
                      </Badge>
                      {isMatch && (
                        <Badge variant="secondary" className="text-[10px]">
                          最终兜底
                        </Badge>
                      )}
                      {!rule.enabled && (
                        <Badge variant="outline" className="text-[10px] text-muted-foreground">
                          已停用
                        </Badge>
                      )}
                    </div>
                    <code
                      className={cn(
                        "block break-all rounded bg-muted/50 px-1.5 py-0.5 font-mono text-xs",
                        !rule.enabled && "text-muted-foreground line-through decoration-muted-foreground/50",
                      )}
                    >
                      {ruleSyntax(rule)}
                    </code>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1 self-end sm:self-center">
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`上移规则 ${ruleSyntax(rule)}`}
                    title="上移"
                    onClick={() => moveRule(rule, -1)}
                    disabled={busy || !canMoveUp}
                  >
                    <ArrowUp aria-hidden />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`下移规则 ${ruleSyntax(rule)}`}
                    title="下移"
                    onClick={() => moveRule(rule, 1)}
                    disabled={busy || !canMoveDown}
                  >
                    <ArrowDown aria-hidden />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`编辑规则 ${ruleSyntax(rule)}`}
                    title="编辑"
                    onClick={() => onEditRule(rule)}
                    disabled={busy}
                  >
                    <Pencil aria-hidden />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`删除规则 ${ruleSyntax(rule)}`}
                    title="删除"
                    className="text-muted-foreground hover:text-destructive"
                    onClick={() => setConfirmDeleteId((current) => (current === rule.id ? null : rule.id))}
                    disabled={busy}
                  >
                    <Trash2 aria-hidden />
                  </Button>
                </div>
              </div>

              {togglingThis && (
                <div className="flex items-center gap-2 text-xs text-muted-foreground">
                  <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
                  正在校验并更新规则状态…
                </div>
              )}

              {confirmDeleteId === rule.id && (
                <div className="flex flex-col gap-2 rounded-md border border-destructive/40 bg-destructive/5 p-2.5 text-xs sm:flex-row sm:items-center sm:justify-between">
                  <span className="text-destructive">
                    确认删除规则 <code className="font-mono">{ruleSyntax(rule)}</code>？删除后运行配置将重新合成并校验。
                  </span>
                  <div className="flex shrink-0 gap-2">
                    <Button
                      size="sm"
                      variant="destructive"
                      onClick={() => handleDelete(rule)}
                      disabled={busy}
                    >
                      {deletingThis ? (
                        <LoaderCircle className="animate-spin" aria-hidden />
                      ) : (
                        <Trash2 aria-hidden />
                      )}
                      {deletingThis ? "删除中…" : "确认删除"}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => setConfirmDeleteId(null)}
                      disabled={busy}
                    >
                      取消
                    </Button>
                  </div>
                </div>
              )}
            </div>
          );
        })}
      </CardContent>
    </Card>
  );
}

/* ------------------------------- 最终兜底策略（MATCH） ------------------------------- */

function FallbackCard({ state, onNotice }: { state: RulesState; onNotice: Notify }) {
  const matchRule = state.rules.find((rule) => rule.ruleType === "MATCH");
  const [policy, setPolicy] = useState(matchRule?.policy ?? "");
  const [localError, setLocalError] = useState<string | null>(null);
  const createMutation = useCreateRoutingRule();
  const updateMutation = useUpdateRoutingRule();
  const toggleMutation = useSetRoutingRuleEnabled();
  const busy = createMutation.isPending || updateMutation.isPending || toggleMutation.isPending;

  const matchId = matchRule?.id ?? null;
  const matchPolicy = matchRule?.policy ?? "";
  useEffect(() => {
    if (matchId) setPolicy(matchPolicy);
  }, [matchId, matchPolicy]);

  const handleSave = () => {
    const trimmed = policy.trim();
    if (!trimmed) {
      setLocalError("请先填写或选择最终兜底策略");
      return;
    }
    setLocalError(null);
    if (matchRule) {
      updateMutation.mutate(
        {
          id: matchRule.id,
          ruleType: "MATCH",
          payload: "",
          policy: trimmed,
          enabled: matchRule.enabled,
          noResolve: false,
        },
        {
          onSuccess: (result) => {
            const next = changeNotice("已更新最终兜底策略", result);
            onNotice(next.tone, next.text);
          },
        },
      );
    } else {
      createMutation.mutate(
        { ruleType: "MATCH", payload: "", policy: trimmed, enabled: true, noResolve: false },
        {
          onSuccess: (result) => {
            const next = changeNotice(`已添加最终兜底策略 MATCH,${trimmed}`, result);
            onNotice(next.tone, next.text);
            setPolicy("");
          },
        },
      );
    }
  };

  const handleToggle = () => {
    if (!matchRule) return;
    const nextEnabled = !matchRule.enabled;
    toggleMutation.mutate(
      { id: matchRule.id, enabled: nextEnabled },
      {
        onSuccess: (result) => {
          const next = changeNotice(
            `${nextEnabled ? "已启用" : "已停用"}最终兜底策略 MATCH,${matchRule.policy}`,
            result,
          );
          onNotice(next.tone, next.text);
        },
      },
    );
  };

  const error =
    localError ??
    (createMutation.error
      ? getErrorMessage(createMutation.error)
      : updateMutation.error
        ? getErrorMessage(updateMutation.error)
        : toggleMutation.error
          ? getErrorMessage(toggleMutation.error)
          : null);

  return (
    <Card>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle className="flex items-center gap-2 text-base">
            <ShieldCheck className="size-4 text-primary" aria-hidden />
            最终兜底策略（MATCH）
          </CardTitle>
          {matchRule ? (
            <Badge
              variant="outline"
              className={cn(
                matchRule.enabled
                  ? "border-status-success/30 bg-status-success/10 text-status-success"
                  : "text-muted-foreground",
              )}
            >
              {matchRule.enabled ? "生效中" : "已停用"}
            </Badge>
          ) : (
            <Badge variant="outline" className="border-status-warning/30 text-status-warning">
              未配置
            </Badge>
          )}
        </div>
        <CardDescription>
          未知流量的最终策略由你显式配置，应用不会自动填入 DIRECT 或 PROXY。MATCH
          始终位于所有订阅规则之后；若订阅自带 MATCH，将被这里配置的兜底策略取代。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        {matchRule ? (
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <span className="text-muted-foreground">当前规则：</span>
            <code className="rounded bg-muted/50 px-1.5 py-0.5 font-mono text-foreground">
              MATCH,{matchRule.policy}
            </code>
          </div>
        ) : (
          <div className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-3 py-2 text-xs text-status-warning">
            <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
            <span>
              尚未配置兜底策略：未匹配任何规则的流量由 Mihomo 内核按默认行为处理。请显式选择一个策略。
            </span>
          </div>
        )}

        <div className="flex flex-col gap-2 sm:flex-row sm:items-end">
          <label className="block flex-1 space-y-1.5 text-xs font-medium text-muted-foreground">
            <span className="block">兜底策略</span>
            <Input
              value={policy}
              onChange={(event) => setPolicy(event.target.value)}
              placeholder="选择或输入策略（如代理组名 / DIRECT / REJECT）"
              list="rule-policy-options"
              spellCheck={false}
              autoComplete="off"
              maxLength={120}
              disabled={busy}
              aria-label="兜底策略"
              onKeyDown={(event) => {
                if (event.key === "Enter") handleSave();
              }}
            />
          </label>
          <div className="flex shrink-0 flex-wrap gap-2">
            <Button onClick={handleSave} disabled={busy || !policy.trim()}>
              {busy ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : matchRule ? (
                <Save aria-hidden />
              ) : (
                <Check aria-hidden />
              )}
              {matchRule ? "保存兜底策略" : "添加兜底规则"}
            </Button>
            {matchRule && (
              <Button variant="outline" onClick={handleToggle} disabled={busy}>
                {toggleMutation.isPending ? (
                  <LoaderCircle className="animate-spin" aria-hidden />
                ) : (
                  <ShieldAlert aria-hidden />
                )}
                {matchRule.enabled ? "停用" : "启用"}
              </Button>
            )}
          </div>
        </div>

        {matchRule && !matchRule.enabled && (
          <p className="text-xs text-muted-foreground">
            当前 MATCH 规则已停用：运行配置将退回订阅自带 MATCH（若有），或由内核默认处理未匹配流量。
          </p>
        )}

        {error && <ErrorBanner message={error} />}
      </CardContent>
    </Card>
  );
}

/* ------------------------------- 导入 / 导出 ------------------------------- */

function ImportExportCard({ onNotice }: { onNotice: Notify }) {
  const [importText, setImportText] = useState("");
  const [fileName, setFileName] = useState<string | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const importMutation = useImportRoutingRules();
  const exportMutation = useExportRoutingRules();
  const exported = exportMutation.data;

  const handleFileChange = async (event: ChangeEvent<HTMLInputElement>) => {
    const selected = event.target.files?.[0];
    event.target.value = "";
    if (!selected) return;
    setLocalError(null);
    if (selected.size > MAX_IMPORT_BYTES) {
      setLocalError(`文件过大（${formatBytes(selected.size)}），上限为 512 KB`);
      return;
    }
    try {
      const text = await selected.text();
      setImportText(text);
      setFileName(selected.name);
    } catch (error) {
      setFileName(null);
      setLocalError(getErrorMessage(error, "读取文件失败，请重试"));
    }
  };

  const handleImport = () => {
    if (!importText.trim()) {
      setLocalError("请粘贴规则文本或选择规则文件");
      return;
    }
    setLocalError(null);
    importMutation.mutate(importText, {
      onSuccess: (result: RuleImportResult) => {
        setImportText("");
        setFileName(null);
        let tone: NoticeTone = "success";
        let text: string;
        if (result.imported === 0) {
          tone = "warning";
          text = `没有新增规则（跳过 ${result.skipped} 条完全重复或多余的 MATCH 规则）。`;
        } else {
          text = `已导入 ${result.imported} 条规则`;
          if (result.skipped > 0) text += `，跳过 ${result.skipped} 条重复 / 多余 MATCH 规则`;
          if (result.runtimeConfigChanged) {
            if (result.restartRequired) {
              tone = "warning";
              text += "；运行配置已更新并通过校验，请重启核心后生效。";
            } else {
              text += "；运行配置已更新并通过 mihomo -t 校验。";
            }
          } else {
            text += "。";
          }
        }
        onNotice(tone, text);
      },
    });
  };

  const handleExport = () => {
    exportMutation.mutate(undefined, {
      onSuccess: (result) => {
        onNotice("success", `已生成导出内容（${result.ruleCount} 条已启用规则）。`);
      },
    });
  };

  const handleCopy = async () => {
    if (!exported) return;
    try {
      await navigator.clipboard.writeText(exported.content);
      onNotice("success", "导出内容已复制到剪贴板。");
    } catch {
      onNotice("warning", "复制失败，请手动选择文本框内容复制。");
    }
  };

  const handleDownload = () => {
    if (!exported) return;
    const blob = new Blob([exported.content], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "lanbridge-rules.yaml";
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
  };

  const importError =
    localError ?? (importMutation.error ? getErrorMessage(importMutation.error) : null);

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <FileText className="size-4 text-primary" aria-hidden />
          导入 / 导出规则
        </CardTitle>
        <CardDescription>
          导入支持 Clash 规则行（每行 TYPE,payload,policy[,no-resolve]，可带 "- " 前缀、# 注释或 rules:
          标题）与 YAML 字符串列表；PROCESS-NAME / PROCESS-PATH 会写入进程规则表，其余写入普通规则表；整批校验通过后追加保存，重复规则自动跳过。导出仅包含已启用规则，按生效顺序（进程规则在前、MATCH 最后）生成可重新导入的文本。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <div className="space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            <input
              ref={fileInputRef}
              type="file"
              accept=".yaml,.yml,.txt,.conf,text/plain,text/yaml,application/x-yaml"
              className="hidden"
              onChange={(event) => void handleFileChange(event)}
            />
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => fileInputRef.current?.click()}
              disabled={importMutation.isPending}
            >
              <Upload aria-hidden />
              选择规则文件
            </Button>
            {fileName && (
              <span className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
                <span className="truncate">{fileName}</span>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  aria-label="清除已选文件名"
                  onClick={() => setFileName(null)}
                  disabled={importMutation.isPending}
                >
                  <X aria-hidden />
                </Button>
              </span>
            )}
            <span className="text-xs text-muted-foreground">上限 512 KB</span>
          </div>

          <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
            <span className="block">规则文本（可粘贴后直接导入）</span>
            <textarea
              value={importText}
              onChange={(event) => setImportText(event.target.value)}
              rows={5}
              placeholder={"# 示例\n- DOMAIN-SUFFIX,chatgpt.com,PROXY\n- IP-CIDR,10.0.0.0/8,DIRECT,no-resolve\n- MATCH,DIRECT"}
              disabled={importMutation.isPending}
              spellCheck={false}
              className={TEXTAREA_CLASS}
              aria-label="待导入规则文本"
            />
          </label>

          {importError && <ErrorBanner message={importError} />}

          <Button onClick={handleImport} disabled={importMutation.isPending}>
            {importMutation.isPending ? (
              <LoaderCircle className="animate-spin" aria-hidden />
            ) : (
              <Upload aria-hidden />
            )}
            {importMutation.isPending ? "校验并导入中…" : "导入规则"}
          </Button>
        </div>

        <div className="space-y-2 border-t pt-4">
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              onClick={handleExport}
              disabled={exportMutation.isPending}
            >
              {exportMutation.isPending ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <Download aria-hidden />
              )}
              {exportMutation.isPending ? "生成中…" : "生成导出内容"}
            </Button>
            {exported && (
              <>
                <Badge variant="secondary">{exported.ruleCount} 条启用规则</Badge>
                <span className="text-xs text-muted-foreground">
                  {formatDateTime(exported.exportedAtMs)}
                </span>
              </>
            )}
          </div>

          {exportMutation.error && (
            <ErrorBanner message={getErrorMessage(exportMutation.error)} />
          )}

          {exported && (
            <div className="space-y-2">
              <textarea
                value={exported.content}
                readOnly
                rows={6}
                spellCheck={false}
                className={TEXTAREA_CLASS}
                aria-label="导出的规则内容"
              />
              <div className="flex flex-wrap gap-2">
                <Button variant="outline" size="sm" onClick={() => void handleCopy()}>
                  <Copy aria-hidden />
                  复制
                </Button>
                <Button variant="outline" size="sm" onClick={handleDownload}>
                  <Download aria-hidden />
                  下载 .yaml
                </Button>
              </div>
            </div>
          )}
        </div>
      </CardContent>
    </Card>
  );
}

/* ------------------------------- 订阅规则（只读） ------------------------------- */

function SubscriptionRulesCard({ state }: { state: RulesState }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <FileText className="size-4 text-muted-foreground" aria-hidden />
          订阅规则（只读）
          {state.subscriptionRules.length > 0 && (
            <Badge variant="secondary">{state.subscriptionRules.length} 条</Badge>
          )}
        </CardTitle>
        <CardDescription>
          来自当前启用配置的 source.yaml；订阅更新不会影响用户规则。订阅规则排在用户普通规则之后、用户
          MATCH 之前。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        {!state.activeProfileName && (
          <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed px-4 py-6 text-center">
            <FileText className="size-5 text-muted-foreground" aria-hidden />
            <p className="text-sm font-medium">当前没有启用配置</p>
            <p className="max-w-md text-xs text-muted-foreground">
              没有订阅规则；用户规则仍会通过覆写层写入运行配置（无启用配置时仅可使用内置策略）。
            </p>
          </div>
        )}

        {state.activeProfileName && state.subscriptionRules.length === 0 && (
          <p className="text-sm text-muted-foreground">
            当前启用配置「{state.activeProfileName}」的 source.yaml 未包含 rules 列表。
          </p>
        )}

        {state.activeProfileName && state.subscriptionRules.length > 0 && (
          <>
            <p className="text-xs text-muted-foreground">
              启用配置：<span className="font-medium text-foreground">{state.activeProfileName}</span>
            </p>
            <ol className="max-h-64 space-y-1 overflow-auto rounded-md border bg-muted/20 p-2.5 font-mono text-xs">
              {state.subscriptionRules.map((rule, index) => (
                <li key={`${index}-${rule}`} className="flex gap-2 break-all">
                  <span className="w-5 shrink-0 text-right text-muted-foreground">{index + 1}</span>
                  <span className="min-w-0">{rule}</span>
                </li>
              ))}
            </ol>
          </>
        )}
      </CardContent>
    </Card>
  );
}
