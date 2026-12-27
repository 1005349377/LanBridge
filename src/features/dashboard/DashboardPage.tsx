import type { ReactNode } from "react";
import { Link } from "react-router-dom";
import {
  ArrowRight,
  CircleAlert,
  CircleCheck,
  Cpu,
  LoaderCircle,
  RefreshCw,
  Server,
  ShieldAlert,
  ShieldCheck,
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
import { NAV_GROUPS } from "@/components/layout/nav-items";
import { useAppInfo } from "@/hooks/use-app-info";
import { useBackendHealth } from "@/hooks/use-backend-health";
import { useMihomoCoreInfo } from "@/hooks/use-mihomo-core";
import type { MihomoCoreInfo, MihomoCoreStatus } from "@/types/mihomo";
import { cn } from "@/utils/cn";
import { formatUptime } from "@/utils/format";
import { CoreControlCard } from "./CoreControlCard";
import { ExitIpCard } from "./ExitIpCard";
import { RecentLogsCard } from "./RecentLogsCard";
import { SystemProxyCard } from "./SystemProxyCard";
import { TrafficCard } from "./TrafficCard";

export function DashboardPage() {
  return (
    <>
      <PageHeader
        title="仪表盘"
        description="LanBridge 运行总览：当前出口 IP 真实检测、实时流量统计（速率 / 累计 / 最近 30 分钟）、后端与核心二进制的真实检测结果、Mihomo 进程启停、Controller 运行状态、系统代理状态与快捷开关、异常退出记录与最近核心日志。"
        badge={<Badge variant="secondary">P2 ~ P4 · 核心、系统代理、链路诊断与流量统计</Badge>}
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <BackendCard />
        <MihomoCard />
        <CoreControlCard />
        <RecentLogsCard />
        <SystemProxyCard />
        <ExitIpCard />
        <TrafficCard />
        <RoadmapCard />
      </div>
    </>
  );
}

/** 桌面后端信息：全部来自 Rust 命令的真实返回值 */
function BackendCard() {
  const appInfo = useAppInfo();
  const health = useBackendHealth();

  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <Server className="size-4 text-primary" aria-hidden />
          桌面后端
        </CardTitle>
        <CardDescription>
          React 前端通过 Tauri IPC 调用 Rust 命令，以下是 Rust 后端返回的真实信息。
        </CardDescription>
      </CardHeader>
      <CardContent>
        {appInfo.isPending && (
          <div className="grid gap-3 sm:grid-cols-2" aria-busy="true" aria-label="正在加载后端信息">
            {Array.from({ length: 6 }).map((_, index) => (
              <div key={index} className="space-y-1.5">
                <Skeleton className="h-3 w-16" />
                <Skeleton className="h-4 w-28" />
              </div>
            ))}
          </div>
        )}

        {appInfo.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法连接桌面后端</div>
                <p className="text-muted-foreground">
                  {appInfo.error instanceof Error
                    ? appInfo.error.message
                    : "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。"}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void appInfo.refetch()}
                disabled={appInfo.isFetching}
              >
                <RefreshCw className={cn("size-3.5", appInfo.isFetching && "animate-spin")} />
                重新检测
              </Button>
            </div>
          </div>
        )}

        {appInfo.isSuccess && (
          <div className="space-y-5">
            <dl className="grid gap-x-6 gap-y-4 sm:grid-cols-2 lg:grid-cols-3">
              <InfoField label="服务名称" value={appInfo.data.name} />
              <InfoField label="应用版本" value={`v${appInfo.data.version}`} mono />
              <InfoField label="当前阶段" value={appInfo.data.phase} />
              <InfoField label="操作系统" value={appInfo.data.os} />
              <InfoField label="处理器架构" value={appInfo.data.arch} monitor />
              <InfoField
                label="构建配置"
                value={appInfo.data.debug ? "Debug（开发构建）" : "Release（发布构建）"}
              />
            </dl>

            <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-muted/30 px-3 py-2.5 text-sm">
              <span className="inline-flex items-center gap-2">
                <CircleCheck className="size-4 text-status-success" aria-hidden />
                后端健康检查
              </span>
              {health.isPending ? (
                <span className="inline-flex items-center gap-1.5 text-muted-foreground">
                  <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
                  检测中
                </span>
              ) : health.isError ? (
                <span className="text-status-warning">检测失败</span>
              ) : (
                <span className="text-muted-foreground">
                  状态 <span className="font-mono text-status-success">{health.data.status}</span>
                  <span className="mx-1.5 text-border">·</span>
                  已运行 {formatUptime(health.data.uptimeSecs)}
                </span>
              )}
            </div>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

/** Mihomo 核心二进制检测：版本、校验和与路径均来自 Rust 侧真实探测结果 */
function MihomoCard() {
  const core = useMihomoCoreInfo();

  return (
    <Card>
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex items-center gap-2 text-base">
              <Cpu className="size-4 text-primary" aria-hidden />
              Mihomo 核心
            </CardTitle>
            <CardDescription>Sidecar 二进制完整性与版本检测</CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="重新检测 Mihomo 核心"
            disabled={core.isFetching}
            onClick={() => void core.refetch()}
          >
            <RefreshCw className={cn("size-3.5", core.isFetching && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        {core.isPending && (
          <div className="space-y-3" aria-busy="true" aria-label="正在检测 Mihomo 核心">
            <Skeleton className="h-9 w-full" />
            <Skeleton className="h-4 w-3/4" />
            <Skeleton className="h-4 w-2/3" />
            <Skeleton className="h-4 w-4/5" />
          </div>
        )}

        {core.isError && (
          <div className="flex items-start gap-2.5 rounded-lg border border-status-warning/30 bg-status-warning/5 p-3">
            <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
            <div className="space-y-1 text-xs">
              <div className="font-medium text-foreground">无法读取核心信息</div>
              <p className="leading-relaxed text-muted-foreground">
                {core.error instanceof Error
                  ? core.error.message
                  : "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。"}
              </p>
            </div>
          </div>
        )}

        {core.isSuccess && <MihomoCoreDetails info={core.data} />}
      </CardContent>
    </Card>
  );
}

const CORE_STATUS_META: Record<
  MihomoCoreStatus,
  { label: string; tone: "success" | "danger" | "warning" }
> = {
  ready: { label: "核心就绪", tone: "success" },
  missing: { label: "文件缺失", tone: "danger" },
  checksum_mismatch: { label: "校验失败", tone: "danger" },
  version_mismatch: { label: "版本不符", tone: "warning" },
  probe_failed: { label: "探测失败", tone: "warning" },
};

const CORE_TONE_CLASS: Record<"success" | "danger" | "warning", string> = {
  success: "border-status-success/40 bg-status-success/10 text-status-success",
  danger: "border-status-danger/40 bg-status-danger/10 text-status-danger",
  warning: "border-status-warning/40 bg-status-warning/10 text-status-warning",
};

function MihomoCoreDetails({ info }: { info: MihomoCoreInfo }) {
  const meta = CORE_STATUS_META[info.status];
  const StatusIcon = info.status === "ready" ? ShieldCheck : ShieldAlert;

  return (
    <>
      <div
        className={cn(
          "flex items-center justify-between rounded-lg border px-3 py-2",
          CORE_TONE_CLASS[meta.tone],
        )}
      >
        <span className="inline-flex items-center gap-2 text-xs font-medium">
          <StatusIcon className="size-4" aria-hidden />
          {meta.label}
        </span>
        <span className="font-mono text-xs">v{info.expectedVersion.replace(/^v/, "")}</span>
      </div>

      {info.message && (
        <p className="rounded-md border border-status-warning/25 bg-status-warning/5 px-2.5 py-2 text-xs leading-relaxed text-muted-foreground">
          {info.message}
        </p>
      )}

      <dl className="space-y-2 text-xs">
        <CoreRow
          label="实际版本"
          value={info.version ?? "—"}
          mono
          hint={info.tags ? `tags: ${info.tags}` : undefined}
        />
        <CoreRow
          label="文件大小"
          value={
            info.binarySizeBytes != null
              ? `${(info.binarySizeBytes / 1024 / 1024).toFixed(1)} MB`
              : "—"
          }
        />
        <CoreRow
          label="SHA-256"
          value={info.sha256 ? `${info.sha256.slice(0, 12)}…${info.sha256.slice(-6)}` : "—"}
          mono
          title={info.sha256 ?? undefined}
          trailing={
            info.sha256 ? (
              <span className={info.checksumOk ? "text-status-success" : "text-status-danger"}>
                {info.checksumOk ? "校验一致" : "校验不一致"}
              </span>
            ) : undefined
          }
        />
        <div className="space-y-0.5">
          <dt className="text-muted-foreground">文件路径</dt>
          <dd className="font-mono break-all text-foreground/80" title={info.path ?? undefined}>
            {info.path ?? "未找到"}
          </dd>
        </div>
      </dl>

      <p className="text-xs leading-relaxed text-muted-foreground">
        {info.available
          ? "核心文件已通过 SHA-256 与版本校验，可在“核心控制”卡片中启动或停止进程。"
          : "核心文件未就绪，请重新获取官方 Mihomo 二进制并放置到 src-tauri/binaries/ 目录。"}
      </p>
    </>
  );
}

function CoreRow({
  label,
  value,
  mono,
  title,
  hint,
  trailing,
}: {
  label: string;
  value: string;
  mono?: boolean;
  title?: string;
  hint?: string;
  trailing?: ReactNode;
}) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <dt className="shrink-0 text-muted-foreground">{label}</dt>
      <dd className="flex min-w-0 items-baseline gap-2 text-right">
        <span
          className={cn("truncate text-foreground/90", mono && "font-mono")}
          title={title ?? value}
        >
          {value}
        </span>
        {hint && <span className="shrink-0 text-[11px] text-muted-foreground">{hint}</span>}
        {trailing && <span className="shrink-0 text-[11px]">{trailing}</span>}
      </dd>
    </div>
  );
}

/** 模块路线：静态展示需求文档中的阶段划分，作为导航索引 */
function RoadmapCard() {
  return (
    <Card className="lg:col-span-3">
      <CardHeader>
        <CardTitle className="text-base">模块路线</CardTitle>
        <CardDescription>
          按开发阶段划分的功能模块。仪表盘、代理、配置、规则、链式代理、连接、核心日志与设置（系统代理 / DNS / TUN / 数据与维护）已接入真实能力；流量统计（P4-005）已接入；日志等后续模块在对应阶段补齐前仅提供页面占位。
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-2 sm:grid-cols-2 xl:grid-cols-4">
        {NAV_GROUPS.flatMap((group) => group.items).map((item) => {
          const Icon = item.icon;
          return (
            <Link
              key={item.path}
              to={item.path}
              className="group flex items-start gap-3 rounded-lg border border-border bg-background/40 p-3 transition-colors hover:border-primary/40 hover:bg-accent/50"
            >
              <div className="flex size-8 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground transition-colors group-hover:bg-primary/15 group-hover:text-primary">
                <Icon className="size-4" aria-hidden />
              </div>
              <div className="min-w-0 flex-1">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-sm font-medium">{item.title}</span>
                  <Badge
                    variant={item.phase === "P0" ? "secondary" : "outline"}
                    className="shrink-0 text-[10px]"
                  >
                    {item.phase}
                  </Badge>
                </div>
                <p className="mt-0.5 truncate text-xs text-muted-foreground">{item.description}</p>
              </div>
              <ArrowRight
                className="mt-1 size-3.5 shrink-0 text-muted-foreground/50 transition-colors group-hover:text-primary"
                aria-hidden
              />
            </Link>
          );
        })}
      </CardContent>
    </Card>
  );
}

function InfoField({
  label,
  value,
  mono,
  monitor,
}: {
  label: string;
  value: string;
  mono?: boolean;
  monitor?: boolean;
}) {
  return (
    <div className="min-w-0 space-y-1">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className={cn("flex items-center gap-1.5 text-sm font-medium", mono && "font-mono")}>
        {monitor && <Cpu className="size-3.5 text-muted-foreground" aria-hidden />}
        <span className="truncate">{value}</span>
      </dd>
    </div>
  );
}
