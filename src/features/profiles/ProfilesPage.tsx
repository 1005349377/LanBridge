import { ModulePlaceholder } from "@/components/common/ModulePlaceholder";

export function ProfilesPage() {
  return (
    <ModulePlaceholder
      title="配置"
      description="订阅与本地 YAML 配置管理"
      phase="P2"
      capabilities={[
        "远程订阅 URL 与本地 YAML 配置导入",
        "配置重命名、更新、删除、启用/停用、自动更新与更新时间展示",
        "更新失败原因展示、配置备份恢复与版本记录",
        "区分原始订阅、用户自定义配置与最终运行配置，更新时不覆盖用户自定义规则",
        "YAML 格式校验，应用前备份当前可用配置",
      ]}
      note="订阅凭据与敏感 URL 将使用 Windows DPAPI / Credential Manager 保存，数据库仅存引用。"
    />
  );
}
