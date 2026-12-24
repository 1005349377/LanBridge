import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { disableTun, enableTun, getTunState } from "@/services/tauri";
import type { TunState } from "@/types/tun";

export const TUN_STATE_KEY = ["tun", "state"] as const;

/** TUN 模式状态（约 3 秒轮询，感知核心启停、适配器 / 路由与恢复状态） */
export function useTunState() {
  return useQuery({
    queryKey: TUN_STATE_KEY,
    queryFn: getTunState,
    retry: false,
    staleTime: 0,
    refetchInterval: 3000,
    refetchOnWindowFocus: false,
  });
}

function useTunMutation(mutationFn: () => Promise<TunState>) {
  const queryClient = useQueryClient();
  return useMutation<TunState, Error, void>({
    mutationFn,
    onSuccess: (data) => {
      queryClient.setQueryData(TUN_STATE_KEY, data);
    },
    onSettled: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: TUN_STATE_KEY }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "status"] }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "runtime-status"] }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "logs"] }),
        queryClient.invalidateQueries({ queryKey: ["system", "proxy", "status"] }),
      ]);
    },
  });
}

/** 启用 TUN 模式（会请求管理员授权并重启提权核心） */
export function useEnableTun() {
  return useTunMutation(enableTun);
}

/** 关闭 TUN 模式（停止提权核心并按原状态恢复普通核心） */
export function useDisableTun() {
  return useTunMutation(disableTun);
}
