//! `cargo run -p docview-core --example md2html FILE` — prints sanitized HTML.
fn main() {
    let path = std::env::args().nth(1).expect("usage: md2html FILE");
    print!("{}", docview_core::markdown::render(&std::fs::read_to_string(path).expect("read")));
}
