import { Construction, CircleDot } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { PageHeader } from "@/components/common/PageHeader";
import type { ModulePhase } from "@/components/layout/nav-items";

interface ModulePlaceholderProps {
  title: string;
  description: string;
  phase: ModulePhase;
  /** 按 PROJECT_SPEC.md 列出的计划能力 */
  capabilities: string[];
  /** 额外的前置条件或技术约束说明 */
  note?: string;
}

/**
 * 尚未实现模块的页面占位。
 * 仅展示来自需求文档的计划说明，不包含任何模拟数据或虚假状态。
 */
export function ModulePlaceholder({
  title,
  description,
  phase,
  capabilities,
  note,
}: ModulePlaceholderProps) {
  return (
    <>
      <PageHeader
        title={title}
        description={description}
        badge={<Badge variant="outline">{phase} 计划</Badge>}
      />

      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <Construction className="size-4 text-status-warning" aria-hidden />
            模块尚未实现
          </CardTitle>
        </CardHeader>
        <CardContent className="space-y-4 text-sm">
          <p className="text-muted-foreground">
            本模块计划在 <span className="font-medium text-foreground">{phase}</span>{" "}
            阶段接入真实运行时能力。当前仅提供页面与路由占位，不包含任何演示或模拟数据。
          </p>

          <div>
            <div className="mb-2 text-xs font-medium tracking-wider text-muted-foreground uppercase">
              计划能力
            </div>
            <ul className="space-y-1.5">
              {capabilities.map((item) => (
                <li key={item} className="flex items-start gap-2 text-foreground/90">
                  <CircleDot className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" aria-hidden />
                  <span>{item}</span>
                </li>
              ))}
            </ul>
          </div>

          {note && (
            <div className="rounded-md border border-border bg-muted/40 px-3 py-2 text-xs leading-relaxed text-muted-foreground">
              {note}
            </div>
          )}
        </CardContent>
      </Card>
    </>
  );
}
