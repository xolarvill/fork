import { useEffect, useState } from "react";
import {
  Activity,
  ArrowUpCircle,
  Copy,
  FolderGit2,
  KeyRound,
  Lock,
  LockOpen,
  Minus,
  Settings,
  Square,
  X,
} from "lucide-react";
import { ForkLogo } from "@/components/ForkLogo";
import {
  closeCurrentWindow,
  isCurrentWindowMaximized,
  isMacOS,
  isTauriRuntime,
  minimizeCurrentWindow,
  toggleMaximizeCurrentWindow,
} from "@/lib/tauriBridge";
import { cn } from "@/lib/utils";
import { useForkStore } from "@/store/useForkStore";
import type { NavTab } from "@/types/fork";
import { ActivityView } from "@/views/ActivityView";
import { ProjectsView } from "@/views/ProjectsView";
import { SettingsView } from "@/views/SettingsView";
import { VaultView } from "@/views/VaultView";
import { LockView } from "@/windows/LockView";
import { OnboardingView } from "@/windows/OnboardingView";

const NAV_ITEMS: { key: NavTab; label: string; icon: typeof KeyRound }[] = [
  { key: "vault", label: "凭证库", icon: KeyRound },
  { key: "projects", label: "项目绑定", icon: FolderGit2 },
  { key: "activity", label: "活动日志", icon: Activity },
  { key: "settings", label: "设置", icon: Settings },
];

export function MainApp() {
  const [tab, setTab] = useState<NavTab>("vault");
  const [maximized, setMaximized] = useState(false);
  const [inOnboarding, setInOnboarding] = useState(false);
  const [onboardingPreview, setOnboardingPreview] = useState(false);
  const store = useForkStore();
  const mac = isMacOS();
  const inTauri = isTauriRuntime();

  useEffect(() => {
    if (!store.loading && !store.status.initialized) {
      setInOnboarding(true);
    }
  }, [store.loading, store.status.initialized]);

  useEffect(() => {
    if (!inTauri) return;
    let unlisten: (() => void) | undefined;
    (async () => {
      setMaximized(await isCurrentWindowMaximized());
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      unlisten = await getCurrentWindow().onResized(async () => {
        setMaximized(await isCurrentWindowMaximized());
      });
    })();
    return () => {
      unlisten?.();
    };
  }, [inTauri]);

  const handleToggleMaximize = async () => {
    const next = await toggleMaximizeCurrentWindow();
    setMaximized(next);
  };

  const lockPolicyLabel: Record<string, string> = {
    screen_lock: "锁屏锁定",
    "4h": "4h 会话",
    "8h": "8h 会话",
    "24h": "24h 会话",
    manual: "手动锁定",
  };

  const WindowControls = !mac ? (
    <div
      data-tauri-drag-region
      onDoubleClick={() => void handleToggleMaximize()}
      className="flex h-8 shrink-0 items-center justify-end select-none"
    >
      <div className="flex h-full items-stretch">
        <button
          type="button"
          onClick={() => void minimizeCurrentWindow()}
          className="flex w-11 items-center justify-center text-zinc-500 transition-colors hover:bg-zinc-200/70 hover:text-zinc-900 cursor-pointer"
          aria-label="最小化"
          title="最小化"
        >
          <Minus className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={() => void handleToggleMaximize()}
          className="flex w-11 items-center justify-center text-zinc-500 transition-colors hover:bg-zinc-200/70 hover:text-zinc-900 cursor-pointer"
          aria-label={maximized ? "还原" : "最大化"}
          title={maximized ? "还原" : "最大化"}
        >
          {maximized ? (
            <Copy className="h-3 w-3 rotate-90" />
          ) : (
            <Square className="h-3 w-3" />
          )}
        </button>
        <button
          type="button"
          onClick={() => void closeCurrentWindow()}
          className="flex w-11 items-center justify-center text-zinc-500 transition-colors hover:bg-rose-500 hover:text-white cursor-pointer"
          aria-label="关闭到托盘"
          title="关闭到托盘"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  ) : (
    <div
      data-tauri-drag-region
      onDoubleClick={() => void handleToggleMaximize()}
      className="h-9 shrink-0 select-none"
    />
  );

  // Full-bleed Onboarding or Locked gate with seamless light window chrome.
  if (store.loading) {
    return (
      <div
        className={cn(
          "flex h-screen w-screen flex-col overflow-hidden bg-[#FAFAFA]",
          !mac && !inTauri && "rounded-[8px] border border-zinc-200/90",
        )}
      >
        {WindowControls}
        <div className="flex flex-1 items-center justify-center text-xs text-zinc-400">
          正在加载...
        </div>
      </div>
    );
  }

  if (onboardingPreview || inOnboarding || !store.status.initialized) {
    return (
      <div
        className={cn(
          "flex h-screen w-screen flex-col overflow-hidden bg-[#FAFAFA]",
          !mac && !inTauri && "rounded-[8px] border border-zinc-200/90",
        )}
      >
        {WindowControls}
        <OnboardingView
          vaultInitialized={store.status.initialized}
          biometricAvailable={store.status.biometricAvailable}
          previewMode={onboardingPreview}
          onExitPreview={() => setOnboardingPreview(false)}
          onInitialize={store.initializeVault}
          onSaveSyncConfig={store.saveSyncConfig}
          onSyncNow={store.syncNow}
          onTestSyncConnection={store.testSyncConnection}
          onRestoreFromCloud={store.restoreVaultFromCloud}
          onCreateFirstProfile={async (profile) => {
            await store.upsertProfile(profile, true);
          }}
          onImportSamples={store.importSamples}
          onComplete={() => {
            setInOnboarding(false);
            setOnboardingPreview(false);
          }}
        />
      </div>
    );
  }

  if (store.status.locked) {
    return (
      <div
        className={cn(
          "flex h-screen w-screen flex-col overflow-hidden bg-[#FAFAFA]",
          !mac && !inTauri && "rounded-[8px] border border-zinc-200/90",
        )}
      >
        {WindowControls}
        <LockView
          biometricAvailable={store.status.biometricAvailable}
          biometricEnrolled={store.status.biometricEnrolled}
          onUnlockBiometric={store.unlockWithBiometric}
          onUnlockPassphrase={store.unlockWithPassphrase}
        />
      </div>
    );
  }

  const counts: Partial<Record<NavTab, number>> = {
    vault: store.profiles.length,
    projects: store.projects.length,
    activity: store.activities.length,
  };

  return (
    <div
      className={cn(
        "flex h-screen w-screen overflow-hidden bg-[#FAFAFA] text-zinc-900",
        !mac && !inTauri && !maximized && "rounded-[8px] border border-zinc-200/90",
      )}
    >
      {/* Minimalist Light Sidebar */}
      <aside className="flex w-[224px] shrink-0 flex-col border-r border-zinc-200/90 bg-[#F5F5F7]">
        {mac && (
          <div
            data-tauri-drag-region
            onDoubleClick={() => void handleToggleMaximize()}
            className="h-9 shrink-0 select-none"
          />
        )}

        <div
          data-tauri-drag-region
          onDoubleClick={() => void handleToggleMaximize()}
          className={cn(
            "flex shrink-0 items-center gap-2.5 px-4 select-none",
            mac ? "h-10" : "h-12",
          )}
        >
          <div
            data-tauri-drag-region
            className="flex items-center gap-2.5 pointer-events-none"
          >
            <ForkLogo size={24} />
            <span className="text-[14px] font-semibold tracking-tight text-zinc-900">
              Fork
            </span>
          </div>
        </div>

        <nav className="flex-1 space-y-0.5 px-2.5 py-2">
          {NAV_ITEMS.map((item) => {
            const active = tab === item.key;
            const Icon = item.icon;
            const count = counts[item.key];
            return (
              <button
                key={item.key}
                type="button"
                onClick={() => setTab(item.key)}
                className={cn(
                  "flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-[13px] font-medium transition-colors cursor-pointer",
                  active
                    ? "border border-zinc-200/70 bg-white text-zinc-900 shadow-[0_1px_2px_rgba(0,0,0,0.05)]"
                    : "border border-transparent text-zinc-600 hover:bg-zinc-200/50 hover:text-zinc-900",
                )}
              >
                <span className="flex items-center gap-2">
                  <Icon
                    className={cn(
                      "h-4 w-4",
                      active ? "text-zinc-900" : "text-zinc-400",
                    )}
                  />
                  {item.label}
                </span>
                {typeof count === "number" && (
                  <span
                    className={cn(
                      "tabular-nums rounded-md px-1.5 py-0 text-[11px] leading-5",
                      active ? "bg-zinc-100 text-zinc-700" : "text-zinc-400",
                    )}
                  >
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        <div className="space-y-2 border-t border-zinc-200/80 px-2.5 py-2.5">
          {store.updateInfo?.hasUpdate && (
            <button
              type="button"
              onClick={() => setTab("settings")}
              className="flex w-full items-center justify-between rounded-lg border border-sky-200/90 bg-sky-50/80 px-2.5 py-1.5 text-left text-sky-800 transition-colors hover:bg-sky-100/70 cursor-pointer"
            >
              <span className="flex items-center gap-1.5 text-xs font-medium">
                <ArrowUpCircle className="h-3.5 w-3.5 text-sky-600" />
                发现新版 v{store.updateInfo.latestVersion}
              </span>
              <span className="text-[10px] text-sky-600">去更新</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => void store.lockVault()}
            className="flex w-full items-center justify-between rounded-lg border border-zinc-200/80 bg-white px-2.5 py-2 text-left text-zinc-700 transition-colors hover:bg-zinc-50 cursor-pointer"
          >
            <span className="flex items-center gap-2 text-xs font-medium">
              <LockOpen className="h-3.5 w-3.5 text-emerald-600" />
              已解锁
            </span>
            <span className="flex items-center gap-1 text-[10px] text-zinc-400">
              <Lock className="h-2.5 w-2.5" />
              {lockPolicyLabel[store.settings.autoLockPolicy]}
            </span>
          </button>
        </div>
      </aside>

      {/* Main Content */}
      <main className="relative flex min-w-0 flex-1 flex-col bg-[#FAFAFA]">
        <div
          data-tauri-drag-region
          onDoubleClick={() => void handleToggleMaximize()}
          className={cn(
            "flex shrink-0 items-center justify-end bg-white select-none",
            mac ? "h-4" : "h-8",
          )}
        >
          {!mac && WindowControls}
        </div>

        <div className="flex min-h-0 flex-1 flex-col">
          {tab === "vault" && (
            <VaultView
              profiles={store.profiles}
              projects={store.projects}
              onUpsertProfile={store.upsertProfile}
              onDeleteProfile={store.deleteProfile}
              onImportSamples={store.importSamples}
            />
          )}
          {tab === "projects" && (
            <ProjectsView
              projects={store.projects}
              profiles={store.profiles}
              onToggleStatus={store.toggleProjectStatus}
              onRevokeProject={store.revokeProject}
              onToggleEnvEscapeHatch={store.toggleEnvEscapeHatch}
            />
          )}
          {tab === "activity" && <ActivityView activities={store.activities} />}
          {tab === "settings" && (
            <SettingsView
              settings={store.settings}
              skillClients={store.skillClients}
              dataDir={store.status.dataDir}
              ipcEndpoint={store.status.ipcEndpoint}
              appVersion={store.status.appVersion}
              biometricAvailable={store.status.biometricAvailable}
              biometricEnrolled={store.status.biometricEnrolled}
              syncStatus={store.syncStatus}
              syncing={store.syncing}
              updateInfo={store.updateInfo}
              checkingUpdate={store.checkingUpdate}
              downloadingUpdate={store.downloadingUpdate}
              onChangeSettings={store.saveSettings}
              onToggleSkillInstall={store.toggleSkillInstall}
              onChangePassphrase={store.changePassphrase}
              onGetSyncConfig={store.getSyncConfig}
              onSaveSyncConfig={store.saveSyncConfig}
              onTestSyncConnection={store.testSyncConnection}
              onSyncNow={() => void store.syncNow()}
              onCheckForUpdates={() => void store.checkForUpdates(false)}
              onDownloadUpdate={() => void store.downloadUpdate()}
              onOpenReleasePage={() => void store.openReleasePage()}
              onReplayOnboarding={() => setOnboardingPreview(true)}
              onExportLogs={() => void store.exportDiagnosticsLog()}
              onTestApproval={store.triggerTestApproval}
            />
          )}
        </div>

        {store.toasts.length > 0 && (
          <div className="pointer-events-none absolute right-6 bottom-6 z-40 flex flex-col items-end gap-2">
            {store.toasts.map((t) => (
              <div
                key={t.id}
                className="pointer-events-auto flex w-max max-w-sm items-start gap-2.5 rounded-xl border border-zinc-200 bg-white px-3.5 py-2.5 shadow-[0_8px_24px_rgba(0,0,0,0.08)]"
              >
                <span
                  className={cn(
                    "mt-1.5 h-2 w-2 shrink-0 rounded-full",
                    t.tone === "emerald"
                      ? "bg-emerald-500"
                      : t.tone === "amber"
                        ? "bg-amber-500"
                        : t.tone === "rose"
                          ? "bg-rose-500"
                          : "bg-zinc-400",
                  )}
                />
                <div className="min-w-0 flex-1">
                  <p className="text-[13px] leading-snug font-medium text-zinc-900">
                    {t.title}
                  </p>
                  {t.description && (
                    <p className="mt-0.5 text-xs text-zinc-500">
                      {t.description}
                    </p>
                  )}
                </div>
                <button
                  type="button"
                  onClick={() => store.dismissToast(t.id)}
                  className="rounded p-0.5 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-600 cursor-pointer"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            ))}
          </div>
        )}
      </main>
    </div>
  );
}
