//! `cargo run -p docview-rst --example rst2html FILE` — prints HTML and diagnostics.
fn main() {
    let path = std::env::args().nth(1).expect("usage: rst2html FILE");
    let src = std::fs::read_to_string(&path).expect("read");
    let (html, diags) = docview_rst::render(&src);
    print!("{html}");
    for d in diags {
        eprintln!("{path}:{}: {:?}: {}", d.line, d.severity, d.message);
    }
}
