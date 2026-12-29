#!/bin/sh
# Run on a Mac with Rust installed. Makes "dist/SloppCrop.app" and a disk image to install it from.
# With both Rust targets installed (as on GitHub) it runs on Apple silicon and Intel alike.
set -e
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=11.0
mkdir -p dist
if [ -n "$UNIVERSAL" ]; then
  cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
  lipo -create -output dist/sloppcrop target/aarch64-apple-darwin/release/sloppcrop target/x86_64-apple-darwin/release/sloppcrop
else
  cargo build --release --locked
  cp target/release/sloppcrop dist/sloppcrop
fi
APP="dist/SloppCrop.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" dist/icon.iconset
mv dist/sloppcrop "$APP/Contents/MacOS/sloppcrop"
for s in 16 32 128 256 512; do
  sips -z $s $s packaging/icon.png --out dist/icon.iconset/icon_${s}x${s}.png >/dev/null
  d=$((s * 2))
  sips -z $d $d packaging/icon.png --out dist/icon.iconset/icon_${s}x${s}@2x.png >/dev/null
done
iconutil -c icns dist/icon.iconset -o "$APP/Contents/Resources/icon.icns"
rm -rf dist/icon.iconset
cp THIRD-PARTY-LICENSES.txt "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>SloppCrop</string>
<key>CFBundleIdentifier</key><string>local.sloppcrop</string>
<key>CFBundleExecutable</key><string>sloppcrop</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$VERSION</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
# Signed without an Apple developer account: it runs, but macOS warns the first time.
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"
rm -rf dist/dmg
mkdir dist/dmg
cp -R "$APP" dist/dmg/
ln -s /Applications dist/dmg/Applications
hdiutil create -volname SloppCrop -srcfolder dist/dmg -ov -format UDZO "dist/SloppCrop-$VERSION-mac.dmg"
rm -rf dist/dmg
echo "Made dist/SloppCrop-$VERSION-mac.dmg"
