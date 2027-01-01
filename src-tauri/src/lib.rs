mod ipc_server;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use fork_core::ipc::ipc_endpoint;
use fork_core::models::{
    new_id, now_iso, ActivityEntry, ActivityType, ApprovalDecision, ApprovalItemMode,
    ApprovalProfileRequest, ApprovalRequest, ApprovalResolution, AutoLockPolicy, DesktopSnapshot,
    ProjectBinding, ProjectProfileBinding, ProjectStatus, SecretField, SecretProfile, SkillClient,
    VaultSettings, VaultStatus,
};
use fork_core::{default_data_dir, os_auth, skills, sync, updater, VaultKey, VaultStore};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};
#[cfg(not(target_os = "macos"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};

pub struct PendingApprovalSlot {
    pub request: ApprovalRequest,
    pub responder: Option<mpsc::Sender<ApprovalResolution>>,
    /// Plaintext fields read locally during `fork migrate apply`; kept strictly in Rust memory.
    pub staged_import_fields: HashMap<(String, String), SecretField>,
}

pub struct DaemonCore {
    pub store: Mutex<VaultStore>,
    pub vmk: Mutex<Option<VaultKey>>,
    pub last_active: Mutex<Instant>,
    pub pending_approval: Mutex<Option<PendingApprovalSlot>>,
    pub last_window_close_to_tray: Mutex<Option<Instant>>,
    pub quitting: AtomicBool,
    pub syncing: AtomicBool,
    pub toggle_lock_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub tray_icon_style: Mutex<String>,
    pub ipc_endpoint: String,
    pub data_dir: String,
}

impl DaemonCore {
    pub fn touch(&self) {
        if let Ok(mut guard) = self.last_active.lock() {
            *guard = Instant::now();
        }
    }

    pub fn current_vmk(&self) -> Option<VaultKey> {
        self.vmk.lock().ok().and_then(|g| g.clone())
    }

    pub fn is_locked(&self) -> bool {
        self.vmk.lock().map(|g| g.is_none()).unwrap_or(true)
    }

    pub fn vault_status(&self) -> Result<VaultStatus, String> {
        let store = self
            .store
            .lock()
            .map_err(|e| format!("store lock error: {e}"))?;
        let initialized = store.is_initialized().map_err(|e| e.to_string())?;
        let biometric_enrolled = store.has_os_wrapped_vmk().map_err(|e| e.to_string())?;
        Ok(VaultStatus {
            initialized,
            locked: self.is_locked(),
            biometric_available: os_auth::biometric_available(),
            biometric_enrolled,
            data_dir: self.data_dir.clone(),
            ipc_endpoint: self.ipc_endpoint.clone(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        })
    }

    pub fn snapshot(&self) -> Result<DesktopSnapshot, String> {
        let status = self.vault_status()?;
        let vmk = self.current_vmk();
        let store = self
            .store
            .lock()
            .map_err(|e| format!("store lock error: {e}"))?;
        let profiles = match &vmk {
            Some(k) => store.list_profiles(k).map_err(|e| e.to_string())?,
            None => Vec::new(),
        };
        let projects = store.list_projects().map_err(|e| e.to_string())?;
        let activities = store.list_activities(200).map_err(|e| e.to_string())?;
        let settings = store.get_settings().map_err(|e| e.to_string())?;
        let skill_clients = skills::list_skill_clients();
        let default_vault_id = store.get_or_create_vault_id().unwrap_or_default();
        let sync_status = store
            .load_sync_runtime_state()
            .unwrap_or_default()
            .to_status_view(&default_vault_id);

        Ok(DesktopSnapshot {
            status,
            profiles,
            projects,
            activities,
            settings,
            skill_clients,
            sync_status,
        })
    }
}

fn spawn_auto_sync_if_enabled(app: AppHandle, core: Arc<DaemonCore>) {
    let Some(vmk) = core.current_vmk() else {
        return;
    };
    let config = {
        let Ok(store) = core.store.lock() else {
            return;
        };
        store.load_sync_config(&vmk).unwrap_or_default()
    };
    if config.provider == sync::SyncProviderKind::Disabled || !config.auto_sync {
        return;
    }
    if core
        .syncing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    std::thread::Builder::new()
        .name("fork-auto-sync".into())
        .spawn(move || {
            let result = {
                if let Ok(store) = core.store.lock() {
                    sync::sync_vault(&store, &vmk, &config)
                } else {
                    Err(fork_core::ForkError::Db("store mutex poisoned".into()))
                }
            };
            if let Ok(summary) = result {
                if summary.added > 0 || summary.updated > 0 || summary.deleted > 0 || summary.conflicts > 0 {
                    if let Ok(store) = core.store.lock() {
                        let _ = store.append_activity(&ActivityEntry {
                            id: new_id("act"),
                            timestamp: summary.synced_at.clone(),
                            kind: ActivityType::Vault,
                            project_name: None,
                            profile_slugs: Vec::new(),
                            summary: format!(
                                "自动同步 rev {}（+{} / ~{} / -{} / 冲突 {}）",
                                summary.revision,
                                summary.added,
                                summary.updated,
                                summary.deleted,
                                summary.conflicts
                            ),
                            redaction_count: None,
                        });
                    }
                }
            }
            core.syncing.store(false, Ordering::SeqCst);
            emit_state_changed(&app);
        })
        .ok();
}

fn lock_menu_label(locked: bool) -> &'static str {
    if locked {
        "解锁金库"
    } else {
        "锁定金库"
    }
}

fn update_tray_lock_label(core: &DaemonCore, locked: bool) {
    if let Ok(guard) = core.toggle_lock_item.lock() {
        if let Some(item) = guard.as_ref() {
            let _ = item.set_text(lock_menu_label(locked));
        }
    }
}

pub fn set_locked_internal(app: &AppHandle, core: &DaemonCore, locked: bool) {
    if locked {
        if let Ok(mut guard) = core.vmk.lock() {
            *guard = None;
        }
    }
    update_tray_lock_label(core, locked);
    let _ = app.emit("vault:lock-changed", locked);
}

pub fn check_auto_lock(app: &AppHandle, core: &DaemonCore) {
    if core.is_locked() {
        return;
    }
    let policy = core
        .store
        .lock()
        .ok()
        .and_then(|s| s.get_settings().ok())
        .map(|s| s.auto_lock_policy)
        .unwrap_or_default();

    let max_idle = match policy {
        AutoLockPolicy::FourHours => Some(Duration::from_secs(4 * 3600)),
        AutoLockPolicy::EightHours => Some(Duration::from_secs(8 * 3600)),
        AutoLockPolicy::TwentyFourHours => Some(Duration::from_secs(24 * 3600)),
        AutoLockPolicy::ScreenLock | AutoLockPolicy::Manual => None,
    };

    if let Some(limit) = max_idle {
        let elapsed = core
            .last_active
            .lock()
            .map(|t| t.elapsed())
            .unwrap_or(Duration::ZERO);
        if elapsed >= limit {
            set_locked_internal(app, core, true);
        }
    }
}

pub fn emit_state_changed(app: &AppHandle) {
    let _ = app.emit("fork:state-changed", ());
}

#[cfg(target_os = "macos")]
fn apply_macos_rounded_corners(ns_window_ptr: *mut std::ffi::c_void, radius: f64) {
    use objc2_app_kit::{NSColor, NSWindow};
    use objc2_quartz_core::kCACornerCurveContinuous;

    if ns_window_ptr.is_null() {
        return;
    }
    let ns_window = unsafe { &*(ns_window_ptr as *const NSWindow) };
    ns_window.setOpaque(false);
    ns_window.setBackgroundColor(Some(&NSColor::clearColor()));
    if let Some(content_view) = ns_window.contentView() {
        content_view.setWantsLayer(true);
        if let Some(layer) = content_view.layer() {
            layer.setCornerRadius(radius);
            layer.setMasksToBounds(true);
            unsafe {
                layer.setCornerCurve(kCACornerCurveContinuous);
            }
        }
    }
    ns_window.invalidateShadow();
}

#[cfg(target_os = "macos")]
fn register_macos_screen_lock_observer(app: AppHandle, core: Arc<DaemonCore>) {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};

    let center = NSDistributedNotificationCenter::defaultCenter();
    let name = NSString::from_str("com.apple.screenIsLocked");

    let block = RcBlock::new(move |_notif: NonNull<NSNotification>| {
        let should_lock = core
            .store
            .lock()
            .ok()
            .and_then(|s| s.get_settings().ok())
            .map(|s| s.auto_lock_policy == AutoLockPolicy::ScreenLock)
            .unwrap_or(false);
        if should_lock && !core.is_locked() {
            set_locked_internal(&app, &core, true);
        }
    });

    // Retain observer for daemon lifetime so zero-polling lock detection stays active.
    let observer = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block)
    };
    std::mem::forget(observer);
}

#[cfg(target_os = "macos")]
fn sync_launch_at_login(enabled: bool) -> Result<(), String> {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "HOME directory not found".to_string())?;
    let agents_dir = home.join("Library").join("LaunchAgents");
    let plist_path = agents_dir.join("dev.fork.desktop.plist");

    if !enabled {
        if plist_path.exists() {
            std::fs::remove_file(&plist_path)
                .map_err(|e| format!("failed to remove LaunchAgent plist: {e}"))?;
        }
        return Ok(());
    }

    let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
    let exe_str = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");

    std::fs::create_dir_all(&agents_dir)
        .map_err(|e| format!("failed to create LaunchAgents dir: {e}"))?;

    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>dev.fork.desktop</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe_str}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <false/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#
    );

    std::fs::write(&plist_path, plist)
        .map_err(|e| format!("failed to write LaunchAgent plist: {e}"))?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn sync_launch_at_login(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
fn apply_windows_rounded_corners(hwnd: *mut std::ffi::c_void, rounded: bool) {
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWCP_ROUND: u32 = 2;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
    // zinc-200 (#E4E4E7) in Win32 COLORREF (0x00BBGGRR)
    const LIGHT_BORDER_COLOR: u32 = 0x00E7_E4E4;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut std::ffi::c_void,
            dw_attribute: u32,
            pv_attribute: *const std::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    let pref = if rounded { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    let border = if rounded {
        LIGHT_BORDER_COLOR
    } else {
        DWMWA_COLOR_NONE
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&pref as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&border as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(target_os = "windows")]
fn windows_taskbar_is_light() -> bool {
    const HKEY_CURRENT_USER: isize = -2147483647i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut std::ffi::c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    let sub_key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "SystemUsesLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;

    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub_key.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    status == 0 && data == 1
}

fn load_tray_icon(style: &str) -> tauri::Result<tauri::image::Image<'static>> {
    let bytes: &[u8] = if style == "cutout" {
        include_bytes!("../icons/tray-template-cutout.png")
    } else {
        include_bytes!("../icons/tray-template.png")
    };

    let decoded = tauri::image::Image::from_bytes(bytes)?;

    #[cfg(target_os = "macos")]
    {
        Ok(decoded)
    }

    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(target_os = "windows")]
        let (r, g, b): (u8, u8, u8) = if windows_taskbar_is_light() {
            (24, 24, 27)
        } else {
            (255, 255, 255)
        };
        #[cfg(not(target_os = "windows"))]
        let (r, g, b): (u8, u8, u8) = (255, 255, 255);

        let width = decoded.width();
        let height = decoded.height();
        let mut rgba = decoded.rgba().to_vec();
        for px in rgba.chunks_exact_mut(4) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
        }
        Ok(tauri::image::Image::new_owned(rgba, width, height))
    }
}

fn apply_tray_icon_style(app: &AppHandle, style: &str) -> Result<(), String> {
    let tray = app
        .tray_by_id("fork-tray")
        .ok_or_else(|| "tray icon not found".to_string())?;
    let icon = load_tray_icon(style).map_err(|e| format!("failed to load tray icon: {e}"))?;

    #[cfg(target_os = "macos")]
    tray.set_icon_templated(Some(icon))
        .map_err(|e| format!("failed to set tray icon: {e}"))?;

    #[cfg(not(target_os = "macos"))]
    tray.set_icon(Some(icon))
        .map_err(|e| format!("failed to set tray icon: {e}"))?;

    Ok(())
}

#[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
fn decorate_main_window(window: &tauri::WebviewWindow) {
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        let rounded = !window.is_maximized().unwrap_or(false);
        apply_windows_rounded_corners(hwnd.0 as *mut std::ffi::c_void, rounded);
    }
}

/// On-demand window creation: zero WebViews remain in RAM when closed to tray.
fn ensure_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        decorate_main_window(&window);
        return;
    }

    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Fork")
        .inner_size(1080.0, 720.0)
        .min_inner_size(880.0, 600.0)
        .center()
        .resizable(true)
        .shadow(true)
        .background_color(tauri::window::Color(0xFA, 0xFA, 0xFA, 0xFF));

    #[cfg(target_os = "macos")]
    {
        builder = builder
            .decorations(true)
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(tauri::LogicalPosition::new(16.0, 22.0));
    }

    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.decorations(false);
    }

    if let Ok(window) = builder.build() {
        decorate_main_window(&window);
        let _ = window.set_focus();
    }
}

fn position_approval_bottom_right(window: &tauri::WebviewWindow) {
    if let Ok(Some(monitor)) = window.primary_monitor() {
        let work = monitor.work_area();
        let scale = monitor.scale_factor();

        let margin = (16.0 * scale) as i32;

        let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize {
            width: (440.0 * scale) as u32,
            height: (540.0 * scale) as u32,
        });

        let x = work.position.x + (work.size.width as i32) - (win_size.width as i32) - margin;
        let y = work.position.y + (work.size.height as i32) - (win_size.height as i32) - margin;

        let _ = window.set_position(PhysicalPosition::new(
            x.max(work.position.x),
            y.max(work.position.y),
        ));
    }
}

pub fn open_approval_window(
    app: &AppHandle,
    core: &Arc<DaemonCore>,
    request: ApprovalRequest,
    responder: Option<mpsc::Sender<ApprovalResolution>>,
    staged_import_fields: HashMap<(String, String), SecretField>,
) -> Result<(), String> {
    let has_form_items = request.items.iter().any(|i| {
        matches!(
            i.mode,
            ApprovalItemMode::CreateNew | ApprovalItemMode::ImportFromSource
        )
    });
    let (win_w, win_h) = if has_form_items {
        (480.0, 600.0)
    } else {
        (440.0, 540.0)
    };

    {
        let mut pending = core
            .pending_approval
            .lock()
            .map_err(|e| format!("state lock error: {e}"))?;
        if let Some(prev) = pending.take() {
            if let Some(tx) = prev.responder {
                let _ = tx.send(ApprovalResolution {
                    request_id: prev.request.id,
                    decision: ApprovalDecision::Reject,
                    project_name: prev.request.project_name,
                    project_path: prev.request.project_path,
                    source_label: prev.request.source_label,
                    is_incremental: prev.request.is_incremental,
                    selected: Vec::new(),
                    unlocked_during_approval: false,
                    resolved_at: now_iso(),
                });
            }
        }
        *pending = Some(PendingApprovalSlot {
            request: request.clone(),
            responder,
            staged_import_fields,
        });
    }

    if let Some(window) = app.get_webview_window("approval") {
        let _ = window.set_size(tauri::LogicalSize::new(win_w, win_h));
        position_approval_bottom_right(&window);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        #[cfg(target_os = "macos")]
        if let Ok(ptr) = window.ns_window() {
            apply_macos_rounded_corners(ptr, 16.0);
        }
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = window.hwnd() {
            apply_windows_rounded_corners(hwnd.0 as *mut std::ffi::c_void, true);
        }
        let _ = app.emit("approval:updated", request);
        return Ok(());
    }

    let window = WebviewWindowBuilder::new(
        app,
        "approval",
        WebviewUrl::App("index.html?window=approval".into()),
    )
    .title("Fork 授权请求")
    .inner_size(win_w, win_h)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .shadow(true)
    .visible(false)
    .background_color(tauri::window::Color(0xFF, 0xFF, 0xFF, 0xFF))
    .build()
    .map_err(|e| format!("failed to create approval window: {e}"))?;

    position_approval_bottom_right(&window);
    #[cfg(target_os = "macos")]
    if let Ok(ptr) = window.ns_window() {
        apply_macos_rounded_corners(ptr, 16.0);
    }
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        apply_windows_rounded_corners(hwnd.0 as *mut std::ffi::c_void, true);
    }
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

fn persist_approval_resolution(
    core: &Arc<DaemonCore>,
    res: &mut ApprovalResolution,
    staged_import_fields: &HashMap<(String, String), SecretField>,
    bind_project: bool,
) -> (Vec<String>, bool) {
    let mut created_slugs = Vec::new();
    let mut imported_any = false;

    let vmk = core.current_vmk();
    let Ok(store) = core.store.lock() else {
        return (created_slugs, imported_any);
    };

    if matches!(
        res.decision,
        ApprovalDecision::ApproveBind | ApprovalDecision::AllowOnce
    ) {
        for sel in &mut res.selected {
            let Some(sub) = sel.created_profile.clone() else {
                continue;
            };
            let Some(ref key) = vmk else {
                continue;
            };
            let mut fields = sub.fields;
            for f in &mut fields {
                if f.value.is_empty() {
                    if let Some(staged) = staged_import_fields.get(&(sel.slot.clone(), f.key.clone()))
                    {
                        f.value = staged.value.clone();
                        if f.file_name.is_none() {
                            f.file_name = staged.file_name.clone();
                        }
                        imported_any = true;
                    }
                }
            }
            let slug = sub.slug.trim().to_string();
            let name = if sub.name.trim().is_empty() {
                slug.clone()
            } else {
                sub.name.trim().to_string()
            };
            let profile = SecretProfile {
                id: new_id("prof"),
                slug: slug.clone(),
                name,
                category: sub.category,
                description: None,
                fields,
                high_sensitivity: sub.high_sensitivity,
                updated_at: res.resolved_at.clone(),
                version: 1,
            };
            if store.upsert_profile(key, &profile).is_ok() {
                sel.profile_id = profile.id;
                created_slugs.push(slug);
            }
        }
    }

    let catalog = store.list_catalog().unwrap_or_default();
    let slugs: Vec<String> = res
        .selected
        .iter()
        .map(|s| {
            catalog
                .iter()
                .find(|c| c.id == s.profile_id)
                .map(|c| c.slug.clone())
                .unwrap_or_else(|| s.slot.clone())
        })
        .collect();

    match res.decision {
        ApprovalDecision::Reject => {
            let _ = store.append_activity(&ActivityEntry {
                id: new_id("act"),
                timestamp: res.resolved_at.clone(),
                kind: ActivityType::Rejected,
                project_name: Some(res.project_name.clone()),
                profile_slugs: slugs,
                summary: format!("已拒绝 · {}", res.source_label),
                redaction_count: None,
            });
        }
        ApprovalDecision::AllowOnce => {
            let _ = store.append_activity(&ActivityEntry {
                id: new_id("act"),
                timestamp: res.resolved_at.clone(),
                kind: ActivityType::Once,
                project_name: Some(res.project_name.clone()),
                profile_slugs: slugs.clone(),
                summary: format!("仅本次允许 {} 项", slugs.len()),
                redaction_count: None,
            });
        }
        ApprovalDecision::ApproveBind => {
            if bind_project && !res.project_path.is_empty() {
                let existing = store.find_project_by_path(&res.project_path).ok().flatten();
                let proj = match existing {
                    None => ProjectBinding {
                        id: new_id("proj"),
                        name: res.project_name.clone(),
                        path: res.project_path.clone(),
                        status: ProjectStatus::Active,
                        bindings: res
                            .selected
                            .iter()
                            .map(|s| ProjectProfileBinding {
                                slot: s.slot.clone(),
                                profile_id: s.profile_id.clone(),
                                mappings: s.mappings.clone(),
                            })
                            .collect(),
                        has_local_env_copy: false,
                        local_env_path: None,
                        last_used_at: res.resolved_at.clone(),
                        approved_at: res.resolved_at.clone(),
                    },
                    Some(mut p) => {
                        for s in &res.selected {
                            let item = ProjectProfileBinding {
                                slot: s.slot.clone(),
                                profile_id: s.profile_id.clone(),
                                mappings: s.mappings.clone(),
                            };
                            if let Some(idx) = p.bindings.iter().position(|b| b.slot == s.slot) {
                                p.bindings[idx] = item;
                            } else {
                                p.bindings.push(item);
                            }
                        }
                        p.status = ProjectStatus::Active;
                        p.last_used_at = res.resolved_at.clone();
                        p.approved_at = res.resolved_at.clone();
                        p
                    }
                };
                let _ = store.upsert_project(&proj);
            }
            let action_label = if imported_any {
                "导入并绑定"
            } else if !created_slugs.is_empty() && bind_project {
                "创建并绑定"
            } else if !created_slugs.is_empty() {
                "创建凭证"
            } else if res.is_incremental {
                "增量绑定"
            } else {
                "批量绑定"
            };
            let _ = store.append_activity(&ActivityEntry {
                id: new_id("act"),
                timestamp: res.resolved_at.clone(),
                kind: ActivityType::Approval,
                project_name: Some(res.project_name.clone()),
                profile_slugs: slugs.clone(),
                summary: format!("{action_label} {} 项 · {}", slugs.len(), res.source_label),
                redaction_count: None,
            });
        }
    }

    (created_slugs, imported_any)
}

fn finish_pending_approval(
    app: &AppHandle,
    core: &Arc<DaemonCore>,
    mut res: ApprovalResolution,
    close_window: bool,
) {
    let slot = core.pending_approval.lock().ok().and_then(|mut g| g.take());
    let (responder, staged_import_fields, bind_project) = match slot {
        Some(s) => (s.responder, s.staged_import_fields, s.request.bind_project),
        None => (None, HashMap::new(), true),
    };

    if res.unlocked_during_approval {
        core.touch();
        set_locked_internal(app, core, false);
    }

    // Do not persist demo-only approvals that reference fake profiles.
    let mut created_slugs = Vec::new();
    if res.project_path != "DEMO" {
        let (created, _) =
            persist_approval_resolution(core, &mut res, &staged_import_fields, bind_project);
        created_slugs = created;
    }
    drop(staged_import_fields);

    if let Some(tx) = responder {
        let _ = tx.send(res.clone());
    }

    if !created_slugs.is_empty() {
        spawn_auto_sync_if_enabled(app.clone(), core.clone());
    }

    if close_window {
        if let Ok(mut g) = core.last_window_close_to_tray.lock() {
            *g = Some(Instant::now());
        }
        if let Some(window) = app.get_webview_window("approval") {
            let _ = window.destroy();
        }
    }

    let _ = app.emit("approval:resolved", res);
    emit_state_changed(app);
}

// ---------------------------------------------------------------------------
// Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_vault_status(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
) -> Result<VaultStatus, String> {
    check_auto_lock(&app, core.inner());
    core.vault_status()
}

#[tauri::command]
fn get_snapshot(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
) -> Result<DesktopSnapshot, String> {
    check_auto_lock(&app, core.inner());
    core.snapshot()
}

#[tauri::command]
fn initialize_vault(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    passphrase: String,
    enable_biometric: bool,
) -> Result<DesktopSnapshot, String> {
    let vmk = {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        let key = store.initialize(&passphrase).map_err(|e| e.to_string())?;
        let mut effective_bio = enable_biometric && os_auth::biometric_available();
        if effective_bio {
            match os_auth::os_protect_bytes(key.as_bytes()) {
                Ok(sealed) => {
                    if store.save_os_wrapped_vmk(&sealed).is_err() {
                        effective_bio = false;
                    }
                }
                Err(_) => {
                    effective_bio = false;
                }
            }
        }
        let mut settings = store.get_settings().unwrap_or_default();
        settings.biometric_enabled = effective_bio;
        let _ = store.save_settings(&settings);
        let _ = store.append_activity(&ActivityEntry {
            id: new_id("act"),
            timestamp: now_iso(),
            kind: ActivityType::Vault,
            project_name: None,
            profile_slugs: Vec::new(),
            summary: "初始化本地加密金库".into(),
            redaction_count: None,
        });
        key
    };
    {
        let mut guard = core.vmk.lock().map_err(|e| e.to_string())?;
        *guard = Some(vmk);
    }
    core.touch();
    set_locked_internal(&app, core.inner(), false);
    core.snapshot()
}

#[tauri::command]
fn unlock_with_passphrase(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    passphrase: String,
) -> Result<DesktopSnapshot, String> {
    let vmk = {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        let key = store
            .unlock_with_passphrase(&passphrase)
            .map_err(|e| match e {
                fork_core::ForkError::InvalidPassphrase => "主密码不正确".to_string(),
                other => other.to_string(),
            })?;
        let settings = store.get_settings().unwrap_or_default();
        if settings.biometric_enabled
            && os_auth::biometric_available()
            && !store.has_os_wrapped_vmk().unwrap_or(false)
        {
            if let Ok(sealed) = os_auth::os_protect_bytes(key.as_bytes()) {
                let _ = store.save_os_wrapped_vmk(&sealed);
            }
        }
        key
    };
    {
        let mut guard = core.vmk.lock().map_err(|e| e.to_string())?;
        *guard = Some(vmk);
    }
    core.touch();
    set_locked_internal(&app, core.inner(), false);
    spawn_auto_sync_if_enabled(app.clone(), core.inner().clone());
    core.snapshot()
}

#[tauri::command]
async fn unlock_with_biometric(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
) -> Result<DesktopSnapshot, String> {
    let sealed = {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        store
            .load_os_wrapped_vmk()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "尚未启用生物识别解锁，请先用主密码解锁".to_string())?
    };

    let raw = tauri::async_runtime::spawn_blocking(move || {
        os_auth::verify_biometric("解锁 Fork 金库").map_err(|e| match e {
            fork_core::ForkError::BiometricCancelled => "已取消生物识别".to_string(),
            fork_core::ForkError::BiometricUnavailable => "当前设备不支持生物识别".to_string(),
            other => other.to_string(),
        })?;
        os_auth::os_unprotect_bytes(&sealed).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("biometric task join error: {e}"))??;

    let vmk = VaultKey::from_bytes(&raw).map_err(|e| e.to_string())?;
    {
        let mut guard = core.vmk.lock().map_err(|e| e.to_string())?;
        *guard = Some(vmk);
    }
    core.touch();
    set_locked_internal(&app, core.inner(), false);
    spawn_auto_sync_if_enabled(app.clone(), core.inner().clone());
    core.snapshot()
}

#[tauri::command]
fn lock_vault(app: AppHandle, core: State<'_, Arc<DaemonCore>>) -> Result<(), String> {
    set_locked_internal(&app, core.inner(), true);
    Ok(())
}

#[tauri::command]
fn change_passphrase(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    current_passphrase: String,
    new_passphrase: String,
) -> Result<DesktopSnapshot, String> {
    let vmk = {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        let key = store
            .change_passphrase(&current_passphrase, &new_passphrase)
            .map_err(|e| match e {
                fork_core::ForkError::InvalidPassphrase => "当前主密码不正确".to_string(),
                other => other.to_string(),
            })?;
        let _ = store.append_activity(&ActivityEntry {
            id: new_id("act"),
            timestamp: now_iso(),
            kind: ActivityType::Vault,
            project_name: None,
            profile_slugs: Vec::new(),
            summary: "已修改金库主密码".into(),
            redaction_count: None,
        });
        key
    };
    {
        let mut guard = core.vmk.lock().map_err(|e| e.to_string())?;
        *guard = Some(vmk);
    }
    core.touch();
    emit_state_changed(&app);
    core.snapshot()
}

#[tauri::command]
fn export_diagnostics_log(core: State<'_, Arc<DaemonCore>>) -> Result<String, String> {
    let status = core.vault_status()?;
    let store = core.store.lock().map_err(|e| e.to_string())?;
    let path = store
        .export_diagnostics_log(&status)
        .map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn upsert_profile(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    profile: SecretProfile,
    is_new: bool,
) -> Result<DesktopSnapshot, String> {
    let vmk = core
        .current_vmk()
        .ok_or_else(|| "金库已锁定，请先解锁".to_string())?;
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        store.upsert_profile(&vmk, &profile).map_err(|e| e.to_string())?;
        let _ = store.append_activity(&ActivityEntry {
            id: new_id("act"),
            timestamp: now_iso(),
            kind: ActivityType::Vault,
            project_name: None,
            profile_slugs: vec![profile.slug.clone()],
            summary: if is_new {
                format!("新增凭证包 · {}", profile.name)
            } else {
                format!("更新凭证包 · {}", profile.name)
            },
            redaction_count: None,
        });
    }
    core.touch();
    emit_state_changed(&app);
    spawn_auto_sync_if_enabled(app.clone(), core.inner().clone());
    core.snapshot()
}

#[tauri::command]
fn delete_profile(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    id: String,
) -> Result<DesktopSnapshot, String> {
    let _ = core
        .current_vmk()
        .ok_or_else(|| "金库已锁定，请先解锁".to_string())?;
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        if let Some(slug) = store.delete_profile(&id).map_err(|e| e.to_string())? {
            let _ = store.append_activity(&ActivityEntry {
                id: new_id("act"),
                timestamp: now_iso(),
                kind: ActivityType::Vault,
                project_name: None,
                profile_slugs: vec![slug],
                summary: "删除凭证包".into(),
                redaction_count: None,
            });
        }
    }
    emit_state_changed(&app);
    spawn_auto_sync_if_enabled(app.clone(), core.inner().clone());
    core.snapshot()
}

#[tauri::command]
fn import_sample_profiles(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
) -> Result<DesktopSnapshot, String> {
    let vmk = core
        .current_vmk()
        .ok_or_else(|| "金库已锁定，请先解锁".to_string())?;
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        let added = store.seed_sample_profiles(&vmk).map_err(|e| e.to_string())?;
        if added > 0 {
            let _ = store.append_activity(&ActivityEntry {
                id: new_id("act"),
                timestamp: now_iso(),
                kind: ActivityType::Vault,
                project_name: None,
                profile_slugs: Vec::new(),
                summary: format!("载入 {added} 个示例凭证包"),
                redaction_count: None,
            });
        }
    }
    emit_state_changed(&app);
    core.snapshot()
}

#[tauri::command]
fn toggle_project_status(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    project_id: String,
) -> Result<DesktopSnapshot, String> {
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        if let Some(mut proj) = store
            .list_projects()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|p| p.id == project_id)
        {
            proj.status = match proj.status {
                ProjectStatus::Active => ProjectStatus::Paused,
                ProjectStatus::Paused => ProjectStatus::Active,
            };
            store.upsert_project(&proj).map_err(|e| e.to_string())?;
        }
    }
    emit_state_changed(&app);
    core.snapshot()
}

#[tauri::command]
fn revoke_project(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    project_id: String,
) -> Result<DesktopSnapshot, String> {
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        if let Some(name) = store.delete_project(&project_id).map_err(|e| e.to_string())? {
            let _ = store.append_activity(&ActivityEntry {
                id: new_id("act"),
                timestamp: now_iso(),
                kind: ActivityType::Rejected,
                project_name: Some(name),
                profile_slugs: Vec::new(),
                summary: "已吊销项目授权".into(),
                redaction_count: None,
            });
        }
    }
    emit_state_changed(&app);
    core.snapshot()
}

#[tauri::command]
fn export_project_env(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    project_id: String,
) -> Result<DesktopSnapshot, String> {
    let vmk = core
        .current_vmk()
        .ok_or_else(|| "金库已锁定，请先解锁".to_string())?;
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        store
            .export_project_env(&vmk, &project_id)
            .map_err(|e| e.to_string())?;
    }
    emit_state_changed(&app);
    core.snapshot()
}

#[tauri::command]
fn clean_project_env(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    project_id: String,
) -> Result<DesktopSnapshot, String> {
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        store
            .clean_project_env(&project_id)
            .map_err(|e| e.to_string())?;
    }
    emit_state_changed(&app);
    core.snapshot()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    settings: VaultSettings,
) -> Result<DesktopSnapshot, String> {
    let vmk_opt = core.current_vmk();
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        if settings.biometric_enabled {
            if let Some(vmk) = &vmk_opt {
                if !store.has_os_wrapped_vmk().unwrap_or(false) && os_auth::biometric_available() {
                    let sealed = os_auth::os_protect_bytes(vmk.as_bytes())
                        .map_err(|e| format!("无法启用生物识别解锁：{e}"))?;
                    store
                        .save_os_wrapped_vmk(&sealed)
                        .map_err(|e| e.to_string())?;
                }
            }
        } else {
            let _ = store.clear_os_wrapped_vmk();
            let _ = os_auth::os_delete_protected_bytes();
        }
        store.save_settings(&settings).map_err(|e| e.to_string())?;
    }
    let _ = sync_launch_at_login(settings.launch_at_login);
    let style_str = match settings.tray_icon_style {
        fork_core::models::TrayIconStyle::Glyph => "glyph",
        fork_core::models::TrayIconStyle::Cutout => "cutout",
    };
    if let Ok(mut guard) = core.tray_icon_style.lock() {
        *guard = style_str.to_string();
    }
    let _ = apply_tray_icon_style(&app, style_str);
    core.snapshot()
}

#[tauri::command]
fn toggle_skill_install(client_id: String, install: bool) -> Result<Vec<SkillClient>, String> {
    if install {
        skills::install_skill(&client_id).map_err(|e| e.to_string())?;
    } else {
        skills::uninstall_skill(&client_id).map_err(|e| e.to_string())?;
    }
    Ok(skills::list_skill_clients())
}

#[tauri::command]
fn get_pending_approval(
    core: State<'_, Arc<DaemonCore>>,
) -> Result<Option<ApprovalRequest>, String> {
    let pending = core
        .pending_approval
        .lock()
        .map_err(|e| format!("state lock error: {e}"))?;
    Ok(pending.as_ref().map(|slot| slot.request.clone()))
}

#[tauri::command]
fn resolve_approval(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    resolution: ApprovalResolution,
) -> Result<(), String> {
    finish_pending_approval(&app, core.inner(), resolution, true);
    Ok(())
}

#[tauri::command]
fn open_approval_popup(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    request: ApprovalRequest,
) -> Result<(), String> {
    open_approval_window(&app, core.inner(), request, None, HashMap::new())
}

#[tauri::command]
fn trigger_test_approval(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    scenario: Option<String>,
) -> Result<(), String> {
    let (catalog, enrolled) = {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        (
            store.list_catalog().map_err(|e| e.to_string())?,
            store.has_os_wrapped_vmk().unwrap_or(false),
        )
    };
    let mode = scenario.as_deref().unwrap_or("bind");

    let req = match mode {
        "migrate" => {
            let mut items: Vec<ApprovalProfileRequest> = Vec::new();
            if let Some(first) = catalog.first() {
                items.push(ApprovalProfileRequest {
                    slot: "existing_shop".into(),
                    requested_profile_id: first.id.clone(),
                    category: first.category,
                    reason: Some("与现有凭证值相同，建议直接复用".into()),
                    mappings: first
                        .fields
                        .iter()
                        .take(2)
                        .map(|f| fork_core::models::ProfileEnvMapping {
                            env_var: format!("{}_{}", first.slug.replace('-', "_"), f.key)
                                .to_uppercase(),
                            field_key: f.key.clone(),
                            is_file: matches!(f.kind, fork_core::models::SecretFieldKind::File),
                        })
                        .collect(),
                    mode: ApprovalItemMode::BindExisting,
                    draft: None,
                });
            }
            items.push(ApprovalProfileRequest {
                slot: "shopify".into(),
                requested_profile_id: "__import__:shopify".into(),
                category: fork_core::models::ProfileCategory::Shopify,
                reason: None,
                mappings: vec![
                    fork_core::models::ProfileEnvMapping {
                        env_var: "SHOPIFY_DOMAIN".into(),
                        field_key: "domain".into(),
                        is_file: false,
                    },
                    fork_core::models::ProfileEnvMapping {
                        env_var: "SHOPIFY_ADMIN_TOKEN".into(),
                        field_key: "admin_token".into(),
                        is_file: false,
                    },
                ],
                mode: ApprovalItemMode::ImportFromSource,
                draft: Some(fork_core::models::DraftProfileSpec {
                    suggested_slug: "demo-shopify".into(),
                    suggested_name: "Shopify 主站".into(),
                    category: fork_core::models::ProfileCategory::Shopify,
                    high_sensitivity: false,
                    fields: vec![
                        fork_core::models::DraftFieldSpec {
                            key: "domain".into(),
                            label: "Domain".into(),
                            kind: fork_core::models::SecretFieldKind::Text,
                            default_value: None,
                            masked_preview: Some("demo••••.com".into()),
                            source_file: Some(".env".into()),
                            source_var: Some("SHOPIFY_DOMAIN".into()),
                        },
                        fork_core::models::DraftFieldSpec {
                            key: "admin_token".into(),
                            label: "Admin Token".into(),
                            kind: fork_core::models::SecretFieldKind::Secret,
                            default_value: None,
                            masked_preview: Some("shpa••••7766".into()),
                            source_file: Some(".env".into()),
                            source_var: Some("SHOPIFY_ADMIN_TOKEN".into()),
                        },
                    ],
                    matched_existing_profile_id: None,
                }),
            });
            items.push(ApprovalProfileRequest {
                slot: "ga4".into(),
                requested_profile_id: "__import__:ga4".into(),
                category: fork_core::models::ProfileCategory::Google,
                reason: None,
                mappings: vec![fork_core::models::ProfileEnvMapping {
                    env_var: "GOOGLE_APPLICATION_CREDENTIALS".into(),
                    field_key: "service_account_json".into(),
                    is_file: true,
                }],
                mode: ApprovalItemMode::ImportFromSource,
                draft: Some(fork_core::models::DraftProfileSpec {
                    suggested_slug: "demo-ga4".into(),
                    suggested_name: "GA4 分析".into(),
                    category: fork_core::models::ProfileCategory::Google,
                    high_sensitivity: false,
                    fields: vec![fork_core::models::DraftFieldSpec {
                        key: "service_account_json".into(),
                        label: "Service Account JSON".into(),
                        kind: fork_core::models::SecretFieldKind::File,
                        default_value: None,
                        masked_preview: Some("Service Account JSON (165 bytes)".into()),
                        source_file: Some("ga4-demo-sa.json".into()),
                        source_var: None,
                    }],
                    matched_existing_profile_id: None,
                }),
            });
            ApprovalRequest {
                id: new_id("req"),
                scenario_key: "test-migrate".into(),
                project_name: "legacy-shop-bot".into(),
                project_path: "DEMO".into(),
                source_label: "Fork 测试弹窗".into(),
                is_incremental: false,
                items,
                requested_at: now_iso(),
                available_profiles: catalog,
                biometric_enrolled: enrolled,
                source_files: vec![".env".into(), "ga4-demo-sa.json".into()],
                bind_project: true,
                request_reason: Some("迁移 .env 与服务账号密钥到 Fork".into()),
            }
        }
        "create" => ApprovalRequest {
            id: new_id("req"),
            scenario_key: "test-create".into(),
            project_name: "new-mailer-app".into(),
            project_path: "DEMO".into(),
            source_label: "Fork 测试弹窗".into(),
            is_incremental: false,
            items: vec![
                ApprovalProfileRequest {
                    slot: "resend".into(),
                    requested_profile_id: "__create__:resend".into(),
                    category: fork_core::models::ProfileCategory::Custom,
                    reason: Some("send-test.mjs 缺少发信凭证".into()),
                    mappings: vec![
                        fork_core::models::ProfileEnvMapping {
                            env_var: "RESEND_API_KEY".into(),
                            field_key: "api_key".into(),
                            is_file: false,
                        },
                        fork_core::models::ProfileEnvMapping {
                            env_var: "RESEND_FROM_EMAIL".into(),
                            field_key: "from_email".into(),
                            is_file: false,
                        },
                    ],
                    mode: ApprovalItemMode::CreateNew,
                    draft: Some(fork_core::models::DraftProfileSpec {
                        suggested_slug: "resend-demo".into(),
                        suggested_name: "Resend 邮件".into(),
                        category: fork_core::models::ProfileCategory::Custom,
                        high_sensitivity: false,
                        fields: vec![
                            fork_core::models::DraftFieldSpec {
                                key: "api_key".into(),
                                label: "API Key".into(),
                                kind: fork_core::models::SecretFieldKind::Secret,
                                default_value: None,
                                masked_preview: None,
                                source_file: None,
                                source_var: None,
                            },
                            fork_core::models::DraftFieldSpec {
                                key: "from_email".into(),
                                label: "From Email".into(),
                                kind: fork_core::models::SecretFieldKind::Text,
                                default_value: Some("hello@demo.com".into()),
                                masked_preview: None,
                                source_file: None,
                                source_var: None,
                            },
                        ],
                        matched_existing_profile_id: None,
                    }),
                },
                ApprovalProfileRequest {
                    slot: "ga4".into(),
                    requested_profile_id: "__create__:ga4".into(),
                    category: fork_core::models::ProfileCategory::Google,
                    reason: None,
                    mappings: vec![fork_core::models::ProfileEnvMapping {
                        env_var: "GOOGLE_APPLICATION_CREDENTIALS".into(),
                        field_key: "service_account_json".into(),
                        is_file: true,
                    }],
                    mode: ApprovalItemMode::CreateNew,
                    draft: Some(fork_core::models::DraftProfileSpec {
                        suggested_slug: "ga4-demo".into(),
                        suggested_name: "GA4 分析".into(),
                        category: fork_core::models::ProfileCategory::Google,
                        high_sensitivity: false,
                        fields: vec![fork_core::models::DraftFieldSpec {
                            key: "service_account_json".into(),
                            label: "Service Account JSON".into(),
                            kind: fork_core::models::SecretFieldKind::File,
                            default_value: None,
                            masked_preview: None,
                            source_file: None,
                            source_var: None,
                        }],
                        matched_existing_profile_id: None,
                    }),
                },
            ],
            requested_at: now_iso(),
            available_profiles: catalog,
            biometric_enrolled: enrolled,
            source_files: Vec::new(),
            bind_project: true,
            request_reason: Some("为发信与分析脚本新建凭证".into()),
        },
        _ => {
            if catalog.is_empty() {
                return Err("请先在凭证库添加至少 1 个凭证包".into());
            }
            let items: Vec<ApprovalProfileRequest> = catalog
                .iter()
                .take(3)
                .map(|p| ApprovalProfileRequest {
                    slot: p.slug.replace('-', "_"),
                    requested_profile_id: p.id.clone(),
                    category: p.category,
                    reason: None,
                    mappings: p
                        .fields
                        .iter()
                        .map(|f| fork_core::models::ProfileEnvMapping {
                            env_var: format!("{}_{}", p.slug.replace('-', "_"), f.key)
                                .to_uppercase(),
                            field_key: f.key.clone(),
                            is_file: matches!(f.kind, fork_core::models::SecretFieldKind::File),
                        })
                        .collect(),
                    mode: ApprovalItemMode::BindExisting,
                    draft: None,
                })
                .collect();

            ApprovalRequest {
                id: new_id("req"),
                scenario_key: "test".into(),
                project_name: "demo-project".into(),
                project_path: "DEMO".into(),
                source_label: "Fork 测试弹窗".into(),
                is_incremental: false,
                items,
                requested_at: now_iso(),
                available_profiles: catalog,
                biometric_enrolled: enrolled,
                source_files: Vec::new(),
                bind_project: true,
                request_reason: Some("拉取订单与 GA4 数据".into()),
            }
        }
    };
    open_approval_window(&app, core.inner(), req, None, HashMap::new())
}

#[tauri::command]
fn set_tray_icon_style(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    style: String,
) -> Result<(), String> {
    {
        let mut guard = core
            .tray_icon_style
            .lock()
            .map_err(|e| format!("state lock error: {e}"))?;
        *guard = style.clone();
    }
    apply_tray_icon_style(&app, &style)
}

#[tauri::command]
fn show_main_window(app: AppHandle) -> Result<(), String> {
    ensure_main_window(&app);
    Ok(())
}

#[tauri::command]
async fn check_for_updates() -> Result<updater::UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    tauri::async_runtime::spawn_blocking(move || {
        updater::check_latest_release(&current).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("update check failed: {e}"))?
}

#[tauri::command]
async fn download_update(url: String, file_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        updater::download_and_open_installer(&url, &file_name)
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("update download failed: {e}"))?
}

#[tauri::command]
fn open_release_url(url: String) -> Result<(), String> {
    updater::open_release_url(&url).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_sync_config(core: State<'_, Arc<DaemonCore>>) -> Result<sync::SyncConfig, String> {
    let vmk = core
        .current_vmk()
        .ok_or_else(|| "金库已锁定，请先解锁".to_string())?;
    let store = core.store.lock().map_err(|e| e.to_string())?;
    store.load_sync_config(&vmk).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_sync_config(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    config: sync::SyncConfig,
) -> Result<DesktopSnapshot, String> {
    let vmk = core
        .current_vmk()
        .ok_or_else(|| "金库已锁定，请先解锁".to_string())?;
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        store.save_sync_config(&vmk, &config).map_err(|e| e.to_string())?;
        let mut runtime = store.load_sync_runtime_state().unwrap_or_default();
        runtime.provider = config.provider;
        runtime.mode = config.mode;
        runtime.auto_sync = config.auto_sync;
        let default_vid = store.get_or_create_vault_id().unwrap_or_default();
        let override_vid = match config.provider {
            sync::SyncProviderKind::CloudflareR2 => config
                .r2
                .as_ref()
                .and_then(|c| c.vault_id.clone())
                .filter(|s| !s.trim().is_empty()),
            sync::SyncProviderKind::LocalFolder => config
                .local_folder
                .as_ref()
                .and_then(|c| c.vault_id.clone())
                .filter(|s| !s.trim().is_empty()),
            sync::SyncProviderKind::Disabled => None,
        };
        runtime.vault_id = override_vid.unwrap_or(default_vid);
        runtime.last_error = None;
        let _ = store.save_sync_runtime_state(&runtime);
    }
    emit_state_changed(&app);
    core.snapshot()
}

#[tauri::command]
async fn test_sync_connection(
    core: State<'_, Arc<DaemonCore>>,
    config: sync::SyncConfig,
) -> Result<sync::RemoteProbeResult, String> {
    let default_vid = {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        store.get_or_create_vault_id().unwrap_or_default()
    };
    tauri::async_runtime::spawn_blocking(move || {
        sync::probe_remote(&config, &default_vid).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("probe failed: {e}"))?
}

#[tauri::command]
async fn sync_now(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
) -> Result<sync::SyncSummary, String> {
    let vmk = core
        .current_vmk()
        .ok_or_else(|| "金库已锁定，请先解锁".to_string())?;
    let core_arc = core.inner().clone();
    if core_arc
        .syncing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("正在同步中，请稍候".into());
    }

    let app_clone = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let out = (|| -> Result<sync::SyncSummary, String> {
            let config = {
                let store = core_arc.store.lock().map_err(|e| e.to_string())?;
                store.load_sync_config(&vmk).map_err(|e| e.to_string())?
            };
            let store = core_arc.store.lock().map_err(|e| e.to_string())?;
            let summary = sync::sync_vault(&store, &vmk, &config).map_err(|e| e.to_string())?;
            if summary.pushed
                || summary.added > 0
                || summary.updated > 0
                || summary.deleted > 0
                || summary.conflicts > 0
            {
                let _ = store.append_activity(&ActivityEntry {
                    id: new_id("act"),
                    timestamp: summary.synced_at.clone(),
                    kind: ActivityType::Vault,
                    project_name: None,
                    profile_slugs: Vec::new(),
                    summary: format!(
                        "同步完成 rev {}（+{} / ~{} / -{} / 冲突 {}）",
                        summary.revision,
                        summary.added,
                        summary.updated,
                        summary.deleted,
                        summary.conflicts
                    ),
                    redaction_count: None,
                });
            }
            Ok(summary)
        })();
        core_arc.syncing.store(false, Ordering::SeqCst);
        emit_state_changed(&app_clone);
        out
    })
    .await
    .map_err(|e| format!("sync task failed: {e}"))??;

    Ok(res)
}

#[tauri::command]
async fn restore_vault_from_cloud(
    app: AppHandle,
    core: State<'_, Arc<DaemonCore>>,
    config: sync::SyncConfig,
    passphrase: String,
    enable_biometric: bool,
) -> Result<DesktopSnapshot, String> {
    let core_arc = core.inner().clone();
    let vmk = tauri::async_runtime::spawn_blocking(move || -> Result<VaultKey, String> {
        let store = core_arc.store.lock().map_err(|e| e.to_string())?;
        let (key, summary) =
            sync::restore_from_remote(&store, &config, &passphrase).map_err(|e| match e {
                fork_core::ForkError::InvalidPassphrase => "主密码不正确".to_string(),
                other => other.to_string(),
            })?;
        let mut effective_bio = enable_biometric && os_auth::biometric_available();
        if effective_bio {
            if let Ok(sealed) = os_auth::os_protect_bytes(key.as_bytes()) {
                if store.save_os_wrapped_vmk(&sealed).is_err() {
                    effective_bio = false;
                }
            } else {
                effective_bio = false;
            }
        }
        let mut settings = store.get_settings().unwrap_or_default();
        settings.biometric_enabled = effective_bio;
        let _ = store.save_settings(&settings);
        let _ = store.append_activity(&ActivityEntry {
            id: new_id("act"),
            timestamp: now_iso(),
            kind: ActivityType::Vault,
            project_name: None,
            profile_slugs: Vec::new(),
            summary: format!("从云端恢复金库（rev {}，{} 个凭证包）", summary.revision, summary.added),
            redaction_count: None,
        });
        Ok(key)
    })
    .await
    .map_err(|e| format!("restore task failed: {e}"))??;

    {
        let mut guard = core.vmk.lock().map_err(|e| e.to_string())?;
        *guard = Some(vmk);
    }
    core.touch();
    set_locked_internal(&app, core.inner(), false);
    core.snapshot()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = default_data_dir();
    let endpoint = ipc_endpoint(&data_dir);
    let store = VaultStore::open(&data_dir).expect("failed to open Fork SQLite vault");
    let initial_tray_style = match store
        .get_settings()
        .map(|s| s.tray_icon_style)
        .unwrap_or_default()
    {
        fork_core::models::TrayIconStyle::Glyph => "glyph".to_string(),
        fork_core::models::TrayIconStyle::Cutout => "cutout".to_string(),
    };

    let core = Arc::new(DaemonCore {
        store: Mutex::new(store),
        vmk: Mutex::new(None),
        last_active: Mutex::new(Instant::now()),
        pending_approval: Mutex::new(None),
        last_window_close_to_tray: Mutex::new(None),
        quitting: AtomicBool::new(false),
        syncing: AtomicBool::new(false),
        toggle_lock_item: Mutex::new(None),
        tray_icon_style: Mutex::new(initial_tray_style.clone()),
        ipc_endpoint: endpoint,
        data_dir: data_dir.to_string_lossy().into_owned(),
    });

    tauri::Builder::default()
        .manage(core.clone())
        .setup(move |app| {
            #[cfg(target_os = "windows")]
            if let Some(main_win) = app.get_webview_window("main") {
                decorate_main_window(&main_win);
            }

            let show_item = MenuItem::with_id(app, "show", "打开 Fork", true, None::<&str>)?;
            let toggle_lock_item = MenuItem::with_id(
                app,
                "toggle_lock",
                lock_menu_label(true),
                true,
                None::<&str>,
            )?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 Fork", true, None::<&str>)?;

            {
                let mut guard = core.toggle_lock_item.lock().expect("lock tray menu");
                *guard = Some(toggle_lock_item.clone());
            }

            let menu = Menu::with_items(
                app,
                &[&show_item, &toggle_lock_item, &sep1, &quit_item],
            )?;

            let core_for_menu = core.clone();
            let mut tray_builder = TrayIconBuilder::with_id("fork-tray")
                .menu(&menu)
                .tooltip("Fork — 本地凭证网关")
                .show_menu_on_left_click(cfg!(target_os = "macos"))
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => ensure_main_window(app),
                    "toggle_lock" => {
                        if core_for_menu.is_locked() {
                            ensure_main_window(app);
                        } else {
                            set_locked_internal(app, &core_for_menu, true);
                        }
                    }
                    "quit" => {
                        core_for_menu.quitting.store(true, Ordering::SeqCst);
                        app.exit(0);
                    }
                    _ => {}
                });

            #[cfg(not(target_os = "macos"))]
            {
                tray_builder = tray_builder.on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        ensure_main_window(tray.app_handle());
                    }
                });
            }

            #[cfg(target_os = "macos")]
            {
                let tray_icon = load_tray_icon(&initial_tray_style)?;
                tray_builder = tray_builder.icon_templated(tray_icon);
            }

            #[cfg(not(target_os = "macos"))]
            {
                let tray_icon = load_tray_icon(&initial_tray_style)?;
                tray_builder = tray_builder.icon(tray_icon);
            }

            tray_builder.build(app)?;

            ipc_server::start_ipc_server(app.handle().clone(), core.clone());

            let updated_skills = skills::sync_installed_skills();
            if !updated_skills.is_empty() {
                if let Ok(store) = core.store.lock() {
                    let _ = store.append_activity(&ActivityEntry {
                        id: new_id("act"),
                        timestamp: now_iso(),
                        kind: ActivityType::Vault,
                        project_name: None,
                        profile_slugs: Vec::new(),
                        summary: format!(
                            "已自动同步 Agent Skill 至 v{}：{}",
                            env!("CARGO_PKG_VERSION"),
                            updated_skills.join("、")
                        ),
                        redaction_count: None,
                    });
                }
            }

            #[cfg(target_os = "macos")]
            register_macos_screen_lock_observer(app.handle().clone(), core.clone());

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let core = window.state::<Arc<DaemonCore>>();
                match window.label() {
                    "main" => {
                        let close_to_tray = core
                            .store
                            .lock()
                            .ok()
                            .and_then(|s| s.get_settings().ok())
                            .map(|s| s.close_to_tray)
                            .unwrap_or(true);
                        if !close_to_tray {
                            core.quitting.store(true, Ordering::SeqCst);
                            window.app_handle().exit(0);
                        } else if let Ok(mut g) = core.last_window_close_to_tray.lock() {
                            // Record close-to-tray so ExitRequested keeps the daemon alive,
                            // while Cmd+Q / Dock Quit exits cleanly.
                            *g = Some(Instant::now());
                        }
                        let _ = api;
                    }
                    "approval" => {
                        if let Ok(mut g) = core.last_window_close_to_tray.lock() {
                            *g = Some(Instant::now());
                        }
                        let pending_req = core
                            .pending_approval
                            .lock()
                            .ok()
                            .and_then(|g| g.as_ref().map(|s| s.request.clone()));
                        if let Some(req) = pending_req {
                            let res = ApprovalResolution {
                                request_id: req.id,
                                decision: ApprovalDecision::Reject,
                                project_name: req.project_name,
                                project_path: req.project_path,
                                source_label: req.source_label,
                                is_incremental: req.is_incremental,
                                selected: Vec::new(),
                                unlocked_during_approval: false,
                                resolved_at: now_iso(),
                            };
                            finish_pending_approval(window.app_handle(), core.inner(), res, false);
                        }
                    }
                    _ => {}
                }
            }
            #[cfg(target_os = "windows")]
            WindowEvent::Resized(_) if window.label() == "main" => {
                if let Some(w) = window.app_handle().get_webview_window("main") {
                    decorate_main_window(&w);
                }
            }
            #[cfg(target_os = "windows")]
            WindowEvent::ThemeChanged(_) if window.label() == "main" => {
                let core = window.state::<Arc<DaemonCore>>();
                let style = core
                    .tray_icon_style
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| "glyph".to_string());
                let _ = apply_tray_icon_style(window.app_handle(), &style);
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_vault_status,
            get_snapshot,
            initialize_vault,
            unlock_with_passphrase,
            unlock_with_biometric,
            lock_vault,
            change_passphrase,
            export_diagnostics_log,
            upsert_profile,
            delete_profile,
            import_sample_profiles,
            toggle_project_status,
            revoke_project,
            export_project_env,
            clean_project_env,
            save_settings,
            toggle_skill_install,
            get_pending_approval,
            resolve_approval,
            open_approval_popup,
            trigger_test_approval,
            set_tray_icon_style,
            show_main_window,
            check_for_updates,
            download_update,
            open_release_url,
            get_sync_config,
            save_sync_config,
            test_sync_connection,
            sync_now,
            restore_vault_from_cloud,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Fork application")
        .run(|app_handle, event| match event {
            tauri::RunEvent::ExitRequested { code, api, .. } => {
                let core = app_handle.state::<Arc<DaemonCore>>();
                if code.is_none() && !core.quitting.load(Ordering::SeqCst) {
                    let from_window_close = core
                        .last_window_close_to_tray
                        .lock()
                        .ok()
                        .and_then(|mut g| g.take())
                        .map(|t| t.elapsed() < Duration::from_millis(500))
                        .unwrap_or(false);
                    if from_window_close {
                        // Keep the pure-Rust tray + IPC daemon alive with ZERO WebViews.
                        api.prevent_exit();
                    }
                }
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } => {
                ensure_main_window(app_handle);
            }
            tauri::RunEvent::Exit => {
                #[cfg(not(target_os = "windows"))]
                {
                    let core = app_handle.state::<Arc<DaemonCore>>();
                    let sock = std::path::Path::new(&core.ipc_endpoint);
                    if sock.exists() {
                        let _ = std::fs::remove_file(sock);
                    }
                }
            }
            _ => {}
        });
}
