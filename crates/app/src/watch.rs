//! Live reload: watch the document's directory (editors often replace files
//! by rename, which a watch on the file itself would miss) and call back once
//! per burst of changes to that file.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::ffi::OsString;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// Changes closer together than this are treated as one save.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// Watch `path`; `on_change` runs on a background thread after each burst of
/// changes. Dropping the returned watcher stops the thread.
pub fn watch_file(path: &Path, on_change: impl Fn() + Send + 'static) -> notify::Result<RecommendedWatcher> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name: OsString = path.file_name().unwrap_or_default().to_owned();
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    watcher.watch(dir, RecursiveMode::NonRecursive)?;

    std::thread::Builder::new()
        .name("docview-watch".into())
        .spawn(move || {
            while let Ok(event) = rx.recv() {
                if !concerns(&event, &name) {
                    continue;
                }
                loop {
                    match rx.recv_timeout(DEBOUNCE) {
                        Ok(_) => continue,
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                on_change();
            }
        })
        .map_err(notify::Error::io)?;
    Ok(watcher)
}

fn concerns(event: &notify::Result<notify::Event>, name: &OsString) -> bool {
    match event {
        Ok(e) => {
            !matches!(e.kind, EventKind::Access(_))
                && e.paths.iter().any(|p| p.file_name() == Some(name.as_os_str()))
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    fn wait_for(count: &AtomicUsize, n: usize) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if count.load(Ordering::SeqCst) >= n {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn burst_of_writes_and_rename_replace_trigger_reloads_other_files_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let doc = dir.path().join("doc.md");
        std::fs::write(&doc, "v1").unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        let _w = watch_file(&doc, move || {
            c.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();

        std::fs::write(dir.path().join("other.md"), "x").unwrap();
        std::thread::sleep(DEBOUNCE * 3);
        assert_eq!(count.load(Ordering::SeqCst), 0, "unrelated file triggered a reload");

        for i in 0..5 {
            std::fs::write(&doc, format!("v{i}")).unwrap();
        }
        assert!(wait_for(&count, 1));
        std::thread::sleep(DEBOUNCE * 3);
        assert_eq!(count.load(Ordering::SeqCst), 1, "burst was not debounced");

        // Editor-style save: write a temp file, rename over the document.
        let tmp = dir.path().join(".doc.md.swp");
        std::fs::write(&tmp, "v9").unwrap();
        std::fs::rename(&tmp, &doc).unwrap();
        assert!(wait_for(&count, 2), "rename-replace was missed");
    }
}
