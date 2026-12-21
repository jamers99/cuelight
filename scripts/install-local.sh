#!/usr/bin/env bash
# Build this checkout (uncommitted changes included) and install it as the
# cuelight-git Arch package, the same files a release installs, including the
# udev rule that lets you use the ENTTEC without joining the uucp group and
# the install step that lets phones through the firewall.
#
#   scripts/install-local.sh               # build, then sudo pacman -U
#   scripts/install-local.sh --build-only  # build, print the package path
#
# Reuses this checkout's target/ and ui/node_modules, so repeat runs are quick.
# packaging/arch/PKGBUILD decides which files go where; this only swaps its
# "fetch from GitHub and build" steps for the build done here (so it skips
# makepkg's check for cargo and npm, which may come from rustup or mise).
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
install=1
case "${1:-}" in
  --build-only) install=0 ;;
  "") ;;
  *) echo "Usage: $0 [--build-only]" >&2; exit 64 ;;
esac

cd "$here"
echo "==> Building the screens"
(cd ui && { [ -d node_modules ] || npm ci --no-audit --no-fund; } && npm run build)
echo "==> Building the app"
cargo build --release -p app --features tauri/custom-protocol

# Same scheme as a release (r<commits>.<hash>), marked local and timestamped
# so each run counts as newer.
ver="r$(git rev-list --count HEAD).$(git rev-parse --short=7 HEAD).local$(date +%Y%m%d%H%M%S)"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$here/packaging/arch/cuelight.install" "$work/"
cat > "$work/PKGBUILD" <<EOF
. "$here/packaging/arch/PKGBUILD"
pkgver=$ver
source=()
sha256sums=()
pkgver() { echo $ver; }
prepare() { ln -sfn "$here" "\$srcdir/cuelight"; }
build() { :; }
EOF

echo "==> Packaging"
(cd "$work" && PKGDEST="$work" makepkg -f --nodeps --nocheck >/dev/null)
pkg="$(ls "$work"/cuelight-git-*.pkg.tar.*)"

if [ "$install" = 1 ]; then
  sudo pacman -U --noconfirm "$pkg"
  echo "Installed $(basename "$pkg"). Open Cuelight from the launcher."
else
  out="$here/target/$(basename "$pkg")"
  cp "$pkg" "$out"
  echo "$out"
fi
