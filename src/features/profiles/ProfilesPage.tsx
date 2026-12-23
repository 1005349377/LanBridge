import { useRef, useState } from "react";
import type { ChangeEvent } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  Check,
  CircleAlert,
  CircleCheck,
  CloudDownload,
  FileText,
  History,
  Layers,
  LoaderCircle,
  Pencil,
  Play,
  RefreshCw,
  RotateCcw,
  Square,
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
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { PageHeader } from "@/components/common/PageHeader";
import {
  useConfigBackups,
  useDeleteProfile,
  useDisableProfile,
  useEnableProfile,
  useImportLocalProfile,
  useImportRemoteProfile,
  useProfiles,
  useRefreshProfile,
  useRenameProfile,
  useRestoreConfigBackup,
} from "@/hooks/use-profiles";
import type { ConfigBackupEntry, ProfileSourceType, ProfileSummary } from "@/types/profile";
import { cn } from "@/utils/cn";
import { getErrorMessage } from "@/utils/error";
import { formatBytes, formatDateTime } from "@/utils/format";

/** 与后端 `MAX_PROFILE_CONTENT_BYTES` 保持一致（5 MiB） */
const MAX_LOCAL_FILE_BYTES = 5 * 1024 * 1024;

const INTERVAL_OPTIONS: Array<{ value: number; label: string }> = [
  { value: 0, label: "关闭自动更新" },
  { value: 3600, label: "每 1 小时" },
  { value: 21600, label: "每 6 小时" },
  { value: 86400, label: "每 24 小时" },
];

const SOURCE_LABEL: Record<ProfileSourceType, string> = {
  local: "本地文件",
  remote: "远程订阅",
  merge: "合并配置",
};

type NoticeTone = "success" | "warning";
type Notify = (tone: NoticeTone, text: string) => void;

function formatAutoUpdate(intervalSecs: number): string {
  if (intervalSecs <= 0) return "关闭";
  if (intervalSecs % 86400 === 0) return `每 ${intervalSecs / 86400} 天`;
  if (intervalSecs % 3600 === 0) return `每 ${intervalSecs / 3600} 小时`;
  if (intervalSecs % 60 === 0) return `每 ${intervalSecs / 60} 分钟`;
  return `每 ${intervalSecs} 秒`;
}

function ErrorBanner({ message }: { message: string }) {
  return (
    <div
      role="alert"
      className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-2.5 py-2 text-xs text-status-warning"
    >
      <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
      <span className="min-w-0 break-words">{message}</span>
    </div>
  );
}

export function ProfilesPage() {
  const [notice, setNotice] = useState<{ tone: NoticeTone; text: string } | null>(null);
  const queryClient = useQueryClient();
  const profiles = useProfiles();
  const backups = useConfigBackups();
  const refreshing = profiles.isFetching || backups.isFetching;
  const notify: Notify = (tone, text) => setNotice({ tone, text });

  return (
    <>
      <PageHeader
        title="配置"
        description="导入本地 YAML 与远程订阅，管理自动更新与运行配置备份。运行配置由 Rust 侧三层合并且仅在真实 mihomo -t 校验通过后替换；所有数据来自 IPC，不展示模拟数据。"
        badge={<Badge variant="secondary">P2 · 配置导入与合并</Badge>}
        actions={
          <Button
            variant="outline"
            size="sm"
            onClick={() => void queryClient.invalidateQueries({ queryKey: ["profiles"] })}
            disabled={refreshing}
          >
            <RefreshCw className={cn(refreshing && "animate-spin")} aria-hidden />
            刷新
          </Button>
        }
      />

      {notice && (
        <div
          role="status"
          className={cn(
            "mb-6 flex items-start justify-between gap-3 rounded-lg border px-4 py-3 text-sm",
            notice.tone === "warning"
              ? "border-status-warning/40 bg-status-warning/10 text-status-warning"
              : "border-status-success/40 bg-status-success/10 text-status-success",
          )}
        >
          <div className="flex min-w-0 items-start gap-2.5">
            {notice.tone === "warning" ? (
              <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
            ) : (
              <CircleCheck className="mt-0.5 size-4 shrink-0" aria-hidden />
            )}
            <span className="min-w-0 break-words">{notice.text}</span>
          </div>
          <Button
            variant="ghost"
            size="icon-sm"
            className="shrink-0"
            aria-label="关闭提示"
            onClick={() => setNotice(null)}
          >
            <X aria-hidden />
          </Button>
        </div>
      )}

      <div className="grid gap-6 lg:grid-cols-2">
        <ImportLocalCard onNotice={notify} />
        <ImportRemoteCard onNotice={notify} />
      </div>

      <div className="mt-6 space-y-6">
        <ProfilesListCard onNotice={notify} />
        <ConfigBackupsCard onNotice={notify} />
      </div>
    </>
  );
}

/* ------------------------------- 导入本地配置 ------------------------------- */

function ImportLocalCard({ onNotice }: { onNotice: Notify }) {
  const [name, setName] = useState("");
  const [file, setFile] = useState<{ fileName: string; content: string; sizeBytes: number } | null>(
    null,
  );
  const [localError, setLocalError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const mutation = useImportLocalProfile();

  const handleFileChange = async (event: ChangeEvent<HTMLInputElement>) => {
    const selected = event.target.files?.[0];
    event.target.value = "";
    if (!selected) return;
    setLocalError(null);
    if (selected.size > MAX_LOCAL_FILE_BYTES) {
      setFile(null);
      setLocalError(`文件过大（${formatBytes(selected.size)}），上限为 5 MB`);
      return;
    }
    try {
      const content = await selected.text();
      setFile({ fileName: selected.name, content, sizeBytes: selected.size });
    } catch (error) {
      setFile(null);
      setLocalError(getErrorMessage(error, "读取文件失败，请重试"));
    }
  };

  const handleSubmit = () => {
    if (!name.trim()) {
      setLocalError("请填写配置名称");
      return;
    }
    if (!file) {
      setLocalError("请选择要导入的 YAML 文件");
      return;
    }
    setLocalError(null);
    mutation.mutate(
      { name, content: file.content },
      {
        onSuccess: (summary) => {
          setName("");
          setFile(null);
          onNotice("success", `已导入本地配置「${summary.name}」，可在下方列表中启用。`);
        },
      },
    );
  };

  const error = localError ?? (mutation.error ? getErrorMessage(mutation.error) : null);

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <Upload className="size-4 text-primary" aria-hidden />
          导入本地配置
        </CardTitle>
        <CardDescription>
          选择本机 YAML 配置文件（上限 5 MB）。原文保存到应用数据目录的
          profiles/&lt;id&gt;/source.yaml，不改动原文件。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
          <span className="block">配置名称</span>
          <Input
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="例如：公司网络 / 家庭宽带"
            maxLength={120}
            disabled={mutation.isPending}
          />
        </label>

        <div className="space-y-1.5 text-xs font-medium text-muted-foreground">
          <span className="block">YAML 文件</span>
          <input
            ref={fileInputRef}
            type="file"
            accept=".yaml,.yml,text/yaml,application/x-yaml"
            className="hidden"
            onChange={(event) => void handleFileChange(event)}
          />
          <div className="flex flex-wrap items-center gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => fileInputRef.current?.click()}
              disabled={mutation.isPending}
            >
              <FileText aria-hidden />
              {file ? "更换文件" : "选择 YAML 文件"}
            </Button>
            {file ? (
              <span className="flex min-w-0 items-center gap-1.5 text-xs font-normal text-foreground">
                <span className="truncate">{file.fileName}</span>
                <span className="shrink-0 text-muted-foreground">
                  {formatBytes(file.sizeBytes)}
                </span>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  aria-label="移除已选文件"
                  onClick={() => setFile(null)}
                  disabled={mutation.isPending}
                >
                  <X aria-hidden />
                </Button>
              </span>
            ) : (
              <span className="text-xs font-normal text-muted-foreground">尚未选择文件</span>
            )}
          </div>
        </div>

        {error && <ErrorBanner message={error} />}

        <Button onClick={handleSubmit} disabled={mutation.isPending}>
          {mutation.isPending ? (
            <LoaderCircle className="animate-spin" aria-hidden />
          ) : (
            <Upload aria-hidden />
          )}
          {mutation.isPending ? "导入并校验中…" : "导入配置"}
        </Button>
      </CardContent>
    </Card>
  );
}

/* ------------------------------- 导入远程订阅 ------------------------------- */

function ImportRemoteCard({ onNotice }: { onNotice: Notify }) {
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [interval, setInterval] = useState(3600);
  const [localError, setLocalError] = useState<string | null>(null);
  const mutation = useImportRemoteProfile();

  const handleSubmit = () => {
    if (!name.trim()) {
      setLocalError("请填写配置名称");
      return;
    }
    if (!url.trim()) {
      setLocalError("请填写订阅 URL（http / https）");
      return;
    }
    setLocalError(null);
    mutation.mutate(
      { name, url, autoUpdateInterval: interval },
      {
        onSuccess: (summary) => {
          setName("");
          setUrl("");
          onNotice("success", `已导入远程订阅「${summary.name}」，可在下方列表中启用。`);
        },
      },
    );
  };

  const error = localError ?? (mutation.error ? getErrorMessage(mutation.error) : null);

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <CloudDownload className="size-4 text-primary" aria-hidden />
          导入远程订阅
        </CardTitle>
        <CardDescription>
          仅支持 http / https 订阅地址（上限 5 MB，最多 5 次重定向）。完整 URL 用 Windows DPAPI
          加密保存，数据库与列表仅保存脱敏地址。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
          <span className="block">配置名称</span>
          <Input
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="例如：机场订阅 A"
            maxLength={120}
            disabled={mutation.isPending}
          />
        </label>

        <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
          <span className="block">订阅 URL</span>
          <Input
            value={url}
            onChange={(event) => setUrl(event.target.value)}
            placeholder="https://example.com/subscribe?token=..."
            spellCheck={false}
            autoComplete="off"
            disabled={mutation.isPending}
          />
        </label>

        <label className="block space-y-1.5 text-xs font-medium text-muted-foreground">
          <span className="block">自动更新</span>
          <select
            value={interval}
            onChange={(event) => setInterval(Number(event.target.value))}
            disabled={mutation.isPending}
            className="h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-input/30"
          >
            {INTERVAL_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>

        {error && <ErrorBanner message={error} />}

        <Button onClick={handleSubmit} disabled={mutation.isPending}>
          {mutation.isPending ? (
            <LoaderCircle className="animate-spin" aria-hidden />
          ) : (
            <CloudDownload aria-hidden />
          )}
          {mutation.isPending ? "下载并校验中…" : "下载并导入订阅"}
        </Button>
      </CardContent>
    </Card>
  );
}

/* -------------------------------- 配置列表 -------------------------------- */

function ProfilesListCard({ onNotice }: { onNotice: Notify }) {
  const profiles = useProfiles();
  const list = profiles.data ?? [];

  return (
    <Card>
      <CardHeader>
        <div className="space-y-1.5">
          <CardTitle className="flex items-center gap-2 text-base">
            <Layers className="size-4 text-primary" aria-hidden />
            配置列表
            {profiles.isSuccess && <Badge variant="secondary">{list.length} 个</Badge>}
          </CardTitle>
          <CardDescription>
            任意时刻最多 1 个启用配置。启用时三层合并（应用托管参数 → custom/override.yaml →
            订阅原文）并通过真实 mihomo -t 校验，失败时保留上一个可用运行配置。
          </CardDescription>
        </div>
      </CardHeader>
      <CardContent className="space-y-3">
        {profiles.isPending && (
          <div className="space-y-3" aria-busy="true" aria-label="正在读取配置列表">
            {Array.from({ length: 2 }).map((_, index) => (
              <div key={index} className="space-y-2 rounded-lg border p-3">
                <div className="flex items-center gap-2">
                  <Skeleton className="h-4 w-32" />
                  <Skeleton className="h-5 w-16" />
                  <Skeleton className="h-5 w-14" />
                </div>
                <Skeleton className="h-3 w-56" />
              </div>
            ))}
          </div>
        )}

        {profiles.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取配置列表</div>
                <p className="text-muted-foreground">
                  {getErrorMessage(profiles.error, "未获取到 IPC 响应，请确认桌面应用正在运行。")}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void profiles.refetch()}
                disabled={profiles.isFetching}
              >
                <RefreshCw className={cn("size-3.5", profiles.isFetching && "animate-spin")} />
                重新加载
              </Button>
            </div>
          </div>
        )}

        {profiles.isSuccess && list.length === 0 && (
          <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed px-4 py-8 text-center">
            <Layers className="size-6 text-muted-foreground" aria-hidden />
            <p className="text-sm font-medium">还没有配置</p>
            <p className="max-w-md text-xs text-muted-foreground">
              通过上方的「导入本地配置」或「导入远程订阅」添加真实配置；导入后点击「启用」即可生成运行配置并校验。
            </p>
          </div>
        )}

        {profiles.isSuccess &&
          list.map((profile) => (
            <ProfileRow key={profile.id} profile={profile} onNotice={onNotice} />
          ))}
      </CardContent>
    </Card>
  );
}

function ProfileRow({ profile, onNotice }: { profile: ProfileSummary; onNotice: Notify }) {
  const enableMutation = useEnableProfile();
  const disableMutation = useDisableProfile();
  const refreshMutation = useRefreshProfile();
  const renameMutation = useRenameProfile();
  const deleteMutation = useDeleteProfile();

  const [renaming, setRenaming] = useState(false);
  const [renameValue, setRenameValue] = useState(profile.name);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const busy =
    enableMutation.isPending ||
    disableMutation.isPending ||
    refreshMutation.isPending ||
    renameMutation.isPending ||
    deleteMutation.isPending;
  const actionError =
    enableMutation.error ??
    disableMutation.error ??
    refreshMutation.error ??
    renameMutation.error ??
    deleteMutation.error;

  const handleToggle = () => {
    const wasEnabled = profile.enabled;
    const mutation = wasEnabled ? disableMutation : enableMutation;
    mutation.mutate(profile.id, {
      onSuccess: (result) => {
        const action = wasEnabled ? "已停用" : "已启用";
        if (result.restartRequired) {
          onNotice(
            "warning",
            `${action}配置「${result.profile.name}」：运行配置已更新，请到仪表盘停止并重新启动核心后生效。`,
          );
        } else {
          onNotice("success", `${action}配置「${result.profile.name}」。`);
        }
      },
    });
  };

  const handleRefresh = () => {
    refreshMutation.mutate(profile.id, {
      onSuccess: (result) => {
        if (result.restartRequired) {
          onNotice(
            "warning",
            `订阅「${result.profile.name}」已更新：运行配置已更新，请到仪表盘停止并重新启动核心后生效。`,
          );
        } else {
          onNotice("success", `订阅「${result.profile.name}」已更新。`);
        }
      },
    });
  };

  const handleRename = () => {
    const trimmed = renameValue.trim();
    if (!trimmed) return;
    renameMutation.mutate(
      { id: profile.id, name: trimmed },
      {
        onSuccess: () => {
          setRenaming(false);
          onNotice("success", "配置已重命名。");
        },
      },
    );
  };

  const handleDelete = () => {
    deleteMutation.mutate(profile.id, {
      onSuccess: (result) => {
        setConfirmDelete(false);
        if (result.restartRequired) {
          onNotice(
            "warning",
            `已删除配置「${profile.name}」：运行配置已回退，请到仪表盘停止并重新启动核心后生效。`,
          );
        } else {
          onNotice("success", `已删除配置「${profile.name}」。`);
        }
      },
    });
  };

  return (
    <div className="space-y-3 rounded-lg border p-3">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div className="min-w-0 space-y-1.5">
          <div className="flex flex-wrap items-center gap-2">
            <span className="truncate text-sm font-medium">{profile.name}</span>
            <Badge variant="outline">{SOURCE_LABEL[profile.sourceType]}</Badge>
            {profile.enabled && (
              <Badge
                variant="outline"
                className="border-status-success/30 bg-status-success/10 text-status-success"
              >
                启用中
              </Badge>
            )}
            {profile.sourceType === "remote" && (
              <Badge variant="secondary">
                自动更新：{formatAutoUpdate(profile.autoUpdateInterval)}
              </Badge>
            )}
          </div>

          <dl className="grid gap-x-4 gap-y-1 text-xs text-muted-foreground sm:grid-cols-2">
            <div className="flex gap-1.5">
              <dt>上次更新</dt>
              <dd className="text-foreground">
                {profile.lastUpdatedAt ? formatDateTime(profile.lastUpdatedAt) : "—"}
              </dd>
            </div>
            {profile.sourceType === "remote" && (
              <div className="flex min-w-0 gap-1.5">
                <dt className="shrink-0">订阅地址</dt>
                <dd className="min-w-0 break-all font-mono text-foreground">
                  {profile.sourceUrl ?? "—"}
                </dd>
              </div>
            )}
          </dl>

          {profile.sourceType === "remote" && !profile.hasCredential && (
            <p className="text-xs text-status-warning">
              缺少订阅凭据，更新会失败；请删除后重新导入该订阅。
            </p>
          )}

          {profile.lastError && (
            <div className="flex items-start gap-2 rounded-md border border-status-warning/30 bg-status-warning/5 px-2.5 py-2 text-xs text-status-warning">
              <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden />
              <span className="min-w-0 break-words">上次失败：{profile.lastError}</span>
            </div>
          )}
        </div>

        <div className="flex shrink-0 flex-wrap items-center gap-2">
          {profile.enabled ? (
            <Button variant="outline" size="sm" onClick={handleToggle} disabled={busy}>
              {disableMutation.isPending ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <Square aria-hidden />
              )}
              {disableMutation.isPending ? "停用中…" : "停用"}
            </Button>
          ) : (
            <Button size="sm" onClick={handleToggle} disabled={busy}>
              {enableMutation.isPending ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <Play aria-hidden />
              )}
              {enableMutation.isPending ? "校验并启用中…" : "启用"}
            </Button>
          )}

          {profile.sourceType === "remote" && (
            <Button variant="outline" size="sm" onClick={handleRefresh} disabled={busy}>
              {refreshMutation.isPending ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <RefreshCw aria-hidden />
              )}
              {refreshMutation.isPending ? "更新中…" : "立即更新"}
            </Button>
          )}

          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={`重命名 ${profile.name}`}
            title="重命名"
            disabled={busy}
            onClick={() => {
              setRenameValue(profile.name);
              setRenaming((value) => !value);
              setConfirmDelete(false);
            }}
          >
            <Pencil aria-hidden />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={`删除 ${profile.name}`}
            title="删除"
            disabled={busy}
            className="text-muted-foreground hover:text-destructive"
            onClick={() => {
              setConfirmDelete((value) => !value);
              setRenaming(false);
            }}
          >
            <Trash2 aria-hidden />
          </Button>
        </div>
      </div>

      {renaming && (
        <div className="flex flex-col gap-2 rounded-md border bg-muted/30 p-2.5 sm:flex-row sm:items-center">
          <Input
            value={renameValue}
            onChange={(event) => setRenameValue(event.target.value)}
            aria-label="新名称"
            maxLength={120}
            className="h-8"
            disabled={renameMutation.isPending}
            onKeyDown={(event) => {
              if (event.key === "Enter") handleRename();
              if (event.key === "Escape") setRenaming(false);
            }}
          />
          <div className="flex shrink-0 gap-2">
            <Button
              size="sm"
              variant="outline"
              onClick={handleRename}
              disabled={renameMutation.isPending || !renameValue.trim()}
            >
              {renameMutation.isPending ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <Check aria-hidden />
              )}
              保存
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setRenaming(false)}
              disabled={renameMutation.isPending}
            >
              <X aria-hidden />
              取消
            </Button>
          </div>
        </div>
      )}

      {confirmDelete && (
        <div className="flex flex-col gap-2 rounded-md border border-destructive/40 bg-destructive/5 p-2.5 text-xs sm:flex-row sm:items-center sm:justify-between">
          <span className="text-destructive">
            确认删除「{profile.name}」？将同时删除源文件与已保存的订阅凭据
            {profile.enabled ? "，并把运行配置回退为最小托管配置" : ""}；此操作不可撤销。
          </span>
          <div className="flex shrink-0 gap-2">
            <Button
              size="sm"
              variant="destructive"
              onClick={handleDelete}
              disabled={deleteMutation.isPending}
            >
              {deleteMutation.isPending ? (
                <LoaderCircle className="animate-spin" aria-hidden />
              ) : (
                <Trash2 aria-hidden />
              )}
              {deleteMutation.isPending ? "删除中…" : "确认删除"}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setConfirmDelete(false)}
              disabled={deleteMutation.isPending}
            >
              取消
            </Button>
          </div>
        </div>
      )}

      {actionError && <ErrorBanner message={getErrorMessage(actionError)} />}
    </div>
  );
}

/* ------------------------------- 运行配置备份 ------------------------------- */

function ConfigBackupsCard({ onNotice }: { onNotice: Notify }) {
  const backups = useConfigBackups();
  const restoreMutation = useRestoreConfigBackup();
  const [confirmFile, setConfirmFile] = useState<string | null>(null);
  const list: ConfigBackupEntry[] = backups.data ?? [];

  const handleRestore = (fileName: string) => {
    restoreMutation.mutate(fileName, {
      onSuccess: (result) => {
        setConfirmFile(null);
        if (result.restartRequired) {
          onNotice(
            "warning",
            `已恢复备份 ${result.restoredFrom}：运行配置已替换，请到仪表盘停止并重新启动核心后生效。`,
          );
        } else {
          onNotice("success", `已恢复备份 ${result.restoredFrom}。`);
        }
      },
    });
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <History className="size-4 text-primary" aria-hidden />
          运行配置备份
        </CardTitle>
        <CardDescription>
          每次替换 mihomo/config.yaml 前自动备份（最多保留 5 份，位于 mihomo/backups/）。恢复前会先用真实
          mihomo -t 校验备份文件，并先备份当前配置。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        {backups.isPending && (
          <div className="space-y-2" aria-busy="true" aria-label="正在读取备份列表">
            {Array.from({ length: 2 }).map((_, index) => (
              <div
                key={index}
                className="flex items-center justify-between gap-3 rounded-md border p-3"
              >
                <div className="space-y-1.5">
                  <Skeleton className="h-3.5 w-48" />
                  <Skeleton className="h-3 w-32" />
                </div>
                <Skeleton className="h-8 w-20" />
              </div>
            ))}
          </div>
        )}

        {backups.isError && (
          <div className="flex flex-col gap-3 rounded-lg border border-status-warning/30 bg-status-warning/5 p-4">
            <div className="flex items-start gap-2.5">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-status-warning" aria-hidden />
              <div className="space-y-1 text-sm">
                <div className="font-medium">无法读取备份列表</div>
                <p className="text-muted-foreground">
                  {getErrorMessage(backups.error, "未获取到 IPC 响应，请确认桌面应用正在运行。")}
                </p>
              </div>
            </div>
            <div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => void backups.refetch()}
                disabled={backups.isFetching}
              >
                <RefreshCw className={cn("size-3.5", backups.isFetching && "animate-spin")} />
                重新加载
              </Button>
            </div>
          </div>
        )}

        {backups.isSuccess && list.length === 0 && (
          <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed px-4 py-6 text-center">
            <History className="size-5 text-muted-foreground" aria-hidden />
            <p className="text-sm font-medium">暂无运行配置备份</p>
            <p className="max-w-md text-xs text-muted-foreground">
              首次启用配置或切换配置时，旧的 mihomo/config.yaml 会自动备份到这里。
            </p>
          </div>
        )}

        {backups.isSuccess &&
          list.map((entry) => (
            <div
              key={entry.fileName}
              className="flex flex-col gap-2 rounded-md border p-3 sm:flex-row sm:items-center sm:justify-between"
            >
              <div className="flex min-w-0 items-center gap-2">
                <FileText className="size-4 shrink-0 text-muted-foreground" aria-hidden />
                <div className="min-w-0 space-y-0.5">
                  <div className="truncate font-mono text-xs">{entry.fileName}</div>
                  <div className="text-xs text-muted-foreground">
                    {formatDateTime(entry.createdAtMs)} · {formatBytes(entry.sizeBytes)}
                  </div>
                </div>
              </div>
              <div className="flex shrink-0 flex-wrap items-center gap-2">
                {confirmFile === entry.fileName ? (
                  <>
                    <span className="text-xs text-muted-foreground">
                      恢复后将替换当前运行配置
                    </span>
                    <Button
                      size="sm"
                      onClick={() => handleRestore(entry.fileName)}
                      disabled={restoreMutation.isPending}
                    >
                      {restoreMutation.isPending ? (
                        <LoaderCircle className="animate-spin" aria-hidden />
                      ) : (
                        <RotateCcw aria-hidden />
                      )}
                      {restoreMutation.isPending ? "恢复中…" : "确认恢复"}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => setConfirmFile(null)}
                      disabled={restoreMutation.isPending}
                    >
                      取消
                    </Button>
                  </>
                ) : (
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => setConfirmFile(entry.fileName)}
                    disabled={restoreMutation.isPending}
                  >
                    <RotateCcw aria-hidden />
                    恢复
                  </Button>
                )}
              </div>
            </div>
          ))}

        {restoreMutation.error && <ErrorBanner message={getErrorMessage(restoreMutation.error)} />}
      </CardContent>
    </Card>
  );
}
