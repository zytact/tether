#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(cargo pkgid --package tether | sed 's/.*[#@]//')
out=release/tether
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
app="$staging/Tether.app"

MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --release --locked --package tether
mkdir -p "$out" "$app/Contents/MacOS" "$app/Contents/Resources" "$staging/icon.iconset"
cp target/release/tether "$app/Contents/MacOS/Tether"
sed "s/VERSION/$version/" packaging/macos/Info.plist >"$app/Contents/Info.plist"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" build/icons/icon.png --out "$staging/icon.iconset/icon_${size}x${size}.png" >/dev/null
done
iconutil --convert icns "$staging/icon.iconset" --output "$app/Contents/Resources/icon.icns"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

tar -czf "$out/Tether_${version}_aarch64.app.tar.gz" -C "$staging" Tether.app
mkdir "$staging/dmg"
mv "$app" "$staging/dmg/"
ln -s /Applications "$staging/dmg/Applications"
hdiutil create -volname Tether -srcfolder "$staging/dmg" -format UDZO -ov "$out/Tether_${version}_aarch64.dmg"
