import { useEffect } from "react";
import { useAppStore } from "@/stores/app-store";

/** 将主题偏好同步到 <html> 的 class 与 color-scheme */
export function useTheme() {
  const theme = useAppStore((state) => state.theme);

  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("dark", theme === "dark");
    root.style.colorScheme = theme;
  }, [theme]);

  return theme;
}
