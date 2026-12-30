import { useEffect, useState } from "react";
import {
  Activity,
  Copy,
  FolderGit2,
  KeyRound,
  Lock,
  LockOpen,
  Minus,
  Settings,
  Sparkles,
  Square,
  X,
} from "lucide-react";
import { ForkLogo } from "@/components/ForkLogo";
import { Button } from "@/components/ui/button";
import { MOCK_SCENARIOS } from "@/data/mockSeed";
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
import { ApprovalPopup } from "@/windows/ApprovalPopup";

const NAV_ITEMS: { key: NavTab; label: string; icon: typeof KeyRound }[] = [
  { key: "vault", label: "凭证库", icon: KeyRound },
  { key: "projects", label: "项目绑定", icon: FolderGit2 },
  { key: "activity", label: "活动日志", icon: Activity },
  { key: "settings", label: "设置", icon: Settings },
];

export function MainApp() {
  const [tab, setTab] = useState<NavTab>("vault");
  const [selectedScenario, setSelectedScenario] = useState(MOCK_SCENARIOS[0].key);
  const [maximized, setMaximized] = useState(false);
  const store = useForkStore();

  useEffect(() => {
    if (!isTauriRuntime()) return;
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
  }, []);

  const handleToggleMaximize = async () => {
    const next = await toggleMaximizeCurrentWindow();
    setMaximized(next);
  };

  const counts: Partial<Record<NavTab, number>> = {
    vault: store.profiles.length,
    projects: store.projects.length,
    activity: store.activities.length,
  };

  const lockPolicyLabel: Record<string, string> = {
    screen_lock: "锁屏锁定",
    "4h": "4h 会话",
    "8h": "8h 会话",
    "24h": "24h 会话",
    manual: "手动锁定",
  };

  const mac = isMacOS();
  const inTauri = isTauriRuntime();

  return (
    <div
      className={cn(
        "flex h-screen w-screen overflow-hidden bg-[#FAFAFA] text-zinc-900",
        !mac && !inTauri && !maximized && "rounded-[8px] border border-zinc-200/90",
      )}
    >
      {/* Minimalist Light Sidebar */}
      <aside className="flex w-[224px] shrink-0 flex-col border-r border-zinc-200/90 bg-[#F5F5F7]">
        {/* Native macOS traffic light drag space */}
        {mac && (
          <div
            data-tauri-drag-region
            onDoubleClick={() => void handleToggleMaximize()}
            className="h-9 shrink-0 select-none"
          />
        )}

        {/* Draggable Brand Header */}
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
            <div className="flex items-center gap-1.5">
              <span className="text-[14px] font-semibold tracking-tight text-zinc-900">
                Fork
              </span>
              <span
                className="h-1.5 w-1.5 rounded-full bg-emerald-500"
                title="常驻运行中"
              />
            </div>
          </div>
        </div>

        {/* Navigation */}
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
                    ? "bg-white text-zinc-900 shadow-[0_1px_2px_rgba(0,0,0,0.05)] border border-zinc-200/70"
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
                      active
                        ? "bg-zinc-100 text-zinc-700"
                        : "text-zinc-400",
                    )}
                  >
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        {/* Compact Mock Trigger */}
        <div className="mx-2.5 mb-2.5 rounded-xl border border-zinc-200/90 bg-white p-2.5 shadow-[0_1px_2px_rgba(0,0,0,0.03)]">
          <div className="mb-1.5 flex items-center gap-1.5 text-[11px] font-medium text-zinc-600">
            <Sparkles className="h-3 w-3 text-zinc-400" />
            模拟请求
          </div>
          <select
            value={selectedScenario}
            onChange={(e) => setSelectedScenario(e.target.value)}
            className="mb-2 h-7 w-full rounded-md border border-zinc-200 bg-zinc-50 px-1.5 text-[11px] text-zinc-700 focus:border-zinc-400 focus:outline-none cursor-pointer"
          >
            {MOCK_SCENARIOS.map((sc) => (
              <option key={sc.key} value={sc.key}>
                {sc.label}
              </option>
            ))}
          </select>
          <Button
            size="sm"
            className="w-full"
            onClick={() => void store.triggerMockScenario(selectedScenario)}
          >
            发起授权弹窗
          </Button>
        </div>

        {/* Vault Lock Toggle */}
        <div className="border-t border-zinc-200/80 px-2.5 py-2.5">
          <button
            type="button"
            onClick={() => void store.setVaultLocked(!store.vaultLocked)}
            className={cn(
              "flex w-full items-center justify-between rounded-lg border px-2.5 py-2 text-left transition-colors cursor-pointer",
              store.vaultLocked
                ? "border-amber-200 bg-amber-50 text-amber-800 hover:bg-amber-100/80"
                : "border-zinc-200/80 bg-white text-zinc-700 hover:bg-zinc-50",
            )}
          >
            <span className="flex items-center gap-2 text-xs font-medium">
              {store.vaultLocked ? (
                <Lock className="h-3.5 w-3.5 text-amber-600" />
              ) : (
                <LockOpen className="h-3.5 w-3.5 text-emerald-600" />
              )}
              {store.vaultLocked ? "已锁定" : "已解锁"}
            </span>
            <span className="text-[10px] text-zinc-400">
              {store.vaultLocked
                ? "解锁"
                : lockPolicyLabel[store.settings.autoLockPolicy]}
            </span>
          </button>
        </div>
      </aside>

      {/* Main Content with Seamless Top Drag Bar & Window Controls */}
      <main className="relative flex min-w-0 flex-1 flex-col bg-[#FAFAFA]">
        {/* Frameless window drag strip (+ Windows-only light controls) */}
        <div
          data-tauri-drag-region
          onDoubleClick={() => void handleToggleMaximize()}
          className={cn(
            "flex shrink-0 items-center justify-end bg-white select-none",
            mac ? "h-4" : "h-8",
          )}
        >
          {!mac && (
            <div className="flex h-full items-stretch">
              <button
                type="button"
                onClick={() => void minimizeCurrentWindow()}
                className="flex w-11 items-center justify-center text-zinc-500 transition-colors hover:bg-zinc-100 hover:text-zinc-900 cursor-pointer"
                aria-label="最小化"
                title="最小化"
              >
                <Minus className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => void handleToggleMaximize()}
                className="flex w-11 items-center justify-center text-zinc-500 transition-colors hover:bg-zinc-100 hover:text-zinc-900 cursor-pointer"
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
                aria-label="隐藏到托盘"
                title="隐藏到托盘"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          )}
        </div>

        <div className="flex min-h-0 flex-1 flex-col">
          {tab === "vault" && (
            <VaultView
              profiles={store.profiles}
              projects={store.projects}
              onUpsertProfile={store.upsertProfile}
              onDeleteProfile={store.deleteProfile}
            />
          )}
          {tab === "projects" && (
            <ProjectsView
              projects={store.projects}
              profiles={store.profiles}
              onToggleStatus={store.toggleProjectStatus}
              onRevokeProject={store.revokeProject}
              onSimulateRun={store.simulateSilentRun}
              onToggleEnvEscapeHatch={store.toggleEnvEscapeHatch}
            />
          )}
          {tab === "activity" && <ActivityView activities={store.activities} />}
          {tab === "settings" && (
            <SettingsView
              settings={store.settings}
              skillClients={store.skillClients}
              onChangeSettings={store.setSettings}
              onToggleSkillInstall={store.toggleSkillInstall}
              onResetDemo={store.resetDemoData}
            />
          )}
        </div>

        {/* Subtle Light Toast */}
        {store.toast && (
          <div className="pointer-events-auto absolute right-6 bottom-6 z-40 flex max-w-sm items-start gap-3 rounded-xl border border-zinc-200 bg-white px-4 py-2.5 shadow-[0_8px_28px_rgba(0,0,0,0.08)]">
            <span
              className={cn(
                "mt-1.5 h-2 w-2 shrink-0 rounded-full",
                store.toast.tone === "emerald"
                  ? "bg-emerald-500"
                  : store.toast.tone === "amber"
                    ? "bg-amber-500"
                    : store.toast.tone === "rose"
                      ? "bg-rose-500"
                      : "bg-zinc-400",
              )}
            />
            <div className="min-w-0 flex-1">
              <p className="text-[13px] font-medium text-zinc-900">
                {store.toast.title}
              </p>
              {store.toast.description && (
                <p className="mt-0.5 text-xs text-zinc-500">
                  {store.toast.description}
                </p>
              )}
            </div>
            <button
              type="button"
              onClick={() => store.setToast(null)}
              className="rounded p-0.5 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-600 cursor-pointer"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {/* Browser-only fallback popup preview */}
        {store.browserApproval && (
          <div className="fixed right-5 bottom-5 z-50">
            <ApprovalPopup
              inlineRequest={store.browserApproval}
              inlineLocked={store.vaultLocked}
              onInlineResolve={(res) => {
                store.setBrowserApproval(null);
                store.applyResolution(res);
              }}
            />
          </div>
        )}
      </main>
    </div>
  );
}
