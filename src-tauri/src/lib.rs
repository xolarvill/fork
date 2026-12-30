use std::sync::Mutex;
#[cfg(not(target_os = "macos"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, PhysicalPosition, State, WindowEvent,
};

pub struct AppState {
    pub vault_locked: Mutex<bool>,
    pub pending_approval: Mutex<Option<serde_json::Value>>,
    pub toggle_lock_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

fn lock_menu_label(locked: bool) -> &'static str {
    if locked {
        "解锁金库"
    } else {
        "锁定金库"
    }
}

fn update_tray_lock_label(state: &State<'_, AppState>, locked: bool) {
    if let Ok(guard) = state.toggle_lock_item.lock() {
        if let Some(item) = guard.as_ref() {
            let _ = item.set_text(lock_menu_label(locked));
        }
    }
}

fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg(target_os = "macos")]
fn apply_macos_rounded_corners(ns_window_ptr: *mut std::ffi::c_void, radius: f64) {
    use objc2_app_kit::{NSColor, NSWindow};
    use objc2_quartz_core::kCACornerCurveContinuous;

    if ns_window_ptr.is_null() {
        return;
    }
    // SAFETY: Tauri returns a valid NSWindow pointer on macOS for live windows.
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

#[cfg(target_os = "windows")]
fn apply_windows_rounded_corners(hwnd: *mut std::ffi::c_void, rounded: bool) {
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWCP_ROUND: u32 = 2;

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
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&pref as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

fn position_approval_bottom_right(window: &tauri::WebviewWindow) {
    if let Ok(Some(monitor)) = window.primary_monitor() {
        let work_size = monitor.size();
        let monitor_pos = monitor.position();
        let scale = monitor.scale_factor();

        let margin_right = (16.0 * scale) as i32;
        let margin_bottom = (56.0 * scale) as i32;

        let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize {
            width: (440.0 * scale) as u32,
            height: (540.0 * scale) as u32,
        });

        let x = monitor_pos.x + (work_size.width as i32) - (win_size.width as i32) - margin_right;
        let y = monitor_pos.y + (work_size.height as i32) - (win_size.height as i32) - margin_bottom;

        let _ = window.set_position(PhysicalPosition::new(x.max(monitor_pos.x), y.max(monitor_pos.y)));
    }
}

#[tauri::command]
fn open_approval_popup(
    app: AppHandle,
    state: State<'_, AppState>,
    request: serde_json::Value,
) -> Result<(), String> {
    {
        let mut pending = state
            .pending_approval
            .lock()
            .map_err(|e| format!("state lock error: {e}"))?;
        *pending = Some(request.clone());
    }

    if let Some(window) = app.get_webview_window("approval") {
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
    }

    app.emit("approval:updated", request)
        .map_err(|e| format!("emit error: {e}"))?;
    Ok(())
}

#[tauri::command]
fn get_pending_approval(state: State<'_, AppState>) -> Result<Option<serde_json::Value>, String> {
    let pending = state
        .pending_approval
        .lock()
        .map_err(|e| format!("state lock error: {e}"))?;
    Ok(pending.clone())
}

#[tauri::command]
fn resolve_approval(
    app: AppHandle,
    state: State<'_, AppState>,
    resolution: serde_json::Value,
) -> Result<(), String> {
    {
        let mut pending = state
            .pending_approval
            .lock()
            .map_err(|e| format!("state lock error: {e}"))?;
        *pending = None;
    }

    let unlocked_during = resolution
        .get("unlockedDuringApproval")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if unlocked_during {
        {
            let mut locked = state
                .vault_locked
                .lock()
                .map_err(|e| format!("state lock error: {e}"))?;
            *locked = false;
        }
        update_tray_lock_label(&state, false);
        let _ = app.emit("vault:lock-changed", false);
    }

    if let Some(window) = app.get_webview_window("approval") {
        let _ = window.hide();
    }

    app.emit("approval:resolved", resolution)
        .map_err(|e| format!("emit error: {e}"))?;
    Ok(())
}

#[tauri::command]
fn get_vault_locked(state: State<'_, AppState>) -> Result<bool, String> {
    let locked = state
        .vault_locked
        .lock()
        .map_err(|e| format!("state lock error: {e}"))?;
    Ok(*locked)
}

#[tauri::command]
fn set_vault_locked(
    app: AppHandle,
    state: State<'_, AppState>,
    locked: bool,
) -> Result<(), String> {
    {
        let mut guard = state
            .vault_locked
            .lock()
            .map_err(|e| format!("state lock error: {e}"))?;
        *guard = locked;
    }
    update_tray_lock_label(&state, locked);
    app.emit("vault:lock-changed", locked)
        .map_err(|e| format!("emit error: {e}"))?;
    Ok(())
}

fn load_tray_icon(style: &str) -> tauri::Result<tauri::image::Image<'static>> {
    #[cfg(target_os = "macos")]
    let bytes: &[u8] = if style == "cutout" {
        include_bytes!("../icons/tray-template-cutout.png")
    } else {
        include_bytes!("../icons/tray-template.png")
    };

    #[cfg(not(target_os = "macos"))]
    let bytes: &[u8] = if style == "cutout" {
        include_bytes!("../icons/tray-windows-cutout.png")
    } else {
        include_bytes!("../icons/tray-windows.png")
    };

    tauri::image::Image::from_bytes(bytes)
}

#[tauri::command]
fn set_tray_icon_style(app: AppHandle, style: String) -> Result<(), String> {
    let tray = app
        .tray_by_id("fork-tray")
        .ok_or_else(|| "tray icon not found".to_string())?;
    let icon = load_tray_icon(&style).map_err(|e| format!("failed to load tray icon: {e}"))?;

    #[cfg(target_os = "macos")]
    tray.set_icon_templated(Some(icon))
        .map_err(|e| format!("failed to set tray icon: {e}"))?;

    #[cfg(not(target_os = "macos"))]
    tray.set_icon(Some(icon))
        .map_err(|e| format!("failed to set tray icon: {e}"))?;

    Ok(())
}

#[tauri::command]
fn show_main_window(app: AppHandle) -> Result<(), String> {
    focus_main_window(&app);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            vault_locked: Mutex::new(false),
            pending_approval: Mutex::new(None),
            toggle_lock_item: Mutex::new(None),
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            {
                if let Some(approval_win) = app.get_webview_window("approval") {
                    if let Ok(ptr) = approval_win.ns_window() {
                        apply_macos_rounded_corners(ptr, 16.0);
                    }
                }
            }

            #[cfg(target_os = "windows")]
            {
                if let Some(main_win) = app.get_webview_window("main") {
                    if let Ok(hwnd) = main_win.hwnd() {
                        apply_windows_rounded_corners(hwnd.0 as *mut std::ffi::c_void, true);
                    }
                }
                if let Some(approval_win) = app.get_webview_window("approval") {
                    if let Ok(hwnd) = approval_win.hwnd() {
                        apply_windows_rounded_corners(hwnd.0 as *mut std::ffi::c_void, true);
                    }
                }
            }

            let show_item = MenuItem::with_id(app, "show", "打开 Fork", true, None::<&str>)?;
            let mock_item = MenuItem::with_id(
                app,
                "mock_request",
                "模拟 Agent 批量请求",
                true,
                None::<&str>,
            )?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let toggle_lock_item = MenuItem::with_id(
                app,
                "toggle_lock",
                lock_menu_label(false),
                true,
                None::<&str>,
            )?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 Fork", true, None::<&str>)?;

            {
                let state = app.state::<AppState>();
                if let Ok(mut guard) = state.toggle_lock_item.lock() {
                    *guard = Some(toggle_lock_item.clone());
                };
            }

            let menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &mock_item,
                    &sep1,
                    &toggle_lock_item,
                    &sep2,
                    &quit_item,
                ],
            )?;

            let mut tray_builder = TrayIconBuilder::with_id("fork-tray")
                .menu(&menu)
                .tooltip("Fork — 本地凭证网关（常驻运行中）")
                .show_menu_on_left_click(cfg!(target_os = "macos"))
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => focus_main_window(app),
                    "mock_request" => {
                        let _ = app.emit("tray:trigger-mock-request", "finance-batch");
                    }
                    "toggle_lock" => {
                        let state = app.state::<AppState>();
                        let next_locked = {
                            if let Ok(mut guard) = state.vault_locked.lock() {
                                *guard = !*guard;
                                *guard
                            } else {
                                return;
                            }
                        };
                        update_tray_lock_label(&state, next_locked);
                        let _ = app.emit("vault:lock-changed", next_locked);
                    }
                    "quit" => {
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
                        focus_main_window(tray.app_handle());
                    }
                });
            }

            #[cfg(target_os = "macos")]
            {
                let tray_icon = load_tray_icon("glyph")?;
                tray_builder = tray_builder.icon_templated(tray_icon);
            }

            #[cfg(not(target_os = "macos"))]
            {
                let tray_icon = load_tray_icon("glyph")?;
                tray_builder = tray_builder.icon(tray_icon);
            }

            tray_builder.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => match window.label() {
                "main" => {
                    api.prevent_close();
                    let _ = window.hide();
                }
                "approval" => {
                    api.prevent_close();
                    let _ = window.hide();
                }
                _ => {}
            },
            #[cfg(target_os = "windows")]
            WindowEvent::Resized(_) if window.label() == "main" => {
                let rounded = !window.is_maximized().unwrap_or(false);
                if let Ok(hwnd) = window.hwnd() {
                    apply_windows_rounded_corners(hwnd.0 as *mut std::ffi::c_void, rounded);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            open_approval_popup,
            get_pending_approval,
            resolve_approval,
            get_vault_locked,
            set_vault_locked,
            set_tray_icon_style,
            show_main_window,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Fork application")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = event
            {
                focus_main_window(app_handle);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}
