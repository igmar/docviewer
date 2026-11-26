//! reStructuredText parser and HTML writer for docview.
//!
//! M0 skeleton: sections, paragraphs, transitions and grid tables. See
//! `viewer-plan.adoc` section 3a for the v1 scope.

pub mod ast;
mod grid;
mod html;
mod parser;

pub use ast::{Diagnostic, Document, Severity};
pub use html::to_html;
pub use parser::parse;

/// Convenience: parse and render in one call.
pub fn render(src: &str) -> (String, Vec<Diagnostic>) {
    let (doc, diags) = parse(src);
    (to_html(&doc), diags)
}
