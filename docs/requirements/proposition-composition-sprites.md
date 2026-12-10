# Proposition — composition d'un sprite en plusieurs sprites matériels

> Statut : **proposition validée** (2026-12-04, décisions au § 8).
> **Tranche 1 (C64) implémentée** le 2026-12-04 : mode `c64/hw-composite`,
> ADR-055, exigence F39 de `traceability.md`. **Tranche 3 (MSX1 et
> TI-99/4A) implémentée** le 2026-12-04 : mode `msx1/hw-composite` (partagé
> par `ti99`), ADR-056, exigence F40. **Tranche 4 (MSX2, MSX2+ et turbo R)
> implémentée** le 2026-12-04 : mode `hw-composite` de `msx2` et `msx2plus`
> (partagé par le turbo R), ADR-057, exigence F41. **Tranche 5 (Spectrum
> Next) implémentée** le 2026-12-04 : modes `hw-composite-8bit` et
> `hw-composite-4bit` du Next, ADR-058, exigence F42. La tranche 2, d'abord
> écartée, est **reprise et implémentée le 2026-12-04 avec une portée
> réduite** (décision 6 du § 8) : paires attachées juxtaposées de l'Amiga
> OCS/ECS seulement, mode `amiga-ocs/hw-composite`, ADR-061, exigence F45 ;
> l'AGA suit le même jour (décision 7) : modes `amiga-aga/hw-composite-16`,
> `-32` et `-64`, ADR-063, exigence F47. **Tranche 6 (exports BASIC des sprites composés)
> implémentée** le 2026-12-04 : `c64-basic-sprites`, `c64-basic` et
> `msx-basic-sprites` (MSX1, MSX2, MSX2+, turbo R), ADR-059, exigence F43 ;
> pas d'export BASIC sur le Next ni sur le TI-99/4A (aucun exporteur).
> **Tranche 7 (méta-sprites du CPC Plus et du RP6502) implémentée** le
> 2026-12-04 : modes `hw-composite-x1/x2/x4` du CPC Plus et
> `hw-composite-1/2/4/8bpp` du RP6502, ADR-060, exigence F44.
> **Grille × couches (décision 8 du § 8)** : tranche C64 implémentée le
> 2026-12-10 (`c64/hw-composite` jusqu'à 192×168, une tuile occupée de
> 24×21 par sprite matériel et par couche, 8 au plus), ADR-073, exigence
> F57 ; tranche MSX1/TI implémentée le même jour (`hw-composite` jusqu'à
> 256×192, tuiles de 16×16 ou 8×8, 32 sprites et 4 tuiles par rangée),
> ADR-074, exigence F58 ; tranche MSX2/MSX2+/turbo R implémentée le même
> jour (`hw-composite` jusqu'à 256×208, tuiles de 16×16 ou 8×8 avec chacune
> sa table de couleurs par ligne, numéros case par case pour le OU, 32
> sprites et 8 par ligne), ADR-075, exigence F59 : **les trois tranches de
> la décision 8 sont faites**. Les points marqués « non vérifié » seront confirmés par
> une documentation ou un émulateur avant d'être codés, comme l'exige
> `CLAUDE.md`.

## 0. Demande

> « Composition de sprite : lorsque la machine permet d'avoir des sprites
> avec leurs propres couleurs, on pourra rajouter une option pour composer
> un sprite en plusieurs sprites. Pour le commodore 64, un sprite
> multicouleur composé avec un ou plusieurs sprites haute résolution pour
> rajouter de la couleur au sprite (nombre de couche paramétrable), pour
> l'amiga, en mettant en pair deux sprites pour avoir des sprites semi
> hardware en 16 couleurs. Regarde les possibilités pour les autres
> machines possédant des sprites hardware »

C'est l'exigence F15 du cahier (`inception.md`, l. 71 : « Composer un sprite
avec plusieurs sprites (si la machine cible le permet en hardware) »).

## 1. Ce qui existe déjà

| Élément | Où | Ce qu'il fait | Limite au regard de la demande |
|---|---|---|---|
| Scènes | `sprite_core::Scene`, `Placement` (format v2, ADR-014) | placent des frames de sprites par identifiant stable ; l'ordre des placements donne la priorité (le placement 0 est devant) | aucun lien entre les couches : chaque couche est un sprite à part, avec ses frames, et rien ne les synchronise |
| Validation de scène | `sprite_hardware::scene::validate_scene` | vérifie les références, le nombre total de sprites, les sprites par ligne, la taille commune, l'alignement et le color clash de l'image assemblée (`composite_clash`, `CompositeKind`) | un placement compte pour **un** canal matériel |
| Combinaison OU (bit CC, MSX2) | `Placement::combine`, `HardwareLimits::or_combine`, `render_scene` → `draw_or_combined` (ADR-018) | rendu fidèle à openMSX, vérifié par `sprite-verify msx2-or` | l'export `msx2-sprites` **ne pose pas** le bit CC : il liste les plans à combiner dans le manifeste (README, « Non gérés ») |
| Sprites attachés Amiga | modes `amiga-ocs/hw-sprite-attached` et `amiga-aga/hw-sprite-attached-{16,32,64}` (ADR-019, ADR-025) | une paire de canaux donne 15 couleurs + transparent ; encodeur `amiga-sprite` et `amiga-aga-sprite` ; **validé par émulateur** (FS-UAE) | un mode distinct : on ne peut pas mélanger des sprites simples et attachés dans un même projet ; largeur limitée à une paire (16, 32 ou 64 pixels) |
| Couleurs propres par sprite | `Sprite::own_colors`, `SlotRole::PerSprite` | registre `$D027+n` du C64, couleur d'attribut du TMS9918 | — |
| Mode d'un projet | `Project::machine` et `Project::mode` | **un seul mode par projet** | un sprite C64 multicolore et un sprite haute résolution ne peuvent pas coexister dans un projet : la superposition demandée est donc impossible aujourd'hui, même au moyen d'une scène |
| Vérification en émulateur | `crates/sprite-verify` (VICE, FS-UAE, msxec, openMSX, CSpect, cpcec, RP6502-EMU…) | exécute le programme exporté, capture l'écran et le compare au modèle | — |

Incohérences de documentation relevées en passant (à corriger avec la
tranche MSX2 ; **corrigées** le 2026-12-04 avec la tranche 4 ; depuis,
`msx2-sprites` pose aussi le bit CC dans la table de couleurs des scènes) :

- le commentaire de module de `profiles/msx2.rs` et la note de
  `HW_SPRITE_M2.limits` disent encore « Combinaison OU (CC) non gérée »,
  alors que la scène la gère depuis le jalon 3 (ADR-018) ;
- dans `traceability.md`, la ligne F15 indique « OU MSX2 / sprites attachés
  Amiga à faire », alors que les deux sont faits (README, jalon 3).

## 2. Inventaire par machine du catalogue

`sprite_hardware::machines()` contient onze machines à sprites matériels :
C64, MSX1, TI-99/4A, MSX2, MSX2+, MSX turbo R (ces trois derniers partagent
le mode `hw-sprite-m2`, ADR-045), Spectrum Next, CPC Plus, Amiga OCS/ECS,
Amiga AGA et RP6502. Les autres machines n'ont que des sprites logiciels.
`planned::MACHINES` est vide : **l'Atari 8 bits, la NES et la Master System
ne sont pas au catalogue** (voir § 2.9).

Légende de la colonne « Intérêt » : **couleurs** = la technique ajoute des
couleurs ; **taille** = elle n'agrandit que l'objet.

### 2.1 Synthèse

| Machine | Technique | Couleurs obtenues | Coût | Intérêt | Priorité proposée |
|---|---|---|---|---|---|
| C64 | multicolore + N couches haute résolution superposées | 3 + N (N ≤ 7) + transparent, détails en pleine résolution | 1 + N sprites sur 8, sur chaque ligne de l'objet | couleurs | **1** |
| Amiga OCS/ECS/AGA | paires attachées juxtaposées (2 à 4 paires) | 15 + transparent (table commune 17–31) | 2 canaux par colonne de 16 px (AGA : 32 ou 64 px) | taille (couleurs déjà acquises) | **2** |
| Amiga | superposition de sprites simples de paires différentes | 3 par paire (17–19, 21–23, 25–27, 29–31), jusqu'à 12 + transparent | 1 canal par couche | couleurs | 2 (option) |
| MSX1, TI-99/4A | superposition de plans monochromes | N + transparent (N ≤ 4 sur une ligne) | N plans sur les 4 permis par ligne | couleurs | 3 |
| MSX2, 2+, turbo R | superposition simple | N couleurs par ligne | N plans sur 8 par ligne | couleurs | 4 |
| MSX2, 2+, turbo R | OU des codes (bit CC) | jusqu'à 2^N − 1 par ligne (4 plans → 15) | N plans sur 8 par ligne | couleurs | 4 |
| Spectrum Next | sprites relatifs (ancre + relatifs, composite ou unifié) | 4 bits : une tranche de 16 couleurs par tuile (offset de palette) | 1 sprite par tuile 16×16 | taille ; couleurs en 4 bits | 5 |
| CPC Plus | juxtaposition (méta-sprite) | aucune de plus : 15 couleurs communes à tous les sprites | 1 sprite par tuile 16×16 sur 16 | taille | 6 |
| RP6502 | superposition ou juxtaposition | une palette par sprite ; déjà 256 couleurs en 8 bits | budget de cycles par ligne (FPGA) | taille surtout | 7 |

### 2.2 Commodore 64 (VIC-II) — référence `c64-vic`

- **Principe.** On superpose au sprite multicolore (12×21 pixels doubles)
  un ou plusieurs sprites haute résolution (24×21) à la **même position** et
  avec le **même agrandissement** ($D017, $D01D). Chaque sprite haute
  résolution apporte sa couleur propre `$D027+n`. Le multicolore garde ses
  trois couleurs : `$D025` et `$D026` sont partagées par tous les sprites
  multicolores, `$D027+m` est propre au sprite.
- **Couleurs.** 3 + N couleurs distinctes au plus, plus le transparent ; les
  couches haute résolution apportent en plus la résolution horizontale
  pleine, pour les contours par exemple. Une même couleur peut figurer dans
  deux couches.
- **Priorité.** « Sprite 0 has the highest and sprite 7 the lowest
  priority » (vic-ii.txt § 3.8.2) ; C64-Wiki : « a sprite with a lower
  number will always overlap […] a sprite with a higher number ». Les
  couches haute résolution placées **devant** le multicolore (contour)
  reçoivent donc des numéros **inférieurs** à celui du multicolore. Placées
  derrière, elles ne se voient que là où le multicolore est transparent.
- **Coût.** 1 + N des 8 sprites (« only display up to 8 sprites within one
  raster line », § 3.8.1). Avec deux couches, on peut afficher quatre objets
  composés sans multiplexage.
- **Contraintes.** Mêmes X, Y et agrandissement pour toutes les couches.
  Dans la couche multicolore, les deux pixels d'une paire (x pair et x + 1,
  en pixels haute résolution) ont la même valeur. La priorité sur le décor
  (`$D01B`) est réglée par sprite et doit être la même pour toutes les
  couches.
- **Non vérifié** (à la rédaction ; le point (a) est depuis **confirmé dans
  VICE** par `sprite-verify c64-composite`, X = 160 et 161 ; le point (b)
  reste non vérifié et évité, voir `docs/hardware/verification.md`).
  (a) L'unité de la coordonnée X : pixel haute résolution
  pour les deux types de sprite. C'est ce que donne vic-ii.txt (§ 3.4 et
  3.8, X sur 9 bits à la précision du pixel), mais ce n'est pas écrit
  explicitement pour le multicolore : à vérifier dans VICE. (b) L'effet de
  `$D01B` quand deux couches ont des priorités différentes sur le décor
  (bizarrerie connue du VIC-II) : on l'évite en imposant le même bit à toutes
  les couches.
- **Variante écartée pour la première tranche** : deux sprites multicolores
  superposés. Ils partagent `$D025` et `$D026` et n'ajoutent donc qu'une
  couleur chacun ; l'attribution des index partagés deviendrait en plus
  ambiguë.
- **Cahier d'inception.** La correction n° 2 de `[c64-vic]` (le
  multicolore ne s'obtient pas « en regroupant les sprites par paire »)
  reste valable ; la superposition demandée ici est bien la technique
  distincte annoncée par cette correction.

Sources : <https://www.zimmers.net/cbmpics/cbm/c64/vic-ii.txt> (C. Bauer,
§ 3.8.1 et 3.8.2) ; <https://www.c64-wiki.com/wiki/Sprite>.

### 2.3 Amiga OCS/ECS et AGA — références `amiga-hrm`, `amiga-aga`

- **Sprites attachés (déjà implémentés).** Les paires possibles sont
  1→0, 3→2, 5→4 et 7→6 ; les deux sprites ont « the same size and [are]
  located at the same position », avec le bit ATTACH dans le second mot de
  contrôle. On obtient 15 couleurs + transparent prises dans les registres
  17–31, et toutes les paires peuvent être attachées en même temps (HRM,
  *Attached Sprites*). **La table 17–31 est commune à toutes les paires
  attachées.**
- **Ce que la composition ajouterait.**
  1. *Juxtaposition de paires attachées* : 2, 3 ou 4 colonnes de 16 pixels
     (OCS/ECS) donnent un objet de 32, 48 ou 64 pixels en 15 couleurs. Le
     HRM décrit la juxtaposition (*Overlapped Sprites*, fig. 4-12). En AGA,
     les colonnes font 32 ou 64 pixels selon `FMODE`. Les positions des
     colonnes sont `x`, `x + L`, `x + 2L`…
  2. *Superposition de sprites simples de paires différentes* : chaque paire
     a ses trois registres (17–19, 21–23, 25–27, 29–31), ce qui donne
     jusqu'à 12 couleurs + transparent avec 4 canaux. En AGA, ESPRM et
     OSPRM (`BPLCON4`) donnent en plus des banques différentes aux sprites
     pairs et impairs, si bien que les deux sprites d'une même paire n'ont
     plus forcément les mêmes couleurs.
  3. *Mélange de sprites simples et attachés* dans un même objet ou une même
     scène. Point vérifié et à diagnostiquer : les registres des paires
     simples (21–23, 25–27, 29–31) **font partie** de la table 17–31 des
     paires attachées. Les couleurs ne sont donc pas indépendantes.
- **Priorité.** « The lowest numbered sprite has the highest priority »
  (HRM, *Sprite Priority*). Pour la superposition, l'avant-plan reçoit le
  numéro le plus bas (*Overlapped Sprites*).
- **Coût.** 8 canaux DMA. Une colonne attachée en consomme 2, donc 4
  colonnes attachées occupent tous les canaux. La réutilisation verticale
  d'un canal (HRM, *Reusing Sprite DMA Channels*, au moins une ligne d'écart)
  n'est toujours pas gérée.
- **« Semi hardware en 16 couleurs ».** C'est exactement une paire attachée
  (16 valeurs dont le transparent), déjà livrée : voir la question 1 (§ 7).
- **Réalisé (2026-12-04, décision 6 du § 8, ADR-061).** Seul le point 1 est
  traité, pour l'OCS/ECS : mode `amiga-ocs/hw-composite`, 1 à 4 colonnes de
  16 pixels placées à `x`, `x + 16`, `x + 32`, `x + 48` (pixels basse
  résolution) avec les mêmes VSTART/VSTOP, une paire attachée par colonne,
  colonnes vides omissibles, table 17–31 commune vérifiée aussi dans les
  scènes. Les points 2 et 3 et la réutilisation verticale ne sont pas
  traités.
- **Réalisé pour l'AGA (2026-12-04, décision 7 du § 8, ADR-063).** Modes
  `amiga-aga/hw-composite-16`, `-32` et `-64` : 1 à 4 colonnes de la
  largeur `FMODE`, placées à `HSTART35 = $200 + 4·L·c` (sprites basse
  résolution), une paire attachée par colonne ; couleurs prises dans la
  banque OSPRM de `BPLCON4` (bits 3–0, registres OSPRM × 16 + 1…15),
  commune à toutes les paires attachées et vérifiée dans les scènes ;
  banque choisie à l'export (option `osprm` de `amiga-aga-sprite`, défaut
  1 : registres 17–31). Vérification : `sprite-verify aga-composite`
  (FS-UAE, A1200, 0 écart dans 4 cas, banques 1, 2 et 3).

Sources : HRM, nœuds 00C3 (*Sprite Priority*), 00C4 (*Reusing Sprite DMA
Channels*), 00C5 (*Overlapped Sprites*), 00C6 (*Attached Sprites*),
<https://discmaster.textfiles.com/file/18/Amiga%20Developer%20CD%20v2.1.iso/Reference/HTML/Hardware_Manual_guide/node00C6.html?html=true>
(même texte que <http://amigadev.grimore.org/Hardware_Manual_guide/>) ;
spécification AA (référence `amiga-aga`).

### 2.4 MSX1 et TI-99/4A (TMS9918A) — référence `tms9918`

- **Principe.** On superpose N plans monochromes de même taille (8×8 ou
  16×16, réglage global) à la même position. Chaque plan a une couleur
  (table d'attributs) et le plan de plus petit numéro est devant
  (« sprites with the smallest numbers have the highest priority »).
- **Couleurs.** N + transparent, chaque pixel ne venant que d'un seul plan.
- **Coût.** « Up to 4 sprites are placed in their order priority » sur une
  ligne. Deux couches réduisent donc à deux objets côte à côte par ligne ;
  le 5ᵉ sprite est tronqué.
- **Contraintes.** Mêmes coordonnées. L'agrandissement est global.
- **Vérifié lors de la tranche 3 (2026-12-04).** Un sprite compte sur
  toutes les lignes de sa hauteur, même où son motif est vide (non écrit
  dans les documents lus ; `sprite-verify msx1-composite`, msxec et
  openMSX). Tous les plans d'un objet couvrant les mêmes lignes, un plan de
  rang ≥ 4 n'est jamais affiché (ADR-056).

Sources : MSX2 Technical Handbook, ch. 4, § 5.2.1 (sprite mode 1)
<https://github.com/Konamiman/MSX2-Technical-Handbook/blob/master/md/Chapter4a.md> ;
TI VDP Programmer's Guide (déjà cité dans `[tms9918]`).

### 2.5 MSX2, MSX2+, turbo R (V9938/V9958, sprite mode 2) — référence `v9938`

- **Superposition simple.** Comme en MSX1, mais avec une couleur par
  **ligne** et par plan, et jusqu'à 8 plans par ligne (« up to eight sprites
  can be displayed on a given horizontal line », § 5.3.1).
- **Combinaison OU (CC).** Une ligne de plan à CC = 1 prend « the same
  priority as the sprite that has the higher priority than this sprite and
  whose CC bit is 0 and that is nearest to this sprite plane ». Là où des
  sprites de même priorité se recouvrent, la couleur affichée est le OU des
  codes, sans collision (§ 5.3.2, fig. 4.68). Pour afficher un plan à
  CC = 1, il faut un plan de plus petit numéro à CC = 0.
  - Avec un plan de base à CC = 0 suivi de N − 1 plans à CC = 1, on obtient,
    sur chaque ligne et avec des codes 1, 2, 4, 8, les **15 couleurs** de la
    palette à partir de 4 plans. La palette (16 parmi 512) doit être rangée
    selon ces codes.
  - Le bit CC est réglé ligne par ligne : on peut combiner sur certaines
    lignes seulement.
- **Coût.** N plans sur les 8 de la ligne.
- **Non vérifié.** (a) Le OU entre **plusieurs** plans à CC = 1 (3 ou 4
  plans) : le texte (« sprites having the same priority ») et le rendu
  actuel (`v | own`) l'admettent, mais `sprite-verify msx2-or` n'éprouve que
  deux plans. (b) Les plans à CC = 1 comptent dans la limite de 8 par ligne :
  c'est déduit (chaque plan occupe une entrée de ligne), pas écrit dans la
  documentation. (c) Comportement sur une ligne où le plan de base est
  présent mais son motif vide : l'éditeur suit openMSX (ADR-018), avec un
  écart connu de msxec.
- **Vérifié lors de la tranche 4 (2026-12-04).** `sprite-verify
  msx2-composite` (msxec et openMSX, C-BIOS MSX2 et MSX2+) : (a) le OU de
  3 et 4 plans est confirmé (0 écart) ; (b) les plans à CC = 1 comptent
  dans la limite de 8 par ligne (règle concurrente : 42 pixels d'écart) ;
  (c) un plan de base présent mais au motif vide laisse les plans à CC = 1
  s'afficher, et les deux émulateurs concordent sur ce cas ; l'écart de
  msxec ne concerne que les lignes **sans** plan à CC = 0, qui ne se
  présentent pas dans un objet composé (ADR-057). Non vérifié sur
  matériel ; turbo R émulé (Panasonic FS-A1GT, openMSX).
- **Cahier d'inception.** Il est conforme (« possibilité superposition ou
  fusion de sprites pour plus de nuances »).

Sources : MSX2 Technical Handbook, ch. 4, § 5.3.1, 5.3.2 (table de couleurs
des sprites, fig. 4.68), même URL qu'au § 2.4 ; code d'openMSX
(`SpriteConverter.hh`, déjà cité).

### 2.6 ZX Spectrum Next — référence `next-sprites`

- **Principe.** Un sprite à E = 0 est une **ancre**. Les sprites suivants à
  `H,N6 = 01` sont **relatifs** : le module « stores characteristics of the
  last anchor seen ». Un relatif hérite de la visibilité (ET logique) et de
  la position (ses X et Y sur 8 bits sont des décalages signés) ; il hérite
  aussi de l'offset de palette et du numéro de motif, mais seulement si les
  bits PR et PO sont posés. Le type de groupe est donné par le bit T de
  l'ancre : `T = 0` composite (sprites indépendants, sans la rotation, le
  miroir ni l'agrandissement de l'ancre) ou `T = 1` unifié (rotation, miroir
  et agrandissement de l'ancre appliqués à tout le groupe). L'ancre décide
  aussi si tout le groupe est en 4 ou en 8 bits.
- **Couleurs.** En 8 bits, rien à gagner (255 couleurs par motif). En
  4 bits, chaque tuile relative a son offset de palette, donc sa propre
  tranche de 16 couleurs : un méta-sprite 32×32 peut employer 4 × 15
  couleurs.
- **Coût.** 1 sprite par tuile (128 au total) ; au moins 100 sprites ×1 par
  ligne.
- **Non vérifié** (à la rédaction). La plage exacte des décalages
  (−128…127, déduite du format sur 8 bits signé) ; l'absence de contrainte
  d'ordre autre que « relatifs après leur ancre, jusqu'à l'ancre suivante »
  (déduite de « last anchor seen ») ; le coût par ligne des sprites relatifs
  agrandis.
- **Tranche 5 (2026-12-04).** Les deux premiers points sont **établis** par
  le VHDL (`sprites.vhd` : extension de signe du décalage de 8 bits, état
  de l'ancre remis à zéro au début de chaque ligne, puis mémorisé pour
  chaque sprite non relatif, dans l'ordre 0 → 127) et **confirmés dans
  CSpect 4.5.1** par `sprite-verify next-composite` (relatifs à −128 et
  +127 en X et en Y ; relatif placé avant toute ancre non affiché ; ancre
  invisible qui masque son relatif ; miroir et agrandissement de l'ancre
  appliqués au groupe unifié et non au groupe composite). Le coût par ligne
  des sprites agrandis vient du VHDL seul (16 × agrandissement horizontal
  cycles par sprite) : il reste **non vérifié** en émulateur, et l'éditeur
  ne produit que des sprites non agrandis.
- Le désaccord du wiki sur le bit T est déjà tranché par le VHDL : T = 1 =
  unifié, voir `[next-sprites]`.

Source : <https://wiki.specnext.dev/Sprites> ; VHDL `sprites.vhd` (déjà
cité).

### 2.7 Amstrad CPC Plus (ASIC) — référence `cpc-asic`

- Les 15 couleurs sont **communes aux 16 sprites** : superposer n'ajoute
  aucune couleur. Seule la juxtaposition (méta-sprite 32×16, 32×32…) a un
  intérêt, avec la même valeur d'agrandissement pour toutes les tuiles.
  Priorité : bordure > sprite 0 > … > sprite 15 > écran.
- Aucune limite par ligne documentée (confiance moyenne, déjà notée).
  *Tranche 7 :* 16 sprites sur les mêmes lignes sont tous affichés par
  cpcec (`sprite-verify cpcplus-composite`) ; non vérifié sur matériel.
  L'unité de X (pixels du mode 2) est établie par le raccord des tuiles
  dans cpcec, à ×1, ×2 et ×4.
- **Hors du champ de la demande** (« sprites avec leurs propres couleurs »),
  mais le modèle de méta-sprite proposé au § 3 le couvrirait sans effort.

### 2.8 Picocomputer 6502 (RP6502) — référence `rp6502-vga`

- Mode 5 : une palette **par sprite**, et dans un tableau « le suivant
  recouvre le précédent » (priorité inverse de celle du VIC-II). Superposer
  des sprites de 1, 2 ou 4 bits à palettes différentes ajoute des couleurs,
  mais le mode 8 bits en donne déjà 256 ; le mode 4 est en couleur directe.
- Utile surtout pour dépasser 64×64 en mode personnalisé, par
  juxtaposition. Le budget de cycles par ligne n'est publié que pour le
  RP6502-FPGA et l'éditeur ne le modélise pas.
- Priorité basse.
- *Tranche 7 :* méta-sprites par juxtaposition de tuiles du mode 5
  personnalisé (64×64 au plus, bords réduits) ; la superposition à palettes
  différentes n'est pas proposée (gain nul en 8 bits). Budget par ligne :
  formule du RP6502-FPGA (port.html) relevée dans `verification.md`
  ([meta-sprites]), non modélisée, non vérifiable dans RP6502-EMU.

### 2.9 Hors catalogue (pour mémoire)

- **Atari 8 bits (GTIA)** : le bit 5 de `PRIOR` ($D01B) colore d'une
  troisième couleur le recouvrement des players 0+1 et 2+3, par OU des
  couleurs. Sources secondaires seulement (atariarchives.org, *Compute!'s
  First Book of Atari Graphics*, p. 192), **non vérifié**. La machine
  n'étant pas au catalogue, il faudrait d'abord ajouter son profil complet.
- **NES, Master System** : absentes du catalogue, non étudiées.

## 3. Modèle proposé

### 3.1 Choix

| Option | Principe | Pour | Contre |
|---|---|---|---|
| A. Scènes seules (existant) | une couche = un sprite, une scène les empile | rien à ajouter au format | impossible en C64 et pour le mélange simple/attaché Amiga (un mode par projet) ; frames non synchronisées ; pas de dessin sur l'image composée |
| B. Couches stockées séparément | chaque frame porte une trame par couche | souplesse totale (pixel caché choisi à la main) | gros impact sur le noyau (outils, historique, table lumineuse, sérialisation) ; deux sources de vérité |
| **C. Image composée et index par couche (recommandée)** | la frame garde **une** image, dans une palette logique étendue où chaque index désigne une couche ; la décomposition en sprites matériels est une fonction déterministe, appelée par la validation, le rendu matériel et les exports | aucun changement des outils de dessin ; un pixel dit lui-même sa couche ; les encodeurs existants servent tels quels pour chaque couche | les cas où le pixel caché importe sont réglés par une règle documentée et non à la main (suffisant pour les techniques du § 2) |

L'option C garde **un mode par projet**. On ajoute des modes « composés » au
catalogue (par exemple `c64/hw-composite`), qui déclarent une règle de
composition. Un sprite de ce mode porte la description de ses couches. Un
sprite à une seule couche haute résolution ou multicolore reste possible
dans ce même mode : un projet `c64/hw-composite` mélange donc sprites
simples et sprites composés, ce qui lève la limite « un mode par projet »
pour ce cas sans toucher au modèle général.

### 3.2 Types indicatifs

```rust
// sprite-core (données, sérialisées)
pub struct Sprite {
    // … champs actuels …
    /// Couches matérielles d'un sprite composé (`None` = sprite simple).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<LayerStack>,
}

pub struct LayerStack {
    pub layers: Vec<Layer>, // de l'avant vers l'arrière (priorité)
}

pub struct Layer {
    pub kind: LayerKind,       // propre à la technique, validé par le profil
    pub name: String,
    pub visible_in_editor: bool, // affichage seulement, jamais exporté
}

pub enum LayerKind {
    C64Multicolor,
    C64Hires,
    AmigaAttachedColumn { column: u8 },
    AmigaSimple { pair: u8 },
    TmsPlane,
    V9938Plane { or_with_base: bool }, // CC = 1 sur toutes ses lignes
    NextRelative { dx: i8, dy: i8, palette_offset: u8 },
    Tile { dx: i32, dy: i32 },          // CPC Plus, RP6502
}

// sprite-hardware (règles, sans GUI)
pub enum CompositionRule {
    C64MulticolorHires { max_layers: u8 },  // 8 sprites
    AmigaAttachedColumns { column_width: u32, max_columns: u8 },
    PriorityOverlay { max_layers: u8 },     // TMS9918, V9938 simple
    V9938Or { max_layers: u8 },
    NextAnchored { unified: bool },
    Tiles { tile: Size },
}

pub struct LayerFrame { pub layer: usize, pub mode: &'static ModeProfile,
                        pub frame: Frame, pub offset: Point }

/// Décompose une frame composée en frames matérielles, ou explique
/// (diagnostics localisés) pourquoi c'est impossible.
pub fn decompose(mode: &ModeProfile, project: &Project, sprite: &Sprite,
                 frame: &Frame) -> Result<Vec<LayerFrame>, Vec<Diagnostic>>;
```

`ModeProfile` reçoit un champ `composition: Option<CompositionRule>` ; les
modes existants gardent `None`.

### 3.3 Index par couche : exemple C64

Palette logique d'un sprite `c64/hw-composite` avec une couche multicolore
et N couches haute résolution, en pixels haute résolution (24×21) :

| Index | Couche | Registre |
|---|---|---|
| 0 | — | transparent |
| 1 | multicolore | `$D025` (partagé) |
| 2 | multicolore | `$D027+m` (propre) |
| 3 | multicolore | `$D026` (partagé) |
| 3 + k | haute résolution k (1 ≤ k ≤ N) | `$D027+n_k` (propre) |

Règles de décomposition, déterministes et documentées dans le rustdoc :

1. Un pixel d'index 3 + k va dans la couche k (bit 1), et nulle part
   ailleurs.
2. Dans la couche multicolore, chaque paire de pixels (x pair, x + 1) prend
   l'index multicolore commun des pixels de la paire qui en ont un. Deux
   index multicolores différents dans une paire sont une erreur :
   `compose.c64-mc-pair` (frame, paire x/2, ligne y).
3. Couche haute résolution devant (cas par défaut) : sous un pixel haute
   résolution, la paire multicolore prend la valeur de l'autre pixel de la
   paire (le corps continue sous le contour) ou reste transparente.
4. Couche derrière : le pixel haute résolution exige que la paire
   multicolore soit transparente. Sinon, erreur `compose.c64-hidden`.

Propriété testée : pour toute frame valide, le rendu des couches
décomposées, empilées selon la priorité matérielle, est identique au rendu
de la frame composée.

### 3.4 Scènes

Un placement d'un sprite composé compte **autant de canaux que de
couches** : nombre total, limite par ligne et paires Amiga. Les couches
reçoivent des numéros matériels consécutifs dans l'ordre de priorité. La
validation de scène gagne trois diagnostics :

- `scene.composite-channels` : plus de canaux que le matériel n'en a ;
- `scene.amiga-shared-registers` : une paire simple réutilise des registres
  de la table attachée 17–31 ;
- `scene.c64-mc-shared` : les `$D025` et `$D026` de deux sprites
  multicolores diffèrent.

La case « OU » des placements reste disponible pour les compositions libres
du MSX2. La technique `V9938Or` en est la forme intégrée (réalisée sous le
nom `CompositionRule::V9938Planes`, avec `LayerKind::V9938Plane { slot,
combine }`, ADR-057).

### 3.5 Format de projet

- **Version 4.** Ajout de `Sprite::layers`, omis quand il vaut `None`. Une
  version antérieure du logiciel refusera le fichier
  (`FormatError::FutureVersion`) au lieu de perdre silencieusement les
  couches.
- **Migration v3 → v4** : identité (aucun sprite n'a de couches) ; test de
  bout en bout v1 → v4.
- Le projet conserve l'image composée (donnée éditable) ; les exports
  produisent les couches.
- **Conversion de mode.** La conversion `c64/hw-multicolor` →
  `c64/hw-composite` est sans perte (une couche multicolore). La conversion
  inverse aplatit le sprite, avec un aperçu des pertes. La commande
  « Décomposer en sprites séparés » n'est possible que si le mode cible est
  celui du projet, ce qui n'est pas le cas en C64 : elle est remplacée par
  l'export PNG des couches.

## 4. Interface

| Étape | Proposition |
|---|---|
| Création | Menu Sprite → « Nouveau sprite composé… », visible si le mode a une règle de composition. Le dialogue propose la technique (si le mode en offre plusieurs), le **nombre de couches** (C64 : couche multicolore oui/non, plus 1 à 7 couches haute résolution, total ≤ 8 ; Amiga : 1 à 4 colonnes ; MSX : 2 à 4 plans), la position des couches haute résolution (devant/derrière) et la couleur propre de chaque couche. Le coût s'affiche en direct (« 3 sprites sur 8 ; 2 objets de ce type par ligne »). |
| Palette | Entrées groupées par couche, avec un en-tête (« Multicolore — sprite 2 », « Haute résolution 1 — sprite 0 ») ; une même couleur peut figurer dans deux couches. |
| Dessin | Sur l'image composée, avec les outils habituels : choisir un index, c'est choisir une couche, donc la répartition est automatique. Option « Couche active seule » : les pixels des autres couches sont protégés, et le remplissage et la pipette s'en tiennent à la couche. Pas d'édition d'une couche « isolée » à part : elle reviendrait à cette option. |
| Visibilité | Un œil par couche et une vue « couche seule ». C'est un affichage pur, qui ne modifie jamais les données (même principe que la table lumineuse). La grille des paires 2×1 du multicolore C64 est affichée sur demande. |
| Aperçu | « Aperçu matériel » : rendu des couches décomposées, avec la priorité et le OU réels. Les pixels où l'aperçu diffère de l'image éditée sont surlignés (ce qui ne peut arriver que sur une frame invalide). |
| Diagnostics | Erreurs de décomposition localisées : sprite, animation, frame, couche, pixel ou paire, ligne. Mode **strict** : un trait qui crée une erreur nouvelle est annulé (ADR-038). Mode **assisté** : trait conservé, avec des réparations proposées, prévisualisées et annulables, par exemple uniformiser une paire multicolore (index majoritaire) ou déplacer le pixel dans une couche haute résolution libre. |
| Scènes | Un sprite composé se place comme un sprite ordinaire. La liste des placements affiche « 3 canaux » ; les lignes en surcharge sont comptées couche par couche. |

## 5. Validation, exports et vérification

| Machine | Validation | Export (exporteurs existants étendus) | Vérification |
|---|---|---|---|
| C64 | paires multicolores, nombre de couches ≤ 8, agrandissement et `$D01B` communs | `c64-raw` : N + 1 blocs de 64 octets par frame, couche par couche ; le manifeste donne les numéros de sprites, les bits `$D01C`, les couleurs `$D027+n` et la position commune. Le programme de vérification de `sprite-verify` affiche l'objet composé ; `c64-basic-sprites` (`.prg` d'exemple) suit dans la tranche 6. **Réalisé** (ADR-059) : `c64-basic-sprites` et `c64-basic` (routine `c64c`), une couche par sprite matériel | `sprite-verify c64-composite` : VICE (`x64sc -exitscreenshot`), écran comparé au rendu de la décomposition, avec des cas « devant », « derrière » et X impair (point non vérifié (a) du § 2.2) |
| Amiga OCS/ECS | colonnes ≤ 4, couleurs dans la table 17–31, partage avec les paires simples | `amiga-sprite` : une structure attachée par colonne (paire 2k/2k+1), `HSTART` décalé de 16·k, manifeste des canaux | `sprite-verify amiga` étendu : FS-UAE, A500, 2 et 4 colonnes. **Réalisé** (ADR-061, paires juxtaposées seulement) : mode `hw-composite`, au plus 4 colonnes (8 canaux), diagnostic `scene.amiga-attached-colors` des registres 17–31 entre placements d'une scène ; `amiga-sprite` : par frame et par colonne, structure du sprite pair puis de l'impair (ATTACH), manifeste des numéros de sprites, HSTART, VSTART et registres 17–31 ; cible dédiée `sprite-verify amiga-composite` (FS-UAE, A500 : 0 écart à 2 colonnes, 4 colonnes et 4 colonnes dont une omise). Pas de partage avec des paires simples (mélange non demandé) |
| Amiga AGA | idem, colonnes de 16, 32 ou 64 px selon `FMODE` | `amiga-aga-sprite` | `sprite-verify aga` étendu : FS-UAE, A1200. **Réalisé** (ADR-063) : modes `hw-composite-16/32/64`, banque OSPRM commune (diagnostic `scene.amiga-attached-colors`), `amiga-aga-sprite` : par frame et par colonne, structures larges (2 ou 4 mots par ligne de données), manifeste FMODE, HSTART35, banque et `BPLCON4`, option `osprm` ; cible dédiée `sprite-verify aga-composite` (FS-UAE, A1200 : 0 écart à 2 colonnes de 32, 4 colonnes de 64, 4 colonnes de 64 dont une omise, 2 colonnes de 16) |
| MSX1, TI-99/4A | ≤ 4 plans par ligne, taille commune | `msx1-patterns` : motifs et couleurs de N plans consécutifs | `sprite-verify msx1` étendu : msxec et openMSX ; TI-99 validé par tests seulement, comme aujourd'hui. **Réalisé** (ADR-056) : plans de rang ≥ 4 avertis (`compose.tms-per-line`) et leurs pixels refusés (`compose.tms-line-limit`) ; `msx1-patterns` (un motif par plan, manifeste des attributs) et `msx1-rom` ; cible dédiée `sprite-verify msx1-composite` (msxec et openMSX, 0 écart, cas de la limite par ligne compris) ; TI-99 validé par tests (vecteurs). Tranche 6 (ADR-059) : `msx-basic-sprites`, `PUT SPRITE` par plan, `sprite-verify msx-basic-composite` |
| MSX2, 2+, turbo R | ≤ 8 plans par ligne ; OU : existence d'une décomposition ligne par ligne, palette rangée par codes | `msx2-sprites` : **bit CC posé automatiquement** dans la table de couleurs des plans combinés, ce qui lève la limite du README pour les sprites composés | `sprite-verify msx2-or` étendu à 3 et 4 plans : openMSX en référence, msxec en écart documenté (ADR-018) **Réalisé** (ADR-057) : superposition, OU à codes fixes et OU à codes choisis ligne par ligne (recherche exhaustive) ; `msx2-sprites` (un motif et 16 octets de couleur par plan, bit CC posé, tables `-scene<k>.col` des scènes), `msx2-rom` ; cible dédiée `sprite-verify msx2-composite` (msxec et openMSX : 0 écart, OU à 4 et 3 plans, superposition, règle par ligne tranchée) ; turbo R validé par tests. Tranche 6 (ADR-059) : `msx-basic-sprites`, `COLOR SPRITE$` par plan avec le bit CC, `sprite-verify msx-basic-composite` (0 écart jusque sur le turbo R d'openMSX) |
| Spectrum Next | tuiles 16×16, décalages −128…127, ancre unique | `next-sprites` : attributs de 5 octets, ancre puis relatifs (E = 1, `H,N6 = 01`, PR/PO), T selon le type | `sprite-verify next` étendu : CSpect |
| CPC Plus | tuiles 16×16, agrandissement commun | `cpcplus-asic` : sprites consécutifs, positions décalées | `sprite-verify cpcplus` : cpcec |
| RP6502 | tuiles, ordre du tableau inversé | `rp6502-xram` : entrées consécutives du tableau | `sprite-verify rp6502` : RP6502-EMU |

L'export `png-atlas` garde l'image composée et ajoute, en option, une
planche par couche. Le JSON décrit les couches : numéro, mode de base,
décalage.

## 6. Découpage en tranches

Chaque tranche fait l'objet d'un commit et livre le code, les tests
(unitaires, de propriétés, vecteurs binaires, émulateur), le rustdoc, les
deux manuels LaTeX en français (avec une figure TikZ des couches), et les
mises à jour de `traceability.md` (F15), `support-matrix.md`,
`verification.md` et des ADR. Estimation relative : S = 1, M = 2, L = 3.

| # | Tranche | Contenu | Taille |
|---|---|---|---|
| 1 | **C64 : multicolore + couches haute résolution** | `Sprite::layers`, format v4 et migration, `CompositionRule`, `decompose`, mode `c64/hw-composite`, validation et réparations, aperçu matériel, dialogue de création, palette par couche, visibilité ; `c64-raw` ; scène comptant les canaux ; `sprite-verify c64-composite` ; tutoriel C64 dans le manuel utilisateur ; ADR-055 (ADR-054 : roue de couleurs) | L |
| 2 | **Amiga OCS/ECS : paires attachées juxtaposées** — *reprise (2026-12-04), portée réduite aux paires juxtaposées OCS/ECS, implémentée (ADR-061)* ; ~~superposition de paires, mélange simple/attaché, AGA~~ (non demandés, décision 6 du § 8) | réalisé : `TileTarget::AmigaAttached { width }` sur la règle `Tiles` (colonne = tuile de 16 × 256, `row` toujours 0, 2 sprites par tuile), mode `amiga-ocs/hw-composite`, diagnostics de canaux et de registres 17–31, `amiga-sprite` étendu, dialogue « Couches », CLI `tC.0`, `sprite-verify amiga-composite`, format de projet inchangé (4) ; prévu au départ : règles `AmigaAttachedColumns` (OCS/ECS, AGA 16/32/64) et superposition de paires simples ; diagnostic de partage des registres ; `amiga-sprite` et `amiga-aga-sprite` ; `sprite-verify amiga` et `aga` étendus | M |
| 3 | **MSX1 / TI-99/4A : plans superposés** — *implémentée le 2026-12-04 (ADR-056)* | règle `PriorityOverlay`, `msx1-patterns`, vérification msxec et openMSX ; réalisé : `LayerKind::TmsPlane`, mode `msx1/hw-composite` (et `ti99`), 32 plans dont 4 affichables, `msx1-rom`, BASIC limité aux sprites d'un plan, `sprite-verify msx1-composite`, format de projet inchangé (4) | S |
| 4 | **MSX2 / 2+ / turbo R : superposition et OU** — *implémentée le 2026-12-04 (ADR-057)* | `V9938Or` (décomposition par ligne), bit CC posé à l'export, `msx2-or` à 3–4 plans ; correction des commentaires périmés (§ 1) ; réalisé : `LayerKind::V9938Plane`, `CompositionRule::V9938Planes`, mode `hw-composite` (MSX2, MSX2+, turbo R), trois techniques, image en codes de couleur, bit CC posé (sprites et scènes), `msx2-rom`, BASIC limité aux sprites d'un plan, `sprite-verify msx2-composite`, format de projet inchangé (4) | M |
| 5 | **Spectrum Next : sprites relatifs** — *implémentée le 2026-12-04 (ADR-058)* | ancre et relatifs, composite ou unifié, offsets de palette en 4 bits ; `next-sprites` et `next-nex` ; CSpect ; réalisé : `LayerKind::NextAnchor`/`NextRelative` (case de la grille, offset, type du groupe), `CompositionRule::NextRelative`, modes `hw-composite-8bit` et `hw-composite-4bit`, image découpée en tuiles 16×16 (tuiles vides omissibles, offsets déduits), `next-sprites` (fichier `.att`) et `next-nex`, `sprite-verify next-composite`, format de projet inchangé (4) | M |
| 6 | **Exports BASIC des sprites composés** — *implémentée le 2026-12-04 (ADR-059)* | `c64-basic-sprites`, `msx-basic-sprites` (`COLOR SPRITE$` avec CC) ; réalisé : forme « composée » des programmes dès qu'un sprite a plusieurs couches (forme simple inchangée sinon), C64 familles D (sous-programme « composer ») et A (routine `c64c`), MSX1 et mode 2 (MSX2, MSX2+, turbo R), `sprite-verify c64-basic-composite` et `msx-basic-composite` ; Next et TI-99/4A sans export BASIC | M |
| 7 | **CPC Plus et RP6502 : méta-sprites** — *implémentée le 2026-12-04 (ADR-060)* | règle `Tiles` ; `cpcplus-asic`, `rp6502-xram` ; réalisé : `LayerKind::Tile` et `CompositionRule::Tiles` génériques (tuiles du Next généralisées : `tile_grid`, `omit_empty_tiles`, origine des couches), modes `hw-composite-x1/x2/x4` (CPC Plus) et `hw-composite-1/2/4/8bpp` (RP6502, mode 5 personnalisé), `compose.no-tile`, `cpcplus-asic`, `cpcplus-cpr`, `rp6502-xram`, `rp6502-asm`, `rp6502-basic` (l'exemple déplace toutes les tuiles), `sprite-verify cpcplus-composite` et `rp6502-composite`, format de projet inchangé (4) ; pas d'export Locomotive BASIC à l'origine, ajouté ensuite (`cpcplus-basic`, 2026-12-04, ADR-062) | S |

Ordre recommandé : 1 → 2 (la demande), puis 4 avant 3 si l'on veut d'abord
résoudre la limite « bit CC non posé ». Les tranches 6 et 7 sont
facultatives.

## 7. Questions ouvertes

1. **Amiga, « semi hardware en 16 couleurs ».** La paire attachée (15
   couleurs + transparent) existe déjà et est validée par FS-UAE. Que
   souhaites-tu de plus : (a) des objets plus larges, faits de 2 à 4 paires
   juxtaposées ; (b) le mélange de sprites simples et attachés dans un même
   projet ; (c) autre chose, par exemple la réutilisation verticale des
   canaux ou un mélange sprite + blitter ?
2. **C64, couches.** Couches haute résolution devant seulement (contour
   classique), ou choix devant/derrière par couche ? Faut-il aussi des
   objets **sans** couche multicolore (2 ou 3 couches haute résolution) et,
   plus tard, deux couches multicolores ?
3. **Stockage.** Valides-tu l'option C (image composée, index par couche,
   décomposition déterministe), plutôt que des couches stockées séparément
   (option B) ?
4. **Un mode par projet.** D'accord pour ajouter des modes « composés »
   (`c64/hw-composite`…) qui accueillent aussi les sprites simples, plutôt
   que de rendre le mode propre à chaque sprite (changement bien plus
   profond) ?
5. **Suite.** Après le C64 et l'Amiga, quel ordre pour MSX2 (CC), MSX1/TI,
   Next, BASIC, CPC Plus/RP6502 ? Faut-il ajouter l'Atari 8 bits (players
   0+1 / 2+3 en OU) comme nouvelle machine ?

## 8. Décisions (2026-12-04)

1. **Amiga** : rien de plus. Le mode `amiga/hw-sprite-attached` existant
   répond à la demande « semi hardware en 16 couleurs » ; la tranche 2 est
   écartée (elle pourra être reprise plus tard).
2. **C64** : l'ordre des couches est **libre** (chaque couche haute
   résolution devant ou derrière la couche multicolore, les numéros de
   sprites étant attribués en conséquence), et les objets **sans** couche
   multicolore (couches haute résolution seules) sont autorisés.
3. **Stockage** : option C validée (image composée, index par couche,
   décomposition déterministe à l'export), avec des modes « composés » par
   machine (`c64/hw-composite`…) et le format de projet v4.
4. **Ordre** : tranche 1 (C64), puis 3 (MSX1/TI), 4 (MSX2 et bit CC),
   5 (Next), 6 (BASIC), 7 (CPC Plus/RP6502).
5. **Atari 8 bits** : non ajouté pour l'instant.
6. **Amiga, reprise de la tranche 2 (2026-12-04)** : l'utilisateur reprend
   l'Amiga, avec une portée réduite aux **paires attachées juxtaposées** de
   l'OCS/ECS (option (a) de la question 1) : un objet de 32, 48 ou 64 pixels
   fait de 2 à 4 colonnes de 16 pixels, une paire attachée par colonne
   (0/1, 2/3, 4/5, 6/7), registres 17–31 communs à toutes les colonnes,
   mêmes VSTART/VSTOP, colonnes vides omissibles. L'AGA (colonnes de 32 ou
   64 pixels) viendra plus tard ; le modèle lui reste ouvert
   (`TileTarget::AmigaAttached { width }`). La superposition de sprites
   simples, le mélange simple/attaché et la réutilisation verticale des
   canaux ne sont pas demandés ; la réutilisation verticale reste une
   limite documentée. Réalisation : ADR-061, exigence F45.
7. **Amiga AGA (2026-12-04)** : l'utilisateur demande la composition pour
   l'AGA. Colonnes de 16, 32 ou 64 pixels selon `FMODE` (largeur commune à
   tous les sprites, donc fixée par le mode : `hw-composite-16`, `-32`,
   `-64`), une paire attachée par colonne, 4 colonnes et 8 canaux au plus,
   positions `x + L·c` avec les mêmes VSTART/VSTOP. Couleurs : les paires
   attachées lisent la banque OSPRM de `BPLCON4`, commune à toutes les
   colonnes et à tous les objets d'une scène, comme la table 17–31 de
   l'OCS ; la banque est une option d'export (`osprm`, 0 à 15, défaut 1),
   pas une donnée du projet (format 4 inchangé). Positionnement au pixel
   basse résolution (`SPRES` = 00), comme les modes AGA existants. Le modèle
   distingue le jeu de circuits (`TileTarget::AmigaAttached { chipset,
   width }`). Réalisation : ADR-063, exigence F47.
8. **Grille × couches (2026-12-10)** : l'utilisateur demande qu'un sprite
   composé puisse être plus grand qu'un sprite matériel : l'image est
   découpée en **tuiles** (grille) **et** en **couches** (superposition).
   Chaque couche couvre toute l'image ; chacune de ses tuiles non vides est
   un sprite matériel placé à la position de l'objet plus le décalage de la
   tuile, de la couleur propre de la couche ; les tuiles vides sont omises ;
   les numéros sont attribués couche par couche (l'ordre libre des couches
   de la décision 2 est conservé) ; le budget de sprites de la machine
   s'applique au total, scènes comprises, avec une erreur localisée et une
   réparation assistée. Ordre : **C64** (même mode `c64/hw-composite`, tailles
   multiples de 24×21 jusqu'à 192×168, ADR-073, exigence F57, fait le
   2026-12-10), puis **MSX1/TI** (`PriorityOverlay`, même mode
   `hw-composite`, tailles multiples de 8×8 jusqu'à 256×192, tuiles de
   16×16 ou 8×8, 4 tuiles occupées par rangée, ADR-074, exigence F58, fait
   le 2026-12-10), puis **MSX2, MSX2+ et turbo R** (`V9938Planes`, même
   mode `hw-composite`, tailles multiples de 8×8 jusqu'à 256×208, tuiles de
   16×16 ou 8×8, chaque tuile avec sa propre table de couleurs par ligne ;
   numéros **case par case** puis plan par plan dans la case, seule
   numérotation compatible avec le OU (bit CC), tuile du plan de base
   toujours gardée en OU ; 32 sprites et 8 par ligne, plans à CC = 1
   compris ; octet Y 216 refusé dans les scènes, ADR-075, exigence F59, fait
   le 2026-12-10). **Les trois tranches sont faites.** Format de projet
   inchangé (la pile ne change pas, seule la taille grandit).
