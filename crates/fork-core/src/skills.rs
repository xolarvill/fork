use std::fs;
use std::path::PathBuf;

use crate::error::ForkError;
use crate::models::SkillClient;

pub const SKILL_MD_CONTENT: &str = include_str!("../../../skills/fork/SKILL.md");

struct ClientSpec {
    id: &'static str,
    name: &'static str,
    root_dir: &'static str,
    display_path: &'static str,
}

const CLIENT_SPECS: &[ClientSpec] = &[
    ClientSpec {
        id: "claude-code",
        name: "Claude Code",
        root_dir: ".claude",
        display_path: "~/.claude/skills/fork/SKILL.md",
    },
    ClientSpec {
        id: "codex",
        name: "Codex",
        root_dir: ".codex",
        display_path: "~/.codex/skills/fork/SKILL.md",
    },
    ClientSpec {
        id: "cursor",
        name: "Cursor",
        root_dir: ".cursor",
        display_path: "~/.cursor/skills/fork/SKILL.md",
    },
    ClientSpec {
        id: "antigravity",
        name: "Antigravity",
        root_dir: ".gemini",
        display_path: "~/.gemini/skills/fork/SKILL.md",
    },
];

fn home_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf())
}

fn resolve_skill_path(client_id: &str) -> Result<PathBuf, ForkError> {
    let spec = CLIENT_SPECS
        .iter()
        .find(|s| s.id == client_id)
        .ok_or_else(|| ForkError::NotFound(format!("unknown skill client: {client_id}")))?;
    let home = home_dir().ok_or_else(|| ForkError::Io("home directory not found".to_string()))?;
    Ok(home.join(spec.root_dir).join("skills").join("fork").join("SKILL.md"))
}

pub fn list_skill_clients() -> Vec<SkillClient> {
    let home = home_dir();
    CLIENT_SPECS
        .iter()
        .map(|spec| {
            let (detected, installed) = match &home {
                Some(h) => {
                    let root = h.join(spec.root_dir);
                    let skill_file = root.join("skills").join("fork").join("SKILL.md");
                    (root.exists(), skill_file.exists())
                }
                None => (false, false),
            };
            SkillClient {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                subtitle: String::new(),
                skill_path: spec.display_path.to_string(),
                detected,
                installed,
            }
        })
        .collect()
}

pub fn install_skill(client_id: &str) -> Result<(), ForkError> {
    let path = resolve_skill_path(client_id)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, SKILL_MD_CONTENT)?;
    Ok(())
}

pub fn uninstall_skill(client_id: &str) -> Result<(), ForkError> {
    let path = resolve_skill_path(client_id)?;
    if path.exists() {
        fs::remove_file(&path)?;
    }
    Ok(())
}

/// Automatically update already-installed `SKILL.md` files under `home` to the
/// embedded canonical version. Never creates files for clients that aren't installed.
pub fn sync_installed_skills_in_root(home: &std::path::Path) -> Vec<String> {
    let canonical = SKILL_MD_CONTENT.replace("\r\n", "\n");
    let mut updated = Vec::new();
    for spec in CLIENT_SPECS {
        let skill_file = home
            .join(spec.root_dir)
            .join("skills")
            .join("fork")
            .join("SKILL.md");
        if !skill_file.exists() {
            continue;
        }
        let current = fs::read_to_string(&skill_file)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        if current != canonical && fs::write(&skill_file, SKILL_MD_CONTENT).is_ok() {
            updated.push(spec.name.to_string());
        }
    }
    updated
}

pub fn sync_installed_skills() -> Vec<String> {
    match home_dir() {
        Some(h) => sync_installed_skills_in_root(&h),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_installed_skills_updates_stale_and_skips_uninstalled() {
        let root = std::env::temp_dir().join(format!("fork-skill-sync-{}", uuid::Uuid::new_v4()));
        let claude_skill = root.join(".claude").join("skills").join("fork").join("SKILL.md");
        let codex_skill = root.join(".codex").join("skills").join("fork").join("SKILL.md");
        let cursor_root = root.join(".cursor");

        fs::create_dir_all(claude_skill.parent().unwrap()).unwrap();
        fs::create_dir_all(codex_skill.parent().unwrap()).unwrap();
        fs::create_dir_all(&cursor_root).unwrap();

        fs::write(&claude_skill, "old stale skill").unwrap();
        fs::write(&codex_skill, SKILL_MD_CONTENT).unwrap();

        let updated = sync_installed_skills_in_root(&root);
        assert_eq!(updated, vec!["Claude Code".to_string()]);
        assert_eq!(
            fs::read_to_string(&claude_skill).unwrap().replace("\r\n", "\n"),
            SKILL_MD_CONTENT.replace("\r\n", "\n")
        );
        assert!(
            !cursor_root.join("skills").join("fork").join("SKILL.md").exists(),
            "must not install SKILL.md for clients that do not already have it"
        );

        let updated_again = sync_installed_skills_in_root(&root);
        assert!(updated_again.is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
