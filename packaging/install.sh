#!/bin/sh
# Installiert Arpeo für den angemeldeten Nutzer nach ~/.local, oder nach $PREFIX.
#   ./install.sh            installieren
#   ./install.sh --remove   wieder entfernen, Projekte und Einstellungen bleiben
#
# Die Programme liegen je Version in $PREFIX/lib/arpeo/versions, $PREFIX/bin/arpeo und die
# Einträge in $PREFIX/share zeigen auf die aktive. Eine ältere flache Installation wird umgestellt.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
case $prefix in /*) ;; *) prefix=$PWD/$prefix ;; esac
files='bin/arpeo bin/rustdaw-plugin-scan bin/rustdaw-plugin-host
share/applications/arpeo.desktop share/icons/hicolor/scalable/apps/arpeo.svg
share/icons/hicolor/scalable/mimetypes/application-x-arpeo.svg share/mime/packages/arpeo.xml
share/licenses/arpeo/LICENSE share/licenses/arpeo/THIRD-PARTY.txt'
lib=$prefix/lib/arpeo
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
  # Eine spätere Version kann mehr Einträge angelegt haben als dieses Archiv kennt.
  for version in "$lib"/versions/*; do
    [ -d "$version/share" ] || continue
    (cd "$version" && find share -type f) | while IFS= read -r f; do
      [ -L "$prefix/$f" ] || continue
      rm -f "$prefix/$f"
      # Dadurch leer gewordene Ordner, höchstens bis unter share.
      folder=${f%/*}
      while [ "$folder" != share ] && rmdir "$prefix/$folder" 2>/dev/null; do
        folder=${folder%/*}
      done
    done
  done
  for f in $files; do rm -f "$prefix/$f"; done
  rm -rf "$lib/versions"
  rm -f "$lib/current" "$lib/previous" "$lib/update.lock" "$lib"/ready-*
  rmdir "$lib" 2>/dev/null || true
  refresh
  echo "Arpeo ist aus $prefix entfernt."
  exit 0
fi
if missing=$(ldd "$here/bin/arpeo" "$here/bin/rustdaw-plugin-host" | grep 'not found' | sort -u) && [ -n "$missing" ]; then
  echo "Es fehlen Bibliotheken des Systems:" >&2
  echo "$missing" >&2
  exit 1
fi
# Das Umschalten selbst macht Arpeo, derselbe Weg wie beim Update aus dem Programm.
"$here/bin/arpeo" "--install=$prefix"
refresh
echo "Arpeo liegt in $prefix/bin/arpeo."
case ":$PATH:" in *":$prefix/bin:"*) ;; *) echo "Hinweis: $prefix/bin steht nicht im PATH." ;; esac
