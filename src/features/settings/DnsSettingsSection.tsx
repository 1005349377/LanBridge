import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  CircleAlert,
  CircleCheck,
  Globe,
  Info,
  LoaderCircle,
  Network,
  Plus,
  RefreshCw,
  RotateCcw,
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
import { useClearDnsOverride, useDnsState, useSaveDnsSettings, DNS_STATE_QUERY_KEY } from "@/hooks/use-dns";
import { useStartMihomo, useStopMihomo } from "@/hooks/use-mihomo-control";
import type { DnsEnhancedMode, DnsSaveResult, DnsSettings } from "@/types/dns";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime } from "@/utils/format";

const TEXTAREA_CLASS =
  "w-full rounded-md border border-input bg-transparent px-3 py-2 font-mono text-xs leading-relaxed text-foreground shadow-xs outline-none transition-[color,box-shadow] placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30";

const SELECT_CLASS =
  "h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30";

const MODE_OPTIONS: { value: DnsEnhancedMode; label: string }[] = [
  { value: "fake-ip", label: "fake-ip · Fake-IP 模式（返回伪 IP，按域名处理连接）" },
  { value: "redir-host", label: "redir-host · Redir-Host 模式（返回真实解析地址）" },
  { value: "normal", label: "normal · Normal 模式（仅普通 DNS 解析）" },
];

interface PolicyDraft {
  domain: string;
  serversText: string;
}

interface FormDraft {
  enhancedMode: DnsEnhancedMode;
  listen: string;
  ipv6: boolean;
  defaultNameserverText: string;
  nameserverText: string;
  fallbackText: string;
  fakeIpRange: string;
  fakeIpFilterText: string;
  policy: PolicyDraft[];
}

function draftFromSettings(settings: DnsSettings): FormDraft {
  return {
    enhancedMode: settings.enhancedMode,
    listen: settings.listen,
    ipv6: settings.ipv6,
    defaultNameserverText: settings.defaultNameserver.join("\n"),
    nameserverText: settings.nameserver.join("\n"),
    fallbackText: settings.fallback.join("\n"),
    fakeIpRange: settings.fakeIpRange,
    fakeIpFilterText: settings.fakeIpFilter.join("\n"),
    policy: settings.nameserverPolicy.map((entry) => ({
      domain: entry.domain,
      serversText: entry.servers.join("\n"),
    })),
  };
}

function settingsFromDraft(draft: FormDraft): DnsSettings {
  return {
    enhancedMode: draft.enhancedMode,
    listen: draft.listen.trim(),
    ipv6: draft.ipv6,
    defaultNameserver: draft.defaultNameserverText.split(/\r?\n/),
    nameserver: draft.nameserverText.split(/\r?\n/),
    fallback: draft.fallbackText.split(/\r?\n/),
    fakeIpRange: draft.fakeIpRange.trim(),
    fakeIpFilter: draft.fakeIpFilterText.split(/\r?\n/),
    nameserverPolicy: draft.policy.map((entry) => ({
      domain: entry.domain.trim(),
      servers: entry.serversText.split(/\r?\n/),
    })),
  };
}

type NoticeTone = "success" | "warning";

interface Notice {
  tone: NoticeTone;
  text: string;
}

/** 设置页「网络设置 · DNS 与 Fake-IP」区块：全部状态来自 Rust 返回值，保存经真实 mihomo -t 校验 */
export function DnsSettingsSection() {
  const queryClient = useQueryClient();
  const query = useDnsState();
  const save = useSaveDnsSettings();
  const clear = useClearDnsOverride();
  const stopMutation = useStopMihomo();
  const startMutation = useStartMihomo();

  const data = query.data;
  const overrideActive = data?.overrideEnabled ?? false;
  const [draft, setDraft] = useState<FormDraft | null>(null);
  const [dirty, setDirty] = useState(false);
  const [overrideIntent, setOverrideIntent] = useState<boolean | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [restarting, setRestarting] = useState(false);

  const overrideOn = overrideIntent ?? overrideActive;
  const busy = save.isPending || clear.isPending || restarting;
  const refreshing = query.isFetching;

  // 仅在未编辑时跟随最新后端状态初始化 / 同步表单（编辑中不覆盖用户输入）
  useEffect(() => {
    if (!data || dirty) return;
    setDraft(draftFromSettings(data.settings));
  }, [data, dirty]);

  // 后端覆写状态变化时重置本地的开关意向
  useEffect(() => {
    setOverrideIntent(null);
  }, [overrideActive]);

  const updateDraft = (updater: (current: FormDraft) => FormDraft) => {
    setDraft((current) => (current ? updater(current) : current));
    setDirty(true);
    if (!overrideOn) setOverrideIntent(true);
  };

  const finishNotice = (result: DnsSaveResult, text: string, tone: NoticeTone) => {
    setDraft(draftFromSettings(result.state.settings));
    setDirty(false);
    setOverrideIntent(null);
    setNotice({ tone, text });
  };

  const handleSave = () => {
    if (!draft || busy) return;
    setNotice(null);
    if (!overrideOn) {
      if (!overrideActive) return;
      clear.mutate(undefined, {
        onSuccess: (result) =>
          finishNotice(
            result,
            result.restartRequired
              ? "已关闭 DNS 覆写并通过 mihomo -t 校验：请重启核心后恢复订阅 / 内核默认 DNS。"
              : "已关闭 DNS 覆写，运行配置已恢复为订阅 / 内核默认 DNS。",
            result.restartRequired ? "warning" : "success",
          ),
        onError: (error) =>
          setNotice({
            tone: "warning",
            text: `关闭 DNS 覆写失败：${getErrorMessage(error, "请检查当前配置后重试")}`,
          }),
      });
      return;
    }
    save.mutate(settingsFromDraft(draft), {
      onSuccess: (result) => {
        if (result.restartRequired) {
          finishNotice(result, "DNS 设置已保存并通过 mihomo -t 校验：请重启核心后生效。", "warning");
        } else if (result.runtimeConfigChanged) {
          finishNotice(result, "DNS 设置已保存并通过 mihomo -t 校验，运行配置已更新。", "success");
        } else {
          finishNotice(result, "DNS 设置已保存（运行配置未发生变化）。", "success");
        }
      },
      onError: (error) =>
        setNotice({
          tone: "warning",
          text: `保存 DNS 设置失败：${getErrorMessage(error, "请检查输入后重试")}`,
        }),
    });
  };

  const handleClear = () => {
    if (busy || !overrideActive) return;
    setNotice(null);
    clear.mutate(undefined, {
      onSuccess: (result) =>
        finishNotice(
          result,
          result.restartRequired
            ? "已关闭 DNS 覆写并通过 mihomo -t 校验：请重启核心后恢复订阅 / 内核默认 DNS。"
            : "已关闭 DNS 覆写，运行配置已恢复为订阅 / 内核默认 DNS。",
          result.restartRequired ? "warning" : "success",
        ),
      onError: (error) =>
        setNotice({
          tone: "warning",
          text: `关闭 DNS 覆写失败：${getErrorMessage(error, "请检查当前配置后重试")}`,
        }),
    });
  };

  const handleRestartCore = async () => {
    setRestarting(true);
    setNotice(null);
    try {
      await stopMutation.mutateAsync();
      await startMutation.mutateAsync();
      await queryClient.invalidateQueries({ queryKey: DNS_STATE_QUERY_KEY });
      setNotice({ tone: "success", text: "核心已重启，最新 DNS 设置已加载。" });
    } catch (error) {
      setNotice({
        tone: "warning",
        text: `重启核心失败：${getErrorMessage(error, "请稍后重试")}`,
      });
    } finally {
      setRestarting(false);
    }
  };

  const addPolicy = () => {
    setDraft((current) =>
      current
        ? { ...current, policy: [...current.policy, { domain: "", serversText: "" }] }
        : current,
    );
    setDirty(true);
    if (!overrideOn) setOverrideIntent(true);
  };

  const removePolicy = (index: number) => {
    updateDraft((current) => ({
      ...current,
      policy: current.policy.filter((_, i) => i !== index),
    }));
  };

  const updatePolicy = (index: number, patch: Partial<PolicyDraft>) => {
    updateDraft((current) => ({
      ...current,
      policy: current.policy.map((item, i) => (i === index ? { ...item, ...patch } : item)),
    }));
  };

  const sourceLabel = overrideActive
    ? "DNS 覆写生效"
    : data?.subscriptionDnsPresent
      ? "跟随订阅 DNS"
      : "内核默认 DNS";

  const saveLabel = save.isPending
    ? "校验并保存中…"
    : !overrideOn && overrideActive
      ? "保存并关闭覆写"
      : "保存 DNS 设置";

  return (
    <Card>
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
              <Network className="size-4 text-primary" aria-hidden />
              网络设置 · DNS 与 Fake-IP
              {data && (
                <Badge
                  variant={overrideActive ? "default" : "secondary"}
                  className="text-[10px]"
                  data-testid="dns-source-badge"
                >
                  {sourceLabel}
                </Badge>
              )}
            </CardTitle>
            <CardDescription>
              编辑 DNS 覆写（保存在 custom/override.yaml 的 dns 段，与用户规则共存）；每次保存均先经真实 mihomo -t
              校验，通过后自动备份替换运行配置，核心运行中需重启核心后生效。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新 DNS 设置"
            disabled={refreshing}
            onClick={() => void query.refetch()}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-4 text-sm">
        {query.isPending && (
          <div className="space-y-3" aria-busy="true" aria-label="正在读取 DNS 设置">
            <Skeleton className="h-5 w-48" />
            <div className="grid gap-3 sm:grid-cols-2">
              <Skeleton className="h-16 w-full" />
              <Skeleton className="h-16 w-full" />
              <Skeleton className="h-24 w-full" />
              <Skeleton className="h-24 w-full" />
            </div>
          </div>
        )}

        {query.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取 DNS 设置</div>
                <p className="break-words text-muted-foreground">
                  {getErrorMessage(query.error, "未获取到 IPC 响应，请确认桌面应用正在运行。")}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                aria-label="重新读取 DNS 设置"
                onClick={() => void query.refetch()}
                disabled={refreshing}
              >
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                重新加载
              </Button>
            </div>
          </div>
        )}

        {data && draft && (
          <>
            <div className="flex flex-wrap items-center gap-x-5 gap-y-1.5 text-xs text-muted-foreground">
              <span>
                当前启用配置：
                <span className="font-medium text-foreground/90">
                  {data.activeProfileName ?? "未启用配置（DNS 覆写仍可生效）"}
                </span>
              </span>
              <span>
                核心状态：
                <span
                  className={cn(
                    "font-medium",
                    data.coreRunning ? "text-status-success" : "text-muted-foreground",
                  )}
                >
                  {data.coreRunning ? "运行中" : "未运行"}
                </span>
              </span>
              <span>
                订阅 DNS：
                <span className="font-medium text-foreground/90">
                  {data.subscriptionDnsPresent ? "订阅原文自带 dns 键" : "无"}
                </span>
              </span>
              <span>状态更新：{formatDateTime(data.updatedAtMs)}</span>
            </div>

            {data.restartRequired && (
              <div
                role="status"
                className="flex flex-col gap-2.5 rounded-lg border border-status-warning/35 bg-status-warning/5 p-3.5 sm:flex-row sm:items-center sm:justify-between"
              >
                <div className="flex items-start gap-2.5">
                  <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                  <div className="min-w-0 space-y-1 text-xs">
                    <div className="font-medium text-foreground">需要重启核心</div>
                    <p className="leading-relaxed break-words text-muted-foreground">
                      运行中的核心尚未加载最新 DNS 设置；重启核心后新的 DNS 配置才会生效。
                    </p>
                  </div>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  aria-label="重启核心"
                  disabled={busy}
                  onClick={() => void handleRestartCore()}
                >
                  {restarting ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <RotateCcw aria-hidden />
                  )}
                  {restarting ? "正在重启…" : "重启核心"}
                </Button>
              </div>
            )}

            {notice && (
              <div
                role={notice.tone === "warning" ? "alert" : "status"}
                className={cn(
                  "flex items-start justify-between gap-3 rounded-lg border px-3 py-2.5 text-xs",
                  notice.tone === "warning"
                    ? "border-status-warning/40 bg-status-warning/10 text-status-warning"
                    : "border-status-success/40 bg-status-success/10 text-status-success",
                )}
              >
                <div className="flex min-w-0 items-start gap-2">
                  {notice.tone === "warning" ? (
                    <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                  ) : (
                    <CircleCheck className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                  )}
                  <span className="min-w-0 break-words">{notice.text}</span>
                </div>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  className="shrink-0"
                  aria-label="关闭 DNS 提示"
                  onClick={() => setNotice(null)}
                >
                  <X aria-hidden />
                </Button>
              </div>
            )}

            {!overrideActive && (
              <div className="flex items-start gap-2 rounded-lg border border-border bg-muted/20 px-3 py-2.5 text-xs leading-relaxed text-muted-foreground">
                <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                <p>
                  当前未启用 DNS 覆写：下方表单展示默认值，不代表当前生效配置。勾选「启用 DNS
                  覆写」并保存后生效；未启用覆写时使用
                  {data.subscriptionDnsPresent ? "订阅原文自带的 DNS 配置" : "内核默认 DNS"}。
                </p>
              </div>
            )}

            <label className="flex items-start gap-2.5 rounded-lg border border-border bg-muted/20 p-3">
              <input
                type="checkbox"
                className="mt-0.5 size-4 shrink-0 accent-primary"
                checked={overrideOn}
                disabled={busy}
                aria-label="启用 DNS 覆写"
                onChange={(event) => {
                  const checked = event.target.checked;
                  setOverrideIntent(checked);
                  if (!checked && overrideActive) setDirty(true);
                }}
              />
              <span className="min-w-0 space-y-1">
                <span className="block text-xs font-medium text-foreground">启用 DNS 覆写</span>
                <span className="block text-[11px] leading-relaxed text-muted-foreground">
                  勾选并保存：写入 override.yaml 的 dns 段。取消勾选并保存：仅移除 dns
                  段，恢复订阅或内核默认 DNS（不影响用户规则）。
                </span>
              </span>
            </label>

            <div className="grid gap-3 sm:grid-cols-2">
              <Field
                label="DNS 模式"
                hint="决定核心如何回答 DNS；fake-ip 会返回 Fake-IP 网段内的伪地址。"
              >
                <select
                  className={SELECT_CLASS}
                  aria-label="DNS 模式"
                  value={draft.enhancedMode}
                  disabled={busy}
                  onChange={(event) =>
                    updateDraft((current) => ({
                      ...current,
                      enhancedMode: event.target.value as DnsEnhancedMode,
                    }))
                  }
                >
                  {MODE_OPTIONS.map((option) => (
                    <option key={option.value} value={option.value}>
                      {option.label}
                    </option>
                  ))}
                </select>
              </Field>

              <Field
                label="监听地址"
                hint="出于最小暴露原则仅允许回环地址 127.0.0.1:<端口>，默认 127.0.0.1:1053。"
              >
                <Input
                  aria-label="DNS 监听地址"
                  value={draft.listen}
                  placeholder="127.0.0.1:1053"
                  spellCheck={false}
                  autoComplete="off"
                  maxLength={64}
                  disabled={busy}
                  onChange={(event) =>
                    updateDraft((current) => ({ ...current, listen: event.target.value }))
                  }
                />
              </Field>

              <Field
                label="Fake-IP 网段"
                hint="合法 IPv4 CIDR（前缀 /1–/32），默认 198.18.0.1/16。"
              >
                <Input
                  aria-label="Fake-IP 网段"
                  value={draft.fakeIpRange}
                  placeholder="198.18.0.1/16"
                  spellCheck={false}
                  autoComplete="off"
                  maxLength={64}
                  disabled={busy}
                  onChange={(event) =>
                    updateDraft((current) => ({ ...current, fakeIpRange: event.target.value }))
                  }
                />
              </Field>

              <Field label="IPv6 DNS" hint="是否启用 IPv6 DNS 解析（写入 ipv6: true / false）。">
                <label className="flex h-9 items-center gap-2 rounded-md border border-input px-3 text-xs text-foreground dark:bg-input/30">
                  <input
                    type="checkbox"
                    className="size-4 accent-primary"
                    checked={draft.ipv6}
                    disabled={busy}
                    aria-label="启用 IPv6 DNS"
                    onChange={(event) =>
                      updateDraft((current) => ({ ...current, ipv6: event.target.checked }))
                    }
                  />
                  启用 IPv6 DNS 解析
                </label>
              </Field>
            </div>

            <div className="grid gap-3 lg:grid-cols-2">
              <Field
                label="默认 DNS（default-nameserver）"
                hint="仅支持 IP[:端口]（不支持协议头），每行一个，可为空；用于解析其它 DNS 服务器域名。"
              >
                <textarea
                  className={TEXTAREA_CLASS}
                  rows={3}
                  aria-label="默认 DNS"
                  value={draft.defaultNameserverText}
                  placeholder={"223.5.5.5\n223.6.6.6"}
                  spellCheck={false}
                  disabled={busy}
                  onChange={(event) =>
                    updateDraft((current) => ({
                      ...current,
                      defaultNameserverText: event.target.value,
                    }))
                  }
                />
              </Field>

              <Field
                label="Nameserver（nameserver）"
                hint="至少 1 个，每行一个；支持 IPv4[:端口]、[IPv6][:端口] 或 udp:// tcp:// tls:// https:// quic:// system:// dhcp:// rcode://，可带 #提示。"
              >
                <textarea
                  className={TEXTAREA_CLASS}
                  rows={4}
                  aria-label="Nameserver"
                  value={draft.nameserverText}
                  placeholder={"223.5.5.5\n127.0.0.1:15353"}
                  spellCheck={false}
                  disabled={busy}
                  onChange={(event) =>
                    updateDraft((current) => ({
                      ...current,
                      nameserverText: event.target.value,
                    }))
                  }
                />
              </Field>

              <Field
                label="Fallback DNS（fallback）"
                hint="可选，每行一个。保存时始终写入 fallback-filter.geoip: false，避免校验 / 启动时联网下载 geodata；GEOIP 相关 fallback 过滤不生效。"
              >
                <textarea
                  className={TEXTAREA_CLASS}
                  rows={3}
                  aria-label="Fallback DNS"
                  value={draft.fallbackText}
                  placeholder={"127.0.0.1:15354"}
                  spellCheck={false}
                  disabled={busy}
                  onChange={(event) =>
                    updateDraft((current) => ({
                      ...current,
                      fallbackText: event.target.value,
                    }))
                  }
                />
              </Field>

              <Field
                label="Fake-IP 过滤（fake-ip-filter）"
                hint="每行一个域名模式（如 *.lan、+.local），可为空；命中的域名不走 Fake-IP。"
              >
                <textarea
                  className={TEXTAREA_CLASS}
                  rows={3}
                  aria-label="Fake-IP 过滤"
                  value={draft.fakeIpFilterText}
                  placeholder={"*.lan\nlocalhost.ptlogin2.qq.com"}
                  spellCheck={false}
                  disabled={busy}
                  onChange={(event) =>
                    updateDraft((current) => ({
                      ...current,
                      fakeIpFilterText: event.target.value,
                    }))
                  }
                />
              </Field>
            </div>

            <div className="space-y-2.5 rounded-lg border border-border p-3">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div className="min-w-0 space-y-1">
                  <div className="text-sm font-medium">Nameserver 策略（nameserver-policy）</div>
                  <p className="text-[11px] leading-relaxed text-muted-foreground">
                    按域名指定专用 DNS 上游；仅支持域名模式（example.com、+.example.com、*.example.com），
                    不支持 geosite: / rule-set:。每个域名 1–8 个服务器。
                  </p>
                </div>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  aria-label="添加 Nameserver 策略"
                  disabled={busy}
                  onClick={addPolicy}
                >
                  <Plus aria-hidden />
                  添加策略
                </Button>
              </div>

              {draft.policy.length === 0 && (
                <p className="rounded-md border border-dashed border-border px-3 py-3 text-[11px] text-muted-foreground">
                  还没有 Nameserver 策略条目；不配置时所有域名按 Nameserver / Fallback 解析。
                </p>
              )}

              {draft.policy.map((entry, index) => (
                <div
                  key={index}
                  className="grid gap-2.5 rounded-md border border-border/70 bg-muted/20 p-2.5 sm:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)_auto]"
                >
                  <label className="block space-y-1 text-[11px] font-medium text-muted-foreground">
                    域名模式
                    <Input
                      aria-label={`策略域名 ${index + 1}`}
                      value={entry.domain}
                      placeholder="+.example.com"
                      spellCheck={false}
                      autoComplete="off"
                      maxLength={256}
                      disabled={busy}
                      onChange={(event) => updatePolicy(index, { domain: event.target.value })}
                    />
                  </label>
                  <label className="block space-y-1 text-[11px] font-medium text-muted-foreground">
                    服务器（每行一个）
                    <textarea
                      className={TEXTAREA_CLASS}
                      rows={2}
                      aria-label={`策略服务器 ${index + 1}`}
                      value={entry.serversText}
                      placeholder="127.0.0.1:15354"
                      spellCheck={false}
                      disabled={busy}
                      onChange={(event) =>
                        updatePolicy(index, { serversText: event.target.value })
                      }
                    />
                  </label>
                  <div className="flex items-end justify-end sm:items-center">
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      aria-label={`删除策略 ${index + 1}`}
                      disabled={busy}
                      onClick={() => removePolicy(index)}
                    >
                      <Trash2 aria-hidden />
                    </Button>
                  </div>
                </div>
              ))}
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <Button
                aria-label="保存 DNS 设置"
                disabled={busy || (!overrideOn && !overrideActive)}
                onClick={handleSave}
              >
                {busy ? (
                  <LoaderCircle className="animate-spin" aria-hidden />
                ) : (
                  <Save aria-hidden />
                )}
                {saveLabel}
              </Button>
              {overrideActive && (
                <Button
                  variant="outline"
                  aria-label="关闭 DNS 覆写"
                  disabled={busy}
                  onClick={handleClear}
                >
                  {clear.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <RotateCcw aria-hidden />
                  )}
                  {clear.isPending ? "正在关闭…" : "关闭 DNS 覆写"}
                </Button>
              )}
              {dirty && (
                <span className="text-[11px] text-muted-foreground">有未保存的修改</span>
              )}
            </div>

            <ul className="space-y-1 rounded-lg border border-border bg-muted/20 px-3 py-2.5 text-[11px] leading-relaxed text-muted-foreground">
              <li className="flex items-start gap-2">
                <Globe className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                <span>
                  DNS 覆写保存在 custom/override.yaml 的 dns
                  段，与用户规则共存互不覆盖；保存前经真实 mihomo -t 校验并自动备份旧运行配置。
                </span>
              </li>
              <li className="flex items-start gap-2">
                <ShieldAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                <span>
                  监听地址仅允许回环 127.0.0.1；保存时强制 fallback-filter.geoip:
                  false，避免因缺少 GeoIP 数据库而联网下载；GEOIP 相关 fallback 过滤不会生效。
                </span>
              </li>
            </ul>
          </>
        )}
      </CardContent>
    </Card>
  );
}

function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint: string;
  children: ReactNode;
}) {
  return (
    <div className="space-y-1.5 text-xs font-medium text-muted-foreground">
      <span className="block">{label}</span>
      {children}
      <span className="block text-[11px] leading-relaxed font-normal">{hint}</span>
    </div>
  );
}
