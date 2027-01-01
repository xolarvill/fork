use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::crypto::{decrypt_bytes, encrypt_bytes, unwrap_vault_key, VaultKey, WrappedKeyRecord};
use crate::error::ForkError;
use crate::models::{new_id, now_iso, SecretProfile};
use crate::store::VaultStore;

type HmacSha256 = Hmac<Sha256>;

pub const SYNC_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncProviderKind {
    Disabled,
    CloudflareR2,
    LocalFolder,
}

impl Default for SyncProviderKind {
    fn default() -> Self {
        Self::Disabled
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncAccessMode {
    ReadWrite,
    ReadOnly,
}

impl Default for SyncAccessMode {
    fn default() -> Self {
        Self::ReadWrite
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct R2Config {
    pub endpoint: String,
    pub bucket: String,
    #[serde(default = "default_r2_region")]
    pub region: String,
    #[serde(default = "default_r2_prefix")]
    pub prefix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault_id: Option<String>,
    pub access_key_id: String,
    pub secret_access_key: String,
}

fn default_r2_region() -> String {
    "auto".to_string()
}

fn default_r2_prefix() -> String {
    "vaults".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFolderConfig {
    pub folder_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfig {
    #[serde(default)]
    pub provider: SyncProviderKind,
    #[serde(default)]
    pub mode: SyncAccessMode,
    #[serde(default = "default_true")]
    pub auto_sync: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r2: Option<R2Config>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_folder: Option<LocalFolderConfig>,
}

fn default_true() -> bool {
    true
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            provider: SyncProviderKind::Disabled,
            mode: SyncAccessMode::ReadWrite,
            auto_sync: true,
            r2: None,
            local_folder: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncRuntimeState {
    #[serde(default)]
    pub provider: SyncProviderKind,
    #[serde(default)]
    pub mode: SyncAccessMode,
    #[serde(default)]
    pub vault_id: String,
    #[serde(default = "default_true")]
    pub auto_sync: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<String>,
    #[serde(default)]
    pub last_revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default)]
    pub pending_push: bool,
}

/// Secret-free sync status included in `DesktopSnapshot` even when locked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusView {
    pub configured: bool,
    pub provider: SyncProviderKind,
    pub mode: SyncAccessMode,
    pub vault_id: String,
    pub auto_sync: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<String>,
    pub last_revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub pending_push: bool,
}

impl SyncRuntimeState {
    pub fn to_status_view(&self, default_vault_id: &str) -> SyncStatusView {
        SyncStatusView {
            configured: self.provider != SyncProviderKind::Disabled,
            provider: self.provider,
            mode: self.mode,
            vault_id: if self.vault_id.is_empty() {
                default_vault_id.to_string()
            } else {
                self.vault_id.clone()
            },
            auto_sync: self.auto_sync,
            last_synced_at: self.last_synced_at.clone(),
            last_revision: self.last_revision,
            last_error: self.last_error.clone(),
            pending_push: self.pending_push,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileTombstone {
    pub id: String,
    pub deleted_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncEnvelope {
    pub schema_version: u32,
    pub vault_id: String,
    pub revision: u64,
    pub updated_at: String,
    pub wrapped_vmk: WrappedKeyRecord,
    pub ciphertext_b64: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlaintextPayload {
    pub profiles: Vec<SecretProfile>,
    pub tombstones: Vec<ProfileTombstone>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteProbeResult {
    pub reachable: bool,
    pub remote_exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_vault_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_revision: Option<u64>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSummary {
    pub pushed: bool,
    pub pulled: bool,
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
    pub conflicts: usize,
    pub revision: u64,
    pub synced_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeOutcome {
    pub profiles: Vec<SecretProfile>,
    pub tombstones: Vec<ProfileTombstone>,
    pub local_changed: bool,
    pub remote_needs_push: bool,
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
    pub conflicts: usize,
}

fn sync_aad(vault_id: &str) -> Vec<u8> {
    format!("fork.sync.v{SYNC_SCHEMA_VERSION}:{vault_id}").into_bytes()
}

pub fn seal_sync_envelope(
    vault_id: &str,
    revision: u64,
    wrapped_vmk: &WrappedKeyRecord,
    vmk: &VaultKey,
    payload: &SyncPlaintextPayload,
) -> Result<SyncEnvelope, ForkError> {
    let pt = serde_json::to_vec(payload)?;
    let aad = sync_aad(vault_id);
    let ct = encrypt_bytes(vmk.as_bytes(), &pt, &aad)?;
    Ok(SyncEnvelope {
        schema_version: SYNC_SCHEMA_VERSION,
        vault_id: vault_id.to_string(),
        revision,
        updated_at: now_iso(),
        wrapped_vmk: wrapped_vmk.clone(),
        ciphertext_b64: B64.encode(ct),
    })
}

pub fn open_sync_envelope(
    envelope: &SyncEnvelope,
    vmk: &VaultKey,
) -> Result<SyncPlaintextPayload, ForkError> {
    if envelope.schema_version != SYNC_SCHEMA_VERSION {
        return Err(ForkError::Crypto(format!(
            "unsupported sync schema version: {}",
            envelope.schema_version
        )));
    }
    let ct = B64
        .decode(&envelope.ciphertext_b64)
        .map_err(|e| ForkError::Crypto(format!("invalid sync ciphertext base64: {e}")))?;
    let aad = sync_aad(&envelope.vault_id);
    let pt = decrypt_bytes(vmk.as_bytes(), &ct, &aad)?;
    Ok(serde_json::from_slice(&pt)?)
}

fn content_fingerprint(p: &SecretProfile) -> String {
    let tuple = serde_json::json!({
        "slug": p.slug,
        "name": p.name,
        "category": p.category,
        "description": p.description,
        "fields": p.fields,
        "highSensitivity": p.high_sensitivity,
    });
    hex_sha256(tuple.to_string().as_bytes())
}

fn today_compact() -> String {
    chrono::Utc::now().format("%Y%m%d").to_string()
}

fn make_unique_slug(base: &str, used: &mut BTreeSet<String>) -> String {
    let candidate = format!("{base}-conflict-{}", today_compact());
    if used.insert(candidate.clone()) {
        return candidate;
    }
    let mut n = 2usize;
    loop {
        let next = format!("{candidate}-{n}");
        if used.insert(next.clone()) {
            return next;
        }
        n += 1;
    }
}

/// Deterministic, conflict-safe per-profile merge with delete tombstones.
/// Divergent offline edits NEVER silently overwrite each other: the newer copy keeps
/// the primary slug and the older copy is preserved as `<slug>-conflict-YYYYMMDD`.
pub fn merge_states(
    local: &SyncPlaintextPayload,
    remote: &SyncPlaintextPayload,
) -> MergeOutcome {
    let mut tombstones: BTreeMap<String, String> = BTreeMap::new();
    for t in &local.tombstones {
        tombstones.insert(t.id.clone(), t.deleted_at.clone());
    }
    let mut remote_needs_push = false;
    for t in &remote.tombstones {
        match tombstones.get(&t.id) {
            Some(existing) if existing.as_str() >= t.deleted_at.as_str() => {}
            _ => {
                tombstones.insert(t.id.clone(), t.deleted_at.clone());
            }
        }
    }

    let local_map: BTreeMap<&str, &SecretProfile> =
        local.profiles.iter().map(|p| (p.id.as_str(), p)).collect();
    let remote_map: BTreeMap<&str, &SecretProfile> =
        remote.profiles.iter().map(|p| (p.id.as_str(), p)).collect();

    let mut all_ids: BTreeSet<&str> = BTreeSet::new();
    all_ids.extend(local_map.keys().copied());
    all_ids.extend(remote_map.keys().copied());

    let mut merged: Vec<SecretProfile> = Vec::new();
    let mut conflict_copies: Vec<SecretProfile> = Vec::new();
    let mut added = 0usize;
    let mut updated = 0usize;
    let mut deleted = 0usize;
    let mut conflicts = 0usize;
    let mut local_changed = false;

    for id in all_ids {
        let lp = local_map.get(id).copied();
        let rp = remote_map.get(id).copied();
        let tomb = tombstones.get(id).map(String::as_str);

        match (lp, rp) {
            (Some(l), Some(r)) => {
                let latest_update = l.updated_at.as_str().max(r.updated_at.as_str());
                if let Some(del_at) = tomb {
                    if del_at >= latest_update {
                        deleted += 1;
                        local_changed = true;
                        continue;
                    }
                    // Resurrected after tombstone.
                    tombstones.remove(id);
                }

                if content_fingerprint(l) == content_fingerprint(r) {
                    let winner = if l.updated_at >= r.updated_at { l } else { r };
                    merged.push(winner.clone());
                    continue;
                }

                // Concurrent divergent edits: keep newer as primary, preserve older as conflict copy.
                let (primary, older) = if r.updated_at > l.updated_at {
                    updated += 1;
                    (r.clone(), l.clone())
                } else {
                    (l.clone(), r.clone())
                };
                merged.push(primary);
                conflict_copies.push(older);
                conflicts += 1;
                local_changed = true;
                remote_needs_push = true;
            }
            (Some(l), None) => {
                if let Some(del_at) = tomb {
                    if del_at >= l.updated_at.as_str() {
                        deleted += 1;
                        local_changed = true;
                        continue;
                    }
                    tombstones.remove(id);
                }
                merged.push(l.clone());
                remote_needs_push = true;
            }
            (None, Some(r)) => {
                if let Some(del_at) = tomb {
                    if del_at >= r.updated_at.as_str() {
                        remote_needs_push = true;
                        continue;
                    }
                    tombstones.remove(id);
                }
                merged.push(r.clone());
                added += 1;
                local_changed = true;
            }
            (None, None) => {}
        }
    }

    let mut used_slugs: BTreeSet<String> = merged.iter().map(|p| p.slug.clone()).collect();
    for mut copy in conflict_copies {
        copy.id = new_id("prof");
        copy.slug = make_unique_slug(&copy.slug, &mut used_slugs);
        copy.name = format!("{} (冲突副本)", copy.name);
        copy.updated_at = now_iso();
        copy.version = copy.version.saturating_add(1);
        merged.push(copy);
    }

    // Ensure unique slugs even if two different machines independently created the same slug.
    let mut final_slugs: BTreeSet<String> = BTreeSet::new();
    for p in &mut merged {
        if !final_slugs.insert(p.slug.clone()) {
            p.slug = make_unique_slug(&p.slug, &mut final_slugs);
            conflicts += 1;
            local_changed = true;
            remote_needs_push = true;
        }
    }

    let merged_tombstones: Vec<ProfileTombstone> = tombstones
        .into_iter()
        .map(|(id, deleted_at)| ProfileTombstone { id, deleted_at })
        .collect();

    if merged_tombstones.len() != remote.tombstones.len() {
        remote_needs_push = true;
    }
    if merged_tombstones.len() != local.tombstones.len() {
        local_changed = true;
    }

    merged.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.name.cmp(&b.name)));

    MergeOutcome {
        profiles: merged,
        tombstones: merged_tombstones,
        local_changed,
        remote_needs_push,
        added,
        updated,
        deleted,
        conflicts,
    }
}

// ---------------------------------------------------------------------------
// Backends
// ---------------------------------------------------------------------------

trait SyncBackend {
    fn effective_vault_id(&self) -> &str;
    fn read(&self) -> Result<Option<(SyncEnvelope, Option<String>)>, ForkError>;
    fn write(
        &self,
        envelope: &SyncEnvelope,
        expected_etag: Option<&str>,
    ) -> Result<Option<String>, ForkError>;
    fn probe(&self) -> Result<RemoteProbeResult, ForkError>;
}

struct LocalFolderBackend {
    file_path: PathBuf,
    vault_id: String,
}

impl LocalFolderBackend {
    fn new(cfg: &LocalFolderConfig, default_vault_id: &str) -> Result<Self, ForkError> {
        let dir = cfg.folder_path.trim();
        if dir.is_empty() {
            return Err(ForkError::Manifest("同步目录路径不能为空".into()));
        }
        let vault_id = cfg
            .vault_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_vault_id)
            .to_string();
        let file_path = Path::new(dir)
            .join("vaults")
            .join(format!("{vault_id}.v1.enc"));
        Ok(Self {
            file_path,
            vault_id,
        })
    }
}

impl SyncBackend for LocalFolderBackend {
    fn effective_vault_id(&self) -> &str {
        &self.vault_id
    }

    fn read(&self) -> Result<Option<(SyncEnvelope, Option<String>)>, ForkError> {
        if !self.file_path.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&self.file_path)?;
        let etag = hex_sha256(&bytes);
        let env: SyncEnvelope = serde_json::from_slice(&bytes)?;
        Ok(Some((env, Some(etag))))
    }

    fn write(
        &self,
        envelope: &SyncEnvelope,
        expected_etag: Option<&str>,
    ) -> Result<Option<String>, ForkError> {
        if let Some(expected) = expected_etag {
            if self.file_path.exists() {
                let current_bytes = fs::read(&self.file_path)?;
                let current_etag = hex_sha256(&current_bytes);
                if current_etag != expected {
                    return Err(ForkError::Ipc("etag_mismatch".into()));
                }
            }
        }
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_vec_pretty(envelope)?;
        let tmp_path = self.file_path.with_extension("v1.enc.tmp");
        fs::write(&tmp_path, &data)?;
        fs::rename(&tmp_path, &self.file_path)?;
        Ok(Some(hex_sha256(&data)))
    }

    fn probe(&self) -> Result<RemoteProbeResult, ForkError> {
        let Some(base_dir) = self.file_path.parent().and_then(Path::parent) else {
            return Err(ForkError::Manifest("无效的同步目录".into()));
        };
        if !base_dir.exists() {
            return Ok(RemoteProbeResult {
                reachable: false,
                remote_exists: false,
                remote_vault_id: None,
                remote_revision: None,
                message: format!("目录不存在：{}", base_dir.display()),
            });
        }
        match self.read()? {
            Some((env, _)) => Ok(RemoteProbeResult {
                reachable: true,
                remote_exists: true,
                remote_vault_id: Some(env.vault_id),
                remote_revision: Some(env.revision),
                message: format!("已发现远端金库（rev {}）", env.revision),
            }),
            None => Ok(RemoteProbeResult {
                reachable: true,
                remote_exists: false,
                remote_vault_id: None,
                remote_revision: None,
                message: "目录可访问（尚未创建同步文件）".into(),
            }),
        }
    }
}

struct R2Backend {
    endpoint: String,
    host: String,
    bucket: String,
    region: String,
    object_key: String,
    vault_id: String,
    access_key_id: String,
    secret_access_key: String,
    agent: ureq::Agent,
}

impl R2Backend {
    fn new(cfg: &R2Config, default_vault_id: &str) -> Result<Self, ForkError> {
        let bucket = cfg.bucket.trim().trim_matches('/').to_string();
        if bucket.is_empty() {
            return Err(ForkError::Manifest("Bucket 不能为空".into()));
        }
        let mut endpoint = cfg.endpoint.trim().trim_end_matches('/').to_string();
        if !endpoint.starts_with("https://") && !endpoint.starts_with("http://") {
            return Err(ForkError::Manifest(
                "Endpoint 需以 https:// 开头".into(),
            ));
        }
        let bucket_suffix = format!("/{bucket}");
        if endpoint.ends_with(&bucket_suffix) {
            endpoint.truncate(endpoint.len() - bucket_suffix.len());
            endpoint = endpoint.trim_end_matches('/').to_string();
        }
        let host = endpoint
            .split("://")
            .nth(1)
            .unwrap_or("")
            .split('/')
            .next()
            .unwrap_or("")
            .to_string();
        if host.is_empty() {
            return Err(ForkError::Manifest("Endpoint host 无效".into()));
        }
        if cfg.access_key_id.trim().is_empty() || cfg.secret_access_key.trim().is_empty() {
            return Err(ForkError::Manifest("Access Key / Secret Key 不能为空".into()));
        }

        let vault_id = cfg
            .vault_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_vault_id)
            .to_string();
        let prefix = cfg.prefix.trim().trim_matches('/');
        let object_key = if prefix.is_empty() {
            format!("{vault_id}.v1.enc")
        } else {
            format!("{prefix}/{vault_id}.v1.enc")
        };

        let region = if cfg.region.trim().is_empty() {
            "auto".to_string()
        } else {
            cfg.region.trim().to_string()
        };

        Ok(Self {
            endpoint,
            host,
            bucket,
            region,
            object_key,
            vault_id,
            access_key_id: cfg.access_key_id.trim().to_string(),
            secret_access_key: cfg.secret_access_key.trim().to_string(),
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(20))
                .build(),
        })
    }

    fn canonical_path(&self) -> String {
        format!(
            "/{}/{}",
            encode_uri_segment(&self.bucket),
            self.object_key
                .split('/')
                .map(encode_uri_segment)
                .collect::<Vec<_>>()
                .join("/")
        )
    }

    fn object_url(&self) -> String {
        format!("{}{}", self.endpoint, self.canonical_path())
    }
}

pub fn sigv4_authorization(
    method: &str,
    canonical_uri: &str,
    host: &str,
    region: &str,
    service: &str,
    access_key: &str,
    secret_key: &str,
    payload_hash: &str,
    amz_date: &str,
) -> String {
    let date_stamp = &amz_date[..8];
    let canonical_headers =
        format!("host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let credential_scope = format!("{date_stamp}/{region}/{service}/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        hex_sha256(canonical_request.as_bytes())
    );

    let k_date = hmac_sha256(format!("AWS4{secret_key}").as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex_encode(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}"
    )
}

impl SyncBackend for R2Backend {
    fn effective_vault_id(&self) -> &str {
        &self.vault_id
    }

    fn read(&self) -> Result<Option<(SyncEnvelope, Option<String>)>, ForkError> {
        let now = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let payload_hash = hex_sha256(&[]);
        let uri = self.canonical_path();
        let auth = sigv4_authorization(
            "GET",
            &uri,
            &self.host,
            &self.region,
            "s3",
            &self.access_key_id,
            &self.secret_access_key,
            &payload_hash,
            &now,
        );

        let result = self
            .agent
            .get(&self.object_url())
            .set("Host", &self.host)
            .set("x-amz-date", &now)
            .set("x-amz-content-sha256", &payload_hash)
            .set("Authorization", &auth)
            .call();

        match result {
            Ok(resp) => {
                let etag = resp.header("etag").map(|s| s.to_string());
                let mut bytes = Vec::new();
                resp.into_reader().read_to_end(&mut bytes)?;
                let env: SyncEnvelope = serde_json::from_slice(&bytes)?;
                Ok(Some((env, etag)))
            }
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(ForkError::Io(format!("R2 读取失败 ({code}): {body}")))
            }
            Err(e) => Err(ForkError::Io(format!("R2 连接失败: {e}"))),
        }
    }

    fn write(
        &self,
        envelope: &SyncEnvelope,
        expected_etag: Option<&str>,
    ) -> Result<Option<String>, ForkError> {
        let body = serde_json::to_vec(envelope)?;
        let now = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let payload_hash = hex_sha256(&body);
        let uri = self.canonical_path();
        let auth = sigv4_authorization(
            "PUT",
            &uri,
            &self.host,
            &self.region,
            "s3",
            &self.access_key_id,
            &self.secret_access_key,
            &payload_hash,
            &now,
        );

        let mut req = self
            .agent
            .put(&self.object_url())
            .set("Host", &self.host)
            .set("Content-Type", "application/json")
            .set("x-amz-date", &now)
            .set("x-amz-content-sha256", &payload_hash)
            .set("Authorization", &auth);
        if let Some(etag) = expected_etag {
            req = req.set("If-Match", etag);
        }

        match req.send_bytes(&body) {
            Ok(resp) => Ok(resp.header("etag").map(|s| s.to_string())),
            Err(ureq::Error::Status(412, _)) => Err(ForkError::Ipc("etag_mismatch".into())),
            Err(ureq::Error::Status(code, resp)) => {
                let text = resp.into_string().unwrap_or_default();
                Err(ForkError::Io(format!("R2 写入失败 ({code}): {text}")))
            }
            Err(e) => Err(ForkError::Io(format!("R2 上传失败: {e}"))),
        }
    }

    fn probe(&self) -> Result<RemoteProbeResult, ForkError> {
        match self.read()? {
            Some((env, _)) => Ok(RemoteProbeResult {
                reachable: true,
                remote_exists: true,
                remote_vault_id: Some(env.vault_id),
                remote_revision: Some(env.revision),
                message: format!("连接成功 · 已发现远端金库（rev {}）", env.revision),
            }),
            None => Ok(RemoteProbeResult {
                reachable: true,
                remote_exists: false,
                remote_vault_id: None,
                remote_revision: None,
                message: "连接成功 · 存储为空（首次同步将自动创建）".into(),
            }),
        }
    }
}

fn build_backend(
    config: &SyncConfig,
    default_vault_id: &str,
) -> Result<Box<dyn SyncBackend>, ForkError> {
    match config.provider {
        SyncProviderKind::Disabled => Err(ForkError::Manifest("云同步未启用".into())),
        SyncProviderKind::CloudflareR2 => {
            let r2 = config
                .r2
                .as_ref()
                .ok_or_else(|| ForkError::Manifest("缺少 Cloudflare R2 配置".into()))?;
            Ok(Box::new(R2Backend::new(r2, default_vault_id)?))
        }
        SyncProviderKind::LocalFolder => {
            let lf = config
                .local_folder
                .as_ref()
                .ok_or_else(|| ForkError::Manifest("缺少本地同步目录配置".into()))?;
            Ok(Box::new(LocalFolderBackend::new(lf, default_vault_id)?))
        }
    }
}

pub fn probe_remote(
    config: &SyncConfig,
    default_vault_id: &str,
) -> Result<RemoteProbeResult, ForkError> {
    let backend = build_backend(config, default_vault_id)?;
    backend.probe()
}

pub fn sync_vault(
    store: &VaultStore,
    vmk: &VaultKey,
    config: &SyncConfig,
) -> Result<SyncSummary, ForkError> {
    let local_vault_id = store.get_or_create_vault_id()?;
    let backend = build_backend(config, &local_vault_id)?;
    let effective_vault_id = backend.effective_vault_id().to_string();
    let wrapped_vmk = store.get_wrapped_vmk_record()?;

    let mut attempt = 0u8;
    loop {
        attempt += 1;
        let local_payload = SyncPlaintextPayload {
            profiles: store.list_profiles(vmk)?,
            tombstones: store.list_tombstones()?,
        };

        let remote_opt = backend.read()?;
        let (merged_outcome, remote_rev, expected_etag, had_remote) = match remote_opt {
            Some((env, etag)) => {
                let remote_payload = open_sync_envelope(&env, vmk)?;
                let outcome = merge_states(&local_payload, &remote_payload);
                (outcome, env.revision, etag, true)
            }
            None => (
                MergeOutcome {
                    profiles: local_payload.profiles,
                    tombstones: local_payload.tombstones,
                    local_changed: false,
                    remote_needs_push: true,
                    added: 0,
                    updated: 0,
                    deleted: 0,
                    conflicts: 0,
                },
                0,
                None,
                false,
            ),
        };

        if merged_outcome.local_changed {
            store.replace_profiles_and_tombstones(
                vmk,
                &merged_outcome.profiles,
                &merged_outcome.tombstones,
            )?;
        }

        let can_push = config.mode == SyncAccessMode::ReadWrite;
        let should_push = can_push && (!had_remote || merged_outcome.remote_needs_push);
        let mut final_rev = remote_rev;
        let mut final_etag = expected_etag.clone();
        let mut pushed = false;

        if should_push {
            let next_rev = remote_rev + 1;
            let env = seal_sync_envelope(
                &effective_vault_id,
                next_rev,
                &wrapped_vmk,
                vmk,
                &SyncPlaintextPayload {
                    profiles: merged_outcome.profiles,
                    tombstones: merged_outcome.tombstones,
                },
            )?;
            match backend.write(&env, expected_etag.as_deref()) {
                Ok(new_etag) => {
                    final_rev = next_rev;
                    final_etag = new_etag;
                    pushed = true;
                }
                Err(ForkError::Ipc(msg)) if msg == "etag_mismatch" && attempt < 2 => {
                    continue;
                }
                Err(e) => {
                    let mut st = store.load_sync_runtime_state().unwrap_or_default();
                    st.provider = config.provider;
                    st.mode = config.mode;
                    st.vault_id = effective_vault_id;
                    st.auto_sync = config.auto_sync;
                    st.last_error = Some(e.to_string());
                    st.pending_push = true;
                    let _ = store.save_sync_runtime_state(&st);
                    return Err(e);
                }
            }
        }

        let synced_at = now_iso();
        let runtime = SyncRuntimeState {
            provider: config.provider,
            mode: config.mode,
            vault_id: effective_vault_id,
            auto_sync: config.auto_sync,
            last_synced_at: Some(synced_at.clone()),
            last_revision: final_rev,
            last_etag: final_etag,
            last_error: None,
            pending_push: !can_push && merged_outcome.remote_needs_push,
        };
        store.save_sync_runtime_state(&runtime)?;

        return Ok(SyncSummary {
            pushed,
            pulled: merged_outcome.local_changed,
            added: merged_outcome.added,
            updated: merged_outcome.updated,
            deleted: merged_outcome.deleted,
            conflicts: merged_outcome.conflicts,
            revision: final_rev,
            synced_at,
        });
    }
}

pub fn restore_from_remote(
    store: &VaultStore,
    config: &SyncConfig,
    passphrase: &str,
) -> Result<(VaultKey, SyncSummary), ForkError> {
    if config.provider == SyncProviderKind::Disabled {
        return Err(ForkError::Manifest("请选择云端或本地同步目录".into()));
    }
    let backend = build_backend(config, "default")?;
    let Some((env, etag)) = backend.read()? else {
        return Err(ForkError::NotFound("远端未找到加密金库文件".into()));
    };
    let vmk = unwrap_vault_key(&env.wrapped_vmk, passphrase)?;
    let payload = open_sync_envelope(&env, &vmk)?;

    store.initialize_from_cloud(
        &env.vault_id,
        &env.wrapped_vmk,
        &vmk,
        &payload.profiles,
        &payload.tombstones,
    )?;
    store.save_sync_config(&vmk, config)?;

    let synced_at = now_iso();
    store.save_sync_runtime_state(&SyncRuntimeState {
        provider: config.provider,
        mode: config.mode,
        vault_id: env.vault_id,
        auto_sync: config.auto_sync,
        last_synced_at: Some(synced_at.clone()),
        last_revision: env.revision,
        last_etag: etag,
        last_error: None,
        pending_push: false,
    })?;

    Ok((
        vmk,
        SyncSummary {
            pushed: false,
            pulled: true,
            added: payload.profiles.len(),
            updated: 0,
            deleted: 0,
            conflicts: 0,
            revision: env.revision,
            synced_at,
        },
    ))
}

// ---------------------------------------------------------------------------
// Crypto / Encoding Helpers
// ---------------------------------------------------------------------------

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn hex_sha256(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex_encode(&hasher.finalize())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn encode_uri_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for b in seg.bytes() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if safe {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ProfileCategory, SecretField, SecretFieldKind};

    fn sample_profile(id: &str, slug: &str, val: &str, updated_at: &str) -> SecretProfile {
        SecretProfile {
            id: id.into(),
            slug: slug.into(),
            name: slug.into(),
            category: ProfileCategory::Shopify,
            description: None,
            fields: vec![SecretField {
                key: "token".into(),
                label: "Token".into(),
                kind: SecretFieldKind::Secret,
                value: val.into(),
                file_name: None,
            }],
            high_sensitivity: false,
            updated_at: updated_at.into(),
            version: 1,
        }
    }

    #[test]
    fn sigv4_headers_are_well_formed() {
        let auth = sigv4_authorization(
            "PUT",
            "/my-bucket/vaults/test-id.v1.enc",
            "acct.r2.cloudflarestorage.com",
            "auto",
            "s3",
            "AKIA_TEST",
            "SECRET_TEST",
            &hex_sha256(b"hello"),
            "20270101T120000Z",
        );
        assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential=AKIA_TEST/20270101/auto/s3/aws4_request"));
        assert!(auth.contains("SignedHeaders=host;x-amz-content-sha256;x-amz-date"));
        assert!(auth.contains("Signature="));
    }

    #[test]
    fn merge_applies_tombstones_and_keeps_conflict_copy() {
        let local = SyncPlaintextPayload {
            profiles: vec![
                sample_profile("p1", "shopify-main", "old-local", "2027-01-01T10:00:00.000Z"),
                sample_profile("p2", "deleted-item", "gone", "2027-01-01T09:00:00.000Z"),
            ],
            tombstones: vec![],
        };
        let remote = SyncPlaintextPayload {
            profiles: vec![
                sample_profile("p1", "shopify-main", "newer-remote", "2027-01-01T11:00:00.000Z"),
                sample_profile("p3", "ga4-main", "ga4-secret", "2027-01-01T10:30:00.000Z"),
            ],
            tombstones: vec![ProfileTombstone {
                id: "p2".into(),
                deleted_at: "2027-01-01T10:00:00.000Z".into(),
            }],
        };

        let out = merge_states(&local, &remote);
        assert_eq!(out.conflicts, 1);
        assert_eq!(out.deleted, 1);
        assert_eq!(out.added, 1);
        assert!(out.profiles.iter().any(|p| p.slug == "shopify-main" && p.fields[0].value == "newer-remote"));
        assert!(out.profiles.iter().any(|p| p.slug.starts_with("shopify-main-conflict-") && p.fields[0].value == "old-local"));
        assert!(out.profiles.iter().any(|p| p.slug == "ga4-main"));
        assert!(!out.profiles.iter().any(|p| p.id == "p2"));
    }

    #[test]
    fn local_folder_sync_roundtrip_and_restore_on_second_machine() {
        let root = std::env::temp_dir().join(format!("fork-sync-test-{}", uuid::Uuid::new_v4()));
        let dir_a = root.join("machine-a");
        let dir_b = root.join("machine-b");
        let shared = root.join("icloud");

        let store_a = VaultStore::open(&dir_a).unwrap();
        let vmk_a = store_a.initialize("shared-master-pass").unwrap();
        let vault_id = store_a.get_or_create_vault_id().unwrap();
        store_a
            .upsert_profile(&vmk_a, &sample_profile("p1", "meta-main", "EAAB_123456", "2027-01-01T10:00:00.000Z"))
            .unwrap();

        let cfg = SyncConfig {
            provider: SyncProviderKind::LocalFolder,
            mode: SyncAccessMode::ReadWrite,
            auto_sync: true,
            r2: None,
            local_folder: Some(LocalFolderConfig {
                folder_path: shared.to_string_lossy().into_owned(),
                vault_id: Some(vault_id.clone()),
            }),
        };
        let sum_a = sync_vault(&store_a, &vmk_a, &cfg).unwrap();
        assert!(sum_a.pushed);
        assert_eq!(sum_a.revision, 1);

        // Verify cloud file contains zero plaintext secret.
        let enc_file = shared.join("vaults").join(format!("{vault_id}.v1.enc"));
        let raw_enc = fs::read_to_string(&enc_file).unwrap();
        assert!(!raw_enc.contains("EAAB_123456"));
        assert!(!raw_enc.contains("meta-main"));

        // Restore onto a brand-new Machine B.
        let store_b = VaultStore::open(&dir_b).unwrap();
        let (vmk_b, sum_b) = restore_from_remote(&store_b, &cfg, "shared-master-pass").unwrap();
        assert_eq!(vmk_a.as_bytes(), vmk_b.as_bytes());
        assert_eq!(sum_b.added, 1);
        let list_b = store_b.list_profiles(&vmk_b).unwrap();
        assert_eq!(list_b.len(), 1);
        assert_eq!(list_b[0].fields[0].value, "EAAB_123456");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn readonly_mode_pulls_without_modifying_remote() {
        let root = std::env::temp_dir().join(format!("fork-sync-ro-{}", uuid::Uuid::new_v4()));
        let dir_admin = root.join("admin");
        let dir_member = root.join("member");
        let shared = root.join("r2-sim");

        let admin = VaultStore::open(&dir_admin).unwrap();
        let vmk = admin.initialize("team-master-pass").unwrap();
        let vid = admin.get_or_create_vault_id().unwrap();
        admin
            .upsert_profile(&vmk, &sample_profile("p1", "team-shopify", "shpat_team_123", "2027-01-01T10:00:00.000Z"))
            .unwrap();

        let rw_cfg = SyncConfig {
            provider: SyncProviderKind::LocalFolder,
            mode: SyncAccessMode::ReadWrite,
            auto_sync: true,
            r2: None,
            local_folder: Some(LocalFolderConfig {
                folder_path: shared.to_string_lossy().into_owned(),
                vault_id: Some(vid.clone()),
            }),
        };
        sync_vault(&admin, &vmk, &rw_cfg).unwrap();

        let member = VaultStore::open(&dir_member).unwrap();
        let mut ro_cfg = rw_cfg.clone();
        ro_cfg.mode = SyncAccessMode::ReadOnly;
        let (member_vmk, _) = restore_from_remote(&member, &ro_cfg, "team-master-pass").unwrap();
        // Member adds a local-only item; ReadOnly sync must NOT push revision 2!
        member
            .upsert_profile(&member_vmk, &sample_profile("p2", "member-local", "local_only", "2027-01-01T11:00:00.000Z"))
            .unwrap();
        let sum = sync_vault(&member, &member_vmk, &ro_cfg).unwrap();
        assert!(!sum.pushed);
        assert_eq!(sum.revision, 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn r2_endpoint_strips_duplicate_bucket_suffix() {
        let cfg = R2Config {
            endpoint: "https://acc.r2.cloudflarestorage.com/fork-vault/".into(),
            bucket: "fork-vault".into(),
            region: "auto".into(),
            prefix: "vaults".into(),
            vault_id: Some("v1".into()),
            access_key_id: "AKIA_TEST".into(),
            secret_access_key: "SECRET_TEST".into(),
        };
        let backend = R2Backend::new(&cfg, "default-id").unwrap();
        assert_eq!(backend.canonical_path(), "/fork-vault/vaults/v1.v1.enc");
        assert_eq!(
            backend.object_url(),
            "https://acc.r2.cloudflarestorage.com/fork-vault/vaults/v1.v1.enc"
        );
    }
}
