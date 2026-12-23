import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  getMihomoProxies,
  selectProxy,
  testProxiesDelay,
  testProxyDelay,
} from "@/services/tauri";
import type {
  MihomoProxiesView,
  ProxyDelayBatchResult,
  ProxyDelayResult,
} from "@/types/proxy";

export const PROXIES_VIEW_KEY = ["proxies", "view"] as const;

/**
 * 读取运行中核心的真实代理组与节点（3 秒轮询）。
 * 核心未运行时后端不会发起任何 HTTP 请求，只返回未运行状态与原因。
 */
export function useMihomoProxies() {
  return useQuery({
    queryKey: PROXIES_VIEW_KEY,
    queryFn: getMihomoProxies,
    retry: false,
    staleTime: 0,
    refetchInterval: 3000,
    refetchOnWindowFocus: false,
  });
}

/** 单节点测速：结果由调用方按节点名汇总；完成后刷新视图同步核心侧历史与可用状态 */
export function useTestProxyDelay() {
  const queryClient = useQueryClient();
  return useMutation<ProxyDelayResult, Error, { name: string; url?: string }>({
    mutationFn: ({ name, url }) => testProxyDelay(name, url),
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: PROXIES_VIEW_KEY });
    },
  });
}

/** 批量测速：Rust 侧限制并发与单次数量，单项失败不影响其余 */
export function useTestProxiesDelay() {
  const queryClient = useQueryClient();
  return useMutation<ProxyDelayBatchResult, Error, { names: string[]; url?: string }>({
    mutationFn: ({ names, url }) => testProxiesDelay(names, url),
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: PROXIES_VIEW_KEY });
    },
  });
}

/** 切换 Selector 组当前节点：成功即写入最新视图，并在结束后刷新代理视图与核心运行状态 */
export function useSelectProxy() {
  const queryClient = useQueryClient();
  return useMutation<MihomoProxiesView, Error, { group: string; name: string }>({
    mutationFn: ({ group, name }) => selectProxy(group, name),
    onSuccess: (data) => {
      queryClient.setQueryData(PROXIES_VIEW_KEY, data);
    },
    onSettled: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: PROXIES_VIEW_KEY }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "runtime-status"] }),
        queryClient.invalidateQueries({ queryKey: ["mihomo", "status"] }),
      ]);
    },
  });
}
