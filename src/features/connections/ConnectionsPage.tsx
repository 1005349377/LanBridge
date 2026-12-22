import { ModulePlaceholder } from "@/components/common/ModulePlaceholder";

export function ConnectionsPage() {
  return (
    <ModulePlaceholder
      title="连接"
      description="实时连接监控"
      phase="P4"
      capabilities={[
        "通过 Mihomo Connections API 展示来源、目标域名/IP/端口",
        "进程信息（以系统和核心实际提供能力为准）",
        "命中规则、使用的代理/策略组、上下行流量、连接时间与状态",
        "搜索、筛选与关闭指定连接",
      ]}
      note="实时连接数据来源于 Mihomo API，不在 SQLite 中长期持久化。"
    />
  );
}
