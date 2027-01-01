use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use fork_core::ipc::{
    CreateProfileSpec, EphemeralFilePayload, FingerprintMatch, IpcRequest, IpcResponse,
    MigrationItemSpec, ResolvedRunPayload,
};
use fork_core::migrate;
use fork_core::models::{
    new_id, now_iso, sanitize_reason, ActivityEntry, ActivityType, ApprovalDecision,
    ApprovalItemMode, ApprovalProfileRequest, ApprovalRequest, ApprovalResolution, DraftFieldSpec,
    DraftProfileSpec, ProfileCategory, ProfileEnvMapping, ProjectProfileBinding, ProjectStatus,
    SecretField, SecretFieldKind, MAX_ITEM_REASON_CHARS, MAX_REQUEST_REASON_CHARS,
};
use fork_core::ForkManifest;
use tauri::AppHandle;

use crate::{check_auto_lock, emit_state_changed, open_approval_window, set_locked_internal, DaemonCore};

pub fn start_ipc_server(app: AppHandle, core: Arc<DaemonCore>) {
    let endpoint = core.ipc_endpoint.clone();
    std::thread::Builder::new()
        .name("fork-ipc-server".into())
        .spawn(move || {
            #[cfg(target_os = "windows")]
            run_windows_pipe_server(endpoint, app, core);

            #[cfg(not(target_os = "windows"))]
            run_unix_socket_server(endpoint, app, core);
        })
        .ok();
}

#[cfg(target_os = "windows")]
fn run_windows_pipe_server(pipe_name: String, app: AppHandle, core: Arc<DaemonCore>) {
    use std::fs::File;
    use std::os::windows::io::FromRawHandle;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };

    let wide_name = HSTRING::from(pipe_name.as_str());

    loop {
        let handle = unsafe {
            CreateNamedPipeW(
                &wide_name,
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                None,
            )
        };

        if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }

        let connected = unsafe { ConnectNamedPipe(handle, None) };
        let ok = match connected {
            Ok(()) => true,
            Err(err) => err.code() == ERROR_PIPE_CONNECTED.to_hresult(),
        };

        if !ok {
            let _ = unsafe { File::from_raw_handle(handle.0 as *mut std::ffi::c_void) };
            continue;
        }

        let app_clone = app.clone();
        let core_clone = core.clone();
        let raw_addr = handle.0 as usize;
        std::thread::spawn(move || {
            use std::os::windows::io::AsRawHandle;
            let file = unsafe { File::from_raw_handle(raw_addr as *mut std::ffi::c_void) };
            let _ = handle_connection(&file, &app_clone, &core_clone);
            let h = windows::Win32::Foundation::HANDLE(file.as_raw_handle());
            let _ = unsafe { DisconnectNamedPipe(h) };
            drop(file);
        });
    }
}

#[cfg(not(target_os = "windows"))]
fn run_unix_socket_server(socket_path: String, app: AppHandle, core: Arc<DaemonCore>) {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    let path = std::path::Path::new(&socket_path);
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let Ok(listener) = UnixListener::bind(path) else {
        return;
    };
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));

    for stream in listener.incoming() {
        if let Ok(stream) = stream {
            let app_clone = app.clone();
            let core_clone = core.clone();
            std::thread::spawn(move || {
                let _ = handle_connection(stream, &app_clone, &core_clone);
            });
        }
    }
}

fn handle_connection<S: std::io::Read + std::io::Write>(
    mut stream: S,
    app: &AppHandle,
    core: &Arc<DaemonCore>,
) -> std::io::Result<()> {
    let mut line = String::new();
    {
        let mut reader = BufReader::new(&mut stream);
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(());
        }
    }

    let resp = match serde_json::from_str::<IpcRequest>(line.trim()) {
        Ok(req) => process_request(req, app, core),
        Err(e) => IpcResponse::Error {
            code: "invalid_request".into(),
            message: format!("invalid IPC JSON: {e}"),
        },
    };

    let mut encoded = serde_json::to_vec(&resp).unwrap_or_else(|_| {
        br#"{"status":"error","code":"encode","message":"failed to encode response"}"#.to_vec()
    });
    encoded.push(b'\n');
    stream.write_all(&encoded)?;
    stream.flush()?;
    Ok(())
}

fn process_request(req: IpcRequest, app: &AppHandle, core: &Arc<DaemonCore>) -> IpcResponse {
    check_auto_lock(app, core);

    match req {
        IpcRequest::Status => match core.vault_status() {
            Ok(data) => IpcResponse::Status { data },
            Err(e) => err_resp("status_error", e.to_string()),
        },

        IpcRequest::Catalog => {
            let Ok(store) = core.store.lock() else {
                return err_resp("lock", "store mutex poisoned");
            };
            match store.list_catalog() {
                Ok(profiles) => IpcResponse::Catalog { profiles },
                Err(e) => err_resp("catalog_error", e.to_string()),
            }
        }

        IpcRequest::MatchFingerprints { value_hashes } => {
            handle_match_fingerprints(core, &value_hashes)
        }

        IpcRequest::Lock => {
            set_locked_internal(app, core, true);
            IpcResponse::Ok
        }

        IpcRequest::RequestApproval {
            project_path,
            manifest_toml,
            source_label,
            reason,
        } => handle_request_approval(
            app,
            core,
            &project_path,
            &manifest_toml,
            &source_label,
            reason.as_deref(),
        ),

        IpcRequest::RequestCreate {
            project_path,
            project_name,
            source_label,
            specs,
            reason,
        } => handle_request_create(
            app,
            core,
            project_path.as_deref(),
            project_name.as_deref(),
            &source_label,
            &specs,
            reason.as_deref(),
        ),

        IpcRequest::RequestMigration {
            project_path,
            project_name,
            source_label,
            items,
            reason,
        } => handle_request_migration(
            app,
            core,
            &project_path,
            &project_name,
            &source_label,
            &items,
            reason.as_deref(),
        ),

        IpcRequest::ResolveRun {
            project_path,
            manifest_toml,
        } => handle_resolve_run(core, &project_path, &manifest_toml),

        IpcRequest::ReportRun {
            project_name,
            project_path,
            profile_slugs,
            command_preview,
            redaction_count,
            mounted_files,
        } => {
            let Ok(store) = core.store.lock() else {
                return err_resp("lock", "store mutex poisoned");
            };
            let now = now_iso();
            if let Ok(Some(mut proj)) = store.find_project_by_path(&project_path) {
                proj.last_used_at = now.clone();
                let _ = store.upsert_project(&proj);
            }
            let kind = if redaction_count > 0 {
                ActivityType::Redaction
            } else {
                ActivityType::SilentRun
            };
            let summary = if redaction_count > 0 {
                format!("{command_preview} · 拦截 {redaction_count} 处明文")
            } else if mounted_files > 0 {
                format!("{command_preview} · 挂载 {mounted_files} 个临时文件")
            } else {
                command_preview
            };
            let _ = store.append_activity(&ActivityEntry {
                id: new_id("act"),
                timestamp: now,
                kind,
                project_name: Some(project_name),
                profile_slugs,
                summary,
                redaction_count: (redaction_count > 0).then_some(redaction_count),
            });
            drop(store);
            emit_state_changed(app);
            IpcResponse::Ok
        }

        IpcRequest::ExportEnv { project_path } => {
            let Some(vmk) = core.current_vmk() else {
                return err_resp("vault_locked", "金库已锁定，请先解锁");
            };
            let Ok(store) = core.store.lock() else {
                return err_resp("lock", "store mutex poisoned");
            };
            let Ok(Some(proj)) = store.find_project_by_path(&project_path) else {
                return err_resp("not_found", "项目尚未绑定");
            };
            match store.export_project_env(&vmk, &proj.id) {
                Ok(_) => {
                    drop(store);
                    emit_state_changed(app);
                    IpcResponse::Ok
                }
                Err(e) => err_resp("export_error", e.to_string()),
            }
        }

        IpcRequest::CleanEnv { project_path } => {
            let Ok(store) = core.store.lock() else {
                return err_resp("lock", "store mutex poisoned");
            };
            let Ok(Some(proj)) = store.find_project_by_path(&project_path) else {
                return err_resp("not_found", "项目尚未绑定");
            };
            match store.clean_project_env(&proj.id) {
                Ok(_) => {
                    drop(store);
                    emit_state_changed(app);
                    IpcResponse::Ok
                }
                Err(e) => err_resp("clean_error", e.to_string()),
            }
        }
    }
}

fn handle_match_fingerprints(core: &Arc<DaemonCore>, value_hashes: &[String]) -> IpcResponse {
    if value_hashes.is_empty() {
        return IpcResponse::FingerprintMatches {
            matches: Vec::new(),
        };
    }
    let Some(vmk) = core.current_vmk() else {
        return IpcResponse::FingerprintMatches {
            matches: Vec::new(),
        };
    };
    let Ok(store) = core.store.lock() else {
        return err_resp("lock", "store mutex poisoned");
    };
    let profiles = match store.list_profiles(&vmk) {
        Ok(p) => p,
        Err(e) => return err_resp("decrypt_error", e.to_string()),
    };
    let wanted: BTreeSet<&str> = value_hashes.iter().map(String::as_str).collect();
    let mut matches = Vec::new();
    for p in &profiles {
        for f in &p.fields {
            if !matches!(f.kind, SecretFieldKind::Secret | SecretFieldKind::File) {
                continue;
            }
            if f.value.trim().is_empty() {
                continue;
            }
            let h = migrate::value_fingerprint(&f.value);
            if wanted.contains(h.as_str()) {
                matches.push(FingerprintMatch {
                    hash: h,
                    profile_id: p.id.clone(),
                    profile_slug: p.slug.clone(),
                    profile_name: p.name.clone(),
                    field_key: f.key.clone(),
                });
            }
        }
    }
    IpcResponse::FingerprintMatches { matches }
}

fn await_approval_response(
    app: &AppHandle,
    core: &Arc<DaemonCore>,
    request: ApprovalRequest,
    staged_import_fields: HashMap<(String, String), SecretField>,
) -> IpcResponse {
    let (tx, rx) = mpsc::channel();
    if let Err(e) = open_approval_window(app, core, request, Some(tx), staged_import_fields) {
        return err_resp("popup_error", e);
    }

    match rx.recv_timeout(Duration::from_secs(300)) {
        Ok(res) => match res.decision {
            ApprovalDecision::Reject => IpcResponse::Rejected {
                reason: "用户已拒绝授权".into(),
            },
            ApprovalDecision::ApproveBind | ApprovalDecision::AllowOnce => {
                build_approved_response(core, &res)
            }
        },
        Err(_) => IpcResponse::Rejected {
            reason: "审批弹窗已超时或关闭".into(),
        },
    }
}

fn build_approved_response(core: &Arc<DaemonCore>, res: &ApprovalResolution) -> IpcResponse {
    let catalog = core
        .store
        .lock()
        .ok()
        .and_then(|s| s.list_catalog().ok())
        .unwrap_or_default();

    let mut profile_slugs = Vec::new();
    let mut created_slugs = Vec::new();
    let mut slot_slugs = BTreeMap::new();

    for sel in &res.selected {
        let slug = catalog
            .iter()
            .find(|c| c.id == sel.profile_id)
            .map(|c| c.slug.clone())
            .or_else(|| sel.created_profile.as_ref().map(|c| c.slug.clone()))
            .unwrap_or_else(|| sel.slot.clone());
        profile_slugs.push(slug.clone());
        slot_slugs.insert(sel.slot.clone(), slug.clone());
        if sel.created_profile.is_some() {
            created_slugs.push(slug);
        }
    }

    IpcResponse::Approved {
        already_bound: false,
        profile_slugs,
        created_slugs,
        slot_slugs,
    }
}

fn handle_request_approval(
    app: &AppHandle,
    core: &Arc<DaemonCore>,
    project_path: &str,
    manifest_toml: &str,
    source_label: &str,
    reason: Option<&str>,
) -> IpcResponse {
    let manifest = match ForkManifest::parse(manifest_toml) {
        Ok(m) => m,
        Err(e) => return err_resp("manifest_error", e.to_string()),
    };
    let requested_slots = match manifest.resolve_slots() {
        Ok(s) => s,
        Err(e) => return err_resp("manifest_error", e.to_string()),
    };

    let (catalog, existing_proj, biometric_enrolled) = {
        let Ok(store) = core.store.lock() else {
            return err_resp("lock", "store mutex poisoned");
        };
        let initialized = store.is_initialized().unwrap_or(false);
        if !initialized {
            return err_resp("not_initialized", "请先打开 Fork 初始化本地金库");
        }
        let cat = match store.list_catalog() {
            Ok(c) => c,
            Err(e) => return err_resp("db_error", e.to_string()),
        };
        let existing = store.find_project_by_path(project_path).ok().flatten();
        let enrolled = store.has_os_wrapped_vmk().unwrap_or(false);
        (cat, existing, enrolled)
    };

    let mut missing_items: Vec<ApprovalProfileRequest> = Vec::new();
    let mut covered_slugs: Vec<String> = Vec::new();
    let mut covered_slot_slugs: BTreeMap<String, String> = BTreeMap::new();

    for rs in &requested_slots {
        let cat_prof = catalog
            .iter()
            .find(|c| c.slug == rs.profile_slug)
            .or_else(|| catalog.iter().find(|c| c.id == rs.profile_slug));

        let Some(cat_prof) = cat_prof else {
            let draft = migrate::infer_draft_from_slot(&rs.slot, &rs.profile_slug, &rs.mappings);
            missing_items.push(ApprovalProfileRequest {
                slot: rs.slot.clone(),
                requested_profile_id: format!("__create__:{}", rs.slot),
                category: draft.category,
                reason: Some("金库中尚未找到该凭证，可直接在此创建".into()),
                mappings: rs.mappings.clone(),
                mode: ApprovalItemMode::CreateNew,
                draft: Some(draft),
            });
            continue;
        };

        let already_bound = existing_proj
            .as_ref()
            .filter(|p| p.status == ProjectStatus::Active)
            .and_then(|p| p.bindings.iter().find(|b| b.slot == rs.slot))
            .is_some_and(|b| {
                rs.mappings.iter().all(|req_m| {
                    b.mappings.iter().any(|em| {
                        em.env_var == req_m.env_var
                            && em.field_key == req_m.field_key
                            && em.is_file == req_m.is_file
                    })
                })
            });

        if already_bound {
            covered_slugs.push(cat_prof.slug.clone());
            covered_slot_slugs.insert(rs.slot.clone(), cat_prof.slug.clone());
        } else {
            missing_items.push(ApprovalProfileRequest {
                slot: rs.slot.clone(),
                requested_profile_id: cat_prof.id.clone(),
                category: cat_prof.category,
                reason: None,
                mappings: rs.mappings.clone(),
                mode: ApprovalItemMode::BindExisting,
                draft: None,
            });
        }
    }

    if missing_items.is_empty() {
        return IpcResponse::Approved {
            already_bound: true,
            profile_slugs: covered_slugs,
            created_slugs: Vec::new(),
            slot_slugs: covered_slot_slugs,
        };
    }

    let has_create = missing_items
        .iter()
        .any(|i| i.mode == ApprovalItemMode::CreateNew);
    let request_reason = sanitize_reason(reason, MAX_REQUEST_REASON_CHARS).unwrap_or_else(|| {
        if has_create {
            "请求新建缺失凭证并授权当前项目使用".to_string()
        } else if existing_proj.is_some() {
            format!("项目新增了 {} 项凭证请求，需增量授权", missing_items.len())
        } else {
            format!("请求授权当前项目使用以下 {} 组凭证", missing_items.len())
        }
    });

    let request = ApprovalRequest {
        id: new_id("req"),
        scenario_key: "cli".into(),
        project_name: manifest.project.name.clone(),
        project_path: project_path.to_string(),
        source_label: if source_label.trim().is_empty() {
            "fork CLI".to_string()
        } else {
            source_label.to_string()
        },
        is_incremental: existing_proj.is_some(),
        items: missing_items,
        requested_at: now_iso(),
        available_profiles: catalog,
        biometric_enrolled,
        source_files: Vec::new(),
        bind_project: true,
        request_reason: Some(request_reason),
    };

    await_approval_response(app, core, request, HashMap::new())
}

fn handle_request_create(
    app: &AppHandle,
    core: &Arc<DaemonCore>,
    project_path: Option<&str>,
    project_name: Option<&str>,
    source_label: &str,
    specs: &[CreateProfileSpec],
    reason: Option<&str>,
) -> IpcResponse {
    if specs.is_empty() {
        return err_resp("invalid_request", "至少需要 1 个待创建的凭证定义");
    }
    let (catalog, existing_proj, biometric_enrolled) = {
        let Ok(store) = core.store.lock() else {
            return err_resp("lock", "store mutex poisoned");
        };
        if !store.is_initialized().unwrap_or(false) {
            return err_resp("not_initialized", "请先打开 Fork 初始化本地金库");
        }
        let cat = match store.list_catalog() {
            Ok(c) => c,
            Err(e) => return err_resp("db_error", e.to_string()),
        };
        let existing = project_path
            .and_then(|p| store.find_project_by_path(p).ok().flatten());
        let enrolled = store.has_os_wrapped_vmk().unwrap_or(false);
        (cat, existing, enrolled)
    };

    let mut items = Vec::new();
    for spec in specs {
        let slot = if spec.slot.trim().is_empty() {
            spec.slug.replace('-', "_")
        } else {
            spec.slot.trim().to_string()
        };
        let mut draft = if let Some(ref tpl) = spec.template {
            migrate::template_draft(tpl, &spec.slug, spec.name.as_deref())
        } else {
            DraftProfileSpec {
                suggested_slug: spec.slug.trim().to_string(),
                suggested_name: spec
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| migrate::humanize_key(&spec.slug)),
                category: spec.category.unwrap_or(ProfileCategory::Custom),
                high_sensitivity: spec.high_sensitivity,
                fields: Vec::new(),
                matched_existing_profile_id: None,
            }
        };

        if let Some(cat) = spec.category {
            draft.category = cat;
        }
        if spec.high_sensitivity {
            draft.high_sensitivity = true;
        }

        if !spec.fields.is_empty() {
            draft.fields = spec
                .fields
                .iter()
                .map(|f| {
                    let kind = f
                        .kind
                        .unwrap_or_else(|| migrate::infer_field_kind(&f.key, f.is_file));
                    DraftFieldSpec {
                        key: f.key.clone(),
                        label: f
                            .label
                            .clone()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| migrate::humanize_key(&f.key)),
                        kind,
                        default_value: f.default_value.clone(),
                        masked_preview: None,
                        source_file: None,
                        source_var: None,
                    }
                })
                .collect();
        } else if draft.fields.is_empty() {
            draft.fields.push(DraftFieldSpec {
                key: "api_key".into(),
                label: "API Key".into(),
                kind: SecretFieldKind::Secret,
                default_value: None,
                masked_preview: None,
                source_file: None,
                source_var: None,
            });
        }

        let mappings: Vec<ProfileEnvMapping> = if !spec.fields.is_empty() {
            spec.fields
                .iter()
                .map(|f| {
                    let is_file = f.is_file || f.kind == Some(SecretFieldKind::File);
                    ProfileEnvMapping {
                        env_var: f
                            .env_var
                            .clone()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| format!("{}_{}", slot, f.key).to_uppercase()),
                        field_key: f.key.clone(),
                        is_file,
                    }
                })
                .collect()
        } else {
            draft
                .fields
                .iter()
                .map(|f| ProfileEnvMapping {
                    env_var: format!("{}_{}", slot, f.key).to_uppercase(),
                    field_key: f.key.clone(),
                    is_file: f.kind == SecretFieldKind::File,
                })
                .collect()
        };

        if let Some(existing_prof) = catalog.iter().find(|c| c.slug == spec.slug) {
            items.push(ApprovalProfileRequest {
                slot,
                requested_profile_id: existing_prof.id.clone(),
                category: existing_prof.category,
                reason: sanitize_reason(spec.reason.as_deref(), MAX_ITEM_REASON_CHARS)
                    .or_else(|| Some("金库中已存在同名凭证，可直接复用".into())),
                mappings,
                mode: ApprovalItemMode::BindExisting,
                draft: None,
            });
        } else {
            items.push(ApprovalProfileRequest {
                slot: slot.clone(),
                requested_profile_id: format!("__create__:{slot}"),
                category: draft.category,
                reason: sanitize_reason(spec.reason.as_deref(), MAX_ITEM_REASON_CHARS),
                mappings,
                mode: ApprovalItemMode::CreateNew,
                draft: Some(draft),
            });
        }
    }

    let resolved_name = project_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            project_path.and_then(|p| {
                Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })
        })
        .unwrap_or_else(|| "Fork 凭证库".to_string());

    let request_reason = sanitize_reason(reason, MAX_REQUEST_REASON_CHARS).unwrap_or_else(|| {
        if project_path.is_some() {
            format!("请求新建 {} 组凭证并绑定到当前项目", items.len())
        } else {
            format!("请求新建 {} 组凭证并保存到金库", items.len())
        }
    });

    let request = ApprovalRequest {
        id: new_id("req"),
        scenario_key: "create".into(),
        project_name: resolved_name,
        project_path: project_path.unwrap_or("").to_string(),
        source_label: if source_label.trim().is_empty() {
            "fork create".to_string()
        } else {
            source_label.to_string()
        },
        is_incremental: existing_proj.is_some(),
        items,
        requested_at: now_iso(),
        available_profiles: catalog,
        biometric_enrolled,
        source_files: Vec::new(),
        bind_project: project_path.is_some(),
        request_reason: Some(request_reason),
    };

    await_approval_response(app, core, request, HashMap::new())
}

fn handle_request_migration(
    app: &AppHandle,
    core: &Arc<DaemonCore>,
    project_path: &str,
    project_name: &str,
    source_label: &str,
    items_spec: &[MigrationItemSpec],
    reason: Option<&str>,
) -> IpcResponse {
    if items_spec.is_empty() {
        return err_resp("invalid_request", "没有可迁移的凭证项");
    }
    let project_root = Path::new(project_path);
    if !project_root.is_dir() {
        return err_resp("not_found", format!("项目目录不存在: {project_path}"));
    }

    let (catalog, existing_proj, biometric_enrolled) = {
        let Ok(store) = core.store.lock() else {
            return err_resp("lock", "store mutex poisoned");
        };
        if !store.is_initialized().unwrap_or(false) {
            return err_resp("not_initialized", "请先打开 Fork 初始化本地金库");
        }
        let cat = match store.list_catalog() {
            Ok(c) => c,
            Err(e) => return err_resp("db_error", e.to_string()),
        };
        let existing = store.find_project_by_path(project_path).ok().flatten();
        let enrolled = store.has_os_wrapped_vmk().unwrap_or(false);
        (cat, existing, enrolled)
    };

    let mut approval_items = Vec::new();
    let mut staged_import_fields: HashMap<(String, String), SecretField> = HashMap::new();
    let mut source_files_set = BTreeSet::new();

    for item in items_spec {
        let mappings: Vec<ProfileEnvMapping> = item
            .fields
            .iter()
            .map(|f| ProfileEnvMapping {
                env_var: f.env_var.clone(),
                field_key: f.field_key.clone(),
                is_file: f.is_file || f.kind == SecretFieldKind::File,
            })
            .collect();

        if let Some(ref reuse_slug) = item.reuse_profile_slug {
            if let Some(existing_prof) = catalog.iter().find(|c| c.slug == *reuse_slug) {
                approval_items.push(ApprovalProfileRequest {
                    slot: item.slot.clone(),
                    requested_profile_id: existing_prof.id.clone(),
                    category: existing_prof.category,
                    reason: Some("与现有凭证值相同，建议直接复用".into()),
                    mappings,
                    mode: ApprovalItemMode::BindExisting,
                    draft: None,
                });
                continue;
            }
        }

        let mut draft_fields = Vec::new();
        for f in &item.fields {
            let secret_field = match migrate::load_migration_field_value(project_root, f) {
                Ok(sf) => sf,
                Err(e) => return err_resp("migration_read_error", e.to_string()),
            };
            source_files_set.insert(f.source_file.clone());
            let masked_preview = if f.is_file || f.kind == SecretFieldKind::File {
                format!("Service Account JSON ({} bytes)", secret_field.value.len())
            } else {
                migrate::mask_secret_value(&secret_field.value)
            };
            staged_import_fields.insert((item.slot.clone(), f.field_key.clone()), secret_field);
            draft_fields.push(DraftFieldSpec {
                key: f.field_key.clone(),
                label: f.label.clone(),
                kind: f.kind,
                default_value: None,
                masked_preview: Some(masked_preview),
                source_file: Some(f.source_file.clone()),
                source_var: f.source_var.clone(),
            });
        }

        let matched_id = item
            .reuse_profile_slug
            .as_deref()
            .and_then(|s| catalog.iter().find(|c| c.slug == s))
            .map(|c| c.id.clone());

        approval_items.push(ApprovalProfileRequest {
            slot: item.slot.clone(),
            requested_profile_id: format!("__import__:{}", item.slot),
            category: item.category,
            reason: None,
            mappings,
            mode: ApprovalItemMode::ImportFromSource,
            draft: Some(DraftProfileSpec {
                suggested_slug: item.slug.clone(),
                suggested_name: item.name.clone(),
                category: item.category,
                high_sensitivity: item.high_sensitivity,
                fields: draft_fields,
                matched_existing_profile_id: matched_id,
            }),
        });
    }

    let source_files: Vec<String> = source_files_set.into_iter().collect();
    let request_reason = sanitize_reason(reason, MAX_REQUEST_REASON_CHARS).unwrap_or_else(|| {
        if source_files.is_empty() {
            format!("从项目本地文件导入并托管 {} 组凭证", approval_items.len())
        } else {
            sanitize_reason(
                Some(&format!(
                    "从本地文件（{}）导入 {} 组凭证",
                    source_files.join(", "),
                    approval_items.len()
                )),
                MAX_REQUEST_REASON_CHARS,
            )
            .unwrap_or_else(|| format!("从本地文件导入 {} 组凭证", approval_items.len()))
        }
    });

    let request = ApprovalRequest {
        id: new_id("req"),
        scenario_key: "migrate".into(),
        project_name: project_name.to_string(),
        project_path: project_path.to_string(),
        source_label: if source_label.trim().is_empty() {
            "fork migrate".to_string()
        } else {
            source_label.to_string()
        },
        is_incremental: existing_proj.is_some(),
        items: approval_items,
        requested_at: now_iso(),
        available_profiles: catalog,
        biometric_enrolled,
        source_files,
        bind_project: true,
        request_reason: Some(request_reason),
    };

    await_approval_response(app, core, request, staged_import_fields)
}

fn handle_resolve_run(
    core: &Arc<DaemonCore>,
    project_path: &str,
    manifest_toml: &str,
) -> IpcResponse {
    let manifest = match ForkManifest::parse(manifest_toml) {
        Ok(m) => m,
        Err(e) => return err_resp("manifest_error", e.to_string()),
    };
    let requested_slots = match manifest.resolve_slots() {
        Ok(s) => s,
        Err(e) => return err_resp("manifest_error", e.to_string()),
    };

    let Some(vmk) = core.current_vmk() else {
        return err_resp("vault_locked", "金库已锁定，请先运行 fork request 或解锁 Fork");
    };

    let Ok(store) = core.store.lock() else {
        return err_resp("lock", "store mutex poisoned");
    };

    let proj_opt = store.find_project_by_path(project_path).ok().flatten();
    let Some(proj) = proj_opt else {
        return err_resp("approval_required", "项目尚未授权，需要弹窗审批");
    };

    if proj.status == ProjectStatus::Paused {
        return err_resp("project_paused", "项目授权已暂停");
    }

    let mut env_vars = BTreeMap::new();
    let mut files = Vec::new();
    let mut redaction_values = Vec::new();
    let mut profile_slugs = Vec::new();

    for rs in &requested_slots {
        let binding: Option<&ProjectProfileBinding> =
            proj.bindings.iter().find(|b| b.slot == rs.slot);
        let Some(binding) = binding else {
            return err_resp(
                "approval_required",
                format!("新增凭证槽 '{}' 尚未授权", rs.slot),
            );
        };

        let profile = match store.get_profile_by_id(&vmk, &binding.profile_id) {
            Ok(Some(p)) => p,
            Ok(None) => return err_resp("not_found", format!("绑定的凭证包 {} 已不存在", binding.profile_id)),
            Err(e) => return err_resp("decrypt_error", e.to_string()),
        };

        profile_slugs.push(profile.slug.clone());

        for req_m in &rs.mappings {
            let mapped = binding.mappings.iter().any(|em| {
                em.env_var == req_m.env_var
                    && em.field_key == req_m.field_key
                    && em.is_file == req_m.is_file
            });
            if !mapped {
                return err_resp(
                    "approval_required",
                    format!("新增映射 '{}' 尚未授权", req_m.env_var),
                );
            }

            let Some(field) = profile.fields.iter().find(|f| f.key == req_m.field_key) else {
                return err_resp(
                    "field_not_found",
                    format!("凭证包 '{}' 缺少字段 '{}'", profile.slug, req_m.field_key),
                );
            };

            if req_m.is_file || field.kind == SecretFieldKind::File {
                files.push(EphemeralFilePayload {
                    env_var: req_m.env_var.clone(),
                    file_name: field
                        .file_name
                        .clone()
                        .unwrap_or_else(|| format!("{}.json", field.key)),
                    content: field.value.clone(),
                });
            } else {
                if field.kind == SecretFieldKind::Secret {
                    redaction_values.push(field.value.clone());
                }
                env_vars.insert(req_m.env_var.clone(), field.value.clone());
            }
        }
    }

    // Touch last_active timestamp.
    core.touch();

    IpcResponse::RunReady {
        payload: ResolvedRunPayload {
            project_name: proj.name,
            project_path: proj.path,
            profile_slugs,
            env_vars,
            files,
            redaction_values,
        },
    }
}

fn err_resp(code: &str, message: impl Into<String>) -> IpcResponse {
    IpcResponse::Error {
        code: code.to_string(),
        message: message.into(),
    }
}
