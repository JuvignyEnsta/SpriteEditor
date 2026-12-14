//! `sprite-verify` — vérification des exports natifs dans de vrais
//! émulateurs.
//!
//! Chaque cible génère le programme d'exemple de l'export (le même que celui
//! fourni à l'utilisateur), l'exécute dans un émulateur, capture l'écran et
//! le compare à un modèle de l'écran attendu, indépendant de l'émulateur :
//!
//! - `spectrum` : `zx-linear` + `zx_draw_masked`, Fuse (`fuse-sdl`) ;
//! - `c64` : `c64-raw`, VICE (`x64sc`, `-exitscreenshot`) ;
//! - `plus4` : `plus4-bitmap` + `plus4-asm` (programme `.prg` assemblé par
//!   vasm), haute résolution et multicolore, Plus/4 et C16, VICE (`xplus4`,
//!   ROM de l'utilisateur, voir [`plus4`]) ;
//! - `plus4-basic` : programme BASIC 3.5 `plus4-basic` (sans code machine),
//!   tokenisé par l'éditeur, sur le C16 et le Plus/4, haute résolution et
//!   multicolore, écran entier contre le modèle (voir [`plus4_basic`]) ;
//! - `c64-composite` : `c64-raw` en mode composé (contour haute résolution
//!   devant, corps multicolore, couche derrière ; X pair et impair), VICE ;
//! - `cpc`, `cpcplus` : `cpc-linear`/`cpc-asm`, `cpcplus-asic`/`cpcplus-cpr`,
//!   cpcec ;
//! - `cpcplus-composite` : méta-sprites du CPC Plus (`cpcplus-cpr` en mode
//!   `hw-composite-x1/x2/x4` : tuiles 16×16 juxtaposées, tuile omise, unité
//!   de X, 16 sprites sur les mêmes lignes), cpcec ;
//! - `msx1`, `msx2`, `msx2-or` : exports MSX dans msxec **et** openMSX
//!   (voir [`msxemu`]) ; `msx2-or` vérifie la combinaison OU (bit CC) ;
//!   `msx1` comprend aussi les cartouches Graphic II `msx1-g2-rom` (voir
//!   [`msx1_g2`]) ;
//! - `hector` : `hector-asm` (Micronique Hector HRX, MX40c, MX80c, HRX avec
//!   mini-disque) : cassette `.k7` assemblée par sjasmplus, chargée par la
//!   ROM (« 2 CASSETTE ») ; couleurs, demi-teinte, quatre décalages, bords
//!   et positions refusées, sprite 96×64 ; MAME (ROM de l'utilisateur lues
//!   en place, sans fenêtre ; voir [`hector`]) ;
//! - `hector-forth` : programmes `hector-forth` pour le Forth en ROM de
//!   l'Hector (HRX, MX40c, MX80c), cassette `.for` chargée par `1 LOAD` ou
//!   texte `.fth` tapé au clavier ; mémoire vidéo, capture, registres de
//!   couleur et fin du dictionnaire comparés au modèle ; MAME (voir
//!   [`hector_forth`]) ;
//! - `lynx` : `lynx-asm` (Camputers Lynx 48K, 96K et 128K) : cassette
//!   `.tap` assemblée par sjasmplus, chargée par `MLOAD` ; 8 couleurs et
//!   trous aux décalages 0, 3, 5 et 7, largeur impaire, bords et positions
//!   refusées, sprite 96×64 ; écran entier comparé au modèle ; MAME (ROM de
//!   l'utilisateur lues en place, sans fenêtre ; voir [`lynx`]) ;
//! - `lynx-basic` : `lynx-basic` (Camputers Lynx 48K, 96K et 128K) :
//!   cassette `.tap` (programme BASIC puis code machine), `LOAD` ou saisie
//!   au clavier, puis `RUN` ; exemple exporté, masque sur un fond aux 8
//!   couleurs, positions refusées et appels sans effet (`HL`), programmes
//!   proches de la limite de mémoire, 48K réel (16 Ko) ; programme en
//!   mémoire et écran entier comparés au modèle ; MAME (voir [`lynx_basic`]) ;
//! - `dragon` : `dragon-asm` (Dragon 32 et Dragon 64, VDG MC6847) :
//!   cassette `.cas` écrite par l'éditeur (binaire comparé à celui de
//!   vasm), chargée par `CLOADM` ; dix modes `PMODE`/CSS, décalages, bords
//!   et positions refusées, frame de 24 Ko en mode 64K ; mémoire chargée et
//!   écran entier comparés au modèle ; MAME (ROM de l'utilisateur lues en
//!   place, sans fenêtre, simulation PAL coupée ; voir [`dragon`]) ;
//! - `dragon-basic` : programmes `dragon-basic` (Extended Color BASIC)
//!   tapés au clavier ou chargés par `CLOAD`, puis lancés par `RUN` ;
//!   programme en mémoire comparé au programme tokenisé par l'éditeur,
//!   codes de `USR0` relevés, écran comparé au modèle ; PMODE 0 à 4, avec et
//!   sans DragonDOS, mode 64K du Dragon 64, refus en 32K, programme à la
//!   limite de la mémoire ; mêmes ROM que `dragon` (voir [`dragon_basic`]) ;
//! - `alice` : `alice-asm` (Matra Alice 32 et Alice 90, EF9345) : cassette
//!   `.c10` écrite par l'éditeur (binaire comparé à celui de vasm), chargée
//!   par `CLOADM:EXEC` ; bichrome et quadrichrome, cellules unies,
//!   transparentes et à motif, bords et positions refusées, jeux pleins
//!   (300 et 400 caractères) ; pilotes `alice32` (8 Ko, `-ramsize 24K`) et
//!   `alice90` ; mémoire chargée et écran entier comparés au modèle de
//!   l'EF9345 ; MAME (ROM de l'utilisateur lues en place, sans fenêtre ;
//!   voir [`alice`]) ;
//! - `alice-basic` : programmes `alice-basic` (Micro Color BASIC, sans code
//!   machine) tapés au clavier ou chargés par `CLOAD`, puis lancés ;
//!   programme en mémoire comparé au programme tokenisé par l'éditeur,
//!   codes rendus relevés, écran entier comparé au modèle de l'EF9345 ;
//!   bichrome et quadrichrome, `alice32` (8 Ko, `-ramsize 24K`) et
//!   `alice90`, jeux pleins, refus faute de RAM, programme à la limite de la
//!   mémoire ; mêmes ROM que `alice` (voir [`alice_basic`]) ;
//! - `vg5000` : `vg5000-asm` (Philips VG 5000, EF9345) : cassette `.k7`
//!   écrite par l'éditeur (binaire comparé à celui de sjasmplus), chargée
//!   par `CLOAD"SPRITE"` puis lancée par `CALL 20672` ; bichrome et
//!   quadrichrome, bords et positions refusées, jeux pleins (300 et 400
//!   caractères) ; pilote `vg5k`, BASIC 1.1 et 1.0, 16, 32 et 48 Ko ;
//!   interruptions de la ROM rétablies, recopie de l'écran coupée puis
//!   forcée (la page doit alors être détruite) ; mémoire chargée et écran
//!   entier comparés au modèle de l'EF9345 ; MAME (ROM de l'utilisateur
//!   lues en place, sans fenêtre ; voir [`vg5000`]) ;
//! - `vg5000-basic` : programmes `vg5000-basic` (bloc de code machine
//!   déposé par `POKE`, appelé par `CALL`) tapés au clavier ou chargés par
//!   `CLOAD`, puis lancés ; programme en mémoire comparé au programme
//!   tokenisé par l'éditeur, codes rendus relevés, boucle finale observée
//!   (ni écriture dans l'EF9345 ni recopie de l'écran), écran entier
//!   comparé au modèle de l'EF9345 ; bichrome et quadrichrome, BASIC 1.1 et
//!   1.0, 16, 32 et 48 Ko, jeux pleins, refus faute de RAM, programme à la
//!   limite de la mémoire ; mêmes ROM que `vg5000` (voir [`vg5000_basic`]) ;
//! - `aquarius` : `aquarius-asm` (Mattel Aquarius et Aquarius II, blocs
//!   semi-graphiques) : cassette `.caq` écrite par l'éditeur (binaire
//!   comparé à celui de sjasmplus), chargée par `CLOAD` et lancée par
//!   `RUN` ; ligne de lancement tapée au clavier et comparée aux octets
//!   tokenisés ; ROM S2 et S1, NTSC, PAL et arabe, Aquarius II si son jeu de
//!   ROM est accepté par MAME, 4 à 36 Ko ; bords et positions refusées,
//!   plus grand exemple tenant dans 4 Ko ; mémoire relue et écran entier
//!   (bordure comprise) comparés au modèle (voir [`aquarius`]) ;
//! - `aquarius-basic` : programmes `aquarius-basic` (BASIC sans code
//!   machine, `POKE` des blocs semi-graphiques) tapés au clavier ou chargés
//!   par `CLOAD`, puis lancés ; programme en mémoire comparé au programme
//!   tokenisé par l'éditeur, codes rendus relevés, `MEMSIZ` contrôlé, écran
//!   entier (bordure comprise) comparé au modèle ; ROM S2 et S1 et
//!   Aquarius II, 4 à 36 Ko, programme à la limite de 4 Ko, refus faute de
//!   RAM ; mêmes ROM que `aquarius` (voir [`aquarius_basic`]) ;
//! - `exl100` : `exl100-asm` (Exelvision EXL 100, TMS3556 en mode
//!   graphique) : binaire écrit en `>C500` par le script (chargement réel
//!   non émulé), lancé par `CALL EXEC(50432)` frappé sous ExelBASIC ;
//!   désassemblage de MAME comparé au listage du mini-assembleur, RAM, page
//!   graphique en VRAM et écran entier comparés au modèle ; 8 couleurs,
//!   largeur impaire, largeur de 320 points, bords et positions refusées,
//!   frame proche de la limite de la RAM libre ; MAME (pilote préliminaire,
//!   ROM et cartouche de l'utilisateur lues en place, sans fenêtre ; voir
//!   [`exl100`]) ;
//! - `exl100-basic` : programmes `exl100-basic` (code TMS7020 déposé par
//!   `CALL POKE`, page mixte du TMS3556) tapés touche par touche sous
//!   ExelBASIC puis lancés par `RUN` ; programme tokenisé relu en VRAM
//!   comparé à celui de l'éditeur, désassemblage du bloc déposé, codes
//!   rendus, page mixte relue en VRAM, zone des variables, RAM et écran
//!   entier comparés au modèle ; deux sprites et trois frames avec codes
//!   aux bords, frame proche de la limite du tampon, refus de l'export ;
//!   MAME (mêmes ROM que `exl100` ; voir [`exl100_basic`]) ;
//! - `exl100-dcexel` : contre-vérification des cas de `exl100` et
//!   `exl100-basic` dans DCExel (Windows, sous wine, dans Xephyr ; usage
//!   privé : captures gardées sous `target/verify`, résultats rapportés
//!   en texte seulement) ; programmes tapés par la simulation de clavier de
//!   DCExel (fichier texte), cartouche ExelBASIC ou ExelBASIC+ chargée par
//!   les menus ; écran 336 × 270 capturé à l'échelle 2 et comparé au modèle
//!   sans le décalage de MAME (voir [`exl100_dcexel`]) ;
//! - `electron` : `electron-asm` (Acorn Electron, ULA) : cassette `.uef`
//!   écrite par l'éditeur (binaire comparé à celui de vasm), chargée par
//!   `*RUN EXEMPLE` ; modes 0, 1, 2, 4 et 5, palettes modifiées, bords et
//!   positions refusées, Electron seul, avec Plus 1 et avec Plus 3 (`PAGE`
//!   &E00 ou &1D00) ; mémoire chargée et écran entier comparés au modèle ;
//!   MAME (ROM de l'utilisateur lues en place, sans fenêtre ; voir
//!   [`electron`]) ;
//! - `electron-basic` : programmes `electron-basic` (BBC BASIC II) tapés au
//!   clavier ou chargés par `LOAD`/`CHAIN` depuis la cassette `.uef`, puis
//!   lancés ; programme en mémoire comparé au programme tokenisé par
//!   l'éditeur, codes de `USR` relevés, écran entier comparé au modèle ;
//!   modes 0, 1, 2, 4 et 5, Electron seul, avec Plus 1 et avec Plus 3,
//!   refus faute de place, programme à la limite de la mémoire ; mêmes ROM
//!   que `electron` (voir [`electron_basic`]) ;
//! - `atari8` : `atari-pmg-asm` et `atari-bitmap-asm` (Atari 600XL et
//!   800XL, ANTIC et GTIA) : programmes `.xex` assemblés par vasm, injectés
//!   par le script Lua (MAME n'a pas de chargement rapide de `.xex`) ;
//!   joueurs ×1, ×2, ×4 et cinquième joueur en simple et double ligne,
//!   paires multicolores (couleur commune : celle de MAME), GRAPHICS 15, 7 et
//!   8 aux décalages et aux bords ; capture comparée à la scène ; pilotes
//!   `a800xl` et `a600xl` (16 Ko), ROM de l'utilisateur par liens
//!   symboliques temporaires (voir [`atari8`]) ;
//! - `atari-basic` : programmes `atari-basic` (Atari 600XL et 800XL, BASIC
//!   révision B intégré) tapés au clavier puis lancés par `RUN` ; programme
//!   en mémoire et `SAVE "C:"` comparés au `.BAS`, codes de `USR` relevés,
//!   capture comparée à la scène ; GRAPHICS 15, 7 et 8, joueurs simple et
//!   double ligne, cinquième joueur, paires multicolores, 16 et 64 Ko ;
//!   MAME, mêmes ROM que `atari8` (voir [`atari_basic`]) ;
//! - `adam` : `coleco-rom` (Coleco ADAM, TMS9928A) : sprites matériels
//!   simples, composés et en grille × couches, Graphic II logiciel masqué sur
//!   fond rayé ; MAME (pilote `adam`, ROM de l'utilisateur lues en place,
//!   sans fenêtre ; pilote `coleco` aussi si `coleco.zip` est présent) ;
//! - `adam-smartbasic` : programmes SmartBASIC v1.0 `adam-smartbasic`
//!   (routine Z80 qui appelle EOS) chargés depuis une disquette EOS ou tapés
//!   au clavier dans MAME (pilote `adam`), SmartBASIC extrait de l'archive
//!   TOSEC de l'utilisateur dans un répertoire temporaire (voir
//!   [`adam_smartbasic`]) ;
//! - `colecovision` : mêmes cas dans le seul pilote `coleco` de MAME
//!   (ColecoVision, BIOS `coleco.zip` lu en place ; échoue s'il manque) ;
//! - `msx1-composite` : sprites composés du TMS9918A (plans superposés,
//!   cartouche `msx1-rom` composée et limite de 4 sprites par ligne, motif
//!   vide compris), msxec et openMSX ;
//! - `msx2-composite` : sprites composés du V9938 (plans superposés ou
//!   combinés par OU, bit CC posé par l'export ; cartouche `msx2-rom`
//!   composée, limite de 8 sprites par ligne plans à CC = 1 compris, plan de
//!   base vide), msxec et openMSX ;
//! - `msx2-sw` : `msx2-bitmap` + `msx2_bmp_draw`, SCREEN 5 à 8 dans openMSX
//!   (C-BIOS MSX2) ;
//! - `msx2plus` : SCREEN 12 (YJK) dans openMSX (C-BIOS MSX2+) ;
//! - `sam` : `sam-linear`/`sam-asm`, SimCoupe (écran brut `SaveSSX`) ;
//! - `amiga` : `amiga-sprite` simple et attaché, FS-UAE (bloc d'amorçage
//!   ADF assemblé par vasm) ;
//! - `amiga-composite` : `amiga-sprite` en mode `hw-composite` (colonnes de
//!   paires attachées juxtaposées : 2 colonnes et copie déplacée, 4
//!   colonnes, 4 colonnes dont une omise), FS-UAE ;
//! - `aga` : `amiga-aga-sprite` 16/32/64 pixels, FS-UAE (A1200) ;
//! - `aga-composite` : `amiga-aga-sprite` en mode `hw-composite-16/32/64`
//!   (colonnes attachées AGA : 2 colonnes de 32 et copie déplacée, 4
//!   colonnes de 64, 4 colonnes de 64 dont une omise, 2 colonnes de 16 ;
//!   banques OSPRM 1, 2 et 3), FS-UAE (A1200) ;
//! - `amos`, `amospro` : `amiga-amos` et `amiga-amospro`, programmes
//!   AMOS lancés au démarrage par AMOS The Creator V1.2 ou AMOS
//!   Professional 2.00 (disquettes de l'utilisateur), FS-UAE (A500) ;
//!   `amos-tokens` et `amospro-tokens` : tables des mots-clés et
//!   retokenisation des programmes des disquettes, sans émulateur ;
//! - `stos` : `atari-stos`, programmes STOS Basic lancés au démarrage par
//!   STOS 2.6 (« STOS and Compiler ») ou STOS 2.5 (Mandarin) depuis une
//!   disquette temporaire, Hatari (ST TOS 1.02, STE TOS 2.06) ;
//!   `stos-tokens` : tables des mots-clés, retokenisation des programmes
//!   et réencodage des banques de sprites des archives, sans émulateur ;
//! - `dai` : `dai-linear` + `dai_draw_masked` (8080), MAME (dai, injection Lua,
//!   sans fenêtre) ;
//! - `dai-basic` : `dai-basic`, MAME (dai, programme tapé par `natkeyboard`,
//!   mémoire relue) ;
//! - `enterprise` : `ep-linear` + `ep_draw_masked`, MAME (ep128, injection
//!   Lua, sans fenêtre) ;
//! - `enterprise-ep64` : programme `ep-asm memoire=64` dans MAME (ep64 et
//!   ep128), frame à la limite, frame refusée, contre-épreuve ;
//! - `ep-basic` : `ep-basic`, MAME (ep128 + cartouche IS-BASIC, programme
//!   tapé par `natkeyboard`, mémoire et RAM vidéo relues, capture) ;
//! - `ep-basic-ep64` : `ep-basic` dans MAME (ep64 + cartouche), mesures de
//!   la mémoire de l'IS-BASIC ;
//! - `rp6502` : `rp6502-xram`/`rp6502-asm`, RP6502-EMU v0.44 (ROM écrite par
//!   l'éditeur, captures sans fenêtre) ;
//! - `rp6502-basic` : `rp6502-basic`, RP6502-EMU v0.44 + Microsoft BASIC
//!   officiel (programme installé sur le disque de l'émulateur, `RUN`) ;
//! - `rp6502-composite` : méta-sprites du RP6502 (tuiles du mode 5
//!   personnalisé, tuiles de bord réduites, tuile omise ; ROM `rp6502-asm`
//!   et exemple de `rp6502-basic` qui déplace toutes les tuiles),
//!   RP6502-EMU v0.44 sans fenêtre ;
//! - `archimedes` : `archimedes-sprite`/`archimedes-asm`, MAME (aa310,
//!   RISC OS 3.10, script Lua) ;
//! - `atari` : `atari-planar`/`atari-asm`, Hatari (disquette `AUTO`,
//!   console `hconsole`) ;
//! - `next` : `next-sprites`/`next-nex`, CSpect sous mono ;
//! - `next-composite` : sprites relatifs du Next (ancre + relatifs, groupe
//!   composite ou unifié, offsets de palette par tuile, miroirs et
//!   agrandissement de l'ancre, décalages −128 et +127, relatif sans ancre,
//!   ancre invisible), CSpect sous mono ;
//! - `oric` : `oric-hires`/`oric-asm`, Oricutron (copie privée, cassette) ;
//! - `thomson-basic` : `thomson-basic`, dcmoto (programme tapé par la
//!   simulation du clavier, depuis le presse-papiers) ;
//! - `sam-basic` : `sam-basic`/`sam-basic-ext`, SimCoupe (disquette `.mgt`
//!   tokenisée par l'éditeur, mémoire écran relue par `SaveSSX`) ;
//! - `oric-basic` : `oric-basic`/`oric-basic-ext`, Oricutron (cassette BASIC
//!   tokenisée par l'éditeur) ;
//! - `apple2` : `a2-hgr`/`a2-asm`, MAME (apple2e, haute résolution, rendu NTSC
//!   de MAME reproduit) ;
//! - `apple2gs` : `gs-shr`/`gs-asm`, MAME (apple2gs et apple2gsr1, super haute
//!   résolution 320×200) ;
//! - `ql` : `ql-linear`/`ql-asm`, sQLux (MODE 4 et MODE 8, ROM Minerva) ;
//! - `thomson` : `thomson-linear`/`thomson-asm`, dcmoto sous wine ;
//! - `cga` : `cga-linear`/`cga-asm`, DOSBox (`machine=cga` : 160×100 en
//!   16 couleurs et 320×200 avec ses six palettes) ;
//! - `ega` : `ega-planar`/`ega-asm`, DOSBox (`machine=ega` : 0Dh avec la
//!   palette du BIOS et avec des registres remappés, 10h avec deux
//!   palettes) ;
//! - `gwbasic` : `pc-gwbasic`, programmes exécutés par GW-BASIC 3.23 dans
//!   DOSBox (`machine=cga` et `ega` : 160×100, les six jeux du 320×200,
//!   0Dh, 10h, plus grand programme accepté, exemples livrés) ;
//!   `GWBASIC.EXE` lu en place dans l'image de sa disquette ;
//! - `tandy` : `tandy-linear`/`tandy-asm`, DOSBox-X (`machine=tandy` :
//!   Video II 640×200 en 16 couleurs, palette identité et remappée ; second
//!   modèle du mode, pas un SL/TL/RL : statut « validé par tests ») ;
//! - `vga` : `vga-linear`/`vga-asm`, DOSBox (mode 13h) ;
//! - exports BASIC (programme exporté complété de lignes de vérification) :
//!   `cpc-basic` (cpcec, disquette `.dsk`), `cpcplus-basic` (cpcec `-m3`,
//!   cartouche système, sprites de l'ASIC par `POKE`), `zx-basic` et `zx-boriel` (ZXSEC,
//!   cassette `.tap`), `msx-basic` et `msx-basic-bitmap` (msxec avec les ROM
//!   de Microsoft, openMSX turbo R ; disquette `.dsk`), `c64-basic` (VICE,
//!   `.prg`), `ql-basic` (sQLux, répertoire `MDV1`), `a2-basic` (MAME,
//!   saisie par le clavier naturel) ; sprites composés (tranche 6) :
//!   `c64-basic-composite` (VICE, trois couches, familles D et A, couches
//!   uniques) et `msx-basic-composite` (msxec avec les ROM de Microsoft,
//!   openMSX turbo R : plans superposés du MSX1, OU à 4 et 3 plans et
//!   superposition du MSX2).
//!
//! Tous les émulateurs à fenêtre tournent dans un serveur Xephyr dédié
//! ([`capture::display`]) : rien n'apparaît ni n'est capturé sur le bureau
//! de l'utilisateur ; les cibles `aquarius`, `aquarius-basic`, `dai`, `enterprise`, `adam`, `hector`, `lynx`, `lynx-basic`, `dragon`, `dragon-basic`, `alice`, `alice-basic`, `vg5000`, `vg5000-basic`, `exl100`, `exl100-basic`, `electron`, `electron-basic`, `atari8` et `atari-basic` n'ouvrent aucune fenêtre (MAME
//! `-video none`, capture par `video:snapshot()`). Prérequis : Xephyr, ImageMagick (`import`),
//! `xwininfo`, `xkill`, Python 3 (XTest), sjasmplus et les émulateurs des
//! cibles demandées. Usage : `cargo run -p sprite-verify -- [cible|all]`. Les
//! fichiers (sources, binaires, captures, rapport) sont écrits dans
//! `target/verify/<cible>/`. Code de sortie 0 si toutes les vérifications
//! demandées réussissent.

mod a2_basic;
mod adam;
mod adam_smartbasic;
mod aga;
mod aga_composite;
mod alice;
mod alice_basic;
mod amiga;
mod amiga_composite;
mod amiga_sw;
mod amos;
mod apple2;
mod apple2gs;
mod aquarius;
mod aquarius_basic;
mod archimedes;
mod atari;
mod atari8;
mod atari_basic;
mod c64;
mod c64_basic;
mod c64_basic_composite;
mod c64_composite;
mod capture;
mod cga;
mod cpc;
mod cpc_basic;
mod cpcplus;
mod cpcplus_basic;
mod cpcplus_composite;
mod dai;
mod dai_basic;
mod dragon;
mod dragon_basic;
mod ega;
mod electron;
mod electron_basic;
mod enterprise;
mod ep_basic;
mod exl100;
mod exl100_basic;
mod exl100_dcexel;
mod gwbasic;
mod hector;
mod hector_forth;
mod lynx;
mod lynx_basic;
mod msx;
mod msx1_composite;
mod msx1_g2;
mod msx2_composite;
mod msx2_sw;
mod msx2plus;
mod msx2plus_yae;
mod msx_basic;
mod msx_basic_composite;
mod msxemu;
mod next;
mod next_composite;
mod oric;
mod oric_basic;
mod plus4;
mod plus4_basic;
mod ql;
mod ql_basic;
mod rp6502;
mod rp6502_basic;
mod rp6502_composite;
mod sam;
mod sam_basic;
mod spectrum;
mod stos;
mod stx;
mod tandy;
mod thomson;
mod thomson_basic;
mod vg5000;
mod vg5000_basic;
mod vga;
mod zx_basic;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Résultat d'une vérification.
pub struct Outcome {
    /// Nom.
    pub name: &'static str,
    /// Succès.
    pub ok: bool,
    /// Détails (rapport texte).
    pub details: Vec<String>,
}

/// Répertoire de travail d'une vérification.
pub fn work_dir(name: &str) -> Result<PathBuf, String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/verify")
        .join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Prépare une commande d'émulateur sans fenêtre : variables `DISPLAY` et
/// `WAYLAND_DISPLAY` retirées, pilotes SDL « dummy » (MAME ouvre sinon une
/// fenêtre SDL même avec `-video none`).
pub fn headless(cmd: &mut Command) -> &mut Command {
    cmd.env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("SDL_VIDEODRIVER", "dummy")
        .env("SDL_AUDIODRIVER", "dummy")
}

/// Vrai si une commande est disponible.
pub fn has(cmd: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {cmd}")])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn main() -> ExitCode {
    let what = std::env::args().nth(1).unwrap_or_else(|| "all".into());
    let mut results = Vec::new();
    if what == "spectrum" || what == "all" {
        results.push(spectrum::run().unwrap_or_else(|e| Outcome {
            name: "spectrum",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "cpc" || what == "all" {
        results.push(cpc::run().unwrap_or_else(|e| Outcome {
            name: "cpc",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "cpcplus" || what == "all" {
        results.push(cpcplus::run().unwrap_or_else(|e| Outcome {
            name: "cpcplus",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "cpcplus-composite" || what == "all" {
        results.push(cpcplus_composite::run().unwrap_or_else(|e| Outcome {
            name: "cpcplus-composite",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "hector" || what == "all" {
        results.push(hector::run().unwrap_or_else(|e| Outcome {
            name: "hector",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "hector-forth" || what == "all" {
        results.push(hector_forth::run().unwrap_or_else(|e| Outcome {
            name: "hector-forth",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "lynx" || what == "all" {
        results.push(lynx::run().unwrap_or_else(|e| Outcome {
            name: "lynx",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "lynx-basic" || what == "all" {
        results.push(lynx_basic::run().unwrap_or_else(|e| Outcome {
            name: "lynx-basic",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "dragon" || what == "all" {
        results.push(dragon::run().unwrap_or_else(|e| Outcome {
            name: "dragon",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "atari8" || what == "all" {
        results.push(atari8::run().unwrap_or_else(|e| Outcome {
            name: "atari8",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "alice" || what == "all" {
        results.push(alice::run().unwrap_or_else(|e| Outcome {
            name: "alice",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "alice-basic" || what == "all" {
        results.push(alice_basic::run_target().unwrap_or_else(|e| Outcome {
            name: "alice-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "aquarius" || what == "all" {
        results.push(aquarius::run().unwrap_or_else(|e| Outcome {
            name: "aquarius",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "aquarius-basic" || what == "all" {
        results.push(aquarius_basic::run_target().unwrap_or_else(|e| Outcome {
            name: "aquarius-basic",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "exl100" || what == "all" {
        results.push(exl100::run().unwrap_or_else(|e| Outcome {
            name: "exl100",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "exl100-basic" || what == "all" {
        results.push(exl100_basic::run_target().unwrap_or_else(|e| Outcome {
            name: "exl100-basic",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "exl100-dcexel" || what == "all" {
        results.push(exl100_dcexel::run_target().unwrap_or_else(|e| Outcome {
            name: "exl100-dcexel",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "vg5000" || what == "all" {
        results.push(vg5000::run().unwrap_or_else(|e| Outcome {
            name: "vg5000",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "vg5000-basic" || what == "all" {
        results.push(vg5000_basic::run_target().unwrap_or_else(|e| Outcome {
            name: "vg5000-basic",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "electron" || what == "all" {
        results.push(electron::run().unwrap_or_else(|e| Outcome {
            name: "electron",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "electron-basic" || what == "all" {
        results.push(electron_basic::run_target().unwrap_or_else(|e| Outcome {
            name: "electron-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "dragon-basic" || what == "all" {
        results.push(dragon_basic::run_target().unwrap_or_else(|e| Outcome {
            name: "dragon-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "atari-basic" || what == "all" {
        results.push(atari_basic::run().unwrap_or_else(|e| Outcome {
            name: "atari-basic",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "adam" || what == "all" {
        results.push(adam::run().unwrap_or_else(|e| Outcome {
            name: "adam",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "adam-smartbasic" || what == "all" {
        results.push(adam_smartbasic::run().unwrap_or_else(|e| Outcome {
            name: "adam-smartbasic",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "colecovision" || what == "all" {
        results.push(adam::run_colecovision().unwrap_or_else(|e| Outcome {
            name: "colecovision",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "msx1" || what == "all" {
        results.push(msx::run().unwrap_or_else(|e| Outcome {
            name: "msx1",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "zx-basic" || what == "all" {
        results.push(zx_basic::run().unwrap_or_else(|e| Outcome {
            name: "zx-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "zx-boriel" || what == "all" {
        results.push(zx_basic::run_boriel().unwrap_or_else(|e| Outcome {
            name: "zx-boriel",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "msx-basic" || what == "all" {
        results.push(msx_basic::run().unwrap_or_else(|e| Outcome {
            name: "msx-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "msx-basic-bitmap" || what == "all" {
        results.push(msx_basic::bitmap::run().unwrap_or_else(|e| Outcome {
            name: "msx-basic-bitmap",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "c64-basic" || what == "all" {
        results.push(c64_basic::run().unwrap_or_else(|e| Outcome {
            name: "c64-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "c64-basic-composite" || what == "all" {
        results.push(c64_basic_composite::run().unwrap_or_else(|e| Outcome {
            name: "c64-basic-composite",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "msx-basic-composite" || what == "all" {
        results.push(msx_basic_composite::run().unwrap_or_else(|e| Outcome {
            name: "msx-basic-composite",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "ql-basic" || what == "all" {
        results.push(ql_basic::run().unwrap_or_else(|e| Outcome {
            name: "ql-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "a2-basic" || what == "all" {
        results.push(a2_basic::run().unwrap_or_else(|e| Outcome {
            name: "a2-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "cpcplus-basic" || what == "all" {
        results.push(cpcplus_basic::run().unwrap_or_else(|e| Outcome {
            name: "cpcplus-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "cpc-basic" || what == "all" {
        results.push(cpc_basic::run().unwrap_or_else(|e| Outcome {
            name: "cpc-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "msx2" || what == "all" {
        results.push(msx::msx2::run().unwrap_or_else(|e| Outcome {
            name: "msx2",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "dai" || what == "all" {
        results.push(dai::run().unwrap_or_else(|e| Outcome {
            name: "dai",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "enterprise" || what == "all" {
        results.push(enterprise::run().unwrap_or_else(|e| Outcome {
            name: "enterprise",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "enterprise-ep64" || what == "all" {
        results.push(enterprise::run_ep64().unwrap_or_else(|e| Outcome {
            name: "enterprise-ep64",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "msx2-sw" || what == "all" {
        results.push(msx2_sw::run().unwrap_or_else(|e| Outcome {
            name: "msx2-sw",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "amiga-sw" || what == "all" {
        results.push(amiga_sw::run().unwrap_or_else(|e| Outcome {
            name: "amiga-sw",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "msx2plus" || what == "all" {
        results.push(msx2plus::run().unwrap_or_else(|e| Outcome {
            name: "msx2plus",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "turbor" || what == "all" {
        results.push(msx2plus::run_turbo_r().unwrap_or_else(|e| Outcome {
            name: "turbor",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "msx2-or" || what == "all" {
        results.push(msx::msx2::run_or().unwrap_or_else(|e| Outcome {
            name: "msx2-or",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "sam" || what == "all" {
        results.push(sam::run().unwrap_or_else(|e| Outcome {
            name: "sam",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "amiga" || what == "all" {
        results.push(amiga::run().unwrap_or_else(|e| Outcome {
            name: "amiga",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "amiga-composite" || what == "all" {
        results.push(amiga_composite::run().unwrap_or_else(|e| Outcome {
            name: "amiga-composite",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "aga" || what == "all" {
        results.push(aga::run().unwrap_or_else(|e| Outcome {
            name: "aga",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "aga-composite" || what == "all" {
        results.push(aga_composite::run().unwrap_or_else(|e| Outcome {
            name: "aga-composite",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "archimedes" || what == "all" {
        results.push(archimedes::run().unwrap_or_else(|e| Outcome {
            name: "archimedes",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "atari" || what == "all" {
        results.push(atari::run().unwrap_or_else(|e| Outcome {
            name: "atari",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "next" || what == "all" {
        results.push(next::run().unwrap_or_else(|e| Outcome {
            name: "next",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "next-composite" || what == "all" {
        results.push(next_composite::run().unwrap_or_else(|e| Outcome {
            name: "next-composite",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "sam-basic" || what == "all" {
        results.push(sam_basic::run().unwrap_or_else(|e| Outcome {
            name: "sam-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "oric-basic" || what == "all" {
        results.push(oric_basic::run().unwrap_or_else(|e| Outcome {
            name: "oric-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "oric" || what == "all" {
        results.push(oric::run().unwrap_or_else(|e| Outcome {
            name: "oric",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "rp6502" || what == "all" {
        results.push(rp6502::run().unwrap_or_else(|e| Outcome {
            name: "rp6502",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "rp6502-composite" || what == "all" {
        results.push(rp6502_composite::run().unwrap_or_else(|e| Outcome {
            name: "rp6502-composite",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "rp6502-basic" || what == "all" {
        results.push(rp6502_basic::run().unwrap_or_else(|e| Outcome {
            name: "rp6502-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "ep-basic" || what == "all" {
        results.push(ep_basic::run().unwrap_or_else(|e| Outcome {
            name: "ep-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "ep-basic-ep64" || what == "all" {
        results.push(ep_basic::run_ep64().unwrap_or_else(|e| Outcome {
            name: "ep-basic-ep64",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "dai-basic" || what == "all" {
        results.push(dai_basic::run().unwrap_or_else(|e| Outcome {
            name: "dai-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "thomson-basic" || what == "all" {
        results.push(thomson_basic::run().unwrap_or_else(|e| Outcome {
            name: "thomson-basic",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "thomson" || what == "all" {
        results.push(thomson::run().unwrap_or_else(|e| Outcome {
            name: "thomson",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "apple2" || what == "all" {
        results.push(apple2::run().unwrap_or_else(|e| Outcome {
            name: "apple2",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "apple2gs" || what == "all" {
        results.push(apple2gs::run().unwrap_or_else(|e| Outcome {
            name: "apple2gs",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "ql" || what == "all" {
        results.push(ql::run().unwrap_or_else(|e| Outcome {
            name: "ql",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "cga" || what == "all" {
        results.push(cga::run().unwrap_or_else(|e| Outcome {
            name: "cga",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "ega" || what == "all" {
        results.push(ega::run().unwrap_or_else(|e| Outcome {
            name: "ega",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "gwbasic" || what == "all" {
        results.push(gwbasic::run().unwrap_or_else(|e| Outcome {
            name: "gwbasic",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "tandy" || what == "all" {
        results.push(tandy::run().unwrap_or_else(|e| Outcome {
            name: "tandy",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "vga" || what == "all" {
        results.push(vga::run().unwrap_or_else(|e| Outcome {
            name: "vga",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "c64" || what == "all" {
        results.push(c64::run().unwrap_or_else(|e| Outcome {
            name: "c64",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "plus4" || what == "all" {
        results.push(plus4::run().unwrap_or_else(|e| Outcome {
            name: "plus4",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "plus4-basic" || what == "all" {
        results.push(plus4_basic::run().unwrap_or_else(|e| Outcome {
            name: "plus4-basic",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "c64-composite" || what == "all" {
        results.push(c64_composite::run().unwrap_or_else(|e| Outcome {
            name: "c64-composite",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "msx1-composite" || what == "all" {
        results.push(msx1_composite::run().unwrap_or_else(|e| Outcome {
            name: "msx1-composite",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "msx2-composite" || what == "all" {
        results.push(msx2_composite::run().unwrap_or_else(|e| Outcome {
            name: "msx2-composite",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "amos" || what == "all" {
        results.push(amos::run().unwrap_or_else(|e| Outcome {
            name: "amos",
            ok: false,
            details: vec![e],
        }));
    }
    if what == "amos-tokens" {
        results.push(amos::run_tokens().unwrap_or_else(|e| Outcome {
            name: "amos-tokens",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "amospro" || what == "all" {
        results.push(amos::run_pro().unwrap_or_else(|e| Outcome {
            name: "amospro",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "amospro-tokens" {
        results.push(amos::run_pro_tokens().unwrap_or_else(|e| Outcome {
            name: "amospro-tokens",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "stos" || what == "all" {
        results.push(stos::run().unwrap_or_else(|e| Outcome {
            name: "stos",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    if what == "stos-tokens" {
        results.push(stos::run_tokens().unwrap_or_else(|e| Outcome {
            name: "stos-tokens",
            ok: false,
            details: vec![format!("erreur : {e}")],
        }));
    }
    capture::shutdown();
    if results.is_empty() {
        eprintln!(
            "usage : sprite-verify [spectrum|zx-basic|zx-boriel|c64|c64-composite|c64-basic|c64-basic-composite|plus4|plus4-basic|hector|hector-forth|lynx|lynx-basic|dragon|dragon-basic|alice|alice-basic|vg5000|vg5000-basic|aquarius|aquarius-basic|exl100|exl100-basic|exl100-dcexel|electron|electron-basic|atari8|atari-basic|cpc|cpc-basic|cpcplus|cpcplus-composite|cpcplus-basic|adam|adam-smartbasic|colecovision|msx1|msx1-composite|msx-basic|msx-basic-bitmap|msx-basic-composite|msx2|msx2-or|msx2-composite|msx2-sw|msx2plus|turbor|sam|sam-basic|amiga|amiga-composite|aga|aga-composite|amiga-sw|amos|amos-tokens|amospro|amospro-tokens|stos|stos-tokens|apple2|a2-basic|apple2gs|archimedes|dai|dai-basic|enterprise|enterprise-ep64|ep-basic|ep-basic-ep64|rp6502|rp6502-basic|rp6502-composite|atari|next|next-composite|oric|oric-basic|ql|ql-basic|thomson|thomson-basic|cga|ega|gwbasic|tandy|vga|all]"
        );
        return ExitCode::from(2);
    }
    let mut ok = true;
    for r in &results {
        println!("== {} : {}", r.name, if r.ok { "RÉUSSI" } else { "ÉCHEC" });
        for d in &r.details {
            println!("   {d}");
        }
        ok &= r.ok;
        if let Ok(dir) = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/verify")
            .join(r.name)
            .canonicalize()
        {
            let report = format!(
                "{} : {}\n{}\n",
                r.name,
                if r.ok { "réussi" } else { "échec" },
                r.details.join("\n")
            );
            // Rapport facultatif : un échec d'écriture n'invalide pas le résultat.
            let _ = std::fs::write(dir.join("rapport.txt"), report);
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
