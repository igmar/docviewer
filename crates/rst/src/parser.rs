//! Block-level parser (M0 skeleton): sections, paragraphs, transitions and
//! grid tables. Anything indented is reported as an unsupported block for now.

use crate::ast::*;
use crate::grid;

/// Section adornment style: the character and whether it has an overline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Style {
    ch: char,
    overline: bool,
}

enum Item {
    Heading { style: Style, title: String, span: Span },
    Block(Block),
}

pub struct Parser<'a> {
    lines: Vec<&'a str>,
    diagnostics: Vec<Diagnostic>,
}

pub fn parse(src: &str) -> (Document, Vec<Diagnostic>) {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut p = Parser { lines: src.lines().map(|l| l.trim_end()).collect(), diagnostics: Vec::new() };
    let items = p.items(0, p.lines.len(), 1, true);
    let children = nest(items, &mut p.diagnostics);
    let mut ids = IdGen::default();
    let mut doc = Document { children };
    assign_ids(&mut doc.children, &mut ids);
    (doc, p.diagnostics)
}

impl<'a> Parser<'a> {
    fn diag(&mut self, line: usize, severity: Severity, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic { line, severity, message: message.into() });
    }

    /// Parse `self.lines[start..end]` into a flat list of headings and
    /// blocks. `line_base` is the 1-based source line of `lines[0]`, used when
    /// re-parsing extracted text (table cells).
    fn items(&mut self, start: usize, end: usize, line_base: usize, allow_sections: bool) -> Vec<Item> {
        let mut out = Vec::new();
        let mut i = start;
        let ln = |i: usize| i + line_base;
        while i < end {
            let line = self.lines[i];
            if line.is_empty() {
                i += 1;
                continue;
            }
            let next = (i + 1 < end).then(|| self.lines[i + 1]);
            let next2 = (i + 2 < end).then(|| self.lines[i + 2]);

            // Indented text: block quotes, definition bodies, ... (later).
            if line.starts_with([' ', '\t']) {
                let s = i;
                while i < end && (self.lines[i].is_empty() || self.lines[i].starts_with([' ', '\t'])) {
                    i += 1;
                }
                let mut e = i;
                while e > s && self.lines[e - 1].is_empty() {
                    e -= 1;
                }
                self.diag(ln(s), Severity::Info, "indented block is not rendered yet");
                out.push(Item::Block(Block::Unsupported {
                    kind: "indented block".into(),
                    text: self.lines[s..e].join("\n"),
                    span: Span::new(ln(s), ln(e - 1)),
                }));
                continue;
            }

            // Overline + title + underline.
            if let (Some(ch), Some(title), Some(under)) = (adornment(line), next, next2) {
                if !title.is_empty() && adornment(title).is_none() && adornment(under) == Some(ch) {
                    if under != line {
                        self.diag(ln(i), Severity::Severe, "title overline & underline mismatch");
                    }
                    let t = title.trim();
                    if t.chars().count() > line.chars().count() {
                        self.diag(ln(i), Severity::Warning, "title overline too short");
                    }
                    let style = Style { ch, overline: true };
                    self.push_heading(&mut out, allow_sections, style, t, Span::new(ln(i), ln(i + 2)));
                    i += 3;
                    continue;
                }
            }

            // Transition: a lone adornment line of 4+ chars between blank lines.
            if adornment(line).is_some()
                && line.chars().count() >= 4
                && next.is_none_or(str::is_empty)
                && (i == start || self.lines[i - 1].is_empty())
            {
                out.push(Item::Block(Block::Transition { span: Span::new(ln(i), ln(i)) }));
                i += 1;
                continue;
            }

            // Grid table.
            if grid::is_border(line) {
                let s = i;
                while i < end && self.lines[i].starts_with(['+', '|']) {
                    i += 1;
                }
                let tlines = self.lines[s..i].to_vec();
                match grid::parse(&tlines) {
                    Ok(raw) => {
                        let table = self.table(raw, ln(s), Span::new(ln(s), ln(i - 1)));
                        out.push(Item::Block(Block::Table(table)));
                    }
                    Err(e) => {
                        self.diag(ln(s + e.line), Severity::Error, e.message);
                        out.push(Item::Block(Block::Unsupported {
                            kind: "malformed table".into(),
                            text: tlines.join("\n"),
                            span: Span::new(ln(s), ln(i - 1)),
                        }));
                    }
                }
                continue;
            }

            // Title + underline.
            if let Some(under) = next {
                let (ul, tl) = (under.chars().count(), line.chars().count());
                // docutils treats a short underline (< 4 chars, shorter than
                // the title) as ordinary paragraph text.
                if let Some(ch) = adornment(under).filter(|_| ul >= 4 || ul >= tl) {
                    if adornment(line).is_none() {
                        if ul < tl {
                            self.diag(ln(i + 1), Severity::Warning, "title underline too short");
                        }
                        let style = Style { ch, overline: false };
                        self.push_heading(&mut out, allow_sections, style, line, Span::new(ln(i), ln(i + 1)));
                        i += 2;
                        continue;
                    }
                }
            }

            // Paragraph: everything up to the next blank line.
            let s = i;
            while i < end && !self.lines[i].is_empty() {
                if i > s && adornment(self.lines[i]).is_some() && i + 1 < end && !self.lines[i + 1].is_empty() {
                    // Not fatal; docutils reports this too.
                    self.diag(ln(i), Severity::Warning, "possible title underline inside paragraph");
                }
                i += 1;
            }
            out.push(Item::Block(Block::Paragraph {
                text: self.lines[s..i].join("\n"),
                span: Span::new(ln(s), ln(i - 1)),
            }));
        }
        out
    }

    fn push_heading(&mut self, out: &mut Vec<Item>, allow: bool, style: Style, title: &str, span: Span) {
        if allow {
            out.push(Item::Heading { style, title: title.to_string(), span });
        } else {
            self.diag(span.start, Severity::Error, "section titles are not allowed here");
            out.push(Item::Block(Block::Paragraph { text: title.to_string(), span }));
        }
    }

    fn table(&mut self, raw: grid::RawTable, first_line: usize, span: Span) -> Table {
        let row_idx = |b: usize| raw.row_bounds.binary_search(&b).unwrap();
        let col_idx = |b: usize| raw.col_bounds.binary_search(&b).unwrap();
        let mut rows: Vec<Row> = vec![Row::default(); raw.row_bounds.len() - 1];
        for c in &raw.cells {
            let r = row_idx(c.top);
            let col = col_idx(c.left);
            let lines: Vec<&str> = c.lines.iter().map(String::as_str).collect();
            let children = self.sub_parse(&lines, first_line + c.top + 1);
            rows[r].cells.push(Cell {
                col,
                row_span: row_idx(c.bottom) - r,
                col_span: col_idx(c.right) - col,
                children,
            });
        }
        for row in &mut rows {
            row.cells.sort_by_key(|c| c.col);
        }
        Table {
            col_widths: raw.col_bounds.windows(2).map(|w| w[1] - w[0] - 1).collect(),
            header_rows: raw.head_sep.unwrap_or(0),
            rows,
            span,
        }
    }

    /// Parse extracted text (e.g. a table cell) as a nested body.
    fn sub_parse(&mut self, lines: &[&str], line_base: usize) -> Vec<Block> {
        let mut nested = Parser { lines: lines.to_vec(), diagnostics: Vec::new() };
        let items = nested.items(0, nested.lines.len(), line_base, false);
        self.diagnostics.append(&mut nested.diagnostics);
        items
            .into_iter()
            .map(|it| match it {
                Item::Block(b) => b,
                Item::Heading { .. } => unreachable!("sections disallowed in nested bodies"),
            })
            .collect()
    }
}

/// If `line` is a section adornment (one repeated punctuation char), return it.
fn adornment(line: &str) -> Option<char> {
    let mut chars = line.chars();
    let c = chars.next()?;
    (c.is_ascii_punctuation() && chars.all(|x| x == c)).then_some(c)
}

/// Turn the flat heading/block list into nested sections. Levels are assigned
/// in order of first appearance of each adornment style, as docutils does.
fn nest(items: Vec<Item>, diags: &mut Vec<Diagnostic>) -> Vec<Block> {
    let mut styles: Vec<Style> = Vec::new();
    let mut root: Vec<Block> = Vec::new();
    let mut stack: Vec<Section> = Vec::new();

    fn close(stack: &mut Vec<Section>, root: &mut Vec<Block>) {
        let s = stack.pop().unwrap();
        match stack.last_mut() {
            Some(parent) => parent.children.push(Block::Section(s)),
            None => root.push(Block::Section(s)),
        }
    }

    for item in items {
        match item {
            Item::Block(b) => match stack.last_mut() {
                Some(s) => s.children.push(b),
                None => root.push(b),
            },
            Item::Heading { style, title, span } => {
                let mut level = match styles.iter().position(|s| *s == style) {
                    Some(p) => p + 1,
                    None => {
                        styles.push(style);
                        styles.len()
                    }
                };
                if level > stack.len() + 1 {
                    diags.push(Diagnostic {
                        line: span.start,
                        severity: Severity::Severe,
                        message: format!("title level inconsistent: '{title}'"),
                    });
                    level = stack.len() + 1;
                }
                while stack.len() >= level {
                    close(&mut stack, &mut root);
                }
                stack.push(Section { level, title, id: String::new(), children: Vec::new(), span });
            }
        }
    }
    while !stack.is_empty() {
        close(&mut stack, &mut root);
    }
    root
}

#[derive(Default)]
struct IdGen {
    used: std::collections::HashSet<String>,
}

impl IdGen {
    /// docutils-style id: lowercase ASCII alnum runs joined by '-'.
    fn make(&mut self, title: &str) -> String {
        let mut base = String::new();
        for c in title.chars().flat_map(char::to_lowercase) {
            if c.is_alphanumeric() {
                base.push(c);
            } else if !base.ends_with('-') && !base.is_empty() {
                base.push('-');
            }
        }
        let base = base.trim_end_matches('-').to_string();
        let base = if base.is_empty() { "section".to_string() } else { base };
        let mut id = base.clone();
        let mut n = 1;
        while !self.used.insert(id.clone()) {
            n += 1;
            id = format!("{base}-{n}");
        }
        id
    }
}

fn assign_ids(blocks: &mut [Block], ids: &mut IdGen) {
    for b in blocks {
        if let Block::Section(s) = b {
            s.id = ids.make(&s.title);
            assign_ids(&mut s.children, ids);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sections(doc: &Document) -> Vec<(usize, String)> {
        fn walk(b: &[Block], out: &mut Vec<(usize, String)>) {
            for x in b {
                if let Block::Section(s) = x {
                    out.push((s.level, s.title.clone()));
                    walk(&s.children, out);
                }
            }
        }
        let mut v = Vec::new();
        walk(&doc.children, &mut v);
        v
    }

    #[test]
    fn levels_follow_first_appearance() {
        let (doc, d) = parse("=====\nTitle\n=====\n\nA\n-\n\nB\n~\n\nC\n-\n");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            sections(&doc),
            vec![(1, "Title".into()), (2, "A".into()), (3, "B".into()), (2, "C".into())]
        );
    }

    #[test]
    fn overline_title_is_distinct_style_from_underline() {
        let (doc, _) = parse("===\nTop\n===\n\nSub\n===\n");
        assert_eq!(sections(&doc), vec![(1, "Top".into()), (2, "Sub".into())]);
    }

    #[test]
    fn inconsistent_level_reported() {
        let (_, d) = parse("A\n=\n\nB\n-\n\nC\n~\n\nD\n=\n\nE\n~\n");
        assert!(d.iter().any(|x| x.severity == Severity::Severe && x.line == 13), "{d:?}");
    }

    #[test]
    fn paragraphs_and_transition() {
        let (doc, _) = parse("one\ntwo\n\n----\n\nthree\n");
        assert!(matches!(&doc.children[0], Block::Paragraph { text, .. } if text == "one\ntwo"));
        assert!(matches!(doc.children[1], Block::Transition { .. }));
        assert!(matches!(&doc.children[2], Block::Paragraph { span, .. } if span.start == 6));
    }

    #[test]
    fn duplicate_ids_get_suffix() {
        let (doc, _) = parse("Intro\n=====\n\nIntro\n=====\n");
        let ids: Vec<_> = doc
            .children
            .iter()
            .map(|b| match b {
                Block::Section(s) => s.id.clone(),
                _ => panic!(),
            })
            .collect();
        assert_eq!(ids, ["intro", "intro-2"]);
    }

    #[test]
    fn table_cells_are_parsed_as_bodies() {
        let src = "+------+------+\n| H1   | H2   |\n+======+======+\n| para | x    |\n|      |      |\n| two  |      |\n+------+------+\n";
        let (doc, d) = parse(src);
        assert!(d.is_empty(), "{d:?}");
        let Block::Table(t) = &doc.children[0] else { panic!() };
        assert_eq!(t.header_rows, 1);
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[1].cells[0].children.len(), 2);
    }
}
