import { useQuery } from "@tanstack/react-query";
import { getTrafficState } from "@/services/tauri";

export const TRAFFIC_STATE_KEY = ["traffic", "state"] as const;

/**
 * 流量统计：顶栏与仪表盘共用同一查询，每 1 秒刷新一次。
 * 实时速率来自运行中核心 `/traffic` 每秒推送（由 Rust 后台采样写入共享状态）；
 * 核心未运行时后端返回可读状态与今日 / 历史累计，不伪造速率。
 */
export function useTrafficState() {
  return useQuery({
    queryKey: TRAFFIC_STATE_KEY,
    queryFn: getTrafficState,
    retry: false,
    staleTime: 0,
    refetchInterval: 1000,
    refetchOnWindowFocus: false,
  });
}
