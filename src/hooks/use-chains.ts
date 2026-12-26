import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  createChain,
  deleteChain,
  getChainsState,
  setChainEnabled,
  updateChain,
} from "@/services/tauri";
import type { ChainChangeResult, ChainInput, ChainState } from "@/types/chain";

const CHAINS_STATE_KEY = ["chains", "state"] as const;

/** 链式代理页状态（8 秒轮询，感知核心启停与外部配置变化） */
export function useChainsState() {
  return useQuery({
    queryKey: CHAINS_STATE_KEY,
    queryFn: getChainsState,
    retry: false,
    staleTime: 0,
    refetchInterval: 8000,
    refetchOnWindowFocus: false,
  });
}

/** 链路写操作公共封装：成功 / 失败都刷新状态；成功同时刷新规则页策略列表（链组进入策略建议） */
function useChainMutation<TData, TVars>(mutationFn: (vars: TVars) => Promise<TData>) {
  const queryClient = useQueryClient();
  return useMutation<TData, Error, TVars>({
    mutationFn,
    onSettled: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: CHAINS_STATE_KEY }),
        queryClient.invalidateQueries({ queryKey: ["rules", "state"] }),
      ]);
    },
  });
}

export function useCreateChain() {
  return useChainMutation<ChainChangeResult, ChainInput>((input) => createChain(input));
}

export function useUpdateChain() {
  return useChainMutation<ChainChangeResult, { id: string } & ChainInput>(({ id, ...input }) =>
    updateChain(id, input),
  );
}

export function useDeleteChain() {
  return useChainMutation<ChainChangeResult, string>((id) => deleteChain(id));
}

export function useSetChainEnabled() {
  return useChainMutation<ChainChangeResult, { id: string; enabled: boolean }>(({ id, enabled }) =>
    setChainEnabled(id, enabled),
  );
}

export type { ChainState };
