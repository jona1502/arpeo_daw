#!/bin/sh
# Spielt mit dem Archiv aus bundle.sh durch, was beim Nutzer passiert, alles in einem eigenen
# Ordner: installieren, eine flache Installation umstellen, aktualisieren, zurückgehen, entfernen.
# Das Update aus dem Programm prüft dazu der Test `release_probe` (siehe release.yml).
#
#   packaging/probe.sh DIST    DIST ist der Ordner mit dem Archiv
set -eu
[ $# -eq 1 ] || { echo "Aufruf: packaging/probe.sh DIST" >&2; exit 2; }
dist=$(cd "$1" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/archiv" "$work/home"
tar --zstd -xf "$dist"/arpeo-*.tar.zst -C "$work/archiv"
bundle=$(echo "$work"/archiv/arpeo-*)
# Nichts davon soll das echte Zuhause sehen.
export HOME="$work/home"
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME || true
version=$("$bundle/bin/arpeo" --version)
version=${version#Arpeo }

check() {
  "$@" || { echo "Probe fehlgeschlagen: $*" >&2; exit 1; }
}
# Die Version hinter dem festen Pfad im Prefix $1.
runs() {
  [ "$("$1/bin/arpeo" --version)" = "Arpeo $2" ]
}
install_to() {
  PREFIX="$1" "$bundle/install.sh" >/dev/null
}
remove_from() {
  PREFIX="$1" "$bundle/install.sh" --remove >/dev/null
  check test ! -e "$1/bin/arpeo"
  check test ! -e "$1/lib/arpeo"
  check test ! -e "$1/share/mime/packages/arpeo.xml"
}
# Skripte, die nur die Version $2 nennen, in den Ordner $1.
fakes() {
  mkdir -p "$1"
  for program in arpeo rustdaw-plugin-scan rustdaw-plugin-host; do
    printf '#!/bin/sh\necho "Arpeo %s"\n' "$2" >"$1/$program"
    chmod 755 "$1/$program"
  done
}

echo "Neu installieren"
fresh="$work/neu mit Leerzeichen"
install_to "$fresh"
check runs "$fresh" "$version"
check grep -qxF "Exec=\"$fresh/bin/arpeo\" %f" "$fresh/share/applications/arpeo.desktop"
check test -f "$fresh/share/mime/packages/arpeo.xml"
remove_from "$fresh"

echo "Flache Installation umstellen"
flat="$work/flach"
fakes "$flat/bin" 0.1.2
mkdir -p "$flat/share/licenses/arpeo"
echo alt >"$flat/share/licenses/arpeo/LICENSE"
install_to "$flat"
check runs "$flat" "$version"
check test -L "$flat/bin/arpeo"
check test ! -e "$flat/bin/rustdaw-plugin-host"
remove_from "$flat"

echo "Update und Rollback"
update="$work/update"
fakes "$update/lib/arpeo/versions/0.0.1/bin" 0.0.1
# Kennzeichen eines Versionsordners, den Arpeo angelegt hat.
: >"$update/lib/arpeo/versions/0.0.1/.arpeo"
mkdir -p "$update/bin"
ln -s versions/0.0.1 "$update/lib/arpeo/current"
ln -s ../lib/arpeo/current/bin/arpeo "$update/bin/arpeo"
install_to "$update"
check runs "$update" "$version"
check test "$(readlink "$update/lib/arpeo/previous")" = versions/0.0.1
"$update/bin/arpeo" --rollback >/dev/null
check runs "$update" 0.0.1
install_to "$update"
check runs "$update" "$version"
remove_from "$update"
echo "Probe bestanden: Arpeo $version"
