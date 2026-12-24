import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  createRoutingRule,
  deleteRoutingRule,
  exportRoutingRules,
  getRulesState,
  importRoutingRules,
  reorderRoutingRules,
  setRoutingRuleEnabled,
  updateRoutingRule,
  validateRulesConfig,
} from "@/services/tauri";
import type {
  RuleChangeResult,
  RuleExportResult,
  RuleImportResult,
  RuleInput,
  RulesState,
  RuleValidationResult,
} from "@/types/rule";

const RULES_STATE_KEY = ["rules", "state"] as const;

/** 规则页状态（8 秒轮询，感知核心启停与外部配置变化） */
export function useRulesState() {
  return useQuery({
    queryKey: RULES_STATE_KEY,
    queryFn: getRulesState,
    retry: false,
    staleTime: 0,
    refetchInterval: 8000,
    refetchOnWindowFocus: false,
  });
}

/** 规则写操作公共封装：无论成功失败都刷新状态（校验失败时界面仍需展示最新真实状态） */
function useRuleMutation<TData, TVars>(mutationFn: (vars: TVars) => Promise<TData>) {
  const queryClient = useQueryClient();
  return useMutation<TData, Error, TVars>({
    mutationFn,
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: RULES_STATE_KEY });
    },
  });
}

export function useCreateRoutingRule() {
  return useRuleMutation<RuleChangeResult, RuleInput>((input) => createRoutingRule(input));
}

export function useUpdateRoutingRule() {
  return useRuleMutation<RuleChangeResult, { id: string } & RuleInput>(({ id, ...input }) =>
    updateRoutingRule(id, input),
  );
}

export function useDeleteRoutingRule() {
  return useRuleMutation<RuleChangeResult, string>((id) => deleteRoutingRule(id));
}

export function useSetRoutingRuleEnabled() {
  return useRuleMutation<RuleChangeResult, { id: string; enabled: boolean }>(({ id, enabled }) =>
    setRoutingRuleEnabled(id, enabled),
  );
}

export function useReorderRoutingRules() {
  return useRuleMutation<RuleChangeResult, string[]>((ids) => reorderRoutingRules(ids));
}

export function useImportRoutingRules() {
  return useRuleMutation<RuleImportResult, string>((content) => importRoutingRules(content));
}

/** 导出为只读操作，不触发状态刷新 */
export function useExportRoutingRules() {
  return useMutation<RuleExportResult, Error, void>({
    mutationFn: exportRoutingRules,
  });
}

/** 真实 mihomo -t 配置校验（只读，不修改任何文件） */
export function useValidateRulesConfig() {
  return useMutation<RuleValidationResult, Error, void>({
    mutationFn: validateRulesConfig,
  });
}

export type { RulesState };
