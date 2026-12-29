#!/bin/sh
# Run on a Mac with Rust installed. Makes "dist/Quick Capture.app" and a zip of it.
set -e
cd "$(dirname "$0")/.."
cargo build --release
APP="dist/Quick Capture.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" dist/icon.iconset
cp target/release/quick-capture "$APP/Contents/MacOS/quick-capture"
for s in 16 32 128 256 512; do
  sips -z $s $s packaging/icon.png --out dist/icon.iconset/icon_${s}x${s}.png >/dev/null
  d=$((s * 2))
  sips -z $d $d packaging/icon.png --out dist/icon.iconset/icon_${s}x${s}@2x.png >/dev/null
done
iconutil -c icns dist/icon.iconset -o "$APP/Contents/Resources/icon.icns"
rm -rf dist/icon.iconset
cat > "$APP/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Quick Capture</string>
<key>CFBundleIdentifier</key><string>local.quick-capture</string>
<key>CFBundleExecutable</key><string>quick-capture</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
# Signed for this Mac only, so macOS remembers the Screen Recording permission.
codesign --force --sign - "$APP"
ditto -c -k --keepParent "$APP" dist/quick-capture-mac.zip
echo "Made $APP"
