import { NavLink } from "react-router-dom";
import { Waypoints } from "lucide-react";
import { NAV_GROUPS } from "@/components/layout/nav-items";
import { useAppStore } from "@/stores/app-store";
import { cn } from "@/utils/cn";

export function Sidebar() {
  const collapsed = useAppStore((state) => state.sidebarCollapsed);

  return (
    <aside
      className={cn(
        "flex h-full shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground transition-[width] duration-200 ease-out",
        collapsed ? "w-16" : "w-60",
      )}
    >
      {/* 品牌区 */}
      <div
        className={cn(
          "flex h-14 shrink-0 items-center gap-2.5 border-b border-sidebar-border",
          collapsed ? "justify-center px-0" : "px-4",
        )}
      >
        <div className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/15 text-primary ring-1 ring-primary/25">
          <Waypoints className="size-[18px]" aria-hidden />
        </div>
        {!collapsed && (
          <div className="min-w-0 leading-tight">
            <div className="truncate text-sm font-semibold tracking-tight">LanBridge</div>
            <div className="truncate text-[11px] text-muted-foreground">岚桥 · 专业网络代理</div>
          </div>
        )}
      </div>

      {/* 导航区 */}
      <nav className="scrollbar-thin flex-1 overflow-y-auto px-2 py-3" aria-label="主导航">
        {NAV_GROUPS.map((group) => (
          <div key={group.label} className="mb-4 last:mb-0">
            {!collapsed && (
              <div className="px-2 pb-1.5 text-[11px] font-medium tracking-wider text-muted-foreground/80 uppercase">
                {group.label}
              </div>
            )}
            <ul className="space-y-0.5">
              {group.items.map((item) => {
                const Icon = item.icon;
                return (
                  <li key={item.path}>
                    <NavLink
                      to={item.path}
                      title={collapsed ? item.title : undefined}
                      className={({ isActive }) =>
                        cn(
                          "group relative flex h-9 items-center gap-2.5 rounded-md px-2.5 text-[13px] transition-colors",
                          collapsed && "justify-center px-0",
                          isActive
                            ? "bg-sidebar-accent font-medium text-sidebar-accent-foreground"
                            : "text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-foreground",
                        )
                      }
                    >
                      {({ isActive }) => (
                        <>
                          {isActive && (
                            <span
                              aria-hidden
                              className="absolute top-1/2 left-0 h-4 w-[3px] -translate-y-1/2 rounded-full bg-primary"
                            />
                          )}
                          <Icon
                            className={cn(
                              "size-4 shrink-0",
                              isActive ? "text-primary" : "text-muted-foreground group-hover:text-sidebar-foreground",
                            )}
                            aria-hidden
                          />
                          {!collapsed && <span className="truncate">{item.title}</span>}
                        </>
                      )}
                    </NavLink>
                  </li>
                );
              })}
            </ul>
          </div>
        ))}
      </nav>

      {/* 底部阶段标识 */}
      <div
        className={cn(
          "flex h-11 shrink-0 items-center border-t border-sidebar-border text-[11px] text-muted-foreground",
          collapsed ? "justify-center px-0" : "justify-between px-4",
        )}
      >
        {collapsed ? (
          <span title="P1 Mihomo 核心集成">P1</span>
        ) : (
          <>
            <span className="inline-flex items-center gap-1.5">
              <span className="size-1.5 rounded-full bg-status-success" aria-hidden />
              阶段 P1 · 核心集成
            </span>
            <span className="font-mono">v0.1.0</span>
          </>
        )}
      </div>
    </aside>
  );
}
