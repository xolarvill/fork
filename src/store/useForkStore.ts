import { useCallback, useEffect, useRef, useState } from "react";
import { INITIAL_SETTINGS } from "@/data/mockSeed";
import {
  invokeChangePassphrase,
  invokeCheckForUpdates,
  invokeCleanProjectEnv,
  invokeDeleteProfile,
  invokeDownloadUpdate,
  invokeExportDiagnosticsLog,
  invokeExportProjectEnv,
  invokeGetSnapshot,
  invokeGetSyncConfig,
  invokeImportSampleProfiles,
  invokeInitializeVault,
  invokeLockVault,
  invokeOpenReleaseUrl,
  invokeRestoreVaultFromCloud,
  invokeRevokeProject,
  invokeSaveSettings,
  invokeSaveSyncConfig,
  invokeSetTrayIconStyle,
  invokeSyncNow,
  invokeTestSyncConnection,
  invokeToggleProjectStatus,
  invokeToggleSkillInstall,
  invokeTriggerTestApproval,
  invokeUnlockWithBiometric,
  invokeUnlockWithPassphrase,
  invokeUpsertProfile,
  isTauriRuntime,
  listenEvent,
} from "@/lib/tauriBridge";
import type {
  ActivityEntry,
  DesktopSnapshot,
  ProjectBinding,
  SecretProfile,
  SkillClient,
  SyncConfig,
  SyncStatusView,
  UpdateInfo,
  VaultSettings,
  VaultStatus,
} from "@/types/fork";

const UPDATE_CHECK_STORAGE_KEY = "fork.update.lastCheck";
const UPDATE_CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000;

export interface ToastMessage {
  id: string;
  title: string;
  description?: string;
  tone?: "neutral" | "emerald" | "amber" | "rose";
}

export function useForkStore() {
  const [loading, setLoading] = useState(true);
  const [status, setStatus] = useState<VaultStatus>({
    initialized: true,
    locked: false,
    biometricAvailable: false,
    biometricEnrolled: false,
    dataDir: "",
    ipcEndpoint: "",
    appVersion: "0.1.0",
  });
  const [profiles, setProfiles] = useState<SecretProfile[]>([]);
  const [projects, setProjects] = useState<ProjectBinding[]>([]);
  const [activities, setActivities] = useState<ActivityEntry[]>([]);
  const [settings, setSettingsState] = useState<VaultSettings>(INITIAL_SETTINGS);
  const [skillClients, setSkillClients] = useState<SkillClient[]>([]);
  const [syncStatus, setSyncStatus] = useState<SyncStatusView>({
    configured: false,
    provider: "disabled",
    mode: "read_write",
    vaultId: "",
    autoSync: true,
    lastRevision: 0,
    pendingPush: false,
  });
  const [syncing, setSyncing] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [downloadingUpdate, setDownloadingUpdate] = useState(false);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const toastTimersRef = useRef<Map<string, number>>(new Map());

  const dismissToast = useCallback((id: string) => {
    const timer = toastTimersRef.current.get(id);
    if (timer) {
      window.clearTimeout(timer);
      toastTimersRef.current.delete(id);
    }
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const showToast = useCallback(
    (title: string, description?: string, tone: ToastMessage["tone"] = "neutral") => {
      const id = crypto.randomUUID();
      setToasts((prev) => {
        const next = [...prev, { id, title, description, tone }];
        if (next.length > 4) {
          const evicted = next.shift();
          if (evicted) {
            const oldTimer = toastTimersRef.current.get(evicted.id);
            if (oldTimer) {
              window.clearTimeout(oldTimer);
              toastTimersRef.current.delete(evicted.id);
            }
          }
        }
        return next;
      });
      const timer = window.setTimeout(() => {
        toastTimersRef.current.delete(id);
        setToasts((prev) => prev.filter((t) => t.id !== id));
      }, 3200);
      toastTimersRef.current.set(id, timer);
    },
    [],
  );

  useEffect(() => {
    const timers = toastTimersRef.current;
    return () => {
      timers.forEach((t) => window.clearTimeout(t));
      timers.clear();
    };
  }, []);

  const applySnapshot = useCallback((snap: DesktopSnapshot) => {
    setStatus(snap.status);
    setProfiles(snap.profiles);
    setProjects(snap.projects);
    setActivities(snap.activities);
    setSettingsState(snap.settings);
    setSkillClients(snap.skillClients);
    if (snap.syncStatus) {
      setSyncStatus(snap.syncStatus);
    }
  }, []);

  const refresh = useCallback(async () => {
    if (!isTauriRuntime()) {
      setLoading(false);
      return;
    }
    try {
      const snap = await invokeGetSnapshot();
      applySnapshot(snap);
    } catch (err) {
      showToast("加载状态失败", String(err), "rose");
    } finally {
      setLoading(false);
    }
  }, [applySnapshot, showToast]);

  useEffect(() => {
    void refresh();
    if (!isTauriRuntime()) return;

    const unsubs: Array<() => void> = [];
    (async () => {
      unsubs.push(await listenEvent<void>("fork:state-changed", () => void refresh()));
      unsubs.push(await listenEvent<boolean>("vault:lock-changed", () => void refresh()));
    })();

    return () => {
      unsubs.forEach((fn) => fn());
    };
  }, [refresh]);

  const initializeVault = useCallback(
    async (passphrase: string, enableBiometric: boolean) => {
      const snap = await invokeInitializeVault(passphrase, enableBiometric);
      applySnapshot(snap);
      showToast("金库已创建", undefined, "emerald");
    },
    [applySnapshot, showToast],
  );

  const unlockWithPassphrase = useCallback(
    async (passphrase: string) => {
      const snap = await invokeUnlockWithPassphrase(passphrase);
      applySnapshot(snap);
      showToast("已解锁", undefined, "emerald");
    },
    [applySnapshot, showToast],
  );

  const unlockWithBiometric = useCallback(async () => {
    const snap = await invokeUnlockWithBiometric();
    applySnapshot(snap);
    showToast("已解锁", undefined, "emerald");
  }, [applySnapshot, showToast]);

  const lockVault = useCallback(async () => {
    await invokeLockVault();
    await refresh();
    showToast("已锁定", undefined, "amber");
  }, [refresh, showToast]);

  const changePassphrase = useCallback(
    async (currentPassphrase: string, newPassphrase: string) => {
      const snap = await invokeChangePassphrase(currentPassphrase, newPassphrase);
      applySnapshot(snap);
      showToast("主密码已修改", undefined, "emerald");
    },
    [applySnapshot, showToast],
  );

  const exportDiagnosticsLog = useCallback(async () => {
    try {
      const path = await invokeExportDiagnosticsLog();
      showToast("日志已导出", path, "emerald");
    } catch (err) {
      showToast("导出失败", String(err), "rose");
    }
  }, [showToast]);

  const upsertProfile = useCallback(
    async (profile: SecretProfile, isNew: boolean) => {
      try {
        const snap = await invokeUpsertProfile(profile, isNew);
        applySnapshot(snap);
        showToast(isNew ? "已添加凭证包" : "已更新凭证包", profile.slug, "emerald");
      } catch (err) {
        showToast("保存失败", String(err), "rose");
      }
    },
    [applySnapshot, showToast],
  );

  const deleteProfile = useCallback(
    async (id: string) => {
      try {
        const snap = await invokeDeleteProfile(id);
        applySnapshot(snap);
        showToast("已删除凭证包", undefined, "neutral");
      } catch (err) {
        showToast("删除失败", String(err), "rose");
      }
    },
    [applySnapshot, showToast],
  );

  const importSamples = useCallback(async () => {
    try {
      const snap = await invokeImportSampleProfiles();
      applySnapshot(snap);
      showToast("已载入示例凭证", undefined, "emerald");
    } catch (err) {
      showToast("载入失败", String(err), "rose");
    }
  }, [applySnapshot, showToast]);

  const toggleProjectStatus = useCallback(
    async (projectId: string) => {
      try {
        const snap = await invokeToggleProjectStatus(projectId);
        applySnapshot(snap);
      } catch (err) {
        showToast("操作失败", String(err), "rose");
      }
    },
    [applySnapshot, showToast],
  );

  const revokeProject = useCallback(
    async (projectId: string) => {
      try {
        const snap = await invokeRevokeProject(projectId);
        applySnapshot(snap);
        showToast("已吊销项目授权", undefined, "rose");
      } catch (err) {
        showToast("吊销失败", String(err), "rose");
      }
    },
    [applySnapshot, showToast],
  );

  const toggleEnvEscapeHatch = useCallback(
    async (projectId: string) => {
      const target = projects.find((p) => p.id === projectId);
      if (!target) return;
      try {
        const snap = target.hasLocalEnvCopy
          ? await invokeCleanProjectEnv(projectId)
          : await invokeExportProjectEnv(projectId);
        applySnapshot(snap);
        showToast(
          target.hasLocalEnvCopy ? "已清理 .env" : "已导出 .env",
          target.path,
          target.hasLocalEnvCopy ? "emerald" : "amber",
        );
      } catch (err) {
        showToast("操作失败", String(err), "rose");
      }
    },
    [projects, applySnapshot, showToast],
  );

  const saveSettings = useCallback(
    async (next: VaultSettings) => {
      try {
        const snap = await invokeSaveSettings(next);
        applySnapshot(snap);
        await invokeSetTrayIconStyle(next.trayIconStyle);
      } catch (err) {
        showToast("保存设置失败", String(err), "rose");
      }
    },
    [applySnapshot, showToast],
  );

  const toggleSkillInstall = useCallback(
    async (clientId: string) => {
      const target = skillClients.find((c) => c.id === clientId);
      if (!target) return;
      try {
        const updated = await invokeToggleSkillInstall(clientId, !target.installed);
        setSkillClients(updated);
        showToast(
          target.installed ? `已移除 ${target.name} Skill` : `已接入 ${target.name}`,
          target.skillPath,
          target.installed ? "neutral" : "emerald",
        );
      } catch (err) {
        showToast("操作失败", String(err), "rose");
      }
    },
    [skillClients, showToast],
  );

  const triggerTestApproval = useCallback(
    async (scenario?: "bind" | "migrate" | "create") => {
      try {
        await invokeTriggerTestApproval(scenario);
      } catch (err) {
        showToast("无法打开弹窗", String(err), "amber");
      }
    },
    [showToast],
  );

  const checkForUpdates = useCallback(
    async (silent = false) => {
      if (!isTauriRuntime()) return;
      setCheckingUpdate(true);
      try {
        const info = await invokeCheckForUpdates();
        setUpdateInfo(info);
        try {
          localStorage.setItem(UPDATE_CHECK_STORAGE_KEY, String(Date.now()));
        } catch {
          // ignore
        }
        if (!silent) {
          if (info.hasUpdate) {
            showToast(`发现新版本 v${info.latestVersion}`, "可在设置中下载更新", "emerald");
          } else {
            showToast("已是最新版本", `v${info.currentVersion}`, "neutral");
          }
        }
      } catch (err) {
        if (!silent) {
          showToast("检查更新失败", String(err), "rose");
        }
      } finally {
        setCheckingUpdate(false);
      }
    },
    [showToast],
  );

  const downloadUpdate = useCallback(async () => {
    if (!updateInfo?.assetUrl || !updateInfo?.assetName) return;
    setDownloadingUpdate(true);
    try {
      const savedPath = await invokeDownloadUpdate(
        updateInfo.assetUrl,
        updateInfo.assetName,
      );
      showToast("已开始下载并打开安装包", savedPath, "emerald");
    } catch (err) {
      showToast("下载失败", String(err), "rose");
    } finally {
      setDownloadingUpdate(false);
    }
  }, [updateInfo, showToast]);

  const openReleasePage = useCallback(async () => {
    if (!updateInfo?.releaseUrl) return;
    try {
      await invokeOpenReleaseUrl(updateInfo.releaseUrl);
    } catch (err) {
      showToast("打开页面失败", String(err), "rose");
    }
  }, [updateInfo, showToast]);

  // Zero-polling opportunistic update check on window open (at most once per 24h).
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let lastCheck = 0;
    try {
      lastCheck = Number(localStorage.getItem(UPDATE_CHECK_STORAGE_KEY) || "0");
    } catch {
      lastCheck = 0;
    }
    if (Date.now() - lastCheck >= UPDATE_CHECK_INTERVAL_MS) {
      void checkForUpdates(true);
    }
  }, [checkForUpdates]);

  const getSyncConfig = useCallback(async () => {
    return invokeGetSyncConfig();
  }, []);

  const saveSyncConfig = useCallback(
    async (config: SyncConfig) => {
      const snap = await invokeSaveSyncConfig(config);
      applySnapshot(snap);
      showToast(
        config.provider === "disabled" ? "已关闭云同步" : "云同步配置已保存",
        undefined,
        "emerald",
      );
    },
    [applySnapshot, showToast],
  );

  const testSyncConnection = useCallback(async (config: SyncConfig) => {
    return invokeTestSyncConnection(config);
  }, []);

  const syncNow = useCallback(async () => {
    setSyncing(true);
    try {
      const sum = await invokeSyncNow();
      await refresh();
      showToast(
        `同步完成 · rev ${sum.revision}`,
        sum.conflicts > 0
          ? `+${sum.added} / ~${sum.updated} / -${sum.deleted} / 保留 ${sum.conflicts} 份冲突副本`
          : `+${sum.added} / ~${sum.updated} / -${sum.deleted}`,
        sum.conflicts > 0 ? "amber" : "emerald",
      );
    } catch (err) {
      await refresh();
      showToast("同步失败", String(err), "rose");
    } finally {
      setSyncing(false);
    }
  }, [refresh, showToast]);

  const restoreVaultFromCloud = useCallback(
    async (config: SyncConfig, passphrase: string, enableBiometric: boolean) => {
      const snap = await invokeRestoreVaultFromCloud(
        config,
        passphrase,
        enableBiometric,
      );
      applySnapshot(snap);
      showToast("已从云端恢复金库", `${snap.profiles.length} 个凭证包`, "emerald");
    },
    [applySnapshot, showToast],
  );

  return {
    loading,
    status,
    profiles,
    projects,
    activities,
    settings,
    skillClients,
    syncStatus,
    syncing,
    toasts,
    dismissToast,
    refresh,
    initializeVault,
    unlockWithPassphrase,
    unlockWithBiometric,
    lockVault,
    changePassphrase,
    exportDiagnosticsLog,
    upsertProfile,
    deleteProfile,
    importSamples,
    toggleProjectStatus,
    revokeProject,
    toggleEnvEscapeHatch,
    saveSettings,
    toggleSkillInstall,
    triggerTestApproval,
    getSyncConfig,
    saveSyncConfig,
    testSyncConnection,
    syncNow,
    restoreVaultFromCloud,
    updateInfo,
    checkingUpdate,
    downloadingUpdate,
    checkForUpdates,
    downloadUpdate,
    openReleasePage,
  };
}
