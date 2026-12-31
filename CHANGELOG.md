# Changelog

## 1.3.1 — 2026-12-31

### Fixed

- **Linux:** the packages register docview for PDF files, so desktops offer it
  in "Open With" and let you make it the default. It doesn't replace the
  current default PDF viewer by itself.

## 1.3.0 — 2026-12-23

### Added

- **PDF files:** open a `.pdf` like any other document. Pages are drawn by
  pdf.js (bundled, offline) as they come into view, at the current zoom, and
  wide pages fit the window. The text is selectable and searchable with find,
  the PDF's bookmarks fill the outline, internal links jump to their place,
  and web links open in the browser as usual. PDF JavaScript and forms never
  run, and nothing is loaded from the network. Export PDF writes a copy of the
  file; Print… prints the pages.
- **PDF figures:** a PDF referenced as an image in AsciiDoc, RST or Markdown
  (`image::figure.pdf[]`, `![](figure.pdf)`) shows its first page, or another
  with `#page=N`.

### Changed

- **Dependencies:** mermaid 13 (labels are always plain SVG text now; the
  diagrams look the same), comrak 1.4, asciidoctor.js 4.4, WaveDrom 3.11,
  highlight.js 11.13, Vega 6.4.3 and smaller updates.

## 1.2.0 — 2026-12-23

### Added

- **Windows (x64):** an NSIS installer (`-setup.exe`) and an MSI, built and
  smoke-tested in CI for every release. Unsigned.
- **Windows:** View → Export PDF… (Ctrl+Shift+E) through WebView2, with the
  same margins as on Linux and macOS, on the paper size of the Windows region
  settings (Letter or A4).
- Local renderers on Windows find programs with the PATHEXT extensions
  (`plantuml` finds `plantuml.exe` or `plantuml.bat`).

## 1.1.0 — 2026-12-11

### Added

- **macOS:** View → Export PDF… (⌘⇧E) now works on macOS too, with the same
  print stylesheet and page margins as on Linux.

### Fixed

- Export PDF used the system's default ¼-inch page margins instead of the
  intended 18/16/20 mm; both platforms now use the latter.

## 1.0.1 — 2026-12-11

### Fixed

- **macOS:** docview crashed when a document started it, for example a file
  dropped on the Dock icon, or opened with "Open With" or a double-click,
  while docview wasn't running. The document now opens.

## 1.0.0 — 2026-12-08

First release: a read-only desktop viewer for AsciiDoc, reStructuredText and
Markdown that works fully offline and treats documents as untrusted.

### Formats

- **AsciiDoc** (asciidoctor.js): includes, images, math, syntax highlighting,
  callouts, source line numbers and highlighted lines, Font Awesome icons,
  `[tabs]`, local video and audio, Antora resource IDs and cross-references,
  asciidoctor-bibtex citations.
- **reStructuredText** (own parser): docutils plus the common Sphinx
  directives and roles; numbered figures, tables, code blocks and equations
  (`:numref:`, `:eq:`); code line numbers and emphasis; sphinx-design,
  sphinx-tabs, `hlist`, video embeds; sphinxcontrib-bibtex through `conf.py`.
- **Markdown**: GitHub parity (alerts, math, emoji, `<picture>` light/dark
  images, centred headers, front matter, maps, STL models) and the common
  dialects (Obsidian callouts and wiki links, MkDocs admonitions and tabs,
  Docusaurus/VuePress containers, `==mark==`, abbreviations, `[TOC]`).

### Diagrams

WaveDrom, Mermaid, Graphviz, svgbob, ditaa (approximated), pikchr, Vega,
Vega-Lite, bytefield, nomnoml, GeoJSON/TopoJSON maps, STL models, draw.io
(the official viewer and icon libraries, bundled) and Excalidraw, all offline.
PlantUML, D2, exact ditaa, gnuplot, blockdiag and others through local
programs, opt-in under Edit → External Renderers.

### App

Open, recent files, reload and live reload on save, outline sidebar,
light/dark themes, zoom, find in document, link routing, printing and
Export PDF (Linux), About box with all third-party licences.

### Packages

- Linux: `.deb`, `.rpm` and AppImage (x86_64).
- Fedora 44 and later: a native RPM built from `packaging/rpm/docview.spec`,
  plus its source RPM.
- macOS (Apple Silicon): a `.dmg`, **unsigned and not notarised**. macOS blocks
  it on first open: right-click the app → Open, or allow it under System
  Settings → Privacy & Security. Export PDF is not available on macOS yet.
