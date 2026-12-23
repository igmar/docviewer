//! `doc://` serves files referenced by the current document: images, local
//! video and audio (played from a blob: URL by the page: WebKitGTK's media
//! player can't load custom schemes), and
//! text for AsciiDoc `include::` (fetched by asciidoctor.js in the worker).
//!
//! The URL path is the file's path relative to the document root (see
//! `docview_core::sandbox`), so ordinary URL resolution of `../x` can never
//! climb above the root; the resolver re-checks anyway, including symlinks.

use crate::AppState;
use docview_core::sandbox;
use tauri::http::{Method, Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager};

/// Includes and images larger than this are refused.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

fn image_mime(path: &std::path::Path) -> Option<&'static str> {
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

/// Video, audio and PDF files (served whole, not watched as includes)
/// larger than this are refused.
const MEDIA_MAX: u64 = 256 * 1024 * 1024;

fn media_mime(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        // A PDF document, or a PDF figure in one: read by pdf.js.
        "pdf" => "application/pdf",
        _ => return None,
    })
}

type Failure = (StatusCode, String);

pub fn serve(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let builder = Response::builder()
        // The worker fetches includes cross-origin (tauri:// -> doc://).
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store");
    if request.method() != Method::GET {
        return builder.status(StatusCode::METHOD_NOT_ALLOWED).body(Vec::new()).unwrap();
    }
    let result = resolve_path(app, request).and_then(|path| match media_mime(&path) {
        Some(mime) => media(&path).map(|body| (body, mime)),
        None => file(app, &path),
    });
    match result {
        Ok((body, mime)) => builder.status(StatusCode::OK).header(header::CONTENT_TYPE, mime).body(body).unwrap(),
        Err((status, message)) => {
            eprintln!("doc:// {}: {message}", request.uri());
            builder.status(status).body(Vec::new()).unwrap()
        }
    }
}

fn media(path: &std::path::Path) -> Result<Vec<u8>, Failure> {
    let len = std::fs::metadata(path).map(|m| m.len()).map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    if len > MEDIA_MAX {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, format!("{} is larger than {} MiB", path.display(), MEDIA_MAX >> 20)));
    }
    std::fs::read(path).map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))
}

fn resolve_path(app: &AppHandle, request: &Request<Vec<u8>>) -> Result<std::path::PathBuf, Failure> {
    let state = app.state::<AppState>();
    let root = {
        let current = state.current.lock().unwrap();
        current.as_ref().ok_or((StatusCode::NOT_FOUND, "no document open".to_string()))?.root.clone()
    };
    let rel = sandbox::percent_decode(request.uri().path().trim_start_matches('/'));
    // Antora resource IDs in include and image targets (`partial$x.adoc`).
    let rel = docview_core::antora::resolve_resource_path(&rel).unwrap_or(rel);
    let path = sandbox::resolve_root_relative(&root, &rel).map_err(|e| {
        let status = match e {
            sandbox::SandboxError::OutsideRoot(_) | sandbox::SandboxError::NotAPath(_) => StatusCode::FORBIDDEN,
            _ => StatusCode::NOT_FOUND,
        };
        (status, e.to_string())
    })?;
    Ok(path)
}

/// An image, or a text dependency (include) read whole.
fn file(app: &AppHandle, path: &std::path::Path) -> Result<(Vec<u8>, &'static str), Failure> {
    let state = app.state::<AppState>();
    let path = path.to_path_buf();
    let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if len > MAX_BYTES {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, format!("{} is larger than {} MiB", path.display(), MAX_BYTES >> 20)));
    }
    let body = std::fs::read(&path).map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    let mime = match image_mime(&path) {
        Some(m) => m,
        None => {
            // A text dependency (include): watch it for live reload.
            if let Some(cur) = state.current.lock().unwrap().as_mut() {
                cur.deps.insert(path.clone());
            }
            "text/plain; charset=utf-8"
        }
    };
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
    fn media_types_by_extension() {
        assert_eq!(media_mime(std::path::Path::new("clip.MP4")), Some("video/mp4"));
        assert_eq!(media_mime(std::path::Path::new("notes.txt")), None);
        assert_eq!(media_mime(std::path::Path::new("Manual.PDF")), Some("application/pdf"));
    }

    #[test]
    fn image_types_by_extension() {
        assert_eq!(image_mime(std::path::Path::new("a.SVG")), Some("image/svg+xml"));
        assert_eq!(image_mime(std::path::Path::new("chapter.adoc")), None);
    }
}
