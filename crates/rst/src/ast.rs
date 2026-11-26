//! Document tree produced by the parser and consumed by the writers.

/// 1-based, inclusive source line range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub children: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Section(Section),
    Paragraph { text: String, span: Span },
    Transition { span: Span },
    Table(Table),
    /// Construct the parser recognises but does not render yet. Shown
    /// verbatim with an "unsupported" badge.
    Unsupported { kind: String, text: String, span: Span },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// 1-based nesting depth (1 = top level).
    pub level: usize,
    pub title: String,
    pub id: String,
    pub children: Vec<Block>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// Column widths in characters, used for relative `<col>` widths.
    pub col_widths: Vec<usize>,
    /// Number of leading rows that form the table head.
    pub header_rows: usize,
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
    pub severity: Severity,
    pub message: String,
}
