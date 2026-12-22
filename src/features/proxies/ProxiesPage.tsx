import { ModulePlaceholder } from "@/components/common/ModulePlaceholder";

export function ProxiesPage() {
  return (
    <ModulePlaceholder
      title="代理"
      description="节点、代理组与延迟测试"
      phase="P2"
      capabilities={[
        "展示节点名称、协议、服务器、端口、延迟与可用状态",
        "节点搜索、筛选、排序与批量延迟测试",
        "节点切换、代理组展开与策略切换（自动选择 / 故障转移等）",
        "延迟测试发起真实网络请求，如实展示超时与失败状态",
      ]}
      note="依赖 P1 的 Mihomo 进程与 Controller API；节点与代理组数据全部来自运行时，不在前端维护副本。"
    />
  );
}
