import { createHashRouter, Navigate } from "react-router-dom";
import { AppShell } from "@/components/layout/AppShell";
import { ChainsPage } from "@/features/chains/ChainsPage";
import { ConnectionsPage } from "@/features/connections/ConnectionsPage";
import { DashboardPage } from "@/features/dashboard/DashboardPage";
import { LogsPage } from "@/features/logs/LogsPage";
import { ProfilesPage } from "@/features/profiles/ProfilesPage";
import { ProxiesPage } from "@/features/proxies/ProxiesPage";
import { RulesPage } from "@/features/rules/RulesPage";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { NotFoundPage } from "@/app/NotFoundPage";
import { RouteErrorBoundary } from "@/components/RouteErrorBoundary";

/**
 * 使用 Hash 路由：Tauri 生产环境通过自定义协议加载前端资源，
 * Hash 路由无需服务端回退配置即可支持任意页面刷新与直达。
 * errorElement 使用自定义路由错误边界（P5-004），替代 React Router 默认英文错误页。
 */
export const router = createHashRouter([
  {
    path: "/",
    element: <AppShell />,
    errorElement: <RouteErrorBoundary />,
    children: [
      { index: true, element: <Navigate to="/dashboard" replace /> },
      { path: "dashboard", element: <DashboardPage /> },
      { path: "proxies", element: <ProxiesPage /> },
      { path: "profiles", element: <ProfilesPage /> },
      { path: "rules", element: <RulesPage /> },
      { path: "chains", element: <ChainsPage /> },
      { path: "connections", element: <ConnectionsPage /> },
      { path: "logs", element: <LogsPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "*", element: <NotFoundPage /> },
    ],
  },
]);
