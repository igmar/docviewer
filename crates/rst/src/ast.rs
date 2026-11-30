//! Document tree produced by the parser and consumed by the writers.

/// 1-based, inclusive source line range (in the file named by the block's
/// diagnostics; spans of included content refer to the included file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    /// Promoted document title (a lone top-level section), with its id.
    pub title: Option<(Vec<Inline>, String)>,
    pub children: Vec<Block>,
    /// Definitions collected while parsing (targets, substitutions, ...).
    pub defs: Defs,
    /// Files pulled in by `include` / `literalinclude` / `:file:` options,
    /// as identified by the [`crate::Resolver`].
    pub dependencies: Vec<String>,
}

/// Where a named target points.
#[derive(Debug, Clone, PartialEq)]
pub enum TargetKind {
    /// An external URI.
    Uri(String),
    /// Another reference name (`.. _a: b_`).
    Indirect(String),
    /// A location in this document (element id).
    Internal(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Defs {
    /// Explicit and inline-defined named targets, by normalized name.
    pub targets: Vec<(String, TargetKind)>,
    /// Anonymous targets in document order.
    pub anonymous: Vec<TargetKind>,
    /// Substitution definitions by name (case-sensitive first, then folded).
    pub substitutions: Vec<(String, Substitution)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Substitution {
    Inline(Vec<Inline>),
    Image(Image),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Section(Section),
    Paragraph { content: Vec<Inline>, span: Span },
    Transition { span: Span },
    Table(Table),
    BulletList { items: Vec<Vec<Block>>, span: Span },
    EnumList { style: EnumStyle, start: u32, items: Vec<Vec<Block>>, span: Span },
    DefinitionList { items: Vec<DefItem>, span: Span, glossary: bool },
    FieldList { fields: Vec<Field>, docinfo: bool, span: Span },
    OptionList { items: Vec<(String, Vec<Block>)>, span: Span },
    Literal(Literal),
    LineBlock { lines: Vec<(usize, Vec<Inline>)>, span: Span },
    BlockQuote { children: Vec<Block>, attribution: Option<Vec<Inline>>, class: Option<String>, span: Span },
    Admonition { kind: String, title: Option<Vec<Inline>>, children: Vec<Block>, span: Span },
    Image(Image),
    Figure { image: Image, caption: Option<Vec<Inline>>, legend: Vec<Block>, span: Span },
    /// `topic` and `sidebar`.
    Topic { class: &'static str, title: Option<Vec<Inline>>, children: Vec<Block>, span: Span },
    Rubric { content: Vec<Inline>, span: Span },
    Container { classes: Vec<String>, children: Vec<Block>, span: Span },
    /// Display math; `label` is the element id of a labelled (numbered)
    /// equation (`.. math:: :label:`).
    Math { tex: String, label: Option<String>, span: Span },
    Diagram { kind: String, source: String, span: Span },
    /// Sanitized raw HTML (`.. raw:: html`).
    RawHtml { html: String, span: Span },
    Footnote { label: FootnoteLabel, children: Vec<Block>, span: Span },
    Citation { label: String, children: Vec<Block>, span: Span },
    /// An internal hyperlink target (`.. _name:`): an anchor at this spot.
    Target { id: String, span: Span },
    Contents { title: Vec<Inline>, depth: Option<usize>, local: bool, span: Span },
    SectNum { depth: Option<usize>, start: u32, prefix: String, suffix: String },
    TocTree { caption: Option<String>, entries: Vec<(Option<String>, String)>, span: Span },
    /// `versionadded` / `versionchanged` / `deprecated`.
    Version { kind: &'static str, version: String, children: Vec<Block>, span: Span },
    /// Sphinx domain object (`.. py:function:: sig`): signature + body.
    Domain { directive: String, signature: String, children: Vec<Block>, span: Span },
    /// `only`: shown with a badge, the condition is not evaluated.
    Only { expr: String, children: Vec<Block>, span: Span },
    /// Recognised but not rendered: shown verbatim with a badge.
    Unsupported { kind: String, text: String, span: Span },
    /// A plain HTML element (sphinx-design cards and grids, tabs, hlist,
    /// videos, bibliography): inline content first, then child blocks.
    Element { tag: &'static str, classes: Vec<String>, attrs: Vec<(String, String)>, inline: Vec<Inline>, children: Vec<Block>, span: Span },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// 1-based nesting depth (1 = top level).
    pub level: usize,
    pub title: Vec<Inline>,
    /// Plain title text (reference name and slug source).
    pub title_text: String,
    pub id: String,
    pub children: Vec<Block>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumStyle {
    Arabic,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DefItem {
    pub term: Vec<Inline>,
    pub classifiers: Vec<Vec<Inline>>,
    /// Glossary terms get an id so `:term:` can link to them.
    pub id: Option<String>,
    pub body: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: Vec<Inline>,
    pub body: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LiteralKind {
    /// `::` blocks.
    Literal,
    /// `code` / `code-block` / `sourcecode` / `literalinclude`.
    Code,
    Doctest,
    /// `parsed-literal`: inline markup inside a literal block.
    Parsed(Vec<Inline>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Literal {
    pub text: String,
    pub kind: LiteralKind,
    pub lang: Option<String>,
    pub linenos: Option<u32>,
    /// 1-based lines to emphasise (`:emphasize-lines:`).
    pub emphasize: Vec<usize>,
    pub caption: Option<Vec<Inline>>,
    pub span: Span,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Image {
    pub uri: String,
    pub alt: Option<String>,
    pub width: Option<String>,
    pub height: Option<String>,
    pub scale: Option<u32>,
    pub align: Option<String>,
    pub target: Option<String>,
    pub classes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub title: Option<Vec<Inline>>,
    /// Relative column widths (characters for grid/simple tables).
    pub col_widths: Vec<usize>,
    /// Number of leading rows that form the table head.
    pub header_rows: usize,
    pub stub_columns: usize,
    pub rows: Vec<Row>,
    pub span: Span,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub col: usize,
    pub row_span: usize,
    pub col_span: usize,
    pub children: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FootnoteLabel {
    /// `[1]`
    Number(u32),
    /// `[#]`
    Auto,
    /// `[#name]`
    AutoNamed(String),
    /// `[*]`
    Symbol,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Emphasis(Vec<Inline>),
    Strong(Vec<Inline>),
    /// ``literal``
    Literal(String),
    /// `:code:` and Sphinx code-like roles; `class` is an extra CSS class.
    Code { text: String, class: Option<String> },
    Math(String),
    Sub(Vec<Inline>),
    Sup(Vec<Inline>),
    Abbr { text: String, title: Option<String> },
    Kbd(String),
    /// Default role: `<cite>`.
    TitleRef(Vec<Inline>),
    /// Generic span with a class (custom roles, guilabel, ...).
    Span { class: String, children: Vec<Inline> },
    Reference { children: Vec<Inline>, target: RefTarget },
    /// `_`inline target``
    InlineTarget { id: String, children: Vec<Inline> },
    FootnoteRef(FootnoteRefLabel),
    CitationRef(String),
    /// `|name|`, optionally a reference itself (`|name|_`).
    SubstitutionRef { name: String, target: Option<RefTarget> },
    /// Markup that could not be resolved: shown as text, flagged.
    Problem { text: String, message: String },
    /// A plain HTML element (badges, icons, citation markers).
    Element { tag: &'static str, attrs: Vec<(String, String)>, children: Vec<Inline> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum RefTarget {
    Uri(String),
    /// Normalized reference name.
    Name(String),
    Anonymous,
    /// Another document (`:doc:`), path as written.
    Doc(String),
    /// A glossary term (`:term:`), normalized.
    Term(String),
    /// `:eq:` — a labelled equation, normalized label; shown as "(n)".
    Eq(String),
    /// `:numref:` — a numbered figure, table or code block; `template` is
    /// an explicit title such as "Figure {number}".
    NumRef { name: String, template: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FootnoteRefLabel {
    Number(u32),
    Auto,
    AutoNamed(String),
    Symbol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
    Severe,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    /// The included file the line refers to; `None` for the main document.
    pub file: Option<String>,
    pub severity: Severity,
    pub message: String,
}
