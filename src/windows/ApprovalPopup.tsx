import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  FileCode2,
  FileJson,
  Fingerprint,
  Lock,
  LockOpen,
  ShieldAlert,
  X,
} from "lucide-react";
import { ForkLogo } from "@/components/ForkLogo";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/primitives";
import { selectionToForkToml } from "@/lib/forkToml";
import {
  invokeGetPendingApproval,
  invokeGetVaultLocked,
  invokeResolveApproval,
  isTauriRuntime,
  listenEvent,
} from "@/lib/tauriBridge";
import { CATEGORY_META, cn } from "@/lib/utils";
import type {
  ApprovalDecision,
  ApprovalRequest,
  ApprovalResolution,
  SecretProfile,
} from "@/types/fork";

interface ApprovalPopupProps {
  /** Provided when rendered inside a browser-only modal preview fallback. */
  inlineRequest?: ApprovalRequest;
  inlineLocked?: boolean;
  onInlineResolve?: (resolution: ApprovalResolution) => void;
}

export function ApprovalPopup({
  inlineRequest,
  inlineLocked,
  onInlineResolve,
}: ApprovalPopupProps) {
  const [request, setRequest] = useState<ApprovalRequest | null>(
    inlineRequest ?? null,
  );
  const [vaultLocked, setVaultLocked] = useState<boolean>(inlineLocked ?? false);
  const [checkedSlots, setCheckedSlots] = useState<Record<string, boolean>>({});
  const [chosenProfileIds, setChosenProfileIds] = useState<Record<string, string>>(
    {},
  );
  const [expandedSlots, setExpandedSlots] = useState<Record<string, boolean>>({});
  const [showToml, setShowToml] = useState(false);
  const [verifying, setVerifying] = useState(false);

  const hydrateRequest = useCallback((req: ApprovalRequest | null) => {
    setRequest(req);
    setVerifying(false);
    setShowToml(false);
    if (!req) return;
    const checks: Record<string, boolean> = {};
    const chosen: Record<string, string> = {};
    const expanded: Record<string, boolean> = {};
    req.items.forEach((item, idx) => {
      checks[item.slot] = true;
      chosen[item.slot] = item.requestedProfileId;
      expanded[item.slot] = idx === 0;
    });
    setCheckedSlots(checks);
    setChosenProfileIds(chosen);
    setExpandedSlots(expanded);
  }, []);

  useEffect(() => {
    if (inlineRequest) {
      hydrateRequest(inlineRequest);
      setVaultLocked(!!inlineLocked);
      return;
    }

    let disposed = false;
    const unsubs: Array<() => void> = [];

    (async () => {
      if (isTauriRuntime()) {
        const [pending, locked] = await Promise.all([
          invokeGetPendingApproval(),
          invokeGetVaultLocked(),
        ]);
        if (!disposed) {
          hydrateRequest(pending);
          setVaultLocked(locked);
        }
      }

      unsubs.push(
        await listenEvent<ApprovalRequest>("approval:updated", (payload) => {
          hydrateRequest(payload);
        }),
      );
      unsubs.push(
        await listenEvent<boolean>("vault:lock-changed", (locked) => {
          setVaultLocked(locked);
        }),
      );
    })();

    return () => {
      disposed = true;
      unsubs.forEach((fn) => fn());
    };
  }, [inlineRequest, inlineLocked, hydrateRequest]);

  const profiles: SecretProfile[] = request?.availableProfiles ?? [];
  const profileMap = useMemo(
    () => new Map(profiles.map((p) => [p.id, p])),
    [profiles],
  );

  const selectedItems = useMemo(() => {
    if (!request) return [];
    return request.items
      .filter((item) => checkedSlots[item.slot])
      .map((item) => ({
        slot: item.slot,
        profileId: chosenProfileIds[item.slot] ?? item.requestedProfileId,
        mappings: item.mappings,
      }));
  }, [request, checkedSlots, chosenProfileIds]);

  const hasHighSensitivity = useMemo(() => {
    return selectedItems.some((s) => profileMap.get(s.profileId)?.highSensitivity);
  }, [selectedItems, profileMap]);

  const needsBiometric = vaultLocked || hasHighSensitivity;

  const finalize = useCallback(
    async (decision: ApprovalDecision) => {
      if (!request || verifying) return;

      const doResolve = async (unlockedDuring: boolean) => {
        const resolution: ApprovalResolution = {
          requestId: request.id,
          decision,
          projectName: request.projectName,
          projectPath: request.projectPath,
          sourceLabel: request.sourceLabel,
          isIncremental: request.isIncremental,
          selected: selectedItems,
          unlockedDuringApproval: unlockedDuring,
          resolvedAt: new Date().toISOString(),
        };
        if (onInlineResolve) {
          onInlineResolve(resolution);
        } else {
          await invokeResolveApproval(resolution);
        }
        setVerifying(false);
      };

      if (decision !== "reject" && needsBiometric) {
        setVerifying(true);
        window.setTimeout(() => {
          void doResolve(vaultLocked);
        }, 480);
        return;
      }

      await doResolve(false);
    },
    [request, verifying, selectedItems, needsBiometric, vaultLocked, onInlineResolve],
  );

  // Keyboard shortcuts: Esc rejects, Enter approves
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!request) return;
      if (e.key === "Escape") {
        e.preventDefault();
        void finalize("reject");
      } else if (e.key === "Enter" && selectedItems.length > 0 && !verifying) {
        const tag = (e.target as HTMLElement | null)?.tagName;
        if (tag === "SELECT" || tag === "BUTTON") return;
        e.preventDefault();
        void finalize("approve_bind");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [request, selectedItems.length, verifying, finalize]);

  const tomlPreview = useMemo(() => {
    if (!request) return "";
    return selectionToForkToml(request.projectName, selectedItems, profiles);
  }, [request, selectedItems, profiles]);

  if (!request) {
    return (
      <div className="flex h-screen items-center justify-center bg-white text-xs text-zinc-400">
        等待授权请求...
      </div>
    );
  }

  return (
    <div
      className={cn(
        "flex flex-col overflow-hidden bg-white text-zinc-900",
        inlineRequest
          ? "h-[540px] w-[440px] rounded-2xl border border-zinc-200 shadow-[0_20px_60px_rgba(0,0,0,0.16)]"
          : "h-screen w-screen border border-zinc-200",
      )}
    >
      {/* Draggable header */}
      <div
        data-tauri-drag-region
        className="flex shrink-0 cursor-move items-center justify-between border-b border-zinc-100 px-4 py-3 select-none"
      >
        <div
          data-tauri-drag-region
          className="flex items-center gap-2 pointer-events-none"
        >
          <ForkLogo size={20} />
          <span className="text-[13px] font-semibold tracking-tight text-zinc-900">
            凭证授权请求
          </span>
        </div>

        <div className="flex items-center gap-2">
          <Badge variant={vaultLocked ? "amber" : "emerald"}>
            {vaultLocked ? (
              <>
                <Lock className="h-3 w-3" />
                已锁定
              </>
            ) : (
              <>
                <LockOpen className="h-3 w-3" />
                已解锁
              </>
            )}
          </Badge>
          <button
            type="button"
            onClick={() => void finalize("reject")}
            className="flex h-6 w-6 items-center justify-center rounded-md text-zinc-400 transition-colors hover:bg-zinc-100 hover:text-zinc-700 cursor-pointer"
            title="拒绝并关闭 (Esc)"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Project banner */}
      <div className="shrink-0 border-b border-zinc-100 bg-zinc-50/70 px-4 py-3">
        <div className="flex items-center justify-between gap-2">
          <h2 className="truncate text-[15px] font-semibold tracking-tight text-zinc-900">
            {request.projectName}
          </h2>
          <Badge variant={request.isIncremental ? "sky" : "default"}>
            {request.isIncremental
              ? `增量 · ${request.items.length} 项`
              : `批量 · ${request.items.length} 项`}
          </Badge>
        </div>
        <p className="mt-0.5 truncate font-mono text-[11px] text-zinc-500">
          {request.projectPath}
        </p>
        <p className="mt-1.5 text-[11px] text-zinc-500">
          来源：<span className="font-medium text-zinc-700">{request.sourceLabel}</span> · 仅注入运行时，Agent 不可读明文
        </p>
      </div>

      {/* Scrollable profile checklist */}
      <div className="flex-1 space-y-2 overflow-y-auto px-4 py-3">
        {request.items.map((item) => {
          const checked = !!checkedSlots[item.slot];
          const chosenId = chosenProfileIds[item.slot] ?? item.requestedProfileId;
          const activeProfile = profileMap.get(chosenId);
          const alternatives = profiles.filter((p) => p.category === item.category);
          const catMeta = CATEGORY_META[item.category];
          const isExpanded = !!expandedSlots[item.slot];
          const fileCount = item.mappings.filter((m) => m.isFile).length;

          return (
            <div
              key={item.slot}
              className={cn(
                "overflow-hidden rounded-xl border transition-colors",
                checked
                  ? activeProfile?.highSensitivity
                    ? "border-amber-200 bg-white"
                    : "border-zinc-200 bg-white"
                  : "border-zinc-200/60 bg-zinc-50/60 opacity-70",
              )}
            >
              <div
                onClick={() =>
                  setExpandedSlots((prev) => ({
                    ...prev,
                    [item.slot]: !prev[item.slot],
                  }))
                }
                className="flex cursor-pointer items-start gap-2.5 px-3 py-2.5"
              >
                <div className="pt-0.5">
                  <Checkbox
                    checked={checked}
                    onCheckedChange={(v) =>
                      setCheckedSlots((prev) => ({ ...prev, [item.slot]: v }))
                    }
                  />
                </div>

                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="text-[13px] font-semibold text-zinc-900">
                      {activeProfile?.name ?? item.slot}
                    </span>
                    <span
                      className={cn(
                        "inline-flex items-center gap-1 rounded border px-1.5 py-0 text-[10px] font-medium leading-4",
                        catMeta.badgeClass,
                      )}
                    >
                      {catMeta.label}
                    </span>
                    {activeProfile?.highSensitivity && (
                      <Badge variant="amber" className="py-0 text-[10px]">
                        <ShieldAlert className="h-2.5 w-2.5" />
                        高敏
                      </Badge>
                    )}
                  </div>

                  {item.reason && (
                    <p className="mt-0.5 text-[11px] text-zinc-500">{item.reason}</p>
                  )}

                  <div className="mt-1.5 flex flex-wrap items-center gap-2">
                    {alternatives.length > 1 ? (
                      <select
                        value={chosenId}
                        onClick={(e) => e.stopPropagation()}
                        onChange={(e) =>
                          setChosenProfileIds((prev) => ({
                            ...prev,
                            [item.slot]: e.target.value,
                          }))
                        }
                        className="h-6 rounded-md border border-zinc-200 bg-zinc-50 px-1.5 font-mono text-[11px] text-zinc-700 hover:border-zinc-300 focus:outline-none cursor-pointer"
                      >
                        {alternatives.map((alt) => (
                          <option key={alt.id} value={alt.id}>
                            切换：{alt.slug}（{alt.name}）
                          </option>
                        ))}
                      </select>
                    ) : (
                      <code className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-[10px] text-zinc-600">
                        {activeProfile?.slug ?? item.slot}
                      </code>
                    )}
                    <span className="text-[11px] text-zinc-400">
                      {item.mappings.length} 个映射
                      {fileCount > 0 ? ` · 含 ${fileCount} 临时文件` : ""}
                    </span>
                  </div>
                </div>

                <div className="pt-1 text-zinc-400">
                  {isExpanded ? (
                    <ChevronDown className="h-3.5 w-3.5" />
                  ) : (
                    <ChevronRight className="h-3.5 w-3.5" />
                  )}
                </div>
              </div>

              {isExpanded && (
                <div className="space-y-1 border-t border-zinc-100 bg-zinc-50/70 px-3 py-2">
                  {item.mappings.map((m) => (
                    <div
                      key={m.envVar}
                      className="flex items-center justify-between gap-2 text-[11px]"
                    >
                      <span className="flex min-w-0 items-center gap-1 truncate font-mono text-zinc-700">
                        {m.isFile && (
                          <FileJson className="h-3 w-3 shrink-0 text-sky-600" />
                        )}
                        {m.envVar}
                      </span>
                      <span className="shrink-0 font-mono text-[10px] text-zinc-400">
                        ← {m.fieldKey}
                        {m.isFile ? " [临时挂载]" : ""}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          );
        })}

        {/* Collapsible fork.toml preview */}
        <div className="rounded-xl border border-zinc-200/80 bg-zinc-50/60">
          <button
            type="button"
            onClick={() => setShowToml((v) => !v)}
            className="flex w-full items-center justify-between px-3 py-2 text-[11px] font-medium text-zinc-600 transition-colors hover:text-zinc-900 cursor-pointer"
          >
            <span className="flex items-center gap-1.5">
              <FileCode2 className="h-3.5 w-3.5 text-zinc-400" />
              预览生成的 fork.toml（零明文）
            </span>
            {showToml ? (
              <ChevronDown className="h-3.5 w-3.5 text-zinc-400" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 text-zinc-400" />
            )}
          </button>
          {showToml && (
            <pre className="overflow-x-auto border-t border-zinc-200/70 bg-white px-3 py-2 font-mono text-[10px] leading-relaxed text-zinc-700 rounded-b-xl">
              {tomlPreview || "# 未勾选任何凭证包"}
            </pre>
          )}
        </div>
      </div>

      {/* Inline simulated biometric state */}
      {verifying && (
        <div className="shrink-0 border-t border-emerald-100 bg-emerald-50/90 px-4 py-2 text-center text-xs font-medium text-emerald-800">
          <span className="inline-flex items-center gap-1.5">
            <Fingerprint className="h-3.5 w-3.5 animate-pulse" />
            正在模拟 Windows Hello 一次性解锁并批量授权...
          </span>
        </div>
      )}

      {/* Footer */}
      <div className="shrink-0 border-t border-zinc-200 bg-zinc-50/80 px-4 py-3">
        <div className="flex items-center justify-between gap-2">
          <Button
            variant="ghost"
            size="sm"
            disabled={verifying}
            onClick={() => void finalize("reject")}
          >
            拒绝
          </Button>
          <div className="flex items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              disabled={selectedItems.length === 0 || verifying}
              onClick={() => void finalize("allow_once")}
            >
              仅本次允许
            </Button>
            <Button
              size="sm"
              disabled={selectedItems.length === 0 || verifying}
              onClick={() => void finalize("approve_bind")}
            >
              {needsBiometric && <Fingerprint className="h-3.5 w-3.5" />}
              {needsBiometric
                ? `解锁并批准 (${selectedItems.length})`
                : `批准并绑定 (${selectedItems.length})`}
            </Button>
          </div>
        </div>
        <div className="mt-2 flex items-center justify-between text-[10px] text-zinc-400">
          <span>
            {needsBiometric
              ? hasHighSensitivity && !vaultLocked
                ? "含高敏凭证，将触发一次生物识别"
                : "仅需 1 次指纹，同时完成解锁与批量绑定"
              : "会话已解锁，本次点击无需再按指纹"}
          </span>
          <span className="font-mono">Esc / Enter</span>
        </div>
      </div>
    </div>
  );
}
