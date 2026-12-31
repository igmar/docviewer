# docview: read-only desktop viewer for AsciiDoc, reStructuredText and
# Markdown. Target: Fedora 44 and later.
#
# Sources (needs network): packaging/rpm/make-sources.sh
# Build (offline):         rpmbuild -ba packaging/rpm/docview.spec \
#                              --define "_sourcedir $PWD/packaging/rpm"
#
# The binary bundles Rust crates, npm packages (the web frontend) and
# jgraph's draw.io viewer. make-sources.sh writes the License: tag and the
# bundled() Provides for exactly those (docview-bundled.inc, Source2); %%check
# confirms the build bundles the same, so they never need editing by hand.

%global appid nl.palsenberg.docview

Name:           docview
Version:        1.3.1
Release:        1%{?dist}
Summary:        Read-only viewer for AsciiDoc, reStructuredText, Markdown and PDF

URL:            https://github.com/igmar/docviewer
Source0:        %{name}-%{version}.tar.gz
# cargo vendor + ui/node_modules (packaging/rpm/make-sources.sh)
Source1:        %{name}-%{version}-vendor.tar.xz
# License: and bundled() Provides, generated (see above); included here.
Source2:        %{name}-bundled.inc
%include %{SOURCE2}

# The vendored frontend toolchain (Vite/Rolldown) has x86_64 native binaries.
ExclusiveArch:  x86_64

BuildRequires:  cargo >= 1.85
BuildRequires:  rust >= 1.85
BuildRequires:  gcc
BuildRequires:  nodejs(engine) >= 22.18
BuildRequires:  /usr/bin/npm
BuildRequires:  python3
BuildRequires:  desktop-file-utils
BuildRequires:  pkgconfig(gtk+-3.0)
BuildRequires:  pkgconfig(webkit2gtk-4.1)
BuildRequires:  pkgconfig(javascriptcoregtk-4.1)
BuildRequires:  pkgconfig(libsoup-3.0)

# webkit2gtk4.1 and GTK come in through their library dependencies.
Requires:       hicolor-icon-theme
Requires:       shared-mime-info
# Local video and audio in documents.
Recommends:     gstreamer1-plugins-good
# Optional renderers, enabled under Edit > External Renderers.
Suggests:       plantuml
Suggests:       gnuplot

%description
docview renders AsciiDoc, reStructuredText and Markdown documents for
reading: diagrams (WaveDrom, Mermaid, Graphviz, Vega, draw.io, Excalidraw
and more), math, syntax highlighting, includes, Sphinx and GitHub
extensions, find, printing and PDF export. It also shows PDF files, with
their bookmarks and links. Everything works offline, and the view reloads
when the files change. Documents are treated as untrusted: they
cannot run scripts or reach the network.

%prep
%setup -q
%setup -q -T -D -a 1
# Some crates ship executable sources; `#![...]` then reads as a shebang
# when the debugsource package is assembled.
find vendor -type f -name '*.rs' -perm /111 -exec chmod a-x {} +
mkdir -p .cargo
cat > .cargo/config.toml <<'EOF'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"

[net]
offline = true
EOF
cp -p ui/vendor/drawio/LICENSE drawio-LICENSE

%build
export RUSTFLAGS='%{build_rustflags}'
# Keep symbols for the debuginfo package (the release profile strips).
export CARGO_PROFILE_RELEASE_STRIP=false
# Frontend: licence list, typecheck, Vite build into ui/dist (embedded below).
npm --prefix ui run build
# The app with the frontend embedded (what `tauri build` does).
cargo build --release --frozen -p docview --features custom-protocol
python3 packaging/rpm/bundled.py texts > THIRD-PARTY-LICENSES.txt

%install
install -Dpm 0755 target/release/docview %{buildroot}%{_bindir}/docview

# The desktop file from the same template the deb/rpm bundles use.
install -d %{buildroot}%{_datadir}/applications
sed -e '/^{{#if/d' -e '/^{{\/if}}/d' \
    -e 's/{{name}}/docview/' \
    -e 's/{{exec}}/docview/g' \
    -e 's/{{icon}}/docview/' \
    -e 's/{{categories}}/Office;Viewer;/' \
    -e 's/{{comment}}/Read-only viewer for AsciiDoc, reStructuredText, Markdown and PDF/' \
    -e 's|{{mime_type}}|text/markdown;text/x-rst;text/x-asciidoc;application/pdf|' \
    packaging/linux/docview.desktop > %{buildroot}%{_datadir}/applications/docview.desktop

for size in 32 64 128; do
    install -Dpm 0644 crates/app/icons/${size}x${size}.png \
        %{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps/docview.png
done
install -Dpm 0644 crates/app/icons/128x128@2x.png \
    %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/docview.png

# shared-mime-info has no AsciiDoc type.
install -Dpm 0644 packaging/linux/docview-asciidoc.xml \
    %{buildroot}%{_datadir}/mime/packages/docview-asciidoc.xml

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/docview.desktop
grep -q "^MimeType=.*application/pdf" %{buildroot}%{_datadir}/applications/docview.desktop
python3 packaging/rpm/bundled.py check %{SOURCE2}
export RUSTFLAGS='%{build_rustflags}'
cargo test --release --frozen -p docview-core -p docview-rst

%files
%license LICENSE drawio-LICENSE THIRD-PARTY-LICENSES.txt
%doc README.md
%{_bindir}/docview
%{_datadir}/applications/docview.desktop
%{_datadir}/icons/hicolor/*/apps/docview.png
%{_datadir}/mime/packages/docview-asciidoc.xml

%changelog
* Thu Dec 31 2026 Igmar Palsenberg <igmar@palsenberg.com> - 1.3.1-1
- Register docview for PDF files (1.3.1)

* Wed Dec 23 2026 Igmar Palsenberg <igmar@palsenberg.com> - 1.3.0-1
- PDF files and PDF figures (1.3.0)

* Wed Dec 23 2026 Igmar Palsenberg <igmar@palsenberg.com> - 1.2.0-1
- Windows installers; Export PDF on Windows (1.2.0)

* Fri Dec 11 2026 Igmar Palsenberg <igmar@palsenberg.com> - 1.1.0-1
- Export PDF on macOS; intended page margins on every platform (1.1.0)

* Fri Dec 11 2026 Igmar Palsenberg <igmar@palsenberg.com> - 1.0.1-1
- macOS: no crash when a document starts the app (1.0.1)

* Tue Dec 08 2026 Igmar Palsenberg <igmar@palsenberg.com> - 1.0.0-1
- First release (1.0.0)

* Sat Dec 05 2026 Igmar Palsenberg <igmar@palsenberg.com> - 0.1.0-1
- Initial package
