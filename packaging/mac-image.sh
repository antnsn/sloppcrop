#!/bin/sh
# Makes the disk image from dist/SloppCrop.app, which mac.sh has built.
# SIGN_IDENTITY: sign with this Developer ID. Without it macOS warns the first time.
# NOTARY_KEY (a file), NOTARY_KEY_ID and NOTARY_ISSUER_ID: also have Apple approve both.
set -e
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP="dist/SloppCrop.app"
DMG="dist/SloppCrop-$VERSION-mac.dmg"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

notarize() {
  xcrun notarytool submit "$1" --key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID" \
    --wait --timeout 30m --output-format json > "$WORK/answer.json" || true
  cat "$WORK/answer.json"
  echo
  # A no from Apple is not an error to notarytool, so read the answer.
  [ "$(plutil -extract status raw "$WORK/answer.json")" = Accepted ] && return
  id=$(plutil -extract id raw "$WORK/answer.json") &&
    xcrun notarytool log "$id" --key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID" || true
  echo "Apple did not approve $1"
  exit 1
}

if [ -n "$SIGN_IDENTITY" ]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$APP"
fi
codesign --verify --strict "$APP"
if [ -n "$NOTARY_KEY" ]; then
  ditto -c -k --keepParent "$APP" "$WORK/app.zip"
  notarize "$WORK/app.zip"
  # Attached, so a Mac without a connection can tell too.
  xcrun stapler staple "$APP"
  spctl --assess --type execute -vv "$APP"
fi
mkdir "$WORK/image"
cp -R "$APP" "$WORK/image/"
ln -s /Applications "$WORK/image/Applications"
hdiutil create -volname SloppCrop -srcfolder "$WORK/image" -ov -format UDZO "$DMG"
if [ -n "$SIGN_IDENTITY" ]; then
  codesign --force --timestamp --sign "$SIGN_IDENTITY" "$DMG"
fi
if [ -n "$NOTARY_KEY" ]; then
  notarize "$DMG"
  xcrun stapler staple "$DMG"
  spctl --assess --type open --context context:primary-signature -vv "$DMG"
fi
echo "Made $DMG"
