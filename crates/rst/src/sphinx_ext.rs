//! Directives from common Sphinx extensions: sphinx-design (grids, cards,
//! dropdowns, tab sets, buttons), sphinx-tabs, `hlist`, video embeds and
//! sphinxcontrib-bibtex's `bibliography`. They become plain elements; the
//! page adds behaviour (tabs, icons, citations) and the CSS the looks.

use crate::ast::*;
use crate::directives::{Parts, split};
use crate::inline::normalize_name;
use crate::parser::{Item, Line, Parser, blank, join_text};

/// Directive names handled here.
pub(crate) const NAMES: &[&str] = &[
    "grid", "grid-item", "grid-item-card", "card", "card-carousel", "dropdown", "tab-set", "tab-item", "tab-set-code",
    "button-link", "button-ref", "div", "tabs", "tab", "group-tab", "code-tab", "hlist", "youtube", "vimeo", "video",
    "bibliography",
];

fn el(tag: &'static str, classes: &[&str], children: Vec<Block>, span: Span) -> Block {
    Block::Element {
        tag,
        classes: classes.iter().map(|c| c.to_string()).collect(),
        attrs: Vec::new(),
        inline: Vec::new(),
        children,
        span,
    }
}

fn extra_classes(parts: &Parts, option: &str) -> Vec<String> {
    parts.opt(option).map(|c| c.split_whitespace().map(str::to_string).collect()).unwrap_or_default()
}

/// A tab of the shared tab component (`.vw-tabs > .vw-tab[data-title]`).
fn tab(title: String, children: Vec<Block>, span: Span) -> Block {
    Block::Element {
        tag: "div",
        classes: vec!["vw-tab".into()],
        attrs: vec![("data-title".into(), title)],
        inline: Vec::new(),
        children,
        span,
    }
}

pub(crate) fn run(p: &mut Parser, name: &str, first: &str, body: &[Line], at: &Line, span: Span) -> Vec<Item> {
    let block = |b: Block| vec![Item::Block(b)];
    match name {
        "grid" => {
            let parts = split(first, at, body, true);
            // "1 2 3 4" = columns at increasing widths; the viewer uses the widest.
            let cols = parts.args.split_whitespace().last().and_then(|c| c.parse::<u32>().ok()).unwrap_or(1).clamp(1, 12);
            let mut classes = vec!["sd-grid".to_string()];
            classes.extend(extra_classes(&parts, "class-container"));
            let children = p.sub_body(&parts.content);
            block(Block::Element {
                tag: "div",
                classes,
                attrs: vec![("style".into(), format!("--sd-cols: {cols}"))],
                inline: Vec::new(),
                children,
                span,
            })
        }
        "grid-item" => {
            let parts = split(first, at, body, false);
            let mut b = el("div", &["sd-grid-item"], p.sub_body(&parts.content), span);
            if let Block::Element { classes, .. } = &mut b {
                classes.extend(extra_classes(&parts, "class"));
            }
            block(b)
        }
        "grid-item-card" => {
            let parts = split(first, at, body, true);
            let card = card(p, &parts, at, span);
            block(el("div", &["sd-grid-item"], vec![card], span))
        }
        "card" => {
            let parts = split(first, at, body, true);
            block(card(p, &parts, at, span))
        }
        "card-carousel" => {
            let parts = split(first, at, body, true);
            block(el("div", &["sd-carousel"], p.sub_body(&parts.content), span))
        }
        "dropdown" => {
            let parts = split(first, at, body, true);
            let mut classes = vec!["sd-dropdown".to_string()];
            if let Some(c) = parts.opt("color") {
                classes.push(format!("sd-color-{}", c.trim()));
            }
            classes.extend(extra_classes(&parts, "class-container"));
            let mut summary = Vec::new();
            if let Some(icon) = parts.opt("icon") {
                summary.push(octicon(icon.trim(), None));
                summary.push(Inline::Text(" ".into()));
            }
            summary.extend(if parts.args.is_empty() { vec![Inline::Text("…".into())] } else { p.inline(&parts.args, at) });
            let mut children = vec![Block::Element {
                tag: "summary",
                classes: vec!["sd-summary-title".into()],
                attrs: Vec::new(),
                inline: summary,
                children: Vec::new(),
                span,
            }];
            children.push(el("div", &["sd-summary-content"], p.sub_body(&parts.content), span));
            let mut items = name_target(p, &parts, span);
            items.push(Item::Block(Block::Element {
                tag: "details",
                classes,
                attrs: if parts.flag("open") { vec![("open".into(), String::new())] } else { Vec::new() },
                inline: Vec::new(),
                children,
                span,
            }));
            items
        }
        "tab-set" | "tabs" => {
            let parts = split(first, at, body, false);
            let mut b = el("div", &["vw-tabs"], p.sub_body(&parts.content), span);
            if let Block::Element { classes, .. } = &mut b {
                classes.extend(extra_classes(&parts, "class"));
            }
            block(b)
        }
        "tab-item" | "tab" | "group-tab" => {
            let parts = split(first, at, body, true);
            let title = crate::inline::plain_text(&p.inline(&parts.args, at));
            let mut items = name_target(p, &parts, span);
            items.push(Item::Block(tab(title, p.sub_body(&parts.content), span)));
            items
        }
        "code-tab" => {
            // sphinx-tabs: `.. code-tab:: lang [Title]` with the code as content.
            let parts = split(first, at, body, true);
            let mut words = parts.args.split_whitespace();
            let lang = words.next().unwrap_or("text").to_lowercase();
            let rest: Vec<&str> = words.collect();
            let title = if rest.is_empty() { language_title(&lang) } else { rest.join(" ") };
            let code = code_block(&parts, Some(lang), span);
            block(tab(title, vec![code], span))
        }
        "tab-set-code" => {
            // sphinx-design: each code block (or literalinclude) becomes a tab
            // named after its language.
            let parts = split(first, at, body, false);
            let tabs = p
                .sub_body(&parts.content)
                .into_iter()
                .map(|b| {
                    let title = match &b {
                        Block::Literal(l) => l.lang.as_deref().map(language_title).unwrap_or_else(|| "Code".into()),
                        _ => "Code".into(),
                    };
                    tab(title, vec![b], span)
                })
                .collect();
            block(el("div", &["vw-tabs"], tabs, span))
        }
        "button-link" | "button-ref" => {
            let parts = split(first, at, body, true);
            let target_text = parts.args.trim().to_string();
            let target = if name == "button-link" {
                RefTarget::Uri(target_text.clone())
            } else if parts.opt("ref-type") == Some("doc") {
                RefTarget::Doc(target_text.clone())
            } else {
                RefTarget::Name(normalize_name(&target_text))
            };
            let text = join_text(&parts.content);
            let label = if text.trim().is_empty() { vec![Inline::Text(target_text)] } else { p.inline(text.trim(), at) };
            let color = parts.opt("color").unwrap_or("primary").trim().to_string();
            let mut classes = vec!["sd-btn".to_string(), format!("sd-btn-{color}")];
            if parts.flag("outline") {
                classes.push("sd-btn-outline".into());
            }
            if parts.flag("expand") {
                classes.push("sd-btn-expand".into());
            }
            block(Block::Element {
                tag: "p",
                classes,
                attrs: Vec::new(),
                inline: vec![Inline::Reference { children: label, target }],
                children: Vec::new(),
                span,
            })
        }
        "div" => {
            let parts = split(first, at, body, true);
            let classes: Vec<String> = parts.args.split_whitespace().map(str::to_string).collect();
            let refs: Vec<&str> = classes.iter().map(String::as_str).collect();
            block(el("div", &refs, p.sub_body(&parts.content), span))
        }
        "hlist" => {
            let parts = split(first, at, body, false);
            let columns = parts.opt("columns").and_then(|c| c.trim().parse::<usize>().ok()).unwrap_or(2).max(1);
            let mut out = Vec::new();
            for b in p.sub_body(&parts.content) {
                match b {
                    Block::BulletList { items, span } => {
                        let per = items.len().div_ceil(columns).max(1);
                        let cells = items
                            .chunks(per)
                            .map(|c| el("td", &[], vec![Block::BulletList { items: c.to_vec(), span }], span))
                            .collect();
                        out.push(Item::Block(el("table", &["hlist"], vec![el("tr", &[], cells, span)], span)));
                    }
                    other => out.push(Item::Block(other)),
                }
            }
            out
        }
        "youtube" | "vimeo" => {
            let parts = split(first, at, body, true);
            let id = parts.args.trim().to_string();
            let (href, label) = if name == "youtube" {
                (format!("https://www.youtube.com/watch?v={id}"), format!("YouTube video {id}"))
            } else {
                (format!("https://vimeo.com/{id}"), format!("Vimeo video {id}"))
            };
            block(video_link(href, label, span))
        }
        "video" => {
            // sphinxcontrib-video: `.. video:: path.mp4` (local) or a URL.
            let parts = split(first, at, body, true);
            let src = parts.args.trim().to_string();
            if src.contains("://") {
                return block(video_link(src.clone(), src, span));
            }
            let mut attrs = vec![("src".to_string(), src), ("controls".to_string(), String::new())];
            for opt in ["width", "height", "poster"] {
                if let Some(v) = parts.opt(opt) {
                    attrs.push((opt.into(), v.trim().to_string()));
                }
            }
            if parts.flag("loop") {
                attrs.push(("loop".into(), String::new()));
            }
            if parts.flag("muted") {
                attrs.push(("muted".into(), String::new()));
            }
            block(Block::Element { tag: "video", classes: vec!["video".into()], attrs, inline: Vec::new(), children: Vec::new(), span })
        }
        "bibliography" => {
            // sphinxcontrib-bibtex: the page fills this from the .bib files
            // named in conf.py (`bibtex_bibfiles`).
            let parts = split(first, at, body, true);
            let mut attrs = Vec::new();
            if let Some(style) = parts.opt("style") {
                attrs.push(("data-style".into(), style.trim().to_string()));
            }
            if parts.flag("all") {
                attrs.push(("data-all".into(), String::new()));
            }
            if parts.opt("filter").is_some() {
                p.diag(at, Severity::Info, "bibliography :filter: is not supported; listing the cited entries");
            }
            block(Block::Element { tag: "div", classes: vec!["vw-bibliography-src".into()], attrs, inline: Vec::new(), children: Vec::new(), span })
        }
        _ => Vec::new(),
    }
}

/// `:name:` on a directive: an anchor before it.
fn name_target(p: &mut Parser, parts: &Parts, span: Span) -> Vec<Item> {
    match parts.opt("name") {
        Some(n) => {
            let id = p.ids.make(n);
            p.defs.targets.push((normalize_name(n), TargetKind::Internal(id.clone())));
            vec![Item::Block(Block::Target { id, span })]
        }
        None => Vec::new(),
    }
}

fn video_link(href: String, label: String, span: Span) -> Block {
    Block::Element {
        tag: "p",
        classes: vec!["vw-video".into()],
        attrs: Vec::new(),
        inline: vec![Inline::Element {
            tag: "a",
            attrs: vec![("class".into(), "vw-video-link".into()), ("href".into(), href)],
            children: vec![
                Inline::Element { tag: "span", attrs: vec![("class".into(), "vw-video-play".into())], children: vec![Inline::Text("▶".into())] },
                Inline::Text(format!(" {label}")),
                Inline::Element {
                    tag: "span",
                    attrs: vec![("class".into(), "vw-video-note".into())],
                    children: vec![Inline::Text("opens in the browser".into())],
                },
            ],
        }],
        children: Vec::new(),
        span,
    }
}

fn code_block(parts: &Parts, lang: Option<String>, span: Span) -> Block {
    Block::Literal(Literal {
        text: join_text(&parts.content),
        kind: LiteralKind::Code,
        lang,
        linenos: parts.flag("linenos").then_some(1),
        emphasize: Vec::new(),
        caption: None,
        span,
    })
}

fn language_title(lang: &str) -> String {
    match lang {
        "py" | "python" | "python3" => "Python".into(),
        "js" | "javascript" => "JavaScript".into(),
        "ts" | "typescript" => "TypeScript".into(),
        "c++" | "cpp" => "C++".into(),
        "csharp" | "c#" => "C#".into(),
        "sh" | "bash" | "shell" | "console" => "Bash".into(),
        "rust" => "Rust".into(),
        "go" | "golang" => "Go".into(),
        "c" => "C".into(),
        "java" => "Java".into(),
        "yaml" | "yml" => "YAML".into(),
        "json" => "JSON".into(),
        "toml" => "TOML".into(),
        "html" => "HTML".into(),
        "verilog" => "Verilog".into(),
        "vhdl" => "VHDL".into(),
        other => {
            let mut c = other.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

/// A sphinx-design card: optional header (before a `^^^` line), body,
/// optional footer (after a `+++` line), title, images and a link.
fn card(p: &mut Parser, parts: &Parts, at: &Line, span: Span) -> Block {
    let lines = &parts.content;
    let is_sep = |l: &Line, c: char| {
        let t = l.text.trim();
        t.len() >= 3 && t.chars().all(|x| x == c)
    };
    let head_end = lines.iter().position(|l| is_sep(l, '^'));
    let foot_start = lines.iter().position(|l| is_sep(l, '+'));
    let body_start = head_end.map_or(0, |h| h + 1);
    let body_end = foot_start.filter(|&f| f >= body_start).unwrap_or(lines.len());

    let mut classes = vec!["sd-card".to_string()];
    classes.extend(extra_classes(parts, "class-card"));
    if let Some(a) = parts.opt("text-align") {
        classes.push(format!("sd-text-{}", a.trim()));
    }
    let mut children = Vec::new();
    let image = |uri: &str, class: &str| {
        Block::Image(Image { uri: uri.trim().to_string(), alt: parts.opt("img-alt").map(str::to_string), classes: vec![class.to_string()], ..Default::default() })
    };
    if let Some(src) = parts.opt("img-top") {
        children.push(image(src, "sd-card-img-top"));
    }
    if let Some(h) = head_end {
        children.push(el("div", &["sd-card-header"], p.sub_body(&lines[..h]), span));
    }
    let mut body = Vec::new();
    if !parts.args.is_empty() {
        body.push(Block::Element {
            tag: "div",
            classes: vec!["sd-card-title".into()],
            attrs: Vec::new(),
            inline: p.inline(&parts.args, at),
            children: Vec::new(),
            span,
        });
    }
    body.extend(p.sub_body(trim_blank(&lines[body_start..body_end])));
    children.push(el("div", &["sd-card-body"], body, span));
    if let Some(f) = foot_start {
        children.push(el("div", &["sd-card-footer"], p.sub_body(&lines[f + 1..]), span));
    }
    if let Some(src) = parts.opt("img-bottom") {
        children.push(image(src, "sd-card-img-bottom"));
    }
    if let Some(link) = parts.opt("link") {
        let link = link.trim();
        let target = match parts.opt("link-type").map(str::trim) {
            Some("ref") | Some("any") => RefTarget::Name(normalize_name(link)),
            Some("doc") => RefTarget::Doc(link.to_string()),
            _ => RefTarget::Uri(link.to_string()),
        };
        classes.push("sd-card-hover".into());
        // An empty link stretched over the whole card (CSS).
        children.push(Block::Element {
            tag: "div",
            classes: vec!["sd-stretched-link".into()],
            attrs: Vec::new(),
            inline: vec![Inline::Reference { children: Vec::new(), target }],
            children: Vec::new(),
            span,
        });
    }
    Block::Element { tag: "div", classes, attrs: Vec::new(), inline: Vec::new(), children, span }
}

fn trim_blank(lines: &[Line]) -> &[Line] {
    let start = lines.iter().position(|l| !blank(l)).unwrap_or(lines.len());
    let end = lines.iter().rposition(|l| !blank(l)).map_or(start, |e| e + 1);
    &lines[start..end]
}

/// `:octicon:` spec `name;size;class` → an element the page fills with the SVG.
pub(crate) fn octicon(spec: &str, extra: Option<&str>) -> Inline {
    let mut it = spec.split(';').map(str::trim);
    let name = it.next().unwrap_or("").to_string();
    let size = it.next().filter(|s| !s.is_empty()).unwrap_or("16").to_string();
    let mut class = "vw-octicon".to_string();
    if let Some(c) = it.next().filter(|c| !c.is_empty()) {
        class.push(' ');
        class.push_str(c);
    }
    if let Some(e) = extra {
        class.push(' ');
        class.push_str(e);
    }
    Inline::Element {
        tag: "span",
        attrs: vec![("class".into(), class), ("data-name".into(), name), ("data-size".into(), size)],
        children: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Options, render};

    fn html(src: &str) -> String {
        let r = render(src, &Options { resolver: None, sanitize_html: None });
        r.html
    }

    #[test]
    fn code_line_options() {
        let h = html(".. code-block:: rust\n   :lineno-start: 7\n   :emphasize-lines: 1,3-\n\n   a\n   b\n   c\n   d\n");
        assert!(h.contains("data-linenos=\"7\" data-emphasize=\"1,3,4\""), "{h}");
        let h = html(".. code-block::\n   :emphasize-lines: 2\n\n   plain\n   text\n");
        assert!(h.contains("data-emphasize=\"2\"><code>plain"), "{h}");
    }

    #[test]
    fn numbered_objects_and_references() {
        let src = ".. _f:\n\n.. figure:: a.png\n\n   Cap.\n\n.. math::\n   :label: e1\n\n   x=1\n\n\
                   .. code-block:: c\n   :caption: Code\n   :name: c1\n\n   int x;\n\n\
                   :numref:`f` :eq:`e1` :numref:`Listing %s <c1>` :numref:`missing`\n";
        let h = html(src);
        assert!(h.contains("<span class=\"caption-number\">Fig. 1 </span>Cap."), "{h}");
        assert!(h.contains("id=\"equation-e1\"") && h.contains("<span class=\"eqno\">(1)</span>"), "{h}");
        assert!(h.contains("<span class=\"caption-number\">Listing 1 </span>Code"), "{h}");
        assert!(h.contains("href=\"#f\">Fig. 1</a>"), "{h}");
        assert!(h.contains("href=\"#equation-e1\">(1)</a>"), "{h}");
        assert!(h.contains("href=\"#c1\">Listing 1</a>"), "{h}");
        assert!(h.contains("class=\"problematic\""), "{h}");
    }

    #[test]
    fn design_elements() {
        let src = ".. grid:: 1 2 3\n\n   .. grid-item-card:: T\n      :link: https://x.org\n\n      Head\n      ^^^\n      Body\n      +++\n      Foot\n\n\
                   .. dropdown:: D\n   :open:\n   :color: info\n\n   In.\n\n\
                   .. tab-set::\n\n   .. tab-item:: One\n\n      1\n\n   .. tab-item:: Two\n\n      2\n\n\
                   :bdg-success-line:`ok` :bdg-ref-primary:`see <x>` :octicon:`rocket;24px` :fab:`github`\n";
        let h = html(src);
        assert!(h.contains("<div class=\"sd-grid\" style=\"--sd-cols: 3\""), "{h}");
        for part in ["sd-card-header", "sd-card-title", "sd-card-body", "sd-card-footer", "sd-stretched-link"] {
            assert!(h.contains(part), "{part}: {h}");
        }
        assert!(h.contains("<details class=\"sd-dropdown sd-color-info\" open=\"\""), "{h}");
        assert!(h.contains("<div class=\"vw-tab\" data-title=\"One\"") && h.contains("data-title=\"Two\""), "{h}");
        assert!(h.contains("<span class=\"sd-badge sd-bg-success sd-badge-line\">ok</span>"), "{h}");
        assert!(h.contains("data-name=\"rocket\" data-size=\"24px\""), "{h}");
        assert!(h.contains("<i class=\"fa-brands fa-github\"></i>"), "{h}");
    }

    #[test]
    fn sphinx_tabs_hlist_and_videos() {
        let h = html(".. tabs::\n\n   .. code-tab:: py\n\n      x = 1\n\n.. hlist::\n   :columns: 2\n\n   * a\n   * b\n   * c\n\n.. youtube:: ID1\n\n.. video:: m.mp4\n");
        assert!(h.contains("data-title=\"Python\"") && h.contains("language-py"), "{h}");
        assert_eq!(h.matches("<td").count(), 2, "{h}");
        assert!(h.contains("href=\"https://www.youtube.com/watch?v=ID1\""), "{h}");
        assert!(h.contains("<video class=\"video\" src=\"m.mp4\" controls=\"\""), "{h}");
    }

    #[test]
    fn citations() {
        let h = html("A :cite:p:`a, b` and :cite:t:`c` and :cite:`d`.\n\n.. bibliography::\n");
        assert!(h.contains("data-keys=\"a,b\" data-mode=\"p\""), "{h}");
        assert!(h.contains("data-keys=\"c\" data-mode=\"t\""), "{h}");
        assert!(h.contains("data-keys=\"d\" data-mode=\"p\""), "{h}");
        assert!(h.contains("<div class=\"vw-bibliography-src\""), "{h}");
    }
}
