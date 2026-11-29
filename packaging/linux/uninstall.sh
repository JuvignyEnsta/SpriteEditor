#!/bin/sh
# Désinstalle l'éditeur de sprites rétro installé par install.sh.
# Usage : ./uninstall.sh [--prefix DOSSIER]   (défaut : ~/.local)
# Les projets (.rsprite) et les exports de l'utilisateur ne sont pas touchés.
set -eu
PREFIX="${HOME}/.local"
while [ $# -gt 0 ]; do
  case "$1" in
    --prefix) PREFIX="$2"; shift 2 ;;
    --prefix=*) PREFIX="${1#--prefix=}"; shift ;;
    *) echo "option inconnue : $1" >&2; exit 2 ;;
  esac
done
rm -f "$PREFIX/bin/sprite-editor" "$PREFIX/bin/sprite-cli" \
  "$PREFIX/share/applications/sprite-editor.desktop"
for s in 64 128 256; do
  rm -f "$PREFIX/share/icons/hicolor/${s}x${s}/apps/sprite-editor.png"
done
rm -rf "$PREFIX/share/doc/sprite-editor"
echo "Désinstallé de $PREFIX."
