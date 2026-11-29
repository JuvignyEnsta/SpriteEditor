#!/bin/sh
# Installe l'éditeur de sprites rétro (binaires, manuels, lanceur, icône).
#
# Usage : ./install.sh [--prefix DOSSIER]
#   Par défaut, installation pour l'utilisateur courant dans ~/.local
#   (aucun droit administrateur). Pour tous les utilisateurs :
#   sudo ./install.sh --prefix /usr/local
set -eu

PREFIX="${HOME}/.local"
while [ $# -gt 0 ]; do
  case "$1" in
    --prefix) PREFIX="$2"; shift 2 ;;
    --prefix=*) PREFIX="${1#--prefix=}"; shift ;;
    -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "option inconnue : $1" >&2; exit 2 ;;
  esac
done

HERE="$(cd "$(dirname "$0")" && pwd)"

# Version de la glibc exigée par les binaires (inscrite par le script
# d'empaquetage) comparée à celle du système.
need="$(cat "$HERE/GLIBC_MINIMUM" 2>/dev/null || echo 0)"
have="$(ldd --version 2>/dev/null | head -1 | grep -o '[0-9]\+\.[0-9]\+$' || echo 0)"
if [ "$need" != 0 ] && [ "$(printf '%s\n%s\n' "$need" "$have" | sort -V | head -1)" != "$need" ]; then
  echo "Attention : ces binaires demandent la glibc $need ou plus récente ; ce système a $have." >&2
  echo "Ils ne démarreront probablement pas : compilez depuis les sources (voir README.md)." >&2
fi

install -d "$PREFIX/bin" \
  "$PREFIX/share/applications" \
  "$PREFIX/share/doc/sprite-editor" \
  "$PREFIX/share/icons/hicolor/64x64/apps" \
  "$PREFIX/share/icons/hicolor/128x128/apps" \
  "$PREFIX/share/icons/hicolor/256x256/apps"
install -m 755 "$HERE/bin/sprite-editor" "$HERE/bin/sprite-cli" "$PREFIX/bin/"
for s in 64 128 256; do
  install -m 644 "$HERE/share/icons/sprite-editor-$s.png" \
    "$PREFIX/share/icons/hicolor/${s}x${s}/apps/sprite-editor.png"
done
install -m 644 "$HERE/share/applications/sprite-editor.desktop" "$PREFIX/share/applications/"
install -m 644 "$HERE"/share/doc/* "$PREFIX/share/doc/sprite-editor/"
install -m 644 "$HERE/README.md" "$PREFIX/share/doc/sprite-editor/"

# Rafraîchit les caches du bureau s'ils existent (sans erreur sinon).
command -v update-desktop-database >/dev/null 2>&1 &&
  update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 &&
  gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true

echo "Installé dans $PREFIX."
case ":$PATH:" in
  *":$PREFIX/bin:"*) ;;
  *) echo "Ajoutez $PREFIX/bin à votre PATH (par exemple dans ~/.profile) :"
     echo "  export PATH=\"$PREFIX/bin:\$PATH\"" ;;
esac
echo "Lancer : sprite-editor   (ou « Éditeur de sprites rétro » dans le menu)"
echo "Ligne de commande : sprite-cli --help"
echo "Manuels : $PREFIX/share/doc/sprite-editor/"
