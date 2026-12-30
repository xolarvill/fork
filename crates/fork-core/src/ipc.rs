use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::models::{CatalogProfile, VaultStatus};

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum IpcRequest {
    Status,
    Catalog,
    RequestApproval {
        project_path: String,
        manifest_toml: String,
        source_label: String,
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
    Status { data: VaultStatus },
    Catalog { profiles: Vec<CatalogProfile> },
    Approved { already_bound: bool, profile_slugs: Vec<String> },
    Rejected { reason: String },
    RunReady { payload: ResolvedRunPayload },
    Ok,
    Error { code: String, message: String },
}
