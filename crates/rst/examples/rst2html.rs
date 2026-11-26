//! `cargo run -p docview-rst --example rst2html FILE` — prints HTML and
//! diagnostics. Includes are read from disk relative to the including file
//! (no sandbox: this is a development tool).
use std::path::{Path, PathBuf};

struct Fs {
    main: PathBuf,
}

impl docview_rst::Resolver for Fs {
    fn read(&self, from: Option<&str>, path: &str) -> Result<(String, String), String> {
        let base = from.map(PathBuf::from).unwrap_or_else(|| self.main.clone());
        let p = base.parent().unwrap_or(Path::new(".")).join(path);
        let p = p.canonicalize().map_err(|e| format!("{}: {e}", p.display()))?;
        let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        Ok((p.to_string_lossy().into_owned(), text))
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: rst2html FILE");
    let src = std::fs::read_to_string(&path).expect("read");
    let fs = Fs { main: PathBuf::from(&path) };
    let sanitize = |h: &str| h.to_string();
    let r = docview_rst::render(&src, &docview_rst::Options { resolver: Some(&fs), sanitize_html: Some(&sanitize) });
    print!("{}", r.html);
    for d in r.diagnostics {
        eprintln!("{}:{}: {:?}: {}", d.file.as_deref().unwrap_or(&path), d.line, d.severity, d.message);
    }
}
