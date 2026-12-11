#!/usr/bin/env bash
# Empaqueta pashot.app (universal arm64 + x86_64) y pashot.dmg. Se ejecuta en macOS (GitHub Actions).
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION="${PASHOT_VERSION:-$(grep -m1 '^version' crates/pashot-egui/Cargo.toml | cut -d'"' -f2)}"

cargo build -p pashot-egui --release --target aarch64-apple-darwin
cargo build -p pashot-egui --release --target x86_64-apple-darwin

APP=dist/pashot.app
rm -rf dist && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/pashot" \
  target/aarch64-apple-darwin/release/pashot target/x86_64-apple-darwin/release/pashot
sed "s/__VERSION__/$VERSION/g" installer/macos/Info.plist > "$APP/Contents/Info.plist"
# Firma ad hoc (sin cuenta de desarrollador): necesaria para que arranque en Apple Silicon.
codesign --force --deep --sign - "$APP"

STAGE=dist/dmg && mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/" && ln -s /Applications "$STAGE/Applications"
hdiutil create -volname pashot -srcfolder "$STAGE" -ov -format UDZO dist/pashot.dmg
echo "dist/pashot.dmg"
