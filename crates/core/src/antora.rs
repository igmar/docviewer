//! Best-effort Antora resource IDs, for documents inside an Antora content
//! tree (`<component>/modules/<module>/{pages,partials,examples,images,attachments}`).
//!
//! * Includes and images: `partial$snippet.adoc`, `ROOT:example$code.rs`,
//!   `comp:mod:image$x.png` (also prefixed with `version@`).
//! * Xrefs: `page.adoc` (relative to the module's pages), `mod:page.adoc`,
//!   `comp:mod:page.adoc`, `comp::page.adoc` (module ROOT).
//!
//! Another component is looked for in a sibling directory with the
//! component's name: Antora maps names to directories through its playbook,
//! which a single-file viewer doesn't have.

use std::path::{Path, PathBuf};

const FAMILIES: &[(&str, &str)] =
    &[("page", "pages"), ("partial", "partials"), ("example", "examples"), ("image", "images"), ("attachment", "attachments")];

/// Where a directory sits in an Antora tree.
#[derive(Debug, PartialEq)]
struct Place {
    /// Segments up to (not including) `modules`: the component root.
    component_root: Vec<String>,
    module: String,
}

fn place(dir: &[&str]) -> Option<Place> {
    let k = (0..dir.len().saturating_sub(2))
        .rev()
        .find(|&k| dir[k] == "modules" && FAMILIES.iter().any(|(_, d)| *d == dir[k + 2]))?;
    Some(Place { component_root: dir[..k].iter().map(|s| s.to_string()).collect(), module: dir[k + 1].to_string() })
}

/// `[version@][component:][module:][family$]path` → (component, module, family dir, path).
fn parse_id(id: &str, default_family: &str) -> Option<(Option<String>, Option<String>, &'static str, String)> {
    let id = match id.split_once('@') {
        Some((v, rest)) if !v.contains([':', '$', '/']) => rest,
        _ => id,
    };
    let (coords, family, path) = match id.split_once('$') {
        Some((head, path)) => {
            let (coords, fam) = head.rsplit_once(':').map_or(("", head), |(c, f)| (c, f));
            (coords, fam, path)
        }
        None => match id.rsplit_once(':') {
            Some((c, p)) => (c, default_family, p),
            None => ("", default_family, id),
        },
    };
    let dir = FAMILIES.iter().find(|(f, _)| *f == family)?.1;
    let parts: Vec<&str> = if coords.is_empty() { vec![] } else { coords.split(':').collect() };
    let (component, module) = match parts.as_slice() {
        [] => (None, None),
        [m] => (None, Some(m.to_string())),
        [c, m] => (Some(c.to_string()), Some(if m.is_empty() { "ROOT".to_string() } else { m.to_string() })),
        _ => return None,
    };
    if path.is_empty() {
        return None;
    }
    Some((component, module, dir, path.to_string()))
}

fn target(place: &Place, component: Option<String>, module: Option<String>, family_dir: &str, path: &str) -> Vec<String> {
    let mut out = place.component_root.clone();
    if let Some(c) = component {
        out.pop();
        out.push(c);
    }
    out.push("modules".into());
    out.push(module.unwrap_or_else(|| place.module.clone()));
    out.push(family_dir.into());
    out.extend(path.split('/').filter(|s| !s.is_empty()).map(String::from));
    out
}

/// A `/`-separated path (relative to the document root, as `doc://` sees
/// it) whose segments contain a resource ID, e.g.
/// `docs/modules/ROOT/pages/partial$intro.adoc` → `docs/modules/ROOT/partials/intro.adoc`.
/// None when there is no ID or no Antora tree around it.
pub fn resolve_resource_path(rel: &str) -> Option<String> {
    let segs: Vec<&str> = rel.split('/').collect();
    let i = segs.iter().position(|s| s.contains('$'))?;
    let place = place(&segs[..i])?;
    let id = segs[i..].join("/");
    let (component, module, dir, path) = parse_id(&id, "page")?;
    Some(target(&place, component, module, dir, &path).join("/"))
}

/// An xref target from a page in an Antora tree, without its fragment:
/// `mod:page.adoc`, `comp:mod:page.adoc`, `page$sub/x.adoc`, or a plain
/// `sub/page.adoc` (relative to the module's pages, as in Antora).
/// None when `doc` isn't in an Antora tree or the target isn't an ID.
pub fn resolve_xref(doc: &Path, href: &str) -> Option<PathBuf> {
    if href.contains("://") || href.starts_with('/') || href.starts_with('#') || href.starts_with("mailto:") {
        return None;
    }
    let dir = doc.parent()?;
    let segs: Vec<String> = dir.iter().map(|s| s.to_string_lossy().into_owned()).collect();
    let refs: Vec<&str> = segs.iter().map(String::as_str).collect();
    let place = place(&refs)?;
    let (component, module, family_dir, path) = parse_id(href, "page")?;
    Some(target(&place, component, module, family_dir, &path).iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn include_ids() {
        let r = |s: &str| resolve_resource_path(s);
        assert_eq!(r("docs/modules/ROOT/pages/partial$intro.adoc").as_deref(), Some("docs/modules/ROOT/partials/intro.adoc"));
        assert_eq!(r("docs/modules/ROOT/pages/sub/example$code/a.rs").as_deref(), Some("docs/modules/ROOT/examples/code/a.rs"));
        assert_eq!(r("docs/modules/ROOT/pages/admin:partial$x.adoc").as_deref(), Some("docs/modules/admin/partials/x.adoc"));
        assert_eq!(r("c1/modules/ROOT/partials/other:ROOT:image$a.png").as_deref(), Some("other/modules/ROOT/images/a.png"));
        assert_eq!(r("c1/modules/ROOT/pages/2.0@other::partial$p.adoc").as_deref(), Some("other/modules/ROOT/partials/p.adoc"));
        assert_eq!(r("plain/dir/partial$x.adoc"), None);
        assert_eq!(r("docs/modules/ROOT/pages/intro.adoc"), None);
    }

    #[test]
    fn xrefs() {
        let doc = Path::new("/repo/docs/modules/ROOT/pages/guide/start.adoc");
        // Compared as paths: on Windows the result uses `\` separators.
        let x = |h: &str| resolve_xref(doc, h);
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(x("install.adoc"), p("/repo/docs/modules/ROOT/pages/install.adoc"));
        assert_eq!(x("admin:users.adoc"), p("/repo/docs/modules/admin/pages/users.adoc"));
        assert_eq!(x("api:ROOT:index.adoc"), p("/repo/api/modules/ROOT/pages/index.adoc"));
        assert_eq!(x("api::index.adoc"), p("/repo/api/modules/ROOT/pages/index.adoc"));
        assert_eq!(x("1.0@api:ROOT:index.adoc"), p("/repo/api/modules/ROOT/pages/index.adoc"));
        assert_eq!(x("https://example.com/a.adoc"), None);
        assert_eq!(resolve_xref(Path::new("/repo/notes/a.adoc"), "b.adoc"), None);
    }
}
