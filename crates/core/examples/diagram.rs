//! `cargo run -p docview-core --example diagram KIND FILE` — prints the SVG
//! for diagram kinds rendered in Rust (svgbob, ditaa, pikchr).
fn main() {
    let mut args = std::env::args().skip(1);
    let (kind, path) = (args.next().expect("KIND"), args.next().expect("FILE"));
    let src = std::fs::read_to_string(path).expect("read");
    match docview_core::diagrams::render(&kind, &src) {
        Some(Ok(svg)) => print!("{svg}"),
        Some(Err(e)) => {
            eprintln!("error: {e}");
            std::process::exit(1)
        }
        None => {
            eprintln!("{kind} is not rendered in Rust");
            std::process::exit(2)
        }
    }
}
