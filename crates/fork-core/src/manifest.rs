use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::ForkError;
use crate::models::ProfileEnvMapping;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestProject {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForkManifest {
    pub project: ManifestProject,
    #[serde(default)]
    pub profiles: BTreeMap<String, String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSlotRequest {
    pub slot: String,
    pub profile_slug: String,
    pub mappings: Vec<ProfileEnvMapping>,
}

impl ForkManifest {
    pub fn parse(toml_str: &str) -> Result<Self, ForkError> {
        let manifest: Self =
            toml::from_str(toml_str).map_err(|e| ForkError::Manifest(e.to_string()))?;
        if manifest.project.name.trim().is_empty() {
            return Err(ForkError::Manifest(
                "[project].name must not be empty".to_string(),
            ));
        }
        // Validate every env/file reference eagerly.
        let _ = manifest.resolve_slots()?;
        Ok(manifest)
    }

    pub fn resolve_slots(&self) -> Result<Vec<ResolvedSlotRequest>, ForkError> {
        let mut by_slot: BTreeMap<String, ResolvedSlotRequest> = BTreeMap::new();

        for (env_var, reference) in &self.env {
            let (slot, field_key) = split_ref(reference, env_var)?;
            let slug = self
                .profiles
                .get(slot)
                .cloned()
                .unwrap_or_else(|| slot.to_string());
            let entry = by_slot
                .entry(slot.to_string())
                .or_insert_with(|| ResolvedSlotRequest {
                    slot: slot.to_string(),
                    profile_slug: slug,
                    mappings: Vec::new(),
                });
            entry.mappings.push(ProfileEnvMapping {
                env_var: env_var.clone(),
                field_key: field_key.to_string(),
                is_file: false,
            });
        }

        for (env_var, reference) in &self.files {
            let (slot, field_key) = split_ref(reference, env_var)?;
            let slug = self
                .profiles
                .get(slot)
                .cloned()
                .unwrap_or_else(|| slot.to_string());
            let entry = by_slot
                .entry(slot.to_string())
                .or_insert_with(|| ResolvedSlotRequest {
                    slot: slot.to_string(),
                    profile_slug: slug,
                    mappings: Vec::new(),
                });
            entry.mappings.push(ProfileEnvMapping {
                env_var: env_var.clone(),
                field_key: field_key.to_string(),
                is_file: true,
            });
        }

        Ok(by_slot.into_values().collect())
    }
}

fn split_ref<'a>(reference: &'a str, env_var: &str) -> Result<(&'a str, &'a str), ForkError> {
    let mut parts = reference.splitn(2, '.');
    let slot = parts.next().unwrap_or("").trim();
    let field = parts.next().unwrap_or("").trim();
    if slot.is_empty() || field.is_empty() {
        return Err(ForkError::Manifest(format!(
            "invalid reference '{reference}' for '{env_var}' (expected 'slot.field')"
        )));
    }
    Ok((slot, field))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_manifest_with_unknown_fields_ignored() {
        let raw = r#"
[project]
name = "finance-report"
future_key = true

[profiles]
shopify = "shopify-main"
ga4 = "ga4-main"

[env]
SHOPIFY_DOMAIN = "shopify.domain"
SHOPIFY_ADMIN_TOKEN = "shopify.admin_token"

[files]
GOOGLE_APPLICATION_CREDENTIALS = "ga4.service_account_json"
"#;
        let m = ForkManifest::parse(raw).unwrap();
        assert_eq!(m.project.name, "finance-report");
        let slots = m.resolve_slots().unwrap();
        assert_eq!(slots.len(), 2);
        let ga4 = slots.iter().find(|s| s.slot == "ga4").unwrap();
        assert_eq!(ga4.profile_slug, "ga4-main");
        assert!(ga4.mappings[0].is_file);
    }

    #[test]
    fn parses_shorthand_without_profiles_table() {
        let raw = r#"
[project]
name = "quick-script"

[env]
OPENAI_API_KEY = "openai-main.api_key"
"#;
        let m = ForkManifest::parse(raw).unwrap();
        let slots = m.resolve_slots().unwrap();
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].slot, "openai-main");
        assert_eq!(slots[0].profile_slug, "openai-main");
        assert_eq!(slots[0].mappings[0].field_key, "api_key");
    }

    #[test]
    fn rejects_malformed_reference() {
        let raw = r#"
[project]
name = "bad"
[env]
FOO = "no_dot"
"#;
        assert!(ForkManifest::parse(raw).is_err());
    }
}
