# Éditeur de sprites rétro

Éditeur graphique de sprites écrit en Rust, qui permet de créer, d'animer et d'exporter des sprites **conformes aux capacités réelles** des machines cibles. Ce n'est pas un simple logiciel de dessin qui imite leurs palettes : les contraintes matérielles sont vérifiées pendant l'édition, et un export natif est refusé tant que le projet n'est pas conforme.

![Projet ZX Spectrum : blocs en color clash encadrés en rouge et listés dans les diagnostics](docs/user-manual/figures/captures/spectrum-clash.png)

## État actuel (jalon 5 en cours)

| Machine | Modes éditables | Contraintes vérifiées | Export natif | Statut de l'export |
|---|---|---|---|---|
| PC moderne | RGBA 32, RGB 24 + masque, RGB 565 + masque, indexé 256 | quantification, alpha | `pc-raw` (pixels bruts, masque, JASC-PAL) | validé par tests (vecteurs) |
| ZX Spectrum | logiciel 256×192, attributs 8×8 | 2 couleurs par bloc 8×8, BRIGHT commun, palette fixe | `zx-linear`, `zx-asm` (routine Z80), `zx-scr`, `zx-basic` (Sinclair BASIC + `.tap`), `zx-boriel` (Boriel ZX Basic) | **validé par émulateur** (Fuse 1.6.0) pour `zx-linear` et `zx-asm` ; ZXSEC pour `zx-basic` et `zx-boriel` |
| Commodore 64 | sprites matériels haute résolution 24×21 et multicolores 12×21 ; sprites composés (`hw-composite`) : couche multicolore et couches haute résolution superposées, en grille de tuiles de 24×21 jusqu'à 192×168 | taille imposée, registres partagés et propres ; composés : une tuile occupée d'une couche = un sprite matériel, 8 en tout | `c64-raw` (blocs de 64 octets), `c64-basic-sprites` et `c64-basic` (BASIC V2 + `.prg`) | **validé par émulateur** (VICE 3.7.1) |
| Commodore Plus/4, C16 et C116 (TED) | logiciel bitmap haute résolution 320×200 et multicolore 160×200 (le TED n'a pas de sprite matériel) | 121 couleurs (16 teintes × 8 luminances, noir unique) ; 2 couleurs par cellule 8×8, ou `$FF15`/`$FF16` communs + 2 par cellule 4×8 | `plus4-bitmap` (masque + données par cellule, attributs AND/OR), `plus4-asm` (routine 6502 vasm + `.prg` chargeable sur C16), `plus4-basic` (programme BASIC 3.5 sans code machine, `.bas` + `.prg`) | **validé par émulateur** (VICE 3.7.1 `xplus4`, Plus/4 et C16) |
| Amstrad CPC | logiciel modes 0, 1 et 2 | 16, 4 ou 2 encres parmi 27, alignement octet | `cpc-linear` (+ masque, palette BASIC), `cpc-asm` (routine Z80 + instantané `.sna`), `cpc-basic`/`cpc-basic-ext` (Locomotive BASIC + `.dsk`) | **validé par émulateur** (cpcec, modes 0/1/2) |
| Amstrad CPC Plus / GX4000 | sprites ASIC 16×16, agrandissement ×1/×2/×4 ; méta-sprites (`hw-composite-x1/x2/x4`) : tuiles 16×16 juxtaposées | 15 couleurs partagées parmi 4096, taille ; méta-sprites : image de 16×16 à 256×256, une tuile par sprite (16 au plus), tuiles vides omissibles | `cpcplus-asic` (+ palette des sprites ; méta-sprites : tuiles consécutives, décalages), `cpcplus-cpr` (cartouche d'exemple, méta-sprite compris), `cpcplus-basic` (Locomotive BASIC 1.1 de la cartouche + `.dsk`, sprites de l'ASIC par `POKE`, méta-sprites compris) | **validé par émulateur** (cpcec, méta-sprites et BASIC compris) |
| Amstrad CPC Plus / GX4000 | logiciel 160/320/640×200 (modes 0/1/2 du CPC) | 16/4/2 encres parmi 4096 (ASIC) | `cpc-linear` (+ masque, encres ASIC `.pal`), `cpc-asm` (routine Z80 + cartouche `.cpr`) | **validé par émulateur** (cpcec `-m3`) |
| MSX1 (TMS9918A) | sprites matériels 8×8 et 16×16 ; sprites composés (`hw-composite`) : plans monochromes superposés, en grille de tuiles de 16×16 ou 8×8 jusqu'à 256×192 ; logiciel Graphic II (SCREEN 2) 256×192 | une couleur par sprite, taille commune, 4 par ligne (scène) ; composés : une tuile occupée d'un plan = un sprite matériel, 32 en tout et 4 par rangée de tuiles ; Graphic II : comme l'ADAM (2 couleurs par segment de 8×1) | `msx1-patterns`, `msx1-rom` (cartouche d'exemple), `msx-basic-sprites` (MSX-BASIC + `.dsk`) ; Graphic II : `tms-graphic2`, `msx1-g2-rom` (cartouche d'exemple, routine `tms_g2_draw`, frame de 15 Ko au plus) | **validé par émulateur** (msxec et openMSX 19.1, Graphic II compris) |
| TI-99/4A | sprites matériels 8×8 et 16×16, sprites composés et Graphic II logiciel (même VDP et mêmes modes que le MSX1) | idem MSX1 | `msx1-patterns`, `tms-graphic2` (données seules) | validé par tests (vecteurs) ; VDP vérifié via le MSX1, l'ADAM et le ColecoVision, TI-99 non émulé |
| Coleco ADAM (TMS9928A) et ColecoVision | sprites matériels et sprites composés du MSX1 (même VDP) ; logiciel Graphic II 256×192 | sprites : comme le MSX1 ; Graphic II : 16 codes de couleur dont le transparent, **2 couleurs par segment de 8×1**, position horizontale multiple de 8 | `msx1-patterns`, `tms-graphic2` (masque, données, couleur AND/OR par segment), `coleco-rom` (cartouche d'exemple sjasmplus, routine Z80 `tms_g2_draw`), `adam-smartbasic` (programme SmartBASIC v1.0 `.bas` + disquette EOS `.dsk`, petite routine Z80 qui appelle EOS, en `DATA`) | **validé par émulateur** (MAME 0.264, pilotes `adam` et `coleco` ; SmartBASIC v1.0 de l'utilisateur) |
| Micronique Hector HRX, MX40c, MX80c (2HR, 2HR+ : même mode) | logiciel haute résolution 244×228 (aucun sprite matériel), position au pixel près | 4 registres de couleur communs à l'écran parmi 8, demi-teinte sur le registre 2 seulement (15 couleurs) | `hector-hr` (quatre décalages précalculés, masque + données), `hector-asm` (routine Z80 sjasmplus + cassette `.k7` produite par l'assembleur), `hector-forth` (programme pour le Forth en ROM du HRX et du MX, sans code machine : `.fth` + cassette d'écrans `.for`) | **validé par émulateur** (MAME 0.264 : HRX, MX40c, MX80c, HRX à mini-disque ; Forth : HRX, MX40c, MX80c) ; 2HR et 2HR+ non exécutés |
| Camputers Lynx 48K, 96K, 128K | logiciel sur l'écran à trois plans de bits (aucun sprite matériel) : 256×252 (48K, 96K) ou 512×252 (128K), position au pixel près | 8 couleurs à la fois, sans attribut (palette fixe) | `lynx-planar` (masque + plans bleu, rouge, vert par ligne), `lynx-asm` (routine Z80 sjasmplus qui passe par la ROM + cassette `.tap` produite par l'assembleur, `MLOAD`), `lynx-basic` (programme Lynx BASIC `.bas` + cassette `.tap` : `LOAD` puis `RUN`, `RESERVE`, `MLOAD` du code machine, paramètres par `POKE`/`DPOKE`, `CALL`) | **validé par émulateur** (MAME 0.264 : 48K, 96K, 128K ; `lynx-basic` aussi sur un 48K de 16 Ko simulé) ; jeu de ROM 2 du 48K non vérifié |
| Atari 600XL et 800XL (ANTIC, GTIA) | joueurs matériels (*Player/Missile Graphics*) de 8 pixels sur 1 à 240 lignes, paire multicolore ; logiciel GRAPHICS 7 (160×96), 15 (160×192) et 8 (320×192), position au pixel près | 128 couleurs (bit 0 ignoré) ; couleur propre à chaque joueur ; paire : zone commune = OU des deux registres (calculée) ; bitmap : 4 registres communs, ou fond + luminance en GRAPHICS 8 | `atari-pmg` (un octet par ligne), `atari-pmg-asm` (routine 6502 vasm + programme `.xex`), `atari-bitmap` (décalages précalculés, masque), `atari-bitmap-asm` (routine 6502 vasm + programme `.xex`), `atari-basic` (Atari BASIC : code machine en `DATA` sous `RAMTOP`, `USR` ; `.lst` et `.BAS`) | **validé par émulateur** (MAME 0.264, `a800xl` et `a600xl` ; programme BASIC tapé au clavier) ; paire multicolore validée par tests (OU non émulé par MAME) |
| Dragon 32 et Dragon 64 (VDG MC6847, SAM MC6883) | logiciel dans les cinq `PMODE` du BASIC : 128×96, 128×192 ou 256×192 (aucun sprite matériel), position au pixel près | 2 ou 4 couleurs imposées par le bit CSS (commun à l'écran) parmi 9 : un mode par `PMODE` et jeu de couleurs | `dragon-bitmap` (décalages précalculés, masque), `dragon-asm` (routine 6809 relogeable vasm + cassette `.cas` d'exemple : `CLOADM` puis `EXEC` ; option `memoire=32` ou `64` pour le Dragon 64 en mode 64K), `dragon-basic` (Dragon BASIC : code machine en `DATA` sous `MEMSIZ`, `DEFUSR0` et `USR0` ; `.bas` et cassette `.cas` tokenisée) | **validé par émulateur** (MAME 0.264, `dragon32` et `dragon64` ; programme BASIC tapé au clavier ou chargé par `CLOAD`) |
| Acorn Electron (ULA) | logiciel dans les modes graphiques 0, 1, 2, 4 et 5 : 640×256, 320×256 ou 160×256 (aucun sprite matériel ; modes 3 et 6 exclus), position au pixel près | 2, 4 ou 16 couleurs logiques choisies librement parmi 8 (registres de palette communs à l'écran) | `electron-bitmap` (décalages précalculés, masque, rangement par cellules de caractère), `electron-asm` (routine 6502 relogeable vasm + cassette `.uef` d'exemple : `*RUN EXEMPLE` ; option `memoire=cassette` ou `plus3`), `electron-basic` (BBC BASIC II : code machine en `DATA` hexadécimales dans une zone réservée par `DIM`, appel par `USR` ; `.bas` et cassette `.uef` tokenisée) | **validé par émulateur** (MAME 0.264, `electron` seul, avec Plus 1 et avec Plus 3 ; programme BASIC tapé au clavier ou chargé par `LOAD`/`CHAIN`) |
| Matra Alice 32 et Alice 90 (EF9345) | logiciel en caractères redéfinis (l'EF9345 n'a ni bitmap ni sprite matériel) : bichrome 320×240 en cellules 8×10, quadrichrome 160×240 en cellules 4×10 de points doubles, position à la cellule près | 2 (bichrome) ou 4 (quadrichrome) couleurs par cellule parmi 8 ; cellule entièrement opaque ou transparente ; 300 ou 400 caractères redéfinis pour toutes les frames | `alice-chars` (table de caractères `.alc` + frames en cellules `.alf`), `alice-asm` (routines MC6803 vasm + cassette `.c10` d'exemple : `CLOADM` puis `EXEC` ; option `memoire=8`, `24` ou `32`), `alice-basic` (Micro Color BASIC sans code machine : caractères et cellules écrits dans l'EF9345 par `POKE`, `DATA` décimales ; `.bas` et cassette `.c10` tokenisée) | **validé par émulateur** (MAME 0.264, `alice32` en 8 et 24 Ko, `alice90` ; programme BASIC tapé au clavier ou chargé par `CLOAD`) |
| Philips VG 5000 (EF9345, Z80) | logiciel en caractères redéfinis, mêmes modes que l'Alice : bichrome 320×240 en cellules 8×10, quadrichrome 160×240 en cellules 4×10 de points doubles, position à la cellule près ; EF9345 passé en codes longs, recopie de l'écran par la ROM coupée | 2 (bichrome) ou 4 (quadrichrome) couleurs par cellule parmi 8 ; cellule entièrement opaque ou transparente ; 300 ou 400 caractères redéfinis pour toutes les frames | `vg5000-chars` (`.vgc` + `.vgf`, mêmes octets qu'`alice-chars`), `vg5000-asm` (routines Z80 relogeables sjasmplus + cassette `.k7` d'exemple : `CLOAD"SPRITE"` puis `CALL 20672`), `vg5000-basic` (BASIC du VG 5000 : bloc de code Z80, caractères et frames déposé par `READ`/`POKE` depuis des `DATA` décimales sous le haut de la mémoire, appelé par `CALL` ; `.bas` et cassette `.k7` tokenisée ; option `memoire=16`, `32` ou `48`) | **validé par émulateur** (MAME 0.264, `vg5k`, BASIC 1.1 et 1.0, 16, 32 et 48 Ko ; programme BASIC tapé au clavier ou chargé par `CLOAD`) |
| Exelvision EXL 100 (TMS3556, TMS7020) | logiciel dans le mode graphique du TMS3556 : 320×250 (aucun sprite matériel ; modes texte, mosaïque et mixte exclus), position au groupe de 8 points en x, à la ligne en y | 8 couleurs par point, sans attribut ni bloc ; palette imposée ; transparence par masque | `exl100-bitmap` (`.exb` : masque et trois plans bleu, vert, rouge par groupe de 8 points), `exl100-asm` (routine TMS7020 `EXLDRW` relogeable, source TI/Exelmax, octets du mini-assembleur interne ; programme d'exemple de 768 octets au plus en `>C500`, lancé par `CALL EXEC(50432)` sous ExelBASIC), `exl100-basic` (programme ExelBASIC à taper : code TMS7020 déposé par `CALL POKE`, page mixte du TMS3556 construite dans la VRAM libre — bande graphique sous et sur des rangées de texte —, frames redéposées par `CALL POKE`, affichage par `CALL EXEC` ; options `reserve`, `exemple`, `frames`, `cartouche=basic\|basicplus`) | **validé par émulateur (MAME 0.264 et DCExel 2024.05.12)** (MAME : pilote `exl100` préliminaire, cartouche ExelBASIC ; `exl100-asm` : programme écrit en RAM par le script ; `exl100-basic` : programme tapé touche par touche puis `RUN` ; DCExel sous wine : mêmes cas, programmes tapés, 0 pixel différent) ; `cartouche=basicplus` (ExelBASIC+, qui ne démarre pas dans MAME) : **validé par émulateur (DCExel 2024.05.12)** |
| Mattel Aquarius et Aquarius II (Z80, écran texte) | logiciel en **blocs semi-graphiques** de la ROM (aucun bitmap, caractère redéfinissable ni sprite matériel) : 320×192 en cellules 8×8 de 2×3 blocs (rangées de 3, 2, 3 lignes), rangées 1 à 24, position à la cellule près | 2 couleurs par cellule parmi 16 (encre et papier, octet de couleur en `$3400`) ; chaque bloc uni ; cellule entièrement opaque ou transparente ; réparation assistée par couleur majoritaire | `aquarius-blocks` (`.aqf` : code semi-graphique et couleur par cellule, `$00 $FF` transparente), `aquarius-asm` (routine Z80 `aq_draw` relogeable pour sjasmplus ; cassette `exemple.caq` : deux lignes BASIC de lancement puis le code, `CLOAD"SPRITE"` puis `RUN` ; option `memoire` 4, 8, 20 ou 36 Ko), `aquarius-basic` (programme BASIC sans code machine pour les ROM S1, S2 et l'Aquarius II : frames en `DATA` déposées sous le haut de la RAM, cellules écrites par `POKE`, `S`, `F`, `X`, `Y` → `R` ; texte `.bas` à taper et cassette `.caq` tokenisée) | **validé par émulateur** (MAME 0.264, `aquarius` ROM S2 et S1, `aquariusp`, `aquarius_ar`, `aquarius2` avec son BASIC étendu, 4 à 36 Ko ; `aquarius-basic` : programmes tapés et chargés par `CLOAD`, S2, S1, Aquarius II) |
| MSX2 (V9938) | sprites mode 2, 8×8 et 16×16 ; sprites composés (`hw-composite`, aussi MSX2+ et turbo R) : plans superposés ou combinés par OU, en grille de tuiles de 16×16 ou 8×8 jusqu'à 256×208 | une couleur par ligne de sprite, palette 16 parmi 512, 8 par ligne et combinaison OU (bit CC) dans les scènes ; composés : image en codes 0–15 répartie entre 8 plans au plus (4 en OU, 15 couleurs par ligne avec les codes 1, 2, 4, 8) ; une tuile occupée d'un plan = un sprite matériel avec sa table de couleurs, 32 en tout et 8 par rangée de tuiles | `msx2-sprites` (motifs, couleurs avec bit CC posé, palette, tables de couleurs des scènes), `msx2-rom`, `msx-basic-sprites` (MSX-BASIC + `.dsk` ; composés : `COLOR SPRITE$` par plan ou par tuile, bit CC) | **validé par émulateur** (msxec et openMSX 19.1 ; OU arbitré par openMSX ; composés et grille sur MSX2, MSX2+ et turbo R) |
| MSX2 (V9938) | logiciel SCREEN 5 à 8 (256 ou 512 × 212) | 16 ou 4 couleurs parmi 512 (SCREEN 5–7), 256 couleurs fixes 3-3-2 (SCREEN 8) | `msx2-bitmap` (+ masque, palette `.pal`), `msx2-bitmap-asm` (routine Z80 + cartouche), `msx-basic` (MSX-BASIC + `.dsk`, `DEFUSR`/`USR`) | **validé par émulateur** (openMSX 19.1, C-BIOS MSX2) |
| Amiga OCS/ECS | sprites matériels 16 pixels de large, simples ou attachés ; objets de 16 à 64 pixels en paires attachées juxtaposées (`hw-composite`, 1 à 4 colonnes) | 3 ou 15 couleurs + transparent parmi 4096 (registres 17–31 communs aux colonnes) | `amiga-sprite` (structure DMA, paire attachée, colonnes et manifeste), `amiga-amos` (programme AMOS Basic tokenisé + banque de sprites, `.abk`, listing, disquette `.adf` ; 256 lignes au plus, `Set Sprite Buffer` au-delà de 126), `amiga-amospro` (le même pour AMOS Professional 2.00) | **validé par émulateur** (FS-UAE 3.0.3, A500, Kickstart 1.3, colonnes attachées comprises ; `amiga-amos` exécuté par AMOS The Creator V1.2, `amiga-amospro` par AMOS Professional 2.00) |
| Atari Falcon 030 | logiciel 320×240 : 256 couleurs (8 bitplans) et couleur vraie 16 bits | 256 parmi 262 144, ou 65 536 couleurs (RGB 565) | `falcon-sprite`, `falcon-asm` (routines 68000 + `.prg`) | **validé par émulateur** (Hatari 2.4.1, TOS 4.04) |
| Amiga OCS/ECS (logiciel) | bitplans 320×256 (5 ou 4 plans) et 640×256 (4 plans) | 32 ou 16 couleurs parmi 4096, largeur multiple de 16 | `amiga-planar` (plans + masque en ordre ILBM, fichiers IFF, palette), `amiga-asm` (routine 68000 + exécutable AmigaDOS), `amiga-amos` et `amiga-amospro` (bobs AMOS Basic ou AMOS Professional, aussi en EHB et HAM6) | **validé par émulateur** (FS-UAE 3.0.3, A500 ; `amiga-amos` dans AMOS The Creator V1.2, `amiga-amospro` dans AMOS Professional 2.00) |
| Amiga AGA | sprites matériels 16, 32 ou 64 pixels, simples ou attachés ; objets en paires attachées juxtaposées (`hw-composite-16/32/64`, 1 à 4 colonnes de la largeur FMODE) | 3 ou 15 couleurs + transparent parmi 16,7 millions (24 bits), banques BPLCON4 (banque OSPRM commune aux colonnes) | `amiga-aga-sprite` (structures larges, palette 24 bits ; colonnes et manifeste, option `osprm`) | **validé par émulateur** (FS-UAE 3.0.3, A1200, colonnes attachées comprises) |
| Amiga AGA (logiciel) | bitplans 320×256 (8 plans) | 256 couleurs parmi 16,7 millions | `amiga-planar`, `amiga-asm` | **validé par émulateur** (FS-UAE 3.0.3, A1200) |
| Acorn Archimedes | logiciel modes 9 (320×256), 12 (640×256), 13 (320×256, 256 couleurs) | 16 parmi 4096 (VDU 19) ou 256 (palette par défaut) | `archimedes-sprite` (masque + données, palette), `archimedes-asm` (routine ARM2 + programme pour &8000) | **validé par émulateur** (MAME 0.264, aa310, RISC OS 3.10) |
| Atari ST / STE | logiciel basse (320×200) et moyenne (640×200) résolution | 16 ou 4 couleurs parmi 512 (ST) ou 4096 (STE), largeur multiple de 16 | `atari-planar` (bitplans + masque, palette), `atari-asm` (routine 68000 + `.prg`) | **validé par émulateur** (Hatari 2.4.1, ST et STE) |
| ZX Spectrum Next | sprites matériels 16×16 en 8 bits et 4 bits ; sprites relatifs (`hw-composite-8bit`, `hw-composite-4bit`) : ancre + relatifs, groupe composite ou unifié | 256 ou 16 entrées parmi 512 couleurs, index transparent $E3 / 3, 128 sprites, ≥ 100 par ligne (scène) ; relatifs : image de 16×16 à 128×128 découpée en tuiles 16×16, offset de palette par tuile en 4 bits | `next-sprites` (motifs, palette `.nxp`, attributs `.att` des sprites relatifs), `next-nex` (programme d'exemple) | **validé par émulateur** (CSpect 4.5.1, sprites relatifs compris) |
| PC MCGA / VGA | logiciel mode 13h (320×200) | 256 couleurs parmi 262 144 (DAC 6 bits) | `vga-linear` (masque + couleur, palette `.pal`), `vga-asm` (routine x86 + `.COM`) | **validé par émulateur** (DOSBox 0.74-3) |
| PC CGA | logiciel 160×100 (texte 80×25 reprogrammé, 2 pixels par cellule) et 320×200 (modes 4 et 5) | 16 couleurs RGBI ; 320×200 : fond libre + un des six jeux de la carte (liste « Palette du mode ») | `cga-linear` (masque + donnée, `.pal` = mode BIOS et `3D9h`), `cga-asm` (routines x86, attente du retour de balayage contre la neige en 160×100, + `.COM`), `pc-gwbasic` (GW-BASIC 3.23 : `PUT` masqué au pixel en 320×200, `PEEK`/`POKE` des attributs en 160×100) | **validé par émulateur** (DOSBox 0.74-3, `machine=cga` ; neige non émulée ; `pc-gwbasic` exécuté par GW-BASIC 3.23) |
| PC EGA | logiciel mode 0Dh (320×200) et mode 10h (640×350), quatre plans | 0Dh : 16 couleurs RGBI (palette du BIOS) ; 10h : 16 couleurs libres parmi 64 (128 Ko de mémoire vidéo) | `ega-planar` (masque + plans 0 à 3, `.pal` des 16 registres en 10h), `ega-asm` (routine x86 par *Map Mask* / *Read Map Select* + `.COM`), `pc-gwbasic` (GW-BASIC 3.23, `SCREEN 7` et `SCREEN 9`, `PUT` masqué au pixel, `PALETTE`) | **validé par émulateur** (DOSBox 0.74-3, `machine=ega` ; `pc-gwbasic` exécuté par GW-BASIC 3.23) |
| Tandy 1000 | logiciel 160×200 et 320×200 (modes BIOS 08h et 09h, toute la famille) et Video II 640×200 (SL/TL/RL, mode non documenté programmé sans `TANDY11`) | 16 registres de palette libres parmi les 16 couleurs RGBI | `tandy-linear` (masque + donnée par octet, entrelacement selon le mode, `.pal` des 16 registres), `tandy-asm` (routine x86 + `.COM` qui vérifie la machine et la mémoire avant de mettre le mode en route) | **validé par émulateur** en 160×200 (DOSBox) et 320×200 (DOSBox + DOSBox-X) ; **validé par tests** en 640×200 (second modèle du mode dans DOSBox-X ; règles relevées dans 86Box, non vérifiées sur un SL/TL/RL) |
| Oric-1 / Atmos | logiciel HIRES 240×200 | encre/papier des attributs de la ligne, 8 couleurs, largeur multiple de 6 | `oric-hires` (masque + données), `oric-asm` (routine 6502 + cassette `.tap`), `oric-basic`/`oric-basic-ext` (BASIC + cassette `.tap`, `CALL` ou `!`) | **validé par émulateur** (Oricutron, Atmos) |
| Thomson MO5, TO7, TO7/70, TO8, TO9 | logiciel 320×200 attributs 8×1 ; TO8 : aussi bitmap 4 (320×200) et bitmap 16 (160×200) | 2 couleurs par groupe 8×1 parmi 16 (8 sur TO7) ; TO8 : 4 ou 16 couleurs parmi 4096 (EF9369) | `thomson-linear` (banques forme/couleur + masque, palette TO8), `thomson-asm` (routine 6809 + cartouche), `thomson-basic` (BASIC 1.0, `EXEC`) | **validé par émulateur** (dcmoto 2026.01.14) sauf TO7 8 couleurs (vecteurs) |
| DAI Personal Computer | logiciel 352×260, 176×130, 88×65 | 16 couleurs (2 par champ 8×1, masque par champ) ou 4 registres parmi 16 | `dai-linear` (+ masque, registres `.pal`), `dai-asm` (routine 8080 + programme pour &1000), `dai-basic` (BASIC V1.1, `CALLM`) | **validé par émulateur** (MAME 0.264, dai) |
| Enterprise 64/128 (Nick) | logiciel mode PIXEL 640/320/160/80 × 256 | 2, 4 ou 16 couleurs parmi 256 (couleurs 8–15 = bloc FIXBIAS commun), ou 256 couleurs directes | `ep-linear` (+ masque, palette de LPT), `ep-asm` (routine Z80 + application EXOS de type 5), `ep-basic` (IS-BASIC, `USR`) | **validé par émulateur** (MAME 0.264, ep128 et ep64 ; sur l'Enterprise 64, `--opt memoire=64`) |
| MSX2+ (V9958) | logiciel SCREEN 12 (256×212, YJK) et SCREEN 10/11 (YJK + palette) ; modes du MSX2 : sprites matériels mode 2, logiciel SCREEN 5 à 8 | 19 268 couleurs, chrominance commune par groupe de 4 pixels, masque par groupe ; sprites : comme le MSX2 | `msx2plus-yjk` (masque + octets VRAM), `msx2plus-rom` (routine Z80 + cartouche) ; `msx2plus-yae`, `msx2plus-yae-asm` ; `msx2-sprites`, `msx2-rom`, `msx2-bitmap`, `msx2-bitmap-asm` | **validé par émulateur** (openMSX 19.1, C-BIOS MSX2+) |
| MSX turbo R (V9958, comme le MSX2+) | logiciel SCREEN 12 (256×212, YJK) et SCREEN 10/11 ; sprites matériels mode 2 ; SCREEN 5 à 8 | idem MSX2+ ; pas de 512×512 en 256 couleurs (correction du cahier) | `msx2plus-yjk`, `msx2plus-rom` (la cartouche passe en R800) ; `msx2plus-yae`, `msx2plus-yae-asm` ; `msx2-sprites`, `msx2-rom`, `msx2-bitmap`, `msx2-bitmap-asm` | **validé par émulateur** (openMSX 19.1, Panasonic FS-A1GT, en Z80 et en R800) |
| SAM Coupé | logiciel MODE 1 à 4 | MODE 1/2 : attributs 8×8 / 8×1 (2 couleurs de la même moitié de la CLUT) ; MODE 3 : 512×192, 4 couleurs ; MODE 4 : 16 couleurs ; parmi 128 | `sam-linear` (+ masque, attributs, CLUT), `sam-asm` (routines Z80 + `.sbt`), `sam-basic`/`sam-basic-ext` (SAM BASIC + disquette `.mgt`, `CALL` ou procédures) | **validé par émulateur** (SimCoupe 1.2.15) |
| Sinclair QL | logiciel MODE 4 (512×256) et MODE 8 (256×256) | 4 ou 8 couleurs fixes, position au mot près | `ql-linear` (+ masque), `ql-asm` (routine 68008 + programme relogeable), `ql-basic` et `ql-basic-ext` (SuperBASIC, `CALL` ou procédure `SPRITE`) | **validé par émulateur** (sQLux) |
| Apple //e | logiciel haute résolution (140×192, 6 couleurs NTSC), basse et double basse résolution (40×48, 80×48 blocs), double haute résolution (140×192, 16 couleurs) | groupes de couleurs par octet (HGR), largeur et position multiples de 7 points (HGR, DHGR) ; aperçu NTSC dans la vue | `a2-hgr`, `a2-lores`, `a2-dhgr`, `a2-asm` (routines 6502 + programme pour $6000), `a2-basic` et `a2-basic-ext` (Applesoft, `CALL` ou `&` ; HGR, LGR, DLGR) | **validé par émulateur** (MAME 0.264, apple2e) |
| Picocomputer 6502 (RP6502) | sprites matériels du VGA : mode 5 (1, 2, 4, 8 bits par pixel, taille commune 8 à 512 ou personnalisée 4 à 64) et mode 4 (16 bits, 1 à 128) | palette RGB555 par sprite (alpha = transparence) ; mode 4 : couleur directe RGB555 + masque | `rp6502-xram` (images et palettes en XRAM), `rp6502-asm` (programme 65C02 ca65 + ROM `.rp6502` prête), `rp6502-basic` (Microsoft BASIC, sprites par `POKE`) ; méta-sprites (`hw-composite-1/2/4/8bpp`) : tuiles de 64×64 au plus du mode 5 personnalisé, une entrée du tableau par tuile | **validé par émulateur** (RP6502-EMU v0.44, méta-sprites compris) |
| Apple IIGS | logiciel super haute résolution 320×200 : palette 0 sur tout l'écran, une palette par ligne (SCB, 16 palettes), ou mode remplissage ; 640×200 (mode 640) | 16 couleurs parmi 4096, ou 256 (16 × 16) avec une seule palette par ligne ; remplissage : index 0 = couleur du point de gauche ; 640 : 4 couleurs par colonne (sous-palettes) | `gs-shr` (+ masque, palettes ; octet de palette par ligne), `gs-asm` (routines 65816 cc65 + binaire pour $00:2000) | **validé par émulateur** (MAME 0.264, ROM 03 et ROM 01) ; mode 640 : validé par tests (MAME attribue les sous-palettes autrement qu'Apple) |

Toutes les machines éditables disposent aussi de l'export générique `png-atlas` (planche PNG, métadonnées TXT et JSON) et des **générateurs de code** `code-c`, `code-rust` et `code-python` : données natives plus fonction d'accès `frame(i)`, dont la compilation est vérifiée par les tests.

Les niveaux de vérification :
- « validé par tests (vecteurs) » : l'encodeur est confronté à des vecteurs de référence calculés à partir de la documentation et à un décodeur inverse ;
- « validé par émulateur » : l'outil `sprite-verify` exécute l'export dans l'émulateur et compare l'écran pixel par pixel, ou octet par octet pour SimCoupe (0 écart obtenu).

**Aucun export n'a encore été vérifié sur une machine réelle.** Le détail, mode par mode, se trouve dans [`docs/hardware/support-matrix.md`](docs/hardware/support-matrix.md) (fichier généré) ; les sources, corrections du cahier et vérifications sont dans [`docs/hardware/verification.md`](docs/hardware/verification.md).

### Fonctionnalités disponibles

- **Projet** : planches, sprites, plusieurs animations par sprite, frames, palettes partagées, couleurs propres à un sprite (registres individuels), origine, événements par frame.
- **Dessin** : pinceau carré ou rond de taille réglable, gomme, ligne, ligne brisée, rectangle (vide ou plein), cercle, ellipse (vide ou pleine), arc, polygone libre ou régulier, remplissage en 4- ou 8-connexité, aérographe (débit en points par seconde, graine reproductible), pipette, sélection avec copier/couper/coller/déplacer.
- **Transformations** : décalage de *n* pixels (avec ou sans bouclage), miroirs, rotation de 90° ou d'un angle quelconque (au plus proche voisin), redimensionnement du canevas ou mise à l'échelle d'un sprite ou d'une planche entière. Les filtres flou et netteté sont **réindexés** dans les couleurs autorisées.
- **Contraintes** : *mode strict* (toute opération qui créerait une erreur est refusée), *mode assisté* (l'opération passe, un avertissement s'affiche et une réparation annulable est proposée) et, pour le Spectrum, *mode attributs* (color clash géré comme sur la machine : la couleur peinte devient l'encre du bloc 8×8, qui garde toujours une seule encre et un seul papier). Les diagnostics sont localisés au sprite, à l'animation, à la frame et au bloc.
- **Animation** : timeline à vignettes, insertion, duplication, suppression et réordonnancement des frames, lecture et pause, image par image, boucle, ping-pong ou lecture unique, sens inverse, FPS réglable, table lumineuse (*onion skin*).
- **Affichage** : zoom entier pixel-perfect, ratio de pixel du mode respecté (pixels 2:1 en C64 multicolore et en CPC mode 0), grille réglable (par défaut celle des blocs d'attributs), fond en damier dont les cases ont la taille des blocs d'attributs (8×8 sur Spectrum) ou fond uni, voile en damier des blocs (touche K), coordonnées et valeur du pixel sous le curseur.
- **Scènes et sprites composites** (menu Scènes, Ctrl+E) : placement de frames sur l'écran de la machine, priorité d'affichage, déplacement à la souris ; vérification du nombre total de sprites, des sprites par ligne de balayage (lignes en surcharge en rouge), de la taille commune et du color clash de l'image assemblée.
- **Palette** : copie d'une entrée vers une autre, retouche en teinte/saturation/valeur (TSV) et dégradé entre deux entrées, chaque couleur étant arrondie à une couleur réellement disponible (palette physique, registres de base HAM, palette de SCREEN 10/11) et chaque opération formant une seule étape d'annulation ; règles du mode respectées (palette imposée : outils indisponibles ; Extra Half-Brite : la demi-teinte suit ; Enterprise : entrées 0 à 7 ; index transparent jamais modifié). **Palette temporaire** de 1 à 256 couleurs dans les modes en couleur directe (PC, HAM6, HAM8…), enregistrée avec le projet mais jamais exportée : clic = encre gauche, clic droit = encre droite, dégradés quantifiés au mode, et en HAM dégradés « en escalier » (une seule composante change d'une couleur à la suivante, chaque pixel après le premier est un pixel « modifier »).
- **Historique** : annuler/rétablir sur 256 étapes (le cahier en exige au moins 32) ; un trait continu compte pour une seule étape.
- **Conversion** entre machines, avec aperçu des pertes avant confirmation, réparation optionnelle du color clash, et annulation possible.
- **Import PNG** avec quantification (projection sur la palette, ou nouvelle palette par *median cut*) et découpe en cellules.
- **Format de projet** `.rsprite` : JSON versionné (version 3 ; les versions 1 et 2 sont migrées au chargement), sauvegarde atomique, refus explicite des versions futures.
- **CLI** `sprite-cli` : profils, validation, conversion, import et export, sans interface graphique.
- **Langues** : anglais (par défaut), français, allemand et espagnol, au choix dans Fichier > Préférences (enregistré dans `~/.config/sprite-editor/config.toml`, ou `%APPDATA%\SpriteEditor\config.toml` sous Windows) ; la langue s'applique à l'interface, aux diagnostics et aux commentaires des fichiers exportés (BASIC en ASCII, limites de ligne respectées).

## Installation

Prérequis : Rust stable (testé avec la 1.93) et, sous Linux, un bureau X11 ou Wayland avec OpenGL et `libxkbcommon`. Ces bibliothèques sont chargées dynamiquement à l'exécution et sont présentes sur une installation de bureau standard (vérifié sous Ubuntu 24.04 en X11). Aucun paquet `-dev` n'a été nécessaire pour compiler dans cet environnement.

**Installer sur une autre machine Linux** : `scripts/package-linux.sh`
produit dans `dist/` une archive prête à installer
(`sprite-editor-<version>-linux-x86_64.tar.gz` : éditeur, `sprite-cli`,
manuels PDF, lanceur et icône, `install.sh` qui installe dans `~/.local`
sans droits administrateur) et l'archive des sources du commit courant,
avec leurs sommes SHA-256. Le `README.md` de l'archive
([`packaging/linux/README.md`](packaging/linux/README.md)) liste les paquets
d'exécution par distribution (Debian/Ubuntu, Fedora, Arch), la glibc
demandée (2.30 avec zig et `cargo-zigbuild`, qui lient pour la glibc 2.31 ;
2.39 en compilation native sous Ubuntu 24.04 ; sinon compiler depuis les
sources) et, à titre facultatif, les assembleurs et émulateurs :
ils ne servent pas à l'édition ni à l'export.

**Windows 10 et 11** : `scripts/package-windows.sh` compile depuis Linux
(cible `x86_64-pc-windows-gnu`, zig comme éditeur de liens et compilateur
de ressources) et produit `sprite-editor-<version>-windows-x86_64.zip`
(exécutables sans DLL supplémentaire, icône intégrée, manuels,
`installer.cmd` qui installe dans `%LOCALAPPDATA%\Programs` sans droits
administrateur, avec raccourci et désinstallation depuis les Paramètres) et
`sprite-editor-<version>-src.zip`. Le `LISEZMOI.md` de l'archive
([`packaging/windows/LISEZMOI.md`](packaging/windows/LISEZMOI.md)) explique
aussi la compilation sous Windows (rustup et Build Tools de Visual Studio).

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
sprite-cli exporters heros.rsprite --options      # options --opt de chaque exporteur
sprite-cli export heros.rsprite --format cpc-basic-ext --opt frames=0-3 --opt adresse=&9000 --out build/
sprite-cli export heros.rsprite --format zx-boriel --out build/   # source Boriel ZX Basic
sprite-cli export perso.rsprite --format msx-basic-sprites --opt screen=5 --out build/
sprite-cli export decor.rsprite --format msx-basic --opt frames=0-1 --out build/   # SCREEN 5–8, 10, 12
sprite-cli export ballon.rsprite --format c64-basic-sprites --out build/   # .bas (petcat) + .prg
sprite-cli export lutin.rsprite --format ql-basic-ext --out build/   # SuperBASIC : SPRITE n,x,y,f
sprite-cli export pomme.rsprite --format a2-basic-ext --out build/   # Applesoft : & n,x,y,f
sprite-cli export oric.rsprite --format oric-basic-ext --out build/   # BASIC Atmos : ! n,x,y,f
sprite-cli export sam.rsprite --format sam-basic --out build/        # SAM BASIC : CALL b,n,x,y,f
sprite-cli export mo5.rsprite --format thomson-basic --out build/    # BASIC 1.0 : POKE puis EXEC B
sprite-cli export dai.rsprite --format dai-basic --out build/        # BASIC V1.1 : POKE puis CALLM B
sprite-cli export cga.rsprite --format pc-gwbasic --out build/      # GW-BASIC 3.23 : GOSUB, PUT ou POKE
sprite-cli export ep.rsprite --format ep-basic --out build/          # IS-BASIC : POKE puis Z=USR(B,0)
sprite-cli export pico.rsprite --format rp6502-basic --out build/    # Microsoft BASIC du Picocomputer : GOSUB position/image
sprite-cli export fusee.rsprite --format cpcplus-basic --out build/  # Locomotive BASIC 1.1 du CPC Plus : s=..:f=..:x=..:y=..:GOSUB
sprite-cli export vaisseau.rsprite --format amiga-amos --out build/  # AMOS Basic tokenisé (.AMOS + banque, .abk, .adf) : Sprite ou Bob
sprite-cli export vaisseau.rsprite --format amiga-amospro --out build/  # le même pour AMOS Professional 2.00
sprite-cli export robot.rsprite --format hector-forth --out build/    # Forth en ROM de l'Hector : X Y S F T AFFICHE (.fth + cassette .for)
sprite-cli export lynx.rsprite --format lynx-asm --out build/      # Lynx : routine Z80 + cassette exemple.tap (MLOAD "EXEMPLE")
sprite-cli export lynx.rsprite --format lynx-basic --out build/    # Lynx BASIC : LOAD "SPRITES", RUN ; S=..  F=..  X=..  Y=..  GOSUB (une instruction par ligne)
sprite-cli export atari.rsprite --format atari-basic --out build/   # Atari BASIC : taper le _lst.txt (ou ENTER/LOAD avec un DOS), RUN ; R=USR(B,S,F,X,Y)
sprite-cli export dragon.rsprite --format dragon-basic --out build/  # Dragon BASIC : CLOAD"SPRITES" (ou taper le .bas), RUN ; POKE B+2,S:POKE B+3,F:R=USR0(X+256*Y)
sprite-cli export joueur.rsprite --format atari-pmg-asm --out build/ --opt memoire=16  # Atari 600XL : atari_pm.s + exemple.s (vasm6502_oldstyle -Fbin -o exemple.xex exemple.s)
sprite-cli export dragon.rsprite --format dragon-asm --out build/ --opt memoire=64  # Dragon 64 : dragon_draw.s + exemple.cas (EXEC 48000, CLOADM"EXEMPLE", EXEC)
sprite-cli export elk.rsprite --format electron-asm --out build/  # Acorn Electron : electron_draw.s + exemple.uef (*RUN EXEMPLE ; memoire=plus3 : *TAPE d'abord)
sprite-cli export elk.rsprite --format electron-basic --out build/  # BBC BASIC : CHAIN "SPRITES" (ou taper le .bas) ; S%=s:F%=f:X%=x:Y%=y:R%=USR(C%) AND 255
sprite-cli export alice.rsprite --format alice-asm --out build/ --opt memoire=32  # Alice 90 : alice_sprite.s + exemple.c10 (CLOADM puis EXEC)
sprite-cli export alice.rsprite --format alice-basic --out build/  # Micro Color BASIC : CLOAD"SPRITES" puis RUN (ou taper le .bas) ; S=s:F=f:X=x:Y=y:GOSUB d
sprite-cli export vg5000.rsprite --format vg5000-asm --out build/  # VG 5000 : vg5000_sprite.asm + exemple.k7 (CLOAD"SPRITE" puis CALL 20672)
sprite-cli export vg5000.rsprite --format vg5000-basic --out build/  # BASIC du VG 5000 : CLOAD"SPRITE" puis RUN (ou taper le .bas) ; S=s:F=f:X=x:Y=y:GOSUB d
sprite-cli export aquarius.rsprite --format aquarius-asm --out build/  # Aquarius : aquarius_sprite.asm + exemple.caq (CLOAD"SPRITE" puis RUN)
sprite-cli export aquarius.rsprite --format aquarius-basic --opt memoire=20 --out build/  # Aquarius : programme BASIC .bas + .caq (CLOAD"SPRITE" puis RUN)
sprite-cli export exl100.rsprite --format exl100-asm --out build/  # EXL 100 : exl100_draw.asm + exemple.bin (en >C500, puis CALL EXEC(50432) sous ExelBASIC)
sprite-cli export exl100.rsprite --format exl100-basic --out build/  # ExelBASIC : taper le .bas puis RUN ; S=s:F=f:X=x:Y=y:GOSUB d
sprite-cli convert heros.rsprite --machine cpc --mode sw-mode0 --repair heros-cpc.rsprite
sprite-cli import-png perso.png --machine c64 --mode hw-multicolor --rebuild-palette perso.rsprite
sprite-cli --lang fr matrix --format markdown --output docs/hardware/support-matrix.md
```

Langue des messages, de l'aide et des commentaires exportés : `--lang en|fr|de|es`, sinon la variable `SPRITE_EDITOR_LANG`, sinon la langue choisie dans l'éditeur, sinon l'anglais.

### Vérification en émulateur

```bash
cargo run -p sprite-verify -- all
# ou une cible : spectrum, c64, cpc, cpcplus, msx1, msx2, msx2-or, msx2-sw, msx2plus, turbor, sam, amiga, aga, amiga-sw, archimedes, atari, dai, enterprise, enterprise-ep64, next, oric, thomson, vga
# turbor exige les ROM système d'un Panasonic FS-A1ST ou FS-A1GT dans ~/.openMSX/share/systemroms (ou $OPENMSX_SYSTEMROMS)
```

Prérequis : session graphique X11, ImageMagick (`import`), `xwininfo`,
`xkill`, Python 3 (envoi de touches XTest), sjasmplus, et selon les cibles :
`fuse-sdl` + `spectrum-roms`, VICE (`x64sc`), cpcec/msxec
(`~/Logiciels/cpcec/` ou variables `CPCEC`, `MSXEC`), `openmsx`,
`simcoupe`, FS-UAE (`fs-uae` ou `fsuae.fs-uae`) avec un Kickstart 1.3
(`~/Emulations/Amiga/Bios/kick13.rom` ou variable `AMIGA_KICKSTART`) et vasm
(`vasmm68k_mot`, variable `VASM`), Hatari avec une image TOS
(`tos.img` de `~/Emulations/Atari` ou de `/media/<utilisateur>/SHARE/bios/atarist`,
ou variable `ATARI_TOS` ; pour l'STE, une TOS 1.06 à 2.xx des mêmes dossiers ou
`ATARI_TOS_STE` ; pour le Falcon, une TOS 4.x des mêmes dossiers ou
`ATARI_TOS_FALCON` ; une TOS STE ou Falcon manquante fait échouer la cible), CSpect sous mono
(`~/Logiciels/ZXNext/CSpect.exe` ou variable `CSPECT`), dcmoto
(`~/Logiciels/Thomson/dcmoto-64/` ou variable `DCMOTO`) avec wine, Xephyr et
vasm 6809 (`vasm6809_oldstyle`, variable `VASM6809`), vasm 6800 (`vasm6800_oldstyle -m6803`, variable `VASM6800`, cibles `alice` et `alice-basic` (celle-ci sans vasm) avec MAME et `alice32.zip` lu en place, variable `ALICE_ROMPATH`), sjasmplus et MAME avec `vg5k.zip` lu en place pour les cibles `vg5000` et `vg5000-basic` (variable `VG5000_ROMPATH`), sjasmplus et MAME avec `aquarius.zip`, `aquariusp.zip`, `aquarius_ar.zip` lus en place pour la cible `aquarius` (variable `AQUARIUS_ROMPATH` ; jeu `aquarius2` complet pris dans `.variants/aquarius2.zip.e8ce522e` ou `AQUARIUS2_ZIP` par un lien temporaire), MAME seul avec les mêmes ROM pour la cible `aquarius-basic`, MAME avec `exl100.zip` et la cartouche `EXELBAS.ROM` lus en place pour les cibles `exl100` et `exl100-basic` (variable `EXL100_ROMPATH` ; aucun assembleur externe), DCExel (archive `dcexel_*.zip` de `~/Emulations/Exelvision/` ou variable `DCEXEL`, exécutable extrait dans `target/verify-cache/` ; sa licence réserve ses fichiers et captures à l'usage privé : rien n'en entre dans le dépôt) avec wine, Xephyr et les cartouches `EXELBAS.ROM` et `EXLBASPL.ROM` pour la cible `exl100-dcexel`, Oricutron
(`~/Emulations/Oric/oricutron/` ou variable `ORICUTRON` ; ROM `basic11b.rom`
dans ses `roms/` ou dans un jar JOric de `~/Emulations/Oric/`) et vasm 6502,
DOSBox et vasm x86 (`vasmx86_std`, variable `VASMX86` ; cible `gwbasic` : `GWBASIC.EXE` 3.23 lu en place dans l'image de sa disquette, variable `GWBASIC_DISK`, copié le temps d'un lancement dans `target/verify/` puis effacé), MAME avec les jeux
`aa310.zip` et `archimedes_keyboard.zip` (`~/.mame/roms`, `~/Téléchargements`
ou variable `ARC_ROMPATH`, copiés dans `target/verify-cache/`) et vasm ARM
(`vasmarm_std`, variable `VASMARM`) ; dcmoto et DCExel tournent dans un
écran Xephyr isolé et un préfixe wine jetable (`target/verify-cache/`). Les émulateurs ouvrent brièvement une
fenêtre **dans un écran Xephyr dédié** (Xephyr requis ; aucune fenêtre ni
touche simulée n'atteint le bureau ; les cibles `dai`, `enterprise` et `enterprise-ep64`
n'ouvrent aucune fenêtre : MAME `-video none`) ; la configuration de l'utilisateur
n'est pas modifiée.

Résultats, captures et rapports : `target/verify/<cible>/`.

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
  sprite-verify/    vérification des exports dans 13 émulateurs, affichage Xephyr isolé (outil)
examples/           projets d'exemple (.rsprite) : Spectrum, C64, scène MSX1
docs/
  requirements/traceability.md        exigences → composants → tests → statut
  hardware/verification.md            sources, arbitrages, corrections du cahier
  hardware/support-matrix.md          matrice générée depuis le code
  developer/architecture-decisions.md décisions d'architecture (ADR)
  user-manual/, developer-manual/     manuels LaTeX/TikZ
```

Les icônes de la barre d'outils proviennent de `imgs/icons.png`.

## Limites connues

- 44 profils de machines sont éditables (174 modes), dont dix-huit ajoutés hors cahier (Sinclair QL, Apple //e, Apple IIGS, Picocomputer 6502, PC CGA, PC EGA, Tandy 1000, Commodore Plus/4, Coleco ADAM, Micronique Hector, Camputers Lynx, Atari 600XL et 800XL, Dragon 32 et Dragon 64, Acorn Electron, Matra Alice 32 et Alice 90, Philips VG 5000, Exelvision EXL 100, Mattel Aquarius et Aquarius II) ; sur l'Aquarius, blocs semi-graphiques seulement (autres caractères de la ROM exclus), sprites positionnés à la cellule près, programme d'exemple qui ne revient pas au BASIC, commandes du BASIC étendu de l'Aquarius II non employées, pas encore d'export BASIC ; sur l'EXL 100, mode graphique seulement, sprites positionnés par groupe de 8 points, programme d'exemple et programme ExelBASIC qui ne reviennent pas au BASIC, bande graphique du programme BASIC limitée par la place que laisse le programme en VRAM, ExelBASIC+ vérifié dans DCExel seulement (il ne démarre pas dans MAME), pas d'image de cassette ; sur l'Alice et le VG 5000, sprites positionnés à la cellule près (8×10 points) seulement ; le programme BASIC du VG 5000 ne revient pas au BASIC (boucle finale) et ne peut plus rien afficher par `PRINT` ; toutes les familles du cahier sont éditables. SAM Coupé : MODE 1 à 4 ; Oric : couleurs par attributs de ligne gérés par le programme ; Thomson TO9 : mode attributs seulement ; Enterprise : modes PIXEL, LPIXEL et ATTRIBUTE ; DAI : modes graphiques 88 à 528 points ; MSX2+ et turbo R : SCREEN 12, SCREEN 10/11, sprites matériels et SCREEN 5 à 8 ; Apple IIGS : modes 320 (palette unique, palettes par ligne, remplissage) et 640 ; les images « 3200 couleurs » par rechargement des palettes ne sont pas modélisées.
- Non gérés : décalage EC et bit IC des sprites MSX2, réutilisation verticale des canaux Amiga ; dans une scène, règles propres au sprite (Hold-And-Modify, groupes SCREEN 10/11, groupes HGR de l'Apple //e) non vérifiées sur l'image composée.
- Routines assembleur Z80 (Spectrum, CPC et CPC Plus, SAM Coupé, MSX1 et Coleco ADAM en Graphic II, MSX2, MSX2+, Enterprise, Micronique Hector, Camputers Lynx, Philips VG 5000, Mattel Aquarius), 68000 (Atari ST, Falcon, Amiga), 68008 (Sinclair QL), 6809 (Thomson, Dragon 32 et 64), 6502 (Oric, Apple //e, Atari 600XL et 800XL, Acorn Electron), 6803 (Matra Alice 32 et Alice 90), TMS7020 (Exelvision EXL 100, mini-assembleur interne), 65816 (Apple IIGS), 8080 (DAI), x86 (PC CGA, EGA et VGA, Tandy 1000) et ARM2 (Archimedes), cartouches ou programmes d'exemple (CPC Plus, MSX1 (sprites matériels et Graphic II), Coleco ADAM et ColecoVision, Micronique Hector (cassette `.k7`), Camputers Lynx (cassette `.tap`), Atari 600XL et 800XL (binaire `.xex`), Dragon 32 et 64 (cassette `.cas`), Acorn Electron (cassette `.uef`), Matra Alice (cassette `.c10`), Philips VG 5000 (cassette `.k7`), Mattel Aquarius (cassette `.caq`), Exelvision EXL 100 (binaire à placer en `>C500`), MSX2, MSX2+, Next, Thomson, Oric, Atari, Amiga, PC CGA, PC EGA, PC VGA, Tandy 1000, Archimedes, SAM Coupé).
- Vérification en émulateur : tous les exports natifs rétro sauf `zx-scr`, le TI-99/4A (non émulé), le TO7 8 couleurs et la couleur de recouvrement de la paire multicolore de l'Atari 600XL et 800XL (MAME n'émule pas le OU) ; aucun export n'est validé sur matériel réel. La règle OU du MSX2 suit openMSX (msxec diverge sur les lignes sans plan à CC = 0, cas qui ne se présente pas dans un sprite composé, voir `verification.md`).
- Traductions anglaise, allemande et espagnole non relues par des locuteurs natifs ; mise en page des textes longs non vérifiée sur toutes les fenêtres ; exports traduits vérifiés par tests seulement (pas en émulateur) ; manuels en français.
- Outils de palette et palette temporaire : affichage vérifié par des tests sans fenêtre, mise en page non contrôlée à l'écran ; la palette temporaire n'est proposée qu'en couleur directe ; en HAM, le dégradé suit la droite RGB (pas d'interpolation TSV).
- Les boîtes de dialogue de fichiers passent par le portail XDG (`rfd`). Sans portail : passez le projet en argument de la ligne de commande pour l'ouvrir, et saisissez les chemins dans les champs texte des dialogues d'import et d'export. « Enregistrer sous » nécessite le portail.

## Feuille de route

1. **Jalon 2 (fait)** : CPC Plus, MSX2, Amiga OCS, TI-99/4A ; scènes et validation par ligne de balayage ; générateurs Rust/C/Python ; routine Z80 Spectrum ; vérification Fuse et VICE.
2. **Jalon 3 (fait)** : vérification en émulateur de CPC et CPC Plus (cpcec), MSX1/MSX2 (msxec et openMSX), SAM Coupé (SimCoupe) et Amiga (FS-UAE) ; routines Z80 CPC et SAM, cartouches d'exemple ; combinaison OU MSX2 ; sprites attachés Amiga ; SAM Coupé MODE 4.
3. **Jalon 4 (fait)** : Atari ST/STE (Hatari), Spectrum Next (CSpect), Thomson MO5/TO7/TO7-70/TO8 (dcmoto), Amiga AGA (FS-UAE A1200), Oric-1/Atmos (Oricutron) ; routines 68000, 6809, 6502 ; tous les émulateurs dans un affichage Xephyr isolé.
4. **Jalon 5 (en cours)** : MCGA/VGA (fait, DOSBox), TO9 en mode attributs (fait, dcmoto), Atari Falcon (fait, Hatari), Archimedes (fait, MAME), MSX2+ SCREEN 12 (fait, openMSX), turbo R (fait, modes du MSX2+ ; vérifié dans openMSX sur FS-A1GT), Enterprise mode PIXEL (fait, MAME), DAI modes graphiques (fait, MAME) ; SAM MODE 1–3 (fait, SimCoupe) ; modes bitmap du TO9 ; bitplans Amiga OCS/AGA et exemple 68000 exporté (fait, FS-UAE) ; modes logiciels CPC Plus (fait, cpcec) ; modes logiciels MSX2 SCREEN 5–8 (fait, openMSX) ; traduction en anglais (par défaut), allemand et espagnol (fait : interface, diagnostics, exports, CLI).

## Licence

MIT OR Apache-2.0.
