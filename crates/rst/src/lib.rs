//! reStructuredText parser and HTML writer for docview.
//!
//! Scope: `viewer-plan.adoc` section 3a. Anything recognised but not
//! rendered comes out verbatim with an "unsupported" badge; problems are
//! reported as [`Diagnostic`]s instead of failing.

pub mod ast;
mod date;
mod directives;
mod grid;
mod html;
mod inline;
mod parser;
mod sphinx_ext;
mod tables;

pub use ast::{Diagnostic, Document, Severity};

/// File access for `include`, `literalinclude`, `csv-table :file:`, ...
pub trait Resolver {
    /// Read `path` as written in the document, relative to the file `from`
    /// (an id previously returned by this resolver; `None` = the main
    /// document). Returns a stable id for the file and its text.
    fn read(&self, from: Option<&str>, path: &str) -> Result<(String, String), String>;
}

#[derive(Default, Clone, Copy)]
pub struct Options<'a> {
    pub resolver: Option<&'a dyn Resolver>,
    /// Sanitizer for `.. raw:: html`; without one, raw HTML is dropped.
    pub sanitize_html: Option<&'a dyn Fn(&str) -> String>,
}

pub struct Rendered {
    pub html: String,
    pub diagnostics: Vec<Diagnostic>,
    /// Ids of files read through the resolver (for live reload).
    pub dependencies: Vec<String>,
}

pub fn parse(src: &str, opts: &Options) -> (Document, Vec<Diagnostic>) {
    let mut p = parser::Parser::new(opts);
    let lines = parser::lines_of(src, 0);
    let items = p.body(&lines, true);
    let mut children = parser::nest(&mut p, items);
    mark_docinfo(&mut children);
    let title = promote_title(&mut children);
    let doc = Document { title, children, defs: std::mem::take(&mut p.defs), dependencies: std::mem::take(&mut p.deps) };
    (doc, p.diags)
}

pub fn render(src: &str, opts: &Options) -> Rendered {
    let (doc, mut diagnostics) = parse(src, opts);
    let (html, mut more) = html::write(&doc);
    diagnostics.append(&mut more);
    diagnostics.sort_by_key(|d| (d.file.is_some(), d.line));
    Rendered { html, diagnostics, dependencies: doc.dependencies }
}

/// A field list right after the document title (or at the very start) is
/// bibliographic information.
fn mark_docinfo(children: &mut [ast::Block]) {
    use ast::Block;
    let first = children.iter_mut().find(|b| !matches!(b, Block::Target { .. } | Block::SectNum { .. }));
    let target = match first {
        Some(Block::Section(s)) => s.children.iter_mut().find(|b| !matches!(b, Block::Target { .. })),
        other => other,
    };
    if let Some(Block::FieldList { docinfo, .. }) = target {
        *docinfo = true;
    }
}

/// docutils' DocTitle transform: when the document's only top-level
/// element (apart from targets and settings) is a section, that section's
/// title becomes the document title and its contents move up one level.
fn promote_title(children: &mut Vec<ast::Block>) -> Option<(Vec<ast::Inline>, String)> {
    use ast::Block;
    let is_pre = |b: &Block| matches!(b, Block::Target { .. } | Block::SectNum { .. });
    let k = children.iter().position(|b| !is_pre(b))?;
    if k + 1 != children.len() || !matches!(children[k], Block::Section(_)) {
        return None;
    }
    let Block::Section(sec) = children.remove(k) else { unreachable!() };
    fn lift(blocks: &mut [Block]) {
        for b in blocks {
            if let Block::Section(s) = b {
                s.level -= 1;
                lift(&mut s.children);
            }
        }
    }
    let mut body = sec.children;
    lift(&mut body);
    children.extend(body);
    Some((sec.title, sec.id))
}

/// docutils-style id: lowercase alphanumeric runs joined by '-'.
pub fn slug(text: &str) -> String {
    let mut s = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() { "section".into() } else { s }
}
