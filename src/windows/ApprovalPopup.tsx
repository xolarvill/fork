import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Eye,
  EyeOff,
  FileCode2,
  FileJson,
  Fingerprint,
  Lock,
  LockOpen,
  MessageSquareText,
  ShieldAlert,
  Upload,
  X,
} from "lucide-react";
import { ForkLogo } from "@/components/ForkLogo";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox, Input, Select } from "@/components/ui/primitives";
import { selectionToForkToml } from "@/lib/forkToml";
import {
  invokeGetPendingApproval,
  invokeGetVaultStatus,
  invokeResolveApproval,
  invokeUnlockWithBiometric,
  invokeUnlockWithPassphrase,
  isMacOS,
  isTauriRuntime,
  listenEvent,
} from "@/lib/tauriBridge";
import { CATEGORY_META, cn } from "@/lib/utils";
import type {
  ApprovalDecision,
  ApprovalItemMode,
  ApprovalProfileRequest,
  ApprovalRequest,
  ApprovalResolution,
  ApprovalSelection,
  CatalogProfile,
  ProfileCategory,
  SecretField,
} from "@/types/fork";

interface DraftState {
  name: string;
  slug: string;
  category: ProfileCategory;
  highSensitivity: boolean;
  fields: SecretField[];
}

const DRAFT_OPTION_PREFIX = "__draft__:";

const CATEGORY_OPTIONS: { value: ProfileCategory; label: string }[] = [
  { value: "shopify", label: "Shopify" },
  { value: "google", label: "Google" },
  { value: "meta", label: "Meta" },
  { value: "ai", label: "AI" },
  { value: "ads", label: "广告 / 支付" },
  { value: "custom", label: "自定义" },
];

function effectiveMode(item: ApprovalProfileRequest): ApprovalItemMode {
  return item.mode ?? "bind_existing";
}

function buildInitialDraft(item: ApprovalProfileRequest): DraftState | null {
  if (!item.draft) return null;
  return {
    name: item.draft.suggestedName,
    slug: item.draft.suggestedSlug,
    category: item.draft.category,
    highSensitivity: item.draft.highSensitivity,
    fields: item.draft.fields.map((f) => ({
      key: f.key,
      label: f.label,
      kind: f.kind,
      value: f.defaultValue ?? "",
      fileName: f.sourceFile,
    })),
  };
}

export function ApprovalPopup() {
  const [request, setRequest] = useState<ApprovalRequest | null>(null);
  const [vaultLocked, setVaultLocked] = useState<boolean>(false);
  const [biometricEnrolled, setBiometricEnrolled] = useState<boolean>(false);
  const [checkedSlots, setCheckedSlots] = useState<Record<string, boolean>>({});
  const [chosenProfileIds, setChosenProfileIds] = useState<
    Record<string, string>
  >({});
  const [drafts, setDrafts] = useState<Record<string, DraftState>>({});
  const [revealedFields, setRevealedFields] = useState<Record<string, boolean>>(
    {},
  );
  const [expandedSlots, setExpandedSlots] = useState<Record<string, boolean>>(
    {},
  );
  const [showToml, setShowToml] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const [needPassphraseFallback, setNeedPassphraseFallback] = useState(false);
  const [passphrase, setPassphrase] = useState("");
  const [error, setError] = useState<string | null>(null);
  const mac = isMacOS();
  const fileInputRefs = useRef<Record<string, HTMLInputElement | null>>({});

  const hydrateRequest = useCallback((req: ApprovalRequest | null) => {
    setRequest(req);
    setVerifying(false);
    setShowToml(false);
    setError(null);
    setNeedPassphraseFallback(false);
    setPassphrase("");
    setRevealedFields({});
    if (!req) return;
    if (typeof req.biometricEnrolled === "boolean") {
      setBiometricEnrolled(req.biometricEnrolled);
    }
    const checks: Record<string, boolean> = {};
    const chosen: Record<string, string> = {};
    const expanded: Record<string, boolean> = {};
    const nextDrafts: Record<string, DraftState> = {};

    req.items.forEach((item, idx) => {
      const mode = effectiveMode(item);
      checks[item.slot] = true;
      const draftState = buildInitialDraft(item);
      if (draftState) {
        nextDrafts[item.slot] = draftState;
      }
      if (mode === "create_new" || mode === "import_from_source") {
        chosen[item.slot] = item.draft?.matchedExistingProfileId
          ? item.draft.matchedExistingProfileId
          : `${DRAFT_OPTION_PREFIX}${item.slot}`;
        expanded[item.slot] = true;
      } else {
        chosen[item.slot] = item.requestedProfileId;
        expanded[item.slot] = idx === 0;
      }
    });

    setCheckedSlots(checks);
    setChosenProfileIds(chosen);
    setExpandedSlots(expanded);
    setDrafts(nextDrafts);
  }, []);

  useEffect(() => {
    let disposed = false;
    const unsubs: Array<() => void> = [];

    (async () => {
      if (isTauriRuntime()) {
        const [pending, status] = await Promise.all([
          invokeGetPendingApproval(),
          invokeGetVaultStatus(),
        ]);
        if (!disposed) {
          hydrateRequest(pending);
          setVaultLocked(status.locked);
          setBiometricEnrolled(status.biometricEnrolled);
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
  }, [hydrateRequest]);

  const profiles: CatalogProfile[] = request?.availableProfiles ?? [];
  const profileMap = useMemo(
    () => new Map(profiles.map((p) => [p.id, p])),
    [profiles],
  );
  const existingSlugs = useMemo(
    () => new Set(profiles.map((p) => p.slug)),
    [profiles],
  );

  const isDraftActive = useCallback(
    (item: ApprovalProfileRequest) => {
      const choice = chosenProfileIds[item.slot];
      return (
        choice?.startsWith(DRAFT_OPTION_PREFIX) &&
        Boolean(drafts[item.slot]) &&
        effectiveMode(item) !== "bind_existing"
      );
    },
    [chosenProfileIds, drafts],
  );

  const selectedItems: ApprovalSelection[] = useMemo(() => {
    if (!request) return [];
    return request.items
      .filter((item) => checkedSlots[item.slot])
      .map((item) => {
        if (isDraftActive(item)) {
          const d = drafts[item.slot];
          return {
            slot: item.slot,
            profileId: `${DRAFT_OPTION_PREFIX}${item.slot}`,
            mappings: item.mappings,
            createdProfile: {
              slug: d.slug.trim(),
              name: d.name.trim() || d.slug.trim(),
              category: d.category,
              highSensitivity: d.highSensitivity,
              fields: d.fields,
            },
          };
        }
        return {
          slot: item.slot,
          profileId: chosenProfileIds[item.slot] ?? item.requestedProfileId,
          mappings: item.mappings,
        };
      });
  }, [request, checkedSlots, chosenProfileIds, drafts, isDraftActive]);

  const hasImportSelected = useMemo(() => {
    if (!request) return false;
    return request.items.some(
      (item) =>
        checkedSlots[item.slot] &&
        isDraftActive(item) &&
        effectiveMode(item) === "import_from_source",
    );
  }, [request, checkedSlots, isDraftActive]);

  const hasCreateSelected = useMemo(() => {
    if (!request) return false;
    return request.items.some(
      (item) =>
        checkedSlots[item.slot] &&
        isDraftActive(item) &&
        effectiveMode(item) === "create_new",
    );
  }, [request, checkedSlots, isDraftActive]);

  const hasNewProfileAction = hasImportSelected || hasCreateSelected;

  const validationError = useMemo(() => {
    if (!request) return null;
    const batchSlugs = new Set<string>();
    for (const item of request.items) {
      if (!checkedSlots[item.slot] || !isDraftActive(item)) continue;
      const d = drafts[item.slot];
      const slug = d.slug.trim();
      if (!slug) return `${item.slot}：标识不能为空`;
      if (existingSlugs.has(slug)) {
        return `标识 "${slug}" 已存在，请改名或切换为复用已有凭证`;
      }
      if (batchSlugs.has(slug)) {
        return `本次请求中存在重复标识 "${slug}"`;
      }
      batchSlugs.add(slug);
      if (effectiveMode(item) === "create_new") {
        for (const f of d.fields) {
          if (!f.value.trim()) {
            return `${slug}：请填写 ${f.key}`;
          }
        }
      }
    }
    return null;
  }, [request, checkedSlots, isDraftActive, drafts, existingSlugs]);

  const hasHighSensitivity = useMemo(() => {
    return selectedItems.some((s) =>
      s.createdProfile
        ? s.createdProfile.highSensitivity
        : profileMap.get(s.profileId)?.highSensitivity,
    );
  }, [selectedItems, profileMap]);

  const needsAuth = vaultLocked || hasHighSensitivity;

  const commitResolution = useCallback(
    async (decision: ApprovalDecision, unlockedDuring: boolean) => {
      if (!request) return;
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
      await invokeResolveApproval(resolution);
    },
    [request, selectedItems],
  );

  const finalize = useCallback(
    async (decision: ApprovalDecision) => {
      if (!request || verifying) return;
      setError(null);

      if (decision === "reject") {
        await commitResolution("reject", false);
        return;
      }

      if (validationError) {
        setError(validationError);
        return;
      }

      if (!needsAuth) {
        await commitResolution(decision, false);
        return;
      }

      if (!biometricEnrolled && !needPassphraseFallback) {
        setNeedPassphraseFallback(true);
        return;
      }

      if (needPassphraseFallback) {
        if (!passphrase) {
          setError("请输入主密码");
          return;
        }
        setVerifying(true);
        try {
          await invokeUnlockWithPassphrase(passphrase);
          await commitResolution(decision, true);
        } catch (err) {
          setError(String(err));
        } finally {
          setVerifying(false);
        }
        return;
      }

      setVerifying(true);
      try {
        await invokeUnlockWithBiometric();
        await commitResolution(decision, vaultLocked);
      } catch (err) {
        setError(String(err));
        setNeedPassphraseFallback(true);
      } finally {
        setVerifying(false);
      }
    },
    [
      request,
      verifying,
      validationError,
      needsAuth,
      biometricEnrolled,
      needPassphraseFallback,
      passphrase,
      vaultLocked,
      commitResolution,
    ],
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!request) return;
      if (e.key === "Escape") {
        e.preventDefault();
        void finalize("reject");
      } else if (
        e.key === "Enter" &&
        selectedItems.length > 0 &&
        !verifying &&
        !validationError
      ) {
        const tag = (e.target as HTMLElement | null)?.tagName;
        if (tag === "SELECT" || tag === "BUTTON" || tag === "TEXTAREA") return;
        e.preventDefault();
        void finalize("approve_bind");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [request, selectedItems.length, verifying, validationError, finalize]);

  const tomlPreview = useMemo(() => {
    if (!request) return "";
    return selectionToForkToml(request.projectName, selectedItems, profiles);
  }, [request, selectedItems, profiles]);

  const updateDraft = (slot: string, patch: Partial<DraftState>) => {
    setDrafts((prev) => ({
      ...prev,
      [slot]: { ...prev[slot], ...patch },
    }));
  };

  const updateDraftField = (
    slot: string,
    fieldKey: string,
    patch: Partial<SecretField>,
  ) => {
    setDrafts((prev) => ({
      ...prev,
      [slot]: {
        ...prev[slot],
        fields: prev[slot].fields.map((f) =>
          f.key === fieldKey ? { ...f, ...patch } : f,
        ),
      },
    }));
  };

  const handleJsonFile = (slot: string, fieldKey: string, file: File) => {
    const reader = new FileReader();
    reader.onload = () => {
      const content = String(reader.result ?? "");
      updateDraftField(slot, fieldKey, { value: content, fileName: file.name });
    };
    reader.readAsText(file);
  };

  if (!request) {
    return (
      <div className="flex h-screen items-center justify-center bg-white text-xs text-zinc-400">
        等待授权请求...
      </div>
    );
  }

  const headerTitle = request.items.some(
    (i) => effectiveMode(i) === "import_from_source",
  )
    ? "导入并绑定凭证"
    : request.items.some((i) => effectiveMode(i) === "create_new")
      ? "创建并授权凭证"
      : "凭证授权请求";

  const bindProject = request.bindProject !== false;
  const primaryLabel = hasImportSelected
    ? needsAuth
      ? `解锁并导入 (${selectedItems.length})`
      : `确认导入并绑定 (${selectedItems.length})`
    : hasCreateSelected
      ? !bindProject
        ? needsAuth
          ? `解锁并创建 (${selectedItems.length})`
          : `创建凭证 (${selectedItems.length})`
        : needsAuth
          ? `解锁并创建 (${selectedItems.length})`
          : `创建并绑定 (${selectedItems.length})`
      : needsAuth
        ? `解锁并批准 (${selectedItems.length})`
        : `批准并绑定 (${selectedItems.length})`;

  return (
    <div
      className={cn(
        "flex h-screen w-screen flex-col overflow-hidden bg-white text-zinc-900",
        isMacOS()
          ? "rounded-2xl border border-zinc-200"
          : isTauriRuntime()
            ? ""
            : "rounded-[8px] border border-zinc-200",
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
            {headerTitle}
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
        {request.projectPath && (
          <p className="mt-0.5 truncate font-mono text-[11px] text-zinc-500">
            {request.projectPath}
          </p>
        )}
        {request.requestReason && (
          <div className="mt-2.5 flex items-start gap-2 rounded-lg border border-zinc-200/90 bg-white px-3 py-2 shadow-[0_1px_2px_rgba(0,0,0,0.03)]">
            <MessageSquareText className="mt-0.5 h-3.5 w-3.5 shrink-0 text-zinc-500" />
            <div className="min-w-0 flex-1">
              <p
                title={request.requestReason}
                className="line-clamp-2 text-[12px] font-medium leading-relaxed text-zinc-800"
              >
                {request.requestReason}
              </p>
              <span className="mt-0.5 inline-block text-[10px] text-zinc-400">
                来自 {request.sourceLabel}
              </span>
            </div>
          </div>
        )}
        <div className={cn("flex flex-wrap items-center gap-2", request.requestReason ? "mt-2" : "mt-1")}>
          {!request.requestReason && (
            <span className="text-[11px] text-zinc-500">{request.sourceLabel}</span>
          )}
          {request.sourceFiles && request.sourceFiles.length > 0 && (
            <span className="rounded bg-zinc-200/60 px-1.5 py-0.5 text-[10px] text-zinc-600">
              来源：{request.sourceFiles.join(", ")}（原文件不会被修改或删除）
            </span>
          )}
        </div>
      </div>

      {/* Scrollable profile checklist */}
      <div className="flex-1 space-y-2.5 overflow-y-auto px-4 py-3">
        {request.items.map((item) => {
          const mode = effectiveMode(item);
          const checked = !!checkedSlots[item.slot];
          const draftActive = isDraftActive(item);
          const draft = drafts[item.slot];
          const chosenId = chosenProfileIds[item.slot] ?? item.requestedProfileId;
          const activeProfile = draftActive ? undefined : profileMap.get(chosenId);
          const displayCategory = draftActive && draft ? draft.category : activeProfile?.category ?? item.category;
          const displayHighSens = draftActive && draft ? draft.highSensitivity : Boolean(activeProfile?.highSensitivity);
          const catMeta = CATEGORY_META[displayCategory];
          const isExpanded = !!expandedSlots[item.slot];
          const fileCount = item.mappings.filter((m) => m.isFile).length;
          const hasDraftOption = Boolean(draft) && mode !== "bind_existing";
          const alternatives = hasDraftOption
            ? profiles
            : profiles.filter((p) => p.category === item.category);

          return (
            <div
              key={item.slot}
              className={cn(
                "overflow-hidden rounded-xl border transition-colors",
                checked
                  ? displayHighSens
                    ? "border-amber-200 bg-white"
                    : mode === "create_new" && draftActive
                      ? "border-sky-200 bg-white"
                      : mode === "import_from_source" && draftActive
                        ? "border-emerald-200 bg-white"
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
                      {draftActive && draft
                        ? draft.name || draft.slug
                        : activeProfile?.name ?? item.slot}
                    </span>
                    <span
                      className={cn(
                        "inline-flex items-center gap-1 rounded border px-1.5 py-0 text-[10px] font-medium leading-4",
                        catMeta.badgeClass,
                      )}
                    >
                      {catMeta.label}
                    </span>
                    {draftActive && mode === "create_new" && (
                      <Badge variant="sky" className="py-0 text-[10px]">
                        新建
                      </Badge>
                    )}
                    {draftActive && mode === "import_from_source" && (
                      <Badge variant="emerald" className="py-0 text-[10px]">
                        导入
                      </Badge>
                    )}
                    {displayHighSens && (
                      <Badge variant="amber" className="py-0 text-[10px]">
                        <ShieldAlert className="h-2.5 w-2.5" />
                        高敏
                      </Badge>
                    )}
                  </div>

                  {item.reason && (
                    <p
                      title={item.reason}
                      className="mt-1 truncate text-[11px] leading-snug text-zinc-500"
                    >
                      {item.reason}
                    </p>
                  )}

                  <div className="mt-1.5 flex flex-wrap items-center gap-2">
                    {hasDraftOption || alternatives.length > 1 ? (
                      <Select
                        value={chosenId}
                        onClick={(e) => e.stopPropagation()}
                        onChange={(e) => {
                          const nextVal = e.target.value;
                          setChosenProfileIds((prev) => ({
                            ...prev,
                            [item.slot]: nextVal,
                          }));
                          if (nextVal.startsWith(DRAFT_OPTION_PREFIX)) {
                            setExpandedSlots((prev) => ({
                              ...prev,
                              [item.slot]: true,
                            }));
                          }
                        }}
                        className="h-6 rounded-md bg-zinc-50 pr-6 pl-1.5 font-mono text-[11px] text-zinc-700 hover:border-zinc-300"
                      >
                        {hasDraftOption && draft && (
                          <option value={`${DRAFT_OPTION_PREFIX}${item.slot}`}>
                            {mode === "import_from_source" ? "导入：" : "新建："}
                            {draft.slug || item.slot}
                          </option>
                        )}
                        {alternatives.map((alt) => (
                          <option key={alt.id} value={alt.id}>
                            复用：{alt.slug}
                          </option>
                        ))}
                      </Select>
                    ) : (
                      <code className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-[10px] text-zinc-600">
                        {activeProfile?.slug ?? item.slot}
                      </code>
                    )}
                    <span className="text-[11px] text-zinc-400">
                      {item.mappings.length} 个映射
                      {fileCount > 0 ? ` · ${fileCount} 临时文件` : ""}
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
                <div className="border-t border-zinc-100 bg-zinc-50/70 px-3 py-2.5">
                  {draftActive && draft ? (
                    <div className="space-y-2.5">
                      {/* Profile metadata */}
                      <div className="grid grid-cols-12 gap-2">
                        <div className="col-span-5">
                          <label className="mb-0.5 block text-[10px] text-zinc-500">
                            名称
                          </label>
                          <Input
                            value={draft.name}
                            onChange={(e) =>
                              updateDraft(item.slot, { name: e.target.value })
                            }
                            className="h-7 bg-white text-xs"
                          />
                        </div>
                        <div className="col-span-4">
                          <label className="mb-0.5 block text-[10px] text-zinc-500">
                            标识
                          </label>
                          <Input
                            value={draft.slug}
                            onChange={(e) =>
                              updateDraft(item.slot, { slug: e.target.value })
                            }
                            className="h-7 bg-white font-mono text-[11px]"
                          />
                        </div>
                        <div className="col-span-3">
                          <label className="mb-0.5 block text-[10px] text-zinc-500">
                            分类
                          </label>
                          <Select
                            value={draft.category}
                            onChange={(e) =>
                              updateDraft(item.slot, {
                                category: e.target.value as ProfileCategory,
                              })
                            }
                            className="h-7 bg-white text-[11px]"
                          >
                            {CATEGORY_OPTIONS.map((opt) => (
                              <option key={opt.value} value={opt.value}>
                                {opt.label}
                              </option>
                            ))}
                          </Select>
                        </div>
                      </div>

                      {/* Fields */}
                      {mode === "import_from_source" ? (
                        <div className="space-y-1.5 rounded-lg border border-zinc-200/80 bg-white px-2.5 py-2">
                          {(item.draft?.fields ?? []).map((df) => {
                            const mapping = item.mappings.find(
                              (m) => m.fieldKey === df.key,
                            );
                            return (
                              <div
                                key={df.key}
                                className="flex items-center justify-between gap-2 text-[11px]"
                              >
                                <div className="min-w-0 truncate">
                                  <span className="font-mono text-zinc-800">
                                    {mapping?.envVar ?? df.key}
                                  </span>
                                  <span className="mx-1 text-zinc-300">→</span>
                                  <span className="font-mono text-[10px] text-zinc-500">
                                    {df.key}
                                  </span>
                                </div>
                                <div className="flex shrink-0 items-center gap-1.5">
                                  <code className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-[10px] text-zinc-600">
                                    {df.maskedPreview ?? "••••"}
                                  </code>
                                  {df.sourceFile && (
                                    <span className="text-[10px] text-zinc-400">
                                      {df.sourceFile}
                                    </span>
                                  )}
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      ) : (
                        <div className="space-y-2">
                          {draft.fields.map((f) => {
                            const mapping = item.mappings.find(
                              (m) => m.fieldKey === f.key,
                            );
                            const revealKey = `${item.slot}:${f.key}`;
                            const revealed = !!revealedFields[revealKey];
                            if (f.kind === "file") {
                              return (
                                <div key={f.key} className="space-y-1">
                                  <div className="flex items-center justify-between text-[10px] text-zinc-500">
                                    <span className="font-mono">{f.key}</span>
                                    {mapping && (
                                      <span className="font-mono text-zinc-400">
                                        {mapping.envVar} [临时挂载]
                                      </span>
                                    )}
                                  </div>
                                  <div
                                    onDragOver={(e) => e.preventDefault()}
                                    onDrop={(e) => {
                                      e.preventDefault();
                                      const file = e.dataTransfer.files?.[0];
                                      if (file) {
                                        handleJsonFile(item.slot, f.key, file);
                                      }
                                    }}
                                    onClick={() =>
                                      fileInputRefs.current[revealKey]?.click()
                                    }
                                    className="flex cursor-pointer items-center gap-2 rounded-lg border border-dashed border-zinc-300 bg-white px-2.5 py-2 text-[11px] text-zinc-600 transition-colors hover:border-zinc-400"
                                  >
                                    <input
                                      ref={(el) => {
                                        fileInputRefs.current[revealKey] = el;
                                      }}
                                      type="file"
                                      accept=".json,application/json"
                                      className="hidden"
                                      onChange={(e) => {
                                        const file = e.target.files?.[0];
                                        if (file) {
                                          handleJsonFile(item.slot, f.key, file);
                                        }
                                      }}
                                    />
                                    <Upload className="h-3.5 w-3.5 shrink-0 text-zinc-400" />
                                    <span className="truncate">
                                      {f.value
                                        ? `已选择：${f.fileName || "credential.json"}`
                                        : "拖入或选择 .json 凭证文件"}
                                    </span>
                                  </div>
                                </div>
                              );
                            }
                            return (
                              <div key={f.key} className="space-y-1">
                                <div className="flex items-center justify-between text-[10px] text-zinc-500">
                                  <span className="font-medium">{f.label}</span>
                                  <span className="font-mono text-zinc-400">
                                    {mapping?.envVar ?? f.key}
                                  </span>
                                </div>
                                <div className="relative flex items-center">
                                  <Input
                                    type={
                                      f.kind === "secret" && !revealed
                                        ? "password"
                                        : "text"
                                    }
                                    value={f.value}
                                    placeholder={f.label}
                                    onChange={(e) =>
                                      updateDraftField(item.slot, f.key, {
                                        value: e.target.value,
                                      })
                                    }
                                    className="h-7 bg-white pr-7 font-mono text-[11px]"
                                  />
                                  {f.kind === "secret" && (
                                    <button
                                      type="button"
                                      onClick={() =>
                                        setRevealedFields((prev) => ({
                                          ...prev,
                                          [revealKey]: !prev[revealKey],
                                        }))
                                      }
                                      className="absolute right-2 text-zinc-400 hover:text-zinc-700 cursor-pointer"
                                    >
                                      {revealed ? (
                                        <EyeOff className="h-3 w-3" />
                                      ) : (
                                        <Eye className="h-3 w-3" />
                                      )}
                                    </button>
                                  )}
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  ) : (
                    <div className="space-y-1">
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
              )}
            </div>
          );
        })}

        {bindProject && (
          <div className="rounded-xl border border-zinc-200/80 bg-zinc-50/60">
            <button
              type="button"
              onClick={() => setShowToml((v) => !v)}
              className="flex w-full items-center justify-between px-3 py-2 text-[11px] font-medium text-zinc-600 transition-colors hover:text-zinc-900 cursor-pointer"
            >
              <span className="flex items-center gap-1.5">
                <FileCode2 className="h-3.5 w-3.5 text-zinc-400" />
                fork.toml
              </span>
              {showToml ? (
                <ChevronDown className="h-3.5 w-3.5 text-zinc-400" />
              ) : (
                <ChevronRight className="h-3.5 w-3.5 text-zinc-400" />
              )}
            </button>
            {showToml && (
              <pre className="overflow-x-auto rounded-b-xl border-t border-zinc-200/70 bg-white px-3 py-2 font-mono text-[10px] leading-relaxed text-zinc-700">
                {tomlPreview || "# 未勾选任何凭证包"}
              </pre>
            )}
          </div>
        )}
      </div>

      {/* Inline auth feedback / fallback */}
      {needPassphraseFallback && needsAuth && (
        <div className="shrink-0 border-t border-zinc-200 bg-zinc-50 px-4 py-2">
          <Input
            type="password"
            value={passphrase}
            onChange={(e) => setPassphrase(e.target.value)}
            placeholder="输入主密码以解锁并批准"
            autoFocus
          />
        </div>
      )}

      {(error || validationError) && (
        <div className="shrink-0 border-t border-rose-200 bg-rose-50 px-4 py-1.5 text-[11px] text-rose-700">
          {error || validationError}
        </div>
      )}

      {verifying && (
        <div className="shrink-0 border-t border-emerald-100 bg-emerald-50/90 px-4 py-2 text-center text-xs font-medium text-emerald-800">
          <span className="inline-flex items-center gap-1.5">
            <Fingerprint className="h-3.5 w-3.5 animate-pulse" />
            {needPassphraseFallback
              ? "正在解锁..."
              : mac
                ? "Touch ID 验证中..."
                : "Windows Hello 验证中..."}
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
            {!hasNewProfileAction && bindProject && (
              <Button
                variant="outline"
                size="sm"
                disabled={selectedItems.length === 0 || verifying}
                onClick={() => void finalize("allow_once")}
              >
                仅本次允许
              </Button>
            )}
            <Button
              size="sm"
              disabled={
                selectedItems.length === 0 ||
                verifying ||
                Boolean(validationError)
              }
              onClick={() => void finalize("approve_bind")}
            >
              {needsAuth && <Fingerprint className="h-3.5 w-3.5" />}
              {primaryLabel}
            </Button>
          </div>
        </div>
        <div className="mt-1.5 flex items-center justify-end text-[10px] text-zinc-400">
          <span className="font-mono">Esc / Enter</span>
        </div>
      </div>
    </div>
  );
}
