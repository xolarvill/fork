use std::fs;
use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rusqlite::{params, Connection, OptionalExtension};

use crate::crypto::{decrypt_bytes, encrypt_bytes, unwrap_vault_key, wrap_vault_key, VaultKey, WrappedKeyRecord};
use crate::error::ForkError;
use crate::models::{
    new_id, now_iso, ActivityEntry, ActivityType, CatalogProfile, ProfileCategory, ProjectBinding,
    ProjectProfileBinding, ProjectStatus, SecretField, SecretFieldKind, SecretFieldMeta,
    SecretProfile, VaultSettings, VaultStatus,
};

const META_WRAPPED_VMK: &str = "wrapped_vmk_passphrase";
const META_OS_WRAPPED_VMK: &str = "wrapped_vmk_os";
const META_VAULT_ID: &str = "vault_id";
const META_SYNC_CONFIG: &str = "encrypted_sync_config";
const META_SYNC_STATE: &str = "sync_runtime_state";
const SYNC_CONFIG_AAD: &[u8] = b"fork.sync.config.v1";
const SETTINGS_KEY: &str = "app_settings";

pub fn default_data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("FORK_DATA_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    directories::ProjectDirs::from("dev", "fork", "Fork")
        .map(|d| d.data_local_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".fork-data"))
}

pub struct VaultStore {
    conn: Connection,
    data_dir: PathBuf,
}

impl VaultStore {
    pub fn open(data_dir: &Path) -> Result<Self, ForkError> {
        fs::create_dir_all(data_dir)?;
        let db_path = data_dir.join("vault.db");
        let conn = Connection::open(&db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS vault_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            -- Syncable encrypted profile envelopes (metadata JSON stays secret-free for locked catalog)
            CREATE TABLE IF NOT EXISTS profiles (
                id TEXT PRIMARY KEY,
                slug TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                category TEXT NOT NULL,
                description TEXT,
                field_schema_json TEXT NOT NULL,
                high_sensitivity INTEGER NOT NULL DEFAULT 0,
                encrypted_payload BLOB NOT NULL,
                updated_at TEXT NOT NULL,
                version INTEGER NOT NULL DEFAULT 1
            );

            -- Machine-local tables (never synced directly)
            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                path TEXT NOT NULL UNIQUE,
                status TEXT NOT NULL,
                bindings_json TEXT NOT NULL,
                has_local_env_copy INTEGER NOT NULL DEFAULT 0,
                local_env_path TEXT,
                last_used_at TEXT NOT NULL,
                approved_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS activities (
                id TEXT PRIMARY KEY,
                timestamp TEXT NOT NULL,
                kind TEXT NOT NULL,
                project_name TEXT,
                profile_slugs_json TEXT NOT NULL,
                summary TEXT NOT NULL,
                redaction_count INTEGER
            );
            CREATE INDEX IF NOT EXISTS idx_activities_ts ON activities(timestamp DESC);

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS deleted_profiles (
                id TEXT PRIMARY KEY,
                deleted_at TEXT NOT NULL
            );
            ",
        )?;

        Ok(Self {
            conn,
            data_dir: data_dir.to_path_buf(),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn is_initialized(&self) -> Result<bool, ForkError> {
        let found: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM vault_meta WHERE key = ?1",
                params![META_WRAPPED_VMK],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn initialize(&self, passphrase: &str) -> Result<VaultKey, ForkError> {
        if self.is_initialized()? {
            return Err(ForkError::Db("vault already initialized".to_string()));
        }
        if passphrase.chars().count() < 8 {
            return Err(ForkError::Manifest(
                "主密码至少需要 8 位字符".to_string(),
            ));
        }
        let vmk = VaultKey::generate();
        let record = wrap_vault_key(&vmk, passphrase)?;
        let json = serde_json::to_string(&record)?;
        let vault_id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)",
            params![META_WRAPPED_VMK, json],
        )?;
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO NOTHING",
            params![META_VAULT_ID, vault_id],
        )?;
        Ok(vmk)
    }

    pub fn get_or_create_vault_id(&self) -> Result<String, ForkError> {
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM vault_meta WHERE key = ?1",
                params![META_VAULT_ID],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            return Ok(id);
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)",
            params![META_VAULT_ID, id],
        )?;
        Ok(id)
    }

    pub fn get_wrapped_vmk_record(&self) -> Result<WrappedKeyRecord, ForkError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM vault_meta WHERE key = ?1",
                params![META_WRAPPED_VMK],
                |row| row.get(0),
            )
            .optional()?;
        let Some(json) = raw else {
            return Err(ForkError::VaultNotInitialized);
        };
        Ok(serde_json::from_str(&json)?)
    }

    pub fn initialize_from_cloud(
        &self,
        vault_id: &str,
        wrapped_vmk: &WrappedKeyRecord,
        vmk: &VaultKey,
        profiles: &[SecretProfile],
        tombstones: &[crate::sync::ProfileTombstone],
    ) -> Result<(), ForkError> {
        if self.is_initialized()? {
            return Err(ForkError::Db("vault already initialized".to_string()));
        }
        let json = serde_json::to_string(wrapped_vmk)?;
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)",
            params![META_WRAPPED_VMK, json],
        )?;
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_VAULT_ID, vault_id],
        )?;
        self.replace_profiles_and_tombstones(vmk, profiles, tombstones)?;
        Ok(())
    }

    pub fn save_sync_config(
        &self,
        vmk: &VaultKey,
        config: &crate::sync::SyncConfig,
    ) -> Result<(), ForkError> {
        let pt = serde_json::to_vec(config)?;
        let ct = encrypt_bytes(vmk.as_bytes(), &pt, SYNC_CONFIG_AAD)?;
        let b64 = B64.encode(ct);
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_SYNC_CONFIG, b64],
        )?;
        Ok(())
    }

    pub fn load_sync_config(
        &self,
        vmk: &VaultKey,
    ) -> Result<crate::sync::SyncConfig, ForkError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM vault_meta WHERE key = ?1",
                params![META_SYNC_CONFIG],
                |row| row.get(0),
            )
            .optional()?;
        let Some(b64) = raw else {
            return Ok(crate::sync::SyncConfig::default());
        };
        let ct = B64
            .decode(b64)
            .map_err(|e| ForkError::Crypto(format!("sync config decode: {e}")))?;
        let pt = decrypt_bytes(vmk.as_bytes(), &ct, SYNC_CONFIG_AAD)?;
        Ok(serde_json::from_slice(&pt)?)
    }

    pub fn save_sync_runtime_state(
        &self,
        state: &crate::sync::SyncRuntimeState,
    ) -> Result<(), ForkError> {
        let json = serde_json::to_string(state)?;
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_SYNC_STATE, json],
        )?;
        Ok(())
    }

    pub fn load_sync_runtime_state(&self) -> Result<crate::sync::SyncRuntimeState, ForkError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM vault_meta WHERE key = ?1",
                params![META_SYNC_STATE],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
            None => Ok(crate::sync::SyncRuntimeState::default()),
        }
    }

    pub fn list_tombstones(&self) -> Result<Vec<crate::sync::ProfileTombstone>, ForkError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, deleted_at FROM deleted_profiles")?;
        let rows = stmt.query_map([], |row| {
            Ok(crate::sync::ProfileTombstone {
                id: row.get(0)?,
                deleted_at: row.get(1)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn replace_profiles_and_tombstones(
        &self,
        vmk: &VaultKey,
        profiles: &[SecretProfile],
        tombstones: &[crate::sync::ProfileTombstone],
    ) -> Result<(), ForkError> {
        self.conn.execute("DELETE FROM profiles", [])?;
        self.conn.execute("DELETE FROM deleted_profiles", [])?;
        for p in profiles {
            self.upsert_profile(vmk, p)?;
        }
        for t in tombstones {
            self.conn.execute(
                "INSERT INTO deleted_profiles (id, deleted_at) VALUES (?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET deleted_at = excluded.deleted_at",
                params![t.id, t.deleted_at],
            )?;
        }
        Ok(())
    }

    pub fn unlock_with_passphrase(&self, passphrase: &str) -> Result<VaultKey, ForkError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM vault_meta WHERE key = ?1",
                params![META_WRAPPED_VMK],
                |row| row.get(0),
            )
            .optional()?;
        let Some(json) = raw else {
            return Err(ForkError::VaultNotInitialized);
        };
        let record: WrappedKeyRecord = serde_json::from_str(&json)?;
        unwrap_vault_key(&record, passphrase)
    }

    /// Re-wraps the existing VMK with a new passphrase + fresh Argon2id salt.
    /// Profiles and DPAPI/Keychain seals remain valid without re-encrypting every record.
    pub fn change_passphrase(
        &self,
        current_passphrase: &str,
        new_passphrase: &str,
    ) -> Result<VaultKey, ForkError> {
        if new_passphrase.chars().count() < 8 {
            return Err(ForkError::Manifest(
                "新主密码至少需要 8 位字符".to_string(),
            ));
        }
        let vmk = self.unlock_with_passphrase(current_passphrase)?;
        let record = wrap_vault_key(&vmk, new_passphrase)?;
        let json = serde_json::to_string(&record)?;
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_WRAPPED_VMK, json],
        )?;
        Ok(vmk)
    }

    /// Exports a strictly secret-free diagnostic bundle for troubleshooting / bug reports.
    pub fn export_diagnostics_log(&self, status: &VaultStatus) -> Result<PathBuf, ForkError> {
        let logs_dir = self.data_dir.join("logs");
        fs::create_dir_all(&logs_dir)?;

        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
        let out_path = logs_dir.join(format!("fork-diagnostics-{stamp}.json"));

        let catalog = self.list_catalog()?;
        let settings = self.get_settings()?;
        let projects = self.list_projects()?;
        let project_summary: Vec<serde_json::Value> = projects
            .iter()
            .map(|p| {
                serde_json::json!({
                    "name": p.name,
                    "status": p.status,
                    "bindingCount": p.bindings.len(),
                    "hasLocalEnvCopy": p.has_local_env_copy,
                    "lastUsedAt": p.last_used_at,
                    "approvedAt": p.approved_at,
                })
            })
            .collect();
        let activities = self.list_activities(500)?;

        let bundle = serde_json::json!({
            "exportedAt": now_iso(),
            "appVersion": status.app_version,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "vaultStatus": status,
            "settings": settings,
            "profileCatalog": catalog,
            "projectSummary": project_summary,
            "activities": activities,
        });

        fs::write(&out_path, serde_json::to_vec_pretty(&bundle)?)?;
        Ok(out_path)
    }

    pub fn save_os_wrapped_vmk(&self, blob: &[u8]) -> Result<(), ForkError> {
        let b64 = B64.encode(blob);
        self.conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![META_OS_WRAPPED_VMK, b64],
        )?;
        Ok(())
    }

    pub fn load_os_wrapped_vmk(&self) -> Result<Option<Vec<u8>>, ForkError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM vault_meta WHERE key = ?1",
                params![META_OS_WRAPPED_VMK],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(s) => {
                let bytes = B64
                    .decode(s)
                    .map_err(|e| ForkError::Crypto(format!("os wrapped vmk decode: {e}")))?;
                Ok(Some(bytes))
            }
            None => Ok(None),
        }
    }

    pub fn clear_os_wrapped_vmk(&self) -> Result<(), ForkError> {
        self.conn.execute(
            "DELETE FROM vault_meta WHERE key = ?1",
            params![META_OS_WRAPPED_VMK],
        )?;
        Ok(())
    }

    pub fn has_os_wrapped_vmk(&self) -> Result<bool, ForkError> {
        let exists: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM vault_meta WHERE key = ?1",
                params![META_OS_WRAPPED_VMK],
                |row| row.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    /// Works even when the vault is locked — returns zero secret values.
    pub fn list_catalog(&self) -> Result<Vec<CatalogProfile>, ForkError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, slug, name, category, field_schema_json, high_sensitivity, updated_at, version
             FROM profiles ORDER BY updated_at DESC, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let cat_str: String = row.get(3)?;
            let schema_json: String = row.get(4)?;
            let hs: i64 = row.get(5)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                cat_str,
                schema_json,
                hs != 0,
                row.get::<_, String>(6)?,
                row.get::<_, u32>(7)?,
            ))
        })?;

        let mut out = Vec::new();
        for r in rows {
            let (id, slug, name, cat_str, schema_json, high_sensitivity, updated_at, version) = r?;
            let category: ProfileCategory =
                serde_json::from_str(&format!("\"{cat_str}\"")).unwrap_or(ProfileCategory::Custom);
            let fields: Vec<SecretFieldMeta> = serde_json::from_str(&schema_json)?;
            out.push(CatalogProfile {
                id,
                slug,
                name,
                category,
                fields,
                high_sensitivity,
                updated_at,
                version,
            });
        }
        Ok(out)
    }

    pub fn list_profiles(&self, vmk: &VaultKey) -> Result<Vec<SecretProfile>, ForkError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, slug, name, category, description, high_sensitivity, encrypted_payload, updated_at, version
             FROM profiles ORDER BY updated_at DESC, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)? != 0,
                row.get::<_, Vec<u8>>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, u32>(8)?,
            ))
        })?;

        let mut out = Vec::new();
        for r in rows {
            let (id, slug, name, cat_str, description, high_sensitivity, blob, updated_at, version) =
                r?;
            let pt = decrypt_bytes(vmk.as_bytes(), &blob, id.as_bytes())?;
            let fields: Vec<SecretField> = serde_json::from_slice(&pt)?;
            let category: ProfileCategory =
                serde_json::from_str(&format!("\"{cat_str}\"")).unwrap_or(ProfileCategory::Custom);
            out.push(SecretProfile {
                id,
                slug,
                name,
                category,
                description,
                fields,
                high_sensitivity,
                updated_at,
                version,
            });
        }
        Ok(out)
    }

    pub fn get_profile_by_id(
        &self,
        vmk: &VaultKey,
        id: &str,
    ) -> Result<Option<SecretProfile>, ForkError> {
        let row = self
            .conn
            .query_row(
                "SELECT id, slug, name, category, description, high_sensitivity, encrypted_payload, updated_at, version
                 FROM profiles WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, i64>(5)? != 0,
                        row.get::<_, Vec<u8>>(6)?,
                        row.get::<_, String>(7)?,
                        row.get::<_, u32>(8)?,
                    ))
                },
            )
            .optional()?;
        let Some((id, slug, name, cat_str, description, high_sensitivity, blob, updated_at, version)) =
            row
        else {
            return Ok(None);
        };
        let pt = decrypt_bytes(vmk.as_bytes(), &blob, id.as_bytes())?;
        let fields: Vec<SecretField> = serde_json::from_slice(&pt)?;
        let category: ProfileCategory =
            serde_json::from_str(&format!("\"{cat_str}\"")).unwrap_or(ProfileCategory::Custom);
        Ok(Some(SecretProfile {
            id,
            slug,
            name,
            category,
            description,
            fields,
            high_sensitivity,
            updated_at,
            version,
        }))
    }

    pub fn upsert_profile(&self, vmk: &VaultKey, profile: &SecretProfile) -> Result<(), ForkError> {
        let cat_str = serde_json::to_string(&profile.category)?
            .trim_matches('"')
            .to_string();
        let schema: Vec<SecretFieldMeta> = profile
            .fields
            .iter()
            .map(|f| SecretFieldMeta {
                key: f.key.clone(),
                label: f.label.clone(),
                kind: f.kind,
                file_name: f.file_name.clone(),
            })
            .collect();
        let schema_json = serde_json::to_string(&schema)?;
        let fields_json = serde_json::to_vec(&profile.fields)?;
        let encrypted = encrypt_bytes(vmk.as_bytes(), &fields_json, profile.id.as_bytes())?;

        self.conn.execute(
            "INSERT INTO profiles
                (id, slug, name, category, description, field_schema_json, high_sensitivity, encrypted_payload, updated_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                slug = excluded.slug,
                name = excluded.name,
                category = excluded.category,
                description = excluded.description,
                field_schema_json = excluded.field_schema_json,
                high_sensitivity = excluded.high_sensitivity,
                encrypted_payload = excluded.encrypted_payload,
                updated_at = excluded.updated_at,
                version = excluded.version",
            params![
                profile.id,
                profile.slug,
                profile.name,
                cat_str,
                profile.description,
                schema_json,
                if profile.high_sensitivity { 1 } else { 0 },
                encrypted,
                profile.updated_at,
                profile.version,
            ],
        )?;
        self.conn.execute(
            "DELETE FROM deleted_profiles WHERE id = ?1",
            params![profile.id],
        )?;
        Ok(())
    }

    pub fn delete_profile(&self, id: &str) -> Result<Option<String>, ForkError> {
        let slug: Option<String> = self
            .conn
            .query_row("SELECT slug FROM profiles WHERE id = ?1", params![id], |r| {
                r.get(0)
            })
            .optional()?;
        self.conn
            .execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
        if slug.is_some() {
            self.conn.execute(
                "INSERT INTO deleted_profiles (id, deleted_at) VALUES (?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET deleted_at = excluded.deleted_at",
                params![id, now_iso()],
            )?;
        }

        // Strip deleted profile bindings from local projects.
        for mut proj in self.list_projects()? {
            let before = proj.bindings.len();
            proj.bindings.retain(|b| b.profile_id != id);
            if proj.bindings.len() != before {
                if proj.bindings.is_empty() {
                    self.delete_project(&proj.id)?;
                } else {
                    self.upsert_project(&proj)?;
                }
            }
        }
        Ok(slug)
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectBinding>, ForkError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, status, bindings_json, has_local_env_copy, local_env_path, last_used_at, approved_at
             FROM projects ORDER BY last_used_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)? != 0,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
            ))
        })?;

        let mut out = Vec::new();
        for r in rows {
            let (id, name, path, status_str, bindings_json, has_local_env_copy, local_env_path, last_used_at, approved_at) =
                r?;
            let status: ProjectStatus =
                serde_json::from_str(&format!("\"{status_str}\"")).unwrap_or(ProjectStatus::Active);
            let bindings: Vec<ProjectProfileBinding> = serde_json::from_str(&bindings_json)?;
            out.push(ProjectBinding {
                id,
                name,
                path,
                status,
                bindings,
                has_local_env_copy,
                local_env_path,
                last_used_at,
                approved_at,
            });
        }
        Ok(out)
    }

    pub fn find_project_by_path(&self, path: &str) -> Result<Option<ProjectBinding>, ForkError> {
        let norm = normalize_path(path);
        let all = self.list_projects()?;
        Ok(all.into_iter().find(|p| normalize_path(&p.path) == norm))
    }

    pub fn upsert_project(&self, project: &ProjectBinding) -> Result<(), ForkError> {
        let status_str = serde_json::to_string(&project.status)?
            .trim_matches('"')
            .to_string();
        let bindings_json = serde_json::to_string(&project.bindings)?;
        self.conn.execute(
            "INSERT INTO projects
                (id, name, path, status, bindings_json, has_local_env_copy, local_env_path, last_used_at, approved_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                path = excluded.path,
                status = excluded.status,
                bindings_json = excluded.bindings_json,
                has_local_env_copy = excluded.has_local_env_copy,
                local_env_path = excluded.local_env_path,
                last_used_at = excluded.last_used_at,
                approved_at = excluded.approved_at",
            params![
                project.id,
                project.name,
                project.path,
                status_str,
                bindings_json,
                if project.has_local_env_copy { 1 } else { 0 },
                project.local_env_path,
                project.last_used_at,
                project.approved_at,
            ],
        )?;
        Ok(())
    }

    pub fn delete_project(&self, id: &str) -> Result<Option<String>, ForkError> {
        let name: Option<String> = self
            .conn
            .query_row("SELECT name FROM projects WHERE id = ?1", params![id], |r| {
                r.get(0)
            })
            .optional()?;
        self.conn
            .execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        Ok(name)
    }

    pub fn list_activities(&self, limit: usize) -> Result<Vec<ActivityEntry>, ForkError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, timestamp, kind, project_name, profile_slugs_json, summary, redaction_count
             FROM activities ORDER BY timestamp DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<i64>>(6)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (id, timestamp, kind_str, project_name, slugs_json, summary, redaction_count) = r?;
            let kind: ActivityType =
                serde_json::from_str(&format!("\"{kind_str}\"")).unwrap_or(ActivityType::Vault);
            let profile_slugs: Vec<String> = serde_json::from_str(&slugs_json)?;
            out.push(ActivityEntry {
                id,
                timestamp,
                kind,
                project_name,
                profile_slugs,
                summary,
                redaction_count: redaction_count.map(|n| n as usize),
            });
        }
        Ok(out)
    }

    pub fn append_activity(&self, entry: &ActivityEntry) -> Result<(), ForkError> {
        let kind_str = serde_json::to_string(&entry.kind)?
            .trim_matches('"')
            .to_string();
        let slugs_json = serde_json::to_string(&entry.profile_slugs)?;
        self.conn.execute(
            "INSERT INTO activities (id, timestamp, kind, project_name, profile_slugs_json, summary, redaction_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                entry.id,
                entry.timestamp,
                kind_str,
                entry.project_name,
                slugs_json,
                entry.summary,
                entry.redaction_count.map(|n| n as i64),
            ],
        )?;
        Ok(())
    }

    pub fn get_settings(&self) -> Result<VaultSettings, ForkError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![SETTINGS_KEY],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
            None => Ok(VaultSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &VaultSettings) -> Result<(), ForkError> {
        let json = serde_json::to_string(settings)?;
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![SETTINGS_KEY, json],
        )?;
        Ok(())
    }

    /// Writes a managed `.env` escape-hatch copy and `.fork-temp/` files for legacy tools.
    pub fn export_project_env(
        &self,
        vmk: &VaultKey,
        project_id: &str,
    ) -> Result<ProjectBinding, ForkError> {
        let mut proj = self
            .list_projects()?
            .into_iter()
            .find(|p| p.id == project_id)
            .ok_or_else(|| ForkError::NotFound(format!("project {project_id}")))?;

        let proj_dir = PathBuf::from(&proj.path);
        fs::create_dir_all(&proj_dir)?;

        let mut lines = vec![
            "# Managed temporary export by Fork (do NOT commit to Git)".to_string(),
            format!("# Project: {}", proj.name),
            String::new(),
        ];

        let mut slugs = Vec::new();
        for b in &proj.bindings {
            let Some(profile) = self.get_profile_by_id(vmk, &b.profile_id)? else {
                continue;
            };
            slugs.push(profile.slug.clone());
            lines.push(format!("# Profile: {}", profile.slug));
            for m in &b.mappings {
                let Some(field) = profile.fields.iter().find(|f| f.key == m.field_key) else {
                    continue;
                };
                if m.is_file {
                    let temp_dir = proj_dir.join(".fork-temp");
                    fs::create_dir_all(&temp_dir)?;
                    let fname = field
                        .file_name
                        .clone()
                        .unwrap_or_else(|| format!("{}.json", m.field_key));
                    let target = temp_dir.join(&fname);
                    fs::write(&target, field.value.as_bytes())?;
                    lines.push(format!("{}={}", m.env_var, target.to_string_lossy()));
                } else {
                    lines.push(format!("{}={}", m.env_var, field.value));
                }
            }
            lines.push(String::new());
        }

        let env_path = proj_dir.join(".env");
        fs::write(&env_path, lines.join("\n"))?;

        proj.has_local_env_copy = true;
        proj.local_env_path = Some(env_path.to_string_lossy().into_owned());
        self.upsert_project(&proj)?;

        self.append_activity(&ActivityEntry {
            id: new_id("act"),
            timestamp: now_iso(),
            kind: ActivityType::EnvExport,
            project_name: Some(proj.name.clone()),
            profile_slugs: slugs,
            summary: format!("导出临时 .env · {}", env_path.to_string_lossy()),
            redaction_count: None,
        })?;

        Ok(proj)
    }

    pub fn clean_project_env(&self, project_id: &str) -> Result<ProjectBinding, ForkError> {
        let mut proj = self
            .list_projects()?
            .into_iter()
            .find(|p| p.id == project_id)
            .ok_or_else(|| ForkError::NotFound(format!("project {project_id}")))?;

        let proj_dir = PathBuf::from(&proj.path);
        let env_path = proj
            .local_env_path
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| proj_dir.join(".env"));
        if env_path.exists() {
            let _ = fs::remove_file(&env_path);
        }
        let temp_dir = proj_dir.join(".fork-temp");
        if temp_dir.exists() {
            let _ = fs::remove_dir_all(&temp_dir);
        }

        proj.has_local_env_copy = false;
        proj.local_env_path = None;
        self.upsert_project(&proj)?;

        self.append_activity(&ActivityEntry {
            id: new_id("act"),
            timestamp: now_iso(),
            kind: ActivityType::EnvCleanup,
            project_name: Some(proj.name.clone()),
            profile_slugs: Vec::new(),
            summary: format!("已清理 .env · {}", env_path.to_string_lossy()),
            redaction_count: None,
        })?;

        Ok(proj)
    }

    pub fn seed_sample_profiles(&self, vmk: &VaultKey) -> Result<usize, ForkError> {
        let now = now_iso();
        let samples = vec![
            SecretProfile {
                id: new_id("prof"),
                slug: "shopify-main".into(),
                name: "主站 Shopify Admin".into(),
                category: ProfileCategory::Shopify,
                description: None,
                fields: vec![
                    SecretField {
                        key: "domain".into(),
                        label: "店铺域名".into(),
                        kind: SecretFieldKind::Text,
                        value: "aurora-living.myshopify.com".into(),
                        file_name: None,
                    },
                    SecretField {
                        key: "admin_token".into(),
                        label: "Admin Access Token".into(),
                        kind: SecretFieldKind::Secret,
                        value: "shpat_demo_9f8a7c6d5e4b3a2c1d0e".into(),
                        file_name: None,
                    },
                    SecretField {
                        key: "api_version".into(),
                        label: "API 版本".into(),
                        kind: SecretFieldKind::Text,
                        value: "2026-10".into(),
                        file_name: None,
                    },
                ],
                high_sensitivity: false,
                updated_at: now.clone(),
                version: 1,
            },
            SecretProfile {
                id: new_id("prof"),
                slug: "ga4-main".into(),
                name: "主站 GA4 分析".into(),
                category: ProfileCategory::Google,
                description: None,
                fields: vec![
                    SecretField {
                        key: "property_id".into(),
                        label: "GA4 Property ID".into(),
                        kind: SecretFieldKind::Text,
                        value: "418293045".into(),
                        file_name: None,
                    },
                    SecretField {
                        key: "service_account_json".into(),
                        label: "Service Account JSON".into(),
                        kind: SecretFieldKind::File,
                        value: r#"{"type":"service_account","project_id":"demo-analytics"}"#.into(),
                        file_name: Some("ga4-demo-sa.json".into()),
                    },
                ],
                high_sensitivity: false,
                updated_at: now.clone(),
                version: 1,
            },
            SecretProfile {
                id: new_id("prof"),
                slug: "openai-main".into(),
                name: "OpenAI API".into(),
                category: ProfileCategory::Ai,
                description: None,
                fields: vec![SecretField {
                    key: "api_key".into(),
                    label: "API Key".into(),
                    kind: SecretFieldKind::Secret,
                    value: "sk-proj-demo-4kL9mN2pQ7rS8tU1vW3x".into(),
                    file_name: None,
                }],
                high_sensitivity: false,
                updated_at: now,
                version: 1,
            },
        ];

        let mut added = 0usize;
        let existing_slugs: Vec<String> = self.list_catalog()?.into_iter().map(|c| c.slug).collect();
        for p in samples {
            if !existing_slugs.contains(&p.slug) {
                self.upsert_profile(vmk, &p)?;
                added += 1;
            }
        }
        Ok(added)
    }
}

pub fn normalize_path(path: &str) -> String {
    let trimmed = path.trim().replace('/', "\\");
    if cfg!(target_os = "windows") {
        let stripped = trimmed.strip_prefix(r"\\?\").unwrap_or(&trimmed);
        let no_trailing = stripped.trim_end_matches('\\');
        no_trailing.to_lowercase()
    } else {
        path.trim().trim_end_matches('/').to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_path_strips_windows_verbatim_prefix() {
        #[cfg(target_os = "windows")]
        {
            assert_eq!(
                normalize_path(r"\\?\D:\Coding\App\"),
                normalize_path("d:/coding/app")
            );
        }
        #[cfg(not(target_os = "windows"))]
        {
            assert_eq!(normalize_path("/tmp/app/"), "/tmp/app");
        }
    }

    #[test]
    fn vault_init_unlock_catalog_while_locked_and_profile_crud() {
        let dir = std::env::temp_dir().join(format!("fork-core-test-{}", uuid::Uuid::new_v4()));
        let store = VaultStore::open(&dir).unwrap();
        assert!(!store.is_initialized().unwrap());

        let vmk = store.initialize("my-strong-passphrase").unwrap();
        assert!(store.is_initialized().unwrap());

        assert!(matches!(
            store.unlock_with_passphrase("wrong-pass"),
            Err(ForkError::InvalidPassphrase)
        ));
        let unlocked = store.unlock_with_passphrase("my-strong-passphrase").unwrap();
        assert_eq!(vmk.as_bytes(), unlocked.as_bytes());

        let prof = SecretProfile {
            id: "prof-1".into(),
            slug: "shopify-main".into(),
            name: "Shopify Main".into(),
            category: ProfileCategory::Shopify,
            description: None,
            fields: vec![SecretField {
                key: "admin_token".into(),
                label: "Token".into(),
                kind: SecretFieldKind::Secret,
                value: "shpat_super_secret_123456".into(),
                file_name: None,
            }],
            high_sensitivity: false,
            updated_at: now_iso(),
            version: 1,
        };
        store.upsert_profile(&vmk, &prof).unwrap();

        // Catalog must work without VMK and contain no secret value.
        let cat = store.list_catalog().unwrap();
        assert_eq!(cat.len(), 1);
        assert_eq!(cat[0].slug, "shopify-main");
        assert_eq!(cat[0].fields[0].key, "admin_token");
        let cat_json = serde_json::to_string(&cat).unwrap();
        assert!(!cat_json.contains("shpat_super_secret_123456"));

        let list = store.list_profiles(&unlocked).unwrap();
        assert_eq!(list[0].fields[0].value, "shpat_super_secret_123456");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn change_passphrase_rewraps_vmk_and_preserves_profiles() {
        let dir = std::env::temp_dir().join(format!("fork-core-pw-{}", uuid::Uuid::new_v4()));
        let store = VaultStore::open(&dir).unwrap();
        let vmk = store.initialize("initial-passphrase-1").unwrap();

        let prof = SecretProfile {
            id: "prof-pw".into(),
            slug: "meta-ads-main".into(),
            name: "Meta Ads".into(),
            category: ProfileCategory::Meta,
            description: None,
            fields: vec![SecretField {
                key: "access_token".into(),
                label: "Token".into(),
                kind: SecretFieldKind::Secret,
                value: "EAAB_super_secret_meta_token".into(),
                file_name: None,
            }],
            high_sensitivity: false,
            updated_at: now_iso(),
            version: 1,
        };
        store.upsert_profile(&vmk, &prof).unwrap();

        assert!(matches!(
            store.change_passphrase("wrong-old", "new-passphrase-2"),
            Err(ForkError::InvalidPassphrase)
        ));
        assert!(matches!(
            store.change_passphrase("initial-passphrase-1", "short"),
            Err(ForkError::Manifest(_))
        ));

        let rotated_vmk = store
            .change_passphrase("initial-passphrase-1", "new-passphrase-2")
            .unwrap();
        assert_eq!(rotated_vmk.as_bytes(), vmk.as_bytes());
        assert!(matches!(
            store.unlock_with_passphrase("initial-passphrase-1"),
            Err(ForkError::InvalidPassphrase)
        ));
        let unlocked = store.unlock_with_passphrase("new-passphrase-2").unwrap();
        let list = store.list_profiles(&unlocked).unwrap();
        assert_eq!(list[0].fields[0].value, "EAAB_super_secret_meta_token");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_diagnostics_log_contains_zero_secret_values() {
        let dir = std::env::temp_dir().join(format!("fork-core-log-{}", uuid::Uuid::new_v4()));
        let store = VaultStore::open(&dir).unwrap();
        let vmk = store.initialize("diag-passphrase-1").unwrap();

        let secret_val = "sk-proj-ULTRA-SECRET-DO-NOT-LEAK-999";
        let prof = SecretProfile {
            id: "prof-log".into(),
            slug: "openai-main".into(),
            name: "OpenAI".into(),
            category: ProfileCategory::Ai,
            description: None,
            fields: vec![SecretField {
                key: "api_key".into(),
                label: "API Key".into(),
                kind: SecretFieldKind::Secret,
                value: secret_val.into(),
                file_name: None,
            }],
            high_sensitivity: false,
            updated_at: now_iso(),
            version: 1,
        };
        store.upsert_profile(&vmk, &prof).unwrap();

        let status = VaultStatus {
            initialized: true,
            locked: false,
            biometric_available: false,
            biometric_enrolled: false,
            data_dir: dir.to_string_lossy().into_owned(),
            ipc_endpoint: "test".into(),
            app_version: "0.1.0".into(),
        };
        let log_path = store.export_diagnostics_log(&status).unwrap();
        assert!(log_path.exists());
        let raw = fs::read_to_string(&log_path).unwrap();
        assert!(!raw.contains(secret_val));
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["appVersion"], "0.1.0");
        assert_eq!(parsed["profileCatalog"][0]["slug"], "openai-main");

        let _ = fs::remove_dir_all(&dir);
    }
}
