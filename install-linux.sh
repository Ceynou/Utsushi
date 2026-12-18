#!/bin/sh
# Install Utsushi for this user: the program in ~/.local/bin and an entry in the app menu.
# Run it from the unpacked release folder:  ./install-linux.sh
set -e
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$bin" "$apps"
cp "$here/utsushi" "$bin/utsushi"
chmod +x "$bin/utsushi"
cat > "$apps/utsushi.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Utsushi
GenericName=Book scan transcription
Comment=Read Japanese book scans, check them and make an EPUB
Exec=$bin/utsushi %F
Terminal=false
Categories=Office;Graphics;
MimeType=application/pdf;application/zip;image/png;image/jpeg;
EOF
echo "Utsushi is installed: find it in the app menu, or run  utsushi"
missing=""
for t in pdftoppm pdfinfo pdfimages curl; do
  command -v "$t" >/dev/null 2>&1 || missing="$missing $t"
done
if ! ldd "$bin/utsushi" 2>/dev/null | grep -q "not found"; then :; else
  echo "Utsushi needs the dav1d library (AVIF pictures):"
  echo "  Debian/Ubuntu: sudo apt install libdav1d7   Fedora: sudo dnf install libdav1d   Arch: sudo pacman -S dav1d"
fi
if [ -n "$missing" ]; then
  echo "To open PDF files and download the reading models, also install:$missing"
  echo "  Debian/Ubuntu: sudo apt install poppler-utils curl"
  echo "  Fedora:        sudo dnf install poppler-utils curl"
  echo "  Arch:          sudo pacman -S poppler curl"
fi
echo "The first time, press 'Download them' at the bottom right of the window to fetch the reading models (about 65 MB)."
