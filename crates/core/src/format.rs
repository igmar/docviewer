use serde::Serialize;
use std::path::Path;

/// Document formats the viewer renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Asciidoc,
    Rst,
    Markdown,
    /// Shown as is (pdf.js in the webview); nothing is converted.
    Pdf,
}

const EXTENSIONS: &[(&str, Format)] = &[
    ("adoc", Format::Asciidoc),
    ("asciidoc", Format::Asciidoc),
    ("asc", Format::Asciidoc),
    ("rst", Format::Rst),
    ("rest", Format::Rst),
    ("md", Format::Markdown),
    ("markdown", Format::Markdown),
    ("mdown", Format::Markdown),
    ("mkd", Format::Markdown),
    ("pdf", Format::Pdf),
];

impl Format {
    /// Detect by file extension (case-insensitive). `None` for anything else.
    pub fn detect(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        EXTENSIONS.iter().find(|(e, _)| *e == ext).map(|(_, f)| *f)
    }

    /// All recognised extensions, e.g. for an open-file dialog filter.
    pub fn extensions() -> impl Iterator<Item = &'static str> {
        EXTENSIONS.iter().map(|(e, _)| *e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_case_insensitively() {
        assert_eq!(Format::detect(Path::new("a/B.ADOC")), Some(Format::Asciidoc));
        assert_eq!(Format::detect(Path::new("x.rst")), Some(Format::Rst));
        assert_eq!(Format::detect(Path::new("README.md")), Some(Format::Markdown));
        assert_eq!(Format::detect(Path::new("Manual.PDF")), Some(Format::Pdf));
        assert_eq!(Format::detect(Path::new("Makefile")), None);
        assert_eq!(Format::detect(Path::new("notes.txt")), None);
    }
}
