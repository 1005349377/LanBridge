import {
  CircleAlert,
  CircleCheck,
  Info,
  LoaderCircle,
  Power,
  RefreshCw,
  ShieldAlert,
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
import {
  useBasicSettings,
  useSaveBasicSettings,
  useSetAutostartEnabled,
} from "@/hooks/use-basic-settings";
import type { AutostartStatus, CloseBehavior } from "@/types/basic";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime } from "@/utils/format";

type BasicTone = "success" | "warning" | "danger" | "neutral";

const BASIC_TONE_CLASS: Record<BasicTone, string> = {
  success: "border-status-success/35 bg-status-success/10 text-status-success",
  warning: "border-status-warning/35 bg-status-warning/10 text-status-warning",
  danger: "border-status-danger/35 bg-status-danger/10 text-status-danger",
  neutral: "border-border bg-muted/40 text-muted-foreground",
};

const CLOSE_OPTIONS: {
  value: CloseBehavior;
  label: string;
  description: string;
  requiresTray?: boolean;
}[] = [
  {
    value: "exit",
    label: "退出应用",
    description: "关闭主窗口即退出应用：停止核心、按条件恢复系统代理并清理 TUN 覆写（默认）。",
  },
  {
    value: "minimize",
    label: "最小化主窗口",
    description:
      "关闭主窗口改为最小化到任务栏，保持应用、核心、系统代理与 TUN 运行；可随时从任务栏恢复。",
  },
  {
    value: "minimize_to_tray",
    label: "最小化到系统托盘",
    description:
      "关闭窗口时隐藏到系统托盘，保持应用、核心、系统代理与 TUN 运行；可从托盘图标恢复或退出。",
    requiresTray: true,
  },
];

function summarizeAutostart(status: AutostartStatus): { tone: BasicTone; label: string } {
  if (!status.supported) {
    return { tone: "warning", label: "当前平台不支持" };
  }
  if (status.error) {
    return { tone: "danger", label: "读取失败" };
  }
  if (status.stale) {
    return { tone: "warning", label: "需修复" };
  }
  if (status.enabled && status.startupApprovedDisabled) {
    return { tone: "warning", label: "已被启动应用禁用" };
  }
  if (status.enabled) {
    return { tone: "success", label: "已启用" };
  }
  return { tone: "neutral", label: "未启用" };
}

/** 设置页「基础设置」区块（P3-005）：当前用户 Run 开机启动、关闭行为与启动参数 */
export function BasicSettingsSection() {
  const query = useBasicSettings();
  const save = useSaveBasicSettings();
  const autostart = useSetAutostartEnabled();

  const data = query.data;
  const summary = data ? summarizeAutostart(data.autostart) : null;
  const busy = save.isPending || autostart.isPending;
  const refreshing = query.isFetching && !busy;
  const actionError = autostart.error ?? save.error;
  const actionErrorTitle = autostart.isError ? "开机启动操作失败" : "保存关闭行为失败";

  const handleAutostart = (enabled: boolean) => {
    save.reset();
    autostart.reset();
    autostart.mutate(enabled, {
      onError: () => {
        void query.refetch();
      },
    });
  };

  const handleCloseBehavior = (closeBehavior: CloseBehavior) => {
    if (!data || data.closeBehavior === closeBehavior || busy) return;
    save.reset();
    autostart.reset();
    save.mutate({ closeBehavior });
  };

  return (
    <Card data-testid="basic-settings-section">
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
              <Power className="size-4 text-primary" aria-hidden />
              基础设置 · 开机启动与关闭行为
              {summary && (
                <Badge
                  variant={
                    data?.autostart.enabled &&
                    !data.autostart.stale &&
                    !data.autostart.startupApprovedDisabled
                      ? "default"
                      : "secondary"
                  }
                  className="text-[10px]"
                  data-testid="basic-status-badge"
                >
                  开机启动：{summary.label}
                </Badge>
              )}
            </CardTitle>
            <CardDescription>
              通过当前用户 Run 注册表配置开机启动（无需管理员权限），并选择关闭主窗口时的行为；所有状态来自真实注册表与本次进程启动参数。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新基础设置状态"
            disabled={refreshing}
            onClick={() => void query.refetch()}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-4 text-sm">
        {query.isPending && (
          <div className="space-y-4" aria-busy="true" aria-label="正在读取基础设置状态">
            <div className="flex items-center justify-between gap-3">
              <Skeleton className="h-8 w-44" />
              <Skeleton className="h-8 w-56" />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              {Array.from({ length: 4 }).map((_, index) => (
                <div key={index} className="space-y-1.5">
                  <Skeleton className="h-3 w-20" />
                  <Skeleton className="h-4 w-48" />
                </div>
              ))}
            </div>
          </div>
        )}

        {query.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取基础设置状态</div>
                <p className="break-words text-muted-foreground">
                  {getErrorMessage(
                    query.error,
                    "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                aria-label="重新读取基础设置"
                disabled={refreshing}
                onClick={() => void query.refetch()}
              >
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                重新读取
              </Button>
            </div>
          </div>
        )}

        {data && summary && (
          <>
            {/* 开机启动 */}
            <section
              aria-label="开机启动设置"
              data-testid="autostart-block"
              className="space-y-3 rounded-lg border border-border p-3.5"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="space-y-1">
                  <div className="font-medium">开机启动（当前用户 Run 注册表）</div>
                  <p className="text-xs leading-relaxed text-muted-foreground">
                    写入{" "}
                    <span className="font-mono text-foreground/90">{data.autostart.registryKey}</span>{" "}
                    下值名{" "}
                    <span className="font-mono text-foreground/90">{data.autostart.valueName}</span>
                    ，仅对当前用户生效，不需要管理员权限。
                  </p>
                </div>
                <div
                  className={cn(
                    "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium",
                    BASIC_TONE_CLASS[summary.tone],
                  )}
                >
                  {summary.tone === "success" ? (
                    <CircleCheck className="size-3.5" aria-hidden />
                  ) : summary.tone === "warning" ? (
                    <ShieldAlert className="size-3.5" aria-hidden />
                  ) : summary.tone === "danger" ? (
                    <CircleAlert className="size-3.5" aria-hidden />
                  ) : (
                    <Power className="size-3.5" aria-hidden />
                  )}
                  {summary.label}
                </div>
              </div>

              {data.autostart.enabled && data.autostart.startupApprovedDisabled && (
                <div
                  role="status"
                  data-testid="autostart-startup-approved-warning"
                  className="flex items-start gap-2.5 rounded-lg border border-status-warning/35 bg-status-warning/5 p-3 text-xs"
                >
                  <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                  <div className="min-w-0 space-y-1">
                    <div className="font-medium text-foreground">已被 Windows「启动应用」禁用</div>
                    <p className="break-words leading-relaxed text-muted-foreground">
                      任务管理器的「启动应用」已禁用本项（注册表 StartupApproved\Run 值{" "}
                      <span className="font-mono text-foreground/90">{data.autostart.valueName}</span>{" "}
                      ），登录 Windows 时不会自动启动 LanBridge；点击「重新启用开机启动」可同时恢复该开关。
                    </p>
                  </div>
                </div>
              )}

              {data.autostart.error && (
                <div
                  role="alert"
                  data-testid="autostart-read-error"
                  className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3 text-xs"
                >
                  <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                  <div className="min-w-0 space-y-1">
                    <div className="font-medium text-foreground">读取开机启动注册表失败</div>
                    <p className="break-words leading-relaxed text-muted-foreground">
                      {data.autostart.error}
                    </p>
                  </div>
                </div>
              )}

              {data.message && (
                <div
                  role="status"
                  data-testid="basic-message"
                  className="flex items-start gap-2.5 rounded-lg border border-status-warning/35 bg-status-warning/5 p-3 text-xs"
                >
                  <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                  <p className="break-words leading-relaxed text-muted-foreground">
                    {data.message}
                  </p>
                </div>
              )}

              <dl className="grid gap-3 rounded-lg bg-muted/25 p-3 sm:grid-cols-2">
                <div className="min-w-0 space-y-1">
                  <dt className="text-xs text-muted-foreground">当前程序路径</dt>
                  <dd className="break-all font-mono text-xs text-foreground/90">
                    {data.autostart.currentExe}
                  </dd>
                </div>
                <div className="min-w-0 space-y-1">
                  <dt className="text-xs text-muted-foreground">期望启动命令</dt>
                  <dd className="break-all font-mono text-xs text-foreground/90">
                    {data.autostart.expectedCommand}
                  </dd>
                </div>
                <div className="min-w-0 space-y-1 sm:col-span-2">
                  <dt className="text-xs text-muted-foreground">注册表当前值</dt>
                  <dd
                    className={cn(
                      "break-all font-mono text-xs",
                      data.autostart.entryCommand
                        ? "text-foreground/90"
                        : "text-muted-foreground",
                    )}
                  >
                    {data.autostart.entryCommand ?? "（不存在）"}
                  </dd>
                </div>
              </dl>

              <div className="flex flex-wrap items-center gap-2">
                {!data.autostart.enabled && (
                  <Button
                    size="sm"
                    aria-label="启用开机启动"
                    disabled={busy || !data.autostart.supported}
                    onClick={() => handleAutostart(true)}
                  >
                    {autostart.isPending && autostart.variables === true ? (
                      <LoaderCircle className="animate-spin" aria-hidden />
                    ) : (
                      <Power aria-hidden />
                    )}
                    {autostart.isPending && autostart.variables === true
                      ? "正在写入…"
                      : "启用开机启动"}
                  </Button>
                )}
                {data.autostart.enabled && !data.autostart.matchesCurrent && (
                  <Button
                    size="sm"
                    aria-label="修复开机启动"
                    disabled={busy || !data.autostart.supported}
                    onClick={() => handleAutostart(true)}
                  >
                    {autostart.isPending && autostart.variables === true ? (
                      <LoaderCircle className="animate-spin" aria-hidden />
                    ) : (
                      <Wrench aria-hidden />
                    )}
                    {autostart.isPending && autostart.variables === true
                      ? "正在修复…"
                      : "修复开机启动"}
                  </Button>
                )}
                {data.autostart.enabled &&
                  data.autostart.matchesCurrent &&
                  data.autostart.startupApprovedDisabled && (
                    <Button
                      size="sm"
                      data-testid="autostart-reenable"
                      aria-label="重新启用开机启动"
                      disabled={busy || !data.autostart.supported}
                      onClick={() => handleAutostart(true)}
                    >
                      {autostart.isPending && autostart.variables === true ? (
                        <LoaderCircle className="animate-spin" aria-hidden />
                      ) : (
                        <Power aria-hidden />
                      )}
                      {autostart.isPending && autostart.variables === true
                        ? "正在重新启用…"
                        : "重新启用开机启动"}
                    </Button>
                  )}
                {data.autostart.enabled && (
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label="关闭开机启动"
                    disabled={busy || !data.autostart.supported}
                    onClick={() => handleAutostart(false)}
                  >
                    {autostart.isPending && autostart.variables === false ? (
                      <LoaderCircle className="animate-spin" aria-hidden />
                    ) : (
                      <Power aria-hidden />
                    )}
                    {autostart.isPending && autostart.variables === false
                      ? "正在移除…"
                      : "关闭开机启动"}
                  </Button>
                )}
                {data.autostart.enabled && data.autostart.matchesCurrent && (
                  <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
                    <CircleCheck className="size-3.5 text-status-success" aria-hidden />
                    注册表值与当前程序一致
                  </span>
                )}
              </div>

              <p className="text-xs leading-relaxed text-muted-foreground">
                开机启动仅拉起应用并最小化主窗口（参数{" "}
                <span className="font-mono text-foreground/90">{data.autostart.startupArg}</span>
                ），不会自动启动核心、接管系统代理或开启 TUN。若程序移动或升级后路径变化，这里会提示「需修复」；若在任务管理器「启动应用」中被禁用，这里会提示「已被启动应用禁用」并可重新启用。
              </p>
            </section>

            {/* 关闭行为 */}
            <section
              aria-label="关闭行为设置"
              data-testid="close-behavior-block"
              className="space-y-3 rounded-lg border border-border p-3.5"
            >
              <div className="space-y-1">
                <div className="font-medium">关闭主窗口时</div>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  选择关闭主窗口按钮的行为并持久化到本机设置；改动立即生效于下一次关闭窗口。
                </p>
              </div>

              <div className="grid gap-2.5 sm:grid-cols-3" role="group" aria-label="关闭行为">
                {CLOSE_OPTIONS.map((option) => {
                  const selected = data.closeBehavior === option.value;
                  const optionDisabled = busy || (option.requiresTray === true && !data.trayAvailable);
                  const savingThis =
                    save.isPending && save.variables?.closeBehavior === option.value;
                  const description = option.requiresTray && !data.trayAvailable
                    ? "当前环境系统托盘不可用，暂不可选；请选择「最小化主窗口」或「退出应用」。"
                    : option.description;
                  return (
                    <button
                      key={option.value}
                      type="button"
                      aria-label={`关闭行为：${option.label}`}
                      aria-pressed={selected}
                      data-testid={`close-option-${option.value}`}
                      disabled={optionDisabled}
                      title={
                        option.requiresTray && !data.trayAvailable
                          ? "当前环境系统托盘不可用"
                          : undefined
                      }
                      onClick={() => handleCloseBehavior(option.value)}
                      className={cn(
                        "flex h-full flex-col gap-1.5 rounded-lg border p-3 text-left transition-colors",
                        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
                        selected
                          ? "border-primary bg-primary/5"
                          : "border-border hover:bg-muted/40",
                        (busy || optionDisabled) && "cursor-not-allowed opacity-70",
                      )}
                    >
                      <span className="flex items-center justify-between gap-2">
                        <span className="text-sm font-medium">{option.label}</span>
                        {savingThis ? (
                          <LoaderCircle className="size-4 animate-spin text-primary" aria-hidden />
                        ) : selected ? (
                          <CircleCheck className="size-4 text-primary" aria-hidden />
                        ) : null}
                      </span>
                      <span className="text-xs leading-relaxed text-muted-foreground">
                        {description}
                      </span>
                    </button>
                  );
                })}
              </div>

              <p className="flex items-start gap-1.5 text-xs leading-relaxed text-muted-foreground">
                <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
                <span>
                  {data.trayAvailable
                    ? "系统托盘已就绪：左键单击托盘图标显示主窗口，右键菜单可启停核心 / 系统代理并退出。"
                    : "当前环境系统托盘不可用：「最小化到系统托盘」不可选；若已保存该行为，关闭主窗口时实际按「最小化主窗口」处理。"}
                </span>
              </p>
            </section>

            {/* 本次启动与启动参数 */}
            <section
              aria-label="启动参数与本次启动"
              data-testid="launch-info-block"
              className="space-y-3 rounded-lg border border-border p-3.5"
            >
              <div className="font-medium">本次启动与支持的启动参数</div>
              <dl className="grid gap-3 sm:grid-cols-3">
                <div className="space-y-1">
                  <dt className="text-xs text-muted-foreground">启动方式</dt>
                  <dd className="text-xs font-medium text-foreground/90">
                    {data.launch.launchedViaAutostart ? "开机启动拉起" : "手动启动"}
                  </dd>
                </div>
                <div className="space-y-1">
                  <dt className="text-xs text-muted-foreground">启动时最小化主窗口</dt>
                  <dd className="text-xs font-medium text-foreground/90">
                    {data.launch.startedMinimized ? "是" : "否"}
                  </dd>
                </div>
                <div className="space-y-1">
                  <dt className="text-xs text-muted-foreground">识别到的业务启动参数</dt>
                  <dd className="break-all font-mono text-xs text-foreground/90">
                    {data.launch.launchFlags.length > 0
                      ? data.launch.launchFlags.join(" ")
                      : "（无）"}
                  </dd>
                </div>
              </dl>
              <div className="overflow-hidden rounded-lg border border-border">
                <table className="w-full text-left text-xs">
                  <thead className="bg-muted/40 text-muted-foreground">
                    <tr>
                      <th scope="col" className="px-3 py-2 font-medium">
                        参数
                      </th>
                      <th scope="col" className="px-3 py-2 font-medium">
                        说明
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.startupArgs.map((item) => (
                      <tr key={item.flag} className="border-t border-border">
                        <td className="whitespace-nowrap px-3 py-2 align-top font-mono text-foreground/90">
                          {item.flag}
                        </td>
                        <td className="px-3 py-2 align-top leading-relaxed text-muted-foreground">
                          {item.description}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </section>

            {actionError != null && (
              <div
                role="alert"
                data-testid="basic-action-error"
                className="flex flex-col gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3"
              >
                <div className="flex items-start gap-2.5">
                  <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                  <div className="min-w-0 space-y-1 text-xs">
                    <div className="font-medium text-foreground">{actionErrorTitle}</div>
                    <p className="break-words leading-relaxed text-muted-foreground">
                      {getErrorMessage(actionError)}
                    </p>
                  </div>
                </div>
                <div>
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label="重试前刷新基础设置状态"
                    disabled={refreshing}
                    onClick={() => void query.refetch()}
                  >
                    <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                    刷新状态
                  </Button>
                </div>
              </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
              <span>最近刷新：{formatDateTime(data.updatedAtMs)}</span>
              <span>关闭行为保存在本机 SQLite 设置表；开机启动状态实时读取当前用户注册表。</span>
            </div>
          </>
        )}
      </CardContent>
    </Card>
  );
}
