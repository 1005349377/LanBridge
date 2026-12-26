import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  createConfigBackup,
  deleteConfigBackup,
  exportConfigBackup,
  exportDiagnostics,
  getMaintenanceState,
  resetAppData,
  restoreConfigFromBackup,
} from "@/services/tauri";
import type {
  AppResetResult,
  ConfigBackupCreateResult,
  ConfigBackupExport,
  ConfigRestoreOutcome,
  DiagnosticsExport,
  MaintenanceState,
  ResetScope,
  RestoreConfigRequest,
} from "@/types/maintenance";

export const MAINTENANCE_STATE_KEY = ["maintenance", "state"] as const;

/** 数据与维护状态（不轮询；仅随本页操作或手动刷新变化） */
export function useMaintenanceState() {
  return useQuery({
    queryKey: MAINTENANCE_STATE_KEY,
    queryFn: getMaintenanceState,
    retry: false,
    staleTime: 0,
    refetchOnWindowFocus: false,
  });
}

/** 创建配置备份版本（成功后以返回的最新状态更新列表） */
export function useCreateConfigBackup() {
  const queryClient = useQueryClient();
  return useMutation<ConfigBackupCreateResult, Error, void>({
    mutationFn: () => createConfigBackup(),
    onSuccess: (result) => {
      queryClient.setQueryData(MAINTENANCE_STATE_KEY, result.state);
    },
  });
}

/** 删除配置备份版本（成功后以返回的最新状态更新列表） */
export function useDeleteConfigBackup() {
  const queryClient = useQueryClient();
  return useMutation<MaintenanceState, Error, string>({
    mutationFn: (fileName) => deleteConfigBackup(fileName),
    onSuccess: (state) => {
      queryClient.setQueryData(MAINTENANCE_STATE_KEY, state);
    },
  });
}

/** 导出指定本地版本内容（只读；结果由组件保存用于结果面板与下载） */
export function useExportConfigBackup() {
  return useMutation<ConfigBackupExport, Error, string>({
    mutationFn: (fileName) => exportConfigBackup(fileName),
  });
}

/** 生成诊断信息文本（只读、不落盘；结果由组件保存用于预览 / 下载 / 复制） */
export function useExportDiagnostics() {
  return useMutation<DiagnosticsExport, Error, void>({
    mutationFn: () => exportDiagnostics(),
  });
}

/** 恢复 / 重置成功后：写回最新维护状态，并刷新所有受影响的查询 */
async function syncAfterConfigMutation(
  queryClient: ReturnType<typeof useQueryClient>,
  state: MaintenanceState,
) {
  queryClient.setQueryData(MAINTENANCE_STATE_KEY, state);
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: ["profiles"] }),
    queryClient.invalidateQueries({ queryKey: ["rules"] }),
    queryClient.invalidateQueries({ queryKey: ["dns"] }),
    queryClient.invalidateQueries({ queryKey: ["basic"] }),
    queryClient.invalidateQueries({ queryKey: ["tun"] }),
    queryClient.invalidateQueries({ queryKey: ["system"] }),
    queryClient.invalidateQueries({ queryKey: ["proxies"] }),
    queryClient.invalidateQueries({ queryKey: ["mihomo", "status"] }),
    queryClient.invalidateQueries({ queryKey: ["mihomo", "runtime-status"] }),
    queryClient.invalidateQueries({ queryKey: ["mihomo", "logs"] }),
  ]);
}

/** 从本地版本或备份文件恢复配置（成功后写回状态并刷新受影响查询） */
export function useRestoreConfigFromBackup() {
  const queryClient = useQueryClient();
  return useMutation<ConfigRestoreOutcome, Error, RestoreConfigRequest>({
    mutationFn: (request) => restoreConfigFromBackup(request),
    onSuccess: async (result) => {
      await syncAfterConfigMutation(queryClient, result.state);
    },
  });
}

/** 分级重置应用数据（成功后写回状态并刷新受影响查询） */
export function useResetAppData() {
  const queryClient = useQueryClient();
  return useMutation<AppResetResult, Error, ResetScope>({
    mutationFn: (scope) => resetAppData(scope),
    onSuccess: async (result) => {
      await syncAfterConfigMutation(queryClient, result.state);
    },
  });
}
