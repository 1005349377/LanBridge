import { useMutation, useQueryClient } from "@tanstack/react-query";
import { startMihomo, stopMihomo } from "@/services/tauri";
import type { MihomoStatus } from "@/types/mihomo";
import { SYSTEM_PROXY_STATUS_KEY } from "@/hooks/use-system-proxy";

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
        // 停止核心会在终止进程前按条件恢复系统代理，启动 / 停止后同步刷新系统代理状态
        queryClient.invalidateQueries({ queryKey: SYSTEM_PROXY_STATUS_KEY }),
        // 核心启停会改变出口（经核心 / 直连），同步刷新仪表盘当前出口 IP
        queryClient.invalidateQueries({ queryKey: ["exit-ip"] }),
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
