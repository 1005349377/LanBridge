import type { ReactNode } from "react";
import {
  CircleAlert,
  CircleCheck,
  Globe,
  LoaderCircle,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  ShieldCheck,
  Wrench,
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
import { PageHeader } from "@/components/common/PageHeader";
import { AppUpdateSection } from "@/features/settings/AppUpdateSection";
import { BasicSettingsSection } from "@/features/settings/BasicSettingsSection";
import { DataMaintenanceSection } from "@/features/settings/DataMaintenanceSection";
import { DnsDiagnosisSection } from "@/features/settings/DnsDiagnosisSection";
import { DnsSettingsSection } from "@/features/settings/DnsSettingsSection";
import { TunSettingsSection } from "@/features/settings/TunSettingsSection";
import {
  useDisableSystemProxy,
  useEnableSystemProxy,
  useForgetSystemProxyManagement,
  useSystemProxyStatus,
} from "@/hooks/use-system-proxy";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime } from "@/utils/format";
import {
  SYSTEM_PROXY_TONE_CLASS,
  summarizeSystemProxy,
  systemProxyEnableHint,
} from "@/utils/system-proxy";

const PLANNED_SETTINGS: { title: string; phase: string; items: string }[] = [
  {
    title: "代理与核心设置",
    phase: "后续阶段",
    items: "HTTP / SOCKS / Mixed 端口、代理模式与日志等级",
  },
];

export function SettingsPage() {
  return (
    <>
      <PageHeader
        title="设置"
        description="已接入应用与核心自动更新（签名清单、下载校验、安装重启与核心镜像回退更新）、基础设置（当前用户开机启动、关闭行为与启动参数）、Windows 当前用户系统代理管理、DNS / Fake-IP 覆写与 DNS 诊断（命中策略、Fake-IP 判定与实测）、TUN 模式（含权限检查、明确授权提权与故障诊断）以及数据与维护（数据目录、配置备份版本、配置恢复、分级重置与诊断导出，诊断导出附带崩溃与稳定性摘要）；其余设置项随对应阶段接入真实能力后逐步开放，不提前展示不可用的开关。"
        badge={
          <Badge variant="secondary">
            P2 · 系统代理 / P3 · 基础设置 / DNS / TUN / 数据维护与恢复重置 / P4 · DNS 诊断 / P5 · 自动更新 / 崩溃记录与诊断
          </Badge>
        }
      />

      <div className="space-y-4">
        <AppUpdateSection />

        <BasicSettingsSection />

        <SystemProxySection />

        <DnsSettingsSection />

        <DnsDiagnosisSection />

        <TunSettingsSection />

        <DataMaintenanceSection />

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-base">
              <Wrench className="size-4 text-muted-foreground" aria-hidden />
              其余设置（未开放）
            </CardTitle>
            <CardDescription>
              以下设置项尚未接入真实运行时能力，将随对应阶段逐步开放；当前不提供开关、输入框或模拟数值。
            </CardDescription>
          </CardHeader>
          <CardContent className="grid gap-2 sm:grid-cols-2">
            {PLANNED_SETTINGS.map((item) => (
              <div
                key={item.title}
                className="rounded-lg border border-dashed border-border bg-muted/20 p-3"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-sm font-medium">{item.title}</span>
                  <Badge variant="outline" className="text-[10px]">
                    {item.phase}
                  </Badge>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-muted-foreground">{item.items}</p>
              </div>
            ))}
          </CardContent>
        </Card>
      </div>
    </>
  );
}

/** Windows 系统代理真实控制区块：状态、启用 / 关闭、PAC 与冲突处理均来自 Rust 返回值 */
function SystemProxySection() {
  const status = useSystemProxyStatus();
  const enable = useEnableSystemProxy();
  const disable = useDisableSystemProxy();
  const forget = useForgetSystemProxyManagement();

  const data = status.data;
  const summary = data ? summarizeSystemProxy(data) : null;
  const busy = enable.isPending || disable.isPending || forget.isPending;
  const refreshing = status.isFetching;
  const actionError = enable.error ?? disable.error ?? forget.error;
  const actionErrorTitle = enable.isError
    ? "启用系统代理失败"
    : disable.isError
      ? "关闭系统代理失败"
      : "放弃系统代理接管失败";
  const enableHint = data ? systemProxyEnableHint(data) : null;

  const retry = () => {
    void status.refetch();
  };

  return (
    <Card>
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex items-center gap-2 text-base">
              <Globe className="size-4 text-primary" aria-hidden />
              系统代理
            </CardTitle>
            <CardDescription>
              管理当前 Windows 用户的系统代理（HKCU Internet Settings）；启用前记录原始设置，关闭、停止核心或退出时按条件恢复，检测到其他程序修改时不覆盖。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新系统代理状态"
            disabled={refreshing}
            onClick={retry}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-4 text-sm">
        {status.isPending && (
          <div className="space-y-4" aria-busy="true" aria-label="正在读取系统代理状态">
            <div className="flex items-center justify-between gap-3">
              <Skeleton className="h-8 w-40" />
              <Skeleton className="h-8 w-56" />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              {Array.from({ length: 4 }).map((_, index) => (
                <div key={index} className="space-y-1.5">
                  <Skeleton className="h-3 w-20" />
                  <Skeleton className="h-4 w-40" />
                </div>
              ))}
            </div>
          </div>
        )}

        {status.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取系统代理状态</div>
                <p className="break-words text-muted-foreground">
                  {getErrorMessage(
                    status.error,
                    "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button variant="outline" size="sm" onClick={retry} disabled={refreshing}>
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                重新检测
              </Button>
            </div>
          </div>
        )}

        {status.isSuccess && data && summary && (
          <>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium",
                  SYSTEM_PROXY_TONE_CLASS[summary.tone],
                )}
              >
                {summary.tone === "success" ? (
                  <CircleCheck className="size-3.5" aria-hidden />
                ) : summary.tone === "danger" ? (
                  <CircleAlert className="size-3.5" aria-hidden />
                ) : summary.tone === "warning" ? (
                  <ShieldAlert className="size-3.5" aria-hidden />
                ) : (
                  <Globe className="size-3.5" aria-hidden />
                )}
                {summary.label}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  aria-label="启用系统代理"
                  disabled={!data.canEnable || busy}
                  onClick={() => enable.mutate()}
                >
                  {enable.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <ShieldCheck aria-hidden />
                  )}
                  {enable.isPending ? "正在启用…" : "启用系统代理"}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  aria-label="关闭系统代理"
                  disabled={!data.canDisable || busy}
                  onClick={() => disable.mutate()}
                >
                  {disable.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <RotateCcw aria-hidden />
                  )}
                  {disable.isPending ? "正在关闭…" : "关闭系统代理"}
                </Button>
              </div>
            </div>

            {actionError != null && (
              <div
                role="alert"
                className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3"
              >
                <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                <div className="min-w-0 space-y-1 text-xs">
                  <div className="font-medium text-foreground">{actionErrorTitle}</div>
                  <p className="break-words leading-relaxed text-muted-foreground">
                    {getErrorMessage(actionError)}
                  </p>
                </div>
              </div>
            )}

            {data.conflict && (
              <div
                role="alert"
                className="space-y-3 rounded-lg border border-status-danger/35 bg-status-danger/5 p-3.5"
              >
                <div className="flex items-start gap-2.5">
                  <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                  <div className="min-w-0 space-y-1 text-xs">
                    <div className="font-medium text-foreground">系统代理冲突</div>
                    <p className="leading-relaxed break-words text-muted-foreground">
                      {data.message ??
                        "检测到系统代理被其他程序修改或状态文件异常，本应用未覆盖当前设置。"}
                    </p>
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    variant="destructive"
                    size="sm"
                    aria-label="放弃系统代理接管"
                    disabled={busy}
                    onClick={() => forget.mutate()}
                  >
                    {forget.isPending ? (
                      <LoaderCircle className="animate-spin" aria-hidden />
                    ) : (
                      <ShieldAlert aria-hidden />
                    )}
                    {forget.isPending ? "正在放弃接管…" : "放弃接管"}
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label="重新检测系统代理状态"
                    disabled={refreshing}
                    onClick={retry}
                  >
                    <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                    重试
                  </Button>
                </div>
              </div>
            )}

            {!data.conflict && data.message && (
              <div
                role="status"
                className={cn(
                  "flex items-start gap-2.5 rounded-lg border p-3 text-xs leading-relaxed",
                  data.disabledAutoConfig
                    ? "border-status-warning/30 bg-status-warning/5"
                    : "border-border bg-muted/25",
                )}
              >
                {data.disabledAutoConfig ? (
                  <ShieldAlert
                    className="mt-0.5 size-4 shrink-0 text-status-warning"
                    aria-hidden
                  />
                ) : (
                  <Globe className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
                )}
                <p className="break-words text-muted-foreground">{data.message}</p>
              </div>
            )}

            {enableHint && !data.conflict && (
              <p className="rounded-lg border border-border bg-muted/20 px-3 py-2 text-xs leading-relaxed text-muted-foreground">
                {enableHint}
              </p>
            )}

            <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
              <DetailItem
                label="当前系统代理"
                value={
                  <span className="flex flex-wrap items-center gap-1.5">
                    <span
                      className={
                        data.enabled ? "text-status-success" : "text-muted-foreground"
                      }
                    >
                      {data.enabled ? "已开启" : "未开启"}
                    </span>
                    {data.currentProxyServer != null && (
                      <span className="font-mono text-xs break-all text-foreground/85">
                        {data.currentProxyServer || "（空）"}
                      </span>
                    )}
                  </span>
                }
                hint={
                  data.hasAutoConfigUrl
                    ? "检测到 AutoConfigURL（PAC 内容不展示）"
                    : data.disabledAutoConfig
                      ? "原始 PAC 已临时清空，关闭 / 退出时恢复"
                      : undefined
                }
              />
              <DetailItem
                label="本应用应用地址"
                value={data.appliedAddress ?? "—（尚未接管）"}
                mono={data.appliedAddress != null}
                hint={
                  data.appliedAtMs != null
                    ? `应用于 ${formatDateTime(data.appliedAtMs)}`
                    : undefined
                }
              />
              <DetailItem
                label="原始设置快照"
                value={
                  data.snapshotAtMs != null
                    ? `已记录（${formatDateTime(data.snapshotAtMs)}）`
                    : "尚未记录"
                }
              />
              <DetailItem
                label="核心状态"
                value={
                  data.coreRunning
                    ? data.coreReady
                      ? "运行中 · Controller 已就绪"
                      : "运行中 · Controller 尚未就绪"
                    : "核心未运行"
                }
                valueClassName={
                  data.coreRunning && data.coreReady
                    ? "text-status-success"
                    : data.coreRunning
                      ? "text-status-warning"
                      : "text-muted-foreground"
                }
              />
            </dl>

            <p className="text-xs leading-relaxed text-muted-foreground">
              系统代理写入当前用户注册表（无需管理员权限）；状态文件保存在应用数据目录。停止核心、正常退出或应用下次启动时均会在注册表仍等于本应用写入值时恢复原始设置；外部修改不会被覆盖。
            </p>
          </>
        )}
      </CardContent>
    </Card>
  );
}

function DetailItem({
  label,
  value,
  hint,
  mono,
  valueClassName,
}: {
  label: string;
  value: ReactNode;
  hint?: string;
  mono?: boolean;
  valueClassName?: string;
}) {
  return (
    <div className="min-w-0 space-y-1">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd
        className={cn(
          "break-words text-sm font-medium text-foreground/90",
          mono && "font-mono text-xs",
          valueClassName,
        )}
      >
        {value}
      </dd>
      {hint && <p className="text-[11px] leading-relaxed text-muted-foreground">{hint}</p>}
    </div>
  );
}
