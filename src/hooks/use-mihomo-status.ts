import { useQuery } from "@tanstack/react-query";
import { getMihomoStatus } from "@/services/tauri";

/**
 * 轮询 Mihomo 进程状态（含最近一次退出记录）。
 * 后端同时会顺带检查子进程是否已退出，界面可在一个轮询周期内感知异常退出。
 */
export function useMihomoStatus() {
  return useQuery({
    queryKey: ["mihomo", "status"],
    queryFn: getMihomoStatus,
    retry: false,
    staleTime: 0,
    refetchInterval: 2000,
    refetchOnWindowFocus: false,
  });
}
