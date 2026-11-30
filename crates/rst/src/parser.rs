//! Block-level parser: an indentation-driven recursive descent over lines.
//! Nested bodies (list items, quotes, directive content, table cells) are
//! dedented copies of their lines, parsed recursively.

use crate::ast::*;
use crate::inline::{self, CustomRole, normalize_name, plain_text};
use crate::{Options, grid, tables};
use std::collections::{HashMap, HashSet};

/// A source line: tabs expanded, trailing whitespace removed.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub text: String,
    pub no: usize,
    pub file: u16,
}

pub(crate) fn lines_of(src: &str, file: u16) -> Vec<Line> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    src.lines()
        .enumerate()
        .map(|(i, l)| Line { text: expand_tabs(l.trim_end()), no: i + 1, file })
        .collect()
}

fn expand_tabs(s: &str) -> String {
    if !s.contains('\t') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 8);
    let mut col = 0;
    for c in s.chars() {
        if c == '\t' {
            let n = 8 - col % 8;
            out.extend(std::iter::repeat_n(' ', n));
            col += n;
        } else {
            out.push(c);
            col += 1;
        }
    }
    out
}

pub(crate) fn indent(l: &Line) -> usize {
    l.text.len() - l.text.trim_start_matches(' ').len()
}

pub(crate) fn blank(l: &Line) -> bool {
    l.text.is_empty()
}

/// Remove `n` leading columns (spaces) from every line.
pub(crate) fn dedent(lines: &[Line], n: usize) -> Vec<Line> {
    lines
        .iter()
        .map(|l| Line { text: l.text.get(n.min(indent(l))..).unwrap_or("").to_string(), ..l.clone() })
        .collect()
}

pub(crate) fn min_indent(lines: &[Line]) -> usize {
    lines.iter().filter(|l| !blank(l)).map(indent).min().unwrap_or(0)
}

/// Index after the block of blank-or-indented lines starting at `i`, with
/// trailing blank lines excluded.
pub(crate) fn indented_end(lines: &[Line], i: usize) -> usize {
    let mut j = i;
    while j < lines.len() && (blank(&lines[j]) || indent(&lines[j]) > 0) {
        j += 1;
    }
    while j > i && blank(&lines[j - 1]) {
        j -= 1;
    }
    j
}

fn trim_blank(lines: &[Line]) -> &[Line] {
    let s = lines.iter().position(|l| !blank(l)).unwrap_or(lines.len());
    let e = lines.iter().rposition(|l| !blank(l)).map_or(s, |e| e + 1);
    &lines[s..e]
}

pub(crate) fn join_text(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
}

/// Section adornment style: the character and whether it has an overline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Style {
    ch: char,
    overline: bool,
}

pub(crate) enum Item {
    Heading { style: Style, title: Vec<Inline>, text: String, span: Span },
    Block(Block),
}

#[derive(Default)]
pub(crate) struct IdGen {
    used: HashSet<String>,
}

impl IdGen {
    pub fn make(&mut self, text: &str) -> String {
        let base = crate::slug(text);
        let mut id = base.clone();
        let mut n = 1;
        while !self.used.insert(id.clone()) {
            n += 1;
            id = format!("{base}-{n}");
        }
        id
    }
}

pub(crate) struct Parser<'o> {
    pub opts: &'o Options<'o>,
    pub diags: Vec<Diagnostic>,
    /// Index 0 is the main document ("").
    pub files: Vec<String>,
    pub file_stack: Vec<String>,
    pub defs: Defs,
    pub deps: Vec<String>,
    pub default_role: Option<String>,
    pub roles: HashMap<String, CustomRole>,
    pub highlight: Option<String>,
    pub ids: IdGen,
    pub depth: usize,
}

const MAX_DEPTH: usize = 64;

impl<'o> Parser<'o> {
    pub fn new(opts: &'o Options<'o>) -> Self {
        Parser {
            opts,
            diags: Vec::new(),
            files: vec![String::new()],
            file_stack: Vec::new(),
            defs: Defs::default(),
            deps: Vec::new(),
            default_role: None,
            roles: HashMap::new(),
            highlight: None,
            ids: IdGen::default(),
            depth: 0,
        }
    }

    pub fn diag(&mut self, at: &Line, severity: Severity, message: impl Into<String>) {
        let file = (at.file != 0).then(|| self.files[at.file as usize].clone());
        self.diags.push(Diagnostic { line: at.no, file, severity, message: message.into() });
    }

    pub fn span(lines: &[Line]) -> Span {
        match (lines.first(), lines.last()) {
            (Some(a), Some(b)) => Span::new(a.no, b.no),
            _ => Span::default(),
        }
    }

    /// Parse inline text; problems become diagnostics at `at`.
    pub fn inline(&mut self, text: &str, at: &Line) -> Vec<Inline> {
        let ctx = inline::Ctx { default_role: self.default_role.as_deref(), roles: &self.roles };
        let out = inline::parse(text, &ctx);
        for (name, uri) in out.targets {
            let kind = match uri.strip_prefix('#') {
                Some(id) => TargetKind::Internal(id.to_string()),
                None => TargetKind::Uri(uri),
            };
            self.defs.targets.push((name, kind));
        }
        for p in out.problems {
            self.diag(at, Severity::Error, p);
        }
        out.nodes
    }

    /// Parse a nested body (no sections allowed).
    pub fn sub_body(&mut self, lines: &[Line]) -> Vec<Block> {
        self.depth += 1;
        let items = if self.depth > MAX_DEPTH {
            if let Some(l) = lines.first() {
                self.diag(l, Severity::Severe, "nesting too deep");
            }
            vec![Item::Block(Block::Unsupported {
                kind: "nesting too deep".into(),
                text: join_text(lines),
                span: Self::span(lines),
            })]
        } else {
            self.body(lines, false)
        };
        self.depth -= 1;
        items
            .into_iter()
            .map(|it| match it {
                Item::Block(b) => b,
                Item::Heading { title, span, .. } => Block::Paragraph { content: title, span },
            })
            .collect()
    }

    pub fn body(&mut self, lines: &[Line], allow_sections: bool) -> Vec<Item> {
        let mut out = Vec::new();
        let n = lines.len();
        let mut i = 0;
        while i < n {
            if blank(&lines[i]) {
                i += 1;
                continue;
            }
            i = self.element(lines, i, allow_sections, &mut out);
        }
        out
    }

    /// Parse one body element starting at `i`; returns the next index.
    fn element(&mut self, lines: &[Line], i: usize, allow_sections: bool, out: &mut Vec<Item>) -> usize {
        let l = &lines[i];
        let t = l.text.as_str();
        let next = lines.get(i + 1);
        let next2 = lines.get(i + 2);

        if indent(l) > 0 {
            let end = indented_end(lines, i);
            let q = dedent(&lines[i..end], min_indent(&lines[i..end]));
            let block = self.block_quote(&q, None);
            out.push(Item::Block(block));
            return end;
        }
        if t == ".." || t.starts_with(".. ") {
            return self.explicit(lines, i, allow_sections, out);
        }
        if let Some(rest) = t.strip_prefix("__ ") {
            let end = indented_end(lines, i + 1);
            let mut value = rest.trim().to_string();
            for c in &lines[i + 1..end] {
                value.push_str(c.text.trim());
            }
            self.defs.anonymous.push(target_value(&value));
            return end;
        }

        // Section title with overline.
        if let (Some(ch), Some(title), Some(under)) = (adornment(t), next, next2) {
            if !blank(title) && adornment(title.text.trim()).is_none() && adornment(&under.text) == Some(ch) {
                if under.text != t {
                    self.diag(l, Severity::Severe, "title overline & underline mismatch");
                }
                let text = title.text.trim().to_string();
                if text.chars().count() > t.chars().count() {
                    self.diag(l, Severity::Warning, "title overline too short");
                }
                let span = Span::new(l.no, under.no);
                self.heading(out, allow_sections, Style { ch, overline: true }, &text, title, span);
                return i + 3;
            }
        }

        // Transition: a lone adornment line of 4+ chars.
        if adornment(t).is_some() && t.chars().count() >= 4 && next.is_none_or(blank) {
            out.push(Item::Block(Block::Transition { span: Span::new(l.no, l.no) }));
            return i + 1;
        }

        if grid::is_border(t) {
            return self.grid_table(lines, i, out);
        }
        if tables::is_simple_border(t) {
            if let Some(end) = self.simple_table(lines, i, out) {
                return end;
            }
        }
        if let Some(col) = bullet(t) {
            return self.bullet_list(lines, i, col, out);
        }
        if let Some(e) = enumerator(t) {
            if enum_item_ok(lines, i, &e) {
                return self.enum_list(lines, i, out);
            }
        }
        if field_marker(t).is_some() {
            return self.field_list(lines, i, out);
        }
        if let Some((_, col)) = option_marker(t) {
            if col < t.len() || next.is_some_and(|n| !blank(n) && indent(n) > 0) {
                return self.option_list(lines, i, out);
            }
        }
        if t == "|" || t.starts_with("| ") {
            return self.line_block(lines, i, out);
        }
        if t.starts_with(">>>") {
            let mut j = i;
            while j < n(lines) && !blank(&lines[j]) {
                j += 1;
            }
            out.push(Item::Block(Block::Literal(Literal {
                text: join_text(&lines[i..j]),
                kind: LiteralKind::Doctest,
                lang: Some("pycon".into()),
                linenos: None,
                emphasize: Vec::new(),
                caption: None,
                span: Self::span(&lines[i..j]),
            })));
            return j;
        }

        // Title with underline only.
        if let Some(under) = next {
            let (ul, tl) = (under.text.chars().count(), t.chars().count());
            if let Some(ch) = adornment(&under.text).filter(|_| ul >= 4 || ul >= tl) {
                if adornment(t).is_none() {
                    if ul < tl {
                        self.diag(under, Severity::Warning, "title underline too short");
                    }
                    let span = Span::new(l.no, under.no);
                    self.heading(out, allow_sections, Style { ch, overline: false }, t.trim(), l, span);
                    return i + 2;
                }
            }
        }

        // Definition list: a line directly followed by an indented line.
        if next.is_some_and(|n| !blank(n) && indent(n) > 0) {
            return self.definition_list(lines, i, out);
        }

        self.paragraph(lines, i, out)
    }

    fn heading(&mut self, out: &mut Vec<Item>, allow: bool, style: Style, text: &str, at: &Line, span: Span) {
        let title = self.inline(text, at);
        if allow {
            out.push(Item::Heading { style, text: plain_text(&title), title, span });
        } else {
            self.diag(at, Severity::Error, "unexpected section title");
            out.push(Item::Block(Block::Paragraph { content: title, span }));
        }
    }

    fn paragraph(&mut self, lines: &[Line], i: usize, out: &mut Vec<Item>) -> usize {
        let mut j = i;
        while j < lines.len() && !blank(&lines[j]) && indent(&lines[j]) == 0 {
            j += 1;
        }
        let mut text = lines[i..j].iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
        let span = Self::span(&lines[i..j]);
        // `::` at the end introduces a literal block.
        let mut literal = false;
        if text.trim_end() == "::" {
            text.clear();
            literal = true;
        } else if let Some(stripped) = text.strip_suffix("::") {
            literal = true;
            text = if stripped.ends_with(char::is_whitespace) {
                stripped.trim_end().to_string()
            } else {
                format!("{stripped}:")
            };
        }
        if !text.is_empty() {
            let content = self.inline(&text, &lines[i]);
            out.push(Item::Block(Block::Paragraph { content, span }));
        }
        if j < lines.len() && !blank(&lines[j]) && indent(&lines[j]) > 0 && !literal {
            self.diag(&lines[j], Severity::Error, "unexpected indentation");
        }
        if !literal {
            return j;
        }
        // Find the literal block.
        let mut k = j;
        while k < lines.len() && blank(&lines[k]) {
            k += 1;
        }
        if k >= lines.len() {
            self.diag(&lines[j - 1], Severity::Warning, "literal block expected; none found");
            return k;
        }
        if indent(&lines[k]) > 0 {
            let end = indented_end(lines, k);
            let body = dedent(&lines[k..end], min_indent(&lines[k..end]));
            let lang = self.highlight.clone();
            out.push(Item::Block(Block::Literal(Literal {
                text: join_text(&body),
                kind: LiteralKind::Literal,
                lang,
                linenos: None,
                emphasize: Vec::new(),
                caption: None,
                span: Self::span(&lines[k..end]),
            })));
            return end;
        }
        // Quoted literal block: unindented lines starting with the same punctuation.
        let q = lines[k].text.chars().next().unwrap_or(' ');
        if k > j && q.is_ascii_punctuation() {
            let mut end = k;
            while end < lines.len() && lines[end].text.starts_with(q) {
                end += 1;
            }
            out.push(Item::Block(Block::Literal(Literal {
                text: join_text(&lines[k..end]),
                kind: LiteralKind::Literal,
                lang: None,
                linenos: None,
                emphasize: Vec::new(),
                caption: None,
                span: Self::span(&lines[k..end]),
            })));
            return end;
        }
        self.diag(&lines[k], Severity::Warning, "literal block expected; none found");
        j
    }

    pub fn block_quote(&mut self, lines: &[Line], class: Option<String>) -> Block {
        let lines = trim_blank(lines);
        // Attribution: the last paragraph, starting with "-- ", "--- " or "— ".
        let mut attribution = None;
        let mut body_end = lines.len();
        if let Some(p) = (0..lines.len()).rev().find(|&k| (k == 0 || blank(&lines[k - 1])) && indent(&lines[k]) == 0) {
            let first = lines[p].text.as_str();
            if p > 0 {
                if let Some(rest) = ["--- ", "-- ", "— ", "―"].iter().find_map(|d| first.strip_prefix(d)) {
                    let mut text = rest.trim().to_string();
                    for c in &lines[p + 1..] {
                        text.push(' ');
                        text.push_str(c.text.trim());
                    }
                    attribution = Some(self.inline(&text, &lines[p]));
                    body_end = p;
                }
            }
        }
        let children = self.sub_body(&lines[..body_end]);
        Block::BlockQuote { children, attribution, class, span: Self::span(lines) }
    }

    /// Lines of a list item / field / footnote: the first line's remainder
    /// from column `col`, plus the following indented lines (dedented).
    fn item_body(lines: &[Line], i: usize, col: usize) -> (Vec<Line>, usize) {
        let end = indented_end(lines, i + 1);
        let first = &lines[i];
        let mut body = Vec::new();
        let rest_text = first.text.get(col..).unwrap_or("").trim_start();
        if !rest_text.is_empty() {
            body.push(Line { text: rest_text.to_string(), ..first.clone() });
        }
        let rest = &lines[i + 1..end];
        body.extend(dedent(rest, min_indent(rest)));
        (body, end)
    }

    fn bullet_list(&mut self, lines: &[Line], mut i: usize, _col: usize, out: &mut Vec<Item>) -> usize {
        let start = i;
        let ch = lines[i].text.chars().next().unwrap();
        let mut items = Vec::new();
        loop {
            let col = bullet(&lines[i].text).unwrap();
            let (body, end) = Self::item_body(lines, i, col);
            items.push(self.sub_body(&body));
            i = skip_blank(lines, end);
            if i >= lines.len() || !lines[i].text.starts_with(ch) || bullet(&lines[i].text).is_none() {
                break;
            }
        }
        let span = Self::span(&lines[start..i.min(lines.len())]);
        out.push(Item::Block(Block::BulletList { items, span }));
        i
    }

    fn enum_list(&mut self, lines: &[Line], mut i: usize, out: &mut Vec<Item>) -> usize {
        let start = i;
        let first = enumerator(&lines[i].text).unwrap();
        let style = first.style.unwrap_or(EnumStyle::Arabic);
        let start_value = first.value.unwrap_or(1);
        let mut expected = start_value;
        let mut items = Vec::new();
        loop {
            let e = enumerator(&lines[i].text).unwrap();
            let (body, end) = Self::item_body(lines, i, e.col);
            items.push(self.sub_body(&body));
            expected += 1;
            let k = skip_blank(lines, end);
            let Some(ne) = lines.get(k).and_then(|l| enumerator(&l.text)) else {
                i = k;
                break;
            };
            let same = ne.format == first.format
                && (ne.auto || ne.style == Some(style) || ne.style_alt == Some(style))
                && (ne.auto || ne.value_for(style) == Some(expected));
            if !same || !enum_item_ok(lines, k, &ne) {
                i = k;
                break;
            }
            i = k;
        }
        let span = Self::span(&lines[start..i.min(lines.len())]);
        out.push(Item::Block(Block::EnumList { style, start: start_value, items, span }));
        i
    }

    fn field_list(&mut self, lines: &[Line], mut i: usize, out: &mut Vec<Item>) -> usize {
        let start = i;
        let mut fields = Vec::new();
        while i < lines.len() {
            let Some((name, col)) = field_marker(&lines[i].text) else { break };
            let name_nodes = self.inline(&name, &lines[i]);
            let (body, end) = Self::item_body(lines, i, col);
            let body = self.sub_body(&body);
            fields.push(Field { name: name_nodes, body });
            i = skip_blank(lines, end);
        }
        let span = Self::span(&lines[start..i.min(lines.len())]);
        out.push(Item::Block(Block::FieldList { fields, docinfo: false, span }));
        i
    }

    fn option_list(&mut self, lines: &[Line], mut i: usize, out: &mut Vec<Item>) -> usize {
        let start = i;
        let mut items = Vec::new();
        while i < lines.len() {
            let Some((opts, col)) = option_marker(&lines[i].text) else { break };
            let (body, end) = Self::item_body(lines, i, col);
            items.push((opts, self.sub_body(&body)));
            i = skip_blank(lines, end);
        }
        let span = Self::span(&lines[start..i.min(lines.len())]);
        out.push(Item::Block(Block::OptionList { items, span }));
        i
    }

    fn line_block(&mut self, lines: &[Line], mut i: usize, out: &mut Vec<Item>) -> usize {
        let start = i;
        let mut raw: Vec<(usize, String, Line)> = Vec::new();
        while i < lines.len() && !blank(&lines[i]) {
            let t = &lines[i].text;
            if t == "|" || t.starts_with("| ") {
                let body = t.get(2..).unwrap_or("");
                let ind = body.len() - body.trim_start().len();
                raw.push((ind, body.trim_start().to_string(), lines[i].clone()));
            } else if indent(&lines[i]) > 0 && !raw.is_empty() {
                let last = raw.last_mut().unwrap();
                last.1.push(' ');
                last.1.push_str(t.trim());
            } else {
                break;
            }
            i += 1;
        }
        let lines_out = raw.into_iter().map(|(ind, text, at)| (ind, self.inline(&text, &at))).collect();
        out.push(Item::Block(Block::LineBlock { lines: lines_out, span: Self::span(&lines[start..i]) }));
        i
    }

    fn definition_list(&mut self, lines: &[Line], mut i: usize, out: &mut Vec<Item>) -> usize {
        let start = i;
        let mut items = Vec::new();
        loop {
            let term_line = &lines[i];
            let mut parts = term_line.text.split(" : ");
            let term = self.inline(parts.next().unwrap_or(""), term_line);
            let classifiers = parts.map(|c| self.inline(c, term_line)).collect();
            let end = indented_end(lines, i + 1);
            let body = dedent(&lines[i + 1..end], min_indent(&lines[i + 1..end]));
            let body = self.sub_body(&body);
            items.push(DefItem { term, classifiers, id: None, body });
            let k = skip_blank(lines, end);
            let is_item = k + 1 < lines.len()
                && indent(&lines[k]) == 0
                && !blank(&lines[k + 1])
                && indent(&lines[k + 1]) > 0
                && !starts_construct(&lines[k].text);
            if !is_item {
                i = k;
                break;
            }
            i = k;
        }
        let span = Self::span(&lines[start..i.min(lines.len())]);
        out.push(Item::Block(Block::DefinitionList { items, span, glossary: false }));
        i
    }

    fn grid_table(&mut self, lines: &[Line], i: usize, out: &mut Vec<Item>) -> usize {
        let mut end = i;
        while end < lines.len() && lines[end].text.starts_with(['+', '|']) {
            end += 1;
        }
        let tlines: Vec<&str> = lines[i..end].iter().map(|l| l.text.as_str()).collect();
        let span = Self::span(&lines[i..end]);
        match grid::parse(&tlines) {
            Ok(raw) => {
                let table = self.grid_to_table(raw, &lines[i..end], span);
                out.push(Item::Block(Block::Table(table)));
            }
            Err(e) => {
                let at = lines[i + e.line.min(end - i - 1)].clone();
                self.diag(&at, Severity::Error, e.message);
                out.push(Item::Block(Block::Unsupported { kind: "malformed table".into(), text: tlines.join("\n"), span }));
            }
        }
        end
    }

    fn grid_to_table(&mut self, raw: grid::RawTable, src: &[Line], span: Span) -> Table {
        let row_idx = |b: usize| raw.row_bounds.binary_search(&b).unwrap();
        let col_idx = |b: usize| raw.col_bounds.binary_search(&b).unwrap();
        let mut rows: Vec<Row> = vec![Row::default(); raw.row_bounds.len() - 1];
        for c in &raw.cells {
            let r = row_idx(c.top);
            let col = col_idx(c.left);
            let at = &src[c.top];
            let cell_lines: Vec<Line> = c
                .lines
                .iter()
                .enumerate()
                .map(|(k, t)| Line { text: t.clone(), no: at.no + 1 + k, file: at.file })
                .collect();
            let children = self.sub_body(&cell_lines);
            rows[r].cells.push(Cell { col, row_span: row_idx(c.bottom) - r, col_span: col_idx(c.right) - col, children });
        }
        for row in &mut rows {
            row.cells.sort_by_key(|c| c.col);
        }
        Table {
            title: None,
            col_widths: raw.col_bounds.windows(2).map(|w| w[1] - w[0] - 1).collect(),
            header_rows: raw.head_sep.unwrap_or(0),
            stub_columns: 0,
            rows,
            span,
        }
    }

    fn simple_table(&mut self, lines: &[Line], i: usize, out: &mut Vec<Item>) -> Option<usize> {
        let raw = tables::parse_simple(lines, i)?;
        match raw {
            Ok(st) => {
                let mut rows = Vec::new();
                for r in &st.rows {
                    let mut cells = Vec::new();
                    for c in &r.cells {
                        let children = self.sub_body(&c.lines);
                        cells.push(Cell { col: c.col, row_span: 1, col_span: c.span, children });
                    }
                    rows.push(Row { cells });
                }
                out.push(Item::Block(Block::Table(Table {
                    title: None,
                    col_widths: st.widths.clone(),
                    header_rows: st.header_rows,
                    stub_columns: 0,
                    rows,
                    span: Self::span(&lines[i..st.end]),
                })));
                Some(st.end)
            }
            Err((end, at, msg)) => {
                let atl = lines[at].clone();
                self.diag(&atl, Severity::Error, msg);
                out.push(Item::Block(Block::Unsupported {
                    kind: "malformed table".into(),
                    text: join_text(&lines[i..end]),
                    span: Self::span(&lines[i..end]),
                }));
                Some(end)
            }
        }
    }

    // ----- explicit markup -------------------------------------------------

    fn explicit(&mut self, lines: &[Line], i: usize, allow_sections: bool, out: &mut Vec<Item>) -> usize {
        let end = indented_end(lines, i + 1);
        let first = &lines[i];
        let rest_lines = &lines[i + 1..end];
        let body = dedent(rest_lines, min_indent(rest_lines));
        let t = first.text.get(3..).unwrap_or("");

        // Footnote / citation.
        if let Some(close) = t.strip_prefix('[').and_then(|r| r.find(']')).map(|k| k + 1) {
            let label = &t[1..close];
            let after = &t[close + 1..];
            if (after.is_empty() || after.starts_with(' ')) && !label.is_empty() {
                let col = 3 + close + 1;
                let (blines, _) = Self::item_body(lines, i, col);
                let _ = &body;
                let children = self.sub_body(&blines);
                let span = Self::span(&lines[i..end]);
                let block = if label.chars().all(|c| c.is_ascii_digit()) {
                    Some(Block::Footnote { label: FootnoteLabel::Number(label.parse().unwrap_or(0)), children, span })
                } else if label == "#" {
                    Some(Block::Footnote { label: FootnoteLabel::Auto, children, span })
                } else if let Some(name) = label.strip_prefix('#') {
                    Some(Block::Footnote { label: FootnoteLabel::AutoNamed(normalize_name(name)), children, span })
                } else if label == "*" {
                    Some(Block::Footnote { label: FootnoteLabel::Symbol, children, span })
                } else if label.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)) {
                    Some(Block::Citation { label: label.to_string(), children, span })
                } else {
                    None
                };
                if let Some(b) = block {
                    out.push(Item::Block(b));
                    return end;
                }
            }
        }

        // Hyperlink targets.
        if let Some(rest) = t.strip_prefix("__:") {
            let value = target_text(rest, &body);
            self.defs.anonymous.push(if value.is_empty() { TargetKind::Internal(String::new()) } else { target_value(&value) });
            return end;
        }
        if let Some(rest) = t.strip_prefix('_') {
            if let Some((name, value_start)) = target_name(rest) {
                let value = target_text(&rest[value_start..], &body);
                let key = normalize_name(&name);
                if value.is_empty() {
                    let id = self.ids.make(&name);
                    self.defs.targets.push((key, TargetKind::Internal(id.clone())));
                    out.push(Item::Block(Block::Target { id, span: Span::new(first.no, first.no) }));
                } else {
                    self.defs.targets.push((key, target_value(&value)));
                }
                return end;
            }
        }

        // Substitution definition.
        if let Some(rest) = t.strip_prefix('|') {
            if let Some(close) = rest.find('|') {
                let name = rest[..close].to_string();
                let after = rest[close + 1..].trim_start();
                if let Some((dname, drest)) = directive_name(after) {
                    crate::directives::substitution(self, &name, &dname, drest, &body, first);
                    return end;
                }
            }
        }

        // Directive.
        if let Some((name, rest)) = directive_name(t) {
            let span = Self::span(&lines[i..end]);
            let items = crate::directives::run(self, &name, rest, &body, first, span, allow_sections);
            out.extend(items);
            return end;
        }

        // Anything else is a comment.
        end
    }
}

fn n(lines: &[Line]) -> usize {
    lines.len()
}

fn skip_blank(lines: &[Line], mut i: usize) -> usize {
    while i < lines.len() && blank(&lines[i]) {
        i += 1;
    }
    i
}

/// If `line` is a section adornment (one repeated punctuation char), return it.
pub(crate) fn adornment(line: &str) -> Option<char> {
    let mut chars = line.chars();
    let c = chars.next()?;
    (c.is_ascii_punctuation() && chars.all(|x| x == c)).then_some(c)
}

/// Column where a bullet item's text starts, if `t` begins a bullet item.
fn bullet(t: &str) -> Option<usize> {
    let mut chars = t.chars();
    let c = chars.next()?;
    if !"*+-•‣⁃".contains(c) {
        return None;
    }
    let after = &t[c.len_utf8()..];
    if after.is_empty() {
        return Some(t.len());
    }
    if !after.starts_with(' ') {
        return None;
    }
    Some(c.len_utf8() + 1)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Enumerator {
    format: u8, // 0: "1." 1: "1)" 2: "(1)"
    auto: bool,
    style: Option<EnumStyle>,
    /// Alternative reading of ambiguous single letters (i, v, x, ...).
    style_alt: Option<EnumStyle>,
    value: Option<u32>,
    text: String,
    col: usize,
}

impl Enumerator {
    fn value_for(&self, style: EnumStyle) -> Option<u32> {
        enum_value(&self.text, style)
    }
}

fn roman_value(s: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut prev = 0;
    for c in s.chars().rev() {
        let v = match c.to_ascii_lowercase() {
            'i' => 1,
            'v' => 5,
            'x' => 10,
            'l' => 50,
            'c' => 100,
            'd' => 500,
            'm' => 1000,
            _ => return None,
        };
        if v < prev {
            total = total.checked_sub(v)?;
        } else {
            total += v;
            prev = v;
        }
    }
    (total > 0 && total < 4000).then_some(total)
}

fn enum_value(text: &str, style: EnumStyle) -> Option<u32> {
    match style {
        EnumStyle::Arabic => text.parse().ok(),
        EnumStyle::LowerAlpha if text.len() == 1 && text.chars().all(|c| c.is_ascii_lowercase()) => {
            Some(text.bytes().next()? as u32 - b'a' as u32 + 1)
        }
        EnumStyle::UpperAlpha if text.len() == 1 && text.chars().all(|c| c.is_ascii_uppercase()) => {
            Some(text.bytes().next()? as u32 - b'A' as u32 + 1)
        }
        EnumStyle::LowerRoman if text.chars().all(|c| "ivxlcdm".contains(c)) => roman_value(text),
        EnumStyle::UpperRoman if text.chars().all(|c| "IVXLCDM".contains(c)) => roman_value(text),
        _ => None,
    }
}

pub(crate) fn enumerator(t: &str) -> Option<Enumerator> {
    let (format, inner, rest) = if let Some(r) = t.strip_prefix('(') {
        let close = r.find(')')?;
        (2, &r[..close], &r[close + 1..])
    } else {
        let k = t.find(['.', ')'])?;
        (if t.as_bytes()[k] == b'.' { 0 } else { 1 }, &t[..k], &t[k + 1..])
    };
    if inner.is_empty() || inner.len() > 8 || !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    let col = t.len() - rest.len() + usize::from(!rest.is_empty());
    let mk = |style: Option<EnumStyle>, alt: Option<EnumStyle>, auto: bool| Enumerator {
        format,
        auto,
        style,
        style_alt: alt,
        value: style.and_then(|s| enum_value(inner, s)),
        text: inner.to_string(),
        col,
    };
    if inner == "#" {
        return Some(mk(None, None, true));
    }
    if inner.chars().all(|c| c.is_ascii_digit()) {
        return Some(mk(Some(EnumStyle::Arabic), None, false));
    }
    let lower_roman = inner.chars().all(|c| "ivxlcdm".contains(c)) && roman_value(inner).is_some();
    let upper_roman = inner.chars().all(|c| "IVXLCDM".contains(c)) && roman_value(inner).is_some();
    if inner.len() == 1 {
        let c = inner.chars().next()?;
        if c.is_ascii_lowercase() {
            // "i" starts a roman list; other roman letters are alphabetic first.
            return Some(if inner == "i" {
                mk(Some(EnumStyle::LowerRoman), Some(EnumStyle::LowerAlpha), false)
            } else {
                mk(Some(EnumStyle::LowerAlpha), lower_roman.then_some(EnumStyle::LowerRoman), false)
            });
        }
        if c.is_ascii_uppercase() {
            return Some(if inner == "I" {
                mk(Some(EnumStyle::UpperRoman), Some(EnumStyle::UpperAlpha), false)
            } else {
                mk(Some(EnumStyle::UpperAlpha), upper_roman.then_some(EnumStyle::UpperRoman), false)
            });
        }
        return None;
    }
    if lower_roman {
        return Some(mk(Some(EnumStyle::LowerRoman), None, false));
    }
    if upper_roman {
        return Some(mk(Some(EnumStyle::UpperRoman), None, false));
    }
    None
}

/// An enumerator only starts a list item when the next line is blank,
/// indented, another item, or the end ("A. Einstein was..." is a paragraph).
fn enum_item_ok(lines: &[Line], i: usize, e: &Enumerator) -> bool {
    match lines.get(i + 1) {
        None => true,
        Some(n) if blank(n) || indent(n) > 0 => true,
        Some(n) => enumerator(&n.text).is_some_and(|ne| ne.format == e.format),
    }
}

/// `:name: body` → (name, column where the body starts).
pub(crate) fn field_marker(t: &str) -> Option<(String, usize)> {
    let rest = t.strip_prefix(':')?;
    if rest.starts_with([' ', ':']) || rest.is_empty() {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut k = 0;
    while k < bytes.len() {
        match bytes[k] {
            b'\\' => k += 2,
            b':' if bytes[k - 1] != b' ' && (k + 1 == bytes.len() || bytes[k + 1] == b' ') => {
                let name = rest[..k].replace("\\:", ":");
                return Some((name, 1 + k + 1 + usize::from(k + 1 < bytes.len())));
            }
            _ => k += 1,
        }
    }
    None
}

/// Option list marker: "-a", "-b FILE", "--long[=ARG]", "/V", comma-separated,
/// followed by two spaces (or end of line). Returns (options, body column).
pub(crate) fn option_marker(t: &str) -> Option<(String, usize)> {
    let b = t.as_bytes();
    let mut k = 0;
    loop {
        if k >= b.len() {
            return None;
        }
        if t[k..].starts_with("--") {
            k += 2;
            if !b.get(k)?.is_ascii_alphanumeric() {
                return None;
            }
            while k < b.len() && (b[k].is_ascii_alphanumeric() || b[k] == b'-' || b[k] == b'_') {
                k += 1;
            }
        } else if b[k] == b'-' || b[k] == b'/' {
            k += 1;
            if !b.get(k)?.is_ascii_alphanumeric() {
                return None;
            }
            k += 1;
        } else {
            return None;
        }
        // optional argument
        let arg_start = |c: u8| c.is_ascii_alphabetic() || c == b'<';
        if k < b.len() && (b[k] == b'=' || (b[k] == b' ' && b.get(k + 1).is_some_and(|&c| arg_start(c)))) {
            let save = k;
            k += 1;
            if b.get(k) == Some(&b'<') {
                k = k + t[k..].find('>')? + 1;
            } else {
                while k < b.len() && (b[k].is_ascii_alphanumeric() || b[k] == b'-' || b[k] == b'_') {
                    k += 1;
                }
            }
            if k == save + 1 {
                return None;
            }
        }
        if t[k..].starts_with(", ") {
            k += 2;
            continue;
        }
        if k == b.len() {
            return Some((t.to_string(), k));
        }
        if t[k..].starts_with("  ") {
            let opts = t[..k].to_string();
            let col = k + (t[k..].len() - t[k..].trim_start().len());
            return Some((opts, col));
        }
        return None;
    }
}

fn starts_construct(t: &str) -> bool {
    t.starts_with("..") || bullet(t).is_some() || field_marker(t).is_some()
}

/// `name::` at the start of explicit markup → (lowercase name, rest).
fn directive_name(t: &str) -> Option<(String, &str)> {
    let k = t.find("::")?;
    let name = &t[..k];
    if name.is_empty()
        || !name.chars().next()?.is_alphanumeric()
        || !name.chars().all(|c| c.is_alphanumeric() || "-_.:+".contains(c))
    {
        return None;
    }
    let rest = &t[k + 2..];
    if !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    Some((name.to_lowercase(), rest.trim_start()))
}

/// Name of `.. _name: ...` (text after the underscore) and where its value starts.
fn target_name(rest: &str) -> Option<(String, usize)> {
    if let Some(r) = rest.strip_prefix('`') {
        let close = r.find("`:")?;
        return Some((r[..close].to_string(), 1 + close + 2));
    }
    let b = rest.as_bytes();
    let mut k = 0;
    while k < b.len() {
        if b[k] == b'\\' {
            k += 2;
            continue;
        }
        if b[k] == b':' && (k + 1 == b.len() || b[k + 1] == b' ') && k > 0 {
            return Some((rest[..k].replace("\\:", ":"), k + 1));
        }
        k += 1;
    }
    None
}

fn target_text(first: &str, body: &[Line]) -> String {
    std::iter::once(first.trim())
        .chain(body.iter().map(|l| l.text.trim()))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A target's value: `name_` / `` `a name`_ `` → indirect, else a URI.
fn target_value(v: &str) -> TargetKind {
    let v = v.trim();
    if let Some(inner) = v.strip_suffix("`_").and_then(|x| x.strip_prefix('`')) {
        return TargetKind::Indirect(normalize_name(inner));
    }
    if let Some(name) = v.strip_suffix('_') {
        if !name.contains(char::is_whitespace) && !name.ends_with('_') {
            return TargetKind::Indirect(normalize_name(name));
        }
    }
    TargetKind::Uri(v.split_whitespace().collect())
}

/// Turn the flat heading/block list into nested sections. Levels are
/// assigned in order of first appearance of each adornment style.
pub(crate) fn nest(p: &mut Parser, items: Vec<Item>) -> Vec<Block> {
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
            Item::Heading { style, title, text, span } => {
                let mut level = match styles.iter().position(|s| *s == style) {
                    Some(k) => k + 1,
                    None => {
                        styles.push(style);
                        styles.len()
                    }
                };
                if level > stack.len() + 1 {
                    p.diags.push(Diagnostic {
                        line: span.start,
                        file: None,
                        severity: Severity::Severe,
                        message: format!("title level inconsistent: '{text}'"),
                    });
                    level = stack.len() + 1;
                }
                while stack.len() >= level {
                    close(&mut stack, &mut root);
                }
                let id = p.ids.make(&text);
                p.defs.targets.push((normalize_name(&text), TargetKind::Internal(id.clone())));
                stack.push(Section { level, title, title_text: text, id, children: Vec::new(), span });
            }
        }
    }
    while !stack.is_empty() {
        close(&mut stack, &mut root);
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerators() {
        assert_eq!(enumerator("1. x").unwrap().value, Some(1));
        assert_eq!(enumerator("(b) x").unwrap().style, Some(EnumStyle::LowerAlpha));
        assert_eq!(enumerator("iv) x").unwrap().value, Some(4));
        assert_eq!(enumerator("i. x").unwrap().style, Some(EnumStyle::LowerRoman));
        assert!(enumerator("#. x").unwrap().auto);
        assert!(enumerator("ab. x").is_none());
        assert!(enumerator("1.5 apples").is_none());
    }

    #[test]
    fn markers() {
        assert_eq!(field_marker(":Author: Me"), Some(("Author".into(), 9)));
        assert_eq!(field_marker(":a\\:b: x").map(|f| f.0), Some("a:b".into()));
        assert!(field_marker(": no").is_none());
        assert_eq!(option_marker("-a  all").map(|o| o.0), Some("-a".into()));
        assert_eq!(option_marker("--out=FILE, -o FILE  write").map(|o| o.0), Some("--out=FILE, -o FILE".into()));
        assert!(option_marker("- item").is_none());
        assert!(option_marker("-a single space").is_none());
        assert!(option_marker("--x=").is_none());
        assert!(option_marker("-a, ").is_none());
        assert_eq!(bullet("- x"), Some(2));
        assert_eq!(bullet("-x"), None);
    }

    #[test]
    fn targets() {
        assert_eq!(target_name("foo: http://x"), Some(("foo".into(), 4)));
        assert_eq!(target_name("`a: b`: http://x"), Some(("a: b".into(), 7)));
        assert_eq!(target_value("other_"), TargetKind::Indirect("other".into()));
        assert_eq!(target_value("http://a.b/ c"), TargetKind::Uri("http://a.b/c".into()));
        assert_eq!(target_value("`a name`_"), TargetKind::Indirect("a name".into()));
    }
}
