#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

GAME_EXE="${GTAVI_EXE:-$DIR/../game/game_scarlett_master.exe}"
if [[ -f "$GAME_EXE" ]]; then
    echo "==> Verifying hook RVAs and prologues against $(basename "$GAME_EXE")..."
    python3 verify_binary.py "$GAME_EXE"
else
    echo "==> Skipping offline PE binary check (set GTAVI_EXE=/path/to/game_scarlett_master.exe to enable)."
fi

echo "==> Running unit tests..."
cargo test --manifest-path "$DIR/Cargo.toml"

echo "==> Building release shared library..."
cargo build --release --manifest-path "$DIR/Cargo.toml"

VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$DIR/mod.toml" | head -n 1)"
DIST="$DIR/dist/leonida-law"
rm -rf "$DIST"
mkdir -p "$DIST"
cp "$DIR/target/release/libleonida_law.so" "$DIST/libleonida_law.so"
cp "$DIR/mod.toml" "$DIST/mod.toml"
cp "$DIR/icon.svg" "$DIST/icon.svg"
cp "$DIR/README.md" "$DIST/README.md"
cp "$DIR/LICENSE" "$DIST/LICENSE"
if [[ -d "$DIR/images" ]]; then
    cp -r "$DIR/images" "$DIST/images"
fi

echo "==> Verifying exported PengVIn ABI entry symbol..."
nm -D "$DIST/libleonida_law.so" | grep -q " pengvin_mod_entry$"

ARCHIVE="$DIR/dist/leonida-law-v${VERSION}-linux-x86_64.tar.gz"
tar -C "$DIR/dist" -czf "$ARCHIVE" leonida-law

echo "==> Done! Packaged PengVIn mod at: $DIST"
echo "==> Release archive: $ARCHIVE"
ls -lh "$DIST" "$ARCHIVE"
