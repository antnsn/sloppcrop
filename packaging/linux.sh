#!/bin/sh
# Run on Linux with Rust installed. Makes dist/sloppcrop-linux.tar.gz.
set -e
cd "$(dirname "$0")/.."
cargo build --release
D=dist/sloppcrop
rm -rf "$D"
mkdir -p "$D"
cp target/release/sloppcrop "$D/"
cp packaging/icon.png "$D/sloppcrop.png"
cat > "$D/install.sh" <<'I'
#!/bin/sh
# Adds SloppCrop to your own programs menu. Nothing outside your home folder changes.
set -e
cd "$(dirname "$0")"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons
install -m 755 sloppcrop ~/.local/bin/sloppcrop
cp sloppcrop.png ~/.local/share/icons/sloppcrop.png
printf '[Desktop Entry]\nType=Application\nName=SloppCrop\nExec="%s/.local/bin/sloppcrop"\nIcon=%s/.local/share/icons/sloppcrop.png\nCategories=Utility;Graphics;\n' "$HOME" "$HOME" > ~/.local/share/applications/sloppcrop.desktop
echo "SloppCrop is now in your programs menu."
I
chmod +x "$D/install.sh"
tar czf dist/sloppcrop-linux.tar.gz -C dist sloppcrop
echo "Made dist/sloppcrop-linux.tar.gz"
