#!/bin/sh
# Baut das Archiv für einen Release: packaging/bundle.sh [ZIELORDNER], sonst target/bundle.
# Die Version steht in Cargo.toml. Lädt nichts hoch.
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/bundle}
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
name="arpeo-$version-x86_64-linux"
cargo build --release --locked -p rustdaw-app --features gui --bin arpeo
cargo build --release --locked -p rustdaw-plugins --bins
built=${CARGO_TARGET_DIR:-target}/release
stage="$out/$name"
if [ -e "$stage" ]; then
  echo "$stage already exists, please remove it first" >&2
  exit 1
fi
for program in arpeo rustdaw-plugin-scan rustdaw-plugin-host; do
  install -Dm755 "$built/$program" "$stage/bin/$program"
done
install -Dm644 packaging/arpeo.desktop "$stage/share/applications/arpeo.desktop"
install -Dm644 packaging/arpeo.svg "$stage/share/icons/hicolor/scalable/apps/arpeo.svg"
install -Dm644 packaging/arpeo.svg \
  "$stage/share/icons/hicolor/scalable/mimetypes/application-x-arpeo.svg"
install -Dm644 packaging/arpeo-mime.xml "$stage/share/mime/packages/arpeo.xml"
install -Dm644 LICENSE "$stage/share/licenses/arpeo/LICENSE"
python3 packaging/third-party.py "$stage/share/licenses/arpeo/THIRD-PARTY.txt"
install -m755 packaging/install.sh "$stage/install.sh"
# ustar: lange Pfade ohne Zusatzköpfe, die der Updater ablehnt.
tar --zstd --format=ustar --owner=0 --group=0 -C "$out" -cf "$out/$name.tar.zst" "$name"
(cd "$out" && sha256sum "$name.tar.zst" >"$name.tar.zst.sha256")
# Das Manifest signiert packaging/sign-release.sh, nicht dieses Skript (ADR 0100).
python3 -I packaging/manifest.py write "$out/$name.tar.zst" "$version"
echo "$out/$name.tar.zst"
