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
share/licenses/arpeo/LICENSE share/licenses/arpeo/THIRD-PARTY.txt'
if [ "${1:-}" = --remove ]; then
  for f in $files; do rm -f "$prefix/$f"; done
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
sed "s|^Exec=.*|Exec=\"$prefix/bin/arpeo\"|" "$here/share/applications/arpeo.desktop" >"$entry"
echo "Arpeo liegt in $prefix/bin/arpeo."
case ":$PATH:" in *":$prefix/bin:"*) ;; *) echo "Hinweis: $prefix/bin steht nicht im PATH." ;; esac
