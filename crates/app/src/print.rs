//! Printing and PDF export.
//!
//! Printing uses the webview's native print dialog. PDF export runs the
//! webview's own print operation without a dialog, saving to a file:
//! WebKitGTK with GTK's "Print to File" printer and a PDF output URI on
//! Linux, WKWebView's NSPrintOperation with the "save" job disposition on
//! macOS, WebView2's PrintToPdf on Windows. Both print the page with its print stylesheet (ui/src/print.css).
//! WebKit ignores the stylesheet's `@page` margins, so the export sets the
//! same margins on the print operation itself.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Page margins in millimetres (top, right, bottom, left), as in the
/// `@page` rule of ui/src/print.css.
const MARGINS_MM: [f64; 4] = [18.0, 16.0, 20.0, 16.0];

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
    // A PDF is exported as itself, not re-printed from its rendered pages.
    let current = app.state::<crate::AppState>().current.lock().unwrap().as_ref().map(|c| c.path.clone());
    if let Some(source) = current.filter(|p| docview_core::Format::detect(p) == Some(docview_core::Format::Pdf)) {
        let same = matches!((source.canonicalize(), target.canonicalize()), (Ok(a), Ok(b)) if a == b);
        if !same {
            std::fs::copy(&source, &target).map_err(|e| format!("cannot write {}: {e}", target.display()))?;
        }
        return Ok(Some(target.to_string_lossy().into_owned()));
    }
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
            let page = gtk::PageSetup::new();
            let [top, right, bottom, left] = MARGINS_MM;
            page.set_top_margin(top, gtk::Unit::Mm);
            page.set_right_margin(right, gtk::Unit::Mm);
            page.set_bottom_margin(bottom, gtk::Unit::Mm);
            page.set_left_margin(left, gtk::Unit::Mm);
            op.set_page_setup(&page);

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

#[cfg(target_os = "macos")]
fn export(window: &tauri::WebviewWindow, target: &Path, done: mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    let target = target.to_path_buf();
    window
        .with_webview(move |wv| {
            // with_webview runs this on the main thread, as AppKit requires.
            if let Err(e) = macos::export(wv.inner(), wv.ns_window(), &target, done.clone()) {
                let _ = done.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::mpsc;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{define_class, sel, ClassType};
    use objc2_app_kit::{NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob, NSWindow};
    use objc2_foundation::{NSCopying, NSObject, NSString, NSURL};
    use objc2_web_kit::WKWebView;

    type Done = mpsc::Sender<Result<(), String>>;

    /// What the completion callback needs; boxed and passed as the
    /// operation's context pointer.
    struct Pending {
        done: Done,
        _op: Retained<NSPrintOperation>,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and this class
        // has no instances, ivars or Drop: only a class method.
        #[unsafe(super(NSObject))]
        #[name = "DocviewPdfExport"]
        struct ExportCallback;

        impl ExportCallback {
            /// `-[NSPrintOperation runOperationModalForWindow:delegate:didRunSelector:contextInfo:]`
            /// calls this once the PDF has been written (or not).
            #[unsafe(method(printOperationDidRun:success:contextInfo:))]
            fn did_run(_op: *mut AnyObject, success: Bool, context: *mut c_void) {
                // SAFETY: `context` is the Box leaked in `export`, and the
                // operation calls back exactly once.
                let pending = unsafe { Box::from_raw(context.cast::<Pending>()) };
                let result = if success.as_bool() { Ok(()) } else { Err("PDF export failed".to_string()) };
                let _ = pending.done.send(result);
            }
        }
    );

    pub fn export(webview: *mut c_void, window: *mut c_void, target: &Path, done: Done) -> Result<(), String> {
        if webview.is_null() || window.is_null() {
            return Err("no webview".into());
        }
        // SAFETY: on macOS, Tauri's PlatformWebview hands out its WKWebView
        // and NSWindow, alive for the duration of this main-thread callback.
        let (webview, window) = unsafe { (&*webview.cast::<WKWebView>(), &*window.cast::<NSWindow>()) };
        let path = target.to_str().ok_or("PDF path is not valid UTF-8")?;

        let info: Retained<NSPrintInfo> = NSPrintInfo::sharedPrintInfo().copy();
        // AppKit measures in points (1/72 inch).
        let [top, right, bottom, left] = super::MARGINS_MM.map(|mm| mm * 72.0 / 25.4);
        info.setTopMargin(top);
        info.setRightMargin(right);
        info.setBottomMargin(bottom);
        info.setLeftMargin(left);
        info.setHorizontallyCentered(false);
        info.setVerticallyCentered(false);
        // SAFETY: NSPrintSaveJob / NSPrintJobSavingURL are AppKit constants;
        // the dictionary maps print-info keys to objects (here an NSURL).
        unsafe {
            info.setJobDisposition(NSPrintSaveJob);
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let dict = info.dictionary();
            let _: () = objc2::msg_send![&*dict, setObject: &*url, forKey: NSPrintJobSavingURL];
        }

        // SAFETY: plain WebKit/AppKit calls on the main thread.
        unsafe {
            let op = webview.printOperationWithPrintInfo(&info);
            op.setShowsPrintPanel(false);
            op.setShowsProgressPanel(false);
            // On the main thread WebKit draws each page from whatever it has
            // received from the web process so far, which can leave content
            // out. On its own print thread it waits for each page's data.
            op.setCanSpawnSeparateThread(true);
            // WKWebView's print view starts with an empty frame, which
            // produces blank pages unless it is given the webview's size.
            if let Some(view) = op.view() {
                view.setFrame(webview.bounds());
            }
            let context = Box::into_raw(Box::new(Pending { done, _op: op.clone() }));
            // Synchronous runOperation() prints blank pages with WKWebView;
            // the window-modal variant lets WebKit lay out the pages first.
            op.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                window,
                Some(ExportCallback::class().as_ref()),
                Some(sel!(printOperationDidRun:success:contextInfo:)),
                context.cast(),
            );
        }
        Ok(())
    }
}

#[cfg(windows)]
fn export(window: &tauri::WebviewWindow, target: &Path, done: mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    let target = target.to_path_buf();
    window
        .with_webview(move |wv| {
            // with_webview runs this on the UI thread, which WebView2 requires.
            if let Err(e) = win::export(&wv.controller(), &wv.environment(), &target, done.clone()) {
                let _ = done.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
mod win {
    use std::path::Path;
    use std::sync::mpsc;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller, ICoreWebView2Environment, ICoreWebView2Environment6, ICoreWebView2_7,
        COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows_core::{Interface, HSTRING, PCWSTR};

    pub fn export(
        controller: &ICoreWebView2Controller,
        environment: &ICoreWebView2Environment,
        target: &Path,
        done: mpsc::Sender<Result<(), String>>,
    ) -> Result<(), String> {
        let err = |e: windows_core::Error| format!("PDF export: {e}");
        // SAFETY: plain WebView2 COM calls on the UI thread; the handler
        // owns everything it uses.
        unsafe {
            // PrintToPdf needs WebView2 runtime 92 or later.
            let webview = controller.CoreWebView2().map_err(err)?.cast::<ICoreWebView2_7>().map_err(err)?;
            let settings = environment.cast::<ICoreWebView2Environment6>().map_err(err)?.CreatePrintSettings().map_err(err)?;
            // WebView2 measures in inches.
            let [top, right, bottom, left] = super::MARGINS_MM.map(|mm| mm / 25.4);
            settings.SetMarginTop(top).map_err(err)?;
            settings.SetMarginRight(right).map_err(err)?;
            settings.SetMarginBottom(bottom).map_err(err)?;
            settings.SetMarginLeft(left).map_err(err)?;
            let (width, height) = paper_inches();
            settings.SetPageWidth(width).map_err(err)?;
            settings.SetPageHeight(height).map_err(err)?;
            settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT).map_err(err)?;
            settings.SetShouldPrintBackgrounds(true).map_err(err)?;
            settings.SetShouldPrintHeaderAndFooter(false).map_err(err)?;
            let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
                let _ = done.send(match result {
                    Ok(()) if ok => Ok(()),
                    Ok(()) => Err("PDF export failed".to_string()),
                    Err(e) => Err(format!("PDF export failed: {e}")),
                });
                Ok(())
            }));
            webview.PrintToPdf(&HSTRING::from(target.as_os_str()), &settings, &handler).map_err(err)?;
        }
        Ok(())
    }

    /// The user's paper size from the Windows region settings: US Letter
    /// where that is the norm, A4 otherwise (WebView2 defaults to Letter).
    fn paper_inches() -> (f64, f64) {
        use ::windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IPAPERSIZE, LOCALE_RETURN_NUMBER};
        let mut buf = [0u16; 2];
        // SAFETY: with LOCALE_RETURN_NUMBER the API writes one u32 (two u16s).
        let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_IPAPERSIZE | LOCALE_RETURN_NUMBER, Some(&mut buf)) };
        let size = u32::from(buf[0]) | (u32::from(buf[1]) << 16);
        // 1 = Letter, 5 = Legal (use Letter); 9 = A4.
        if n > 0 && matches!(size, 1 | 5) { (8.5, 11.0) } else { (210.0 / 25.4, 297.0 / 25.4) }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn export(_: &tauri::WebviewWindow, _: &Path, _: mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    Err("PDF export is not implemented on this platform".into())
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
