import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { clearCrashLog, getCrashLogReport } from "@/services/tauri";
import type { CrashLogReport } from "@/types/crash";

export const CRASH_LOG_DEFAULT_LIMIT = 50;

export const CRASH_LOG_KEY = ["crash", "report"] as const;

/** 读取崩溃与稳定性记录（不自动轮询；进入页面或手动刷新时查询） */
export function useCrashLogReport(limit = CRASH_LOG_DEFAULT_LIMIT) {
  return useQuery({
    queryKey: [...CRASH_LOG_KEY, limit],
    queryFn: () => getCrashLogReport(limit),
    retry: false,
    staleTime: 0,
    refetchOnWindowFocus: false,
  });
}

/** 清空崩溃日志（同时重置后端前端上报限流器；成功后以返回的最新报告写回缓存） */
export function useClearCrashLog(limit = CRASH_LOG_DEFAULT_LIMIT) {
  const queryClient = useQueryClient();
  return useMutation<CrashLogReport, Error, void>({
    mutationFn: () => clearCrashLog(),
    onSuccess: (report) => {
      queryClient.setQueryData([...CRASH_LOG_KEY, limit], report);
    },
  });
}
