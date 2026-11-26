use docview_rst::render;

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
    let (html, diags) = render(src);
    assert!(diags.is_empty(), "{diags:?}");
    assert!(html.contains("<section id=\"document\" data-line=\"1\">\n<h1>Document</h1>"));
    assert!(html.contains("<p data-line=\"5\">Intro &lt;with&gt; &amp; text.</p>"));
    assert!(html.contains("<section id=\"results\" data-line=\"7\">\n<h2>Results</h2>"));
    assert!(html.contains("<thead>\n<tr><th><p data-line=\"11\">Signal</p>\n</th>"));
    assert!(html.contains("<td colspan=\"2\"><p data-line=\"15\">both columns</p>\n</td>"));
}

#[test]
fn malformed_table_falls_back_to_literal() {
    let (html, diags) = render("+---+---+\n| a | b\n+---+---+\n");
    assert_eq!(diags.len(), 1);
    assert!(html.contains("vw-unsupported"));
    assert!(html.contains("| a | b"));
}

#[test]
fn never_panics_on_odd_input() {
    for src in ["", "\n\n", "=", "==\n==\n==", "+", "+-+", "+-+\n", "a\n=\n\n  x\n", "\u{feff}T\n=\n", "+=+\n| |\n+=+\n"] {
        let _ = render(src);
    }
}
