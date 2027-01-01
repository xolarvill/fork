use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::models::{CatalogProfile, ProfileCategory, SecretFieldKind, VaultStatus};

/// Deterministic endpoint scoped by `data_dir` so isolated test runs never collide with a live daemon.
pub fn ipc_endpoint(data_dir: &Path) -> String {
    #[cfg(target_os = "windows")]
    {
        let normalized = data_dir.to_string_lossy().to_lowercase();
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in normalized.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!(r"\\.\pipe\fork-daemon-{hash:016x}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        data_dir.join("fork.sock").to_string_lossy().into_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProfileFieldSpec {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SecretFieldKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_var: Option<String>,
    #[serde(default)]
    pub is_file: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProfileSpec {
    pub slot: String,
    pub slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<ProfileCategory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default)]
    pub high_sensitivity: bool,
    #[serde(default)]
    pub fields: Vec<CreateProfileFieldSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationFieldPlan {
    pub env_var: String,
    pub field_key: String,
    pub label: String,
    pub kind: SecretFieldKind,
    pub source_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_var: Option<String>,
    #[serde(default)]
    pub is_file: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationItemSpec {
    pub slot: String,
    pub slug: String,
    pub name: String,
    pub category: ProfileCategory,
    #[serde(default)]
    pub high_sensitivity: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reuse_profile_slug: Option<String>,
    pub fields: Vec<MigrationFieldPlan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FingerprintMatch {
    pub hash: String,
    pub profile_id: String,
    pub profile_slug: String,
    pub profile_name: String,
    pub field_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum IpcRequest {
    Status,
    Catalog,
    MatchFingerprints {
        value_hashes: Vec<String>,
    },
    RequestApproval {
        project_path: String,
        manifest_toml: String,
        source_label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    RequestCreate {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_name: Option<String>,
        source_label: String,
        specs: Vec<CreateProfileSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    RequestMigration {
        project_path: String,
        project_name: String,
        source_label: String,
        items: Vec<MigrationItemSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    ResolveRun {
        project_path: String,
        manifest_toml: String,
    },
    ReportRun {
        project_name: String,
        project_path: String,
        profile_slugs: Vec<String>,
        command_preview: String,
        redaction_count: usize,
        mounted_files: usize,
    },
    Lock,
    ExportEnv {
        project_path: String,
    },
    CleanEnv {
        project_path: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EphemeralFilePayload {
    pub env_var: String,
    pub file_name: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedRunPayload {
    pub project_name: String,
    pub project_path: String,
    pub profile_slugs: Vec<String>,
    pub env_vars: BTreeMap<String, String>,
    pub files: Vec<EphemeralFilePayload>,
    /// All secret values (including file contents if needed) to feed into the streaming redactor.
    pub redaction_values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IpcResponse {
    Status {
        data: VaultStatus,
    },
    Catalog {
        profiles: Vec<CatalogProfile>,
    },
    FingerprintMatches {
        matches: Vec<FingerprintMatch>,
    },
    Approved {
        already_bound: bool,
        profile_slugs: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        created_slugs: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        slot_slugs: BTreeMap<String, String>,
    },
    Rejected {
        reason: String,
    },
    RunReady {
        payload: ResolvedRunPayload,
    },
    Ok,
    Error {
        code: String,
        message: String,
    },
}
