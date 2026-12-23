import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  disableSystemProxy,
  enableSystemProxy,
  forgetSystemProxyManagement,
  getSystemProxyStatus,
} from "@/services/tauri";
import type { SystemProxyStatus } from "@/types/system";

export const SYSTEM_PROXY_STATUS_KEY = ["system", "proxy", "status"] as const;

/**
 * 轮询 Windows 系统代理与本应用接管状态（约 2.5 秒）。
 * 数据全部来自 Rust 后端注册表读取与状态文件解析，不缓存前端副本。
 */
export function useSystemProxyStatus() {
  return useQuery({
    queryKey: SYSTEM_PROXY_STATUS_KEY,
    queryFn: getSystemProxyStatus,
    retry: false,
    staleTime: 0,
    refetchInterval: 2500,
    refetchOnWindowFocus: false,
  });
}

function useSystemProxyMutation(mutationFn: () => Promise<SystemProxyStatus>) {
  const queryClient = useQueryClient();
  return useMutation<SystemProxyStatus, Error, void>({
    mutationFn,
    onSuccess: (data) => {
      queryClient.setQueryData(SYSTEM_PROXY_STATUS_KEY, data);
    },
    onSettled: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: SYSTEM_PROXY_STATUS_KEY }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "status"] }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "runtime-status"] }),
      ]);
    },
  });
}

/** 启用系统代理（要求核心运行且 Controller 就绪；首次接管记录原始设置快照） */
export function useEnableSystemProxy() {
  return useSystemProxyMutation(enableSystemProxy);
}

/** 关闭系统代理（仅在注册表仍等于本应用写入值时按原始快照恢复；冲突时不覆盖） */
export function useDisableSystemProxy() {
  return useSystemProxyMutation(disableSystemProxy);
}

/** 放弃系统代理接管（只清除状态文件，不修改当前注册表） */
export function useForgetSystemProxyManagement() {
  return useSystemProxyMutation(forgetSystemProxyManagement);
}
