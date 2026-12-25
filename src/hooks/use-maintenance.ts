import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  createConfigBackup,
  deleteConfigBackup,
  exportConfigBackup,
  exportDiagnostics,
  getMaintenanceState,
} from "@/services/tauri";
import type {
  ConfigBackupCreateResult,
  ConfigBackupExport,
  DiagnosticsExport,
  MaintenanceState,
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
