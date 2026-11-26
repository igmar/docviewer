// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tauri::{Manager, State, WebviewWindow};

/// Refuse to load anything larger than this; a viewer has no business
/// slurping multi-hundred-megabyte files into a webview.
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    Asciidoc,
    Rst,
    Markdown,
    Unknown,
}

fn detect(path: &Path) -> Format {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "adoc" | "asciidoc" | "asc" => Format::Asciidoc,
        "rst" | "rest" => Format::Rst,
        "md" | "markdown" | "mdown" | "mkd" => Format::Markdown,
        _ => Format::Unknown,
    }
}

#[derive(Serialize)]
struct Diag {
    line: usize,
    severity: String,
    message: String,
}

/// Mirrored by `LoadedDocument` in ui/src/main.ts.
#[derive(Serialize)]
struct LoadedDocument {
    path: String,
    name: String,
    format: Format,
    text: String,
    /// Pre-rendered HTML for formats converted in Rust (RST now, Markdown in M1).
    html: Option<String>,
    diagnostics: Vec<Diag>,
    load_ms: f64,
}

fn load(path: &Path) -> Result<LoadedDocument, String> {
    let t0 = Instant::now();
    let shown = path.display();
    let meta = std::fs::metadata(path).map_err(|e| format!("{shown}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{shown}: not a regular file"));
    }
    if meta.len() > MAX_DOCUMENT_BYTES {
        return Err(format!("{shown}: file is larger than {} MiB", MAX_DOCUMENT_BYTES >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{shown}: {e}"))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let format = detect(path);
    let (html, diagnostics) = match format {
        Format::Rst => {
            let (html, diags) = docview_rst::render(&text);
            let diags = diags
                .into_iter()
                .map(|d| Diag { line: d.line, severity: format!("{:?}", d.severity), message: d.message })
                .collect();
            (Some(html), diags)
        }
        _ => (None, Vec::new()),
    };
    Ok(LoadedDocument {
        path: path.to_string_lossy().into_owned(),
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        format,
        text,
        html,
        diagnostics,
        load_ms: t0.elapsed().as_secs_f64() * 1000.0,
    })
}

fn load_into(window: &WebviewWindow, path: &Path) -> Result<LoadedDocument, String> {
    let doc = load(path)?;
    let _ = window.set_title(&format!("{} — docview", doc.name));
    Ok(doc)
}

/// Path given on the command line, resolved against the launch directory.
struct InitialPath(Option<PathBuf>);

#[tauri::command]
async fn initial_document(
    initial: State<'_, InitialPath>,
    window: WebviewWindow,
) -> Result<Option<LoadedDocument>, String> {
    match &initial.0 {
        Some(p) => load_into(&window, p).map(Some),
        None => Ok(None),
    }
}

// M0: any path the UI sends is read. M1 replaces this with the sandboxed
// doc:// protocol and an explicit "documents the user opened" allowlist.
#[tauri::command]
async fn open_document(path: String, window: WebviewWindow) -> Result<LoadedDocument, String> {
    load_into(&window, Path::new(&path))
}

/// Smoke-test mode (`DOCVIEW_SMOKE=1`): the frontend reports what it rendered
/// and the app prints it as one JSON line and exits. Non-zero exit if
/// conversion failed or any diagram failed. Used to check rendering inside the
/// real webview (WebKitGTK/WKWebView/WebView2) from scripts and CI.
#[derive(serde::Deserialize, Serialize)]
struct SmokeReport {
    name: String,
    format: String,
    ok: bool,
    convert_ms: f64,
    total_ms: f64,
    diagrams: u32,
    diagrams_failed: u32,
    messages: u32,
    text_chars: u32,
    user_agent: String,
}

#[tauri::command]
fn smoke_enabled() -> bool {
    std::env::var_os("DOCVIEW_SMOKE").is_some()
}

#[tauri::command]
fn smoke_report(report: SmokeReport, app: tauri::AppHandle) {
    if !smoke_enabled() {
        return;
    }
    let failed = !report.ok || report.diagrams_failed > 0;
    println!("{}", serde_json::to_string(&report).unwrap_or_default());
    app.exit(i32::from(failed));
}

fn initial_path() -> Option<PathBuf> {
    let arg = std::env::args_os().skip(1).find(|a| !a.to_string_lossy().starts_with('-'))?;
    let p = PathBuf::from(arg);
    Some(std::path::absolute(&p).unwrap_or(p))
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(InitialPath(initial_path()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![initial_document, open_document, smoke_enabled, smoke_report])
        .run(tauri::generate_context!())
        .expect("error while running docview");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_formats_case_insensitively() {
        assert_eq!(detect(Path::new("a/B.ADOC")), Format::Asciidoc);
        assert_eq!(detect(Path::new("x.rst")), Format::Rst);
        assert_eq!(detect(Path::new("README.md")), Format::Markdown);
        assert_eq!(detect(Path::new("Makefile")), Format::Unknown);
    }

    #[test]
    fn rst_is_rendered_in_rust() {
        let dir = std::env::temp_dir().join(format!("docview-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("t.rst");
        std::fs::write(&f, "Title\n=====\n\nHello.\n").unwrap();
        let doc = load(&f).unwrap();
        assert_eq!(doc.format, Format::Rst);
        assert!(doc.html.unwrap().contains("<h1>Title</h1>"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
