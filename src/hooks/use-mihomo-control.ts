import { useMutation, useQueryClient } from "@tanstack/react-query";
import { startMihomo, stopMihomo } from "@/services/tauri";
import type { MihomoStatus } from "@/types/mihomo";

/**
 * 仅刷新与核心运行态相关的查询，避免触发核心二进制校验（SHA-256）等昂贵查询重跑。
 * 失败时同样刷新，便于界面立即展示最新的状态与退出记录。
 */
function useMihomoControlMutation(mutationFn: () => Promise<MihomoStatus>) {
  const queryClient = useQueryClient();
  return useMutation<MihomoStatus, unknown, void>({
    mutationFn,
    onSettled: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ["mihomo", "status"] }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "runtime-status"] }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "logs"] }),
      ]);
    },
  });
}

/** 启动 Mihomo 核心进程 */
export function useStartMihomo() {
  return useMihomoControlMutation(startMihomo);
}

/** 停止 Mihomo 核心进程 */
export function useStopMihomo() {
  return useMihomoControlMutation(stopMihomo);
}
