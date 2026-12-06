# Proposition — export des sprites sous forme de programmes BASIC

> Statut : **proposition validée dans ses grandes lignes** (2026-11-28,
> décisions de l'utilisateur au § 7). Rien n'est encore implémenté. Les
> cases « à vérifier » signalent des points que je n'ai pas confirmés sur
> une documentation ou un émulateur ; ils le seront avant tout
> codage, conformément à `CLAUDE.md` (aucune compatibilité supposée).
> Merci d'annoter directement ce fichier (ajouts, priorités, refus).

## 1. Objectif

Produire, depuis `sprite-cli` (et donc aussi depuis l'application, qui
partage les exporteurs), un **programme BASIC texte** qui affiche et anime
les sprites d'un projet, selon trois familles :

| Famille | Principe | Exemple |
|---|---|---|
| **A. Routine LM en DATA** | la routine assembleur déjà validée (exports `*-asm`) et les données du sprite sont écrites en lignes `DATA` ; un chargeur les `POKE` en mémoire, puis le BASIC appelle la routine (`CALL`, `USR`, `SYS`, `EXEC`, `CALLM`…) en passant n° de frame et position | `10 FOR I=0 TO 186:READ A:POKE 40000+I,A:NEXT` … `RANDOMIZE USR 40000` |
| **B. Extension du BASIC** | la routine est installée comme **nouvelle instruction** du BASIC, quand la machine le permet | CPC : `\|SPRITE,x,y,frame` (RSX) |
| **C. BASIC « moderne »** | source pour un compilateur ou un dialecte récent, avec la routine en assembleur intégré | Boriel ZX Basic : `Asm … End Asm` |

S'y ajoute, là où elle existe, une famille **D. Instructions de sprites du
BASIC d'origine**. Aucune routine n'est alors nécessaire : le BASIC de la
machine sait déjà afficher les sprites matériels (MSX : `PUT SPRITE`,
TI-99/4A : `CALL SPRITE`, Spectrum Next : `SPRITE`…). Je la propose pour les
modes à sprites matériels, car c'est souvent la forme la plus naturelle.

## 2. Principes communs proposés

1. **Un exporteur par machine et par famille**, dans le registre existant,
   donc listé par `sprite-cli exporters` et utilisable par `sprite-cli
   export --format …`. Identifiants proposés : `<machine>-basic` (A),
   `<machine>-basic-ext` (B), `<machine>-basic-native` (D), et le nom du
   compilateur pour C (`zx-boriel`, `c64-xcbasic`…). *Révision du
   2026-11-28* : famille D nommée `<famille>-basic-sprites` (premier cas :
   `msx-basic-sprites`), car un même exporteur couvre plusieurs machines
   (MSX1, MSX2, MSX2+, turbo R) et « sprites » dit ce que fait le BASIC
   natif ; ADR-050.
2. **Sortie** : un fichier `.bas` en texte ASCII lisible (le livrable
   demandé), plus, quand c'est utile, la version **chargeable directement**
   (`.tap` Spectrum ou Oric, `.prg` C64, `.dsk` CPC…). Celle-ci sert à la
   vérification en émulateur, et c'est celle qu'on charge sur la machine.
3. **Statut affiché** comme pour les autres exports : `expérimental` tant
   que le programme n'a pas tourné dans un émulateur, `validé par
   émulateur` une fois le résultat comparé point par point (même méthode
   que `sprite-verify`, avec un BASIC chargé au lieu d'une cartouche).
4. **Interface BASIC uniforme** : chaque programme expose les mêmes
   notions, adaptées au dialecte : n° de sprite, **n° de frame**, **x**,
   **y**, et l'appel « afficher ». Le programme d'exemple anime les frames
   du premier sprite (vitesse en FPS du projet si le BASIC le permet) et
   le déplace.
5. **DATA** : une ligne par bloc avec une **somme de contrôle** par ligne
   (erreur explicite à la frappe ou au chargement). **Hexadécimal en
   chaînes** (`DATA "3E01CD…"`, 2 caractères par octet) chaque fois qu'il
   réduit l'empreinte totale (programme + décodeur) ; sinon décimal. En
   pratique l'hexadécimal l'emporte presque partout : décimal ≈ 3,6
   caractères par octet, et le Spectrum stocke en plus 6 octets cachés par
   nombre d'une ligne `DATA`. L'empreinte des deux formes est calculée et
   annoncée par l'export, qui choisit la plus petite (§ 7).
6. **Mémoire** : adresse de chargement choisie et documentée par machine
   (`CLEAR`/`MEMORY`/`HIMEM` pour la protéger), et contrôle de la taille
   (refus clair si les données ne tiennent pas, comme pour les cartouches).
7. **Déterminisme et traçabilité** : numérotation des lignes paramétrable
   (départ, pas), commentaires `REM` en tête (machine, mode, routine,
   adresse, registres, statut). Chaque export a sa ligne dans
   `traceability.md` et sa vérification dans `verification.md`.

## 3. Proposition machine par machine

Légende : ✔ proposé ; ◐ possible mais coûteux ou incertain ; — sans objet.
« Vérif. » indique comment l'émulateur déjà utilisé pourrait exécuter le
programme.

| Machine | A. LM en DATA | B. Extension BASIC | C. BASIC moderne | D. Instructions natives | Vérif. et outils |
|---|---|---|---|---|---|
| **Amstrad CPC / CPC Plus** | ✔ `MEMORY`, `POKE`, `CALL adr,x,y,f` (paramètres reçus dans IX) | ✔ **RSX** `\|SPRITE,x,y,f` (KL LOG EXT `&BCD1`), installée par `CALL` ; CPC Plus : sprites ASIC `\|ASPRITE,n,x,y,f` (déverrouillage par la RSX) — *finalement réalisé en famille D, sans RSX ni code machine : `cpcplus-basic` (2026-12-04, § 8)* | ✔ ugBASIC (cible `cpc`) | — | cpcec : chargement d'un `.dsk` ; **écrivain DSK à ajouter** (en Rust, sans dépendance) ou iDSK à compiler (source dans `~/Logiciels/cpc-dev-tool-chain`) |
| **ZX Spectrum** | ✔ `CLEAR`, `POKE`, `RANDOMIZE USR` (paramètres par `POKE` dans un bloc lu par un petit préambule Z80) | ◐ pas de mécanisme d'extension dans le BASIC 48K | ✔ **Boriel ZX Basic** (1.18.7 présent dans `~/Logiciels/zxbasic`) : routine en `Asm … End Asm`, `.tap` avec chargeur par `zxbc --tap --BASIC --autorun` ; ✔ ugBASIC (cible `zx`) | — | Fuse : `.tap` ; **tokeniseur Spectrum à écrire** (mots-clés et nombres à 5 octets) pour le `.bas` de la famille A |
| **ZX Spectrum Next** | ✔ comme le Spectrum (NextBASIC accepte `USR`) | — | ◐ Boriel avec NextBuild (à vérifier) | ✔ **NextBASIC** : `LOAD "x.spr" BANK`, `SPRITE BANK`, `SPRITE n,x,y,motif,attributs` (syntaxe à vérifier) | CSpect : `.bas` NextBASIC tokenisé (outil à identifier) |
| **MSX1 / MSX2 / MSX2+ / turbo R** | ✔ modes bitmap et SCREEN 10–12 : `DEFUSR=&H…`, `A=USR(0)`, paramètres par `POKE` | ◐ `CALL` étendu réservé aux ROM (cartouche) | ✔ ugBASIC (cible `msx1`) ; turbo R : **MSX-BASIC Kun** intégré (`CALL TURBO ON`) accélère les familles A et D | ✔ sprites matériels : `SPRITE$(n)=…`, `PUT SPRITE n,(x,y),c,p` ; MSX2 : `COLOR SPRITE$(n)=…` pour une couleur par ligne | openMSX : disque monté depuis un répertoire (`-diska rep/`), `LOAD "x.bas",R` en ASCII : **aucun outil à ajouter** |
| **Commodore 64** | ✔ `POKE`, `SYS` | ◐ mots-clés ajoutés par détournement des vecteurs (`$0308`) : faisable, mais long | ✔ XC=BASIC 3 (compilateur, assembleur intégré ; non installé) ; ✔ ugBASIC (cible `c64`) | ✔ sprites matériels pilotés en BASIC V2 : `POKE` des registres du VIC-II ($D000…), pointeurs en `2040+n`, données en `DATA` | VICE : **petcat installé** (`.bas` → `.prg`) |
| **Oric-1 / Atmos** | ✔ `POKE`/`DOKE`, `CALL` (fait : `oric-basic`) | ✔ instruction `!` (vecteur `$02F5`, Atmos ; fait : `oric-basic-ext`) ; `&` est une fonction | — | — | Oricutron : `.tap` ; tokeniseur Oric écrit (`native::oric_tap`, table comparée à la ROM) |
| **Thomson MO5 / TO7 / TO8 / TO9** | ✔ `CLEAR 300,adr`, `POKE`, `EXEC adr` (fait : `thomson-basic`) | — | ✔ ugBASIC (cibles `mo5`, `to8`) | — | dcmoto : texte tapé par « Simuler le clavier » (presse-papiers) |
| **SAM Coupé** | ✔ `CALL adr,params` (pile du calculateur, `JGETINT` ; fait : `sam-basic`) | ✔ procédures `DEF PROC` (fait : `sam-basic-ext`) | — | — | SimCoupe : disquette `.mgt` (écrivain et tokeniseur de l'éditeur, SAMDOS fourni par SimCoupe) |
| **Enterprise 64/128** | ✔ IS-BASIC : `ALLOCATE`, `CODE`, `USR(adr,param)` (fait : `ep-basic`) | ◐ extension EXOS (module système) : lourd | — | — | MAME : texte tapé par `natkeyboard` (Lua), cartouche IS-BASIC (TOSEC) |
| **DAI** | ✔ `POKE`, `CALLM adr` (fait : `dai-basic`) | — | — | — | MAME : texte tapé par `natkeyboard` (Lua) |
| **Picocomputer 6502 (RP6502)** | — (ni `USR` ni `CALL` dans le BASIC officiel) | — | ✔ ca65 (`rp6502-asm`, ROM `.rp6502`) | ✔ **sprites matériels par `POKE`** (fait : `rp6502-basic`) | RP6502-EMU v0.44 : programme sur le disque de l'émulateur, `RUN` |
| **TI-99/4A** | — (pas de LM sans carte d'extension mémoire) | — | — | ✔ **Extended BASIC** : `CALL CHAR` (motifs), `CALL SPRITE`, `CALL MAGNIFY` | non émulé ici (MAME `ti99_4a` + ROM à fournir) |
| **Apple //e** | ✔ Applesoft : `POKE`, `CALL` (paramètres en page zéro) | ✔ **vecteur `&`** (`$3F5`) : `& SPRITE x,y,f` analysé par la routine | — | — | MAME : saisie automatique, ou tokeniseur Applesoft + disque DOS 3.3 (plus lourd) |
| **Apple IIGS** | ◐ Applesoft + préambule 8 bits qui passe en mode natif pour `gs_draw_*` (à vérifier) | ◐ `&` comme le //e | ◐ GS BASIC (rare) | — | MAME : saisie automatique |
| **Sinclair QL** | ✔ SuperBASIC : `a=RESPR(n)`, `LBYTES`, `CALL a,…` (paramètres dans D1–D7, A0–A5) | ✔ **procédure résidente** (BP.INIT) : `SPRITE x,y,f` devient un mot-clé | ◐ compilateurs (Turbo, QLiberator) | — | sQLux : le SuperBASIC se charge en texte (`LOAD`) : **aucun outil à ajouter** |
| **Acorn Archimedes** | ✔ BBC BASIC V : **assembleur ARM intégré** (`[ … ]`), la routine est assemblée par le BASIC lui-même | ✔ (commandes `*` d'un module, lourd) | — | ✔ sprites **RISC OS** : fichier de sprites (nouvel export à ajouter), `*SLOAD`, `OS_SpriteOp` (affichage masqué) | MAME : saisie automatique ou fichier BASIC tokenisé (à vérifier) |
| **Atari ST / STE / Falcon** | ◐ GFA BASIC : `INLINE` + `C:` ou `CALL` (format `.GFA` propriétaire : on produit le source `.LST`) | — | ✔ **STOS** (banque de sprites `.MBK`, à étudier) ; ✔ GFA BASIC | — | Hatari : saisie ou disque ; GFA/STOS à fournir |
| **Amiga OCS / AGA** | ◐ AmigaBASIC : `CALL` d'une routine | — | ✔ **AMOS** (banque `.abk`, `Bob`/`Sprite`) ; ◐ Blitz Basic | ✔ AmigaBASIC : `OBJECT.SHAPE`, `OBJECT.X/Y` (bobs et sprites du système) | FS-UAE : AMOS et AmigaBASIC à fournir |
| **PC MCGA / VGA** | ✔ QBasic : `DEF SEG`, `POKE`, `CALL ABSOLUTE` | — | ✔ **FreeBASIC** (1.10.1 installé, `~/bin/fbc`) ; ◐ QB64 | ✔ QBasic `SCREEN 13` : `PUT` avec `AND` (masque) puis `OR` (données) : affichage masqué sans LM | DOSBox : QBasic à fournir ; ou QB64/FreeBASIC en natif |
| **PC moderne** | — | — | ◐ QB64 / FreeBASIC (PNG + atlas) | — | — |

### Remarques

- **Multi-machines** : *ugBASIC* 1.18.2 cible six de nos machines (`cpc`,
  `zx`, `c64`, `msx1`, `mo5`, `to8`, liste lue dans son `makefile`). Retenu
  (§ 7) : un générateur commun, décliné par cible ; son modèle de sprites
  (instructions `SPRITE`, `IMAGE`, `PUT IMAGE`…) sera étudié avant codage.
- **Effacement** : les routines actuelles affichent un sprite masqué sans
  sauvegarder le décor. Une animation en BASIC laisse donc une traînée, sauf
  à redessiner le fond. Je propose d'ajouter, machine par machine, une
  routine **sauvegarde/restauration du fond** (« save-under ») à côté de la
  routine d'affichage : seconde tranche, obligatoire (§ 7).
- **Vitesse** : le chargement par `DATA` d'un gros sprite est lent (des
  dizaines de secondes en BASIC interprété). Le programme indiquera la
  taille, et proposera de sauver le bloc chargé en binaire (`SAVE …CODE`,
  `BSAVE`) pour les chargements suivants.

## 4. Première tranche proposée

Par intérêt, puis par facilité de vérification :

1. **Amstrad CPC** : familles A (`CALL` avec paramètres) et B (RSX
   `|SPRITE`), modes 0 à 2 ; vérification cpcec après ajout d'un écrivain
   DSK.
2. **ZX Spectrum** : familles A (`RANDOMIZE USR`) et C (**Boriel**, déjà
   installé) ; vérification ~~Fuse~~ ZXSEC après ajout d'un tokeniseur
   `.tap` (fait le 2026-11-28).
3. **MSX** : famille D pour les sprites matériels (MSX1, MSX2 et suivants)
   et famille A pour les modes bitmap ; vérification ~~openMSX sans outil
   supplémentaire~~ msxec (ROM MSX BASIC de Microsoft et Disk BASIC) et
   openMSX (turbo R) avec un écrivain de disquettes FAT12 (familles D et A
   faites le 2026-11-28).
4. **C64** : famille D (registres du VIC-II en BASIC V2) et A (faites le
   2026-11-28 ; tokeniseur de l'éditeur, identique à petcat) ;
   vérification VICE avec petcat.
5. **Sinclair QL** : familles A et B (procédure résidente) ; vérification
   sQLux sans outil supplémentaire (faites le 2026-11-28).
6. **Apple //e** : familles A et B (`&`) ; vérification MAME par saisie
   automatique (faites le 2026-11-28 pour HGR, LGR et DLGR ; double haute
   résolution non proposée).

Ensuite, à la demande :

7. **Oric Atmos** : familles A (`CALL` et `POKE`) et B (instruction `!`,
   vecteur `$02F5` ; le `&` de l'Atmos est une fonction, pas une
   instruction), avec la sauvegarde du fond dès le départ ; tokeniseur et
   cassette `.tap` BASIC de l'éditeur (`native::oric_tap`) ; vérification
   Oricutron (2026-11-28 ; Oric-1 non vérifié, faute de ROM 1.0).

8. **SAM Coupé** : familles A (`CALL b,…` avec paramètres) et B
   (procédures `DEF PROC`), MODE 1 à 4, sauvegarde du fond ; tokeniseur
   et disquette `.mgt` de l'éditeur (`native::sam_basic`), établis sur
   des fichiers enregistrés par la ROM ; vérification SimCoupe
   (2026-11-28).

9. **Thomson** : famille A (BASIC 1.0, `POKE` et `EXEC`), MO5, TO7/70,
   TO8 (attributs, bitmap 4, bitmap 16) et TO9, sauvegarde du fond ; code
   6809 indépendant de la position ; vérification dcmoto par la
   simulation du clavier (2026-11-28 ; TO7/70 non vérifié, cartouche
   BASIC absente).

10. **DAI** : famille A (BASIC V1.1, `POKE` et `CALLM`), modes 88, 176
    et 352 points en 16 et 4 couleurs, sauvegarde du fond ; faits du
    BASIC relevés dans MAME ; vérification MAME par saisie au clavier
    naturel (2026-11-29).

11. **Enterprise 64/128** : famille A (IS-BASIC 2.1, `ALLOCATE`, `CODE`,
    `USR`), modes PIXEL et LPIXEL 2, 4, 16 et 256 couleurs, sauvegarde du
    fond ; bloc relogé par le programme, page graphique relevée par les
    fonctions spéciales d'EXOS ; vérification MAME (2026-11-29).

12. **Picocomputer 6502 (RP6502)** (machine ajoutée à la demande de
    l'utilisateur) : famille D, Microsoft BASIC officiel, sprites
    matériels des modes 4 et 5 pilotés par `POKE` et `WAIT` ;
    vérification dans RP6502-EMU v0.44 (2026-11-29).

Viendraient ensuite, à ta demande :
Archimedes (BBC BASIC et sprites RISC OS), PC (QBasic `PUT`, QB64), Next
(NextBASIC), Atari ST (GFA, STOS), Amiga (AMOS), TI-99/4A (Extended BASIC).

## 5. Outils à installer (au moment voulu)

| Outil | Usage | État |
|---|---|---|
| Boriel ZX Basic (`zxbc`) | famille C Spectrum | présent (`~/Logiciels/zxbasic`, 1.18.7, lancé par `python3 zxbc.py`) |
| petcat (VICE) | tokenisation C64 | installé |
| iDSK, ou écrivain DSK maison | disque CPC pour cpcec | source iDSK présente, non compilée ; je propose l'écrivain maison (format DSK simple, testable) |
| ugBASIC 1.18.2 | famille C multi-machines | archive dans `~/Logiciels` sans ses sous-modules git : clonage complet en cours dans `~/Logiciels/ugbasic`, puis compilation |
| XC=BASIC 3 | famille C C64 | non installé : à demander si retenu |
| FreeBASIC | PC | 1.10.1 installé (`~/bin/fbc`) |
| QB64, QBasic | PC | non installés |
| GFA BASIC, STOS, AMOS, Extended BASIC TI | ST, Amiga, TI | logiciels d'époque à fournir |

## 6. Questions posées (réponses au § 7 ; 1 et 7 restent ouvertes)

1. **Ordre et périmètre** de la première tranche (§ 4) : à valider ou modifier.
2. **Effacement / sauvegarde du fond** dans les routines exportées : à
   ajouter dès la première tranche ?
3. **Format des DATA** : décimal (universel) ou hexadécimal (plus compact,
   lu par `VAL("&H…")` là où c'est possible) ?
4. **Paramètres d'export** : faut-il des options en ligne de commande
   (adresse de chargement, premier n° de ligne, pas, choix des sprites et
   des frames, avec ou sans programme d'exemple) ? Je propose une option
   générique `--opt clé=valeur`, valable pour tous les exporteurs.
5. **ugBASIC** : générateur multi-machines à inclure, ou seulement des
   BASIC propres à chaque machine ?
6. **BASIC natifs à sprites** (MSX `PUT SPRITE`, C64 VIC-II, NextBASIC,
   TI Extended BASIC) : à inclure (famille D) en plus des trois familles
   demandées ?
7. **Machines ou dialectes manquants** à ajouter à ta convenance.

## 7. Décisions (2026-11-28)

1. **Effacement / sauvegarde du fond** : pas dans la première tranche, mais
   **obligatoire dans une seconde tranche**, pour chaque machine traitée.
2. **ugBASIC** : inclus (famille C), pour ses six cibles.
3. **Instructions natives de sprites** (famille D) : incluses en plus des
   familles A, B et C.
4. **Options d'export** : oui (adresse de chargement, premier n° de ligne,
   pas, choix des sprites et des frames, avec ou sans programme d'exemple),
   par une option générique `--opt clé=valeur`.
5. **Format des DATA** : hexadécimal s'il réduit l'empreinte mémoire totale
   (programme BASIC + décodeur), décimal sinon ; calcul fait à l'export.
6. **Logiciels d'époque** (STOS, AMOS, GFA BASIC, Extended BASIC…) : à
   demander à l'utilisateur au moment de traiter la machine.
7. **FreeBASIC** : installé par l'utilisateur (`~/bin/fbc`, 1.10.1).

## 8. Avancement

| Date | Machine | Familles | État |
|---|---|---|---|
| 2026-11-28 | Amstrad CPC (464/664/6128) | A (`cpc-basic`, `CALL`) et B (`cpc-basic-ext`, RSX `\|SPRITE`) | **validé par émulateur** (cpcec, modes 0 à 2 ; `sprite-verify cpc-basic`) ; ADR-050 |
| 2026-11-28 | ZX Spectrum 48K | A (`zx-basic`, `RANDOMIZE USR`, `.bas` + `.tap` tokenisé) et C (`zx-boriel`, Boriel ZX Basic 1.18.7) | **validé par émulateur** (ZXSEC, ROM 48K de Sinclair ; `sprite-verify zx-basic`, `sprite-verify zx-boriel`) ; ADR-050 |
| 2026-11-28 | MSX1, MSX2, MSX2+, turbo R | D (`msx-basic-sprites` : `SPRITE$`, `PUT SPRITE`, `COLOR SPRITE$`, `.dsk` avec `AUTOEXEC.BAS`) | **validé par émulateur** (msxec, ROM de Microsoft ; openMSX FS-A1GT ; `sprite-verify msx-basic`) |
| 2026-11-28 | MSX2, MSX2+, turbo R | A (`msx-basic` : SCREEN 5–8, 10, 12 ; bloc placé sous `HIMEM` et relogé par le BASIC, `DEFUSR`/`USR`) | **validé par émulateur** (msxec, ROM de Microsoft ; openMSX FS-A1GT, VRAM relue ; `sprite-verify msx-basic-bitmap`) |
| 2026-11-28 | Commodore 64 | D (`c64-basic-sprites` : sous-programme `GOSUB` sur les registres du VIC-II) et A (`c64-basic` : routine 6502 en `$C000`, `SYS 49152`) ; `.bas` petcat + `.prg` | **validé par émulateur** (VICE 3.7.1 ; `sprite-verify c64-basic`) |
| 2026-11-28 | Sinclair QL | A (`ql-basic` : `CALL a+4,…`) et B (`ql-basic-ext` : procédure résidente `SPRITE`, `BP.INIT`) ; code 68008 indépendant de la position dans `RESPR` | **validé par émulateur** (sQLux, ROM Minerva 1.98 ; `sprite-verify ql-basic`) |
| 2026-11-28 | Apple //e | A (`a2-basic` : `CALL 24576`) et B (`a2-basic-ext` : vecteur `&`) ; bloc en `$6000` (`HIMEM: 24576`) ; HGR, LGR, DLGR | **validé par émulateur** (MAME apple2e, saisie touche par touche ; `sprite-verify a2-basic`) |
| 2026-12-04 | Commodore 64, MSX1, MSX2, MSX2+, turbo R (sprites composés, modes `hw-composite`) | D (`c64-basic-sprites`, sous-programme « composer » ; `msx-basic-sprites`, `PUT SPRITE` et `COLOR SPRITE$` par plan, bit CC) et A (`c64-basic`, routine `c64c`) ; une couche = un sprite matériel ou un plan ; forme simple inchangée pour les sprites d'une couche | **validé par émulateur** (VICE 3.7.1 ; msxec ; openMSX FS-A1GT ; `sprite-verify c64-basic-composite`, `msx-basic-composite`) ; ADR-059 ; pas d'export BASIC du Next |
| 2026-12-04 | Amstrad CPC Plus (464 Plus, 6128 Plus ; sprites de l'ASIC, simples et méta-sprites) | D (`cpcplus-basic` : Locomotive BASIC 1.1 de la cartouche système ; 17 `OUT &BC00` de déverrouillage, page des registres connectée par `OUT &7F00,&B8` et retirée par `&A0`, `MEMORY &3FFF`, toutes les frames préchargées dans les 16 sprites de l'ASIC, sous-programmes « afficher » et « cacher » ; `.bas` + `.dsk`) | **validé par émulateur** (cpcec `-m3` avec la cartouche système ; `sprite-verify cpcplus-basic`) ; ADR-062 |
| 2026-12-06 | Amiga OCS (A500 ; sprites matériels simples, attachés et larges, bobs en 16/32 couleurs, haute résolution, EHB, HAM6) | D (AMOS, rangé en C dans le tableau ci-dessus, n'emploie que ses instructions natives, sans code machine ; `amiga-amos` : programme AMOS Basic **tokenisé** par l'éditeur, table des jetons relue dans l'exécutable d'AMOS 1.2 ; banque de sprites `AmSp` intégrée, `Get Sprite Palette`, `Sprite 0,X Hard(X),Y Hard(Y),I` ou `Bob 1,X,Y,I` ; `.AMOS` + `.abk` + listing + `.adf` OFS) | **validé par émulateur** (AMOS The Creator V1.2 sous FS-UAE, A500, Kickstart 1.3 ; `sprite-verify amos`) ; ADR-064 ; AGA et AmigaBASIC non traités |
| 2026-12-06 | Amiga OCS, AMOS Professional 2.00 (mêmes modes) | D (`amiga-amospro` : même programme, même banque, en-tête `AMOS Pro101v` et table des jetons d'AMOS Professional relue dans `AMOSPro.Lib`) | **validé par émulateur** (AMOS Professional 2.00 sous FS-UAE, A500 512 Kio + 512 Kio, Kickstart 1.3 ; `sprite-verify amospro`) ; ADR-065 |
| 2026-11-28 | — | C : ugBASIC | compilateur `ugbc.cpc` et chaîne z88dk construits depuis le clone complet `~/Logiciels/ugbasic` (l'archive `ugbasic-1.18.2.tar.gz` n'a pas les sous-modules git) ; un exemple compilé tourne dans cpcec |

## 9. Seconde tranche : sauvegarde du fond

Conception commune (2026-11-28) : option `fonds` (0 à 16 tampons, 1 par
défaut ; 0 garde le comportement de la première tranche). Un affichage
avec un numéro de tampon sauve la zone d'écran qu'il recouvre, puis
dessine ; une restauration remet cette zone et libère le tampon (sans
effet si rien n'est sauvé). Boucle d'animation : restaurer, puis afficher
en sauvant. Concerne les sprites logiciels : CPC, ZX Spectrum, MSX
(modes bitmap), Sinclair QL, Apple //e ; les sprites matériels (MSX
famille D, C64) ne touchent pas l'écran.

| Date | Machine | État |
|---|---|---|
| 2026-11-28 | Amstrad CPC (A et B) | **validé par émulateur** (cpcec, modes 0 à 2 ; `sprite-verify cpc-basic`) ; RSX `\|EFFACE` |
| 2026-11-28 | ZX Spectrum (A et Boriel) | **validé par émulateur** (ZXSEC ; `sprite-verify zx-basic`, `zx-boriel`) ; `RANDOMIZE USR base+3`, `SpriteShowSave`/`SpriteRestore` |
| 2026-11-28 | MSX2, MSX2+, turbo R (A, modes bitmap) | **validé par émulateur** (msxec, openMSX ; `sprite-verify msx-basic-bitmap`) ; `DEFUSR1=B+3`, `U=USR1(0)` |
| 2026-11-28 | Sinclair QL (A et B) | **validé par émulateur** (sQLux, Minerva ; `sprite-verify ql-basic`) ; `CALL a+8`/`a+12`, procédure `EFFACE` |
| 2026-11-28 | Apple //e (A et B, HGR, LGR, DLGR) | **validé par émulateur** (MAME 0.264 ; `sprite-verify a2-basic`) ; `POKE 24587,tampon` + `CALL 24576`/`CALL 24579`, `& s,x,y,f,tampon` et `& tampon` |
| 2026-11-28 | Oric Atmos (A et B) | **validé par émulateur** (Oricutron ; `sprite-verify oric-basic`) ; prévu dès la première tranche : `POKE B+10,tampon` + `CALL B`/`CALL B+3`, `! s,x,y,f,tampon` et `! tampon` |
| 2026-11-28 | SAM Coupé (A et B, MODE 1 à 4) | **validé par émulateur** (SimCoupe ; `sprite-verify sam-basic`) ; prévu dès la première tranche : `CALL b,…,tampon` et `CALL b,tampon`, procédures `spritef` et `efface` |
| 2026-11-28 | Thomson MO5, TO8, TO9 (A) | **validé par émulateur** (dcmoto ; `sprite-verify thomson-basic`) ; prévu dès la première tranche : `POKE b+9,tampon` + `EXEC b`/`EXEC b+2` ; TO7/70 expérimental |
| 2026-11-29 | Enterprise (A, PIXEL et LPIXEL) | **validé par émulateur** (MAME 0.264, IS-BASIC 2.1 ; `sprite-verify ep-basic`) ; prévu dès la première tranche : `POKE B+14,tampon` + `USR(B,0)`/`USR(B+3,0)` |
| 2026-11-29 | DAI (A, 88/176/352 points) | **validé par émulateur** (MAME 0.264 ; `sprite-verify dai-basic`) ; prévu dès la première tranche : `POKE B+11,tampon` + `CALLM B`/`CALLM B+3` |
