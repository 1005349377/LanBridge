import { Link } from "react-router-dom";
import { Compass } from "lucide-react";
import { Button } from "@/components/ui/button";

export function NotFoundPage() {
  return (
    <div className="flex min-h-[60vh] flex-col items-center justify-center gap-4 text-center">
      <div className="flex size-12 items-center justify-center rounded-xl bg-muted text-muted-foreground">
        <Compass className="size-6" aria-hidden />
      </div>
      <div className="space-y-1">
        <h1 className="text-lg font-semibold">页面不存在</h1>
        <p className="text-sm text-muted-foreground">没有找到与当前地址匹配的功能页面。</p>
      </div>
      <Button asChild size="sm">
        <Link to="/dashboard">返回仪表盘</Link>
      </Button>
    </div>
  );
}
