#!/bin/sh
# Installiert Arpeo für den angemeldeten Nutzer nach ~/.local, oder nach $PREFIX.
#   ./install.sh            installieren
#   ./install.sh --remove   wieder entfernen, Projekte und Einstellungen bleiben
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
case $prefix in /*) ;; *) prefix=$PWD/$prefix ;; esac
files='bin/arpeo bin/rustdaw-plugin-scan bin/rustdaw-plugin-host
share/applications/arpeo.desktop share/icons/hicolor/scalable/apps/arpeo.svg
share/icons/hicolor/scalable/mimetypes/application-x-arpeo.svg share/mime/packages/arpeo.xml
share/licenses/arpeo/LICENSE share/licenses/arpeo/THIRD-PARTY.txt'
# Liest Dateitypen, Startmenü und Symbole neu ein, soweit die Werkzeuge da sind.
refresh() {
  if command -v update-mime-database >/dev/null 2>&1 && [ -d "$prefix/share/mime/packages" ]; then
    update-mime-database "$prefix/share/mime" || true
  fi
  if command -v update-desktop-database >/dev/null 2>&1 && [ -d "$prefix/share/applications" ]; then
    update-desktop-database "$prefix/share/applications" || true
  fi
  # Nur ein vorhandener Cache wird erneuert: ein neuer würde später installierte Symbole verdecken.
  icons=$prefix/share/icons/hicolor
  if [ -f "$icons/icon-theme.cache" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f "$icons" || true
  fi
}
if [ "${1:-}" = --remove ]; then
  for f in $files; do rm -f "$prefix/$f"; done
  refresh
  echo "Arpeo ist aus $prefix entfernt."
  exit 0
fi
if missing=$(ldd "$here/bin/arpeo" "$here/bin/rustdaw-plugin-host" | grep 'not found' | sort -u) && [ -n "$missing" ]; then
  echo "Es fehlen Bibliotheken des Systems:" >&2
  echo "$missing" >&2
  exit 1
fi
for f in $files; do
  mode=644
  case $f in bin/*) mode=755 ;; esac
  install -Dm$mode "$here/$f" "$prefix/$f"
done
# Das Startmenü kennt den Ordner oft nicht aus dem PATH, deshalb steht dort der volle Pfad.
entry=$prefix/share/applications/arpeo.desktop
# In Anführungszeichen, mit den Maskierungen der Desktop Entry Spezifikation, dann für sed.
path=$(printf '%s' "$prefix/bin/arpeo" | sed -e 's/[\\"`$]/\\&/g' -e 's/\\/\\\\/g' -e 's/%/%%/g')
line=$(printf '%s' "Exec=\"$path\" %f" | sed 's/[\\&|]/\\&/g')
sed "s|^Exec=.*|$line|" "$here/share/applications/arpeo.desktop" >"$entry"
refresh
echo "Arpeo liegt in $prefix/bin/arpeo."
case ":$PATH:" in *":$prefix/bin:"*) ;; *) echo "Hinweis: $prefix/bin steht nicht im PATH." ;; esac
