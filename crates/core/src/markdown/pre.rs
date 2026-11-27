//! Line-based rewrites applied before comrak parses the document, for
//! dialect syntax comrak doesn't know. Each rewrite keeps the line count
//! where it can, so source positions (used for scroll sync) stay right.
//!
//! * MkDocs admonitions (`!!! note "Title"`, `??? note`, `???+ note`) become
//!   Obsidian-style callouts (`> [!note]- Title`), which comrak parses.
//! * MkDocs content tabs (`=== "Tab"`) become `:::vw-tab Tab` directives;
//!   the AST pass groups adjacent tabs.
//! * Abbreviation definitions (`*[HTML]: HyperText Markup Language`) are
//!   removed and returned, to be applied to the text.
//!
//! Fenced code is left alone.

pub struct Pre {
    pub text: String,
    /// (abbreviation, expansion)
    pub abbreviations: Vec<(String, String)>,
}

pub fn preprocess(src: &str) -> Pre {
    let mut abbreviations = Vec::new();
    let lines: Vec<&str> = src.split('\n').collect();
    let out = rewrite(&lines, &mut abbreviations);
    Pre { text: out.join("\n"), abbreviations }
}

/// An opening code fence: up to three spaces, then three or more ` or ~.
fn fence(line: &str) -> Option<(char, usize)> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|&x| x == c).count();
    (n >= 3).then_some((c, n))
}

fn indent(line: &str) -> usize {
    line.chars().take_while(|&c| c == ' ').count()
}

fn rewrite(lines: &[&str], abbr: &mut Vec<(String, String)>) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    let mut in_fence: Option<(char, usize)> = None;
    while i < lines.len() {
        let line = lines[i];
        if let Some((c, n)) = in_fence {
            if fence(line).is_some_and(|(c2, n2)| c2 == c && n2 >= n) && line.trim().chars().all(|x| x == c) {
                in_fence = None;
            }
            out.push(line.to_string());
            i += 1;
            continue;
        }
        if let Some(f) = fence(line) {
            in_fence = Some(f);
            out.push(line.to_string());
            i += 1;
            continue;
        }
        if let Some((name, expansion)) = abbreviation(line) {
            abbr.push((name, expansion));
            out.push(String::new());
            i += 1;
            continue;
        }
        if let Some(adm) = admonition(line) {
            let (body, end) = block_body(lines, i + 1, adm.indent + 4);
            let pad = " ".repeat(adm.indent);
            let marker = match adm.fold {
                Fold::None => "",
                Fold::Collapsed => "-",
                Fold::Expanded => "+",
            };
            let title = adm.title.map(|t| format!(" {t}")).unwrap_or_default();
            out.push(format!("{pad}> [!{}]{marker}{title}", adm.kind));
            let inner = rewrite(&body, abbr);
            let trailing = trailing_blanks(&inner);
            for (n, l) in inner.iter().enumerate() {
                if n >= inner.len() - trailing {
                    out.push(l.clone()); // blank lines after the block end it
                } else if l.is_empty() {
                    out.push(format!("{pad}>"));
                } else {
                    out.push(format!("{pad}> {l}"));
                }
            }
            i = end;
            continue;
        }
        if let Some((ind, title)) = content_tab(line) {
            let (body, end) = block_body(lines, i + 1, ind + 4);
            let inner = rewrite(&body, abbr);
            let pad = " ".repeat(ind);
            // A fence longer than any directive fence inside the tab.
            let colons = ":".repeat(inner.iter().map(|l| directive_len(l)).max().unwrap_or(0).max(3) + 1);
            out.push(format!("{pad}{colons}vw-tab {title}"));
            let trailing = trailing_blanks(&inner);
            let content = &inner[..inner.len() - trailing];
            out.extend(content.iter().map(|l| if l.is_empty() { String::new() } else { format!("{pad}{l}") }));
            // Close on the first trailing blank line when there is one (keeps
            // the line count); otherwise add a line.
            out.push(format!("{pad}{colons}"));
            out.extend(inner[inner.len() - trailing..].iter().skip(1).cloned());
            i = end;
            continue;
        }
        out.push(line.to_string());
        i += 1;
    }
    out
}

fn trailing_blanks(lines: &[String]) -> usize {
    lines.iter().rev().take_while(|l| l.trim().is_empty()).count()
}

fn directive_len(line: &str) -> usize {
    let t = line.trim_start();
    let n = t.chars().take_while(|&c| c == ':').count();
    if n >= 3 { n } else { 0 }
}

/// Lines indented by at least `min` (or blank), dedented by `min`, from
/// `start`. Returns them (trailing blank lines included) and the index of
/// the first line after the block.
fn block_body<'a>(lines: &[&'a str], start: usize, min: usize) -> (Vec<&'a str>, usize) {
    let mut end = start;
    while end < lines.len() && (lines[end].trim().is_empty() || indent(lines[end]) >= min) {
        end += 1;
    }
    let body = lines[start..end].iter().map(|l| if l.len() >= min && indent(l) >= min { &l[min..] } else { "" }).collect();
    (body, end)
}

enum Fold {
    None,
    Collapsed,
    Expanded,
}

struct Admonition {
    indent: usize,
    kind: String,
    title: Option<String>,
    fold: Fold,
}

/// `!!! type "Title"`, `??? type`, `???+ type` (plus modifiers such as
/// `inline end`, which are ignored).
fn admonition(line: &str) -> Option<Admonition> {
    let ind = indent(line);
    let t = &line[ind..];
    let (fold, rest) = if let Some(r) = t.strip_prefix("!!! ") {
        (Fold::None, r)
    } else if let Some(r) = t.strip_prefix("???+ ") {
        (Fold::Expanded, r)
    } else {
        (Fold::Collapsed, t.strip_prefix("??? ")?)
    };
    let rest = rest.trim();
    let (head, title) = match rest.find('"') {
        Some(q) => {
            let close = rest[q + 1..].rfind('"').map(|c| q + 1 + c)?;
            (&rest[..q], Some(rest[q + 1..close].to_string()))
        }
        None => (rest, None),
    };
    let kind = head.split_whitespace().next()?.to_ascii_lowercase();
    if !kind.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    // `!!! note ""` hides the title; show the type instead.
    let title = title.filter(|t| !t.trim().is_empty());
    Some(Admonition { indent: ind, kind, title, fold })
}

/// `=== "Tab title"` (also `===! ` and `===+ `, which select a tab).
fn content_tab(line: &str) -> Option<(usize, String)> {
    let ind = indent(line);
    let t = line[ind..].strip_prefix("===")?;
    let t = t.strip_prefix(['!', '+']).unwrap_or(t);
    let t = t.strip_prefix(' ')?.trim();
    let title = t.strip_prefix('"')?.strip_suffix('"')?;
    Some((ind, title.to_string()))
}

/// `*[HTML]: HyperText Markup Language`
fn abbreviation(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("*[")?;
    let close = rest.find("]:")?;
    let name = rest[..close].trim();
    let expansion = rest[close + 2..].trim();
    (!name.is_empty() && !name.contains(']')).then(|| (name.to_string(), expansion.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mkdocs_admonitions_become_callouts() {
        let p = preprocess("!!! note \"Read me\"\n    Body *here*.\n\n    More.\n\nAfter\n");
        assert_eq!(p.text, "> [!note] Read me\n> Body *here*.\n>\n> More.\n\nAfter\n");
        let p = preprocess("??? tip\n    x\n???+ warning\n    y\n");
        assert_eq!(p.text, "> [!tip]-\n> x\n> [!warning]+\n> y\n");
    }

    #[test]
    fn nested_admonitions() {
        let p = preprocess("!!! note\n    !!! tip\n        inner\n");
        assert_eq!(p.text, "> [!note]\n> > [!tip]\n> > inner\n");
    }

    #[test]
    fn content_tabs_become_directives() {
        let p = preprocess("=== \"A\"\n\n    one\n\n=== \"B\"\n\n    two\n\nend\n");
        assert_eq!(p.text, "::::vw-tab A\n\none\n::::\n::::vw-tab B\n\ntwo\n::::\nend\n");
        assert_eq!(p.text.lines().count(), "=== \"A\"\n\n    one\n\n=== \"B\"\n\n    two\n\nend\n".lines().count());
    }

    #[test]
    fn fenced_code_is_untouched() {
        let src = "```\n!!! note\n    x\n*[A]: b\n```\n";
        assert_eq!(preprocess(src).text, src);
    }

    #[test]
    fn abbreviations_are_collected() {
        let p = preprocess("HTML rocks\n\n*[HTML]: HyperText Markup Language\n");
        assert_eq!(p.text, "HTML rocks\n\n\n");
        assert_eq!(p.abbreviations, vec![("HTML".into(), "HyperText Markup Language".into())]);
    }
}
