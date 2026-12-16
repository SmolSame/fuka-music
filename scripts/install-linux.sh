#!/bin/bash
# Builds Fuka and installs it for the current user under ~/.local, with its launcher and icons.
# `scripts/install-linux.sh --uninstall` takes it out again and leaves settings and data alone.
set -euo pipefail

root="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin"

refresh() {
  update-desktop-database -q "$data/applications" 2>/dev/null || true
  gtk-update-icon-cache -qtf "$data/icons/hicolor" 2>/dev/null || true
}

if [ "${1:-}" = "--uninstall" ]; then
  rm -f "$bin/fuka" "$data/applications/fuka.desktop" "$data"/icons/hicolor/*/apps/fuka.{png,svg}
  refresh
  echo "Fuka is uninstalled. Its settings and data are still in place."
  exit 0
fi

cd "$root"
CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --release --locked --package sonora
target="${CARGO_TARGET_DIR:-target}"

install -Dm755 "$target/release/fuka" "$bin/fuka"
for icon in assets/linux/icons/hicolor/*/apps/fuka.png; do
  size="$(basename "$(dirname "$(dirname "$icon")")")"
  install -Dm644 "$icon" "$data/icons/hicolor/$size/apps/fuka.png"
done
install -Dm644 assets/linux/fuka.svg "$data/icons/hicolor/scalable/apps/fuka.svg"
install -d "$data/applications"
# a launcher started by the desktop may not have ~/.local/bin on its PATH
sed "s|^Exec=fuka|Exec=\"$bin/fuka\"|" assets/linux/fuka.desktop > "$data/applications/fuka.desktop"
refresh
echo "Fuka is installed. Start it from the launcher or with $bin/fuka."
