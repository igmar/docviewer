#!/bin/sh
# Create the sources docview.spec needs, in packaging/rpm/ (or $1):
#   docview-VERSION.tar.gz         the project (git archive of $REF, default HEAD)
#   docview-VERSION-vendor.tar.xz  Rust crates (cargo vendor) and ui/node_modules,
#                                  so rpmbuild/mock can build offline
#   docview-bundled.inc            the spec's License: tag and bundled() Provides,
#                                  from the components this source tree bundles
# Needs network, git, cargo and npm. The node_modules tree holds x86_64
# native binaries (the frontend toolchain), hence ExclusiveArch in the spec.
set -eu

top=$(git rev-parse --show-toplevel)
spec="$top/packaging/rpm/docview.spec"
version=$(sed -n 's/^Version:[[:space:]]*//p' "$spec")
ref=${REF:-HEAD}
out=$(cd "${1:-$top/packaging/rpm}" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

cd "$top"
git archive --format=tar --prefix="docview-$version/" "$ref" | gzip -9n > "$out/docview-$version.tar.gz"
git archive --format=tar --prefix="docview-$version/" "$ref" | tar -x -C "$tmp"

cd "$tmp/docview-$version"
cargo vendor --locked --versioned-dirs vendor > /dev/null
(cd ui && npm ci --ignore-scripts --no-audit --no-fund --loglevel=error && node scripts/licenses.ts > /dev/null)
python3 packaging/rpm/bundled.py tags > "$out/docview-bundled.inc"
rm -rf ui/src/generated
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 \
    -cJf "$out/docview-$version-vendor.tar.xz" vendor ui/node_modules

ls -l "$out/docview-$version.tar.gz" "$out/docview-$version-vendor.tar.xz" "$out/docview-bundled.inc"
