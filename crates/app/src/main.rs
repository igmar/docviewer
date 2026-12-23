// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod document;
mod menu;
mod print;
mod protocol;
mod settings;
mod sphinx;
mod tools;
mod watch;

use docview_core::{Format, sandbox};
use document::LoadedDocument;
use serde::{Deserialize, Serialize};
use settings::{Settings, ViewSettings};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// The document being shown.
pub struct Current {
    pub path: PathBuf,
    /// Embedded resources must stay inside this (see docview_core::sandbox).
    pub root: PathBuf,
    /// Text files served to the renderer (AsciiDoc includes), recorded by the
    /// doc:// protocol; reset on every load.
    pub deps: BTreeSet<PathBuf>,
    /// Dependencies the watcher currently covers (besides `path`).
    watched_deps: BTreeSet<PathBuf>,
    /// Kept alive for live reload; dropping it stops watching.
    watcher: Option<notify::RecommendedWatcher>,
}

impl Current {
    fn new(app: &AppHandle, path: PathBuf) -> Self {
        let mut c = Current {
            root: sandbox::document_root(&path),
            path,
            deps: BTreeSet::new(),
            watched_deps: BTreeSet::new(),
            watcher: None,
        };
        c.rewatch(app);
        c
    }

    /// (Re)start watching the document plus its recorded dependencies.
    fn rewatch(&mut self, app: &AppHandle) {
        let files: Vec<PathBuf> = std::iter::once(self.path.clone()).chain(self.deps.iter().cloned()).collect();
        let (app, doc) = (app.clone(), self.path.clone());
        self.watcher = watch::watch_files(&files, move || reload_if_current(&app, &doc))
            .map_err(|e| eprintln!("watch {}: {e}", self.path.display()))
            .ok();
        self.watched_deps = self.deps.clone();
    }
}

pub struct AppState {
    pub current: Mutex<Option<Current>>,
    pub settings: Mutex<Settings>,
    settings_path: PathBuf,
    smoke: bool,
    pub recent_menu: Mutex<Option<tauri::menu::Submenu<tauri::Wry>>>,
}

/// The document to open once the page is ready (command line, or macOS
/// "open documents" before the window was up), and whether it is ready.
///
/// Registered on the builder, not in `setup`: when a file is dropped on the
/// Dock icon of a docview that isn't running, macOS delivers the "open
/// documents" event before `setup` has run, and looking up state that isn't
/// managed yet panics inside the Apple Event handler, which aborts the app.
struct Initial(Mutex<(Option<PathBuf>, bool)>);

impl AppState {
    /// Smoke runs (scripts, CI) never write the user's settings.
    fn save_settings(&self) {
        if self.smoke {
            return;
        }
        let s = self.settings.lock().unwrap().clone();
        if let Err(e) = s.save(&self.settings_path) {
            eprintln!("settings: {}: {e}", self.settings_path.display());
        }
    }
}

/// Payload of `doc:loaded`. Mirrored in ui/src/types.ts.
#[derive(Clone, Serialize)]
struct DocLoaded {
    doc: LoadedDocument,
    /// Element id to scroll to (from a `file.adoc#id` link).
    fragment: Option<String>,
    /// A live reload of the same file: keep the scroll position.
    reload: bool,
}

/// Load `path`, make it current and send it to the frontend. Errors are also
/// emitted as `doc:error` so the view can report them.
pub fn open_document(app: &AppHandle, path: &Path, fragment: Option<String>, reload: bool) -> Result<(), String> {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let state = app.state::<AppState>();
    let root = sandbox::document_root(&path);
    let mut doc = match document::load(&path, &root) {
        Ok(d) => d,
        Err(e) => {
            let _ = app.emit("doc:error", &e);
            return Err(e);
        }
    };
    {
        let mut current = state.current.lock().unwrap();
        match current.as_mut() {
            // Includes may have changed; the render records them afresh and
            // the frontend then calls `watch_dependencies`.
            Some(c) if reload && c.path == path => c.deps.clear(),
            _ => *current = Some(Current::new(app, path.clone())),
        }
        let cur = current.as_mut().unwrap();
        // Files read by the Rust converters (RST includes).
        cur.deps.extend(std::mem::take(&mut doc.dependencies));
        if cur.deps != cur.watched_deps {
            cur.rewatch(app);
        }
        doc.base = sandbox::url_base(&cur.root, &path);
    }
    if !reload && !state.smoke {
        state.settings.lock().unwrap().push_recent(&path);
        state.save_settings();
        menu::refresh_recent(app);
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_title(&format!("{} — docview", doc.name));
    }
    let _ = app.emit("doc:loaded", DocLoaded { doc, fragment, reload });
    Ok(())
}

fn reload_if_current(app: &AppHandle, path: &Path) {
    let is_current = app.state::<AppState>().current.lock().unwrap().as_ref().is_some_and(|c| c.path == path);
    if is_current {
        if cfg!(debug_assertions) {
            eprintln!("live reload: {}", path.display());
        }
        let _ = open_document(app, path, None, true);
    }
}

pub fn reload_current(app: &AppHandle) {
    let path = app.state::<AppState>().current.lock().unwrap().as_ref().map(|c| c.path.clone());
    if let Some(p) = path {
        let _ = open_document(app, &p, None, true);
    }
}

pub fn open_dialog(app: AppHandle) {
    let dir = app.state::<AppState>().current.lock().unwrap().as_ref().and_then(|c| c.path.parent().map(Path::to_path_buf));
    let exts: Vec<&str> = Format::extensions().collect();
    let mut dialog = app.dialog().file().add_filter("Documents", &exts);
    if let Some(d) = dir {
        dialog = dialog.set_directory(d);
    }
    dialog.pick_file(move |file| {
        if let Some(path) = file.and_then(|f| f.into_path().ok()) {
            let _ = open_document(&app, &path, None, false);
        }
    });
}

// ---------------------------------------------------------------------------
// Commands

/// Sent once the frontend has registered its event listeners.
#[derive(Serialize)]
struct UiInit {
    view: ViewSettings,
    smoke: bool,
    /// Smoke mode: also search for this text and report the matches.
    smoke_find: Option<String>,
    /// Smoke mode: also export a PDF to this path and report it.
    smoke_pdf: Option<String>,
    /// Diagram kinds with an enabled local renderer.
    external: Vec<String>,
}

#[tauri::command]
fn ui_ready(app: AppHandle) -> UiInit {
    let state = app.state::<AppState>();
    let initial = app.state::<Initial>();
    let pending = {
        let mut slot = initial.0.lock().unwrap();
        slot.1 = true;
        slot.0.take()
    };
    if let Some(p) = pending {
        // Load after this command has returned, so view settings are applied first.
        let app = app.clone();
        std::thread::spawn(move || {
            let _ = open_document(&app, &p, None, false);
        });
    }
    // Separate statements: a lock taken inside the struct literal would still
    // be held when tool_settings() locks the settings again.
    let external = tools::enabled_kinds(&tool_settings(&app));
    let view = state.settings.lock().unwrap().view.clone();
    UiInit {
        view,
        smoke: state.smoke,
        smoke_find: state.smoke.then(|| std::env::var("DOCVIEW_SMOKE_FIND").ok()).flatten(),
        smoke_pdf: state.smoke.then(|| std::env::var("DOCVIEW_SMOKE_PDF").ok()).flatten(),
        external,
    }
}

#[tauri::command]
fn open_path(app: AppHandle, path: String) -> Result<(), String> {
    open_document(&app, Path::new(&path), None, false)
}

#[tauri::command]
fn show_open_dialog(app: AppHandle) {
    open_dialog(app);
}

#[tauri::command]
fn reload(app: AppHandle) {
    reload_current(&app);
}

/// The tool settings in effect. Smoke mode can enable tools for one run
/// (`DOCVIEW_SMOKE_TOOLS=plantuml,gnuplot`) without saving anything.
fn tool_settings(app: &AppHandle) -> tools::ToolSettings {
    let state = app.state::<AppState>();
    let mut t = state.settings.lock().unwrap().tools.clone();
    if state.smoke {
        for kind in std::env::var("DOCVIEW_SMOKE_TOOLS").unwrap_or_default().split(',').map(str::trim).filter(|k| !k.is_empty()) {
            t.entry(kind.to_string()).or_default().enabled = true;
        }
    }
    t
}

/// Settings dialog: every kind with its command and whether it was found.
#[tauri::command]
fn external_tools(app: AppHandle) -> Vec<tools::ToolInfo> {
    tools::infos(&tool_settings(&app))
}

#[derive(Deserialize)]
struct ToolUpdate {
    kind: String,
    enabled: bool,
    command: String,
}

/// Save the dialog's changes; the page then reloads the document.
#[tauri::command]
fn save_external_tools(app: AppHandle, tools: Vec<ToolUpdate>) -> Result<Vec<String>, String> {
    let state = app.state::<AppState>();
    {
        let mut settings = state.settings.lock().unwrap();
        for u in tools {
            if tools::def(&u.kind).is_none() {
                continue;
            }
            tools::split_command(&u.command).map_err(|e| format!("{}: {e}", u.kind))?;
            settings.tools.insert(u.kind, tools::ToolSetting { enabled: u.enabled, command: u.command.trim().to_string() });
        }
    }
    state.save_settings();
    Ok(tools::enabled_kinds(&tool_settings(&app)))
}

/// A diagram through an enabled local tool (crate::tools); returns SVG.
#[tauri::command]
async fn render_external(app: AppHandle, kind: String, source: String) -> Result<String, String> {
    let settings = tool_settings(&app);
    tauri::async_runtime::spawn_blocking(move || tools::render(&settings, &kind, &source)).await.map_err(|e| e.to_string())?
}

/// Diagrams rendered in Rust (svgbob, ditaa approximation, pikchr).
#[tauri::command]
async fn render_diagram(kind: String, source: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        docview_core::diagrams::render(&kind, &source).unwrap_or_else(|| Err(format!("no Rust renderer for \"{kind}\"")))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Called after each render: start watching any include that render pulled in.
/// The first `.bib` file next to the document (asciidoctor-bibtex's default
/// when `bibtex-file` is not set), as a name relative to the document's folder.
#[tauri::command]
fn find_bibtex(app: AppHandle) -> Option<String> {
    let dir = app.state::<AppState>().current.lock().unwrap().as_ref()?.path.parent()?.to_path_buf();
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_ascii_lowercase().ends_with(".bib"))
        .collect();
    names.sort();
    names.into_iter().next()
}

#[tauri::command]
fn watch_dependencies(app: AppHandle) {
    let state = app.state::<AppState>();
    let mut current = state.current.lock().unwrap();
    if let Some(c) = current.as_mut() {
        if c.deps != c.watched_deps {
            if cfg!(debug_assertions) {
                eprintln!("watching {} dependencies", c.deps.len());
            }
            c.rewatch(&app);
        }
    }
}

#[tauri::command]
fn save_view(app: AppHandle, view: ViewSettings) {
    let state = app.state::<AppState>();
    state.settings.lock().unwrap().view = view.sanitized();
    state.save_settings();
}

#[derive(Serialize)]
#[serde(tag = "status", content = "message", rename_all = "lowercase")]
enum LinkOutcome {
    /// A local document; it arrives through `doc:loaded`.
    Opened,
    /// Handed to the system browser / mail client.
    External,
    Error(String),
}

/// A link the user clicked in the document (not `#fragment` links, which the
/// frontend handles). Local documents open in the viewer; web and mail links
/// go to the system; anything else is refused.
#[tauri::command]
fn open_link(app: AppHandle, href: String) -> LinkOutcome {
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        return match app.opener().open_url(&href, None::<&str>) {
            Ok(()) => LinkOutcome::External,
            Err(e) => LinkOutcome::Error(format!("could not open {href}: {e}")),
        };
    }
    let doc = app.state::<AppState>().current.lock().unwrap().as_ref().map(|c| c.path.clone());
    let Some(base) = doc.as_deref().and_then(Path::parent).map(Path::to_path_buf) else {
        return LinkOutcome::Error("no document open".into());
    };
    let fragment = href.split_once('#').map(|(_, f)| sandbox::percent_decode(f)).filter(|f| !f.is_empty());
    // Antora xrefs (`module:page.adoc`, pages-relative paths) in an Antora tree.
    let target = sandbox::percent_decode(href.split('#').next().unwrap_or_default());
    if let Some(path) = doc.as_deref().and_then(|d| docview_core::antora::resolve_xref(d, &target)).filter(|p| p.is_file()) {
        return match open_document(&app, &path, fragment, false) {
            Ok(()) => LinkOutcome::Opened,
            Err(e) => LinkOutcome::Error(e),
        };
    }
    match sandbox::resolve(&base, &href) {
        Ok(path) if Format::detect(&path).is_some() => match open_document(&app, &path, fragment, false) {
            Ok(()) => LinkOutcome::Opened,
            Err(e) => LinkOutcome::Error(e),
        },
        Ok(path) => LinkOutcome::Error(format!("not a document the viewer can show: {}", path.display())),
        Err(e) => LinkOutcome::Error(e.to_string()),
    }
}

/// Smoke-test mode (`DOCVIEW_SMOKE=1`): the frontend reports what it rendered
/// and the app prints it as one JSON line and exits. Non-zero exit if
/// conversion failed or any diagram failed. Used to check rendering inside the
/// real webview (WebKitGTK/WKWebView/WebView2) from scripts and CI.
#[derive(Deserialize, Serialize)]
struct SmokeReport {
    name: String,
    format: String,
    ok: bool,
    convert_ms: f64,
    total_ms: f64,
    diagrams: u32,
    diagrams_failed: u32,
    #[serde(default)]
    diagram_errors: Vec<String>,
    /// Diagrams shown as source because their external renderer is off.
    #[serde(default)]
    diagrams_not_enabled: u32,
    images: u32,
    images_failed: u32,
    #[serde(default)]
    math: u32,
    #[serde(default)]
    math_failed: bool,
    /// Video/audio elements, and those that failed to load their metadata.
    #[serde(default)]
    media: u32,
    #[serde(default)]
    media_errors: Vec<String>,
    messages: u32,
    text_chars: u32,
    user_agent: String,
    #[serde(default)]
    capabilities: Vec<String>,
    /// DOCVIEW_SMOKE_FIND: matches painted, and whether closing the find bar
    /// restored the document exactly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    find: Option<serde_json::Value>,
    /// PDF documents: the number of pages shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pages: Option<u32>,
    /// DOCVIEW_SMOKE_PDF: whether the export succeeded, with path or error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pdf: Option<serde_json::Value>,
}

#[tauri::command]
fn smoke_report(app: AppHandle, report: SmokeReport) {
    if !app.state::<AppState>().smoke {
        return;
    }
    let pdf_failed = report.pdf.as_ref().is_some_and(|p| p.get("ok") != Some(&serde_json::Value::Bool(true)));
    let failed = !report.ok || report.diagrams_failed > 0 || report.images_failed > 0 || report.math_failed || pdf_failed || !report.media_errors.is_empty();
    println!("{}", serde_json::to_string(&report).unwrap_or_default());
    app.exit(i32::from(failed));
}

// ---------------------------------------------------------------------------

fn initial_path() -> Option<PathBuf> {
    let arg = std::env::args_os().skip(1).find(|a| !a.to_string_lossy().starts_with('-'))?;
    let p = PathBuf::from(arg);
    Some(std::path::absolute(&p).unwrap_or(p))
}

/// The webview may only show the app itself. Everything a document links to
/// goes through `open_link`; this catches anything that slips past it.
fn navigation_allowed(url: &Url) -> bool {
    let dev_server = cfg!(dev) && url.scheme() == "http" && url.host_str() == Some("localhost");
    dev_server
        || url.scheme() == "tauri"
        || (matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost"))
}

fn main() {
    tauri::Builder::default()
        .manage(Initial(Mutex::new((initial_path(), false))))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("doc", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || responder.respond(protocol::serve(&app, &request)));
        })
        .setup(|app| {
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let settings = Settings::load(&settings_path);
            let recent = settings.recent.clone();
            app.manage(AppState {
                current: Mutex::new(None),
                settings: Mutex::new(settings),
                settings_path,
                smoke: std::env::var_os("DOCVIEW_SMOKE").is_some(),
                recent_menu: Mutex::new(None),
            });
            let handle = app.handle();
            let (menu_bar, recent_menu) = menu::build(handle, &recent)?;
            handle.set_menu(menu_bar)?;
            *handle.state::<AppState>().recent_menu.lock().unwrap() = Some(recent_menu);
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("docview")
                .inner_size(1100.0, 820.0)
                .min_inner_size(480.0, 320.0)
                .on_navigation(|url| {
                    let ok = navigation_allowed(url);
                    if !ok {
                        eprintln!("blocked navigation to {url}");
                    }
                    ok
                })
                .build()?;
            Ok(())
        })
        .on_menu_event(menu::handle)
        .invoke_handler(tauri::generate_handler![
            ui_ready,
            open_path,
            show_open_dialog,
            reload,
            save_view,
            watch_dependencies,
            find_bibtex,
            external_tools,
            save_external_tools,
            render_external,
            render_diagram,
            print::print_document,
            print::export_pdf,
            open_link,
            smoke_report
        ])
        .build(tauri::generate_context!())
        .expect("error while building docview")
        .run(|_app, _event| {
            // macOS: Finder ("Open With", double-click, drag onto the Dock
            // icon) sends the files as an event, not on the command line.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                if let Some(path) = urls.iter().rev().find_map(|u| u.to_file_path().ok()) {
                    open_from_system(_app, path);
                }
            }
        });
}

/// A document handed over by the system: opened now if the page is ready,
/// otherwise as soon as it is (ui_ready).
#[cfg(target_os = "macos")]
fn open_from_system(app: &AppHandle, path: PathBuf) {
    let initial = app.state::<Initial>();
    let mut slot = initial.0.lock().unwrap();
    if !slot.1 {
        slot.0 = Some(path);
        return;
    }
    drop(slot);
    let app = app.clone();
    // open_document reports failures to the page itself (doc:error).
    std::thread::spawn(move || {
        let _ = open_document(&app, &path, None, false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_is_limited_to_the_app() {
        assert!(navigation_allowed(&Url::parse("tauri://localhost/index.html").unwrap()));
        assert!(navigation_allowed(&Url::parse("http://tauri.localhost/").unwrap()));
        assert!(!navigation_allowed(&Url::parse("https://example.com/").unwrap()));
        assert!(!navigation_allowed(&Url::parse("file:///etc/passwd").unwrap()));
        assert!(!navigation_allowed(&Url::parse("doc://localhost/x.png").unwrap()));
    }
}
