#!/usr/bin/env bash
# Rebuild the bundled fixture library from a QLC+ checkout.
#
#   git clone --depth 1 https://github.com/mcallegari/qlcplus /tmp/qlcplus
#   scripts/update-fixtures.sh /tmp/qlcplus
#
# Only the .qxf files are kept. QLC+ is Apache 2.0; its license is in
# crates/engine/fixtures/LICENSE-QLCPLUS-APACHE-2.0.txt.
set -euo pipefail

src="${1:?give the path to a QLC+ checkout}"
here="$(cd "$(dirname "$0")/.." && pwd)"
out="$here/crates/engine/fixtures/qlcplus-library.tar.gz"

cd "$src/resources/fixtures"
commit="$(git -C "$src" rev-parse HEAD 2>/dev/null || echo unknown)"
find . -name '*.qxf' -printf '%P\n' | LC_ALL=C sort > /tmp/qxf-list.txt
tar --owner=0 --group=0 --numeric-owner --mtime='2000-01-01' \
    -cf - -T /tmp/qxf-list.txt | gzip -9n > "$out"
echo "$commit" > "$here/crates/engine/fixtures/qlcplus-library.commit"
echo "wrote $(wc -l < /tmp/qxf-list.txt) fixtures from QLC+ $commit to $out"
