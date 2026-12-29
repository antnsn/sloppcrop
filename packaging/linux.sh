#!/bin/sh
# Run on Linux with Rust installed. Makes a .deb (where dpkg-deb exists) and a .tar.gz in dist.
set -e
cd "$(dirname "$0")/.."
cargo build --release --locked
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BIN="${CARGO_TARGET_DIR:-target}/release/sloppcrop"
ARCH=$(uname -m)
mkdir -p dist

D=dist/SloppCrop-$VERSION
rm -rf "$D"
mkdir -p "$D"
cp "$BIN" "$D/sloppcrop"
cp packaging/icon-256.png "$D/sloppcrop.png"
cp THIRD-PARTY-LICENSES.txt "$D/"
cat > "$D/install.sh" <<'I'
#!/bin/sh
# Adds SloppCrop to your own programs menu. Nothing outside your home folder changes.
set -e
cd "$(dirname "$0")"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons
install -m 755 sloppcrop ~/.local/bin/sloppcrop
cp sloppcrop.png ~/.local/share/icons/sloppcrop.png
printf '[Desktop Entry]\nType=Application\nName=SloppCrop\nComment=Take and mark up screenshots\nExec="%s/.local/bin/sloppcrop"\nIcon=%s/.local/share/icons/sloppcrop.png\nCategories=Utility;Graphics;\n' "$HOME" "$HOME" > ~/.local/share/applications/sloppcrop.desktop
echo "SloppCrop is now in your programs menu."
I
chmod +x "$D/install.sh"
tar czf "dist/SloppCrop-$VERSION-linux-$ARCH.tar.gz" -C dist "SloppCrop-$VERSION"
rm -rf "$D"
echo "Made dist/SloppCrop-$VERSION-linux-$ARCH.tar.gz"

command -v dpkg-deb >/dev/null || exit 0
DEB=$(dpkg --print-architecture)
P=$(mktemp -d)
chmod 755 "$P"
install -Dm 755 "$BIN" "$P/usr/bin/sloppcrop"
install -Dm 644 packaging/icon-256.png "$P/usr/share/icons/hicolor/256x256/apps/sloppcrop.png"
install -Dm 644 THIRD-PARTY-LICENSES.txt "$P/usr/share/doc/sloppcrop/copyright"
mkdir -p "$P/usr/share/applications" "$P/DEBIAN"
cat > "$P/usr/share/applications/sloppcrop.desktop" <<'I'
[Desktop Entry]
Type=Application
Name=SloppCrop
Comment=Take and mark up screenshots
Exec=/usr/bin/sloppcrop
Icon=sloppcrop
Categories=Utility;Graphics;
I
# Most of these are only looked for once the program runs, so they can't be read from the file itself.
cat > "$P/DEBIAN/control" <<I
Package: sloppcrop
Version: $VERSION
Architecture: $DEB
Maintainer: SloppCrop <noreply@github.com>
Section: graphics
Priority: optional
Depends: libc6 (>= 2.35), libgcc-s1, libgl1, libegl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libxkbcommon-x11-0
Recommends: xdg-desktop-portal
Description: Take and mark up screenshots
 Captures an area, a window or the whole screen, and adds arrows, text and more.
I
dpkg-deb --root-owner-group --build "$P" "dist/SloppCrop-$VERSION-linux-$DEB.deb"
rm -rf "$P"
