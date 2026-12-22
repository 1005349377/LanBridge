import { ModulePlaceholder } from "@/components/common/ModulePlaceholder";

export function SettingsPage() {
  return (
    <ModulePlaceholder
      title="设置"
      description="基础、代理、核心与网络设置"
      phase="P2"
      capabilities={[
        "基础设置：开机启动、关闭行为、最小化到托盘、主题、语言",
        "代理设置：HTTP / SOCKS / Mixed 端口、系统代理开关、TUN 开关、代理模式",
        "核心设置：Mihomo 版本与路径、更新、配置路径、Controller 设置、日志等级",
        "网络设置：DNS、Fake-IP 与网络诊断",
        "数据与维护：数据目录、备份恢复、重置、诊断信息导出",
      ]}
      note="设置项将随对应功能阶段逐步开放；未接入真实能力的开关不会提前展示为可用状态。"
    />
  );
}
