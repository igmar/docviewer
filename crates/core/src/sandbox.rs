//! Which files a document may pull in (images, includes), and how links
//! from a document resolve to files.
//!
//! A document's *root* is the nearest enclosing git work tree, or the
//! document's own directory when it is not in one. Embedded resources must
//! resolve (after following symlinks) to a regular file inside the root.

use std::fmt;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    /// Empty, or a URL with a scheme (`http:`, `file:`, ...).
    NotAPath(String),
    NotFound(PathBuf),
    NotAFile(PathBuf),
    OutsideRoot(PathBuf),
}

impl fmt::Display for SandboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAPath(r) => write!(f, "not a local path: {r}"),
            Self::NotFound(p) => write!(f, "not found: {}", p.display()),
            Self::NotAFile(p) => write!(f, "not a regular file: {}", p.display()),
            Self::OutsideRoot(p) => write!(f, "outside the document root: {}", p.display()),
        }
    }
}

impl std::error::Error for SandboxError {}

/// The root directory for `doc`: nearest ancestor with a `.git` entry, else
/// the document's directory. `doc` should be absolute.
pub fn document_root(doc: &Path) -> PathBuf {
    let dir = doc.parent().unwrap_or(Path::new("/"));
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    dir.ancestors()
        .find(|a| a.join(".git").exists())
        .unwrap_or(&dir)
        .to_path_buf()
}

/// Turn a reference as written in a document (`img/a%20b.png?x#y`) into a
/// relative or absolute path: drops query/fragment, percent-decodes, and
/// rejects URLs with a scheme. Windows drive paths (`C:\x`) are paths.
pub fn reference_to_path(reference: &str) -> Result<PathBuf, SandboxError> {
    let r = reference.split(['#', '?']).next().unwrap_or("");
    if r.is_empty() {
        return Err(SandboxError::NotAPath(reference.into()));
    }
    if let Some((scheme, _)) = r.split_once(':') {
        let is_drive = scheme.len() == 1 && scheme.chars().all(|c| c.is_ascii_alphabetic());
        if !is_drive && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) {
            return Err(SandboxError::NotAPath(reference.into()));
        }
    }
    Ok(PathBuf::from(percent_decode(r)))
}

/// Resolve `reference` against `base_dir` and require the result to be an
/// existing regular file inside `root`.
pub fn resolve_in_root(root: &Path, base_dir: &Path, reference: &str) -> Result<PathBuf, SandboxError> {
    let path = resolve(base_dir, reference)?;
    let root = root.canonicalize().map_err(|_| SandboxError::NotFound(root.to_path_buf()))?;
    if !path.starts_with(&root) {
        return Err(SandboxError::OutsideRoot(path));
    }
    Ok(path)
}

/// Resolve `reference` against `base_dir` to an existing regular file,
/// following symlinks. No root restriction: used for links the user clicks.
pub fn resolve(base_dir: &Path, reference: &str) -> Result<PathBuf, SandboxError> {
    let rel = reference_to_path(reference)?;
    let joined = normalize(&base_dir.join(rel));
    let path = joined.canonicalize().map_err(|_| SandboxError::NotFound(joined.clone()))?;
    if !path.is_file() {
        return Err(SandboxError::NotAFile(path));
    }
    Ok(path)
}

/// Resolve a path relative to `root` (as used in `doc://` URLs) to an
/// existing regular file inside `root`. Absolute paths, drive prefixes and
/// anything that escapes the root (including via symlinks) are refused.
pub fn resolve_root_relative(root: &Path, rel: &str) -> Result<PathBuf, SandboxError> {
    let rel_path = Path::new(rel);
    if rel.is_empty() || rel.contains('\0') || rel_path.is_absolute()
        || rel_path.components().any(|c| matches!(c, Component::Prefix(_) | Component::RootDir))
    {
        return Err(SandboxError::NotAPath(rel.into()));
    }
    let root = root.canonicalize().map_err(|_| SandboxError::NotFound(root.to_path_buf()))?;
    let joined = normalize(&root.join(rel_path));
    let path = joined.canonicalize().map_err(|_| SandboxError::NotFound(joined.clone()))?;
    if !path.starts_with(&root) {
        return Err(SandboxError::OutsideRoot(path));
    }
    if !path.is_file() {
        return Err(SandboxError::NotAFile(path));
    }
    Ok(path)
}

/// The document's directory relative to `root`, as `/`-separated, URL-encoded
/// segments with a trailing `/` (empty when the document is in the root).
pub fn url_base(root: &Path, doc: &Path) -> String {
    let dir = doc.parent().map(|d| d.canonicalize().unwrap_or_else(|_| d.to_path_buf()));
    let Some(rel) = dir.as_deref().and_then(|d| d.strip_prefix(root).ok()) else { return String::new() };
    rel.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(format!("{}/", url_encode(&s.to_string_lossy()))),
            _ => None,
        })
        .collect()
}

/// Percent-encode everything except RFC 3986 unreserved characters.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Lexically fold `.` and `..` so error messages show a sensible path even
/// when the file does not exist (canonicalize needs it to exist).
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Decode `%XX` escapes once; invalid escapes are kept as-is.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(hi << 4 | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tree() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        fs::create_dir_all(r.join("repo/.git")).unwrap();
        fs::create_dir_all(r.join("repo/doc/img")).unwrap();
        fs::write(r.join("repo/doc/a.md"), "x").unwrap();
        fs::write(r.join("repo/doc/img/a b.png"), "x").unwrap();
        fs::write(r.join("repo/logo.svg"), "x").unwrap();
        fs::write(r.join("secret.txt"), "x").unwrap();
        t
    }

    #[test]
    fn root_is_git_work_tree() {
        let t = tree();
        let root = document_root(&t.path().join("repo/doc/a.md"));
        assert_eq!(root, t.path().join("repo").canonicalize().unwrap());
    }

    #[test]
    fn root_falls_back_to_document_dir() {
        let t = tree();
        let root = document_root(&t.path().join("secret.txt"));
        assert_eq!(root, t.path().canonicalize().unwrap());
    }

    #[test]
    fn resolves_relative_encoded_and_parent_paths_inside_root() {
        let t = tree();
        let root = t.path().join("repo");
        let base = t.path().join("repo/doc");
        assert!(resolve_in_root(&root, &base, "img/a%20b.png#frag").is_ok());
        assert!(resolve_in_root(&root, &base, "../logo.svg?v=2").is_ok());
    }

    #[test]
    fn refuses_escape_urls_dirs_and_missing() {
        let t = tree();
        let root = t.path().join("repo");
        let base = t.path().join("repo/doc");
        let abs = t.path().join("secret.txt");
        assert!(matches!(resolve_in_root(&root, &base, "../../secret.txt"), Err(SandboxError::OutsideRoot(_))));
        assert!(matches!(
            resolve_in_root(&root, &base, abs.to_str().unwrap()),
            Err(SandboxError::OutsideRoot(_))
        ));
        assert!(matches!(resolve_in_root(&root, &base, "https://x/y.png"), Err(SandboxError::NotAPath(_))));
        assert!(matches!(resolve_in_root(&root, &base, "file:///etc/passwd"), Err(SandboxError::NotAPath(_))));
        assert!(matches!(resolve_in_root(&root, &base, "img"), Err(SandboxError::NotAFile(_))));
        assert!(matches!(resolve_in_root(&root, &base, "nope.png"), Err(SandboxError::NotFound(_))));
        assert!(matches!(resolve_in_root(&root, &base, "#only-fragment"), Err(SandboxError::NotAPath(_))));
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlink_escaping_root() {
        let t = tree();
        let root = t.path().join("repo");
        std::os::unix::fs::symlink(t.path().join("secret.txt"), root.join("doc/link.txt")).unwrap();
        assert!(matches!(
            resolve_in_root(&root, &root.join("doc"), "link.txt"),
            Err(SandboxError::OutsideRoot(_))
        ));
    }

    #[test]
    fn root_relative_paths() {
        let t = tree();
        let root = t.path().join("repo");
        assert!(resolve_root_relative(&root, "doc/img/a b.png").is_ok());
        assert!(resolve_root_relative(&root, "doc/../logo.svg").is_ok());
        assert!(matches!(resolve_root_relative(&root, "../secret.txt"), Err(SandboxError::OutsideRoot(_)) | Err(SandboxError::NotFound(_))));
        assert!(matches!(resolve_root_relative(&root, "/etc/passwd"), Err(SandboxError::NotAPath(_))));
        assert!(matches!(resolve_root_relative(&root, ""), Err(SandboxError::NotAPath(_))));
        assert!(matches!(resolve_root_relative(&root, "doc"), Err(SandboxError::NotAFile(_))));
    }

    #[test]
    fn url_base_is_encoded_dir_relative_to_root() {
        let t = tree();
        let root = t.path().join("repo").canonicalize().unwrap();
        assert_eq!(url_base(&root, &root.join("doc/a.md")), "doc/");
        assert_eq!(url_base(&root, &root.join("logo.svg")), "");
        std::fs::create_dir_all(root.join("my docs/ä")).unwrap();
        assert_eq!(url_base(&root, &root.join("my docs/ä/x.md")), "my%20docs/%C3%A4/");
    }

    #[test]
    fn windows_drive_paths_are_paths() {
        assert!(reference_to_path(r"C:\docs\a.png").is_ok());
        assert!(reference_to_path("mailto:a@b").is_err());
    }

    #[test]
    fn percent_decoding_is_lenient() {
        assert_eq!(percent_decode("a%20b%zz%"), "a b%zz%");
        assert_eq!(percent_decode("%C3%A9"), "é");
    }
}
