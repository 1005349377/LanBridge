import { useQuery } from "@tanstack/react-query";
import { getMihomoLogs } from "@/services/tauri";

interface UseMihomoLogsOptions {
  /** 读取最近多少条日志（后端上限 500） */
  limit?: number;
  /** 自动刷新间隔（毫秒）；传 false 关闭自动刷新 */
  refetchInterval?: number | false;
}

/** 轮询本次会话的核心日志（Rust 侧已脱敏），附带日志文件路径与大小 */
export function useMihomoLogs(options: UseMihomoLogsOptions = {}) {
  const { limit = 100, refetchInterval = 2000 } = options;
  return useQuery({
    queryKey: ["mihomo", "logs", limit],
    queryFn: () => getMihomoLogs(limit),
    retry: false,
    staleTime: 0,
    refetchInterval,
    refetchOnWindowFocus: false,
  });
}
