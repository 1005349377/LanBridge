import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  checkUpdates,
  downloadAppUpdate,
  downloadCoreUpdate,
  getUpdateState,
  installAppUpdate,
  saveUpdateSettings,
} from "@/services/tauri";
import {
  UPDATE_STATE_EVENT,
  type UpdateSettings,
  type UpdateState,
} from "@/types/update";

export const UPDATE_STATE_KEY = ["update", "state"] as const;

/**
 * 更新状态：首次通过 IPC 读取，随后由后端 `update://state` 事件实时推送
 * （检查 / 下载进度 / 校验 / 安装阶段变化均会广播）。
 */
export function useUpdateState() {
  const queryClient = useQueryClient();

  const query = useQuery({
    queryKey: UPDATE_STATE_KEY,
    queryFn: getUpdateState,
    retry: false,
    staleTime: 0,
    refetchOnWindowFocus: false,
  });

  useEffect(() => {
    let unlisten: UnlistenFn | undefined;
    let disposed = false;
    void listen<UpdateState>(UPDATE_STATE_EVENT, (event) => {
      queryClient.setQueryData(UPDATE_STATE_KEY, event.payload);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // 非 Tauri 环境（浏览器预览）或监听不可用时忽略，仅依赖 IPC 查询
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [queryClient]);

  return query;
}

function useUpdateMutation<TVariables>(
  mutationFn: (variables: TVariables) => Promise<UpdateState>,
) {
  const queryClient = useQueryClient();
  return useMutation<UpdateState, Error, TVariables>({
    mutationFn,
    onSuccess: (state) => {
      queryClient.setQueryData(UPDATE_STATE_KEY, state);
    },
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: UPDATE_STATE_KEY });
    },
  });
}

/** 保存更新设置（端点与启动自动检查） */
export function useSaveUpdateSettings() {
  return useUpdateMutation((settings: UpdateSettings) => saveUpdateSettings(settings));
}

/** 检查应用与核心更新（签名清单校验） */
export function useCheckUpdates() {
  return useUpdateMutation<void>(() => checkUpdates());
}

/** 下载并校验应用更新包 */
export function useDownloadAppUpdate() {
  return useUpdateMutation<void>(() => downloadAppUpdate());
}

/** 安装已校验的应用更新（启动安装程序并退出重启） */
export function useInstallAppUpdate() {
  return useUpdateMutation<void>(() => installAppUpdate());
}

/** 下载核心更新（镜像回退 + 校验 + 替换 / 回滚） */
export function useDownloadCoreUpdate() {
  return useUpdateMutation<void>(() => downloadCoreUpdate());
}
