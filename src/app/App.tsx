import { RouterProvider } from "react-router-dom";
import { AppProviders } from "@/app/providers";
import { router } from "@/app/router";
import { useTheme } from "@/hooks/use-theme";

export function App() {
  // 挂载时同步主题 class 到 <html>，并随 store 变化自动更新
  useTheme();

  return (
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>
  );
}
