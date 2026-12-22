import { ModulePlaceholder } from "@/components/common/ModulePlaceholder";

export function RulesPage() {
  return (
    <ModulePlaceholder
      title="规则"
      description="分流规则管理与校验"
      phase="P3"
      capabilities={[
        "支持 DOMAIN / DOMAIN-SUFFIX / DOMAIN-KEYWORD / IP-CIDR / IP-CIDR6 / GEOIP / PROCESS-NAME / PROCESS-PATH / MATCH",
        "规则新增、编辑、删除、启停、排序与策略选择",
        "规则导入、导出与配置校验",
        "未知流量的最终策略由用户配置，不硬编码为 DIRECT 或 PROXY",
      ]}
      note="规则变更将写入用户自定义规则层，通过可追踪的合并机制生成最终运行配置；PROCESS-PATH 以实际 Mihomo 版本支持情况为准。"
    />
  );
}
