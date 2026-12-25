import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  getBasicSettingsState,
  saveBasicSettings,
  setAutostartEnabled,
} from "@/services/tauri";
import type { BasicSettings, BasicSettingsState } from "@/types/basic";

export const BASIC_SETTINGS_KEY = ["basic", "settings"] as const;

/** 基础设置状态（约 10 秒轮询，感知外部对 Run 注册表值的修改） */
export function useBasicSettings() {
  return useQuery({
    queryKey: BASIC_SETTINGS_KEY,
    queryFn: getBasicSettingsState,
    retry: false,
    staleTime: 0,
    refetchInterval: 10000,
    refetchOnWindowFocus: false,
  });
}

function useBasicMutation<TVariables>(
  mutationFn: (variables: TVariables) => Promise<BasicSettingsState>,
) {
  const queryClient = useQueryClient();
  return useMutation<BasicSettingsState, Error, TVariables>({
    mutationFn,
    onSuccess: (data) => {
      queryClient.setQueryData(BASIC_SETTINGS_KEY, data);
    },
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: BASIC_SETTINGS_KEY });
    },
  });
}

/** 保存关闭行为（SQLite 持久化，即时生效于主窗口关闭事件） */
export function useSaveBasicSettings() {
  return useBasicMutation((settings: BasicSettings) => saveBasicSettings(settings));
}

/** 启用 / 修复 / 关闭当前用户 Run 注册表开机启动 */
export function useSetAutostartEnabled() {
  return useBasicMutation((enabled: boolean) => setAutostartEnabled(enabled));
}
