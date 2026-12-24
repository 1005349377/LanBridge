import { useEffect, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  CircleAlert,
  Cpu,
  Info,
  LoaderCircle,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  Search,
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
import {
  useCreateProcessRule,
  useDeleteProcessRule,
  useLocalProcesses,
  useReorderProcessRules,
  useSetProcessRuleEnabled,
  useUpdateProcessRule,
} from "@/hooks/use-process-rules";
import type {
  LocalProcess,
  ProcessMatchType,
  ProcessRule,
} from "@/types/process";
import type { RuleChangeResult, RulesState } from "@/types/rule";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime } from "@/utils/format";

const SELECT_CLASS =
  "h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30";

const MATCH_TYPE_OPTIONS: { value: ProcessMatchType; label: string }[] = [
  { value: "PROCESS-NAME", label: "PROCESS-NAME · 按进程名匹配" },
  { value: "PROCESS-PATH", label: "PROCESS-PATH · 按完整路径匹配" },
];

type NoticeTone = "success" | "warning";
type Notify = (tone: NoticeTone, text: string) => void;

function processRuleSyntax(
  rule: Pick<ProcessRule, "ruleType" | "processName" | "processPath" | "policy">,
): string {
  const payload = rule.ruleType === "PROCESS-PATH" ? rule.processPath : rule.processName;
  return `${rule.ruleType},${payload},${rule.policy}`;
}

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

/** 规则页「进程分流」区块：本机进程选择 + 进程规则列表（PROCESS-NAME / PROCESS-PATH） */
export function ProcessRulesSection({
  state,
  onNotice,
}: {
  state: RulesState;
  onNotice: Notify;
}) {
  const rules = state.processRules;
  const limitReached = rules.length >= state.processRuleLimit;

  const [pickerOpen, setPickerOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [selected, setSelected] = useState<LocalProcess | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [matchType, setMatchType] = useState<ProcessMatchType>("PROCESS-NAME");
  const [policy, setPolicy] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [formError, setFormError] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const processesQuery = useLocalProcesses(pickerOpen);
  const createMutation = useCreateProcessRule();
  const updateMutation = useUpdateProcessRule();
  const deleteMutation = useDeleteProcessRule();
  const toggleMutation = useSetProcessRuleEnabled();
  const reorderMutation = useReorderProcessRules();

  const editingRule = editingId ? (rules.find((rule) => rule.id === editingId) ?? null) : null;
  const busy =
    createMutation.isPending ||
    updateMutation.isPending ||
    deleteMutation.isPending ||
    toggleMutation.isPending ||
    reorderMutation.isPending;
  const formBusy = createMutation.isPending || updateMutation.isPending;
  const actionError =
    toggleMutation.error ?? reorderMutation.error ?? deleteMutation.error ?? null;
  const formMutationError =
    createMutation.error ?? updateMutation.error ?? null;

  // 正在编辑的规则被删除 / 状态刷新后不存在时退出编辑态
  useEffect(() => {
    if (editingId && !rules.some((rule) => rule.id === editingId)) {
      setEditingId(null);
    }
  }, [editingId, rules]);

  const resetForm = () => {
    setSelected(null);
    setEditingId(null);
    setPolicy("");
    setEnabled(true);
    setMatchType("PROCESS-NAME");
    setFormError(null);
  };

  /** 清理上一次创建 / 编辑失败留下的错误，避免重新打开编辑器时展示过期错误。 */
  const resetFormMutations = () => {
    createMutation.reset();
    updateMutation.reset();
  };

  const openPicker = () => {
    resetFormMutations();
    setEditingId(null);
    setSelected(null);
    setFormError(null);
    setSearch("");
    setMatchType("PROCESS-NAME");
    setPolicy("");
    setEnabled(true);
    setPickerOpen(true);
  };

  const closePicker = () => {
    setPickerOpen(false);
    setSearch("");
  };

  const selectProcess = (process: LocalProcess) => {
    resetFormMutations();
    setSelected(process);
    setEditingId(null);
    setFormError(null);
    setMatchType("PROCESS-NAME");
    setPickerOpen(false);
    setSearch("");
  };

  const startEdit = (rule: ProcessRule) => {
    resetFormMutations();
    setPickerOpen(false);
    setSelected(null);
    setEditingId(rule.id);
    setMatchType(rule.ruleType);
    setPolicy(rule.policy);
    setEnabled(rule.enabled);
    setFormError(null);
    setConfirmDeleteId(null);
  };

  const canUsePath = editingRule
    ? editingRule.processPath.trim().length > 0
    : Boolean(selected?.path);
  const currentProcessName = editingRule ? editingRule.processName : (selected?.name ?? "");
  const currentProcessPath = editingRule ? editingRule.processPath : (selected?.path ?? "");
  const editorVisible = editingRule !== null || selected !== null;
  const previewPayload = matchType === "PROCESS-PATH" ? currentProcessPath : currentProcessName;
  const previewSyntax = `${matchType},${previewPayload || "…"},${policy.trim() || "策略"}`;

  const handleMatchTypeChange = (next: ProcessMatchType) => {
    if (next === "PROCESS-PATH" && !canUsePath) {
      setFormError("无法获取该进程的完整路径（权限不足），只能按进程名匹配");
      return;
    }
    setMatchType(next);
    setFormError(null);
  };

  const handleSubmit = () => {
    if (formBusy) return;
    const trimmedPolicy = policy.trim();
    if (!editingRule && !selected) {
      setFormError("请先选择本机进程");
      return;
    }
    if (!trimmedPolicy) {
      setFormError("请填写策略（代理组名或 DIRECT / REJECT 等内置策略）");
      return;
    }
    if (matchType === "PROCESS-NAME" && !currentProcessName.trim()) {
      setFormError("PROCESS-NAME 需要非空进程名");
      return;
    }
    if (matchType === "PROCESS-PATH" && !currentProcessPath.trim()) {
      setFormError("PROCESS-PATH 需要完整 Windows 路径；该进程路径不可用，请改用按进程名匹配");
      return;
    }
    if (!editingRule && limitReached) {
      setFormError(`进程规则数量不能超过 ${state.processRuleLimit} 条`);
      return;
    }
    setFormError(null);
    const input = {
      ruleType: matchType,
      processName: currentProcessName.trim(),
      processPath: currentProcessPath.trim(),
      policy: trimmedPolicy,
      enabled,
    };
    if (editingRule) {
      updateMutation.mutate(
        { id: editingRule.id, ...input },
        {
          onSuccess: (result) => {
            const next = changeNotice(`已更新进程规则 ${previewSyntax}`, result);
            onNotice(next.tone, next.text);
            resetForm();
          },
        },
      );
      return;
    }
    createMutation.mutate(input, {
      onSuccess: (result) => {
        const next = changeNotice(`已添加进程规则 ${previewSyntax}`, result);
        onNotice(next.tone, next.text);
        resetForm();
      },
    });
  };

  const handleToggle = (rule: ProcessRule) => {
    const nextEnabled = !rule.enabled;
    toggleMutation.mutate(
      { id: rule.id, enabled: nextEnabled },
      {
        onSuccess: (result) => {
          const next = changeNotice(
            `${nextEnabled ? "已启用" : "已停用"}进程规则 ${processRuleSyntax(rule)}`,
            result,
          );
          onNotice(next.tone, next.text);
        },
      },
    );
  };

  const moveRule = (rule: ProcessRule, direction: -1 | 1) => {
    const ids = rules.map((item) => item.id);
    const index = ids.indexOf(rule.id);
    const target = index + direction;
    if (index < 0 || target < 0 || target >= ids.length) return;
    const [moved] = ids.splice(index, 1);
    ids.splice(target, 0, moved);
    reorderMutation.mutate(ids, {
      onSuccess: (result) => {
        const next = changeNotice("已调整进程规则顺序", result);
        onNotice(next.tone, next.text);
      },
    });
  };

  const handleDelete = (rule: ProcessRule) => {
    deleteMutation.mutate(rule.id, {
      onSuccess: (result) => {
        setConfirmDeleteId(null);
        if (editingId === rule.id) resetForm();
        const next = changeNotice(`已删除进程规则 ${processRuleSyntax(rule)}`, result);
        onNotice(next.tone, next.text);
      },
    });
  };

  const keyword = search.trim().toLowerCase();
  const allProcesses = processesQuery.data?.processes ?? [];
  const filteredProcesses = keyword
    ? allProcesses.filter(
        (process) =>
          process.name.toLowerCase().includes(keyword) ||
          (process.path ?? "").toLowerCase().includes(keyword),
      )
    : allProcesses;

  const formErrorText =
    formError ??
    (formMutationError ? getErrorMessage(formMutationError) : null);

  return (
    <Card>
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle className="flex items-center gap-2 text-base">
            <Cpu className="size-4 text-primary" aria-hidden />
            进程分流
            {rules.length > 0 && (
              <Badge variant="secondary">
                {rules.length} / {state.processRuleLimit} 条
              </Badge>
            )}
          </CardTitle>
          <div className="flex flex-wrap items-center gap-2">
            <Badge variant="outline" className="font-mono text-[10px]">
              find-process-mode: {state.processFindMode}
            </Badge>
            {!pickerOpen && (
              <Button
                variant="outline"
                size="sm"
                onClick={openPicker}
                disabled={busy || limitReached || editingRule !== null}
                aria-label="打开进程选择"
              >
                <Search aria-hidden />
                选择本机进程
              </Button>
            )}
          </div>
        </div>
        <CardDescription>
          枚举本机真实运行中的进程，选择后生成 PROCESS-NAME（按进程名）或 PROCESS-PATH（按完整 Windows
          路径）规则；启用的进程规则在用户普通规则与订阅规则之前匹配。保存 / 启停 / 排序 / 删除均经真实
          mihomo -t 校验，失败不改变运行配置。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        {state.processFindMode === "off" && (
          <div
            role="alert"
            className="flex items-start gap-2 rounded-md border border-status-warning/40 bg-status-warning/10 px-3 py-2 text-xs text-status-warning"
          >
            <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
            <span>
              当前运行配置的 find-process-mode 为 off：Mihomo 不识别连接来源进程，进程规则不会生效。请移除配置中的 off
              或改为 strict / always 后重启核心。
            </span>
          </div>
        )}

        {limitReached && (
          <div className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-3 py-2 text-xs text-status-warning">
            <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
            <span>已达到进程规则数量上限（{state.processRuleLimit} 条），请先删除不再使用的规则。</span>
          </div>
        )}

        {pickerOpen && (
          <div className="space-y-3 rounded-md border p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="space-y-0.5">
                <div className="text-sm font-medium">选择本机进程</div>
                <div className="text-[11px] text-muted-foreground">
                  {processesQuery.data
                    ? `已枚举 ${allProcesses.length} 个进程 · ${formatDateTime(processesQuery.data.scannedAtMs)}`
                    : "正在枚举本机运行中的进程…"}
                </div>
              </div>
              <div className="flex items-center gap-1.5">
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => void processesQuery.refetch()}
                  disabled={processesQuery.isFetching}
                  aria-label="刷新本机进程"
                >
                  <RefreshCw
                    className={cn("size-3.5", processesQuery.isFetching && "animate-spin")}
                    aria-hidden
                  />
                  {processesQuery.isFetching ? "枚举中…" : "刷新"}
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onClick={closePicker}
                  aria-label="关闭进程选择"
                  title="关闭"
                >
                  <X aria-hidden />
                </Button>
              </div>
            </div>

            <div className="relative">
              <Search
                className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                aria-hidden
              />
              <Input
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                placeholder="搜索进程名或完整路径（如 node.exe / chrome）"
                className="pl-8"
                spellCheck={false}
                autoComplete="off"
                aria-label="搜索本机进程"
              />
            </div>

            {processesQuery.isPending && (
              <div className="flex items-center gap-2 rounded-md border border-dashed px-3 py-4 text-xs text-muted-foreground">
                <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
                正在读取本机进程列表…
              </div>
            )}

            {processesQuery.isError && (
              <div className="space-y-2">
                <ErrorBanner
                  message={`读取本机进程失败：${getErrorMessage(processesQuery.error, "请稍后重试")}`}
                />
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => void processesQuery.refetch()}
                  disabled={processesQuery.isFetching}
                >
                  <RefreshCw aria-hidden />
                  重试
                </Button>
              </div>
            )}

            {!processesQuery.isPending && !processesQuery.isError && (
              <div
                className="max-h-72 space-y-1 overflow-auto rounded-md border bg-muted/20 p-1.5"
                role="list"
                aria-label="本机进程列表"
              >
                {filteredProcesses.length === 0 && (
                  <div className="px-3 py-6 text-center text-xs text-muted-foreground">
                    {keyword
                      ? `没有匹配「${search.trim()}」的运行进程`
                      : "未枚举到可用的本机进程"}
                  </div>
                )}
                {filteredProcesses.map((process) => (
                  <button
                    key={`${process.name}-${process.path ?? ""}-${process.pid}`}
                    type="button"
                    role="listitem"
                    onClick={() => selectProcess(process)}
                    aria-label={`选择进程 ${process.name}${process.path ? ` @ ${process.path}` : ""}`}
                    className="block w-full rounded-md px-2.5 py-2 text-left transition-colors hover:bg-muted focus-visible:bg-muted focus-visible:outline-none"
                  >
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-mono text-xs font-medium text-foreground">
                        {process.name}
                      </span>
                      <span className="text-[11px] text-muted-foreground">PID {process.pid}</span>
                      {!process.path && (
                        <Badge variant="outline" className="text-[10px] text-muted-foreground">
                          路径不可用
                        </Badge>
                      )}
                    </div>
                    <div className="mt-0.5 break-all font-mono text-[11px] text-muted-foreground">
                      {process.path ?? "无法读取完整路径（权限不足），仅可按进程名匹配"}
                    </div>
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        {editorVisible && (
          <div className="space-y-3 rounded-md border p-3">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div className="min-w-0 space-y-1">
                <div className="flex items-center gap-2 text-sm font-medium">
                  {editingRule ? (
                    <Pencil className="size-3.5 text-primary" aria-hidden />
                  ) : (
                    <Plus className="size-3.5 text-primary" aria-hidden />
                  )}
                  {editingRule ? "编辑进程规则" : "新建进程规则"}
                </div>
                <div className="break-all font-mono text-xs text-foreground">
                  {currentProcessName || "（未提供进程名）"}
                </div>
                <div className="break-all font-mono text-[11px] text-muted-foreground">
                  {currentProcessPath || "（无完整路径信息）"}
                </div>
                {!editingRule && selected && !selected.path && (
                  <div className="flex items-start gap-1.5 text-[11px] text-status-warning">
                    <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                    <span>无法读取该进程完整路径（权限不足），只能按进程名建立规则。</span>
                  </div>
                )}
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                {!editingRule && (
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={openPicker}
                    disabled={formBusy}
                    aria-label="重新选择进程"
                  >
                    <Search aria-hidden />
                    重新选择
                  </Button>
                )}
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    resetFormMutations();
                    resetForm();
                  }}
                  disabled={formBusy}
                  aria-label="取消编辑进程规则"
                >
                  <X aria-hidden />
                  取消
                </Button>
              </div>
            </div>

            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
              <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
                <span className="block">匹配方式</span>
                <select
                  value={matchType}
                  onChange={(event) =>
                    handleMatchTypeChange(event.target.value as ProcessMatchType)
                  }
                  disabled={formBusy}
                  className={SELECT_CLASS}
                  aria-label="进程匹配方式"
                >
                  {MATCH_TYPE_OPTIONS.map((option) => (
                    <option
                      key={option.value}
                      value={option.value}
                      disabled={option.value === "PROCESS-PATH" && !canUsePath}
                    >
                      {option.label}
                    </option>
                  ))}
                </select>
                <span className="block text-[11px] font-normal">
                  PROCESS-NAME 按可执行文件名（大小写不敏感）；PROCESS-PATH 按完整 Windows 路径（反斜杠）。
                </span>
              </label>

              <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
                <span className="block">策略</span>
                <Input
                  value={policy}
                  onChange={(event) => {
                    setPolicy(event.target.value);
                    setFormError(null);
                  }}
                  placeholder="选择或输入代理组名 / DIRECT / REJECT"
                  list="rule-policy-options"
                  disabled={formBusy}
                  spellCheck={false}
                  autoComplete="off"
                  maxLength={120}
                  aria-label="进程规则策略"
                  onKeyDown={(event) => {
                    if (event.key === "Enter") handleSubmit();
                  }}
                />
                <span className="block text-[11px] font-normal">
                  策略必须真实存在于当前运行配置（代理组 / 节点名或内置策略）。
                </span>
              </label>

              <div className="block space-y-1.5 text-xs font-medium text-muted-foreground">
                <span className="block">将要生成的规则</span>
                <code className="block break-all rounded-md border bg-muted/40 px-2.5 py-2 font-mono text-[11px] font-normal text-foreground">
                  {previewSyntax}
                </code>
                <label className="flex items-center gap-2 pt-1 text-xs font-normal text-foreground">
                  <input
                    type="checkbox"
                    className="size-4 accent-primary"
                    checked={enabled}
                    onChange={(event) => setEnabled(event.target.checked)}
                    disabled={formBusy}
                    aria-label="保存后启用进程规则"
                  />
                  保存后启用
                </label>
              </div>
            </div>

            {formErrorText && <ErrorBanner message={formErrorText} />}

            <div className="flex flex-wrap items-center gap-2">
              <Button
                onClick={handleSubmit}
                disabled={formBusy || !policy.trim() || (!editingRule && limitReached)}
                aria-label={editingRule ? "保存进程规则修改" : "添加进程规则"}
              >
                {formBusy ? (
                  <LoaderCircle className="animate-spin" aria-hidden />
                ) : editingRule ? (
                  <Save aria-hidden />
                ) : (
                  <Plus aria-hidden />
                )}
                {formBusy
                  ? "校验并保存中…"
                  : editingRule
                    ? "保存修改"
                    : "添加进程规则"}
              </Button>
            </div>
          </div>
        )}

        {actionError && <ErrorBanner message={getErrorMessage(actionError)} />}

        {rules.length === 0 && !editorVisible && !pickerOpen && (
          <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed px-4 py-8 text-center">
            <Cpu className="size-6 text-muted-foreground" aria-hidden />
            <p className="text-sm font-medium">还没有进程规则</p>
            <p className="max-w-md text-xs text-muted-foreground">
              点击右上角「选择本机进程」，从真实运行进程中选择并按进程名或完整路径生成规则；未命中进程规则的流量继续按下方普通规则与订阅规则匹配。
            </p>
          </div>
        )}

        {rules.map((rule, index) => {
          const syntax = processRuleSyntax(rule);
          const togglingThis =
            toggleMutation.isPending && toggleMutation.variables?.id === rule.id;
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
                    aria-label={`${rule.enabled ? "停用" : "启用"}进程规则 ${syntax}`}
                  />
                  <div className="min-w-0 space-y-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="w-5 shrink-0 text-right font-mono text-xs text-muted-foreground">
                        {index + 1}
                      </span>
                      <Badge
                        variant="outline"
                        className={cn("font-mono text-[10px]", !rule.enabled && "opacity-60")}
                      >
                        {rule.ruleType}
                      </Badge>
                      <Badge variant="secondary" className="text-[10px]">
                        {rule.ruleType === "PROCESS-PATH" ? "完整路径" : "进程名"}
                      </Badge>
                      {!rule.enabled && (
                        <Badge variant="outline" className="text-[10px] text-muted-foreground">
                          已停用
                        </Badge>
                      )}
                    </div>
                    <code
                      className={cn(
                        "block break-all rounded bg-muted/50 px-1.5 py-0.5 font-mono text-xs",
                        !rule.enabled &&
                          "text-muted-foreground line-through decoration-muted-foreground/50",
                      )}
                    >
                      {syntax}
                    </code>
                    {(rule.processPath || rule.processName) && (
                      <div className="break-all font-mono text-[11px] text-muted-foreground">
                        {rule.ruleType === "PROCESS-PATH" && rule.processName
                          ? `进程：${rule.processName}`
                          : rule.ruleType === "PROCESS-NAME" && rule.processPath
                            ? `路径：${rule.processPath}`
                            : ""}
                      </div>
                    )}
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1 self-end sm:self-center">
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`上移进程规则 ${syntax}`}
                    title="上移"
                    onClick={() => moveRule(rule, -1)}
                    disabled={busy || index === 0}
                  >
                    <ArrowUp aria-hidden />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`下移进程规则 ${syntax}`}
                    title="下移"
                    onClick={() => moveRule(rule, 1)}
                    disabled={busy || index === rules.length - 1}
                  >
                    <ArrowDown aria-hidden />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`编辑进程规则 ${syntax}`}
                    title="编辑"
                    onClick={() => startEdit(rule)}
                    disabled={busy || pickerOpen}
                  >
                    <Pencil aria-hidden />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`删除进程规则 ${syntax}`}
                    title="删除"
                    className="text-muted-foreground hover:text-destructive"
                    onClick={() =>
                      setConfirmDeleteId((current) => (current === rule.id ? null : rule.id))
                    }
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
                    确认删除进程规则 <code className="font-mono">{syntax}</code>？删除后运行配置将重新合成并校验。
                  </span>
                  <div className="flex shrink-0 gap-2">
                    <Button
                      size="sm"
                      variant="destructive"
                      onClick={() => handleDelete(rule)}
                      disabled={busy}
                      aria-label={`确认删除进程规则 ${syntax}`}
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
