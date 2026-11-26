//! HTML fragment writer. Produces body content only; the viewer supplies the
//! surrounding page and stylesheet.

use crate::ast::*;
use std::fmt::Write;

pub fn to_html(doc: &Document) -> String {
    let mut out = String::new();
    blocks(&mut out, &doc.children);
    out
}

fn blocks(out: &mut String, bs: &[Block]) {
    for b in bs {
        block(out, b);
    }
}

fn block(out: &mut String, b: &Block) {
    match b {
        Block::Section(s) => {
            let h = s.level.min(6);
            let _ = write!(out, "<section id=\"{}\" data-line=\"{}\">\n<h{h}>", esc(&s.id), s.span.start);
            out.push_str(&esc(&s.title));
            let _ = writeln!(out, "</h{h}>");
            blocks(out, &s.children);
            out.push_str("</section>\n");
        }
        Block::Paragraph { text, span } => {
            let _ = writeln!(out, "<p data-line=\"{}\">{}</p>", span.start, esc(text));
        }
        Block::Transition { .. } => out.push_str("<hr class=\"docutils\">\n"),
        Block::Table(t) => table(out, t),
        Block::Unsupported { kind, text, span } => {
            let _ = writeln!(
                out,
                "<div class=\"vw-unsupported\" data-kind=\"{}\" data-line=\"{}\"><span class=\"vw-badge\">unsupported: {}</span><pre>{}</pre></div>",
                esc(kind),
                span.start,
                esc(kind),
                esc(text)
            );
        }
    }
}

fn table(out: &mut String, t: &Table) {
    let _ = writeln!(out, "<table class=\"docutils\" data-line=\"{}\">", t.span.start);
    let total: usize = t.col_widths.iter().sum::<usize>().max(1);
    out.push_str("<colgroup>");
    for w in &t.col_widths {
        let _ = write!(out, "<col style=\"width: {}%\">", w * 100 / total);
    }
    out.push_str("</colgroup>\n");
    let (head, body) = t.rows.split_at(t.header_rows.min(t.rows.len()));
    for (tag, cell_tag, rows) in [("thead", "th", head), ("tbody", "td", body)] {
        if rows.is_empty() {
            continue;
        }
        let _ = writeln!(out, "<{tag}>");
        for row in rows {
            out.push_str("<tr>");
            for c in &row.cells {
                let _ = write!(out, "<{cell_tag}");
                if c.col_span > 1 {
                    let _ = write!(out, " colspan=\"{}\"", c.col_span);
                }
                if c.row_span > 1 {
                    let _ = write!(out, " rowspan=\"{}\"", c.row_span);
                }
                out.push('>');
                blocks(out, &c.children);
                let _ = write!(out, "</{cell_tag}>");
            }
            out.push_str("</tr>\n");
        }
        let _ = writeln!(out, "</{tag}>");
    }
    out.push_str("</table>\n");
}

pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}
