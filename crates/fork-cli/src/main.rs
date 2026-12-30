use std::fs;
#[cfg(target_os = "windows")]
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use clap::{Parser, Subcommand};
use fork_core::ipc::{ipc_endpoint, IpcRequest, IpcResponse, ResolvedRunPayload};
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
    },
    /// Run a command with injected env vars, ephemeral files, and stdout/stderr redaction
    Run {
        #[arg(short, long, default_value = "fork.toml")]
        manifest: PathBuf,
        #[arg(long, default_value = "fork CLI")]
        source: String,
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
    let abs = fs::canonicalize(manifest_path).unwrap_or_else(|_| manifest_path.to_path_buf());
    let parent = abs.parent().unwrap_or_else(|| Path::new("."));
    Ok(parent.to_string_lossy().into_owned())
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

        Commands::Request { manifest, source } => {
            let result = (|| -> Result<i32, String> {
                let raw = read_manifest(&manifest)?;
                let project_path = resolve_project_path(&manifest)?;
                match send_ipc(
                    &data_dir,
                    &IpcRequest::RequestApproval {
                        project_path,
                        manifest_toml: raw,
                        source_label: source,
                    },
                )? {
                    IpcResponse::Approved {
                        already_bound,
                        profile_slugs,
                    } => {
                        if already_bound {
                            println!("already authorized: {}", profile_slugs.join(", "));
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

        Commands::Run {
            manifest,
            source,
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
                        match send_ipc(
                            &data_dir,
                            &IpcRequest::RequestApproval {
                                project_path: project_path.clone(),
                                manifest_toml: raw.clone(),
                                source_label: source,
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
