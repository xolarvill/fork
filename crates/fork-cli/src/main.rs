use std::collections::BTreeMap;
use std::fs;
#[cfg(target_os = "windows")]
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use clap::{Parser, Subcommand};
use fork_core::ipc::{
    ipc_endpoint, CreateProfileFieldSpec, CreateProfileSpec, IpcRequest, IpcResponse,
    MigrationItemSpec, ResolvedRunPayload,
};
use fork_core::migrate;
use fork_core::models::{ProfileCategory, ProfileEnvMapping, SecretFieldKind};
use fork_core::{default_data_dir, ForkManifest, SecretRedactor};

#[derive(Parser)]
#[command(name = "fork", version, about = "Fast local CLI for the Fork secret gateway")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show daemon and vault status
    Status {
        #[arg(long)]
        json: bool,
    },
    /// List available secret profiles (names & field schemas only, never values)
    Catalog {
        #[arg(long)]
        json: bool,
    },
    /// Request batch authorization for a project manifest (fork.toml)
    Request {
        #[arg(short, long, default_value = "fork.toml")]
        manifest: PathBuf,
        #[arg(long, default_value = "fork CLI")]
        source: String,
        /// Brief 1-line reason (<= 25 CJK / 48 chars; longer text is truncated)
        #[arg(short = 'r', long)]
        reason: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Provision one or more new secret profiles via a native Fork popup
    Create {
        #[arg(long)]
        slug: Option<String>,
        #[arg(long)]
        name: Option<String>,
        /// Category: shopify, google, meta, ai, ads, custom
        #[arg(long)]
        category: Option<String>,
        /// Template preset: shopify, ga4, gsc, meta, openai, stripe, custom
        #[arg(long)]
        template: Option<String>,
        /// Field spec: key[:text|secret|file[:label[:default]]] (repeatable; quote in PowerShell)
        #[arg(long = "field")]
        fields: Vec<String>,
        /// Env var mapping: ENV_VAR=field_key (repeatable)
        #[arg(long = "env")]
        env_mappings: Vec<String>,
        /// File var mapping: ENV_VAR=field_key (repeatable)
        #[arg(long = "file")]
        file_mappings: Vec<String>,
        #[arg(long)]
        slot: Option<String>,
        /// Optional fork.toml to create/update and bind automatically after approval
        #[arg(short, long)]
        manifest: Option<PathBuf>,
        /// Optional project name when creating a new fork.toml (defaults to directory name)
        #[arg(long)]
        project_name: Option<String>,
        /// JSON file path (or '-' for stdin) containing an array of CreateProfileSpec
        #[arg(long)]
        spec: Option<PathBuf>,
        #[arg(long, default_value = "fork create")]
        source: String,
        /// Brief 1-line reason (<= 25 CJK / 48 chars; longer text is truncated)
        #[arg(short = 'r', long)]
        reason: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Scan and migrate an existing project's .env / Service Account JSON into Fork (zero plaintext exposed to agents)
    Migrate {
        #[command(subcommand)]
        action: MigrateAction,
    },
    /// Run a command with injected env vars, ephemeral files, and stdout/stderr redaction
    Run {
        #[arg(short, long, default_value = "fork.toml")]
        manifest: PathBuf,
        #[arg(long, default_value = "fork CLI")]
        source: String,
        /// Brief 1-line reason (<= 25 CJK / 48 chars; longer text is truncated)
        #[arg(short = 'r', long)]
        reason: Option<String>,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    /// Immediately lock the running Fork vault
    Lock,
    /// Manage temporary .env escape-hatch copies
    Env {
        #[command(subcommand)]
        action: EnvAction,
    },
}

#[derive(Subcommand)]
enum MigrateAction {
    /// Scan project .env and Service Account JSON files without printing plaintext values
    Scan {
        #[arg(short, long, default_value = ".")]
        path: PathBuf,
        #[arg(long = "env-file")]
        env_files: Vec<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Open one native Fork popup to import/reuse scanned credentials and write fork.toml
    Apply {
        #[arg(short, long, default_value = ".")]
        path: PathBuf,
        #[arg(long = "env-file")]
        env_files: Vec<PathBuf>,
        /// Optional JSON file containing Vec<MigrationItemSpec> from a customized scan plan
        #[arg(long)]
        plan: Option<PathBuf>,
        #[arg(short, long, default_value = "fork.toml")]
        manifest: PathBuf,
        #[arg(long, default_value = "Agent")]
        source: String,
        /// Brief 1-line reason (<= 25 CJK / 48 chars; longer text is truncated)
        #[arg(short = 'r', long)]
        reason: Option<String>,
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        write_manifest: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum EnvAction {
    /// Export a tracked temporary .env copy for legacy tools
    Export {
        #[arg(short, long, default_value = ".")]
        path: PathBuf,
    },
    /// Remove the tracked temporary .env copy and .fork-temp files
    Clean {
        #[arg(short, long, default_value = ".")]
        path: PathBuf,
    },
}

struct EphemeralDirGuard(PathBuf);

impl EphemeralDirGuard {
    fn create(data_dir: &Path) -> Result<Self, String> {
        let base = data_dir.join("tmp");
        fs::create_dir_all(&base).map_err(|e| format!("create tmp dir: {e}"))?;
        // Opportunistic sweep of orphaned temp dirs older than 24h (zero background polling!).
        sweep_stale_dirs(&base, Duration::from_secs(24 * 3600));

        let dir = base.join(format!("run-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).map_err(|e| format!("create run dir: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        }
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for EphemeralDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sweep_stale_dirs(base: &Path, max_age: Duration) {
    let now = SystemTime::now();
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > max_age);
        if stale {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn send_ipc(data_dir: &Path, req: &IpcRequest) -> Result<IpcResponse, String> {
    let endpoint = ipc_endpoint(data_dir);
    let mut encoded = serde_json::to_vec(req).map_err(|e| format!("encode request: {e}"))?;
    encoded.push(b'\n');

    #[cfg(target_os = "windows")]
    let mut stream = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&endpoint)
        .map_err(|e| format!("无法连接 Fork 守护进程（请先启动 Fork）: {e}"))?;

    #[cfg(not(target_os = "windows"))]
    let mut stream = std::os::unix::net::UnixStream::connect(&endpoint)
        .map_err(|e| format!("无法连接 Fork 守护进程（请先启动 Fork）: {e}"))?;

    stream
        .write_all(&encoded)
        .map_err(|e| format!("ipc write failed: {e}"))?;
    stream.flush().map_err(|e| format!("ipc flush failed: {e}"))?;

    let mut line = String::new();
    let mut reader = BufReader::new(stream);
    reader
        .read_line(&mut line)
        .map_err(|e| format!("ipc read failed: {e}"))?;
    if line.trim().is_empty() {
        return Err("Fork daemon returned empty response".into());
    }
    serde_json::from_str::<IpcResponse>(line.trim()).map_err(|e| format!("decode response: {e}"))
}

fn resolve_project_path(manifest_path: &Path) -> Result<String, String> {
    let parent_dir = match manifest_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => std::env::current_dir().map_err(|e| format!("get cwd: {e}"))?,
    };
    let canonical = fs::canonicalize(&parent_dir).unwrap_or(parent_dir);
    let raw = canonical.to_string_lossy();
    let cleaned = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    Ok(cleaned.to_string())
}

fn read_manifest(manifest_path: &Path) -> Result<String, String> {
    let raw = fs::read_to_string(manifest_path)
        .map_err(|e| format!("无法读取 {}: {e}", manifest_path.display()))?;
    // Validate early locally for fast feedback.
    ForkManifest::parse(&raw).map_err(|e| e.to_string())?;
    Ok(raw)
}

fn run_with_payload(
    data_dir: &Path,
    payload: ResolvedRunPayload,
    cmd_args: &[String],
) -> Result<i32, String> {
    let program = cmd_args
        .first()
        .ok_or_else(|| "missing command after '--'".to_string())?;
    let args = &cmd_args[1..];

    let guard = if payload.files.is_empty() {
        None
    } else {
        Some(EphemeralDirGuard::create(data_dir)?)
    };

    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for (k, v) in &payload.env_vars {
        command.env(k, v);
    }

    let mounted_files = payload.files.len();
    if let Some(dir_guard) = &guard {
        for f in &payload.files {
            let safe_name = Path::new(&f.file_name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("credential.json");
            let file_path = dir_guard.path().join(safe_name);
            fs::write(&file_path, f.content.as_bytes())
                .map_err(|e| format!("write ephemeral file {safe_name}: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&file_path, fs::Permissions::from_mode(0o600));
            }
            command.env(&f.env_var, &file_path);
        }
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("启动命令 '{program}' 失败: {e}"))?;

    let redactor = SecretRedactor::from_secrets(payload.redaction_values.iter().map(String::as_str));

    let stdout_handle = child.stdout.take().map(|out| {
        let r = redactor.clone();
        let writer = Arc::new(Mutex::new(std::io::stdout()));
        std::thread::spawn(move || r.stream_shared(out, writer).unwrap_or(0))
    });

    let stderr_handle = child.stderr.take().map(|err| {
        let r = redactor.clone();
        let writer = Arc::new(Mutex::new(std::io::stderr()));
        std::thread::spawn(move || r.stream_shared(err, writer).unwrap_or(0))
    });

    let status = child
        .wait()
        .map_err(|e| format!("等待子进程退出失败: {e}"))?;

    let stdout_redactions = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or(0);
    let stderr_redactions = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or(0);
    let total_redactions = stdout_redactions + stderr_redactions;

    // Report silently to daemon (best-effort; never break child exit status).
    let preview = cmd_args.join(" ");
    let _ = send_ipc(
        data_dir,
        &IpcRequest::ReportRun {
            project_name: payload.project_name,
            project_path: payload.project_path,
            profile_slugs: payload.profile_slugs,
            command_preview: if preview.len() > 80 {
                format!("{}...", &preview[..80])
            } else {
                preview
            },
            redaction_count: total_redactions,
            mounted_files,
        },
    );

    drop(guard);
    Ok(status.code().unwrap_or(1))
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let data_dir = default_data_dir();

    let code = match cli.command {
        Commands::Status { json } => match send_ipc(&data_dir, &IpcRequest::Status) {
            Ok(IpcResponse::Status { data }) => {
                if json {
                    println!("{}", serde_json::to_string_pretty(&data).unwrap());
                } else {
                    println!(
                        "Fork v{}: initialized={} locked={} biometric={}",
                        data.app_version, data.initialized, data.locked, data.biometric_enrolled
                    );
                    println!("Data: {}", data.data_dir);
                    println!("IPC:  {}", data.ipc_endpoint);
                }
                0
            }
            Ok(other) => {
                eprintln!("unexpected response: {other:?}");
                1
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },

        Commands::Catalog { json } => match send_ipc(&data_dir, &IpcRequest::Catalog) {
            Ok(IpcResponse::Catalog { profiles }) => {
                if json {
                    println!("{}", serde_json::to_string_pretty(&profiles).unwrap());
                } else if profiles.is_empty() {
                    println!("(no profiles in vault yet)");
                } else {
                    for p in profiles {
                        let fields: Vec<String> = p
                            .fields
                            .iter()
                            .map(|f| match f.kind {
                                fork_core::models::SecretFieldKind::File => format!("{}[file]", f.key),
                                _ => f.key.clone(),
                            })
                            .collect();
                        println!("{} ({})  fields: {}", p.slug, p.name, fields.join(", "));
                    }
                }
                0
            }
            Ok(IpcResponse::Error { message, .. }) => {
                eprintln!("{message}");
                1
            }
            Ok(other) => {
                eprintln!("unexpected response: {other:?}");
                1
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },

        Commands::Request {
            manifest,
            source,
            reason,
            json,
        } => {
            let result = (|| -> Result<i32, String> {
                let raw = read_manifest(&manifest)?;
                let project_path = resolve_project_path(&manifest)?;
                eprintln!("Waiting for Fork approval popup...");
                match send_ipc(
                    &data_dir,
                    &IpcRequest::RequestApproval {
                        project_path,
                        manifest_toml: raw,
                        source_label: source,
                        reason,
                    },
                )? {
                    IpcResponse::Approved {
                        already_bound,
                        profile_slugs,
                        created_slugs,
                        slot_slugs,
                    } => {
                        if json {
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&serde_json::json!({
                                    "status": "approved",
                                    "alreadyBound": already_bound,
                                    "profileSlugs": profile_slugs,
                                    "createdSlugs": created_slugs,
                                    "slotSlugs": slot_slugs,
                                }))
                                .unwrap()
                            );
                        } else if already_bound {
                            println!("already authorized: {}", profile_slugs.join(", "));
                        } else if !created_slugs.is_empty() {
                            println!(
                                "approved: {} (created: {})",
                                profile_slugs.join(", "),
                                created_slugs.join(", ")
                            );
                        } else {
                            println!("approved: {}", profile_slugs.join(", "));
                        }
                        Ok(0)
                    }
                    IpcResponse::Rejected { reason } => {
                        eprintln!("rejected: {reason}");
                        Ok(1)
                    }
                    IpcResponse::Error { message, .. } => Err(message),
                    other => Err(format!("unexpected response: {other:?}")),
                }
            })();
            match result {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }

        Commands::Create {
            slug,
            name,
            category,
            template,
            fields,
            env_mappings,
            file_mappings,
            slot,
            manifest,
            project_name: cli_project_name,
            spec,
            source,
            reason,
            json,
        } => {
            let result = (|| -> Result<i32, String> {
                let specs = if let Some(spec_path) = spec {
                    let raw = if spec_path.as_os_str() == "-" {
                        let mut buf = String::new();
                        std::io::stdin()
                            .read_to_string(&mut buf)
                            .map_err(|e| format!("read stdin spec: {e}"))?;
                        buf
                    } else {
                        fs::read_to_string(&spec_path)
                            .map_err(|e| format!("read spec {}: {e}", spec_path.display()))?
                    };
                    serde_json::from_str::<Vec<CreateProfileSpec>>(&raw)
                        .map_err(|e| format!("invalid create spec JSON: {e}"))?
                } else {
                    let slug_val = slug
                        .ok_or_else(|| "需要提供 --slug 或 --spec".to_string())?;
                    let slot_val = slot.unwrap_or_else(|| slug_val.replace('-', "_"));
                    let cat = category.as_deref().map(parse_category).transpose()?;
                    let mut field_specs = parse_field_specs(&fields)?;
                    apply_mapping_overrides(&mut field_specs, &env_mappings, false)?;
                    apply_mapping_overrides(&mut field_specs, &file_mappings, true)?;
                    vec![CreateProfileSpec {
                        slot: slot_val,
                        slug: slug_val,
                        name,
                        category: cat,
                        template,
                        high_sensitivity: false,
                        fields: field_specs,
                        reason: None,
                    }]
                };

                let (project_path, project_name) = if let Some(ref mp) = manifest {
                    let abs_dir = resolve_project_path(mp)?;
                    let pname = cli_project_name
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| {
                            if mp.exists() {
                                fs::read_to_string(mp)
                                    .ok()
                                    .and_then(|raw| ForkManifest::parse(&raw).ok())
                                    .map(|m| m.project.name)
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| {
                            Path::new(&abs_dir)
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "project".to_string())
                        });
                    (Some(abs_dir), Some(pname))
                } else {
                    (None, cli_project_name.clone())
                };

                eprintln!("Waiting for Fork approval popup...");
                match send_ipc(
                    &data_dir,
                    &IpcRequest::RequestCreate {
                        project_path,
                        project_name: project_name.clone(),
                        source_label: source,
                        specs: specs.clone(),
                        reason,
                    },
                )? {
                    IpcResponse::Approved {
                        profile_slugs,
                        created_slugs,
                        slot_slugs,
                        ..
                    } => {
                        let mut manifest_written = None;
                        if let Some(ref mp) = manifest {
                            let existing = fs::read_to_string(mp).ok();
                            let pname = project_name.as_deref().unwrap_or("project");
                            let mut current_toml = existing;
                            for s in &specs {
                                let final_slug = slot_slugs
                                    .get(&s.slot)
                                    .cloned()
                                    .unwrap_or_else(|| s.slug.clone());
                                let mappings = resolve_spec_mappings(s);
                                let merged = migrate::merge_into_manifest_toml(
                                    current_toml.as_deref(),
                                    pname,
                                    &s.slot,
                                    &final_slug,
                                    &mappings,
                                )
                                .map_err(|e| e.to_string())?;
                                current_toml = Some(merged);
                            }
                            if let Some(toml_out) = current_toml {
                                fs::write(mp, &toml_out)
                                    .map_err(|e| format!("write {}: {e}", mp.display()))?;
                                manifest_written = Some(mp.to_string_lossy().into_owned());
                            }
                        }

                        if json {
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&serde_json::json!({
                                    "status": "approved",
                                    "profileSlugs": profile_slugs,
                                    "createdSlugs": created_slugs,
                                    "slotSlugs": slot_slugs,
                                    "manifestPath": manifest_written,
                                }))
                                .unwrap()
                            );
                        } else {
                            println!(
                                "approved: {} (created: {})",
                                profile_slugs.join(", "),
                                if created_slugs.is_empty() {
                                    "none".to_string()
                                } else {
                                    created_slugs.join(", ")
                                }
                            );
                            if let Some(mp) = manifest_written {
                                println!("manifest updated: {mp}");
                            }
                        }
                        Ok(0)
                    }
                    IpcResponse::Rejected { reason } => {
                        eprintln!("rejected: {reason}");
                        Ok(1)
                    }
                    IpcResponse::Error { message, .. } => Err(message),
                    other => Err(format!("unexpected response: {other:?}")),
                }
            })();
            match result {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }

        Commands::Migrate { action } => {
            let result = match action {
                MigrateAction::Scan {
                    path,
                    env_files,
                    json,
                } => (|| -> Result<i32, String> {
                    let mut raw =
                        migrate::scan_project(&path, &env_files).map_err(|e| e.to_string())?;
                    if !raw.value_hashes.is_empty() {
                        if let Ok(IpcResponse::FingerprintMatches { matches }) = send_ipc(
                            &data_dir,
                            &IpcRequest::MatchFingerprints {
                                value_hashes: raw.value_hashes.clone(),
                            },
                        ) {
                            migrate::apply_fingerprint_matches(&mut raw, &matches);
                        }
                    }

                    if json {
                        println!("{}", serde_json::to_string_pretty(&raw.scan).unwrap());
                    } else if raw.scan.variables.is_empty() {
                        println!("No migratable .env or Service Account JSON files found.");
                    } else {
                        println!(
                            "Project: {} ({})",
                            raw.scan.project_name, raw.scan.project_path
                        );
                        println!("Sources: {}", raw.scan.source_files.join(", "));
                        for v in &raw.scan.variables {
                            let dedup = v
                                .matched_existing_slug
                                .as_deref()
                                .map(|s| format!(" [reuse: {s}]"))
                                .unwrap_or_default();
                            println!(
                                "  {} -> {}.{}  ({})  {}{}",
                                v.env_var,
                                v.suggested_slot,
                                v.field_key,
                                v.masked_preview,
                                v.source_file,
                                dedup
                            );
                        }
                        println!("\nAdvisory: {}", raw.scan.cleanup_advisory);
                    }
                    Ok(0)
                })(),

                MigrateAction::Apply {
                    path,
                    env_files,
                    plan,
                    manifest,
                    source,
                    reason,
                    write_manifest,
                    json,
                } => (|| -> Result<i32, String> {
                    let mut raw =
                        migrate::scan_project(&path, &env_files).map_err(|e| e.to_string())?;
                    if !raw.value_hashes.is_empty() {
                        if let Ok(IpcResponse::FingerprintMatches { matches }) = send_ipc(
                            &data_dir,
                            &IpcRequest::MatchFingerprints {
                                value_hashes: raw.value_hashes.clone(),
                            },
                        ) {
                            migrate::apply_fingerprint_matches(&mut raw, &matches);
                        }
                    }

                    let items: Vec<MigrationItemSpec> = if let Some(plan_path) = plan {
                        let content = fs::read_to_string(&plan_path)
                            .map_err(|e| format!("read plan {}: {e}", plan_path.display()))?;
                        serde_json::from_str(&content)
                            .map_err(|e| format!("invalid migration plan JSON: {e}"))?
                    } else {
                        raw.scan.suggested_items.clone()
                    };

                    if items.is_empty() {
                        return Err("未发现可迁移的凭证项".into());
                    }

                    eprintln!("Waiting for Fork approval popup...");
                    match send_ipc(
                        &data_dir,
                        &IpcRequest::RequestMigration {
                            project_path: raw.scan.project_path.clone(),
                            project_name: raw.scan.project_name.clone(),
                            source_label: source,
                            items: items.clone(),
                            reason,
                        },
                    )? {
                        IpcResponse::Approved {
                            profile_slugs,
                            created_slugs,
                            slot_slugs,
                            ..
                        } => {
                            let reused_slugs: Vec<String> = profile_slugs
                                .iter()
                                .filter(|s| !created_slugs.contains(s))
                                .cloned()
                                .collect();

                            let manifest_path_out = if write_manifest {
                                let target_manifest = if manifest.is_absolute() {
                                    manifest
                                } else {
                                    Path::new(&raw.scan.project_path).join(manifest)
                                };
                                let mut profiles = BTreeMap::new();
                                let mut env = BTreeMap::new();
                                let mut files = BTreeMap::new();
                                for item in &items {
                                    let Some(final_slug) = slot_slugs.get(&item.slot) else {
                                        continue;
                                    };
                                    profiles.insert(item.slot.clone(), final_slug.clone());
                                    for f in &item.fields {
                                        let reference = format!("{}.{}", item.slot, f.field_key);
                                        if f.is_file
                                            || f.kind == SecretFieldKind::File
                                        {
                                            files.insert(f.env_var.clone(), reference);
                                        } else {
                                            env.insert(f.env_var.clone(), reference);
                                        }
                                    }
                                }
                                let toml_out = migrate::render_manifest_toml(
                                    &raw.scan.project_name,
                                    &profiles,
                                    &env,
                                    &files,
                                );
                                fs::write(&target_manifest, &toml_out).map_err(|e| {
                                    format!("write {}: {e}", target_manifest.display())
                                })?;
                                Some(target_manifest.to_string_lossy().into_owned())
                            } else {
                                None
                            };

                            let next_steps = vec![
                                "Run `fork run -- <your-command>` to verify the project works with Fork.".to_string(),
                                format!(
                                    "Original plaintext files were left untouched ({}). Recommend the user delete or move them out of the project once verified, and wait for user confirmation before deleting anything.",
                                    raw.scan.source_files.join(", ")
                                ),
                            ];

                            if json {
                                println!(
                                    "{}",
                                    serde_json::to_string_pretty(&serde_json::json!({
                                        "status": "approved",
                                        "manifestPath": manifest_path_out,
                                        "createdProfiles": created_slugs,
                                        "reusedProfiles": reused_slugs,
                                        "slotSlugs": slot_slugs,
                                        "sourceFilesUntouched": raw.scan.source_files,
                                        "recommendedNextSteps": next_steps,
                                    }))
                                    .unwrap()
                                );
                            } else {
                                println!(
                                    "migrated: {} created, {} reused",
                                    created_slugs.len(),
                                    reused_slugs.len()
                                );
                                if let Some(mp) = manifest_path_out {
                                    println!("manifest: {mp}");
                                }
                                println!(
                                    "untouched plaintext files: {}",
                                    raw.scan.source_files.join(", ")
                                );
                                println!("next: {}", next_steps.join(" | "));
                            }
                            Ok(0)
                        }
                        IpcResponse::Rejected { reason } => {
                            eprintln!("rejected: {reason}");
                            Ok(1)
                        }
                        IpcResponse::Error { message, .. } => Err(message),
                        other => Err(format!("unexpected response: {other:?}")),
                    }
                })(),
            };
            match result {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }

        Commands::Run {
            manifest,
            source,
            reason,
            cmd,
        } => {
            let result = (|| -> Result<i32, String> {
                let raw = read_manifest(&manifest)?;
                let project_path = resolve_project_path(&manifest)?;

                let first = send_ipc(
                    &data_dir,
                    &IpcRequest::ResolveRun {
                        project_path: project_path.clone(),
                        manifest_toml: raw.clone(),
                    },
                )?;

                let payload = match first {
                    IpcResponse::RunReady { payload } => payload,
                    IpcResponse::Error { code, .. }
                        if code == "approval_required" || code == "vault_locked" =>
                    {
                        let effective_reason = reason.or_else(|| {
                            let preview = cmd.join(" ");
                            let short = if preview.len() > 80 {
                                format!("{}...", &preview[..80])
                            } else {
                                preview
                            };
                            Some(format!("运行命令：{short}"))
                        });
                        eprintln!("Waiting for Fork approval popup...");
                        match send_ipc(
                            &data_dir,
                            &IpcRequest::RequestApproval {
                                project_path: project_path.clone(),
                                manifest_toml: raw.clone(),
                                source_label: source,
                                reason: effective_reason,
                            },
                        )? {
                            IpcResponse::Approved { .. } => {
                                match send_ipc(
                                    &data_dir,
                                    &IpcRequest::ResolveRun {
                                        project_path,
                                        manifest_toml: raw,
                                    },
                                )? {
                                    IpcResponse::RunReady { payload } => payload,
                                    IpcResponse::Error { message, .. } => return Err(message),
                                    other => return Err(format!("unexpected response: {other:?}")),
                                }
                            }
                            IpcResponse::Rejected { reason } => return Err(reason),
                            IpcResponse::Error { message, .. } => return Err(message),
                            other => return Err(format!("unexpected response: {other:?}")),
                        }
                    }
                    IpcResponse::Error { message, .. } => return Err(message),
                    other => return Err(format!("unexpected response: {other:?}")),
                };

                run_with_payload(&data_dir, payload, &cmd)
            })();
            match result {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }

        Commands::Lock => match send_ipc(&data_dir, &IpcRequest::Lock) {
            Ok(IpcResponse::Ok) => {
                println!("locked");
                0
            }
            Ok(IpcResponse::Error { message, .. }) => {
                eprintln!("{message}");
                1
            }
            Ok(other) => {
                eprintln!("unexpected response: {other:?}");
                1
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },

        Commands::Env { action } => {
            let (op, target) = match action {
                EnvAction::Export { path } => (true, path),
                EnvAction::Clean { path } => (false, path),
            };
            let abs = fs::canonicalize(&target).unwrap_or(target);
            let req = if op {
                IpcRequest::ExportEnv {
                    project_path: abs.to_string_lossy().into_owned(),
                }
            } else {
                IpcRequest::CleanEnv {
                    project_path: abs.to_string_lossy().into_owned(),
                }
            };
            match send_ipc(&data_dir, &req) {
                Ok(IpcResponse::Ok) => {
                    println!("{}", if op { "exported .env" } else { "cleaned .env" });
                    0
                }
                Ok(IpcResponse::Error { message, .. }) => {
                    eprintln!("{message}");
                    1
                }
                Ok(other) => {
                    eprintln!("unexpected response: {other:?}");
                    1
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
    };

    ExitCode::from((code.clamp(0, 255)) as u8)
}

fn parse_category(raw: &str) -> Result<ProfileCategory, String> {
    match raw.trim().to_lowercase().as_str() {
        "shopify" => Ok(ProfileCategory::Shopify),
        "google" => Ok(ProfileCategory::Google),
        "meta" | "facebook" => Ok(ProfileCategory::Meta),
        "ai" | "openai" | "anthropic" | "gemini" => Ok(ProfileCategory::Ai),
        "ads" | "stripe" => Ok(ProfileCategory::Ads),
        "custom" => Ok(ProfileCategory::Custom),
        other => Err(format!("unknown category '{other}'")),
    }
}

fn parse_field_specs(raw_fields: &[String]) -> Result<Vec<CreateProfileFieldSpec>, String> {
    let mut out = Vec::new();
    for raw in raw_fields {
        let parts: Vec<&str> = raw.splitn(4, ':').collect();
        let key = parts[0].trim();
        if key.is_empty() {
            return Err(format!("invalid --field '{raw}': missing field key"));
        }
        let kind = parts
            .get(1)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|k| match k.to_lowercase().as_str() {
                "text" => Ok(SecretFieldKind::Text),
                "secret" => Ok(SecretFieldKind::Secret),
                "file" => Ok(SecretFieldKind::File),
                other => Err(format!("invalid field kind '{other}' in --field '{raw}'")),
            })
            .transpose()?;
        let label = parts
            .get(2)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let default_value = parts
            .get(3)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let is_file = kind == Some(SecretFieldKind::File);
        out.push(CreateProfileFieldSpec {
            key: key.to_string(),
            label,
            kind,
            default_value,
            env_var: None,
            is_file,
        });
    }
    Ok(out)
}

fn apply_mapping_overrides(
    fields: &mut Vec<CreateProfileFieldSpec>,
    raw_mappings: &[String],
    is_file: bool,
) -> Result<(), String> {
    for raw in raw_mappings {
        let (env_var, field_key) = raw
            .split_once('=')
            .ok_or_else(|| format!("invalid mapping '{raw}': expected ENV_VAR=field_key"))?;
        let env_var = env_var.trim();
        let field_key = field_key.trim();
        if let Some(existing) = fields.iter_mut().find(|f| f.key == field_key) {
            existing.env_var = Some(env_var.to_string());
            if is_file {
                existing.is_file = true;
                existing.kind = Some(SecretFieldKind::File);
            }
        } else {
            fields.push(CreateProfileFieldSpec {
                key: field_key.to_string(),
                label: None,
                kind: is_file.then_some(SecretFieldKind::File),
                default_value: None,
                env_var: Some(env_var.to_string()),
                is_file,
            });
        }
    }
    Ok(())
}

fn resolve_spec_mappings(spec: &CreateProfileSpec) -> Vec<ProfileEnvMapping> {
    if !spec.fields.is_empty() {
        return spec
            .fields
            .iter()
            .map(|f| {
                let is_file = f.is_file || f.kind == Some(SecretFieldKind::File);
                ProfileEnvMapping {
                    env_var: f
                        .env_var
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| format!("{}_{}", spec.slot, f.key).to_uppercase()),
                    field_key: f.key.clone(),
                    is_file,
                }
            })
            .collect();
    }
    let draft = spec
        .template
        .as_deref()
        .map(|tpl| migrate::template_draft(tpl, &spec.slug, spec.name.as_deref()));
    match draft {
        Some(d) => d
            .fields
            .iter()
            .map(|f| ProfileEnvMapping {
                env_var: format!("{}_{}", spec.slot, f.key).to_uppercase(),
                field_key: f.key.clone(),
                is_file: f.kind == SecretFieldKind::File,
            })
            .collect(),
        None => vec![ProfileEnvMapping {
            env_var: format!("{}_API_KEY", spec.slot).to_uppercase(),
            field_key: "api_key".into(),
            is_file: false,
        }],
    }
}
