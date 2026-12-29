import { useState } from "react";
import {
  Activity,
  FolderGit2,
  KeyRound,
  Lock,
  LockOpen,
  Settings,
  Sparkles,
  X,
} from "lucide-react";
import { ForkLogo } from "@/components/ForkLogo";
import { Button } from "@/components/ui/button";
import { MOCK_SCENARIOS } from "@/data/mockSeed";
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
  const store = useForkStore();

  const counts: Partial<Record<NavTab, number>> = {
    vault: store.profiles.length,
    projects: store.projects.length,
    activity: store.activities.length,
  };

  const lockPolicyLabel: Record<string, string> = {
    screen_lock: "锁屏自动锁定",
    "4h": "4 小时会话",
    "8h": "8 小时会话",
    "24h": "24 小时会话",
    manual: "手动锁定",
  };

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-[#FAFAFA] text-zinc-900">
      {/* Minimalist Light Sidebar */}
      <aside className="flex w-[236px] shrink-0 flex-col border-r border-zinc-200/90 bg-[#F5F5F7]">
        {/* Brand */}
        <div className="flex items-center gap-2.5 px-4 pt-5 pb-4">
          <ForkLogo size={28} />
          <div className="min-w-0">
            <p className="text-[15px] leading-tight font-semibold tracking-tight text-zinc-900">
              Fork
            </p>
            <p className="flex items-center gap-1.5 text-[11px] text-zinc-500">
              <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
              常驻运行中
            </p>
          </div>
        </div>

        {/* Navigation */}
        <nav className="flex-1 space-y-0.5 px-2.5 py-1">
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

        {/* Interactive Mock Trigger Card */}
        <div className="mx-2.5 mb-2.5 rounded-xl border border-zinc-200/90 bg-white p-3 shadow-[0_1px_2px_rgba(0,0,0,0.03)]">
          <div className="mb-2 flex items-center gap-1.5 text-[11px] font-semibold text-zinc-700">
            <Sparkles className="h-3.5 w-3.5 text-zinc-500" />
            UX 体验触发器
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
            模拟 Agent 批量请求
          </Button>
          <p className="mt-1.5 text-[10px] leading-snug text-zinc-400">
            也可关闭窗口后从右下角托盘右键触发。
          </p>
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
              {store.vaultLocked ? "金库已锁定" : "金库已解锁"}
            </span>
            <span className="text-[10px] text-zinc-400">
              {store.vaultLocked
                ? "点击解锁"
                : lockPolicyLabel[store.settings.autoLockPolicy]}
            </span>
          </button>
        </div>
      </aside>

      {/* Main Content */}
      <main className="relative flex min-w-0 flex-1 flex-col bg-[#FAFAFA]">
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

        {/* Subtle Light Toast */}
        {store.toast && (
          <div className="pointer-events-auto absolute right-6 bottom-6 z-40 flex max-w-sm items-start gap-3 rounded-xl border border-zinc-200 bg-white px-4 py-3 shadow-[0_8px_28px_rgba(0,0,0,0.08)]">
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

        {/* Browser-only fallback popup preview (when not running inside Tauri) */}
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
