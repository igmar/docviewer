//! Simple tables and CSV parsing (grid tables are in `grid.rs`).

use crate::parser::{Line, blank, indent};

pub(crate) struct SimpleCell {
    pub col: usize,
    pub span: usize,
    pub lines: Vec<Line>,
}

pub(crate) struct SimpleRow {
    pub cells: Vec<SimpleCell>,
}

pub(crate) struct SimpleTable {
    pub widths: Vec<usize>,
    pub header_rows: usize,
    pub rows: Vec<SimpleRow>,
    /// Index after the bottom border.
    pub end: usize,
}

/// A simple-table border: two or more runs of `=` separated by spaces.
pub(crate) fn is_simple_border(t: &str) -> bool {
    t.starts_with('=') && t.contains(' ') && t.chars().all(|c| c == '=' || c == ' ') && columns(t).len() >= 2
}

fn columns(border: &str) -> Vec<(usize, usize)> {
    let b = border.as_bytes();
    let mut cols = Vec::new();
    let mut k = 0;
    while k < b.len() {
        if b[k] == b'=' || b[k] == b'-' {
            let s = k;
            while k < b.len() && b[k] == b[s] {
                k += 1;
            }
            cols.push((s, k));
        } else {
            k += 1;
        }
    }
    cols
}

fn slice(t: &str, from: usize, to: Option<usize>) -> &str {
    let len = t.len();
    let from = from.min(len);
    let to = to.unwrap_or(len).min(len);
    // Lines are ASCII-aligned in practice; stay on char boundaries anyway.
    let from = (from..=len).find(|&k| t.is_char_boundary(k)).unwrap_or(len);
    let to = (to..=len).find(|&k| t.is_char_boundary(k)).unwrap_or(len).max(from);
    &t[from..to]
}

type ParseError = (usize, usize, String);

/// Parse a simple table starting at the top border `i`. `None` if this is
/// not a table after all; `Err((end, line, message))` if it is malformed.
pub(crate) fn parse_simple(lines: &[Line], i: usize) -> Option<Result<SimpleTable, ParseError>> {
    let top = &lines[i].text;
    let cols = columns(top);
    // Find the bottom border: a border followed by a blank line or the end.
    let mut borders = vec![i];
    let mut k = i + 1;
    let mut bottom = None;
    while k < lines.len() {
        let t = &lines[k].text;
        if is_simple_border(t) || (t.starts_with('=') && t.chars().all(|c| c == '=' || c == ' ')) {
            borders.push(k);
            if lines.get(k + 1).is_none_or(blank) && k > i + 1 {
                bottom = Some(k);
                break;
            }
        }
        if indent(&lines[k]) > 0 && !blank(&lines[k]) && !lines[k].text.starts_with(' ') {
            break;
        }
        k += 1;
    }
    let bottom = bottom?;
    let end = bottom + 1;
    let header_sep = borders.iter().copied().rfind(|&b| b != i && b != bottom);
    if borders.len() > 3 {
        return Some(Err((end, borders[2], "simple table has more than one header separator".into())));
    }

    let col_start = |c: usize| cols[c].0;
    let col_end = |c: usize| if c + 1 < cols.len() { Some(cols[c + 1].0) } else { None };

    // Group text lines into rows: a line with text in the first column
    // starts a row; otherwise it continues the previous one.
    struct RawRow {
        lines: Vec<usize>,
        spans: Option<Vec<(usize, usize)>>,
        header: bool,
    }
    let mut rows: Vec<RawRow> = Vec::new();
    for (k, line) in lines.iter().enumerate().take(bottom).skip(i + 1) {
        if Some(k) == header_sep || blank(line) {
            continue;
        }
        let t = &line.text;
        let header = header_sep.is_some_and(|h| k < h);
        // Column-span underline.
        if t.trim_start().starts_with('-') && t.chars().all(|c| c == '-' || c == ' ') {
            let segs = columns(t);
            let Some(last) = rows.last_mut() else { return Some(Err((end, k, "span line without a row".into()))) };
            let mut spans = Vec::new();
            for (s, e) in segs {
                let first = cols.iter().position(|c| c.0 == s);
                let last_col = cols.iter().rposition(|c| c.1 <= e || (c.0 < e && col_end(cols.len() - 1).is_none()));
                match (first, last_col) {
                    (Some(f), Some(l)) if l >= f => spans.push((f, l)),
                    _ => return Some(Err((end, k, "column span does not align with the table columns".into()))),
                }
            }
            last.spans = Some(spans);
            continue;
        }
        // Text in the margin between columns is an error.
        for c in 0..cols.len().saturating_sub(1) {
            let gap = slice(t, cols[c].1, Some(cols[c + 1].0));
            if !gap.trim().is_empty() {
                return Some(Err((end, k, "text in a simple table column margin".into())));
            }
        }
        let first_col = slice(t, col_start(0), col_end(0));
        if first_col.trim().is_empty() && !rows.is_empty() {
            rows.last_mut().unwrap().lines.push(k);
        } else {
            rows.push(RawRow { lines: vec![k], spans: None, header });
        }
    }

    let header_rows = rows.iter().filter(|r| r.header).count();
    let mut out_rows = Vec::new();
    for r in &rows {
        let spans = r.spans.clone().unwrap_or_else(|| (0..cols.len()).map(|c| (c, c)).collect());
        let mut cells = Vec::new();
        for (f, l) in spans {
            let mut cl: Vec<Line> = r
                .lines
                .iter()
                .map(|&k| {
                    let src = &lines[k];
                    Line { text: slice(&src.text, col_start(f), col_end(l)).trim_end().to_string(), ..src.clone() }
                })
                .collect();
            let ind = cl.iter().filter(|l| !blank(l)).map(indent).min().unwrap_or(0);
            for line in &mut cl {
                line.text = line.text.get(ind.min(indent(line))..).unwrap_or("").to_string();
            }
            cells.push(SimpleCell { col: f, span: l - f + 1, lines: cl });
        }
        out_rows.push(SimpleRow { cells });
    }
    let widths = cols.iter().map(|(s, e)| e - s).collect();
    Some(Ok(SimpleTable { widths, header_rows, rows: out_rows, end }))
}

/// Parse CSV with a configurable delimiter and quote; doubled quotes and
/// (optionally) a backslash escape. Quoted fields may span lines.
pub(crate) fn parse_csv(text: &str, delim: char, quote: char, escape: Option<char>) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut at_field_start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if Some(c) == escape {
                if let Some(n) = chars.next() {
                    field.push(n);
                }
            } else if c == quote {
                if chars.peek() == Some(&quote) {
                    field.push(quote);
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        if c == quote && at_field_start {
            in_quotes = true;
            at_field_start = false;
        } else if c == delim {
            row.push(std::mem::take(&mut field).trim().to_string());
            at_field_start = true;
        } else if c == '\n' {
            row.push(std::mem::take(&mut field).trim().to_string());
            if !(row.len() == 1 && row[0].is_empty()) {
                rows.push(std::mem::take(&mut row));
            }
            row.clear();
            at_field_start = true;
        } else if c.is_whitespace() && at_field_start {
            // skip leading whitespace
        } else {
            field.push(c);
            at_field_start = false;
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::lines_of;

    #[test]
    fn csv() {
        assert_eq!(
            parse_csv("a, \"b, c\", \"say \"\"hi\"\"\"\n1,2,3\n", ',', '"', None),
            vec![vec!["a", "b, c", "say \"hi\""], vec!["1", "2", "3"]]
        );
        assert_eq!(parse_csv("\"multi\nline\",x", ',', '"', None), vec![vec!["multi\nline", "x"]]);
    }

    #[test]
    fn simple_table_with_header_continuation_and_span() {
        let src = "=====  =====  ======\n  A      B    Out\n=====  =====  ======\nFalse  False  False\nTrue   False  False\n       cont.\n------------  ------\nBoth          True\n=====  =====  ======\n";
        let lines = lines_of(src, 0);
        let t = parse_simple(&lines, 0).unwrap().ok().unwrap();
        assert_eq!(t.header_rows, 1);
        assert_eq!(t.rows.len(), 4);
        assert_eq!(t.rows[2].cells[1].lines.len(), 2, "continuation line joined");
        assert_eq!(t.rows[2].cells.len(), 2);
        assert_eq!(t.rows[2].cells[0].span, 2);
        assert_eq!(t.end, 9);
    }
}
