//! `doc://` serves files referenced by the current document (images for
//! now), resolved against the document's directory and confined to its root.
//!
//! The frontend builds URLs with `convertFileSrc(reference, 'doc')`, so the
//! URL path is the reference exactly as written in the document,
//! percent-encoded once more.

use crate::AppState;
use docview_core::sandbox;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, Runtime};

/// Only these are served: the view only needs images, and an allowlist keeps
/// the protocol from becoming a general file reader.
fn mime(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        _ => return None,
    })
}

pub fn serve<R: Runtime>(app: &AppHandle<R>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    match resolve(app, request) {
        Ok((body, mime)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime)
            .header(header::CACHE_CONTROL, "no-cache")
            .body(body)
            .unwrap(),
        Err((status, message)) => {
            eprintln!("doc:// {}: {message}", request.uri());
            Response::builder().status(status).body(Vec::new()).unwrap()
        }
    }
}

fn resolve<R: Runtime>(app: &AppHandle<R>, request: &Request<Vec<u8>>) -> Result<(Vec<u8>, &'static str), (StatusCode, String)> {
    let (root, dir) = {
        let state = app.state::<AppState>();
        let current = state.current.lock().unwrap();
        let cur = current.as_ref().ok_or((StatusCode::NOT_FOUND, "no document open".into()))?;
        (cur.root.clone(), cur.path.parent().map(|p| p.to_path_buf()).unwrap_or_default())
    };
    // One level of encoding was added by convertFileSrc; the reference's own
    // encoding (e.g. `a%20b.png`) is undone by the sandbox resolver.
    let encoded = request.uri().path().trim_start_matches('/');
    let reference = sandbox::percent_decode(encoded);
    let path = sandbox::resolve_in_root(&root, &dir, &reference).map_err(|e| {
        let status = match e {
            sandbox::SandboxError::OutsideRoot(_) | sandbox::SandboxError::NotAPath(_) => StatusCode::FORBIDDEN,
            _ => StatusCode::NOT_FOUND,
        };
        (status, e.to_string())
    })?;
    let mime = mime(&path).ok_or((StatusCode::FORBIDDEN, format!("not an image type: {}", path.display())))?;
    let body = std::fs::read(&path).map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    Ok((body, mime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_exactly_one_level() {
        assert_eq!(sandbox::percent_decode("img%2Fa%2520b.png"), "img/a%20b.png");
    }

    #[test]
    fn only_images_are_served() {
        assert_eq!(mime(std::path::Path::new("a.SVG")), Some("image/svg+xml"));
        assert_eq!(mime(std::path::Path::new("a.adoc")), None);
        assert_eq!(mime(std::path::Path::new("id_rsa")), None);
    }
}
