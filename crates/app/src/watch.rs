//! Live reload: watch the directories of the document and its dependencies
//! (editors often replace files by rename, which a watch on the file itself
//! would miss) and call back once per burst of changes to any of those files.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// Changes closer together than this are treated as one save.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// Watch `files`; `on_change` runs on a background thread after each burst of
/// changes. Dropping the returned watcher stops the thread.
pub fn watch_files(files: &[PathBuf], on_change: impl Fn() + Send + 'static) -> notify::Result<RecommendedWatcher> {
    watch_files_debounced(files, DEBOUNCE, on_change)
}

fn watch_files_debounced(
    files: &[PathBuf],
    debounce: Duration,
    on_change: impl Fn() + Send + 'static,
) -> notify::Result<RecommendedWatcher> {
    let files: BTreeSet<PathBuf> = files.iter().cloned().collect();
    let dirs: BTreeSet<&Path> = files.iter().filter_map(|f| f.parent()).collect();
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    for dir in dirs {
        watcher.watch(dir, RecursiveMode::NonRecursive)?;
    }

    std::thread::Builder::new()
        .name("docview-watch".into())
        .spawn(move || {
            while let Ok(event) = rx.recv() {
                if !concerns(&event, &files) {
                    continue;
                }
                loop {
                    match rx.recv_timeout(debounce) {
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

fn concerns(event: &notify::Result<notify::Event>, files: &BTreeSet<PathBuf>) -> bool {
    match event {
        Ok(e) => !matches!(e.kind, EventKind::Access(_)) && e.paths.iter().any(|p| files.contains(p)),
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

    /// Wider than the app's window: on a loaded CI runner the events of a
    /// quick burst of writes can arrive more than 150 ms apart.
    const TEST_DEBOUNCE: Duration = Duration::from_millis(600);

    #[test]
    fn document_and_dependencies_trigger_reloads_other_files_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir(root.join("chapters")).unwrap();
        let doc = root.join("doc.adoc");
        let inc = root.join("chapters/one.adoc");
        std::fs::write(&doc, "v1").unwrap();
        std::fs::write(&inc, "i1").unwrap();
        // macOS (FSEvents) reports changes with a delay, so writes made just
        // before watching starts can arrive afterwards; let them settle.
        if cfg!(target_os = "macos") {
            std::thread::sleep(Duration::from_secs(1));
        }
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        let _w = watch_files_debounced(&[doc.clone(), inc.clone()], TEST_DEBOUNCE, move || {
            c.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();

        std::fs::write(root.join("other.adoc"), "x").unwrap();
        std::fs::write(root.join("chapters/two.adoc"), "x").unwrap();
        std::thread::sleep(TEST_DEBOUNCE * 2);
        assert_eq!(count.load(Ordering::SeqCst), 0, "unrelated file triggered a reload");

        for i in 0..5 {
            std::fs::write(&doc, format!("v{i}")).unwrap();
        }
        assert!(wait_for(&count, 1));
        std::thread::sleep(TEST_DEBOUNCE * 2);
        assert_eq!(count.load(Ordering::SeqCst), 1, "burst was not debounced");

        // Editor-style save of the include: temp file renamed over it.
        let tmp = root.join("chapters/.one.adoc.swp");
        std::fs::write(&tmp, "i2").unwrap();
        std::fs::rename(&tmp, &inc).unwrap();
        assert!(wait_for(&count, 2), "change to an include was missed");
    }
}
