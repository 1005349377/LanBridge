import { useState } from "react";
import {
  CircleAlert,
  CircleCheck,
  Copy,
  Download,
  FileText,
  Info,
  LoaderCircle,
  RefreshCw,
  ShieldAlert,
  Trash2,
  X,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import {
  useCreateConfigBackup,
  useDeleteConfigBackup,
  useExportConfigBackup,
  useExportDiagnostics,
  useMaintenanceState,
} from "@/hooks/use-maintenance";
import type { ConfigBackupExport, DiagnosticsExport } from "@/types/maintenance";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatDateTime } from "@/utils/format";

type NoticeTone = "success" | "warning" | "danger";

const NOTICE_CLASS: Record<NoticeTone, string> = {
  success: "border-status-success/35 bg-status-success/5",
  warning: "border-status-warning/35 bg-status-warning/5",
  danger: "border-status-danger/35 bg-status-danger/5",
};

function NoticeBanner({ tone, text }: { tone: NoticeTone; text: string }) {
  const Icon = tone === "success" ? CircleCheck : tone === "warning" ? ShieldAlert : CircleAlert;
  const iconClass =
    tone === "success"
      ? "text-status-success"
      : tone === "warning"
        ? "text-status-warning"
        : "text-status-danger";
  return (
    <div
      role={tone === "danger" ? "alert" : "status"}
      data-testid="maintenance-notice"
      className={cn("flex items-start gap-2.5 rounded-lg border p-3 text-xs", NOTICE_CLASS[tone])}
    >
      <Icon className={cn("mt-0.5 size-4 shrink-0", iconClass)} aria-hidden />
      <p className="break-words leading-relaxed text-foreground/90">{text}</p>
    </div>
  );
}

function ErrorBanner({ title, message, testId }: { title: string; message: string; testId?: string }) {
  return (
    <div
      role="alert"
      data-testid={testId}
      className="flex items-start gap-2.5 rounded-lg border border-status-danger/35 bg-status-danger/5 p-3 text-xs"
    >
      <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
      <div className="min-w-0 space-y-1">
        <div className="font-medium text-foreground">{title}</div>
        <p className="break-words leading-relaxed text-muted-foreground">{message}</p>
      </div>
    </div>
  );
}

/** 兼容 WebView 剪贴板：失败返回 false，由调用方提示手动复制。 */
async function writeClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

function triggerDownload(content: string, fileName: string, mimeType: string) {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = fileName;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  URL.revokeObjectURL(url);
}

/** 设置页「数据与维护」区块（P3-007-A）：应用数据目录、配置备份版本与诊断导出 */
export function DataMaintenanceSection() {
  const query = useMaintenanceState();
  const createBackup = useCreateConfigBackup();
  const deleteBackup = useDeleteConfigBackup();
  const exportBackup = useExportConfigBackup();
  const diagnostics = useExportDiagnostics();

  const [notice, setNotice] = useState<{ tone: NoticeTone; text: string } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [exported, setExported] = useState<ConfigBackupExport | null>(null);
  const [diagnosticsResult, setDiagnosticsResult] = useState<DiagnosticsExport | null>(null);

  const data = query.data;
  const refreshing = query.isFetching;
  const busy =
    createBackup.isPending ||
    deleteBackup.isPending ||
    exportBackup.isPending ||
    diagnostics.isPending;

  const handleRefresh = () => {
    createBackup.reset();
    deleteBackup.reset();
    exportBackup.reset();
    diagnostics.reset();
    setConfirmDelete(null);
    setExported(null);
    setDiagnosticsResult(null);
    setNotice(null);
    void query.refetch();
  };

  const handleCopyPath = async () => {
    if (!data) return;
    setNotice(null);
    const ok = await writeClipboard(data.appDataDir);
    setNotice(
      ok
        ? { tone: "success", text: "应用数据目录路径已复制到剪贴板。" }
        : { tone: "warning", text: "复制失败，请手动选择数据目录路径复制。" },
    );
  };

  const handleCreate = () => {
    createBackup.reset();
    exportBackup.reset();
    setConfirmDelete(null);
    setExported(null);
    setNotice(null);
    createBackup.mutate(undefined, {
      onSuccess: (result) => {
        setNotice({
          tone: "success",
          text: `已创建配置备份版本（${formatDateTime(result.version.createdAtMs)}，${formatBytes(result.version.sizeBytes)}）。`,
        });
      },
    });
  };

  const handleExport = (fileName: string) => {
    exportBackup.reset();
    setNotice(null);
    setConfirmDelete(null);
    setExported(null);
    exportBackup.mutate(fileName, {
      onSuccess: (result) => {
        setExported(result);
      },
    });
  };

  const closeExport = () => {
    setExported(null);
    exportBackup.reset();
  };

  const handleDeleteStart = (fileName: string) => {
    deleteBackup.reset();
    setNotice(null);
    setConfirmDelete(fileName);
  };

  const handleDeleteConfirm = (fileName: string) => {
    deleteBackup.reset();
    setNotice(null);
    deleteBackup.mutate(fileName, {
      onSuccess: () => {
        setConfirmDelete(null);
        if (exported?.fileName === fileName) {
          setExported(null);
          exportBackup.reset();
        }
        setNotice({ tone: "success", text: `已删除配置备份版本 ${fileName}。` });
      },
      onError: () => {
        setConfirmDelete(null);
      },
    });
  };

  const handleGenerateDiagnostics = () => {
    diagnostics.reset();
    setNotice(null);
    setDiagnosticsResult(null);
    diagnostics.mutate(undefined, {
      onSuccess: (result) => {
        setDiagnosticsResult(result);
      },
    });
  };

  const closeDiagnostics = () => {
    setDiagnosticsResult(null);
    diagnostics.reset();
  };

  const handleCopyDiagnostics = async () => {
    if (!diagnosticsResult) return;
    setNotice(null);
    const ok = await writeClipboard(diagnosticsResult.content);
    setNotice(
      ok
        ? { tone: "success", text: "诊断信息已复制到剪贴板。" }
        : { tone: "warning", text: "复制失败，请手动选择预览文本复制或下载诊断文件。" },
    );
  };

  return (
    <Card data-testid="data-maintenance-section">
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex items-center gap-2 text-base">
              <FileText className="size-4 text-primary" aria-hidden />
              数据与维护
            </CardTitle>
            <CardDescription>
              只读查看应用数据目录；手动创建 / 导出 / 删除本地配置备份版本，并生成脱敏诊断信息用于排查问题。所有操作不提供打开目录或系统文件对话框，不修改当前运行配置、规则或系统代理。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新数据与维护"
            data-testid="refresh-maintenance"
            disabled={refreshing}
            onClick={handleRefresh}
          >
            <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} aria-hidden />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-5 text-sm">
        {notice && <NoticeBanner tone={notice.tone} text={notice.text} />}

        {query.isPending && (
          <div className="space-y-4" aria-busy="true" aria-label="正在读取数据与维护状态">
            <div className="space-y-2">
              <Skeleton className="h-4 w-28" />
              <Skeleton className="h-9 w-full" />
            </div>
            <div className="space-y-2">
              <Skeleton className="h-4 w-40" />
              <Skeleton className="h-24 w-full" />
            </div>
            <div className="space-y-2">
              <Skeleton className="h-4 w-32" />
              <Skeleton className="h-9 w-36" />
            </div>
          </div>
        )}

        {query.isError && (
          <div
            role="alert"
            className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4"
          >
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取数据与维护状态</div>
                <p className="break-words text-muted-foreground">
                  {getErrorMessage(
                    query.error,
                    "未获取到 IPC 响应，请通过 pnpm tauri dev 启动桌面应用。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                aria-label="重新读取数据与维护状态"
                disabled={refreshing}
                onClick={() => void query.refetch()}
              >
                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} aria-hidden />
                重新读取
              </Button>
            </div>
          </div>
        )}

        {query.isSuccess && data && (
          <>
            {/* 1. 应用数据目录 */}
            <section className="space-y-2" data-testid="data-dir-block">
              <div className="space-y-1">
                <h3 className="text-sm font-medium">应用数据目录</h3>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  配置原文、核心日志、缓存、运行配置备份（最多 5 份）与本地配置版本均保存在此目录下；此处仅只读展示并支持复制路径，不提供打开目录。
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <code
                  data-testid="data-dir-path"
                  className="min-w-0 flex-1 rounded-md border border-border bg-muted/25 px-2.5 py-1.5 font-mono text-[11px] leading-relaxed break-all"
                >
                  {data.appDataDir}
                </code>
                <Button
                  variant="outline"
                  size="sm"
                  aria-label="复制数据目录路径"
                  data-testid="copy-data-dir"
                  onClick={() => void handleCopyPath()}
                >
                  <Copy aria-hidden />
                  复制路径
                </Button>
              </div>
            </section>

            <div className="h-px bg-border" aria-hidden />

            {/* 2. 配置备份与版本 */}
            <section className="space-y-3" data-testid="config-backup-block">
              <div className="space-y-1">
                <h3 className="flex flex-wrap items-center gap-2 text-sm font-medium">
                  配置备份与版本
                  <Badge variant="outline" className="text-[10px]">
                    保留最近 {data.maxConfigVersions} 份
                  </Badge>
                </h3>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  将当前逻辑配置（白名单基础设置、配置元数据与原文、路由规则、进程规则、override.yaml）保存为本地 JSON 版本；与配置页的运行配置备份（最多 5 份）相互独立。
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <span className="text-xs text-muted-foreground" data-testid="current-config-summary">
                  当前配置：{data.currentSummary.profileCount} 个配置 ·{" "}
                  {data.currentSummary.routingRuleCount} 条路由规则 ·{" "}
                  {data.currentSummary.processRuleCount} 条进程规则
                </span>
                <Badge
                  variant={data.currentSummary.overridePresent ? "secondary" : "outline"}
                  className="text-[10px]"
                  data-testid="override-present-badge"
                >
                  {data.currentSummary.overridePresent ? "存在 override.yaml" : "无 override.yaml"}
                </Badge>
                {data.currentSummary.missingSourceCount > 0 && (
                  <Badge
                    variant="outline"
                    className="border-status-warning/40 text-[10px] text-status-warning"
                    data-testid="missing-source-badge"
                  >
                    {data.currentSummary.missingSourceCount} 个配置原文缺失
                  </Badge>
                )}
              </div>

              <div className="flex items-start gap-2.5 rounded-lg border border-status-warning/35 bg-status-warning/5 p-3 text-xs leading-relaxed">
                <ShieldAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
                <div className="min-w-0 space-y-1 text-muted-foreground">
                  <p className="font-medium text-foreground">
                    备份文件含配置原文与节点信息，请妥善保管
                  </p>
                  <p>
                    备份包含配置原文（节点地址 / 密码等）与 override.yaml 原文；不包含订阅完整 URL、DPAPI 凭据与控制器 Secret。导出后请勿随意外发。
                  </p>
                  <p>
                    单个备份上限 {formatBytes(data.maxConfigBackupBytes)}；超出 {data.maxConfigVersions} 份时自动清理最旧版本。恢复功能将在后续阶段提供。
                  </p>
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  aria-label="创建配置备份"
                  data-testid="create-config-backup"
                  disabled={createBackup.isPending}
                  onClick={handleCreate}
                >
                  {createBackup.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <FileText aria-hidden />
                  )}
                  {createBackup.isPending ? "备份中…" : "创建配置备份"}
                </Button>
                <span className="text-xs text-muted-foreground">
                  每次点击新增一个版本，不静默去重；手动创建，不自动快照。
                </span>
              </div>

              {createBackup.isError && (
                <ErrorBanner
                  title="创建配置备份失败"
                  message={getErrorMessage(createBackup.error)}
                  testId="create-config-backup-error"
                />
              )}
              {deleteBackup.isError && (
                <ErrorBanner
                  title="删除配置备份失败"
                  message={getErrorMessage(deleteBackup.error)}
                  testId="delete-config-backup-error"
                />
              )}
              {exportBackup.isError && (
                <ErrorBanner
                  title="导出配置备份失败"
                  message={getErrorMessage(exportBackup.error)}
                  testId="export-config-backup-error"
                />
              )}

              {exported && (
                <div
                  data-testid="config-backup-export-panel"
                  className="space-y-2.5 rounded-lg border border-primary/30 bg-primary/5 p-3"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0 space-y-1">
                      <div className="text-xs font-medium">已生成导出文件（未修改本地版本）</div>
                      <div
                        className="font-mono text-[11px] break-all text-muted-foreground"
                        data-testid="config-backup-export-name"
                      >
                        {exported.downloadName}
                      </div>
                      <div className="text-[11px] text-muted-foreground">
                        {formatBytes(exported.sizeBytes)} · 版本时间{" "}
                        {formatDateTime(exported.createdAtMs)} · {exported.summary.profileCount}{" "}
                        个配置 · {exported.summary.routingRuleCount} 条路由规则 ·{" "}
                        {exported.summary.processRuleCount} 条进程规则
                      </div>
                    </div>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label="关闭配置备份导出结果"
                      data-testid="close-config-backup-export"
                      onClick={closeExport}
                    >
                      <X className="size-3.5" aria-hidden />
                    </Button>
                  </div>
                  <Button
                    size="sm"
                    aria-label="下载配置备份文件"
                    data-testid="download-config-backup"
                    onClick={() =>
                      triggerDownload(exported.content, exported.downloadName, "application/json")
                    }
                  >
                    <Download aria-hidden />
                    下载备份文件
                  </Button>
                </div>
              )}

              {data.versions.length === 0 ? (
                <div
                  data-testid="config-version-empty"
                  className="rounded-lg border border-dashed border-border p-4 text-center text-xs text-muted-foreground"
                >
                  暂无配置备份版本，点击「创建配置备份」生成第一份本地版本。
                </div>
              ) : (
                <ul className="space-y-2" data-testid="config-version-list">
                  {data.versions.map((version) => {
                    const confirming = confirmDelete === version.fileName;
                    const deletingThis =
                      deleteBackup.isPending && deleteBackup.variables === version.fileName;
                    const exportingThis =
                      exportBackup.isPending && exportBackup.variables === version.fileName;
                    return (
                      <li
                        key={version.fileName}
                        data-testid={`config-version-${version.fileName}`}
                        className="rounded-lg border border-border bg-muted/15 p-3"
                      >
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="min-w-0 space-y-1.5">
                            <div className="flex flex-wrap items-center gap-1.5">
                              <span className="text-sm font-medium">
                                {formatDateTime(version.createdAtMs)}
                              </span>
                              <Badge variant="outline" className="text-[10px]">
                                {formatBytes(version.sizeBytes)}
                              </Badge>
                              <Badge variant="secondary" className="text-[10px]">
                                {version.summary.profileCount} 配置
                              </Badge>
                              <Badge variant="secondary" className="text-[10px]">
                                {version.summary.routingRuleCount} 路由规则
                              </Badge>
                              <Badge variant="secondary" className="text-[10px]">
                                {version.summary.processRuleCount} 进程规则
                              </Badge>
                              {version.summary.overridePresent && (
                                <Badge variant="outline" className="text-[10px]">
                                  含 override.yaml
                                </Badge>
                              )}
                              {version.summary.missingSourceCount > 0 && (
                                <Badge
                                  variant="outline"
                                  className="border-status-warning/40 text-[10px] text-status-warning"
                                >
                                  原文缺失 {version.summary.missingSourceCount} 个配置
                                </Badge>
                              )}
                            </div>
                            <div className="font-mono text-[11px] break-all text-muted-foreground">
                              {version.fileName} · 应用版本 {version.appVersion}
                            </div>
                          </div>

                          <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                            <Button
                              variant="outline"
                              size="xs"
                              aria-label={`导出配置备份 ${version.fileName}`}
                              data-testid={`export-config-backup-${version.fileName}`}
                              disabled={busy}
                              onClick={() => handleExport(version.fileName)}
                            >
                              {exportingThis ? (
                                <LoaderCircle className="animate-spin" aria-hidden />
                              ) : (
                                <Download aria-hidden />
                              )}
                              {exportingThis ? "导出中…" : "导出"}
                            </Button>

                            {confirming ? (
                              <>
                                <Button
                                  variant="destructive"
                                  size="xs"
                                  aria-label={`确认删除配置备份 ${version.fileName}`}
                                  data-testid={`confirm-delete-config-backup-${version.fileName}`}
                                  disabled={deletingThis}
                                  onClick={() => handleDeleteConfirm(version.fileName)}
                                >
                                  {deletingThis ? (
                                    <LoaderCircle className="animate-spin" aria-hidden />
                                  ) : (
                                    <Trash2 aria-hidden />
                                  )}
                                  {deletingThis ? "删除中…" : "确认删除"}
                                </Button>
                                <Button
                                  variant="outline"
                                  size="xs"
                                  aria-label={`取消删除配置备份 ${version.fileName}`}
                                  data-testid={`cancel-delete-config-backup-${version.fileName}`}
                                  disabled={deletingThis}
                                  onClick={() => setConfirmDelete(null)}
                                >
                                  取消
                                </Button>
                              </>
                            ) : (
                              <Button
                                variant="outline"
                                size="xs"
                                aria-label={`删除配置备份 ${version.fileName}`}
                                data-testid={`delete-config-backup-${version.fileName}`}
                                disabled={busy}
                                onClick={() => handleDeleteStart(version.fileName)}
                              >
                                <Trash2 aria-hidden />
                                删除
                              </Button>
                            )}
                          </div>
                        </div>
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>

            <div className="h-px bg-border" aria-hidden />

            {/* 3. 诊断信息导出 */}
            <section className="space-y-2.5" data-testid="diagnostics-block">
              <div className="space-y-1">
                <h3 className="flex items-center gap-2 text-sm font-medium">
                  <Info className="size-4 text-muted-foreground" aria-hidden />
                  诊断信息导出
                </h3>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  只读汇总应用 / 核心 / 端口与运行时 / 系统代理 / TUN / DNS 摘要 / 规则与配置统计 / 基础设置与托盘状态，以及最近 100 条核心日志，生成纯文本诊断报告；自动脱敏（用户目录显示为 %USERPROFILE%），不包含订阅 URL、凭据、Controller Secret、配置与规则原文，也不落盘。
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  aria-label="生成诊断信息"
                  data-testid="generate-diagnostics"
                  disabled={diagnostics.isPending}
                  onClick={handleGenerateDiagnostics}
                >
                  {diagnostics.isPending ? (
                    <LoaderCircle className="animate-spin" aria-hidden />
                  ) : (
                    <FileText aria-hidden />
                  )}
                  {diagnostics.isPending ? "生成中…" : "生成诊断信息"}
                </Button>
                <span className="text-xs text-muted-foreground">
                  只读操作：不修改配置、规则、备份或核心 / 系统代理状态。
                </span>
              </div>

              {diagnostics.isError && (
                <ErrorBanner
                  title="生成诊断信息失败"
                  message={getErrorMessage(diagnostics.error)}
                  testId="diagnostics-error"
                />
              )}

              {diagnosticsResult && (
                <div
                  data-testid="diagnostics-panel"
                  className="space-y-2.5 rounded-lg border border-border bg-muted/15 p-3"
                >
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="min-w-0 space-y-1">
                      <div
                        className="font-mono text-[11px] break-all text-muted-foreground"
                        data-testid="diagnostics-file-name"
                      >
                        {diagnosticsResult.fileName}
                      </div>
                      <div className="text-[11px] text-muted-foreground">
                        {diagnosticsResult.lineCount} 行 · {formatBytes(diagnosticsResult.byteSize)}{" "}
                        · 生成时间 {formatDateTime(diagnosticsResult.generatedAtMs)}
                      </div>
                    </div>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label="关闭诊断信息结果"
                      data-testid="close-diagnostics"
                      onClick={closeDiagnostics}
                    >
                      <X className="size-3.5" aria-hidden />
                    </Button>
                  </div>
                  <pre
                    data-testid="diagnostics-preview"
                    className="max-h-72 overflow-auto rounded-md border border-border bg-background p-3 font-mono text-[11px] leading-relaxed break-words whitespace-pre-wrap"
                  >
                    {diagnosticsResult.content}
                  </pre>
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      size="sm"
                      aria-label="下载诊断文件"
                      data-testid="download-diagnostics"
                      onClick={() =>
                        triggerDownload(
                          diagnosticsResult.content,
                          diagnosticsResult.fileName,
                          "text/plain;charset=utf-8",
                        )
                      }
                    >
                      <Download aria-hidden />
                      下载诊断文件
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      aria-label="复制诊断文本"
                      data-testid="copy-diagnostics"
                      onClick={() => void handleCopyDiagnostics()}
                    >
                      <Copy aria-hidden />
                      复制文本
                    </Button>
                  </div>
                </div>
              )}
            </section>
          </>
        )}
      </CardContent>
    </Card>
  );
}
