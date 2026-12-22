import { useQuery } from "@tanstack/react-query";
import { getAppInfo } from "@/services/tauri";

/** 读取 Rust 后端应用信息，用于顶部状态栏与仪表盘展示 */
export function useAppInfo() {
  return useQuery({
    queryKey: ["app", "info"],
    queryFn: getAppInfo,
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    refetchOnWindowFocus: false,
  });
}
