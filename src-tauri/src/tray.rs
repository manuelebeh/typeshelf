//! The icon in the menu bar (system tray), and what closing the window does while it is there:
//! Typeshelf keeps running, so the plugin API and the temporary activations stay alive.
//! Started at login it begins with no window.

use crate::{machine, reset_temporary, AppState, CmdResult};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

const ID: &str = "typeshelf";
/// Present in the data folder while the icon is wanted: the start reads it before any page runs.
const FLAG: &str = "tray";

/// Counts the icons built: the thread of an older one stops.
static GENERATION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static KEEP: AtomicBool = AtomicBool::new(false);
static LABELS: OnceLock<std::sync::Mutex<Labels>> = OnceLock::new();

/// The texts of the menu, in the language of the window.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Labels {
    show: String,
    deactivate: String,
    quit: String,
    /// "{n} temporary fonts"
    temporary: String,
}

impl Labels {
    /// Until the window says the texts in its language (an icon started at login has no window yet).
    pub fn english() -> Self {
        Labels {
            show: "Show Typeshelf".into(),
            deactivate: "Deactivate temporary fonts".into(),
            quit: "Quit Typeshelf".into(),
            temporary: "{n} temporary fonts".into(),
        }
    }
}

/// Starts with the icon when the last session wanted it.
pub fn start(app: &AppHandle) {
    if wanted(&app.state::<AppState>().data_dir) {
        let _ = configure(app, true, Labels::english());
    }
}

/// Whether closing the window hides it.
pub fn keeping() -> bool {
    KEEP.load(Ordering::Relaxed)
}

fn flag(dir: &std::path::Path) -> PathBuf {
    dir.join(FLAG)
}

/// Whether the last session asked for the icon (read at start).
pub fn wanted(dir: &std::path::Path) -> bool {
    flag(dir).exists()
}

/// Whether this launch is the one the system made at login.
pub fn started_hidden() -> bool {
    std::env::args().any(|a| a == "--hidden")
}

/// The window, brought back (and the Dock icon with it on macOS).
pub fn show(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// The window was closed while the icon is kept: it only hides.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
}

pub fn temporary_count(state: &AppState) -> usize {
    machine(state).activation().map(|m| m.values().filter(|s| **s == crate::model::Scope::Temporary).count()).unwrap_or(0)
}

/// "3 temporary fonts" from the template.
pub fn count_label(template: &str, n: usize) -> String {
    template.replace("{n}", &n.to_string())
}

fn build(app: &AppHandle, labels: &Labels) -> Result<(), String> {
    let count = MenuItem::with_id(app, "count", count_label(&labels.temporary, 0), false, None::<&str>).map_err(|e| e.to_string())?;
    let show_item = MenuItem::with_id(app, "show", &labels.show, true, None::<&str>).map_err(|e| e.to_string())?;
    let off = MenuItem::with_id(app, "deactivate", &labels.deactivate, true, None::<&str>).map_err(|e| e.to_string())?;
    let quit = MenuItem::with_id(app, "quit", &labels.quit, true, None::<&str>).map_err(|e| e.to_string())?;
    let line = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let menu = Menu::with_items(app, &[&show_item, &line, &count, &off, &line, &quit]).map_err(|e| e.to_string())?;
    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png")).map_err(|e| e.to_string())?;
    TrayIconBuilder::with_id(ID)
        .icon(icon)
        .tooltip("Typeshelf")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show(app),
            "deactivate" => {
                reset_temporary(&app.state::<AppState>());
                let _ = app.emit("library-changed", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)
        .map_err(|e| e.to_string())?;
    // The number of temporary fonts changes without the menu knowing: it is refreshed now and then.
    let app = app.clone();
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    std::thread::spawn(move || {
        let mut last = usize::MAX;
        while GENERATION.load(Ordering::Relaxed) == generation && app.tray_by_id(ID).is_some() {
            let n = temporary_count(&app.state::<AppState>());
            if n != last {
                last = n;
                let text = count_label(&labels_now().temporary, n);
                let item = count.clone();
                let _ = app.run_on_main_thread(move || {
                    let _ = item.set_text(text);
                });
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
    Ok(())
}

fn labels_now() -> Labels {
    LABELS.get().and_then(|l| l.lock().ok().map(|l| l.clone())).unwrap_or_default()
}

/// Turns the icon on or off.
pub fn configure(app: &AppHandle, enabled: bool, labels: Labels) -> Result<(), String> {
    let dir = app.state::<AppState>().data_dir.clone();
    *LABELS.get_or_init(Default::default).lock().map_err(|e| e.to_string())? = labels.clone();
    if enabled {
        // Built again, to speak the language of the window.
        app.remove_tray_by_id(ID);
        build(app, &labels)?;
        let _ = std::fs::write(flag(&dir), b"1");
    } else {
        let _ = std::fs::remove_file(flag(&dir));
        GENERATION.fetch_add(1, Ordering::Relaxed);
        app.remove_tray_by_id(ID);
        // No icon to get the window back from: it must not stay hidden.
        if app.get_webview_window("main").is_some_and(|w| !w.is_visible().unwrap_or(true)) {
            show(app);
        }
    }
    KEEP.store(enabled, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn tray_config(app: AppHandle, enabled: bool, labels: Labels) -> CmdResult<()> {
    configure(&app, enabled, labels)
}

#[tauri::command]
pub fn autostart_get(app: AppHandle) -> CmdResult<bool> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn autostart_set(app: AppHandle, enabled: bool) -> CmdResult<()> {
    use tauri_plugin_autostart::ManagerExt;
    let launcher = app.autolaunch();
    if enabled { launcher.enable() } else { launcher.disable() }.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_put_in_the_label() {
        assert_eq!(count_label("{n} temporary fonts", 3), "3 temporary fonts");
        assert_eq!(count_label("Aucune", 3), "Aucune");
    }

    #[test]
    fn the_flag_tells_what_the_last_session_wanted() {
        let dir = std::env::temp_dir().join(format!("typeshelf-tray-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!wanted(&dir));
        std::fs::write(flag(&dir), b"1").unwrap();
        assert!(wanted(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
