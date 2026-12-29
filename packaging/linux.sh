#!/bin/sh
# Run on Linux with Rust installed. Makes dist/quick-capture-linux.tar.gz.
set -e
cd "$(dirname "$0")/.."
cargo build --release
D=dist/quick-capture
rm -rf "$D"
mkdir -p "$D"
cp target/release/quick-capture "$D/"
cp packaging/icon.png "$D/quick-capture.png"
cat > "$D/install.sh" <<'I'
#!/bin/sh
# Adds Quick Capture to your own programs menu. Nothing outside your home folder changes.
set -e
cd "$(dirname "$0")"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons
install -m 755 quick-capture ~/.local/bin/quick-capture
cp quick-capture.png ~/.local/share/icons/quick-capture.png
printf '[Desktop Entry]\nType=Application\nName=Quick Capture\nExec="%s/.local/bin/quick-capture"\nIcon=%s/.local/share/icons/quick-capture.png\nCategories=Utility;Graphics;\n' "$HOME" "$HOME" > ~/.local/share/applications/quick-capture.desktop
echo "Quick Capture is now in your programs menu."
I
chmod +x "$D/install.sh"
tar czf dist/quick-capture-linux.tar.gz -C dist quick-capture
echo "Made dist/quick-capture-linux.tar.gz"
