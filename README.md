# docview

Read-only desktop viewer for AsciiDoc, reStructuredText and Markdown, with
embedded diagrams (WaveDrom first), and for PDF files. Linux, macOS and Windows.
See [viewer-plan.adoc](viewer-plan.adoc) for scope and milestones.

Status: **v1 and v2 complete on Linux** (v2: printing and PDF export, Markdown parity,
AsciiDoc and Sphinx extensions, draw.io / Excalidraw and opt-in local renderers). AsciiDoc with includes, images, math (MathJax), syntax
highlighting, callouts, line numbers and highlighted lines, Font Awesome icons, `[tabs]`,
local video/audio, Antora resource IDs and xrefs, and bibtex citations; reStructuredText via our own parser (docutils plus common
Sphinx directives and roles, numbered figures/tables/equations with `:numref:` / `:eq:`,
code line numbers and emphasis, sphinx-design, sphinx-tabs, sphinxcontrib-bibtex through
`conf.py`, and video embeds); Markdown as GitHub renders it (alerts, math, emoji,
maps, STL models, `<picture>`, centred headers, front matter) plus the common
dialects (Obsidian callouts and wiki links, MkDocs admonitions and tabs,
Docusaurus/VuePress containers, `==mark==`, abbreviations, `[TOC]`). Diagrams in all three formats:
WaveDrom, Mermaid, Graphviz, svgbob, ditaa (approximated), pikchr, Vega, Vega-Lite,
bytefield, nomnoml, draw.io (jgraph's official viewer with its icon libraries, vendored) and
Excalidraw, all offline; `.drawio` and `.excalidraw` files can be used as images. PlantUML, D2,
exact ditaa, gnuplot, blockdiag and others render through local programs once enabled under
Edit → External Renderers… (off by default; run without a shell, in a scratch folder, with a
time limit). PDF files open in the viewer too (pdf.js: pages, selectable text, find, the
PDF's bookmarks as the outline, internal and web links; PDF JavaScript and forms never run),
and a PDF referenced as an image (`image::figure.pdf[]`, `![](figure.pdf#page=2)`) shows that
page. The app has open/recent/reload, live reload on save, an outline sidebar,
light/dark themes, zoom and link routing. Linux is the main target; macOS and Windows builds
are tested in CI for every release, PDF export included.

| Keys | Action |
|------|--------|
| Ctrl+O / Ctrl+R / Ctrl+Q | Open, Reload, Quit |
| Ctrl+P / Ctrl+Shift+E | Print, Export PDF |
| Ctrl+F, F3 / Shift+F3 | Find in document, next / previous |
| Ctrl+B | Toggle the outline |
| Ctrl+= / Ctrl+- / Ctrl+0, Ctrl+wheel | Zoom |
| View → Theme | System / Light / Dark |
| Help → About | Version and third-party licences |

## Layout

| Path | What |
|------|------|
| `crates/core` | Format detection, Markdown (comrak + ammonia), the `doc://` sandbox |
| `crates/rst` | RST parser + HTML writer (pure Rust, no GUI deps; includes via a `Resolver`) |
| `crates/app` | Tauri v2 shell: menu, open/recent, live reload, `doc://` protocol, link routing |
| `ui/` | TypeScript + Vite frontend: asciidoctor.js worker, diagrams, outline, view settings |
| `tests/corpus` | Sample documents per feature |

## Install

Download a package from the [Releases](https://github.com/igmar/docviewer/releases)
page: `.deb`, `.rpm` and AppImage for Linux (x86_64), a native RPM for Fedora 44
and later, a `.dmg` for macOS (Apple Silicon, unsigned: right-click → Open
the first time), and an installer for Windows (x64; `-setup.exe` or `.msi`,
unsigned: SmartScreen asks once, "More info" → "Run anyway"). The Linux packages register docview as a viewer for Markdown,
reStructuredText, AsciiDoc and PDF (including a `text/x-asciidoc` MIME type, which
shared-mime-info lacks). See [CHANGELOG.md](CHANGELOG.md) for what each release
contains.

```bash
sudo dnf install ./docview-1.3.1-1.fc44.x86_64.rpm  # Fedora 44+
sudo apt install ./docview_1.3.1_amd64.deb          # Debian/Ubuntu
```

Releases are made by pushing a tag `vX.Y.Z` that matches the version in the
`Cargo.toml` files (with a `## X.Y.Z` section in CHANGELOG.md): CI builds and
tests everything for that tag, including macOS and Windows, then publishes the
release.

### Fedora RPM from source (Fedora 44 and later)

[`packaging/rpm/docview.spec`](packaging/rpm/docview.spec) builds a native RPM
(with debuginfo) from source, offline, as mock and Copr expect. The sources
come from a script that needs the network once:

```bash
packaging/rpm/make-sources.sh        # docview-VERSION.tar.gz, -vendor.tar.xz (crates, node_modules), docview-bundled.inc
rpmbuild -ba packaging/rpm/docview.spec --define "_sourcedir $PWD/packaging/rpm"
```

CI builds it too (on `main`, tags and manual runs, as it takes about 30
minutes), in a Fedora 44 container, then installs it with dnf and
smoke-tests the installed app (artifact `docview-fedora-44-rpm`, with the
debuginfo and source RPMs). x86_64 only (the vendored frontend toolchain has
native binaries). The RPM `License:` tag and `bundled()` provides are generated
with the sources (`docview-bundled.inc`) from the components actually bundled,
so dependency updates need no spec edits.

## Prerequisites

Rust (stable) and Node 24. On Linux, the WebKitGTK development packages:

```bash
# Fedora
sudo dnf install webkit2gtk4.1-devel gtk3-devel libsoup3-devel openssl-devel librsvg2-devel libappindicator-gtk3-devel dbus-devel
# Debian/Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev
```

## Run

```bash
cd ui && npm ci
TAURI_APP_PATH=../crates/app npx tauri dev -- -- "$PWD/../tests/corpus/wavedrom.adoc"
```

Or a release build with packages:

```bash
cd ui && TAURI_APP_PATH=../crates/app npx tauri build --bundles deb,rpm
../target/release/docview ../tests/corpus/basic.rst
```

Frontend only, in a browser, with the Tauri IPC mocked (`window.__vw` exposes the view
and the recorded IPC calls): `npm --prefix ui run dev`, then open
`http://localhost:5173/?doc=/absolute/path/to/file.adoc`, or for Markdown
`?html=/abs/out.html&format=markdown` with HTML from
`cargo run -p docview-core --example md2html FILE.md > out.html`.

## Tests

```bash
cargo test --workspace                        # needs ui/dist: run `npm --prefix ui run build` first
cargo run -p docview-rst --example rst2html tests/corpus/basic.rst
node ui/scripts/bench-adoc.ts DIR             # render every .adoc in DIR, report timings/errors
node ui/scripts/compare-asciidoctor.ts DIR    # structure/text diff against Ruby asciidoctor
node ui/scripts/test-diagrams.ts              # JS diagram renderers that run without a browser
cargo run -p docview-core --example diagram KIND FILE   # svgbob / ditaa / pikchr to SVG
python3 -I crates/rst/scripts/compare_docutils.py FILELIST   # text/structure diff against docutils
                                                             # (needs: cargo build --release -p docview-rst --example rst2html)
DOCVIEW_SMOKE=1 target/release/docview FILE   # render in the real webview, print JSON, exit 1 on failure
DOCVIEW_SMOKE=1 DOCVIEW_SMOKE_FIND=text ...    # ... and also exercise find-in-page
DOCVIEW_SMOKE=1 DOCVIEW_SMOKE_PDF=out.pdf ...  # ... and export a PDF
python3 -I tests/stress/generate.py DIR 5       # 5 MB stress documents in all three formats
npm --prefix ui run licenses                    # regenerate the third-party licence list
```

## Licence

MIT; see [LICENSE](LICENSE). Bundled third-party components and their licences are
listed under Help → About (and in `THIRD-PARTY-LICENSES.txt` in the RPM).
