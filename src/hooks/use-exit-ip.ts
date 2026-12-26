import { useQuery } from "@tanstack/react-query";
import { detectExitIp } from "@/services/tauri";

export const EXIT_IP_KEY = ["exit-ip"] as const;

/**
 * 仪表盘「当前出口 IP」：真实请求检测。
 * 每分钟自动刷新一次（窗口失焦不刷新），也可通过页面按钮手动重新检测。
 */
export function useExitIp() {
  return useQuery({
    queryKey: EXIT_IP_KEY,
    queryFn: detectExitIp,
    retry: false,
    staleTime: 30_000,
    refetchInterval: 60_000,
    refetchOnWindowFocus: false,
  });
}
