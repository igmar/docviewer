//! Printing and PDF export.
//!
//! Printing uses the webview's native print dialog. PDF export drives
//! WebKitGTK's print operation without a dialog, using GTK's "Print to File"
//! printer with a PDF output URI. Both print the page with its print
//! stylesheet (ui/src/print.css).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Generous: large documents take a while to paginate.
const EXPORT_TIMEOUT: Duration = Duration::from_secs(300);

#[tauri::command]
pub fn print_document(app: AppHandle) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("no window")?;
    window.print().map_err(|e| e.to_string())
}

/// Export the current document as PDF. Without `path`, asks where to save
/// (defaulting to the document's folder and name). Returns the written path,
/// or `None` if the user cancelled the dialog.
#[tauri::command]
pub async fn export_pdf(app: AppHandle, path: Option<String>) -> Result<Option<String>, String> {
    let target = match path {
        Some(p) => PathBuf::from(p),
        None => match ask_target(&app).await {
            Some(p) => p,
            None => return Ok(None),
        },
    };
    let target = std::path::absolute(&target).map_err(|e| e.to_string())?;
    let window = app.get_webview_window("main").ok_or("no window")?;
    let (tx, rx) = mpsc::channel();
    export(&window, &target, tx)?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(EXPORT_TIMEOUT))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "PDF export timed out".to_string())??;
    Ok(Some(target.to_string_lossy().into_owned()))
}

/// Save dialog defaulting to `<document dir>/<document name>.pdf`.
async fn ask_target(app: &AppHandle) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let current = app.state::<crate::AppState>().current.lock().unwrap().as_ref().map(|c| c.path.clone());
    let mut dialog = app.dialog().file().add_filter("PDF", &["pdf"]);
    if let Some(doc) = &current {
        if let Some(dir) = doc.parent() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(stem) = doc.file_stem() {
            dialog = dialog.set_file_name(format!("{}.pdf", stem.to_string_lossy()));
        }
    }
    let (tx, rx) = mpsc::channel();
    dialog.save_file(move |f| {
        let _ = tx.send(f.and_then(|f| f.into_path().ok()));
    });
    tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten()).await.ok().flatten().map(with_pdf_extension)
}

fn with_pdf_extension(p: PathBuf) -> PathBuf {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) { p } else { p.with_extension("pdf") }
}

#[cfg(target_os = "linux")]
fn export(window: &tauri::WebviewWindow, target: &Path, done: mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    use std::cell::RefCell;
    use std::rc::Rc;
    use webkit2gtk::{PrintOperation, PrintOperationExt};

    let uri = url_from_path(target)?;
    window
        .with_webview(move |wv| {
            let op = PrintOperation::new(&wv.inner());
            let settings = gtk::PrintSettings::new();
            // GTK's file printer is named in the user's language
            // ("Afdrukken naar bestand" in Dutch); look the name up the same way.
            settings.set_printer(&glib::dgettext(Some("gtk30"), "Print to File"));
            settings.set("output-uri", Some(&uri));
            settings.set("output-file-format", Some("pdf"));
            op.set_print_settings(&settings);

            // The operation must stay alive until it reports back; the
            // handlers hold it and release it when done.
            let keep: Rc<RefCell<Option<PrintOperation>>> = Rc::new(RefCell::new(Some(op.clone())));
            let done = Rc::new(RefCell::new(Some(done)));
            {
                let (keep, done) = (keep.clone(), done.clone());
                op.connect_finished(move |_| {
                    if let Some(tx) = done.borrow_mut().take() {
                        let _ = tx.send(Ok(()));
                    }
                    keep.borrow_mut().take();
                });
            }
            op.connect_failed(move |_, err| {
                if let Some(tx) = done.borrow_mut().take() {
                    let _ = tx.send(Err(format!("PDF export failed: {err}")));
                }
                keep.borrow_mut().take();
            });
            op.print();
        })
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "linux"))]
fn export(_: &tauri::WebviewWindow, _: &Path, _: mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    Err("PDF export is only implemented on Linux".into())
}

/// `file://` URL for an absolute path, percent-encoding everything but
/// unreserved characters and `/`.
#[cfg(any(target_os = "linux", test))]
fn url_from_path(p: &Path) -> Result<String, String> {
    let s = p.to_str().ok_or("PDF path is not valid UTF-8")?;
    let mut out = String::from("file://");
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_are_encoded() {
        assert_eq!(url_from_path(Path::new("/tmp/my doc é.pdf")).unwrap(), "file:///tmp/my%20doc%20%C3%A9.pdf");
    }

    #[test]
    fn pdf_extension_is_added() {
        assert_eq!(with_pdf_extension(PathBuf::from("/a/b")), PathBuf::from("/a/b.pdf"));
        assert_eq!(with_pdf_extension(PathBuf::from("/a/b.PDF")), PathBuf::from("/a/b.PDF"));
    }
}
