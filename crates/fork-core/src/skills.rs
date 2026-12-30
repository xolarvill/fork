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
