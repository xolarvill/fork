export type SecretFieldKind = "text" | "secret" | "file";

export type ProfileCategory =
  | "shopify"
  | "google"
  | "meta"
  | "ai"
  | "ads"
  | "custom";

export interface SecretField {
  key: string;
  label: string;
  kind: SecretFieldKind;
  value: string;
  fileName?: string;
}

export interface SecretFieldMeta {
  key: string;
  label: string;
  kind: SecretFieldKind;
  fileName?: string;
}

export interface SecretProfile {
  id: string;
  slug: string;
  name: string;
  category: ProfileCategory;
  description?: string;
  fields: SecretField[];
  highSensitivity: boolean;
  updatedAt: string;
  version: number;
}

export interface CatalogProfile {
  id: string;
  slug: string;
  name: string;
  category: ProfileCategory;
  fields: SecretFieldMeta[];
  highSensitivity: boolean;
  updatedAt: string;
  version: number;
}

export interface ProfileEnvMapping {
  envVar: string;
  fieldKey: string;
  isFile: boolean;
}

export interface ProjectProfileBinding {
  slot: string;
  profileId: string;
  mappings: ProfileEnvMapping[];
}

export interface ProjectBinding {
  id: string;
  name: string;
  path: string;
  status: "active" | "paused";
  bindings: ProjectProfileBinding[];
  hasLocalEnvCopy: boolean;
  localEnvPath?: string;
  lastUsedAt: string;
  approvedAt: string;
}

export type ApprovalItemMode =
  | "bind_existing"
  | "create_new"
  | "import_from_source";

export interface DraftFieldSpec {
  key: string;
  label: string;
  kind: SecretFieldKind;
  defaultValue?: string;
  maskedPreview?: string;
  sourceFile?: string;
  sourceVar?: string;
}

export interface DraftProfileSpec {
  suggestedSlug: string;
  suggestedName: string;
  category: ProfileCategory;
  highSensitivity: boolean;
  fields: DraftFieldSpec[];
  matchedExistingProfileId?: string;
}

export interface NewProfileSubmission {
  slug: string;
  name: string;
  category: ProfileCategory;
  highSensitivity: boolean;
  fields: SecretField[];
}

export interface ApprovalProfileRequest {
  slot: string;
  requestedProfileId: string;
  category: ProfileCategory;
  reason?: string;
  mappings: ProfileEnvMapping[];
  mode?: ApprovalItemMode;
  draft?: DraftProfileSpec;
}

export interface ApprovalRequest {
  id: string;
  scenarioKey: string;
  projectName: string;
  projectPath: string;
  sourceLabel: string;
  isIncremental: boolean;
  items: ApprovalProfileRequest[];
  requestedAt: string;
  /** Secret-free catalog metadata passed to the floating popup window. */
  availableProfiles: CatalogProfile[];
  biometricEnrolled?: boolean;
  sourceFiles?: string[];
  bindProject?: boolean;
  requestReason?: string;
}

export type ApprovalDecision = "approve_bind" | "allow_once" | "reject";

export interface ApprovalSelection {
  slot: string;
  profileId: string;
  mappings: ProfileEnvMapping[];
  createdProfile?: NewProfileSubmission;
}

export interface ApprovalResolution {
  requestId: string;
  decision: ApprovalDecision;
  projectName: string;
  projectPath: string;
  sourceLabel: string;
  isIncremental: boolean;
  selected: ApprovalSelection[];
  unlockedDuringApproval: boolean;
  resolvedAt: string;
}

export type ActivityType =
  | "approval"
  | "once"
  | "rejected"
  | "silent_run"
  | "redaction"
  | "env_export"
  | "env_cleanup"
  | "vault";

export interface ActivityEntry {
  id: string;
  timestamp: string;
  type: ActivityType;
  projectName?: string;
  profileSlugs: string[];
  summary: string;
  redactionCount?: number;
}

export type AutoLockPolicy = "screen_lock" | "4h" | "8h" | "24h" | "manual";

export type TrayIconStyle = "glyph" | "cutout";

export interface SkillClient {
  id: string;
  name: string;
  subtitle: string;
  skillPath: string;
  detected: boolean;
  installed: boolean;
}

export interface VaultSettings {
  autoLockPolicy: AutoLockPolicy;
  biometricEnabled: boolean;
  launchAtLogin: boolean;
  closeToTray: boolean;
  trayIconStyle: TrayIconStyle;
  developerMode: boolean;
}

export interface VaultStatus {
  initialized: boolean;
  locked: boolean;
  biometricAvailable: boolean;
  biometricEnrolled: boolean;
  dataDir: string;
  ipcEndpoint: string;
  appVersion: string;
}

export type SyncProviderKind = "disabled" | "cloudflare_r2" | "local_folder";
export type SyncAccessMode = "read_write" | "read_only";

export interface R2Config {
  endpoint: string;
  bucket: string;
  region: string;
  prefix: string;
  vaultId?: string;
  accessKeyId: string;
  secretAccessKey: string;
}

export interface LocalFolderConfig {
  folderPath: string;
  vaultId?: string;
}

export interface SyncConfig {
  provider: SyncProviderKind;
  mode: SyncAccessMode;
  autoSync: boolean;
  r2?: R2Config;
  localFolder?: LocalFolderConfig;
}

export interface SyncStatusView {
  configured: boolean;
  provider: SyncProviderKind;
  mode: SyncAccessMode;
  vaultId: string;
  autoSync: boolean;
  lastSyncedAt?: string;
  lastRevision: number;
  lastError?: string;
  pendingPush: boolean;
}

export interface RemoteProbeResult {
  reachable: boolean;
  remoteExists: boolean;
  remoteVaultId?: string;
  remoteRevision?: number;
  message: string;
}

export interface SyncSummary {
  pushed: boolean;
  pulled: boolean;
  added: number;
  updated: number;
  deleted: number;
  conflicts: number;
  revision: number;
  syncedAt: string;
}

export interface DesktopSnapshot {
  status: VaultStatus;
  profiles: SecretProfile[];
  projects: ProjectBinding[];
  activities: ActivityEntry[];
  settings: VaultSettings;
  skillClients: SkillClient[];
  syncStatus: SyncStatusView;
}

export type NavTab = "vault" | "projects" | "activity" | "settings";

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  assetName?: string;
  assetUrl?: string;
  releaseNotes: string;
  publishedAt?: string;
  checkedAt: string;
}

export interface MockScenario {
  key: string;
  label: string;
  description: string;
  projectName: string;
  projectPath: string;
  sourceLabel: string;
  isIncremental: boolean;
  items: ApprovalProfileRequest[];
}
