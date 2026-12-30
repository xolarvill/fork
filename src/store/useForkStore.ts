import { useCallback, useEffect, useRef, useState } from "react";
import {
  INITIAL_ACTIVITIES,
  INITIAL_PROFILES,
  INITIAL_PROJECTS,
  INITIAL_SETTINGS,
  INITIAL_SKILL_CLIENTS,
  MOCK_SCENARIOS,
} from "@/data/mockSeed";
import {
  invokeGetVaultLocked,
  invokeOpenApprovalPopup,
  invokeSetTrayIconStyle,
  invokeSetVaultLocked,
  isTauriRuntime,
  listenEvent,
} from "@/lib/tauriBridge";
import type {
  ActivityEntry,
  ApprovalRequest,
  ApprovalResolution,
  ProjectBinding,
  SecretProfile,
  SkillClient,
  VaultSettings,
} from "@/types/fork";

const STORAGE_KEY = "fork.mvp.state.v3";

interface PersistedState {
  profiles: SecretProfile[];
  projects: ProjectBinding[];
  activities: ActivityEntry[];
  settings: VaultSettings;
  skillClients: SkillClient[];
}

function loadState(): PersistedState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<PersistedState>;
      if (Array.isArray(parsed.profiles) && Array.isArray(parsed.projects)) {
        return {
          profiles: parsed.profiles,
          projects: parsed.projects,
          activities: parsed.activities ?? INITIAL_ACTIVITIES,
          settings: { ...INITIAL_SETTINGS, ...(parsed.settings ?? {}) },
          skillClients: parsed.skillClients ?? INITIAL_SKILL_CLIENTS,
        };
      }
    }
  } catch {
    // Fallback to initial seed
  }
  return {
    profiles: INITIAL_PROFILES,
    projects: INITIAL_PROJECTS,
    activities: INITIAL_ACTIVITIES,
    settings: INITIAL_SETTINGS,
    skillClients: INITIAL_SKILL_CLIENTS,
  };
}

export interface ToastMessage {
  id: string;
  title: string;
  description?: string;
  tone?: "neutral" | "emerald" | "amber" | "rose";
}

export function useForkStore() {
  const initial = loadState();
  const [profiles, setProfiles] = useState<SecretProfile[]>(initial.profiles);
  const [projects, setProjects] = useState<ProjectBinding[]>(initial.projects);
  const [activities, setActivities] = useState<ActivityEntry[]>(initial.activities);
  const [settings, setSettings] = useState<VaultSettings>(initial.settings);
  const [skillClients, setSkillClients] = useState<SkillClient[]>(initial.skillClients);
  const [vaultLocked, setVaultLockedState] = useState<boolean>(false);
  const [browserApproval, setBrowserApproval] = useState<ApprovalRequest | null>(null);
  const [toast, setToast] = useState<ToastMessage | null>(null);

  const profilesRef = useRef(profiles);
  profilesRef.current = profiles;

  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback(
    (title: string, description?: string, tone: ToastMessage["tone"] = "neutral") => {
      if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
      setToast({ id: crypto.randomUUID(), title, description, tone });
      toastTimerRef.current = window.setTimeout(() => setToast(null), 3200);
    },
    [],
  );

  useEffect(() => {
    const payload: PersistedState = {
      profiles,
      projects,
      activities,
      settings,
      skillClients,
    };
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // Ignore quota errors in MVP
    }
  }, [profiles, projects, activities, settings, skillClients]);

  useEffect(() => {
    void invokeSetTrayIconStyle(settings.trayIconStyle);
  }, [settings.trayIconStyle]);

  const applyResolution = useCallback(
    (res: ApprovalResolution) => {
      const profileMap = new Map(profilesRef.current.map((p) => [p.id, p]));
      const selectedSlugs = res.selected.map(
        (s) => profileMap.get(s.profileId)?.slug ?? s.slot,
      );

      if (res.unlockedDuringApproval) {
        setVaultLockedState(false);
      }

      if (res.decision === "reject") {
        setActivities((prev) => [
          {
            id: `act-${crypto.randomUUID()}`,
            timestamp: res.resolvedAt,
            type: "rejected",
            projectName: res.projectName,
            profileSlugs: selectedSlugs,
            summary: `已拒绝来自 ${res.sourceLabel} 的授权请求`,
          },
          ...prev,
        ]);
        showToast("已拒绝授权请求", `${res.projectName} 未获得凭证权限`, "rose");
        return;
      }

      if (res.decision === "allow_once") {
        setActivities((prev) => [
          {
            id: `act-${crypto.randomUUID()}`,
            timestamp: res.resolvedAt,
            type: "once",
            projectName: res.projectName,
            profileSlugs: selectedSlugs,
            summary: `仅本次允许 ${selectedSlugs.length} 个凭证包（未写入永久绑定）`,
          },
          ...prev,
        ]);
        showToast(
          "已允许本次运行",
          `${res.projectName} · ${selectedSlugs.join(", ")}`,
          "emerald",
        );
        return;
      }

      // approve_bind
      setProjects((prev) => {
        const existing = prev.find(
          (p) => p.name === res.projectName || p.path === res.projectPath,
        );
        if (!existing) {
          const created: ProjectBinding = {
            id: `proj-${crypto.randomUUID()}`,
            name: res.projectName,
            path: res.projectPath,
            status: "active",
            hasLocalEnvCopy: false,
            approvedAt: res.resolvedAt,
            lastUsedAt: res.resolvedAt,
            bindings: res.selected.map((s) => ({
              slot: s.slot,
              profileId: s.profileId,
              mappings: s.mappings,
            })),
          };
          return [created, ...prev];
        }

        const nextBindings = [...existing.bindings];
        for (const s of res.selected) {
          const idx = nextBindings.findIndex((b) => b.slot === s.slot);
          const item = {
            slot: s.slot,
            profileId: s.profileId,
            mappings: s.mappings,
          };
          if (idx >= 0) nextBindings[idx] = item;
          else nextBindings.push(item);
        }

        return prev.map((p) =>
          p.id === existing.id
            ? {
                ...p,
                status: "active",
                bindings: nextBindings,
                lastUsedAt: res.resolvedAt,
                approvedAt: res.resolvedAt,
              }
            : p,
        );
      });

      setActivities((prev) => [
        {
          id: `act-${crypto.randomUUID()}`,
          timestamp: res.resolvedAt,
          type: "approval",
          projectName: res.projectName,
          profileSlugs: selectedSlugs,
          summary: `${res.isIncremental ? "增量" : "一次性批量"}批准并绑定 ${selectedSlugs.length} 个凭证包${res.unlockedDuringApproval ? "（含生物识别解锁）" : ""}`,
        },
        ...prev,
      ]);

      showToast(
        res.unlockedDuringApproval ? "已解锁并完成批量绑定" : "已批准并绑定",
        `${res.projectName} · ${selectedSlugs.join(", ")}`,
        "emerald",
      );
    },
    [showToast],
  );

  const triggerMockScenario = useCallback(
    async (scenarioKey: string) => {
      const scenario =
        MOCK_SCENARIOS.find((s) => s.key === scenarioKey) ?? MOCK_SCENARIOS[0];
      const req: ApprovalRequest = {
        id: `req-${crypto.randomUUID()}`,
        scenarioKey: scenario.key,
        projectName: scenario.projectName,
        projectPath: scenario.projectPath,
        sourceLabel: scenario.sourceLabel,
        isIncremental: scenario.isIncremental,
        items: scenario.items,
        requestedAt: new Date().toISOString(),
        availableProfiles: profilesRef.current,
      };

      const openedNative = await invokeOpenApprovalPopup(req);
      if (!openedNative) {
        setBrowserApproval(req);
      }
    },
    [],
  );

  useEffect(() => {
    let disposed = false;
    const unsubs: Array<() => void> = [];

    (async () => {
      if (isTauriRuntime()) {
        const locked = await invokeGetVaultLocked();
        if (!disposed) setVaultLockedState(locked);
      }

      unsubs.push(
        await listenEvent<ApprovalResolution>("approval:resolved", (res) => {
          applyResolution(res);
        }),
      );
      unsubs.push(
        await listenEvent<boolean>("vault:lock-changed", (locked) => {
          setVaultLockedState(locked);
        }),
      );
      unsubs.push(
        await listenEvent<string>("tray:trigger-mock-request", (scenarioKey) => {
          triggerMockScenario(scenarioKey || "finance-batch");
        }),
      );
    })();

    return () => {
      disposed = true;
      unsubs.forEach((fn) => fn());
    };
  }, [applyResolution, triggerMockScenario]);

  const setVaultLocked = useCallback(
    async (locked: boolean) => {
      setVaultLockedState(locked);
      await invokeSetVaultLocked(locked);
      showToast(
        locked ? "金库已锁定" : "金库已解锁",
        undefined,
        locked ? "amber" : "emerald",
      );
    },
    [showToast],
  );

  const upsertProfile = useCallback(
    (profile: SecretProfile, isNew: boolean) => {
      setProfiles((prev) => {
        if (isNew) return [profile, ...prev];
        return prev.map((p) => (p.id === profile.id ? profile : p));
      });
      setActivities((prev) => [
        {
          id: `act-${crypto.randomUUID()}`,
          timestamp: new Date().toISOString(),
          type: "vault",
          profileSlugs: [profile.slug],
          summary: isNew
            ? `新增凭证包「${profile.name}」`
            : `更新凭证包「${profile.name}」（所有绑定项目下次运行自动生效）`,
        },
        ...prev,
      ]);
      showToast(
        isNew ? "已添加凭证包" : "已更新凭证包",
        isNew ? profile.slug : `${profile.slug} · 已同步至关联项目`,
        "emerald",
      );
    },
    [showToast],
  );

  const deleteProfile = useCallback(
    (id: string) => {
      const target = profilesRef.current.find((p) => p.id === id);
      if (!target) return;
      setProfiles((prev) => prev.filter((p) => p.id !== id));
      setProjects((prev) =>
        prev
          .map((proj) => ({
            ...proj,
            bindings: proj.bindings.filter((b) => b.profileId !== id),
          }))
          .filter((proj) => proj.bindings.length > 0),
      );
      setActivities((prev) => [
        {
          id: `act-${crypto.randomUUID()}`,
          timestamp: new Date().toISOString(),
          type: "vault",
          profileSlugs: [target.slug],
          summary: `删除凭证包「${target.name}」并解除相关项目绑定`,
        },
        ...prev,
      ]);
      showToast("已删除凭证包", target.name, "neutral");
    },
    [showToast],
  );

  const toggleProjectStatus = useCallback(
    (projectId: string) => {
      setProjects((prev) =>
        prev.map((p) =>
          p.id === projectId
            ? { ...p, status: p.status === "active" ? "paused" : "active" }
            : p,
        ),
      );
    },
    [],
  );

  const revokeProject = useCallback(
    (projectId: string) => {
      const target = projects.find((p) => p.id === projectId);
      if (!target) return;
      setProjects((prev) => prev.filter((p) => p.id !== projectId));
      setActivities((prev) => [
        {
          id: `act-${crypto.randomUUID()}`,
          timestamp: new Date().toISOString(),
          type: "rejected",
          projectName: target.name,
          profileSlugs: [],
          summary: `已吊销项目「${target.name}」的全部授权绑定`,
        },
        ...prev,
      ]);
      showToast("已吊销项目授权", target.name, "rose");
    },
    [projects, showToast],
  );

  const simulateSilentRun = useCallback(
    (projectId: string) => {
      const proj = projects.find((p) => p.id === projectId);
      if (!proj) return;
      if (proj.status === "paused") {
        showToast("项目已暂停", "请先恢复授权状态后再运行", "amber");
        return;
      }
      if (vaultLocked) {
        showToast("金库已锁定", "请先解锁金库（或直接通过授权弹窗一键解锁）", "amber");
        return;
      }

      const now = new Date().toISOString();
      const slugs = proj.bindings.map(
        (b) => profilesRef.current.find((p) => p.id === b.profileId)?.slug ?? b.slot,
      );
      const hasFile = proj.bindings.some((b) => b.mappings.some((m) => m.isFile));
      const redacted = Math.random() > 0.35 ? 1 : 0;

      setProjects((prev) =>
        prev.map((p) => (p.id === projectId ? { ...p, lastUsedAt: now } : p)),
      );

      setActivities((prev) => [
        {
          id: `act-${crypto.randomUUID()}`,
          timestamp: now,
          type: redacted ? "redaction" : "silent_run",
          projectName: proj.name,
          profileSlugs: slugs,
          redactionCount: redacted || undefined,
          summary: redacted
            ? `静默运行 fork run（0 弹窗），检测到终端打印明文并自动打码为 ***`
            : `静默运行 fork run（0 弹窗）${hasFile ? "，临时 JSON 凭证已自动销毁" : ""}`,
        },
        ...prev,
      ]);

      showToast(
        redacted ? "已运行 · 拦截 1 处明文" : "已运行",
        `${proj.name} · ${slugs.join(", ")}`,
        redacted ? "amber" : "emerald",
      );
    },
    [projects, vaultLocked, showToast],
  );

  const toggleEnvEscapeHatch = useCallback(
    (projectId: string) => {
      const proj = projects.find((p) => p.id === projectId);
      if (!proj) return;
      const now = new Date().toISOString();
      const slugs = proj.bindings.map(
        (b) => profilesRef.current.find((p) => p.id === b.profileId)?.slug ?? b.slot,
      );
      const exporting = !proj.hasLocalEnvCopy;
      setProjects((prev) =>
        prev.map((p) =>
          p.id === projectId
            ? {
                ...p,
                hasLocalEnvCopy: exporting,
                localEnvPath: exporting ? `${p.path}\\.env` : undefined,
              }
            : p,
        ),
      );
      setActivities((prev) => [
        {
          id: `act-${crypto.randomUUID()}`,
          timestamp: now,
          type: exporting ? "env_export" : "env_cleanup",
          projectName: proj.name,
          profileSlugs: slugs,
          summary: exporting
            ? `手动导出临时 .env 副本至 ${proj.path}\\.env（逃生舱模式）`
            : `已一键清理 ${proj.path}\\.env 本地明文副本`,
        },
        ...prev,
      ]);
      showToast(
        exporting ? "已导出 .env" : "已清理 .env",
        proj.path,
        exporting ? "amber" : "emerald",
      );
    },
    [projects, showToast],
  );

  const toggleSkillInstall = useCallback(
    (clientId: string) => {
      setSkillClients((prev) =>
        prev.map((c) => (c.id === clientId ? { ...c, installed: !c.installed } : c)),
      );
      const target = skillClients.find((c) => c.id === clientId);
      if (target) {
        showToast(
          target.installed ? `已移除 ${target.name} Skill` : `已为 ${target.name} 接入 Fork Skill`,
          target.skillPath,
          target.installed ? "neutral" : "emerald",
        );
      }
    },
    [skillClients, showToast],
  );

  const resetDemoData = useCallback(() => {
    setProfiles(INITIAL_PROFILES);
    setProjects(INITIAL_PROJECTS);
    setActivities(INITIAL_ACTIVITIES);
    setSettings(INITIAL_SETTINGS);
    setSkillClients(INITIAL_SKILL_CLIENTS);
    setVaultLockedState(false);
    void invokeSetVaultLocked(false);
    showToast("已重置演示数据", undefined, "neutral");
  }, [showToast]);

  return {
    profiles,
    projects,
    activities,
    settings,
    skillClients,
    vaultLocked,
    browserApproval,
    setBrowserApproval,
    toast,
    setToast,
    setSettings,
    setVaultLocked,
    triggerMockScenario,
    applyResolution,
    upsertProfile,
    deleteProfile,
    toggleProjectStatus,
    revokeProject,
    simulateSilentRun,
    toggleEnvEscapeHatch,
    toggleSkillInstall,
    resetDemoData,
  };
}
