//! Markdown → sanitized HTML (GitHub-flavoured, via comrak + ammonia).

use comrak::nodes::{NodeHtmlBlock, NodeValue};
use comrak::{Arena, Options, format_html, parse_document};
use std::collections::HashSet;

/// Fenced-code languages handed to the shared diagram pipeline instead of
/// being shown as code. Keep in sync with `ui/src/diagrams/kinds.ts`.
pub const DIAGRAM_KINDS: &[&str] = &[
    "wavedrom", "mermaid", "graphviz", "dot", "svgbob", "ditaa", "pikchr", "vega", "vegalite", "vega-lite", "bytefield",
    "nomnoml", "plantuml", "uml", "d2", "structurizr", "tikz", "blockdiag", "seqdiag", "nwdiag", "actdiag", "packetdiag",
    "rackdiag", "erd", "gnuplot", "lilypond", "umlet", "bpmn", "excalidraw", "dbml", "symbolator", "smcat", "wireviz",
    "a2s", "kroki", "meme", "msc", "syntrax",
];

/// Alternative fence names → the canonical kind.
fn canonical_kind(kind: &str) -> &str {
    match kind {
        "dot" => "graphviz",
        "vega-lite" => "vegalite",
        "uml" => "plantuml",
        k => k,
    }
}

fn options() -> Options<'static> {
    let mut o = Options::default();
    let e = &mut o.extension;
    e.strikethrough = true;
    e.table = true;
    e.autolink = true;
    e.tasklist = true;
    e.footnotes = true;
    e.alerts = true;
    e.description_lists = true;
    e.superscript = false; // `^` is common in plain prose
    e.math_dollars = true;
    e.math_code = true;
    e.front_matter_delimiter = Some("---".into());
    e.header_id_prefix = Some(String::new());
    // Raw HTML is passed through by comrak and then sanitized by ammonia.
    o.render.r#unsafe = true;
    o.render.github_pre_lang = false;
    o.render.sourcepos = true;
    o
}

/// Render Markdown to an HTML fragment that is safe to insert into the view.
pub fn render(src: &str) -> String {
    let arena = Arena::new();
    let opts = options();
    let root = parse_document(&arena, src, &opts);

    for node in root.descendants() {
        let mut data = node.data.borrow_mut();
        let replacement = match &data.value {
            NodeValue::CodeBlock(cb) if cb.fenced => {
                let lang = cb.info.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                DIAGRAM_KINDS.contains(&lang.as_str()).then(|| {
                    let kind = canonical_kind(&lang);
                    format!("<div class=\"vw-diagram\" data-kind=\"{kind}\">{}</div>\n", escape(&cb.literal))
                })
            }
            NodeValue::FrontMatter(fm) => Some(front_matter_html(fm)),
            _ => None,
        };
        if let Some(html) = replacement {
            data.value = NodeValue::HtmlBlock(NodeHtmlBlock::new(html));
        }
    }

    let mut html = String::new();
    format_html(root, &opts, &mut html).expect("writing to a String cannot fail");
    sanitizer().clean(&html).to_string()
}

/// Sanitize an HTML fragment with the same rules as Markdown output (used
/// for RST `.. raw:: html`).
pub fn sanitize_html(html: &str) -> String {
    sanitizer().clean(html).to_string()
}

/// YAML/TOML front matter is metadata: keep it available but collapsed.
fn front_matter_html(raw: &str) -> String {
    let body = raw.trim().trim_start_matches("---").trim_end_matches("---").trim();
    format!(
        "<details class=\"vw-frontmatter\"><summary>Front matter</summary><pre>{}</pre></details>\n",
        escape(body)
    )
}

fn sanitizer() -> ammonia::Builder<'static> {
    let mut b = ammonia::Builder::default();
    b.add_tags(["section", "details", "summary", "input", "dl", "dt", "dd", "kbd", "sub", "sup"])
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .add_tag_attributes("td", ["align"])
        .add_tag_attributes("th", ["align"])
        .add_tag_attributes("ol", ["start"])
        .add_generic_attributes(["class", "id", "title", "aria-hidden"])
        .add_generic_attribute_prefixes(["data-"])
        .url_relative(ammonia::UrlRelative::PassThrough)
        .link_rel(Some("noopener noreferrer"))
        // Checkboxes from task lists are display-only.
        .attribute_filter(|el, attr, value| match (el, attr) {
            ("input", "type") if value != "checkbox" => None,
            _ => Some(value.into()),
        });
    // Only checkboxes may be inputs; force them read-only.
    b.set_tag_attribute_value("input", "disabled", "");
    let mut schemes: HashSet<&str> = ["http", "https", "mailto"].into_iter().collect();
    schemes.insert("data");
    b.url_schemes(schemes);
    b
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gfm_basics() {
        let html = render("# Title\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n- [ ] todo\n\n~~old~~ https://example.com\n");
        assert!(html.contains("id=\"title\""), "{html}");
        assert!(html.contains("<table "), "{html}");
        assert!(html.contains(">old</del>"), "{html}");
        assert!(html.contains("type=\"checkbox\""));
        assert!(html.contains("disabled"));
        assert!(html.contains("href=\"https://example.com\""));
    }

    #[test]
    fn diagram_fences_become_placeholders() {
        let html = render("```wavedrom\n{ signal: [{ name: 'a<b', wave: '01' }] }\n```\n\n```rust\nfn x() {}\n```\n");
        assert!(html.contains("<div class=\"vw-diagram\" data-kind=\"wavedrom\">{ signal: [{ name: 'a&lt;b'"), "{html}");
        assert!(html.contains("<code class=\"language-rust\">"), "{html}");
        assert!(render("```dot\ndigraph { a -> b }\n```\n").contains("data-kind=\"graphviz\""));
        assert!(render("```mermaid\ngraph TD; A-->B\n```\n").contains("data-kind=\"mermaid\""));
    }

    #[test]
    fn alerts_and_footnotes() {
        let html = render("> [!WARNING]\n> Hot.\n\nText[^1].\n\n[^1]: Note.\n");
        assert!(html.contains("markdown-alert-warning"), "{html}");
        assert!(html.contains("footnote"), "{html}");
    }

    #[test]
    fn front_matter_is_collapsed() {
        let html = render("---\ntitle: X\n---\n\n# Body\n");
        assert!(html.contains("<details class=\"vw-frontmatter\"><summary>Front matter</summary><pre>title: X</pre>"), "{html}");
    }

    #[test]
    fn raw_html_is_sanitized() {
        let html = render(concat!(
            "<script>alert(1)</script>\n\n",
            "<img src=\"x.png\" onerror=\"alert(1)\">\n\n",
            "<a href=\"javascript:alert(1)\">x</a>\n\n",
            "<iframe src=\"https://evil\"></iframe>\n\n",
            "<input type=\"text\" value=\"phish\">\n\n",
            "<details><summary>More</summary>ok</details>\n",
        ));
        for bad in ["<script", "onerror", "javascript:", "<iframe", "type=\"text\"", "alert(1)</"] {
            assert!(!html.contains(bad), "{bad} survived: {html}");
        }
        assert!(html.contains("<img src=\"x.png\">"), "{html}");
        assert!(html.contains("<details><summary>More</summary>ok</details>"), "{html}");
    }

    #[test]
    fn source_lines_are_kept_for_scroll_sync() {
        assert!(render("para\n").contains("data-sourcepos=\"1:1-1:4\""));
    }
}
