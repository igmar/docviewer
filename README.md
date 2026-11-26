# docview

Read-only desktop viewer for AsciiDoc, reStructuredText and Markdown, with
embedded diagrams (WaveDrom first). Linux, macOS and Windows.
See [viewer-plan.adoc](viewer-plan.adoc) for scope and milestones.

Status: **M0 done** (Linux verified; macOS/Windows via CI). AsciiDoc + WaveDrom and an RST skeleton
(sections, paragraphs, transitions, grid tables) render. Markdown arrives in M1.

## Layout

| Path | What |
|------|------|
| `crates/rst` | RST parser + HTML writer (pure Rust, no GUI deps) |
| `crates/app` | Tauri v2 shell: window, CLI argument, drag-drop, file loading |
| `ui/` | TypeScript + Vite frontend: asciidoctor.js worker, diagram pipeline |
| `tests/corpus` | Sample documents per feature |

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

Or a release binary:

```bash
cd ui && TAURI_APP_PATH=../crates/app npx tauri build --no-bundle
../target/release/docview ../tests/corpus/basic.rst
```

Frontend only, in a browser (AsciiDoc + diagrams, no RST):
`npm --prefix ui run dev`, then open
`http://localhost:5173/?doc=/absolute/path/to/file.adoc`.

## Tests

```bash
cargo test --workspace                        # needs ui/dist: run `npm --prefix ui run build` first
cargo run -p docview-rst --example rst2html tests/corpus/basic.rst
node ui/scripts/bench-adoc.ts DIR             # render every .adoc in DIR, report timings/errors
DOCVIEW_SMOKE=1 target/release/docview FILE   # render in the real webview, print JSON, exit 1 on failure
```
