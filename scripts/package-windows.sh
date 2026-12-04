#!/usr/bin/env bash
# Prépare, depuis Linux, l'archive d'installation Windows (10 et 11) de
# l'éditeur de sprites rétro, par compilation croisée.
#
# Produit dans dist/ :
#   sprite-editor-<version>-windows-x86_64.zip  sprite-editor.exe (icône et
#       informations de version intégrées, sans console), sprite-cli.exe,
#       manuels PDF, installer.cmd/.ps1, desinstaller.cmd/.ps1, LISEZMOI.md ;
#   sprite-editor-<version>-src.zip             sources du commit courant
#       (git archive), pour compiler sous Windows (voir LISEZMOI.md, § 6) ;
#   SHA256SUMS                                  sommes de toutes les archives.
#
# Prérequis : cargo, la cible Rust x86_64-pc-windows-gnu
# (`rustup target add x86_64-pc-windows-gnu`), zig (éditeur de liens et
# compilateur de ressources `zig rc`), cargo-zigbuild
# (`cargo install --locked cargo-zigbuild`), git, zip.
# Les manuels PDF suivis par git sont repris tels quels.
#
# Usage : scripts/package-windows.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET="x86_64-pc-windows-gnu"
ZIGBUILD="${CARGO_HOME:-$HOME/.cargo}/bin/cargo-zigbuild"
for tool in zig zip git; do
  command -v "$tool" >/dev/null || { echo "outil manquant : $tool" >&2; exit 1; }
done
[[ -x "$ZIGBUILD" ]] || { echo "cargo-zigbuild absent (cargo install --locked cargo-zigbuild)" >&2; exit 1; }
rustup target list --installed | grep -qx "$TARGET" ||
  { echo "cible absente : rustup target add $TARGET" >&2; exit 1; }

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
NAME="sprite-editor-${VERSION}-windows-x86_64"
DIST="$ROOT/dist"
STAGE="$DIST/$NAME"
mkdir -p "$DIST"

if [[ -n "$(git status --porcelain)" ]]; then
  echo "Attention : l'arbre de travail a des modifications non commitées ;" >&2
  echo "les binaires les incluent, l'archive des sources (git archive) non." >&2
fi

# Ressources de l'éditeur (icône, informations de version), compilées par
# zig rc puis passées à l'éditeur de liens.
RES="$ROOT/target/$TARGET/sprite-editor.res"
mkdir -p "$(dirname "$RES")"
(cd packaging/windows && zig rc /fo "$RES" sprite-editor.rc)

"$ZIGBUILD" rustc --release --target "$TARGET" -p sprite-app --bin sprite-editor -- \
  -C link-arg="$RES" -C strip=symbols
"$ZIGBUILD" rustc --release --target "$TARGET" -p sprite-cli --bin sprite-cli -- \
  -C strip=symbols

BUILT="target/$TARGET/release"
rm -rf "$STAGE"
mkdir -p "$STAGE/doc"
cp "$BUILT/sprite-editor.exe" "$BUILT/sprite-cli.exe" "$STAGE/"
cp packaging/windows/{installer.cmd,installer.ps1,desinstaller.cmd,desinstaller.ps1,sprite-editor.ico,LISEZMOI.md} "$STAGE/"
printf '%s\r\n' "$VERSION" > "$STAGE/VERSION"
cp docs/user-manual/main.pdf "$STAGE/doc/manuel-utilisateur.pdf"
cp docs/developer-manual/main.pdf "$STAGE/doc/manuel-developpeur.pdf"

rm -f "$DIST/$NAME.zip" "$DIST/sprite-editor-${VERSION}-src.zip"
(cd "$DIST" && zip -q -r -X "$NAME.zip" "$NAME")
git archive --format=zip --prefix="sprite-editor-${VERSION}-src/" \
  -o "$DIST/sprite-editor-${VERSION}-src.zip" HEAD
# nullglob : l'autre script n'a peut-être pas encore produit ses archives.
(cd "$DIST" && shopt -s nullglob && sha256sum ./*.tar.gz ./*.zip | sed 's# \./# #' > SHA256SUMS)

echo "Archives dans $DIST :"
ls -l "$DIST/$NAME.zip" "$DIST/sprite-editor-${VERSION}-src.zip"
file "$STAGE/sprite-editor.exe" "$STAGE/sprite-cli.exe"
