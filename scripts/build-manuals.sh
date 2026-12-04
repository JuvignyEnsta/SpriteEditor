#!/usr/bin/env bash
# Construit les deux manuels (utilisateur et développeur) en PDF.
#
# Prérequis : TeX Live (pdflatex, latexmk, biber) avec les paquets
# tikz/pgf, babel-french, listings, hyperref, geometry, xcolor, booktabs,
# longtable, tcolorbox, enumitem, fancyhdr, biblatex, lmodern.
# Testé avec TeX Live 2023 (Ubuntu 24.04).
#
# Usage : scripts/build-manuals.sh [--clean]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [[ "${1:-}" == "--clean" ]]; then
  for d in docs/user-manual docs/developer-manual; do
    (cd "$d" && latexmk -C main.tex >/dev/null 2>&1 || true)
  done
  exit 0
fi

for tool in latexmk pdflatex biber; do
  command -v "$tool" >/dev/null || { echo "outil manquant : $tool (voir README, section Manuels)"; exit 1; }
done

# Tableau des machines/modes généré depuis le catalogue (jamais à la main).
mkdir -p docs/user-manual/generated
cargo run --quiet -p sprite-cli -- --lang fr matrix --format latex --output docs/user-manual/generated/support-table.tex
cargo run --quiet -p sprite-cli -- --lang fr matrix --format markdown --output docs/hardware/support-matrix.md

for d in docs/user-manual docs/developer-manual; do
  echo "== $d"
  (cd "$d" && latexmk -pdf -interaction=nonstopmode -halt-on-error main.tex >/dev/null) \
    || { echo "échec de compilation dans $d (voir $d/main.log)"; exit 1; }
  echo "   -> $d/main.pdf"
done
