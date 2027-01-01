use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretFieldKind {
    Text,
    Secret,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretField {
    pub key: String,
    pub label: String,
    pub kind: SecretFieldKind,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
}

/// Secret-free metadata exposed to `fork catalog` even while the vault is locked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretFieldMeta {
    pub key: String,
    pub label: String,
    pub kind: SecretFieldKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileCategory {
    Shopify,
    Google,
    Meta,
    Ai,
    Ads,
    Custom,
}

impl Default for ProfileCategory {
    fn default() -> Self {
        Self::Custom
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretProfile {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub category: ProfileCategory,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub fields: Vec<SecretField>,
    pub high_sensitivity: bool,
    pub updated_at: String,
    pub version: u32,
}

impl SecretProfile {
    pub fn to_catalog(&self) -> CatalogProfile {
        CatalogProfile {
            id: self.id.clone(),
            slug: self.slug.clone(),
            name: self.name.clone(),
            category: self.category,
            fields: self
                .fields
                .iter()
                .map(|f| SecretFieldMeta {
                    key: f.key.clone(),
                    label: f.label.clone(),
                    kind: f.kind,
                    file_name: f.file_name.clone(),
                })
                .collect(),
            high_sensitivity: self.high_sensitivity,
            updated_at: self.updated_at.clone(),
            version: self.version,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogProfile {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub category: ProfileCategory,
    pub fields: Vec<SecretFieldMeta>,
    pub high_sensitivity: bool,
    pub updated_at: String,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileEnvMapping {
    pub env_var: String,
    pub field_key: String,
    pub is_file: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectProfileBinding {
    pub slot: String,
    pub profile_id: String,
    pub mappings: Vec<ProfileEnvMapping>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Active,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBinding {
    pub id: String,
    pub name: String,
    pub path: String,
    pub status: ProjectStatus,
    pub bindings: Vec<ProjectProfileBinding>,
    pub has_local_env_copy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_env_path: Option<String>,
    pub last_used_at: String,
    pub approved_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityType {
    Approval,
    Once,
    Rejected,
    SilentRun,
    Redaction,
    EnvExport,
    EnvCleanup,
    Vault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub id: String,
    pub timestamp: String,
    #[serde(rename = "type")]
    pub kind: ActivityType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    pub profile_slugs: Vec<String>,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redaction_count: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoLockPolicy {
    ScreenLock,
    #[serde(rename = "4h")]
    FourHours,
    #[serde(rename = "8h")]
    EightHours,
    #[serde(rename = "24h")]
    TwentyFourHours,
    Manual,
}

impl Default for AutoLockPolicy {
    fn default() -> Self {
        Self::EightHours
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayIconStyle {
    Glyph,
    Cutout,
}

impl Default for TrayIconStyle {
    fn default() -> Self {
        Self::Glyph
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSettings {
    pub auto_lock_policy: AutoLockPolicy,
    pub biometric_enabled: bool,
    pub launch_at_login: bool,
    pub close_to_tray: bool,
    #[serde(default)]
    pub tray_icon_style: TrayIconStyle,
    #[serde(default)]
    pub developer_mode: bool,
}

impl Default for VaultSettings {
    fn default() -> Self {
        Self {
            auto_lock_policy: AutoLockPolicy::EightHours,
            biometric_enabled: true,
            launch_at_login: true,
            close_to_tray: true,
            tray_icon_style: TrayIconStyle::Glyph,
            developer_mode: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillClient {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub skill_path: String,
    pub detected: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub initialized: bool,
    pub locked: bool,
    pub biometric_available: bool,
    pub biometric_enrolled: bool,
    pub data_dir: String,
    pub ipc_endpoint: String,
    #[serde(default)]
    pub app_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalItemMode {
    BindExisting,
    CreateNew,
    ImportFromSource,
}

impl Default for ApprovalItemMode {
    fn default() -> Self {
        Self::BindExisting
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftFieldSpec {
    pub key: String,
    pub label: String,
    pub kind: SecretFieldKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masked_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_var: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftProfileSpec {
    pub suggested_slug: String,
    pub suggested_name: String,
    pub category: ProfileCategory,
    #[serde(default)]
    pub high_sensitivity: bool,
    pub fields: Vec<DraftFieldSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_existing_profile_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProfileSubmission {
    pub slug: String,
    pub name: String,
    pub category: ProfileCategory,
    #[serde(default)]
    pub high_sensitivity: bool,
    pub fields: Vec<SecretField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalProfileRequest {
    pub slot: String,
    pub requested_profile_id: String,
    pub category: ProfileCategory,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub mappings: Vec<ProfileEnvMapping>,
    #[serde(default)]
    pub mode: ApprovalItemMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<DraftProfileSpec>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub id: String,
    pub scenario_key: String,
    pub project_name: String,
    pub project_path: String,
    pub source_label: String,
    pub is_incremental: bool,
    pub items: Vec<ApprovalProfileRequest>,
    pub requested_at: String,
    pub available_profiles: Vec<CatalogProfile>,
    #[serde(default)]
    pub biometric_enrolled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_files: Vec<String>,
    #[serde(default = "default_true")]
    pub bind_project: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    ApproveBind,
    AllowOnce,
    Reject,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalSelection {
    pub slot: String,
    pub profile_id: String,
    pub mappings: Vec<ProfileEnvMapping>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_profile: Option<NewProfileSubmission>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalResolution {
    pub request_id: String,
    pub decision: ApprovalDecision,
    pub project_name: String,
    pub project_path: String,
    pub source_label: String,
    pub is_incremental: bool,
    pub selected: Vec<ApprovalSelection>,
    pub unlocked_during_approval: bool,
    pub resolved_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopSnapshot {
    pub status: VaultStatus,
    pub profiles: Vec<SecretProfile>,
    pub projects: Vec<ProjectBinding>,
    pub activities: Vec<ActivityEntry>,
    pub settings: VaultSettings,
    pub skill_clients: Vec<SkillClient>,
    #[serde(default)]
    pub sync_status: crate::sync::SyncStatusView,
}

pub const MAX_REQUEST_REASON_CHARS: usize = 48;
pub const MAX_ITEM_REASON_CHARS: usize = 36;

/// Collapse newlines/whitespace into a single line and truncate cleanly by Unicode char count.
pub fn sanitize_reason(raw: Option<&str>, max_chars: usize) -> Option<String> {
    let collapsed = raw?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() {
        return None;
    }
    if max_chars == 0 {
        return None;
    }
    let count = collapsed.chars().count();
    if count <= max_chars {
        return Some(collapsed);
    }
    let cut: String = collapsed.chars().take(max_chars.saturating_sub(1)).collect();
    Some(format!("{}…", cut.trim_end()))
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_reason_collapses_whitespace_and_truncates() {
        assert_eq!(sanitize_reason(None, 48), None);
        assert_eq!(sanitize_reason(Some("   \n\t "), 48), None);
        assert_eq!(
            sanitize_reason(Some("  拉取订单\n  与   GA4 数据  "), 48),
            Some("拉取订单 与 GA4 数据".to_string())
        );
        let long = "这是一个非常非常非常长的申请理由，超过了十二个字符的限制";
        let out = sanitize_reason(Some(long), 12).unwrap();
        assert_eq!(out.chars().count(), 12);
        assert!(out.ends_with('…'));
    }
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::new_v4())
}
