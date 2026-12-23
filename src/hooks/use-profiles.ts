import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  deleteProfile,
  disableProfile,
  enableProfile,
  importLocalProfile,
  importRemoteProfile,
  listConfigBackups,
  listProfiles,
  refreshProfile,
  renameProfile,
  restoreConfigBackup,
} from "@/services/tauri";
import type {
  ConfigRestoreResult,
  DeletedProfile,
  ProfileMutationResult,
  ProfileSummary,
} from "@/types/profile";

const PROFILES_KEY = ["profiles", "list"] as const;
const BACKUPS_KEY = ["profiles", "backups"] as const;

async function invalidateProfileQueries(
  queryClient: ReturnType<typeof useQueryClient>,
): Promise<void> {
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: PROFILES_KEY }),
    queryClient.invalidateQueries({ queryKey: BACKUPS_KEY }),
  ]);
}

/** 配置列表（5 秒轮询以便感知后台自动更新结果与 lastError） */
export function useProfiles() {
  return useQuery({
    queryKey: PROFILES_KEY,
    queryFn: listProfiles,
    retry: false,
    staleTime: 0,
    refetchInterval: 5000,
    refetchOnWindowFocus: false,
  });
}

/** 运行配置备份列表（最新在前） */
export function useConfigBackups() {
  return useQuery({
    queryKey: BACKUPS_KEY,
    queryFn: listConfigBackups,
    retry: false,
    staleTime: 0,
    refetchInterval: 15000,
    refetchOnWindowFocus: false,
  });
}

/** 配置类写操作的公共封装：无论成功失败都刷新列表与备份（变更可能已部分生效） */
function useProfileMutation<TData, TVars>(mutationFn: (vars: TVars) => Promise<TData>) {
  const queryClient = useQueryClient();
  return useMutation<TData, Error, TVars>({
    mutationFn,
    onSettled: async () => {
      await invalidateProfileQueries(queryClient);
    },
  });
}

export function useImportLocalProfile() {
  return useProfileMutation<ProfileSummary, { name: string; content: string }>(
    ({ name, content }) => importLocalProfile(name, content),
  );
}

export function useImportRemoteProfile() {
  return useProfileMutation<
    ProfileSummary,
    { name: string; url: string; autoUpdateInterval: number }
  >(({ name, url, autoUpdateInterval }) => importRemoteProfile(name, url, autoUpdateInterval));
}

export function useEnableProfile() {
  return useProfileMutation<ProfileMutationResult, string>((id) => enableProfile(id));
}

export function useDisableProfile() {
  return useProfileMutation<ProfileMutationResult, string>((id) => disableProfile(id));
}

export function useRefreshProfile() {
  return useProfileMutation<ProfileMutationResult, string>((id) => refreshProfile(id));
}

export function useRenameProfile() {
  return useProfileMutation<ProfileSummary, { id: string; name: string }>(({ id, name }) =>
    renameProfile(id, name),
  );
}

export function useDeleteProfile() {
  return useProfileMutation<DeletedProfile, string>((id) => deleteProfile(id));
}

export function useRestoreConfigBackup() {
  return useProfileMutation<ConfigRestoreResult, string>((fileName) =>
    restoreConfigBackup(fileName),
  );
}
