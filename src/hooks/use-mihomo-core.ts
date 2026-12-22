import { useQuery } from "@tanstack/react-query";
import { getMihomoCoreInfo } from "@/services/tauri";

/**
 * 读取 Mihomo Sidecar 二进制的真实信息（定位、SHA-256 校验、版本探测）。
 * 二进制在运行期不会变化，结果在进程内缓存；手动刷新时重新请求后端（后端侧同样缓存）。
 */
export function useMihomoCoreInfo() {
  return useQuery({
    queryKey: ["mihomo", "core-info"],
    queryFn: getMihomoCoreInfo,
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    refetchOnWindowFocus: false,
  });
}
