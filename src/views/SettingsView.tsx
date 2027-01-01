import { useEffect, useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronUp,
  Cloud,
  Copy,
  Download,
  ExternalLink,
  Fingerprint,
  KeyRound,
  RefreshCw,
  RotateCcw,
  Settings2,
  Sparkles,
  Terminal,
  Wrench,
} from "lucide-react";
import { CloudSyncWizardModal } from "@/components/CloudSyncWizardModal";
import {
  createEmptySyncConfig,
  normalizeSyncConfig,
  SyncConfigForm,
} from "@/components/SyncConfigForm";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Modal } from "@/components/ui/modal";
import { Card, Input, Select, Switch } from "@/components/ui/primitives";
import { InfoHint } from "@/components/ui/tooltip";
import { SKILL_MD_PREVIEW } from "@/data/mockSeed";
import { isMacOS, isTauriRuntime } from "@/lib/tauriBridge";
import { cn, formatRelativeTime } from "@/lib/utils";
import type {
  AutoLockPolicy,
  RemoteProbeResult,
  SkillClient,
  SyncConfig,
  SyncStatusView,
  TrayIconStyle,
  UpdateInfo,
  VaultSettings,
} from "@/types/fork";

interface SettingsViewProps {
  settings: VaultSettings;
  skillClients: SkillClient[];
  dataDir: string;
  ipcEndpoint: string;
  appVersion: string;
  biometricAvailable: boolean;
  biometricEnrolled: boolean;
  syncStatus: SyncStatusView;
  syncing: boolean;
  updateInfo: UpdateInfo | null;
  checkingUpdate: boolean;
  downloadingUpdate: boolean;
  onChangeSettings: (next: VaultSettings) => void;
  onToggleSkillInstall: (clientId: string) => void;
  onChangePassphrase: (
    currentPassphrase: string,
    newPassphrase: string,
  ) => Promise<void>;
  onGetSyncConfig: () => Promise<SyncConfig>;
  onSaveSyncConfig: (config: SyncConfig) => Promise<void>;
  onTestSyncConnection: (config: SyncConfig) => Promise<RemoteProbeResult>;
  onSyncNow: () => Promise<void>;
  onCheckForUpdates: () => void;
  onDownloadUpdate: () => void;
  onOpenReleasePage: () => void;
  onReplayOnboarding: () => void;
  onExportLogs: () => void;
  onTestApproval: (scenario?: "bind" | "migrate" | "create") => void;
}

const LOCK_OPTIONS: { value: AutoLockPolicy; label: string }[] = [
  { value: "screen_lock", label: "锁屏时锁定" },
  { value: "4h", label: "4 小时" },
  { value: "8h", label: "8 小时" },
  { value: "24h", label: "24 小时" },
  { value: "manual", label: "仅手动" },
];

const TRAY_ICON_OPTIONS: { value: TrayIconStyle; label: string }[] = [
  { value: "glyph", label: "纯图标" },
  { value: "cutout", label: "实框镂空" },
];

function MiniForkGlyph({ cutout }: { cutout: boolean }) {
  const forkPath =
    "M-5.1 -10C-5.1 -10.9 -3.2 -10.9 -3.2 -10V-3.1C-3.2 -1.9 -0.95 -1.9 -0.95 -3.1V-10.2C-0.95 -11.1 0.95 -11.1 0.95 -10.2V-3.1C0.95 -1.9 3.2 -1.9 3.2 -3.1V-10C3.2 -10.9 5.1 -10.9 5.1 -10V-1.2C5.1 1.7 2.5 2.4 1.35 3.1C1.1 4.7 1.8 7.2 1.7 8.9C1.55 11.0 -1.55 11.0 -1.7 8.9C-1.8 7.2 -1.1 4.7 -1.35 3.1C-2.5 2.4 -5.1 1.7 -5.1 -1.2V-10Z";

  if (!cutout) {
    return (
      <svg width="20" height="20" viewBox="-12 -13 24 26" className="shrink-0" aria-hidden="true">
        <path d={forkPath} fill="#FFFFFF" />
      </svg>
    );
  }

  return (
    <svg width="20" height="20" viewBox="0 0 24 24" className="shrink-0" aria-hidden="true">
      <defs>
        <mask id="fork-cutout-mask">
          <rect width="24" height="24" rx="5.5" fill="#FFFFFF" />
          <g transform="translate(12 12.1) scale(0.76)">
            <path d={forkPath} fill="#000000" />
          </g>
        </mask>
      </defs>
      <rect width="24" height="24" rx="5.5" fill="#FFFFFF" mask="url(#fork-cutout-mask)" />
    </svg>
  );
}

export function SettingsView({
  settings,
  skillClients,
  dataDir,
  ipcEndpoint,
  appVersion,
  biometricAvailable,
  biometricEnrolled,
  syncStatus,
  syncing,
  updateInfo,
  checkingUpdate,
  downloadingUpdate,
  onChangeSettings,
  onToggleSkillInstall,
  onChangePassphrase,
  onGetSyncConfig,
  onSaveSyncConfig,
  onTestSyncConnection,
  onSyncNow,
  onCheckForUpdates,
  onDownloadUpdate,
  onOpenReleasePage,
  onReplayOnboarding,
  onExportLogs,
  onTestApproval,
}: SettingsViewProps) {
  const [showSkillMd, setShowSkillMd] = useState(false);
  const [pwModalOpen, setPwModalOpen] = useState(false);
  const [oldPw, setOldPw] = useState("");
  const [newPw, setNewPw] = useState("");
  const [confirmPw, setConfirmPw] = useState("");
  const [pwError, setPwError] = useState<string | null>(null);
  const [pwBusy, setPwBusy] = useState(false);
  const [syncConfig, setSyncConfig] = useState<SyncConfig>(
    createEmptySyncConfig("disabled"),
  );
  const [syncLoaded, setSyncLoaded] = useState(false);
  const [savingSync, setSavingSync] = useState(false);
  const [syncWizardOpen, setSyncWizardOpen] = useState(false);
  const [syncWizardPreview, setSyncWizardPreview] = useState(false);
  const [showManualSyncEdit, setShowManualSyncEdit] = useState(false);
  const [copiedVaultId, setCopiedVaultId] = useState(false);
  const mac = isMacOS();

  useEffect(() => {
    if (!isTauriRuntime() || syncLoaded) return;
    let disposed = false;
    onGetSyncConfig()
      .then((cfg) => {
        if (!disposed) {
          setSyncConfig(normalizeSyncConfig(cfg));
          setSyncLoaded(true);
        }
      })
      .catch(() => {
        if (!disposed) setSyncLoaded(true);
      });
    return () => {
      disposed = true;
    };
  }, [onGetSyncConfig, syncLoaded]);

  const handleSaveSync = async (next: SyncConfig = syncConfig) => {
    setSavingSync(true);
    try {
      await onSaveSyncConfig(next);
      setSyncConfig(normalizeSyncConfig(next));
      if (next.provider === "disabled") {
        setShowManualSyncEdit(false);
      }
    } finally {
      setSavingSync(false);
    }
  };

  const copyVaultId = async () => {
    if (!syncStatus.vaultId) return;
    try {
      await navigator.clipboard.writeText(syncStatus.vaultId);
      setCopiedVaultId(true);
      setTimeout(() => setCopiedVaultId(false), 1600);
    } catch {
      // ignore
    }
  };

  const syncBadgeLabel =
    !syncStatus.configured
      ? "仅本地"
      : syncStatus.provider === "cloudflare_r2"
        ? `R2 · ${syncStatus.mode === "read_only" ? "只读" : "读写"}`
        : `同步目录 · ${syncStatus.mode === "read_only" ? "只读" : "读写"}`;

  const closePwModal = () => {
    setPwModalOpen(false);
    setOldPw("");
    setNewPw("");
    setConfirmPw("");
    setPwError(null);
    setPwBusy(false);
  };

  const submitPassphrase = async (e: React.FormEvent) => {
    e.preventDefault();
    setPwError(null);
    if (!oldPw) {
      setPwError("请输入当前主密码");
      return;
    }
    if (newPw.length < 8) {
      setPwError("新主密码至少 8 位");
      return;
    }
    if (newPw !== confirmPw) {
      setPwError("两次输入不一致");
      return;
    }
    setPwBusy(true);
    try {
      await onChangePassphrase(oldPw, newPw);
      closePwModal();
    } catch (err) {
      setPwError(String(err));
      setPwBusy(false);
    }
  };

  return (
    <div className="flex h-full flex-col">
      <header className="border-b border-zinc-200/80 bg-white px-7 pt-1 pb-4">
        <h1 className="text-[18px] font-semibold tracking-tight text-zinc-900">
          设置
        </h1>
      </header>

      <div className="flex-1 overflow-y-auto px-7 py-5">
        <div className="space-y-5">
          {/* Security */}
          <Card className="divide-y divide-zinc-100">
            <div className="px-5 py-3">
              <h2 className="text-[13px] font-semibold text-zinc-900">安全</h2>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <span className="text-[13px] text-zinc-800">自动锁定</span>
              <Select
                wrapperClassName="w-32"
                className="text-xs font-medium text-zinc-800"
                value={settings.autoLockPolicy}
                onChange={(e) =>
                  onChangeSettings({
                    ...settings,
                    autoLockPolicy: e.target.value as AutoLockPolicy,
                  })
                }
              >
                {LOCK_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </Select>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <div className="flex items-center gap-2">
                <Fingerprint className="h-4 w-4 text-zinc-500" />
                <span className="text-[13px] text-zinc-800">
                  {mac ? "Touch ID" : "Windows Hello"}
                </span>
                {!biometricAvailable && <Badge variant="outline">即将支持</Badge>}
              </div>
              <Switch
                checked={biometricAvailable && biometricEnrolled}
                disabled={!biometricAvailable}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, biometricEnabled: v })
                }
              />
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <div className="flex items-center gap-2">
                <KeyRound className="h-4 w-4 text-zinc-500" />
                <span className="text-[13px] text-zinc-800">金库主密码</span>
              </div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => setPwModalOpen(true)}
              >
                修改密码
              </Button>
            </div>
          </Card>

          {/* Residency */}
          <Card className="divide-y divide-zinc-100">
            <div className="px-5 py-3">
              <h2 className="text-[13px] font-semibold text-zinc-900">常驻</h2>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <span className="text-[13px] text-zinc-800">开机自启</span>
              <Switch
                checked={settings.launchAtLogin}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, launchAtLogin: v })
                }
              />
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <span className="text-[13px] text-zinc-800">
                {mac ? "关闭时隐藏到菜单栏" : "关闭时隐藏到托盘"}
              </span>
              <Switch
                checked={settings.closeToTray}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, closeToTray: v })
                }
              />
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <span className="text-[13px] text-zinc-800">
                {mac ? "菜单栏图标" : "托盘图标"}
              </span>
              <div className="flex items-center gap-2">
                {TRAY_ICON_OPTIONS.map((opt) => {
                  const active = settings.trayIconStyle === opt.value;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      onClick={() =>
                        onChangeSettings({
                          ...settings,
                          trayIconStyle: opt.value,
                        })
                      }
                      className={cn(
                        "flex items-center gap-2 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition-all cursor-pointer",
                        active
                          ? "border-zinc-900 bg-white text-zinc-900 shadow-[0_1px_2px_rgba(0,0,0,0.06)]"
                          : "border-zinc-200 bg-zinc-50 text-zinc-600 hover:border-zinc-300 hover:bg-white hover:text-zinc-900",
                      )}
                    >
                      <span className="flex h-6 w-6 items-center justify-center rounded-md bg-zinc-800">
                        <MiniForkGlyph cutout={opt.value === "cutout"} />
                      </span>
                      <span>{opt.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          </Card>

          {/* Agent Skills */}
          <Card className="overflow-hidden">
            <div className="flex items-center gap-2 border-b border-zinc-100 px-5 py-3">
              <Terminal className="h-4 w-4 text-zinc-500" />
              <h2 className="text-[13px] font-semibold text-zinc-900">
                Agent Skill
              </h2>
            </div>
            <div className="divide-y divide-zinc-100">
              {skillClients.map((client) => (
                <div
                  key={client.id}
                  className="flex items-center justify-between gap-4 px-5 py-3"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="text-[13px] font-medium text-zinc-900">
                        {client.name}
                      </span>
                      <Badge variant={client.detected ? "outline" : "default"}>
                        {client.detected ? "已检测" : "未检测"}
                      </Badge>
                    </div>
                    <p className="mt-0.5 truncate font-mono text-[11px] text-zinc-400">
                      {client.skillPath}
                    </p>
                  </div>
                  <Button
                    variant={client.installed ? "secondary" : "default"}
                    size="sm"
                    onClick={() => onToggleSkillInstall(client.id)}
                  >
                    {client.installed ? (
                      <>
                        <Check className="h-3 w-3 text-emerald-600" />
                        已同步
                      </>
                    ) : (
                      "安装"
                    )}
                  </Button>
                </div>
              ))}
            </div>
            <div className="border-t border-zinc-100 bg-zinc-50/70 px-5 py-2.5">
              <button
                type="button"
                onClick={() => setShowSkillMd((v) => !v)}
                className="flex items-center gap-1.5 text-xs font-medium text-zinc-600 transition-colors hover:text-zinc-900 cursor-pointer"
              >
                {showSkillMd ? (
                  <ChevronUp className="h-3.5 w-3.5" />
                ) : (
                  <ChevronDown className="h-3.5 w-3.5" />
                )}
                SKILL.md
              </button>
              {showSkillMd && (
                <pre className="mt-2.5 overflow-x-auto rounded-lg border border-zinc-200 bg-white p-3 font-mono text-[11px] leading-relaxed text-zinc-700">
                  {SKILL_MD_PREVIEW}
                </pre>
              )}
            </div>
          </Card>

          {/* E2EE Cloud Sync */}
          <Card className="overflow-hidden">
            <div className="flex flex-wrap items-center justify-between gap-2 px-5 py-3.5">
              <div className="flex items-center gap-2">
                <Cloud className="h-4 w-4 text-zinc-500" />
                <h2 className="text-[13px] font-semibold text-zinc-900">
                  云同步
                </h2>
                <InfoHint text="端到端加密同步，仅上传密文 .v1.enc，支持多机与团队只读共享。" />
                <Badge variant={syncStatus.configured ? "emerald" : "default"}>
                  {syncBadgeLabel}
                </Badge>
                {syncStatus.configured && syncStatus.lastSyncedAt && (
                  <span className="text-[11px] text-zinc-400">
                    rev {syncStatus.lastRevision} · {formatRelativeTime(syncStatus.lastSyncedAt)}
                  </span>
                )}
              </div>
              {syncStatus.configured ? (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={syncing}
                  onClick={() => void onSyncNow()}
                >
                  <RefreshCw className={cn("h-3 w-3", syncing && "animate-spin")} />
                  {syncing ? "同步中..." : "立即同步"}
                </Button>
              ) : (
                <Button
                  size="sm"
                  onClick={() => {
                    setSyncWizardPreview(false);
                    setSyncWizardOpen(true);
                  }}
                >
                  配置云同步
                </Button>
              )}
            </div>

            {syncStatus.configured && (
              <div className="space-y-3 border-t border-zinc-100 px-5 py-3.5">
                {syncStatus.vaultId && (
                  <div className="flex items-center justify-between gap-2 rounded-lg border border-zinc-200/80 bg-zinc-50/70 px-3 py-2 text-xs">
                    <span className="flex items-center gap-1.5 text-zinc-500">
                      <span>本机 Vault ID</span>
                      <InfoHint text="唯一标识云端密文文件。第二台设备或团队成员填相同 ID 即可指向同一金库。" />
                    </span>
                    <button
                      type="button"
                      onClick={() => void copyVaultId()}
                      className="inline-flex items-center gap-1.5 font-mono text-[11px] text-zinc-700 hover:text-zinc-900 cursor-pointer"
                    >
                      {syncStatus.vaultId}
                      {copiedVaultId ? (
                        <Check className="h-3 w-3 text-emerald-600" />
                      ) : (
                        <Copy className="h-3 w-3 text-zinc-400" />
                      )}
                    </button>
                  </div>
                )}

                <div className="flex items-center justify-between gap-3 text-xs text-zinc-700">
                  <span className="flex items-center gap-1.5">
                    <span>变更与解锁时自动同步</span>
                    <InfoHint text="解锁金库或新增/修改/删除凭证时自动同步，无后台定时轮询。" />
                  </span>
                  <Switch
                    checked={syncConfig.autoSync}
                    disabled={savingSync}
                    onCheckedChange={(v) =>
                      void handleSaveSync({ ...syncConfig, autoSync: v })
                    }
                  />
                </div>

                {syncStatus.lastError && (
                  <p className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-1.5 text-xs text-rose-700">
                    {syncStatus.lastError}
                  </p>
                )}

                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-zinc-100 pt-2.5">
                  <div className="flex items-center gap-1.5">
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => {
                        setSyncWizardPreview(false);
                        setSyncWizardOpen(true);
                      }}
                    >
                      <Settings2 className="h-3 w-3" />
                      向导配置
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => setShowManualSyncEdit((v) => !v)}
                    >
                      {showManualSyncEdit ? (
                        <ChevronUp className="h-3 w-3" />
                      ) : (
                        <ChevronDown className="h-3 w-3" />
                      )}
                      手动编辑
                    </Button>
                  </div>
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={savingSync}
                    className="text-zinc-500 hover:bg-rose-50 hover:text-rose-600"
                    onClick={() =>
                      void handleSaveSync({ ...syncConfig, provider: "disabled" })
                    }
                  >
                    关闭同步
                  </Button>
                </div>

                {showManualSyncEdit && (
                  <div className="space-y-3 rounded-xl border border-zinc-200/80 bg-zinc-50/50 p-3.5">
                    <SyncConfigForm
                      allowDisabled
                      compact
                      value={syncConfig}
                      onChange={setSyncConfig}
                      onTestConnection={onTestSyncConnection}
                    />
                    <div className="flex items-center justify-end gap-2 border-t border-zinc-200/60 pt-2.5">
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => setShowManualSyncEdit(false)}
                      >
                        收起
                      </Button>
                      <Button
                        size="sm"
                        disabled={savingSync}
                        onClick={() => void handleSaveSync()}
                      >
                        {savingSync ? "保存中..." : "保存配置"}
                      </Button>
                    </div>
                  </div>
                )}
              </div>
            )}
          </Card>

          {/* Version & Developer Mode Toggle */}
          <Card className="divide-y divide-zinc-100">
            <div className="px-5 py-3">
              <div className="flex items-center justify-between gap-4">
                <div className="flex items-center gap-2">
                  <span className="text-[13px] text-zinc-800">版本</span>
                  <code className="rounded-md border border-zinc-200 bg-zinc-50 px-2 py-0.5 font-mono text-[11px] font-medium text-zinc-700">
                    v{appVersion}
                  </code>
                  {updateInfo && !updateInfo.hasUpdate && (
                    <Badge variant="emerald">已是最新</Badge>
                  )}
                  {updateInfo?.hasUpdate && (
                    <Badge variant="sky">v{updateInfo.latestVersion} 可用</Badge>
                  )}
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={checkingUpdate}
                  onClick={onCheckForUpdates}
                >
                  <RefreshCw
                    className={cn("h-3.5 w-3.5", checkingUpdate && "animate-spin")}
                  />
                  {checkingUpdate ? "检查中..." : "检查更新"}
                </Button>
              </div>
              {updateInfo?.hasUpdate && (
                <div className="mt-3 rounded-lg border border-sky-200/80 bg-sky-50/50 p-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <span className="text-xs font-semibold text-zinc-900">
                        Fork v{updateInfo.latestVersion}
                      </span>
                      {updateInfo.assetName && (
                        <code className="rounded bg-white px-1.5 py-0.5 font-mono text-[10px] text-zinc-600 border border-zinc-200/80">
                          {updateInfo.assetName}
                        </code>
                      )}
                    </div>
                    <div className="flex items-center gap-1.5">
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={onOpenReleasePage}
                      >
                        <ExternalLink className="h-3 w-3" />
                        Release 页面
                      </Button>
                      {updateInfo.assetUrl && (
                        <Button
                          size="sm"
                          disabled={downloadingUpdate}
                          onClick={onDownloadUpdate}
                        >
                          <Download className="h-3 w-3" />
                          {downloadingUpdate ? "下载中..." : "下载安装"}
                        </Button>
                      )}
                    </div>
                  </div>
                  {updateInfo.releaseNotes && (
                    <pre className="mt-2.5 max-h-36 overflow-y-auto whitespace-pre-wrap rounded-md border border-zinc-200/70 bg-white p-2.5 font-mono text-[11px] leading-relaxed text-zinc-600">
                      {updateInfo.releaseNotes}
                    </pre>
                  )}
                </div>
              )}
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <div className="flex items-center gap-2">
                <Wrench className="h-4 w-4 text-zinc-500" />
                <span className="text-[13px] text-zinc-800">开发者模式</span>
              </div>
              <Switch
                checked={settings.developerMode}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, developerMode: v })
                }
              />
            </div>
          </Card>

          {/* Developer Tools (only when enabled) */}
          {settings.developerMode && (
            <Card className="divide-y divide-zinc-100 border-amber-200/80">
              <div className="flex items-center gap-2 px-5 py-3">
                <h2 className="text-[13px] font-semibold text-zinc-900">
                  开发者工具
                </h2>
                <Badge variant="amber">DEV</Badge>
              </div>
              <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-3">
                <span className="text-[13px] text-zinc-800">引导流程</span>
                <div className="flex flex-wrap items-center gap-1.5">
                  <Button variant="outline" size="sm" onClick={onReplayOnboarding}>
                    <RotateCcw className="h-3.5 w-3.5" />
                    首次 Onboarding
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => {
                      setSyncWizardPreview(true);
                      setSyncWizardOpen(true);
                    }}
                  >
                    <Cloud className="h-3.5 w-3.5" />
                    云同步向导
                  </Button>
                </div>
              </div>
              <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-3">
                <span className="text-[13px] text-zinc-800">审批弹窗</span>
                <div className="flex flex-wrap items-center gap-1.5">
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onTestApproval("bind")}
                  >
                    <Sparkles className="h-3.5 w-3.5" />
                    批量授权
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onTestApproval("migrate")}
                  >
                    迁移导入
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onTestApproval("create")}
                  >
                    缺凭证新建
                  </Button>
                </div>
              </div>
              <div className="flex items-center justify-between gap-4 px-5 py-3">
                <span className="text-[13px] text-zinc-800">诊断日志</span>
                <Button variant="outline" size="sm" onClick={onExportLogs}>
                  <Download className="h-3.5 w-3.5" />
                  导出日志
                </Button>
              </div>
              <div className="flex items-center justify-between gap-4 px-5 py-3">
                <span className="text-[13px] text-zinc-800">金库目录</span>
                <code className="max-w-[60%] truncate rounded bg-zinc-100 px-2 py-0.5 font-mono text-[11px] text-zinc-600">
                  {dataDir || "-"}
                </code>
              </div>
              <div className="flex items-center justify-between gap-4 px-5 py-3">
                <span className="text-[13px] text-zinc-800">IPC 端点</span>
                <code className="max-w-[60%] truncate rounded bg-zinc-100 px-2 py-0.5 font-mono text-[11px] text-zinc-600">
                  {ipcEndpoint || "-"}
                </code>
              </div>
            </Card>
          )}
        </div>
      </div>

      {/* On-demand Cloud Sync Setup Wizard */}
      <CloudSyncWizardModal
        open={syncWizardOpen}
        initialConfig={syncConfig}
        localVaultId={syncStatus.vaultId}
        previewMode={syncWizardPreview}
        onClose={() => {
          setSyncWizardOpen(false);
          setSyncWizardPreview(false);
        }}
        onTestConnection={onTestSyncConnection}
        onComplete={async (cfg) => {
          await onSaveSyncConfig(cfg);
          setSyncConfig(normalizeSyncConfig(cfg));
          await onSyncNow();
        }}
      />

      {/* Change Master Passphrase Modal */}
      <Modal
        open={pwModalOpen}
        onClose={closePwModal}
        title="修改金库主密码"
        maxWidth="max-w-sm"
        footer={
          <>
            <Button variant="ghost" size="sm" onClick={closePwModal}>
              取消
            </Button>
            <Button
              size="sm"
              disabled={pwBusy}
              onClick={(e) => void submitPassphrase(e)}
            >
              {pwBusy ? "保存中..." : "确认修改"}
            </Button>
          </>
        }
      >
        <form onSubmit={(e) => void submitPassphrase(e)} className="space-y-3">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600">
              当前主密码
            </label>
            <Input
              type="password"
              autoFocus
              value={oldPw}
              onChange={(e) => setOldPw(e.target.value)}
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600">
              新主密码（至少 8 位）
            </label>
            <Input
              type="password"
              value={newPw}
              onChange={(e) => setNewPw(e.target.value)}
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600">
              确认新主密码
            </label>
            <Input
              type="password"
              value={confirmPw}
              onChange={(e) => setConfirmPw(e.target.value)}
            />
          </div>
          {pwError && (
            <p className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-1.5 text-xs text-rose-700">
              {pwError}
            </p>
          )}
        </form>
      </Modal>
    </div>
  );
}
