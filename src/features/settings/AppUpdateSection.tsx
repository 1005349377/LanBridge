import { useEffect, useState } from "react";
import {
  ArrowDownToLine,
  CircleAlert,
  CircleCheck,
  CloudDownload,
  Download,
  Info,
  LoaderCircle,
  RefreshCw,
  RotateCcw,
  Save,
  ShieldCheck,
  Sparkles,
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
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import {
  useCheckUpdates,
  useDownloadAppUpdate,
  useDownloadCoreUpdate,
  useInstallAppUpdate,
  useSaveUpdateSettings,
  useUpdateState,
} from "@/hooks/use-update";
import {
  DEFAULT_UPDATE_ENDPOINT,
  type AppUpdateState,
  type CoreUpdateState,
  type UpdatePhase,
  type UpdateProgress,
} from "@/types/update";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatDateTime } from "@/utils/format";

type Tone = "success" | "warning" | "danger" | "neutral" | "info";

const TONE_CLASS: Record<Tone, string> = {
  success: "border-status-success/35 bg-status-success/10 text-status-success",
  warning: "border-status-warning/35 bg-status-warning/10 text-status-warning",
  danger: "border-status-danger/35 bg-status-danger/10 text-status-danger",
  neutral: "border-border bg-muted/40 text-muted-foreground",
  info: "border-status-info/35 bg-status-info/10 text-status-info",
};

function isBusyPhase(phase: UpdatePhase): boolean {
  return phase === "checking" || phase === "downloading" || phase === "verifying" || phase === "installing";
}

function summarizeApp(app: AppUpdateState): { tone: Tone; label: string } {
  switch (app.phase) {
    case "checking":
      return { tone: "info", label: "正在检查更新" };
    case "available":
      return { tone: "warning", label: "发现新版本" };
    case "downloading":
      return { tone: "info", label: "正在下载更新" };
    case "verifying":
      return { tone: "info", label: "正在校验更新" };
    case "ready":
      return { tone: "success", label: "更新就绪待安装" };
    case "installing":
      return { tone: "info", label: "正在安装更新" };
    case "up_to_date":
      return { tone: "success", label: "已是最新版本" };
    case "error":
      return { tone: "danger", label: "检查 / 更新失败" };
    default:
      return { tone: "neutral", label: "尚未检查" };
  }
}

function summarizeCore(core: CoreUpdateState): { tone: Tone; label: string } {
  switch (core.phase) {
    case "available":
      return { tone: "warning", label: "发现核心更新" };
    case "downloading":
      return { tone: "info", label: "正在下载核心" };
    case "verifying":
      return { tone: "info", label: "正在校验核心" };
    case "installing":
      return { tone: "info", label: "正在替换核心" };
    case "updated":
      return { tone: "success", label: "核心已更新" };
    case "up_to_date":
      return { tone: "success", label: "核心已是最新" };
    case "error":
      return { tone: "danger", label: "核心更新失败" };
    default:
      return { tone: "neutral", label: "尚未检查" };
  }
}

/** 校验更新端点：必须为 HTTPS；本机回环地址允许 HTTP（与后端校验规则一致） */
function validateEndpointDraft(value: string): string | null {
  const trimmed = value.trim();
  if (!trimmed) return "更新端点不能为空";
  let url: URL;
  try {
    url = new URL(trimmed);
  } catch {
    return "更新端点格式无效（需要完整的 http(s) 地址）";
  }
  if (url.protocol === "https:") return null;
  if (url.protocol === "http:") {
    const host = url.hostname.toLowerCase();
    if (host === "localhost" || host === "127.0.0.1" || host === "::1" || host === "[::1]") {
      return null;
    }
    return "更新端点必须使用 HTTPS（仅本机回环地址允许 HTTP）";
  }
  return "更新端点仅支持 HTTPS";
}

/** 设置页「应用与核心更新」区块（P5-003）：签名清单检查、下载校验、安装重启与核心镜像回退更新 */
export function AppUpdateSection() {
  const query = useUpdateState();
  const save = useSaveUpdateSettings();
  const check = useCheckUpdates();
  const downloadApp = useDownloadAppUpdate();
  const installApp = useInstallAppUpdate();
  const downloadCore = useDownloadCoreUpdate();

  const data = query.data;
  const [endpointDraft, setEndpointDraft] = useState("");
  const [autoCheckDraft, setAutoCheckDraft] = useState(false);
  const [draftTouched, setDraftTouched] = useState(false);

  // 后端状态首次加载 / 保存后同步草稿（用户正在编辑时不覆盖）
  useEffect(() => {
    if (!data || draftTouched) return;
    setEndpointDraft(data.settings.endpoint);
    setAutoCheckDraft(data.settings.autoCheck);
  }, [data, draftTouched]);

  const app = data?.app;
  const core = data?.core;
  const appSummary = app ? summarizeApp(app) : null;
  const coreSummary = core ? summarizeCore(core) : null;

  const endpointError = validateEndpointDraft(endpointDraft);
  const dirty =
    data != null &&
    (endpointDraft.trim() !== data.settings.endpoint ||
      autoCheckDraft !== data.settings.autoCheck);
  const saving = save.isPending;
  const busy =
    saving ||
    (app ? isBusyPhase(app.phase) : false) ||
    (core ? isBusyPhase(core.phase) : false);
  const mutationError = check.error ?? downloadApp.error ?? installApp.error ?? downloadCore.error;

  const handleSave = () => {
    if (endpointError || !dirty || busy) return;
    save.mutate(
      { endpoint: endpointDraft.trim(), autoCheck: autoCheckDraft },
      {
        onSuccess: (state) => {
          setDraftTouched(false);
          setEndpointDraft(state.settings.endpoint);
          setAutoCheckDraft(state.settings.autoCheck);
        },
      },
    );
  };

  const handleCheck = () => {
    if (busy) return;
    save.reset();
    check.mutate();
  };

  const resetEndpoint = () => {
    setEndpointDraft(DEFAULT_UPDATE_ENDPOINT);
    setDraftTouched(true);
  };

  const canDownloadApp =
    app?.phase === "available" && !busy && app.available != null && !downloadApp.isPending;
  const canInstallApp = app?.phase === "ready" && !busy && !installApp.isPending;
  const canDownloadCore =
    core?.phase === "available" && !busy && core.available != null && !downloadCore.isPending;

  return (
    <Card data-testid="app-update-section">
      <CardHeader>
        <div className="flex items-start justify-between gap-2">
          <div className="space-y-1.5">
            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
              <CloudDownload className="size-4 text-primary" aria-hidden />
              应用与核心更新
              {app && appSummary && core && coreSummary && (
                <>
                  <Badge
                    variant={
                      appSummary.tone === "success"
                        ? "default"
                        : appSummary.tone === "neutral"
                          ? "secondary"
                          : "outline"
                    }
                    className="text-[10px]"
                    data-testid="app-update-badge"
                  >
                    应用：{appSummary.label}
                  </Badge>
                  <Badge variant="secondary" className="text-[10px]" data-testid="core-update-badge">
                    核心：{coreSummary.label}
                  </Badge>
                </>
              )}
            </CardTitle>
            <CardDescription>
              更新清单与更新包均须通过内置公钥的 Minisign 签名校验；安装包与核心另外校验 SHA-256
              与大小，校验失败绝不会被执行或替换。应用更新由 NSIS
              安装程序完成（退出前恢复系统代理与停止核心，安装后自动重启）；核心更新按清单镜像顺序回退下载，替换失败自动回滚原核心。
            </CardDescription>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label="刷新更新状态"
            disabled={busy || query.isFetching}
            onClick={() => void query.refetch()}
          >
            <RefreshCw className={cn("size-3.5", query.isFetching && "animate-spin")} />
          </Button>
        </div>
      </CardHeader>

      <CardContent className="space-y-4 text-sm">
        {query.isPending && (
          <div className="space-y-4" aria-busy="true" aria-label="正在读取更新状态">
            <div className="flex items-center justify-between gap-3">
              <Skeleton className="h-8 w-44" />
              <Skeleton className="h-8 w-40" />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              <Skeleton className="h-10 w-full" />
              <Skeleton className="h-10 w-full" />
            </div>
            <Skeleton className="h-24 w-full" />
          </div>
        )}

        {query.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取更新状态</div>
                <p className="break-words text-muted-foreground">
                  {getErrorMessage(
                    query.error,
                    "未获取到 IPC 响应，请通过 pnpm tauri dev 或已安装应用启动。",
                  )}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                aria-label="重新读取更新状态"
                disabled={query.isFetching}
                onClick={() => void query.refetch()}
              >
                <RefreshCw className={cn("size-3.5", query.isFetching && "animate-spin")} />
                重新读取
              </Button>
            </div>
          </div>
        )}

        {data && app && core && appSummary && coreSummary && (
          <>
            {/* 更新源设置 */}
            <section
              aria-label="更新源设置"
              data-testid="update-settings-block"
              className="space-y-3 rounded-lg border border-border p-3.5"
            >
              <div className="space-y-1">
                <div className="font-medium">更新源</div>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  更新端点指向签名清单 <span className="font-mono text-foreground/90">latest.json</span>
                  （签名位于同地址追加 <span className="font-mono text-foreground/90">.sig</span>
                  ）。仅支持 HTTPS；本机回环地址允许 HTTP 以便本地验收。默认指向项目 GitHub
                  Release 的 <span className="font-mono text-foreground/90">latest.json</span>。
                </p>
              </div>
              <div className="space-y-2">
                <label
                  htmlFor="update-endpoint-input"
                  className="block text-xs font-medium text-foreground/90"
                >
                  更新端点（清单地址）
                </label>
                <div className="flex flex-wrap items-center gap-2">
                  <Input
                    id="update-endpoint-input"
                    data-testid="update-endpoint-input"
                    className="min-w-0 flex-1 font-mono text-xs"
                    value={endpointDraft}
                    spellCheck={false}
                    autoComplete="off"
                    placeholder={DEFAULT_UPDATE_ENDPOINT}
                    disabled={saving || busy}
                    onChange={(event) => {
                      setEndpointDraft(event.target.value);
                      setDraftTouched(true);
                    }}
                    aria-invalid={endpointError != null}
                  />
                  <Button
                    variant="ghost"
                    size="sm"
                    data-testid="update-reset-endpoint"
                    disabled={saving || busy || endpointDraft === DEFAULT_UPDATE_ENDPOINT}
                    onClick={resetEndpoint}
                    title="恢复默认更新端点"
                  >
                    <RotateCcw aria-hidden />
                    恢复默认
                  </Button>
                </div>
                {endpointError && (
                  <p
                    data-testid="update-endpoint-error"
                    className="text-xs leading-relaxed text-status-danger"
                  >
                    {endpointError}
                  </p>
                )}
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-foreground/90">
                    <input
                      type="checkbox"
                      data-testid="update-auto-check"
                      className="size-4 accent-primary"
                      checked={autoCheckDraft}
                      disabled={saving || busy}
                      onChange={(event) => {
                        setAutoCheckDraft(event.target.checked);
                        setDraftTouched(true);
                      }}
                    />
                    启动后延迟自动检查一次更新（默认关闭）
                  </label>
                  <Button
                    size="sm"
                    data-testid="update-save-settings"
                    disabled={!dirty || endpointError != null || saving || busy}
                    onClick={handleSave}
                  >
                    {saving ? (
                      <LoaderCircle className="animate-spin" aria-hidden />
                    ) : (
                      <Save aria-hidden />
                    )}
                    {saving ? "正在保存…" : "保存更新源设置"}
                  </Button>
                </div>
                {save.isSuccess && !dirty && (
                  <p
                    data-testid="update-settings-saved"
                    className="text-xs text-status-success"
                  >
                    更新源设置已保存{data.app.autoCheck ? "（已开启启动自动检查）" : ""}
                  </p>
                )}
                {save.isError && (
                  <p
                    role="alert"
                    data-testid="update-settings-error"
                    className="break-words text-xs text-status-danger"
                  >
                    保存更新设置失败：{getErrorMessage(save.error)}
                  </p>
                )}
              </div>
            </section>

            {/* 检查更新 */}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="space-y-0.5 text-xs text-muted-foreground">
                <div>
                  当前应用版本{" "}
                  <span className="font-mono text-foreground/90">v{app.currentVersion}</span>
                  {" · "}
                  最近检查：
                  <span data-testid="update-last-checked">
                    {app.lastCheckedAtMs != null
                      ? formatDateTime(app.lastCheckedAtMs)
                      : "尚未检查"}
                  </span>
                </div>
              </div>
              <Button
                variant="outline"
                size="sm"
                data-testid="check-updates-button"
                disabled={busy}
                onClick={handleCheck}
              >
                {check.isPending || app.phase === "checking" ? (
                  <LoaderCircle className="animate-spin" aria-hidden />
                ) : (
                  <RefreshCw aria-hidden />
                )}
                {app.phase === "checking" ? "正在检查…" : "检查更新"}
              </Button>
            </div>

            {mutationError && (
              <div
                role="alert"
                data-testid="update-action-error"
                className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3 text-xs"
              >
                <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                <div className="min-w-0 space-y-1">
                  <div className="font-medium text-foreground">更新操作未执行</div>
                  <p className="break-words leading-relaxed text-muted-foreground">
                    {getErrorMessage(mutationError)}
                  </p>
                </div>
              </div>
            )}

            {/* 应用更新 */}
            <section
              aria-label="应用更新"
              data-testid="app-update-block"
              className="space-y-3 rounded-lg border border-border p-3.5"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Download className="size-4 text-primary" aria-hidden />
                  <span className="font-medium">应用更新（NSIS 安装包）</span>
                </div>
                <span
                  data-testid="app-update-phase"
                  className={cn(
                    "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium",
                    TONE_CLASS[appSummary.tone],
                  )}
                >
                  {appSummary.tone === "success" ? (
                    <CircleCheck className="size-3.5" aria-hidden />
                  ) : appSummary.tone === "danger" ? (
                    <CircleAlert className="size-3.5" aria-hidden />
                  ) : appSummary.tone === "warning" ? (
                    <Sparkles className="size-3.5" aria-hidden />
                  ) : appSummary.tone === "info" ? (
                    <LoaderCircle
                      className={cn("size-3.5", busy && "animate-spin")}
                      aria-hidden
                    />
                  ) : (
                    <Info className="size-3.5" aria-hidden />
                  )}
                  {appSummary.label}
                </span>
              </div>

              {app.phase === "idle" && (
                <p data-testid="app-update-message" className="text-xs text-muted-foreground">
                  点击「检查更新」获取签名清单并比较版本；不会自动下载或安装。
                </p>
              )}

              {app.phase === "checking" && (
                <p
                  data-testid="app-update-message"
                  className="flex items-center gap-2 text-xs text-muted-foreground"
                >
                  <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
                  正在获取并校验更新清单签名…
                </p>
              )}

              {app.phase === "up_to_date" && (
                <p
                  data-testid="app-update-message"
                  className="flex items-start gap-2 rounded-lg border border-status-success/30 bg-status-success/5 p-3 text-xs text-muted-foreground"
                >
                  <CircleCheck className="mt-0.5 size-4 shrink-0 text-status-success" aria-hidden />
                  <span className="break-words">{app.message ?? "当前已是最新版本"}</span>
                </p>
              )}

              {app.phase === "available" && app.available && (
                <div
                  data-testid="app-update-available"
                  className="space-y-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-3"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="space-y-0.5">
                      <div className="font-medium">
                        发现新版本{" "}
                        <span className="font-mono" data-testid="app-update-available-version">
                          v{app.available.version}
                        </span>
                        <span className="ml-2 text-xs font-normal text-muted-foreground">
                          当前 v{app.currentVersion}
                        </span>
                      </div>
                      {app.available.pubDate && (
                        <div className="text-xs text-muted-foreground">
                          发布时间：{app.available.pubDate}
                        </div>
                      )}
                    </div>
                    <Button
                      size="sm"
                      data-testid="download-app-update-button"
                      disabled={!canDownloadApp}
                      onClick={() => downloadApp.mutate()}
                    >
                      {downloadApp.isPending ? (
                        <LoaderCircle className="animate-spin" aria-hidden />
                      ) : (
                        <ArrowDownToLine aria-hidden />
                      )}
                      下载更新包
                    </Button>
                  </div>
                  {app.available.notes && (
                    <p className="break-words whitespace-pre-line rounded-md bg-background/60 p-2.5 text-xs leading-relaxed text-foreground/85">
                      {app.available.notes}
                    </p>
                  )}
                  <dl className="grid gap-2 text-xs sm:grid-cols-2">
                    <div className="min-w-0 space-y-0.5">
                      <dt className="text-muted-foreground">安装包文件</dt>
                      <dd className="break-all font-mono text-foreground/90">
                        {app.available.fileName}
                      </dd>
                    </div>
                    <div className="min-w-0 space-y-0.5">
                      <dt className="text-muted-foreground">大小 / 签名状态</dt>
                      <dd className="text-foreground/90">
                        {app.available.size != null ? formatBytes(app.available.size) : "未知"}
                        {" · "}
                        清单已验签
                      </dd>
                    </div>
                    <div className="min-w-0 space-y-0.5 sm:col-span-2">
                      <dt className="text-muted-foreground">清单声明 SHA-256</dt>
                      <dd className="break-all font-mono text-[11px] text-foreground/80">
                        {app.available.sha256}
                      </dd>
                    </div>
                  </dl>
                </div>
              )}

              {app.phase === "downloading" && app.progress && (
                <div className="space-y-2" data-testid="app-update-downloading">
                  <p className="flex items-center gap-2 text-xs text-muted-foreground">
                    <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
                    {app.message ?? `正在下载 v${app.available?.version ?? ""}…`}
                  </p>
                  <ProgressBar progress={app.progress} testId="app-update-progress" />
                </div>
              )}

              {app.phase === "verifying" && (
                <p
                  data-testid="app-update-message"
                  className="flex items-center gap-2 text-xs text-muted-foreground"
                >
                  <ShieldCheck className="size-3.5 text-status-info" aria-hidden />
                  {app.message ?? "正在校验更新包签名与完整性…"}
                </p>
              )}

              {app.phase === "ready" && app.available && (
                <div
                  data-testid="app-update-ready"
                  className="space-y-3 rounded-lg border border-status-success/35 bg-status-success/5 p-3"
                >
                  <div className="flex items-start gap-2.5">
                    <ShieldCheck
                      className="mt-0.5 size-4 shrink-0 text-status-success"
                      aria-hidden
                    />
                    <div className="min-w-0 space-y-1 text-xs">
                      <div className="font-medium text-foreground">
                        v{app.available.version} 更新包已下载并通过 SHA-256 与签名校验
                      </div>
                      <p className="leading-relaxed text-muted-foreground">
                        {app.message ?? "可立即安装并重启"}。安装时将退出当前应用（自动停止核心、恢复系统代理并清理
                        TUN 覆写），由安装程序完成替换后自动启动新版本；用户数据与开机启动设置会保留。
                      </p>
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      size="sm"
                      data-testid="install-app-update-button"
                      disabled={!canInstallApp}
                      onClick={() => installApp.mutate()}
                    >
                      {installApp.isPending ? (
                        <LoaderCircle className="animate-spin" aria-hidden />
                      ) : (
                        <Sparkles aria-hidden />
                      )}
                      立即安装并重启
                    </Button>
                    <span className="text-[11px] text-muted-foreground">
                      执行前会再次校验文件 SHA-256 与签名
                    </span>
                  </div>
                </div>
              )}

              {app.phase === "installing" && (
                <p
                  data-testid="app-update-message"
                  className="flex items-center gap-2 rounded-lg border border-status-info/30 bg-status-info/5 p-3 text-xs text-muted-foreground"
                >
                  <LoaderCircle className="size-3.5 animate-spin text-status-info" aria-hidden />
                  {app.message ?? "正在启动安装程序…"}
                </p>
              )}

              {app.phase === "error" && (
                <div
                  role="alert"
                  data-testid="app-update-error"
                  className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3 text-xs"
                >
                  <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                  <div className="min-w-0 space-y-1">
                    <div className="font-medium text-foreground">应用更新失败（当前版本未改变）</div>
                    <p className="break-words leading-relaxed text-muted-foreground">
                      {app.error ?? "未知错误"}
                    </p>
                  </div>
                </div>
              )}

              {app.phase !== "idle" &&
                app.phase !== "checking" &&
                app.phase !== "up_to_date" &&
                app.phase !== "available" &&
                app.phase !== "downloading" &&
                app.phase !== "verifying" &&
                app.phase !== "ready" &&
                app.phase !== "installing" &&
                app.phase !== "error" &&
                app.message && (
                  <p data-testid="app-update-message" className="text-xs text-muted-foreground">
                    {app.message}
                  </p>
                )}
            </section>

            {/* 核心更新 */}
            <section
              aria-label="核心更新"
              data-testid="core-update-block"
              className="space-y-3 rounded-lg border border-border p-3.5"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <ShieldCheck className="size-4 text-primary" aria-hidden />
                  <span className="font-medium">Mihomo 核心更新</span>
                </div>
                <span
                  data-testid="core-update-phase"
                  className={cn(
                    "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium",
                    TONE_CLASS[coreSummary.tone],
                  )}
                >
                  {coreSummary.tone === "success" ? (
                    <CircleCheck className="size-3.5" aria-hidden />
                  ) : coreSummary.tone === "danger" ? (
                    <CircleAlert className="size-3.5" aria-hidden />
                  ) : coreSummary.tone === "warning" ? (
                    <Sparkles className="size-3.5" aria-hidden />
                  ) : coreSummary.tone === "info" ? (
                    <LoaderCircle
                      className={cn("size-3.5", busy && "animate-spin")}
                      aria-hidden
                    />
                  ) : (
                    <Info className="size-3.5" aria-hidden />
                  )}
                  {coreSummary.label}
                </span>
              </div>

              <dl className="grid gap-2 rounded-lg bg-muted/25 p-3 text-xs sm:grid-cols-2">
                <div className="min-w-0 space-y-0.5">
                  <dt className="text-muted-foreground">当前核心版本</dt>
                  <dd
                    data-testid="core-installed-version"
                    className="font-mono text-foreground/90"
                  >
                    {core.installedVersion ?? "未检测到"}
                    {core.installedVersion != null && core.expectedVersion !== core.installedVersion && (
                      <span className="ml-1.5 font-sans text-muted-foreground">
                        （期望 {core.expectedVersion}）
                      </span>
                    )}
                  </dd>
                </div>
                <div className="min-w-0 space-y-0.5">
                  <dt className="text-muted-foreground">当前核心 SHA-256</dt>
                  <dd
                    data-testid="core-installed-sha256"
                    className="break-all font-mono text-[11px] text-foreground/85"
                  >
                    {core.installedSha256 ?? "—"}
                  </dd>
                </div>
              </dl>

              {core.phase === "idle" && (
                <p data-testid="core-update-message" className="text-xs text-muted-foreground">
                  检查更新时同步比较清单中的核心版本与 SHA-256；仅当哈希不同才提供核心更新。
                </p>
              )}

              {core.phase === "up_to_date" && core.message && (
                <p
                  data-testid="core-update-message"
                  className="flex items-start gap-2 rounded-lg border border-status-success/25 bg-status-success/5 p-3 text-xs text-muted-foreground"
                >
                  <CircleCheck className="mt-0.5 size-4 shrink-0 text-status-success" aria-hidden />
                  <span className="break-words">{core.message}</span>
                </p>
              )}

              {core.phase === "available" && core.available && (
                <div
                  data-testid="core-update-available"
                  className="space-y-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-3"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="space-y-0.5">
                      <div className="font-medium">
                        发现核心更新{" "}
                        <span className="font-mono" data-testid="core-update-available-version">
                          {core.available.version}
                        </span>
                      </div>
                      <div className="text-xs text-muted-foreground">
                        {core.available.size != null
                          ? `大小 ${formatBytes(core.available.size)} · `
                          : ""}
                        镜像 {core.available.mirrorCount} 个（按顺序回退）· SHA-256 已随清单验签
                      </div>
                    </div>
                    <Button
                      size="sm"
                      data-testid="download-core-update-button"
                      disabled={!canDownloadCore}
                      onClick={() => downloadCore.mutate()}
                    >
                      {downloadCore.isPending ? (
                        <LoaderCircle className="animate-spin" aria-hidden />
                      ) : (
                        <ArrowDownToLine aria-hidden />
                      )}
                      下载并更新核心
                    </Button>
                  </div>
                  {core.available.notes && (
                    <p className="break-words whitespace-pre-line rounded-md bg-background/60 p-2.5 text-xs leading-relaxed text-foreground/85">
                      {core.available.notes}
                    </p>
                  )}
                  <p className="text-[11px] leading-relaxed text-muted-foreground">
                    更新前会先停止正在运行的核心（按条件恢复系统代理并清理 TUN 配置）；候选核心通过
                    SHA-256 与 -v 版本探测后才会替换，替换后再次校验，失败自动回滚原核心并尽力恢复核心运行。更新成功后会重新启动核心。
                  </p>
                </div>
              )}

              {core.phase === "downloading" && core.progress && (
                <div className="space-y-2" data-testid="core-update-downloading">
                  <p className="flex items-center gap-2 text-xs text-muted-foreground">
                    <LoaderCircle className="size-3.5 animate-spin" aria-hidden />
                    {core.message ?? `正在下载核心 ${core.available?.version ?? ""}…`}
                  </p>
                  <ProgressBar progress={core.progress} testId="core-update-progress" />
                </div>
              )}

              {core.phase === "verifying" && (
                <p
                  data-testid="core-update-message"
                  className="flex items-center gap-2 text-xs text-muted-foreground"
                >
                  <ShieldCheck className="size-3.5 text-status-info" aria-hidden />
                  {core.message ?? "正在校验候选核心…"}
                </p>
              )}

              {core.phase === "installing" && (
                <p
                  data-testid="core-update-message"
                  className="flex items-center gap-2 text-xs text-muted-foreground"
                >
                  <LoaderCircle className="size-3.5 animate-spin text-status-info" aria-hidden />
                  {core.message ?? "正在替换核心文件…"}
                </p>
              )}

              {core.phase === "updated" && (
                <p
                  data-testid="core-update-message"
                  className="flex items-start gap-2 rounded-lg border border-status-success/35 bg-status-success/5 p-3 text-xs text-muted-foreground"
                >
                  <CircleCheck className="mt-0.5 size-4 shrink-0 text-status-success" aria-hidden />
                  <span className="break-words">{core.message ?? "核心已更新并通过校验"}</span>
                </p>
              )}

              {core.phase === "error" && (
                <div
                  role="alert"
                  data-testid="core-update-error"
                  className="flex items-start gap-2.5 rounded-lg border border-status-danger/30 bg-status-danger/5 p-3 text-xs"
                >
                  <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-danger" aria-hidden />
                  <div className="min-w-0 space-y-1">
                    <div className="font-medium text-foreground">核心更新失败（原核心保持不变）</div>
                    <p className="break-words leading-relaxed text-muted-foreground">
                      {core.error ?? "未知错误"}
                    </p>
                  </div>
                </div>
              )}
            </section>

            <p className="text-[11px] leading-relaxed text-muted-foreground">
              安全说明：更新清单必须通过内置公钥（Minisign / Tauri signer
              签名）验证后才会被解析；安装包与核心文件在执行或替换前分别校验 SHA-256、大小与签名；任何校验失败都会保留当前版本并提示原因。应用升级后随包核心重新作为基准，在线核心更新记录自动失效。
            </p>
          </>
        )}
      </CardContent>
    </Card>
  );
}

function ProgressBar({ progress, testId }: { progress: UpdateProgress; testId: string }) {
  const percent = progress.percent ?? 0;
  return (
    <div className="space-y-1.5" data-testid={testId}>
      <div
        className="h-2 w-full overflow-hidden rounded-full bg-muted"
        role="progressbar"
        aria-label="下载进度"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={progress.percent ?? undefined}
      >
        <div
          className="h-full rounded-full bg-primary transition-[width] duration-150"
          style={{ width: `${Math.max(percent, 2)}%` }}
        />
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <span data-testid={`${testId}-text`}>
          {progress.percent != null ? `${progress.percent}%` : "下载中"} ·{" "}
          {formatBytes(progress.downloadedBytes)}
          {progress.totalBytes != null ? ` / ${formatBytes(progress.totalBytes)}` : ""}
        </span>
        {progress.sourceIndex != null && progress.sourceTotal != null && (
          <span data-testid={`${testId}-source`}>
            镜像 {progress.sourceIndex}/{progress.sourceTotal}
          </span>
        )}
      </div>
    </div>
  );
}
