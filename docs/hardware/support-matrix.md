# Matrice de support

> Fichier **généré** par `cargo run -p sprite-cli -- matrix --format markdown` ; ne pas éditer à la main.
> Statuts : prévue / spécifiée / édition fonctionnelle / export natif testé. Exports : générique, expérimental, validé par tests (vecteurs), validé par émulateur, validé sur matériel.

## Modes spécifiés

| Machine | Mode | Type | Écran | Ratio | Couleurs | Transparence | Taille sprite | Contraintes | Limites | Exports | Statut |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC moderne | RGBA 32 bits (alpha 8 bits) (`rgba32`) | générique | libre | 1:1 | direct 8-8-8 + alpha | alpha 8 bits | libre, max 4096×4096 | — | — | png-atlas (générique), pc-raw (validé par tests (vecteurs)), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| PC moderne | RGB 24 bits + masque 1 bit (`rgb24`) | générique | libre | 1:1 | direct 8-8-8 | masque 1 bit | libre, max 4096×4096 | — | — | png-atlas (générique), pc-raw (validé par tests (vecteurs)), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| PC moderne | RGB 16 bits (5-6-5) + masque (`rgb565`) | générique | libre | 1:1 | direct 5-6-5 | masque 1 bit | libre, max 4096×4096 | — | — | png-atlas (générique), pc-raw (validé par tests (vecteurs)), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| PC moderne | Indexé 256 couleurs (palette 24 bits) + masque (`indexed8`) | générique | libre | 1:1 | 256 libres parmi 16777216 | masque 1 bit | libre, max 4096×4096 | — | — | png-atlas (générique), pc-raw (validé par tests (vecteurs)), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| ZX Spectrum | Logiciel, écran 256×192, attributs 8×8 (`sw-attr8x8`) | logiciel | 256×192 | 1:1 | 16 fixes parmi 16 | masque 1 bit | largeur multiple de 8, max 256×192 | attributs 8×8 + BRIGHT | — | png-atlas (générique), zx-linear (validé par émulateur), zx-scr (validé par tests (vecteurs)), zx-asm (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Commodore 64 | Sprite matériel haute résolution 24×21 (`hw-hires`) | matériel | 320×200 | 1:1 | 2 par rôles parmi 16 | index 0 | 24×21 imposé | — | 8 sprites | png-atlas (générique), c64-raw (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Commodore 64 | Sprite matériel multicolore 12×21 (pixels doubles) (`hw-multicolor`) | matériel | 160×200 | 2:1 | 4 par rôles parmi 16 | index 0 | 12×21 imposé | — | 8 sprites | png-atlas (générique), c64-raw (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Amstrad CPC | Logiciel, mode 0 (160×200, 16 encres) (`sw-mode0`) | logiciel | 160×200 | 2:1 | 16 libres parmi 27 | masque 1 bit | largeur multiple de 2, max 160×200 | — | — | png-atlas (générique), cpc-linear (validé par émulateur), cpc-asm (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Amstrad CPC | Logiciel, mode 1 (320×200, 4 encres) (`sw-mode1`) | logiciel | 320×200 | 1:1 | 4 libres parmi 27 | masque 1 bit | largeur multiple de 4, max 320×200 | — | — | png-atlas (générique), cpc-linear (validé par émulateur), cpc-asm (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Amstrad CPC | Logiciel, mode 2 (640×200, 2 encres) (`sw-mode2`) | logiciel | 640×200 | 1:2 | 2 libres parmi 27 | masque 1 bit | largeur multiple de 8, max 640×200 | — | — | png-atlas (générique), cpc-linear (validé par émulateur), cpc-asm (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| MSX1 | Sprite matériel monochrome 8×8 / 16×16 (`hw-sprite`) | matériel | 256×192 | 1:1 | 2 par rôles parmi 16 | index 0 | 8×8 ou 16×16 | — | 32 sprites, 4/ligne, taille commune | png-atlas (générique), msx1-patterns (validé par émulateur), msx1-rom (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| SAM Coupé | Logiciel, MODE 4 (256×192, 16 couleurs parmi 128) (`sw-mode4`) | logiciel | 256×192 | 1:1 | 16 libres parmi 128 | masque 1 bit | largeur multiple de 2, max 256×192 | — | — | png-atlas (générique), sam-linear (validé par émulateur), sam-asm (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| TI-99/4A | Sprite matériel monochrome 8×8 / 16×16 (`hw-sprite`) | matériel | 256×192 | 1:1 | 2 par rôles parmi 16 | index 0 | 8×8 ou 16×16 | — | 32 sprites, 4/ligne, taille commune | png-atlas (générique), msx1-patterns (validé par tests (vecteurs)), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| MSX2 | Sprite matériel mode 2 (une couleur par ligne) (`hw-sprite-m2`) | matériel | 256×212 | 1:1 | 16 libres parmi 512 | index 0 | 8×8 ou 16×16 | 1 coul./ligne de sprite | 32 sprites, 8/ligne, taille commune | png-atlas (générique), msx2-sprites (validé par émulateur), msx2-rom (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Amstrad CPC Plus / GX4000 | Sprite ASIC 16×16, agrandissement ×1 (pixel « mode 2 ») (`hw-sprite-x1`) | matériel | 640×200 | 1:2 | 16 par rôles parmi 4096 | index 0 | 16×16 imposé | — | 16 sprites | png-atlas (générique), cpcplus-asic (validé par émulateur), cpcplus-cpr (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Amstrad CPC Plus / GX4000 | Sprite ASIC 16×16, agrandissement ×2 (pixel « mode 1 ») (`hw-sprite-x2`) | matériel | 320×200 | 1:1 | 16 par rôles parmi 4096 | index 0 | 16×16 imposé | — | 16 sprites | png-atlas (générique), cpcplus-asic (validé par émulateur), cpcplus-cpr (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Amstrad CPC Plus / GX4000 | Sprite ASIC 16×16, agrandissement ×4 (pixel « mode 0 ») (`hw-sprite-x4`) | matériel | 160×200 | 2:1 | 16 par rôles parmi 4096 | index 0 | 16×16 imposé | — | 16 sprites | png-atlas (générique), cpcplus-asic (validé par émulateur), cpcplus-cpr (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Amiga OCS/ECS | Sprite matériel 16 pixels, 3 couleurs + transparent (`hw-sprite`) | matériel | 320×256 | 1:1 | 4 par rôles parmi 4096 | index 0 | largeur multiple de 16, max 16×256 | — | 8 sprites | png-atlas (générique), amiga-sprite (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |
| Amiga OCS/ECS | Sprites attachés (paire de canaux) : 16 pixels, 15 couleurs + transparent (`hw-sprite-attached`) | matériel | 320×256 | 1:1 | 16 par rôles parmi 4096 | index 0 | largeur multiple de 16, max 16×256 | — | 4 sprites | png-atlas (générique), amiga-sprite (validé par émulateur), code-c (validé par tests (vecteurs)), code-rust (validé par tests (vecteurs)), code-python (validé par tests (vecteurs)) | export natif testé |

## Familles et modes prévus (non vérifiés, non éditables)

| Machine | Mode | Formulation du cahier | Remarque de vérification |
|---|---|---|---|
| Commodore 64 | Sprites logiciels (modes bitmap/caractères) | Pas de limite de taille ; choisir le mode écran et sa palette ; masque possible. | Modes hires/multicolores bitmap avec contraintes par bloc 8×8 / 4×8 à spécifier. |
| Amstrad CPC | Overscan (CRTC reprogrammé) | Modes 160×256, 320×256, 640×256. | 256 lignes = écran étendu par reprogrammation du CRTC, non standard. |
| MSX1 | Logiciel SCREEN 2 (256×192, 2 couleurs par 8×1) | 256×192, 16 couleurs avec deux couleurs par paquet de 8 pixels ou mêmes contraintes que Spectrum. | Correction : pas de mode « contraintes Spectrum 8×8 » sur MSX1 ; SCREEN 2 = 2 couleurs par 8×1. |
| SAM Coupé | MODE 3 | 512×192 en 4 couleurs. | 2 bpp, bits 7–6 = pixel de gauche ; SimCoupe permute les entrées 1 et 2 de la CLUT. |
| SAM Coupé | MODE 2 | 256×192, blocs 8×1 encre/papier, palette de 16. | Attributs en +&2000, un octet par cellule 8×1. |
| SAM Coupé | MODE 1 | 259×192 avec même contrainte que Spectrum sur palette de 16 couleurs. | Correction : 256×192 ; disposition Spectrum, encre = CLUT(BRIGHT×8+INK). |
| MSX2 | Logiciel (SCREEN 5–8) | MSX1 + 256×212 16c, 512×212 4c, 512×212 16c, 256×212 256c ; palette 512. | — |
| Amstrad CPC Plus / GX4000 | Logiciel (modes CPC, palette 4096) | Idem CPC, palette 4096 couleurs. | — |
| Amiga OCS/ECS | Sprites attachés (15 couleurs) | Paires attachées pour 15 couleurs. | — |
| Amiga OCS/ECS | Logiciel (blitter) | Tous les modes Amiga + masque. | — |
| ZX Spectrum Next | Sprites matériels | 16×16 en 16 ou 256 couleurs, 64 ou 128 sprites simultanés. | Correction : 128 sprites ; 64/128 = nombre de motifs 8/4 bits ; ≥ 100 sprites par ligne. |
| ZX Spectrum Next | ULA amélioré | Basse/haute résolution avec contrainte 8×8 ou 8×1. | — |
| ZX Spectrum Next | Layer 2 | 256×192 / 320×256 en 256 couleurs, 640×256 en 16 couleurs. | — |
| Oric-1 / Atmos | HIRES logiciel | Sprite avec masque, 8 couleurs, 2 couleurs par 6 pixels, 240×200. | Attributs série occupant une cellule : à modéliser. |
| Thomson TO7 | Logiciel | 8 couleurs avec contrainte 8×1 encre/papier. | — |
| Thomson MO5 | Logiciel | Idem TO7 mais 16 couleurs. | — |
| Thomson TO8 | Logiciel | 160×200 16 couleurs libres, 320×200 16 couleurs contraintes 8×1, 640×200 2 couleurs ; palette 4096. | — |
| Thomson TO9 | Logiciel | Idem TO8 + 320×200 en 4 couleurs. | Correction : TO8 et TO9 ont les mêmes 8 modes (le 320×200 4 c. existe sur les deux). |
| Enterprise 64/128 | Logiciel (Nick) | 80×256 en 256 couleurs, 640×256 ou 640×512 en 2 couleurs, 16 couleurs en réduisant la résolution, 320×256 16 couleurs contrainte Spectrum. | Correction : le mode attributs 320×256 utilise des cellules 8×1, pas 8×8. |
| DAI Imagination Machine | Logiciel | 352×260 ou 528×240, palette 16 couleurs ; 4 couleurs par ligne (une change par ligne) ou 16 couleurs avec 2 couleurs par bloc de 8 pixels. | 352×260 confirmé (résolution choisie par ligne) ; 528×240 non confirmé (528 = mode texte). |
| MSX2+ | Logiciel YJK | 256×212 en 19268 couleurs ; « 16 millions de couleurs ? ». | Correction : pas de 16 millions ; 19 268 (SCREEN 12) ou 12 499 + 16 (SCREEN 10/11). Groupes YJK 4×1. |
| MSX turbo R | Logiciel | 512×512 en 256 couleurs. | Correction : pas de 512×512 256 c. ; même V9958 que le MSX2+ (max 512×212 16 c.). |
| Amiga AGA | Sprites matériels | Largeur 16, 32 ou 64 pixels, indépendant de la résolution écran. | — |
| Atari ST | Logiciel | Palette 512, 320×200 16 couleurs, 640×200 4 couleurs. | — |
| Atari STE | Logiciel + blitter | Palette 4096, résolutions du ST. | — |
| Atari Falcon 030 | Logiciel | 640×480 en 16, 256, 65536 couleurs ; palette 262 144. | — |
| Acorn Archimedes | Logiciel | Palette 4096, 640×512 16 couleurs ou 640×256 256 couleurs. | Format natif Sprite RISC OS à étudier. |
| PC MCGA / VGA | MCGA 13h | 320×200, 256 couleurs parmi 16 millions. | DAC 18 bits : 262 144 couleurs, pas 16 millions. |
| PC MCGA / VGA | VGA 12h | MCGA + 640×480 en 16 couleurs. | — |
