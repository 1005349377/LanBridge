import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  clearDnsOverride,
  diagnoseDns,
  getDnsState,
  saveDnsSettings,
} from "@/services/tauri";
import type {
  DnsDiagRecordType,
  DnsDiagnosisReport,
  DnsSaveResult,
  DnsSettings,
} from "@/types/dns";

const DNS_STATE_KEY = ["dns", "state"] as const;

/** DNS 设置页状态（8 秒轮询，感知核心启停与外部配置变化） */
export function useDnsState() {
  return useQuery({
    queryKey: DNS_STATE_KEY,
    queryFn: getDnsState,
    retry: false,
    staleTime: 0,
    refetchInterval: 8000,
    refetchOnWindowFocus: false,
  });
}

/** 保存 / 关闭 DNS 覆写：无论成功失败都刷新真实状态（校验失败时界面仍需展示最新状态） */
function useDnsMutation<TVars>(mutationFn: (vars: TVars) => Promise<DnsSaveResult>) {
  const queryClient = useQueryClient();
  return useMutation<DnsSaveResult, Error, TVars>({
    mutationFn,
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: DNS_STATE_KEY });
    },
  });
}

export function useSaveDnsSettings() {
  return useDnsMutation<DnsSettings>((settings) => saveDnsSettings(settings));
}

export function useClearDnsOverride() {
  return useDnsMutation<void>(() => clearDnsOverride());
}

export interface DiagnoseDnsVariables {
  domain: string;
  recordType: DnsDiagRecordType;
}

/** 执行一次真实 DNS 诊断（经核心 / 独立临时诊断核心；不缓存、不重试） */
export function useDiagnoseDns() {
  return useMutation<DnsDiagnosisReport, Error, DiagnoseDnsVariables>({
    mutationFn: ({ domain, recordType }) => diagnoseDns(domain, recordType),
    retry: false,
  });
}

export const DNS_STATE_QUERY_KEY = DNS_STATE_KEY;
