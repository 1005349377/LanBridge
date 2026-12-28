import type { ReactNode } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  CircleAlert,
  CircleCheck,
  Download,
  LoaderCircle,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Sun,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { findNavItem } from "@/components/layout/nav-items";
import { useAppInfo } from "@/hooks/use-app-info";
import { useTheme } from "@/hooks/use-theme";
import { useUpdateState } from "@/hooks/use-update";
import { useTrafficState } from "@/hooks/use-traffic";
import { useAppStore } from "@/stores/app-store";
import { cn } from "@/utils/cn";
import { formatByteRate, formatTrafficBytes } from "@/utils/format";

/** 顶部状态栏：当前页面标题、后端连接状态、主题切换与侧边栏折叠 */
export function TopBar() {
  const location = useLocation();
  const theme = useTheme();
  const sidebarCollapsed = useAppStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useAppStore((state) => state.toggleSidebar);
  const toggleTheme = useAppStore((state) => state.toggleTheme);

  const current = findNavItem(location.pathname);
  const PageIcon = current?.icon;

  return (
    <header
      data-tauri-drag-region
      className="flex h-14 shrink-0 items-center justify-between gap-3 border-b border-border bg-background/80 px-3 backdrop-blur"
    >
      <div className="flex min-w-0 items-center gap-2">
        <Button
          variant="ghost"
          size="icon"
          className="size-8 text-muted-foreground hover:text-foreground"
          onClick={toggleSidebar}
          aria-label={sidebarCollapsed ? "展开侧边栏" : "折叠侧边栏"}
          title={sidebarCollapsed ? "展开侧边栏" : "折叠侧边栏"}
        >
          {sidebarCollapsed ? (
            <PanelLeftOpen className="size-4" />
          ) : (
            <PanelLeftClose className="size-4" />
          )}
        </Button>
        <Separator orientation="vertical" className="h-4!" />
        <div className="flex min-w-0 items-center gap-2 pl-1">
          {PageIcon && <PageIcon className="size-4 shrink-0 text-primary" aria-hidden />}
          <span className="truncate text-sm font-medium">{current?.title ?? "LanBridge"}</span>
          {current && current.phase !== "P0" && (
            <span
              className="hidden shrink-0 rounded border border-border px-1.5 py-px text-[10px] text-muted-foreground sm:inline"
              title={`计划接入阶段：${current.phase}`}
            >
              {current.phase}
            </span>
          )}
        </div>
      </div>

      <div className="flex items-center gap-1.5">
        <TrafficIndicator />
        <BackendStatus />
        <UpdateEntry />
        <Button
          variant="ghost"
          size="icon"
          className="size-8 text-muted-foreground hover:text-foreground"
          onClick={toggleTheme}
          aria-label={theme === "dark" ? "切换到浅色主题" : "切换到深色主题"}
          title={theme === "dark" ? "切换到浅色主题" : "切换到深色主题"}
        >
          {theme === "dark" ? <Sun className="size-4" /> : <Moon className="size-4" />}
        </Button>
      </div>
    </header>
  );
}

/** 顶栏更新入口：轮询 / 订阅更新状态，发现可用更新时显示角标，点击进入设置页更新区块 */
function UpdateEntry() {
  const navigate = useNavigate();
  const { data } = useUpdateState();
  const app = data?.app;
  const core = data?.core;
  const hasUpdate = app
    ? app.phase === "available" || app.phase === "ready" || core?.phase === "available"
    : false;
  const busy = app
    ? ["checking", "downloading", "verifying", "installing"].includes(app.phase) ||
      (core != null && ["downloading", "verifying", "installing"].includes(core.phase))
    : false;
  const title = hasUpdate
    ? "发现可用更新，前往设置查看"
    : "检查更新（设置 · 应用与核心更新）";
  return (
    <Button
      variant="ghost"
      size="icon"
      className="relative size-8 text-muted-foreground hover:text-foreground"
      onClick={() => navigate("/settings")}
      aria-label="关于与更新"
      title={title}
      data-testid="topbar-update-entry"
    >
      {busy ? (
        <LoaderCircle className="size-4 animate-spin" aria-hidden />
      ) : (
        <Download className="size-4" aria-hidden />
      )}
      {hasUpdate && (
        <span
          data-testid="topbar-update-dot"
          className="absolute top-1 right-1 size-2 rounded-full bg-status-warning"
          aria-hidden
        />
      )}
    </Button>
  );
}

/** 顶栏实时流量：速率来自核心 `/traffic`（经 Rust 后台采样），悬停显示本次核心与今日累计 */
function TrafficIndicator() {
  const traffic = useTrafficState();
  const data = traffic.data;
  if (!data) return null;

  const active = data.running && data.ready;
  const title = active
    ? `实时速率：上行 ${formatByteRate(data.uploadRateBytesPerSec)} / 下行 ${formatByteRate(data.downloadRateBytesPerSec)}｜本次核心累计：↑ ${formatTrafficBytes(data.sessionUploadBytes)} ↓ ${formatTrafficBytes(data.sessionDownloadBytes)}｜今日累计：↑ ${formatTrafficBytes(data.todayUploadBytes)} ↓ ${formatTrafficBytes(data.todayDownloadBytes)}`
    : `${data.message ?? (data.running ? "正在等待核心推送流量数据" : "Mihomo 核心未运行")}｜今日累计：↑ ${formatTrafficBytes(data.todayUploadBytes)} ↓ ${formatTrafficBytes(data.todayDownloadBytes)}`;

  return (
    <div
      data-testid="topbar-traffic"
      title={title}
      className={cn(
        "hidden h-7 items-center gap-2 rounded-full border border-border bg-card px-2.5 text-xs font-medium sm:inline-flex",
        !active && "text-muted-foreground",
      )}
    >
      {active ? (
        <>
          <span className="inline-flex items-center gap-0.5">
            <ArrowUp className="size-3.5 text-status-info" aria-hidden />
            <span className="sr-only">上行速率</span>
            <span data-testid="topbar-upload-rate" className="font-mono text-foreground/90">
              {formatByteRate(data.uploadRateBytesPerSec)}
            </span>
          </span>
          <span className="inline-flex items-center gap-0.5">
            <ArrowDown className="size-3.5 text-status-success" aria-hidden />
            <span className="sr-only">下行速率</span>
            <span data-testid="topbar-download-rate" className="font-mono text-foreground/90">
              {formatByteRate(data.downloadRateBytesPerSec)}
            </span>
          </span>
        </>
      ) : (
        <span data-testid="topbar-traffic-idle" className="inline-flex items-center gap-1">
          <Activity className="size-3.5" aria-hidden />
          {data.running ? "流量采样中" : "流量未采样"}
        </span>
      )}
    </div>
  );
}

/** 后端连接状态：数据来自真实 IPC 调用，不做任何模拟 */
function BackendStatus() {
  const { data, isPending, isError, error } = useAppInfo();

  if (isPending) {
    return (
      <StatusChip className="text-muted-foreground">
        <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
        正在连接后端
      </StatusChip>
    );
  }

  if (isError) {
    return (
      <StatusChip
        className="text-status-warning"
        title={error instanceof Error ? error.message : "无法连接桌面后端"}
      >
        <CircleAlert className="size-3.5" aria-hidden />
        后端未连接
      </StatusChip>
    );
  }

  return (
    <StatusChip className="text-status-success" title={`服务 ${data.name} · 阶段 ${data.phase}`}>
      <CircleCheck className="size-3.5" aria-hidden />
      后端已连接 v{data.version}
    </StatusChip>
  );
}

function StatusChip({
  className,
  title,
  children,
}: {
  className?: string;
  title?: string;
  children: ReactNode;
}) {
  return (
    <div
      title={title}
      className={cn(
        "inline-flex h-7 items-center gap-1.5 rounded-full border border-border bg-card px-2.5 text-xs font-medium",
        className,
      )}
    >
      {children}
    </div>
  );
}
