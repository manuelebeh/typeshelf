//! Local HTTP API used by the design-app plugins (Photoshop, Illustrator…) to activate
//! the fonts a document needs, identified by their PostScript names. The same plugins poll
//! it for what Typeshelf wants done in their application (see `bridge`).
//!
//! It listens on 127.0.0.1 only. Web pages cannot use it: requests must name one of our
//! own host names (no DNS rebinding), must not carry a web `Origin`, and activation needs
//! a custom header, which browsers only send after a CORS preflight that is never granted.

use crate::activation::Activator;
use crate::bridge::{self, Outcome, Selection};
use crate::documents::{Change, DocumentFont};
use crate::formats;
use crate::library::manage;
use crate::machine::{UsageEvent, Use};
use crate::model::{every_copy, Face, Scope};
use crate::subsets;
use crate::versions::{self, Fit};
use crate::{activation, current, fonts, google, google_cache, import_blocking, machine, now, system_scan, AppState};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};

pub const PORT: u16 = 47391;
const MAX_BODY: u64 = 64 * 1024;
/// A selection may come with a picture of its artboard.
const MAX_SELECTION_BODY: u64 = 16 * 1024 * 1024;
const MAX_FONTS: usize = 500;

static ENABLED: AtomicBool = AtomicBool::new(true);
static ALLOW_GOOGLE: AtomicBool = AtomicBool::new(true);
/// A document that asks for one style gets the whole family of it turned on.
static ALLOW_FAMILY: AtomicBool = AtomicBool::new(false);
/// What a plugin does on its own when a document opens (`auto`) is held back: Typeshelf asks first.
static ASK_FIRST: AtomicBool = AtomicBool::new(false);
static LISTENING: AtomicBool = AtomicBool::new(false);
static START_ERROR: Mutex<Option<String>> = Mutex::new(None);
/// Where `figma-token` lives (Typeshelf's data folder), set once at start.
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Routes for Figma's plugin panel. Its iframe has no origin ("null"), which the usual routes
/// refuse to answer through CORS; these ones do, but only for a request that carries the token
/// Typeshelf wrote into the installed plugin.
const FIGMA_PREFIX: &str = "/v1/figma/";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ApiStatus {
    port: u16,
    enabled: bool,
    listening: bool,
    error: Option<String>,
}

pub fn status() -> ApiStatus {
    ApiStatus {
        port: PORT,
        enabled: ENABLED.load(Ordering::Relaxed),
        listening: LISTENING.load(Ordering::Relaxed),
        error: START_ERROR.lock().ok().and_then(|e| e.clone()),
    }
}

pub fn configure(enabled: bool, allow_google: bool, allow_family: bool, ask_first: bool) -> ApiStatus {
    ENABLED.store(enabled, Ordering::Relaxed);
    ALLOW_GOOGLE.store(allow_google, Ordering::Relaxed);
    ALLOW_FAMILY.store(allow_family, Ordering::Relaxed);
    ASK_FIRST.store(ask_first, Ordering::Relaxed);
    status()
}

/// What a request asks of the main window.
#[derive(Clone, Debug)]
pub enum Event {
    Document(Box<Change>),
    Bridge(Box<Outcome>),
}

#[derive(Deserialize)]
struct PollRequest {
    #[serde(default)]
    document: Option<String>,
    #[serde(default)]
    can: Vec<String>,
}

#[derive(Deserialize)]
struct OutcomeRequest {
    id: u64,
    kind: String,
    ok: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    selection: Option<Selection>,
}

#[derive(Deserialize)]
struct SelectionRequest {
    selection: Selection,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FontResult {
    pub name: String,
    /// "system" | "active" | "activated" | "missing" | "error"
    pub status: &'static str,
    /// Version of the copy in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Version the document was made with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wanted_version: Option<String>,
    /// The copy in use is not of that version.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub version_mismatch: bool,
    /// Version turned off so that the right one could be used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// "library" or "google" for fonts activated by this request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl FontResult {
    fn new(name: &str, status: &'static str) -> Self {
        FontResult {
            name: name.to_string(),
            status,
            version: None,
            wanted_version: None,
            version_mismatch: false,
            replaced: None,
            family: None,
            source: None,
            message: None,
        }
    }
}

/// A font a document needs: its PostScript name, or an object that says more.
#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
enum Asked {
    Name(String),
    Detailed {
        name: String,
        #[serde(default)]
        version: Option<String>,
        /// What the application says: it has the font, or it does not. Absent when it cannot tell.
        #[serde(default)]
        installed: Option<bool>,
        /// The application lists it, but its list may be stale.
        #[serde(default, rename = "appLists")]
        app_lists: bool,
    },
}

/// A font to resolve: PostScript name and, when the document tells, its version.
#[derive(Clone, Debug, Default)]
pub struct Wanted {
    pub name: String,
    pub version: Option<String>,
    installed: Option<bool>,
    app_lists: bool,
}

impl Wanted {
    pub fn named(name: &str) -> Self {
        Wanted { name: name.to_string(), ..Default::default() }
    }
}

impl From<Asked> for Wanted {
    fn from(asked: Asked) -> Self {
        match asked {
            Asked::Name(name) => Wanted::named(&name),
            Asked::Detailed { name, version, installed, app_lists } => {
                let version = version.map(|v| bridge::clip(&v, 100)).filter(|v| versions::key(v).is_some());
                Wanted { name, version, installed, app_lists }
            }
        }
    }
}

#[derive(Deserialize)]
struct StatusRequest {
    fonts: Vec<Asked>,
    /// With a document name, the fonts are all of its fonts: Typeshelf keeps the report.
    #[serde(default)]
    document: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FontStatus {
    pub name: String,
    /// Any application can use it right now (installed, or active from any font manager).
    pub available: bool,
    /// Recorded in the Typeshelf library, so it can be activated without a download.
    pub in_library: bool,
    /// Version of the copy in use, or of the one that would be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The copy in use is not of the version asked.
    pub other_version: bool,
    /// Activating would put the right version in its place.
    pub can_match: bool,
    #[serde(skip)]
    family: Option<String>,
}

#[derive(Deserialize)]
struct ActivateRequest {
    fonts: Vec<Asked>,
    #[serde(default)]
    document: Option<String>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default = "yes")]
    google: bool,
    /// The plugin asks on its own, as the document opens; a click of the user does not set it.
    #[serde(default)]
    auto: bool,
}

fn yes() -> bool {
    true
}

pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub client: Option<&'a str>,
    /// `X-Typeshelf-Token`, required by the `/v1/figma/…` routes only.
    pub token: Option<&'a str>,
    pub body: &'a str,
}

/// Starts the listeners in the background, on IPv4 and IPv6 loopback: plugins call
/// `localhost` (Photoshop only grants network access by host name), which may resolve to
/// either. A port already in use is reported in the settings.
pub fn start(app: AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = DATA_DIR.set(dir);
    }
    let mut errors = Vec::new();
    for address in [("127.0.0.1", PORT), ("::1", PORT)] {
        match tiny_http::Server::http(address) {
            Ok(server) => {
                LISTENING.store(true, Ordering::Relaxed);
                let app = app.clone();
                std::thread::spawn(move || serve(&app, server));
            }
            Err(e) => errors.push(format!("{}:{PORT} unavailable: {e}", address.0)),
        }
    }
    // IPv6 may simply be off: only report a failure when nothing listens.
    if !LISTENING.load(Ordering::Relaxed) {
        if let Ok(mut slot) = START_ERROR.lock() {
            *slot = Some(errors.join("; "));
        }
    }
}

fn body_limit(url: &str) -> u64 {
    match url {
        "/v1/bridge/result" | "/v1/bridge/selection" => MAX_SELECTION_BODY,
        _ => MAX_BODY,
    }
}

/// Tells the main window what a request changed.
pub fn emit(app: &AppHandle, event: Event) {
    match event {
        Event::Document(change) => {
            let _ = app.emit("document-fonts", change);
        }
        Event::Bridge(outcome) => {
            // A selection sent from the plugin's panel is looked at in Typeshelf.
            if outcome.id.is_none() {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            let _ = app.emit("bridge-result", outcome);
        }
    }
}

/// The PostScript names of fonts an application lists by the name of its menu (a family, or a
/// full name): the ones Typeshelf knows are turned into their regular face, the others stay.
pub fn resolve_listed(state: &AppState, listed: &[String]) -> Vec<String> {
    let faces = library_faces(state);
    let mut seen = BTreeSet::new();
    listed.iter().map(|name| resolve_listed_one(&faces, name)).filter(|n| seen.insert(n.clone())).collect()
}

fn resolve_listed_one(faces: &[Face], name: &str) -> String {
    if faces.iter().any(|f| f.ps_name.eq_ignore_ascii_case(name)) {
        return name.to_string();
    }
    let same = |a: &str| a.eq_ignore_ascii_case(name);
    if let Some(face) = faces.iter().find(|f| same(&f.full_name)) {
        return face.ps_name.clone();
    }
    // A family: its regular face, or the one nearest to regular.
    faces
        .iter()
        .filter(|f| same(&f.family))
        .min_by_key(|f| (f.italic, (i32::from(f.weight) - 400).abs()))
        .map_or_else(|| name.to_string(), |f| f.ps_name.clone())
}

/// What the font menu of an application calls the font: its full name.
pub fn menu_name(state: &AppState, ps_name: &str) -> Option<String> {
    library_faces(state).into_iter().find(|f| f.ps_name == ps_name).map(|f| f.full_name).filter(|n| !n.is_empty())
}

fn serve(app: &AppHandle, server: tiny_http::Server) {
    for mut request in server.incoming_requests() {
        let header = |name: &'static str| request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string());
        let (host, origin, client) = (header("Host"), header("Origin"), header("X-Typeshelf-Client"));
        let token = header("X-Typeshelf-Token");
        let method = request.method().as_str().to_string();
        let url = request.url().to_string();
        let limit = body_limit(&url);
        let mut body = String::new();
        let read = request.as_reader().take(limit + 1).read_to_string(&mut body);
        let (code, value, event) = if read.is_err() || body.len() as u64 > limit {
            (413, error("Request too large"), None)
        } else {
            let state = app.state::<AppState>();
            route(
                &state,
                &Request {
                    method: &method,
                    url: &url,
                    host: host.as_deref(),
                    origin: origin.as_deref(),
                    client: client.as_deref(),
                    token: token.as_deref(),
                    body: &body,
                },
            )
        };
        if let Some(event) = event {
            emit(app, event);
        }
        let content_type = tiny_http::Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap();
        let mut response = tiny_http::Response::from_string(if code == 204 { String::new() } else { value.to_string() })
            .with_status_code(code)
            .with_header(content_type);
        if url.starts_with(FIGMA_PREFIX) && origin.as_deref() == Some("null") {
            for (name, value) in cors_headers(&method) {
                response.add_header(tiny_http::Header::from_bytes(name, value).unwrap());
            }
        }
        let _ = request.respond(response);
    }
}

/// CORS answer for Figma's panel: any origin, because the token is what authenticates it.
fn cors_headers(method: &str) -> Vec<(&'static str, &'static str)> {
    let mut headers = vec![("Access-Control-Allow-Origin", "*")];
    if method == "OPTIONS" {
        headers.push(("Access-Control-Allow-Methods", "GET, POST, OPTIONS"));
        headers.push(("Access-Control-Allow-Headers", "Content-Type, X-Typeshelf-Client, X-Typeshelf-Token"));
        headers.push(("Access-Control-Max-Age", "600"));
    }
    headers
}

fn error(message: &str) -> Value {
    json!({ "error": message })
}

/// Refuses anything a web page could send.
fn guard(req: &Request) -> Result<(), &'static str> {
    let own_host = req
        .host
        .is_some_and(|h| [format!("127.0.0.1:{PORT}"), format!("localhost:{PORT}"), format!("[::1]:{PORT}")].iter().any(|ok| ok == h));
    if !own_host {
        return Err("Host not allowed");
    }
    if req.origin.is_some_and(|o| o.starts_with("http://") || o.starts_with("https://")) {
        return Err("Web pages cannot use this API");
    }
    Ok(())
}

pub fn route(state: &AppState, req: &Request) -> (u16, Value, Option<Event>) {
    if !ENABLED.load(Ordering::Relaxed) {
        return (503, error("Plugin API turned off in the Typeshelf settings"), None);
    }
    if let Err(e) = guard(req) {
        return (403, error(e), None);
    }
    let path = req.url.split('?').next().unwrap_or("");
    if let Some(rest) = path.strip_prefix(FIGMA_PREFIX) {
        return route_figma(state, req, rest);
    }
    match (req.method, path) {
        ("GET", "/v1/status") => (200, json!({ "app": "Typeshelf", "version": env!("CARGO_PKG_VERSION"), "api": 1 }), None),
        ("POST", "/v1/fonts/status") => {
            let Some(client) = req.client.map(|c| bridge::clip(c, 60)).filter(|c| !c.is_empty()) else {
                return (403, error("Missing X-Typeshelf-Client header"), None);
            };
            let body: StatusRequest = match serde_json::from_str(req.body) {
                Ok(b) => b,
                Err(e) => return (400, error(&format!("Invalid JSON body: {e}")), None),
            };
            if body.fonts.len() > MAX_FONTS {
                return (400, error("Too many fonts in a single request"), None);
            }
            let wanted: Vec<Wanted> = body.fonts.into_iter().map(Wanted::from).collect();
            let results = font_status(state, &wanted);
            let change = document_name(body.document).map(|document| {
                let fonts = wanted.iter().zip(&results).map(|(w, r)| status_report(w, r)).collect();
                documents(state).check(&client, &document, fonts, now())
            });
            (200, json!({ "results": results }), change.map(|c| Event::Document(Box::new(c))))
        }
        ("POST", "/v1/fonts/activate") => {
            let Some(client) = req.client.map(|c| bridge::clip(c, 60)).filter(|c| !c.is_empty()) else {
                return (403, error("Missing X-Typeshelf-Client header"), None);
            };
            let body: ActivateRequest = match serde_json::from_str(req.body) {
                Ok(b) => b,
                Err(e) => return (400, error(&format!("Invalid JSON body: {e}")), None),
            };
            if body.fonts.len() > MAX_FONTS {
                return (400, error("Too many fonts in a single request"), None);
            }
            let scope = if body.scope.as_deref() == Some("persistent") { Scope::Persistent } else { Scope::Temporary };
            let google = body.google && ALLOW_GOOGLE.load(Ordering::Relaxed);
            let wanted: Vec<Wanted> = body.fonts.into_iter().map(Wanted::from).collect();
            if body.auto && ASK_FIRST.load(Ordering::Relaxed) {
                // Nothing is turned on: the document's card shows what is to do, and activating is its button.
                let change = document_name(body.document).map(|document| {
                    let results = font_status(state, &wanted);
                    let fonts = wanted.iter().zip(&results).map(|(w, r)| status_report(w, r)).collect();
                    documents(state).check(&client, &document, fonts, now())
                });
                return (200, json!({ "results": [], "asked": true }), change.map(|c| Event::Document(Box::new(c))));
            }
            let before = body.auto.then(|| machine(state).activation().unwrap_or_default());
            let (results, siblings) = activate_asked(state, &Activator::SYSTEM, &wanted, scope, google);
            if let Some(before) = before {
                note_auto(state, &before);
            }
            let changed = siblings || results.iter().any(|r| r.status == "activated" || r.replaced.is_some());
            record_activated(state, &results, if body.auto { Use::Auto } else { Use::Activated }, &client);
            let fonts = results.iter().map(activation_report).collect();
            let change = documents(state).activated(&client, document_name(body.document).as_deref(), fonts, changed, now());
            (200, json!({ "results": results }), Some(Event::Document(Box::new(change))))
        }
        ("POST", "/v1/bridge/poll") => with_body(req, |client, body: PollRequest| {
            let commands = bridge::global().poll(Instant::now(), &client, body.document.as_deref(), &body.can);
            (200, json!({ "commands": commands }), None)
        }),
        ("POST", "/v1/bridge/result") => with_body(req, |client, body: OutcomeRequest| {
            let kind = match body.kind.as_str() {
                bridge::APPLY => bridge::APPLY,
                bridge::SELECTION => bridge::SELECTION,
                _ => return (400, error("Unknown command kind"), None),
            };
            let outcome = Outcome {
                client,
                id: Some(body.id),
                kind,
                ok: body.ok,
                error: body.error.map(|e| bridge::clip(&e, 300)),
                count: body.count,
                selection: body.selection.and_then(|s| s.clean(bridge::global())),
            };
            (200, json!({}), Some(Event::Bridge(Box::new(outcome))))
        }),
        ("POST", "/v1/bridge/selection") => with_body(req, |client, body: SelectionRequest| {
            let Some(selection) = body.selection.clean(bridge::global()) else {
                return (400, error("The selection has no text"), None);
            };
            let count = selection.count;
            let outcome = Outcome { client, id: None, kind: bridge::SELECTION, ok: true, error: None, count, selection: Some(selection) };
            (200, json!({}), Some(Event::Bridge(Box::new(outcome))))
        }),
        ("OPTIONS", _) => (403, error("Browser requests refused"), None),
        _ => (404, error("Unknown route"), None),
    }
}

fn documents(state: &AppState) -> std::sync::MutexGuard<'_, crate::documents::Documents> {
    state.documents.lock().unwrap_or_else(|p| p.into_inner())
}

/// Turns on the fonts of a document's card that are not yet (all of them when `names` is empty), in
/// the version the document asks for, then updates the report. Only what the report lists counts.
pub fn activate_for_document(
    state: &AppState,
    activator: &Activator,
    client: &str,
    document: Option<&str>,
    names: &[String],
    google: bool,
) -> Result<Change, String> {
    let report = documents(state)
        .reports()
        .into_iter()
        .find(|r| r.client == client && r.document.as_deref() == document)
        .ok_or("This document is not known any more")?;
    let wanted: Vec<Wanted> = report
        .fonts
        .iter()
        .filter(|f| if names.is_empty() { f.state != "available" && f.state != "activated" } else { names.contains(&f.name) })
        .map(|f| Wanted { name: f.name.clone(), version: f.wanted_version.clone(), ..Default::default() })
        .collect();
    if wanted.is_empty() {
        return Err("No font to activate".into());
    }
    let (results, siblings) = activate_asked(state, activator, &wanted, Scope::Temporary, google && ALLOW_GOOGLE.load(Ordering::Relaxed));
    let changed = siblings || results.iter().any(|r| r.status == "activated" || r.replaced.is_some());
    record_activated(state, &results, Use::Activated, client);
    let fonts = results.iter().map(activation_report).collect();
    Ok(documents(state).activated(client, document, fonts, changed, now()))
}

fn document_name(name: Option<String>) -> Option<String> {
    name.map(|n| bridge::clip(&n, 200)).filter(|n| !n.is_empty())
}

fn status_report(wanted: &Wanted, status: &FontStatus) -> DocumentFont {
    // A font the application has, or may keep to itself, is not reported missing.
    let in_app = wanted.installed == Some(true) || (wanted.installed.is_none() && wanted.app_lists && !status.in_library);
    let state = match (status.other_version, status.available || in_app, status.in_library) {
        (true, ..) => "otherVersion",
        (_, true, _) => "available",
        (_, _, true) => "inactive",
        _ => "missing",
    };
    DocumentFont {
        name: status.name.clone(),
        state,
        family: status.family.clone(),
        version: status.version.clone(),
        wanted_version: wanted.version.clone(),
        in_library: status.in_library,
        ..Default::default()
    }
}

fn activation_report(result: &FontResult) -> DocumentFont {
    let state = match result.status {
        "error" => "error",
        "missing" => "missing",
        _ if result.version_mismatch => "otherVersion",
        "activated" => "activated",
        _ if result.replaced.is_some() => "activated",
        _ => "available",
    };
    DocumentFont {
        name: result.name.clone(),
        state,
        family: result.family.clone(),
        version: result.version.clone(),
        wanted_version: result.wanted_version.clone(),
        replaced: result.replaced.clone(),
        source: result.source.or((state == "activated").then_some("library")),
        // Whatever is not missing from here came from a library or the system.
        in_library: result.family.is_some() && result.status != "missing",
        message: result.message.clone(),
    }
}

/// Reads a bridge request: it must name its client and carry a JSON body.
fn with_body<T: serde::de::DeserializeOwned>(
    req: &Request,
    handle: impl FnOnce(String, T) -> (u16, Value, Option<Event>),
) -> (u16, Value, Option<Event>) {
    let Some(client) = req.client.map(|c| bridge::clip(c, 60)).filter(|c| !c.is_empty()) else {
        return (403, error("Missing X-Typeshelf-Client header"), None);
    };
    match serde_json::from_str(req.body) {
        Ok(body) => handle(client, body),
        Err(e) => (400, error(&format!("Invalid JSON body: {e}")), None),
    }
}

/// Activates the font if need be, then asks the plugin to apply it. Returns the command's id.
pub fn apply_font(state: &AppState, client: &str, ps_name: &str) -> Result<u64, String> {
    // Nothing is activated for an application that cannot take the font.
    bridge::global().can(Instant::now(), client, bridge::APPLY)?;
    let result = activate_fonts(state, &[Wanted::named(ps_name)], Scope::Temporary, false).pop().ok_or("No font given")?;
    match result.status {
        "missing" => Err(format!("{ps_name} is not on this computer")),
        "error" => Err(result.message.unwrap_or_else(|| format!("{ps_name} could not be activated"))),
        _ => {
            let id = bridge::global().enqueue(Instant::now(), client, bridge::APPLY, Some(result.name.clone()))?;
            record_activated(state, &[FontResult { status: "activated", ..result }], Use::Applied, client);
            Ok(id)
        }
    }
}

/// Notes in the journal the fonts this request turned on (or switched version of) for `app`.
fn record_activated(state: &AppState, results: &[FontResult], kind: Use, app: &str) {
    let at = now();
    let events: Vec<UsageEvent> = results
        .iter()
        .filter(|r| r.status == "activated" || r.replaced.is_some())
        .map(|r| UsageEvent {
            ps_name: r.name.clone(),
            family: r.family.clone().unwrap_or_else(|| r.name.clone()),
            kind,
            app: app.to_string(),
            at,
        })
        .collect();
    crate::record_usage(state, &events);
}

/// The applications with a plugin, as the system names them: a font dropped on one of them is for its plugin.
const DESIGN_APPS: [&str; 15] = [
    "Photoshop",
    "Illustrator",
    "After Effects",
    "Premiere Pro",
    "InDesign",
    "InCopy",
    "Sketch",
    "Figma",
    "Pages",
    "Keynote",
    "Numbers",
    "Pixelmator Pro",
    "Word",
    "PowerPoint",
    "Excel",
];

/// `squash`, with the programs of After Effects ("AfterFX") and PowerPoint ("POWERPNT") under their applications' names.
fn app_key(name: &str) -> String {
    squash(name).replace("afterfx", "aftereffects").replace("powerpnt", "powerpoint")
}

/// The name of the connected plugin that belongs to the application `owner` ("Adobe Photoshop 2026").
fn plugin_of(owner: &str, connected: &[String]) -> Option<String> {
    let owner = app_key(owner);
    connected.iter().find(|name| owner.contains(&app_key(name))).cloned()
}

/// A font dropped where the pointer is, outside Typeshelf's window: the plugin of the application
/// under it applies it. `Ok(None)` when that is not a design application, so the drop is just
/// a drop somewhere else. Returns the plugin's name and the command's id.
pub fn drop_font(state: &AppState, owner: &str, ps_name: &str) -> Result<Option<(String, u64)>, String> {
    let connected: Vec<String> = bridge::global().connected(Instant::now()).into_iter().map(|a| a.name).collect();
    if let Some(client) = plugin_of(owner, &connected) {
        return apply_font(state, &client, ps_name).map(|id| Some((client, id)));
    }
    match DESIGN_APPS.iter().find(|name| app_key(owner).contains(&app_key(name))) {
        Some(name) if crate::hosts::HOSTS.iter().any(|h| h.name == *name) => {
            Err(format!("Turn on {name} in the Typeshelf settings, and open a document, to apply fonts to it"))
        }
        Some(name) => Err(format!("Open the Typeshelf panel in {name} to apply fonts to it")),
        None => Ok(None),
    }
}

/// The token Typeshelf gave the installed Figma plugin, compared without stopping at the first difference.
fn token_ok(given: Option<&str>) -> bool {
    let Some(expected) = DATA_DIR.get().and_then(|dir| crate::plugin_install::figma_token(dir)) else {
        return false;
    };
    let given = given.unwrap_or("");
    given.len() == expected.len() && given.bytes().zip(expected.bytes()).fold(0u8, |diff, (a, b)| diff | (a ^ b)) == 0
}

/// `/v1/figma/status`, `/v1/figma/fonts/status` and `/v1/figma/fonts/activate`: the usual routes,
/// reached from Figma's null-origin panel with the token. A preflight carries no token (browsers
/// never send custom headers on it), so it is answered for the null origin only; the request that
/// follows is what is authenticated.
fn route_figma(state: &AppState, req: &Request, rest: &str) -> (u16, Value, Option<Event>) {
    let null_origin = req.origin == Some("null");
    if req.method == "OPTIONS" {
        return if null_origin { (204, Value::Null, None) } else { (403, error("Browser requests refused"), None) };
    }
    if !token_ok(req.token) {
        return (401, error("Missing or wrong token: install the Figma plugin again from Typeshelf"), None);
    }
    let url = format!("/v1/{rest}");
    route(state, &Request { url: &url, ..*req })
}

/// "PlayfairDisplay-BoldItalic" → "playfairdisplay": compared with catalogue names without spaces.
fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase()
}

fn family_key(ps_name: &str) -> String {
    squash(ps_name.split('-').next().unwrap_or(ps_name))
}

/// Installed or active according to the OS, or found in the scanned font folders.
fn os_has(name: &str, system: &HashSet<&str>) -> bool {
    system.contains(name) || activation::font_available(name) == Some(true)
}

/// Whether this file is kept out as a web font, by its path or by the names of the fonts in it.
pub fn is_blocked_path(path: &str, library: &[Face]) -> bool {
    formats::blocking_web()
        && (formats::is_web_path(Path::new(path))
            || library.iter().any(|f| f.path == path && formats::is_web_name(&f.ps_name, &f.full_name)))
}

fn is_blocked_face(face: &Face) -> bool {
    formats::is_blocked(Path::new(&face.path), &face.ps_name, &face.full_name)
}

/// The faces whose files are here, from every known library. The open one comes first.
/// Web fonts (see `formats`) are left out when they are blocked.
fn library_faces(state: &AppState) -> Vec<Face> {
    library_faces_split(state).0
}

/// The usable faces, and the web fonts that are kept out.
fn library_faces_split(state: &AppState) -> (Vec<Face>, Vec<Face>) {
    let open = current(state);
    let mut faces = open.lock().faces().unwrap_or_default();
    faces.extend(manage::faces_elsewhere(&state.data_dir, &machine(state), &open.id).unwrap_or_default());
    // Each version a library keeps is a copy of its own, the default one first.
    let mut faces = every_copy(&faces);
    faces.retain(|f| Path::new(&f.path).exists());
    faces.into_iter().partition(|f| !is_blocked_face(f))
}

/// Everything here that carries a PostScript name.
struct Copies<'a> {
    /// In the fonts folders of the OS: always active, never touched.
    system: Vec<&'a Face>,
    /// Recorded in a library: Typeshelf turns them on and off.
    managed: Vec<&'a Face>,
}

/// Exact PostScript names first, whatever the case otherwise.
fn named<'a>(faces: &[&'a Face], name: &str) -> Vec<&'a Face> {
    let exact: Vec<&Face> = faces.iter().filter(|f| f.ps_name == name).copied().collect();
    if !exact.is_empty() {
        return exact;
    }
    faces.iter().filter(|f| f.ps_name.eq_ignore_ascii_case(name)).copied().collect()
}

fn copies<'a>(name: &str, library: &'a [Face], scan: &'a [Face]) -> Copies<'a> {
    let (mut system, managed): (Vec<&Face>, Vec<&Face>) =
        named(&library.iter().collect::<Vec<_>>(), name).into_iter().partition(|f| fonts::is_system_path(Path::new(&f.path)));
    for face in named(&scan.iter().collect::<Vec<_>>(), name) {
        // Linux links activated fonts into the user folder: those are not installed ones.
        if fonts::is_system_path(Path::new(&face.path)) && !system.iter().any(|f| f.path == face.path) {
            system.push(face);
        }
    }
    Copies { system, managed }
}

/// The copy to use: of the wanted version when there is one, already active when possible,
/// otherwise the first found.
fn pick_copy<'a>(copies: &[&'a Face], wanted: Option<&str>, active: impl Fn(&Face) -> bool) -> Option<&'a Face> {
    pick_copy_in(copies, wanted, active, formats::preferred())
}

fn pick_copy_in<'a>(
    copies: &[&'a Face],
    wanted: Option<&str>,
    active: impl Fn(&Face) -> bool,
    preference: formats::Preference,
) -> Option<&'a Face> {
    // The right version first; of those, the preferred format; then a copy already on.
    let score = |f: &Face| (versions::fit(wanted, f.version.as_deref()), formats::rank(Path::new(&f.path), preference), active(f));
    copies.iter().copied().reduce(|best, face| if score(face) > score(best) { face } else { best })
}

fn differs(wanted: Option<&str>, face: &Face) -> bool {
    versions::fit(wanted, face.version.as_deref()) == Fit::Different
}

fn scope_of(state: &AppState, path: &str) -> Scope {
    machine(state).scope_of(path).unwrap_or(Scope::None)
}

/// Read-only: which of these fonts can already be used, in which version, and which the library holds.
pub fn font_status(state: &AppState, wanted: &[Wanted]) -> Vec<FontStatus> {
    let scan = system_scan(state);
    let system: HashSet<&str> = scan.unique.iter().map(|f| f.ps_name.as_str()).collect();
    let library = library_faces(state);
    wanted
        .iter()
        .map(|Wanted { name, version, .. }| {
            let version = version.as_deref();
            let found = copies(name, &library, &scan.all);
            let active = |f: &Face| subsets::scope_of_face(state, &f.path, f.face_index) != Scope::None;
            let on: Vec<&Face> = found.managed.iter().copied().filter(|f| active(f)).collect();
            let in_use = pick_copy(&found.system, version, |_| true).or_else(|| pick_copy(&on, version, |_| true));
            let best = in_use.or_else(|| pick_copy(&found.managed, version, active));
            let other_version = in_use.is_some_and(|f| differs(version, f));
            let can_match = other_version
                && found.system.is_empty()
                && found.managed.iter().any(|f| versions::fit(version, f.version.as_deref()) == Fit::Exact);
            FontStatus {
                name: name.clone(),
                available: in_use.is_some() || os_has(name, &system),
                in_library: !found.managed.is_empty() || library.iter().any(|f| f.ps_name.eq_ignore_ascii_case(name)),
                version: best.and_then(|f| f.version.clone()),
                other_version,
                can_match,
                family: best.map(|f| f.family.clone()),
            }
        })
        .collect()
}

/// Remembers the files that are on now and were not before: a document turned them on.
fn note_auto(state: &AppState, before: &HashMap<String, Scope>) {
    let machine = machine(state);
    for path in machine.activation().unwrap_or_default().into_keys().filter(|p| !before.contains_key(p)) {
        if let Err(e) = machine.mark_auto(&path) {
            eprintln!("{e}");
        }
    }
}

pub(crate) fn activate_path(state: &AppState, system: &Activator, path: &str, scope: Scope) -> Result<(), String> {
    let machine = machine(state);
    let previous = machine.scope_of(path)?;
    if previous != scope {
        if previous != Scope::None {
            (system.off)(Path::new(path), previous)?;
        }
        if scope != Scope::None {
            (system.on)(Path::new(path), scope)?;
        }
    }
    machine.set_scope(path, scope)
}

/// The PostScript names a font file holds.
pub(crate) fn names_in(path: &str, library: &[Face]) -> BTreeSet<String> {
    let read = fonts::scan(Path::new(path), 0).unwrap_or_default();
    let recorded = library.iter().filter(|f| f.path == path).map(|f| f.ps_name.clone());
    read.into_iter().filter(|f| !f.family.starts_with('.')).map(|f| f.ps_name).chain(recorded).collect()
}

/// What to do for one font: the file to turn on, and the files of other versions to turn off.
struct Choice {
    result: FontResult,
    /// The file the font comes from, and which of its faces.
    path: Option<String>,
    face_index: u32,
    activate: bool,
    others: Vec<(String, Option<String>)>,
}

fn choose(state: &AppState, wanted: &Wanted, library: &[Face], scan: &[Face], system_names: &HashSet<&str>) -> Option<Choice> {
    let Wanted { name, version, .. } = wanted;
    let version = version.as_deref();
    let found = copies(name, library, scan);
    let active = |f: &Face| subsets::scope_of_face(state, &f.path, f.face_index) != Scope::None;
    // An installed copy is in use whatever Typeshelf does, unless the right one is already on.
    let managed_match =
        pick_copy(&found.managed, version, active).filter(|f| active(f) && versions::fit(version, f.version.as_deref()) == Fit::Exact);
    let installed = pick_copy(&found.system, version, |_| true).filter(|f| !differs(version, f) || managed_match.is_none());
    let face = installed.or_else(|| pick_copy(&found.managed, version, active));
    let Some(face) = face else {
        return os_has(name, system_names).then(|| Choice {
            result: FontResult { wanted_version: wanted.version.clone(), ..FontResult::new(name, "system") },
            path: None,
            face_index: 0,
            activate: false,
            others: Vec::new(),
        });
    };
    let status = match () {
        _ if installed.is_some() => "system",
        _ if active(face) => "active",
        _ => "activated",
    };
    let mismatch = differs(version, face);
    // Another version is only turned off for a copy that is surely the right one, or as good.
    // So is a copy of the same version in a format that is not the preferred one.
    let preference = formats::preferred();
    let rank = |f: &Face| formats::rank(Path::new(&f.path), preference);
    let others = match () {
        _ if mismatch => Vec::new(),
        _ => found
            .managed
            .iter()
            .filter(|f| f.path != face.path && active(f))
            .filter(|f| (version.is_some() && differs(version, f)) || (preference != formats::Preference::Any && rank(f) < rank(face)))
            .map(|f| (f.path.clone(), f.version.clone()))
            .collect(),
    };
    let message = mismatch.then(|| {
        let (asked, got) = (version.and_then(versions::key).unwrap_or_default(), face.version.as_deref().and_then(versions::key));
        format!("The document uses version {asked}, this is version {}", got.unwrap_or_default())
    });
    Some(Choice {
        result: FontResult {
            family: Some(face.family.clone()),
            source: (status == "activated").then_some("library"),
            version: face.version.clone(),
            wanted_version: wanted.version.clone(),
            version_mismatch: mismatch,
            message,
            ..FontResult::new(name, status)
        },
        path: Some(face.path.clone()),
        face_index: face.face_index,
        activate: status == "activated",
        others,
    })
}

/// Turns off the other versions of a font, when nothing else would be lost with them. Returns
/// what was turned off, with its scope.
fn turn_off_others(
    state: &AppState,
    system: &Activator,
    choice: &Choice,
    library: &[Face],
    chosen: &BTreeSet<String>,
) -> Result<Vec<(String, Scope)>, String> {
    let Some(path) = &choice.path else { return Ok(Vec::new()) };
    let mut done = Vec::new();
    let names = names_in(path, library);
    for (other, _) in &choice.others {
        // The file, and the styles of it that are on by themselves (collections).
        let mut files = vec![other.clone()];
        files.extend(machine(state).extracted_of(other)?.into_iter().map(|(file, _)| file));
        for file in files {
            let scope = scope_of(state, &file);
            // A collection may also hold styles the new file does not have.
            if scope == Scope::None || chosen.contains(other) || !names_in(&file, library).is_subset(&names) {
                continue;
            }
            activate_path(state, system, &file, Scope::None)?;
            done.push((file, scope));
        }
    }
    Ok(done)
}

/// Resolves each font: installed on the system, already active, activated from the library (in
/// the version asked when it is there, in place of another one Typeshelf had turned on), or
/// downloaded from Google Fonts when the family is in the catalogue.
pub fn activate_fonts(state: &AppState, fonts: &[Wanted], scope: Scope, google: bool) -> Vec<FontResult> {
    activate_with(state, &Activator::SYSTEM, fonts, scope, google)
}

/// Adds, for each font found in a library, the other styles of its family.
fn with_family(state: &AppState, fonts: &[Wanted]) -> Vec<Wanted> {
    let library = library_faces(state);
    let mut out = fonts.to_vec();
    for font in fonts {
        let Some(family) = library.iter().find(|f| f.ps_name.eq_ignore_ascii_case(font.name.trim())).map(|f| f.family.to_lowercase())
        else {
            continue;
        };
        for face in library.iter().filter(|f| f.family.to_lowercase() == family) {
            if !out.iter().any(|w| w.name.trim().eq_ignore_ascii_case(&face.ps_name)) {
                out.push(Wanted::named(&face.ps_name));
            }
        }
    }
    out
}

/// Like `activate_with`, but each font found in a library brings the other styles of its family.
/// Only the fonts asked for are answered; the flag tells that a sibling was turned on.
fn activate_family(state: &AppState, activator: &Activator, fonts: &[Wanted], scope: Scope, google: bool) -> (Vec<FontResult>, bool) {
    let asked: HashSet<String> = fonts.iter().map(|f| f.name.trim().to_lowercase()).collect();
    let mut results = activate_with(state, activator, &with_family(state, fonts), scope, google);
    let siblings = results.iter().any(|r| !asked.contains(&r.name.to_lowercase()) && (r.status == "activated" || r.replaced.is_some()));
    results.retain(|r| asked.contains(&r.name.to_lowercase()));
    (results, siblings)
}

/// What a request of a plugin or of a card does: the family comes along when the setting says so.
fn activate_asked(state: &AppState, activator: &Activator, fonts: &[Wanted], scope: Scope, google: bool) -> (Vec<FontResult>, bool) {
    if ALLOW_FAMILY.load(Ordering::Relaxed) {
        activate_family(state, activator, fonts, scope, google)
    } else {
        (activate_with(state, activator, fonts, scope, google), false)
    }
}

fn activate_with(state: &AppState, activator: &Activator, fonts: &[Wanted], scope: Scope, google: bool) -> Vec<FontResult> {
    let mut wanted: Vec<Wanted> = Vec::new();
    for font in fonts {
        let name = font.name.trim();
        if !name.is_empty() && !wanted.iter().any(|w| w.name == name) {
            wanted.push(Wanted { name: name.to_string(), ..font.clone() });
        }
    }
    let scan = system_scan(state);
    let system: HashSet<&str> = scan.unique.iter().map(|f| f.ps_name.as_str()).collect();
    let mut results: BTreeMap<String, FontResult> = BTreeMap::new();
    let mut missing: Vec<String> = Vec::new();

    let (library, web) = library_faces_split(state);
    let mut choices: Vec<Choice> = Vec::new();
    for font in &wanted {
        match choose(state, font, &library, &scan.all, &system) {
            Some(choice) => choices.push(choice),
            None => missing.push(font.name.clone()),
        }
    }
    let chosen: BTreeSet<String> = choices.iter().filter_map(|c| c.path.clone()).collect();
    // The styles of each file that are asked for: some of a collection come without the others.
    let mut asked: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for choice in choices.iter().filter(|c| c.result.status != "system") {
        if let Some(path) = &choice.path {
            asked.entry(path.clone()).or_default().insert(choice.face_index);
        }
    }

    // One file may answer several fonts: it is turned on once, with the strongest scope asked.
    let mut done: BTreeMap<String, Result<(), String>> = BTreeMap::new();
    for choice in &mut choices {
        let outcome = turn_off_others(state, activator, choice, &library, &chosen).and_then(|off| {
            if let Some((path, _)) = off.first() {
                let version = choice.others.iter().find(|(p, _)| p == path).and_then(|(_, v)| v.clone());
                choice.result.replaced = version.or_else(|| Some(String::new()));
            }
            let Some(path) = choice.path.clone().filter(|_| choice.result.status != "system") else { return Ok(()) };
            // What was permanent stays permanent.
            let kept = off.iter().any(|(_, s)| *s == Scope::Persistent);
            let scope = if kept { Scope::Persistent } else { scope };
            let file = match choice.activate || kept {
                true => subsets::plan(state, &path, &asked[&path]).map(|plan| {
                    let file = plan.get(&choice.face_index).cloned().unwrap_or_else(|| path.clone());
                    // Every style is asked for: what was on one by one gives way to the file.
                    let _ = (file == path).then(|| subsets::turn_off(state, activator, &path, None));
                    file
                }),
                false => Ok(path.clone()),
            };
            let outcome = file.and_then(|file| match done.get(&file) {
                Some(outcome) if !kept => outcome.clone(),
                _ if choice.activate || kept => {
                    let outcome = activate_path(state, activator, &file, scope);
                    done.insert(file, outcome.clone());
                    outcome
                }
                _ => Ok(()),
            });
            if outcome.is_err() {
                for (other, scope) in &off {
                    let _ = activate_path(state, activator, other, *scope);
                }
            }
            outcome
        });
        let mut result = choice.result.clone();
        if let Err(e) = outcome {
            (result.status, result.source, result.replaced, result.message) = ("error", None, None, Some(e));
        }
        results.insert(result.name.clone(), result);
    }

    if google && !missing.is_empty() {
        let asked = wanted.iter().filter_map(|w| Some((w.name.clone(), w.version.clone()?))).collect();
        missing = fetch_from_google(state, missing, &asked, scope, &mut results);
    }
    for name in missing {
        // A copy exists but is a web font: say why it was not activated.
        let blocked = web.iter().any(|f| f.ps_name.eq_ignore_ascii_case(&name));
        results.entry(name.clone()).or_insert_with(|| FontResult {
            message: blocked.then(|| format!("The only copy {}", formats::BLOCKED_MESSAGE)),
            ..FontResult::new(&name, "missing")
        });
    }
    activation::finish_batch();
    wanted
        .iter()
        .filter_map(|w| {
            let mut result = results.remove(&w.name)?;
            result.wanted_version = w.version.clone();
            Some(result)
        })
        .collect()
}

/// Downloads the Google families that match missing names; returns the names still missing.
fn fetch_from_google(
    state: &AppState,
    missing: Vec<String>,
    asked: &BTreeMap<String, String>,
    scope: Scope,
    results: &mut BTreeMap<String, FontResult>,
) -> Vec<String> {
    let Ok(catalog) = google::catalog(&google_cache(state), false, now()) else {
        return missing;
    };
    // Downloads go into the open library.
    if current(state).lock().read_only() {
        for name in &missing {
            let message = Some("This library is view-only".into());
            results.insert(name.clone(), FontResult { message, ..FontResult::new(name, "error") });
        }
        return Vec::new();
    }
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut still = Vec::new();
    for name in missing {
        let key = family_key(&name);
        match catalog.families.iter().find(|f| squash(&f.family) == key && !key.is_empty()) {
            Some(f) => groups.entry(f.family.clone()).or_default().push(name),
            None => still.push(name),
        }
    }
    for (family, names) in groups {
        let entry = catalog.families.iter().find(|f| f.family == family).expect("family from the catalog");
        let fetched = google::download(entry, &current(state).fonts_dir().join("Google Fonts")).and_then(|files| {
            let paths: Vec<String> = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            import_blocking(state, paths.clone(), false)?;
            Ok(paths)
        });
        let paths = match fetched {
            Ok(p) => p,
            Err(e) => {
                for name in names {
                    results.insert(
                        name.clone(),
                        FontResult { family: Some(family.clone()), message: Some(e.clone()), ..FontResult::new(&name, "error") },
                    );
                }
                continue;
            }
        };
        let errors: Vec<String> = paths.iter().filter_map(|p| activate_path(state, &Activator::SYSTEM, p, scope).err()).collect();
        let library = every_copy(&current(state).lock().faces().unwrap_or_default());
        let known: BTreeSet<&str> = library.iter().filter(|f| paths.contains(&f.path)).map(|f| f.ps_name.as_str()).collect();
        let version_of = |name: &str| {
            library.iter().find(|f| paths.contains(&f.path) && f.ps_name.eq_ignore_ascii_case(name)).and_then(|f| f.version.clone())
        };
        for name in names {
            let found = known.contains(name.as_str()) || known.iter().any(|k| k.eq_ignore_ascii_case(&name));
            let result = if !errors.is_empty() {
                FontResult { family: Some(family.clone()), message: Some(errors.join("; ")), ..FontResult::new(&name, "error") }
            } else if found {
                let version = version_of(&name);
                let wanted = asked.get(&name).map(String::as_str);
                FontResult {
                    version_mismatch: versions::fit(wanted, version.as_deref()) == Fit::Different,
                    version,
                    family: Some(family.clone()),
                    source: Some("google"),
                    ..FontResult::new(&name, "activated")
                }
            } else {
                FontResult {
                    family: Some(family.clone()),
                    message: Some(format!("{family} was downloaded and activated, but it has no such style")),
                    ..FontResult::new(&name, "missing")
                }
            };
            results.insert(name, result);
        }
    }
    still
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_state() -> AppState {
        AppState::for_tests(&std::env::temp_dir().join(format!("typeshelf-api-{}", uuid::Uuid::new_v4())))
    }

    fn req<'a>(method: &'a str, url: &'a str, body: &'a str) -> Request<'a> {
        Request { method, url, host: Some("127.0.0.1:47391"), origin: None, client: Some("Test"), token: None, body }
    }

    const FIGMA_TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

    /// Points the API at a data folder holding a Figma token (once for the whole test run).
    fn with_figma_token() {
        DATA_DIR.get_or_init(|| {
            let dir = std::env::temp_dir().join(format!("typeshelf-figma-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("figma-token"), FIGMA_TOKEN).unwrap();
            dir
        });
    }

    fn change(event: Option<Event>) -> Change {
        match event {
            Some(Event::Document(change)) => *change,
            other => panic!("not a document: {other:?}"),
        }
    }

    fn figma<'a>(method: &'a str, url: &'a str, body: &'a str) -> Request<'a> {
        Request { origin: Some("null"), token: Some(FIGMA_TOKEN), client: Some("Figma"), ..req(method, url, body) }
    }

    #[test]
    fn a_drop_goes_to_the_plugin_of_the_app_under_the_pointer() {
        let connected: Vec<String> = ["Photoshop", "After Effects", "Figma"].map(String::from).into();
        let of = |owner: &str| plugin_of(owner, &connected);
        assert_eq!(of("Adobe Photoshop 2026").as_deref(), Some("Photoshop"));
        assert_eq!(of("Adobe After Effects 2026").as_deref(), Some("After Effects"));
        // Windows names the program, not the application.
        assert_eq!(of("AfterFX").as_deref(), Some("After Effects"));
        assert_eq!(of("Figma").as_deref(), Some("Figma"));
        assert_eq!(of("Adobe Illustrator 2026"), None);
        assert_eq!(of("Finder"), None);

        // A design application without its panel open is told so; anything else is not a drop on a canvas.
        let state = temp_state();
        assert!(drop_font(&state, "Adobe InDesign 2026", "Arial-BoldMT").unwrap_err().contains("InDesign"));
        assert!(drop_font(&state, "Adobe InCopy 2026", "Arial-BoldMT").unwrap_err().contains("InCopy"));
        assert!(drop_font(&state, "Adobe Premiere Pro 2026", "Arial-BoldMT").unwrap_err().contains("Premiere Pro"));
        assert_eq!(drop_font(&state, "Safari", "Arial-BoldMT"), Ok(None));
    }

    #[test]
    fn journals_the_fonts_turned_on_for_an_app() {
        let state = temp_state();
        let result = |name: &str, status, replaced: Option<&str>| FontResult {
            name: name.into(),
            status,
            version: None,
            wanted_version: None,
            version_mismatch: false,
            replaced: replaced.map(String::from),
            family: Some("Fam".into()),
            source: None,
            message: None,
        };
        let results =
            [result("A", "activated", None), result("B", "active", None), result("C", "active", Some("1.0")), result("D", "missing", None)];
        record_activated(&state, &results, Use::Auto, "Photoshop");
        record_activated(&state, &results[..1], Use::Activated, "Photoshop");

        let recent = machine(&state).recent_usage(0).unwrap();
        // B was on already, D is missing: neither was turned on.
        assert_eq!(recent.iter().map(|r| r.ps_name.as_str()).collect::<std::collections::BTreeSet<_>>(), ["A", "C"].into());
        assert_eq!(machine(&state).auto_count(0).unwrap().events, 2);
        assert!(recent.iter().all(|r| r.app == "Photoshop"));
    }

    #[test]
    fn figma_needs_its_token_and_a_null_origin_preflight() {
        with_figma_token();
        let state = temp_state();
        // The preflight has no token: it is answered for the null origin only.
        assert_eq!(route(&state, &Request { token: None, ..figma("OPTIONS", "/v1/figma/fonts/status", "") }).0, 204);
        assert_eq!(
            route(&state, &Request { origin: Some("https://evil.example"), ..figma("OPTIONS", "/v1/figma/fonts/status", "") }).0,
            403
        );
        assert_eq!(route(&state, &Request { origin: None, ..figma("OPTIONS", "/v1/figma/fonts/status", "") }).0, 403);
        // The request itself is authenticated by the token.
        assert_eq!(route(&state, &figma("GET", "/v1/figma/status", "")).0, 200);
        assert_eq!(route(&state, &Request { token: None, ..figma("GET", "/v1/figma/status", "") }).0, 401);
        assert_eq!(route(&state, &Request { token: Some("wrong"), ..figma("GET", "/v1/figma/status", "") }).0, 401);
        assert_eq!(route(&state, &Request { token: Some(&FIGMA_TOKEN[1..]), ..figma("GET", "/v1/figma/status", "") }).0, 401);
        // A web page cannot pass for Figma, token or not; nor can another host name.
        assert_eq!(route(&state, &Request { origin: Some("https://evil.example"), ..figma("GET", "/v1/figma/status", "") }).0, 403);
        assert_eq!(route(&state, &Request { host: Some("evil.example:47391"), ..figma("GET", "/v1/figma/status", "") }).0, 403);
        // The usual routes still refuse OPTIONS, with or without a token.
        assert_eq!(route(&state, &figma("OPTIONS", "/v1/fonts/activate", "")).0, 403);
        // Fonts go through the same handlers as the other plugins.
        let body = json!({ "fonts": ["Nonexistent-Font-123"], "google": false }).to_string();
        let (code, value, event) = route(&state, &figma("POST", "/v1/figma/fonts/activate", &body));
        assert_eq!(code, 200);
        assert_eq!(value["results"][0]["status"], "missing");
        assert_eq!(change(event).report.client, "Figma");
        assert_eq!(route(&state, &figma("POST", "/v1/figma/fonts/status", &body)).0, 200);
        assert_eq!(route(&state, &figma("GET", "/v1/figma/nope", "")).0, 404);
    }

    #[test]
    fn refuses_web_pages_and_foreign_hosts() {
        let state = temp_state();
        assert_eq!(route(&state, &req("GET", "/v1/status", "")).0, 200);
        assert_eq!(route(&state, &Request { host: Some("localhost:47391"), ..req("GET", "/v1/status", "") }).0, 200);
        assert_eq!(route(&state, &Request { host: Some("[::1]:47391"), ..req("GET", "/v1/status", "") }).0, 200);
        assert_eq!(route(&state, &Request { host: Some("evil.example:47391"), ..req("GET", "/v1/status", "") }).0, 403);
        assert_eq!(route(&state, &Request { host: None, ..req("GET", "/v1/status", "") }).0, 403);
        assert_eq!(route(&state, &Request { origin: Some("https://evil.example"), ..req("GET", "/v1/status", "") }).0, 403);
        assert_eq!(route(&state, &req("OPTIONS", "/v1/fonts/activate", "")).0, 403);
        let body = r#"{"fonts":["X"],"google":false}"#;
        assert_eq!(route(&state, &Request { client: None, ..req("POST", "/v1/fonts/activate", body) }).0, 403);
        assert_eq!(route(&state, &req("POST", "/v1/fonts/activate", "{")).0, 400);
        assert_eq!(route(&state, &req("GET", "/nope", "")).0, 404);
    }

    #[test]
    fn remembers_what_a_document_turned_on_by_itself() {
        let state = temp_state();
        let path = std::env::temp_dir().join(format!("typeshelf-auto-{}.ttf", uuid::Uuid::new_v4())).to_string_lossy().into_owned();
        // Turned on by hand: not on the list. Turned on while a document opens: on it.
        machine(&state).set_scope(&path, Scope::Persistent).unwrap();
        note_auto(&state, &HashMap::from([(path.clone(), Scope::Persistent)]));
        assert!(machine(&state).auto_activated().unwrap().is_empty());
        note_auto(&state, &HashMap::new());
        assert_eq!(machine(&state).auto_activated().unwrap(), vec![path.clone()]);
        // Turned off: forgotten, even if it is turned on again by hand.
        machine(&state).set_scope(&path, Scope::None).unwrap();
        machine(&state).set_scope(&path, Scope::Temporary).unwrap();
        assert!(machine(&state).auto_activated().unwrap().is_empty());
    }

    #[test]
    fn holds_back_what_a_plugin_does_on_its_own_when_asked_to() {
        let state = temp_state();
        let body =
            |auto: bool| json!({ "fonts": ["Nonexistent-Font-123"], "document": "Poster.psd", "google": false, "auto": auto }).to_string();
        ASK_FIRST.store(true, Ordering::Relaxed);
        // Only requests with `auto` are held: the answer says so, and the card gets the font.
        let (_, held, event) = route(&state, &req("POST", "/v1/fonts/activate", &body(true)));
        let (_, clicked, _) = route(&state, &req("POST", "/v1/fonts/activate", &body(false)));
        ASK_FIRST.store(false, Ordering::Relaxed);
        assert_eq!((held["asked"].as_bool(), held["results"].as_array().map(Vec::len)), (Some(true), Some(0)));
        let change = change(event);
        assert_eq!(
            (change.report.fonts[0].name.as_str(), change.report.fonts[0].state, change.activated),
            ("Nonexistent-Font-123", "missing", false)
        );
        assert_eq!((clicked["asked"].as_bool(), clicked["results"][0]["status"].as_str()), (None, Some("missing")));
    }

    #[test]
    fn reports_system_and_missing_fonts() {
        let state = temp_state();
        let installed = system_scan(&state).unique.first().map(|f| f.ps_name.clone());
        let mut fonts = vec!["Nonexistent-Font-123".to_string(), "Nonexistent-Font-123".to_string()];
        fonts.extend(installed.clone());
        let body = json!({ "fonts": fonts, "google": false }).to_string();
        let (code, value, event) = route(&state, &req("POST", "/v1/fonts/activate", &body));
        assert_eq!(code, 200);
        let results = value["results"].as_array().unwrap();
        assert_eq!(results.len(), 1 + usize::from(installed.is_some()), "duplicates removed");
        assert_eq!(results[0]["status"], "missing");
        if installed.is_some() {
            assert_eq!(results[1]["status"], "system");
        }
        let change = change(event);
        assert!(change.open && !change.activated);
        assert_eq!((change.report.fonts[0].name.as_str(), change.report.fonts[0].state), ("Nonexistent-Font-123", "missing"));
    }

    #[test]
    fn status_tells_installed_from_unknown_fonts() {
        let state = temp_state();
        let installed = system_scan(&state).unique.first().map(|f| f.ps_name.clone()).expect("at least one system font");
        let body = json!({ "fonts": [installed, "Nonexistent-Font-123"] }).to_string();
        let (code, value, activity) = route(&state, &req("POST", "/v1/fonts/status", &body));
        assert_eq!(code, 200);
        assert!(activity.is_none(), "read-only");
        assert_eq!(value["results"][0]["available"], true);
        assert_eq!(value["results"][1]["available"], false);
        assert_eq!(value["results"][1]["inLibrary"], false);
        assert_eq!(route(&state, &Request { client: None, ..req("POST", "/v1/fonts/status", &body) }).0, 403);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn core_text_knows_installed_fonts() {
        assert_eq!(activation::font_available("Helvetica"), Some(true));
        assert_eq!(activation::font_available("Nonexistent-Font-123"), Some(false));
    }

    #[test]
    fn guesses_google_family_from_postscript_name() {
        assert_eq!(family_key("PlayfairDisplay-BoldItalic"), squash("Playfair Display"));
        assert_eq!(family_key("Inter"), "inter");
    }

    #[test]
    fn plugins_poll_for_commands_and_report_back() {
        let state = temp_state();
        // The bridge is shared by every test: this name is only used here.
        let client = "Bridge route test";
        let named = |url, body| Request { client: Some(client), ..req("POST", url, body) };
        let poll = r#"{"document":"poster.psd","can":["apply"]}"#;

        for url in ["/v1/bridge/poll", "/v1/bridge/result", "/v1/bridge/selection"] {
            assert_eq!(route(&state, &Request { client: None, ..req("POST", url, "{}") }).0, 403);
            assert_eq!(route(&state, &named(url, "{")).0, 400);
        }
        assert!(apply_font(&state, client, "Helvetica").is_err(), "not connected yet");
        assert_eq!(route(&state, &named("/v1/bridge/poll", poll)).1["commands"], json!([]));
        assert!(apply_font(&state, client, "Nonexistent-Font-123").is_err());

        let installed = system_scan(&state).unique.first().map(|f| f.ps_name.clone()).expect("at least one system font");
        let id = apply_font(&state, client, &installed).unwrap();
        let commands = route(&state, &named("/v1/bridge/poll", poll)).1["commands"].clone();
        assert_eq!(commands, json!([{ "id": id, "kind": "apply", "font": installed }]));

        let done = json!({ "id": id, "kind": "apply", "ok": true, "count": 2 }).to_string();
        match route(&state, &named("/v1/bridge/result", &done)) {
            (200, _, Some(Event::Bridge(o))) => assert_eq!((o.id, o.ok, o.count, o.client.as_str()), (Some(id), true, 2, client)),
            other => panic!("unexpected {other:?}"),
        }
        let unknown = json!({ "id": id, "kind": "delete", "ok": true }).to_string();
        assert_eq!(route(&state, &named("/v1/bridge/result", &unknown)).0, 400);

        match route(&state, &named("/v1/bridge/selection", r##"{"selection":{"text":"Summer","color":"#ffcc00","count":1}}"##)) {
            (200, _, Some(Event::Bridge(o))) => assert_eq!((o.id, o.selection.unwrap().text.as_str()), (None, "Summer")),
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(route(&state, &named("/v1/bridge/selection", r#"{"selection":{"text":""}}"#)).0, 400);
    }

    #[test]
    fn only_selections_may_be_large() {
        assert_eq!(body_limit("/v1/fonts/status"), MAX_BODY);
        assert_eq!(body_limit("/v1/bridge/poll"), MAX_BODY);
        assert_eq!(body_limit("/v1/bridge/selection"), MAX_SELECTION_BODY);
        assert_eq!(body_limit("/v1/bridge/result"), MAX_SELECTION_BODY);
    }

    #[test]
    fn serves_the_picture_a_plugin_sent() {
        let state = temp_state();
        // A PNG signature is enough: nothing here decodes the picture.
        let body = r#"{"selection":{"text":"Summer","frame":{"x":1,"y":2,"width":30,"height":8},
            "artboard":{"width":80,"height":60},"backdrop":{"image":"iVBORw0KGgo="}}}"#;
        let request = Request { client: Some("Backdrop route test"), ..req("POST", "/v1/bridge/selection", body) };
        let Some(Event::Bridge(outcome)) = route(&state, &request).2 else {
            panic!("no outcome");
        };
        let id = outcome.selection.unwrap().backdrop.unwrap().id;
        assert_eq!(bridge::global().backdrop(id), Some((b"\x89PNG\r\n\x1a\n".to_vec(), "image/png")));
    }

    #[test]
    fn menu_names_are_resolved_to_postscript_names() {
        let at = |ps: &str, family: &str, full: &str, weight: u16, italic: bool| Face {
            family: family.into(),
            full_name: full.into(),
            weight,
            italic,
            ..face(Path::new("/f.ttf"), ps, "1.0")
        };
        let faces = vec![
            at("Georgia-Italic", "Georgia", "Georgia Italic", 400, true),
            at("Georgia-Bold", "Georgia", "Georgia Bold", 700, false),
            at("Georgia", "Georgia", "Georgia", 400, false),
        ];
        assert_eq!(resolve_listed_one(&faces, "Georgia"), "Georgia");
        assert_eq!(resolve_listed_one(&faces, "georgia bold"), "Georgia-Bold");
        assert_eq!(resolve_listed_one(&faces, "Georgia-Italic"), "Georgia-Italic");
        assert_eq!(resolve_listed_one(&faces, "Unknown Sans"), "Unknown Sans");
        let family_only = &faces[..2];
        assert_eq!(resolve_listed_one(family_only, "GEORGIA"), "Georgia-Bold");
    }

    fn face(path: &Path, ps_name: &str, version: &str) -> Face {
        serde_json::from_value(json!({
            "id": path, "path": path, "faceIndex": 0, "psName": ps_name, "family": "Typeshelf Versions",
            "style": "Regular", "fullName": "Typeshelf Versions", "weight": 400, "width": 5, "italic": false, "mono": false,
            "classification": "sans", "version": version, "designer": null, "manufacturer": null, "license": null,
            "copyright": null, "glyphCount": 1, "variable": false, "features": [], "starred": false, "addedAt": 0,
            "available": true, "importedOn": null
        }))
        .unwrap()
    }

    /// Versions 1 and 2 of one font. A library holds one copy per name: they are in two.
    #[test]
    fn the_preferred_format_breaks_ties_between_copies_of_a_version() {
        use formats::Preference::{Any, OpenType, TrueType};
        let (ttf, otf) = (face(Path::new("/f/A.ttf"), "A-Regular", "1.0"), face(Path::new("/f/A.otf"), "A-Regular", "1.0"));
        let old = face(Path::new("/f/Old.otf"), "A-Regular", "0.5");
        let copies = [&ttf, &old, &otf];
        let pick = |wanted, on: &str, pref| pick_copy_in(&copies, wanted, |f| f.path == on, pref).unwrap().path.clone();
        assert_eq!(pick(Some("1.0"), "", OpenType), "/f/A.otf");
        assert_eq!(pick(Some("1.0"), "", TrueType), "/f/A.ttf");
        assert_eq!(pick(Some("1.0"), "", Any), "/f/A.ttf", "first found without a preference");
        // The version still comes first, then the format, then a copy already on.
        assert_eq!(pick(Some("0.5"), "", TrueType), "/f/Old.otf");
        assert_eq!(pick(Some("1.0"), "/f/A.ttf", OpenType), "/f/A.otf", "the preferred format wins over an active copy");
        assert_eq!(pick(Some("1.0"), "/f/A.ttf", Any), "/f/A.ttf");
    }

    #[test]
    fn web_fonts_are_kept_out_by_path_or_by_name() {
        let cache = face(Path::new("/u/Library/Caches/Google/Chrome/Default/f.ttf"), "A-Regular", "1.0");
        let subset = face(Path::new("/u/Fonts/A.ttf"), "A-Webfont", "1.0");
        let fine = face(Path::new("/u/Fonts/B.ttf"), "B-Regular", "1.0");
        let library = [cache.clone(), subset.clone(), fine.clone()];
        assert!(is_blocked_path(&cache.path, &library));
        assert!(is_blocked_path(&subset.path, &library));
        assert!(!is_blocked_path(&fine.path, &library));
    }

    fn two_versions(ps_name: &str) -> (AppState, [String; 2]) {
        two_copies(ps_name, [("Version 1.000", "v1.ttf"), ("Version 2.000;PS 2.0", "v2.ttf")])
    }

    /// Two copies of one font, each in a library of its own.
    fn two_copies(ps_name: &str, copies: [(&str, &str); 2]) -> (AppState, [String; 2]) {
        let data = std::env::temp_dir().join(format!("typeshelf-api-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let add = |(version, file): (&str, &str)| {
            let path = current(&state).fonts_dir().join(file);
            std::fs::write(&path, b"font").unwrap();
            current(&state).lock().add_faces(&[face(&path, ps_name, version)]).unwrap();
            path.to_string_lossy().into_owned()
        };
        let first = add(copies[0]);
        crate::libraries::create(&state, data.join("Other")).unwrap();
        let second = add(copies[1]);
        (state, [first, second])
    }

    fn wanted(name: &str, version: &str) -> Wanted {
        Wanted { version: Some(version.into()), ..Wanted::named(name) }
    }

    /// Nothing is registered with the system.
    const NOTHING: Activator = Activator { on: &|_, _| Ok(()), off: &|_, _| Ok(()) };

    #[test]
    fn a_font_in_a_collection_comes_without_the_rest_of_it() {
        let state = temp_state();
        let path = current(&state).fonts_dir().join("Typeshelf.ttc");
        std::fs::write(&path, crate::subsets::tests::collection(3)).unwrap();
        let faces: Vec<Face> = (0..3)
            .map(|i| Face { face_index: i, id: format!("c{i}"), ..face(&path, &format!("TypeshelfCollection-{i}"), "1.0") })
            .collect();
        current(&state).lock().add_faces(&faces).unwrap();
        let path = path.to_string_lossy().into_owned();
        let on = |names: &[&str]| {
            let wanted: Vec<Wanted> = names.iter().map(|n| Wanted::named(n)).collect();
            activate_with(&state, &NOTHING, &wanted, Scope::Temporary, false)
        };

        let results = on(&["TypeshelfCollection-1"]);
        assert_eq!(results[0].status, "activated");
        assert_eq!(scope_of(&state, &path), Scope::None, "not the whole file");
        let scopes = |s: &AppState| [0, 1, 2].map(|i| subsets::scope_of_face(s, &path, i));
        assert_eq!(scopes(&state), [Scope::None, Scope::Temporary, Scope::None]);
        // The style is known to be on.
        assert_eq!(on(&["TypeshelfCollection-1"])[0].status, "active");
        assert!(font_status(&state, &[Wanted::named("TypeshelfCollection-1")])[0].available);

        // All of them: the file itself replaces the single ones.
        on(&["TypeshelfCollection-0", "TypeshelfCollection-1", "TypeshelfCollection-2"]);
        assert_eq!(scope_of(&state, &path), Scope::Temporary);
        assert!(machine(&state).activation().unwrap().keys().all(|k| *k == path));
    }

    #[test]
    fn picks_the_right_version_then_the_active_copy() {
        let (a, b, c) = (face(Path::new("/a"), "X", "1.0"), face(Path::new("/b"), "X", "2.0"), face(Path::new("/c"), "X", "2.0"));
        let copies = [&a, &b, &c];
        let pick = |version, on: &str| pick_copy(&copies, version, |f| f.path == on).unwrap().path.clone();
        assert_eq!(pick(Some("2"), ""), "/b");
        assert_eq!(pick(Some("2"), "/c"), "/c");
        assert_eq!(pick(Some("2"), "/a"), "/b", "the version counts before being active");
        assert_eq!(pick(None, "/c"), "/c");
        assert_eq!(pick(None, ""), "/a");
        assert_eq!(pick(Some("3"), "/b"), "/b");
    }

    #[test]
    fn activates_the_version_the_document_uses_in_place_of_another() {
        let name = "TypeshelfVersions-Regular";
        let (state, [v1, v2]) = two_versions(name);
        let on = |fonts: &[Wanted]| activate_with(&state, &NOTHING, fonts, Scope::Temporary, false).remove(0);

        let first = on(&[wanted(name, "1.0")]);
        assert_eq!((first.status, first.version_mismatch, scope_of(&state, &v1)), ("activated", false, Scope::Temporary));
        // Without a version, the copy that is on stays the only one.
        assert_eq!(on(&[Wanted::named(name)]).status, "active");
        assert_eq!(scope_of(&state, &v2), Scope::None);

        let status = font_status(&state, &[wanted(name, "2.0")]).remove(0);
        assert!(status.other_version && status.can_match && status.available);

        let second = on(&[wanted(name, "2.0")]);
        assert_eq!((second.status, second.replaced.as_deref()), ("activated", Some("Version 1.000")));
        assert_eq!((scope_of(&state, &v1), scope_of(&state, &v2)), (Scope::None, Scope::Temporary));

        // No copy of that version: what is on stays, and the difference is told.
        let other = on(&[wanted(name, "3.0")]);
        assert_eq!((other.status, other.version_mismatch, other.replaced), ("active", true, None));
        assert!(other.message.unwrap().contains("version 3"));
        assert_eq!(scope_of(&state, &v2), Scope::Temporary);
    }

    /// Changes the process-wide preference: no other test may depend on it meanwhile.
    #[test]
    fn activation_moves_to_the_preferred_format_of_the_same_version() {
        let name = "TypeshelfFormats-Regular";
        let (state, [ttf, otf]) = two_copies(name, [("Version 1.000", "f.ttf"), ("Version 1.000", "f.otf")]);
        let on = |fonts: &[Wanted]| activate_with(&state, &NOTHING, fonts, Scope::Temporary, false).remove(0);

        formats::configure("ttf", true);
        assert_eq!(on(&[Wanted::named(name)]).status, "activated");
        assert_eq!((scope_of(&state, &ttf), scope_of(&state, &otf)), (Scope::Temporary, Scope::None));

        formats::configure("otf", true);
        let result = on(&[Wanted::named(name)]);
        assert_eq!((result.status, result.replaced.is_some()), ("activated", true));
        assert_eq!((scope_of(&state, &ttf), scope_of(&state, &otf)), (Scope::None, Scope::Temporary));
        // Already the preferred one: nothing more to do.
        assert_eq!(on(&[Wanted::named(name)]).status, "active");
        formats::configure("any", true);
    }

    #[test]
    fn activates_the_fonts_of_a_card() {
        let name = "TypeshelfCard-Regular";
        let (state, [v1, _]) = two_versions(name);
        let font = |wanted: Option<&str>| DocumentFont {
            name: name.into(),
            state: "inactive",
            wanted_version: wanted.map(str::to_string),
            in_library: true,
            ..Default::default()
        };
        documents(&state).check("Photoshop", "Poster.psd", vec![font(Some("1.0"))], 1);

        // Nothing named: every font still to activate is.
        let change = activate_for_document(&state, &NOTHING, "Photoshop", Some("Poster.psd"), &[], false).unwrap();
        assert!(change.activated);
        assert_eq!(change.report.fonts[0].state, "activated");
        assert_eq!(scope_of(&state, &v1), Scope::Temporary);

        // A font already activated is not asked again; an unknown document is refused.
        assert!(activate_for_document(&state, &NOTHING, "Photoshop", Some("Poster.psd"), &[], false).is_err());
        assert!(activate_for_document(&state, &NOTHING, "Photoshop", Some("Other.psd"), &[], false).is_err());
    }

    #[test]
    fn a_style_brings_its_family_along() {
        let data = std::env::temp_dir().join(format!("typeshelf-api-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let [regular, bold] = ["TypeshelfFam-Regular", "TypeshelfFam-Bold"].map(|name| {
            let path = current(&state).fonts_dir().join(format!("{name}.ttf"));
            std::fs::write(&path, b"font").unwrap();
            current(&state).lock().add_faces(&[face(&path, name, "1.0")]).unwrap();
            path.to_string_lossy().into_owned()
        });
        let ask = [Wanted::named("TypeshelfFam-Regular")];

        // Without the family, only the style asked for.
        let (results, siblings) = (activate_with(&state, &NOTHING, &ask, Scope::Temporary, false), false);
        assert_eq!(
            (results.len(), siblings, scope_of(&state, &regular), scope_of(&state, &bold)),
            (1, false, Scope::Temporary, Scope::None)
        );

        // With it, the other style is on too, and still only the one asked is answered.
        let (results, siblings) = activate_family(&state, &NOTHING, &ask, Scope::Temporary, false);
        assert_eq!((results.len(), results[0].name.as_str(), siblings), (1, "TypeshelfFam-Regular", true));
        assert_eq!((scope_of(&state, &regular), scope_of(&state, &bold)), (Scope::Temporary, Scope::Temporary));
        // A second time there is nothing new.
        assert!(!activate_family(&state, &NOTHING, &ask, Scope::Temporary, false).1);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn activates_a_version_kept_in_the_same_library() {
        let name = "TypeshelfSame-Regular";
        let data = std::env::temp_dir().join(format!("typeshelf-api-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let [v1, v2] = ["1.0", "2.0"].map(|version| {
            let path = current(&state).fonts_dir().join(format!("{version}.ttf"));
            std::fs::write(&path, b"font").unwrap();
            let mut copy = face(&path, name, version);
            copy.id = version.into();
            current(&state).lock().add_faces(&[copy]).unwrap();
            path.to_string_lossy().into_owned()
        });
        let on = |version: &str| activate_with(&state, &NOTHING, &[wanted(name, version)], Scope::Temporary, false).remove(0);

        // The default version answers when none is asked for.
        assert_eq!(activate_with(&state, &NOTHING, &[Wanted::named(name)], Scope::Temporary, false)[0].version.as_deref(), Some("1.0"));
        assert_eq!((on("2.0").status, scope_of(&state, &v1), scope_of(&state, &v2)), ("activated", Scope::None, Scope::Temporary));
        assert_eq!((on("1.0").replaced.as_deref(), scope_of(&state, &v2)), (Some("2.0"), Scope::None));
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_permanent_activation_stays_permanent_and_a_failure_changes_nothing() {
        let name = "TypeshelfKept-Regular";
        let (state, [v1, v2]) = two_versions(name);
        activate_path(&state, &NOTHING, &v1, Scope::Persistent).unwrap();

        let refusing =
            Activator { on: &|path, _| if path.ends_with("v2.ttf") { Err("refused".into()) } else { Ok(()) }, off: &|_, _| Ok(()) };
        let failed = activate_with(&state, &refusing, &[wanted(name, "2.0")], Scope::Temporary, false).remove(0);
        assert_eq!((failed.status, failed.replaced), ("error", None));
        assert_eq!((scope_of(&state, &v1), scope_of(&state, &v2)), (Scope::Persistent, Scope::None));

        activate_with(&state, &NOTHING, &[wanted(name, "2.0")], Scope::Temporary, false);
        assert_eq!((scope_of(&state, &v1), scope_of(&state, &v2)), (Scope::None, Scope::Persistent));
    }

    #[test]
    fn keeps_the_report_of_a_document_and_accepts_both_forms_of_fonts() {
        let (state, _) = two_versions("TypeshelfReport-Regular");
        let body = json!({ "document": "poster.ai", "fonts": [
            { "name": "TypeshelfReport-Regular", "version": "2.0", "installed": false },
            "Nonexistent-Font-123",
            { "name": "App-Private-Font", "installed": null, "appLists": true },
        ] })
        .to_string();
        let send = || route(&state, &req("POST", "/v1/fonts/status", &body));
        let (code, value, event) = send();
        assert_eq!(code, 200);
        assert_eq!(value["results"][0]["version"], "Version 2.000;PS 2.0");
        let first = change(event);
        assert!(first.open);
        assert_eq!(first.report.document.as_deref(), Some("poster.ai"));
        assert_eq!(first.report.fonts.iter().map(|f| f.state).collect::<Vec<_>>(), ["inactive", "missing", "available"]);
        assert!(!change(send().2).open, "already shown");
        assert_eq!(documents(&state).reports().len(), 1);
    }

    #[test]
    fn plugin_api_finds_fonts_in_other_libraries() {
        let data = std::env::temp_dir().join(format!("typeshelf-api-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let font = current(&state).fonts_dir().join("elsewhere.ttf");
        std::fs::write(&font, b"font").unwrap();
        let face: Face = serde_json::from_value(json!({
            "id": "f1", "path": font, "faceIndex": 0, "psName": "TypeshelfElsewhere-Regular", "family": "Typeshelf Elsewhere",
            "style": "Regular", "fullName": "Typeshelf Elsewhere", "weight": 400, "width": 5, "italic": false, "mono": false,
            "classification": "sans", "version": null, "designer": null, "manufacturer": null, "license": null,
            "copyright": null, "glyphCount": 1, "variable": false, "features": [], "starred": false, "addedAt": 0,
            "available": true, "importedOn": null
        }))
        .unwrap();
        current(&state).lock().add_faces(std::slice::from_ref(&face)).unwrap();
        crate::libraries::create(&state, data.join("Other")).unwrap();
        assert!(current(&state).lock().faces().unwrap().is_empty());

        let names = [face.ps_name.clone()];
        assert!(font_status(&state, &names.clone().map(|n| Wanted::named(&n)))[0].in_library);
        // A file that is not there is as good as not in the library.
        std::fs::remove_file(&font).unwrap();
        assert!(!font_status(&state, &names.map(|n| Wanted::named(&n)))[0].in_library);
        let _ = std::fs::remove_dir_all(data);
    }
}
