import type { LucideIcon } from "lucide-react";
import {
  Cable,
  GitBranch,
  Layers,
  LayoutDashboard,
  ListFilter,
  ScrollText,
  Settings,
  Waypoints,
} from "lucide-react";

export type ModulePhase = "P0" | "P1" | "P2" | "P3" | "P4";

export interface NavItem {
  path: string;
  title: string;
  description: string;
  icon: LucideIcon;
  /** 该模块接入真实能力的计划阶段（见 PROJECT_SPEC.md 第 9 节） */
  phase: ModulePhase;
}

export interface NavGroup {
  label: string;
  items: NavItem[];
}

export const NAV_GROUPS: NavGroup[] = [
  {
    label: "代理工作台",
    items: [
      {
        path: "/dashboard",
        title: "仪表盘",
        description: "核心状态、流量与快捷操作总览",
        icon: LayoutDashboard,
        phase: "P1",
      },
      {
        path: "/proxies",
        title: "代理",
        description: "代理组、节点真实延迟测试与 Selector 切换",
        icon: Waypoints,
        phase: "P2",
      },
      {
        path: "/profiles",
        title: "配置",
        description: "订阅导入、三层合并、自动更新与配置备份",
        icon: Layers,
        phase: "P2",
      },
      {
        path: "/rules",
        title: "规则",
        description: "分流规则、进程分流（本机进程选择）与真实校验",
        icon: ListFilter,
        phase: "P3",
      },
      {
        path: "/chains",
        title: "链式代理",
        description: "多跳链路编排与诊断",
        icon: GitBranch,
        phase: "P4",
      },
      {
        path: "/connections",
        title: "连接",
        description: "实时连接监控（核心 Connections API、搜索筛选与关闭连接）",
        icon: Cable,
        phase: "P4",
      },
      {
        path: "/logs",
        title: "日志",
        description: "核心日志与崩溃 / 稳定性记录（应用操作日志后续接入）",
        icon: ScrollText,
        phase: "P1",
      },
    ],
  },
  {
    label: "系统",
    items: [
      {
        path: "/settings",
        title: "设置",
        description: "开机启动与关闭行为、系统代理管理、DNS 与 Fake-IP 覆写、TUN 模式及后续设置项",
        icon: Settings,
        phase: "P2",
      },
    ],
  },
];

export const NAV_ITEMS: NavItem[] = NAV_GROUPS.flatMap((group) => group.items);

export function findNavItem(pathname: string): NavItem | undefined {
  return NAV_ITEMS.find(
    (item) => pathname === item.path || pathname.startsWith(`${item.path}/`),
  );
}
