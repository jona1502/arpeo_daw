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
# Ob ein Programm aus diesem Prefix läuft, auch eines, dessen Datei inzwischen ersetzt ist.
running() {
  bin=$(cd "$prefix/bin" 2>/dev/null && pwd -P) || bin=$prefix/bin
  versions=$(cd "$lib/versions" 2>/dev/null && pwd -P) || versions=$lib/versions
  for process in /proc/[0-9]*/exe; do
    exe=$(readlink "$process" 2>/dev/null) || continue
    case $exe in
    "$versions"/* | "$bin/arpeo" | "$bin/arpeo (deleted)" | "$bin"/rustdaw-plugin-*) return 0 ;;
    esac
  done
  return 1
}
# Ob $1 (relativ zum Prefix) ein Link in den eigenen Ordner ist.
ours() {
  [ -L "$prefix/$1" ] || return 1
  target=$(readlink "$prefix/$1")
  up=$(dirname "$1" | sed 's|[^/]*|..|g')
  real=$(cd "$prefix" && pwd -P)
  case $target in
  "$up/lib/arpeo/current/$1" | "$prefix/lib/arpeo/current/$1" | "$real/lib/arpeo/current/$1") return 0 ;;
  esac
  return 1
}
# Entfernt $1, wenn es nachweislich zu Arpeo gehört.
remove_entry() {
  if ours "$1"; then
    rm -f "$prefix/$1"
  elif [ -f "$prefix/$1" ] && [ ! -L "$prefix/$1" ] && flat_file "$1"; then
    rm -f "$prefix/$1"
  else
    if [ -e "$prefix/$1" ] || [ -L "$prefix/$1" ]; then
      echo "Left in place, not part of this installation: $prefix/$1"
    fi
    return 0
  fi
  # Dadurch leer gewordene Ordner unter share.
  case $1 in share/*) ;; *) return 0 ;; esac
  folder=${1%/*}
  while [ "$folder" != share ] && rmdir "$prefix/$folder" 2>/dev/null; do
    folder=${folder%/*}
  done
}
# Ob $1 als gewöhnliche Datei von einer flachen Installation (bis 0.1.2) stammt.
flat_file() {
  case $1 in
  bin/rustdaw-plugin-*) [ -n "$flat" ] || [ -f "$lib/flat-helpers" ] ;;
  *)
    [ -n "$flat" ] || return 1
    for known in $files; do [ "$known" != "$1" ] || return 0; done
    return 1
    ;;
  esac
}
if [ "${1:-}" = --remove ]; then
  if [ -d "$lib" ]; then
    command -v flock >/dev/null 2>&1 || { echo "The program flock is missing (util-linux)." >&2; exit 1; }
    # Dieselbe Sperre wie beim Installieren und beim Update.
    exec 9>>"$lib/update.lock"
    flock -w 30 9 || { echo "Another installation of Arpeo is running right now." >&2; exit 1; }
  fi
  if running; then
    echo "Arpeo is still running. Please quit it first, then remove it again." >&2
    exit 1
  fi
  flat=
  if [ -f "$prefix/bin/arpeo" ] && [ ! -L "$prefix/bin/arpeo" ] && [ -d "$prefix/share/licenses/arpeo" ]; then
    flat=1
  fi
  # Eine spätere Version kann mehr Einträge angelegt haben als dieses Archiv kennt.
  {
    printf '%s\n' $files
    for version in "$lib"/versions/*; do
      [ -d "$version/share" ] || continue
      (cd "$version" && find share -type f)
    done
  } | sort -u | while IFS= read -r f; do
    remove_entry "$f"
  done
  # Nur Versionsordner mit Kennzeichen und Reste abgebrochener Kopien.
  for version in "$lib"/versions/* "$lib"/versions/.neu-*; do
    [ -d "$version" ] && [ ! -L "$version" ] || continue
    case ${version##*/} in
    .neu-*) rm -rf "$version" ;;
    *) if [ -f "$version/.arpeo" ]; then rm -rf "$version"; fi ;;
    esac
  done
  rmdir "$lib/versions" 2>/dev/null || true
  for name in current previous; do
    if [ -L "$lib/$name" ]; then
      case $(readlink "$lib/$name") in versions/*) rm -f "$lib/$name" ;; esac
    fi
  done
  rm -f "$lib/flat-helpers" "$lib"/ready-* "$lib"/.arpeo-neu-* "$lib/update.lock"
  if [ -d "$lib" ] && ! rmdir "$lib" 2>/dev/null; then
    echo "$lib still holds something that does not belong to Arpeo."
  fi
  refresh
  echo "Arpeo has been removed from $prefix."
  exit 0
fi
if missing=$(ldd "$here/bin/arpeo" "$here/bin/rustdaw-plugin-host" | grep 'not found' | sort -u) && [ -n "$missing" ]; then
  echo "System libraries are missing:" >&2
  echo "$missing" >&2
  exit 1
fi
# Das Umschalten selbst macht Arpeo, derselbe Weg wie beim Update aus dem Programm.
"$here/bin/arpeo" "--install=$prefix"
refresh
echo "Arpeo is installed in $prefix/bin/arpeo."
case ":$PATH:" in *":$prefix/bin:"*) ;; *) echo "Note: $prefix/bin is not in your PATH." ;; esac
