#!/bin/sh
# Signiert das Manifest eines Release Entwurfs (ADR 0100). Läuft auf dem eigenen Rechner, nie in
# der CI. Das Passwort des Schlüssels tippt man bei minisign selbst ein, dieses Skript sieht und
# speichert es nicht. Braucht minisign ab Version 2 (SLH-DSA).
#
#   packaging/sign-release.sh --init [arbeit|reserve]   einmalig ein Schlüsselpaar anlegen
#   packaging/sign-release.sh VERSION                   den Entwurf v<VERSION> prüfen und signieren
#
#   --dry-run     nur prüfen und zeigen, was geschähe: nichts signieren, nichts hochladen
#   --key DATEI   privater Schlüssel, sonst ~/.minisign/arpeo-arbeit.key oder arbeit.key
#
# Vor jedem Schritt mit Wirkung nach außen wird gefragt.
set -eu

repo=jona1502/arpeo_daw
root=$(cd "$(dirname "$0")/.." && pwd -P)

die() {
  echo "$*" >&2
  exit 1
}
usage() {
  sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//' >&2
  exit 2
}
need() {
  for program; do
    command -v "$program" >/dev/null 2>&1 || die "Das Programm $program fehlt (pacman -S minisign github-cli)."
  done
}
# Erst ab Version 2 kann minisign SLH-DSA, und nur das nimmt die App.
minisign2() {
  need minisign
  found=$(minisign -v 2>/dev/null | sed -n 's/^minisign \([0-9][0-9.]*\).*/\1/p' | head -n 1)
  case $found in
  '' | 0.* | 1.*)
    die "minisign ${found:-unbekannter Version} kann nicht mit SLH-DSA signieren, nötig ist 2.0 oder neuer (pacman -Syu minisign)."
    ;;
  esac
}
ask() {
  printf '%s [j/N] ' "$1"
  read -r answer || return 1
  case $answer in j | J | ja | Ja) return 0 ;; *) return 1 ;; esac
}

dry=0
init=0
key=
argument=
while [ $# -gt 0 ]; do
  case $1 in
  --dry-run) dry=1 ;;
  --init) init=1 ;;
  --key)
    [ $# -ge 2 ] || usage
    key=$2
    shift
    ;;
  -*) usage ;;
  *)
    [ -z "$argument" ] || usage
    argument=$1
    ;;
  esac
  shift
done
case $key in '' | /*) ;; *) key=$PWD/$key ;; esac

if [ "$init" = 1 ]; then
  name=${argument:-arbeit}
  case $name in arbeit | reserve) ;; *) die "Der Schlüssel heißt arbeit oder reserve." ;; esac
  public=$root/packaging/keys/$name.pub
  secret=${key:-$HOME/.minisign/arpeo-$name.key}
  case $secret in "$root"/*) die "Der private Schlüssel darf nicht im Repository liegen." ;; esac
  [ ! -e "$public" ] || die "$public gibt es schon."
  [ ! -e "$secret" ] || die "$secret gibt es schon."
  cat <<EOF
Es entsteht ein Schlüsselpaar "$name" mit minisign.
  öffentlich: $public   (kommt ins Repository, wird in Arpeo eingebaut)
  privat:     $secret   (bleibt bei dir, nie ins Repository)
minisign fragt gleich zweimal nach einem Passwort. Ohne Passwort und Datei lässt sich kein
Update mehr signieren, sichere beides getrennt.
EOF
  if [ "$name" = reserve ]; then
    echo "Den Reserveschlüssel danach offline aufbewahren, etwa auf einem USB Stick, und hier löschen."
  fi
  if [ "$dry" = 1 ]; then
    echo "Trockenlauf: minisign -G -p $public -s $secret"
    exit 0
  fi
  minisign2
  ask "Schlüsselpaar jetzt anlegen?" || exit 1
  (umask 077 && mkdir -p "$(dirname "$secret")")
  mkdir -p "$root/packaging/keys"
  minisign -G -p "$public" -s "$secret"
  echo "Jetzt $public committen und vor dem nächsten Release nach main bringen."
  exit 0
fi

version=$argument
[ -n "$version" ] || usage
case $version in *[!0-9A-Za-z.-]* | [!0-9]*) die "Keine Versionsnummer: $version" ;; esac
if [ -z "$key" ]; then
  key=$HOME/.minisign/arpeo-arbeit.key
  # Von Hand angelegt heißt er oft wie die .pub Datei.
  [ -f "$key" ] || [ ! -f "$HOME/.minisign/arbeit.key" ] || key=$HOME/.minisign/arbeit.key
fi
name=arpeo-$version-x86_64-linux
tag=v$version

need gh git python3
[ "$dry" = 1 ] || minisign2
set -- "$root"/packaging/keys/*.pub
[ -e "$1" ] || die "In packaging/keys liegt kein öffentlicher Schlüssel, erst --init ausführen."
[ "$dry" = 1 ] || [ -f "$key" ] || die "Privater Schlüssel fehlt: $key"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

draft=$(gh release view "$tag" --repo "$repo" --json isDraft --jq .isDraft)
[ "$draft" = true ] || die "$tag ist kein Entwurf."
commit=$(gh release view "$tag" --repo "$repo" --json targetCommitish --jq .targetCommitish)
case $commit in *[!0-9a-f]* | '') die "Der Entwurf nennt keinen Commit." ;; esac
[ ${#commit} = 40 ] || die "Der Entwurf nennt keinen ganzen Commit."

git -C "$root" fetch --quiet origin main
git -C "$root" merge-base --is-ancestor "$commit" origin/main ||
  die "Der Commit $commit des Entwurfs liegt nicht auf main."
git -C "$root" show "$commit:Cargo.toml" | grep -qxF "version = \"$version\"" ||
  die "Im Commit $commit steht eine andere Version als $version."
if ! git -C "$root" ls-tree --name-only "$commit" packaging/keys/ | grep -q '\.pub$'; then
  echo "Achtung: in diesem Stand liegt kein Schlüssel, dieses Release sucht selbst nie nach Updates."
fi

gh release download "$tag" --repo "$repo" --dir "$work" \
  --pattern "$name.tar.zst" --pattern "$name.manifest.json"
archive=$work/$name.tar.zst
manifest=$work/$name.manifest.json
signature=$manifest.minisig

# Stammen beide Dateien aus dem Release Workflow von main und genau diesem Commit?
for file in "$archive" "$manifest"; do
  gh attestation verify "$file" --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/release.yml" \
    --source-ref refs/heads/main --source-digest "$commit" \
    --deny-self-hosted-runners ||
    die "Keine gültige Bescheinigung für $(basename "$file")."
done
python3 -I "$root/packaging/manifest.py" check "$manifest" "$archive" "$version"

# Fremde Texte (Betreff, Autor, Notizen) nie roh ins Terminal.
mask() {
  python3 -I "$root/packaging/manifest.py" mask
}
echo
git -C "$root" log -1 --format='Commit %H%n  %an, %ad%n  %s' "$commit" >"$work/log"
mask <"$work/log"
echo
# Was kommt seit dem vorigen Release dazu?
base=$(gh api "repos/$repo/releases" --jq "[.[] | select(.draft | not) | select(.tag_name != \"$tag\")][0].tag_name // empty")
if [ -n "$base" ]; then
  case $base in *[!0-9A-Za-z.-]* | [!v]*) die "Seltsamer Tag beim vorigen Release." ;; esac
  git -C "$root" fetch --quiet origin "refs/tags/$base" || die "Der Tag $base lässt sich nicht holen."
  git -C "$root" log --format='%h %ad %an: %s' --date=short "FETCH_HEAD..$commit" >"$work/log"
  echo "Commits seit $base:"
else
  git -C "$root" log -30 --format='%h %ad %an: %s' --date=short "$commit" >"$work/log"
  echo "Noch kein voriges Release, die letzten Commits:"
fi
mask <"$work/log"
echo
python3 -I "$root/packaging/manifest.py" show "$manifest"
echo

# Was hat sich an den Dateien seit dem vorigen Release mit Liste geändert? Eine Datei, die da
# nicht hingehört, soll vor der Unterschrift auffallen.
previous=$(gh api "repos/$repo/releases" --jq "[.[] | select(.draft | not) | select(.tag_name != \"$tag\") | select(any(.assets[]; .name | endswith(\".manifest.json\")))][0].tag_name // empty")
old=-
if [ -n "$previous" ]; then
  case $previous in *[!0-9A-Za-z.-]* | [!v]*) die "Seltsamer Tag beim vorigen Release." ;; esac
  old_name=arpeo-${previous#v}-x86_64-linux
  mkdir "$work/previous"
  gh release download "$previous" --repo "$repo" --dir "$work/previous" \
    --pattern "$old_name.manifest.json" --pattern "$old_name.manifest.json.minisig"
  old=$work/previous/$old_name.manifest.json
  if [ ! -f "$old.minisig" ]; then
    echo "Hinweis: die Liste von $previous ist nicht signiert."
  elif command -v minisign >/dev/null 2>&1; then
    known=0
    for public in "$root"/packaging/keys/*.pub; do
      if minisign -V -q -p "$public" -m "$old" -x "$old.minisig" >/dev/null 2>&1; then
        known=1
        break
      fi
    done
    [ "$known" = 1 ] ||
      echo "ACHTUNG: die Signatur von $previous passt zu keinem Schlüssel, der Vergleich ist nicht verlässlich."
  else
    echo "Hinweis: ohne minisign ist die Signatur von $previous nicht geprüft."
  fi
  echo "Dateien im Vergleich zu $previous:"
else
  echo "Noch kein voriges Release mit Liste, alle Dateien sind neu:"
fi
python3 -I "$root/packaging/manifest.py" diff "$old" "$manifest"
echo

if [ "$dry" = 1 ]; then
  cat <<EOF
Trockenlauf, alles geprüft. Ohne --dry-run folgten, jeweils nach Rückfrage:
  minisign -S -s $key -m $name.manifest.json -x $name.manifest.json.minisig
  gh release upload $tag $name.manifest.json.minisig
  gh workflow run release.yml -f version=$version -f schritt=veroeffentlichen
EOF
  exit 0
fi

ask "Dieses Manifest signieren?" || die "Nicht signiert."
minisign -S -s "$key" -m "$manifest" -x "$signature" -t "arpeo $version commit $commit"
# Die App nimmt nur SLH-DSA an, in Base64 beginnt die zweite Zeile dann mit „SL“.
sed -n 2p "$signature" | grep -q '^U0[w-z]' ||
  die "Das ist keine SLH-DSA Signatur (Schlüssel mit -E angelegt?), die App nimmt sie nicht. Nichts hochgeladen."
valid=0
for public in "$root"/packaging/keys/*.pub; do
  if minisign -V -q -p "$public" -m "$manifest" -x "$signature"; then
    valid=1
    break
  fi
done
[ "$valid" = 1 ] || die "Dieser Schlüssel gehört zu keinem in packaging/keys, nichts hochgeladen."

ask "Signatur zum Entwurf $tag bei GitHub hochladen (ersetzt eine vorhandene)?" ||
  die "Nicht hochgeladen."
gh release upload "$tag" "$signature" --repo "$repo" --clobber

if ask "$tag jetzt veröffentlichen? Der Workflow prüft die Signatur und gibt den Entwurf frei."; then
  gh workflow run release.yml --repo "$repo" --ref main \
    -f "version=$version" -f schritt=veroeffentlichen
  echo "Gestartet: https://github.com/$repo/actions/workflows/release.yml"
else
  echo "Der Entwurf bleibt. Später: Actions, Release, Schritt veroeffentlichen, Version $version."
fi
