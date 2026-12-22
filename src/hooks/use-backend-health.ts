import { useQuery } from "@tanstack/react-query";
import { getBackendHealth } from "@/services/tauri";

/** 后端健康检查（真实 IPC 调用），定时刷新以展示运行时长 */
export function useBackendHealth() {
  return useQuery({
    queryKey: ["app", "health"],
    queryFn: getBackendHealth,
    retry: false,
    staleTime: 0,
    refetchInterval: 5000,
    refetchOnWindowFocus: false,
  });
}
