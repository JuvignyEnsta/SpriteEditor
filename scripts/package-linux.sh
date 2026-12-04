#!/usr/bin/env bash
# Prépare les archives d'installation Linux de l'éditeur de sprites rétro.
#
# Produit dans dist/ :
#   sprite-editor-<version>-linux-<arch>.tar.gz  binaires (éditeur, CLI),
#       manuels PDF, lanceur, icônes, install.sh/uninstall.sh, README.md ;
#   sprite-editor-<version>-src.tar.gz           sources du commit courant
#       (git archive), pour compiler sur une distribution plus ancienne ;
#   SHA256SUMS                                   sommes de contrôle de
#       toutes les archives de dist/ (y compris celles de package-windows.sh).
#
# Prérequis : cargo (Rust >= 1.88), git, strip, readelf (binutils), tar.
# Avec zig et cargo-zigbuild (`cargo install --locked cargo-zigbuild`), les
# binaires sont liés pour une glibc ancienne (GLIBC_CIBLE, 2.31 par défaut :
# Debian 11, Ubuntu 20.04 et suivantes) ; sans eux, compilation native
# (glibc du système de compilation, 2.39 sous Ubuntu 24.04).
# Les manuels PDF suivis par git (docs/*/main.pdf) sont repris tels quels :
# lancer scripts/build-manuals.sh avant si les sources LaTeX ont changé.
#
# Usage : scripts/package-linux.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
ARCH="$(uname -m)"
NAME="sprite-editor-${VERSION}-linux-${ARCH}"
DIST="$ROOT/dist"
STAGE="$DIST/$NAME"

if [[ -n "$(git status --porcelain)" ]]; then
  echo "Attention : l'arbre de travail a des modifications non commitées ;" >&2
  echo "les binaires les incluent, l'archive des sources (git archive) non." >&2
fi

GLIBC_CIBLE="${GLIBC_CIBLE:-2.31}"
if command -v zig >/dev/null 2>&1 && cargo zigbuild --help >/dev/null 2>&1 && [[ "$ARCH" == x86_64 ]]; then
  TRIPLE="x86_64-unknown-linux-gnu"
  cargo zigbuild --release --target "$TRIPLE.$GLIBC_CIBLE" -p sprite-app -p sprite-cli
  BUILT="target/$TRIPLE/release"
  echo "Binaires liés par zig pour la glibc $GLIBC_CIBLE."
else
  echo "zig ou cargo-zigbuild absent : compilation native (glibc du système)." >&2
  cargo build --release -p sprite-app -p sprite-cli
  BUILT="target/release"
fi

rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/share/doc" "$STAGE/share/applications" "$STAGE/share/icons"
for bin in sprite-editor sprite-cli; do
  install -m 755 "$BUILT/$bin" "$STAGE/bin/"
  strip "$STAGE/bin/$bin"
done

# Version de glibc exigée : la plus haute des versions requises de la
# section .gnu.version_r, hors versions marquées WEAK (un symbole faible
# dont la version n'est pas marquée WEAK reste exigé par le chargeur).
glibc_of() {
  LC_ALL=C readelf -V "$1" | grep 'Name: GLIBC_' | grep -v 'Flags: WEAK' |
    grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -1
}
GLIBC_EDITOR="$(glibc_of "$STAGE/bin/sprite-editor")"
GLIBC_CLI="$(glibc_of "$STAGE/bin/sprite-cli")"
printf '%s\n' "$GLIBC_EDITOR" > "$STAGE/GLIBC_MINIMUM"

install -m 644 docs/user-manual/main.pdf "$STAGE/share/doc/manuel-utilisateur.pdf"
install -m 644 docs/developer-manual/main.pdf "$STAGE/share/doc/manuel-developpeur.pdf"
install -m 644 packaging/linux/sprite-editor.desktop "$STAGE/share/applications/"
install -m 644 packaging/linux/sprite-editor-{64,128,256}.png "$STAGE/share/icons/"
install -m 755 packaging/linux/install.sh packaging/linux/uninstall.sh "$STAGE/"
install -m 644 packaging/linux/README.md "$STAGE/"

tar -C "$DIST" -czf "$DIST/$NAME.tar.gz" "$NAME"
git archive --format=tar.gz --prefix="sprite-editor-${VERSION}-src/" \
  -o "$DIST/sprite-editor-${VERSION}-src.tar.gz" HEAD
# Sommes de toutes les archives présentes (Linux et Windows).
# nullglob : l'autre script n'a peut-être pas encore produit ses archives.
(cd "$DIST" && shopt -s nullglob && sha256sum ./*.tar.gz ./*.zip | sed 's# \./# #' > SHA256SUMS)

echo "Archives dans $DIST :"
ls -l "$DIST"/*.tar.gz
echo "glibc minimale : éditeur $GLIBC_EDITOR, sprite-cli $GLIBC_CLI"
