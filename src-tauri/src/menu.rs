//! The menu bar of macOS: the standard menus, with the actions of the window added to them.
//!
//! The entries carry no key combination of their own (the window already answers to them, and a
//! second owner would run the action twice); they send the id of the action to the window.

use std::collections::BTreeMap;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Runtime};

/// Prefix of the ids of our entries, so that they are told from the ones of the tray icon.
const PREFIX: &str = "menu:";

/// The entries and their English text, in the order of the menus.
const ENTRIES: [(&str, &str); 15] = [
    ("settings", "Settings"),
    ("shortcuts", "Keyboard shortcuts"),
    ("import", "Import fonts"),
    ("collection", "New collection"),
    ("toggle", "Activate or deactivate"),
    ("star", "Add to or remove from favorites"),
    ("reveal", "Show in Finder / file explorer"),
    ("compare", "Compare"),
    ("remove", "Remove from library…"),
    ("inspector", "Show or hide the details"),
    ("grid", "Grid"),
    ("rows", "List"),
    ("bigger", "Larger previews"),
    ("smaller", "Smaller previews"),
    ("search", "Search"),
];

/// The titles of the menus.
const TITLES: [(&str, &str); 3] = [("title:file", "File"), ("title:fonts", "Fonts"), ("title:view", "View")];

fn text<'a>(labels: &'a BTreeMap<String, String>, id: &'a str, english: &'a str) -> &'a str {
    labels.get(id).map(|s| s.trim()).filter(|s| !s.is_empty()).unwrap_or(english)
}

fn build<R: Runtime>(app: &AppHandle<R>, labels: &BTreeMap<String, String>) -> tauri::Result<Menu<R>> {
    let item = |id: &str| -> tauri::Result<MenuItem<R>> {
        let english = ENTRIES.iter().find(|(i, _)| *i == id).map(|(_, e)| *e).unwrap_or(id);
        MenuItem::with_id(app, format!("{PREFIX}{id}"), text(labels, id, english), true, None::<&str>)
    };
    let title = |id: &str| TITLES.iter().find(|(i, _)| *i == id).map(|(_, e)| text(labels, id, e).to_string()).unwrap_or_default();
    let line = || PredefinedMenuItem::separator(app);

    let application = Submenu::with_items(
        app,
        "Typeshelf",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &line()?,
            &item("settings")?,
            &item("shortcuts")?,
            &line()?,
            &PredefinedMenuItem::services(app, None)?,
            &line()?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &line()?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;
    let file = Submenu::with_items(
        app,
        title("title:file"),
        true,
        &[&item("import")?, &item("collection")?, &line()?, &PredefinedMenuItem::close_window(app, None)?],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &line()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let fonts = Submenu::with_items(
        app,
        title("title:fonts"),
        true,
        &[&item("toggle")?, &item("star")?, &item("reveal")?, &item("compare")?, &line()?, &item("remove")?],
    )?;
    let view = Submenu::with_items(
        app,
        title("title:view"),
        true,
        &[
            &item("inspector")?,
            &line()?,
            &item("grid")?,
            &item("rows")?,
            &item("bigger")?,
            &item("smaller")?,
            &line()?,
            &item("search")?,
            &line()?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    let window =
        Submenu::with_items(app, "Window", true, &[&PredefinedMenuItem::minimize(app, None)?, &PredefinedMenuItem::maximize(app, None)?])?;
    window.set_as_windows_menu_for_nsapp()?;
    Menu::with_items(app, &[&application, &file, &edit, &fonts, &view, &window])
}

/// The menu bar in English, until the window says its texts.
pub fn start(app: &AppHandle) {
    set(app, &BTreeMap::new());
    app.on_menu_event(|app, event| {
        if let Some(id) = event.id().as_ref().strip_prefix(PREFIX) {
            crate::tray::show(app);
            let _ = app.emit("menu-action", id.to_string());
        }
    });
}

/// The menu bar with the texts of the window's language.
pub fn set<R: Runtime>(app: &AppHandle<R>, labels: &BTreeMap<String, String>) {
    if let Ok(menu) = build(app, labels) {
        let _ = app.set_menu(menu);
    }
}
