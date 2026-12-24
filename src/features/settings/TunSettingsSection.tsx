import { useState } from "react";
import type { ReactNode } from "react";
import {
  CircleAlert,
  CircleCheck,
  Info,
  LoaderCircle,
  Network,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  ShieldCheck,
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
import { Skeleton } from "@/components/ui/skeleton";
import { useDisableTun, useEnableTun, useTunState } from "@/hooks/use-tun";
import type { TunState } from "@/types/tun";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatDateTime } from "@/utils/format";

type TunTone = "success" | "warning" | "danger" | "neutral";

const TUN_TONE_CLASS: Record<TunTone, string> = {
  success: "border-status-success/35 bg-status-success/10 text-status-success",
  warning: "border-status-warning/35 bg-status-warning/10 text-status-warning",
  danger: "border-status-danger/35 bg-status-danger/10 text-status-danger",
  neutral: "border-border bg-muted/40 text-muted-foreground",
};

function summarizeTun(data: TunState): { tone: TunTone; label: string } {
  if (!data.platformSupported) {
    return { tone: "warning", label: "当前平台不支持 TUN" };
  }
  if (data.active) {
    return { tone: "success", label: "TUN 模式已启用并生效" };
  }
  if (data.residualDetected) {
    return { tone: "danger", label: "检测到残留 TUN 适配器或路由" };
  }
  if (data.configured && !data.coreRunning) {
    return { tone: "warning", label: "已配置 TUN · 核心未运行" };
  }
  if (data.configured && data.coreRunning && !data.coreElevated) {
    return { tone: "warning", label: "已配置 TUN · 核心未提权" };
  }
  if (data.configured && data.coreElevated) {
    return { tone: "warning", label: "TUN 启动中 · 等待适配器与路由" };
  }
  return { tone: "neutral", label: "TUN 模式未启用" };
}

/** 设置页「网络设置 · TUN 模式」区块：态来自 Rust 探测，启用前明确说明影响并请求管理员授权 */
export function TunSettingsSection() {
  const query = useTunState();
  const enable = useEnableTun();
  const disable = useDisableTun();
  const [confirming, setConfirming] = useState(false);
  const [dismissedRecovery, setDismissedRecovery] = useState<string | null>(null);

  const data = query.data;
  const summary = data ? summarizeTun(data) : null;
  const busy = enable.isPending || disable.isPending;
  const refreshing = query.isFetching && !busy;
  const actionError = enable.error ?? disable.error;
  const actionErrorTitle = enable.isError ? "启用 TUN 模式失败" : "关闭 TUN 模式失败";

  const recoveryNotice =
    data?.recoveryNotice && data.recoveryNotice !== dismissedRecovery
      ? data.recoveryNotice
      : null;

  const canEnable =
    data != null &&
    data.platformSupported &&
    data.coreAvailable &&
    !data.active &&
    !busy;
  const canDisable = data != null && (data.configured || data.coreElevated) && !busy;

  const handleConfirmEnable = () => {
    setConfirming(false);
    enable.mutate(undefined, {
      onError: () => {
        void query.refetch();
      },
    });
  };

  const handleDisable = () => {
    setConfirming(false);
    disable.mutate(undefined, {
      onError: () => {
        void query.refetch();
      },
    });
  };

  return (
    <Card data-testid="tun-section">
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
              <Network className="size-4 text-primary" aria-hidden />
              网络设置 · TUN 模式
              {summary && (
                <Badge
                  variant={data?.active ? "default" : "secondary"}
                  className="text-[10px]"
                  data-testid="tun-status-badge"
                >
                  {summary.label}
                </Badge>
              )}
            </CardTitle>
            <CardDescription>
              在 Windows 上通过提权辅助进程（helper）托管 Mihomo 核心并创建 Wintun 虚拟网卡，接管系统默认路由与
              DNS（仅 Windows x64）。启用前需明确确认并允许管理员授权；关闭后恢复普通核心与原有路由。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新 TUN 模式状态"
            disabled={refreshing}
            onClick={() => void query.refetch()}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-4 text-sm">
        {query.isPending && (
          <div className="space-y-4" aria-busy="true" aria-label="正在读取 TUN 模式状态">
            <div className="flex items-center justify-between gap-3">
              <Skeleton className="h-8 w-44" />
              <Skeleton className="h-8 w-64" />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              {Array.from({ length: 6 }).map((_, index) => (
                <div key={index} className="space-y-1.5">
                  <Skeleton className="h-3 w-20" />
                  <Skeleton className="h-4 w-40" />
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
                <div className="font-medium">无法读取 TUN 模式状态</div>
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
                aria-label="重新检测 TUN 模式状态"
                disabled={refreshing}
                onClick={() => void query.refetch()}
              >
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                重新检测
              </Button>
            </div>
          </div>
        )}

        {data && summary && (
          <>
            {recoveryNotice && (
              <div
                role="status"
                data-testid="tun-recovery-notice"
                className="flex items-start justify-between gap-3 rounded-lg border border-status-warning/35 bg-status-warning/5 p-3.5"
              >
                <div className="flex min-w-0 items-start gap-2.5">
                  <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                  <div className="min-w-0 space-y-1 text-xs">
                    <div className="font-medium text-foreground">已从异常退出中恢复</div>
                    <p className="break-words leading-relaxed text-muted-foreground">
                      {recoveryNotice}
                    </p>
                  </div>
                </div>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  className="shrink-0"
                  aria-label="关闭恢复提示"
                  onClick={() => setDismissedRecovery(recoveryNotice)}
                >
                  <X aria-hidden />
                </Button>
              </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-3">
              <div
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium",
                  TUN_TONE_CLASS[summary.tone],
                )}
              >
                {summary.tone === "success" ? (
                  <CircleCheck className="size-3.5" aria-hidden />
                ) : summary.tone === "warning" ? (
                  <ShieldAlert className="size-3.5" aria-hidden />
                ) : summary.tone === "danger" ? (
                  <CircleAlert className="size-3.5" aria-hidden />
                ) : (
                  <Network className="size-3.5" aria-hidden />
                )}
                {summary.label}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  aria-label="启用 TUN 模式"
                  disabled={!canEnable}
                  onClick={() => setConfirming(true)}
                >
                  {enable.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <ShieldCheck aria-hidden />
                  )}
                  {enable.isPending ? "正在启用…" : "启用 TUN 模式"}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  aria-label="关闭 TUN 模式"
                  disabled={!canDisable}
                  onClick={handleDisable}
                >
                  {disable.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <RotateCcw aria-hidden />
                  )}
                  {disable.isPending ? "正在关闭…" : "关闭 TUN 模式"}
                </Button>
              </div>
            </div>

            {confirming && canEnable && (
              <div
                role="group"
                aria-label="启用 TUN 模式确认"
                data-testid="tun-enable-confirm"
                className="space-y-3 rounded-lg border border-status-warning/40 bg-status-warning/5 p-3.5"
              >
                <div className="flex items-start gap-2.5">
                  <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                  <div className="min-w-0 space-y-1.5 text-xs">
                    <div className="font-medium text-foreground">
                      启用 TUN 模式前请确认以下影响
                    </div>
                    <ul className="list-disc space-y-1 pl-4 leading-relaxed text-muted-foreground">
                      <li>
                        将弹出 Windows 管理员授权（UAC）提示；仅在你在提示中允许后才会继续，拒绝或取消不会修改配置。
                      </li>
                      <li>
                        当前核心会被停止并改由管理员权限的辅助进程托管（helper），界面本身仍保持普通权限；启用期间重建核心流量会短暂中断。
                      </li>
                      <li>
                        系统会创建名为 <span className="font-mono text-foreground/90">{data.deviceName}</span>{" "}
                        的 Wintun 虚拟网卡，并接管 IPv4 默认路由与 DNS（劫持{" "}
                        <span className="font-mono text-foreground/90">
                          {data.dnsHijack.join("、")}
                        </span>
                        ）。
                      </li>
                      <li>
                        配置会先经真实 <span className="font-mono text-foreground/90">mihomo -t</span>{" "}
                        校验，写入 <span className="font-mono text-foreground/90">custom/override.yaml</span>{" "}
                        的 <span className="font-mono text-foreground/90">tun</span> 段；失败会自动回滚并恢复原核心。
                      </li>
                      <li>
                        可随时点击「关闭 TUN 模式」移除配置、恢复普通核心并回收管理员权限；应用异常退出时辅助进程会随界面退出而终止核心，下次启动自动清理遗留配置。
                      </li>
                    </ul>
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    size="sm"
                    aria-label="确认并请求管理员授权启用 TUN 模式"
                    onClick={handleConfirmEnable}
                  >
                    <ShieldCheck aria-hidden />
                    确认并请求管理员授权
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label="取消启用 TUN 模式"
                    onClick={() => setConfirming(false)}
                  >
                    取消
                  </Button>
                </div>
              </div>
            )}

            {actionError != null && (
              <div
                role="alert"
                data-testid="tun-action-error"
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
                    aria-label="重试前刷新 TUN 状态"
                    disabled={refreshing}
                    onClick={() => void query.refetch()}
                  >
                    <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                    刷新状态
                  </Button>
                </div>
              </div>
            )}

            {data.residualDetected && (
              <div
                role="alert"
                className="flex items-start gap-2.5 rounded-lg border border-status-danger/35 bg-status-danger/5 p-3"
              >
                <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                <div className="min-w-0 space-y-1 text-xs">
                  <div className="font-medium text-foreground">检测到残留 TUN 适配器或默认路由</div>
                  <p className="break-words leading-relaxed text-muted-foreground">
                    {data.message ??
                      "请确认没有其他代理软件正在使用 TUN；如网络异常，请重新启用并关闭 TUN 模式，或重启系统恢复网络。"}
                  </p>
                </div>
              </div>
            )}

            {!data.residualDetected && data.message && (
              <div
                role="status"
                className="flex items-start gap-2.5 rounded-lg border border-border bg-muted/25 p-3 text-xs leading-relaxed"
              >
                <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                <p className="break-words text-muted-foreground">{data.message}</p>
              </div>
            )}

            <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
              <DetailItem
                label="TUN 状态"
                value={
                  data.active
                    ? "已生效 · 提权核心 + 适配器 + 默认路由均就绪"
                    : data.configured
                      ? "已配置 · 尚未完全生效"
                      : "未启用"
                }
                valueClassName={
                  data.active
                    ? "text-status-success"
                    : data.configured
                      ? "text-status-warning"
                      : "text-muted-foreground"
                }
                hint={
                  data.configured
                    ? "配置意向保存在 custom/override.yaml 的 tun 段"
                    : "启用后才会写入 custom/override.yaml"
                }
              />
              <DetailItem
                label="核心进程"
                value={
                  data.coreRunning
                    ? data.coreElevated
                      ? "运行中 · 提权 TUN 会话（helper 托管）"
                      : "运行中 · 普通权限"
                    : "核心未运行"
                }
                valueClassName={
                  data.active
                    ? "text-status-success"
                    : data.coreRunning
                      ? data.coreElevated
                        ? "text-status-warning"
                        : "text-foreground/90"
                      : "text-muted-foreground"
                }
                hint={
                  data.coreAvailable
                    ? undefined
                    : "未检测到可用的 Mihomo 核心，启用前请先在「配置 / 核心」检查核心路径"
                }
              />
              <DetailItem
                label="TUN 适配器"
                value={
                  data.adapterPresent
                    ? `存在（接口索引 ${data.adapterIfIndex ?? "—"}）`
                    : "未检测到"
                }
                valueClassName={
                  data.adapterPresent
                    ? data.active
                      ? "text-status-success"
                      : "text-status-warning"
                    : "text-muted-foreground"
                }
                hint={`别名固定为 ${data.deviceName}（Wintun / Meta Tunnel）`}
              />
              <DetailItem
                label="IPv4 默认路由"
                value={data.routeActive ? "已指向 TUN 适配器" : "未接管"}
                valueClassName={
                  data.routeActive
                    ? data.active
                      ? "text-status-success"
                      : "text-status-warning"
                    : "text-muted-foreground"
                }
                hint="关闭 TUN 或停止提权核心后由系统自动恢复原有默认路由"
              />
              <DetailItem
                label="权限与授权"
                value={
                  !data.platformSupported
                    ? "当前平台不支持"
                    : data.uiElevated
                      ? "界面进程已具备管理员权限"
                      : data.canRequestElevation
                        ? "界面保持普通权限 · 启用时请求 UAC 授权"
                        : "无法请求管理员授权"
                }
                hint={
                  data.uiElevated && data.platformSupported
                    ? "当前会话已提权，启动提权核心时可能不会弹出 UAC 提示"
                    : "辅助进程以管理员权限仅托管核心；界面与配置编辑保持普通权限"
                }
              />
              <DetailItem
                label="Wintun 驱动检查"
                value={data.wintun.driverInstalled ? "已检测到系统驱动" : "未检测到系统驱动"}
                valueClassName={
                  data.wintun.driverInstalled ? "text-status-success" : "text-status-warning"
                }
                hint={
                  data.wintun.driverPath ??
                  "核心内置 Wintun 运行时；未检测到驱动时启用会在管理员授权下尝试安装"
                }
              />
              <DetailItem
                label="固定 TUN 参数"
                value={`${data.stack} · 自动路由 · 自动探测接口`}
                mono
                hint={`DNS 劫持：${data.dnsHijack.join("、")}`}
              />
              <DetailItem
                label="状态更新时间"
                value={formatDateTime(data.updatedAtMs)}
                hint="每 3 秒自动刷新，感知核心启停与适配器 / 路由变化"
              />
            </dl>

            <div className="flex items-start gap-2 rounded-lg border border-border bg-muted/20 px-3 py-2.5 text-xs leading-relaxed text-muted-foreground">
              <Info className="mt-0.5 size-3.5 shrink-0" aria-hidden />
              <p>
                Wintun 状态：{data.wintun.message}。启用与关闭均先经真实{" "}
                <span className="font-mono">mihomo -t</span>{" "}
                校验，失败自动回滚配置并恢复原核心；提权核心日志追加写入{" "}
                <span className="font-mono">mihomo/logs/core.log</span>，可在「日志」页查看核心输出。
                本页不改写系统 DNS 设置或注册表代理（系统代理请在上方区块单独管理）。
              </p>
            </div>

            <p className="text-xs leading-relaxed text-muted-foreground">
              提示：TUN 模式仅接管默认路由，不会修改系统代理（HKCU Internet Settings）与系统 DNS
              配置；如同时启用系统代理与 TUN，请确保系统代理指向本应用本地端口或按需只保留其一。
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
      {hint && <p className="text-[11px] leading-relaxed break-words text-muted-foreground">{hint}</p>}
    </div>
  );
}
