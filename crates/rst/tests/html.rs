use docview_rst::{Options, render};

fn html(src: &str) -> (String, Vec<docview_rst::Diagnostic>) {
    let r = render(src, &Options::default());
    (r.html, r.diagnostics)
}

#[test]
fn renders_sections_paragraphs_and_spanned_table() {
    let src = "\
========
Document
========

Intro <with> & text.

Results
-------

+--------+--------+
| Signal | Width  |
+========+========+
| clk    | 1      |
+--------+--------+
| both columns    |
+-----------------+
";
    let (html, diags) = html(src);
    assert!(diags.is_empty(), "{diags:?}");
    // A lone top-level section is promoted to the document title.
    assert!(html.starts_with("<h1 class=\"title\" id=\"document\">Document</h1>"), "{html}");
    assert!(html.contains("<p data-line=\"5\">Intro &lt;with&gt; &amp; text.</p>"));
    assert!(html.contains("<section id=\"results\" data-line=\"7\">\n<h2>Results</h2>"));
    assert!(html.contains("<thead>\n<tr><th>Signal</th><th>Width</th></tr>"), "{html}");
    assert!(html.contains("<td colspan=\"2\">both columns</td>"), "{html}");
}

#[test]
fn malformed_table_falls_back_to_literal() {
    let (html, diags) = html("+---+---+\n| a | b\n+---+---+\n");
    assert_eq!(diags.len(), 1);
    assert!(html.contains("vw-unsupported"));
    assert!(html.contains("| a | b"));
}

#[test]
fn never_panics_on_odd_input() {
    for src in ["", "\n\n", "=", "==\n==\n==", "+", "+-+", "+-+\n", "a\n=\n\n  x\n", "\u{feff}T\n=\n", "+=+\n| |\n+=+\n", "..", ".. |x|", "`", "``", "*", ":a:", "[1]_", "|", "__", "- \n", "1.\n", "::", ".. image::", "=====  =====\n"] {
        let _ = html(src);
    }
}
