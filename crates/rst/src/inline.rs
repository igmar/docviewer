//! Inline markup, following the "inline markup recognition rules" of the
//! reStructuredText specification.

use crate::ast::{FootnoteRefLabel, Inline, RefTarget};
use std::collections::HashMap;

/// A role defined with the `role` directive.
#[derive(Debug, Clone)]
pub struct CustomRole {
    pub base: Option<String>,
    pub class: String,
}

pub struct Ctx<'a> {
    pub default_role: Option<&'a str>,
    pub roles: &'a HashMap<String, CustomRole>,
}

#[derive(Default)]
pub struct Out {
    pub nodes: Vec<Inline>,
    /// Named targets defined by references with an embedded URI
    /// (`` `text <uri>`_ ``): (normalized name, uri).
    pub targets: Vec<(String, String)>,
    pub problems: Vec<String>,
}

/// Lowercase and collapse whitespace: how reference names are compared.
pub fn normalize_name(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Plain text of inline nodes (for reference names, alt text, ids).
pub fn plain_text(nodes: &[Inline]) -> String {
    let mut s = String::new();
    for n in nodes {
        match n {
            Inline::Text(t) | Inline::Literal(t) | Inline::Math(t) | Inline::Kbd(t) => s.push_str(t),
            Inline::Code { text, .. } | Inline::Abbr { text, .. } => s.push_str(text),
            Inline::Emphasis(c) | Inline::Strong(c) | Inline::Sub(c) | Inline::Sup(c) | Inline::TitleRef(c) => {
                s.push_str(&plain_text(c))
            }
            Inline::Span { children, .. }
            | Inline::Element { children, .. }
            | Inline::Reference { children, .. }
            | Inline::InlineTarget { children, .. } => s.push_str(&plain_text(children)),
            Inline::Problem { text, .. } => s.push_str(text),
            Inline::CitationRef(l) => s.push_str(l),
            Inline::FootnoteRef(_) | Inline::SubstitutionRef { .. } => {}
        }
    }
    s
}

pub fn parse(text: &str, ctx: &Ctx) -> Out {
    let mut p = P { s: text.chars().collect(), buf: String::new(), out: Out::default(), ctx, no_end_from: HashMap::new() };
    p.run();
    p.out
}

struct P<'c, 'a> {
    s: Vec<char>,
    buf: String,
    out: Out,
    ctx: &'c Ctx<'a>,
    /// For each kind of end-string search: the smallest start position from
    /// which no valid end was found. Validity of an end-string does not
    /// depend on where the search started, so any later search of the same
    /// kind fails too; this keeps unterminated markup linear, not quadratic.
    no_end_from: HashMap<&'static str, usize>,
}

fn is_start_delim(c: char) -> bool {
    c.is_whitespace() || "'\"([{<-/:‘“’«‹‚„–—".contains(c)
}

fn is_end_delim(c: char) -> bool {
    c.is_whitespace() || "'\")]}>-/:.,;!?\\’”»›–—".contains(c)
}

fn closer(c: char) -> Option<char> {
    Some(match c {
        '\'' => '\'',
        '"' => '"',
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        '‘' => '’',
        '“' => '”',
        '«' => '»',
        _ => return None,
    })
}

/// Remove backslash escapes; a backslash before whitespace removes both.
fn unescape(chars: &[char]) -> String {
    let mut s = String::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            if let Some(&n) = chars.get(i + 1) {
                if !n.is_whitespace() {
                    s.push(n);
                }
                i += 2;
                continue;
            }
        }
        s.push(chars[i]);
        i += 1;
    }
    s
}

fn is_refname_char(c: char) -> bool {
    c.is_alphanumeric()
}

fn is_refname_punct(c: char) -> bool {
    "-_.:+".contains(c)
}

impl P<'_, '_> {
    fn run(&mut self) {
        let n = self.s.len();
        let mut i = 0;
        while i < n {
            let c = self.s[i];
            if c == '\\' {
                if let Some(&next) = self.s.get(i + 1) {
                    if !next.is_whitespace() {
                        self.buf.push(next);
                    }
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if self.start_ok(i) {
                if let Some(next) = self.markup(i) {
                    i = next;
                    continue;
                }
            }
            if c == '_' {
                if let Some(next) = self.simple_ref(i) {
                    i = next;
                    continue;
                }
            }
            self.buf.push(c);
            i += 1;
        }
        self.flush();
    }

    fn flush(&mut self) {
        if !self.buf.is_empty() {
            self.out.nodes.push(Inline::Text(std::mem::take(&mut self.buf)));
        }
    }

    fn push(&mut self, node: Inline) {
        self.flush();
        self.out.nodes.push(node);
    }

    fn at(&self, i: usize, pat: &str) -> bool {
        (i..).zip(pat.chars()).all(|(j, pc)| self.s.get(j) == Some(&pc))
    }

    /// Rule 1/3: may markup start at `i`? (Preceded by start-of-text,
    /// whitespace or opening punctuation.)
    fn start_ok(&self, i: usize) -> bool {
        i == 0 || is_start_delim(self.s[i - 1])
    }

    /// Rule 1 + 5 for a start-string of length `len` at `i`.
    fn start_string_ok(&self, i: usize, len: usize) -> bool {
        let Some(&next) = self.s.get(i + len) else { return false };
        if next.is_whitespace() {
            return false;
        }
        if i > 0 {
            if let Some(cl) = closer(self.s[i - 1]) {
                if next == cl {
                    return false;
                }
            }
        }
        true
    }

    fn end_ok_at(&self, j: usize) -> bool {
        self.s.get(j).is_none_or(|&c| is_end_delim(c))
    }

    fn escaped(&self, j: usize) -> bool {
        let mut k = j;
        let mut n = 0;
        while k > 0 && self.s[k - 1] == '\\' {
            n += 1;
            k -= 1;
        }
        n % 2 == 1
    }

    /// Find an end-string at or after `from` (content must be non-empty and
    /// end with non-whitespace; the end-string must be followed by an
    /// end delimiter unless `check_follow` is false).
    fn find_end(&mut self, from: usize, end: &'static str, escapes: bool, check_follow: bool) -> Option<usize> {
        let key = match (end, escapes, check_follow) {
            ("``", _, _) => "``",
            ("**", ..) => "**",
            ("*", ..) => "*",
            ("`", true, true) => "`f",
            ("`", ..) => "`",
            ("|", ..) => "|",
            _ => end,
        };
        if self.no_end_from.get(key).is_some_and(|&f| from >= f) {
            return None;
        }
        let found = self.scan_end(from, end, escapes, check_follow);
        if found.is_none() {
            let e = self.no_end_from.entry(key).or_insert(from);
            *e = (*e).min(from);
        }
        found
    }

    /// Whole-search cache (see `no_end_from`): `true` if a search of this
    /// kind already failed from `from` or earlier.
    fn known_fail(&self, key: &'static str, from: usize) -> bool {
        self.no_end_from.get(key).is_some_and(|&f| from >= f)
    }

    fn record_fail<T>(&mut self, key: &'static str, from: usize) -> Option<T> {
        let e = self.no_end_from.entry(key).or_insert(from);
        *e = (*e).min(from);
        None
    }

    fn scan_end(&self, from: usize, end: &str, escapes: bool, check_follow: bool) -> Option<usize> {
        let elen = end.chars().count();
        let mut j = from + 1;
        while j < self.s.len() {
            if self.at(j, end)
                && !self.s[j - 1].is_whitespace()
                && !(escapes && self.escaped(j))
                && (!check_follow || self.end_ok_at(j + elen))
            {
                return Some(j);
            }
            j += 1;
        }
        None
    }

    fn markup(&mut self, i: usize) -> Option<usize> {
        let c = self.s[i];
        match c {
            '`' if self.at(i, "``") => {
                if !self.start_string_ok(i, 2) {
                    return None;
                }
                let end = self.find_end(i + 2, "``", false, true)?;
                let text: String = self.s[i + 2..end].iter().collect();
                self.push(Inline::Literal(text));
                Some(end + 2)
            }
            '*' if self.at(i, "**") => {
                if !self.start_string_ok(i, 2) {
                    return None;
                }
                let end = self.find_end(i + 2, "**", true, true)?;
                let text = unescape(&self.s[i + 2..end]);
                self.push(Inline::Strong(vec![Inline::Text(text)]));
                Some(end + 2)
            }
            '*' => {
                if !self.start_string_ok(i, 1) {
                    return None;
                }
                let end = self.find_end(i + 1, "*", true, true)?;
                let text = unescape(&self.s[i + 1..end]);
                self.push(Inline::Emphasis(vec![Inline::Text(text)]));
                Some(end + 1)
            }
            '_' if self.at(i, "_`") => {
                if !self.start_string_ok(i, 2) {
                    return None;
                }
                let end = self.find_end(i + 2, "`", true, true)?;
                let text = unescape(&self.s[i + 2..end]);
                let id = crate::slug(&text);
                self.out.targets.push((normalize_name(&text), format!("#{id}")));
                self.push(Inline::InlineTarget { id, children: vec![Inline::Text(text)] });
                Some(end + 1)
            }
            '`' => self.interpreted(i, None),
            ':' => {
                // :role:`text`
                let mut k = i + 1;
                while k < self.s.len() && (self.s[k].is_alphanumeric() || "-_.+:".contains(self.s[k])) {
                    if self.s[k] == ':' && self.s.get(k + 1) == Some(&'`') && k > i + 1 {
                        let role: String = self.s[i + 1..k].iter().collect();
                        return self.interpreted(k + 1, Some(role));
                    }
                    k += 1;
                }
                None
            }
            '|' => {
                if !self.start_string_ok(i, 1) {
                    return None;
                }
                if self.known_fail("|sub", i) {
                    return None;
                }
                let mut j = i + 1;
                loop {
                    let Some(found) = self.find_end(j, "|", true, false) else { return self.record_fail("|sub", i) };
                    j = found;
                    let after = j + 1;
                    let (target, len) = if self.at(after, "__") {
                        (Some(RefTarget::Anonymous), 2)
                    } else if self.at(after, "_") {
                        (None, 1)
                    } else {
                        (None, 0)
                    };
                    if self.end_ok_at(after + len) {
                        let name = unescape(&self.s[i + 1..j]);
                        let target = match (len, target) {
                            (2, t) => t,
                            (1, _) => Some(RefTarget::Name(normalize_name(&name))),
                            _ => None,
                        };
                        self.push(Inline::SubstitutionRef { name, target });
                        return Some(after + len);
                    }
                }
            }
            '[' => {
                // [label]_
                if self.known_fail("]", i) {
                    return None;
                }
                let Some(close) = (i + 1..self.s.len()).find(|&k| self.s[k] == ']') else { return self.record_fail("]", i) };
                if !self.at(close + 1, "_") || !self.end_ok_at(close + 2) || close == i + 1 {
                    return None;
                }
                let label: String = self.s[i + 1..close].iter().collect();
                let node = if label.chars().all(|c| c.is_ascii_digit()) {
                    Inline::FootnoteRef(FootnoteRefLabel::Number(label.parse().ok()?))
                } else if label == "#" {
                    Inline::FootnoteRef(FootnoteRefLabel::Auto)
                } else if let Some(name) = label.strip_prefix('#') {
                    Inline::FootnoteRef(FootnoteRefLabel::AutoNamed(normalize_name(name)))
                } else if label == "*" {
                    Inline::FootnoteRef(FootnoteRefLabel::Symbol)
                } else if label.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)) {
                    Inline::CitationRef(label)
                } else {
                    return None;
                };
                self.push(node);
                Some(close + 2)
            }
            'h' | 'f' | 'm' => self.standalone_uri(i),
            _ => None,
        }
    }

    fn standalone_uri(&mut self, i: usize) -> Option<usize> {
        let scheme = ["https://", "http://", "ftp://", "mailto:"].into_iter().find(|p| self.at(i, p))?;
        let mut j = i + scheme.len();
        while j < self.s.len() && !self.s[j].is_whitespace() && !"<>\"`".contains(self.s[j]) {
            j += 1;
        }
        // Trailing punctuation belongs to the sentence, unless it balances
        // an opening bracket inside the URI.
        while j > i + scheme.len() {
            let c = self.s[j - 1];
            let balanced = c == ')' && self.s[i..j].iter().filter(|&&x| x == '(').count()
                >= self.s[i..j].iter().filter(|&&x| x == ')').count();
            if ".,;:!?'".contains(c) || (c == ')' && !balanced) {
                j -= 1;
            } else {
                break;
            }
        }
        if j <= i + scheme.len() {
            return None;
        }
        let uri: String = self.s[i..j].iter().collect();
        self.push(Inline::Reference { children: vec![Inline::Text(uri.clone())], target: RefTarget::Uri(uri) });
        Some(j)
    }

    /// `word_` / `word__`: `i` is the first underscore.
    fn simple_ref(&mut self, i: usize) -> Option<usize> {
        let underscores = if self.at(i, "__") { 2 } else { 1 };
        if !self.end_ok_at(i + underscores) {
            return None;
        }
        // Reference name: alphanumerics with isolated internal -_.:+
        let chars: Vec<char> = self.buf.chars().collect();
        let mut k = chars.len();
        while k > 0 {
            let c = chars[k - 1];
            // Alphanumerics, plus single punctuation between alphanumerics.
            let internal_punct = is_refname_punct(c) && k >= 2 && is_refname_char(chars[k - 2]) && k < chars.len();
            if !(is_refname_char(c) || internal_punct) {
                break;
            }
            k -= 1;
        }
        if k == chars.len() || !chars[k].is_alphanumeric() {
            return None;
        }
        if k > 0 && !is_start_delim(chars[k - 1]) {
            return None;
        }
        if k == 0 && !self.out.nodes.is_empty() {
            // directly after other markup: not a reference
            return None;
        }
        let name: String = chars[k..].iter().collect();
        self.buf = chars[..k].iter().collect();
        let target = if underscores == 2 { RefTarget::Anonymous } else { RefTarget::Name(normalize_name(&name)) };
        self.push(Inline::Reference { children: vec![Inline::Text(name)], target });
        Some(i + underscores)
    }

    /// Interpreted text or phrase reference whose opening backtick is at `i`.
    fn interpreted(&mut self, i: usize, prefix_role: Option<String>) -> Option<usize> {
        if !self.start_string_ok(i, 1) {
            return None;
        }
        if self.known_fail("`interp", i) {
            return None;
        }
        let mut j = i + 1;
        let (end, suffix_len, kind) = loop {
            let Some(found) = self.find_end(j, "`", true, false) else { return self.record_fail("`interp", i) };
            j = found;
            let after = j + 1;
            if self.at(after, "__") && self.end_ok_at(after + 2) {
                break (j, 2, Kind::Anonymous);
            }
            if self.at(after, "_") && !self.at(after, "__") && self.end_ok_at(after + 1) {
                break (j, 1, Kind::Named);
            }
            if let Some((role, len)) = self.role_suffix(after) {
                break (j, len, Kind::SuffixRole(role));
            }
            if self.end_ok_at(after) {
                break (j, 0, Kind::Plain);
            }
        };
        let raw: Vec<char> = self.s[i + 1..end].to_vec();
        let raw = raw.as_slice();
        let next = end + 1 + suffix_len;
        match kind {
            Kind::Named | Kind::Anonymous => {
                if let Some(role) = prefix_role {
                    self.out.problems.push(format!("both a role (:{role}:) and a reference suffix on `{}`", unescape(raw)));
                }
                let node = self.phrase_reference(raw, matches!(kind, Kind::Anonymous));
                self.push(node);
            }
            Kind::SuffixRole(role) => {
                let node = self.role(&role, raw);
                self.push(node);
            }
            Kind::Plain => {
                let role = prefix_role.or_else(|| self.ctx.default_role.map(str::to_string));
                let node = match role {
                    Some(r) => self.role(&r, raw),
                    None => Inline::TitleRef(vec![Inline::Text(unescape(raw))]),
                };
                self.push(node);
            }
        }
        Some(next)
    }

    /// `:role:` right after a closing backtick at `at`; returns the role and
    /// the suffix length. Domain roles (`py:func`) contain colons.
    fn role_suffix(&self, at: usize) -> Option<(String, usize)> {
        if !self.at(at, ":") {
            return None;
        }
        let mut k = at + 1;
        while k < self.s.len() {
            let c = self.s[k];
            if c == ':' && k > at + 1 && self.end_ok_at(k + 1) {
                return Some((self.s[at + 1..k].iter().collect(), k + 1 - at));
            }
            if !(c.is_alphanumeric() || "-_.+:".contains(c)) {
                return None;
            }
            k += 1;
        }
        None
    }

    fn phrase_reference(&mut self, raw: &[char], anonymous: bool) -> Inline {
        let text = unescape(raw);
        if let Some((label, target)) = split_embedded(&text) {
            let label = if label.is_empty() { target.clone() } else { label };
            if let Some(alias) = target.strip_suffix('_').filter(|t| !t.contains(char::is_whitespace) || target.starts_with('`')) {
                let alias = alias.trim_matches('`');
                return Inline::Reference { children: vec![Inline::Text(label)], target: RefTarget::Name(normalize_name(alias)) };
            }
            let uri: String = target.split_whitespace().collect();
            if !anonymous {
                self.out.targets.push((normalize_name(&label), uri.clone()));
            }
            return Inline::Reference { children: vec![Inline::Text(label)], target: RefTarget::Uri(uri) };
        }
        let target = if anonymous { RefTarget::Anonymous } else { RefTarget::Name(normalize_name(&text)) };
        Inline::Reference { children: vec![Inline::Text(text)], target }
    }

    fn role(&mut self, name: &str, raw: &[char]) -> Inline {
        if let Some(custom) = self.ctx.roles.get(&name.to_lowercase()).cloned() {
            let inner = match &custom.base {
                Some(base) => self.role(base, raw),
                None => Inline::Text(unescape(raw)),
            };
            return Inline::Span { class: custom.class, children: vec![inner] };
        }
        let text = unescape(raw);
        let raw_text: String = raw.iter().collect();
        let lower = name.to_lowercase();
        match lower.as_str() {
            "emphasis" => Inline::Emphasis(vec![Inline::Text(text)]),
            "strong" => Inline::Strong(vec![Inline::Text(text)]),
            "literal" => Inline::Literal(text),
            "code" => Inline::Code { text: raw_text, class: None },
            "math" => Inline::Math(raw_text),
            "sub" | "subscript" => Inline::Sub(vec![Inline::Text(text)]),
            "sup" | "superscript" => Inline::Sup(vec![Inline::Text(text)]),
            "abbr" | "abbreviation" | "acronym" => match split_paren(&text) {
                Some((t, title)) => Inline::Abbr { text: t, title: Some(title) },
                None => Inline::Abbr { text, title: None },
            },
            "title-reference" | "title" | "t" => Inline::TitleRef(vec![Inline::Text(text)]),
            "kbd" => Inline::Kbd(text),
            "pep-reference" | "pep" => match text.trim().parse::<u32>() {
                Ok(n) => link(format!("PEP {n}"), format!("https://peps.python.org/pep-{n:04}/")),
                Err(_) => self.problem(name, &raw_text, "PEP number must be a number"),
            },
            "rfc-reference" | "rfc" => match text.trim().parse::<u32>() {
                Ok(n) => link(format!("RFC {n}"), format!("https://www.rfc-editor.org/rfc/rfc{n}")),
                Err(_) => self.problem(name, &raw_text, "RFC number must be a number"),
            },
            // Sphinx cross-references, resolved within this file.
            "eq" | "math:numref" => {
                let (_, target) = split_title_target(&text);
                Inline::Reference { children: vec![Inline::Text(target.clone())], target: RefTarget::Eq(normalize_name(&target)) }
            }
            "numref" | "std:numref" => {
                let (title, target) = split_title_target(&text);
                Inline::Reference {
                    children: vec![Inline::Text(target.clone())],
                    target: RefTarget::NumRef { name: normalize_name(&target), template: title },
                }
            }
            // sphinxcontrib-bibtex: the page formats these from the .bib files.
            // (Plain docutils' `:cite:` is a title reference; the page shows it
            // that way when the document has no bibliography.)
            "cite" | "cite:p" | "cite:ps" | "cite:alp" | "cite:alps" | "cite:empty" | "footcite" | "footcite:p" | "footcite:ps" => cite(&text, "p"),
            "cite:t" | "cite:ts" | "cite:ct" | "cite:cts" | "cite:author" | "cite:authors" | "cite:authorpar" | "footcite:t" | "footcite:ts" => {
                cite(&text, "t")
            }
            "cite:year" | "cite:yearpar" | "cite:label" | "cite:labelpar" | "cite:text" | "cite:num" | "cite:nump" => {
                cite(&text, "p")
            }
            // sphinx-design badges and icons.
            "octicon" => crate::sphinx_ext::octicon(&text, None),
            "fa" | "fas" | "far" | "fab" => {
                let family = match lower.as_str() {
                    "far" => "fa-regular",
                    "fab" => "fa-brands",
                    _ => "fa-solid",
                };
                let mut it = text.split(';').map(str::trim);
                let name = it.next().unwrap_or("").trim_start_matches("fa-");
                let extra = it.nth(1).unwrap_or("");
                Inline::Element { tag: "i", attrs: vec![("class".into(), format!("{family} fa-{name} {extra}").trim().to_string())], children: Vec::new() }
            }
            _ if lower == "bdg" || lower.starts_with("bdg-") => badge(&lower, &text),
            "ref" | "any" | "std:ref" => {
                let (label, target) = split_title_target(&text);
                Inline::Reference {
                    children: vec![Inline::Text(label.unwrap_or_else(|| target.clone()))],
                    target: RefTarget::Name(normalize_name(&target)),
                }
            }
            "doc" | "std:doc" => {
                let (label, target) = split_title_target(&text);
                Inline::Reference { children: vec![Inline::Text(label.unwrap_or_else(|| target.clone()))], target: RefTarget::Doc(target) }
            }
            "term" | "std:term" => {
                let (label, target) = split_title_target(&text);
                Inline::Reference {
                    children: vec![Inline::Text(label.unwrap_or_else(|| target.clone()))],
                    target: RefTarget::Term(normalize_name(&target)),
                }
            }
            "download" => {
                let (label, target) = split_title_target(&text);
                Inline::Reference { children: vec![Inline::Text(label.unwrap_or_else(|| target.clone()))], target: RefTarget::Doc(target) }
            }
            "file" | "samp" | "command" | "program" | "option" | "envvar" | "makevar" | "mailheader" | "mimetype"
            | "newsgroup" | "keyword" | "token" | "regexp" => Inline::Code { text, class: Some(lower.clone()) },
            "dfn" => Inline::Emphasis(vec![Inline::Text(text)]),
            "guilabel" => Inline::Span { class: "guilabel".into(), children: vec![Inline::Text(text.replace('&', ""))] },
            "menuselection" => Inline::Span {
                class: "menuselection".into(),
                children: vec![Inline::Text(text.replace("-->", "‣").replace('&', ""))],
            },
            _ if is_xref_role(&lower) => {
                // :func:`~pkg.mod.name` shows "name"; plain shows as written.
                let (label, target) = split_title_target(&text);
                let shown = label.unwrap_or_else(|| match target.strip_prefix('~') {
                    Some(t) => t.rsplit('.').next().unwrap_or(t).to_string(),
                    None => target.trim_start_matches('!').to_string(),
                });
                Inline::Code { text: shown, class: Some("xref".into()) }
            }
            _ => self.problem(name, &raw_text, &format!("unknown interpreted text role \"{name}\"")),
        }
    }

    fn problem(&mut self, role: &str, raw: &str, message: &str) -> Inline {
        self.out.problems.push(message.to_string());
        Inline::Problem { text: format!(":{role}:`{raw}`"), message: message.to_string() }
    }
}

enum Kind {
    Plain,
    Named,
    Anonymous,
    SuffixRole(String),
}

fn link(text: String, uri: String) -> Inline {
    Inline::Reference { children: vec![Inline::Text(text)], target: RefTarget::Uri(uri) }
}

/// Python/C/JS domain roles and their short forms.
fn is_xref_role(r: &str) -> bool {
    r.contains(':')
        || matches!(
            r,
            "func" | "meth" | "class" | "attr" | "mod" | "data" | "const" | "exc" | "obj" | "type" | "member"
                | "macro" | "var" | "enum" | "struct" | "expr" | "texpr"
        )
}

/// `text <target>` → (Some(text), target); `target` → (None, target).
fn split_title_target(s: &str) -> (Option<String>, String) {
    match split_embedded(s) {
        Some((label, target)) if !label.is_empty() => (Some(label), target),
        Some((_, target)) => (None, target),
        None => (None, s.trim().to_string()),
    }
}

/// `label <target>`: the target in angle brackets at the end, preceded by
/// whitespace (or nothing).
fn split_embedded(s: &str) -> Option<(String, String)> {
    let t = s.trim_end();
    if !t.ends_with('>') {
        return None;
    }
    let open = t.rfind('<')?;
    if open > 0 && !t[..open].ends_with(char::is_whitespace) {
        return None;
    }
    let target = t[open + 1..t.len() - 1].trim().to_string();
    if target.is_empty() {
        return None;
    }
    Some((t[..open].trim().to_string(), target))
}

/// `LIFO (last-in, first-out)` → ("LIFO", "last-in, first-out").
fn split_paren(s: &str) -> Option<(String, String)> {
    let t = s.trim_end();
    let body = t.strip_suffix(')')?;
    let open = body.rfind('(')?;
    let text = body[..open].trim();
    (!text.is_empty()).then(|| (text.to_string(), body[open + 1..].trim().to_string()))
}

/// A citation marker for the page: keys and mode ("p" = parenthetical,
/// "t" = textual).
fn cite(text: &str, mode: &str) -> Inline {
    let keys: Vec<&str> = text.split(',').map(str::trim).filter(|k| !k.is_empty()).collect();
    Inline::Element {
        tag: "span",
        attrs: vec![("class".into(), "vw-cite-src".into()), ("data-keys".into(), keys.join(",")), ("data-mode".into(), mode.into())],
        children: vec![Inline::Text(format!("[{}]", keys.join(", ")))],
    }
}

/// sphinx-design badges: `bdg`, `bdg-primary`, `bdg-primary-line`,
/// `bdg-link-primary` (text <url>), `bdg-ref-primary` (text <label>).
fn badge(role: &str, text: &str) -> Inline {
    let rest = role.strip_prefix("bdg").unwrap_or("").trim_start_matches('-');
    let (kind, rest) = match rest.split_once('-') {
        Some(("link", r)) => ("link", r),
        Some(("ref", r)) => ("ref", r),
        _ if rest == "link" || rest == "ref" => (rest, ""),
        _ => ("", rest),
    };
    let (color, line) = match rest.strip_suffix("-line") {
        Some(c) => (c, true),
        None => (rest, false),
    };
    let color = if color.is_empty() { "secondary" } else { color };
    let class = format!("sd-badge sd-bg-{color}{}", if line { " sd-badge-line" } else { "" });
    let content = match kind {
        "link" | "ref" => {
            let (label, target) = split_title_target(text);
            let target_ref = if kind == "link" { RefTarget::Uri(target.clone()) } else { RefTarget::Name(normalize_name(&target)) };
            vec![Inline::Reference { children: vec![Inline::Text(label.unwrap_or(target))], target: target_ref }]
        }
        _ => vec![Inline::Text(text.to_string())],
    };
    Inline::Element { tag: "span", attrs: vec![("class".into(), class)], children: content }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Vec<Inline> {
        let roles = HashMap::new();
        parse(s, &Ctx { default_role: None, roles: &roles }).nodes
    }

    fn t(s: &str) -> Inline {
        Inline::Text(s.into())
    }

    #[test]
    fn emphasis_strong_literal() {
        assert_eq!(
            p("a *b* **c** ``d*e``"),
            vec![
                t("a "),
                Inline::Emphasis(vec![t("b")]),
                t(" "),
                Inline::Strong(vec![t("c")]),
                t(" "),
                Inline::Literal("d*e".into())
            ]
        );
    }

    #[test]
    fn recognition_rules() {
        // not preceded by whitespace / followed by non-whitespace
        assert_eq!(p("2*x*3"), vec![t("2*x*3")]);
        assert_eq!(p("a * b * c"), vec![t("a * b * c")]);
        // quote rule: '*' surrounded by quotes is not markup
        assert_eq!(p("'*' and \"*\""), vec![t("'*' and \"*\"")]);
        // escapes
        assert_eq!(p(r"\*not\* emphasis"), vec![t("*not* emphasis")]);
        assert_eq!(p(r"a\ b"), vec![t("ab")]);
        // unclosed
        assert_eq!(p("*open"), vec![t("*open")]);
        // end-string must be followed by a delimiter
        assert_eq!(p("*a*b"), vec![t("*a*b")]);
        assert_eq!(p("(*a*)."), vec![t("("), Inline::Emphasis(vec![t("a")]), t(").")]);
    }

    #[test]
    fn references() {
        assert_eq!(
            p("see Python_ and `the docs`_ or anon__"),
            vec![
                t("see "),
                Inline::Reference { children: vec![t("Python")], target: RefTarget::Name("python".into()) },
                t(" and "),
                Inline::Reference { children: vec![t("the docs")], target: RefTarget::Name("the docs".into()) },
                t(" or "),
                Inline::Reference { children: vec![t("anon")], target: RefTarget::Anonymous },
            ]
        );
        let roles = HashMap::new();
        let out = parse("`Rust <https://rust-lang.org>`_", &Ctx { default_role: None, roles: &roles });
        assert_eq!(
            out.nodes,
            vec![Inline::Reference { children: vec![t("Rust")], target: RefTarget::Uri("https://rust-lang.org".into()) }]
        );
        assert_eq!(out.targets, vec![("rust".into(), "https://rust-lang.org".into())]);
        assert_eq!(p("snake_case is fine"), vec![t("snake_case is fine")]);
    }

    #[test]
    fn standalone_uris_drop_trailing_punctuation() {
        assert_eq!(
            p("See https://example.com/a_(b). Done"),
            vec![
                t("See "),
                Inline::Reference {
                    children: vec![t("https://example.com/a_(b)")],
                    target: RefTarget::Uri("https://example.com/a_(b)".into())
                },
                t(". Done")
            ]
        );
    }

    #[test]
    fn roles() {
        assert_eq!(p(":math:`\\alpha^2`"), vec![Inline::Math("\\alpha^2".into())]);
        assert_eq!(p("H\\ :sub:`2`\\ O"), vec![t("H"), Inline::Sub(vec![t("2")]), t("O")]);
        assert_eq!(p("`x`:sup:"), vec![Inline::Sup(vec![t("x")])]);
        assert_eq!(p(":abbr:`LIFO (last in, first out)`"), vec![Inline::Abbr { text: "LIFO".into(), title: Some("last in, first out".into()) }]);
        assert_eq!(
            p(":ref:`Intro <intro-label>`"),
            vec![Inline::Reference { children: vec![t("Intro")], target: RefTarget::Name("intro-label".into()) }]
        );
        assert_eq!(p(":py:func:`~os.path.join`"), vec![Inline::Code { text: "join".into(), class: Some("xref".into()) }]);
        assert!(matches!(p(":bogus:`x`")[0], Inline::Problem { .. }));
        assert_eq!(p("`default`"), vec![Inline::TitleRef(vec![t("default")])]);
    }

    #[test]
    fn footnotes_citations_substitutions() {
        assert_eq!(
            p("a [1]_ b [#]_ c [#n]_ d [*]_ e [CIT2002]_ f |sub| g |lnk|_"),
            vec![
                t("a "),
                Inline::FootnoteRef(FootnoteRefLabel::Number(1)),
                t(" b "),
                Inline::FootnoteRef(FootnoteRefLabel::Auto),
                t(" c "),
                Inline::FootnoteRef(FootnoteRefLabel::AutoNamed("n".into())),
                t(" d "),
                Inline::FootnoteRef(FootnoteRefLabel::Symbol),
                t(" e "),
                Inline::CitationRef("CIT2002".into()),
                t(" f "),
                Inline::SubstitutionRef { name: "sub".into(), target: None },
                t(" g "),
                Inline::SubstitutionRef { name: "lnk".into(), target: Some(RefTarget::Name("lnk".into())) },
            ]
        );
    }

    #[test]
    fn inline_target() {
        let roles = HashMap::new();
        let out = parse("a _`Hot Spot` here", &Ctx { default_role: None, roles: &roles });
        assert!(matches!(&out.nodes[1], Inline::InlineTarget { id, .. } if id == "hot-spot"));
        assert_eq!(out.targets, vec![("hot spot".into(), "#hot-spot".into())]);
    }
}
