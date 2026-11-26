//! Reading a file and converting what is converted in Rust (RST, Markdown).
//! AsciiDoc is converted in the webview by asciidoctor.js.

use docview_core::{Format, markdown};
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

/// Refuse to load anything larger than this into a webview.
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Diag {
    pub line: usize,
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
}

pub fn load(path: &Path) -> Result<LoadedDocument, String> {
    let t0 = Instant::now();
    let shown = path.display();
    let format = Format::detect(path).ok_or_else(|| format!("{shown}: not an AsciiDoc, RST or Markdown file"))?;
    let meta = std::fs::metadata(path).map_err(|e| format!("{shown}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{shown}: not a regular file"));
    }
    if meta.len() > MAX_DOCUMENT_BYTES {
        return Err(format!("{shown}: file is larger than {} MiB", MAX_DOCUMENT_BYTES >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{shown}: {e}"))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (html, diagnostics) = match format {
        Format::Rst => {
            let (html, diags) = docview_rst::render(&text);
            let diags = diags
                .into_iter()
                .map(|d| Diag { line: d.line, severity: format!("{:?}", d.severity), message: d.message })
                .collect();
            (Some(html), diags)
        }
        Format::Markdown => (Some(markdown::render(&text)), Vec::new()),
        Format::Asciidoc => (None, Vec::new()),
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rst_and_markdown_are_rendered_in_rust() {
        let dir = tempfile::tempdir().unwrap();
        let rst = dir.path().join("t.rst");
        std::fs::write(&rst, "Title\n=====\n\nHello.\n").unwrap();
        assert!(load(&rst).unwrap().html.unwrap().contains("<h1>Title</h1>"));
        let md = dir.path().join("t.md");
        std::fs::write(&md, "# Hi\n").unwrap();
        assert!(load(&md).unwrap().html.unwrap().contains("<h1 id=\"hi\""));
    }

    #[test]
    fn refuses_unknown_types_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("notes.txt");
        std::fs::write(&txt, "x").unwrap();
        assert!(load(&txt).is_err());
        let d = dir.path().join("x.md");
        std::fs::create_dir(&d).unwrap();
        assert!(load(&d).unwrap_err().contains("not a regular file"));
    }
}
