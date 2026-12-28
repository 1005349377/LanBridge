import { type ChangeEvent, useRef, useState } from "react";
import {
  CircleAlert,
  CircleCheck,
  Copy,
  Download,
  Eraser,
  FileText,
  Info,
  LoaderCircle,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  Trash2,
  Upload,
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
import { useStartMihomo, useStopMihomo } from "@/hooks/use-mihomo-control";
import {
  useCreateConfigBackup,
  useDeleteConfigBackup,
  useExportConfigBackup,
  useExportDiagnostics,
  useMaintenanceState,
  useResetAppData,
  useRestoreConfigFromBackup,
} from "@/hooks/use-maintenance";
import type {
  AppResetResult,
  ConfigBackupExport,
  ConfigRestoreOutcome,
  DiagnosticsExport,
  ResetScope,
  RestoreConfigRequest,
  RestoreMode,
} from "@/types/maintenance";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatDateTime } from "@/utils/format";

type NoticeTone = "success" | "warning" | "danger";

const NOTICE_CLASS: Record<NoticeTone, string> = {
  success: "border-status-success/35 bg-status-success/5",
  warning: "border-status-warning/35 bg-status-warning/5",
  danger: "border-status-danger/35 bg-status-danger/5",
};

const RESTORE_MODE_LABEL: Record<RestoreMode, string> = {
  replace: "整体替换",
  merge: "合并",
};

/** 恢复目标：本地版本（文件名）或已读取文本的备份文件 */
type RestoreTarget =
  | { kind: "version"; fileName: string }
  | { kind: "file"; fileName: string; content: string; sizeBytes: number };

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

/** 设置页「数据与维护」区块（P3-007-A / B）：数据目录、配置备份版本、配置恢复、数据重置与诊断导出 */
export function DataMaintenanceSection() {
  const query = useMaintenanceState();
  const createBackup = useCreateConfigBackup();
  const deleteBackup = useDeleteConfigBackup();
  const exportBackup = useExportConfigBackup();
  const diagnostics = useExportDiagnostics();
  const restore = useRestoreConfigFromBackup();
  const reset = useResetAppData();
  const stopCore = useStopMihomo();
  const startCore = useStartMihomo();
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const [notice, setNotice] = useState<{ tone: NoticeTone; text: string } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [exported, setExported] = useState<ConfigBackupExport | null>(null);
  const [diagnosticsResult, setDiagnosticsResult] = useState<DiagnosticsExport | null>(null);

  const [restoreMode, setRestoreMode] = useState<RestoreMode>("replace");
  const [restoreTarget, setRestoreTarget] = useState<RestoreTarget | null>(null);
  const [restoreFileError, setRestoreFileError] = useState<string | null>(null);
  const [restoreResult, setRestoreResult] = useState<ConfigRestoreOutcome | null>(null);
  const [restarting, setRestarting] = useState(false);
  const [restartError, setRestartError] = useState<string | null>(null);
  const [restarted, setRestarted] = useState(false);

  const [resetPanel, setResetPanel] = useState<ResetScope | null>(null);
  const [resetAllAck, setResetAllAck] = useState(false);
  const [resetResult, setResetResult] = useState<AppResetResult | null>(null);

  const data = query.data;
  const refreshing = query.isFetching;
  const actionBusy = restore.isPending || reset.isPending || restarting;
  const busy =
    createBackup.isPending ||
    deleteBackup.isPending ||
    exportBackup.isPending ||
    diagnostics.isPending ||
    actionBusy;

  const resetRestoreState = () => {
    setRestoreTarget(null);
    setRestoreFileError(null);
    setRestoreResult(null);
    setRestartError(null);
    setRestarted(false);
    restore.reset();
    stopCore.reset();
    startCore.reset();
  };

  const handleRefresh = () => {
    createBackup.reset();
    deleteBackup.reset();
    exportBackup.reset();
    diagnostics.reset();
    restore.reset();
    reset.reset();
    stopCore.reset();
    startCore.reset();
    setConfirmDelete(null);
    setExported(null);
    setDiagnosticsResult(null);
    setRestoreTarget(null);
    setRestoreFileError(null);
    setRestoreResult(null);
    setRestartError(null);
    setRestarted(false);
    setResetPanel(null);
    setResetAllAck(false);
    setResetResult(null);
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
        if (restoreTarget?.kind === "version" && restoreTarget.fileName === fileName) {
          resetRestoreState();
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

  const handleSelectVersion = (fileName: string) => {
    if (actionBusy) return;
    deleteBackup.reset();
    exportBackup.reset();
    setConfirmDelete(null);
    setNotice(null);
    setRestoreFileError(null);
    setRestoreResult(null);
    setRestartError(null);
    setRestarted(false);
    restore.reset();
    stopCore.reset();
    startCore.reset();
    setRestoreTarget({ kind: "version", fileName });
  };

  const handleFileChange = async (event: ChangeEvent<HTMLInputElement>) => {
    const input = event.currentTarget;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    restore.reset();
    stopCore.reset();
    startCore.reset();
    setNotice(null);
    setRestoreTarget(null);
    setRestoreFileError(null);
    setRestoreResult(null);
    setRestartError(null);
    setRestarted(false);
    const limit = data?.maxConfigBackupBytes;
    if (limit != null && file.size > limit) {
      setRestoreFileError(
        `备份文件大小 ${formatBytes(file.size)} 超过上限 ${formatBytes(limit)}，无法读取。`,
      );
      return;
    }
    try {
      const content = await file.text();
      if (content.trim().length === 0) {
        setRestoreFileError("备份文件内容为空，无法恢复。");
        return;
      }
      setRestoreTarget({
        kind: "file",
        fileName: file.name || "backup.json",
        content,
        sizeBytes: file.size,
      });
    } catch (error) {
      setRestoreFileError(`读取备份文件失败：${getErrorMessage(error)}`);
    }
  };

  const handleClearRestoreTarget = () => {
    if (actionBusy) return;
    restore.reset();
    setRestoreFileError(null);
    setRestoreTarget(null);
  };

  const handleConfirmRestore = () => {
    if (!restoreTarget || actionBusy) return;
    setNotice(null);
    restore.reset();
    setRestartError(null);
    setRestarted(false);
    const request: RestoreConfigRequest =
      restoreTarget.kind === "version"
        ? {
            sourceKind: "version",
            fileName: restoreTarget.fileName,
            content: null,
            mode: restoreMode,
          }
        : {
            sourceKind: "file",
            fileName: restoreTarget.fileName,
            content: restoreTarget.content,
            mode: restoreMode,
          };
    restore.mutate(request, {
      onSuccess: (result) => {
        setRestoreResult(result);
        setRestoreTarget(null);
        setRestoreFileError(null);
        setRestartError(null);
        setRestarted(false);
        setResetResult(null);
      },
    });
  };

  const handleRestartCore = async () => {
    if (restarting) return;
    setRestarting(true);
    setRestartError(null);
    setNotice(null);
    try {
      await stopCore.mutateAsync();
      await startCore.mutateAsync();
      setRestarted(true);
      setNotice({ tone: "success", text: "核心已重启，恢复后的运行配置已生效。" });
    } catch (error) {
      setRestartError(getErrorMessage(error, "请稍后重试"));
    } finally {
      setRestarting(false);
    }
  };

  const handleOpenReset = (scope: ResetScope) => {
    if (actionBusy) return;
    reset.reset();
    restore.reset();
    stopCore.reset();
    startCore.reset();
    setNotice(null);
    setRestoreTarget(null);
    setRestoreFileError(null);
    setRestoreResult(null);
    setRestartError(null);
    setRestarted(false);
    setResetResult(null);
    setResetAllAck(false);
    setResetPanel(scope);
  };

  const handleCloseResetPanel = () => {
    if (reset.isPending) return;
    reset.reset();
    setResetPanel(null);
    setResetAllAck(false);
  };

  const handleConfirmReset = (scope: ResetScope) => {
    if (actionBusy) return;
    reset.reset();
    setNotice(null);
    reset.mutate(scope, {
      onSuccess: (result) => {
        setResetResult(result);
        setResetPanel(null);
        setResetAllAck(false);
        restore.reset();
        stopCore.reset();
        startCore.reset();
        setRestoreTarget(null);
        setRestoreFileError(null);
        setRestoreResult(null);
        setRestartError(null);
        setRestarted(false);
      },
    });
  };

  const restoringThis = (fileName: string) =>
    restore.isPending &&
    restoreTarget?.kind === "version" &&
    restoreTarget.fileName === fileName;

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
              只读查看应用数据目录；手动创建 / 导出 / 删除本地配置备份版本；从本地版本或备份文件恢复配置（整体替换 / 合并，恢复前自动创建快照并经真实核心校验）；分级重置配置数据或全部应用数据；生成脱敏诊断信息用于排查问题。不提供打开目录或系统文件对话框。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新数据与维护"
            data-testid="refresh-maintenance"
            disabled={refreshing || busy}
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
                    单个备份上限 {formatBytes(data.maxConfigBackupBytes)}；超出 {data.maxConfigVersions} 份时自动清理最旧版本。可从本地版本或备份文件恢复配置（见下方「配置恢复」）。
                  </p>
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  aria-label="创建配置备份"
                  data-testid="create-config-backup"
                  disabled={createBackup.isPending || actionBusy}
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
                    const restorePendingThis = restoringThis(version.fileName);
                    const restoreSelected =
                      restoreTarget?.kind === "version" &&
                      restoreTarget.fileName === version.fileName;
                    return (
                      <li
                        key={version.fileName}
                        data-testid={`config-version-${version.fileName}`}
                        className={cn(
                          "rounded-lg border border-border bg-muted/15 p-3",
                          restoreSelected && "border-primary/50 bg-primary/5",
                        )}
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
                              aria-label={`恢复配置备份 ${version.fileName}`}
                              data-testid={`restore-config-backup-${version.fileName}`}
                              disabled={busy}
                              onClick={() => handleSelectVersion(version.fileName)}
                            >
                              {restorePendingThis ? (
                                <LoaderCircle className="animate-spin" aria-hidden />
                              ) : (
                                <RotateCcw aria-hidden />
                              )}
                              {restorePendingThis ? "恢复中…" : "恢复"}
                            </Button>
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

            {/* 3. 配置恢复 */}
            <section className="space-y-3" data-testid="restore-block">
              <div className="space-y-1">
                <h3 className="flex items-center gap-2 text-sm font-medium">
                  <RotateCcw className="size-4 text-primary" aria-hidden />
                  配置恢复
                </h3>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  从本地配置版本或导出的备份文件恢复逻辑配置；恢复前自动为当前配置创建快照，恢复后的运行配置经真实 mihomo -t 校验通过才写入，失败自动回滚且不改动现有数据。
                </p>
              </div>

              <fieldset className="space-y-2" disabled={actionBusy}>
                <legend className="text-xs font-medium text-foreground/90">恢复方式</legend>
                <div className="grid gap-2 sm:grid-cols-2">
                  <label
                    className={cn(
                      "flex cursor-pointer items-start gap-2 rounded-lg border p-2.5 text-xs leading-relaxed",
                      restoreMode === "replace"
                        ? "border-primary/50 bg-primary/5"
                        : "border-border bg-muted/10",
                    )}
                  >
                    <input
                      type="radio"
                      name="restore-mode"
                      value="replace"
                      className="mt-0.5 accent-primary"
                      checked={restoreMode === "replace"}
                      disabled={actionBusy}
                      aria-label="恢复方式：整体替换"
                      data-testid="restore-mode-replace"
                      onChange={() => {
                        setRestoreMode("replace");
                        restore.reset();
                      }}
                    />
                    <span className="min-w-0 space-y-0.5">
                      <span className="block font-medium text-foreground">整体替换</span>
                      <span className="block text-muted-foreground">
                        当前配置、原文、路由规则、进程规则、白名单设置与 override.yaml
                        替换为备份内容；备份中不存在的配置、规则与设置项将被删除。
                      </span>
                    </span>
                  </label>
                  <label
                    className={cn(
                      "flex cursor-pointer items-start gap-2 rounded-lg border p-2.5 text-xs leading-relaxed",
                      restoreMode === "merge"
                        ? "border-primary/50 bg-primary/5"
                        : "border-border bg-muted/10",
                    )}
                  >
                    <input
                      type="radio"
                      name="restore-mode"
                      value="merge"
                      className="mt-0.5 accent-primary"
                      checked={restoreMode === "merge"}
                      disabled={actionBusy}
                      aria-label="恢复方式：合并"
                      data-testid="restore-mode-merge"
                      onChange={() => {
                        setRestoreMode("merge");
                        restore.reset();
                      }}
                    />
                    <span className="min-w-0 space-y-0.5">
                      <span className="block font-medium text-foreground">合并</span>
                      <span className="block text-muted-foreground">
                        按 id 合并配置与规则，备份未包含的当前配置 / 规则保留；同 id
                        远程配置保留本机凭据；白名单设置仅覆盖备份中存在的键；override.yaml
                        顶层键合并。
                      </span>
                    </span>
                  </label>
                </div>
              </fieldset>

              <div className="space-y-2 rounded-lg border border-dashed border-border bg-muted/10 p-3">
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    ref={fileInputRef}
                    type="file"
                    accept=".json,application/json"
                    className="hidden"
                    aria-label="选择备份文件"
                    data-testid="restore-file-input"
                    onChange={(event) => void handleFileChange(event)}
                  />
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label="选择备份文件"
                    data-testid="choose-restore-file"
                    disabled={actionBusy}
                    onClick={() => fileInputRef.current?.click()}
                  >
                    <Upload aria-hidden />
                    选择备份文件
                  </Button>
                  <span className="text-xs leading-relaxed text-muted-foreground">
                    或点击上方配置版本项中的「恢复」；备份文件上限{" "}
                    {formatBytes(data.maxConfigBackupBytes)}，文件名仅用于展示。
                  </span>
                </div>

                {restoreFileError && (
                  <ErrorBanner
                    title="读取备份文件失败"
                    message={restoreFileError}
                    testId="restore-file-error"
                  />
                )}

                {restoreTarget?.kind === "file" && (
                  <div
                    data-testid="restore-file-selected"
                    className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border bg-background/70 px-2.5 py-2 text-xs"
                  >
                    <span className="min-w-0 break-all">
                      已选文件：
                      <span className="font-mono">{restoreTarget.fileName}</span> ·{" "}
                      {formatBytes(restoreTarget.sizeBytes)}
                    </span>
                    <Button
                      variant="ghost"
                      size="xs"
                      aria-label="移除已选备份文件"
                      data-testid="remove-restore-file"
                      disabled={actionBusy}
                      onClick={handleClearRestoreTarget}
                    >
                      <X aria-hidden />
                      移除
                    </Button>
                  </div>
                )}
              </div>

              {restoreTarget && (
                <div
                  data-testid="restore-confirm-panel"
                  className="space-y-3 rounded-lg border border-status-warning/35 bg-status-warning/5 p-3 text-xs"
                >
                  <div className="space-y-1">
                    <div className="text-sm font-medium text-foreground">确认恢复配置</div>
                    <div className="text-muted-foreground" data-testid="restore-confirm-source">
                      来源：
                      {restoreTarget.kind === "version"
                        ? `本地版本 ${restoreTarget.fileName}`
                        : `备份文件 ${restoreTarget.fileName}`}{" "}
                      · 方式：{RESTORE_MODE_LABEL[restoreMode]}
                    </div>
                  </div>
                  <ul className="list-disc space-y-1 pl-5 leading-relaxed text-muted-foreground">
                    <li>
                      恢复前会自动为当前配置创建快照（pre_restore，计入本地版本保留数量{" "}
                      {data.maxConfigVersions} 份），可用于回退。
                    </li>
                    <li>
                      订阅凭据（DPAPI 加密）不会随备份恢复；远程配置恢复后需重新填写或更新订阅凭据。
                    </li>
                    <li>
                      核心运行中恢复不会自动停止或重启核心；若运行配置发生变化，需要重启核心后生效。
                    </li>
                    {restoreMode === "replace" && (
                      <li className="font-medium text-status-warning">
                        整体替换会删除备份中不存在的配置（含原文目录与对应旧凭据）、规则与白名单设置项，且无法自动撤销（可使用恢复前快照回退）。
                      </li>
                    )}
                  </ul>
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      variant="destructive"
                      size="sm"
                      aria-label="确认恢复配置"
                      data-testid="confirm-restore-config"
                      disabled={actionBusy}
                      onClick={handleConfirmRestore}
                    >
                      {restore.isPending ? (
                        <LoaderCircle className="animate-spin" aria-hidden />
                      ) : (
                        <RotateCcw aria-hidden />
                      )}
                      {restore.isPending ? "正在校验并恢复…" : "确认恢复"}
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      aria-label="取消恢复配置"
                      data-testid="cancel-restore-config"
                      disabled={actionBusy}
                      onClick={handleClearRestoreTarget}
                    >
                      取消
                    </Button>
                    {restore.isPending && (
                      <span className="text-muted-foreground">
                        正在校验备份结构并运行 mihomo -t，请稍候…
                      </span>
                    )}
                  </div>
                </div>
              )}

              {restore.isError && (
                <ErrorBanner
                  title="恢复配置失败"
                  message={getErrorMessage(restore.error)}
                  testId="restore-config-error"
                />
              )}

              {restoreResult && (
                <div
                  data-testid="restore-result-panel"
                  className="space-y-2.5 rounded-lg border border-status-success/35 bg-status-success/5 p-3 text-xs"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex min-w-0 items-start gap-2.5">
                      <CircleCheck
                        className="mt-0.5 size-4 shrink-0 text-status-success"
                        aria-hidden
                      />
                      <div className="min-w-0 space-y-1">
                        <div className="text-sm font-medium">已从备份恢复配置</div>
                        <div
                          className="break-all text-muted-foreground"
                          data-testid="restore-result-source"
                        >
                          来源：{restoreResult.sourceLabel} · 方式：
                          {RESTORE_MODE_LABEL[restoreResult.mode]}
                        </div>
                        <div className="text-muted-foreground" data-testid="restore-result-summary">
                          当前配置：{restoreResult.summary.profileCount} 个配置 ·{" "}
                          {restoreResult.summary.routingRuleCount} 条路由规则 ·{" "}
                          {restoreResult.summary.processRuleCount} 条进程规则
                        </div>
                        <div
                          className="break-all text-muted-foreground"
                          data-testid="restore-result-snapshot"
                        >
                          恢复前快照：{restoreResult.snapshot.fileName}（
                          {formatDateTime(restoreResult.snapshot.createdAtMs)}，
                          {formatBytes(restoreResult.snapshot.sizeBytes)}）
                        </div>
                        <div className="text-muted-foreground">
                          完成时间：{formatDateTime(restoreResult.restoredAtMs)} · 运行配置
                          {restoreResult.runtimeConfigChanged ? "已更新" : "未变化"}
                        </div>
                      </div>
                    </div>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label="关闭配置恢复结果"
                      data-testid="close-restore-result"
                      onClick={() => {
                        setRestoreResult(null);
                        setRestartError(null);
                        setRestarted(false);
                      }}
                    >
                      <X className="size-3.5" aria-hidden />
                    </Button>
                  </div>

                  {restoreResult.warnings.length > 0 && (
                    <ul
                      data-testid="restore-result-warnings"
                      className="list-disc space-y-1 rounded-md border border-status-warning/30 bg-status-warning/5 p-3 pl-6 leading-relaxed text-muted-foreground"
                    >
                      {restoreResult.warnings.map((warning, index) => (
                        <li key={index} className="break-words">
                          {warning}
                        </li>
                      ))}
                    </ul>
                  )}

                  {restoreResult.restartRequired && !restarted && (
                    <div
                      data-testid="restore-restart-hint"
                      className="flex flex-wrap items-center gap-2 rounded-md border border-status-warning/35 bg-status-warning/5 p-2.5"
                    >
                      <span className="min-w-0 flex-1 leading-relaxed text-muted-foreground">
                        核心正在运行且运行配置已变化；恢复不会自动重启核心，请重启核心后使新配置生效。
                      </span>
                      <Button
                        variant="outline"
                        size="sm"
                        aria-label="重启核心"
                        data-testid="restart-core-after-restore"
                        disabled={restarting || stopCore.isPending || startCore.isPending}
                        onClick={() => void handleRestartCore()}
                      >
                        {restarting ? (
                          <LoaderCircle className="animate-spin" aria-hidden />
                        ) : (
                          <RefreshCw aria-hidden />
                        )}
                        {restarting ? "正在重启…" : "重启核心"}
                      </Button>
                    </div>
                  )}

                  {restoreResult.runtimeConfigChanged && !restoreResult.restartRequired && (
                    <p
                      data-testid="restore-runtime-hint"
                      className="rounded-md border border-border bg-background/70 p-2.5 leading-relaxed text-muted-foreground"
                    >
                      运行配置已更新；核心当前未运行，下次启动核心时生效。
                    </p>
                  )}

                  {restarted && (
                    <p
                      role="status"
                      data-testid="restore-restarted-hint"
                      className="rounded-md border border-status-success/35 bg-background/70 p-2.5 leading-relaxed text-status-success"
                    >
                      已重启核心，恢复后的运行配置已生效。
                    </p>
                  )}

                  {restartError && (
                    <ErrorBanner title="重启核心失败" message={restartError} testId="restart-core-error" />
                  )}
                </div>
              )}
            </section>

            <div className="h-px bg-border" aria-hidden />

            {/* 4. 重置应用数据 */}
            <section
              className="space-y-3 rounded-lg border border-status-danger/30 p-3.5"
              data-testid="reset-block"
            >
              <div className="space-y-1">
                <h3 className="flex items-center gap-2 text-sm font-medium text-status-danger">
                  <Eraser className="size-4" aria-hidden />
                  重置应用数据
                </h3>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  危险操作：两级重置都会先停止核心（顺序：清理 TUN 覆写段 → 按原始快照条件恢复系统代理 →
                  停止核心），不会自动重新启动核心或重新启用系统代理 / TUN。
                </p>
              </div>

              {/* 4.1 清空配置数据 */}
              <div className="space-y-2.5 rounded-lg border border-border bg-background/70 p-3">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="min-w-0 space-y-1">
                    <div className="text-sm font-medium">清空配置数据</div>
                    <p className="text-xs leading-relaxed text-muted-foreground">
                      清空全部配置、原文、订阅凭据、路由规则、进程规则、白名单设置与
                      override.yaml，并应用已校验的最小运行配置；保留本地配置版本（含重置前快照
                      pre_reset）、运行配置备份、核心日志与缓存、内置 GeoData。
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    className="border-status-danger/40 text-status-danger hover:bg-status-danger/10 hover:text-status-danger"
                    aria-label="清空配置数据"
                    data-testid="open-reset-config"
                    disabled={actionBusy || resetPanel === "config"}
                    onClick={() => handleOpenReset("config")}
                  >
                    <Eraser aria-hidden />
                    清空配置数据
                  </Button>
                </div>

                {resetPanel === "config" && (
                  <div
                    data-testid="reset-config-confirm-panel"
                    className="space-y-2.5 rounded-lg border border-status-danger/35 bg-status-danger/5 p-3 text-xs"
                  >
                    <div className="text-sm font-medium text-foreground">确认清空配置数据？</div>
                    <ul className="list-disc space-y-1 pl-5 leading-relaxed text-muted-foreground">
                      <li>将先停止核心并按条件恢复系统代理，随后创建重置前快照（pre_reset）。</li>
                      <li>
                        配置、原文、凭据、路由规则、进程规则、白名单设置与 override.yaml
                        将被清空，并写入最小运行配置（复用当前 Controller Secret）。
                      </li>
                      <li>本地配置版本、运行配置备份、核心日志与缓存保留；核心不会自动重新启动。</li>
                    </ul>
                    <div className="flex flex-wrap items-center gap-2">
                      <Button
                        variant="destructive"
                        size="sm"
                        aria-label="确认清空配置数据"
                        data-testid="confirm-reset-config"
                        disabled={actionBusy}
                        onClick={() => handleConfirmReset("config")}
                      >
                        {reset.isPending && reset.variables === "config" ? (
                          <LoaderCircle className="animate-spin" aria-hidden />
                        ) : (
                          <Eraser aria-hidden />
                        )}
                        {reset.isPending && reset.variables === "config"
                          ? "正在清空…"
                          : "确认清空配置数据"}
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        aria-label="取消清空配置数据"
                        data-testid="cancel-reset-config"
                        disabled={actionBusy}
                        onClick={handleCloseResetPanel}
                      >
                        取消
                      </Button>
                    </div>
                  </div>
                )}
              </div>

              {/* 4.2 清空全部应用数据 */}
              <div className="space-y-2.5 rounded-lg border border-status-danger/30 bg-background/70 p-3">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="min-w-0 space-y-1">
                    <div className="text-sm font-medium">清空全部应用数据</div>
                    <p className="text-xs leading-relaxed text-muted-foreground">
                      同样先停止核心并按条件恢复系统代理；<span className="font-medium text-status-danger">不创建快照</span>
                      ；清空配置数据并删除本地配置版本（backups/）、运行配置备份、核心日志、缓存与系统代理状态文件；生成全新
                      Controller Secret 的最小运行配置（保留内置 GeoIP / GeoSite）。不可恢复。
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    className="border-status-danger/40 text-status-danger hover:bg-status-danger/10 hover:text-status-danger"
                    aria-label="清空全部应用数据"
                    data-testid="open-reset-all"
                    disabled={actionBusy || resetPanel === "all"}
                    onClick={() => handleOpenReset("all")}
                  >
                    <Trash2 aria-hidden />
                    清空全部应用数据
                  </Button>
                </div>

                {resetPanel === "all" && (
                  <div
                    data-testid="reset-all-confirm-panel"
                    className="space-y-2.5 rounded-lg border border-status-danger/35 bg-status-danger/5 p-3 text-xs"
                  >
                    <div className="text-sm font-medium text-status-danger">确认清空全部应用数据？</div>
                    <ul className="list-disc space-y-1 pl-5 leading-relaxed text-muted-foreground">
                      <li>将先停止核心并按条件恢复系统代理；不创建快照。</li>
                      <li>
                        配置、原文、凭据、规则、设置、override.yaml
                        以及本地配置版本、运行配置备份、核心日志、缓存全部删除，且不可恢复；如需保留请先导出备份。
                      </li>
                      <li>之后生成全新 Controller Secret 的最小运行配置，核心不会自动重新启动。</li>
                    </ul>
                    <label className="flex items-start gap-2 rounded-md border border-status-danger/30 bg-background/70 p-2.5 leading-relaxed text-foreground/90">
                      <input
                        type="checkbox"
                        className="mt-0.5 accent-status-danger"
                        checked={resetAllAck}
                        disabled={reset.isPending}
                        aria-label="我已知悉清空全部应用数据不可恢复"
                        data-testid="reset-all-ack"
                        onChange={(event) => setResetAllAck(event.target.checked)}
                      />
                      <span>
                        我已知悉：清空全部应用数据不会创建快照，本地配置版本、运行配置备份、核心日志与缓存都会被删除且不可恢复。
                      </span>
                    </label>
                    <div className="flex flex-wrap items-center gap-2">
                      <Button
                        variant="destructive"
                        size="sm"
                        aria-label="确认清空全部数据"
                        data-testid="confirm-reset-all-data"
                        disabled={actionBusy || !resetAllAck}
                        onClick={() => handleConfirmReset("all")}
                      >
                        {reset.isPending && reset.variables === "all" ? (
                          <LoaderCircle className="animate-spin" aria-hidden />
                        ) : (
                          <Trash2 aria-hidden />
                        )}
                        {reset.isPending && reset.variables === "all"
                          ? "正在清空…"
                          : "确认清空全部数据"}
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        aria-label="取消清空全部应用数据"
                        data-testid="cancel-reset-all-data"
                        disabled={actionBusy}
                        onClick={handleCloseResetPanel}
                      >
                        取消
                      </Button>
                    </div>
                  </div>
                )}
              </div>

              {reset.isError && (
                <ErrorBanner
                  title="重置应用数据失败"
                  message={getErrorMessage(reset.error)}
                  testId="reset-error"
                />
              )}

              {resetResult && (
                <div
                  data-testid="reset-result-panel"
                  className="space-y-2.5 rounded-lg border border-status-success/35 bg-status-success/5 p-3 text-xs"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex min-w-0 items-start gap-2.5">
                      <CircleCheck
                        className="mt-0.5 size-4 shrink-0 text-status-success"
                        aria-hidden
                      />
                      <div className="min-w-0 space-y-1">
                        <div
                          className="text-sm font-medium"
                          data-testid="reset-result-scope"
                        >
                          {resetResult.scope === "config"
                            ? "已清空配置数据"
                            : "已清空全部应用数据"}
                        </div>
                        <div className="text-muted-foreground" data-testid="reset-result-core">
                          核心：{resetResult.coreStopped ? "重置前正在运行，已停止" : "重置前未运行"}
                          ；系统代理已按条件恢复（不重新启用）。
                        </div>
                        <div
                          className="break-all text-muted-foreground"
                          data-testid="reset-result-snapshot"
                        >
                          {resetResult.snapshot
                            ? `重置前快照：${resetResult.snapshot.fileName}（${formatDateTime(resetResult.snapshot.createdAtMs)}）`
                            : "未创建快照（本地配置版本已随全部应用数据清除）"}
                        </div>
                        <div className="text-muted-foreground">
                          完成时间：{formatDateTime(resetResult.completedAtMs)} · 当前配置：
                          {resetResult.state.currentSummary.profileCount} 个配置 ·{" "}
                          {resetResult.state.currentSummary.routingRuleCount} 条路由规则 ·{" "}
                          {resetResult.state.currentSummary.processRuleCount} 条进程规则
                        </div>
                      </div>
                    </div>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label="关闭重置结果"
                      data-testid="close-reset-result"
                      onClick={() => setResetResult(null)}
                    >
                      <X className="size-3.5" aria-hidden />
                    </Button>
                  </div>

                  {resetResult.warnings.length > 0 && (
                    <ul
                      data-testid="reset-result-warnings"
                      className="list-disc space-y-1 rounded-md border border-status-warning/30 bg-status-warning/5 p-3 pl-6 leading-relaxed text-muted-foreground"
                    >
                      {resetResult.warnings.map((warning, index) => (
                        <li key={index} className="break-words">
                          {warning}
                        </li>
                      ))}
                    </ul>
                  )}

                  <p className="leading-relaxed text-muted-foreground">
                    核心已停止，不会自动重新启动；如需代理请手动启动核心并重新启用系统代理 / TUN。
                  </p>
                </div>
              )}
            </section>

            <div className="h-px bg-border" aria-hidden />

            {/* 5. 诊断信息导出 */}
            <section className="space-y-2.5" data-testid="diagnostics-block">
              <div className="space-y-1">
                <h3 className="flex items-center gap-2 text-sm font-medium">
                  <Info className="size-4 text-muted-foreground" aria-hidden />
                  诊断信息导出
                </h3>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  只读汇总应用 / 核心 / 端口与运行时 / 系统代理 / TUN / DNS 摘要 / 规则与配置统计 / 基础设置与托盘状态，以及最近 100 条核心日志与最近 10 条崩溃 / 稳定性摘要，生成纯文本诊断报告；自动脱敏（用户目录显示为 %USERPROFILE%），不包含订阅 URL、凭据、Controller Secret、配置与规则原文，也不落盘。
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
