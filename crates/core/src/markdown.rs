//! Markdown → sanitized HTML (GitHub-flavoured, via comrak + ammonia).
//!
//! Beyond GFM, the common dialect extensions are rendered too: Obsidian
//! callouts and wiki links, `==mark==` / `++insert++`, heading attributes,
//! Docusaurus/VuePress `:::` containers, MkDocs admonitions and content
//! tabs, abbreviations and `[TOC]` markers. Emoji shortcodes use Unicode.

mod pre;

use comrak::nodes::{AstNode, CalloutFold, NodeHtmlBlock, NodeValue};
use comrak::{Anchorizer, Arena, Options, format_html, parse_document};
use std::collections::{HashMap, HashSet};

/// Fenced-code languages handed to the shared diagram pipeline instead of
/// being shown as code. Keep in sync with `ui/src/diagrams/kinds.ts`.
pub const DIAGRAM_KINDS: &[&str] = &[
    "wavedrom", "mermaid", "graphviz", "dot", "svgbob", "ditaa", "pikchr", "vega", "vegalite", "vega-lite", "bytefield",
    "nomnoml", "geojson", "topojson", "stl", "drawio", "dio", "plantuml", "uml", "d2", "structurizr", "tikz", "blockdiag", "seqdiag",
    "nwdiag", "actdiag", "packetdiag", "rackdiag", "erd", "gnuplot", "lilypond", "umlet", "bpmn", "excalidraw", "dbml",
    "symbolator", "smcat", "wireviz", "a2s", "kroki", "meme", "msc", "syntrax",
];

/// Alternative fence names → the canonical kind.
fn canonical_kind(kind: &str) -> &str {
    match kind {
        "dot" => "graphviz",
        "vega-lite" => "vegalite",
        "uml" => "plantuml",
        "dio" => "drawio",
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
    // GitHub alerts are parsed as Obsidian callouts (a superset) and given
    // GitHub's markup below.
    e.ofm_callouts = true;
    e.description_lists = true;
    e.superscript = false; // `^` is common in plain prose
    e.math_dollars = true;
    e.math_code = true;
    e.shortcodes = true;
    e.highlight = true;
    e.insert = true;
    e.wikilinks_title_after_pipe = true;
    e.block_directive = true;
    e.header_attributes = true;
    e.front_matter_delimiter = Some("---".into());
    e.header_id_prefix = Some(String::new());
    // Raw HTML is passed through by comrak and then sanitized by ammonia.
    o.render.r#unsafe = true;
    o.render.github_pre_lang = false;
    o.render.sourcepos = true;
    o.render.attributes = true;
    o
}

/// Render Markdown to an HTML fragment that is safe to insert into the view.
pub fn render(src: &str) -> String {
    let pre = pre::preprocess(src);
    let arena = Arena::new();
    let opts = options();
    let root = parse_document(&arena, &pre.text, &opts);
    let abbr = Abbreviations::new(pre.abbreviations);

    let nodes: Vec<_> = root.descendants().collect();
    let tabs = tab_groups(&nodes);
    for node in nodes {
        transform(&arena, node, &tabs, &abbr);
    }

    let mut html = String::new();
    format_html(root, &opts, &mut html).expect("writing to a String cannot fail");
    sanitizer().clean(&html).to_string()
}

type Node<'a> = &'a AstNode<'a>;

fn html_block<'a>(arena: &'a Arena<'a>, html: impl Into<String>) -> Node<'a> {
    arena.alloc(AstNode::from(NodeValue::HtmlBlock(NodeHtmlBlock::new(html))))
}

/// Replace `node` by its children, between two raw HTML blocks.
fn unwrap_between<'a>(arena: &'a Arena<'a>, node: Node<'a>, open: String, close: &str) {
    node.insert_before(html_block(arena, open));
    let children: Vec<_> = node.children().collect();
    for c in children {
        c.detach();
        node.insert_before(c);
    }
    node.insert_before(html_block(arena, close));
    node.detach();
}

fn transform<'a>(arena: &'a Arena<'a>, node: Node<'a>, tabs: &HashMap<*const AstNode<'a>, (bool, bool)>, abbr: &Abbreviations) {
    enum Action {
        Html(String),
        Inline(String),
        Callout(String, CalloutFold),
        Directive(String),
        Toc,
    }
    let action = {
        let data = node.data.borrow();
        match &data.value {
            NodeValue::CodeBlock(cb) if cb.fenced => {
                let lang = cb.info.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                DIAGRAM_KINDS.contains(&lang.as_str()).then(|| {
                    let kind = canonical_kind(&lang);
                    Action::Html(format!("<div class=\"vw-diagram\" data-kind=\"{kind}\">{}</div>\n", escape(&cb.literal)))
                })
            }
            NodeValue::FrontMatter(fm) => Some(Action::Html(front_matter_html(fm))),
            NodeValue::Callout(c) => Some(Action::Callout(c.callout_type.clone(), c.fold)),
            NodeValue::BlockDirective(d) => Some(Action::Directive(d.info.clone())),
            NodeValue::WikiLink(w) if w.embed && is_image(&w.url) => {
                let label = text_of(node);
                Some(Action::Inline(embed_image(&w.url, &label)))
            }
            NodeValue::Paragraph if is_toc_marker(node) => Some(Action::Toc),
            NodeValue::Text(t) if !abbr.is_empty() && !in_heading(node) => abbr.apply(t).map(Action::Inline),
            _ => None,
        }
    };
    if let NodeValue::WikiLink(w) = &mut node.data.borrow_mut().value {
        w.url = wiki_target(&w.url);
    }
    match action {
        None => {}
        Some(Action::Html(html)) => node.data.borrow_mut().value = NodeValue::HtmlBlock(NodeHtmlBlock::new(html)),
        Some(Action::Inline(html)) => {
            node.insert_before(arena.alloc(AstNode::from(NodeValue::HtmlInline(html))));
            node.detach();
        }
        Some(Action::Toc) => {
            node.insert_before(html_block(arena, "<nav class=\"vw-toc\" aria-label=\"Table of contents\"></nav>\n"));
            node.detach();
        }
        Some(Action::Callout(kind, fold)) => {
            let title = node.first_child().filter(|c| matches!(c.data.borrow().value, NodeValue::CalloutTitle));
            let fold = match fold {
                CalloutFold::None => None,
                CalloutFold::Collapsed => Some(false),
                CalloutFold::Expanded => Some(true),
            };
            match title {
                Some(t) => {
                    // The title node holds a paragraph; keep just that.
                    let inner: Vec<_> = t.children().collect();
                    if inner.len() != 1 {
                        alert(arena, node, &kind, Some(text_of(t)), fold);
                        t.detach();
                        return;
                    }
                    inner[0].detach();
                    t.insert_before(inner[0]);
                    t.detach();
                    alert(arena, node, &kind, None, fold);
                }
                None => alert(arena, node, &kind, Some(default_title(&kind)), fold),
            }
        }
        Some(Action::Directive(info)) => {
            let (name, title) = directive_info(&info);
            if name == "vw-tab" {
                let (first, last) = tabs.get(&(node as *const _)).copied().unwrap_or((true, true));
                let title = title.unwrap_or_default();
                if first {
                    node.insert_before(html_block(arena, "<div class=\"vw-tabs\">\n"));
                }
                if last {
                    node.insert_after(html_block(arena, "</div>\n"));
                }
                unwrap_between(arena, node, format!("<div class=\"vw-tab\" data-title=\"{}\">\n", escape(&title)), "</div>\n");
            } else if name == "details" {
                let t = title.unwrap_or_else(|| "Details".into());
                let open = format!("<details class=\"vw-container\"><summary>{}</summary>\n", escape(&t));
                unwrap_between(arena, node, open, "</details>\n");
            } else if alert_family(&name).is_some() {
                let t = title.unwrap_or_else(|| default_title(&name));
                alert(arena, node, &name, Some(t), None);
            } else {
                let mut open = format!("<div class=\"vw-container\" data-name=\"{}\">\n", escape(&name));
                if let Some(t) = title {
                    open.push_str(&format!("<p class=\"vw-container-title\">{}</p>\n", escape(&t)));
                }
                unwrap_between(arena, node, open, "</div>\n");
            }
        }
    }
}

/// GitHub's alert markup for any callout or admonition. `title`: a plain
/// title to add (otherwise the node's first child is the title paragraph).
/// `fold`: Some(open) makes it collapsible.
fn alert<'a>(arena: &'a Arena<'a>, node: Node<'a>, kind: &str, title: Option<String>, fold: Option<bool>) {
    let family = alert_family(kind).unwrap_or("note");
    let class = format!("markdown-alert markdown-alert-{family}");
    let kind = escape(kind);
    let (open, close) = match fold {
        None => (format!("<div class=\"{class}\" data-callout=\"{kind}\">\n"), "</div>\n"),
        Some(o) => (
            format!("<details class=\"{class}\" data-callout=\"{kind}\"{}>\n", if o { " open" } else { "" }),
            "</details>\n",
        ),
    };
    let (tag_open, tag_close) = if fold.is_some() {
        ("<summary class=\"markdown-alert-title\">", "</summary>\n")
    } else {
        ("<div class=\"markdown-alert-title\">", "</div>\n")
    };
    match title {
        Some(t) => {
            unwrap_between(arena, node, format!("{open}{tag_open}{}{tag_close}", escape(&t)), close);
        }
        None => {
            let t = node.first_child().expect("callout title");
            t.insert_before(html_block(arena, tag_open));
            t.insert_after(html_block(arena, tag_close));
            unwrap_between(arena, node, open, close);
        }
    }
}

/// Callout, admonition and container names → one of the styled families.
fn alert_family(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "note" | "info" | "todo" | "abstract" | "summary" | "tldr" | "seealso" | "see-also" => "note",
        "tip" | "hint" | "success" | "check" | "done" => "tip",
        "important" | "example" => "important",
        "warning" | "attention" | "question" | "help" | "faq" => "warning",
        "caution" | "danger" | "error" | "failure" | "fail" | "missing" | "bug" => "caution",
        "quote" | "cite" => "quote",
        _ => return None,
    })
}

fn default_title(kind: &str) -> String {
    let words = kind.replace(['-', '_'], " ");
    let mut c = words.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// `tip[Title]`, `tip Title`, `tip` → (name, title).
fn directive_info(info: &str) -> (String, Option<String>) {
    let info = info.trim();
    let end = info.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(info.len());
    let name = info[..end].to_ascii_lowercase();
    let rest = info[end..].trim();
    let title = if let Some(r) = rest.strip_prefix('[') {
        r.rfind(']').map(|e| r[..e].to_string())
    } else if rest.starts_with('{') {
        None
    } else {
        Some(rest.to_string())
    };
    (name, title.filter(|t| !t.trim().is_empty()))
}

/// For each `vw-tab` directive: (first of its group, last of its group).
fn tab_groups<'a>(nodes: &[Node<'a>]) -> HashMap<*const AstNode<'a>, (bool, bool)> {
    let is_tab = |n: Option<Node<'a>>| {
        n.is_some_and(|n| matches!(&n.data.borrow().value, NodeValue::BlockDirective(d) if directive_info(&d.info).0 == "vw-tab"))
    };
    nodes
        .iter()
        .filter(|n| is_tab(Some(n)))
        .map(|n| (*n as *const _, (!is_tab(n.previous_sibling()), !is_tab(n.next_sibling()))))
        .collect()
}

fn text_of<'a>(node: Node<'a>) -> String {
    node.descendants()
        .filter_map(|n| match &n.data.borrow().value {
            NodeValue::Text(t) => Some(t.to_string()),
            _ => None,
        })
        .collect()
}

fn in_heading<'a>(node: Node<'a>) -> bool {
    node.ancestors().any(|a| matches!(a.data.borrow().value, NodeValue::Heading(_)))
}

/// A paragraph holding only `[TOC]` (many tools) or `[[_TOC_]]` (GitLab).
fn is_toc_marker<'a>(node: Node<'a>) -> bool {
    let mut children = node.children();
    let (Some(only), None) = (children.next(), children.next()) else {
        return text_of(node).trim() == "[TOC]";
    };
    match &only.data.borrow().value {
        NodeValue::WikiLink(w) => w.url == "_TOC_",
        NodeValue::Text(t) => t.trim() == "[TOC]",
        _ => false,
    }
}

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "bmp", "ico"];

fn extension(path: &str) -> Option<String> {
    let file = path.rsplit('/').next()?;
    file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())
}

fn is_image(url: &str) -> bool {
    extension(url.split('#').next().unwrap_or(url)).is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.as_str()))
}

/// `![[image.png|300]]` / `![[image.png|300x200]]` / `![[image.png|alt]]`.
fn embed_image(url: &str, label: &str) -> String {
    let src = escape(&percent_spaces(url));
    let size = label.split_once('x').map_or((label, None), |(w, h)| (w, Some(h)));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if digits(size.0) && size.1.is_none_or(digits) {
        let h = size.1.map(|h| format!(" height=\"{h}\"")).unwrap_or_default();
        return format!("<img src=\"{src}\" alt=\"\" width=\"{}\"{h}>", size.0);
    }
    let alt = if label == url { "" } else { label };
    format!("<img src=\"{src}\" alt=\"{}\">", escape(alt))
}

fn percent_spaces(s: &str) -> String {
    s.replace(' ', "%20")
}

/// Wiki link target → a relative link: `Page` → `Page.md`, `Page#Some
/// heading` → `Page.md#some-heading`, `#Heading` → `#heading`.
fn wiki_target(url: &str) -> String {
    if url.contains("://") || url.starts_with("mailto:") || url.ends_with(".md") && !url.contains('#') {
        return url.to_string();
    }
    let (page, frag) = url.split_once('#').map_or((url, None), |(p, f)| (p, Some(f)));
    let mut out = page.to_string();
    if !page.is_empty() && extension(page).is_none() {
        out.push_str(".md");
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(&Anchorizer::new().anchorize(f));
    }
    out
}

/// Abbreviations from `*[ABBR]: expansion` lines, applied to text.
struct Abbreviations(Vec<(String, String)>);

impl Abbreviations {
    fn new(mut list: Vec<(String, String)>) -> Self {
        // Longest first, so "HTML5" wins over "HTML".
        list.sort_by_key(|(a, _)| std::cmp::Reverse(a.len()));
        Abbreviations(list)
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The text as HTML with each whole-word abbreviation wrapped in
    /// `<abbr>`, or None when there are none.
    fn apply(&self, text: &str) -> Option<String> {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let mut out = String::new();
        let mut i = 0;
        let mut found = false;
        'scan: while i < text.len() {
            let before = text[..i].chars().next_back();
            if !word(before) {
                for (a, exp) in &self.0 {
                    if text[i..].starts_with(a.as_str()) && !word(text[i + a.len()..].chars().next()) {
                        out.push_str(&format!("<abbr title=\"{}\">{}</abbr>", escape(exp), escape(a)));
                        i += a.len();
                        found = true;
                        continue 'scan;
                    }
                }
            }
            let c = text[i..].chars().next().expect("in bounds");
            out.push_str(&escape(c.encode_utf8(&mut [0; 4])));
            i += c.len_utf8();
        }
        found.then_some(out)
    }
}

/// Sanitize an HTML fragment with the same rules as Markdown output (used
/// for RST `.. raw:: html`).
pub fn sanitize_html(html: &str) -> String {
    sanitizer().clean(html).to_string()
}

/// Front matter as a table, the way GitHub shows it: one column per
/// top-level key. Anything that isn't simple YAML stays as collapsed text.
fn front_matter_html(raw: &str) -> String {
    let body = raw.trim().trim_start_matches("---").trim_end_matches("---").trim_matches('\n');
    let Some(pairs) = yaml_top_level(body).filter(|p| !p.is_empty()) else {
        return format!(
            "<details class=\"vw-frontmatter\"><summary>Front matter</summary><pre>{}</pre></details>\n",
            escape(body.trim())
        );
    };
    let head: String = pairs.iter().map(|(k, _)| format!("<th>{}</th>", escape(k))).collect();
    let row: String = pairs.iter().map(|(_, v)| format!("<td>{}</td>", yaml_value_html(v))).collect();
    format!("<table class=\"vw-frontmatter\"><thead><tr>{head}</tr></thead><tbody><tr>{row}</tr></tbody></table>\n")
}

/// Top-level `key: value` pairs; the value keeps its indented block lines.
/// None when a top-level line isn't a key.
fn yaml_top_level(body: &str) -> Option<Vec<(String, String)>> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for line in body.lines() {
        let t = line.trim_end();
        if t.trim().is_empty() || t.trim_start().starts_with('#') && !line.starts_with(' ') {
            if let Some((_, v)) = pairs.last_mut().filter(|_| t.trim().is_empty()) {
                v.push('\n');
            }
            continue;
        }
        let top = !t.starts_with([' ', '\t']);
        if top && !t.starts_with("- ") {
            let (k, v) = t.split_once(':')?;
            if k.trim().is_empty() || k.contains(['{', '[', '"']) && !k.starts_with('"') {
                return None;
            }
            pairs.push((k.trim().trim_matches(['"', '\'']).to_string(), v.trim().to_string()));
        } else {
            let (_, v) = pairs.last_mut()?;
            v.push('\n');
            v.push_str(t);
        }
    }
    Some(pairs)
}

fn yaml_value_html(v: &str) -> String {
    let v = v.trim_end();
    let Some((first, rest)) = v.split_once('\n') else {
        return escape(unquote(v));
    };
    let lines: Vec<&str> = rest.lines().filter(|l| !l.trim().is_empty()).collect();
    let dedent = lines.iter().map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    let block: Vec<&str> = lines.iter().map(|l| &l[dedent..]).collect();
    if first.trim().is_empty() && block.iter().all(|l| l.starts_with("- ") && !l[2..].contains(": ")) {
        let items: String = block.iter().map(|l| format!("<li>{}</li>", escape(unquote(l[2..].trim())))).collect();
        return format!("<ul>{items}</ul>");
    }
    let text = if first.trim().is_empty() || matches!(first.trim(), "|" | ">" | "|-" | ">-") {
        block.join("\n")
    } else {
        format!("{first}\n{}", block.join("\n"))
    };
    format!("<pre>{}</pre>", escape(&text))
}

fn unquote(v: &str) -> &str {
    let v = v.trim();
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return &v[1..v.len() - 1];
        }
    }
    v
}

fn sanitizer() -> ammonia::Builder<'static> {
    let mut b = ammonia::Builder::default();
    b.add_tags(["section", "details", "summary", "input", "dl", "dt", "dd", "kbd", "sub", "sup", "picture", "source"])
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .add_tag_attributes("td", ["align"])
        .add_tag_attributes("th", ["align"])
        .add_tag_attributes("ol", ["start"])
        .add_tag_attributes("details", ["open"])
        // GitHub READMEs: <a name> anchors, align="center" headers,
        // <picture> with light/dark sources.
        .add_tag_attributes("a", ["name"])
        .add_tag_attributes("img", ["srcset"])
        .add_tag_attributes("source", ["srcset", "media", "type", "width", "height"])
        .add_tag_attributes("p", ["align"])
        .add_tag_attributes("div", ["align"])
        .add_tag_attributes("h1", ["align"])
        .add_tag_attributes("h2", ["align"])
        .add_tag_attributes("h3", ["align"])
        .add_tag_attributes("h4", ["align"])
        .add_tag_attributes("h5", ["align"])
        .add_tag_attributes("h6", ["align"])
        .add_generic_attributes(["class", "id", "title", "aria-hidden", "aria-label"])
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
    fn front_matter_is_a_table() {
        let html = render("---\ntitle: \"X\"\ntags:\n  - a\n  - b\n---\n\n# Body\n");
        assert!(html.contains("<table class=\"vw-frontmatter\"><thead><tr><th>title</th><th>tags</th></tr></thead>"), "{html}");
        assert!(html.contains("<td>X</td><td><ul><li>a</li><li>b</li></ul></td>"), "{html}");
        // Not simple YAML: collapsed text.
        let html = render("---\n- just a list\n---\n");
        assert!(html.contains("<details class=\"vw-frontmatter\">"), "{html}");
    }

    #[test]
    fn callouts_use_github_markup() {
        let html = render("> [!NOTE]\n> gh\n\n> [!faq]- Why?\n> because\n\n> [!tip]+\n> open\n");
        assert!(html.contains("<div class=\"markdown-alert markdown-alert-note\" data-callout=\"note\">\n<div class=\"markdown-alert-title\">Note</div>"), "{html}");
        assert!(html.contains("<details class=\"markdown-alert markdown-alert-warning\" data-callout=\"faq\">"), "{html}");
        assert!(html.contains("<summary class=\"markdown-alert-title\">\n<p"), "{html}");
        assert!(html.contains(">Why?</p>"), "{html}");
        assert!(html.contains("data-callout=\"tip\" open=\"\">"), "{html}");
    }

    #[test]
    fn mkdocs_and_docusaurus_blocks() {
        let html = render("!!! danger \"Hot\"\n    body\n\n:::info[Read]\nx\n:::\n\n:::custom\ny\n:::\n");
        assert!(html.contains("markdown-alert-caution\" data-callout=\"danger\""), "{html}");
        assert!(html.contains("<div class=\"markdown-alert markdown-alert-note\" data-callout=\"info\">\n<div class=\"markdown-alert-title\">Read</div>"), "{html}");
        assert!(html.contains("<div class=\"vw-container\" data-name=\"custom\">"), "{html}");
    }

    #[test]
    fn content_tabs_are_grouped() {
        let html = render("=== \"A\"\n\n    one\n\n=== \"B\"\n\n    two\n\nafter\n");
        assert_eq!(html.matches("<div class=\"vw-tabs\">").count(), 1, "{html}");
        assert!(html.contains("<div class=\"vw-tab\" data-title=\"A\">"), "{html}");
        assert!(html.contains("<div class=\"vw-tab\" data-title=\"B\">"), "{html}");
        let after = html.find(">after</p>").unwrap();
        assert!(html[..after].rfind("</div>\n</div>").is_some(), "{html}");
    }

    #[test]
    fn inline_extensions() {
        let html = render("==m== ++i++ :rocket: :+1: :shipit:\n");
        assert!(html.contains("<mark") && html.contains("<ins"), "{html}");
        assert!(html.contains("🚀 👍 :shipit:"), "{html}");
    }

    #[test]
    fn wiki_links_and_embeds() {
        let html = render("[[Page]] [[Other page#My Heading|label]] [[#Local]] ![[pic.png|120]] ![[a b.png]]\n");
        assert!(html.contains("href=\"Page.md\""), "{html}");
        assert!(html.contains("href=\"Other%20page.md#my-heading\""), "{html}");
        assert!(html.contains("href=\"#local\""), "{html}");
        assert!(html.contains("<img src=\"pic.png\" alt=\"\" width=\"120\">"), "{html}");
        assert!(html.contains("<img src=\"a%20b.png\" alt=\"\">"), "{html}");
    }

    #[test]
    fn heading_attributes_and_toc_markers() {
        let html = render("[TOC]\n\n## Head {#own .wide}\n\n[[_TOC_]]\n");
        assert!(html.contains("id=\"own\""), "{html}");
        assert!(html.contains("class=\"wide\""), "{html}");
        assert_eq!(html.matches("<nav class=\"vw-toc\"").count(), 2, "{html}");
    }

    #[test]
    fn abbreviations() {
        let html = render("HTML and HTML5, not XHTML.\n\n*[HTML]: Hyper Text\n*[HTML5]: Version 5\n");
        assert!(html.contains("<abbr title=\"Hyper Text\">HTML</abbr> and <abbr title=\"Version 5\">HTML5</abbr>, not XHTML."), "{html}");
        assert!(!html.contains("*["), "{html}");
    }

    #[test]
    fn github_readme_html() {
        let html = render("<p align=\"center\"><a name=\"top\"></a><picture><source media=\"(prefers-color-scheme: dark)\" srcset=\"d.png\"><img src=\"l.png\" width=\"50\"></picture></p>\n\n<h1 align=\"center\">T</h1>\n\n<details open><summary>s</summary>x</details>\n");
        assert!(html.contains("<p align=\"center\">"), "{html}");
        assert!(html.contains("<a name=\"top\""), "{html}");
        assert!(html.contains("<source media=\"(prefers-color-scheme: dark)\" srcset=\"d.png\">"), "{html}");
        assert!(html.contains("<h1 align=\"center\">"), "{html}");
        assert!(html.contains("<details open=\"\">") || html.contains("<details open>"), "{html}");
    }

    #[test]
    fn map_and_model_fences_are_diagrams() {
        assert!(render("```dio\n<mxfile/>\n```\n").contains("data-kind=\"drawio\""));
        for k in ["geojson", "topojson", "stl", "drawio", "excalidraw"] {
            assert!(render(&format!("```{k}\n{{}}\n```\n")).contains(&format!("data-kind=\"{k}\"")), "{k}");
        }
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
