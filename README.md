# Éditeur de sprites rétro

Éditeur graphique de sprites écrit en Rust, qui permet de créer, d'animer et d'exporter des sprites **conformes aux capacités réelles** des machines cibles. Ce n'est pas un simple logiciel de dessin qui imite leurs palettes : les contraintes matérielles sont vérifiées pendant l'édition, et un export natif est refusé tant que le projet n'est pas conforme.

![Projet ZX Spectrum : blocs en color clash encadrés en rouge et listés dans les diagnostics](docs/user-manual/figures/captures/spectrum-clash.png)

## État actuel (jalon 1)

| Machine | Modes éditables | Contraintes vérifiées | Export natif | Statut de l'export |
|---|---|---|---|---|
| PC moderne | RGBA 32, RGB 24 + masque, RGB 565 + masque, indexé 256 | quantification, alpha | `pc-raw` (pixels bruts, masque, JASC-PAL) | validé par tests (vecteurs) |
| ZX Spectrum | logiciel 256×192, attributs 8×8 | 2 couleurs par bloc 8×8, BRIGHT commun, palette fixe | `zx-linear` (masque/graphique + attributs), `zx-scr` | validé par tests (vecteurs) |
| Commodore 64 | sprites matériels haute résolution 24×21 et multicolores 12×21 | taille imposée, registres partagés et propres | `c64-raw` (blocs de 64 octets) | validé par tests (vecteurs) |
| Amstrad CPC | logiciel modes 0, 1 et 2 | 16, 4 ou 2 encres parmi 27, alignement octet | `cpc-linear` (+ masque, palette BASIC) | validé par tests (vecteurs) |
| MSX1 (TMS9918A) | sprites matériels 8×8 et 16×16 | une couleur par sprite, taille | `msx1-patterns` | validé par tests (vecteurs) |
| 21 autres familles | — | — | — | **prévues** (catalogue, non éditables) |

Toutes les machines remplissent l'export générique `png-atlas` : planche PNG, métadonnées TXT et JSON.

« Validé par tests (vecteurs) » signifie que l'encodeur est confronté à des vecteurs de référence calculés à partir de la documentation et à un décodeur inverse. **Aucun export n'a encore été vérifié dans un émulateur ni sur une machine réelle.** Le détail, mode par mode, se trouve dans [`docs/hardware/support-matrix.md`](docs/hardware/support-matrix.md) (fichier généré) ; les sources et les corrections du cahier sont dans [`docs/hardware/verification.md`](docs/hardware/verification.md).

### Fonctionnalités disponibles

- **Projet** : planches, sprites, plusieurs animations par sprite, frames, palettes partagées, couleurs propres à un sprite (registres individuels), origine, événements par frame.
- **Dessin** : pinceau carré ou rond de taille réglable, gomme, ligne, ligne brisée, rectangle (vide ou plein), cercle, ellipse (vide ou pleine), arc, polygone libre ou régulier, remplissage en 4- ou 8-connexité, aérographe (débit en points par seconde, graine reproductible), pipette, sélection avec copier/couper/coller/déplacer.
- **Transformations** : décalage de *n* pixels (avec ou sans bouclage), miroirs, rotation de 90° ou d'un angle quelconque (au plus proche voisin), redimensionnement du canevas ou mise à l'échelle d'un sprite ou d'une planche entière. Les filtres flou et netteté sont **réindexés** dans les couleurs autorisées.
- **Contraintes** : *mode strict* (toute opération qui créerait une erreur est refusée), *mode assisté* (l'opération passe, un avertissement s'affiche et une réparation annulable est proposée) et, pour le Spectrum, *mode attributs* (color clash géré comme sur la machine : la couleur peinte devient l'encre du bloc 8×8, qui garde toujours une seule encre et un seul papier). Les diagnostics sont localisés au sprite, à l'animation, à la frame et au bloc.
- **Animation** : timeline à vignettes, insertion, duplication, suppression et réordonnancement des frames, lecture et pause, image par image, boucle, ping-pong ou lecture unique, sens inverse, FPS réglable, table lumineuse (*onion skin*).
- **Affichage** : zoom entier pixel-perfect, ratio de pixel du mode respecté (pixels 2:1 en C64 multicolore et en CPC mode 0), grille réglable (par défaut celle des blocs d'attributs), fond en damier dont les cases ont la taille des blocs d'attributs (8×8 sur Spectrum) ou fond uni, voile en damier des blocs (touche K), coordonnées et valeur du pixel sous le curseur.
- **Historique** : annuler/rétablir sur 256 étapes (le cahier en exige au moins 32) ; un trait continu compte pour une seule étape.
- **Conversion** entre machines, avec aperçu des pertes avant confirmation, réparation optionnelle du color clash, et annulation possible.
- **Import PNG** avec quantification (projection sur la palette, ou nouvelle palette par *median cut*) et découpe en cellules.
- **Format de projet** `.rsprite` : JSON versionné, sauvegarde atomique, refus explicite des versions futures.
- **CLI** `sprite-cli` : profils, validation, conversion, import et export, sans interface graphique.

## Installation

Prérequis : Rust stable (testé avec la 1.93) et, sous Linux, un bureau X11 ou Wayland avec OpenGL et `libxkbcommon`. Ces bibliothèques sont chargées dynamiquement à l'exécution et sont présentes sur une installation de bureau standard (vérifié sous Ubuntu 24.04 en X11). Aucun paquet `-dev` n'a été nécessaire pour compiler dans cet environnement.

## Compilation, exécution, tests

```bash
cargo build --workspace --release                 # tout compiler
cargo run --release -p sprite-app                 # lancer l'éditeur
cargo run --release -p sprite-app -- projet.rsprite

cargo fmt --all --check                           # format
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                            # tests unitaires, de propriétés et d'intégration
cargo doc --workspace --no-deps                   # documentation de l'API
make check                                        # les trois premières commandes de qualité
```

### Ligne de commande

```bash
sprite-cli profiles --all
sprite-cli new --machine zx-spectrum --mode sw-attr8x8 --size 16x16 heros.rsprite
sprite-cli validate heros.rsprite                 # code de sortie 1 si non conforme
sprite-cli exporters heros.rsprite
sprite-cli export heros.rsprite --format zx-linear --out build/
sprite-cli convert heros.rsprite --machine cpc --mode sw-mode0 --repair heros-cpc.rsprite
sprite-cli import-png perso.png --machine c64 --mode hw-multicolor --rebuild-palette perso.rsprite
sprite-cli matrix --format markdown --output docs/hardware/support-matrix.md
```

(`sprite-cli` correspond à `cargo run -p sprite-cli --`.)

## Manuels (LaTeX / TikZ)

- Manuel utilisateur : `docs/user-manual/main.tex`
- Manuel développeur : `docs/developer-manual/main.tex`

```bash
scripts/build-manuals.sh        # ou : make manuals
```

Le script régénère le tableau des machines depuis le catalogue, puis compile les deux manuels avec `latexmk -pdf` (pdflatex et biber). Paquets TeX nécessaires : TikZ/PGF, babel-french, listings, hyperref, geometry, xcolor, booktabs, longtable, tcolorbox, enumitem, fancyhdr, biblatex/biber et lmodern. La compilation est testée avec TeX Live 2023.

## Architecture

```
crates/
  sprite-core/      modèle, raster, outils de dessin, animation, historique (sans GUI)
  sprite-hardware/  profils de machines, validateur, réparation, quantification, conversion
  sprite-render/    rendu pixel-perfect, damier, table lumineuse
  sprite-formats/   projet versionné, PNG, atlas et métadonnées, exports natifs, matrice
  sprite-cli/       outil en ligne de commande
  sprite-app/       application egui/eframe
docs/
  requirements/traceability.md        exigences → composants → tests → statut
  hardware/verification.md            sources, arbitrages, corrections du cahier
  hardware/support-matrix.md          matrice générée depuis le code
  developer/architecture-decisions.md décisions d'architecture (ADR)
  user-manual/, developer-manual/     manuels LaTeX/TikZ
```

Les icônes de la barre d'outils proviennent de `imgs/icons.png`.

## Limites connues

- Seules 5 familles sont éditables ; les 21 autres familles du cahier sont cataloguées avec le statut « prévue ».
- Pas encore de sprites composites (plusieurs sprites matériels superposés) ni de validation de scène : limites par ligne de balayage, placement non aligné sur la grille des attributs.
- Pas encore de générateurs de code (Rust, C++, Python) ni de routines assembleur.
- Exports vérifiés par vecteurs de référence uniquement (pas d'émulateur ni de matériel réel).
- Interface en français uniquement ; l'extraction des chaînes pour la traduction n'est pas encore faite.
- Les boîtes de dialogue de fichiers passent par le portail XDG (`rfd`). Sans portail : passez le projet en argument de la ligne de commande pour l'ouvrir, et saisissez les chemins dans les champs texte des dialogues d'import et d'export. « Enregistrer sous » nécessite le portail.

## Feuille de route

1. **Jalon 2** : CPC Plus (sprites ASIC), MSX2 (sprites mode 2, 8 par ligne), Amiga OCS (sprites matériels), TI-99/4A (réutilisation du TMS9918) ; sprites composites et validation de scène par ligne de balayage ; générateurs de chargeurs Rust/C/Python avec test de compilation.
2. **Jalon 3** : SAM Coupé, Spectrum Next, Thomson, Oric, Atari ST/STE, Amiga AGA, MCGA/VGA, Archimedes ; encodeur YJK pour MSX2+ ; routines assembleur testées en émulateur ; traduction de l'interface.

## Licence

MIT OR Apache-2.0.
