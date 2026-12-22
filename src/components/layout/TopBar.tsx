import type { ReactNode } from "react";
import { useLocation } from "react-router-dom";
import {
  CircleAlert,
  CircleCheck,
  LoaderCircle,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Sun,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { findNavItem } from "@/components/layout/nav-items";
import { useAppInfo } from "@/hooks/use-app-info";import { useTheme } from "@/hooks/use-theme";
import { useAppStore } from "@/stores/app-store";
import { cn } from "@/utils/cn";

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
        <BackendStatus />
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
