//! Diagram kinds rendered in Rust (the rest are rendered by JS in the
//! frontend; see ui/src/diagrams/registry.ts).

/// Sources larger than this are refused.
const MAX_SOURCE: usize = 1024 * 1024;

/// Kinds this module renders.
pub const KINDS: &[&str] = &["svgbob", "ditaa", "pikchr"];

/// Render `source` as `kind` to an SVG document. `None` if `kind` is not
/// rendered in Rust.
pub fn render(kind: &str, source: &str) -> Option<Result<String, String>> {
    if !KINDS.contains(&kind) {
        return None;
    }
    if source.len() > MAX_SOURCE {
        return Some(Err(format!("diagram source is larger than {} KiB", MAX_SOURCE >> 10)));
    }
    Some(match kind {
        // ditaa uses the same ASCII-art conventions closely enough that
        // svgbob is a reasonable offline stand-in (the frontend labels it).
        "svgbob" | "ditaa" => Ok(svgbob::to_svg(source)),
        "pikchr" => {
            let mut flags = pikchr::PikchrFlags::default();
            flags.generate_plain_errors();
            pikchr::Pikchr::render(source, None, flags).map(|p| with_size(p.rendered()))
        }
        _ => unreachable!(),
    })
}

/// pikchr emits only a viewBox; give the SVG an intrinsic size so it lays
/// out at natural size when shown as an image.
fn with_size(svg: &str) -> String {
    let Some(vb_start) = svg.find("viewBox=\"") else { return svg.to_string() };
    let rest = &svg[vb_start + 9..];
    let Some(end) = rest.find('"') else { return svg.to_string() };
    let nums: Vec<f64> = rest[..end].split_whitespace().filter_map(|n| n.parse().ok()).collect();
    if nums.len() != 4 || svg[..vb_start].contains(" width=") {
        return svg.to_string();
    }
    let (w, h) = (nums[2].ceil(), nums[3].ceil());
    svg.replacen("<svg ", &format!("<svg width=\"{w}\" height=\"{h}\" "), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svgbob_renders_ascii_art() {
        let svg = render("svgbob", ".---.\n| A |--->\n'---'\n").unwrap().unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("</svg>"), "{svg}");
        assert!(svg.contains(">A<"), "text kept: {svg}");
    }

    #[test]
    fn pikchr_renders_with_intrinsic_size() {
        let svg = render("pikchr", "box \"CPU\"; arrow; box \"VDP\"").unwrap().unwrap();
        assert!(svg.starts_with("<svg width=\""), "{svg}");
        assert!(svg.contains("CPU") && svg.contains("VDP"));
    }

    #[test]
    fn pikchr_errors_are_reported() {
        let err = render("pikchr", "box \"unterminated").unwrap().unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn other_kinds_are_not_ours() {
        assert!(render("mermaid", "graph TD; A-->B").is_none());
    }

    #[test]
    fn huge_sources_are_refused() {
        assert!(render("svgbob", &"-".repeat(MAX_SOURCE + 1)).unwrap().is_err());
    }
}
