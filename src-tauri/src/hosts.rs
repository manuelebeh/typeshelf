//! Applications that have no panel for Typeshelf but can be scripted: Pages, Keynote, Numbers and
//! Pixelmator Pro (macOS), Word, PowerPoint and Excel (macOS, and Windows through COM). Typeshelf plays the part of
//! the plugin itself: for the ones the user turned on, it asks the frontmost application which
//! fonts its document uses (through `osascript`, or PowerShell on Windows), gives them to the plugin API as any panel
//! would, and runs the "apply this font" commands of the bridge on the selection.
//!
//! An application is only scripted while it runs and only when it is turned on: scripting a
//! closed application would launch it, and the first script makes macOS ask for the user's
//! consent (Automation).

use crate::bridge;
use crate::plugin_api::{self, Request};
use crate::AppState;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Naming {
    /// Takes PostScript names.
    PostScript,
    /// Takes the names the font menu shows (family, or full name).
    Menu,
}

pub struct Host {
    pub name: &'static str,
    bundle: &'static str,
    naming: Naming,
    /// Prints `{"document": "…", "fonts": ["…"]}`.
    read: &'static str,
    /// Sets the font of the selection to the argument; throws when it cannot.
    apply: &'static str,
    /// The program on Windows, in lower case ("" for an application with no Windows version).
    exe: &'static str,
    /// The same two scripts, in PowerShell over COM.
    win_read: &'static str,
    win_apply: &'static str,
}

impl Host {
    fn read_source(&self) -> &'static str {
        if cfg!(windows) {
            self.win_read
        } else {
            self.read
        }
    }

    fn apply_source(&self) -> &'static str {
        if cfg!(windows) {
            self.win_apply
        } else {
            self.apply
        }
    }

    /// Every identifier the application goes by: the iWork ones were renamed (`com.apple.Pages`) in
    /// the "Creator Studio" releases, which still answer to the same scripts.
    fn bundles(&self) -> &[&'static str] {
        match self.bundle {
            "com.apple.iWork.Pages" => &["com.apple.iWork.Pages", "com.apple.Pages"],
            "com.apple.iWork.Keynote" => &["com.apple.iWork.Keynote", "com.apple.Keynote"],
            "com.apple.iWork.Numbers" => &["com.apple.iWork.Numbers", "com.apple.Numbers"],
            _ => std::slice::from_ref(&self.bundle),
        }
    }

    /// Whether `front` (what `frontmost` found) is this application.
    fn is_front(&self, front: Option<&str>) -> bool {
        front.is_some_and(|f| if cfg!(windows) { f == self.exe } else { self.bundles().contains(&f) })
    }

    fn supported(&self) -> bool {
        cfg!(target_os = "macos") || (cfg!(windows) && !self.exe.is_empty())
    }
}

/// PowerShell scripts attach to the running application (they never start one) and print UTF-8.
#[cfg_attr(not(windows), allow(dead_code))]
const WIN_HELPERS: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'
$names = New-Object 'System.Collections.Generic.HashSet[string]'
function Add-Name($n) { if ($n -is [string] -and $n.Trim() -and $n.Length -lt 200) { [void]$names.Add($n.Trim()) } }
function Attach($id) { [Runtime.InteropServices.Marshal]::GetActiveObject($id) }
function Done($doc) { ConvertTo-Json -Compress -InputObject @{ document = [string]$doc; fonts = @($names | Select-Object -First 400) } }
"#;

const WIN_WORD_READ: &str = r#"
$a = Attach 'Word.Application'
$d = $a.ActiveDocument
try { Add-Name $a.Selection.Font.Name } catch {}
try { Add-Name $d.Content.Font.Name } catch {}
try {
  $count = [Math]::Min($d.Paragraphs.Count, 150)
  for ($i = 1; $i -le $count; $i++) { try { Add-Name $d.Paragraphs.Item($i).Range.Font.Name } catch {} }
} catch {}
Done $d.Name"#;

const WIN_WORD_APPLY: &str = r#"
$a = Attach 'Word.Application'
$a.Selection.Font.Name = $env:TYPESHELF_FONT"#;

const WIN_POWERPOINT_READ: &str = r#"
$a = Attach 'PowerPoint.Application'
$p = $a.ActivePresentation
try { Add-Name $a.ActiveWindow.Selection.TextRange.Font.Name } catch {}
try {
  $slides = [Math]::Min($p.Slides.Count, 60)
  for ($i = 1; $i -le $slides; $i++) {
    $shapes = $p.Slides.Item($i).Shapes
    $count = [Math]::Min($shapes.Count, 40)
    for ($j = 1; $j -le $count; $j++) {
      try { $s = $shapes.Item($j); if ($s.HasTextFrame) { Add-Name $s.TextFrame.TextRange.Font.Name } } catch {}
    }
  }
} catch {}
Done $p.Name"#;

const WIN_POWERPOINT_APPLY: &str = r#"
$a = Attach 'PowerPoint.Application'
$a.ActiveWindow.Selection.TextRange.Font.Name = $env:TYPESHELF_FONT"#;

const WIN_EXCEL_READ: &str = r#"
$a = Attach 'Excel.Application'
$w = $a.ActiveWorkbook
try { Add-Name $a.Selection.Font.Name } catch {}
try { Add-Name $a.ActiveSheet.UsedRange.Font.Name } catch {}
Done $w.Name"#;

const WIN_EXCEL_APPLY: &str = r#"
$a = Attach 'Excel.Application'
$a.Selection.Font.Name = $env:TYPESHELF_FONT"#;

/// Reads the name of a property whichever way the application spells it.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const HELPERS: &str = r#"
const names = new Set();
const add = (n) => { if (typeof n === "string" && n.trim() && n.length < 200) names.add(n.trim()); };
const nm = (f) => { for (const k of ["name", "fontName", "font"]) { try { const v = f[k](); if (typeof v === "string" && v) return v; } catch (e) {} } return null; };
const done = (doc) => JSON.stringify({ document: String(doc), fonts: [...names].slice(0, 400) });
"#;

const WORD_READ: &str = r#"
function run() {
  const a = Application("Microsoft Word");
  const d = a.activeDocument;
  try { add(nm(a.selection.fontObject)); } catch (e) {}
  try { add(nm(d.content.fontObject)); } catch (e) {}
  try {
    const ps = d.paragraphs();
    for (let i = 0; i < Math.min(ps.length, 150); i++) { try { add(nm(ps[i].fontObject)); } catch (e) {} }
  } catch (e) {}
  return done(d.name());
}"#;

const WORD_APPLY: &str = r#"
function run(argv) {
  const a = Application("Microsoft Word");
  a.selection.fontObject.name = argv[0];
  return "ok";
}"#;

const POWERPOINT_READ: &str = r#"
function run() {
  const a = Application("Microsoft PowerPoint");
  const p = a.activePresentation;
  try { add(nm(a.activeWindow.selection.textRange.font)); } catch (e) {}
  // The shapes are reached by their index: the references `shapes()` hands back do not resolve here.
  const count = (list) => { try { return list().length; } catch (e) { return 0; } };
  const slides = Math.min(count(p.slides), 60);
  for (let i = 0; i < slides; i++) {
    const s = p.slides[i];
    for (const kind of ["shapes", "placeHolders"]) {
      const n = Math.min(count(s[kind]), 40);
      for (let j = 0; j < n; j++) {
        try { add(nm(s[kind][j].textFrame.textRange.font)); } catch (e) {}
      }
    }
  }
  return done(p.name());
}"#;

const POWERPOINT_APPLY: &str = r#"
function run(argv) {
  const a = Application("Microsoft PowerPoint");
  a.activeWindow.selection.textRange.font.fontName = argv[0];
  return "ok";
}"#;

const EXCEL_READ: &str = r#"
function run() {
  const a = Application("Microsoft Excel");
  const w = a.activeWorkbook;
  try { add(nm(a.selection.fontObject)); } catch (e) {}
  try { add(nm(w.activeSheet.usedRange.fontObject)); } catch (e) {}
  return done(w.name());
}"#;

const EXCEL_APPLY: &str = r#"
function run(argv) {
  const a = Application("Microsoft Excel");
  a.selection.fontObject.name = argv[0];
  return "ok";
}"#;

const PAGES_READ: &str = r#"
function run() {
  const a = Application("Pages");
  const d = a.documents()[0];
  try { add(nm(d.selection)); } catch (e) {}
  try { add(nm(d.bodyText)); } catch (e) {}
  try {
    const ps = d.bodyText.paragraphs();
    for (let i = 0; i < Math.min(ps.length, 150); i++) { try { add(nm(ps[i])); } catch (e) {} }
  } catch (e) {}
  return done(d.name());
}"#;

const PAGES_APPLY: &str = r#"
function run(argv) {
  const a = Application("Pages");
  const d = a.documents()[0];
  const s = d.selection();
  const items = Array.isArray(s) ? s : [s];
  if (!items.length) throw new Error("Nothing is selected");
  for (const item of items) { try { item.objectText.font = argv[0]; } catch (e) { item.font = argv[0]; } }
  return "ok";
}"#;

const KEYNOTE_READ: &str = r#"
function run() {
  const a = Application("Keynote");
  const d = a.documents()[0];
  try {
    const slides = d.slides();
    for (let i = 0; i < Math.min(slides.length, 60); i++) {
      let items = [];
      try { items = slides[i].textItems(); } catch (e) {}
      for (let j = 0; j < Math.min(items.length, 40); j++) { try { add(nm(items[j].objectText)); } catch (e) {} }
    }
  } catch (e) {}
  return done(d.name());
}"#;

const KEYNOTE_APPLY: &str = r#"
function run(argv) {
  const a = Application("Keynote");
  const d = a.documents()[0];
  const items = d.selection();
  if (!items || !items.length) throw new Error("Nothing is selected");
  for (const item of items) { item.objectText.font = argv[0]; }
  return "ok";
}"#;

const NUMBERS_READ: &str = r#"
function run() {
  const a = Application("Numbers");
  const d = a.documents()[0];
  try {
    const sheets = d.sheets();
    for (let i = 0; i < Math.min(sheets.length, 20); i++) {
      let tables = [];
      try { tables = sheets[i].tables(); } catch (e) {}
      for (let j = 0; j < Math.min(tables.length, 10); j++) { try { add(tables[j].cellRange.fontName()); } catch (e) {} }
      let items = [];
      try { items = sheets[i].textItems(); } catch (e) {}
      for (let j = 0; j < Math.min(items.length, 40); j++) { try { add(nm(items[j].objectText)); } catch (e) {} }
    }
  } catch (e) {}
  return done(d.name());
}"#;

const NUMBERS_APPLY: &str = r#"
function run(argv) {
  const a = Application("Numbers");
  const d = a.documents()[0];
  const sheet = d.activeSheet();
  const range = sheet.tables().map((t) => { try { return t.selectionRange(); } catch (e) { return null; } }).find((r) => r);
  if (!range) throw new Error("Nothing is selected");
  range.fontName = argv[0];
  return "ok";
}"#;

const PIXELMATOR_READ: &str = r#"
function run() {
  const a = Application("Pixelmator Pro");
  const d = a.documents()[0];
  try {
    const layers = d.layers();
    for (let i = 0; i < Math.min(layers.length, 200); i++) { try { add(nm(layers[i])); } catch (e) {} }
  } catch (e) {}
  return done(d.name());
}"#;

const PIXELMATOR_APPLY: &str = r#"
function run(argv) {
  const a = Application("Pixelmator Pro");
  const d = a.documents()[0];
  const layer = d.currentLayer ? d.currentLayer() : null;
  if (!layer) throw new Error("Select a text layer");
  layer.font = argv[0];
  return "ok";
}"#;

pub const HOSTS: [Host; 7] = [
    Host {
        name: "Pages",
        bundle: "com.apple.iWork.Pages",
        naming: Naming::PostScript,
        read: PAGES_READ,
        apply: PAGES_APPLY,
        exe: "",
        win_read: "",
        win_apply: "",
    },
    Host {
        name: "Keynote",
        bundle: "com.apple.iWork.Keynote",
        naming: Naming::PostScript,
        read: KEYNOTE_READ,
        apply: KEYNOTE_APPLY,
        exe: "",
        win_read: "",
        win_apply: "",
    },
    Host {
        name: "Numbers",
        bundle: "com.apple.iWork.Numbers",
        naming: Naming::PostScript,
        read: NUMBERS_READ,
        apply: NUMBERS_APPLY,
        exe: "",
        win_read: "",
        win_apply: "",
    },
    Host {
        name: "Pixelmator Pro",
        bundle: "com.pixelmatorteam.pixelmator.x",
        naming: Naming::PostScript,
        read: PIXELMATOR_READ,
        apply: PIXELMATOR_APPLY,
        exe: "",
        win_read: "",
        win_apply: "",
    },
    Host {
        name: "Word",
        bundle: "com.microsoft.Word",
        naming: Naming::Menu,
        read: WORD_READ,
        apply: WORD_APPLY,
        exe: "winword.exe",
        win_read: WIN_WORD_READ,
        win_apply: WIN_WORD_APPLY,
    },
    Host {
        name: "PowerPoint",
        bundle: "com.microsoft.Powerpoint",
        naming: Naming::Menu,
        read: POWERPOINT_READ,
        apply: POWERPOINT_APPLY,
        exe: "powerpnt.exe",
        win_read: WIN_POWERPOINT_READ,
        win_apply: WIN_POWERPOINT_APPLY,
    },
    Host {
        name: "Excel",
        bundle: "com.microsoft.Excel",
        naming: Naming::Menu,
        read: EXCEL_READ,
        apply: EXCEL_APPLY,
        exe: "excel.exe",
        win_read: WIN_EXCEL_READ,
        win_apply: WIN_EXCEL_APPLY,
    },
];

/// The applications the user turned on.
static ENABLED: Mutex<Vec<String>> = Mutex::new(Vec::new());

const TICK: Duration = Duration::from_millis(2000);
/// Scripts of an application that does not answer are given up on.
#[cfg(any(target_os = "macos", windows))]
const SCRIPT_TIMEOUT: Duration = Duration::from_secs(8);
/// A document reported again even if nothing changed, so that its card stays fresh.
const REFRESH: Duration = Duration::from_secs(30);

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HostState {
    pub name: &'static str,
    pub enabled: bool,
    pub running: bool,
    /// Scripted on macOS, and on Windows for Office only.
    pub available: bool,
}

fn enabled() -> Vec<String> {
    ENABLED.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub fn configure(names: Vec<String>) -> Vec<HostState> {
    let known: Vec<String> = names.into_iter().filter(|n| HOSTS.iter().any(|h| h.name == n)).collect();
    *ENABLED.lock().unwrap_or_else(|p| p.into_inner()) = known;
    status()
}

pub fn status() -> Vec<HostState> {
    let on = enabled();
    HOSTS
        .iter()
        .filter(|h| h.supported())
        .map(|h| HostState { name: h.name, enabled: on.iter().any(|n| n == h.name), running: running(h), available: true })
        .collect()
}

/// What a script printed: the document's name and the fonts it uses.
pub fn parse_report(output: &str) -> Option<(String, Vec<String>)> {
    let value: Value = serde_json::from_str(output.trim()).ok()?;
    let document = bridge::clip(value.get("document")?.as_str()?, 200);
    let mut seen = BTreeSet::new();
    let fonts = value
        .get("fonts")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(|f| bridge::clip(f.trim(), 200))
        .filter(|f| !f.is_empty() && seen.insert(f.clone()))
        .take(200)
        .collect();
    Some((document, fonts))
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
/// The bundle identifier `lsappinfo info -only bundleid` printed.
pub fn parse_bundle(output: &str) -> Option<String> {
    let line = output.lines().find(|l| l.trim_start().starts_with("bundleID="))?;
    let value = line.trim_start().trim_start_matches("bundleID=").trim().trim_matches('"');
    (!value.is_empty() && value != "[ NULL ]").then(|| value.to_string())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
/// `lsappinfo find` prints an `ASN:` line for a running application, nothing otherwise.
pub fn parse_found(output: &str) -> bool {
    output.lines().any(|l| l.trim_start().starts_with("ASN:"))
}

/// Whether `tasklist /FO CSV /NH` lists a process: its first column is the program's name.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_tasklist(output: &str, exe: &str) -> bool {
    output.lines().any(|l| l.trim_start().trim_start_matches('"').to_ascii_lowercase().starts_with(&format!("{exe}\"")))
}

#[cfg(any(target_os = "macos", windows))]
fn capture(program: &str, args: &[&str], env: &[(&str, &str)], timeout: Duration) -> Result<String, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut command = Command::new(program);
    command.args(args).envs(env.iter().copied()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing at each tick.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let (mut out, mut err) = (child.stdout.take().ok_or("no output")?, child.stderr.take().ok_or("no output")?);
    let reader = std::thread::spawn(move || {
        let (mut o, mut e) = (String::new(), String::new());
        let _ = out.read_to_string(&mut o);
        let _ = err.read_to_string(&mut e);
        (o, e)
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(25)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("The application did not answer".into());
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let (o, e) = reader.join().map_err(|_| "no output".to_string())?;
    if status.success() {
        Ok(o)
    } else {
        Err(bridge::clip(e.trim(), 300))
    }
}

#[cfg(target_os = "macos")]
fn running(host: &Host) -> bool {
    host.bundles().iter().any(|bundle| {
        capture("lsappinfo", &["find", &format!("bundleid={bundle}")], &[], Duration::from_secs(3))
            .map(|o| parse_found(&o))
            .unwrap_or(false)
    })
}

#[cfg(windows)]
fn running(host: &Host) -> bool {
    let filter = format!("IMAGENAME eq {}", host.exe);
    capture("tasklist", &["/FI", &filter, "/FO", "CSV", "/NH"], &[], Duration::from_secs(5))
        .map(|o| parse_tasklist(&o, host.exe))
        .unwrap_or(false)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn running(_: &Host) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn frontmost() -> Option<String> {
    let front = capture("lsappinfo", &["front"], &[], Duration::from_secs(3)).ok()?;
    let asn = front.trim();
    if asn.is_empty() {
        return None;
    }
    parse_bundle(&capture("lsappinfo", &["info", "-only", "bundleid", asn], &[], Duration::from_secs(3)).ok()?)
}

/// The program of the window in front, in lower case ("winword.exe").
#[cfg(windows)]
fn frontmost() -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: plain queries of the system; the handle opened is closed, the buffer is as long as announced.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&name[..len as usize]);
        path.rsplit(['\\', '/']).next().map(str::to_ascii_lowercase)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn frontmost() -> Option<String> {
    None
}

/// The script, with its argument, run by the system: nothing of the font's name is part of the code.
#[cfg(target_os = "macos")]
fn script(source: &str, arg: Option<&str>) -> Result<String, String> {
    let code = format!("{HELPERS}\n{source}");
    let mut args = vec!["-l", "JavaScript", "-e", code.as_str()];
    if let Some(arg) = arg {
        args.push(arg);
    }
    capture("osascript", &args, &[], SCRIPT_TIMEOUT).map_err(|e| friendly(&e))
}

#[cfg(windows)]
fn script(source: &str, arg: Option<&str>) -> Result<String, String> {
    let code = format!("{WIN_HELPERS}\n{source}");
    let args = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", code.as_str()];
    capture("powershell.exe", &args, &[("TYPESHELF_FONT", arg.unwrap_or(""))], SCRIPT_TIMEOUT).map_err(|e| friendly(&e))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn script(_: &str, _: Option<&str>) -> Result<String, String> {
    Err("Scripting applications is for macOS and Windows".into())
}

/// A refusal of the user (Automation) is said plainly.
#[cfg(any(target_os = "macos", windows))]
fn friendly(error: &str) -> String {
    if error.contains("-1743") || error.contains("not allowed") {
        "Typeshelf is not allowed to control this application: allow it in System Settings › Privacy & Security › Automation".into()
    } else if error.contains("0x800401E3") || error.contains("GetActiveObject") {
        "The application is not ready: open a document in it".into()
    } else {
        error.to_string()
    }
}

/// What the application wants for this font: its PostScript name, or the name of its menu.
fn name_for(state: &AppState, host: &Host, ps_name: &str) -> String {
    match host.naming {
        Naming::PostScript => ps_name.to_string(),
        Naming::Menu => plugin_api::menu_name(state, ps_name).unwrap_or_else(|| ps_name.to_string()),
    }
}

/// Per application: what was last reported.
#[derive(Default)]
struct Seen {
    document: Option<String>,
    fonts: Vec<String>,
    at: Option<Instant>,
}

pub fn start(app: AppHandle) {
    if !cfg!(any(target_os = "macos", windows)) {
        return;
    }
    std::thread::spawn(move || {
        let mut seen: Vec<Seen> = HOSTS.iter().map(|_| Seen::default()).collect();
        loop {
            std::thread::sleep(TICK);
            let on = enabled();
            if on.is_empty() {
                continue;
            }
            let front = frontmost();
            for (host, seen) in HOSTS.iter().zip(seen.iter_mut()) {
                if !host.supported() || !on.iter().any(|n| n == host.name) || !running(host) {
                    *seen = Seen::default();
                    continue;
                }
                tick(&app, host, seen, host.is_front(front.as_deref()));
            }
        }
    });
}

fn tick(app: &AppHandle, host: &Host, seen: &mut Seen, frontmost: bool) {
    let state = app.state::<AppState>();
    // Present for the bridge, and what is waiting for it.
    let polled = poll(host, seen.document.as_deref());
    for command in polled {
        if command.kind == bridge::APPLY {
            let outcome = command.font.as_deref().map(|font| apply(&state, host, font));
            if let Some(outcome) = outcome {
                let event = plugin_api::Event::Bridge(Box::new(bridge::Outcome {
                    client: host.name.to_string(),
                    id: Some(command.id),
                    kind: bridge::APPLY,
                    ok: outcome.is_ok(),
                    error: outcome.err().map(|e| bridge::clip(&e, 300)),
                    count: 1,
                    selection: None,
                }));
                plugin_api::emit(app, event);
            }
        }
    }
    if !frontmost {
        return;
    }
    let (document, fonts) = match script(host.read_source(), None).ok().and_then(|o| parse_report(&o)) {
        Some(report) => report,
        None => return,
    };
    let fresh = seen.at.is_some_and(|t| t.elapsed() < REFRESH);
    if fresh && seen.document.as_deref() == Some(document.as_str()) && seen.fonts == fonts {
        return;
    }
    *seen = Seen { document: Some(document.clone()), fonts: fonts.clone(), at: Some(Instant::now()) };
    if fonts.is_empty() {
        return;
    }
    // The fonts are resolved from what the menu says (a family) to what the library knows.
    let names = plugin_api::resolve_listed(&state, &fonts);
    for (route, body) in [
        ("/v1/fonts/status", json!({ "fonts": names, "document": document })),
        ("/v1/fonts/activate", json!({ "fonts": names, "document": document, "auto": true, "google": true, "scope": "temporary" })),
    ] {
        if let Some(event) = call(&state, host, route, &body) {
            plugin_api::emit(app, event);
        }
    }
}

fn call(state: &AppState, host: &Host, url: &str, body: &Value) -> Option<plugin_api::Event> {
    let body = body.to_string();
    let (_, _, event) = plugin_api::route(
        state,
        &Request {
            method: "POST",
            url,
            host: Some(&format!("127.0.0.1:{}", plugin_api::PORT)),
            origin: None,
            client: Some(host.name),
            token: None,
            body: &body,
        },
    );
    event
}

fn poll(host: &Host, document: Option<&str>) -> Vec<bridge::Command> {
    bridge::global().poll(Instant::now(), host.name, document, &[bridge::APPLY.to_string()])
}

fn apply(state: &AppState, host: &Host, ps_name: &str) -> Result<(), String> {
    script(host.apply_source(), Some(&name_for(state, host, ps_name))).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_report() {
        let (doc, fonts) = parse_report(r#"{"document":"Poster.pages","fonts":["Helvetica-Bold"," Georgia ","Georgia",""]}"#).unwrap();
        assert_eq!(doc, "Poster.pages");
        assert_eq!(fonts, vec!["Helvetica-Bold", "Georgia"]);
        assert!(parse_report("not json").is_none());
        assert!(parse_report(r#"{"fonts":[]}"#).is_none());
    }

    #[test]
    fn reads_what_lsappinfo_says() {
        assert_eq!(
            parse_bundle("[ NULL ]  ASN:0x0-0xe00e: (in front) \n    bundleID=\"com.apple.iWork.Pages\"\n").as_deref(),
            Some("com.apple.iWork.Pages")
        );
        assert_eq!(parse_bundle("bundleID=[ NULL ]"), None);
        assert!(parse_found("ASN:0x0-0x1e01e-\"Finder\":\n"));
        assert!(!parse_found(""));
    }

    #[test]
    fn the_hosts_are_distinct() {
        let mut names: Vec<_> = HOSTS.iter().map(|h| h.name).collect();
        let mut bundles: Vec<_> = HOSTS.iter().map(|h| h.bundle).collect();
        names.sort_unstable();
        bundles.sort_unstable();
        names.dedup();
        bundles.dedup();
        assert_eq!(names.len(), HOSTS.len());
        assert_eq!(bundles.len(), HOSTS.len());
    }

    #[test]
    fn reads_what_tasklist_says() {
        assert!(parse_tasklist("\"WINWORD.EXE\",\"4242\",\"Console\",\"1\",\"80,000 K\"\r\n", "winword.exe"));
        assert!(!parse_tasklist("INFO: No tasks are running which match the specified criteria.\r\n", "winword.exe"));
        assert!(!parse_tasklist("\"WINWORD.EXE.BAK\",\"1\"", "winword.exe"));
    }

    #[test]
    fn the_office_applications_have_a_windows_script() {
        for host in HOSTS.iter().filter(|h| !h.exe.is_empty()) {
            assert!(host.exe.ends_with(".exe") && host.exe == host.exe.to_ascii_lowercase());
            assert!(host.win_read.contains("Done ") && host.win_apply.contains("TYPESHELF_FONT"), "{}", host.name);
            assert_eq!(host.naming, Naming::Menu);
        }
        assert_eq!(HOSTS.iter().filter(|h| !h.exe.is_empty()).count(), 3);
    }

    /// Every PowerShell script parses, whether or not Office is installed (nothing is run).
    /// The timeout is generous: PowerShell can take a long time to start on a busy CI machine.
    #[cfg(windows)]
    #[test]
    fn the_windows_scripts_parse() {
        for host in HOSTS.iter().filter(|h| !h.exe.is_empty()) {
            for source in [host.win_read, host.win_apply] {
                let code = format!("{WIN_HELPERS}\n{source}");
                let check = "$e = $null; [void][System.Management.Automation.Language.Parser]::ParseInput($env:TS_CODE, [ref]$null, [ref]$e); if ($e.Count) { $e | ForEach-Object { $_.Message }; exit 1 }";
                let out = capture(
                    "powershell.exe",
                    &["-NoProfile", "-NonInteractive", "-Command", check],
                    &[("TS_CODE", code.as_str())],
                    Duration::from_secs(180),
                );
                assert!(out.is_ok(), "{}: {:?}", host.name, out);
            }
        }
    }

    #[test]
    fn unknown_applications_are_not_enabled() {
        assert!(configure(vec!["Nope".into()]).iter().all(|h| !h.enabled));
        ENABLED.lock().unwrap().clear();
    }

    /// Every script is valid JavaScript for automation, whether or not the application is installed.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_scripts_compile() {
        if !std::path::Path::new("/usr/bin/osacompile").exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("typeshelf-hosts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for host in &HOSTS {
            for (kind, source) in [("read", host.read), ("apply", host.apply)] {
                let file = dir.join(format!("{}-{kind}.js", host.name.replace(' ', "-")));
                std::fs::write(&file, format!("{HELPERS}\n{source}")).unwrap();
                let out = dir.join("out.scpt");
                let result =
                    std::process::Command::new("osacompile").args(["-l", "JavaScript", "-o"]).arg(&out).arg(&file).output().unwrap();
                assert!(result.status.success(), "{} {kind}: {}", host.name, String::from_utf8_lossy(&result.stderr));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
