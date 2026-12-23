#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
DIST="$ROOT/dist/leonida-law"

if [[ ! -f "$DIST/libleonida_law.so" ]]; then
    echo "Building Leonida Law first..."
    "$ROOT/build.sh"
fi

TARGET_MODS_DIR="${1:-}"
if [[ -z "$TARGET_MODS_DIR" ]]; then
    CFG="$HOME/.config/PengVIn/config.toml"
    if [[ -f "$CFG" ]]; then
        TARGET_MODS_DIR="$(python3 -c '
import tomllib, pathlib
p = pathlib.Path.home() / ".config/PengVIn/config.toml"
data = tomllib.loads(p.read_text())
print(data.get("title", {}).get("mods", ""))
' 2>/dev/null || true)"
    fi
fi

if [[ -z "$TARGET_MODS_DIR" ]]; then
    echo "Usage: $0 /path/to/your/pengvin-mods-folder"
    echo "(Could not auto-detect title.mods from ~/.config/PengVIn/config.toml)"
    exit 1
fi

DEST="$TARGET_MODS_DIR/leonida-law"
mkdir -p "$DEST"
cp -f "$DIST/libleonida_law.so" "$DIST/icon.svg" "$DIST/README.md" "$DIST/LICENSE" "$DEST/"
if [[ -d "$DIST/images" ]]; then
    rm -rf "$DEST/images"
    cp -r "$DIST/images" "$DEST/images"
fi

# Refresh mod.toml metadata (version/description) while preserving existing enabled = true/false,
# or install fresh with enabled = true.
if [[ -f "$DEST/mod.toml" ]]; then
    PREV_ENABLED="$(grep -E '^enabled[[:space:]]*=' "$DEST/mod.toml" | head -n 1 || echo 'enabled = true')"
    sed "s/^enabled = false$/${PREV_ENABLED}/" "$DIST/mod.toml" > "$DEST/mod.toml"
else
    sed 's/^enabled = false$/enabled = true/' "$DIST/mod.toml" > "$DEST/mod.toml"
fi

echo "Installed Leonida Law into: $DEST"
ls -lh "$DEST"
echo
echo "Open PengVIn Launcher -> Mods to verify Leonida Law is enabled, then launch GTA VI!"
