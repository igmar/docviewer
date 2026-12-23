//! Reading a file and converting what is converted in Rust (RST, Markdown).
//! AsciiDoc is converted in the webview by asciidoctor.js.

use docview_core::{Format, markdown, sandbox};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Refuse to load anything larger than this into a webview.
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;
/// Included files are smaller still.
const MAX_INCLUDE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Diag {
    pub line: usize,
    /// Included file the line refers to (None: the document itself).
    pub file: Option<String>,
    pub severity: String,
    pub message: String,
}

/// Mirrored by `LoadedDocument` in ui/src/types.ts.
#[derive(Debug, Clone, Serialize)]
pub struct LoadedDocument {
    pub path: String,
    pub name: String,
    pub format: Format,
    pub text: String,
    /// Pre-rendered, sanitized HTML for formats converted in Rust.
    pub html: Option<String>,
    pub diagnostics: Vec<Diag>,
    pub load_ms: f64,
    /// The document's directory relative to its root, URL-encoded with a
    /// trailing `/`: `doc://localhost/<base>` is the base for relative
    /// references (includes, images). Set by the caller, which knows the root.
    pub base: String,
    /// Files read while converting (RST includes), for live reload.
    #[serde(skip)]
    pub dependencies: Vec<PathBuf>,
    /// RST with sphinxcontrib-bibtex citations: the .bib files and styles
    /// from the project's conf.py.
    pub bibtex: Option<crate::sphinx::Bibtex>,
}

/// RST file access: relative to the including file, confined to the root.
struct SandboxResolver<'a> {
    root: &'a Path,
    main: &'a Path,
}

impl docview_rst::Resolver for SandboxResolver<'_> {
    fn read(&self, from: Option<&str>, path: &str) -> Result<(String, String), String> {
        let from = from.map(Path::new).unwrap_or(self.main);
        let base = from.parent().unwrap_or(self.root);
        let file = sandbox::resolve_in_root(self.root, base, path).map_err(|e| e.to_string())?;
        let len = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
        if len > MAX_INCLUDE_BYTES {
            return Err(format!("larger than {} MiB", MAX_INCLUDE_BYTES >> 20));
        }
        let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
        Ok((file.to_string_lossy().into_owned(), String::from_utf8_lossy(&bytes).into_owned()))
    }
}

/// Load and convert `path`; `root` confines what includes may read.
pub fn load(path: &Path, root: &Path) -> Result<LoadedDocument, String> {
    let t0 = Instant::now();
    let shown = path.display();
    let format = Format::detect(path).ok_or_else(|| format!("{shown}: not an AsciiDoc, RST, Markdown or PDF file"))?;
    let meta = std::fs::metadata(path).map_err(|e| format!("{shown}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{shown}: not a regular file"));
    }
    if meta.len() > MAX_DOCUMENT_BYTES {
        return Err(format!("{shown}: file is larger than {} MiB", MAX_DOCUMENT_BYTES >> 20));
    }
    // A PDF is not read here: the page fetches its bytes through doc://.
    let bytes = if format == Format::Pdf { Vec::new() } else { std::fs::read(path).map_err(|e| format!("{shown}: {e}"))? };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut dependencies = Vec::new();
    let mut bibtex = None;
    let (html, diagnostics) = match format {
        Format::Rst => {
            let resolver = SandboxResolver { root, main: path };
            let sanitize = markdown::sanitize_html;
            let opts = docview_rst::Options { resolver: Some(&resolver), sanitize_html: Some(&sanitize) };
            let r = docview_rst::render(&text, &opts);
            dependencies = r.dependencies.into_iter().map(PathBuf::from).collect();
            if r.html.contains("vw-cite-src") || r.html.contains("vw-bibliography-src") {
                bibtex = crate::sphinx::bibtex(path, root);
                if let Some(b) = &bibtex {
                    dependencies.extend(b.dependencies.iter().cloned());
                }
            }
            let diags = r
                .diagnostics
                .into_iter()
                .map(|d| Diag {
                    line: d.line,
                    file: d.file.map(|f| display_relative(&f, path)),
                    severity: format!("{:?}", d.severity),
                    message: d.message,
                })
                .collect();
            (Some(r.html), diags)
        }
        Format::Markdown => (Some(markdown::render(&text)), Vec::new()),
        Format::Asciidoc | Format::Pdf => (None, Vec::new()),
    };
    Ok(LoadedDocument {
        path: path.to_string_lossy().into_owned(),
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        format,
        text,
        html,
        diagnostics,
        load_ms: t0.elapsed().as_secs_f64() * 1000.0,
        base: String::new(),
        dependencies,
        bibtex,
    })
}

/// An included file's path relative to the document's directory, if inside it.
fn display_relative(file: &str, doc: &Path) -> String {
    let dir = doc.parent().and_then(|d| d.canonicalize().ok());
    match dir.as_deref().and_then(|d| Path::new(file).strip_prefix(d).ok()) {
        Some(rel) => rel.to_string_lossy().into_owned(),
        None => file.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rst_and_markdown_are_rendered_in_rust() {
        let dir = tempfile::tempdir().unwrap();
        let rst = dir.path().join("t.rst");
        std::fs::write(&rst, "Title\n=====\n\nHello.\n").unwrap();
        assert!(load(&rst, dir.path()).unwrap().html.unwrap().contains("<h1 class=\"title\""));
        let md = dir.path().join("t.md");
        std::fs::write(&md, "# Hi\n").unwrap();
        assert!(load(&md, dir.path()).unwrap().html.unwrap().contains("<h1 id=\"hi\""));
    }

    #[test]
    fn rst_includes_are_sandboxed_sanitized_and_tracked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(dir.path().join("secret.txt"), "TOP SECRET").unwrap();
        std::fs::write(root.join("sub/part.rst"), "Included *text*.\n").unwrap();
        let doc = root.join("doc.rst");
        std::fs::write(
            &doc,
            ".. include:: sub/part.rst\n\n.. include:: ../secret.txt\n   :literal:\n\n.. raw:: html\n\n   <b onclick=\"x()\">raw</b><script>bad()</script>\n",
        )
        .unwrap();
        let d = load(&doc, &root).unwrap();
        let html = d.html.unwrap();
        assert!(html.contains("Included <em>text</em>."), "{html}");
        assert!(!html.contains("TOP SECRET"), "{html}");
        assert!(d.diagnostics.iter().any(|x| x.message.contains("outside the document root")), "{:?}", d.diagnostics);
        assert!(html.contains("<b>raw</b>") && !html.contains("onclick") && !html.contains("<script"), "{html}");
        assert_eq!(d.dependencies, vec![root.join("sub/part.rst").canonicalize().unwrap()]);
    }

    #[test]
    fn refuses_unknown_types_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("notes.txt");
        std::fs::write(&txt, "x").unwrap();
        assert!(load(&txt, dir.path()).is_err());
        let d = dir.path().join("x.md");
        std::fs::create_dir(&d).unwrap();
        assert!(load(&d, dir.path()).unwrap_err().contains("not a regular file"));
    }
}
