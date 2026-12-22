import { useQuery } from "@tanstack/react-query";
import { getMihomoRuntimeStatus } from "@/services/tauri";

/**
 * 轮询核心真实运行状态（进程状态 + Controller `/version`、`/configs`）。
 * 进程未运行时后端不会发起任何 HTTP 请求，只返回未运行状态；运行中时由 Rust 侧携带 Secret 访问回环 Controller。
 */
export function useMihomoRuntimeStatus() {
  return useQuery({
    queryKey: ["mihomo", "runtime-status"],
    queryFn: getMihomoRuntimeStatus,
    retry: false,
    staleTime: 0,
    refetchInterval: 2500,
    refetchOnWindowFocus: false,
  });
}
