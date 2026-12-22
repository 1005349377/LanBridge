import { ModulePlaceholder } from "@/components/common/ModulePlaceholder";

export function ChainsPage() {
  return (
    <ModulePlaceholder
      title="链式代理"
      description="多跳链路编排与诊断"
      phase="P4"
      capabilities={[
        "创建、编辑、删除链路，添加与排序上游代理，选择出口节点",
        "启用/停用链路并配置链路应用范围",
        "链路连通性测试、DNS / TCP / TLS 检测与出口 IP 检测",
        "展示每一跳状态、失败原因与诊断日志",
      ]}
      note="开发前置条件：先使用真实 Mihomo 版本编写最小实验配置验证 dialer-proxy 多跳链路，再抽象为正式配置模型；不得仅保存表单而未真正生效。"
    />
  );
}
