//! Directives: splitting into arguments / options / content, and the
//! handlers. Unknown directives render verbatim with an "unsupported" badge.

use crate::ast::*;
use crate::inline::{CustomRole, normalize_name};
use crate::parser::{Item, Line, Parser, blank, dedent, join_text, lines_of, min_indent};
use crate::tables::parse_csv;

/// Diagram directives handed to the shared diagram pipeline.
const DIAGRAMS: &[&str] = &[
    "wavedrom", "mermaid", "graphviz", "bytefield", "vega", "vegalite", "vega-lite", "svgbob", "pikchr", "nomnoml", "ditaa", "drawio",
    "plantuml", "uml", "d2", "kroki", "structurizr", "tikz", "blockdiag", "seqdiag", "nwdiag", "actdiag", "packetdiag",
    "rackdiag", "erd", "gnuplot", "lilypond", "umlet", "bpmn", "excalidraw", "dbml", "symbolator", "smcat", "wireviz",
    "a2s", "meme", "msc", "syntrax",
];

pub(crate) struct Parts {
    pub args: String,
    pub options: Vec<(String, String)>,
    pub content: Vec<Line>,
}

impl Parts {
    pub(crate) fn opt(&self, name: &str) -> Option<&str> {
        self.options.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
    pub(crate) fn flag(&self, name: &str) -> bool {
        self.opt(name).is_some()
    }
}

/// Split a directive block. `first` is the text after `name::` on the first
/// line; `body` the dedented following lines.
pub(crate) fn split(first: &str, at: &Line, body: &[Line], takes_args: bool) -> Parts {
    let mut block: Vec<Line> = Vec::with_capacity(body.len() + 1);
    block.push(Line { text: first.to_string(), ..at.clone() });
    block.extend(body.iter().cloned());

    // The header (arguments, options) starts on the first line, or on the
    // next one when the first is empty (`.. image::` + path below), and
    // ends at the first blank line.
    let header_start = usize::from(first.trim().is_empty()).min(block.len());
    let header_end = (header_start..block.len()).find(|&k| blank(&block[k])).unwrap_or(block.len());
    let is_opt = |l: &Line| crate::parser::field_marker(&l.text).is_some();
    let (args, opt_start) = if takes_args {
        let os = (header_start..header_end).find(|&k| is_opt(&block[k])).unwrap_or(header_end);
        let args = block[header_start..os].iter().map(|l| l.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        (args, os)
    } else if header_start == 1 {
        let os = 1;
        let has_opts = block.get(1).is_some_and(is_opt) && header_end > 1;
        if !has_opts {
            return Parts { args: String::new(), options: Vec::new(), content: trim(block[1..].to_vec()) };
        }
        (String::new(), os)
    } else {
        return Parts { args: String::new(), options: Vec::new(), content: trim(block) };
    };

    let mut options: Vec<(String, String)> = Vec::new();
    for l in &block[opt_start.min(header_end)..header_end] {
        if let Some((name, col)) = crate::parser::field_marker(&l.text) {
            options.push((name.to_lowercase(), l.text.get(col..).unwrap_or("").trim().to_string()));
        } else if let Some(last) = options.last_mut() {
            if !last.1.is_empty() {
                last.1.push(' ');
            }
            last.1.push_str(l.text.trim());
        }
    }
    let content = if takes_args && opt_start == header_end && header_end == block.len() {
        Vec::new()
    } else {
        trim(block.get(header_end + 1..).map(<[Line]>::to_vec).unwrap_or_default())
    };
    Parts { args, options, content }
}

fn trim(mut v: Vec<Line>) -> Vec<Line> {
    while v.first().is_some_and(blank) {
        v.remove(0);
    }
    while v.last().is_some_and(blank) {
        v.pop();
    }
    v
}

fn classes(p: &Parts) -> Vec<String> {
    p.opt("class").map(|c| c.split_whitespace().map(str::to_string).collect()).unwrap_or_default()
}

fn block(b: Block) -> Vec<Item> {
    vec![Item::Block(b)]
}

/// Run directive `name`. `at` is the directive's first line.
pub(crate) fn run(p: &mut Parser, name: &str, first: &str, body: &[Line], at: &Line, span: Span, allow_sections: bool) -> Vec<Item> {
    let admonitions = ["attention", "caution", "danger", "error", "hint", "important", "note", "tip", "warning", "seealso", "todo"];
    if admonitions.contains(&name) {
        let parts = split(first, at, body, false);
        let children = p.sub_body(&parts.content);
        return block(Block::Admonition { kind: name.to_string(), title: None, children, span });
    }
    if DIAGRAMS.contains(&name) || name == "digraph" || name == "graph" {
        return diagram(p, name, first, body, at, span);
    }
    if crate::sphinx_ext::NAMES.contains(&name) {
        return crate::sphinx_ext::run(p, name, first, body, at, span);
    }
    match name {
        "admonition" => {
            let parts = split(first, at, body, true);
            let title = p.inline(&parts.args, at);
            let children = p.sub_body(&parts.content);
            let mut kind = format!("admonition-{}", crate::slug(&crate::inline::plain_text(&title)));
            if let Some(c) = parts.opt("class") {
                kind = format!("{kind} {c}");
            }
            block(Block::Admonition { kind, title: Some(title), children, span })
        }
        "image" => {
            let parts = split(first, at, body, true);
            block(Block::Image(image(&parts)))
        }
        "figure" => {
            let parts = split(first, at, body, true);
            let mut out = named(p, &parts, span);
            let img = image(&parts);
            let content = parts.content.clone();
            let cap_end = content.iter().position(blank).unwrap_or(content.len());
            let (caption, legend) = if content.is_empty() || content[0].text.trim() == ".." {
                (None, Vec::new())
            } else {
                let text = content[..cap_end].iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
                let cap = p.inline(&text, &content[0]);
                let legend = p.sub_body(content.get(cap_end..).unwrap_or(&[]));
                (Some(cap), legend)
            };
            out.push(Item::Block(Block::Figure { image: img, caption, legend, span }));
            out
        }
        "code" | "code-block" | "sourcecode" => {
            let parts = split(first, at, body, true);
            let lang = (!parts.args.is_empty()).then(|| parts.args.split_whitespace().next().unwrap().to_lowercase()).or_else(|| p.highlight.clone());
            let linenos = parts
                .opt("number-lines")
                .or(parts.opt("lineno-start"))
                .map(|v| v.trim().parse().unwrap_or(1))
                .or(parts.flag("linenos").then_some(1));
            let caption = parts.opt("caption").map(|c| p.inline(c, at));
            let text = dedent_code(&parts.content, parts.opt("dedent"));
            let emphasize = parts.opt("emphasize-lines").map(|e| line_numbers(e, text.lines().count())).unwrap_or_default();
            let mut out = named(p, &parts, span);
            out.push(Item::Block(Block::Literal(Literal { text, kind: LiteralKind::Code, lang, linenos, emphasize, caption, span })));
            out
        }
        // sphinx.ext.doctest: show the session/code as a literal block.
        "doctest" | "testcode" | "testoutput" | "testsetup" | "testcleanup" => {
            if matches!(name, "testsetup" | "testcleanup") {
                return Vec::new();
            }
            let parts = split(first, at, body, true);
            let (kind, lang) = match name {
                "doctest" => (LiteralKind::Doctest, Some("pycon".to_string())),
                "testcode" => (LiteralKind::Code, Some("python".to_string())),
                _ => (LiteralKind::Literal, None),
            };
            block(Block::Literal(Literal { text: join_text(&parts.content), kind, lang, linenos: None, emphasize: Vec::new(), caption: None, span }))
        }
        "parsed-literal" => {
            let parts = split(first, at, body, false);
            let text = join_text(&parts.content);
            let nodes = p.inline(&text, at);
            block(Block::Literal(Literal { text, kind: LiteralKind::Parsed(nodes), lang: None, linenos: None, emphasize: Vec::new(), caption: None, span }))
        }
        "math" => {
            let parts = split(first, at, body, true);
            // `:label:` numbers the equation (Sphinx); `:eq:` refers to it.
            let mut label = parts.opt("label").or(parts.opt("name")).map(str::trim).filter(|l| !l.is_empty()).map(|l| {
                let id = p.ids.make(&format!("equation-{l}"));
                p.defs.targets.push((format!("eq:{}", normalize_name(l)), TargetKind::Internal(id.clone())));
                p.defs.targets.push((normalize_name(l), TargetKind::Internal(id.clone())));
                id
            });
            let mut out = Vec::new();
            let mut chunks: Vec<String> = Vec::new();
            if !parts.args.is_empty() {
                chunks.push(parts.args.clone());
            }
            // Blank-line separated blocks are separate equations.
            chunks.extend(parts.content.split(blank).filter(|c| !c.is_empty()).map(join_text));
            for tex in chunks {
                out.push(Item::Block(Block::Math { tex, label: label.take(), span }));
            }
            out
        }
        "include" => include(p, first, body, at, span, allow_sections),
        "literalinclude" => literal_include(p, first, body, at, span),
        "csv-table" => csv_table(p, first, body, at, span),
        "list-table" => list_table(p, first, body, at, span),
        "table" => {
            let parts = split(first, at, body, true);
            let title = (!parts.args.is_empty()).then(|| p.inline(&parts.args, at));
            let mut out = named(p, &parts, span);
            let mut blocks = p.sub_body(&parts.content);
            for b in &mut blocks {
                if let Block::Table(t) = b {
                    t.title = title.clone();
                    break;
                }
            }
            out.extend(blocks.into_iter().map(Item::Block));
            out
        }
        "contents" => {
            let parts = split(first, at, body, true);
            let title = if parts.args.is_empty() { vec![Inline::Text("Contents".into())] } else { p.inline(&parts.args, at) };
            let depth = parts.opt("depth").and_then(|d| d.parse().ok());
            block(Block::Contents { title, depth, local: parts.flag("local"), span })
        }
        "sectnum" | "section-numbering" => {
            let parts = split(first, at, body, false);
            block(Block::SectNum {
                depth: parts.opt("depth").and_then(|d| d.parse().ok()),
                start: parts.opt("start").and_then(|d| d.parse().ok()).unwrap_or(1),
                prefix: parts.opt("prefix").unwrap_or("").to_string(),
                suffix: parts.opt("suffix").unwrap_or("").to_string(),
            })
        }
        "topic" | "sidebar" => {
            let parts = split(first, at, body, true);
            let title = (!parts.args.is_empty()).then(|| p.inline(&parts.args, at));
            let children = p.sub_body(&parts.content);
            let class = if name == "topic" { "topic" } else { "sidebar" };
            block(Block::Topic { class, title, children, span })
        }
        "rubric" => {
            let parts = split(first, at, body, true);
            let content = p.inline(&parts.args, at);
            block(Block::Rubric { content, span })
        }
        "epigraph" | "highlights" | "pull-quote" => {
            let parts = split(first, at, body, false);
            block(p.block_quote(&parts.content, Some(name.to_string())))
        }
        "compound" | "container" | "class" | "centered" => {
            let takes_args = matches!(name, "container" | "class" | "centered");
            let parts = split(first, at, body, takes_args);
            let mut cls: Vec<String> = match name {
                "container" | "class" => parts.args.split_whitespace().map(str::to_string).collect(),
                _ => vec![name.to_string()],
            };
            cls.extend(classes(&parts));
            let mut children = Vec::new();
            if name == "centered" && !parts.args.is_empty() {
                children.push(Block::Rubric { content: p.inline(&parts.args, at), span });
            }
            children.extend(p.sub_body(&parts.content));
            block(Block::Container { classes: cls, children, span })
        }
        "role" => {
            let parts = split(first, at, body, true);
            let (rname, base) = match parts.args.split_once('(') {
                Some((n, b)) => (n.trim().to_string(), Some(b.trim_end_matches(')').trim().to_string())),
                None => (parts.args.trim().to_string(), None),
            };
            if rname.is_empty() {
                p.diag(at, Severity::Error, "role directive needs a role name");
            } else {
                let class = parts.opt("class").map(str::to_string).unwrap_or_else(|| crate::slug(&rname));
                p.roles.insert(rname.to_lowercase(), CustomRole { base, class });
            }
            Vec::new()
        }
        "default-role" => {
            let parts = split(first, at, body, true);
            p.default_role = (!parts.args.is_empty()).then(|| parts.args.trim().to_string());
            Vec::new()
        }
        "highlight" => {
            let parts = split(first, at, body, true);
            p.highlight = (!parts.args.is_empty()).then(|| parts.args.trim().to_lowercase());
            Vec::new()
        }
        "raw" => {
            let parts = split(first, at, body, true);
            if !parts.args.split_whitespace().any(|f| f.eq_ignore_ascii_case("html")) {
                return Vec::new();
            }
            let html = match parts.opt("file") {
                Some(path) => match read(p, path, at) {
                    Some((_, text)) => text,
                    None => return Vec::new(),
                },
                None => join_text(&parts.content),
            };
            let html = match p.opts.sanitize_html {
                Some(f) => f(&html),
                None => {
                    p.diag(at, Severity::Info, "raw HTML dropped (no sanitizer configured)");
                    return Vec::new();
                }
            };
            block(Block::RawHtml { html, span })
        }
        "versionadded" | "versionchanged" | "deprecated" | "versionremoved" => {
            let parts = split(first, at, body, true);
            let mut words = parts.args.splitn(2, ' ');
            let version = words.next().unwrap_or("").to_string();
            let mut lines = Vec::new();
            if let Some(rest) = words.next() {
                lines.push(Line { text: rest.to_string(), ..at.clone() });
            }
            lines.extend(parts.content.iter().cloned());
            let children = p.sub_body(&lines);
            let kind = match name {
                "versionadded" => "added",
                "versionchanged" => "changed",
                "versionremoved" => "removed",
                _ => "deprecated",
            };
            block(Block::Version { kind, version, children, span })
        }
        "glossary" => {
            let parts = split(first, at, body, false);
            let mut blocks = p.sub_body(&parts.content);
            for b in &mut blocks {
                if let Block::DefinitionList { items, glossary, .. } = b {
                    *glossary = true;
                    for it in items {
                        let term = crate::inline::plain_text(&it.term);
                        let id = p.ids.make(&format!("term-{term}"));
                        p.defs.targets.push((format!("term:{}", normalize_name(&term)), TargetKind::Internal(id.clone())));
                        it.id = Some(id);
                    }
                }
            }
            blocks.into_iter().map(Item::Block).collect()
        }
        "toctree" => {
            let parts = split(first, at, body, false);
            let entries = parts
                .content
                .iter()
                .map(|l| l.text.trim())
                .filter(|t| !t.is_empty())
                .map(|t| match t.strip_suffix('>').and_then(|x| x.rsplit_once('<')) {
                    Some((title, target)) => (Some(title.trim().to_string()), target.trim().to_string()),
                    None => (None, t.to_string()),
                })
                .collect();
            block(Block::TocTree { caption: parts.opt("caption").map(str::to_string), entries, span })
        }
        "only" | "ifconfig" => {
            let parts = split(first, at, body, true);
            let children = p.sub_body(&parts.content);
            block(Block::Only { expr: parts.args, children, span })
        }
        "title" => Vec::new(),
        "meta" | "header" | "footer" | "index" | "tabularcolumns" | "currentmodule" | "module" | "sectionauthor" | "codeauthor"
        | "moduleauthor" | "target-notes" => Vec::new(),
        "line-block" => {
            let parts = split(first, at, body, false);
            let lines = parts.content.iter().map(|l| (crate::parser::indent(l), p.inline(l.text.trim(), l))).collect();
            block(Block::LineBlock { lines, span })
        }
        "productionlist" => {
            let parts = split(first, at, body, true);
            let text = join_text(&parts.content);
            block(Block::Literal(Literal { text, kind: LiteralKind::Literal, lang: None, linenos: None, emphasize: Vec::new(), caption: None, span }))
        }
        _ if name.starts_with("auto") => {
            p.diag(at, Severity::Info, format!("\"{name}\" needs Sphinx to run code; not rendered"));
            block(Block::Unsupported { kind: format!("{name} (needs Sphinx)"), text: raw_text(first, body, name), span })
        }
        _ if name.contains(':') || matches!(name, "function" | "class" | "method" | "classmethod" | "staticmethod" | "decorator" | "decoratormethod" | "property" | "type" | "attribute" | "data" | "exception" | "envvar" | "option" | "describe" | "object") => {
            let parts = split(first, at, body, true);
            let children = p.sub_body(&parts.content);
            block(Block::Domain { directive: name.to_string(), signature: parts.args, children, span })
        }
        _ => {
            p.diag(at, Severity::Error, format!("unknown directive type \"{name}\""));
            block(Block::Unsupported { kind: format!("directive {name}"), text: raw_text(first, body, name), span })
        }
    }
}

fn raw_text(first: &str, body: &[Line], name: &str) -> String {
    let mut s = format!(".. {name}:: {first}");
    for l in body {
        s.push_str("\n   ");
        s.push_str(&l.text);
    }
    s
}

/// `:name:` on a directive: a target, with its anchor placed before the block.
fn named(p: &mut Parser, parts: &Parts, span: Span) -> Vec<Item> {
    match parts.opt("name").map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => {
            let id = p.ids.make(name);
            p.defs.targets.push((normalize_name(name), TargetKind::Internal(id.clone())));
            vec![Item::Block(Block::Target { id, span })]
        }
        None => Vec::new(),
    }
}

/// Sphinx line specs: "1,3-5,8-" → [1, 3, 4, 5, 8, …, total].
pub(crate) fn line_numbers(spec: &str, total: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                let start = a.trim().parse().unwrap_or(1);
                let end = if b.trim().is_empty() { total } else { b.trim().parse().unwrap_or(start) };
                out.extend(start..=end.max(start));
            }
            None => out.extend(part.parse::<usize>().ok()),
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn image(parts: &Parts) -> Image {
    Image {
        uri: parts.args.split_whitespace().collect(),
        alt: parts.opt("alt").map(str::to_string),
        width: parts.opt("width").map(str::to_string),
        height: parts.opt("height").map(str::to_string),
        scale: parts.opt("scale").and_then(|s| s.trim_end_matches('%').trim().parse().ok()),
        align: parts.opt("align").or(parts.opt("figalign")).map(str::to_string),
        target: parts.opt("target").map(str::to_string),
        classes: classes(parts),
    }
}

/// Code block text: optional `:dedent:` (number, or empty = common indent).
fn dedent_code(content: &[Line], dedent_opt: Option<&str>) -> String {
    match dedent_opt {
        Some(v) => {
            let n = v.trim().parse().unwrap_or_else(|_| min_indent(content));
            join_text(&dedent(content, n))
        }
        None => join_text(content),
    }
}

fn diagram(p: &mut Parser, name: &str, first: &str, body: &[Line], at: &Line, span: Span) -> Vec<Item> {
    let parts = split(first, at, body, true);
    let kind = match name {
        "digraph" | "graph" | "graphviz" => "graphviz",
        "uml" => "plantuml",
        "vega-lite" => "vegalite",
        "kroki" => parts.args.split_whitespace().next().unwrap_or("kroki"),
        k => k,
    }
    .to_string();
    let mut source = join_text(&parts.content);
    if source.trim().is_empty() && !parts.args.is_empty() && !matches!(name, "digraph" | "graph" | "kroki") {
        // Diagram source in a file (`.. wavedrom:: timing.json`).
        match read(p, parts.args.trim(), at) {
            Some((_, text)) => source = text,
            None => return Vec::new(),
        }
    }
    if matches!(name, "digraph" | "graph") {
        let id = parts.args.trim();
        source = format!("{name} {id} {{\n{source}\n}}");
    }
    block(Block::Diagram { kind, source, span })
}

/// Read a file through the resolver, relative to the current file.
fn read(p: &mut Parser, path: &str, at: &Line) -> Option<(String, String)> {
    let Some(resolver) = p.opts.resolver else {
        p.diag(at, Severity::Warning, format!("cannot read \"{path}\": file access is not available"));
        return None;
    };
    let from = p.file_stack.last().map(String::as_str);
    match resolver.read(from, path) {
        Ok((id, text)) => {
            if !p.deps.contains(&id) {
                p.deps.push(id.clone());
            }
            Some((id, text))
        }
        Err(e) => {
            p.diag(at, Severity::Error, format!("cannot read \"{path}\": {e}"));
            None
        }
    }
}

/// Slice included text by line numbers and/or marker strings.
fn select(text: &str, parts: &Parts) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let n = lines.len() as i64;
    let norm = |v: i64| if v < 0 { (n + v).max(0) } else { v.min(n) } as usize;
    let start = parts.opt("start-line").and_then(|v| v.trim().parse::<i64>().ok()).map_or(0, norm);
    let end = parts.opt("end-line").and_then(|v| v.trim().parse::<i64>().ok()).map_or(lines.len(), norm);
    let mut sel = lines[start.min(end)..end].join("\n");
    if let Some(after) = parts.opt("start-after") {
        if let Some(k) = sel.find(after) {
            sel = sel[k + after.len()..].to_string();
            if let Some(nl) = sel.find('\n') {
                sel = sel[nl + 1..].to_string();
            }
        }
    }
    if let Some(before) = parts.opt("end-before") {
        if let Some(k) = sel.find(before) {
            sel = sel[..k].to_string();
            if let Some(nl) = sel.rfind('\n') {
                sel.truncate(nl);
            }
        }
    }
    sel
}

/// Sphinx `:lines: 1,3,5-10,20-`.
fn select_lines(text: &str, spec: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.trim().parse().unwrap_or(1), if b.trim().is_empty() { lines.len() } else { b.trim().parse().unwrap_or(0) }),
            None => {
                let v = part.parse().unwrap_or(0);
                (v, v)
            }
        };
        for k in a.max(1)..=b.min(lines.len()) {
            out.push(lines[k - 1]);
        }
    }
    out.join("\n")
}

const MAX_INCLUDE_DEPTH: usize = 16;

fn include(p: &mut Parser, first: &str, body: &[Line], at: &Line, span: Span, allow_sections: bool) -> Vec<Item> {
    let parts = split(first, at, body, true);
    let path = parts.args.trim();
    if path.starts_with('<') && path.ends_with('>') {
        p.diag(at, Severity::Warning, format!("standard include files ({path}) are not available"));
        return Vec::new();
    }
    let Some((id, text)) = read(p, path, at) else { return Vec::new() };
    if p.file_stack.contains(&id) || p.file_stack.len() >= MAX_INCLUDE_DEPTH {
        p.diag(at, Severity::Severe, format!("include cycle or too deep: \"{path}\""));
        return Vec::new();
    }
    let text = select(&text, &parts);
    if parts.flag("literal") || parts.opt("code").is_some() {
        let lang = parts.opt("code").filter(|l| !l.is_empty()).map(str::to_lowercase);
        let kind = if lang.is_some() { LiteralKind::Code } else { LiteralKind::Literal };
        let linenos = parts.opt("number-lines").map(|v| v.parse().unwrap_or(1));
        return block(Block::Literal(Literal { text, kind, lang, linenos, emphasize: Vec::new(), caption: None, span }));
    }
    let file_idx = u16::try_from(p.files.len()).unwrap_or(u16::MAX);
    p.files.push(id.clone());
    p.file_stack.push(id);
    let lines = lines_of(&text, file_idx);
    let items = p.body(&lines, allow_sections);
    p.file_stack.pop();
    items
}

fn literal_include(p: &mut Parser, first: &str, body: &[Line], at: &Line, span: Span) -> Vec<Item> {
    let parts = split(first, at, body, true);
    let Some((_, text)) = read(p, parts.args.trim(), at) else { return Vec::new() };
    let mut text = select(&text, &parts);
    if let Some(spec) = parts.opt("lines") {
        text = select_lines(&text, spec);
    }
    if parts.opt("pyobject").is_some() {
        p.diag(at, Severity::Info, "literalinclude :pyobject: is not supported; showing the whole file");
    }
    let lang = parts.opt("language").map(str::to_lowercase).or_else(|| {
        let ext = parts.args.rsplit('.').next().unwrap_or("");
        Some(ext.to_lowercase()).filter(|e| !e.is_empty() && e.len() < 8)
    });
    let linenos = parts.opt("lineno-start").and_then(|v| v.trim().parse().ok()).or(parts.flag("linenos").then_some(1));
    let caption = parts.opt("caption").map(|c| p.inline(c, at));
    let emphasize = parts.opt("emphasize-lines").map(|e| line_numbers(e, text.lines().count())).unwrap_or_default();
    let mut out = named(p, &parts, span);
    out.push(Item::Block(Block::Literal(Literal { text, kind: LiteralKind::Code, lang, linenos, emphasize, caption, span })));
    out
}

fn widths(parts: &Parts, cols: usize) -> Vec<usize> {
    parts
        .opt("widths")
        .map(|w| w.split([' ', ',']).filter_map(|x| x.trim().parse().ok()).collect::<Vec<usize>>())
        .filter(|w| w.len() == cols)
        .unwrap_or_else(|| vec![1; cols])
}

fn csv_table(p: &mut Parser, first: &str, body: &[Line], at: &Line, span: Span) -> Vec<Item> {
    let parts = split(first, at, body, true);
    let title = (!parts.args.is_empty()).then(|| p.inline(&parts.args, at));
    let delim = match parts.opt("delim") {
        Some("tab") => '\t',
        Some("space") => ' ',
        Some(d) => d.chars().next().unwrap_or(','),
        None => ',',
    };
    let quote = parts.opt("quote").and_then(|q| q.chars().next()).unwrap_or('"');
    let escape = parts.opt("escape").and_then(|q| q.chars().next());
    let data = match parts.opt("file") {
        Some(path) => match read(p, path, at) {
            Some((_, t)) => t,
            None => return Vec::new(),
        },
        None => join_text(&parts.content),
    };
    let mut records = Vec::new();
    if let Some(h) = parts.opt("header") {
        records.extend(parse_csv(h, delim, quote, escape));
    }
    let explicit_header = records.len();
    records.extend(parse_csv(&data, delim, quote, escape));
    let header_rows = parts.opt("header-rows").and_then(|v| v.parse().ok()).unwrap_or(0) + explicit_header;
    let cols = records.iter().map(Vec::len).max().unwrap_or(0);
    let rows = records
        .into_iter()
        .map(|rec| Row {
            cells: rec
                .into_iter()
                .enumerate()
                .map(|(c, text)| {
                    let lines: Vec<Line> = text.lines().map(|t| Line { text: t.to_string(), ..at.clone() }).collect();
                    Cell { col: c, row_span: 1, col_span: 1, children: p.sub_body(&lines) }
                })
                .collect(),
        })
        .collect();
    block(Block::Table(Table {
        title,
        col_widths: widths(&parts, cols),
        header_rows,
        stub_columns: parts.opt("stub-columns").and_then(|v| v.parse().ok()).unwrap_or(0),
        rows,
        span,
    }))
}

fn list_table(p: &mut Parser, first: &str, body: &[Line], at: &Line, span: Span) -> Vec<Item> {
    let parts = split(first, at, body, true);
    let title = (!parts.args.is_empty()).then(|| p.inline(&parts.args, at));
    let blocks = p.sub_body(&parts.content);
    let Some(Block::BulletList { items, .. }) = blocks.into_iter().next() else {
        p.diag(at, Severity::Error, "list-table content must be a two-level bullet list");
        return block(Block::Unsupported { kind: "malformed list-table".into(), text: join_text(&parts.content), span });
    };
    let mut rows = Vec::new();
    for item in items {
        let Some(Block::BulletList { items: cells, .. }) = item.into_iter().next() else {
            p.diag(at, Severity::Error, "list-table rows must be bullet lists");
            continue;
        };
        rows.push(Row {
            cells: cells.into_iter().enumerate().map(|(c, children)| Cell { col: c, row_span: 1, col_span: 1, children }).collect(),
        });
    }
    let cols = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    block(Block::Table(Table {
        title,
        col_widths: widths(&parts, cols),
        header_rows: parts.opt("header-rows").and_then(|v| v.parse().ok()).unwrap_or(0),
        stub_columns: parts.opt("stub-columns").and_then(|v| v.parse().ok()).unwrap_or(0),
        rows,
        span,
    }))
}

/// `.. |name| directive:: ...`
pub(crate) fn substitution(p: &mut Parser, name: &str, directive: &str, first: &str, body: &[Line], at: &Line) {
    let def = match directive {
        "replace" => {
            let parts = split(first, at, body, false);
            let text = parts.content.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" ");
            Some(Substitution::Inline(p.inline(&text, at)))
        }
        "image" => {
            let parts = split(first, at, body, true);
            Some(Substitution::Image(image(&parts)))
        }
        "unicode" => {
            let parts = split(first, at, body, true);
            let mut s = String::new();
            for tok in parts.args.split_whitespace() {
                if tok == ".." {
                    break;
                }
                let hex = tok
                    .strip_prefix("U+")
                    .or_else(|| tok.strip_prefix("u+"))
                    .or_else(|| tok.strip_prefix("0x"))
                    .or_else(|| tok.strip_prefix('x'))
                    .or_else(|| tok.strip_prefix("\\x"))
                    .or_else(|| tok.strip_prefix("&#x").and_then(|t| t.strip_suffix(';')));
                match hex.and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
                    Some(c) => s.push(c),
                    None => s.push_str(tok),
                }
            }
            Some(Substitution::Inline(vec![Inline::Text(s)]))
        }
        "date" => {
            let parts = split(first, at, body, true);
            let fmt = if parts.args.is_empty() { "%Y-%m-%d" } else { parts.args.as_str() };
            Some(Substitution::Inline(vec![Inline::Text(crate::date::format(fmt))]))
        }
        _ => {
            p.diag(at, Severity::Error, format!("substitution directive \"{directive}\" is not supported"));
            None
        }
    };
    if let Some(d) = def {
        p.defs.substitutions.push((name.to_string(), d));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(t: &str, no: usize) -> Line {
        Line { text: t.into(), no, file: 0 }
    }

    #[test]
    fn split_args_options_content() {
        let at = l(".. image:: a.png", 1);
        let body = vec![l(":alt: An image", 2), l(":width: 200px", 3)];
        let p = split("a.png", &at, &body, true);
        assert_eq!(p.args, "a.png");
        assert_eq!(p.opt("alt"), Some("An image"));
        assert_eq!(p.opt("width"), Some("200px"));
        assert!(p.content.is_empty());

        let body = vec![l(":linenos:", 2), l("", 3), l("fn main() {}", 4)];
        let p = split("rust", &at, &body, true);
        assert_eq!(p.args, "rust");
        assert!(p.flag("linenos"));
        assert_eq!(p.content.len(), 1);

        let body = vec![l("More text.", 2)];
        let p = split("A note.", &at, &body, false);
        assert_eq!(p.content.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["A note.", "More text."]);
    }

    #[test]
    fn line_selection() {
        assert_eq!(select_lines("a\nb\nc\nd", "1,3-"), "a\nc\nd");
    }
}
