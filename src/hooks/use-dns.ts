import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  clearDnsOverride,
  getDnsState,
  saveDnsSettings,
} from "@/services/tauri";
import type { DnsSaveResult, DnsSettings } from "@/types/dns";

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

export const DNS_STATE_QUERY_KEY = DNS_STATE_KEY;
