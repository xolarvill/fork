use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::ForkError;
use crate::ipc::{FingerprintMatch, MigrationFieldPlan, MigrationItemSpec};
use crate::manifest::ForkManifest;
use crate::models::{
    DraftFieldSpec, DraftProfileSpec, ProfileCategory, ProfileEnvMapping, SecretField,
    SecretFieldKind,
};

const DEFAULT_ENV_FILES: &[&str] = &[
    ".env",
    ".env.local",
    ".env.development",
    ".env.production",
];

const IGNORED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".venv",
    "venv",
    "vendor",
    "__pycache__",
];

const KNOWN_PREFIXES: &[(&str, &str, &str, ProfileCategory)] = &[
    ("SHOPIFY_", "shopify", "Shopify", ProfileCategory::Shopify),
    ("GA4_", "ga4", "GA4 分析", ProfileCategory::Google),
    ("GSC_", "gsc", "GSC 搜索控制台", ProfileCategory::Google),
    ("GOOGLE_", "google", "Google 服务", ProfileCategory::Google),
    ("META_", "meta", "Meta Marketing", ProfileCategory::Meta),
    ("FB_", "meta", "Meta / Facebook", ProfileCategory::Meta),
    ("OPENAI_", "openai", "OpenAI API", ProfileCategory::Ai),
    ("ANTHROPIC_", "anthropic", "Anthropic API", ProfileCategory::Ai),
    ("GEMINI_", "gemini", "Gemini API", ProfileCategory::Ai),
    ("STRIPE_", "stripe", "Stripe 支付", ProfileCategory::Ads),
    ("CLOUDFLARE_", "cloudflare", "Cloudflare", ProfileCategory::Custom),
    ("CF_", "cloudflare", "Cloudflare", ProfileCategory::Custom),
    ("R2_", "r2", "Cloudflare R2", ProfileCategory::Custom),
    ("RESEND_", "resend", "Resend 邮件", ProfileCategory::Custom),
    ("SENDGRID_", "sendgrid", "SendGrid 邮件", ProfileCategory::Custom),
    ("AWS_", "aws", "AWS", ProfileCategory::Custom),
];

/// Strictly secret-free variable summary returned by `fork migrate scan --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedVariable {
    pub env_var: String,
    pub field_key: String,
    pub kind: SecretFieldKind,
    pub masked_preview: String,
    pub source_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_var: Option<String>,
    pub suggested_slot: String,
    pub category: ProfileCategory,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_existing_slug: Option<String>,
}

/// Strictly secret-free project migration scan output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMigrationScan {
    pub project_name: String,
    pub project_path: String,
    pub source_files: Vec<String>,
    pub variables: Vec<ScannedVariable>,
    pub suggested_items: Vec<MigrationItemSpec>,
    pub suggested_manifest_toml: String,
    pub cleanup_advisory: String,
}

/// Internal scan bundle keeping SHA-256 value fingerprints (never serialized to CLI stdout).
#[derive(Debug, Clone)]
pub struct RawProjectScan {
    pub scan: ProjectMigrationScan,
    /// Map of `(slot, field_key) -> value_fingerprint` for deduplication against vault.
    pub field_hashes: BTreeMap<(String, String), String>,
    /// Deduplicated list of secret/file hashes to send to `IpcRequest::MatchFingerprints`.
    pub value_hashes: Vec<String>,
}

pub fn value_fingerprint(val: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(val.trim().as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn mask_secret_value(val: &str) -> String {
    let trimmed = val.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() >= 10 {
        let head: String = chars[..4].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}••••{tail}")
    } else if chars.len() >= 5 {
        let head: String = chars[..2].iter().collect();
        let tail: String = chars[chars.len() - 2..].iter().collect();
        format!("{head}••••{tail}")
    } else {
        "••••".to_string()
    }
}

pub fn parse_dotenv_str(content: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line
            .strip_prefix("export ")
            .map(str::trim_start)
            .unwrap_or(line);
        let Some((k_raw, v_raw)) = line.split_once('=') else {
            continue;
        };
        let key = k_raw.trim();
        if key.is_empty() {
            continue;
        }
        let val = parse_dotenv_value(v_raw.trim());
        out.push((key.to_string(), val));
    }
    out
}

fn parse_dotenv_value(v: &str) -> String {
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let inner = &v[1..v.len() - 1];
        let mut res = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => res.push('\n'),
                    Some('r') => res.push('\r'),
                    Some('t') => res.push('\t'),
                    Some('"') => res.push('"'),
                    Some('\\') => res.push('\\'),
                    Some(other) => {
                        res.push('\\');
                        res.push(other);
                    }
                    None => res.push('\\'),
                }
            } else {
                res.push(c);
            }
        }
        return res;
    }
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return v[1..v.len() - 1].to_string();
    }
    // Strip unquoted inline comment preceded by whitespace.
    let mut prev_ws = false;
    for (idx, ch) in v.char_indices() {
        if ch == '#' && prev_ws {
            return v[..idx].trim_end().to_string();
        }
        prev_ws = ch.is_whitespace();
    }
    v.to_string()
}

pub fn infer_category_from_hint(hint: &str, env_vars: &[String]) -> ProfileCategory {
    let mut hay = hint.to_lowercase();
    for ev in env_vars {
        hay.push(' ');
        hay.push_str(&ev.to_lowercase());
    }
    if hay.contains("shopify") {
        ProfileCategory::Shopify
    } else if hay.contains("ga4") || hay.contains("gsc") || hay.contains("google") {
        ProfileCategory::Google
    } else if hay.contains("meta") || hay.contains("facebook") || hay.contains("fb_") {
        ProfileCategory::Meta
    } else if hay.contains("openai")
        || hay.contains("anthropic")
        || hay.contains("claude")
        || hay.contains("gemini")
    {
        ProfileCategory::Ai
    } else if hay.contains("stripe") || hay.contains("ads") || hay.contains("tiktok") {
        ProfileCategory::Ads
    } else {
        ProfileCategory::Custom
    }
}

pub fn infer_field_kind(key: &str, is_file: bool) -> SecretFieldKind {
    if is_file {
        return SecretFieldKind::File;
    }
    let k = key.to_lowercase();
    const TEXT_KEYS: &[&str] = &[
        "domain",
        "shop_domain",
        "api_version",
        "property_id",
        "site_url",
        "account_id",
        "ad_account_id",
        "pixel_id",
        "region",
        "endpoint",
        "bucket",
        "base_url",
        "from_email",
        "host",
        "port",
        "prefix",
        "project_id",
        "client_email",
    ];
    if TEXT_KEYS.iter().any(|t| k == *t || k.ends_with(&format!("_{t}"))) {
        SecretFieldKind::Text
    } else {
        SecretFieldKind::Secret
    }
}

pub fn humanize_key(key: &str) -> String {
    let cleaned = key.replace('_', " ").replace('-', " ");
    cleaned
        .split_whitespace()
        .map(|part| match part.to_lowercase().as_str() {
            "api" => "API".to_string(),
            "id" => "ID".to_string(),
            "url" => "URL".to_string(),
            "json" => "JSON".to_string(),
            "ga4" => "GA4".to_string(),
            "gsc" => "GSC".to_string(),
            "aws" => "AWS".to_string(),
            "r2" => "R2".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn slugify_segment(s: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in s.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn template_draft(template: &str, slug: &str, name: Option<&str>) -> DraftProfileSpec {
    let tpl = template.trim().to_lowercase();
    let clean_slug = if slug.trim().is_empty() {
        format!("{tpl}-main")
    } else {
        slug.trim().to_string()
    };

    let (default_name, category, high_sensitivity, fields) = match tpl.as_str() {
        "shopify" => (
            "Shopify Admin",
            ProfileCategory::Shopify,
            false,
            vec![
                draft_field("domain", "店铺域名", SecretFieldKind::Text),
                draft_field("admin_token", "Admin Access Token", SecretFieldKind::Secret),
                draft_field_default("api_version", "API 版本", SecretFieldKind::Text, "2026-10"),
            ],
        ),
        "ga4" => (
            "GA4 分析",
            ProfileCategory::Google,
            false,
            vec![
                draft_field("property_id", "GA4 Property ID", SecretFieldKind::Text),
                draft_field(
                    "service_account_json",
                    "Service Account JSON",
                    SecretFieldKind::File,
                ),
            ],
        ),
        "gsc" => (
            "GSC 搜索控制台",
            ProfileCategory::Google,
            false,
            vec![
                draft_field("site_url", "站点属性 URL", SecretFieldKind::Text),
                draft_field(
                    "service_account_json",
                    "Service Account JSON",
                    SecretFieldKind::File,
                ),
            ],
        ),
        "meta" => (
            "Meta Marketing",
            ProfileCategory::Meta,
            false,
            vec![
                draft_field("ad_account_id", "Ad Account ID", SecretFieldKind::Text),
                draft_field("access_token", "Access Token", SecretFieldKind::Secret),
                draft_field("pixel_id", "Pixel ID", SecretFieldKind::Text),
            ],
        ),
        "openai" => (
            "OpenAI API",
            ProfileCategory::Ai,
            false,
            vec![
                draft_field("api_key", "API Key", SecretFieldKind::Secret),
                draft_field_default(
                    "base_url",
                    "Base URL",
                    SecretFieldKind::Text,
                    "https://api.openai.com/v1",
                ),
            ],
        ),
        "stripe" => (
            "Stripe 支付",
            ProfileCategory::Ads,
            true,
            vec![
                draft_field("secret_key", "Secret Key", SecretFieldKind::Secret),
                draft_field("webhook_secret", "Webhook Secret", SecretFieldKind::Secret),
            ],
        ),
        _ => (
            "自定义凭证",
            ProfileCategory::Custom,
            false,
            vec![draft_field("api_key", "API Key", SecretFieldKind::Secret)],
        ),
    };

    DraftProfileSpec {
        suggested_slug: clean_slug,
        suggested_name: name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_name)
            .to_string(),
        category,
        high_sensitivity,
        fields,
        matched_existing_profile_id: None,
    }
}

fn draft_field(key: &str, label: &str, kind: SecretFieldKind) -> DraftFieldSpec {
    DraftFieldSpec {
        key: key.to_string(),
        label: label.to_string(),
        kind,
        default_value: None,
        masked_preview: None,
        source_file: None,
        source_var: None,
    }
}

fn draft_field_default(
    key: &str,
    label: &str,
    kind: SecretFieldKind,
    default_value: &str,
) -> DraftFieldSpec {
    DraftFieldSpec {
        key: key.to_string(),
        label: label.to_string(),
        kind,
        default_value: Some(default_value.to_string()),
        masked_preview: None,
        source_file: None,
        source_var: None,
    }
}

pub fn infer_draft_from_slot(
    slot: &str,
    slug: &str,
    mappings: &[ProfileEnvMapping],
) -> DraftProfileSpec {
    let env_vars: Vec<String> = mappings.iter().map(|m| m.env_var.clone()).collect();
    let category = infer_category_from_hint(slug, &env_vars);
    let mut seen = BTreeSet::new();
    let mut fields = Vec::new();
    for m in mappings {
        if !seen.insert(m.field_key.clone()) {
            continue;
        }
        let kind = infer_field_kind(&m.field_key, m.is_file);
        fields.push(DraftFieldSpec {
            key: m.field_key.clone(),
            label: humanize_key(&m.field_key),
            kind,
            default_value: None,
            masked_preview: None,
            source_file: None,
            source_var: None,
        });
    }
    let clean_slug = if slug.trim().is_empty() {
        slugify_segment(slot)
    } else {
        slug.trim().to_string()
    };
    DraftProfileSpec {
        suggested_name: humanize_key(&clean_slug),
        suggested_slug: clean_slug,
        category,
        high_sensitivity: matches!(category, ProfileCategory::Ads)
            && mappings
                .iter()
                .any(|m| m.env_var.to_uppercase().contains("STRIPE")),
        fields,
        matched_existing_profile_id: None,
    }
}

fn normalize_for_prefix_check(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let stripped = s.strip_prefix("//?/").unwrap_or(&s);
    if cfg!(windows) {
        stripped.to_lowercase()
    } else {
        stripped.to_string()
    }
}

/// Strictly confine a relative or absolute file path within `project_root`.
pub fn resolve_confined_path(project_root: &Path, candidate: &str) -> Result<PathBuf, ForkError> {
    let canonical_root = fs::canonicalize(project_root)
        .map_err(|e| ForkError::Io(format!("无法解析项目目录 {}: {e}", project_root.display())))?;
    let raw = Path::new(candidate.trim());
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        canonical_root.join(raw)
    };
    let canonical_target = fs::canonicalize(&joined)
        .map_err(|e| ForkError::Io(format!("无法访问文件 {}: {e}", candidate.trim())))?;

    let root_norm = normalize_for_prefix_check(&canonical_root);
    let target_norm = normalize_for_prefix_check(&canonical_target);
    let prefix = if root_norm.ends_with('/') {
        root_norm
    } else {
        format!("{root_norm}/")
    };
    if target_norm != prefix.trim_end_matches('/') && !target_norm.starts_with(&prefix) {
        return Err(ForkError::Manifest(format!(
            "安全限制：拒绝读取项目目录之外的文件 '{}'",
            candidate.trim()
        )));
    }
    Ok(canonical_target)
}

fn display_rel_path(project_root: &Path, target: &Path) -> String {
    let root_s = normalize_for_prefix_check(project_root);
    let target_s = normalize_for_prefix_check(target);
    let raw_target = target.to_string_lossy().replace('\\', "/");
    let raw_clean = raw_target.strip_prefix("//?/").unwrap_or(&raw_target);
    let prefix = if root_s.ends_with('/') {
        root_s
    } else {
        format!("{root_s}/")
    };
    if target_s.starts_with(&prefix) && raw_clean.len() >= prefix.len() {
        raw_clean[prefix.len()..].to_string()
    } else {
        target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw_clean.to_string())
    }
}

fn is_google_service_account_json(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 256 * 1024 {
        return None;
    }
    let content = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&content).ok()?;
    let is_sa = val.get("type").and_then(|v| v.as_str()) == Some("service_account")
        && val.get("private_key").and_then(|v| v.as_str()).is_some();
    if is_sa {
        Some(content)
    } else {
        None
    }
}

fn collect_service_account_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !IGNORED_DIRS.iter().any(|d| *d == name) {
                collect_service_account_files(&path, depth + 1, out);
            }
        } else if name.to_ascii_lowercase().ends_with(".json")
            && is_google_service_account_json(&path).is_some()
        {
            out.push(path);
        }
    }
}

fn classify_env_var(env_var: &str) -> (String, String, ProfileCategory, String) {
    let upper = env_var.to_uppercase();
    for (prefix, slot, label, category) in KNOWN_PREFIXES {
        if let Some(rest) = upper.strip_prefix(prefix) {
            let field_key = rest.to_lowercase();
            let field_key = if field_key.is_empty() {
                "value".to_string()
            } else {
                field_key
            };
            return (
                (*slot).to_string(),
                (*label).to_string(),
                *category,
                field_key,
            );
        }
    }
    let prefix = upper.split('_').next().unwrap_or("custom").to_lowercase();
    let slot = if prefix.len() >= 2 && prefix != "app" && prefix != "next" && prefix != "vite" {
        slugify_segment(&prefix)
    } else {
        "custom".to_string()
    };
    let label = if slot == "custom" {
        "项目自定义凭证".to_string()
    } else {
        humanize_key(&slot)
    };
    let field_key = upper.to_lowercase();
    (slot, label, ProfileCategory::Custom, field_key)
}

fn is_example_env_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".example") || lower.ends_with(".sample") || lower.ends_with(".template")
}

pub fn scan_project(project_path: &Path, env_files: &[PathBuf]) -> Result<RawProjectScan, ForkError> {
    let canonical_root = fs::canonicalize(project_path)
        .map_err(|e| ForkError::Io(format!("无法访问项目目录 {}: {e}", project_path.display())))?;
    let project_name = canonical_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "project".to_string());

    let mut discovered_env: Vec<PathBuf> = Vec::new();
    if env_files.is_empty() {
        for name in DEFAULT_ENV_FILES {
            let p = canonical_root.join(name);
            if p.is_file() {
                discovered_env.push(p);
            }
        }
    } else {
        for ef in env_files {
            let ef_str = ef.to_string_lossy();
            let resolved = resolve_confined_path(&canonical_root, &ef_str)?;
            if resolved.is_file() {
                let name = resolved
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !is_example_env_file(&name) {
                    discovered_env.push(resolved);
                }
            }
        }
    }

    let mut source_files_set = BTreeSet::new();
    let mut variables: Vec<ScannedVariable> = Vec::new();
    let mut grouped_items: BTreeMap<String, MigrationItemSpec> = BTreeMap::new();
    let mut field_hashes: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut all_hashes: BTreeSet<String> = BTreeSet::new();
    let mut referenced_json_paths = BTreeSet::new();
    let mut seen_env_vars = BTreeSet::new();

    for env_path in &discovered_env {
        let rel_env = display_rel_path(&canonical_root, env_path);
        let content = fs::read_to_string(env_path)
            .map_err(|e| ForkError::Io(format!("读取 {} 失败: {e}", rel_env)))?;
        source_files_set.insert(rel_env.clone());

        for (env_var, raw_val) in parse_dotenv_str(&content) {
            if raw_val.trim().is_empty() {
                continue;
            }
            if !seen_env_vars.insert(env_var.clone()) {
                continue;
            }

            let (slot, label, category, field_key) = classify_env_var(&env_var);
            let maybe_json_ref = raw_val.trim().to_ascii_lowercase().ends_with(".json")
                && !raw_val.contains('\n');
            let mut is_file = false;
            let mut source_file = rel_env.clone();
            let mut source_var = Some(env_var.clone());
            let mut effective_val = raw_val.clone();

            if maybe_json_ref {
                if let Ok(resolved_json) = resolve_confined_path(&canonical_root, &raw_val) {
                    if let Some(json_content) = is_google_service_account_json(&resolved_json) {
                        let rel_json = display_rel_path(&canonical_root, &resolved_json);
                        source_files_set.insert(rel_json.clone());
                        referenced_json_paths.insert(normalize_for_prefix_check(&resolved_json));
                        source_file = rel_json;
                        source_var = None;
                        is_file = true;
                        effective_val = json_content;
                    }
                }
            }

            let kind = infer_field_kind(&field_key, is_file);
            let masked = if is_file {
                format!(
                    "Service Account JSON ({} bytes)",
                    effective_val.len()
                )
            } else {
                mask_secret_value(&effective_val)
            };

            let hash = value_fingerprint(&effective_val);
            if matches!(kind, SecretFieldKind::Secret | SecretFieldKind::File) {
                field_hashes.insert((slot.clone(), field_key.clone()), hash.clone());
                all_hashes.insert(hash);
            }

            variables.push(ScannedVariable {
                env_var: env_var.clone(),
                field_key: field_key.clone(),
                kind,
                masked_preview: masked,
                source_file: source_file.clone(),
                source_var: source_var.clone(),
                suggested_slot: slot.clone(),
                category,
                matched_existing_slug: None,
            });

            let item = grouped_items
                .entry(slot.clone())
                .or_insert_with(|| MigrationItemSpec {
                    slot: slot.clone(),
                    slug: format!("{slot}-main"),
                    name: label.clone(),
                    category,
                    high_sensitivity: slot == "stripe",
                    reuse_profile_slug: None,
                    fields: Vec::new(),
                });
            item.fields.push(MigrationFieldPlan {
                env_var,
                field_key: field_key.clone(),
                label: humanize_key(&field_key),
                kind,
                source_file,
                source_var,
                is_file,
            });
        }
    }

    // Discover standalone Google Service Account JSON files not already referenced in .env.
    let mut sa_files = Vec::new();
    collect_service_account_files(&canonical_root, 0, &mut sa_files);
    for sa_path in sa_files {
        let norm = normalize_for_prefix_check(&sa_path);
        if referenced_json_paths.contains(&norm) {
            continue;
        }
        let Some(json_content) = is_google_service_account_json(&sa_path) else {
            continue;
        };
        let rel_json = display_rel_path(&canonical_root, &sa_path);
        source_files_set.insert(rel_json.clone());
        let stem = sa_path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "google-sa".to_string());
        let slot = if stem.to_lowercase().contains("ga4") {
            "ga4".to_string()
        } else if stem.to_lowercase().contains("gsc") {
            "gsc".to_string()
        } else {
            "google".to_string()
        };
        let field_key = "service_account_json".to_string();
        let env_var = if seen_env_vars.contains("GOOGLE_APPLICATION_CREDENTIALS") {
            format!("{}_CREDENTIALS", slot.to_uppercase())
        } else {
            seen_env_vars.insert("GOOGLE_APPLICATION_CREDENTIALS".to_string());
            "GOOGLE_APPLICATION_CREDENTIALS".to_string()
        };
        let hash = value_fingerprint(&json_content);
        field_hashes.insert((slot.clone(), field_key.clone()), hash.clone());
        all_hashes.insert(hash);

        variables.push(ScannedVariable {
            env_var: env_var.clone(),
            field_key: field_key.clone(),
            kind: SecretFieldKind::File,
            masked_preview: format!("Service Account JSON ({} bytes)", json_content.len()),
            source_file: rel_json.clone(),
            source_var: None,
            suggested_slot: slot.clone(),
            category: ProfileCategory::Google,
            matched_existing_slug: None,
        });

        let item = grouped_items
            .entry(slot.clone())
            .or_insert_with(|| MigrationItemSpec {
                slot: slot.clone(),
                slug: format!("{slot}-main"),
                name: match slot.as_str() {
                    "ga4" => "GA4 分析".to_string(),
                    "gsc" => "GSC 搜索控制台".to_string(),
                    _ => "Google Service Account".to_string(),
                },
                category: ProfileCategory::Google,
                high_sensitivity: false,
                reuse_profile_slug: None,
                fields: Vec::new(),
            });
        item.fields.push(MigrationFieldPlan {
            env_var,
            field_key,
            label: "Service Account JSON".to_string(),
            kind: SecretFieldKind::File,
            source_file: rel_json,
            source_var: None,
            is_file: true,
        });
    }

    let suggested_items: Vec<MigrationItemSpec> = grouped_items.into_values().collect();
    let suggested_manifest_toml = render_manifest_from_items(&project_name, &suggested_items);
    let source_files: Vec<String> = source_files_set.into_iter().collect();
    let cleanup_advisory = if source_files.is_empty() {
        "未发现可迁移的 .env 或 Service Account JSON 文件。".to_string()
    } else {
        format!(
            "Fork 不会修改或删除原明文文件（{}）。迁移并通过 `fork run` 验证后，请向用户汇报这些文件，并推荐用户确认后删除或移出项目目录。",
            source_files.join(", ")
        )
    };

    Ok(RawProjectScan {
        scan: ProjectMigrationScan {
            project_name,
            project_path: canonical_root
                .to_string_lossy()
                .strip_prefix(r"\\?\")
                .map(str::to_string)
                .unwrap_or_else(|| canonical_root.to_string_lossy().into_owned()),
            source_files,
            variables,
            suggested_items,
            suggested_manifest_toml,
            cleanup_advisory,
        },
        field_hashes,
        value_hashes: all_hashes.into_iter().collect(),
    })
}

pub fn apply_fingerprint_matches(raw: &mut RawProjectScan, matches: &[FingerprintMatch]) {
    if matches.is_empty() {
        return;
    }
    let by_hash: BTreeMap<&str, &FingerprintMatch> =
        matches.iter().map(|m| (m.hash.as_str(), m)).collect();

    for v in &mut raw.scan.variables {
        let key = (v.suggested_slot.clone(), v.field_key.clone());
        if let Some(hash) = raw.field_hashes.get(&key) {
            if let Some(m) = by_hash.get(hash.as_str()) {
                v.matched_existing_slug = Some(m.profile_slug.clone());
            }
        }
    }

    for item in &mut raw.scan.suggested_items {
        let mut matched_slug: Option<String> = None;
        for f in &item.fields {
            if matches!(f.kind, SecretFieldKind::Secret | SecretFieldKind::File) {
                let key = (item.slot.clone(), f.field_key.clone());
                if let Some(hash) = raw.field_hashes.get(&key) {
                    if let Some(m) = by_hash.get(hash.as_str()) {
                        matched_slug = Some(m.profile_slug.clone());
                        break;
                    }
                }
            }
        }
        if let Some(slug) = matched_slug {
            item.reuse_profile_slug = Some(slug);
        }
    }

    raw.scan.suggested_manifest_toml =
        render_manifest_from_items(&raw.scan.project_name, &raw.scan.suggested_items);
}

/// Read the actual secret/file value locally inside the Rust daemon during migration approval.
pub fn load_migration_field_value(
    project_root: &Path,
    field: &MigrationFieldPlan,
) -> Result<SecretField, ForkError> {
    let resolved = resolve_confined_path(project_root, &field.source_file)?;
    let content = fs::read_to_string(&resolved)
        .map_err(|e| ForkError::Io(format!("读取 {} 失败: {e}", field.source_file)))?;

    if field.is_file || field.kind == SecretFieldKind::File {
        let file_name = resolved
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{}.json", field.field_key));
        return Ok(SecretField {
            key: field.field_key.clone(),
            label: field.label.clone(),
            kind: SecretFieldKind::File,
            value: content,
            file_name: Some(file_name),
        });
    }

    let var_name = field.source_var.as_deref().unwrap_or(&field.env_var);
    let pairs = parse_dotenv_str(&content);
    let val = pairs
        .into_iter()
        .find(|(k, _)| k == var_name)
        .map(|(_, v)| v)
        .ok_or_else(|| {
            ForkError::NotFound(format!(
                "在 {} 中未找到变量 '{}'",
                field.source_file, var_name
            ))
        })?;

    Ok(SecretField {
        key: field.field_key.clone(),
        label: field.label.clone(),
        kind: field.kind,
        value: val,
        file_name: None,
    })
}

pub fn render_manifest_toml(
    project_name: &str,
    profiles: &BTreeMap<String, String>,
    env: &BTreeMap<String, String>,
    files: &BTreeMap<String, String>,
) -> String {
    let mut lines = Vec::new();
    lines.push("[project]".to_string());
    lines.push(format!("name = {}", toml_quote(project_name)));

    if !profiles.is_empty() {
        lines.push(String::new());
        lines.push("[profiles]".to_string());
        for (k, v) in profiles {
            lines.push(format!("{k} = {}", toml_quote(v)));
        }
    }

    if !env.is_empty() {
        lines.push(String::new());
        lines.push("[env]".to_string());
        for (k, v) in env {
            lines.push(format!("{k} = {}", toml_quote(v)));
        }
    }

    if !files.is_empty() {
        lines.push(String::new());
        lines.push("[files]".to_string());
        for (k, v) in files {
            lines.push(format!("{k} = {}", toml_quote(v)));
        }
    }

    lines.push(String::new());
    lines.join("\n")
}

fn toml_quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
}

pub fn render_manifest_from_items(project_name: &str, items: &[MigrationItemSpec]) -> String {
    let mut profiles = BTreeMap::new();
    let mut env = BTreeMap::new();
    let mut files = BTreeMap::new();

    for item in items {
        let slug = item
            .reuse_profile_slug
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&item.slug);
        profiles.insert(item.slot.clone(), slug.to_string());
        for f in &item.fields {
            let reference = format!("{}.{}", item.slot, f.field_key);
            if f.is_file || f.kind == SecretFieldKind::File {
                files.insert(f.env_var.clone(), reference);
            } else {
                env.insert(f.env_var.clone(), reference);
            }
        }
    }

    render_manifest_toml(project_name, &profiles, &env, &files)
}

pub fn merge_into_manifest_toml(
    existing_toml: Option<&str>,
    project_name: &str,
    slot: &str,
    slug: &str,
    mappings: &[ProfileEnvMapping],
) -> Result<String, ForkError> {
    let (mut name, mut profiles, mut env, mut files) = match existing_toml {
        Some(raw) if !raw.trim().is_empty() => {
            let m = ForkManifest::parse(raw)?;
            (m.project.name, m.profiles, m.env, m.files)
        }
        _ => (
            project_name.to_string(),
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
        ),
    };
    if name.trim().is_empty() {
        name = project_name.to_string();
    }
    profiles.insert(slot.to_string(), slug.to_string());
    for m in mappings {
        let reference = format!("{slot}.{}", m.field_key);
        if m.is_file {
            files.insert(m.env_var.clone(), reference);
        } else {
            env.insert(m.env_var.clone(), reference);
        }
    }
    Ok(render_manifest_toml(&name, &profiles, &env, &files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dotenv_quotes_exports_and_comments() {
        let raw = r#"
# comment line
export SHOPIFY_DOMAIN="aurora.myshopify.com"
SHOPIFY_ADMIN_TOKEN='shpat_secret_123456'
API_VERSION=2026-10 # inline comment
EMPTY_VAL=
MULTILINE="line1\nline2"
"#;
        let parsed = parse_dotenv_str(raw);
        assert_eq!(parsed.len(), 5);
        assert_eq!(parsed[0], ("SHOPIFY_DOMAIN".into(), "aurora.myshopify.com".into()));
        assert_eq!(parsed[1], ("SHOPIFY_ADMIN_TOKEN".into(), "shpat_secret_123456".into()));
        assert_eq!(parsed[2], ("API_VERSION".into(), "2026-10".into()));
        assert_eq!(parsed[3], ("EMPTY_VAL".into(), "".into()));
        assert_eq!(parsed[4], ("MULTILINE".into(), "line1\nline2".into()));
    }

    #[test]
    fn masks_secrets_without_leaking_middle() {
        let masked = mask_secret_value("shpat_9f8a7c6d5e4b3a2c1d0e");
        assert!(masked.starts_with("shpa"));
        assert!(masked.ends_with("1d0e"));
        assert!(!masked.contains("9f8a7c"));
        assert_eq!(mask_secret_value("1234"), "••••");
        assert_eq!(mask_secret_value("abcdef"), "ab••••ef");
    }

    #[test]
    fn scan_groups_shopify_ga4_and_service_account_with_zero_plaintext() {
        let root = std::env::temp_dir().join(format!("fork-migrate-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let sa_content = r#"{"type":"service_account","project_id":"demo","private_key":"SUPER_PRIVATE_KEY_MATERIAL_999"}"#;
        fs::write(root.join("ga4-sa.json"), sa_content).unwrap();
        fs::write(
            root.join(".env"),
            "SHOPIFY_DOMAIN=aurora.myshopify.com\nSHOPIFY_ADMIN_TOKEN=shpat_NEVER_LEAK_ME_9999\nGA4_PROPERTY_ID=418293\nGOOGLE_APPLICATION_CREDENTIALS=./ga4-sa.json\n",
        )
        .unwrap();

        let raw = scan_project(&root, &[]).unwrap();
        let json = serde_json::to_string(&raw.scan).unwrap();
        assert!(!json.contains("shpat_NEVER_LEAK_ME_9999"));
        assert!(!json.contains("SUPER_PRIVATE_KEY_MATERIAL_999"));
        assert!(raw.scan.source_files.contains(&".env".to_string()));
        assert!(raw.scan.source_files.contains(&"ga4-sa.json".to_string()));
        assert!(raw.scan.suggested_items.iter().any(|i| i.slot == "shopify"));
        assert!(raw.scan.suggested_items.iter().any(|i| i.slot == "ga4"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprint_matches_mark_existing_profile_for_reuse() {
        let root = std::env::temp_dir().join(format!("fork-dedup-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join(".env"),
            "SHOPIFY_ADMIN_TOKEN=shpat_DUPLICATE_KEY_12345\n",
        )
        .unwrap();

        let mut raw = scan_project(&root, &[]).unwrap();
        let hash = value_fingerprint("shpat_DUPLICATE_KEY_12345");
        apply_fingerprint_matches(
            &mut raw,
            &[FingerprintMatch {
                hash,
                profile_id: "prof-1".into(),
                profile_slug: "shopify-main".into(),
                profile_name: "主站 Shopify".into(),
                field_key: "admin_token".into(),
            }],
        );
        assert_eq!(
            raw.scan.suggested_items[0].reuse_profile_slug.as_deref(),
            Some("shopify-main")
        );
        assert!(raw.scan.suggested_manifest_toml.contains("shopify = \"shopify-main\""));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn confined_path_rejects_parent_traversal() {
        let root = std::env::temp_dir().join(format!("fork-confine-{}", uuid::Uuid::new_v4()));
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();
        fs::write(root.join("outside.env"), "SECRET=nope\n").unwrap();

        let res = resolve_confined_path(&proj, "../outside.env");
        assert!(res.is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn merge_manifest_adds_and_updates_slots_cleanly() {
        let initial = r#"
[project]
name = "demo"

[profiles]
shopify = "shopify-main"

[env]
SHOPIFY_ADMIN_TOKEN = "shopify.admin_token"
"#;
        let updated = merge_into_manifest_toml(
            Some(initial),
            "demo",
            "resend",
            "resend-main",
            &[ProfileEnvMapping {
                env_var: "RESEND_API_KEY".into(),
                field_key: "api_key".into(),
                is_file: false,
            }],
        )
        .unwrap();
        let parsed = ForkManifest::parse(&updated).unwrap();
        assert_eq!(parsed.profiles.get("shopify").map(String::as_str), Some("shopify-main"));
        assert_eq!(parsed.profiles.get("resend").map(String::as_str), Some("resend-main"));
        assert_eq!(parsed.env.get("RESEND_API_KEY").map(String::as_str), Some("resend.api_key"));
    }
}
