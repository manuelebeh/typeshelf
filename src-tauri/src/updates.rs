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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn a_development_build_never_replaces_itself() {
        assert!(!can_install());
    }

    /// The names `src/api.ts` reads.
    #[test]
    fn the_interface_gets_the_fields_it_expects() {
        let info = UpdateInfo {
            version: "1.2.0".into(),
            current_version: "1.1.0".into(),
            notes: None,
            date: Some(1_700_000_000),
            can_install: true,
        };
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            json!({ "version": "1.2.0", "currentVersion": "1.1.0", "notes": null, "date": 1_700_000_000, "canInstall": true })
        );
        assert_eq!(serde_json::to_value(Progress { done: 5, total: None }).unwrap(), json!({ "done": 5, "total": null }));
    }

    /// What makes an update trustworthy is in the configuration: a key, a signature bound to the version, and one address.
    #[test]
    fn updates_are_signed_and_come_from_this_repository() {
        let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        assert!(updater["pubkey"].as_str().is_some_and(|key| !key.is_empty()));
        assert_eq!(updater["requireSignedVersion"], json!(true));
        assert_eq!(updater["endpoints"], json!([concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest/download/latest.json")]));
        assert_eq!(updater.get("dangerousInsecureTransportProtocol"), None);
    }
}
