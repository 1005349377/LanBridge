import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  createProcessRule,
  deleteProcessRule,
  listLocalProcesses,
  reorderProcessRules,
  setProcessRuleEnabled,
  updateProcessRule,
} from "@/services/tauri";
import type {
  LocalProcessList,
  ProcessRuleInput,
} from "@/types/process";
import type { RuleChangeResult } from "@/types/rule";

export const LOCAL_PROCESSES_QUERY_KEY = ["process", "local"] as const;

/** 本机进程列表：仅在进程选择面板打开时查询，不轮询；打开 / 刷新时重新枚举 */
export function useLocalProcesses(enabled: boolean) {
  return useQuery<LocalProcessList>({
    queryKey: LOCAL_PROCESSES_QUERY_KEY,
    queryFn: listLocalProcesses,
    enabled,
    retry: false,
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: false,
  });
}

/** 进程规则写操作公共封装：无论成功失败都刷新规则状态（与规则页共用 ["rules","state"]） */
function useProcessMutation<TVars>(mutationFn: (vars: TVars) => Promise<RuleChangeResult>) {
  const queryClient = useQueryClient();
  return useMutation<RuleChangeResult, Error, TVars>({
    mutationFn,
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: ["rules"] });
    },
  });
}

export function useCreateProcessRule() {
  return useProcessMutation<ProcessRuleInput>((input) => createProcessRule(input));
}

export function useUpdateProcessRule() {
  return useProcessMutation<{ id: string } & ProcessRuleInput>(({ id, ...input }) =>
    updateProcessRule(id, input),
  );
}

export function useDeleteProcessRule() {
  return useProcessMutation<string>((id) => deleteProcessRule(id));
}

export function useSetProcessRuleEnabled() {
  return useProcessMutation<{ id: string; enabled: boolean }>(({ id, enabled }) =>
    setProcessRuleEnabled(id, enabled),
  );
}

export function useReorderProcessRules() {
  return useProcessMutation<string[]>((ids) => reorderProcessRules(ids));
}
