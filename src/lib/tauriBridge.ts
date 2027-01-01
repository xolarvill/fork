import type {
  ApprovalRequest,
  ApprovalResolution,
  DesktopSnapshot,
  RemoteProbeResult,
  SecretProfile,
  SkillClient,
  SyncConfig,
  SyncSummary,
  TrayIconStyle,
  UpdateInfo,
  VaultSettings,
  VaultStatus,
} from "@/types/fork";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function isMacOS(): boolean {
  if (typeof navigator === "undefined") return false;
  return /Mac|iPhone|iPad|iPod/i.test(navigator.userAgent);
}

async function coreInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export const invokeGetVaultStatus = () => coreInvoke<VaultStatus>("get_vault_status");
export const invokeGetSnapshot = () => coreInvoke<DesktopSnapshot>("get_snapshot");
export const invokeInitializeVault = (passphrase: string, enableBiometric: boolean) =>
  coreInvoke<DesktopSnapshot>("initialize_vault", { passphrase, enableBiometric });
export const invokeUnlockWithPassphrase = (passphrase: string) =>
  coreInvoke<DesktopSnapshot>("unlock_with_passphrase", { passphrase });
export const invokeUnlockWithBiometric = () =>
  coreInvoke<DesktopSnapshot>("unlock_with_biometric");
export const invokeLockVault = () => coreInvoke<void>("lock_vault");
export const invokeChangePassphrase = (
  currentPassphrase: string,
  newPassphrase: string,
) =>
  coreInvoke<DesktopSnapshot>("change_passphrase", {
    currentPassphrase,
    newPassphrase,
  });
export const invokeExportDiagnosticsLog = () =>
  coreInvoke<string>("export_diagnostics_log");
export const invokeUpsertProfile = (profile: SecretProfile, isNew: boolean) =>
  coreInvoke<DesktopSnapshot>("upsert_profile", { profile, isNew });
export const invokeDeleteProfile = (id: string) =>
  coreInvoke<DesktopSnapshot>("delete_profile", { id });
export const invokeImportSampleProfiles = () =>
  coreInvoke<DesktopSnapshot>("import_sample_profiles");
export const invokeToggleProjectStatus = (projectId: string) =>
  coreInvoke<DesktopSnapshot>("toggle_project_status", { projectId });
export const invokeRevokeProject = (projectId: string) =>
  coreInvoke<DesktopSnapshot>("revoke_project", { projectId });
export const invokeExportProjectEnv = (projectId: string) =>
  coreInvoke<DesktopSnapshot>("export_project_env", { projectId });
export const invokeCleanProjectEnv = (projectId: string) =>
  coreInvoke<DesktopSnapshot>("clean_project_env", { projectId });
export const invokeSaveSettings = (settings: VaultSettings) =>
  coreInvoke<DesktopSnapshot>("save_settings", { settings });
export const invokeToggleSkillInstall = (clientId: string, install: boolean) =>
  coreInvoke<SkillClient[]>("toggle_skill_install", { clientId, install });
export const invokeTriggerTestApproval = (
  scenario?: "bind" | "migrate" | "create",
) => coreInvoke<void>("trigger_test_approval", { scenario });
export const invokeCheckForUpdates = () =>
  coreInvoke<UpdateInfo>("check_for_updates");
export const invokeDownloadUpdate = (url: string, fileName: string) =>
  coreInvoke<string>("download_update", { url, fileName });
export const invokeOpenReleaseUrl = (url: string) =>
  coreInvoke<void>("open_release_url", { url });
export const invokeGetSyncConfig = () => coreInvoke<SyncConfig>("get_sync_config");
export const invokeSaveSyncConfig = (config: SyncConfig) =>
  coreInvoke<DesktopSnapshot>("save_sync_config", { config });
export const invokeTestSyncConnection = (config: SyncConfig) =>
  coreInvoke<RemoteProbeResult>("test_sync_connection", { config });
export const invokeSyncNow = () => coreInvoke<SyncSummary>("sync_now");
export const invokeRestoreVaultFromCloud = (
  config: SyncConfig,
  passphrase: string,
  enableBiometric: boolean,
) =>
  coreInvoke<DesktopSnapshot>("restore_vault_from_cloud", {
    config,
    passphrase,
    enableBiometric,
  });

export async function invokeOpenApprovalPopup(
  request: ApprovalRequest,
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  await coreInvoke("open_approval_popup", { request });
  return true;
}

export async function invokeGetPendingApproval(): Promise<ApprovalRequest | null> {
  if (!isTauriRuntime()) return null;
  return coreInvoke<ApprovalRequest | null>("get_pending_approval");
}

export async function invokeResolveApproval(
  resolution: ApprovalResolution,
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  await coreInvoke("resolve_approval", { resolution });
  return true;
}

export async function invokeSetTrayIconStyle(style: TrayIconStyle): Promise<void> {
  if (!isTauriRuntime()) return;
  await coreInvoke("set_tray_icon_style", { style });
}

export async function invokeShowMainWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await coreInvoke("show_main_window");
}

export async function minimizeCurrentWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().minimize();
}

export async function toggleMaximizeCurrentWindow(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  await win.toggleMaximize();
  return win.isMaximized();
}

export async function closeCurrentWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().close();
}

export async function isCurrentWindowMaximized(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow().isMaximized();
}

export async function listenEvent<T>(
  eventName: string,
  handler: (payload: T) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(eventName, (event) => handler(event.payload));
}
