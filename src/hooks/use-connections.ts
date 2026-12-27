import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { closeConnection, getConnectionsState } from "@/services/tauri";

export const CONNECTIONS_STATE_KEY = ["connections", "state"] as const;

/**
 * 实时连接列表：每 2 秒从核心 Connections API（经 Rust 白名单投影）刷新一次。
 * 核心未运行 / 未就绪时由后端返回可读状态，不伪造连接数据；页面失焦不额外刷新。
 */
export function useConnectionsState() {
  return useQuery({
    queryKey: CONNECTIONS_STATE_KEY,
    queryFn: getConnectionsState,
    retry: false,
    staleTime: 0,
    refetchInterval: 2000,
    refetchOnWindowFocus: false,
  });
}

/** 关闭指定活跃连接：成功 / 失败都重新读取连接列表（以核心实际状态为准）。 */
export function useCloseConnection() {
  const queryClient = useQueryClient();
  return useMutation<void, Error, string>({
    mutationFn: (id) => closeConnection(id),
    onSettled: async () => {
      await queryClient.invalidateQueries({ queryKey: CONNECTIONS_STATE_KEY });
    },
  });
}
