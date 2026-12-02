//! Looks for a newer release on GitHub and installs it.
//!
//! The release workflow publishes a `latest.json` next to the installers. Every update is signed
//! with a key whose public half is in `tauri.conf.json`, and the updater refuses a file that does
//! not match, so an update can only come from whoever holds the private key.

use crate::{reset_temporary, AppState, CmdResult};
use serde::Serialize;
use std::sync::Mutex;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The update found by the last check, kept until it is installed.
#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    current_version: String,
    notes: Option<String>,
    /// Publication date, in seconds since 1970.
    date: Option<i64>,
    /// False when this copy cannot replace itself: the interface then links to the release.
    can_install: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    done: u64,
    total: Option<u64>,
}

/// Only an AppImage replaces itself on Linux; a .deb or .rpm belongs to the package manager.
/// A development build is never replaced.
fn can_install() -> bool {
    if cfg!(debug_assertions) {
        return false;
    }
    !cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_some()
}

#[tauri::command]
pub async fn update_check(app: AppHandle, pending: State<'_, Pending>) -> CmdResult<Option<UpdateInfo>> {
    if crate::policy::flag("updateCheck") == Some(false) {
        return Err("Updates are managed by your organization".into());
    }
    let found = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    let info = found.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        current_version: u.current_version.clone(),
        notes: u.body.clone().filter(|n| !n.trim().is_empty()),
        date: u.date.map(|d| d.unix_timestamp()),
        can_install: can_install(),
    });
    *pending.0.lock().unwrap_or_else(|p| p.into_inner()) = found;
    Ok(info)
}

/// Downloads and installs the update found by the last check, then restarts.
#[tauri::command]
pub async fn update_install(app: AppHandle, pending: State<'_, Pending>, on_progress: Channel<Progress>) -> CmdResult<()> {
    if !can_install() || crate::policy::flag("updateCheck") == Some(false) {
        return Err("This copy of Typeshelf cannot update itself".into());
    }
    let update = pending.0.lock().unwrap_or_else(|p| p.into_inner()).clone().ok_or("There is no update to install")?;
    let mut done = 0u64;
    let bytes = update
        .download(
            |chunk, total| {
                done += chunk as u64;
                let _ = on_progress.send(Progress { done, total });
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    // The Windows installer closes the app without going through the exit event.
    reset_temporary(&app.state::<AppState>());
    update.install(bytes).map_err(|e| e.to_string())?;
    app.restart()
}
