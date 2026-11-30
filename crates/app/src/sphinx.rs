//! Settings read from a Sphinx project's `conf.py` (found next to the
//! document or in a parent folder within the document root). Only plain
//! assignments of literals are understood; the file is never executed.

use serde::Serialize;
use std::path::{Component, Path, PathBuf};

/// sphinxcontrib-bibtex settings.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Bibtex {
    /// `.bib` files, relative to the document's folder, `/`-separated.
    pub files: Vec<String>,
    /// `bibtex_default_style` (pybtex: alpha, plain, unsrt, unsrtalpha).
    pub style: Option<String>,
    /// `bibtex_reference_style` (label, author_year, super).
    pub reference_style: Option<String>,
    /// The conf.py and .bib files, for live reload.
    #[serde(skip)]
    pub dependencies: Vec<PathBuf>,
}

/// The nearest `conf.py` from the document's folder up to `root`.
pub fn find_conf(doc: &Path, root: &Path) -> Option<PathBuf> {
    let mut dir = doc.parent()?;
    loop {
        let conf = dir.join("conf.py");
        if conf.is_file() {
            return Some(conf);
        }
        if dir == root {
            return None;
        }
        dir = dir.parent().filter(|d| d.starts_with(root))?;
    }
}

pub fn bibtex(doc: &Path, root: &Path) -> Option<Bibtex> {
    let conf = find_conf(doc, root)?;
    let text = std::fs::read_to_string(&conf).ok()?;
    let conf_dir = conf.parent()?;
    let doc_dir = doc.parent()?;
    let mut out = Bibtex {
        style: string_value(&text, "bibtex_default_style"),
        reference_style: string_value(&text, "bibtex_reference_style"),
        ..Default::default()
    };
    for f in list_value(&text, "bibtex_bibfiles") {
        let abs = conf_dir.join(&f);
        if abs.is_file() {
            out.files.push(relative(doc_dir, &abs));
            out.dependencies.push(abs);
        }
    }
    out.dependencies.push(conf);
    Some(out)
}

/// `name = 'value'` (or "value").
fn string_value(text: &str, name: &str) -> Option<String> {
    let rest = assignment(text, name)?;
    strings(rest).into_iter().next()
}

/// `name = ['a.bib', "b.bib"]` (possibly over several lines).
fn list_value(text: &str, name: &str) -> Vec<String> {
    let Some(rest) = assignment(text, name) else { return Vec::new() };
    let rest = rest.trim_start();
    let Some(body) = rest.strip_prefix(['[', '(']) else { return Vec::new() };
    let end = body.find([']', ')']).unwrap_or(body.len());
    strings(&body[..end])
}

/// The text after `name =` on a top-level assignment line.
fn assignment<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix(name) {
            let rest = rest.trim_start();
            if let Some(value) = rest.strip_prefix('=').filter(|v| !v.starts_with('=')) {
                let start = offset + line.len() - value.len();
                return Some(&text[start..]);
            }
        }
        offset += line.len();
    }
    None
}

/// Python string literals at the start of `s` (stops at a comment or a
/// line that holds no literal before the list ends).
fn strings(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = s.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        match c {
            '\'' | '"' => {
                let mut v = String::new();
                for (_, d) in chars.by_ref() {
                    if d == c {
                        break;
                    }
                    v.push(d);
                }
                out.push(v);
            }
            '#' => {
                for (_, d) in chars.by_ref() {
                    if d == '\n' {
                        break;
                    }
                }
            }
            '\n' if out.is_empty() => {}
            ' ' | '\t' | ',' | '\n' | '\r' => {}
            _ if out.is_empty() => return out,
            _ => break,
        }
    }
    out
}

/// `to` relative to the folder `from`, `/`-separated (both absolute).
fn relative(from: &Path, to: &Path) -> String {
    let a: Vec<Component> = from.components().collect();
    let b: Vec<Component> = to.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<String> = std::iter::repeat_n("..".to_string(), a.len() - common).collect();
    parts.extend(b[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_literal_settings() {
        let conf = "extensions = ['sphinxcontrib.bibtex']\nbibtex_bibfiles = [\n    'refs.bib',  # main\n    \"more/other.bib\",\n]\nbibtex_default_style = 'unsrt'\n# bibtex_reference_style = 'super'\n";
        assert_eq!(list_value(conf, "bibtex_bibfiles"), vec!["refs.bib", "more/other.bib"]);
        assert_eq!(string_value(conf, "bibtex_default_style").as_deref(), Some("unsrt"));
        assert_eq!(string_value(conf, "bibtex_reference_style"), None);
        assert_eq!(list_value("x = 1\n", "bibtex_bibfiles"), Vec::<String>::new());
    }

    #[test]
    fn relative_paths() {
        assert_eq!(relative(Path::new("/p/docs/guide"), Path::new("/p/docs/refs.bib")), "../refs.bib");
        assert_eq!(relative(Path::new("/p/docs"), Path::new("/p/docs/refs.bib")), "refs.bib");
    }
}
