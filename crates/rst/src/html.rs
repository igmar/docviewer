//! HTML fragment writer with reference resolution. Produces body content
//! only; the viewer supplies the page and stylesheet.

use crate::ast::*;
use crate::inline::normalize_name;
use std::collections::HashMap;
use std::fmt::Write;

const SYMBOLS: &[&str] = &["*", "†", "‡", "§", "¶", "#", "♠", "♥", "♦", "♣"];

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

struct Footnotes {
    /// (display label, id) in document order.
    list: Vec<(String, String)>,
    manual: HashMap<u32, usize>,
    named: HashMap<String, usize>,
    auto: Vec<usize>,
    symbols: Vec<usize>,
}

fn collect_footnotes(blocks: &[Block], out: &mut Vec<FootnoteLabel>) {
    for b in blocks {
        if let Block::Footnote { label, .. } = b {
            out.push(label.clone());
        }
        for_children(b, |c| collect_footnotes(c, out));
    }
}

/// Call `f` with each nested block list of `b`.
fn for_children(b: &Block, mut f: impl FnMut(&[Block])) {
    match b {
        Block::Section(s) => f(&s.children),
        Block::BulletList { items, .. } | Block::EnumList { items, .. } => items.iter().for_each(|i| f(i)),
        Block::DefinitionList { items, .. } => items.iter().for_each(|i| f(&i.body)),
        Block::FieldList { fields, .. } => fields.iter().for_each(|x| f(&x.body)),
        Block::OptionList { items, .. } => items.iter().for_each(|(_, b)| f(b)),
        Block::BlockQuote { children, .. }
        | Block::Admonition { children, .. }
        | Block::Topic { children, .. }
        | Block::Container { children, .. }
        | Block::Footnote { children, .. }
        | Block::Citation { children, .. }
        | Block::Version { children, .. }
        | Block::Domain { children, .. }
        | Block::Only { children, .. }
        | Block::Element { children, .. } => f(children),
        Block::Figure { legend, .. } => f(legend),
        Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| f(&c.children)),
        _ => {}
    }
}

fn number_footnotes(labels: &[FootnoteLabel]) -> Footnotes {
    let used: std::collections::HashSet<u32> =
        labels.iter().filter_map(|l| if let FootnoteLabel::Number(n) = l { Some(*n) } else { None }).collect();
    let mut next = 1;
    let mut fn_ = Footnotes { list: Vec::new(), manual: HashMap::new(), named: HashMap::new(), auto: Vec::new(), symbols: Vec::new() };
    let mut sym = 0;
    for (k, l) in labels.iter().enumerate() {
        let display = match l {
            FootnoteLabel::Number(n) => {
                fn_.manual.insert(*n, k);
                n.to_string()
            }
            FootnoteLabel::Auto | FootnoteLabel::AutoNamed(_) => {
                while used.contains(&next) {
                    next += 1;
                }
                let n = next;
                next += 1;
                match l {
                    FootnoteLabel::AutoNamed(name) => {
                        fn_.named.insert(name.clone(), k);
                    }
                    _ => fn_.auto.push(k),
                }
                n.to_string()
            }
            FootnoteLabel::Symbol => {
                fn_.symbols.push(k);
                let s = SYMBOLS[sym % SYMBOLS.len()].repeat(sym / SYMBOLS.len() + 1);
                sym += 1;
                s
            }
        };
        fn_.list.push((display, format!("footnote-{}", k + 1)));
    }
    fn_
}

struct Section<'d> {
    s: &'d crate::ast::Section,
}

/// Sphinx-style numbers (numfig): captioned figures, tables and code blocks,
/// and labelled equations, in document order.
#[derive(Default)]
struct Numbers {
    /// Element or target id → (prefix such as "Fig.", number, caption text).
    by_id: HashMap<String, (&'static str, u32, String)>,
    /// Block address → (prefix, number), for the caption.
    by_block: HashMap<usize, (&'static str, u32)>,
    fig: u32,
    table: u32,
    code: u32,
    eq: u32,
}

impl Numbers {
    fn collect(&mut self, blocks: &[Block], pending: &mut Vec<String>) {
        for b in blocks {
            if let Block::Target { id, .. } = b {
                pending.push(id.clone());
                continue;
            }
            let numbered = match b {
                Block::Figure { caption: Some(c), .. } => {
                    self.fig += 1;
                    Some(("Fig.", self.fig, crate::inline::plain_text(c)))
                }
                Block::Table(t) if t.title.is_some() => {
                    self.table += 1;
                    Some(("Table", self.table, crate::inline::plain_text(t.title.as_deref().unwrap_or_default())))
                }
                Block::Literal(l) if l.caption.is_some() => {
                    self.code += 1;
                    Some(("Listing", self.code, crate::inline::plain_text(l.caption.as_deref().unwrap_or_default())))
                }
                Block::Math { label: Some(id), .. } => {
                    self.eq += 1;
                    self.by_id.insert(id.clone(), ("", self.eq, String::new()));
                    None
                }
                _ => None,
            };
            if let Some((prefix, n, caption)) = numbered {
                self.by_block.insert(b as *const Block as usize, (prefix, n));
                for id in pending.iter() {
                    self.by_id.insert(id.clone(), (prefix, n, caption.clone()));
                }
            }
            pending.clear();
            for_children(b, |c| self.collect(c, &mut Vec::new()));
        }
    }
}

pub struct Writer<'d> {
    out: String,
    doc: &'d Document,
    named: HashMap<String, &'d TargetKind>,
    subs: HashMap<String, &'d Substitution>,
    footnotes: Footnotes,
    citations: HashMap<String, String>,
    anon_next: usize,
    auto_ref_next: usize,
    sym_ref_next: usize,
    footnote_next: usize,
    ref_ids: usize,
    sectnum: Option<(Option<usize>, u32, String, String)>,
    counters: Vec<u32>,
    section_stack: Vec<Section<'d>>,
    line: usize,
    pub diags: Vec<Diagnostic>,
    subst_depth: usize,
    numbers: Numbers,
}

pub fn write(doc: &Document) -> (String, Vec<Diagnostic>) {
    let mut w = Writer::new(doc);
    if let Some((title, id)) = &doc.title {
        let _ = write!(w.out, "<h1 class=\"title\" id=\"{}\">", esc(id));
        w.inlines(title);
        w.out.push_str("</h1>\n");
    }
    w.blocks(&doc.children);
    let anon_defined = doc.defs.anonymous.len();
    if w.anon_next != anon_defined {
        w.diag(Severity::Error, format!("{} anonymous references but {} anonymous targets", w.anon_next, anon_defined));
    }
    (w.out, w.diags)
}

impl<'d> Writer<'d> {
    fn new(doc: &'d Document) -> Self {
        let mut named: HashMap<String, &'d TargetKind> = HashMap::new();
        let mut diags = Vec::new();
        for (name, kind) in &doc.defs.targets {
            if let Some(prev) = named.get(name) {
                // Section titles are implicit targets; explicit ones win silently.
                if *prev != kind && !matches!((prev, kind), (TargetKind::Internal(_), TargetKind::Internal(_))) {
                    diags.push(Diagnostic { line: 0, file: None, severity: Severity::Info, message: format!("duplicate target name \"{name}\"") });
                }
                if matches!(kind, TargetKind::Internal(_)) {
                    continue;
                }
            }
            named.insert(name.clone(), kind);
        }
        let mut subs = HashMap::new();
        for (name, s) in &doc.defs.substitutions {
            subs.insert(name.clone(), s);
            subs.entry(normalize_name(name)).or_insert(s);
        }
        let mut labels = Vec::new();
        collect_footnotes(&doc.children, &mut labels);
        let mut citations = HashMap::new();
        collect_citations(&doc.children, &mut citations);
        let sectnum = find_sectnum(&doc.children);
        let mut numbers = Numbers::default();
        numbers.collect(&doc.children, &mut Vec::new());
        Writer {
            out: String::new(),
            doc,
            named,
            subs,
            footnotes: number_footnotes(&labels),
            citations,
            anon_next: 0,
            auto_ref_next: 0,
            sym_ref_next: 0,
            footnote_next: 0,
            ref_ids: 0,
            sectnum,
            counters: Vec::new(),
            section_stack: Vec::new(),
            line: 0,
            diags,
            subst_depth: 0,
            numbers,
        }
    }

    fn diag(&mut self, severity: Severity, message: String) {
        self.diags.push(Diagnostic { line: self.line, file: None, severity, message });
    }

    /// Follow a name to an href (through indirect targets).
    fn resolve_name(&self, name: &str) -> Option<String> {
        let mut key = name.to_string();
        for _ in 0..16 {
            match self.named.get(&key)? {
                TargetKind::Uri(u) => return Some(u.clone()),
                TargetKind::Internal(id) => return Some(format!("#{id}")),
                TargetKind::Indirect(n) => key = n.clone(),
            }
        }
        None
    }

    fn resolve_kind(&self, k: &TargetKind) -> Option<String> {
        match k {
            TargetKind::Uri(u) => Some(u.clone()),
            TargetKind::Internal(id) if !id.is_empty() => Some(format!("#{id}")),
            TargetKind::Internal(_) => None,
            TargetKind::Indirect(n) => self.resolve_name(n),
        }
    }

    fn blocks(&mut self, bs: &'d [Block]) {
        for b in bs {
            self.block(b);
        }
    }

    fn data_line(span: &Span) -> String {
        if span.start > 0 { format!(" data-line=\"{}\"", span.start) } else { String::new() }
    }

    fn block(&mut self, b: &'d Block) {
        match b {
            Block::Section(s) => self.section(s),
            Block::Paragraph { content, span } => {
                self.line = span.start;
                let _ = write!(self.out, "<p{}>", Self::data_line(span));
                self.inlines(content);
                self.out.push_str("</p>\n");
            }
            Block::Transition { .. } => self.out.push_str("<hr class=\"docutils\">\n"),
            Block::Table(t) => {
                let number = self.numbers.by_block.get(&(b as *const Block as usize)).copied();
                self.table(t, number)
            }
            Block::BulletList { items, span } => {
                self.line = span.start;
                let compact = is_compact(items);
                self.out.push_str(if compact { "<ul class=\"simple\">\n" } else { "<ul>\n" });
                self.items(items, compact);
                self.out.push_str("</ul>\n");
            }
            Block::EnumList { style, start, items, span } => {
                self.line = span.start;
                let (class, ty) = match style {
                    EnumStyle::Arabic => ("arabic", ""),
                    EnumStyle::LowerAlpha => ("loweralpha", " type=\"a\""),
                    EnumStyle::UpperAlpha => ("upperalpha", " type=\"A\""),
                    EnumStyle::LowerRoman => ("lowerroman", " type=\"i\""),
                    EnumStyle::UpperRoman => ("upperroman", " type=\"I\""),
                };
                let compact = is_compact(items);
                let start_attr = if *start != 1 { format!(" start=\"{start}\"") } else { String::new() };
                let _ = writeln!(self.out, "<ol class=\"{class}{}\"{ty}{start_attr}>", if compact { " simple" } else { "" });
                self.items(items, compact);
                self.out.push_str("</ol>\n");
            }
            Block::DefinitionList { items, span, glossary } => {
                self.line = span.start;
                self.out.push_str(if *glossary { "<dl class=\"glossary\">\n" } else { "<dl>\n" });
                for it in items {
                    match &it.id {
                        Some(id) => {
                            let _ = write!(self.out, "<dt id=\"{}\">", esc(id));
                        }
                        None => self.out.push_str("<dt>"),
                    }
                    self.inlines(&it.term);
                    for c in &it.classifiers {
                        self.out.push_str(" <span class=\"classifier\">");
                        self.inlines(c);
                        self.out.push_str("</span>");
                    }
                    self.out.push_str("</dt>\n<dd>");
                    self.blocks(&it.body);
                    self.out.push_str("</dd>\n");
                }
                self.out.push_str("</dl>\n");
            }
            Block::FieldList { fields, docinfo, span } => {
                self.line = span.start;
                self.out.push_str(if *docinfo { "<dl class=\"field-list docinfo\">\n" } else { "<dl class=\"field-list\">\n" });
                for f in fields {
                    self.out.push_str("<dt>");
                    self.inlines(&f.name);
                    self.out.push_str("</dt>\n<dd>");
                    self.compact_body(&f.body);
                    self.out.push_str("</dd>\n");
                }
                self.out.push_str("</dl>\n");
            }
            Block::OptionList { items, span } => {
                self.line = span.start;
                self.out.push_str("<dl class=\"option-list\">\n");
                for (opts, body) in items {
                    let _ = write!(self.out, "<dt><kbd>{}</kbd></dt>\n<dd>", esc(opts));
                    self.compact_body(body);
                    self.out.push_str("</dd>\n");
                }
                self.out.push_str("</dl>\n");
            }
            Block::Literal(l) => {
                let number = self.numbers.by_block.get(&(b as *const Block as usize)).copied();
                self.literal(l, number)
            }
            Block::LineBlock { lines, .. } => {
                self.out.push_str("<div class=\"line-block\">\n");
                for (ind, content) in lines {
                    if content.is_empty() {
                        self.out.push_str("<div class=\"line\"><br></div>\n");
                        continue;
                    }
                    if *ind > 0 {
                        let _ = write!(self.out, "<div class=\"line\" style=\"padding-left: {}em\">", ind);
                    } else {
                        self.out.push_str("<div class=\"line\">");
                    }
                    self.inlines(content);
                    self.out.push_str("</div>\n");
                }
                self.out.push_str("</div>\n");
            }
            Block::BlockQuote { children, attribution, class, span } => {
                self.line = span.start;
                match class {
                    Some(c) => {
                        let _ = writeln!(self.out, "<blockquote class=\"{}\">", esc(c));
                    }
                    None => self.out.push_str("<blockquote>\n"),
                }
                self.blocks(children);
                if let Some(a) = attribution {
                    self.out.push_str("<p class=\"attribution\">—");
                    self.inlines(a);
                    self.out.push_str("</p>\n");
                }
                self.out.push_str("</blockquote>\n");
            }
            Block::Admonition { kind, title, children, span } => {
                self.line = span.start;
                let _ = write!(self.out, "<div class=\"admonition {}\">\n<p class=\"admonition-title\">", esc(kind));
                match title {
                    Some(t) => self.inlines(t),
                    None => self.out.push_str(&esc(&admonition_title(kind))),
                }
                self.out.push_str("</p>\n");
                self.blocks(children);
                self.out.push_str("</div>\n");
            }
            Block::Image(img) => {
                self.image(img, true);
                self.out.push('\n');
            }
            Block::Figure { image, caption, legend, .. } => {
                let number = self.numbers.by_block.get(&(b as *const Block as usize)).copied();
                let align = image.align.as_deref().map(|a| format!(" class=\"align-{}\"", esc(a))).unwrap_or_default();
                let _ = writeln!(self.out, "<figure{align}>");
                let mut img = image.clone();
                img.align = None;
                self.image(&img, false);
                if caption.is_some() || !legend.is_empty() {
                    self.out.push_str("\n<figcaption>\n");
                    if let Some(c) = caption {
                        self.out.push_str("<p>");
                        self.caption_number(number);
                        self.inlines(c);
                        self.out.push_str("</p>\n");
                    }
                    if !legend.is_empty() {
                        self.out.push_str("<div class=\"legend\">\n");
                        self.blocks(legend);
                        self.out.push_str("</div>\n");
                    }
                    self.out.push_str("</figcaption>\n");
                }
                self.out.push_str("</figure>\n");
            }
            Block::Topic { class, title, children, .. } => {
                let _ = writeln!(self.out, "<aside class=\"{class}\">");
                if let Some(t) = title {
                    let _ = write!(self.out, "<p class=\"{class}-title\">");
                    self.inlines(t);
                    self.out.push_str("</p>\n");
                }
                self.blocks(children);
                self.out.push_str("</aside>\n");
            }
            Block::Rubric { content, .. } => {
                self.out.push_str("<p class=\"rubric\">");
                self.inlines(content);
                self.out.push_str("</p>\n");
            }
            Block::Container { classes, children, .. } => {
                let _ = writeln!(self.out, "<div class=\"docutils container {}\">", esc(&classes.join(" ")));
                self.blocks(children);
                self.out.push_str("</div>\n");
            }
            Block::Math { tex, label, span } => match label.as_ref().and_then(|id| Some((id, self.numbers.by_id.get(id)?.1))) {
                Some((id, n)) => {
                    let _ = writeln!(
                        self.out,
                        "<div class=\"math\" id=\"{}\"{}><span class=\"eqno\">({n})</span>\\[{}\\]</div>",
                        esc(id),
                        Self::data_line(span),
                        esc(tex)
                    );
                }
                None => {
                    let _ = writeln!(self.out, "<div class=\"math\"{}>\\[{}\\]</div>", Self::data_line(span), esc(tex));
                }
            },
            Block::Element { tag, classes, attrs, inline, children, span } => {
                let _ = write!(self.out, "<{tag}");
                if !classes.is_empty() {
                    let _ = write!(self.out, " class=\"{}\"", esc(&classes.join(" ")));
                }
                for (k, v) in attrs {
                    let _ = write!(self.out, " {}=\"{}\"", esc(k), esc(v));
                }
                let _ = write!(self.out, "{}>", Self::data_line(span));
                self.inlines(inline);
                if !children.is_empty() {
                    self.out.push('\n');
                    self.blocks(children);
                }
                let _ = writeln!(self.out, "</{tag}>");
            }
            Block::Diagram { kind, source, span } => {
                let _ = writeln!(
                    self.out,
                    "<div class=\"vw-diagram\" data-kind=\"{}\"{}>{}</div>",
                    esc(kind),
                    Self::data_line(span),
                    esc(source)
                );
            }
            Block::RawHtml { html, .. } => {
                self.out.push_str(html);
                self.out.push('\n');
            }
            Block::Footnote { children, span, .. } => {
                self.line = span.start;
                let (label, id) = self.footnotes.list.get(self.footnote_next).cloned().unwrap_or_default();
                self.footnote_next += 1;
                let _ = write!(
                    self.out,
                    "<aside class=\"footnote\" id=\"{}\"><span class=\"label\">[{}]</span><div class=\"footnote-body\">",
                    esc(&id),
                    esc(&label)
                );
                self.blocks(children);
                self.out.push_str("</div></aside>\n");
            }
            Block::Citation { label, children, .. } => {
                let id = self.citations.get(&normalize_name(label)).cloned().unwrap_or_default();
                let _ = write!(
                    self.out,
                    "<aside class=\"citation\" id=\"{}\"><span class=\"label\">[{}]</span><div class=\"citation-body\">",
                    esc(&id),
                    esc(label)
                );
                self.blocks(children);
                self.out.push_str("</div></aside>\n");
            }
            Block::Target { id, .. } => {
                let _ = writeln!(self.out, "<span id=\"{}\"></span>", esc(id));
            }
            Block::Contents { title, depth, local, .. } => self.contents(title, *depth, *local),
            Block::SectNum { .. } => {}
            Block::TocTree { caption, entries, .. } => {
                self.out.push_str("<div class=\"toctree-wrapper\">\n");
                if let Some(c) = caption {
                    let _ = writeln!(self.out, "<p class=\"caption\">{}</p>", esc(c));
                }
                self.out.push_str("<ul>\n");
                for (title, target) in entries {
                    if target.contains('*') || target == "self" {
                        continue;
                    }
                    let href = doc_href(target);
                    let _ = writeln!(
                        self.out,
                        "<li><a class=\"reference internal\" href=\"{}\">{}</a></li>",
                        esc(&href),
                        esc(title.as_deref().unwrap_or(target))
                    );
                }
                self.out.push_str("</ul>\n</div>\n");
            }
            Block::Version { kind, version, children, .. } => {
                let label = match *kind {
                    "added" => "Added in version",
                    "changed" => "Changed in version",
                    "removed" => "Removed in version",
                    _ => "Deprecated since version",
                };
                let _ = write!(
                    self.out,
                    "<div class=\"version-{kind}\">\n<p class=\"versionmodified\">{label} {}</p>\n",
                    esc(version)
                );
                self.blocks(children);
                self.out.push_str("</div>\n");
            }
            Block::Domain { directive, signature, children, .. } => {
                let _ = write!(
                    self.out,
                    "<dl class=\"domain {}\">\n<dt class=\"sig\"><code>{}</code></dt>\n<dd>",
                    esc(&directive.replace(':', "-")),
                    esc(signature)
                );
                self.blocks(children);
                self.out.push_str("</dd>\n</dl>\n");
            }
            Block::Only { expr, children, .. } => {
                let _ = writeln!(self.out, "<div class=\"only\"><span class=\"vw-badge\">only: {}</span>", esc(expr));
                self.blocks(children);
                self.out.push_str("</div>\n");
            }
            Block::Unsupported { kind, text, span } => {
                let _ = writeln!(
                    self.out,
                    "<div class=\"vw-unsupported\" data-kind=\"{}\"{}><span class=\"vw-badge\">unsupported: {}</span><pre>{}</pre></div>",
                    esc(kind),
                    Self::data_line(span),
                    esc(kind),
                    esc(text)
                );
            }
        }
    }

    fn items(&mut self, items: &'d [Vec<Block>], compact: bool) {
        for item in items {
            self.out.push_str("<li>");
            if compact {
                if let Some(Block::Paragraph { content, .. }) = item.first() {
                    self.inlines(content);
                }
            } else {
                self.blocks(item);
            }
            self.out.push_str("</li>\n");
        }
    }

    /// A single paragraph renders without <p> (field bodies, options).
    fn compact_body(&mut self, body: &'d [Block]) {
        match body {
            [Block::Paragraph { content, .. }] => self.inlines(content),
            _ => self.blocks(body),
        }
    }

    fn section(&mut self, s: &'d crate::ast::Section) {
        self.line = s.span.start;
        // h1 is reserved for the document title, as in docutils' html5 writer.
        let h = (s.level + 1).min(6);
        let _ = write!(self.out, "<section id=\"{}\"{}>\n<h{h}>", esc(&s.id), Self::data_line(&s.span));
        if let Some((depth, start, prefix, suffix)) = &self.sectnum {
            if depth.is_none_or(|d| s.level <= d) {
                self.counters.truncate(s.level);
                while self.counters.len() < s.level {
                    self.counters.push(0);
                }
                let last = self.counters.last_mut().unwrap();
                *last = if *last == 0 && s.level == 1 { *start } else { *last + 1 };
                let num = self.counters.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
                let _ = write!(self.out, "<span class=\"sectnum\">{}{num}{} </span>", esc(prefix), esc(suffix));
            }
        }
        self.inlines(&s.title);
        let _ = writeln!(self.out, "</h{h}>");
        self.section_stack.push(Section { s });
        self.blocks(&s.children);
        self.section_stack.pop();
        self.out.push_str("</section>\n");
    }

    fn contents(&mut self, title: &'d [Inline], depth: Option<usize>, local: bool) {
        let sections: Vec<&'d crate::ast::Section> = if local {
            match self.section_stack.last() {
                Some(cur) => cur.s.children.iter().filter_map(as_section).collect(),
                None => self.doc.children.iter().filter_map(as_section).collect(),
            }
        } else {
            self.doc.children.iter().filter_map(as_section).collect()
        };
        self.out.push_str("<nav class=\"contents\">\n<p class=\"topic-title\">");
        self.inlines(title);
        self.out.push_str("</p>\n");
        self.toc_list(&sections, depth.unwrap_or(usize::MAX));
        self.out.push_str("</nav>\n");
    }

    fn toc_list(&mut self, sections: &[&'d crate::ast::Section], depth: usize) {
        if sections.is_empty() || depth == 0 {
            return;
        }
        self.out.push_str("<ul>\n");
        for s in sections {
            let _ = write!(self.out, "<li><a class=\"reference internal\" href=\"#{}\">", esc(&s.id));
            self.inlines_plain_links(&s.title);
            self.out.push_str("</a>");
            let subs: Vec<&'d crate::ast::Section> = s.children.iter().filter_map(as_section).collect();
            self.toc_list(&subs, depth - 1);
            self.out.push_str("</li>\n");
        }
        self.out.push_str("</ul>\n");
    }

    /// Titles inside TOC links: no nested links.
    fn inlines_plain_links(&mut self, nodes: &'d [Inline]) {
        let text = crate::inline::plain_text(nodes);
        self.out.push_str(&esc(&text));
    }

    /// "Fig. 1 " before a numbered caption.
    fn caption_number(&mut self, number: Option<(&str, u32)>) {
        if let Some((prefix, n)) = number {
            let _ = write!(self.out, "<span class=\"caption-number\">{prefix} {n} </span>");
        }
    }

    fn table(&mut self, t: &'d Table, number: Option<(&str, u32)>) {
        self.line = t.span.start;
        let _ = writeln!(self.out, "<table class=\"docutils\"{}>", Self::data_line(&t.span));
        if let Some(title) = &t.title {
            self.out.push_str("<caption>");
            self.caption_number(number);
            self.inlines(title);
            self.out.push_str("</caption>\n");
        }
        let total: usize = t.col_widths.iter().sum::<usize>().max(1);
        self.out.push_str("<colgroup>");
        for w in &t.col_widths {
            let _ = write!(self.out, "<col style=\"width: {}%\">", w * 100 / total);
        }
        self.out.push_str("</colgroup>\n");
        let (head, body) = t.rows.split_at(t.header_rows.min(t.rows.len()));
        for (tag, rows, is_head) in [("thead", head, true), ("tbody", body, false)] {
            if rows.is_empty() {
                continue;
            }
            let _ = writeln!(self.out, "<{tag}>");
            for row in rows {
                self.out.push_str("<tr>");
                for c in &row.cells {
                    let cell_tag = if is_head || c.col < t.stub_columns { "th" } else { "td" };
                    let _ = write!(self.out, "<{cell_tag}");
                    if c.col_span > 1 {
                        let _ = write!(self.out, " colspan=\"{}\"", c.col_span);
                    }
                    if c.row_span > 1 {
                        let _ = write!(self.out, " rowspan=\"{}\"", c.row_span);
                    }
                    self.out.push('>');
                    self.compact_body(&c.children);
                    let _ = write!(self.out, "</{cell_tag}>");
                }
                self.out.push_str("</tr>\n");
            }
            let _ = writeln!(self.out, "</{tag}>");
        }
        self.out.push_str("</table>\n");
    }

    fn literal(&mut self, l: &'d Literal, number: Option<(&str, u32)>) {
        self.line = l.span.start;
        let class = match l.kind {
            LiteralKind::Doctest => "doctest-block",
            LiteralKind::Code => "literal-block code",
            _ => "literal-block",
        };
        if let Some(c) = &l.caption {
            self.out.push_str("<div class=\"literal-block-wrapper\">\n<div class=\"code-block-caption\">");
            self.caption_number(number);
            self.inlines(c);
            self.out.push_str("</div>\n");
        }
        // Line numbers and emphasis are drawn by the page (shared with AsciiDoc).
        let mut extra = l.linenos.map(|n| format!(" data-linenos=\"{n}\"")).unwrap_or_default();
        if !l.emphasize.is_empty() {
            let list: Vec<String> = l.emphasize.iter().map(usize::to_string).collect();
            let _ = write!(extra, " data-emphasize=\"{}\"", list.join(","));
        }
        let _ = write!(self.out, "<pre class=\"{class}\"{}{extra}>", Self::data_line(&l.span));
        match &l.kind {
            LiteralKind::Parsed(nodes) => self.inlines(nodes),
            _ => match &l.lang {
                Some(lang) => {
                    let _ = write!(self.out, "<code class=\"language-{}\">{}</code>", esc(lang), esc(&l.text));
                }
                None if !extra.is_empty() => {
                    let _ = write!(self.out, "<code>{}</code>", esc(&l.text));
                }
                None => self.out.push_str(&esc(&l.text)),
            },
        }
        self.out.push_str("</pre>\n");
        if l.caption.is_some() {
            self.out.push_str("</div>\n");
        }
    }

    fn image(&mut self, img: &Image, block: bool) {
        let mut cls: Vec<String> = img.classes.clone();
        if let Some(a) = &img.align {
            cls.push(format!("align-{a}"));
        }
        if let Some(t) = &img.target {
            let href = if t.ends_with('_') {
                self.resolve_name(&normalize_name(t.trim_end_matches('_'))).unwrap_or_default()
            } else {
                t.clone()
            };
            let _ = write!(self.out, "<a class=\"reference external image-reference\" href=\"{}\">", esc(&href));
        }
        let _ = write!(self.out, "<img src=\"{}\" alt=\"{}\"", esc(&img.uri), esc(img.alt.as_deref().unwrap_or(&img.uri)));
        if !cls.is_empty() {
            let _ = write!(self.out, " class=\"{}\"", esc(&cls.join(" ")));
        }
        let mut style = String::new();
        if let Some(w) = &img.width {
            style.push_str(&format!("width: {};", css_len(w)));
        }
        if let Some(h) = &img.height {
            style.push_str(&format!("height: {};", css_len(h)));
        }
        if let Some(s) = img.scale.filter(|_| img.width.is_none() && img.height.is_none()) {
            let _ = write!(self.out, " data-scale=\"{s}\"");
        }
        if !style.is_empty() {
            let _ = write!(self.out, " style=\"{}\"", esc(&style));
        }
        self.out.push('>');
        if img.target.is_some() {
            self.out.push_str("</a>");
        }
        let _ = block;
    }

    // ----- inline ----------------------------------------------------------

    fn inlines(&mut self, nodes: &'d [Inline]) {
        for n in nodes {
            self.inline(n);
        }
    }

    fn inline(&mut self, n: &'d Inline) {
        match n {
            Inline::Text(t) => self.out.push_str(&esc(t)),
            Inline::Emphasis(c) => self.wrap("em", "", c),
            Inline::Strong(c) => self.wrap("strong", "", c),
            Inline::Sub(c) => self.wrap("sub", "", c),
            Inline::Sup(c) => self.wrap("sup", "", c),
            Inline::TitleRef(c) => self.wrap("cite", "", c),
            Inline::Literal(t) => {
                let _ = write!(self.out, "<code class=\"docutils literal\">{}</code>", esc(t));
            }
            Inline::Code { text, class } => {
                let c = class.as_deref().map(|c| format!(" {c}")).unwrap_or_default();
                let _ = write!(self.out, "<code class=\"code{}\">{}</code>", esc(&c), esc(text));
            }
            Inline::Math(t) => {
                let _ = write!(self.out, "<span class=\"math\">\\({}\\)</span>", esc(t));
            }
            Inline::Abbr { text, title } => match title {
                Some(t) => {
                    let _ = write!(self.out, "<abbr title=\"{}\">{}</abbr>", esc(t), esc(text));
                }
                None => {
                    let _ = write!(self.out, "<abbr>{}</abbr>", esc(text));
                }
            },
            Inline::Kbd(t) => {
                let _ = write!(self.out, "<kbd>{}</kbd>", esc(t));
            }
            Inline::Span { class, children } => {
                let _ = write!(self.out, "<span class=\"{}\">", esc(class));
                self.inlines(children);
                self.out.push_str("</span>");
            }
            Inline::Element { tag, attrs, children } => {
                let _ = write!(self.out, "<{tag}");
                for (k, v) in attrs {
                    let _ = write!(self.out, " {}=\"{}\"", esc(k), esc(v));
                }
                self.out.push('>');
                self.inlines(children);
                let _ = write!(self.out, "</{tag}>");
            }
            Inline::Reference { children, target } => self.reference(children, target),
            Inline::InlineTarget { id, children } => {
                let _ = write!(self.out, "<span class=\"target\" id=\"{}\">", esc(id));
                self.inlines(children);
                self.out.push_str("</span>");
            }
            Inline::FootnoteRef(label) => self.footnote_ref(label),
            Inline::CitationRef(label) => match self.citations.get(&normalize_name(label)).cloned() {
                Some(id) => {
                    let _ = write!(self.out, "<a class=\"citation-reference\" href=\"#{}\">[{}]</a>", esc(&id), esc(label));
                }
                None => {
                    self.diag(Severity::Error, format!("unknown citation \"{label}\""));
                    self.problem(&format!("[{label}]_"), "unknown citation");
                }
            },
            Inline::SubstitutionRef { name, target } => self.substitution(name, target.as_ref()),
            Inline::Problem { text, message } => self.problem(text, message),
        }
    }

    fn wrap(&mut self, tag: &str, attrs: &str, c: &'d [Inline]) {
        let _ = write!(self.out, "<{tag}{attrs}>");
        self.inlines(c);
        let _ = write!(self.out, "</{tag}>");
    }

    fn problem(&mut self, text: &str, message: &str) {
        let _ = write!(self.out, "<span class=\"problematic\" title=\"{}\">{}</span>", esc(message), esc(text));
    }

    fn href_for(&mut self, target: &'d RefTarget, shown: &str) -> Option<(String, &'static str)> {
        match target {
            RefTarget::Uri(u) => Some((u.clone(), "external")),
            RefTarget::Name(n) => match self.resolve_name(n).or_else(|| self.citations.get(n).map(|id| format!("#{id}"))) {
                Some(h) => {
                    let kind = if h.starts_with('#') { "internal" } else { "external" };
                    Some((h, kind))
                }
                None => {
                    self.diag(Severity::Error, format!("unknown target name \"{shown}\""));
                    None
                }
            },
            RefTarget::Anonymous => {
                let k = self.anon_next;
                self.anon_next += 1;
                let kind = self.doc.defs.anonymous.get(k).cloned();
                match kind.and_then(|k| self.resolve_kind(&k)) {
                    Some(h) => {
                        let kind = if h.starts_with('#') { "internal" } else { "external" };
                        Some((h, kind))
                    }
                    None => {
                        self.diag(Severity::Error, format!("anonymous reference \"{shown}\" has no target"));
                        None
                    }
                }
            }
            RefTarget::Doc(path) => Some((doc_href(path), "internal")),
            RefTarget::Eq(_) | RefTarget::NumRef { .. } => None, // handled by numbered_reference
            RefTarget::Term(t) => match self.resolve_name(&format!("term:{t}")) {
                Some(h) => Some((h, "internal")),
                None => {
                    self.diag(Severity::Warning, format!("unknown glossary term \"{shown}\""));
                    None
                }
            },
        }
    }

    fn reference(&mut self, children: &'d [Inline], target: &'d RefTarget) {
        let shown = crate::inline::plain_text(children);
        if let RefTarget::Eq(name) | RefTarget::NumRef { name, .. } = target {
            return self.numbered_reference(&shown, name, target);
        }
        match self.href_for(target, &shown) {
            Some((href, kind)) => {
                let _ = write!(self.out, "<a class=\"reference {kind}\" href=\"{}\">", esc(&href));
                self.inlines(children);
                self.out.push_str("</a>");
            }
            None => {
                let _ = write!(self.out, "<span class=\"problematic\" title=\"unknown target\">");
                self.inlines(children);
                self.out.push_str("</span>");
            }
        }
    }

    /// `:eq:` → "(1)", `:numref:` → "Fig. 1" (or the role's own title, with
    /// `{number}`, `%s` and `{name}` filled in).
    fn numbered_reference(&mut self, shown: &str, name: &str, target: &RefTarget) {
        let key = if matches!(target, RefTarget::Eq(_)) { format!("eq:{name}") } else { name.to_string() };
        let href = self.resolve_name(&key);
        let number = href.as_deref().and_then(|h| h.strip_prefix('#')).and_then(|id| self.numbers.by_id.get(id)).cloned();
        let text = match (target, &number) {
            (RefTarget::Eq(_), Some((_, n, _))) => format!("({n})"),
            (RefTarget::NumRef { template: Some(t), .. }, Some((_, n, caption))) => {
                t.replace("{number}", &n.to_string()).replace("%s", &n.to_string()).replace("{name}", caption)
            }
            (_, Some((prefix, n, _))) => format!("{prefix} {n}"),
            (RefTarget::NumRef { template: Some(t), .. }, None) => t.clone(),
            _ => shown.to_string(),
        };
        match (href, number) {
            (Some(h), Some(_)) => {
                let _ = write!(self.out, "<a class=\"reference internal\" href=\"{}\">{}</a>", esc(&h), esc(&text));
            }
            (h, _) => {
                let what = if matches!(target, RefTarget::Eq(_)) { "equation" } else { "numbered figure, table or code block" };
                self.diag(Severity::Warning, format!("no {what} labelled \"{name}\""));
                match h {
                    Some(h) => {
                        let _ = write!(self.out, "<a class=\"reference internal\" href=\"{}\">{}</a>", esc(&h), esc(&text));
                    }
                    None => self.problem(&text, &format!("no {what} labelled \"{name}\"")),
                }
            }
        }
    }

    fn footnote_ref(&mut self, label: &FootnoteRefLabel) {
        let idx = match label {
            FootnoteRefLabel::Number(n) => self.footnotes.manual.get(n).copied(),
            FootnoteRefLabel::AutoNamed(n) => self.footnotes.named.get(n).copied(),
            FootnoteRefLabel::Auto => {
                let k = self.auto_ref_next;
                self.auto_ref_next += 1;
                self.footnotes.auto.get(k).copied()
            }
            FootnoteRefLabel::Symbol => {
                let k = self.sym_ref_next;
                self.sym_ref_next += 1;
                self.footnotes.symbols.get(k).copied()
            }
        };
        match idx.and_then(|i| self.footnotes.list.get(i).cloned()) {
            Some((display, id)) => {
                self.ref_ids += 1;
                let _ = write!(
                    self.out,
                    "<a class=\"footnote-reference brackets\" href=\"#{}\" id=\"footnote-reference-{}\">{}</a>",
                    esc(&id),
                    self.ref_ids,
                    esc(&display)
                );
            }
            None => {
                let shown = match label {
                    FootnoteRefLabel::Number(n) => n.to_string(),
                    FootnoteRefLabel::AutoNamed(n) => format!("#{n}"),
                    FootnoteRefLabel::Auto => "#".into(),
                    FootnoteRefLabel::Symbol => "*".into(),
                };
                self.diag(Severity::Error, format!("footnote [{shown}] not found"));
                self.problem(&format!("[{shown}]_"), "unknown footnote");
            }
        }
    }

    fn substitution(&mut self, name: &str, target: Option<&'d RefTarget>) {
        let def = self.subs.get(name).or_else(|| self.subs.get(&normalize_name(name))).copied();
        let Some(def) = def else {
            self.diag(Severity::Error, format!("undefined substitution \"{name}\""));
            self.problem(&format!("|{name}|"), "undefined substitution");
            return;
        };
        if self.subst_depth > 8 {
            self.problem(&format!("|{name}|"), "substitution recursion");
            return;
        }
        let link = target.and_then(|t| self.href_for(t, name));
        if let Some((href, kind)) = &link {
            let _ = write!(self.out, "<a class=\"reference {kind}\" href=\"{}\">", esc(href));
        }
        self.subst_depth += 1;
        match def {
            Substitution::Inline(nodes) => self.inlines(nodes),
            Substitution::Image(img) => self.image(img, false),
        }
        self.subst_depth -= 1;
        if link.is_some() {
            self.out.push_str("</a>");
        }
    }
}

fn as_section(b: &Block) -> Option<&crate::ast::Section> {
    if let Block::Section(s) = b { Some(s) } else { None }
}

fn is_compact(items: &[Vec<Block>]) -> bool {
    items.iter().all(|i| matches!(i.as_slice(), [Block::Paragraph { .. }] | []))
}

fn collect_citations(blocks: &[Block], out: &mut HashMap<String, String>) {
    for b in blocks {
        if let Block::Citation { label, .. } = b {
            out.entry(normalize_name(label)).or_insert_with(|| format!("cite-{}", crate::slug(label)));
        }
        for_children(b, |c| collect_citations(c, out));
    }
}

type SectNum = (Option<usize>, u32, String, String);

fn find_sectnum(blocks: &[Block]) -> Option<SectNum> {
    for b in blocks {
        if let Block::SectNum { depth, start, prefix, suffix } = b {
            return Some((*depth, *start, prefix.clone(), suffix.clone()));
        }
        let mut found = None;
        for_children(b, |c| {
            if found.is_none() {
                found = find_sectnum(c);
            }
        });
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Link to another document: add `.rst` when there is no extension.
fn doc_href(path: &str) -> String {
    let p = path.trim();
    let (base, frag) = match p.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (p, None),
    };
    let name = base.rsplit('/').next().unwrap_or(base);
    let mut href = if name.contains('.') { base.to_string() } else { format!("{base}.rst") };
    if let Some(f) = frag {
        href.push('#');
        href.push_str(f);
    }
    href.trim_start_matches('/').to_string()
}

/// RST length units → CSS (unitless means pixels).
fn css_len(v: &str) -> String {
    let v = v.trim();
    if v.chars().all(|c| c.is_ascii_digit() || c == '.') { format!("{v}px") } else { v.to_string() }
}

/// docutils' (English) admonition titles.
fn admonition_title(kind: &str) -> String {
    match kind {
        "attention" => "Attention!".into(),
        "caution" => "Caution!".into(),
        "danger" => "!DANGER!".into(),
        "seealso" => "See also".into(),
        "todo" => "Todo".into(),
        k => {
            let mut c = k.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}
