# Vérification matérielle — sources, arbitrages et corrections du cahier

> Ce document trace, machine par machine, les **références consultées**, les
> **décisions** prises dans le code et les **désaccords** avec
> `conception/inception.md`. La formulation du cahier est conservée ; chaque
> correction est expliquée. Les clés entre crochets (`[zx-ula]`) sont celles
> utilisées dans le champ `references` des profils (`crates/sprite-hardware`).
>
> Date de la passe de vérification : **2026-11-22**. Méthode : recherche
> documentaire (manuels techniques, wikis de référence, datasheets),
> confrontation des sources, puis tests de conformité dans le code. Les
> vérifications en émulateur (jalons 2 à 5) sont décrites en fin de
> document ; aucune vérification sur matériel réel n'a encore été faite.

Légende des niveaux de confiance : **haute** (plusieurs sources concordantes
ou documentation constructeur), **moyenne** (une seule source secondaire),
**faible** (non confirmé).

---

## Profils implémentés

### [pc-modern] PC moderne

- Aucune contrainte matérielle. Les modes RGB 16 bits (5-6-5), RGB 24 bits,
  RGBA 32 bits et indexé 256 couleurs (palette 24 bits) sont des
  **conventions logicielles** universelles, non des limites d'un matériel
  précis.
- Décision : RGB 16 bits = 5 bits rouge, 6 bits vert, 5 bits bleu (format
  le plus répandu, ex. `RGB565` des API graphiques).
- Confiance : haute.

### [zx-ula] ZX Spectrum 16K/48K/128K/+2/+3

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Écran | 256×192, bitmap 1 bpp, 6144 octets à 16384 | WoS 48K reference, Wikipedia *ZX Spectrum graphic modes* | haute |
| Attributs | blocs 8×8 (32×24), 768 octets à 22528 | idem | haute |
| Octet d'attribut | bit 7 FLASH, bit 6 BRIGHT, bits 5–3 PAPER, bits 2–0 INK | idem | haute |
| BRIGHT | un bit par bloc, s'applique à l'encre **et** au papier | idem | haute |
| Couleurs | 8 × 2 luminosités, noir brillant = noir → 15 couleurs distinctes | idem | haute |
| Adresse d'un octet bitmap | `010 y7 y6 y2 y1 y0 y5 y4 y3 x7..x3` (tiers entrelacés) | WoS | haute |
| Fichier `.SCR` | 6912 octets = bitmap (6144) + attributs (768) | WoS | haute |
| FLASH | échange encre/papier toutes les 16 trames | WoS | haute |

Sources : <https://worldofspectrum.org/faq/reference/48kreference.htm>,
<https://en.wikipedia.org/wiki/ZX_Spectrum_graphic_modes>.

Décisions :
- Palette logique **fixe** de 16 entrées : index 0–7 normaux, 8–15 brillants
  (`code = BRIGHT×8 + couleur`, couleur en ordre GRB : noir, bleu, rouge,
  magenta, vert, cyan, jaune, blanc).
- Valeurs RGB d'affichage : 0xD7 (normal) / 0xFF (brillant), approximation
  courante des émulateurs ; elles n'ont aucun effet sur l'export.
- Validation du color clash sur les **pixels opaques** de chaque bloc 8×8, le
  sprite étant supposé aligné sur la grille des attributs. Le noir (0 ou 8)
  est compatible avec les deux valeurs de BRIGHT.
- FLASH non géré (toujours 0 à l'export).
- Largeur multiple de 8 imposée pour l'export aligné octet (contrainte de
  l'encodeur, pas du matériel).
- Le cahier dit « une couleur papier et une couleur encre par blocs de 8×8 »
  et « possibilité de changer les deux couleurs entre deux frames » :
  **conforme** ; les attributs sont dérivés de chaque frame indépendamment.

Point non traité : le *color clash* avec le **fond** de la scène (attributs
réécrits sur un décor) relève de la validation de scène (phase 3).

### [c64-vic] Commodore 64 — sprites matériels VIC-II

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Nombre | 8 sprites matériels | C64-Wiki *Sprite*, *VIC* | haute |
| Taille | 24×21, 63 octets dans un bloc de 64 (64ᵉ octet inutilisé) | idem | haute |
| Haute résolution | 1 bit/pixel : 0 transparent, 1 couleur propre `$D027+n` | idem | haute |
| Multicolore | bit par sprite dans `$D01C` ; 12×21 pixels doubles ; `00` transparent, `01` `$D025`, `10` `$D027+n`, `11` `$D026` | idem | haute |
| Agrandissement | Y : `$D017`, X : `$D01D` | idem | haute |
| Limite par ligne | les 8 sprites peuvent partager une ligne ; au-delà, multiplexage par interruption raster | idem | haute |

Sources : <https://www.c64-wiki.com/wiki/Sprite>, <https://www.c64-wiki.com/wiki/VIC>.

**Corrections du cahier** :
1. « La couleur 0 est réservée pour la transparence » : **inexact**. C'est le
   *motif de bits* `0` (haute résolution) ou `00` (multicolore) qui est
   transparent, pas la couleur n° 0 (noir) de la palette. Le noir est une
   couleur de sprite valide. Dans l'éditeur, l'index logique 0 est le motif
   transparent, et les index 1–3 portent des couleurs librement choisies.
2. « Multicouleur (en regroupant les sprites par paire) » : **inexact**. Le
   mode multicolore est un réglage **par sprite**. La superposition de deux
   sprites pour obtenir plus de couleurs est une technique distincte
   (sprite composite, prévue en phase 3 ; réalisée pour le C64 par le mode
   `hw-composite`, ci-dessous).

Palette d'affichage : valeurs « Pepto » (approximation du signal VIC-II).

#### Mode `c64/hw-composite` — sprites composés (2026-12-04, ADR-055)

Un objet affiché par **plusieurs sprites matériels superposés** : au plus
une couche multicolore et des couches haute résolution, 8 sprites au plus
(proposition `docs/requirements/proposition-composition-sprites.md`, § 2.2).

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Priorité entre sprites | le sprite de plus petit numéro est devant : « Sprite 0 has the highest and sprite 7 the lowest priority » ; la couche de rang `r` (0 = devant) est destinée au sprite `n + r` | vic-ii.txt (C. Bauer) § 3.8.2 ; C64-Wiki *Sprite* | haute ; **validé par émulateur** |
| Coût | une couche = un sprite matériel ; 8 sprites par ligne au plus ; une scène compte toutes les couches de chaque placement | vic-ii.txt § 3.8.1 | haute |
| Couleurs | `$D025` (index 1) et `$D026` (index 3) partagés par **tous** les sprites multicolores ; `$D027+n` propre à chaque couche (index 2 pour le multicolore, 3 + k pour la couche haute résolution k) | C64-Wiki *Sprite* | haute ; partage contrôlé dans les scènes (`scene.c64-mc-shared`) |
| Paires multicolores | les deux pixels haute résolution d'une paire (x pair, x + 1) de la couche multicolore ont la même valeur ; une couche haute résolution placée **derrière** n'est visible que là où la paire est transparente | format des blocs (`c64-raw`, ci-dessus) | haute ; diagnostics `compose.c64-mc-pair`, `compose.c64-hidden` |
| (a) Unité de la coordonnée X | **pixel haute résolution** pour les deux types de sprite : à X impair, le corps multicolore reste aligné sur les couches haute résolution | vic-ii.txt § 3.4 et 3.8 (implicite) ; **`sprite-verify c64-composite`** à X = 160 et X = 161 | **validé par émulateur** (VICE 3.7.1) ; non vérifié sur matériel |
| (b) `$D01B` différent entre couches | effet non vérifié (bizarrerie connue du VIC-II) : **évité**, le manifeste de l'export impose le même bit `$D01B` à toutes les couches | — | **non vérifié** |

Décision : mode `hw-composite` à 11 index (0 transparent ; 1–3 couche
multicolore ; 3 + k couche haute résolution k, k = 1…7). Le rang d'une
couche fixe sa priorité, pas son index. Une image composée par frame,
décomposée de façon déterministe par `sprite_hardware::compose`, chaque
couche étant encodée par l'encodeur du mode simple correspondant. Variante
écartée (proposition, § 2.2) : deux couches multicolores superposées.

Vérification (2026-12-04) : `sprite-verify c64-composite` (VICE 3.7.1,
`x64sc`, palette Pepto, filtre désactivé) : sprite de trois couches
(contour haute résolution devant = sprite 0, corps multicolore = sprite 1,
couche haute résolution derrière = sprite 2), blocs de l'export `c64-raw`,
registres du manifeste ; capture comparée pixel par pixel à l'image
composée éditée (et non à la décomposition) : **0 écart** à X = 160 et à
X = 161.

##### Grille × couches (2026-12-10, ADR-073)

Un objet **plus grand qu'un sprite** : l'image (multiple de 24×21, 192×168
au plus) est coupée en tuiles de 24×21 depuis le coin haut gauche ; chaque
tuile occupée d'une couche est un sprite matériel décalé de
`(24·colonne, 21·ligne)`.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Positions indépendantes | chaque sprite a son X (9 bits : `$D000+2n` + bit `n` de `$D010`) et son Y (`$D001+2n`, 8 bits) : des sprites décalés de 24 et 21 pixels se raccordent sans trou ni recouvrement | vic-ii.txt § 3.8 (registres 0–16) ; C64-Wiki *Sprite* | haute ; **validé par émulateur** (cas 72×42 à cheval sur X = 256 : bit 8 différent selon la tuile) |
| Budget | 8 sprites en tout, et autant par ligne : une grille de `k` tuiles occupées sur `c` couches coûte `k` sprites ; au-delà, les sprites 8 et suivants n'existent pas | vic-ii.txt § 3.8.1 | haute ; erreur `compose.grid-budget`, problème localisé par tuile, `scene.too-many-sprites` |
| Priorité entre tuiles | plus petit numéro devant, aussi entre sprites qui ne se recouvrent que partiellement ; numérotation couche par couche, donc toute tuile d'une couche de devant passe devant toute tuile d'une couche de derrière | vic-ii.txt § 3.8.2 | haute ; **validé par émulateur** (cas 48×21 : contour sur la tuile de droite devant le corps multicolore à deux tuiles ; cas 72×42 : couche haute résolution derrière, visible dans les trous du corps) |
| Couleurs | une couche = une couleur propre, écrite dans le `$D027+n` de chacune de ses tuiles ; `$D025`/`$D026` communs ; bit `$D01C` par tuile selon le type de sa couche | C64-Wiki *Sprite* | haute ; **validé par émulateur** (manifeste relu par `sprite-verify`) |
| Agrandissement | `$D017`/`$D01D` par sprite, mais commun à toutes les tuiles d'un objet : les décalages doublent (48, 42) | vic-ii.txt § 3.8 | haute ; **validé par émulateur** (`c64-basic-composite`, cas A agrandi) |
| Bouclage | X + décalage au-delà de 511 et Y + décalage au-delà de 255 bouclent comme les registres | vic-ii.txt § 3.8 (largeur des registres) | haute ; **non signalé** par l'éditeur (position choisie par le programme) ; BASIC famille D : `x and 511`, `y and 255` |

Vérification (2026-12-10) : `sprite-verify c64-composite` (VICE 3.7.1,
`x64sc`, Pepto, filtre désactivé, isolation Xephyr de `capture.rs`) : les
deux cas d'avant (0 écart) et trois cas en grille dont le programme prend
les décalages, couleurs et `$D01C` **dans le manifeste** de `c64-raw` :
48×42 haute résolution seule (4 sprites) en (100, 150), 48×21 multicolore +
contour haute résolution (3 sprites) en (161, 120), 72×42 contour + corps
multicolore de 6 tuiles + couche haute résolution derrière (8 sprites) en
(240, 100), à cheval sur X = 256 ; capture comparée pixel par pixel à toute
l'image composée éditée : **0 écart** dans les trois cas. Un premier essai
du cas 48×42 en Y = 80 donnait 15 écarts, tous dus au texte de démarrage du
BASIC sous le sprite (capture lue) : le cas a été déplacé sous le texte.
`sprite-verify c64-basic-composite` : les quatre cas d'avant et deux cas en
grille (sprite de 48×21 à 3 sprites et deux frames, sprite de 24×42 à
2 sprites ; famille D forme « grille », famille A routine `c64g` agrandie
avec trois appels hors limites ignorés ; dernier placement sur les
sprites 5 à 7 au-delà de X = 255) : **0 pixel différent** dans les six cas.
Aucun processus VICE ni Xephyr restant après chaque exécution (`ps`).

### [cpc-ga] Amstrad CPC 464/664/6128 — Gate Array

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Couleurs | 27 (3 niveaux par composante) ; firmware `n = 9·V + 3·R + B` | CPCWiki (miroir oldwiki) *CPC Palette* | haute |
| Modes | 0 : 160×200 16 encres ; 1 : 320×200 4 ; 2 : 640×200 2 | CPCWiki *Whole Memory Guide*, Wikipedia | haute |
| Mode 0, octet | pixel gauche : bits d'encre 0/1/2/3 → bits 7/3/5/1 ; pixel droit : 6/2/4/0 | CPCWiki | haute |
| Mode 1, octet | pixel *k* (0–3) : bit d'encre 0 → bit 7−k ; bit d'encre 1 → bit 3−k | CPCWiki | haute |
| Mode 2, octet | 8 pixels, bit 7 = pixel de gauche | CPCWiki | haute |
| Codes Gate Array | firmware 0 → `&54` … 26 → `&4B` (table `GATE_ARRAY_CODES`) ; 5 doublons sur 32 codes | CPCWiki *CPC Palette* | haute |
| Mémoire écran | `&C000` par défaut, ligne suivante d'une rangée de caractères à `+&800`, rangées espacées de 80 octets | CPCWiki | haute |

Sources :
<https://oldwiki.cpcwiki.eu/index.php/Amstrad_Whole_Memory_Guide_-_The_display_system>,
<https://oldwiki.cpcwiki.eu/index.php/CPC_Palette>,
<https://en.wikipedia.org/wiki/Amstrad_CPC>.

**Correction du cahier** : « Modes 160×256, 320×256, 640×256 » → les modes
standard ont **200 lignes**. Davantage de lignes nécessite de reprogrammer le
CRTC (overscan) ; tailles exactes non confirmées → listé « prévu ».

Décisions : transparence par masque logiciel optionnel (pas de transparence
matérielle sur CPC) ; largeur multiple de 2/4/8 pour l'export aligné octet.

Point à confirmer : la palette par défaut du firmware (encres 0–15) utilisée
comme palette initiale provient de la mémoire de l'auteur (manuel
utilisateur) ; elle n'a aucun effet sur la conformité puisque toute palette
de 27 couleurs est valide.

### [tms9918] MSX1 (TMS9918A/9928A/9929A) — sprites matériels

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Plans | 32 sprites | MSX Red Book ch. 2, Wikipedia *TMS9918* | haute |
| Par ligne | 4 au maximum ; le 5ᵉ positionne le drapeau 5S et son numéro | idem | haute |
| Taille | 8×8 ou 16×16 (globale), agrandissement ×2 global | idem | haute |
| Couleur | une seule par sprite, code 0 transparent, 15 couleurs | idem | haute |
| Motif 16×16 | 4 blocs de 8 octets : haut-gauche, bas-gauche, haut-droit, bas-droit | Red Book fig. 24 | haute |

Sources : MSX Red Book chapitre 2 (copie
<https://unpkg.com/@nataliapc/mcp-openmsx@1.2.13/resources/book--the-msx-red-book/Chapter2_Video_Display_Processor.md>),
<https://www.msx.org/wiki/SCREEN>, <https://en.wikipedia.org/wiki/TMS9918>.

**Correction du cahier** (modes logiciels, non implémentés) : il n'existe pas
de mode MSX1 « 256×192 avec mêmes contraintes que Spectrum » (attributs 8×8
par cellule). SCREEN 2 impose 2 couleurs par segment **8×1** ; SCREEN 1
associe une paire de couleurs à des **groupes de 8 codes de caractères**. On
peut imiter le Spectrum en SCREEN 2 en donnant les mêmes couleurs aux 8 lignes
d'une tuile.

Palette d'affichage : table de R. Nabet reprise par MAME
(`tms9928a.cpp`, `set_palette`), calculée à partir des tensions Y, R−Y, B−Y
de la fiche technique du TMS9928A (Y = 0,299 R + 0,587 G + 0,114 B, zéro à
0,47 V) : modèle des signaux, non mesuré sur un moniteur ; valeurs
inchangées, source précisée le 2026-12-12 (ADR-078). Le mode SCREEN 2
(Graphic II) est modélisé sous `[tms9918-graphic2]` (Coleco ADAM, puis
MSX1 et TI-99/4A depuis ADR-079).

### [tms9918] TI-99/4A — sprites matériels (jalon 2)

- Même VDP TMS9918A/9929A que le MSX1 : 32 sprites, 4 par ligne (le 5ᵉ
  positionne 5S et son numéro), 8×8 ou 16×16, motif 16×16 en quatre blocs
  haut-gauche, bas-gauche, haut-droit, bas-droit (noms multiples de 4),
  agrandissement ×2 séparé, couleur 0 transparente. Profil `ti99/hw-sprite`
  identique à `msx1/hw-sprite`, export `msx1-patterns` commun.
- Piège documentaire : les documents TI numérotent les bits du poids fort
  (bit 0) au poids faible ; « bit 6 » de VR1 (taille) = masque `>02`.
- Source : TI VDP Programmer's Guide, §7 et §9
  <https://map.grauw.nl/resources/video/ti-vdp-programmers-guide.pdf>. Confiance haute.

### [tms9918-composite] MSX1 et TI-99/4A — sprites composés de plans superposés (2026-12-04, ADR-056)

Mode `hw-composite` de `msx1` (et de `ti99`, qui partage `msx1::MODES`) :
un objet affiché par **plusieurs plans monochromes superposés**, un par
couleur (proposition `docs/requirements/proposition-composition-sprites.md`,
§ 2.4 et tranche 3).

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Priorité | le plan de plus petit numéro est devant : « Sprites with the smallest numbers have the highest priority » ; la couche de rang `r` (0 = devant) est destinée au plan `n + r` | MSX2 Technical Handbook, ch. 4 § 5.2.1 (règle héritée du TMS9918A ; même texte pour le mode 1) | haute ; **validé par émulateur** |
| Limite par ligne | 4 sprites au plus par ligne de balayage, ceux de plus petit numéro (« up to 4 sprites are placed in their order priority ») ; le 5ᵉ lève 5S : « set to 1 when there are more than four sprites on any pixel line » | MSX2 Technical Handbook ch. 4 § 5.2.1 ; MSX Red Book ch. 2, *VDP Status Register* | haute ; **validé par émulateur** |
| Comptage d'un sprite | un sprite compte sur **toutes les lignes de sa hauteur** (8 ou 16, ×2 si agrandi), même là où sa ligne de motif est vide | non écrit dans les documents consultés (le TI VDP Programmer's Guide n'a pas pu être lu : PDF scanné) ; **`sprite-verify msx1-composite`, cas 2** | **validé par émulateur** (msxec et openMSX 19.1 ; le cas départage la règle concurrente « seules les lignes de motif non vides comptent » : 51 pixels d'écart) ; non vérifié sur matériel |
| Conséquence | tous les plans d'un objet ont le même Y et la même taille : un plan de rang ≥ 4 n'est **jamais** affiché ; pile de plus de 4 plans admise avec l'avertissement `compose.tms-per-line`, pixel d'un tel plan refusé (`compose.tms-line-limit`) | déduction des deux lignes précédentes | haute |
| Couleur | une par plan, octet 3 de l'attribut (bits 3–0, code 0 transparent) ; propre au plan | Red Book ch. 2 ; [tms9918] ci-dessus | haute |
| Taille, agrandissement | globaux (registre 1) : communs à tous les plans de tous les objets | Red Book ch. 2 | haute |
| Pixels masqués | impossibles : chaque pixel de l'image composée appartient à un seul plan (pas d'équivalent de `compose.c64-hidden`) | construction | — |

Décision : 33 index (0 transparent ; k = plan k, k = 1…32, rôle
`PerSprite`) ; `CompositionRule::PriorityOverlay { max_sprites: 32,
per_line: 4 }` ; jusqu'à 32 plans par objet (limite du VDP), dont seuls
les 4 premiers de la pile peuvent être affichés. Le multiplexage (alterner
les plans d'une image à l'autre pour dépasser 4 par ligne, au prix d'un
scintillement) **n'est pas géré**. L'agrandissement n'est pas modélisé
dans les scènes (information seulement, comme pour `hw-sprite`). Le rendu
d'une scène affiche tous les sprites ; seul le diagnostic `scene.per-line`
signale ceux que le VDP omettra.

Vérification (2026-12-04) : `sprite-verify msx1-composite`, msxec 20241224
`-m0` et openMSX 19.1 (C-BIOS MSX1). Cas 1 : cartouche `msx1-rom` exportée,
objet A (plans 1, 2, 3) en (8, 8) et objet B (pile `plan2,plan1`) en
(8, 32), capture comparée à l'image composée éditée : **0 pixel
différent** dans les deux émulateurs. Cas 2 : motifs `msx1-patterns`, A
(3 plans, pixels sur les 8 premières lignes du motif) en (40, 100), B
(2 plans) en (48, 108) ; sur les lignes 108–115, cinq sprites couvrent la
ligne : **0 pixel différent** avec la règle retenue dans les deux
émulateurs (51 avec la règle concurrente) ; la validation de la scène
équivalente signale `scene.per-line` sur y = 108, hauteur 8, exactement les
lignes où le 5ᵉ plan disparaît. **TI-99/4A non émulé** (ni ROM ni
infrastructure TI dans `sprite-verify`) : `msx1-patterns` y reste « validé
par tests (vecteurs) ».

#### Grille × couches (2026-12-10, ADR-074)

Un objet **plus grand qu'un sprite** : l'image (multiple de 8×8, 256×192 au
plus) est coupée en tuiles de 16×16 si ses deux dimensions sont multiples
de 16, de 8×8 sinon ; chaque tuile occupée d'un plan est un sprite matériel
décalé de `(T·colonne, T·ligne)`.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Taille des tuiles | taille des sprites du VDP, 8×8 ou 16×16, **globale** (bit SI du registre 1) : une seule taille de tuile pour tout l'écran ; l'agrandissement (bit MAG) est distinct et double les décalages | MSX Red Book, ch. 2 (registre 1) ; MSX2 Technical Handbook, ch. 4 § 5.2 | haute ; `project.uniform-size`/`scene.uniform-size` comparent les tuiles |
| Positions indépendantes | chaque sprite a ses octets Y et X : des sprites décalés de 8 ou 16 pixels se raccordent sans trou | Red Book, ch. 2, *Sprite Attribute Table* ; Technical Handbook, fig. 4.61 | haute ; **validé par émulateur** (cas 3) |
| Limite par ligne | les tuiles d'une même rangée couvrent les mêmes lignes : 4 tuiles occupées au plus par rangée, tous plans confondus ; au-delà, les sprites de plus grand numéro disparaissent sur ces lignes | Technical Handbook, ch. 4 § 5.2.1 ; règle « toute la hauteur » vérifiée par le cas 2 d'ADR-056 | haute ; **validé par émulateur** (cas 3 : bande de 64×16 à 4 sprites par ligne et objet de trois plans à 4 sprites par ligne affichés en entier) ; erreur `compose.grid-line` |
| Octet Y | ligne du haut − 1, modulo 256 (&FF pour la ligne 0) : « a sprite will always be one pixel lower on the screen than the equivalent graphic point » ; « the top line of the screen is not 0 but 255 » | Red Book, ch. 2 ; Technical Handbook, ch. 4 § 5.2.2 | haute ; **validé par émulateur** (toutes les cartouches écrivent Y − 1) |
| Y = 208 | « special vertical coordinate value of 208 (D0H) » : les sprites suivants sont ignorés ; « Setting this value in 208 (D0H) causes sprites after this plane not to be displayed » | Red Book, ch. 2 ; Technical Handbook, ch. 4 § 5.2.2, fig. 4.61 | haute ; **validé par émulateur** (cas 4 : sprite 0 d'octet Y 208 hors écran puis 4 sprites visibles : écran vide ; avec 209 : les 4 sprites affichés) ; erreur `scene.tms-y208`, BASIC 208 → 209 |
| X | 8 bits, 0 à 255 ; bit EC (octet 3, bit 7) : décalage de 32 pixels vers la gauche (« will shift the sprite thirty-two pixels to the left ») | Red Book, ch. 2 ; Technical Handbook, ch. 4 § 5.2.2 | haute ; EC **non géré** par l'éditeur ; tuile au-delà de 255 cachée par le BASIC (cas BASIC : bande coupée à X = 255, **validé par émulateur**) |
| Désaccord avec `inception.md` | aucun | — | — |

Vérification (2026-12-10) : `sprite-verify msx1-composite`, msxec 20241224
`-m0` et openMSX 19.1 (C-BIOS MSX1), isolation Xephyr de `capture.rs`. Les
deux cas d'avant (0 écart), puis : cas 3, cartouche `msx1-rom` exportée
d'un carré de 32×32 sur un plan (4 tuiles de 16×16), d'une bande de 64×16
sur un plan (4 sprites sur chacune de ses lignes) et d'un objet de 32×16
dont les trois plans occupent la tuile de gauche, celle de droite et une
zone à cheval derrière (4 sprites par ligne), en (8, 8), (8, 48) et
(8, 72), capture comparée aux images composées éditées : **0 pixel
différent** dans les deux émulateurs ; cas 4, motifs de la bande et table
écrite par la cartouche : un sprite d'octet Y 208 puis quatre sprites en
(40, 80) : écran vide attendu et obtenu (**0 pixel différent**), et avec
l'octet 209 les quatre sprites affichés (**0 pixel différent**).
`sprite-verify msx-basic-composite` : programme `msx-basic-sprites` en
forme « grille », cinq placements (le carré en (200, 192) sur les sprites
0–3, dont la rangée 1 tombe sur l'octet Y 208 ; le carré, la bande et
l'objet de trois plans visibles ; une bande en X = 220 dont la 4ᵉ tuile,
X = 268, est cachée) dans msxec `-m0` (ROM MSX BASIC 1983, Disk BASIC 1.0) :
**0 pixel différent** (sans la substitution 208 → 209, les sprites 2 et
suivants auraient disparu, cf. cas 4) ; même programme dans openMSX 19.1,
machine Panasonic FS-A1GT (turbo R, ROM système désignées par
`OPENMSX_SYSTEMROMS=~/Emulations/MSX`) : **0 pixel différent**. La cible
complète (11 cas msxec et openMSX turbo R, cas d'avant compris) est
**réussie**, 0 pixel différent partout (relancée le même jour). Aucun processus openMSX, msxec ni Xephyr
restant après chaque exécution (`ps`). TI-99/4A toujours non émulé.

### [v9938] MSX2 — sprites en mode 2 (jalon 2)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Nombre / par ligne | 32 sprites, 8 par ligne (le 9ᵉ positionne S#0 bit 6) | haute |
| Couleurs | table de 16 octets par sprite, une couleur par ligne : bit 7 EC, bit 6 CC, bit 5 IC, bit 4 = 0, bits 3–0 couleur ; table placée 512 octets avant la table d'attributs | haute |
| 8×8 | seuls les octets 0–7 de la table sont lus (déduit du code d'openMSX, non écrit dans les documents) | moyenne |
| Transparence | code 0 transparent tant que TP (R#8 bit 5) = 0 | haute |
| Motifs | même disposition que le TMS9918 (HG, BG, HD, BD) | haute |
| Palette | 16 entrées × 9 bits ; écriture : R#16 = n° d'entrée, puis deux octets sur le port #9A : `0 R2 R1 R0 0 B2 B1 B0` puis `0 0 0 0 0 G2 G1 G0` (auto-incrément) | haute |
| Palette par défaut | valeurs du MSX2 Technical Handbook (0,0,0), (0,0,0), (1,6,1), (3,7,3)… | haute |

Sources : V9938 Technical Data Book <http://map.grauw.nl/resources/video/v9938/v9938.xhtml>,
MSX2 Technical Handbook ch. 4 <https://raw.githubusercontent.com/Konamiman/MSX2-Technical-Handbook/master/md/Chapter4a.md>,
code d'openMSX (`SpriteConverter.hh`).

**Combinaison OU (bit CC, jalon 3)**. Un sprite dont la ligne a CC = 1 se
combine par OU avec les sprites plus prioritaires (numéro inférieur) qu'il
recouvre. Les documents ne disent pas ce qui se passe sur une ligne où le
sprite CC = 1 ne recouvre **aucun** sprite CC = 0 plus prioritaire ; les
émulateurs divergent :

- openMSX (`SpriteConverter.hh`) : le sprite CC = 1 n'est **pas affiché**
  sur une ligne sans sprite CC = 0 plus prioritaire présent ;
- msxec 20241224 : il est affiché normalement.

Décision : le modèle (`render_scene`, `HardwareLimits::or_combine`) suit
**openMSX** (choix documenté et réversible : c'est l'émulateur dont le
code décrit explicitement cette règle ; en pratique, un sprite CC = 1
accompagne toujours son sprite de base et le cas litigieux ne se présente
pas dans une scène bien construite ; l'éditeur n'avertit aujourd'hui que
pour un placement combiné en tête de liste, `scene.combine-first`, et le
rendu de scène montre les lignes masquées). La vérification `msx2-or` le confirme : écran openMSX
identique au rendu de scène sur les 256×192 pixels ; msxec diffère
seulement sur les lignes sans sprite CC = 0 (écart compté et documenté,
pas une erreur). Confiance : moyenne-haute (non vérifié sur matériel).

Non géré : décalage EC (32 pixels à gauche), bit IC (collisions).
Depuis l'ADR-057, l'export `msx2-sprites` pose lui-même le bit CC dans la
table de couleurs des scènes (`<base>-scene<k>.col`) et des sprites
composés ([v9938-composite]).

### [v9938-composite] MSX2, MSX2+ et turbo R — sprites composés en mode 2 : superposition et OU (2026-12-04, ADR-057)

Mode `hw-composite` de `msx2` et de `msx2plus` (partagé par le turbo R) :
un objet affiché par **plusieurs plans du sprite mode 2**, superposés ou
combinés par OU grâce au bit CC (proposition
`docs/requirements/proposition-composition-sprites.md`, § 2.5 et
tranche 4).

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Octet de couleur | un par ligne et par plan : bit 7 EC, bit 6 CC, bit 5 IC, bits 3–0 code ; 16 octets par plan | MSX2 Technical Handbook ch. 4 § 5.3.2 ; [v9938] ci-dessus | haute |
| Priorité | plus petit numéro devant (même règle qu'en mode 1) ; la couche de rang `r` est destinée au plan `n + r` | Handbook ch. 4 § 5.3.1 | haute ; **validé par émulateur** |
| OU | une ligne à CC = 1 prend la priorité du plan à CC = 0 de numéro inférieur le plus proche ; là où les motifs se recouvrent, le code affiché est le OU des codes, sans collision ; il faut un plan à CC = 0 de numéro inférieur (note 2) | Handbook ch. 4 § 5.3.2 ; openMSX `SpriteConverter::drawMode2` | haute ; **validé par émulateur** |
| Plan de base vide | un plan à CC = 0 présent sur la ligne mais au motif vide à l'endroit d'un pixel laisse les plans à CC = 1 qui le suivent s'afficher (code = OU des seuls plans à CC = 1) | non écrit dans le Handbook ; code d'openMSX ; **`sprite-verify msx2-composite`, cas 2** | **validé par émulateur** (msxec et openMSX 19.1 concordent) ; non vérifié sur matériel |
| Plans à CC = 1 en tête de ligne | non affichés tant qu'aucun plan à CC = 0 ne les précède sur la ligne | openMSX (`SpriteChecker::checkSprites2`) ; msxec diffère (voir [v9938]) | moyenne-haute ; **ne se présente pas** dans un objet composé : tous ses plans couvrent les mêmes lignes et le plan de base (CC = 0) a le plus petit numéro |
| Limite par ligne | 8 sprites par ligne, **plans à CC = 1 compris** ; un objet de N plans occupe N sprites sur chacune de ses lignes | Handbook § 5.3.1 (le texte ne dit pas si les plans CC comptent) ; openMSX `checkSprites2` ; **`sprite-verify msx2-composite`, cas 2** | **validé par émulateur** : la règle concurrente « CC hors des 8 » donne 42 pixels d'écart, « seuls les recouvrements comptent » 237 ; non vérifié sur matériel |
| Nombre de plans en OU | 4 au plus (codes de 4 bits : 4 plans de codes 1, 2, 4, 8 donnent déjà les 15 couleurs ; un 5ᵉ n'ajoute rien) | construction | — |
| EC, IC | toujours à 0 | choix (non gérés) | — |

Décision : `CompositionRule::V9938Planes { per_line: 8, max_or: 4 }` ; image
composée en codes 0 à 15 ; trois techniques (superposition, OU à codes
fixes, OU à codes choisis ligne par ligne par une recherche exhaustive et
déterministe) ; plan de base à CC = 0, plans suivants à CC = 1 en OU ; bit
CC posé à l'export (sprites et tables `<base>-scene<k>.col` des scènes).
L'aperçu matériel applique la règle d'openMSX.

Vérification (2026-12-04) : `sprite-verify msx2-composite`, msxec
20241224 `-m1` et openMSX 19.1 (C-BIOS MSX2), puis openMSX C-BIOS MSX2+.
Cas 1 : cartouche `msx2-rom` exportée, objet A (4 plans en OU de codes 1,
2, 4, 8), objet B (OU à codes libres, 3 plans) et objet C (superposition,
3 plans), capture comparée à l'image composée éditée : **0 pixel
différent** dans msxec, openMSX MSX2 et openMSX MSX2+ (les pixels de code 1
ont la couleur du fond de la cartouche et ne sont pas discriminés ; les
codes 2 à 15 le sont). Cas 2 : objet P
(OU, plan de base vide sur ses 4 premières lignes) en (40, 100), objet Q
en (80, 108), sprite simple E en (120, 112) : 9 sprites sur les lignes
112–115 ; **0 pixel différent** avec la règle retenue dans les deux
émulateurs, 42 avec « CC hors des 8 », 237 avec « recouvrement
seulement » ; la validation de la scène équivalente signale
`scene.per-line` sur y = 112, hauteur 4. **Turbo R** : cas 1 exécuté
dans openMSX 19.1 (Panasonic FS-A1GT, ROM système de l'utilisateur via
`OPENMSX_SYSTEMROMS`, 2026-12-04), 0 pixel différent ; `msx2-sprites` et
`msx2-rom` y sont donc « validés par émulateur » en mode composé.

Non géré : décalage EC, bit IC, décalage entre plans, multiplexage.

#### Grille × couches (2026-12-10, ADR-075)

Un sprite de `hw-composite` peut mesurer un multiple de 8×8 jusqu'à
256×208 : chaque plan est découpé en tuiles de la taille des sprites du
VDP et chaque tuile occupée d'un plan est un sprite matériel avec sa propre
table de couleurs par ligne, décalé de `(T·colonne, T·ligne)`.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Taille des tuiles | 8×8 ou 16×16, **globale** (bit SI du registre 1) ; MAG distinct | Handbook ch. 4 § 5.3 (« Except for this, it is the same as the sprite mode 1 ») ; [tms9918-composite] | haute ; `project.uniform-size`/`scene.uniform-size` comparent les tuiles |
| Table de couleurs par tuile | chaque sprite a ses 16 octets de couleur : deux tuiles côte à côte d'un même plan peuvent avoir des couleurs différentes sur la même ligne | Handbook ch. 4 § 5.3.2 (une table de 16 octets par plan de sprite) | haute ; **validé par émulateur** (cas 3 : carré de 32×32 en superposition à deux couleurs par ligne et par tuile, différentes d'une tuile à l'autre) |
| OU entre tuiles | un sprite à CC = 1 se combine avec le sprite à CC = 0 de numéro inférieur le plus proche, là où leurs motifs se recouvrent : les plans en OU d'une case doivent suivre immédiatement son plan de base ; numérotation case par case retenue | Handbook ch. 4 § 5.3.2 ; openMSX `drawMode2` | haute ; **validé par émulateur** (cas 3 : bande de 64×16 en OU de codes 2 et 4, 4 cases × 2 plans, et objet 24×16 en OU en tuiles 8×8) |
| Plan de base gardé | en OU, la tuile du plan de base d'une case occupée est gardée même vide (elle porte la ligne à CC = 0) | règle d'openMSX ([v9938-composite], « plan de base vide ») ; choix de l'éditeur (msxec diffère, ADR-018) | haute ; coût d'un sprite par case dont le plan de base est vide |
| Limite par ligne | les tuiles d'une même rangée couvrent les mêmes lignes : 8 tuiles occupées au plus par rangée, plans à CC = 1 compris | Handbook § 5.3.1 ; règle « CC comptés » vérifiée par le cas 2 | haute ; **validé par émulateur** (cas 3 : bandes de 64×16 en OU et de 128×16 à 8 sprites par ligne affichées en entier) ; erreur `compose.grid-line` |
| Octet Y | ligne du haut − 1 modulo 256, comme en mode 1 | Handbook ch. 4 § 5.3 et § 5.2.2 | haute ; **validé par émulateur** |
| Y = 216 | « setting this value to 216 (D8H) causes sprites after this sprite plane not to be displayed » ; 208 n'a pas de rôle en mode 2 | Handbook ch. 4 § 5.3.2 | haute ; **validé par émulateur** (cas 4 : sprite 0 d'octet Y 216 puis 8 sprites visibles : écran vide ; avec 208 et avec 217 : les 8 sprites affichés) ; erreur `scene.v9938-y216`, BASIC 216 → 217 |
| X | 8 bits ; EC (bit 7 de chaque octet de couleur) : décalage de 32 pixels à gauche, réglable ligne par ligne | Handbook ch. 4 § 5.3.2 | haute ; EC **non géré** ; tuile au-delà de 255 cachée par le BASIC |
| Désaccord avec `inception.md` | aucun | — | — |

Vérification (2026-12-10) : `sprite-verify msx2-composite`, msxec 20241224
`-m1`, openMSX 19.1 (C-BIOS MSX2, C-BIOS MSX2+, Panasonic FS-A1GT avec
`OPENMSX_SYSTEMROMS=~/Emulations/MSX`), isolation Xephyr de `capture.rs`.
Les deux cas d'avant : 0 écart (cas 1 sur les quatre machines, cas 2 :
0 pixel avec la règle retenue, 42 et 237 avec les règles concurrentes).
Cas 3, cartouches `msx2-rom` exportées : tuiles de 16×16 (carré 32×32 de
deux plans superposés, 8 sprites ; bande 64×16 en OU de codes 2 et 4,
8 sprites sur chacune de ses lignes ; bande 128×16 d'un plan, 8 sprites
par ligne ; en (8, 8), (8, 48) et (8, 72)) et tuiles de 8×8 (R1 = &40 ;
objet 24×16 en OU, 12 sprites dont 6 par ligne ; ligne 40×8, 5 sprites ;
en (8, 8) et (8, 32)) : **0 pixel différent** sur les quatre machines, codes
1 à 15 employés (code 1 = couleur du fond, non discriminé). Cas 4 (motifs
et couleurs `msx2-sprites` de la bande 128×16, table écrite par la
cartouche) : sprite 0 d'octet Y 216 puis les 8 tuiles en (40, 80) : écran
vide attendu et obtenu ; octets 208 et 217 : bande affichée ; **0 pixel
différent** dans les trois variantes et sur les quatre machines.
`sprite-verify msx-basic-composite` : programme `msx-basic-sprites` en
forme « grille » du mode 2 (`grid_project` : carré 32×32, bande 64×16 en
OU, bande 128×16), quatre placements qui emploient les 32 sprites : le
carré en (200, 200) sur les sprites 0–7, dont la rangée 1 tombe sur
l'octet Y 216 (remplacé par 217 : sans cette garde, tous les sprites
suivants disparaîtraient, cf. cas 4) ; le carré visible ; la bande en OU
(8 sprites par ligne) ; la bande d'un plan en X = 150, dont la 8ᵉ tuile
(X = 262) est cachée par le programme ; dans msxec `-m1` (MSX2, ROM de
1985) et `-m2` (MSX2+, ROM de 1988), Disk BASIC 1.0, et openMSX 19.1 sur le
Panasonic FS-A1GT : **0 pixel différent** (2717 pixels de sprite, 15
couleurs). Capture à 90 s au lieu de 40 : le chargement des 1152 octets de
`DATA` est plus long (une première exécution à 40 s capturait l'écran
avant les sprites). Cible complète : 12 cas, tous à 0 pixel différent.
Aucun processus openMSX, msxec ni Xephyr restant après chaque exécution
(`ps`).

### [dai-pgg] DAI Personal Computer — générateur graphique programmable (jalon 5, 2026-11-23 et 2026-11-26)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Liste d'affichage | en RAM, lue à adresses **décroissantes** depuis `&BFFF` (configuration 48 Ko ; la banque A `&0000–&3FFF` n'est jamais lue) ; par ligne : octet de mode (adresse impaire), octet de contrôle de couleur, puis un champ de 2 octets (octet haut à l'adresse impaire) par groupe de 8 points ; ligne suivante à `L − (2 + 2F)` | haute (vérifiée) |
| Octet de mode | bits 7–6 : 00 graphique 4 c., 01 caractères 4 c., 10 graphique 16 c., 11 caractères 16 c. ; bits 5–4 : 88, 176, 352, 528 points ; bits 3–0 : r, la ligne dure 2 (r + 1) balayages | haute (vérifiée) |
| Contrôle de couleur | bit 7 : appliquer ; bit 6 : 1 = ligne normale (0 = couleur unitaire) ; bits 5–4 : registre ; bits 3–0 : couleur ; **un registre par ligne** | haute (vérifiée pour les 4 registres) |
| 4 couleurs | point k = bit 7−k ; index = (bit de l'octet haut) × 2 + (bit de l'octet bas) → registre 0–3 | haute (vérifiée) |
| 16 couleurs | octet haut = motif (1 = avant-plan), octet bas = avant-plan (7–4) et fond (3–0) : **2 couleurs par champ 8×1** ; règle d'extension du fond (le fond précédent se prolonge jusqu'au premier point d'avant-plan) non émulée par MAME, évitée par l'encodeur (avant-plan = couleur du premier point) | haute (format), moyenne (extension, non observée) |
| Écran retenu | 260 lignes de 352 points (r = 0), 130 de 176 (r = 1) ou 65 de 88 (r = 3) : 520 balayages, pixels carrés (« circles come out round ») ; 4 lignes de chargement des registres, 3 lignes de bourrage (r = 15) pour atteindre 604 balayages | haute (vérifiée) |
| 528 points | bits 5–4 = 11 : 66 champs de 8 points, **134 octets par ligne**, même codage des champs qu'en 352 points ; MAME dessine chaque point sur **2 unités** (3 en 352 points) : même largeur totale (1056 unités), pixels **2:3** ; la largeur du mode texte (66 caractères) est la même | haute (MAME `dai_v.cpp`, `case 0x03` ; vérifiée, 2026-11-26) |
| 528 points : hauteur | **240 lignes** (r = 0, 480 balayages) : avec 260 lignes, la liste d'affichage (34 840 octets d'image) descendrait sous `&4000`, où le programme d'exemple est chargé ; 240 lignes + lignes de service = 32 352 octets (`&BFFF` → `&41A0`). Choix de l'éditeur dicté par la mémoire, qui coïncide avec le « 528×240 » de l'infobox (correction n° 11) sans source primaire | choix documenté |
| Lignes de service | depuis le 2026-11-26, les 4 lignes de chargement des registres et les lignes de bourrage du programme d'exemple sont en **88 points** (24 octets) quelle que soit la résolution de l'image : l'octet de mode est lu à chaque ligne, la résolution peut changer d'une ligne à l'autre ; nombre de lignes de bourrage calculé pour atteindre 604 balayages (3 pour 520 balayages d'image, 4 pour 480) | haute (vérifiée dans les huit modes) |
| Palette | 16 couleurs fixes (noms du PCRM) ; valeurs RVB de MAME (`dai_v.cpp`), approximation d'un encodeur PAL/SECAM | moyenne (affichage) |

Sources : DAI Personal Computer Reference Manual ch. 1–3 et 6
<https://electrickery.nl/comp/dai/PCRM/PCRM_c03.html> (et `PCRM_c02.html`,
`doc/PCRM6.pdf`), « Some info on the DAI Programmable Graphics Generator »
<https://electrickery.nl/comp/dai/progGraphGen.html> ; code de MAME 0.264
(`src/mame/dai/dai_v.cpp`, `dai.cpp`, `dai_m.cpp`).

**Désaccords consignés.** Lignes « couleur unitaire » en 88 et 176 points :
MAME consomme 6 octets, les documents 2 ou 4 ; les profils ne les utilisent
pas. MAME n'émule pas l'extension du fond en 16 couleurs ni le décalage de
l'octet de couleur des modes caractères, et garde les registres de couleur
d'une image à l'autre.

Décision : profil `dai`, modes `sw-528-16`, `sw-528-4` (2026-11-26),
`sw-352-16`, `sw-352-4`, `sw-176-16`, `sw-176-4`, `sw-88-16`, `sw-88-4` ; 16 couleurs : palette fixe, contraintes
`ColorsPerBlock` 8×1 (2 couleurs) et `UniformBlockMask` 8×1 (champ entier
opaque ou transparent, diagnostic `block.mask`) ; 4 couleurs : 4 registres
parmi 16 pour l'écran, masque au point près. Exporteurs `dai-linear` (3 octets
par champ : masque, haut, bas) et `dai-asm` (routine Intel 8080,
`sjasmplus --i8080`, binaire brut pour `&1000`) (ADR-035).

Vérification : `sprite-verify dai` (MAME 0.264, pilote `dai`, ROM `dai.zip`
de l'utilisateur, `-video none`) : injection Lua en `&1000` (banque A), PC à
`&1000`, capture native 1056×302, image à partir de la ligne 4 ; comparaison
**exacte** avec la palette de MAME, registres de test 1, 3, 12, 14 en
4 couleurs : **0 pixel différent** dans les six modes (2026-11-23). Un
prototype préalable (352 points, 16 couleurs, motif connu) avait donné
0 écart sur 352 × 260 points. Le 2026-11-26, après l'ajout du 528 points et
le passage des lignes de service en 88 points (ADR-040) : **0 pixel
différent** dans les huit modes (un point de 528 couvre 2 colonnes de la
capture).

### [enterprise-nick] Enterprise 64/128 — modes PIXEL, LPIXEL et ATTRIBUTE de Nick (jalon 5, 2026-11-23 et 2026-11-25)

| Point | Valeur retenue | Confiance |
|---|---|---|
| LPT | blocs de 16 octets : SC (256 − lignes), MB (b7 VINT, b6–b5 couleurs 2/4/16/256, b4 VRES, b3–b1 mode, b0 RELOAD), LM, RM (b0–b5 marges), LD1, LD2 (poids faible d'abord), COL0–COL7 ; adresse par les ports `&82` (A4–A11) et `&83` (A12–A15, b6 et b7 à 1 en marche ; écrire `H`, `H|&40`, `H|&C0` force le rechargement) | haute |
| Écran retenu | 256 lignes PIXEL avec VRES, marges 11 et 51 (40 créneaux) : 640/320/160/80 pixels, **80 octets par ligne**, image en `&0000–&4FFF` (adresses Nick), LPT de 312 lignes en `&5000` avec la synchronisation verticale du guide | haute (vérifiée) |
| Pixels | 2 c. : bit 7 = gauche ; 4 c. : pixel i = bit(3−i)·2 + bit(7−i) ; 16 c. : pixel 0 = b7 + 2·b3 + 4·b5 + 8·b1, pixel 1 = b6 + 2·b2 + 4·b4 + 8·b0 ; 256 c. : l'octet est la couleur | haute (vérifiée) |
| Couleur | octet `G0 R0 B0 G1 R1 B1 G2 R2` (b7 → b0), **indice 2 = poids fort** : R = b0·4 + b3·2 + b6, V = b1·4 + b4·2 + b7, B = b2·2 + b5 | haute (vérifiée) |
| Couleurs 8–15 (16 c.) | `8 × FIXBIAS + (n − 8)` en octets de couleur, FIXBIAS = port `&80` b0–b4 : bloc de 8 couleurs commun à l'écran | haute (vérifiée) |
| Mémoire | Nick voit les segments `&FC–&FF` (adresse Nick N = segment `&FC + N / &4000`) sans la pagination de Dave ; le Z80 les voit par les ports `&B0–&B3` ; `&B4` = interruptions de Dave | haute |
| LPIXEL (mode 7) | un octet par créneau, chaque pixel deux fois plus large qu'en PIXEL, **même codage des octets** : 320/160/80/40 pixels, **40 octets par ligne** ; LD2 inutilisé | haute (MAME `do_lpixel`, `write_pixels_lpixel` ; vérifiée, 2026-11-25) |
| ATTRIBUTE (mode 2) | par créneau, un octet d'attribut lu en LD1 (bits 7–4 = couleur de fond, 3–0 = couleur d'avant-plan, couleurs 0–15 : COL0–7 de la LPT, 8–15 = bloc FIXBIAS) et un octet de motif lu en LD2 (8 points doublés, bit 7 = gauche, 1 = avant-plan) : 320 points, **2 couleurs par cellule de 8 points** ; bits de couleur de MB non lus par MAME (mis à 0) | haute (MAME `do_attr`, `get_color_index` ; vérifiée, 2026-11-25) |
| ATTRIBUTE : lignes | MAME recharge LD1 au début de chaque ligne d'une même entrée de LPT (`NICK_ATTR_MODE` : « reload LD1 ») et fait avancer LD2 : les attributs seraient communs à toutes les lignes de l'entrée (cellules 8 × N). Avec **une entrée de LPT par ligne**, LD1 et LD2 sont chargés à chaque ligne : cellules **8×1** quel que soit le comportement de VRES sur le matériel | haute (vérifiée dans MAME) ; matériel : non vérifié |
| Niveaux affichés | document : linéaires ; MAME (`nick.cpp`, réseau de résistances) : R/V 0, 33, 70, 102, 153, 185, 222, 255 ; B 0, 69, 186, 255. L'éditeur affiche les niveaux linéaires | moyenne (affichage) |

Sources : *Nick Chip Programmers Guide* (D. Bouman), transcription
<http://ep.homeserver.hu/Dokumentacio/Konyvek/EXOS_2.1_technikal_information/hardware/Nick.html>,
`…/hardware/Dave.html`, spécification EXOS 2.1 (`…/exos/kernel/Ch10.html` :
application de type 5) ; code de MAME 0.264 (`src/mame/enterprise/nick.cpp`,
`ep64.cpp`, `src/devices/sound/dave.cpp`) ; traduction de la documentation
Nick <https://gist.github.com/TomHarte/561f5bc2459fa546e550a705715c76cb>
(moins fiable : erreurs de traduction).

**Désaccords consignés.** Bits hauts de LM et RM (MSBALT, LSBALT, ALTIND0,
ALTIND1) : le guide, MAME et le tableau de la traduction se contredisent ;
les profils les mettent à 0. Le guide nomme les bits de couleur à l'envers
dans une phrase mais donne les bons poids ; MAME suit les poids. MAME ignore
VRES (le mode ATTRIBUTE s'y comporte toujours comme VRES = 0), ne traite que
280 lignes et remplace le bloc RELOAD par le premier bloc : la LPT retenue
est stable dans MAME aux lignes 24 à 279 et correcte pour le matériel (image
décalée d'environ 12 lignes vers le haut sur un téléviseur, hypothèse non
vérifiée sur matériel).

Décision : profil `enterprise`, modes `sw-pixel2`, `sw-pixel4`, `sw-pixel16`
(règle de palette `NickFixBias` : entrées 0–7 libres, 8–15 = bloc FIXBIAS,
diagnostic `palette.fixbias`) et `sw-pixel256` (couleur directe 3-3-2, code
de l'éditeur `RRRGGGBB` converti vers l'octet Nick) ; une palette par écran.
Exporteurs `ep-linear` (masque et donnée par octet, `.pal` = COL0–COL7) et
`ep-asm` (routine `ep_draw_masked`, application EXOS de type 5 chargée en
`&0100`, qui coupe EXOS et installe sa LPT ; Enterprise 128) (ADR-034).

Vérification : `sprite-verify enterprise` (MAME 0.264, pilote `ep128`, ROM
`ep128.zip` de l'utilisateur, `-video none`) : injection Lua du programme
d'exemple en `&0100` (segment `&F8` en page 0), capture native 800×280,
image en (64, 24) ; chaque pixel est comparé **exactement** à la couleur MAME
de l'octet attendu (modèle de la RAM vidéo, palette de la LPT, FIXBIAS 9 en
16 couleurs) : **0 pixel différent** dans les quatre modes (2026-11-23).
Un prototype préalable (motif 256 couleurs, octet = 3x + y) avait donné
0 écart sur 80 × 256 pixels et confirmé l'ordre des bits et la table de MAME.

Ajouts du 2026-11-25 : modes `sw-lpixel2`, `sw-lpixel4`, `sw-lpixel16`
(règle `NickFixBias`), `sw-lpixel256` (40 octets par ligne, même format
`ep-linear`, routine `ep_draw_masked` avec `DE = 40` et adresse par
`ep_scr_addr40`) et `sw-attr` (320×256, 16 couleurs, contraintes
`ColorsPerBlock` 8×1 à 2 couleurs et `UniformBlockMask` 8×1 : le sprite
réécrit l'attribut de chaque cellule qu'il couvre, une cellule doit donc
être entièrement opaque ou transparente ; position à la cellule près).
Format `ep-linear` ATTRIBUTE : 3 octets par cellule (masque `&00`/`&FF`,
attribut, motif), fond = couleur du premier point ; motifs en `&0000`,
attributs en `&2800` (40 octets par ligne), routine `ep_draw_attr` ;
programme d'exemple avec 256 entrées de LPT d'une ligne (LD1 = `&2800 + 40
y`, LD2 = `40 y`) construites au démarrage (ADR-039). Vérification : même
cible, 9 modes, positions dans la ligne (colonne 31 pour les lignes de
40 octets), modèle des motifs et des attributs : **0 pixel différent**
dans les neuf modes (2026-11-25). Relancée le 2026-12-13 après ADR-083
(paramètres du programme d'exemple selon le modèle) : toujours 0 pixel
différent dans les neuf modes. Enterprise 64 : voir `[enterprise-ep64]`.

### [enterprise-ep64] Enterprise 64 et Enterprise 128 — mémoire, page zéro, IS-BASIC (2026-12-13)

| Point | Valeur retenue | Confiance |
|---|---|---|
| RAM | EP64 : 64 Ko, segments `&FC`–`&FF` ; EP128 : 128 Ko, `&F8`–`&FF`. MAME 0.264 `ep64.cpp` : `dave_64k_mem` (ROM `&000000–&007FFF`, cartouche `&010000–&01FFFF`, RAM Nick `&3F0000–&3FFFFF`) et `dave_128k_mem` (plus `&3E0000–&3EFFFF`) ; RAM par défaut 64K (`ep64`) et 128K (`ep128`, clone d'`ep64`) | haute (code de MAME, spécification d'EXOS ch. 2) |
| Mémoire vidéo | identique : Nick n'adresse que `&FC`–`&FF` sur les deux modèles ; sur l'EP64 toute la RAM est vidéo | haute |
| Segment de la page zéro | segment de RAM de plus petit numéro (EXOS ch. 5) : `&FC` (EP64, segment vidéo = adresse Nick `&0000`), `&F8` (EP128) ; relu dans MAME pendant un programme IS-BASIC sur `ep64` : pages 0–3 = `FC FF FF 00` | haute (vérifiée) |
| Application de type 5 | jusqu'à 47,75 Ko, chargée en `&0100` du segment de la page zéro (EXOS ch. 10) | haute (documentation ; chargement réel non exercé) |
| ROM | `ep64` : `9256ds-0038_enter05-23-a.u2` (CRC `d421795f`), chaînes « EXOS 2.0 », « Enterprise IS-BASIC version 2.0 » ; `ep128` : `9256ds-0019_enter08-45-a.u2` (CRC `982a3b44`), « EXOS 2.1 », « IS-BASIC version 2.1 » | haute (ROM relues) |
| IS-BASIC 2.1 (cartouche) sur `ep64` | démarrage : « 65536 bytes in system », « 50602 bytes unused » ; `PRINT FREE` = 44 285 (mode direct, sans programme) ; `ALLOCATE 11000` accepté, `12000` refusé (« Insufficient ALLOCATE space »), comme sur `ep128` ; `ALLOCATE` prend sa place sur `FREE` et efface les variables ; `CODE` rend `&12C1` (`&12C9` sur `ep128`) | haute (mesurée) |
| `GRAPHICS` sur `ep64` | HIRES et LORES, toutes couleurs, demandent un segment libre entier : réussite avec `FREE` = 16 393 juste avant (HIRES 4, HIRES 256, LORES 4), échec « Insufficient memory » à 16 363 (HIRES 256, HIRES 4) et 16 333 (HIRES 4, LORES 4) ; une fois ouverte, la page retire 7 438 (HIRES 4) ou 2 331 (LORES 4) octets à `FREE` | haute (mesurée) |
| Place d'un programme tapé | `44 285 − FREE avant GRAPHICS − texte − bloc` : +544 (3 246 caractères, 70 lignes, bloc 760), +344 (9 452, 146 lignes, 3 192), −16 (19 292, 266 lignes, 7 032), −40 (LORES 4 : 19 948, 7 288), −155 (`DATA` décimales : 14 928, 243 lignes, 3 192) ; un programme de 60 frames 16×16 (22 572 caractères, bloc 8 312) s'arrête sur « Insufficient memory » à `GRAPHICS HIRES 4` | haute (mesurée, 6 programmes) |
| Vitesse de saisie | `natkeyboard` : environ 0,17 s émulée par caractère et 1,5 s par retour chariot ; MAME tourne à environ 27 fois le temps réel sans fenêtre | constatée |

Sources : spécification du noyau d'EXOS 2.1,
<http://ep.homeserver.hu/Dokumentacio/Konyvek/EXOS_2.1_technikal_information/exos/kernel/Ch2.html>,
`…/Ch5.html`, `…/Ch10.html` ; MAME 0.264, `src/mame/enterprise/ep64.cpp`
(étiquette `mame0264`) et `nick.cpp` ; mesures dans MAME 0.264 (`ep64`,
ROM `ep64.zip` de l'utilisateur lue sur place dans
`~/Emulations/Retrobios/retrobios/bios/Enterprise/64-128`, cartouche
IS-BASIC 2.1 de CRC `683cf455`). La ROM `basic21.rom` de ce répertoire
(CRC `55f96251`, différent de celui de la liste `ep64_cart`) n'a pas été
employée.

Décision (ADR-083) : `ep-linear` inchangé (données valables sur les deux
modèles). `ep-asm` : option `memoire` (défaut `128`, sortie de l'EP128
inchangée octet pour octet) ; `memoire=64` : segments `&FD`, `&FE` en
pages 1 et 2, image en adresse Nick `&4000–&8FFF` (attributs en `&6800`),
LPT en `&9000` (port `&83` = `&09`, `&49`, `&C9`) : le programme tourne
sur les deux modèles ; taille de frame admise identique (15 500 octets,
15 400 en ATTRIBUTE — correctif de la limite ATTRIBUTE, voir ADR-083).
`ep-basic` : même programme ; estimation `44 285 − texte − bloc − 600`
comparée à 16 393 ; `memoire=64` refuse au-delà (message chiffré, octets à
retirer), `memoire=128` (défaut) l'indique dans le manifeste.

Vérification `ep-asm` (2026-12-13) : `sprite-verify enterprise-ep64`
(MAME 0.264, `-video none`, injection Lua dans le segment de la page zéro
du pilote) : programmes `memoire=64` des neuf modes dans `ep64` (page 0 =
`&FC`) puis dans `ep128` (page 0 = `&F8`) : **0 pixel différent** dans
les 18 cas ; frame limite `sw-pixel4` 320×96 (15 360 octets) affichée en
deux positions dans `ep64` : 0 pixel différent ; 320×97 (15 520 octets) :
pas de programme d'exemple, refus expliqué dans le manifeste ;
contre-épreuve : le programme par défaut (`memoire=128`) dans `ep64` donne
une image fausse (80 187 pixels différents, octets du programme visibles
en haut de l'écran), comme attendu. Statut : **validé par émulateur**.

Vérification `ep-basic` (2026-12-13) : `sprite-verify ep-basic-ep64` (MAME
0.264, `ep64` + cartouche IS-BASIC 2.1, sans fenêtre, texte tapé par
`natkeyboard`) : **mesures** (programme de 3 246 caractères, 70 lignes,
bloc de 760 octets : `FREE` = 39 735 avant `GRAPHICS`, 32 297 après ;
pages `FC FF FF 00`) ; **limite** en `sw-pixel4` 16×16 : 52 frames
(texte de 19 948 caractères, bloc de 7 288 octets), plus grand programme
accepté par `memoire=64`, estimation 16 449, `FREE` mesuré 17 089 :
programme exécuté jusqu'au témoin ; 53 frames refusées par l'export
(« … environ 15993 octets libres avant GRAPHICS, qui en demande 16393
(réduire le texte et le bloc d'au moins 400 octets … ») ; contre-épreuve :
56 frames exportées en `memoire=128` (texte de 21 260 caractères, bloc de
7 800 octets, estimation 14 625) : témoin absent, la capture montre
« *** Insufficient memory. » sur `340 GRAPHICS HIRES 4` ; **les neuf cas**
d'`ep-basic` (huit modes, et `DATA` décimales en HIRES 4) : bloc en
`&12C1`, page relevée en `&B112` (HIRES) ou `&CD32` (LORES) = LD1 de la
LPT d'EXOS, palette conforme, **0 octet différent** sur la page et
**0 pixel différent** dans la capture ; exemple avec tampon : fond
restauré au centre. Statut : **validé par émulateur** sur l'Enterprise 64.
La règle d'estimation est prudente : 53 frames tiendraient probablement
(estimation 15 993 pour un seuil de 16 393, alors que l'écart mesuré à 52
frames est de 640 octets), non essayé.

Non vérifié : chargement de `exemple.com` par EXOS sur l'un ou l'autre
modèle (injection Lua), EP64 avec EXOS 2.1 ou extension de mémoire,
saisie à la main, matériel réel.

### [v9938-bitmap] MSX2 — modes bitmap SCREEN 5 à 8 (jalon 5, 2026-11-23)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Modes | Graphic 4 (SCREEN 5) 256×212, 16 parmi 512 ; Graphic 5 (SCREEN 6) 512×212, 4 parmi 512 ; Graphic 6 (SCREEN 7) 512×212, 16 parmi 512 ; Graphic 7 (SCREEN 8) 256×212, 256 couleurs fixes | haute |
| Registre R#0 (M5–M3) | `&06`, `&08`, `&0A`, `&0E` ; R#1 = `&40` (affichage actif) ; R#2 = `&1F` (page 0) ; R#9 = `&80` (212 lignes) | haute |
| VRAM | page 0, lignes consécutives : 128 octets par ligne (SCREEN 5, 6), 256 (SCREEN 7, 8) ; l'adresse vue par le CPU est linéaire (l'entrelacement des banques de SCREEN 7 et 8 est interne au VDP) ; page 0 < `&D400`, donc A16 = 0 | haute |
| Octet | SCREEN 5 et 7 : 2 pixels, quartet fort = gauche ; SCREEN 6 : 4 pixels, bits 7–6 = gauche ; SCREEN 8 : `GGGRRRBB` | haute |
| Accès CPU | R#14 = A16–A14, puis A7–A0 et A13–A8 sur le port `&99` (bit 6 = écriture) ; données sur `&98` avec auto-incrément ; lecture possible (pré-lecture du VDP) | haute |
| Couleur 0 | sans TP (R#8 bit 5), la couleur 0 laisse voir la couleur de bordure : la cartouche met TP = 1 pour que l'encre 0 soit une couleur ; SPD = 1 coupe les sprites matériels | haute |
| Palette | comme [v9938] : R#16 = n°, puis `0RRR0BBB`, `00000GGG` sur `&9A` ; SCREEN 8 n'a pas de palette | haute |
| Niveaux affichés | conversion non linéaire dans openMSX (niveau 3 sur 7 → 118 sur 255) ; niveaux du bleu 2 bits de SCREEN 8 non documentés ici : l'éditeur affiche une approximation (`expand_level`), l'octet écrit est exact | moyenne (affichage) |

Sources : V9938 Technical Data Book <http://map.grauw.nl/resources/video/v9938/v9938.xhtml>
(registres de mode, accès VRAM, palette), MSX2 Technical Handbook ch. 4.

Précision du cahier : « palette 512 » vaut pour SCREEN 5 à 7 ; les 256
couleurs de SCREEN 8 sont **fixes** (l'octet est la couleur), sans palette.

Décision : modes `sw-screen5` à `sw-screen8` du profil `msx2` ; SCREEN 5 à 7
indexés (palette libre de 16 ou 4 entrées parmi 512), SCREEN 8 en couleur
directe 3-3-2 (ADR-033). Exporteurs `msx2-bitmap` (masque et donnée par octet
VRAM, palette `.pal`) et `msx2-bitmap-asm` (routine `msx2_bmp_draw` qui lit
la ligne de VRAM dans un tampon puis réécrit `(VRAM AND masque) OR donnée`,
cartouche de 16 Ko). Les modes bitmap existent aussi sur le V9958 (MSX2+,
turbo R), où ils restent à ouvrir.

Vérification : `sprite-verify msx2-sw` (openMSX 19.1, C-BIOS MSX2, capture
brute double 640×480, écran en (64, 28)) : palette de test de 16 couleurs bien
distinctes, fond à motif (octet `&5A`), sprite masqué en (ligne, octet)
(20, 6) et (101, 37) ; chaque pixel capturé est classé parmi les valeurs de
l'écran attendu puis comparé au modèle de la VRAM : **0 pixel différent**
dans les quatre modes (2026-11-23).

### [cpc-basic] Amstrad CPC — programmes Locomotive BASIC (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Appel `CALL adr,p1,…,pn` et commande RSX | à l'entrée : `A` = nombre de paramètres, `IX` → liste de mots de 16 bits, **dernier paramètre en `IX+0`** ; la routine peut détruire `AF`, `BC`, `DE`, `HL`, `IX` ; `IY` est préservé par prudence ; registres auxiliaires et interruptions non touchés (le firmware s'en sert) | haute : *The Amstrad CPC Firmware Guide* (conventions des commandes externes) ; vérifiée (les deux familles affichent les frames demandées) |
| RSX | `KL LOG EXT` (`&BCD1`) : `BC` = table (mot : adresse des noms, puis un `JP` par commande), `HL` = 4 octets de travail ; noms en majuscules, dernier caractère + `&80`, liste terminée par 0 ; `\|SPRITE,…` appelle le `JP` | haute (Firmware Guide ; vérifiée) |
| `MEMORY` / `HIMEM` | `HIMEM` = `&A67B` avec AMSDOS ; `MEMORY base-1` protège le bloc ; le programme BASIC commence en `&170` | haute (vérifiée : blocs en `&A300`–`&A6xx`) |
| Disquette | format DATA (pistes de 9 secteurs `&C1`–`&C9`, blocs de 1 Kio, répertoire dans les blocs 0 et 1) ; un BASIC ASCII terminé par `&1A`, sans en-tête AMSDOS, se charge par `RUN"` ; cpcec lance seul le programme d'un disque passé en paramètre | haute (vérifiée) |
| `VAL("&hh")` | lit l'hexadécimal (décodage des `DATA` en chaînes) | haute (vérifiée) |

Décision : exporteurs `cpc-basic` (famille A, `CALL base+3,sprite,x,y,frame`)
et `cpc-basic-ext` (famille B, `CALL base` installe la RSX, puis
`|SPRITE,sprite,x,y,frame`), modes 0 à 2 du CPC 464/664/6128 ; un même
binaire Z80 relogeable (préambule `CPCB_STUB`, routines
`cpc_draw_masked` et `cpc_scr_addr` de `cpc-asm`, table des sprites,
frames `cpc-linear` masquées), dont les octets sont comparés à
l'assemblage par sjasmplus (test `blob_matches_sjasmplus`). `x` en points
du mode, `y` = ligne depuis le haut ; un appel hors table, avec un autre
nombre de paramètres ou qui sortirait de l'écran ne dessine rien (pas de
découpage). Lignes `DATA` à somme de contrôle, en hexadécimal ou en
décimal selon l'empreinte (option `data`, hexadécimal retenu en pratique :
environ deux fois moins de caractères). Sorties : `.bas` (ASCII, CR LF) et
`.dsk` (`SPRITES.BAS`). Options : `adresse`, `ligne`, `pas`, `exemple`,
`data`, `frames` (ADR-050). Le programme d'exemple anime le premier sprite
au centre ; la fenêtre texte `#1` (`CLS #1`) efface la frame précédente en
attendant la sauvegarde du fond (seconde tranche). CPC Plus : non proposé
pour l'instant (encres de l'ASIC).

Vérification (2026-11-28) : `sprite-verify cpc-basic` (cpcec 20241224) :
pour chaque famille et chaque mode, programme exporté sans exemple,
complété de lignes de vérification (mode, encres, fond `&5A` autour des
positions, frame 0 puis frame 1 aux deux positions de `sprite-verify cpc`,
appel hors de l'écran), placé sur une disquette et lancé par cpcec ;
capture comparée au modèle de la mémoire écran : **0 pixel différent** dans
les six cas.

**Sauvegarde du fond (seconde tranche, 2026-11-28).** Option `fonds`
(0 à 16 tampons, 1 par défaut). Famille A : `CALL base+3,fond,s,x,y,f`
(5 paramètres) sauve la zone d'écran recouverte dans le tampon `fond`
puis affiche ; `CALL base+6,fond` la restaure et libère le tampon ;
`CALL base+3,s,x,y,f` (4 paramètres) affiche sans sauvegarder. Famille
B : `|SPRITE,fond,s,x,y,f` et nouvelle RSX `|EFFACE,fond`. Fiche d'un
tampon : indicateur, adresse écran, largeur, hauteur, octets (5 + plus
grande largeur × plus grande hauteur) ; tampons en fin de bloc, non
chargés par les `DATA` (le programme remet leurs indicateurs à 0) ;
en-tête (adresse, taille, nombre) écrit dans le préambule à l'export.
Copie ligne par ligne avec le pas de l'écran (+`&800`, `+&C050` en fin de
rangée). L'exemple utilise `|EFFACE,0:|SPRITE,0,0,x,y,f` au lieu de la
fenêtre `CLS #1`. Vérification : `sprite-verify cpc-basic` ajoute une zone
(ligne 150, octet 20) où la frame 0 est affichée, la frame 1 sauvée
par-dessus (4 lignes plus bas) puis restaurée deux fois (la seconde ne
fait rien), puis la frame 1 sauvée 20 lignes plus bas et laissée :
**0 pixel différent** dans les six cas ; exemple (sprite à deux frames
disjointes) : jamais les deux moitiés à l'écran.

### [zx-basic] ZX Spectrum — Sinclair BASIC et Boriel ZX Basic (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| `USR` | `RANDOMIZE USR adr` appelle la routine sans paramètre ; retour par `RET` (valeur de `BC` ignorée par `RANDOMIZE`) ; la routine doit préserver `IY` (variables système) et `HL'` (pile du calculateur) | haute : *ZX Spectrum BASIC Programming* (chap. 26) et *The Complete Spectrum ROM Disassembly* ; vérifiée |
| Paramètres | aucun passage par `USR` : quatre octets du bloc (`base+84`…`base+87` en famille A, `@zxbblob`…`+3` en famille C) reçoivent sprite, x, y, frame par `POKE` | décision ; vérifiée |
| Mémoire | programme BASIC en `PROG` (23 755 sur 48K sans Interface 1) ; `CLEAR base-1` protège le bloc ; UDG en 65 368 : bloc placé dessous par défaut, avec 2 Kio de marge au-dessus du programme | haute (manuel, chap. 24 ; vérifiée) |
| Tokenisation | mots-clés `&A5` (RND) à `&FF` (COPY) ; numéro de ligne sur 2 octets gros-boutiste, longueur petit-boutiste, `&0D` final ; nombre littéral suivi de `&0E` et de 5 octets (forme entière `00 00 lo hi 00`) ; lignes 1 à 9999 | haute (manuel, annexe A et chap. 24 ; vérifiée : programme exécuté) |
| Cassette `.tap` | blocs précédés de leur longueur ; en-tête de 17 octets (type 0 = programme, nom sur 10, longueur, ligne de lancement, longueur du programme) ; indicateur `&00`/`&FF` ; contrôle = OU exclusif | haute (format documenté par Fuse / World of Spectrum ; vérifiée) |
| `DATA` | un nombre coûte 6 octets cachés : hexadécimal en chaînes retenu dès qu'il réduit la taille **tokenisée** du programme | calcul à l'export |
| Boriel ZX Basic 1.18.7 | `@étiquette` donne l'adresse d'une étiquette **BASIC** (pas d'une étiquette assembleur) : `zxbblob:` est placée juste avant `ASM` ; zxbasm n'a pas les étiquettes locales `.x` de sjasmplus (renommées `globale_x`), écrit `$1F` et `DEFB`/`DEFW` ; `-f tap -B -a` produit chargeur BASIC et lancement automatique | vérifiée (compilation et exécution) |

Décision : exporteurs `zx-basic` (famille A : `.bas` texte et `.tap`
tokenisé lancé à la première ligne ; binaire Z80 relogeable `ZXB_CODE`
= préambule `ZXB_STUB` + `zx_draw_masked`/`zx_scr_addr` de `zx-asm`,
comparé à l'assemblage sjasmplus par `blob_matches_sjasmplus` ; table
des sprites et frames `zx-linear` masquées, attributs compris) et
`zx-boriel` (famille C : source Boriel avec `SUB SpriteShow(n, x, y, f)` et
les mêmes routines converties à la syntaxe de zxbasm, adresses résolues
par l'assembleur de Boriel). Machine 48K (et 128K en mode 48). `x` en
points (arrondi à la colonne : la routine est alignée sur l'octet), `y` =
ligne 0–191 ; un sprite qui sortirait de l'écran n'est pas dessiné.
Options : `adresse`, `ligne`, `pas`, `exemple`, `data`, `frames` pour
`zx-basic` ; `exemple`, `frames` pour `zx-boriel`. Exemple : premier
sprite au centre, effacé par `PRINT AT` d'espaces (le papier blanc
restaure aussi les attributs) en attendant la sauvegarde du fond.

Vérification (2026-11-28) : `sprite-verify zx-basic` et `sprite-verify
zx-boriel` (ZXSEC 20241224, ROM 48K de Sinclair, `-R` sans limitation de
vitesse) : programme exporté sans exemple, complété (lignes 9000 et
suivantes, ou instructions Boriel insérées avant `END`) d'un fond `&5A`
autour des deux positions de `sprite-verify spectrum`, des frames 0 et 1
(la frame 1 a des points transparents en plus) et d'un appel hors de
l'écran ; `.tap` chargé et lancé seul ; capture comparée au modèle
(bitmap et attributs) : **0 point différent** dans les deux cas. Le
programme d'exemple Boriel a aussi été compilé et lancé (sprite au centre
seulement). Fuse 1.6.0 ne lançait pas le `.tap` (chargement automatique
inopérant ici) : ZXSEC l'a remplacé.

**Sauvegarde du fond (seconde tranche, 2026-11-28).** Option `fonds`
(0 à 16, 1 par défaut). Sinclair BASIC : paramètres en `base+6` à
`base+10` (sprite, x, y, frame, tampon ; 255 = sans sauvegarde) ;
`RANDOMIZE USR base` affiche (en sauvant d'abord la zone recouverte si un
tampon est demandé), `RANDOMIZE USR base+3` restaure le tampon. Boriel :
`SpriteShowSave(tampon, sprite, x, y, frame)` et `SpriteRestore(tampon)`
(même bloc, converti à la syntaxe de zxbasm, tampons en `DEFS`). Fiche :
indicateur, ligne, colonne, largeur, hauteur, puis les lignes de l'écran
et les rangées d'attributs recouvertes (`(h + 7) / 8` à partir de la
rangée `y / 8`, comme `zx_draw_masked`). Préambule réassemblé (389
octets, 26 relogements, comparé à sjasmplus). Vérification :
`sprite-verify zx-basic` et `zx-boriel` ajoutent une zone (ligne 150,
colonne 10) : frame 0, frame 1 sauvée par-dessus 4 lignes plus bas puis
restaurée deux fois, frame 1 sauvée 20 lignes plus bas et laissée ;
**0 point différent** (bitmap et attributs) dans les deux cas. Remarque :
une cellule entièrement transparente d'une frame reçoit quand même ses
attributs (format `zx-linear`), ce qui se voit dans l'exemple avec un
sprite dont une moitié est vide.

### [msx-basic] MSX — programmes MSX-BASIC à sprites matériels (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| `SCREEN m,t` | `t` = taille des sprites : 0 = 8×8, 1 = 8×8 agrandis, 2 = 16×16, 3 = 16×16 agrandis (registre 1 du VDP, commun à tous les sprites) | haute : *MSX-BASIC Reference Manual* ; vérifiée |
| `SPRITE$(n)=s$` | copie 8 ou 32 octets dans la table des générateurs (motif `n`, 0–255 en 8×8, 0–63 en 16×16) ; mêmes octets que `msx1-patterns` | haute ; vérifiée (MSX1, MSX2, MSX2+, turbo R) |
| `PUT SPRITE p,(x,y),c,n` | `y` transmis tel quel au VDP, qui affiche le sprite **une ligne plus bas** (ligne du haut = y + 1) ; `x` exact | vérifiée dans msxec et openMSX : le modèle avec y + 1 donne 0 écart |
| Mode 2 (`SCREEN` 4 et plus) | `COLOR SPRITE$(p)=c$` écrit les 16 octets de couleur du **plan** `p` (pas du motif) ; `PUT SPRITE` sans couleur ne les modifie pas ; `COLOR=(i,r,g,b)` règle la palette (0–7 par composante) | *MSX2 Technical Handbook* ; vérifiée (MSX2, MSX2+, turbo R) |
| Disquette | image brute 720 Ko FAT12 (`&F9`, 2 secteurs par grappe, 112 entrées, FAT de 3 secteurs) ; code d'amorçage réduit à `RET` en `&1E` : le Disk BASIC démarre et lance `AUTOEXEC.BAS` ; programme BASIC ASCII (CR LF, `&1A`) chargé par `RUN"…"` | vérifiée (Disk BASIC 1.0 de msxec, turbo R d'openMSX) |
| Chaînes | 200 octets réservés par défaut : `CLEAR` agrandit la zone pour les 16 octets de couleur par frame (`C$`) | haute (manuel) |

Décision : exporteur `msx-basic-sprites` (famille D) pour `msx1/hw-sprite`
et `hw-sprite-m2` (MSX2, MSX2+, turbo R). Une frame = un numéro de motif,
consécutifs par sprite (liste en tête du programme et dans le manifeste) ;
`DATA` à somme de contrôle par ligne, hexadécimal ou décimal selon la
longueur du texte (les `DATA` sont conservés en ASCII). Tous les sprites
doivent avoir la même taille. Options : `screen` (1–3 en MSX1 ; 4, 5 ou 7
en mode 2 : SCREEN 6 et 8 exclus, couleurs de sprites particulières),
`agrandi`, `ligne`, `pas`, `exemple`, `data`, `frames`. Palette du
premier sprite (partagée avec l'écran). Les plans combinés par OU des
scènes ne sont pas encore produits.

Vérification (2026-11-28) : `sprite-verify msx-basic` : programme exporté
sans exemple, complété de `COLOR 15,4,4:CLS` et de trois plans (sprite 0,
sprite 1 qui le chevauche, frame 1 du sprite 0), sur disquette avec
`AUTOEXEC.BAS` ; **0 pixel différent** dans msxec 20241224 avec les ROM
MSX BASIC de Microsoft (`-m0` 1983, `-m1` MSX2 1985, `-m2` MSX2+ 1988)
et le Disk BASIC 1.0, et dans openMSX 19.1 (Panasonic FS-A1GT). Les
programmes d'exemple (MSX1 et MSX2) ont été lancés : sprite centré.

**Famille A (modes bitmap, 2026-11-28).** Exporteur `msx-basic` pour
SCREEN 5 à 8 (MSX2 et suivants), 10 (`sw-yae`) et 12 (`sw-yjk`, MSX2+ et
turbo R).

| Point | Valeur retenue | Confiance |
|---|---|---|
| `DEFUSR=adr` / `U=USR(0)` | appelle la routine machine ; retour par `RET` ; la routine préserve `IX` par prudence ; interruptions masquées pendant les accès au VDP (`DI`/`EI`), car le gestionnaire d'interruption lit le registre d'état et romprait la séquence d'adresse | *MSX2 Technical Handbook* ; vérifiée |
| `HIMEM` | variable système `&HFC4A` ; `CLEAR 200,HIMEM-n` réserve le haut de la mémoire ; le programme relit `HIMEM` ensuite et place le tampon de 256 octets 2 octets au-dessus (quelle que soit la convention « dernier octet du BASIC » ou « premier octet libre »), puis le bloc | vérifiée : Disk BASIC 1.0 (msxec MSX2, MSX2+) et turbo R (openMSX), aucune corruption |
| Relogement | bloc assemblé en `ORG 0` ; 17 mots du code + l'adresse des frames de chaque sprite relogés par le BASIC (`W=PEEK(B+O)+256*PEEK(B+O+1)+B`) ; variables `A`, `B`, `O`, `W` non déclarées entières (`DEFINT` ne couvre que `C,I,L,S,V`), donc en double précision, type par défaut du MSX-BASIC (14 chiffres : exact bien au-delà de 65 535) | test `code_matches_sjasmplus` (sjasmplus en `&C123`) ; vérifiée |
| Routine | `msx2_bmp_draw` de `msx2-bitmap-asm` (lecture, `AND` masque, `OR` donnée, écriture) pour tous les modes, y compris SCREEN 10/12 dont les données (masque, octet VRAM) ont la même disposition ; x aligné sur 4 pixels en SCREEN 10 et 12 (groupes YJK) | vérifiée (11 cas) |
| Débogable `VRAM` d'openMSX | dans l'ordre des adresses logiques du VDP, même en Graphic 6/7 où la mémoire physique entrelace deux bancs | constaté : octet de `VPOKE 4612` à l'offset 4612 en SCREEN 8 |

Vérification (2026-11-28) : `sprite-verify msx-basic-bitmap` : programme
exporté sans exemple, complété d'un fond `&5A` (`VPOKE`) autour de deux
positions, des frames 0 et 1 et de deux appels hors de l'écran (zones témoins
remplies là où ils dessineraient, comparées aussi) ;
**0 écart** dans les 11 cas : msxec 20241224 avec les ROM de Microsoft
(MSX2 1985 : SCREEN 5, 6, 7, 8 ; MSX2+ 1988 : SCREEN 5), capture
comparée pixel par pixel dans les rectangles ; openMSX 19.1 (FS-A1GT) :
SCREEN 5, 6, 7, 8, 10 et 12, **VRAM relue** par le débogueur et comparée
octet par octet. Les programmes d'exemple en SCREEN 5 et 12 (msxec MSX2+)
affichent le sprite centré. SCREEN 10 et 12 n'ont pas été exécutés sur
la ROM MSX2+ de msxec (couleurs YJK trop proches pour une capture) : ils
le sont sur le turbo R.

Sauvegarde du fond (seconde tranche, 2026-11-28) : option `fonds` (0 à
16, 1 par défaut). Paramètres déplacés en `B+6` à `B+11` (sprite, x sur
16 bits, y, frame, tampon ; 255 = sans sauvegarde) ; `DEFUSR1=B+3` puis
`U=USR1(0)` restaure le tampon demandé. Fiche : indicateur, adresse VRAM,
largeur, hauteur, octets lus en VRAM ligne par ligne (interruptions
masquées) ; tampons en fin de bloc, non chargés (indicateurs remis à 0),
adresse relogée au chargement avec les autres mots. Préambule réassemblé
(388 octets, 34 relogements, comparé à sjasmplus). Vérification :
`sprite-verify msx-basic-bitmap` ajoute une zone (ligne 140, octet 8) :
frame 0, frame 1 sauvée par-dessus puis restaurée deux fois, frame 1
sauvée 20 lignes plus bas et laissée ; **0 écart** dans les 11 cas
(captures msxec, VRAM relue sur le turbo R).

### [c64-basic] Commodore 64 — programmes BASIC V2 (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Tokenisation | lignes : lien (2 octets), numéro (2), texte, `&00` ; fin `&00 &00` ; `.prg` chargé en `$0801` ; mots-clés `&80` END à `&CB` GO remplacés sans contrôle de limite de mot (premier de la table qui commence à la position), espaces et nombres en ASCII, texte après `DATA` copié jusqu'au `:` suivant, après `REM` jusqu'à la fin | haute : *Programmer's Reference Guide* ; **identique octet par octet à petcat** (VICE 3.7.1) sur un échantillon et sur les programmes exportés |
| Texte | convention petcat : minuscules ASCII → majuscules PETSCII ; les chiffres hexadécimaux des `DATA` sont donc en minuscules (codes 65–70 à l'exécution) ; lignes de 80 caractères au plus (éditeur d'écran) | vérifiée (décodage correct dans VICE) |
| Blocs | 64 octets (format `c64-raw`), banque VIC 0 ; `$1000–$1FFF` exclu (le VIC y voit la ROM des caractères) : haut de `$2000–$3FFF`, 128 frames au plus ; pointeur `adresse / 64` en `2040+n` ; fin du BASIC abaissée par `POKE 52` et `POKE 56` puis `CLR` | haute (Reference Guide, chap. 3) ; vérifiée |
| Registres | X : `$D000+2n` (bits 7–0) et bit `n` de `$D010` (bit 8) ; Y : `$D001+2n` ; couleur propre `$D027+n` ; multicolore `$D01C`, couleurs partagées `$D025`/`$D026` ; agrandissement `$D017` (Y) et `$D01D` (X) ; activation `$D015` ; registre X 24 / Y 50 = coin supérieur gauche de l'écran | vérifiée (x = 300, sprites agrandis) |
| `2^h` | la puissance du BASIC V2 n'est pas toujours exacte : `int(2^h+.5)` | prudence (masque de bit) |
| Routine famille A | `$C000–$CFFF` est de la RAM libre, hors de la mémoire du BASIC : routine `c64b` assemblée une fois en `$C000` (vasm6502_oldstyle), sans relogement | test `routine_matches_vasm` ; vérifiée |

Décision : exporteurs `c64-basic-sprites` (famille D : sous-programme
d'affichage `GOSUB` avec `h`, `b`, `c`, `x`, `y`) et `c64-basic`
(famille A : `POKE 49155`–`49160` puis `SYS 49152`), modes `hw-hires` et
`hw-multicolor`. Sorties : `.bas` (texte petcat) et `.prg` (tokeniseur de
l'éditeur). Options : `agrandi`, `ligne`, `pas`, `exemple`, `data`
(hexadécimal ou décimal, le plus court une fois tokenisé), `frames`.
Couleurs partagées : celles du premier sprite ; un sprite multicolore qui
en demanderait d'autres est refusé (registres communs).

Vérification (2026-11-28) : `sprite-verify c64-basic` (VICE 3.7.1,
`x64sc`, palette Pepto sans filtre) : programme exporté sans exemple, dont
le `end` est remplacé par un saut vers des lignes ajoutées (effacement,
bordure 14, fond 6, quatre sprites matériels dont un en x = 300 et deux
qui se chevauchent, frame 1) ; `.prg` lancé par `-autostart` ; écran
320×200 comparé au modèle : **0 pixel différent** dans les cinq cas
(familles D et A, haute résolution et multicolore ; famille A avec
sprites agrandis et trois appels hors limites — sprite matériel 8,
frame 9, sprite du projet 7 — qui ne dessinent rien ; famille D agrandie
avec `DATA` décimales). Contrôlé à la main, hors de la cible : les
programmes d'exemple des deux familles affichent le sprite centré, et
les `.prg` exportés sont identiques à ceux que petcat produit à partir
des `.bas` (`cmp`).

### [composite-basic] C64, MSX1, MSX2, MSX2+ et turbo R — programmes BASIC des sprites composés (2026-12-04, ADR-059)

Tranche 6 de `docs/requirements/proposition-composition-sprites.md` : les
exporteurs BASIC existants acceptent les sprites composés des modes
`hw-composite` (ADR-055 à 057). Une couche = un sprite matériel (C64) ou un
plan du VDP (MSX), aux mêmes coordonnées, dans l'ordre de la pile.

| Point | Valeur retenue | Confiance |
|---|---|---|
| Priorité VIC-II | sprite matériel de plus petit numéro devant : couche de rang `r` sur le sprite matériel `h + r` (couche 0 = devant) | haute : *Programmer's Reference Guide*, chap. 3 ; vérifiée (déjà par `c64-composite`) |
| Registres par couche (C64) | pointeur `2040+h+r`, couleur propre `$D027+h+r`, bit `h+r` de `$D01C` (1 = multicolore), X/Y et bit 8 de X (`$D010`), activation `$D015` | haute ; vérifiée |
| Registres communs (C64) | `$D025`/`$D026` (couleurs partagées : identiques pour toutes les couches multicolores du projet, sinon refus), `$D017`/`$D01D` (même agrandissement pour toutes les couches, option `agrandi`), `$D01B` (priorité sur le décor : 0 pour tous les sprites) | haute ; vérifiée (cas agrandi) |
| Blocs (C64) | rangés frame après frame, couche de devant d'abord : bloc = premier + N·frame + r | décision de l'éditeur (tests `composite_programs`) |
| Routine `c64c` (famille A) | mêmes `POKE` 49155–49160 que `c64b` (49155 = **premier** sprite matériel `h`) ; table : nombre de sprites, puis (premier bloc, frames, N, position de la première couche), puis un octet par couche (couleur en bits 3–0, bit 7 = multicolore) ; 185 octets de code + table (256 octets au plus) ; `h + N > 8`, frame ou sprite hors table : `RTS` sans rien modifier | test `routine_matches_vasm` (vasm6502_oldstyle) ; vérifiée (trois appels hors limites) |
| Plans TMS9918A (MSX1) | `PUT SPRITE H+R,(X,Y),couleur,motif`, une couleur par plan, plus petit numéro devant ; ligne du haut affichée en `Y + 1` comme en forme simple | haute ; vérifiée |
| `COLOR SPRITE$` et bit CC (V9938/V9958, mode 2) | `COLOR SPRITE$(plan)=c$` écrit les 16 octets de la table des couleurs **du plan** ; bit 7 = EC, bit 6 = CC, bit 5 = IC, bits 3–0 = couleur ; le BASIC écrit l'octet tel quel, CC compris ; un plan à CC = 1 est combiné par OU avec le plan à CC = 0 de numéro inférieur le plus proche : les plans d'un sprite sont consécutifs, plan de base (CC = 0) en tête | haute : *MSX2 Technical Handbook*, chap. 2 (tableau 2.11) ; **vérifiée dans le BASIC réel** (MSX2 1985 et MSX2+ 1988 de Microsoft dans msxec, turbo R dans openMSX) |
| Plans en superposition (mode 2) | même programme, CC = 0 partout : une couleur par plan et par ligne | vérifiée |

Décision : la forme **composée** du programme n'est produite que si un
sprite au moins a plusieurs couches (C64 : ou si les couches uniques mêlent
multicolore et haute résolution) ; sinon le programme garde la forme des
modes simples, **octet pour octet** (comparaison avec ef8ed09 : 791 exports
des 120 modes de `cmp.py`, 0 différence ; couches uniques C64, MSX1, MSX2,
MSX2+, turbo R : `.bas`, `.prg` et `.dsk` identiques, seule la ligne de
statut du manifeste change). Sous-programme « composer » : C64 famille D
`h` (premier sprite matériel), `s`, `f`, `x`, `y` puis `gosub` ; MSX
`H`, `S`, `F`, `X`, `Y` puis `GOSUB`. Spectrum Next : aucun exporteur BASIC
(refus inchangé, limite documentée).

Vérification (2026-12-04) : `sprite-verify c64-basic-composite` (VICE
3.7.1, `x64sc`, palette Pepto) : quatre cas, **0 pixel différent** :
famille D à trois couches (frame 0, frame 1 à X impair au-delà de 255,
sprite d'une couche sur le sprite matériel 3) ; famille A agrandie, avec
trois appels hors limites (sprite matériel 6 pour trois couches, frame 9,
sprite 7) ; couches uniques de types mélangés (forme composée) ; couches
uniques multicolores (forme simple). `sprite-verify msx-basic-composite` :
**0 pixel différent** dans les sept cas : MSX1 (objet de 3 plans,
objet de 2 plans à pile permutée, frame 1 ; plans 0 à 7) dans msxec `-m0`
et openMSX 19.1 (Panasonic FS-A1GT, turbo R) ; MSX2 (OU 1-2-4-8 à 4 plans,
OU à codes libres à 3 plans, superposition à 3 plans en frames 0 et 1 ;
plans 0 à 12) dans msxec `-m1` (MSX2), `-m2` (MSX2+) et openMSX (FS-A1GT) ; sprites d'un plan
(forme simple) en MSX1 et MSX2 dans msxec. Modèle tiré de l'**image
composée** éditée (indépendant de la décomposition). Les cibles
`c64-basic` et `msx-basic` (forme simple) restent à 0 écart.

Grille × couches du C64 (2026-12-10, ADR-073) : troisième forme,
**grille**, quand une tuile au moins est hors de la case (0, 0) ; une
« couche » du programme est alors une tuile occupée, avec un décalage.

| Point | Valeur retenue | Confiance |
|---|---|---|
| Famille D | tableaux `dx(i)`, `dy(i)` (décalages, ×2 avec `agrandi`) ajoutés à `x`, `y` par `composer` autour de l'appel d'affichage ; affichage : `poke v+1+2*h,y and 255` et bit 8 de `x and 511` dans `$D010` | vérifiée (cas `d-grille`) |
| Routine `c64g` (famille A) | mêmes `POKE` 49155–49160 que `c64c` ; table : nombre de sprites, (premier bloc, frames, N, position), puis 4 octets par tuile (couleur bits 3–0 et bit 7 multicolore, décalage X bas et haut, décalage Y) ; X + dx sur 16 bits dont le bit 8 va dans `$D010`, Y + dy modulo 256 ; 206 octets de code ; `h + N > 8`, frame ou sprite hors table : `RTS` sans rien modifier | test `routine_matches_vasm` (vasm6502_oldstyle) ; vérifiée (cas `a-grille-agrandi`, trois appels hors limites) |
| Refus | décalage Y > 255 (huitième rangée d'une grille agrandie) ; table de plus de 256 octets | tests `grid_programs` |
| Identité | sans tuile décalée, la forme composée d'avant, octet pour octet | non-régression : 336 exports identiques à ceux de 5078bb9 |

Vérification (2026-12-10) : `sprite-verify c64-basic-composite` : cas
`d-grille` (famille D) et `a-grille-agrandi` (famille A, agrandi), sprite
de 48×21 à 3 sprites matériels (frames 0 et 1) et sprite de 24×42 à
2 sprites, derniers placements sur les sprites 5 à 7 au-delà de X = 255 :
**0 pixel différent** ; les quatre cas d'avant restent à 0.

### [ql-basic] Sinclair QL — programmes SuperBASIC (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| `RESPR(n)` | réserve `n` octets dans la zone des procédures résidentes et rend leur adresse ; zone jamais rendue (un second `RUN` en réserve une autre) | haute : *QL Technical Guide* ; vérifiée (Minerva) |
| `CALL adr,p1,…` | paramètres entiers dans D1–D7 puis A0–A5 ; retour par `RTS` avec D0 = 0 | haute (Technical Guide) ; vérifiée : `CALL a+4,sprite,x,y,frame` |
| Code indépendant de la position | branchements et `lea …(pc)` seulement : les octets assemblés sont les mêmes à toute adresse, aucun relogement | test `code_matches_vasm` ; vérifiée |
| `BP.INIT` (`$110`) | A1 → table : nombre de procédures, puis par procédure un mot (décalage de la routine depuis ce mot), longueur et nom, alignement pair ; 0 ; même chose pour les fonctions | haute (Technical Guide) ; vérifiée : `SPRITE` est reconnu après `CALL a` |
| `CA.GTINT` (`$112`) | lit les paramètres comme entiers : D3.W = nombre, valeurs en `0(A6,A1.L)`… ; D0 = erreur | haute (Technical Guide) ; vérifiée |
| Fenêtres | `WINDOW`/`BLOCK` en points du MODE 4 (512 de large) même en MODE 8 : l'exemple double x et la largeur en MODE 8 | vérifiée à l'exécution de l'exemple (sprite à deux frames disjointes : jamais les deux à l'écran) |
| Écran | `$20000`, 128 octets par ligne ; mot = 8 points (MODE 4) ou 4 points (MODE 8) | `[ql-screen]` |

Décision : exporteurs `ql-basic` (famille A, `CALL a+4,…`) et
`ql-basic-ext` (famille B, `CALL a` puis `SPRITE sprite,x,y,frame`),
MODE 4 et MODE 8, même bloc (préambule `qlb`, `ql_draw_masked` de
`ql-asm`, table des sprites en gros-boutiste, frames `ql-linear`
masquées). Sortie : texte SuperBASIC `<nom>_bas` (fins de ligne LF),
chargé par `LRUN mdv1_<nom>_bas`. Options : `ligne` (32 767 au plus),
`pas`, `exemple`, `data`, `frames`. x en points du mode arrondi au mot,
y = ligne ; un sprite qui sortirait de l'écran n'est pas dessiné ;
`SPRITE` avec un autre nombre de paramètres rend « bad parameter ».

Vérification (2026-11-28) : `sprite-verify ql-basic` (sQLux, ROM Minerva
1.98 ; la ROM JS de Sinclair n'est pas installée) : programme exporté
sans exemple, complété d'un fond (`POKE_W`) autour des deux positions,
des frames 0 et 1, de deux appels hors de l'écran, de deux appels hors
table (sprite 5, frame 7) et de deux appels à coordonnées négatives
(zones témoins là où ils dessineraient), placé dans le répertoire `MDV1`
et lancé par `LRUN` ; capture comparée exactement au modèle dans les
rectangles : **0 point différent** dans les quatre cas (familles A et B,
MODE 4 et MODE 8 ; le dernier avec des `DATA` en décimal). Non exercés :
le refus de `SPRITE` avec un autre nombre de paramètres (`ERR.BP`, lu dans
le code) et la ROM JS de Sinclair (non installée). Le programme fixe le
MODE de l'export : changer de MODE ensuite fausserait positions et
couleurs. Limite à l'export : programme et bloc de 60 000 octets au plus
(QL de 128 Kio). Programmes d'exemple
lancés à la main dans les quatre configurations : sprite centré, effacé
correctement entre les frames.

**Sauvegarde du fond (seconde tranche, 2026-11-28).** Option `fonds`
(0 à 16, 1 par défaut). Famille A : `CALL a+8,tampon,sprite,x,y,frame`
sauve la zone recouverte puis affiche, `CALL a+12,tampon` la restaure
(`CALL a+4,…` affiche sans sauvegarder). Famille B : `SPRITE` accepte 4
paramètres (sans sauvegarde) ou 5 (tampon en tête), et une seconde
procédure `EFFACE tampon` est reliée par le même `BP.INIT`. En-tête de la
table porté à 12 octets (tampons : déplacement, taille d'une fiche,
nombre) ; fiche : indicateur (mot), adresse écran (long), largeur et
hauteur (mots), puis les mots de l'écran ; tampons en fin de zone
`RESPR`, non chargés, indicateurs remis à 0 par `POKE_W` (la mémoire de
`RESPR` n'est pas effacée). Bloc réassemblé (490 octets, comparé à vasm).
Vérification : `sprite-verify ql-basic` ajoute une zone (ligne 150, mot
45) : frame 0, frame 1 sauvée par-dessus puis restaurée deux fois, frame
1 sauvée 20 lignes plus bas et laissée ; **0 point différent** dans les
quatre cas ; exemples (deux frames disjointes) : jamais les deux moitiés
ensemble.

### [a2-basic] Apple //e — programmes Applesoft (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Bloc en `$6000` | `HIMEM: 24576` protège `$6000–$95FF` (HIMEM du DOS 3.3) ; code assemblé une fois pour cette adresse (pas de relogement) ; en haute résolution, le programme BASIC (`$0801…`) et ses variables doivent rester sous la page 1 (`$2000`) | haute (Applesoft Reference Manual) ; vérifiée |
| `CALL 24576` | appel sans paramètre : paramètres par `POKE` en 24579–24583 (24582–24587 depuis la sauvegarde du fond, tampon compris) | vérifiée |
| Vecteur `&` | `$3F5–$3F7` reçoit `JMP $6008` (`POKE 1013,76 : POKE 1014,8 : POKE 1015,96`), `JMP $600C` depuis la sauvegarde du fond ; la routine lit `sprite,x,y,frame` par `GETBYT` (`$E6F8`), `CHKCOM` (`$DEBE`), `FRMNUM` (`$DD67`), `GETADR` (`$E752`, résultat dans `LINNUM` `$50/$51`), `COMBYTE` (`$E74C`) | haute (points d'entrée publiés de l'Applesoft, *What's Where in the Apple*) ; vérifiée |
| Page zéro | les routines utilisent `$F0–$FB` ; l'Applesoft se sert d'une partie (`$F1` vitesse, `$F3` masque d'inversion, `$F9` rotation…) : sauvegarde et restauration autour de l'appel | vérifiée : le programme continue normalement après les appels |
| Écran | HGR : `HGR : POKE 49234,0` (plein écran) ; LGR : `GR : POKE 49234,0 : CALL -1998` (48 rangées de blocs effacées) ; DLGR : en plus `POKE 49165,0` (`80COL`) et `POKE 49246,0` (`AN3` à 0), page texte auxiliaire mise à 0 par `80STORE` + `PAGE2` | haute (IIe Technical Reference) ; vérifiée |
| Saisie | texte en majuscules, lignes de moins de 239 caractères ; le clavier ne retient qu'une touche (bit 7 de `$C000` jusqu'à la lecture de `$C010`) : une saisie automatique doit attendre la lecture de chaque touche | constaté dans MAME (touches perdues sinon) |
| Fin de programme | en basse résolution, l'invite `]` défilerait la page texte, qui est aussi la page graphique : l'exemple DLGR se termine par une boucle | constaté |

Décision : exporteurs `a2-basic` (famille A) et `a2-basic-ext` (famille
B, `& sprite,x,y,frame`), modes HGR, LGR et DLGR ; préambule `a2b` et
routine du mode (`a2_draw_masked`, `a2_lores_draw`) comparés à vasm
(`code_matches_vasm`). Correction du 2026-11-28 (relecture) : en haute
résolution, le doublement de la colonne pouvait déborder (x ≥ 896 dessiné
en colonne 2q mod 256 au lieu d'être refusé) ; un `bcs` après le `asl` le
refuse, et la vérification appelle x = 896 sur une zone témoin. La double
haute résolution n'est pas proposée
(page auxiliaire de 8 Kio trop longue à effacer en BASIC, aucune
primitive de tracé). Options : `ligne`, `pas`, `exemple`, `data`, `frames`.

Vérification (2026-11-28) : `sprite-verify a2-basic` (MAME 0.264, `apple2e`,
slots 4 et 6 vides) : programme exporté sans exemple, dont le `END`
devient un saut vers des lignes ajoutées (fond à motif autour de deux
positions, frames 0 et 1, deux appels hors de l'écran, deux appels hors
table — sprite 5, frame 7 — et un appel à x démesuré — 896 points en
haute résolution, 300 blocs sinon —, chacun avec sa zone témoin, témoin
de fin en `$0300` ; `DATA` en décimal pour le cas famille B en double
basse résolution) ; texte **saisi touche par touche**
par le clavier naturel de MAME, puis `RUN` ; capture native 560×192
comparée exactement au modèle (rendu NTSC copié de MAME en haute
résolution, blocs en basse résolution) : **0 point différent** dans les
six cas (familles A et B, HGR, LGR, DLGR). Programmes d'exemple lancés
de la même façon : HGR et LGR animés, deux frames disjointes jamais
visibles ensemble (effacement correct) ; DLGR, frames côte à côte.

**Sauvegarde du fond (seconde tranche, 2026-11-28).** Option `fonds`
(0 à 16 tampons, 1 par défaut). Paramètres de la famille A déplacés en
24582–24587 (sprite, x bas, x haut, y, frame, tampon ; 255 : sans
sauvegarde) ; `CALL 24576` sauve la zone recouverte dans le tampon
indiqué puis affiche, `CALL 24579` restaure le tampon `24587` et le
libère (sans effet s'il est vide). Famille B : vecteur `&` vers `$600C`
(`POKE 1014,12`) ; `& sprite,x,y,frame,tampon` sauve puis affiche,
`& tampon` restaure (la virgule est testée par `CHRGOT`, `$B7`). Fiche :
indicateur, ligne (ou rangée de texte), colonne, largeur, hauteur, puis
les octets recouverts — en double basse résolution, pour chaque rangée,
ceux de la mémoire principale puis ceux de la mémoire auxiliaire (sous
`80STORE`, `$C001`, `PAGE2` `$C055` sélectionne la page texte
auxiliaire, `$C054` revient à la principale) ; taille 5 + largeur × hauteur (× 2 en double basse
résolution) ; tampons en fin de bloc, non chargés, indicateurs remis à
0 par une boucle de `POKE` ; en-tête (adresse, taille, nombre) en
`$6233`. Blocs réassemblés (1 021 octets en haute résolution, 705 en
basse résolution) et comparés à vasm. L'exemple, dans les trois modes,
restaure puis affiche en sauvant (l'exemple DLGR devient animé). Le code
plus long réduit la place du programme en haute résolution
(`$0801–$1FFF`) : avec le projet d'essai, les `DATA` décimales sont
refusées (message clair), les hexadécimales passent.
Vérification : `sprite-verify a2-basic` ajoute une zone (ligne 120, colonne
28 en haute résolution ; rangée 2, colonne 14 en basse et double basse
résolution) : frame 0, frame 1 sauvée par-dessus (4 lignes ou une rangée
plus bas) puis restaurée deux fois, frame 1 sauvée plus bas et laissée ;
`POKE 24587,255` pour les affichages sans sauvegarde ; **0 point
différent** dans les six cas. Exemples (deux frames disjointes) saisis
dans MAME, HGR et DLGR en famille A, LGR et DLGR en famille B, huit
captures chacun : jamais les deux moitiés ensemble, aucune trace.

### [thomson-basic] Thomson — programmes BASIC 1.0 (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| BASIC | MO5 : BASIC 1.0 en ROM, au démarrage ; TO8 : BASIC 1.0 (compatible TO7/70) par la touche 2 du menu (1 = BASIC 512) ; TO9 : BASIC 1.0 par la touche 4 (3 = BASIC 128) ; TO7/70 : BASIC 1.0 sur cartouche MEMO7, **absente de dcmoto** | constaté dans dcmoto 2026.01.14 (écrans lus) |
| Haut de la mémoire | `CLEAR 300,adresse` ; adresse la plus haute acceptée : `&H9FFF` sur MO5 (`&HA000` : « Error 7 »), `&HDFFF` sur TO8 et TO9 en BASIC 1.0 (`&HE000` : « ?OM Error ») ; `&HDFFF` supposé sur TO7/70 (non mesuré) ; `FRE(0)` au démarrage : 31 008 (MO5), 30 883 (TO8), 30 869 (TO9) | constaté |
| Appel | `EXEC adresse` (sans paramètre) ; `POKE`, `PEEK`, `VAL("&H"+…)` et les constantes `&H…` fonctionnent ; `HEX$` n'existe pas en BASIC 1.0 (« Error 2 ») | constaté |
| Messages | MO5 : « Error n » ; TO8, TO9 : « ?SN Error », « ?OM Error » | constaté |
| Code | 6809 **indépendant de la position** : variables, table et tampons adressés relativement au PC (`leax …,pcr`, `lbsr`), table et tampons repérés par des décalages ; le bloc est placé juste sous le haut de la mémoire, sans relogement | vérifié (assemblage à deux origines identique) |
| Interruptions | masquées pendant l'appel : le curseur du BASIC utilise la même banque vidéo (`$A7C0` / `$E7C3` bit 0) | décision de sûreté |
| Saisie automatique | dcmoto, Fichier, « Simuler le clavier » depuis le presse-papiers : mode « après chaque ligne » fiable pour un programme ; un caractère peut être perdu en tête de la ligne qui suit une commande ayant affiché un résultat (le programme exporté n'en contient pas) ; le menu du TO9 n'accepte la touche qu'en mode « après chaque caractère », et peut perdre la dernière frappe ; tant qu'une frappe n'est pas lue, la boîte de simulation reste ouverte | constaté |

Décision : exporteur `thomson-basic` (famille A seulement : le BASIC 1.0
n'a pas de mécanisme d'extension), MO5, TO7/70, TO8 (attributs, bitmap 4,
bitmap 16) et TO9 (attributs) ; TO7 d'origine (8 couleurs, mémoire
différente) non proposé. `POKE b+4,sprite : POKE b+5,INT(x/256) : POKE
b+6,x AND 255 : POKE b+7,y : POKE b+8,frame : POKE b+9,tampon : EXEC b`,
`EXEC b+2` restaure le fond (option `fonds`, 0 à 16, 1 par défaut).
Préambule `ts` (quatre variantes : MO5 attributs, TO attributs, TO
bitmap 4, TO bitmap 16, 457 à 465 octets avec la routine de
`thomson-asm`, comparées à vasm à deux origines) ; fiche de fond :
indicateur, adresse écran, largeur, hauteur, puis les octets des banques
forme et couleur. TO8 et TO9 : le programme écrit la palette EF9369
(`$E7DB`, `$E7DA`) et le mode (`$E7DC`). Livrable : texte `.bas` à saisir
ou à faire taper par dcmoto. TO7/70 : même programme que le TO8 en
BASIC 1.0, statut « expérimental » faute de cartouche BASIC dans dcmoto.

Vérification (2026-11-28) : `sprite-verify thomson-basic` (dcmoto
2026.01.14 sous wine, Xephyr isolé) : programme exporté sans exemple, dont
le `END` devient un saut vers des lignes ajoutées qui remplissent tout
l'écran d'un fond connu (16 000 `POKE`, banques forme puis couleur),
affichent les frames 0 et 1 en (ligne 20, unité 2) et (101, 20),
appellent la routine hors de l'écran à droite, en bas et à x démesuré,
hors table (sprite 5, frame 7), puis sauvent et restaurent le fond en
(40, 28) (frame 0, frame 1 sauvée 4 lignes plus bas, deux restaurations,
frame 1 sauvée plus bas et laissée) ; texte **tapé par dcmoto** (Fichier,
Simuler le clavier, depuis le presse-papiers ; touche du menu envoyée deux
fois en mode caractère par caractère sur TO8 et TO9 ; sur TO9, Entrée
doublée après `RUN`, la dernière frappe étant parfois perdue ; sur MO5, une
frappe en trop n'est jamais lue pendant l'exécution et la boîte de
simulation reste ouverte : elle est fermée avant les captures) ; écran capturé toutes
les 10 s et comparé au modèle sur tout l'écran : **0 pixel différent**
sur MO5 (`DATA` hexadécimales et décimales), TO8 en attributs, bitmap 4 et
bitmap 16, et TO9 (110 à 160 s de frappe, chargement et exécution).
Exemples (sprite 24×16 à deux frames disjointes) tapés de la même façon
sur MO5 (avec tampon et avec `fonds=0`, effacement par `CLS`) et TO8,
huit captures chacun : jamais les deux moitiés ensemble, aucune trace.
TO7/70 non vérifié (cartouche BASIC absente de dcmoto).

### [rp6502-vga] Picocomputer 6502 (RP6502) — sprites matériels du VGA (2026-11-29)

Version figée : micrologiciel et émulateur **v0.44** (publiés le
2026-11-26), documentation au commit `2bf262c` du dépôt
`picocomputer/picocomputer.github.io` (2026-11-25). Le projet évolue vite :
toute nouvelle version doit être revérifiée.

| Point | Valeur retenue | Confiance |
|---|---|---|
| Machine | W65C02S ; RIA (Raspberry Pi Pico) : registres en `$FFE0`–`$FFFF`, XRAM de 64 Ko hors de l'espace du 6502, portails `RW0`/`ADDR0`/`STEP0` et `RW1`/`ADDR1`/`STEP1` ; VGA (second Pico, ou FPGA) configuré par `xreg` (périphérique 1) | haute (ria.html, api.html) |
| Canevas | `xreg` 1:0:00 : 1 = 320×240, 2 = 320×180, 3 = 640×480, 4 = 640×360, 5 = 320×200, 6 = 640×400 ; 60 Hz | haute (vga.html, « Canvas ») |
| Plans | 3 plans ; chacun : une couche de fond (texte, tuiles, bitmap) puis une couche de sprites ; ordre fond 0, sprites 0, fond 1, sprites 1, fond 2, sprites 2 ; dans un tableau de sprites, le suivant recouvre le précédent | haute (vga.html, « Planes ») |
| Couleur | mot de 16 bits, petit-boutiste en XRAM : rouge bits 0–4, **alpha bit 5** (1 = opaque), vert bits 6–10, bleu bits 11–15 ; codes de l'éditeur `r << 10 | g << 5 | b`, conversion par `profiles::rp6502::vga_color` | haute (vga.html, « Colors and Palettes » ; `COLOR_FROM_RGBA`) |
| Transparence | uniquement par l'alpha de la couleur ; aucun index transparent par principe ; palettes intégrées : entrée 0 (noir) sans alpha | haute (vga.html ; `src/core/term/color.c`) |
| Mode 5 | sprites indexés 1, 2, 4, 8 bits par pixel (OPTIONS bits 0–2), pixel de gauche dans les bits de poids fort, lignes alignées sur l'octet ; taille commune au tableau (OPTIONS bits 3–5) : 8, 16, 32, 64, 128, 256 (512 en 1 et 2 bits seulement : `mode5_sprite_valid`) ; `mode5_sprite_t` de 8 octets (x, y en s16, adresse de l'image, adresse de la palette) ; une palette par sprite ; mode personnalisé ($38) : `mode5_csprite_t` de 10 octets, largeur et hauteur de 4 à 64 par pas de 4, profondeur, miroirs et doublement par sprite | haute (vga.html, « Mode 5 » ; `mode5.c`) |
| Mode 4 | sprites 16 bits par pixel, carrés de `1 << log_size` (log_size 0 à 7, au-delà ignoré), alpha par pixel ; `mode4_sprite_t` de 8 octets ; sprites affines (20 octets, matrice 8.8) | haute (vga.html, « Mode 4 » ; `mode4.c`) |
| Alignement | configurations, tableaux de sprites et palettes à une adresse XRAM **paire** (`vga_xram_ok`) | haute (vga.html ; `prog.h`) |
| Limites | aucun nombre fixe de sprites ; budget de cycles par ligne (port.html, « Sprite Limits ») publié pour le RP6502-FPGA seulement ; le RP6502-EMU affiche tout | haute (doc) ; non applicable par l'éditeur |
| Palette intégrée | adresse `$FFFF` : 1 bit noir/blanc (229) ; 2, 4, 8 bits : ANSI 256 (16 ANSI, cube 0/95/135/175/215/255, gris 8 à 238) | haute (`color.c`) |

Décision : profil `rp6502` (ajout hors cahier, demande de l'utilisateur du
2026-11-29), modes `hw-m5-1/2/4/8bpp` (taille commune, carrés),
`hw-m5c-1/2/4/8bpp` (personnalisé, règle `SizeRule::Grid` 4 à 64 par pas
de 4) et `hw-m4-16bpp` (couleur directe RGB555, masque de l'éditeur =
alpha). Mode 5 : transparence de l'éditeur `Index(0)`, **convention de
l'éditeur** (l'entrée 0 est exportée sans alpha, les autres avec), choisie
comme les palettes intégrées ; le matériel admettrait n'importe quelle
entrée transparente. Palette par défaut : palette intégrée. Le nombre de
sprites n'est pas limité (`HardwareLimits::max_sprites = None`) et la
limite par ligne n'est pas modélisée (modèle de coût du FPGA seulement).
Sprites affines, tuiles, bitmap et caractères non modélisés. Statut :
export natif testé (`rp6502-xram`, `rp6502-asm`, voir `[rp6502-asm]`),
vérifié dans RP6502-EMU v0.44 (installé avec l'accord de l'utilisateur).
Méta-sprites (tuiles du mode 5 personnalisé juxtaposées) depuis l'ADR-060
([meta-sprites]).

Sources : <https://picocomputer.github.io/vga.html>, `ria.html`, `api.html`,
`sdk.html`, `port.html`, `emu.html` ; dépôt
<https://github.com/picocomputer/rp6502> (v0.44 : `src/core/vga/mode/`,
`src/core/vga/prog.h`, `src/core/term/color.c`).

### [rp6502-asm] Picocomputer 6502 — exports XRAM, programme 65C02 et ROM (2026-11-29)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Accès XRAM | portail 0 : `ADDR0` (`$FFE6`–`$FFE7`), `STEP0` (`$FFE5`) = 1, puis chaque écriture dans `RW0` (`$FFE4`) range un octet et avance l'adresse | haute (ria.html, « XRAM Portals ») ; vérifiée |
| `xreg` | octets du périphérique, du canal et du registre empilés sur `XSTACK` (`$FFEC`), puis chaque valeur 16 bits octet fort en premier ; `OP` (`$FFEF`) = `$01`, `JSR RIA_SPIN` (`$FFF1`) ; canevas : `xreg 1, 0, $00, 1` ; mode : `xreg 1, 0, $01, mode, options, tableau, nombre, plan, début, fin` | haute (api.html, macro `xreg` de `rp6502.inc`) ; vérifiée |
| Mode 5 personnalisé | `width_height` : largeur = ((n & 15) + 1) × 4, hauteur = ((n >> 4) + 1) × 4 ; attributs bits 0–2 = profondeur ; OPTIONS du mode `$38` | haute (`mode5.c`, `mode5_custom_bytes`) ; vérifiée |
| ROM `.rp6502` | `#!RP6502`, `#>len crc` (longueur et CRC du groupe, en-têtes de blocs compris), blocs `addr len crc` d'au plus 1 024 octets ; XRAM en `$10000` ; vecteur RESET obligatoire | haute (sdk.html, « ROM File Format ») ; vérifiée (la ROM écrite par l'éditeur démarre) |
| Couleurs affichées par l'émulateur | composante 8 bits = `(v << 3) | (v >> 2)` (réplication des bits) ; l'éditeur affiche `round(v × 255 / 31)` (écart d'au plus 1) | constaté (captures) |
| Outils | ca65 V2.18 (paquet Ubuntu 2.19-1) sans cible `rp6502` : le programme est assemblé avec `--cpu 65C02` et une configuration ld65 propre (binaire brut en `$0200`) ; la ROM est écrite par l'éditeur | décision |

Décision : exporteurs `rp6502-xram` (image XRAM à charger en `$10000` :
frames consécutives de chaque sprite à des adresses paires, puis une
palette par palette du projet utilisée ; carte des adresses dans le
manifeste) et `rp6502-asm` (`exemple.s` pour ca65 `--cpu 65C02`,
`exemple.cfg`, `xram.bin`, et `exemple.rp6502` écrite par l'éditeur : code
précompilé `RB_CODE`, comparé à ca65/ld65, suivi de ses paramètres,
XRAM préchargée, vecteur RESET). Le programme règle le canevas 320×240,
écrit le tableau des sprites par le portail 0, appelle `xreg` du mode
(plan 0) et avance les frames à chaque échéance de VSYNC. Mode 5 standard :
taille commune exigée (refus sinon) ; mode 4 : `log_size` par sprite.

Vérification (2026-11-29) : `sprite-verify rp6502` (RP6502-EMU v0.44,
sans fenêtre : `--screenshot`, `--memfill 00`, `--phi2 0`) : huit modes
(mode 5 en 1, 2, 4 et 8 bits, personnalisé en 1, 4 et 8 bits avec deux
tailles, mode 4 avec deux tailles), deux sprites à deux frames et deux
palettes, captures après 100 et 400 images : **0 pixel différent** sur
320×240 dans les seize captures ; données de `rp6502-xram` identiques à
l'image XRAM de la ROM. Non vérifiés : la limite de débit par ligne (non
émulée) et le matériel réel.

### [rp6502-basic] Picocomputer 6502 — programmes Microsoft BASIC (2026-11-29)

| Point | Valeur retenue | Confiance |
|---|---|---|
| BASIC | Microsoft BASIC officiel, `picocomputer/msbasic` v0.1 (`basic.rp6502`, SHA-256 contrôlé, installé avec l'accord de l'utilisateur) ; bannière « MICROSOFT BASIC », « 48637 BYTES FREE », invite `OK` ; ni `USR`, ni `CALL`, ni commande graphique ; `POKE`, `PEEK`, `WAIT` sur toute adresse | constaté dans RP6502-EMU v0.44 ; mots-clés lus dans `token.s` |
| Chargement | programme ASCII ; `RUN ":nom.bas"` charge et lance un fichier du disque (dans l'émulateur : `--install nom.bas`) ; ligne de 100 caractères acceptée | constaté |
| XRAM | `POKE 65510,lo : POKE 65511,hi` (`ADDR0`), `POKE 65509,1` (`STEP0`), puis `POKE 65508,v` (`RW0`) range un octet et avance | constaté (relecture `dump xram:`) |
| `xreg` | octets par `POKE 65516` (`XSTACK`) dans l'ordre de la macro ca65, puis `POKE 65519,1` (`OP`) et `WAIT 65522,128,128` : attend que le bit 7 de `BUSY` retombe ; remplace `JSR RIA_SPIN` | constaté (canevas et mode 5 appliqués) |
| VSYNC | `V=PEEK(65507):WAIT 65507,255,V` attend le changement du compteur de trames | déduit de la doc (registre `VSYNC`) ; constaté (exemple animé) |

Décision : exporteur `rp6502-basic` (famille D : sprites matériels sans
code machine), modes du profil `rp6502`. Les `DATA` (somme de contrôle par
ligne, hexadécimal décodé par `ASC`/`MID$` ou décimal) remplissent la XRAM
avec les images, les palettes et le tableau des sprites ; deux `xreg`
(canevas 320×240, mode 4 ou 5) ; sous-programmes *position* (`N`, `X`, `Y`)
et *image* (`N`, `F`) ; exemple : frames animées au rythme de VSYNC, premier
sprite déplacé horizontalement. Pas de tampon de fond (sprites matériels :
l'écran n'est pas modifié) ; options `ligne`, `pas`, `exemple`, `data`.

Vérification (2026-11-29) : `sprite-verify rp6502-basic` (RP6502-EMU
v0.44, `basic.rp6502` v0.1, sans fenêtre) : programme installé sur le
disque de l'émulateur et lancé par `RUN ":…"`, `END` remplacé par des
lignes qui déplacent le second sprite en (150, 100) et montrent la frame 1
du premier, capture comparée au modèle : **0 pixel différent** en mode 5
(4 bits, `DATA` hexadécimales ; 2 bits, `DATA` décimales), mode 5
personnalisé (8 bits, deux tailles) et mode 4 ; l'exemple tourne sans
erreur. Non vérifiés : le matériel réel, la saisie au clavier.

### [dai-basic] DAI — programmes BASIC V1.1 (2026-11-29)

| Point | Valeur retenue | Confiance |
|---|---|---|
| BASIC | DAI BASIC V1.1 en ROM, au démarrage (bannière « DAI PERSONAL COMPUTER », « BASIC V1.1 ») ; constantes hexadécimales `#FF` ; `MOD`, `IAND` (pas de `AND` numérique : « TYPE MISMATCH ») ; `HEX$` existe ; `VAL("#FF")` et `DATA #FF` refusés ; chaîne de `DATA` sans guillemets admise ; **`MID$` compte à partir de 0** (`MID$("ABCD",2,2)` = « CD ») ; `READ` refusé en mode direct | constaté dans MAME 0.264 (écran relu dans la liste d'affichage) |
| Saisie | une touche frappée pendant que le BASIC range une ligne est perdue : il faut attendre après chaque retour chariot (0,7 s ne suffit pas toujours, 1,5 s émulée retenue) ; la première frappe après le démarrage est perdue ; ligne de 102 caractères rangée, de 132 refusée (« LINE TOO COMPLEX ») : lignes générées d'au plus 100 caractères ; numéros jusqu'à 65 535 | constaté |
| Appel | `CALLM adresse` ; `CALLM adresse,variable` passe dans HL l'adresse de la valeur (4 octets : flottant ou entier 32 bits poids fort d'abord), DE = HL + 4 ; non utilisé : paramètres par `POKE` | constaté |
| Pointeurs | `&029B` début du tas (`&02EC`, 256 octets), `&029F` début du programme (`&03EC`), `&02A1` fin du programme, `&02A3` fin des variables, `&02A5` bas de la mémoire d'écran | PCRM, constaté |
| `MODE` (exécution) | 1–6 : n impair 16 couleurs, pair 4 couleurs ; 1–2 : 88 points × 65 lignes (octet de mode `&83`/`&03`), 3–4 : 176 × 130 (`&91`/`&11`), 5–6 : 352 × 256 (`&A0`/`&20`) ; plein écran, sous 4 lignes de registres (4 octets chacune) ; image dès `&BFEF`, lignes de 24, 46 ou 90 octets ; `&02A5` = `&B9C8`, `&A884`, `&65E0` | constaté (liste d'affichage relue) |
| `MODE nA`, mode direct | mêmes lignes, 53, 106 ou 212 lignes d'image et 4 lignes de texte (`&7A`, 134 octets) ; `&02A5` = `&B7A0`, `&A65C`, `&63B8` ; en mode direct, `MODE n` s'affiche ainsi ; mode texte : 24 lignes, `&02A5` = `&B350` | constaté |
| `COLORG a b c d` | charge les 4 registres (octets de contrôle des 4 premières lignes : `&80 | n << 4 | couleur`) | constaté |
| Vitesse | boucle `FOR` vide : environ 2 770 tours/s ; chargement d'un bloc de 508 octets : 27 s en `DATA` hexadécimales (décodage par `ASC`/`MID$`), 9 s en décimales | mesuré (temps émulé) |

Décision : exporteur `dai-basic` (famille A : le BASIC V1.1 n'a pas de
point d'extension documenté), modes `sw-352-16/4`, `sw-176-16/4`,
`sw-88-16/4` (pas de 528 points : aucun `MODE` graphique du BASIC).
Le programme charge le bloc **en mode texte** (messages lisibles), puis
ouvre l'écran par `MODE n` (et `COLORG` en 4 couleurs) et vérifie
`&02A5` ; il vérifie aussi, avant le chargement, que les variables
(`&02A3`) restent 256 octets sous le bloc. Bloc sous la plus basse des
mémoires d'écran du mode (avec la fenêtre de texte) et sous celle du
mode texte (`&B350`) : tampons de fond, table, frames `dai-linear`, puis
le préambule `da` (8080, routines de `dai-asm`) qui finit juste sous
cette limite : trois variantes assemblées par sjasmplus `--i8080` à
adresse fixe (`B` = `&B1B8`, `&A4C4`, `&6225`), sans relogement ; la
table et les tampons sont repérés par l'en-tête écrit à l'export.
`POKE B+6,sprite : POKE B+7,INT(x/256) : POKE B+8,x MOD 256 : POKE
B+9,y : POKE B+10,frame : POKE B+11,tampon : CALLM B` ; `CALLM B+3`
restaure le fond (option `fonds`). Livrable : texte `.bas` à saisir.

Vérification (2026-11-29) : `sprite-verify dai-basic` (MAME 0.264,
`dai`, sans fenêtre) : programme exporté sans exemple, `END` remplacé par
un saut vers des lignes qui affichent le sprite (16 × 16) en (ligne 10,
champ 2) sans sauvegarde, en (13, 3) avec le tampon 0, restaurent deux
fois, l'affichent au centre (x non multiple de 8), puis l'appellent hors
de l'image (à droite, en bas), hors table (sprite 5, frame 7), et posent
un témoin ; texte tapé par `natkeyboard` (script Lua, 1,5 s après chaque
retour chariot), mémoire vidée au témoin. Comparaison **octet par octet**
des champs de toute l'image (liste d'affichage) au modèle : **0 champ
différent** dans les six modes (`DATA` hexadécimales) et en 352 points
16 couleurs avec des `DATA` décimales ; octets de mode des 65, 130 ou
256 lignes et registres de `COLORG` conformes ; bloc relu identique aux
`DATA`. Le programme avec exemple (176 points, 16 couleurs, fond
sauvegardé) tourne sans erreur, bloc intact, sprite au centre. Le rendu
des champs par le générateur graphique est vérifié par `sprite-verify
dai` (même encodage).

Complément (2026-11-29) : un passage ultérieur a vu échouer deux cas sur
sept (programme non lancé, puis « ERROR LINE RUN IN LINE 40 »), le passage
suivant les réussissant tous : une frappe perdue pendant la saisie. Le
script attend donc aussi 0,05 s émulée après chaque caractère, et un cas en
échec est repris une fois, le premier échec restant dans le rapport. MAME
tourne sans fenêtre (`DISPLAY` retiré, pilotes SDL « dummy » : `-video
none` n'empêchait pas l'ouverture d'une fenêtre SDL). Passage complet
avec ces mesures (2026-11-29) : les sept cas réussis au premier essai,
0 champ différent, bloc intact, exemple sans erreur.

### [ep-basic] Enterprise — programmes IS-BASIC (2026-11-29)

| Point | Valeur retenue | Confiance |
|---|---|---|
| BASIC | cartouche IS-BASIC 2.1 : archive TOSEC « BASIC Interpreter v2.1 (1985)(Intelligent Software)[a] », CRC `683cf455` = logiciel `basic` de la liste MAME `ep64_cart` (ROM `9128ds-0237_enter08-46-a.u1` ; la liste donne le même CRC à `basic11`, mais la ROM porte « BASIC version 2.1 », « Enterprise IS-BASIC », « 1985 Intelligent Software Ltd. ») ; `mame ep128 -cart basic` (avec `-noreadconfig`, `-hashpath` obligatoire) ; au démarrage, IS-BASIC annonce la mémoire libre (« 116121 bytes unused ») | constaté dans MAME 0.264 (écran lu par OCR, mémoire relue) |
| Code machine | `ALLOCATE n` réserve n octets en page 0 (11 000 acceptés, 12 000 refusés : « Insufficient ALLOCATE space ») ; `CODE M=HEX$("21,34,12,C9")` y range les octets et donne leur adresse (`&12C9` avec l'EXOS 2.1 de l'ep128) ; `USR(adresse,valeur)` appelle avec HL = valeur et rend HL ; pendant l'appel, pile en page 0 (`&0D85`), ports `&B0`–`&B3` relisibles (`&F8`, `&00`, `&FF`, `&01`) | constaté |
| Syntaxe | `:` sépare des affectations et des `POKE`, mais est **refusé après `READ` et `RESTORE`** (« Not understood ») : le programme exporté n'emploie qu'une instruction par ligne ; numéros de 1 à 9 999 (10 000 refusé) ; ligne de 113 caractères acceptée ; tranches de chaîne `D$(I:I)`, `ORD`, `MOD(a,b)` ; les premières frappes après le démarrage sont perdues | constaté |
| `GRAPHICS` | `HIRES n` : PIXEL, lignes de 80 octets ; `LORES n` : LPIXEL, 40 octets ; n = 2, 4, 16, 256 (octets de mode `&12`, `&32`, `&52`, `&72`, et `&1E`, `&3E`, `&5E`, `&7E`) ; canal 101 ; page de 20 rangées de 9 lignes (180 lignes) en mémoire vidéo **linéaire** (`&B109` en HIRES, `&CD29` en LORES lors des essais), affichée au-dessus de 4 lignes de texte ; LPT d'EXOS en `&F900` (page à partir de `&F910`) | constaté (LPT et RAM vidéo relues) |
| Fonctions spéciales EXOS (11) | sur le canal 101 : `@@SIZE` (B = 2) rend B = octets par ligne (80 ou 40), C = rangées (20), D = mode vidéo (1 PIXEL, 5 LPIXEL), E = mode de couleur (0–3) ; `@@ADDR` (B = 3) rend DE = **fin** de la page (`&E949` = début + 180 × octets par ligne, dans les trois modes essayés), quels que soient C et DE à l'appel | constaté ; à confirmer par la documentation d'EXOS |
| Couleurs | `SET PALETTE c0,…,c7` remplit les octets COL0–COL7 de toutes les lignes de la page ; `SET BIAS c` donne FIXBIAS = c / 8 (`SET BIAS 9` → FIXBIAS 1 : couleurs 8 à 15 affichées en `&08`–`&0F`) | constaté (LPT relue, capture) |
| Vitesse | boucle `FOR` vide : 6 000 tours en 15 s (`TIME$`), environ 400 par seconde ; chargement d'un bloc de 829 octets (préambule de 620 octets) : 71,5 à 80,5 s en `DATA` hexadécimales, 23,5 s en décimales (824 octets et 71 à 81 s avant le correctif NMOS) | mesuré (temps émulé) |

Décision : exporteur `ep-basic` (famille A), modes `sw-pixel2/4/16/256`
(`GRAPHICS HIRES`) et `sw-lpixel2/4/16/256` (`GRAPHICS LORES`) ; mode
ATTRIBUTE non proposé (pas de `GRAPHICS` correspondant essayé). Bloc
dans la zone d'`ALLOCATE`, assemblé en 0 et **relogé par le programme**
(86 mots du préambule, adresses de la table et de l'en-tête des tampons),
comme le chargeur MSX : préambule `eb` (Z80) + `ep_draw_masked` de
`ep-asm`, table, frames `ep-linear`, tampons de fond. `Z=USR(B+6,101)`
relève la page (début = fin − lignes × octets par ligne ; refus si les
lignes n'ont pas la longueur du mode exporté) ; l'affichage met les deux
segments vidéo voulus en pages 1 et 2 (ports `&B1`, `&B2` relus puis
rétablis), interruptions masquées (EXOS a besoin de la page 2) puis
rétablies si elles étaient permises : l'état est lu par `ld a,i`, relu une
seconde fois s'il paraît masqué (sur le Z80 NMOS de l'Enterprise, P/V est
lu à 0 si une interruption est acceptée pendant l'instruction ; correctif
ajouté le 2026-11-29 ; vérification complète relancée ensuite : neuf
cas réussis au premier essai, exemple conforme). `POKE
B+9,sprite : POKE B+10,x MOD 256 : POKE B+11,INT(x/256) : POKE B+12,y :
POKE B+13,frame : POKE B+14,tampon : Z=USR(B,0)` (Z = 0 si affiché, 1
sinon) ; `Z=USR(B+3,0)` restaure le fond. `SET BIAS 8 × FIXBIAS` en
16 couleurs. Livrable : texte `.bas` à saisir.

Vérification (2026-11-29) : `sprite-verify ep-basic` (MAME 0.264,
`ep128` + cartouche, sans fenêtre) : programme exporté sans exemple,
`END` remplacé par des lignes qui affichent le sprite sans sauvegarde,
avec le tampon 0, restaurent deux fois, l'affichent au centre (x non
multiple de l'octet), l'appellent hors de la page et hors table en
contrôlant la valeur rendue par `USR`, puis posent un témoin ; texte tapé
par `natkeyboard` (0,05 s après chaque caractère, 1,5 s après chaque
retour chariot), bloc repéré par une signature de `ep_draw_masked`,
mémoire du Z80 et segments vidéo `&FC`–`&FF` vidés au témoin. Dans les
huit modes (et en `DATA` décimales en HIRES 4) : adresse relevée = LD1 de
la première ligne de la page dans la LPT d'EXOS (bon octet de mode),
palette de la LPT conforme, **0 octet différent** sur toute la page
(80 ou 40 × 180), et **0 pixel différent** dans la capture (couleurs MAME
de la palette et du FIXBIAS ; origine verticale de la page trouvée en
y = 20). Un premier passage a montré l'écart du FIXBIAS (`SET BIAS 9`
écrit), corrigé en `SET BIAS 72`. Le programme avec exemple (HIRES 4,
fond sauvegardé) tourne, sprite au centre.

### [sam-basic] SAM Coupé — programmes SAM BASIC (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Ligne de programme | numéro sur 2 octets **poids fort d'abord**, longueur (texte + `0D`) poids faible d'abord, texte, `0D` ; `FF` après la dernière ligne | haute (*Technical Manual* v3.0) ; vérifiée sur des fichiers enregistrés par la ROM |
| Mots-clés | `85`–`FE` sur un octet ; fonctions et opérateurs `FF` + `3B`–`84` (`<>` = `FF 81`) ; pas de mot-clé devant une lettre ; `IF` en forme courte `D8` quand des instructions suivent `THEN` | haute ; vérifiée (vecteurs relus sur disquette) |
| Nombres | texte puis `0E` et 5 octets : entier `00 00 lo hi 00` jusqu'à 65 535, sinon flottant (65 536 = `91 00 00 00 00`) ; le signe moins reste un caractère | vérifiée |
| Espaces | retirés par la ROM, sauf après un nom suivi d'un nom ou d'un nombre (appel ou définition de procédure) ; après `REM`, le premier espace est retiré | vérifiée |
| Appel de procédure | nom, puis `0E FD FD`, page `+$80` et adresse (section C) de la ligne `DEF PROC` ; un pointeur faux donne « 29 Not understood » : la ROM ne le recalcule pas à l'exécution, mais le place à la saisie d'une ligne (appel tapé au clavier enregistré avec le pointeur exact) ; `PROG` = `&5CD5` (relevé avec SAMDOS) | constaté dans SimCoupe |
| Fichier BASIC | type 16 ; programme, zone des variables numériques (92 octets après le démarrage : index A–Z, variables cachées `XOS`, `YOS`, `XRG`, `YRG`), écart de 512 octets nuls ; en-tête de 9 octets (type, longueur MOD 16 Kio, adresse `9CD5`, `FFFF`, pages, page) recopié en 211–219 du répertoire ; longueurs « page » en 221–229 (pages, poids faible, poids fort + `$80`) ; ligne de lancement en 242–244 (`00`, numéro) | haute (manuel) ; octets identiques à un fichier enregistré par la ROM |
| Disquette `.mgt` | 80 pistes × 2 faces × 10 secteurs de 512 octets (face 0 puis face 1 par piste) ; répertoire sur les pistes 0–3 ; secteur de données : 510 octets puis piste et secteur suivants (face 1 : piste + 128) | haute (manuel, pyz80) ; vérifiée |
| Démarrage | sans DOS sur la disquette, SimCoupe (`dosboot`) fournit SAMDOS 2.2 au `BOOT` ; SAMDOS charge et lance le premier fichier nommé `auto…` à sa ligne de lancement. Sur un SAM réel, la disquette exportée ne contient pas de DOS : charger d'abord SAMDOS depuis une disquette système (non essayé) | constaté (SimCoupe) |
| `CALL n,…` | les paramètres sont sur la pile du calculateur, le dernier au sommet, **deux entrées par paramètre** (valeur, puis type, 192 pour un nombre) ; A = nombre de paramètres ; `JGETINT` (`&0121`) dépile un entier (0–65 535) dans HL | haute pour `JGETINT` ; deux entrées constatées (le manuel dit « with information on type ») |
| Adresse d'appel | `CALL n` place la page `n / 16384 − 1` en section C et exécute `&8000 + n MOD 16384` : un bloc en 65 536 (ou 49 152) s'exécute en `&8000` | vérifiée |
| Mémoire | `RAMTOP` vaut 81 919 au démarrage (512 Kio, SAMDOS) ; `CLEAR 65535` est accepté | constaté |
| Écran | `CUSCRNP` (`&5A78`) : page en bits 4–0, mode − 1 en bits 6–5 (`&7E` = MODE 4, page 30) ; projection par LMPR (port 250, bit 5 = RAM en section A), pile et variables système remplacées pendant le dessin : interruptions masquées, pile privée | haute (manuel) ; vérifiée |

Décision : exporteurs `sam-basic` (famille A : `CALL b,sprite,x,y,frame`,
`CALL b,sprite,x,y,frame,tampon` sauve le fond puis affiche, `CALL
b,tampon` restaure) et `sam-basic-ext` (famille B : procédures `sprite`,
`spritef`, `efface` définies par `DEF PROC`), MODE 1 à 4, sauvegarde du
fond dès la première tranche. Bloc : préambule `sb` (aiguillage sur le
nombre de paramètres, projection de l'écran selon `CUSCRNP`, copie des
fiches de fond) et routines de `sam-asm` (`sam_draw_masked`,
`sam_mode2_draw`, `zx_draw_masked`), 873 octets assemblés en `&8000`
(comparés à sjasmplus), table, frames `sam-linear` du mode, tampons. Un
écran d'un autre mode que celui du bloc, un sprite ou une frame hors
table, un sprite qui sortirait de l'écran : rien n'est dessiné.
Livrables : `.bas` (mots-clés en majuscules, noms en minuscules) et
disquette `.mgt` (fichier `auto` tokenisé par l'éditeur,
`native::sam_basic`). Options : `ligne`, `pas`, `exemple`, `data`,
`frames`, `fonds`.

Vérification (2026-11-28) : `sprite-verify sam-basic` (SimCoupe 1.2.x —
la version exacte n'est pas affichée par l'exécutable —, ROM 3.0, SAMDOS 2.2
intégré, `HOME` jetable) : programme exporté sans exemple,
complété de lignes placées après tout le programme (la partie principale
traverse les `DATA` et, en famille B, les `DEF PROC`, que la ROM saute) :
fond à motif dans la page écran lue dans `CUSCRNP` (bitmap et
attributs), frames 0 et 1 en deux positions, appels hors de l'écran à
droite, en bas et à x démesuré, appels hors table — sprite 5, frame 7 —,
chacun avec sa zone témoin, puis zone du fond (frame 0, frame 1 sauvée
plus bas, deux restaurations, frame 1 sauvée plus loin et laissée) ;
disquette tokenisée par l'éditeur, `BOOT` tapé au démarrage ; mémoire
écran brute et CLUT (`SaveSSX`) comparées **octet par octet** au modèle :
**0 octet différent** dans les six cas (familles A et B en MODE 4, famille
A en MODE 3, 2 et 1, famille B en MODE 1 avec `DATA` décimales ; 36 à 59 s
de chargement et d'exécution). Exemples (sprite 24×16 à deux frames
disjointes, MODE 4) : familles A et B avec tampon, famille A avec
`fonds=0` (effacement par `CLS`), dix captures SSX chacun : jamais les
deux moitiés ensemble, aucun octet ailleurs.

### [oric-basic] Oric Atmos — programmes BASIC (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Bloc | sous `$9800` (en HIRES, le jeu de caractères occupe `$9800–$9FFF`), adresse alignée sur une page choisie à l'export ; `HIMEM base−1` en première instruction (`HIMEM`, `$EBCE`, vérifie l'adresse contre `VARTAB` et le haut de la mémoire, `$EB89`, puis exécute `CLEAR`, `$C70F`) | haute (ROM 1.1 désassemblée) ; vérifiée |
| `CALL` | évalue l'adresse (`$E853`) puis `JMP ($33)` : aucun paramètre, d'où les `POKE` en B+6–B+10 | haute (ROM `$E946`) ; vérifiée |
| `!` | jeton `$C0`, traité par `JMP ($02F5)` (`$CD13`) ; le distributeur (`$C915`) empile l'adresse puis appelle `CHRGET` : la routine reçoit le premier caractère après `!` ; `DOKE 757,adresse` installe le vecteur | haute (ROM) ; vérifiée |
| Sous-programmes | `$D8C8` : évalue une expression, erreur au-delà de 255, octet dans X, puis `CHRGOT` (A = caractère suivant) ; `$D065` : virgule obligatoire (erreur de syntaxe sinon) puis `CHRGET` ; `CHRGET` `$E2`, `CHRGOT` `$E8`, `TXTPTR` `$E9/$EA` | haute (ROM, symboles d'Oricutron `basic11b.sym`) ; vérifiée |
| Tokenisation | table de 119 mots-clés en `$C0EA` (jetons `$80–$F6`) ; `TokeniseLine` (`$C5FA`) : premier mot-clé qui correspond, espaces conservés, `?` → `PRINT`, chaînes, `DATA` jusqu'au `:` et `REM` jusqu'à la fin recopiés | haute (ROM ; table comparée à la ROM par `keywords_match_rom`) ; vérifiée |
| Cassette BASIC | `$16`×4, `$24`, en-tête de 9 octets écrit de `$02B0` à `$02A8` (`$E607`) : `00 00`, type `00`, démarrage automatique (non nul ; `CSAVE "X",AUTO` écrit `$C7`), dernière adresse = `VARTAB` (`CSAVE`, `$E909`), première `$0501`, `00`, nom, `00`, données jusqu'à la dernière adresse incluse ; `CLOAD` remet `VARTAB`, relie les lignes et lance `RUN` (`$E8E9–$E900`) | haute (ROM) ; vérifiée |
| Saisie | tampon de 79 caractères en `$35` (`$C5C4` refuse le 79ᵉ) : lignes de 78 caractères au plus, numéro compris | haute (ROM) |
| Comparaisons | `TRUE` vaut −1 (`$DF0F`) : le chargeur écrit `H-7*ABS(H>9)` | haute (ROM) ; vérifiée |
| `FILL` | `FILL lignes,cellules,octet` à partir du curseur (`CURSET`), refusé au-delà de la cellule 40 ou de la ligne 200 (`$F268`) ; effacement de l'exemple sans tampon (`fonds=0`) | haute (ROM) |
| `WAIT` | attente en centièmes de seconde (minuterie de la ROM) ; exemple : `WAIT 100/fps` | moyenne (manuel de l'Atmos) |
| Oric-1 | ROM 1.0 non disponible ici : famille A et cassette non vérifiées sur Oric-1 ; famille B réservée à l'Atmos (adresses de la ROM 1.1) | — |

Décision : exporteurs `oric-basic` (famille A, `POKE B+6,sprite : POKE
B+7,x : POKE B+8,y : POKE B+9,frame : POKE B+10,tampon : CALL B`) et
`oric-basic-ext` (famille B, `! sprite,x,y,frame[,tampon]`, `! tampon`),
mode HIRES, avec la sauvegarde du fond dès la première tranche (option
`fonds`, 0 à 16, 1 par défaut ; `CALL B+3` ou `! tampon` restaure). Bloc :
préambule `ob` (590 octets avec `oric_draw_masked` de `oric-asm`,
assemblé en `$8000`, 57 octets de poids fort relogés à l'export, comparés
à vasm à deux adresses), table, frames `oric-hires`, tampons (fiche :
indicateur, adresse écran, largeur, hauteur, octets ; non chargés,
indicateurs remis à 0). x en points 0–239 ramené à la cellule (÷ 6),
y en lignes ; un sprite qui sortirait de l'écran, ou hors table, n'est
pas dessiné. Interruptions masquées et page zéro `$F0–$FB` sauvegardée
pendant l'appel. Livrables : `.bas` (texte en majuscules, lignes de 78
caractères au plus) et `.tap` tokenisé par l'éditeur
(`native::oric_tap`), lancé seul après `CLOAD ""`. Options : `ligne`,
`pas`, `exemple`, `data`, `frames`, `fonds`.

Vérification (2026-11-28) : `sprite-verify oric-basic` (Oricutron, Atmos,
ROM 1.1b) : programme exporté sans exemple, dont le `END` devient un saut
vers des lignes ajoutées (fond à motif autour des zones par `POKE`,
frames 0 et 1 en (ligne 20, cellule 4) et (101, 20), appels hors de
l'écran à droite, en bas et à x = 246, appels hors table — sprite 5,
frame 7 —, chacun avec sa zone témoin, puis zone du fond en (120, 28) :
frame 0, frame 1 sauvée 4 lignes plus bas, deux restaurations, frame 1
sauvée 22 lignes plus bas et laissée), **tokenisé par l'éditeur** et
chargé en cassette (`CLOAD""`, lancement automatique) ; capture toutes
les 5 s comparée au modèle (mémoire HIRES décodée par `decode_cell`) :
**0 point différent** pour `oric-basic`, `oric-basic-ext` et
`oric-basic-ext` en `DATA` décimales (60 à 95 s de chargement et
d'exécution). Exemples (sprite 24×16 à deux frames disjointes) lancés en
cassette, familles A et B avec tampon et famille A avec `fonds=0`
(effacement par `CURSET`/`FILL`), huit captures chacun : jamais les deux
moitiés ensemble, aucune trace. Constat : les trois lignes de texte sous
l'écran HIRES restent en papier blanc (réglage du mode texte), hors du
modèle comparé.

Correction du 2026-11-28 (relecture du manuel) : le décalage de page se
calculait par `base − $8000` et débordait pour un bloc de plus de 6 Kio
(base sous `$8000`) ; calcul modulo 256 sur les poids forts. Contrôle
dans Oricutron : sprite 120×96 à deux frames, bloc de 10 204 octets en
`$7000`, chargé puis animé ; **chargement de 9 à 10 minutes** (8,3 Ko de
`DATA` hexadécimales, soit 10 à 15 octets par seconde pour le chargeur
du BASIC ; en décimal, l'exécution est plus rapide mais le programme plus
long).

### [cpc-asic] Amstrad CPC Plus / GX4000 — sprites de l'ASIC (jalon 2)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Données | sprite n en `&4000 + &100·n`, un pixel par octet (quartet bas), 16 octets par ligne, 16 lignes ; valeur 0 transparente | haute |
| Palette des sprites | couleurs 1–15 en `&6422–&643F`, 2 octets : adresse paire `RRRR BBBB`, impaire `0000 GGGG` (exemple de la spécification : `&0F00` = vert) | haute |
| Position | X, Y sur 16 bits petit-boutistes en `&6000 + 8n` (+0/+1, +2/+3), complément à deux | haute |
| Agrandissement | `&6004 + 8n` : bits 3–2 X, bits 1–0 Y ; 00 caché, 01 ×1, 10 ×2, 11 ×4 ; registre en écriture seule, à écrire en dernier | haute |
| Limite par ligne | **aucune limite documentée** ; priorité bordure > sprite 0 … sprite 15 > écran ; 16 sprites sur les mêmes lignes affichés par cpcec (2026-12-04, [meta-sprites]) | moyenne (émulateur seulement) |
| Prérequis | ASIC déverrouillé et page des registres connectée (RMR2) | haute |

Source : Arnold V Specs Revised <https://oldwiki.cpcwiki.eu/index.php/Arnold_V_Specs_Revised>
et version 1.5 d'origine.

Décision : trois modes `hw-sprite-x1/x2/x4` (agrandissement horizontal, Y ×1),
données identiques, registre `&05`, `&09`, `&0D` indiqué dans le manifeste.
La palette des sprites est partagée par les 16 sprites (rôles « partagée »).

**Modes logiciels (jalon 5, 2026-11-23).** L'écran du CPC Plus garde les
modes 0, 1, 2 du Gate Array (mêmes résolutions, même mémoire écran en `&C000`,
même codage des octets, voir [cpc-ga]) ; l'ASIC remplace seulement les
27 couleurs du CPC par 4096 couleurs : encre `n` en `&6400 + 2n`, bordure en
`&6420`, même format de 2 octets que la palette des sprites (`RRRR BBBB`,
`0000 GGGG`), ASIC déverrouillé et registres connectés en `&4000`
(RMR2 = `&B8`). Le cahier (« idem CPC, palette 4096 couleurs ») est conforme.
Décision : modes `sw-mode0/1/2` du profil `cpc-plus` (palette physique RGB
4-4-4, palette logique libre de 16, 4 ou 2 encres) ; `cpc-linear` et `cpc-asm`
réutilisent l'encodeur et la routine du CPC, avec un fichier `.pal` d'encres
ASIC (pas de fichier BASIC : `INK` ne connaît que les 27 couleurs) et une
cartouche `.cpr` au lieu de l'instantané `.sna` (ADR-032). Sources : Arnold V
Specs Revised (registres de couleur `&6400–&643F`) ; vérification ci-dessous.

### [amiga-hrm] Amiga OCS/ECS — sprites matériels (jalon 2)

| Point | Valeur retenue | Confiance |
|---|---|---|
| `SPRxPOS` | `VSTART[7:0] << 8 | HSTART[8:1]` | haute |
| `SPRxCTL` | `VSTOP[7:0] << 8`, bit 7 ATTACH (sprites impairs), bit 2 `VSTART[8]`, bit 1 `VSTOP[8]`, bit 0 `HSTART[0]` ; `VSTOP` = ligne après la dernière | haute |
| Données | par ligne `SPRxDATA` (bit faible de couleur) puis `SPRxDATB` (bit fort), bit 15 = gauche ; fin par deux mots nuls ; gros-boutiste, aligné sur un mot en mémoire Chip | haute |
| Couleurs | 00 transparent ; 01/10/11 = registres 17–19 (sprites 0–1), 21–23, 25–27, 29–31 | haute |
| Position par défaut | `VSTART = $2C`, `HSTART = $80` = premier pixel de la fenêtre standard `DIWSTRT = $2C81`, `DDFSTRT = $38` | haute (vérifiée dans FS-UAE par rapport au bitplan) |
| Sprites attachés (jalon 3) | paire pair/impair à la même position, bit ATTACH dans `SPRxCTL` du sprite impair ; couleur = bits (impair DATB, impair DATA, pair DATB, pair DATA) → registres 16–31, 0 transparent ; même table 17–31 pour toutes les paires | haute |

Sources : Hardware Reference Manual (nœuds 00B9, 00BA, 00BB, 00BC, 00C8)
<https://amigadev.grimore.org/Hardware_Manual_guide/node00BA.html>, exemple
`sprite_move.asm` du Developer CD 2.1. Attention : un commentaire de
`struct spriteimage` du RKM inverse l'ordre des mots ; il est contredit par
le HRM et par son propre exemple.

Non géré : réutilisation verticale d'un canal (plusieurs structures
enchaînées), sprites ECS/AGA larges. Objets de 32 à 64 pixels faits de
paires attachées juxtaposées : voir [amiga-attached-columns] (2026-12-04).

### [next-sprites] ZX Spectrum Next — sprites matériels (jalon 4)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Motifs | mémoire de 16 Ko : 64 motifs 8 bits (256 octets, un octet par pixel, ligne par ligne) ou 128 motifs 4 bits (128 octets, **quartet fort = pixel de gauche**) ; numéro de motif 7 bits `N5…N0 N6`, adresse = `N5..N0 × 256 + N6 × 128` | haute (VHDL, CSpect) |
| Attributs | 5 octets : X[7:0] ; Y[7:0] ; `PPPP XM YM R X8` ; `V E N5..N0` ; `H N6 T XX YY Y8` (H = 4 bits) ; rotation appliquée avant les miroirs | haute (VHDL l. 811–819, CSpect) |
| Ports | `$303B` (sprite/motif courant ; lecture = collision, dépassement par ligne), `$57` (attributs), `$5B` (motifs) | haute |
| Registres | `$15` (bit 0 visibles, bit 1 sur la bordure, bit 6 sprite 0 devant, bits 4–2 ordre des couches), `$19` (clipping), `$4B` (transparence, défaut `$E3`), `$43`/`$40`/`$41`/`$44` (palette) | haute |
| Palette | 256 entrées de 9 bits ; `$44` : `RRRGGGBB` puis `0000000B` (bits 7–1 à 0 pour les sprites) ; `$41` : 9ᵉ bit = B1 OU B0 ; palette par défaut = identité RGB332 | haute (règles) ; moyenne (palette par défaut sur matériel : FPGA ou firmware) |
| Index affiché | 4 bits : `offset × 16 + quartet` ; 8 bits : `((octet[7:4] + offset) mod 16) × 16 + octet[3:0]` | haute (VHDL l. 968, 971) |
| Transparence | testée sur la **valeur brute du motif, avant l'offset** : octet = `$4B` (8 bits), quartet = `$4B & $0F` (4 bits) | haute (VHDL, CSpect) |
| Coordonnées | X et Y sur 9 bits ; (0, 0) = coin de la surface 320×256 ; écran ULA 256×192 en (32, 32)–(287, 223) ; sans bordure (`$15` bit 1 = 0), sprites limités à cette zone | haute (CSpect) |
| Limites | 128 sprites ; au moins 100 sprites ×1 par ligne (budget de cycles à 28 MHz, davantage selon la synchronisation) ; sprite 127 devant par défaut | haute (règles), moyenne (budget exact) |

Sources : <https://wiki.specnext.dev/Sprites>, <https://wiki.specnext.dev/Palettes>,
VHDL officiel <https://gitlab.com/SpectrumNext/ZX_Spectrum_Next_FPGA/-/raw/master/cores/zxnext/src/video/sprites.vhd>
(et `nextreg.txt`, `ports.txt`, `zxnext.vhd` du même dépôt), documentation de
sjasmplus 1.21 (`SAVENEX`), CSpect 4.5.1.

**Désaccord de sources** : le wiki décrit le bit T du 5ᵉ octet de deux façons
contradictoires (page des attributs : 0 composite, 1 unifié ; description de
NextReg `$39` : l'inverse). Le VHDL (l. 924, 782–783) tranche : **T = 1 =
unifié**. Les sprites relatifs sont exportés depuis l'ADR-058 (modes
`hw-composite-8bit` et `hw-composite-4bit`, voir [next-relative]).

Décision : modes `hw-sprite-8bit` (256 entrées, index transparent `$E3`) et
`hw-sprite-4bit` (16 entrées, quartet transparent 3), taille 16×16 imposée
(l'agrandissement est un attribut de placement), palette de 512 couleurs.
Les sprites relatifs ont leurs propres modes ([next-relative]) ; rotation,
miroirs et agrandissement d'affichage ne sont pas exposés dans l'éditeur.

### [next-relative] ZX Spectrum Next — sprites relatifs : ancre et relatifs (2026-12-04, ADR-058)

Modes `hw-composite-8bit` et `hw-composite-4bit` de `spectrum-next` : un
objet de 16×16 à 128×128 pixels (pas de 16) découpé en **tuiles 16×16**,
une tuile par sprite matériel ; la première tuile est l'**ancre**, les
suivantes des sprites **relatifs** (proposition
`docs/requirements/proposition-composition-sprites.md`, § 2.6 et
tranche 5). Les numéros de ligne renvoient à `sprites.vhd` (dépôt
officiel, lien de [next-sprites]).

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Relatif | attr3 bit 6 (E) = 1 et attr4[7:6] = `01` ; tout autre sprite est une ancre | VHDL l. 756 ; wiki « {H,N6} must not equal {0,1} » | haute ; **validé par émulateur** |
| Ancre courante | remise à zéro au début de chaque ligne (`anchor_vis <= '0'` en `S_START`), puis mémorisée (position, visibilité, H, offset, motif, type, et en unifié rotation, miroirs, agrandissement) pour chaque sprite non relatif, dans l'ordre 0 → 127 : un relatif suit **la dernière ancre qui le précède** ; placé avant toute ancre, il n'est pas affiché | VHDL l. 888–900, 924–948 | haute ; **validé par émulateur** (relatif en sprite 0 invisible) |
| Décalages | X et Y du relatif = octets signés (extension de signe sur 9 bits), **−128 à 127** ; en unifié, multipliés par l'agrandissement de l'ancre (décalage de 1 à 3 bits) ; somme modulo 512 | VHDL l. 764–772 | haute ; **validé par émulateur** (−128 et +127 en X et en Y) |
| Visibilité | visible = V de l'ancre ET V du relatif | VHDL l. 784 | haute ; **validé par émulateur** (ancre invisible) |
| Format 4/8 bits | H de l'ancre pour tout le groupe ; N6 du relatif = attr4 bit 5 | VHDL l. 785–787, 930 | haute ; **validé par émulateur** |
| Offset de palette, motif | attr2[7:4] du relatif, **plus** celui de l'ancre si PR (attr2 bit 0) = 1 ; motif du relatif, plus celui de l'ancre si PO (attr4 bit 0) = 1 ; l'éditeur exporte PR = PO = 0 (valeurs absolues) | VHDL l. 774 ; wiki | haute ; **validé par émulateur** (offsets 0 à 3 absolus) |
| Groupe composite (T = 0) | l'ancre ne transmet ni rotation, ni miroirs, ni agrandissement (forcés à 0 dans l'état de l'ancre) ; chaque relatif garde les siens | VHDL l. 935–947 | haute ; **validé par émulateur** (ancre en miroir X, relatif non retourné) |
| Groupe unifié (T = 1) | rotation : X et Y du décalage échangés ; X nié si rotation XOR miroir X de l'ancre, Y nié si miroir Y ; miroirs et rotation combinés par XOR ; agrandissement de l'ancre | VHDL l. 760–763, 781–787 | haute ; **validé par émulateur** pour le miroir X, le miroir Y et l'agrandissement ×2 (la rotation n'est pas vérifiée) |
| Coût par ligne | 1 cycle par sprite examiné, puis 16 × agrandissement horizontal cycles par sprite affiché sur la ligne (horloge 28 MHz) : un relatif agrandi coûte comme un sprite agrandi ; une tuile occupe les 16 lignes de sa rangée seulement | VHDL l. 907–915 ; wiki « A minimum of 100 16×16 (at 1x scale) sprites… x2 x4 x8 sprites will take more cycles » | moyenne ; **non vérifié** en émulateur (CSpect ne semble pas modéliser le budget) ; l'éditeur n'exporte que des sprites non agrandis |

Décision : `CompositionRule::NextRelative { four_bit, max_sprites: 128 }` ;
l'image composée est en index de la palette des sprites (256 entrées) ; en
4 bits chaque tuile a son offset (0 à 15) et ses pixels doivent rester dans
la tranche `16·offset … 16·offset + 15`, entrées `16·k + 3` exclues
(quartet transparent) ; 8 bits : offset 0, index brut, `$E3` transparent.
La pile énumère les tuiles émises (ancre d'abord, une ancre par objet,
tuiles distinctes, décalages dans −128…127 : 128 pixels de côté au plus) ;
une case sans tuile n'est pas affichée (pixel signalé). Les exports écrivent
des attributs non agrandis, sans miroir ni rotation.

Vérification (2026-12-04) : `sprite-verify next-composite`, CSpect 4.5.1
sous mono, deux programmes `.nex` produits par le générateur de `next-nex`
avec des attributs choisis, écran ULA comparé à un modèle tiré de l'image
composée (pas de l'encodeur) : **0 pixel différent**. 4 bits : groupe
composite 32×32 aux offsets 0, 1, 2, 3 (attributs identiques au `.att`
exporté), même groupe unifié avec le miroir X de l'ancre, puis agrandi ×2,
groupe composite dont l'ancre a le miroir X (non transmis), relatifs à
(−128, 0), (0, −128), (+127, 0), (0, +127), relatif en sprite 0 avant toute
ancre (non affiché). 8 bits : groupe 48×32 dont une tuile vide est omise,
même groupe unifié avec le miroir Y, ancre invisible et son relatif (non
affichés). Non vérifié sur matériel.

Non géré : rotation et miroirs d'affichage, agrandissement, PR et PO à 1,
réordonnancement des sprites (priorité : le numéro le plus élevé devant,
donc les relatifs devant leur ancre).

### [meta-sprites] CPC Plus et Picocomputer 6502 — méta-sprites juxtaposés (2026-12-04, ADR-060)

Tranche 7 de `docs/requirements/proposition-composition-sprites.md`
(§ 2.7, § 2.8, option C) : un objet plus grand qu'un sprite matériel est
découpé en **tuiles adjacentes**, de façon déterministe (rangée par rangée
depuis le coin supérieur gauche) ; chaque tuile est un sprite matériel
placé à la position de l'objet plus le coin de sa case. Aucune couleur
n'est gagnée : les tuiles d'un objet partagent la palette (commune sur le
CPC Plus, celle du sprite sur le RP6502). Une tuile vide peut être omise ;
un pixel opaque dans une case sans tuile est refusé (`compose.no-tile`).

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| CPC Plus : tuiles | 16×16, un sprite de l'ASIC par tuile (`&4000 + &100·n`), **16 au plus** pour un objet (les 16 sprites de l'ASIC) | [cpc-asic] (Arnold V Specs Revised) | haute |
| CPC Plus : unité de X | X compté en **pixels du mode 2** (640 par ligne, plage −256…767) quel que soit le mode écran ; une tuile agrandie ×k en X couvre `16·k` pixels du mode 2 : décalage de la colonne `c` = `16·k·c` | spécification : plage et largeur d'un pixel non agrandi = pixel du mode 2 ; unité de X **déduite** | haute ; **établie par émulateur** (cpcec : tuiles raccordées sans trou ni chevauchement à ×1, ×2 et ×4) |
| CPC Plus : unité de Y | lignes (plage −256…255) ; agrandissement Y ×1 (comme les modes simples) : décalage de la rangée `r` = `16·r` lignes | spécification | haute ; **validé par émulateur** |
| CPC Plus : agrandissement | même registre (`&6004 + 8n`) pour toutes les tuiles d'un objet : `&05`, `&09`, `&0D` (modes `hw-composite-x1/x2/x4`) ; un agrandissement différent par tuile casserait le raccord | décision | — |
| CPC Plus : priorité | bordure > sprite 0 > … > sprite 15 > écran ; les tuiles ne se chevauchent pas, l'ordre n'a pas d'effet visible dans un objet | spécification | haute |
| CPC Plus : sprites par ligne | **aucune limite documentée** ; un objet de 256×16 (16 tuiles sur les mêmes 16 lignes) est affiché en entier par cpcec | Arnold V Specs Revised (muette) ; cpcec | moyenne : **vérifié en émulateur seulement**, non vérifié sur matériel |
| RP6502 : tuiles | entrées `mode5_csprite_t` (10 octets) du mode 5 **personnalisé** (OPTIONS `$38`) : largeur et hauteur de 4 à 64 par pas de 4, d'où des tuiles de 64×64 au plus, celles du bord droit et du bord bas réduites au reste ; profondeur 1, 2, 4 ou 8 bits ; palette du sprite (un pointeur par entrée, toutes les tuiles pointent la même palette) | [rp6502-vga] (vga.html, `mode5.c`) | haute ; **validé par émulateur** |
| RP6502 : ordre | une entrée suivante du tableau recouvre les précédentes ; tuiles disjointes | vga.html | haute |
| RP6502 : nombre de sprites | aucun nombre fixe (taille du tableau en XRAM) | vga.html | haute |
| RP6502 : budget par ligne | **RP6502-FPGA seulement** : 1 600 cycles par ligne de signal (3 200 pour un canevas de 320 de large) ; coût 9 fixes, 2 par sprite examiné, 3 par sprite affiché, ½ par pixel visible, 3 par défaut du cache de palette ; dépassement : ligne bleue/noire sur le Pico VGA, sprites en trop masqués sur le FPGA ; RP6502-EMU affiche tout | port.html (« Sprite Limits ») | doc : haute ; **non modélisé** par l'éditeur, non vérifiable dans l'émulateur |
| RP6502 : modes standard | mode 5 standard (taille commune au tableau, jusqu'à 256/512) et mode 4 (carrés de 1 à 128) : **pas de méta-sprite** (limite de l'éditeur) ; conversion depuis le mode 5 standard de même profondeur | décision | — |

Décision : `CompositionRule::Tiles { target }` (`TileTarget::CpcPlus { x_mag
}` ou `TileTarget::Rp6502 { bpp }`), couches `LayerKind::Tile { col, row }`
(format de projet 4 inchangé : variante ajoutée). Modes `cpc-plus/hw-composite-x1`,
`-x2`, `-x4` (image de 16×16 à 256×256 par pas de 16) et
`rp6502/hw-composite-8bpp`, `-4bpp`, `-2bpp`, `-1bpp` (4×4 à 256×256 par
pas de 4). Exports : `cpcplus-asic` (tuiles consécutives par frame, 256
octets chacune, manifeste des décalages en pixels du mode 2 et en lignes),
`cpcplus-cpr` (cartouche : tuiles de la première frame en sprites 0…k−1,
positions et agrandissement de chacun), `rp6502-xram`/`rp6502-asm`
(une entrée du tableau par tuile, frames consécutives de chaque tuile en
XRAM), `rp6502-basic` (l'exemple déplace toutes les tuiles du premier
objet). Locomotive BASIC : aucun exporteur des sprites de l'ASIC à cette
date ; limite levée le même jour par `cpcplus-basic` ([cpcplus-basic]). Les exports des modes simples sont identiques octet pour octet
(comparaison avec 58f834b : 791 exports des 120 modes de `cmp.py`, 0
différence).

Vérification (2026-12-04) : `sprite-verify cpcplus-composite` (cpcec, `-m3`,
Xephyr) : cartouche `cpcplus-cpr` exportée telle quelle et assemblée par
sjasmplus ; objet de 48×32 dont la tuile (2, 1) est omise, à ×1, ×2 et ×4 ;
objet de 256×16 à ×1 (16 sprites sur les mêmes lignes) ; capture comparée
pixel par pixel à l'image composée (un pixel de sprite ×k = k pixels de la
fenêtre, deux lignes de fenêtre par ligne) : **0 écart** dans les quatre
cas. `sprite-verify rp6502-composite` (RP6502-EMU v0.44, sans fenêtre) :
ROM `rp6502-asm` en 1, 2, 4 et 8 bits, deux objets dont un méta-sprite à
tuile omise et tuiles de bord réduites (100×72, 128×64, 68×68, 192×44),
deux frames : **0 pixel différent** sur 320×240 dans les huit captures ;
programme `rp6502-basic` avec son exemple, arrêté après le premier tour :
les trois tuiles du premier objet déplacées ensemble, **0 pixel
différent**. Non vérifiés : le matériel réel, le budget de cycles du VGA.

### [cpcplus-basic] CPC Plus — sprites de l'ASIC pilotés en Locomotive BASIC 1.1 (2026-12-04, ADR-062)

Demande de l'utilisateur : un programme BASIC qui déverrouille l'ASIC et
pilote ses sprites, lancé depuis le BASIC 1.1 de la cartouche système.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Déverrouillage | 17 octets envoyés au port de sélection du CRTC (`OUT &BC00`) : `255,0,255,119,179,81,168,212,98,57,156,70,43,21,138,205,238` ; le premier non nul, `205` (`&CD`) déverrouille, le dernier est indifférent ; reverrouiller ne coupe aucune fonction | [cpcwiki-unlock-asic] (version BASIC de la page) ; Arnold V Specs § 2.11 ; même séquence que les cartouches `cpcplus-cpr` | haute ; **validé par émulateur** depuis le BASIC |
| RMR2 | écriture `&7F00` de `%101xxxxx` (ASIC déverrouillé) ; bits 4–3 = `11` : page des registres en `&4000`–`&7FFF`, ROM basse en `&0000` ; bits 2–0 : page de cartouche de la ROM basse. `&B8` connecte la page (ROM basse = page 0, celle du système), `&A0` la retire (même ROM basse, valeur au démarrage) | [roudoudou-sprites-hard] (`ASICON equ %11000`, `ASICOFF equ 0`, `ld a,{tags}+%10100000`) ; [cpc-asic] ; cpcec (`plus_gate_mcr`) | haute ; `&A0` : **déduit puis vérifié** (octet `&A5` relu intact en RAM à `&4000` après `&A0`) |
| Firmware et BASIC | ni le firmware de la cartouche ni le BASIC 1.1 n'écrivent RMR2 : leurs écritures `&7F00` de configuration (`%100xxxxx`, bit 5 à 0) ne touchent que RMR ; la page reste connectée entre deux instructions et pendant les interruptions | cpcec (décodage du port) ; exécution de la vraie cartouche système dans cpcec : chargements complets de 1 à 16 sprites, page connectée de bout en bout | haute (émulateur, ROM réelle) ; non vérifié sur matériel |
| RAM masquée | page connectée : lectures et écritures de `&4000` à `&7FFF` vont à l'ASIC (motifs : quartet bas seul) | [cpc-asic] ; cpcec | haute |
| Mémoire du BASIC | programme en `&170`, variables et tableaux à la suite, chaînes depuis `HIMEM` vers le bas : `MEMORY &3FFF` garde le tout sous `&4000` ; texte limité à `&4000 − &170 − 2 Kio` = 13 968 caractères (refus au-delà) | *Amstrad CPC Firmware Guide*, [cpc-basic] ; décision | haute ; programme de 16 sprites exécuté sans erreur |
| Palette des sprites | 2 octets par couleur, `RRRR BBBB` puis `0000 GGGG`, couleurs 1–15 en `&6422`–`&643F` | [cpc-asic] ; `native::cpcplus::color_bytes` ; roudoudou n'en donne pas le format | haute ; **validé par émulateur** (couleurs vives capturées) |
| Positions | X en pixels du mode 2, Y en lignes, mots en `&6000 + 8n`, `&6002 + 8n` (octet faible, octet fort en complément à deux) ; ne pas relire | [roudoudou-sprites-hard], [cpc-asic] | haute ; X = 300 (octet fort 1) **validé par émulateur** |
| Agrandissement | `&6004 + 8n` = `0000xxyy` (`00` : sprite caché) | [roudoudou-sprites-hard], [cpc-asic] | haute |
| Vitesse | 256 `POKE` par sprite de l'ASIC (contenu propre à chaque sprite, à réécrire pour le changer) ; dans cpcec, chargement de 16 sprites achevé un peu avant 54 s après le lancement (démarrage, menu, lecture de la disquette compris) | [roudoudou-anim-hard] ; mesure par captures | moyenne (borne mesurée) |

Sources :
- [cpcwiki-unlock-asic] CPCWiki, « Programming:Unlocking ASIC », révision
  127660 (10 novembre 2026)
  <https://www.cpcwiki.eu/index.php?title=Programming:Unlocking_ASIC&oldid=127660>
  (page fournie par l'utilisateur : le site refuse les requêtes
  automatiques) ; version BASIC et version Z80 de la séquence ; ne dit rien
  de RMR2 ni de la page des registres.
- [roudoudou-sprites-hard] roudoudou (Édouard Bergé), « Les sprites hard de
  l'ASIC » <https://roudoudou.com/AmstradCPC/programmationAssembleurSpritesHard.html>
  (consulté le 2026-12-04) : table des registres, macro RMR2, format de
  l'agrandissement.
- [roudoudou-anim-hard] roudoudou, « Animation avec les sprites hard »
  <https://roudoudou.com/AmstradCPC/programmationAssembleurSpritesHardDelta.html>
  (consulté le 2026-12-04) : mémoire propre des sprites, à réécrire pour en
  changer le contenu ; positions et agrandissement de quatre sprites.
- [cpc-asic] Arnold V Specs Revised (ci-dessus).

Décision : exporteur `cpcplus-basic` (famille D, sans code machine) pour
les modes `hw-sprite-x1/x2/x4` et `hw-composite-x1/x2/x4`. Le programme
fait `MEMORY &3FFF`, déverrouille l'ASIC, connecte la page, cache les 16
sprites, écrit la palette puis les motifs de **toutes les frames de tous
les sprites** (une tuile par sprite de l'ASIC, 16 au plus, refus clair
au-delà avec `--opt frames=a-b`), retire la page ; les sous-programmes
*afficher* (`s`, `f`, `x`, `y`) et *cacher* (`s`) la reconnectent le temps
de leurs `POKE`. Changer de frame = cacher les sprites de l'ancienne et
montrer ceux de la nouvelle (instantané), au lieu de 256 `POKE`. Pixels en
`DATA` : un chiffre hexadécimal par pixel, somme de contrôle par ligne.

Vérification (2026-12-04) : `sprite-verify cpcplus-basic` (cpcec, `-m3`,
cartouche système `cpcplus.rom`, Xephyr ; disquette lancée par cpcec, F1
puis `RUN"`) : sprite simple ×2 en X = 300, méta-sprite 32×32 à ×1,
48×32 à ×4 avec la tuile (2, 1) omise, 64×64 à ×1 (16 tuiles), animation
de deux frames de deux tuiles (frame 0, frame 1 au même endroit, puis
déplacement), programme livré avec son exemple : écran entier (640 × 200
pixels du mode 2) comparé au modèle, **0 écart** dans les six cas ; RAM de
`&4000` relue intacte après `&A0` dans les cinq cas déterministes.

### [amiga-attached-columns] Amiga OCS/ECS — paires attachées juxtaposées (2026-12-04, ADR-061)

Tranche 2 de `docs/requirements/proposition-composition-sprites.md`,
reprise le 2026-12-04 avec une portée réduite (décision 6 du § 8) : un
objet de 16 à 64 pixels de large (pas de 16) est découpé en **colonnes de
16 pixels** ; chaque colonne est une **paire attachée** (15 couleurs +
transparent) placée à la position de l'objet plus 16·c pixels. Découpage
déterministe (« option C »), colonnes vides omissibles ; un pixel opaque
dans une colonne omise est refusé (`compose.no-tile`). Aucune couleur n'est
gagnée par rapport à une paire seule : toutes les colonnes lisent la même
table 17–31.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Paires | sprites 1→0, 3→2, 5→4, 7→6 ; colonne de rang `r` de la pile = sprites `2r` (pair) et `2r + 1` (impair) ; « the ATTACH bit, bit 7 in sprite control word 2, is set to 1 in the data structure for the odd-numbered sprite » | HRM, nœud 00C6 (*Attached Sprites*) | haute ; **validé par émulateur** |
| Couleurs | 15 couleurs + transparent par colonne, registres 17–31 ; la table est **commune à toutes les paires attachées** (« Any or all of these attachments can be active during the same display field ») : toutes les colonnes d'un objet, et tous les objets attachés d'une scène, partagent les mêmes registres | HRM, nœud 00C6 | haute |
| Juxtaposition | « You can create a wider sprite display by placing two sprites next to each other » (fig. 4-12) : colonnes à `x`, `x + 16`, `x + 32`, `x + 48` en pixels basse résolution, mêmes `VSTART`/`VSTOP` ; HSTART à 9 bits (bit H0 dans `SPRxCTL`, H8–H1 dans `SPRxPOS`) recalculé pour chaque colonne | HRM, nœud 00C5 (*Overlapped Sprites*) ; [amiga-hrm] | haute ; **validé par émulateur** (HSTART impair, H8 posé sur une seule colonne, VSTOP > 255) |
| Priorité | « The lowest numbered sprite has the highest priority and appears in front of all other sprites » ; les colonnes sont disjointes, l'ordre n'a pas d'effet visible dans un objet | HRM, nœuds 00C3 (*Sprite Priority*) et 00C5 | haute |
| Canaux | 8 canaux DMA, 2 par colonne : **4 colonnes au plus** (objet de 64 pixels) ; dans une scène, 1 colonne = 2 canaux (diagnostic « colonnes attachées = canaux DMA pour 8 ») | HRM, nœud 00C6 ; [amiga-hrm] | haute |
| Registres dans une scène | deux placements attachés (`hw-composite` ou `hw-sprite-attached`) dont les couleurs 1–15 diffèrent : erreur `scene.amiga-attached-colors` nommant le premier registre `COLOR17`…`COLOR31` en désaccord | HRM, nœud 00C6 | haute |
| Hauteur | libre (jusqu'à 256 lignes, comme les modes simples) ; une colonne est une tuile de 16 × 256, donc une seule rangée | HRM ; décision | — |
| Réutilisation verticale | « the bottom line of one usage of a sprite must be separated from the top line of the next usage by at least one horizontal scan line » : **non gérée** (un canal = une colonne pour toute la frame) | HRM, nœud 00C4 (*Reusing Sprite DMA Channels*) | limite documentée |

Décision : `CompositionRule::Tiles { target: TileTarget::AmigaAttached {
width: 16 } }` ; la tuile devient rectangulaire (`TileTarget::tile_size`,
16 × `AMIGA_COLUMN_HEIGHT`), une tuile consomme deux sprites
(`sprites_per_tile`), d'où `max_tiles` = 4. Couches `LayerKind::Tile { col,
row: 0 }` réutilisées : format de projet 4 inchangé. Largeurs 32 et 64
réservées aux colonnes AGA (`FMODE`), implémentées depuis par l'ADR-063
([amiga-aga-columns]). Mode
`amiga-ocs/hw-composite` (16×1 à 64×256, pas de 16 en largeur). Export
`amiga-sprite` : pour chaque frame, chaque colonne de la pile donne la
structure du sprite pair puis celle du sprite impair (bit ATTACH), à
`HSTART = $80 + 16·c`, `VSTART = $2C` ; le manifeste donne les numéros de
sprites relatifs (`2(n+r)`, `2(n+r)+1`), le décalage, HSTART, VSTART et les
registres 17–31. Une colonne de 16 pixels donne exactement les octets du
mode `hw-sprite-attached`. Les exports des autres modes sont identiques
octet pour octet (comparaison avec f470b43 : 837 exports des 127 modes de
`cmp.py`, 0 différence).

Vérification (2026-12-04) : `sprite-verify amiga-composite` (FS-UAE 3.0.3,
A500, Kickstart 1.3, Xephyr), bloc d'amorçage et capture de la cible
`amiga` : structures `amiga-sprite` de la frame 0 prises telles
qu'exportées ; objet de 32×12 en (0, 0) sur les paires 0/1 et 2/3, recopié
sur les paires 4/5 et 6/7 avec mots de contrôle réécrits en (117, 201)
(HSTART impair, H8 sur la seconde colonne seulement, VSTOP = 257) ; objet
de 64×12 (8 canaux sur les mêmes lignes) ; objet de 64×12 dont la colonne 2
est omise (3 paires, la dernière à HSTART + 48). Décodage inverse des
structures : 0 écart ; capture comparée pixel par pixel à l'écran attendu :
**0 pixel différent** sur 320×256 dans les trois cas. Non vérifiés : le
matériel réel. Colonnes AGA : voir [amiga-aga-columns] (ADR-063).

### [amiga-aga-columns] Amiga AGA — paires attachées juxtaposées de 16, 32 ou 64 pixels (2026-12-04, ADR-063)

Suite de [amiga-attached-columns] (décision 7 de
`docs/requirements/proposition-composition-sprites.md`) : mêmes colonnes
attachées, avec la largeur `L` des sprites AGA fixée par `FMODE`. Modes
`amiga-aga/hw-composite-16`, `-32`, `-64` : image de `L` à `4L` pixels de
large (pas de `L`, 256 au plus en 64 pixels), hauteur 1 à 256.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Largeur des colonnes | `FMODE` bits 3–2 = `00`, `01`, `11` pour 16, 32, 64 pixels ; réglage **global** (tous les sprites de l'écran), donc une largeur par mode ; `10` non proposé (voir [amiga-aga]) | spécification AA (*FMODE*) ; WinUAE ; [amiga-aga] | haute ; **validé par émulateur** (16, 32, 64) |
| Paires et canaux | une paire attachée par colonne (sprite pair : bits 0–1, sprite impair : bits 2–3 et ATT, bit 7 de `SPRxCTL`) ; paires 0/1, 2/3, 4/5, 6/7 ; 8 canaux, 4 colonnes au plus, y compris en 64 pixels avec la fenêtre standard (`DDFSTRT = $38`) | HRM, nœud 00C6 ; spécification AA | haute ; **validé par émulateur** (8 canaux en 64 pixels) |
| Couleurs | **toutes les paires attachées** lisent la banque OSPRM (`BPLCON4` bits 3–0) : registre `OSPRM × 16 + i`, i = 1…15, en 24 bits ; ESPRM (bits 7–4) n'agit pas sur les paires attachées ; `$0011` = registres 17–31 ; table commune à toutes les colonnes et à tous les sprites attachés de l'écran | spécification AA (registre *BPLCON4*, champs ESPRM et OSPRM ; paraphrase : les sprites attachés prennent leurs couleurs dans la banque des sprites impairs) ; WinUAE `drawing.cpp` ; [amiga-aga] (`$0022` vérifié pour une paire) | haute ; **validé par émulateur** (`$0032` : registres 33–47 avec ESPRM = 3 sans effet ; `$0013` ; `$0011`) |
| Choix de la banque | option d'export `osprm` (0 à 15, défaut 1) de `amiga-aga-sprite`, modes attachés et colonnes seulement : change la banque et `BPLCON4` annoncés dans le manifeste, pas les données ni le projet ; refusée pour les sprites simples (les sprites pairs lisent ESPRM) | décision | — |
| Position | colonne `c` à `HSTART35 = $200 + 4·L·c` (unités de 35 ns, 4 par pixel basse résolution), mêmes `VSTART` et `VSTOP` (10 bits) ; SH10–SH3 dans `SPRxPOS`, SH2 en bit 0 et SH1/SH0 en bits 4/3 de `SPRxCTL` ; résolution des sprites `BPLCON3.SPRES = 00` : l'éditeur reste au pixel basse résolution (SH1/SH0 écrits à 0) | spécification AA ; [amiga-aga] | haute ; **validé par émulateur** (copie en (117, 201) : SH2, VSTOP = 257) |
| Scènes | 2 canaux par colonne ; deux placements attachés (`hw-sprite-attached-16/32/64` ou `hw-composite-16/32/64`) aux couleurs 1–15 différentes : erreur `scene.amiga-attached-colors` (« registre OSPRM × 16 + i ») | spécification AA | haute |
| Réutilisation verticale | non gérée (comme l'OCS) | HRM, nœud 00C4 | limite documentée |

Décision : `TileTarget::AmigaAttached { chipset: AmigaChipset::Aga, width:
L }` (nouveau champ `chipset`, enum `AmigaChipset { Ocs, Aga }`, plutôt
qu'un booléen ou qu'une variante en double) ; mode simple de chaque colonne
`amiga-aga/hw-sprite-attached-L`. Format de projet 4 inchangé. Export
`amiga-aga-sprite` : par frame et par colonne, structure AGA du sprite pair
puis de l'impair (unités de `L/8` octets : 2 ou 4 mots par ligne de données
en 32 ou 64 pixels), `.pal` 24 bits du premier sprite, manifeste avec
`FMODE`, unité de lecture, `BPLCON4`, banque et registres, `HSTART35` de
chaque colonne. Description de l'exporteur inchangée : les exports des modes
existants sont identiques octet pour octet (comparaison avec 8fd646e, voir
ADR-063).

Vérification (2026-12-04) : `sprite-verify aga-composite` (FS-UAE 3.0.3,
A1200, Kickstart 3.1 40.x, Xephyr), bloc d'amorçage et liste Copper de la
cible `aga` (factorisés : `build`, `emulate`, `compare`) : 64×12 en
colonnes de 32 (`FMODE = $4`) en (0, 0) sur les paires 0/1 et 2/3, recopié
en (117, 201) sur 4/5 et 6/7 (mots de contrôle réécrits), `BPLCON4 =
$0032`, export `osprm=2` ; 256×12 en colonnes de 64 (`FMODE = $C`, les 8
canaux), `$0011` ; 256×12 en colonnes de 64 dont la colonne 2 est omise
(3 paires), `$0013`, `osprm=3` ; 32×12 en colonnes de 16 (`FMODE = 0`) et
copie en (250, 33). Décodage inverse des structures (`decode_sprite_aga`) :
0 écart ; manifeste (FMODE, banque, BPLCON4) conforme ; capture comparée
aux 320×256 pixels attendus (± 3 par composante) : **0 pixel différent**
dans les quatre cas. Cibles `aga`, `amiga` et `amiga-composite` relancées
après la factorisation : 0 pixel différent. Non vérifiés : le matériel
réel, `SPRES` ≠ `00`, une fenêtre de lecture élargie (overscan, `DDFSTRT`
< `$38`) qui pourrait priver de DMA certains canaux de sprites.

### [amiga-amos] Amiga OCS — programmes AMOS Basic (2026-12-06, ADR-064)

Demande de l'utilisateur : « rajouter la génération de code AMOS BASIC
pour l'Amiga ». Disquettes fournies : AMOS The Creator **V1.2** (V1.21 ;
`amos program disk.adf`, `amos data disk.adf`, `amos extras disk.adf`
dans `~/Emulations/Amiga`), lues seulement, jamais copiées dans le dépôt.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Fichier `.AMOS` | en-tête de 16 octets `AMOS Basic V1.00` (AMOS 1.0 à 1.2 ; `v` minuscule = non testé), longueur du code (32 bits), lignes, `AmBs`, nombre de banques (16 bits), banques ; gros-boutiste | [amos-formats] ; programmes des disquettes ; `listamos` [amostools] | haute ; **validé par émulateur** (programmes non testés chargés et lancés) |
| Lignes et jetons | longueur en mots, indentation + 1, jetons de 16 bits, fin `$0000` ; variables `$0006`, étiquettes `$000C`/`$0018`, procédures `$0012`, entiers `$003E`/`$0036`/`$001E`, flottant FFP `$0046`, chaînes `$0026`/`$002E`, `Rem` `$064A`, `'` `$0652` | [amos-formats] ; `AMOS_print_source` de `listamos` ; 123 programmes des disquettes | haute ; 18 402 lignes retokenisées |
| Table des mots-clés | 664 entrées relues dans l'exécutable `AMOS1.2` (origine `$E4B4`, premier mot-clé `$E3F2`) : deux mots de pointeurs, nom (dernier octet ≥ `$80`), signature terminée par `$FD`–`$FF`, alignement sur un mot ; variante = nom `$80` après une entrée terminée par `$FE`/`$FD` | exécutable de la disquette ; `sprite-verify amos-tokens` | haute (0 différence) |
| Phase de test | sauts des `For`/`Repeat`/`While`/`Do`/`If`/`Else`/`Data`/`Else If` (2 octets), `Exit If`/`Exit`/`On` (4), `Procedure` (8), drapeau `$80` des procédures : écrits à zéro, fichier non testé ; AMOS les calcule au lancement | [amos-formats] ; comparaison avec les programmes testés des disquettes ; exécution | haute ; **validé par émulateur** |
| Commentaires | longueur toujours paire : un texte impair est complété par une espace (les 3 810 commentaires des disquettes sont pairs ; un commentaire impair suivi d'un octet nul fait planter AMOS 1.2 au chargement, « Software error – task held ») | disquettes ; bissection sous FS-UAE | haute (constaté) |
| Banque `AmSp` | `AmSp`, nombre d'images (16 bits), par image : largeur en mots, hauteur, profondeur, point chaud x et y, plans successifs (plan 0 = bit faible, bit 15 = pixel de gauche) ; puis 32 mots de palette `$0RGB` ; pas de masque (valeur 0 transparente) | [amos-formats] ; `dumpamos` [amostools] ; manuel ch. 11–12 [amos-manual] | haute ; **validé par émulateur** ; décodage inverse par `parse_sprite_bank` et `dumpamos` + `ilbmtoppm` (bobs) |
| Couleurs des sprites | registres 17–31 ; `Get Sprite Palette masque` (bit 31 = registre 0) : `$FFFE0000` (15 couleurs), `$EEEE0000` (3 couleurs, 17–19 recopiés dans 21–23, 25–27, 29–31 car AMOS choisit le canal) | manuel (*GET SPRITE PALETTE*, sprites calculés) | haute ; **validé par émulateur** |
| Bobs | `Screen Open 0,320/640,256,16/32/64/4096,Lowres/Hires` (64 = EHB, 4096 = HAM), `Get Sprite Palette`, `Double Buffer`, `Bob 1,x,y,image` ; masque calculé d'après la valeur 0, `No Mask n` pour une image entièrement opaque | manuel (*SCREEN OPEN*, *BOB*, *NO MASK*) | haute ; **validé par émulateur** (5 modes) |
| `X Hard`/`Y Hard` | justes après un balayage : juste après `Screen Open`, `X Hard(20)` = 20 et `Y Hard(20)` = −4076 ; après `Wait Vbl`, 148 et 62 (écran en x = 128, y = 42 matériels) ; `Wait Vbl` ajouté | constaté sous FS-UAE | haute |
| `Set Sprite Buffer` | `Set Sprite Buffer n` (n ≥ 16) donne des sprites de **n − 2 lignes** au plus ; placé **avant** `Screen Open`, il agrandit le tampon (16×127 avec 129, pas 16×128 ; 16×150 avec 152, pas 16×151 ; 16×198 avec 200, pas 16×199 ; 16×254, 16×255, 16×256 avec 256, 257, 258 ; 16×256 aussi avec 400 et 1000, malgré le « 16 to 256 » du manuel) ; placé après `Screen Open`/`Hide`, il réaffiche le pointeur et fait disparaître tous les sprites (même `Sprite 4,200,100,1`). Écrit par l'export, à la valeur hauteur + 2, au-delà de 126 lignes (ADR-066) | manuel ; `HsSBuf`/`HsRBuf` de `+w.s`, `InSetSpriteBuffer` de `+lib.s` [amospro-source] ; mesures sous FS-UAE (2026-12-06) | haute ; **validé par émulateur** (cas `haut127`, `haut256`, `compose256`) |
| Hauteur des sprites | tampon d'origine de 128 lignes (« Number of hardware sprite lines », mot long à l'octet 16 des données de `AMOS_System/AMOS1_2.Env`, lu par `Config1_2.AMOS`, installé au lancement par la même routine que `Set Sprite Buffer 128`) : 16×126 affiché, 16×127, 16×128, 16×129 et 16×256 **pas affichés du tout** (pas tronqués, contrairement à ce que dit le manuel) ; l'export garde ce tampon jusqu'à 126 lignes, l'agrandit au-delà, jusqu'à 256 lignes (hauteur de l'écran PAL et des modes `hw-*`) | disquette ; mesures sous FS-UAE | haute (émulateur) |
| Lancement | `AUTOEXEC.AMOS` à la racine de la disquette d'AMOS : chargé et lancé au démarrage, testé ou non | manuel (*Save As*) ; constaté | haute |
| Disquette ADF | OFS, bloc racine 880, bitmap 881, hachage `(h·13 + toupper(c)) & $7FF` modulo 72, blocs de données de 488 octets, blocs d'extension au-delà de 72 blocs | [adf-ofs] ; relecture par `read_ofs` ; disquette amorçable lue par le Kickstart 1.3 | haute ; disquette amorçable **validée par émulateur** ; disquette de données de l'export non chargée dans AMOS |

Sources :
- [amos-manual] Stephen Hill, *AMOS The Creator — User Guide*, Mandarin
  Software, 1990 ; texte publié sous licence Creative Commons (2018) :
  <https://gitlab.com/amigasourcecodepreservation/amos-classic-documentation>.
- [amos-formats] ExoticA, « AMOS file formats » (révision 92178)
  <https://www.exotica.org.uk/w/index.php?title=AMOS_file_formats&oldid=92178>.
- [amostools] Stuart Caie, *amostools* (`listamos`, `dumpamos`), commit
  cf30aa5 du 13/01/2025 <https://github.com/kyz/amostools> ; construit
  hors du dépôt, sert de décodeur indépendant.
- [adf-ofs] Laurent Clévy, *The .ADF (Amiga Disk File) format FAQ*
  <http://lclevy.free.fr/adflib/adf_info.html> (consulté le 2026-12-06),
  d'après l'*AmigaDOS Technical Reference Manual* (chapitre *Disk
  Structure*) : blocs d'amorçage, racine, bitmap, en-têtes de fichier,
  blocs de données OFS et d'extension, fonction de hachage.

Décision : exporteur `amiga-amos` (famille D) pour les huit modes de
`amiga-ocs` ; voir ADR-064.

Vérification (2026-12-06) : `sprite-verify amos` (FS-UAE 3.0.3, A500,
Kickstart 1.3, Xephyr) : étape 1 sans émulateur (table : 0 différence ;
18 402 lignes : 18 174 identiques, 19 à la variante près, 209 avec
extension, 0 autre écart) ; étape 2, programme exporté avec son exemple
et une ligne de repères, `AUTOEXEC.AMOS` d'une copie temporaire de la
disquette programme : écran entier comparé au modèle, **0 pixel
différent** dans les dix cas (sprite3 16×20, attache15 16×24, haut126
16×126, compose64 64×18, anim2 2 frames, bob16, bob32, bobhires 640×256,
bobehb, bobham).

Vérification (2026-12-06, ADR-066, sprites de plus de 126 lignes) :
sondes `AMOS_HEIGHT`/`AMOS_SSB` du cas `haut126` (voir la ligne
`Set Sprite Buffer`), puis trois cas ajoutés, programme exporté avec
`Set Sprite Buffer` hauteur + 2 avant `Screen Open` : haut127 (`hw-sprite`
16×127, 129), haut256 (`hw-sprite-attached` 16×256, 258), compose256
(`hw-composite` 64×256, 258) ; `sprite-verify amos` : **0 pixel
différent dans les treize cas** (correspondance après 17 à 19 s).

### [amiga-amospro] Amiga OCS — programmes AMOS Professional 2.00 (2026-12-06, ADR-065)

Demande de l'utilisateur : étendre l'export AMOS à AMOS Professional
2.00. Disquettes fournies (archives `.zip` dans `~/Emulations/Amiga`) :
les six disquettes d'AMOS Professional v2.00 (`AMOSPro_System`,
`_Tutorial`, `_Examples`, `_Accessories`, `_Productivity1`,
`_Productivity2`) et la disquette 2 (`AMOSPro_Extras`) du compilateur
v2.00 ; lues en mémoire, jamais copiées dans le dépôt.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| En-tête | `AMOS Pro101` + `V` (testé) ou `v` (non testé) + 3 octets nuls + drapeaux des flottants (`%10000011` après `Set Double Precision`, 0 sinon) ; `Prg_Load` accepte aussi les 10 octets `AMOS Basic` (programme 1.x). L'export écrit `AMOS Pro101v\0\0\0\0` | `Prg_Save`/`Prg_Load` de `+verif.s` [amospro-source] ; 237 programmes des disquettes (213 « AMOS Basic », 24 « AMOS Pro ») | haute ; **validé par émulateur** |
| Lignes, banques | comme AMOS 1.x (ADR-064) ; en plus : lignes vides enregistrées (2 mots), octet de longueur nul = fin du programme (`Prg_CptLines`), procédure compilée (drapeau `$10` à l'octet 10 de la ligne `Procedure`, code machine jusqu'au `End Proc`), flottant double `$2B6A` (8 octets), `Else If` `$25A4` (2 octets de test), `Equ`/`Lvo`/`Struc`/`Struc$` (6 octets) ; banques `AmBs`/`AmSp`/`AmBk` de `Bnk.SaveA0` | `+Token.s`, `+verif.s`, `+lib.s` [amospro-source] ; programmes des disquettes | haute ; 54 003 lignes retokenisées |
| Table des mots-clés | `APSystem/AMOSPro.Lib` (en-tête `AP20`, origine `$C40`) : 646 entrées non opérateurs d'AMOS 1.2 au même jeton, même nom, même variante ; 19 signatures de type différent (`Sin`, `Sqr`, `Pi#`…), de même forme ; 117 mots-clés ajoutés `$24AA`–`$2BF4` (factices `$2562`, `$293A` et `$2B6A` sans nom écartés) ; 18 opérateurs dans `APSystem/AMOSPro_Editor` (`$FF3E`–`$FFF6`, table précédant `Dtk_OpFin`) | disquette System ; [amospro-source] ; noms comparés à `00_base.h` de [amostools] (deux signatures parasites dans amostools : `Disc Info$`, `Read Text`) ; `sprite-verify amospro-tokens` | haute (0 différence) |
| Phase de test | l'éditeur n'écrit que les drapeaux 0, 1 (`#`) ou 2 (`$`) des variables (`TkV8`) ; `$40` (tableau), `$80` (procédure) et `$08` (`Def Fn`) sont posés au test, masqués pour comparer | `+Token.s` [amospro-source] | haute |
| Hauteur des sprites | tampon de 128 lignes par défaut (mot long à l'octet 24 de `s/AMOSPro_Interpreter_Config`, installé au lancement du programme par `+ilib.s` comme par `Set Sprite Buffer 128`) ; 16×126 affiché, 16×127 non ; `Set Sprite Buffer n` en tête : n − 2 lignes (mêmes mesures qu'AMOS 1.2, voir [amiga-amos]) ; export : tampon d'origine jusqu'à 126 lignes, `Set Sprite Buffer` hauteur + 2 au-delà, jusqu'à 256 (ADR-066) | disquette System ; sources ; mesures sous FS-UAE | haute ; **validé par émulateur** |
| AGA | pas de mode AGA dans AMOS Professional 2.00 : sur un Amiga AA (`$DFF07C` = `$F8`), la routine de `+w.s` remet seulement `FMODE` à 0 et `BPLCON3` à `$0C00` (sprites et palette compatibles ECS) ; l'avant-propos du compilateur annonçait un « AGA support » absent de ces sources ; non annoncé, non essayé dans l'émulateur | `+w.s`, `Docs/Compiler_Foreword.Asc` [amospro-source] | moyenne (lecture des sources) |
| Lancement | `AutoExec.AMOS` (chaîne 5 de `s/AMOSPro_Interpreter_Config`) chargé dans le répertoire courant (racine de la disquette d'amorçage) par la routine de démarrage, avant l'éditeur, puis testé et lancé (`Prg_RunIt`) ; `s/Startup-Sequence` : `SetMap gb`, `Run >Nil: AMOSPro`, `EndCli` | `+b.s` [amospro-source] ; disquette System ; constaté | haute |
| Machine | A500, Kickstart 1.3, 512 Kio Chip + 512 Kio de mémoire lente (1 Mio, réglage par défaut de FS-UAE) : AMOS Professional démarre et lance le programme | constaté sous FS-UAE | haute |

Sources :
- [amospro-source] François Lionet, *AMOS Professional* (sources 680x0,
  © 1992), publiées par AMOS Factory sous licence MIT, commit b210727 du
  09/10/2017 <https://github.com/AMOSFactory/AMOSProfessional> ; lues
  hors du dépôt (`+verif.s`, `+Token.s`, `+lib.s`, `+b.s`).
- [amostools] et [amos-formats] : voir [amiga-amos].

Décision : exporteur `amiga-amospro` (même structure `AmigaAmos` que
`amiga-amos`, paramétrée par `basic::amos::Version`) pour les huit modes
de `amiga-ocs` ; voir ADR-065.

Vérification (2026-12-06) : `sprite-verify amospro-tokens` (sans
émulateur) : table relue dans `AMOSPro.Lib` et `AMOSPro_Editor` :
0 différence ; 237 programmes des 7 disquettes, 54 003 lignes :
53 124 identiques, 491 à la variante près, 9 à un bit de mantisse près
sur un flottant, 3 identiques avec la table d'AMOS 1.2, 376 avec
extension, 0 autre écart, 0 fichier illisible. `sprite-verify amospro`
(FS-UAE 3.0.3, A500 512 Kio + 512 Kio, Kickstart 1.3, Xephyr) :
programme exporté, `AutoExec.AMOS` d'une copie temporaire de
`AMOSPro_System` (sans `Install.AMOS` ni `Install_Data`), effacée après
chaque cas : **0 pixel différent** dans les dix cas d'[amiga-amos]
(correspondance après 21 à 24 s). Le 2026-12-06 (ADR-066), avec les trois cas
de sprites hauts (`Set Sprite Buffer` 129 et 258) : **0 pixel différent
dans les treize cas** (21 à 24 s). Non vérifié : matériel réel, AMOS
Professional 1.x, chargement par le menu `Project`, `Load` depuis la
disquette de l'export.

### [thomson-video] Thomson MO5, TO7, TO7/70, TO8 — sprites logiciels (jalon 4)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Mémoire vidéo | deux banques de 8000 octets, « forme » et « couleur », 40 octets par ligne, 200 lignes, **bit 7 = pixel de gauche** ; MO5 en `$0000`, banque par `$A7C0` bit 0 ; TO7, TO7/70, TO8 en `$4000`, banque par `$E7C3` bit 0 (1 = forme, 0 = couleur), lecture-modification-écriture obligatoire | haute (MAME, theodore, dcmoto) |
| Octet couleur (8×1) | index : bit 0 = R, bit 1 = V, bit 2 = B, bit 3 = P ; MO5 : quartet fort = forme, faible = fond ; TO7/70 et TO8 (`$E7DC = $00`) : `b7 = /P fond, b6 = /P forme, b5–b3 = BVR forme, b2–b0 = BVR fond` (P inversé) ; TO7 : même disposition, 8 couleurs (mémoire couleur de 6 bits) | haute (vérifiée dans dcmoto) |
| Palette fixe MO5, TO7/70 | 16 couleurs, niveaux 00/2B/AA/FF rendus par dcmoto | moyenne (MAME publie d'autres valeurs RVB pour le MO5, d'après le manuel technique p. 19) |
| TO8 `$E7DC` | `$00` attributs 8×1 ; `$21` bitmap 4 (pixel = bit forme × 2 + bit couleur) ; `$7B` bitmap 16 (160×200, quartets forme fort, forme faible, couleur fort, couleur faible) ; `$2A` 640×200, `$24`–`$26`, `$3F` pages : non éditables | haute pour `$00`, `$21`, `$7B` (vérifiés) |
| Palette EF9369 | `$E7DB` = adresse (auto-incrémentée), `$E7DA` reçoit `(V << 4) \| R` puis `B` ; 16 niveaux non linéaires (dcmoto : 0, 97, 122, 143, 158, 171, 184, 194, 204, 212, 219, 227, 235, 242, 250, 255) ; registre i = index logique i (dcmoto, theodore) | haute (ordre des octets) ; moyenne (niveaux analogiques) |
| Cartouches | MO5 : 16 Ko en `$B000`, vecteur en `$EFFE` ; TO : MEMO7 en `$0000`, nom terminé par `$04`, `$A5A5` en `$0018` (démarrage automatique sur TO7/70 et TO8 à froid), octet de contrôle en `$001A` = `($55 + Σ $0000–$0019) & $FF`, entrées en `$001C`/`$001E` ; dcmoto exige un espace en `$0000` | haute (désassemblage, dcmoto) |

Sources : MAME `src/mame/thomson/to_video.cpp`, `thomson.cpp`, `thomson_m.cpp`
(<https://github.com/mamedev/mame/tree/master/src/mame/thomson>), theodore
`src/video.c` (<https://github.com/Zlika/theodore>), désassemblage des moniteurs
TO7, TO7/70, MO5 et TO8, essais dans dcmoto 2026.01.14.

**Désaccords** : (1) valeurs RVB de la palette fixe (dcmoto ≠ MAME) — le
modèle suit dcmoto ; (2) MAME adresse le registre `index ^ 8` en bitmap 16,
dcmoto et theodore le registre `index` — le modèle suit dcmoto (vérifié) ;
(3) selon MAME, le TO9 n'inverse pas le bit P en mode `$00` ; dans dcmoto,
le mode attributs du TO9 se comporte comme celui du TO8 (bit P inversé,
vérifié au jalon 5) — le modèle suit dcmoto ; (4) sur TO9, les valeurs
`$21` et `$7B` de `$E7DC` n'affichent pas dans dcmoto les modes bitmap 4 et
16 du TO8 (programme exécuté, couleurs différentes sur tout l'écran) : ces
deux modes restent « prévus » pour le TO9 jusqu'à ce que leurs codes soient
établis.

Décision : modes `thomson-mo5/sw-attr8x1`, `thomson-to7/sw-attr8x1-to770` et
`sw-attr8x1-to7`, `thomson-to8/sw-attr8x1`, `sw-bitmap4`, `sw-bitmap16` ;
transparence par masque ; position par octets (8 pixels) ou par groupes de
4 pixels (bitmap 16). Dans un groupe 8×1 touché par le sprite, les pixels
transparents prennent les couleurs du nouvel octet couleur (limite
matérielle) ; un groupe à une seule couleur garde la couleur de fond de
l'écran.

### [amiga-aga] Amiga AGA — sprites matériels larges (jalon 4)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Largeur | `FMODE` (`$DFF1FC`) bits 3–2 : `00` 16 px, `01` 32 px, `11` 64 px ; `10` non exporté (WinUAE n'y lit que le premier mot de chaque long mot) | haute (16/32/64 vérifiés) |
| Structure | unité de lecture DMA de W/8 octets ; ligne de contrôle de 2 unités : `SPRxPOS` au début de la 1re, `SPRxCTL` au début de la 2e, autres mots ignorés (écrits à 0) ; par ligne une unité DATA (bit 0) puis une unité DATB (bit 1), bit de poids fort = pixel de gauche ; fin : 2 unités nulles ; alignement sur W/8 octets | haute (vérifiée) |
| `SPRxCTL` | bit 7 ATT, 6 SV9, 5 EV9, 4 SH1, 3 SH0, 2 SV8, 1 EV8, 0 SH2 ; HSTART sur 11 bits en unités de 35 ns (`$200` = bord gauche de la fenêtre standard), VSTART/VSTOP sur 10 bits | haute (bits SH2/SV8/EV8 vérifiés ; SH1/SH0, SV9/EV9 d'après les sources) |
| Couleurs | `BPLCON4` (`$DFF10C`) : ESPRM (bits 7–4) pour les sprites pairs, OSPRM (bits 3–0) pour les impairs et toutes les paires attachées ; registre = banque × 16 + paire × 4 + index (simple), banque × 16 + index (attaché) ; défaut `$0011` = registres OCS | haute (`$0011`, `$0022`, `$0033` vérifiés) |
| Palette | 256 registres de 24 bits ; `BPLCON3` (`$DFF106`) bits 15–13 = banque de 32 registres, bit 9 LOCT ; écrire les 4 bits forts (LOCT = 0, recopiés dans les bits faibles) puis les 4 bits faibles (LOCT = 1) | haute (vérifiée, banques 0 et 1) |
| Résolution | `BPLCON3` SPRES (bits 7–6) : `00` comportement ECS, `01` 140 ns, `10` 70 ns, `11` 35 ns ; l'éditeur suppose 140 ns (pixel basse résolution) | haute (sources) ; seul `00` vérifié |

Sources : *Specification for the Advanced Amiga (AA) Chip Set* (Commodore,
retapée par C18) <https://github.com/rkrajnc/minimig-mist/tree/master/doc/amiga/aga>,
WinUAE `custom.cpp`/`drawing.cpp` <https://github.com/tonioni/WinUAE>, moteurs
Tornado <https://github.com/flynn-nrg/tornado-amiga> et ACE
<https://github.com/AmigaPorts/ACE> ; documents de démoscène (« AGA by Randy
of Comax », Howtocode AGA) consultés mais contredits sur plusieurs points.

**Désaccords** : CTL recopié dans le mot faible de la ligne de contrôle
(Randy : obligatoire ; WinUAE, Tornado, ACE : ignoré) — écrit à 0, vérifié ;
alignement 64 px (Randy : 16 octets ; spec AA, WinUAE : 8) — 8 octets,
vérifié ; ESPRM/OSPRM inversés et numéros décalés dans Howtocode — contredit
par la spec AA et WinUAE, et par l'émulateur.

Décision : six modes `amiga-aga/hw-sprite-{16,32,64}` et
`hw-sprite-attached-{16,32,64}` (largeur commune à tous les sprites, comme
`FMODE`), palette 24 bits. SSCAN2, SPRES ≠ `00` et positions sous-pixel ne
sont pas exposés dans l'éditeur.

### [amiga-planar] Amiga — modes logiciels en bitplans (jalon 5)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Affichage | PAL 256 lignes : `DIWSTRT = $2C81`, `DIWSTOP = $2CC1` ; basse résolution `DDFSTRT = $38`, `DDFSTOP = $D0` (40 octets par ligne) ; haute résolution `$3C`/`$D4` (80 octets) ; `BPLxMOD = 0` (plans non entrelacés) | très haute (HRM, vérifiée) |
| `BPLCON0` | bits 14–12 = nombre de plans (1–6), bit 15 HIRES, bit 9 COLOR ; AGA : bit 4 (BPU3) avec bits 14–12 à 0 = **8 plans** ; OCS : au plus 6 plans en basse résolution, 4 en haute | très haute (HRM, spec AA, vérifiée pour 4, 5 et 8 plans) |
| Pixels | bit 15 du mot = pixel de gauche ; plan 0 = bit de poids faible de l'index | très haute (vérifiée) |
| AGA 8 plans | `FMODE = 0` suffit en basse résolution 320 pixels ; palette 24 bits par `BPLCON3` (banque, LOCT), comme pour [amiga-aga] | haute (vérifiée) |
| IFF ILBM | `BMHD` de 20 octets (w, h, x, y, nPlanes, masking, compression, pad, transparentColor, xAspect, yAspect, pageWidth, pageHeight) ; `masking = 1` : chaque ligne du `BODY` = plans puis masque ; `CMAP` RVB 8 bits ; `CAMG` `$8000` = HIRES | très haute (spécification EA IFF 85, relu par `ilbmtoppm`) |

Sources : *Amiga Hardware Reference Manual* (chapitres Playfield et Copper),
spécification AA (voir [amiga-aga]), « EA IFF 85 » et « ILBM IFF Interleaved
Bitmap » (Electronic Arts, 1985–1986)
<https://wiki.amigaos.net/wiki/ILBM_IFF_Interleaved_Bitmap>.

Décision : modes `amiga-ocs/sw-lores32` (5 plans), `sw-lores16` et
`sw-hires16` (4 plans), `amiga-aga/sw-lores256` (8 plans). Les données
reprennent l'ordre du `BODY` ILBM avec masque, et l'export fournit aussi
un vrai fichier IFF par frame. Deux routines sont fournies, au 68000 et au
blitter (voir [amiga-ham-ehb], 2026-11-24) ; EHB et HAM6 sont décrits dans
cette même section ; HAM8, écrans entrelacés et modes à 1–3 plans restent
prévus. Le programme d'exemple est relogeable :
le même source donne l'exécutable AmigaDOS (`-Fhunkexe`, sans bloc de
relogement) et le binaire chargé par le bloc d'amorçage de la vérification.

### [amiga-ham-ehb] Amiga OCS/ECS et AGA — Extra Half-Brite, HAM6, HAM8 et routine blitter (jalon 5, 2026-11-24 et 2026-11-25)

| Point | Valeur retenue | Confiance |
|---|---|---|
| EHB : activation | 6 bitplans en basse résolution, sans HAM (`BPLCON0 = $6200`) ; ECS : bit `KILLEHB` (`BPLCON2` bit 9) laissé à 0 | très haute (HRM ; WinUAE `drawing.cpp` : `bplehb = denise_planes == 6 && !bplham && !bpldualpf && (!ecs_denise || !(bplcon2 & 0x200))` ; vérifiée) |
| EHB : couleurs | index 0–31 = `COLOR00…31` ; index `32 + n` = `(COLORn >> 1) & $777` (chaque composante 4 bits divisée par deux, sans registre propre) | très haute (WinUAE : `p_xcolors[(color_regs_ecs[pix - 32] >> 1) & 0x777]` ; vérifiée) |
| EHB : `.pal` | 32 mots `COLOR00…31` (écrire 64 registres déborderait de `COLOR31`, `$DFF1BE`) | très haute |
| EHB : IFF | `CAMG` `$0080` ; `CMAP` de **64** entrées : 32 registres puis leurs demi-teintes exactes. Avec 32 entrées, `ilbmtoppm` divise par deux les valeurs 8 bits ($F → 127 au lieu de $7 → 119, 322 écarts mesurés) ; avec 64, il utilise celles du fichier | haute (spécification ILBM : 32 entrées usuelles, 64 tolérées ; comportement d'`ilbmtoppm` mesuré) |
| HAM6 : activation | 6 bitplans en basse résolution, `BPLCON0` bit 11 `HOMOD` (`$6A00`) | très haute (HRM ; vérifiée) |
| HAM6 : pixel | valeur `cc nnnn` (`cc` = plans 6 et 5) : `00` registre `COLOR00…15` d'index `nnnn` ; `01` bleu ← `nnnn` ; `10` rouge ← `nnnn` ; `11` vert ← `nnnn`, les deux autres composantes étant celles du pixel de gauche | très haute (WinUAE `decode_ham_pixel` : `0x10` bleu, `0x20` rouge, `0x30` vert ; vérifiée) |
| HAM6 : début de ligne | couleur « de gauche » = `COLOR00` au début de la fenêtre d'affichage | haute (WinUAE : `last_bpl_pix = 0; setlasthamcolor()` à l'ouverture de la fenêtre horizontale) |
| HAM6 : IFF | `CAMG` `$0800`, `CMAP` des 16 registres de base | très haute (relu par `ilbmtoppm`, voir ci-dessous) |
| HAM8 : activation | AGA, 8 bitplans en basse résolution, `BPLCON0 = $0A10` (`HOMOD`, `COLOR`, `BPU3`), `FMODE = 0`, `BPLCON4 = $0011` (`BPLAM = 0` : aucune inversion des bits de pixel) | très haute (spécification AA ; WinUAE ; vérifiée, 2026-11-25) |
| HAM8 : pixel | valeur `nnnnnn cc`, `cc` = plans 2 et 1 (bits 1–0) : `00` registre de base `COLOR00…63` d'index `nnnnnn` (24 bits) ; `01` bleu, `10` rouge, `11` vert : les **6 bits forts** de la composante de 8 bits sont remplacés par `nnnnnn`, ses **2 bits faibles conservés** (ceux du pixel de gauche) | très haute (WinUAE `decode_ham_pixel_aga` : `switch (pv & 0x3)`, `pc = pv >> 2`, `ham_lastcolor &= 0xFFFF03; ham_lastcolor \|= (pw & 0xFC)` ; vérifiée) |
| HAM8 : début de ligne | `COLOR00`, comme en HAM6 | haute (WinUAE `setlasthamcolor`) |
| HAM8 : IFF | `CAMG` `$0800`, `nPlanes = 8`, `CMAP` des 64 registres de base | haute (spécification ILBM) ; **désaccord** avec `ilbmtoppm`, voir ci-dessous |
| Blitter : registres | `BLTCON0 $040` (ASH bits 15–12, `USEA…D` bits 11–8, minterme bits 7–0), `BLTCON1 $042` (BSH bits 15–12), `BLTAFWM $044`, `BLTALWM $046`, `BLTCPT $048`, `BLTBPT $04C`, `BLTAPT $050`, `BLTDPT $054`, `BLTSIZE $058` (hauteur bits 15–6, 0 = 1024 ; largeur en mots bits 5–0, 0 = 64), `BLTCMOD $060`, `BLTBMOD $062`, `BLTAMOD $064`, `BLTDMOD $066` ; `DMACONR` bit 14 `BBUSY` | très haute (HRM ; WinUAE `custom.cpp`, décodage de `BLTSIZE` ; vérifiée) |
| Blitter : cookie-cut | un blit par plan, A = masque, B = plan du sprite, C = D = écran, minterme `$CA` (`D = AB + ¬AC`), `ASH = BSH = x mod 16`, largeur + 1 mot, `BLTAFWM = $FFFF`, `BLTALWM = 0` ; modulo A/B = `plans × rangée − 2`, modulo C/D = `ligne écran − rangée − 2` | très haute (vérifiée, décalages 5, 10 et 13, recouvrement) |
| Blitter : masques et décalage | les masques de premier et dernier mot s'appliquent à A **avant** le décalage ; les bits entrant à gauche d'un mot viennent du mot précédent du même canal (dernier mot, masqué à 0, de la rangée précédente) ; l'ancienne donnée A/B est remise à zéro au départ d'un blit | haute (WinUAE `blitter.cpp` : `bltadat &= blit_masktable[i]` avant le décalage ; `bltaold = 0; bltbold = 0` au démarrage) |

Sources : *Amiga Hardware Reference Manual* (chapitres Playfield —
« Hold-and-modify mode », « Extra-half-brite mode » — et Blitter), consulté
précédemment pour [amiga-planar] (le miroir
<https://amigadev.grimore.org/Hardware_Manual_guide/> refuse désormais les
accès automatisés, HTTP 403) ; code de WinUAE
<https://github.com/tonioni/WinUAE> (`drawing.cpp` : `decode_ham_pixel`,
`setlasthamcolor`, EHB ; `blitter.cpp` : `blitter_dofast`, démarrage ;
`custom.cpp` : `BLTSIZE`), lu le 2026-11-24 ; FS-UAE 3.0.3 utilise le même
cœur d'émulation.

Décisions :

- `amiga-ocs/sw-ehb` : mode indexé de 64 entrées, règle de palette
  `HalfBrite` (entrées 32–63 imposées) ; l'éditeur recalcule la
  demi-teinte quand on modifie une entrée 0–31 ; le validateur refuse une
  demi-teinte modifiée à la main (`palette.half-brite`).
- `amiga-ocs/sw-ham6` : **couleur directe 12 bits** sous la contrainte
  `HoldAndModify` ; la palette du sprite porte les 16 registres de base.
  Le premier pixel opaque de chaque ligne, et celui qui suit un pixel
  transparent, doit être une couleur de base : le pixel de gauche
  appartient au décor, que la routine ne connaît pas ; la couleur de chaque
  pixel du sprite est alors exacte quel que soit le décor. Le codage
  choisit un registre de base quand la couleur en est un, sinon la seule
  composante qui change (bleu si aucune). Réparation et conversion :
  approximation gloutonne, ligne par ligne (couleur accessible la plus
  proche).
- **Limite matérielle documentée** : un pixel du décor de type
  « modifier » situé juste à droite d'un segment opaque du sprite hérite des
  deux autres composantes du dernier pixel du sprite et change de couleur.
  Un décor dessiné en couleurs de base n'est pas affecté (c'est le cas du
  programme d'exemple et de la vérification). Cette frange n'est pas
  vérifiable par l'éditeur, qui ne connaît pas le décor.
- Routine `amiga_blit_masked` : même interface que `amiga_draw_masked`,
  données en mémoire Chip (le programme d'exemple les y recopie), DMA du
  blitter actif et blitter réservé à l'appelant ; elle attend la fin du
  dernier blit. Largeur 1 à 63 mots, hauteur 1 à 1024 lignes. Le programme
  d'exemple exporté utilise désormais le blitter ; la routine 68000 reste
  exportée.
- `amiga-aga/sw-ham8` (2026-11-25) : même modèle en couleur directe 8-8-8
  (`HoldAndModify(Ham8)`), 64 registres de base de 24 bits. Règle
  d'accessibilité supplémentaire : une modification ne change que les 6 bits
  forts d'une composante, donc la couleur voulue doit avoir les mêmes 2 bits
  faibles que le pixel de gauche sur la composante qui change. Fichier
  `.pal` AGA inchangé (256 registres, les 64 premiers sont les registres de
  base).
- **Désaccord avec `ilbmtoppm`** (Netpbm 11.5.2, et source HEAD lu le
  2026-11-25, fonction `ham_to_ppm`) : il calcule `hambits = nPlanes − 2` et
  lit le code de contrôle dans `(valeur >> hambits) & 3`, c'est-à-dire dans
  les plans 7 et 8 (bits **forts**) ; Denise le lit dans les plans 1 et 2
  (bits faibles, WinUAE `decode_ham_pixel_aga`). Le matériel émulé confirme
  la convention de WinUAE (0 pixel différent ci-dessous). Les `.iff` HAM8
  de l'éditeur suivent le matériel ; ilbmtoppm ne les décode pas
  correctement, et la cible `amiga-sw` ne les lui soumet pas.
- Hypothèse non distinguable dans FS-UAE : la remise à zéro de l'ancienne
  donnée A au départ d'un blit (modélisée par WinUAE). Elle n'a de toute
  façon pas d'effet ici : après chaque blit de la routine, cette donnée
  est le dernier mot du masque, forcé à 0 par `BLTALWM`.

### [ql-screen] Sinclair QL — MODE 4 et MODE 8 (ajout de l'utilisateur, 2026-11-26)

Machine ajoutée à la demande de l'utilisateur le 2026-11-26 (absente du
cahier d'inception).

| Point | Valeur retenue | Confiance |
|---|---|---|
| Écran | 32 Ko en `$20000`, 256 lignes de 128 octets ; mot de 16 bits = octet pair (adresse paire) puis octet impair | haute (vérifiée) |
| Mode | `MC_STAT` (`$18063`, écriture seule), bit 3 : 0 = MODE 4, 1 = MODE 8 (sQLux `SetDisplay`) ; le programme d'exemple l'écrit après le `MODE` du BASIC | haute (vérifiée) |
| MODE 4 | 512×256, 8 points par mot ; point `i` = bit `7 − i` ; octet pair = vert, octet impair = rouge ; (vert, rouge) = noir 00, rouge 01, vert 10, blanc 11 | haute (sQLux `emulatorUpdatePixelBufferQL` ; vérifiée) |
| MODE 8 | 256×256, 4 points par mot ; point `k` = paire de bits `(7 − 2k, 6 − 2k)` ; octet pair = (vert, clignotement), octet impair = (rouge, bleu) ; couleur `G × 4 + R × 2 + B` : noir, bleu, rouge, magenta, vert, cyan, jaune, blanc | haute (vérifiée) |
| Clignotement | bit de clignotement : bascule l'état pour la suite de la ligne (sQLux : la couleur du point qui le porte remplace les suivants une demi-période sur deux, remise à zéro en fin de ligne) ; l'éditeur l'écrit à 0 | haute (source sQLux) ; non utilisé |
| Couleurs affichées | composantes pures 0/255 (sQLux `QLcolors`) | moyenne (un moniteur réel diffère) |
| Mode superviseur | `TRAP #0` de QDOS ; interruptions masquées (`ori.w #$0700,sr`) pour que QDOS ne redessine plus l'écran | haute (vérifiée) |

Sources : *QL Technical Guide* (Sinclair Research, 1984) ; code de sQLux
(dépôt local de l'utilisateur, `src/SDL2screen.c`, `QL_hardware.c`).

Décision : profil `sinclair-ql`, modes `sw-mode4` (4 couleurs fixes, palette
`Fixed([0, 2, 4, 7])`) et `sw-mode8` (8 couleurs fixes) ; transparence par
masque ; largeur multiple de 8 ou 4 points (mot), position au mot près.
Exporteurs `ql-linear` (par mot : masque puis données, gros-boutistes) et
`ql-asm` (routine 68008 `ql_draw_masked`, `vasmm68k_mot -m68008`, programme
relogeable chargé par `RESPR`/`LBYTES`/`CALL`) (ADR-041). Second écran
(`$28000`) et clignotement restent prévus.

Vérification : `sprite-verify ql` (sQLux, ROM Minerva 1.98 fournie avec
l'émulateur, fenêtre 512×256 à l'échelle 1:1 dans Xephyr) : programme placé
dans un répertoire monté en `MDV1`, lancé par la commande de démarrage
`MODE n:a=RESPR(…):LBYTES mdv1_verif_bin,a:CALL a` ; fond `$5A3C` (MODE 4)
ou `$A8D2` (MODE 8, sans clignotement), sprite de 4 mots × 16 lignes en
trois positions ; comparaison **exacte** de chaque point avec le modèle de
l'écran : **0 point différent** dans les deux modes (2026-11-26).

### [iigs-shr] Apple IIGS — super haute résolution 320×200 (ajout de l'utilisateur, 2026-11-26)

Machine ajoutée à la demande de l'utilisateur le 2026-11-26 (absente du
cahier d'inception).

| Point | Valeur retenue | Confiance |
|---|---|---|
| Image | `$E1:2000`, 200 lignes de 160 octets ; mode 320 : 2 points par octet, quartet fort = gauche | haute (MAME `screen_update_GS` ; vérifiée) |
| SCB | `$E1:9D00 + ligne` : bit 7 = 640, bit 6 = interruption, bit 5 = remplissage, bits 3–0 = palette ; le profil les met tous à 0 | haute (vérifiée) |
| Palettes | `$E1:9E00`, 16 × 16 mots `$0RGB` petit-boutistes (octet bas `G << 4 \| B`, haut `R`) ; MAME affiche chaque composante × 17 | haute (vérifiée) |
| NEWVIDEO | `$C029` = `$C1` (SHR, mémoire linéaire), écrit **avant** l'image et les palettes : MAME (`auxram0000_w`) range `$E1:2000–$9FFF` autrement selon l'état de NEWVIDEO au moment de l'écriture ; une palette écrite avant n'est pas lue correctement | haute (constaté dans MAME, ordre conforme à l'usage) |
| Mode 640 | MAME : point 0 de l'octet → couleurs 0–3, point 1 → 4–7, point 2 → 8–11, point 3 → 12–15 ; la documentation d'Apple attribue 8–11 au point 0 | **désaccord** tranché le 2026-11-28 en faveur d'Apple, voir [iigs-640] |
| Lancement | binaire brut en `$00:2000` ; mode natif, `PHK`/`PLB` (banque de données = 0), `D = 0` ; MAME : `PB = 0`, `PC = $2000` par Lua | haute (vérifiée) |

Sources : *Apple IIGS Hardware Reference* (Apple, 1987) ; code de MAME 0.264
(`src/mame/apple/apple2video.cpp`, `apple2gs.cpp`), lu le 2026-11-26.

Décision : profil `apple2gs`, mode `sw-shr320` (16 couleurs parmi 4096,
palette libre, une palette pour l'écran, transparence par masque, largeur
paire, position à l'octet près) ; exporteurs `gs-shr` (masque puis données
par octet, `.pal` de 16 mots) et `gs-asm` (routine 65816 `gs_draw_masked`,
cc65 `ca65`/`ld65`) (ADR-042). Palettes par ligne : section [iigs-scb].
Remplissage : section [iigs-fill]. Mode 640 : section [iigs-640].

Vérification : `sprite-verify apple2gs` (MAME 0.264, pilotes `apple2gs`
— ROM 03 — et `apple2gsr1` — ROM 01 —, romset `apple2gs.zip` et
`apple2gs.chr` de l'utilisateur, `-video none`) : injection Lua en
`$00:2000` au bout de 4 s, capture native 704×231, image en (32, 16), un
point sur 2 colonnes ; 16 couleurs de test, sprite 24×16 en trois
positions, fond `$5A`/`$3C` ; comparaison **exacte** : **0 point
différent** avec les deux ROM (2026-11-26).

### [iigs-scb] Apple IIGS — une palette par ligne (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| SCB | un octet par ligne en `$E1:9D00 + ligne` ; bits 3–0 = palette (0–15) des 320 points de la ligne ; l'export écrit `SCB = palette` (bit 7 = 0 : mode 320, bit 6 = 0 : pas d'interruption, bit 5 = 0 : pas de remplissage) | haute : *Apple IIGS Hardware Reference* ; MAME `screen_update_GS` ; vérifiée |
| Palettes | 16 palettes de 16 mots `$0RGB` en `$E1:9E00`, palette `n` en `$E1:9E00 + 32 n` : 256 couleurs à l'écran au plus | haute (vérifiée) |
| « 3200 couleurs » | 16 couleurs par ligne × 200 lignes en rechargeant les palettes pendant le balayage (routine synchronisée sur le faisceau) : astuce logicielle, pas un mode du VGC | haute (documentation) ; non modélisé |

Décision : mode `apple2gs/sw-shr320-scb`, indexé à 256 entrées (entrée =
palette × 16 + couleur, palette physique 12 bits), contrainte
`Constraint::LinePalette { bank: 16 }` : une seule palette par ligne du
sprite et, dans une scène, par ligne de l'écran (contrainte d'écran) ;
réparation : palette majoritaire de la ligne, autres points ramenés à sa
couleur la plus proche ; conversion et import : 16 palettes construites à
partir des lignes de l'image (classes de lignes consécutives puis
réaffectation, `line_palette::build_banks`), chaque ligne prenant sa
palette la plus fidèle. Exporteurs `gs-shr` (fichier `.gsc` : par ligne,
octet de palette — `$FF` pour une ligne vide, dont le SCB n'est pas touché
— puis couples masque/données ; `.pal` de 512 octets) et `gs-asm`
(routines `gs_draw_scb` et `gs_scb_addr`, ADR-047). Une ligne de sprite
écrit le SCB de toute la ligne de l'écran : le décor de cette ligne prend
la palette du sprite (comportement du matériel, documenté).

Vérification (2026-11-28) : `sprite-verify apple2gs` (MAME 0.264,
`apple2gs` ROM 03 et `apple2gsr1` ROM 01) : sprite 24×16 dont chaque ligne
emploie une autre palette (ligne 7 vide), 16 palettes de test distinctes,
trois positions ; le modèle comprend les 200 SCB et les 256 couleurs :
**0 point différent** avec les deux ROM. Tests :
`line_palette::tests::{banks_and_best_bank, build_banks_separates_rows}`,
`validate::tests::line_palette_positive_and_negative`,
`scene::tests::iigs_one_palette_per_screen_line` (diagnostic
`scene.attr-clash` par ligne d'écran à deux palettes),
`native::apple2gs::tests::scb_reference_vectors`,
`export::tests::gs_scb_roundtrip_and_example_assembles`,
`convert::tests::rgba_to_iigs_line_palettes_is_compliant`.

### [iigs-fill] Apple IIGS — mode remplissage (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Règle | SCB bit 5 (mode 320 seulement) : un point de valeur **0** affiche le dernier quartet non nul de la ligne (aplats : seul le bord gauche est écrit) ; le test porte sur le quartet brut, avant l'ajout du numéro de palette | haute : *Apple IIGS Hardware Reference* ; MAME 0.264 `screen_update_GS` ; vérifiée |
| Début de ligne | un 0 en tête de ligne prend `fillmode_init[SCB & $1F]` : couleur `n` pour la palette `n`, mais **couleur 2 pour la palette 0** (table de MAME, établie par des tests sur matériel d'après son commentaire, attribués à John Brooks) | haute pour MAME (mesuré : point `$1BB` = entrée 2 en tête des lignes de remplissage, ROM 03 et ROM 01) ; non vérifié sur matériel par nous |
| Mode 640 | pas de remplissage (MAME l'ignore) | haute (code de MAME) |

Sources : *Apple IIGS Hardware Reference* (Apple, 1987) ; code de MAME 0.264
(`src/mame/apple/apple2video.cpp`, `screen_update_GS`, table
`fillmode_init`), lu le 2026-11-28.

Décision : mode `apple2gs/sw-shr320-fill` (16 couleurs, palette 0),
contrainte `Constraint::FillMode` : l'index 0 d'un sprite est un point de
remplissage, affiché (`fill::display_colors`, utilisé par `render_frame`
et la conversion) avec la couleur du point de gauche ; le premier point
opaque d'une suite ne peut pas valoir 0 (diagnostic `fill.start` : son
voisin serait le décor ; réparation : couleur de l'aplat). Une frame
neuve est remplie de l'index 1 ; conversion et import n'emploient jamais
l'index 0 (entrée 0 réservée). Export : format `.gsc` des palettes par
ligne avec l'octet de ligne `$20` (remplissage, palette 0), routine
`gs_draw_scb` (ADR-048). Le SCB valant pour toute la ligne, les points 0
du décor de ces lignes répètent aussi leur voisin (signalé par le
manifeste). Le remplissage combiné aux palettes par ligne n'est pas
proposé.

Vérification (2026-11-28) : `sprite-verify apple2gs` (MAME 0.264, ROM 03
et ROM 01) : sprite 24×16 riche en points 0, ligne 7 vide, sur un fond
dont le premier point de chaque ligne vaut 0 (`$3C05`) ; le modèle
applique la règle de MAME, début de ligne compris : **0 point différent**
avec les deux ROM (45 écarts, tous en tête de ligne, avant la prise en
compte de `fillmode_init`). Tests : `fill::tests::fill_propagates_left_colour`,
`validate::tests::fill_mode_positive_and_negative`,
`native::apple2gs::tests::scb_reference_vectors` (remplissage),
`convert::tests::rgba_to_iigs_fill_never_uses_index_0`,
`export::tests::gs_fill_export_and_example_assembles`.

### [iigs-640] Apple IIGS — mode 640 (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Image | SCB bit 7 : 640×200, 4 points par octet, bits 7–6 = point de gauche ; 160 octets par ligne | très haute (vérifiée dans MAME : octets et positions) |
| Sous-palettes | la valeur 2 bits d'un point choisit une entrée de la sous-palette de sa position dans l'octet : point 0 → entrées **8–11**, point 1 → **12–15**, point 2 → **0–3**, point 3 → **4–7** | haute : *Apple IIGS Hardware Reference*, table 4-21 (citée par Clemens) ; code de **Clemens** (`render.c`, `_render_super_hires_640` : « +8, +12, +0, +4 », lu le 2026-11-28) et de **KEGS/GSplus** (`video.c`, même répartition, extrait non relu mot à mot) ; non exécuté dans un émulateur qui la suit |
| MAME 0.264 (et version actuelle) | `screen_update_GS` : point k → entrées `4k` à `4k + 3` (0–3, 4–7, 8–11, 12–15) | **désaccord** avec Apple, Clemens et KEGS ; mesuré (ci-dessous) |
| Palette standard de QuickDraw II (640) | noir, bleu, jaune, blanc (entrées 0–3 et 8–11), noir, rouge, vert, blanc (4–7 et 12–15) : les sous-palettes des points pairs sont égales, comme celles des impairs, si bien que les deux répartitions affichent la même image | haute (documentation QuickDraw II) |

Sources : *Apple IIGS Hardware Reference* (Apple, 1987), table 4-21 (non
consultée directement : citée par Clemens) ; code de Clemens
(`samkusin/clemens_iigs`, `render.c`), de KEGS dans GSplus
(`digarok/gsplus`, `upstream/kegs/src/video.c`) et de MAME 0.264
(`apple2video.cpp`), lus le 2026-11-28.

Décision : mode `apple2gs/sw-shr640` (16 entrées, palette 0, 640×200,
rapport 1:2, largeur et position multiples de 4 points), contrainte
`Constraint::Shr640Columns` selon la répartition **d'Apple** : la couleur
d'un point (code de son entrée) doit figurer dans la sous-palette de sa
colonne (`x mod 4`) ; l'export écrit sa position dans cette sous-palette
(`shr640_value`). Avec la palette standard, noir et blanc sont utilisables
partout, bleu et jaune en colonnes paires, rouge et vert en impaires.
Réparation : couleur la plus proche de la sous-palette ; conversion et
import : sous-palettes construites colonne par colonne (`shr640_palette`).
Export : format `.gsc`, octet de ligne `$80`, routine `gs_draw_scb`
(ADR-049). Statut des exports pour ce mode : **validé par tests
(vecteurs)** (`status_for`), puisque l'émulateur exécuté (MAME) ne suit
pas la répartition retenue.

Vérification (2026-11-28) : `sprite-verify apple2gs` (MAME 0.264, ROM 03
et ROM 01), deux cas : (1) palette standard : **0 point différent** sur
les 640 colonnes × 200 lignes, avec l'une comme avec l'autre répartition :
les octets et les positions écrits sont exacts ; (2) 16 couleurs
distinctes : 0 point différent avec la répartition de MAME, **28 800
points différents** (toutes les colonnes des 45 lignes du sprite) avec
celle d'Apple, retenue par l'éditeur : mesure du désaccord. Tests :
`validate::tests::shr640_columns_positive_and_negative`,
`native::apple2gs::tests::scb_reference_vectors` (mode 640),
`export::tests::gs_640_export_and_example_assembles`,
`convert::tests::rgba_to_iigs_640_respects_column_subpalettes`.

### [apple2-hgr] Apple //e — haute résolution (ajout de l'utilisateur, 2026-11-26)

Machine ajoutée à la demande de l'utilisateur le 2026-11-26 (absente du
cahier d'inception).

| Point | Valeur retenue | Confiance |
|---|---|---|
| Mémoire | page 1 `$2000–$3FFF`, ligne `y` en `$2000 + (y mod 8) × $400 + ((y / 8) mod 8) × $80 + (y / 64) × 40`, 40 octets | très haute (vérifiée) |
| Octet | 7 points, bit 0 = gauche ; bit 7 = retard d'un demi-point (MAME : mot doublé décalé d'un bit, le bit sortant de l'octet précédent comblant l'entrée) | très haute (MAME `hgr_update` ; vérifiée) |
| Couleurs | point isolé en colonne paire : violet (bit 7 = 0) ou bleu (1) ; impaire : vert ou orange ; 2 points voisins : blanc ; affichage MAME : algorithme « pixel-run » (`artifact_color_lut[0]`, réglage par défaut) sur une fenêtre de 7 bits, palette `apple2_palette` | haute (modèle) ; les franges dépendent du moniteur |
| Modèle de l'éditeur | 140 points logiques de 2 points de l'écran, 6 couleurs ; un groupe (violet/vert ou bleu/orange) par octet ; 7 points logiques = 2 octets ; octets noirs et blancs : bit 7 de l'écran conservé | choix de l'éditeur (ADR-043) |
| Commutateurs | `$C050` graphique, `$C052` plein écran, `$C054` page 1, `$C057` haute résolution ; `$C000` 80STORE coupé, `$C00C` 80 colonnes coupé, `$C05F` double haute résolution coupée (//e) | très haute (vérifiée) |

Sources : *Apple IIe Technical Reference Manual* (Apple, 1985) ;
*Understanding the Apple IIe* (J. Sather, 1985) ; code de MAME 0.264
(`src/mame/apple/apple2video.cpp`), lu le 2026-11-26.

Décision : profil `apple2e`, mode `sw-hgr` (palette fixe de 6 couleurs,
valeurs RVB de MAME), contrainte `AppleHgrGroups` (diagnostic
`a2.hgr.groups`, réparation : groupe majoritaire de l'octet gardé),
largeur et position par multiples de 7 points logiques ; exporteurs
`a2-hgr` (par ligne : masques puis données) et `a2-asm` (routine 6502
`a2_draw_masked` avec table des lignes, vasm) (ADR-043). L'éditeur montre
les couleurs idéales : les franges NTSC aux transitions ne sont pas
représentées, sauf dans l'**aperçu NTSC** de la vue (case du panneau
Affichage, 2026-11-26), qui rend le sprite par le même algorithme que la
vérification. Les scènes ne vérifient ni
l'alignement à 7 points ni les groupes de l'image composée. Basse,
double basse et double haute résolution : sections [apple2-lores] et
[apple2-dhgr].

Vérification : `sprite-verify apple2` (MAME 0.264, pilote `apple2e`,
romset `apple2e.zip` de l'utilisateur, slots 4 et 6 vides pour se passer
des ROM de cartes absentes, `-video none`) : injection Lua en `$6000`,
capture native 560×192 ; le modèle de la mémoire est rendu par une copie
de l'algorithme de MAME puis comparé **exactement** : **0 colonne
différente** (2026-11-26). Mesure complémentaire : sur le sprite de test
(une couleur différente à chaque point, cas le plus défavorable), 179 des
576 points opaques s'affichent dans la couleur montrée par l'éditeur ; le
test `profiles::apple2::tests::ntsc_rendering_of_solid_runs` établit que l'intérieur des
aplats a exactement les couleurs de l'éditeur.

### [apple2-lores] Apple //e — basse et double basse résolution (2026-11-26)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Mémoire | page texte 1 `$0400–$07FF`, rangée `r` (0–23) en `$0400 + (r mod 8) × $80 + (r / 8) × 40`, 40 octets | très haute (vérifiée) |
| Octet | 2 blocs superposés : quartet bas = bloc du haut, quartet haut = bloc du bas ; 40×48 blocs, 16 couleurs (palette de MAME, la même que la double haute résolution) | très haute (vérifiée) |
| Double basse | 80×48 blocs ; par colonne, octet de la mémoire **auxiliaire** (bloc de gauche) puis principal ; le quartet auxiliaire est la couleur **tournée d'un bit vers la droite** (MAME affiche `rotl4(n, 1)`), le principal est la couleur | très haute (MAME `lores_update` ; vérifiée) |
| Accès à la mémoire auxiliaire | `80STORE` (`$C001`) puis `PAGE2` (`$C055`) : lectures et écritures de la page texte vont dans la mémoire auxiliaire, le reste (données du sprite) reste principal ; `PAGE1` (`$C054`) pour revenir | très haute (vérifiée) |
| Commutateurs | LGR : `$C000`, `$C00C`, `$C05F` ; DLGR : `$C00D` 80 colonnes, `$C05E` AN3 coupé ; puis `$C050`, `$C052`, `$C054`, `$C056` | très haute (vérifiée) |
| Affichage MAME | blocs nets (« Lores artifacts » coupé par défaut) ; un moniteur réel montre des franges, non modélisées | haute (MAME) ; dépend du moniteur |

Sources : *Apple IIe Technical Reference Manual* (Apple, 1985) ;
*Understanding the Apple IIe* (J. Sather, 1985) ; code de MAME 0.264
(`apple2video.cpp` : `lores_update`, `dlores_update`), lu le 2026-11-26.

Décision : modes `apple2e/sw-lgr` (40×48 blocs, rapport 8:5) et
`sw-dlgr` (80×48, rapport 4:5, largeur paire), palette fixe de 16
couleurs, sans contrainte de couleur ; exporteurs `a2-lores` (par rangée de
texte : masques puis données, plan auxiliaire d'abord en double ; quartet
de masque `$F` = bloc conservé, hauteur impaire complétée par des blocs
transparents) et `a2-asm` (routine `a2_lores_draw`, ADR-044).

Vérification : `sprite-verify apple2` (MAME 0.264, `apple2e`) : sprites 6×6
(LGR) et 8×6 (DLGR) des 16 couleurs avec blocs transparents, trois
positions, fond `$5A`/`$3C` ; capture 560×192 comparée aux blocs attendus :
**0 point différent** dans les deux modes (2026-11-26). Tests :
`native::apple2::tests::lores_reference_vectors`,
`export::tests::a2_lores_roundtrip_and_example_assembles`.

### [apple2-dhgr] Apple //e — double haute résolution (2026-11-26)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Mémoire | page 1 `$2000–$3FFF` des mémoires auxiliaire et principale, lignes entrelacées comme en haute résolution ; par colonne, octet auxiliaire (points 0–6) puis principal (points 7–13), bit 0 = gauche, bit 7 ignoré | très haute (MAME `dhgr_update` ; vérifiée) |
| Couleurs | 560 points ; 4 points consécutifs alignés forment un point logique de 16 couleurs ; motif du point logique `x` = couleur tournée d'un bit vers la droite (`rotr4`), bit `k` = point `4x + k` (phase 80 colonnes de MAME) | haute (algorithme de MAME, test `dhgr_patterns_give_their_colour`) ; franges aux transitions |
| Affichage MAME | même algorithme « pixel-run » que la haute résolution, sur le mot de 14 bits auxiliaire + principal, phase décalée d'un point | haute (vérifiée) |
| Accès | `80STORE` + `HIRES` + `PAGE2` : la page haute résolution bascule vers la mémoire auxiliaire ; `$C00D` 80 colonnes, `$C05E` AN3 coupé, `$C057` haute résolution | très haute (vérifiée) |

Sources : *Apple IIe Technical Reference Manual* (Apple, 1985) ; note
technique *Apple IIe #3, Double High-Resolution Graphics* (Apple, 1984) ;
code de MAME 0.264 (`apple2video.cpp`), lu le 2026-11-26.

Décision : mode `apple2e/sw-dhgr` (140×192 points logiques, palette fixe
des 16 couleurs, largeur et position multiples de 7 points logiques, soit
2 colonnes, colonne paire) ; exporteurs `a2-dhgr` (par ligne : masques et
données auxiliaires, puis principaux ; bit 7 toujours conservé) et `a2-asm`
(routine `a2_dhgr_draw`, ADR-044). L'éditeur dessine en couleurs idéales ;
l'**aperçu NTSC** de la vue montre les franges (`ntsc_render_dhgr_row`).

Vérification : `sprite-verify apple2` (MAME 0.264, `apple2e`) : sprite
14×16 des 16 couleurs avec points transparents, trois positions, fond
`$D5`/`$2A` ; capture 560×192 comparée au modèle rendu par l'algorithme de
MAME : **0 colonne différente** (2026-11-26). Mesure complémentaire : 159
des 576 points opaques s'affichent dans la couleur de l'éditeur (sprite à
bandes de 2 points, presque tout en transitions). Tests :
`native::apple2::tests::dhgr_reference_vectors`,
`profiles::apple2::tests::dhgr_patterns_give_their_colour`,
`export::tests::a2_dhgr_roundtrip_and_example_assembles`.

### [oric-hires] Oric-1 / Atmos — sprites logiciels HIRES (jalon 4)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Écran HIRES | `$A000`–`$BF3F`, 200 lignes × 40 octets, 240×200 pixels, 6 pixels par octet ; 3 lignes de texte en `$BF68`–`$BFDF` | haute (ULA d'Oricutron, ROM, manuel) |
| Attribut / donnée | attribut si et seulement si les bits 6 et 5 sont à 0 ; sinon donnée : bits 5–0, **bit 5 = pixel de gauche**, 1 = encre, 0 = papier | haute (vérifiée) |
| Attributs | 0–7 encre, 16–23 papier, 8–15 jeux de caractères/double hauteur/clignotement, 24–31 mode vidéo (persistant ; `$1E` = HIRES 50 Hz) ; la cellule d'un attribut s'affiche en couleur de papier (nouvelle couleur s'il s'agit d'un papier) | haute (encre, papier vérifiés) ; moyenne (clignotement en HIRES : Oricutron seul) |
| Inversion | bit 7 : la seule cellule s'affiche avec encre et papier `7 − c` | haute (manuel, Oricutron) |
| Début de ligne | encre 7, papier 0 (le mode vidéo n'est pas réinitialisé) | haute (vérifiée) |
| Passage en HIRES | écrire `$1E` en `$BFDF` (dernier octet lu par l'ULA à chaque trame), après avoir rempli `$A000`–`$BF3F` et les 3 lignes de texte | haute (ROM `$F920`, vérifié) |
| Cassette `.tap` | `$16`×4, `$24`, `00 00`, type (`$80` code), démarrage auto (non nul, `$C7` par convention), dernière adresse **incluse** (poids fort d'abord), adresse de départ, `00`, nom terminé par `00`, données | haute (ROM, cc65, Oricutron, vérifié) |
| Palette | 8 couleurs à composantes pures (Oricutron) | haute |

Sources : manuel de l'Oric Atmos
<https://www.defence-force.org/computing/oric/library/lib_manual_oric/files/manual_atmos.pdf>,
Defence-Force « Oric coding part 7 »
<https://www.defence-force.org/computing/oric/coding/part_7/index.htm>, ROM
Atmos 1.1b désassemblée (`$EC33`, `$F920`, `$F024`, `$E8DB`), code d'Oricutron
(`ula.c`, `tape.c`, `main.c`, `render_sw.c`) <https://github.com/pete-gordon/oricutron>,
en-tête cassette de cc65 (`tapehdr.s`).

**Correction du manuel de l'Atmos** (p. 84) : il attribue le pixel de gauche
au bit 0 ; la ROM (`$20 >> (x mod 6)`), Oricutron et la vérification
montrent que c'est le **bit 5**.

Décision : mode `oric/sw-hires` : sprite à deux couleurs logiques (papier 0,
encre 1) avec masque, largeur multiple de 6, position par cellules ; les
couleurs réelles viennent des attributs de la ligne, que le programme gère
(chaque attribut coûte une cellule). Le bit 6 des octets exportés est
toujours à 1 et le masque conserve le bit d'inversion de l'écran.

### [pc-vga] PC MCGA / VGA — mode 13h (jalon 5)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Mode 13h | BIOS `INT 10h`, `AX = 0013h` ; 320×200, 256 couleurs, un octet par pixel, mémoire linéaire en `A000:0000` (`320 × y + x`) | haute (vérifiée dans DOSBox) |
| DAC | 256 registres de 3 × 6 bits (262 144 couleurs) ; index de départ sur le port `3C8h`, puis R, V, B (0–63) sur `3C9h`, index auto-incrémenté | haute (vérifiée) |
| Format exporté | par pixel : masque (`$FF` transparent, `$00` opaque) puis couleur ; `écran = (écran AND masque) OR couleur` | décision de format |
| Rapport des pixels | 320×200 sur écran 4:3 : pixels 5:6, approchés carrés dans l'éditeur | haute (connu), approximation documentée |

Sources : documentation BIOS `INT 10h` et registres VGA (Ralf Brown's Interrupt
List, FreeVGA <http://www.osdever.net/FreeVGA/vga/colorreg.htm>), non relues
pendant cette passe ; règles confirmées par l'exécution dans DOSBox 0.74-3.
**Correction du cahier** déjà consignée : 262 144 couleurs, pas 16 millions.

Décision : mode `pc-vga/sw-mode13h` ; routine x86 16 bits en syntaxe AT&T
pour vasm `vasmx86_std` (seul assembleur x86 disponible ici). VGA 12h
(640×480, 16 couleurs, 4 plans) et mode X restent prévus.

### [pc-cga] PC CGA — 160×100 en 16 couleurs et 320×200 en 4 couleurs (ajout de l'utilisateur, 2026-12-08, ADR-068)

Demande de l'utilisateur (2026-12-08) : « le mode CGA du PC : soit en
160x100 avec une palette de 16 couleurs, soit en 320x200 en 4 couleurs en
choisissant parmi les trois palettes prédéfinies ». Machine `pc-cga`,
modes `sw-160x100` et `sw-320x200`.

| Point | Valeur retenue | Confiance |
|---|---|---|
| Couleurs | signal numérique RGBI, 16 couleurs ; code `I R V B` (bit 3 intensité, 2 rouge, 1 vert, 0 bleu) ; composantes 0 ou AAh, + 55h avec l'intensité | haute (Seasip, Wikipedia ; vérifiée dans DOSBox) |
| Marron | le code 6 (rouge + vert, sans intensité) serait un jaune foncé ; le moniteur IBM 5153 et la plupart des moniteurs RGBI réduisent le vert. Valeur retenue `#AA5500` (vert divisé par deux), celle que DOSBox affiche (170, 85, 0) | **désaccord** : Wikipedia donne `#AA5500` dans sa table mais écrit que le 5153 réduit le vert « d'environ un tiers » et que c'est le 5154 qui le divise par deux ; on suit DOSBox |
| 160×100 | mode texte 80×25 (mode BIOS 3) modifié : 6845 à 2 lignes par rangée (R9 = 1), 128 rangées au total (R4 = 7Fh, + R5 = 6 lignes : 262 lignes comme le 80×25), 100 affichées (R6 = 64h), synchronisation verticale en rangée 112 (R7 = 70h), curseur masqué (R10 = 20h) ; registre de mode `3D8h` = 01h pendant la reprogrammation puis 09h (80 colonnes, vidéo active, **clignotement coupé**, bit 5 à 0) pour que le quartet haut de l'attribut donne 16 couleurs de fond ; caractère `DEh` (moitié droite pleine) dans chaque cellule | haute (Seasip, Wikipedia, `cgax16demo` ; vérifiée dans DOSBox) |
| Paire de pixels | cellule = pixel gauche (fond, quartet haut de l'attribut) + pixel droit (encre, quartet bas) : **aucune contrainte** entre les deux, les deux quartets sont indépendants et les 256 combinaisons sont affichables (deux couleurs égales comprises) | haute (vérifiée dans DOSBox : sprite à 16 couleurs, 0 écart) |
| Mémoire 160×100 | `B800:0000`, 160 octets par rangée ; caractère en `160y + 2c`, attribut en `160y + 2c + 1` | haute (vérifiée) |
| Neige | la carte IBM CGA d'origine n'a qu'un accès à sa mémoire : en texte 80 colonnes, un accès du processeur pendant l'affichage produit de la « neige » ; ni les modes graphiques, ni le texte 40 colonnes, ni la plupart des clones, ni l'EGA/VGA ne la produisent. Parade du BIOS : n'accéder à la mémoire que pendant les retours (bit 0 de `3DAh` à 1 : accès sans perturbation ; bit 3 : retour vertical) | haute (Seasip, Wikipedia) ; **non vérifiable** dans DOSBox, qui n'émule pas la neige |
| Routine 160×100 | chaque lecture et chaque écriture attend le **début** d'une période où le bit 0 de `3DAh` vaut 1 (attente de 0 puis de 1), interruptions masquées de cette détection à la fin de l'accès ; une cellule transparente n'est pas touchée, une cellule opaque est écrite sans lecture. Coût : au plus une ligne (≈ 64 µs) par accès | décision ; exécution vérifiée dans DOSBox, efficacité contre la neige non vérifiée sur matériel |
| 320×200 | modes BIOS 4 et 5 ; valeur de pixel 0 = couleur de **fond** (bits 0–3 de `3D9h`, une des 16, aussi couleur de la bordure) ; valeurs 1–3 : palette 0 = vert, rouge, marron (2, 4, 6) ; palette 1 = cyan, magenta, gris clair (3, 5, 7) — bit 5 de `3D9h` ; palette du mode 5 = cyan, rouge, gris clair (3, 4, 7) — bit 2 de `3D8h` (salve de couleur coupée), qui l'emporte sur le bit 5 ; bit 4 de `3D9h` : variante intense de chacune (10, 12, 14 / 11, 13, 15 / 11, 12, 15), pour tout l'écran | haute (Seasip, Wikipedia ; les six jeux vérifiés dans DOSBox) |
| Palette du mode 5 | non documentée par IBM ; « tous les modèles CGA ultérieurs d'IBM ne la gèrent pas » (Seasip) ; sur moniteur composite, le mode 5 donne des gris | moyenne (deux sources secondaires concordantes) ; affichage vérifié dans DOSBox seulement |
| Mémoire 320×200 | `B800:0000`, 80 octets par ligne, **entrelacée** : ligne `y` en `2000h × (y AND 1) + 80 × (y >> 1)` ; 4 pixels par octet, 2 bits par pixel, **pixel de gauche dans les bits 7–6** | haute (Seasip, Wikipedia ; vérifiée) |
| Rapport des pixels | 5:6 (largeur:hauteur) en 160×100 comme en 320×200 (Wikipedia : « 1:1.2 ») ; profil `PixelAspect { 5, 6 }` | haute |
| Transparence | aucun sprite matériel : masque logiciel 1 bit. La valeur 0 est la couleur de fond, **pas** une transparence | décision (règle du dépôt) |

Formats exportés (décision, voir `sprite_formats::native::cga`) :
`cga-linear` écrit par cellule (160×100, `.cgt`) ou par octet d'écran
(320×200, `.cgs`) un octet de masque puis un octet de donnée, et, en
320×200, un fichier `.pal` de deux octets : mode BIOS (4 ou 5) puis valeur
de `3D9h`. `cga-asm` fournit les routines `cga_text_draw_masked` et
`cga_draw_masked` (8086, vasm `vasmx86_std`, AT&T) et un programme `.COM`
d'exemple. Positionnement à la cellule (2 pixels) en 160×100, à l'octet
(4 pixels) en 320×200.

Sources : John Elliott, « Colour Graphics Adapter: Notes »
<https://www.seasip.info/VintagePC/cga.html> (registres `3D8h`, `3D9h`,
`3DAh`, mémoire, neige, 160×100) ; Wikipedia, « Color Graphics Adapter »
<https://en.wikipedia.org/wiki/Color_Graphics_Adapter> (couleurs, marron,
palettes, rapport des pixels, neige, entrelacement) ; programme
`cgax16demo` <https://github.com/drwonky/cgax16demo> (`CGA16DMO.CPP` :
valeurs du 6845 et du registre de mode du 160×100) ; IBM *Color/Graphics
Monitor Adapter* (Technical Reference, 1981), non relu pendant cette passe.
Vérification : `sprite-verify cga` (DOSBox 0.74-3, `machine=cga`).

**Écarts entre la demande et le matériel** : (1) le 320×200 n'a pas
« trois palettes » mais **six jeux de couleurs** (trois palettes, chacune
avec ou sans intensité), plus la couleur de fond libre ; (2) la troisième
palette (mode 5) n'est pas documentée par IBM et manque sur certaines cartes
IBM ultérieures ; (3) le 160×100 n'est pas un mode graphique du BIOS : il
faut reprogrammer le 6845, et la carte IBM d'origine y produit de la neige.

### [pc-ega] PC EGA — modes 0Dh (320×200, 16 couleurs) et 10h (640×350, 16 parmi 64) (ajout de l'utilisateur, 2026-12-08, ADR-069)

Demande de l'utilisateur (2026-12-08) : EGA en 320×200 « 16 couleurs fixes
(compatibles CGA) » et en 640×350 « 16 couleurs parmi 64 ». Machine
`pc-ega`, modes `sw-mode0dh` et `sw-mode10h`.

| Point | Valeur retenue | Confiance |
|---|---|---|
| Mémoire | quatre plans de bits (« maps » C0 à C3) à la **même adresse** `A000:0000` ; `L` octets par ligne et par plan (`L` = 40 en 0Dh, 80 en 10h), lignes consécutives sans entrelacement ; octet du pixel `(x, y)` en `L × y + x / 8` ; **pixel de gauche dans le bit 7** ; valeur du pixel `C3 C2 C1 C0` (plan 0 = bit de poids faible), index d'un des 16 registres de palette | haute (TR IBM ; vérifiée dans DOSBox) |
| Écriture | registre *Map Mask* du séquenceur (port `3C4h` index 2, données `3C5h`, bits 0–3) : plans modifiés par une écriture du processeur ; en mode d'écriture 0 avec *Bit Mask* (`3CEh` index 8) = FFh et *Enable Set/Reset* (`3CEh` index 1) = 0, l'octet écrit va tel quel dans chaque plan sélectionné (état laissé par le BIOS après un changement de mode) | haute (TR IBM ; vérifiée) |
| Lecture | registre *Read Map Select* du contrôleur graphique (`3CEh` index 4, bits 0–1) : plan renvoyé par une lecture en mode de lecture 0 | haute (TR IBM ; vérifiée) |
| Routine masquée | pour chaque plan `p` : *Map Mask* = `1 << p`, *Read Map Select* = `p`, puis `plan = (plan AND masque) OR donnée` ; *Map Mask* = 0Fh et *Read Map Select* = 0 en sortie. `OUTW` vers `3C4h`/`3CEh` écrit l'index puis la donnée (bus 8 bits : deux écritures) | décision ; vérifiée dans DOSBox |
| Registres de palette | 16 registres du contrôleur d'attributs (`3C0h`, index 00h–0Fh), 6 bits `r g b R G B` : bit 0 bleu, 1 vert, 2 rouge (primaires, AAh), bit 3 bleu secondaire, 4 vert secondaire / intensité, 5 rouge secondaire (55h) ; composante = AAh × primaire + 55h × secondaire. Chargement : `INT 10h`, `AX = 1002h`, `ES:DX` = table de 17 octets (16 registres + bordure) | haute (TR IBM : formats des registres, broches 2–7 du connecteur, listing du BIOS) |
| 0Dh : couleurs | balayage 200 lignes (15,75 kHz) : le moniteur 5154 en mode « fréquence télévision » affiche « 16 couleurs au maximum », « identique en couleur et en résolution à l'IBM Color Display » ; le 5153 n'a que R, V, B et l'intensité (broche 6, vert secondaire). Couleur affichée par un registre de valeur `v` : code RGBI `(v AND 7) + 8 × bit 4 de v` ; **les bits 3 et 5 sont ignorés**. Les registres permettent donc de **remapper** les 16 index parmi les 16 couleurs RGBI, **jamais davantage** | haute (TR IBM, tableau du moniteur et connecteur ; Wikipedia « standard EGA monitors do not support use of the extended color palette in 200-line modes ») ; règle **vérifiée dans DOSBox** (16 registres dont 11 changent de couleur selon la règle, p. ex. 28h : magenta foncé en 64 couleurs, noir en 200 lignes ; 10h : vert foncé, gris foncé ; 0 écart avec la règle) |
| 0Dh : palette du BIOS | registres 00h–07h puis 10h–17h : index = code RGBI (marron = code 6, `#AA5500` comme pour `pc-cga`) | haute (listing du BIOS ; vérifiée) |
| 10h : couleurs | balayage 350 lignes (21,85 kHz), moniteur 5154 : 16 registres **libres parmi 64**. Palette du BIOS : 00h 01h 02h 03h 04h 05h 14h 07h 38h 39h 3Ah 3Bh 3Ch 3Dh 3Eh 3Fh (les 16 couleurs CGA, marron = 14h) | haute (TR IBM ; vérifiée avec la palette du BIOS et une palette quelconque) |
| 10h : mémoire | 640 × 350 / 8 = 28 000 octets par plan : 16 couleurs exigent **128 Ko** (carte de base 64 Ko + *Graphics Memory Expansion Card*). Avec 64 Ko, les plans sont chaînés deux à deux (0+1, 2+3) : **4 couleurs** seulement ; table *Color Mapping* du TR : attributs 0, 1, 4, 5 → noir, bleu, rouge, blanc (« les couleurs 0, 1, 4 et 7 sont identiques quelle que soit la mémoire ») | haute (TR IBM) ; cas 64 Ko **non proposé** et non vérifié (DOSBox émule 256 Ko) |
| Rapport des pixels | 0Dh : 5:6 comme le 320×200 CGA ; 10h : 640×350 sur un écran 4:3 donne des pixels de 1:1,37 (largeur:hauteur), approchés par **3:4** (1:1,33) car l'éditeur agrandit les pixels par multiples entiers | haute (calcul) ; approximation consignée |
| Transparence | aucun sprite matériel : masque logiciel 1 bit ; la valeur 0 est une couleur | décision (règle du dépôt) |

Formats exportés (décision, voir `sprite_formats::native::ega`) :
`ega-planar` écrit pour chaque octet d'écran cinq octets (masque, plans 0 à
3) dans un fichier `.egs`, et en 10h un fichier `.pal` de 16 octets (valeurs
des registres pour `INT 10h AX=1002h`) ; `ega-asm` fournit la routine
`ega_draw_masked` (8086, vasm `vasmx86_std`, AT&T) et un programme `.COM`
d'exemple (omis si la frame dépasse 60 000 octets). Positionnement à
l'octet (8 pixels), sans découpage aux bords.

Sources : IBM, *Enhanced Graphics Adapter*, Technical Reference, 2 août
1984 (copie : <https://www.minuszerodegrees.net/oa/OA%20-%20IBM%20Enhanced%20Graphics%20Adapter.pdf> :
tableau de l'Enhanced Color Display p. 5–6, *Color Mapping* p. 10,
*Map Mask* p. 20, *Read Map Select* p. 50, registres de palette p. 57,
connecteur p. 83 — numéros de l'index du document —, listing du BIOS
`INT 10h AH = 10h`) ; Wikipedia,
« Enhanced Graphics Adapter » <https://en.wikipedia.org/wiki/Enhanced_Graphics_Adapter>
(200 lignes, 64 couleurs, 64 Ko). Vérification : `sprite-verify ega`
(DOSBox 0.74-3, `machine=ega`).

**Écarts entre la demande et le matériel** : (1) en 0Dh, les couleurs ne
sont pas strictement « fixes » : les 16 registres de palette existent et
peuvent permuter les 16 couleurs RGBI (sans en ajouter) ; l'éditeur garde la
palette du BIOS, fixe (ADR-069) ; (2) le 10h en 16 couleurs exige 128 Ko de
mémoire vidéo : une carte EGA de base (64 Ko) n'en affiche que 4 ; (3) les
pixels du 10h ne sont pas carrés (1:1,37), affichés en 3:4.

### [gw-basic] PC CGA et EGA — programmes GW-BASIC 3.23 (demande de l'utilisateur, 2026-12-08, ADR-070)

Exporteur `pc-gwbasic` (modes `pc-cga/sw-160x100`, `pc-cga/sw-320x200`,
`pc-ega/sw-mode0dh`, `pc-ega/sw-mode10h`). Interpréteur : `GWBASIC.EXE`
3.23 (80 608 octets) de la disquette 160 Ko fournie par l'utilisateur
(`~/Emulations/PC/Microsoft GW-Basic 3.23 (5.25)/disk1.img`, FAT12), lu en
place ; il n'est jamais copié dans le dépôt (copie temporaire sous
`target/verify/gwbasic/…/c`, effacée après chaque lancement). Toutes les
règles ci-dessous ont été **relevées dans DOSBox 0.74-3** (machines `cga`
et `ega`) par des programmes sondes lancés par `sprite-verify gwbasic`
(variable `GWBASIC_PROBE`), résultats écrits dans un fichier par le
programme ou lus sur la capture ; le manuel de Microsoft
([gw-basic-manual]) donne la syntaxe des instructions.

| Point | Valeur retenue | Confiance |
|---|---|---|
| Format du fichier | texte ASCII, fins de ligne CR LF, lignes numérotées ; une ligne de **255** caractères (numéro compris, CR LF exclus) se charge, une ligne de 256 provoque « Line buffer overflow » et le programme n'est pas lancé | haute (sondes à 200, 250, 253, 254, 255, 256, 257 et 300 caractères) |
| Format tokenisé | non produit : le texte ASCII se charge directement (`GWBASIC PROG.BAS`, `LOAD`, `RUN`) ; le format tokenisé (et sa forme protégée, chiffrée) n'apporte rien ici et n'a pas été relevé | décision |
| Mémoire | `FRE(0)` = 60 206 octets avec un programme d'une ligne de 127 caractères ; un tableau entier de 1 000 éléments en prend 2 009 | haute (sonde) |
| `GET` / `PUT` | **nom de tableau seul** : `PUT (X,Y),A%(K)` et `GET (…)-(…),A%(10)` sont des erreurs de syntaxe (code 2) ; chaque image a donc ses propres tableaux et l'affichage choisit sa ligne par `ON … GOSUB` | haute (sonde) |
| Tableaux de `GET`, `SCREEN 1` | mot 0 = largeur **en bits** (2 par pixel), mot 1 = hauteur, puis `⌈2·l / 8⌉` octets par ligne, lignes sans bourrage, pixel de gauche dans les bits 7-6 (rectangle 10×5 de couleur 1 : `20 5 21845 21840 20565 21845`) | haute (sonde ; vecteur du test `put_images_match_gw_basic_get`) |
| Tableaux de `GET`, `SCREEN 7` et `9` | mot 0 = largeur **en pixels**, mot 1 = hauteur, puis pour chaque ligne les octets du plan 0, 1, 2 et 3 (`⌈l / 8⌉` chacun) ; même résultat dans les deux modes | haute (sonde, 10×3 avec trois couleurs ; même vecteur) |
| Affichage masqué | `PUT (X,Y),M,AND` (masque : 1 = garder l'écran) puis `PUT (X,Y),D,OR`, au pixel, sur toutes les abscisses essayées (impaires, non multiples de 4 ou de 8) ; fond sauvé par `GET`, restauré par `PUT …,PSET` | haute (`sprite-verify gwbasic`, 0 pixel différent) |
| Ordre des tableaux à deux dimensions | premier indice le plus rapide (`B%(1,0)` à l'octet 2, `B%(0,1)` à l'octet 6 de `DIM B%(2,3)`) ; sans usage, `PUT` n'acceptant pas d'indice | haute (sonde) |
| `VAL("&H…")` | entier signé de 16 bits : `&HFFFF` = −1, `&H8000` = −32 768 ; un mot hexadécimal se range directement dans un entier | haute (sonde) |
| `SCREEN 1` | `SCREEN 1,0` : mode BIOS 4 (`3D8h` = 2Ah) ; `SCREEN 1,1` : mode BIOS 5 (`3D8h` = 2Eh, jeu cyan, rouge, gris clair) ; `SCREEN 1` sans second paramètre garde le réglage précédent (mode 5 après un `SCREEN 0` en couleur) : l'export écrit toujours les deux | haute (sonde, octets `0040:0049` et `0040:0065`) |
| `COLOR fond,palette` (`SCREEN 1`) | passe par le BIOS : `3D9h` = fond (0–15) + 32 × (palette AND 1) ; **le bit d'intensité (bit 4) est remis à 0** (`COLOR 9,1` → 29h ; `COLOR 17,1` → 21h). Un jeu intense s'obtient ensuite par `OUT &H3D9,valeur` | haute (sonde, octet `0040:0066` ; captures des six jeux) |
| `SCREEN 7`, `SCREEN 9` | acceptés avec `machine=ega` (modes BIOS 0Dh et 10h) ; refusés avec `machine=cga` (« Illegal function call », code 5), comme `SCREEN 8` ; `SCREEN 3` refusé partout | haute (sonde) |
| `PALETTE` | `SCREEN 9` : couleur 0 à 63 (64 refusé) ; `SCREEN 7` : 0 à 15 (16, 20 et 63 refusés) ; `PALETTE` sans argument rend la palette par défaut, qui est celle du BIOS en `SCREEN 7` (16 couleurs RGBI dans l'ordre) | haute (sonde ; cas `0dh`) |
| 160×100 : CRTC | GW-BASIC **ne reprogramme pas** le 6845 par `CLS`, `PRINT`, ni au retour à l'invite (`END`) ; mais ces opérations écrivent caractères et attributs dans les 4 000 premiers octets (rangées 0 à 24 du 160×100) : `CLS` les vide, l'invite « Ok » et les messages s'y affichent ; `KEY ON` y écrirait la ligne des touches | haute (captures) |
| 160×100 : sortie | `SCREEN 0:WIDTH 80` ne refait **pas** le mode si l'écran est déjà en 80 colonnes (le 160×100 reste) ; `WIDTH 40:WIDTH 80` le refait | haute (captures) |

Programme produit (décision, `sprite_formats::basic::gwbasic`) : DATA au
format commun (somme par ligne), une ligne nouvelle par tableau ; en mode
graphique, tableaux `M<k>`/`D<k>` par image et `G<t>` par tampon ; en
160×100, tableau `P` d'un mot par cellule (masque, attribut), registres du
6845 de `cga-asm` (`CRTC_160X100`), cellules `DEh` par `POKE`, puis
lecture-masque-écriture des attributs. Refus si le texte du programme plus
les tableaux (11 octets d'en-tête par tableau) plus 4 096 octets de marge
dépassent 60 200 octets ; le plus grand programme accepté s'exécute
(cas `memoire` : 40 394 caractères, 22 frames de 40×30, `FRE(0)` = 2 869
octets à la fin malgré 4 091 caractères de lignes de vérification
ajoutées).

Sources : Microsoft, *GW-BASIC Reference Manual* (1984, édition OEM
Mindset, réf. 100213-001 ; copie bitsavers :
<https://bitsavers.org/pdf/mindset/100213-001_GW-BASIC_Reference_Manual_1984.pdf>),
syntaxe des instructions `GET`, `PUT` (p. 6-197 : verbes `PSET`, `PRESET`,
`AND`, `OR`, `XOR`), `SCREEN`, `COLOR`, `WIDTH`, `DEF SEG`, `PEEK`, `POKE`,
`OUT` ([gw-basic-manual]) ; cette édition est antérieure à la 3.23 et ne
décrit ni `SCREEN 7`/`9` ni `PALETTE` : leur comportement en 3.23 est
**seulement** celui relevé dans l'émulateur. Registres de la CGA et de
l'EGA : [pc-cga] et [pc-ega]. Vérification : `sprite-verify gwbasic`
(DOSBox 0.74-3, GW-BASIC 3.23).

**Écarts entre la demande et l'interpréteur** : (1) `PUT` sans indice de
tableau oblige à un tableau par image et à un choix par `ON … GOSUB`
(l'indice était envisagé) ; (2) le mode 5 s'obtient par `SCREEN 1,1`, sans
`OUT &H3D8` ; l'intensité, que `COLOR` efface, par `OUT &H3D9` ; (3) pas de
format tokenisé ; (4) en 160×100, l'écran doit être rempli de cellules
`DEh` (8 000 `POKE`, plusieurs secondes sur un PC d'origine, non mesuré) et
`PRINT`, `CLS`, `LOCATE`, `INPUT`, l'invite et les messages d'erreur le
dégradent ; (5) la neige de la carte IBM en 80 colonnes n'est pas évitée
pendant les `POKE` (la synchronisation par `WAIT &H3DA` serait inefficace :
un `POKE` interprété dure bien plus qu'un retour horizontal) ; DOSBox ne
l'émule pas ; (6) `SCREEN 9` avec une carte de 64 Ko (4 couleurs) n'est ni
proposé ni vérifié.

### [tandy-1000] Tandy 1000 SL/TL/RL — Video II 640×200 en 16 couleurs (demande de l'utilisateur, 2026-12-08, ADR-071)

Demande de l'utilisateur (2026-12-08) : mode « Tandy Video II / ETGA »
640×200 en 16 couleurs des Tandy 1000 SL/TL/RL, machine distincte, sans les
autres modes Tandy. Machine `tandy-1000`, mode `sw-640x200`.

**Nature des sources.** Le mode n'est **pas documenté** par Tandy : le
*Tandy 1000 SL Technical Reference Manual* décrit le circuit vidéo (U26,
« 6845-equivalent design », 128 Ko de DRAM partagés « 64K X 16 », palette de
16 registres remappables) mais pas ce mode, et le BIOS des SL/TL/RL
n'accepte que les modes 00h à 0Ah (le tutoriel de classicdosgames le
signale et fournit le pilote résident `TANDY11`, obtenu par rétro-ingénierie
d'un programme qui utilisait le mode). Les règles ci-dessous viennent de
l'émulateur **86Box** (`src/video/vid_tandy1k.c`, machine `tandy1000sl2`,
lu le 2026-12-08) et du projet **oemdisplay-tandy** (pilote Windows 3.0
`TNDYV2.DRV`, documentation `docs/TGA2.MD`), qui a exécuté sa séquence dans
86Box 6.0 avec les **ROM d'un SL/2** (128 000 pixels sur 128 000 exacts ;
aucun essai sur matériel). Aucune mesure sur un SL/TL/RL réel n'est connue :
**confiance moyenne** pour tout le tableau.

| Point | Valeur retenue | Confiance |
|---|---|---|
| Mise en route | mode BIOS 0Ah (640×200, 4 couleurs ; `3D8h` = 3Bh chez DOSBox-X : bits 0 « haute définition » et 4 « 640 points ») ; registres de palette `10h`–`1Fh` ; bordure (registre 2 du Video Array) à 0 ; 6845 : R4 = FFh, R5 = 06h, R6 = C8h, R7 = E0h, R9 = 00h, R12 = R13 = 0 (une ligne de balayage par rangée, 200 rangées affichées sur 256 + 6 lignes : registres de 8 bits, que le circuit du SL possède selon 86Box, masque `crtcmask_sl`) ; registre 5 du Video Array = 1 (index en `3DAh`, valeur en `3DEh`). Arrêt : registre 5 = 0 puis mode BIOS | moyenne (séquence de `TNDYV2.DRV`, essayée dans 86Box avec les ROM du SL/2) |
| Registre 3 (*mode control 2*) | l'éditeur écrit en plus **14h** (bit 4 = 16 couleurs, bit 2 = bordure ; le BIOS de DOSBox-X écrit 0Ch en mode 0Ah, valeur du BIOS du SL non relevée). Dans 86Box, le registre 5 à 1 l'emporte sur le registre 3 (écriture sans effet) ; dans DOSBox-X, sans cette écriture, l'image reste décodée en 4 couleurs (sonde du 2026-12-08). Effet sur un vrai SL/TL/RL : **inconnu** | basse (hypothèse, ADR-071) |
| Mémoire | fenêtre processeur `A000:0000`, 64 Ko ; 320 octets par ligne, lignes consécutives **sans entrelacement** ; octet du pixel `(x, y)` en `320 × y + x / 2` ; **pixel de gauche dans le quartet haut** ; 64 000 octets | moyenne (86Box : `vram[(memaddr << 1) & 0xFFFF]`, quartets 12–15 d'abord ; `TNDYV2.DRV` : « linear 320-byte rows at A000h, high nibble = left pixel ») ; vérifiée dans DOSBox-X |
| Adresse physique | la fenêtre montre les 64 Ko du haut de la RAM : `90000h`–`9FFFFh` sur une machine de 640 Ko, dont le BIOS annonce 624 Ko ; `90000h`–`9BFFFh` (48 Ko) est de la **mémoire DOS ordinaire** (le pilote réserve ce bloc par un programme résident). 86Box : `vram = ram[((3DFh & 04h) << 14) + base]`, base = haut des 128 Ko vidéo ; après le mode 0Ah, le bit 2 de `3DFh` (pages 4 à 7 de 16 Ko) est attendu à 1, valeur du BIOS non relevée | moyenne (relevé de `T2PROBE` dans 86Box : paragraphes marqués retrouvés derrière la fenêtre) |
| Couleurs | valeur du pixel `v` → registre de palette `10h + v` → code RGBI `I R V B` : 16 registres **remappables parmi les 16 couleurs RGBI** (aucune couleur supplémentaire) ; le registre 1 (masque de palette) n'intervient pas dans 86Box | haute (manuel du SL : « The Palette allows the 16 colors to be remapped in any desired organization », 1:1 par défaut) ; application au mode : moyenne (86Box, `TNDYV2.DRV`) ; vérifiée dans DOSBox-X avec une palette permutée |
| Couleur 6 | marron `#AA5500`, comme `pc-cga` (moniteurs Tandy CM-5/CM-11 non mesurés) | moyenne |
| Rapport des pixels | 640 points sur 200 lignes en 4:3 : 5:12, affichés **1:2** (multiplicateurs entiers de l'éditeur) | haute (calcul) ; approximation consignée |
| Mémoire requise | 640 Ko de mémoire vive (page en `90000h`) et BIOS à 624 Ko ; la page bouge avec la taille mémoire, d'où les contrôles du programme d'exemple | moyenne |
| Détection | `FFFF:000E` = FFh et `FC00:0000` = 21h : signature des Tandy 1000, qui **ne distingue pas** un SL/TL/RL d'un EX/HX (sans Video II) ; l'identification `INT 15h AH = C0h` est une piste sans relevé sur matériel | haute (signature) ; distinction : non résolue |
| Transparence | aucun sprite matériel : masque logiciel 1 bit ; la valeur 0 est une couleur | décision (règle du dépôt) |

Formats exportés (décision, voir `sprite_formats::native::tandy`) :
`tandy-linear` écrit pour chaque octet d'écran deux octets (masque par
quartet, donnée) dans un fichier `.tdy`, et un fichier `.pal` de 16 octets
(codes RGBI des registres `10h`–`1Fh`) ; `tandy-asm` fournit la routine
`tandy_draw_masked` (8086, vasm `vasmx86_std`, AT&T) et un programme `.COM`
d'exemple qui met le mode en route lui-même (sans `TANDY11`) après avoir
vérifié, avant toute écriture dans un registre vidéo, la signature Tandy,
la mémoire du BIOS (624 Ko), la fin du bloc du programme (`PSP:0002` ≥
`9C00h`) et son segment (≤ `8000h`, pile comprise sous `90000h`) : la page
Video II appartient alors au programme (le transitoire de `COMMAND.COM`,
écrasé, est rechargé par DOS). Positionnement à l'octet (2 pixels), sans
découpage aux bords ; programme omis au-delà de 60 000 octets de frame.

Sources : Tandy, *Tandy 1000 SL Technical Reference Manual*, section
*Video Controller* (copie manualslib :
<https://www.manualslib.com/manual/1219946/Tandy-1000-Sl.html?page=26>,
pages 26–27) ; 86Box, `src/video/vid_tandy1k.c`
(<https://github.com/86Box/86Box/blob/master/src/video/vid_tandy1k.c>) ;
astrobleem, *oemdisplay-tandy*, `docs/TGA2.MD`
(<https://github.com/astrobleem/oemdisplay-tandy/blob/main/docs/TGA2.MD>) ;
classicdosgames, *Graphics programming tutorial*, chapitre 4 (`TANDY11`,
<https://classicdosgames.com/tutorials/grafix/chapter4.html>) ; DOSBox-X
2024.03.01, `src/hardware/vga_other.cpp` et `vga_draw.cpp` (registre 5,
« hack ») ; MAME, `src/mame/pc/pc_t1t.cpp` (mode absent, liste « TODO »).
Vérification : `sprite-verify tandy` (DOSBox-X 2024.03.01, `machine=tandy`),
voir la portée ci-dessous.

**Vérification obtenue (2026-12-08)** : vecteurs de référence et décodeur
inverse (`native::tandy`), assemblage du programme d'exemple et contrôle de
ses octets (`export::tests::tandy_example_assembles`) ; dans DOSBox-X
2024.03.01, deux cas à **0 pixel différent** (palette identité et palette
permutée) et un cas de refus (machine `cga` : message, mode texte
inchangé). DOSBox-X est un **second modèle** du mode (machine Tandy de la
génération EX/HX, affichage 640×200×16 qualifié de « hack » dans son code),
indépendant de 86Box : il confirme le programme, l'ordre des quartets, le
pas de 320 octets et les registres de palette, **pas** le comportement d'un
SL/TL/RL. MAME ne convient pas : ni la 0.264 ni la version de développement
n'émulent le mode 640×200×16 (il est dans la liste des choses à faire de
`src/mame/pc/tandy1t.cpp`), même avec les ROM. Les ROM du t1000tl, du
t1000sl2 et du t1000rl sont pourtant disponibles (`/home/juvigny/Emulations/PC/ibm5150.zip`,
contrôlées par `mame -rompath /home/juvigny/Emulations/PC -verifyroms t1000tl t1000sl2 t1000rl`
qui répond « good »). 86Box n'est pas installé et les ROM du SL/2 ne
figurent pas dans un jeu MAME exploitable par 86Box. Statut des exports :
**validé par tests**.

**Écarts entre la demande et le matériel** : (1) mode non documenté par
Tandy, règles relevées dans un émulateur ; (2) pas de mode BIOS : il faut
programmer les registres (ou `TANDY11`, non requis par l'export) ; (3) la
page vidéo prend 48 Ko de mémoire DOS ordinaire et suppose 640 Ko ; (4) la
palette est remappable mais limitée aux 16 couleurs RGBI ; (5) le registre 3
écrit par l'éditeur est une hypothèse ; (6) la signature ne distingue pas
un SL/TL/RL d'un EX/HX : sur un EX/HX, le programme d'exemple met le mode
en route sans effet utile (ni dommage connu).

#### Modes 08h et 09h — 160×200 et 320×200 en 16 couleurs (demande de l'utilisateur, 2026-12-08, ADR-072)

Demande complémentaire : ajouter les deux autres modes graphiques Tandy
communs à toute la famille (160×200 et 320×200 en 16 couleurs). Les modes
sont ajoutés à la machine `tandy-1000` sans toucher au 640×200, avec les
libellés `sw-160x200` et `sw-320x200` ; les projets 640×200 existants
restent valides à l'octet près (vérifié par `cmp.py`).

| Point | Valeur retenue | Confiance |
|---|---|---|
| 160×200 (mode 08h) | mode BIOS 08h, deux banques de 8 Ko entrelacées (lignes paires dans la première, impaires dans la seconde), 80 octets par ligne, **pixel de gauche dans le quartet haut**, 16 registres de palette remappables parmi les 16 couleurs RGBI (hérités des 10h–1Fh du Video Array), pixels 5:3 (rapport affiché 2:1 par facteurs entiers) | haute (mode BIOS, Tandy 1000 Tech Ref), vérifié dans DOSBox (`machine=tandy`) |
| 320×200 (mode 09h) | mode BIOS 09h, quatre banques de 8 Ko entrelacées (ligne modulo 4), 160 octets par ligne, mêmes conventions de quartet et de palette ; 32 Ko de mémoire vidéo dont 16 Ko au-dessus du sommet DOS | haute (mode BIOS, Tandy 1000 Tech Ref), vérifié dans DOSBox et DOSBox-X |
| Palette | mêmes 16 registres que le 640×200, chargés par le BIOS au set-mode 08h ou 09h ; l'exporteur les remplace par la palette du projet dans tous les cas (chargement explicite) | haute |
| Transparence | masque logiciel 1 bit ; la valeur 0 est une couleur | décision (règle du dépôt) |
| Positionnement | à l'octet (2 pixels) | décision |

**Vérification obtenue (2026-12-08)** : `sprite-verify tandy` dans
DOSBox 0.74-3 (`machine=tandy`, Tandy 1000 d'origine) : 160×200 et 320×200,
palette identité et palette permutée, **0 pixel différent** dans les quatre
cas ; dans DOSBox-X 2024.03.01 (`machine=tandy`, génération EX/HX) :
320×200 à **0 pixel différent** (deux cas). DOSBox-X affiche un écran
noir sur le mode 08h de sa machine `tandy` (comportement propre aux EX/HX
sans Video Gate Array complet) : ce cas n'est **pas** testé, et c'est
documenté dans la sortie de la cible. Le mode 08h s'appuie donc seulement
sur DOSBox ; le mode 09h est confirmé par deux émulateurs indépendants.
Statut des deux exports pour ces modes : **validé par émulateur**.

**Écarts entre la demande et le matériel** : (1) la demande portait
uniquement sur le 640×200, les 08h/09h ont été proposés et acceptés
ensuite ; (2) le 320×200 à 16 couleurs est spécifique à Tandy et PCjr
(sur une carte CGA d'IBM, le mode 09h est en 4 couleurs intenses) : la
machine `tandy-1000` est donc la seule qui le propose ; (3) DOSBox-X ne
sert qu'à confirmer le 320×200 et le 640×200 ; le 160×200 n'est validé que
par l'émulation d'origine de DOSBox.

### [ted] Commodore Plus/4, C16 et C116 — TED 7360/8360, écran bitmap (demande de l'utilisateur, 2026-12-12, ADR-076)

Demande de l'utilisateur (2026-12-12) : machine `plus4` (« Commodore
Plus/4, C16 et C116 »), sprites **logiciels** seulement, modes `sw-hires`
(bitmap 320×200) et `sw-multicolor` (bitmap 160×200). Le TED n'a aucun
sprite matériel.

**Sources** (lues le 2026-12-12) :

- **VICE 3.7.1**, sources `src/plus4/` : `ted-draw.c` (`_draw_hires_bitmap`,
  `_draw_mc_bitmap`), `ted-color.c` (modèle de couleur), `ted.c`
  (`ted_update_memory_ptrs` : adresses et modes), `ted-mem.c` (registres) ;
  l'émulateur lui-même (`xplus4`) a servi à la vérification ;
- **FPGATED** (cœur TED en Verilog, dépôt C16 de MiSTer, `rtl/ted.v`) :
  second modèle exécutable, indépendant de VICE ;
- **Levente Hársfalvi, « Talking to TED »**, *C= Hacking* n° 12 (mars 1996) :
  registres, couleurs (« 8 intensities for each of the 16 supported
  colors »), modes ;
- **TED 7360R0, fiche préliminaire** (Commodore, publiée sur pagetable.com) :
  brochage et registres ;
- *Commodore Plus/4 Programmer's Reference Guide* : référence générale
  (carte mémoire, BASIC 3.5), sans détail sur le décodage des couleurs du
  bitmap ;
- encyclopédie plus4world (page des registres) : voir le désaccord
  ci-dessous.

| Point | Valeur retenue | Confiance |
|---|---|---|
| Code de couleur | 7 bits `luminance × 16 + teinte` (luminance bits 6–4, teinte bits 3–0) dans `$FF15`–`$FF19` (masqués à `$7F` à l'écriture, bit 7 lu à 1) et dans les matrices | haute (VICE `ted-mem.c`, *C= Hacking* n° 12, FPGATED) |
| Noir | la teinte 0 est noire à **toutes** les luminances : 15 × 8 + 1 = **121 couleurs distinctes** ; l'éditeur n'expose le noir qu'en code `$00` (les codes `$10`…`$70` sont refusés par la validation) | haute (VICE `ted-color.c` : luminance 0 pour la couleur 0 ; *C= Hacking* n° 12) |
| Couleurs d'affichage | **calculées** par le modèle publié dans VICE (`ted-color.c`, travaux de P. Timmermann « Pepto »/colodore et J. Selck) : luminances 32, 48, 64, 80, 120, 144, 192, 256 ; angle et sens PAL par teinte ; saturation 56 ; phase −9,5° ; YUV → RGB BT.601, arrondi, sans gamma ni filtre CRT (`profiles::plus4::model_rgb`) | moyenne (toute palette d'émulateur est une approximation du signal analogique) ; décision : formule plutôt que copie des `.vpl` de VICE (GPL, dépôt sous MIT/Apache-2.0) |
| Mode | `$FF06` bit 5 = BMM (bitmap), bit 6 = ECM (à 0) ; `$FF07` bit 4 = MCM (multicolore) ; mode = `((FF06 & $60) | (FF07 & $10)) >> 4` : 2 = bitmap haute résolution, 3 = bitmap multicolore | haute (VICE `ted.c`, *C= Hacking* n° 12) |
| Bitmap | adresse `($FF12 & $38) << 10` (bits 5–3, pas de 8 Ko) ; `$FF12` bit 2 à 0 pour lire la **RAM** (à 1 : ROM) ; 40 × 25 cellules, 8 octets consécutifs par cellule, octet de la ligne `y` d'une cellule de colonne `c` en `base + 320 × (y / 8) + 8 × c + y mod 8` ; bit 7 = pixel de gauche | haute (VICE `ted.c` : `bitmap_addr`, `video_romsel = $FF12 & 4`) |
| Matrices | luminance (« attributs ») en `($FF14 & $F8) << 8` (pas de 2 Ko), couleur (« vidéo ») en `+ $400` ; un octet par cellule, décalage `40 × ligne + colonne` | haute (VICE `ted.c` : `color_addr`, `screen_addr` = `| $400`) |
| Haute résolution | bit à 1 : teinte = quartet **haut** de l'octet de couleur, luminance = bits **2–0** de l'octet de luminance ; bit à 0 : quartet **bas** et bits **6–4** | haute (VICE `_draw_hires_bitmap` ; FPGATED `pixelcolor = {pixelattr[2:0], pixelchar[7:4]}` ; *C= Hacking* n° 12 concorde) |
| Multicolore | paires de bits, bits 7–6 à gauche : `00` = `$FF15`, `01` = quartet haut + luminance bits 2–0, `10` = quartet bas + luminance bits 6–4, `11` = `$FF16` | haute (VICE `_draw_mc_bitmap` : `c[1] = (vbuf >> 4) + ((cbuf & 7) << 4)`, `c[2] = (vbuf & $0F) + (cbuf & $70)` ; FPGATED identique ; **confirmé par l'émulateur**, voir plus bas) |
| C16 et C116 | 16 Ko de RAM, vus en miroir dans l'espace de 64 Ko (VICE masque l'adresse à `$3FFF`) : le programme d'exemple, ses données, le bitmap (`$2000`) et les matrices (`$0800`/`$0C00`) tiennent sous `$4000` | haute (VICE, `-ramsize 16`) |
| ROM/RAM | `$FF3E`/`$FF3F` (ROM/RAM au-dessus de `$8000`) inutiles : rien n'est placé au-dessus de `$8000` ; `$FF13` bit 0 ne concerne que le processeur | haute (VICE `ted.c`) |
| Transparence | aucun sprite matériel : masque logiciel 1 bit ; aucune couleur n'est transparente (ni la couleur 0, ni le noir) | décision (règle du dépôt) |

**Désaccords consignés.**

1. *C= Hacking* n° 12 attribue au multicolore `01` le quartet **bas** et à
   `10` le quartet **haut**, l'inverse de VICE et de FPGATED. Décision : les
   deux modèles exécutables ; `sprite-verify plus4` l'a confirmé dans VICE
   (cellules à deux couleurs propres de nibbles différents, 0 écart). Aucun
   relevé sur matériel : le risque résiduel est celui d'une erreur commune
   aux deux modèles.
2. La page des registres de plus4world situe la base du bitmap dans `$FF13`
   ; VICE et *C= Hacking* n° 12 la placent dans `$FF12` bits 5–3 (`$FF13`
   porte la base des caractères et la vitesse d'horloge). Décision :
   `$FF12`, confirmée par l'émulateur.

**Formats exportés** (décision, voir `sprite_formats::native::plus4`) :
`plus4-bitmap` (`.p4s`) : par frame, cellules ligne par ligne, 8 octets de
masque puis 8 octets de données par cellule, puis 4 octets d'attributs par
cellule (`lum_and`, `lum_or`, `col_and`, `col_or`) ; `plus4-asm` : routine
`plus4_draw_masked` (6502, vasm `vasm6502_oldstyle`) et `.prg` d'exemple
chargé en `$1001` (`10 SYS4109`). Positionnement à la cellule.

**Vérification en émulateur** (`sprite-verify plus4`, 2026-12-12) :
VICE 3.7.1 (`xplus4`, `-autostartprgmode 1`, `-limitcycles 12000000`,
`-exitscreenshot`, palette du profil passée en `.vpl` généré, filtre
désactivé), ROM fournies par l'utilisateur : archive « [BIOS] Commodore
Plus-4 (Europe) (R3).zip », **noyau PAL 318004-03** (révision -03, pas la
-05 la plus courante), BASIC 318006-01, ROM de fonctions 317053-01 et
317054-01 ; archive lue en place, extraite dans `target/verify/plus4/roms`
et supprimée à la fin de l'exécution (aucune ROM dans le dépôt). Quatre cas,
programme d'exemple de l'export assemblé par vasm : sprite de 3 × 2
cellules (cellules à deux couleurs, une couleur avec trous, transparente,
noir et blanc, registres communs seuls ou mêlés) affiché en (2, 2) et
(7, 4) sur un fond rayé.

| Modèle (`-model`) | Mode | Écran entier contre le modèle | Pixels opaques du sprite |
|---|---|---|---|
| `plus4pal` (64 Ko, ROM de fonctions) | haute résolution 24×16 | 0 écart sur 320×200 | 536 sur 536 |
| `plus4pal` | multicolore 12×16, `$FF15` = `$3E`, `$FF16` = `$57` | 0 écart | 246 sur 246 |
| `c16pal` (`-ramsize 16`) | haute résolution | 0 écart | 536 sur 536 |
| `c16pal` | multicolore | 0 écart | 246 sur 246 |

Statut des exports `plus4-bitmap` et `plus4-asm` : **validé par
émulateur**. Non essayé sur matériel ; C116 non émulé séparément (même TED
et même mémoire que le C16).

### [ted-basic] Commodore Plus/4, C16 et C116 — BASIC 3.5 (`plus4-basic`, demande de l'utilisateur, 2026-12-12, ADR-077)

Demande de l'utilisateur (2026-12-12) : programme BASIC 3.5 affichant les
sprites des deux modes `plus4` sur le Plus/4 et le C16, technique choisie
après vérification dans l'émulateur. Toutes les valeurs ci-dessous ont été
**relevées le 2026-12-12** dans VICE 3.7.1 (`xplus4`, modèles `c16pal` avec
`-ramsize 16` et `plus4pal`), ROM de l'utilisateur (noyau PAL 318004-03,
BASIC **318006-01**, fonctions 317053-01/317054-01), par des programmes de
sonde lancés par `sprite-verify plus4-basic` (variable
`PLUS4_BASIC_PROBE`) qui affichent leurs mesures (`PEEK`, `FRE`, `TI`) à
l'écran ; seconde source pour les mots-clés : l'outil `petcat` de VICE
(`-w3`). Le manuel du BASIC 3.5 n'a pas été relu pendant cette passe : les
règles retenues sont celles que l'émulateur (ROM d'origine) a exécutées.

| Point | Valeur relevée | Confiance |
|---|---|---|
| Mots-clés | 126 mots dans la ROM BASIC 318006-01 (table de `END` à `WHILE`, dernier caractère au bit 7) : jetons `$80`–`$CB` du BASIC V2, puis `$CC` `RGR` … `$FD` `WHILE` ; identiques à `petcat -w3` | haute (ROM lue par `sprite-verify plus4-basic` à chaque exécution ; `petcat` dans les tests) |
| `GRAPHIC 1`/`3` sur le C16 | `$FF12` = `$C8` (bitmap `$2000` en RAM), `$FF14` = `$18` (luminance `$1800`, couleur `$1C00`), `$FF06` = 59 (BMM), `$FF07` = 8 ; début du programme (`$2B/$2C`) inchangé en `$1001` ; fin du BASIC (`$37/$38`) de `$3FF6` (12 277 octets libres) à **`$1800`** : 2 047 octets pour programme, variables, tableaux et chaînes | haute |
| `GRAPHIC 1`/`3` sur le Plus/4 | mêmes registres ; le texte du programme est **déplacé** en `$4001` et le programme en cours continue ; fin du BASIC `$FD00` | haute |
| `GRAPHIC n,1` | efface le bitmap ; chaque cellule reçoit luminance et couleur des couleurs de tracé (`COLOR 1` = `$51`, `COLOR 0` ou `2` = `$26` → luminance `$25`, couleur `$16`, en haute résolution comme en multicolore) | haute (écran entier comparé au modèle dans les cas pilotés) |
| `COLOR n,c,l` | écrit `16 × l + c − 1` (couleur 1–16 = teinte 0–15, luminance 0–7) ; `COLOR 0` → `$FF15`, `COLOR 3` → `$FF16`, `COLOR 4` → `$FF19` (bordure) ; `COLOR 1` et `2` : couleurs de tracé seulement (« bit à 1 » / paire `01`, paire `10`) | haute |
| `SSHAPE`/`GSHAPE` | chaîne = octets de chaque ligne (⌈largeur/8⌉ octets cadrés à gauche), puis 4 octets : largeur (`x2 − x1`, doublée en multicolore) et hauteur − 1 ; `GSHAPE` modes 0 copie, 1 inversion, 2 OU, 3 ET, 4 OU exclusif, exact au pixel, mais **réécrit les attributs** de chaque cellule touchée | haute (relevé ; non retenu, voir ADR-077) |
| Vitesse | 16 cellules masquées par `POKE (PEEK AND m) OR d` (8 octets de bitmap, 2 attributs) : 202 jiffies (≈ 0,2 s par cellule) ; `GSHAPE` + sauvegarde des attributs : ≈ 10 jiffies par cellule | moyenne (mesure `TI`, 60 par seconde) |
| Mémoire | variable simple 7 octets ; tableau 5 + 2 × dimensions octets d'en-tête, 5 octets par nombre ; chaîne : longueur + 2 octets (une chaîne littérale affectée est copiée) | haute |
| `PEEK`/`POKE` | atteignent la RAM au-delà de `$8000` sur le Plus/4 (écrit puis relu en 40 000 et 64 000) | haute |
| Divers | `DEC("0a")` = 10 ; `ASC(CHR$(0))` = 0 ; `"" > ""` faux | haute |

**Désaccord consigné** : aucun avec `inception.md` (qui ne traite pas du
BASIC 3.5).

**Vérification** (`sprite-verify plus4-basic`, 2026-12-12) : programme
exporté, `.bas` tokenisé par l'éditeur, lancé par `-autostart` ; la ligne
`END` saute vers des lignes ajoutées (bande de motif et d'attributs aux
lignes de cellules 2–5, puis 9 appels lus en `DATA` : deux affichages avec
tampon, un sprite posé sur un autre, restauration, bords droit et bas, sprite
à cheval sur la bande, colonne 38, frame 2 et sprite 1 ignorés) ; les lignes
`REM` sont retirées pour laisser la place sur le C16. Écran entier 320×200
comparé au modèle `native::plus4::Screen`.

| Cas | Programme | Résultat |
|---|---|---|
| `c16pal`, haute résolution 24×16, `memoire=16`, 1 frame, 1 tampon | 1 892 octets estimés sur 2 047, table de 240 octets en `$0800` | **0 écart** |
| `c16pal`, multicolore 12×16, `$FF15` = `$3E`, `$FF16` = `$57` | 1 899 octets sur 2 047 | **0 écart** |
| `plus4pal`, haute résolution, `memoire=64`, 2 frames, 2 tampons | table de 480 octets en `$FB00` | **0 écart** |
| `plus4pal`, multicolore, `memoire=64`, 2 frames, 2 tampons | table en `$FB00` | **0 écart** |
| `plus4pal`, multicolore, `memoire=16` | table en `$0800` | **0 écart** |
| `c16pal`, exemple livré, 12 frames d'une cellule (plus long programme accepté : 2 044 octets estimés) | attente de touche remplacée par un compteur (5 tours) | frame 4 exacte en (19, 12) |
| `plus4pal`, exemple livré, multicolore, options par défaut (`auto` → 64 Ko, un tampon) | 3 tours, sprite déplacé | frame 0 exacte en (20, 11) |

Les `.prg` livrés sont identiques au `.bas` tokenisé, et `petcat -w3`
donne les mêmes octets pour les programmes des projets d'essai. Statut de
`plus4-basic` : **validé par émulateur**. Non essayé sur matériel ; C116
non émulé séparément.

### [tms9918-graphic2] TMS9918A/9928A/9929A — Graphic II (mode 2), sprites logiciels (2026-12-12, ADR-078)

Mode défini hors de toute machine (`profiles::tms9918::GRAPHIC2`, id
`sw-graphic2`) ; employé par le Coleco ADAM (ADR-078), puis, sans
changement, par le MSX1 (SCREEN 2) et le TI-99/4A (« bitmap mode »)
depuis le 2026-12-12 (ADR-079, section « MSX1 et TI-99/4A » ci-dessous).

**Sources** (lues le 2026-12-12) :

- **MAME 0.264**, `src/devices/video/tms9928a.cpp` : tracé du mode 2
  (Graphic II) ligne par ligne ; un seul composant pour les TMS9918A,
  9928A et 9929A (mêmes registres, même mémoire) ;
- ***ColecoVision Coding Guide*** (Daniel Bienvenu, 2005), chapitre VDP :
  « Mode 2 - Graphics II », registres 3 et 4 (masques des tables),
  registre 7, tableau des délais d'accès à la VRAM ;
- la fiche technique de TI (*TMS9918A/TMS9928A/TMS9929A Video Display
  Processors Data Manual*) **n'a pas pu être lue directement** (copies en
  ligne inaccessibles le 2026-12-12 : délai dépassé ou accès refusé) ; ses
  tensions de sortie sont citées par MAME (palette, ci-dessous).

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Écran | 256×192, 32×24 cases, trois tiers de 64 lignes | MAME, *Coding Guide* | haute |
| Tables | motifs 6 144 octets et couleurs 6 144 octets (R4 = `$03` → `$0000`, R3 = `$FF` → `$2000`), noms 768 octets | idem | haute |
| Case affichée | `nom + 256 × (ligne / 64)` ; motif et couleur à `8 × case + (ligne mod 8)` | MAME (`charcode = name + ((y >> 6) << 8)`) | haute |
| Segment | 8×1 pixels : un octet de motif (bit 7 à gauche), un octet de couleur | idem | haute |
| Couleurs | quartet haut = bits à 1, quartet bas = bits à 0 ; quartet 0 = transparent → couleur de fond (R7, quartet bas) | MAME (`fg = colour >> 4`, `bg = colour & 15`, 0 → `BackColour`) | haute |
| Palette | 15 couleurs + transparent ; table de R. Nabet dans MAME, calculée à partir des tensions Y, R−Y, B−Y du TMS9928A (fiche TI) | MAME `set_palette` | haute (modèle des signaux, non mesuré sur un moniteur) |
| Accès VRAM | 2 µs entre accès écran éteint ou dans les 4,3 ms qui suivent l'interruption de trame ; jusqu'à 7,95 µs en Graphic I/II écran allumé | *Coding Guide* (d'après le manuel technique de l'ADAM) | moyenne (non modélisé par MAME) |

**Modèle retenu** : codes 1 à 15 seulement (le code 0 n'a pas de couleur
propre : il dépend de R7) ; transparence par masque binaire ; au plus 2
couleurs opaques par segment de 8×1 (`Constraint::ColorsPerBlock`, comme les
attributs 8×1 des Thomson) ; largeur multiple de 8. « 16 couleurs » du mode
= 16 codes dont le transparent, 2 par segment.

**Correction du cahier** (déjà notée sous `[tms9918]`) : le mode bitmap du
TMS9918A n'impose pas des attributs 8×8 « comme le Spectrum » mais 2
couleurs par segment **8×1**.

#### MSX1 et TI-99/4A (2026-12-12, ADR-079)

**Sources** (lues le 2026-12-12) :

- **MAME 0.264**, `src/devices/video/tms9928a.cpp` : constructeurs des
  variantes (`horz_total`, `is_50hz`, `is_reva`, `is_99`) : TMS9918A
  `342, false, true, true`, TMS9928A `342, false, true, true`, TMS9929A
  `342, true, true, true` ; TMS9918 et TMS9929 d'origine `is_reva` faux ;
  le mode est calculé par `(m_reva ? (m_Regs[0] & 2) : 0) | …` (bit M3
  ignoré sans « A ») ; `is_50hz` ne change que le balayage (313 lignes au
  lieu de 262, début de l'image active en 13 + 51 au lieu de 13 + 27) ;
- **MAME 0.264**, `src/mame/ti/ti99_4x.cpp` : TI-99/4A américain =
  `TMS9918A`, européen (`ti99_4ae`) = `TMS9929A` ; TI-99/4 d'origine =
  TMS9918/TMS9929, « tms9918/9928 has no bitmap mode » (en-tête du
  fichier) ;
- **MAME 0.264**, `src/devices/bus/ti99/internal/datamux.cpp` : lecture du
  VDP si `(addr & 0xfc01) == 0x8800`, écriture si `== 0x8c00`, « A14
  determines data or register » : `>8800` données, `>8802` état, `>8C00`
  données, `>8C02` adresse et registres ;
- ***MSX2 Technical Handbook***, ch. 4, § 3.5 « GRAPHIC 2, GRAPHIC 3
  modes » (copie de Konamiman, GitHub) : GRAPHIC 2 « compatible to SCREEN
  2 », tables des motifs et des couleurs de 6 144 octets, table des noms
  divisée en trois parties qui désignent chacune 256 motifs.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| TMS9929A (MSX1 et TI-99/4A PAL) | même mode 2 que le TMS9918A : seul le balayage à 50 Hz diffère (bordures) ; l'écran actif reste 256×192 | MAME `tms9928a.cpp` | haute |
| TMS9918/9929 sans « A » | pas de mode 2 : machines non concernées (TI-99/4 d'origine, hors catalogue) | MAME `tms9928a.cpp`, `ti99_4x.cpp` | haute |
| MSX1 | SCREEN 2 = Graphic II ; ports `$98` données, `$99` contrôle ; tables placées par le programme (cartouche : noms `$1800`, couleurs `$2000`, motifs `$0000`, comme SCREEN 2) | MSX2 Technical Handbook ch. 4 § 3.5 ; `[tms9918]` | haute ; **validé par émulateur** |
| TI-99/4A | même mode ; VDP en mémoire (`>8800`, `>8802`, `>8C00`, `>8C02`) | MAME `datamux.cpp`, `ti99_4x.cpp` | haute pour les faits ; **non émulé** |
| VDP compatibles (Toshiba T6950/T7937A… de certains MSX1) | non étudiés ; les cartouches écrivent R3 = `$FF` et R4 = `$03` (tables complètes, sans dépendre des bits de masque) | — | **non vérifié** |
| Désaccord avec `inception.md` | aucun nouveau | — | — |

**Vérification MSX1** (`sprite-verify msx1`, 2026-12-12 ; msxec 20241224
`-m0` et openMSX 19.1, machine C-BIOS_MSX1, isolation Xephyr de
`capture.rs` ; cartouches `msx1-g2-rom` exportées, assemblées par
sjasmplus 1.21) : l'écran 256×192 est comparé au modèle
`tms_graphic2::Screen` à une **permutation de palette près** (les palettes
de msxec et d'openMSX diffèrent de celle de MAME retenue par l'éditeur :
pour chaque code attendu, la couleur capturée majoritaire ; tous les pixels
qui s'en écartent sont comptés ; deux codes ne doivent jamais donner la même
couleur).

| Cas | Contenu | msxec | openMSX |
|---|---|---|---|
| 1 | `hw-sprite`, motifs `msx1-patterns` (cas d'avant) | **0 pixel différent** | **0 pixel différent** |
| 2 | `sw-graphic2`, sprite 24×16 (segments à deux couleurs, une couleur trouée, transparents) en (colonne 2, ligne 16) et (7, 21) sur fond rayé ; 269/269 pixels opaques aux couleurs dessinées | **0 pixel différent**, 0 code confondu (7 codes) | **0 pixel différent**, 0 code confondu |
| 3 | `sw-graphic2`, sprite 8×56 en (2, 16) et (5, 21) : traverse la ligne 64 (limite des tiers) ; 374/374 pixels opaques | **0 pixel différent**, 0 code confondu (14 codes) | **0 pixel différent**, 0 code confondu |

Les données `.g2s` des cartouches MSX1 sont identiques à celles de
`tms-graphic2` pour le même projet sur l'ADAM. Aucun processus msxec,
openMSX ni Xephyr restant (`ps`).

**TI-99/4A** : non émulé (aucune infrastructure TI-99/4A dans
`sprite-verify`, aucune ROM système fournie) et aucun programme d'exemple
(le VDP s'y programme en mémoire, en assembleur TMS9900 ou depuis le
BASIC étendu) : `tms-graphic2` y est **validé par tests (vecteurs)**, mêmes
octets que sur l'ADAM, le ColecoVision et le MSX1.

**Non-régression** (2026-12-12) : binaire `sprite-cli` construit depuis
9a139f9 dans un arbre de travail temporaire sous `target/` (supprimé
ensuite) ; pour chacun des 143 modes de ce binaire et quatre tailles
(16×16, 8×8, 32×32, 24×16, projets importés d'un PNG par l'ancien
binaire), sorties de `validate`, `info`, `exporters` et de chaque export
proposé : 572 projets, 1 716 sorties de commandes, 3 844 exports
(2 661 réussis, refus identiques), soit 5 560 comparaisons : **0
différence**.

### [adam] Coleco ADAM (et ColecoVision) — TMS9928A (demande de l'utilisateur, 2026-12-12, ADR-078)

**Sources** (lues le 2026-12-12) :

- **MAME 0.264**, `src/mame/coleco/adam.cpp` : ports `$A0`–`$BF` = VDP
  (bit 0 = registre), `TMS9928A` avec 16 Ko de VRAM ; à la remise à zéro
  avec une cartouche, carte mémoire OS7 + cartouche
  (`m_mioc = (HI_CARTRIDGE_ROM << 2) | LO_OS7_ROM_INTERNAL_RAM`) ; média
  `cartridge1` (`-cart1`, `.rom`, `.col`, `.bin`) ;
- ***ColecoVision Coding Guide*** (D. Bienvenu, 2005) : en-tête de
  cartouche (`$8000`–`$8024`, « AAh 55h to display OS logo screen, 55h AAh
  to not display »), `START_GAME` en `$800A`, vecteurs RST et NMI
  (`$8021`), RAM `$7000`–`$73FF`, ports `$BE` (données) et `$BF`
  (registres), SN76489 en `$FF` ;
- **ROM OS7 de l'utilisateur** (`os7.u2` de `adam.zip`, lue en place, CRC
  `3aa93ef3`) : remise à zéro `31 B9 73 C3 6E 00` ; `POWER_UP` en `$006E` :
  `2A 00 80 7D FE 55 C2 81 00 7C FE AA C2 81 00 2A 0A 80 E9` (compare
  `$8000`/`$8001` à `$55`/`$AA` et saute à `(START_GAME)`) ; NMI `$0066` =
  `JP $8021`.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| VDP | TMS9928A = TMS9918A + sortie Y/R−Y/B−Y ; sprites et modes du MSX1 | MAME `tms9928a.cpp`, `adam.cpp` | haute |
| Palette | identique à celle du MSX1 (`msx1::PALETTE` = table de MAME) | MAME | haute |
| Ports | `$BE` données, `$BF` contrôle (MSX : `$98`/`$99`) | MAME `adam.cpp`, *Coding Guide* | haute |
| Cartouche | `$8000`, 8 à 32 Ko ; `$55, $AA` = lancement direct, `$AA, $55` = écran titre d'abord | *Coding Guide*, OS7 désassemblé | haute |
| ColecoVision | même VDP, même OS7 (CRC identique à `313_10031-4005_73108a.u2` du pilote `coleco`), mêmes ports | MAME, *Coding Guide* | haute ; **validé par émulateur** (2026-12-12, ci-dessous) |

**Vérification** (`sprite-verify adam`, 2026-12-12, MAME 0.264 pilote
`adam`, ROM de l'utilisateur lues en place dans
`~/Emulations/Coleco` par `-rompath`, sans fenêtre ; cartouches de
`coleco-rom` assemblées par sjasmplus 1.21 ; capture après 3 s émulées,
280×216 avec la bordure, comparée exactement au modèle avec la palette du
profil) :

| Cas | Mode | Contenu | Résultat |
|---|---|---|---|
| 1 | `hw-sprite` | 5 sprites 16×16 (couleurs 15, 8, 3, 7, 11), 4 par ligne | **0 pixel différent** |
| 2 | `hw-composite` | projet MSX1 converti, objets de 3 et 2 plans en (8, 8) et (8, 32) | **0 pixel différent** |
| 3 | `hw-composite` | grille × couches : carré 32×32, bande 64×16, objet de trois plans (4 sprites matériels chacun) en (8, 8), (8, 48), (8, 72) | **0 pixel différent** |
| 4 | `sw-graphic2` | sprite 24×16 sur fond rayé, en (colonne 2, ligne 16) et (7, 21) | **0 pixel différent** ; 269/269 pixels opaques aux couleurs dessinées |
| 5 | `sw-graphic2` | sprite 8×56 à cheval sur deux tiers, en (2, 16) et (5, 21) | **0 pixel différent** ; 374/374 pixels opaques |

Le pilote `coleco` (ColecoVision) n'a pas été lancé ce jour-là :
`coleco.zip` était absent des ROM de l'utilisateur ; aucune ROM n'a été
copiée.

**ColecoVision** (mise à jour du 2026-12-12, ADR-079) : l'utilisateur a
fourni `coleco.zip` dans `~/Emulations/Coleco` (`mame -verifyroms coleco` :
« romset coleco is good »), lu en place par `-rompath`, jamais copié.
`sprite-verify adam` lance désormais chaque cas dans les pilotes `adam` **et**
`coleco` ; la cible `colecovision` lance le seul pilote `coleco` et échoue
si l'archive manque. Mêmes cartouches `coleco-rom` (option `-cart`), même
capture de 280×216 (même `set_raw` du TMS9928A), même comparaison exacte
bordure comprise : **0 pixel différent** dans les cinq cas, pour les deux
pilotes (MAME 0.264).

**Non vérifié** : matériel réel ; respect des délais d'accès
à la VRAM écran allumé (MAME ne les modélise pas : l'exemple écrit écran
éteint, et la routine laisse cette condition à l'appelant).

### [adam-smartbasic] Coleco ADAM — SmartBASIC v1.0 (`adam-smartbasic`, demande de l'utilisateur, 2026-12-12, ADR-080)

Demande de l'utilisateur (2026-12-12) : programme SmartBASIC v1.0 affichant
les sprites de l'ADAM (`hw-sprite`, `hw-composite`, `sw-graphic2`),
technique choisie après essai dans l'émulateur. Disquette
`SmartBasic v1.0 (1983)(Coleco - LMI).dsk` (SHA-1
`016b7544983bc1ccc26154729a52c6212b58e33c`) extraite par
`sprite-verify adam-smartbasic` de l'archive TOSEC de l'utilisateur, seule,
dans un répertoire temporaire supprimé à chaque exécution ; jamais copiée
dans le dépôt. Toutes les valeurs ci-dessous ont été **relevées le
2026-12-12** dans MAME 0.264 (pilote `adam`, ROM de l'utilisateur, lecteurs
de disquette des emplacements `net4`/`net5`), par des textes tapés au
clavier émulé (`ADAM_SMARTBASIC_PROBE`) : journal des écritures sur le port
de contrôle du VDP, RAM du Z80 et VRAM relues. Seconde source pour EOS :
*EOS Programmer's Manual* (table de sauts) ; code des points d'entrée relu
dans la RAM de l'émulateur.

| Point | Valeur relevée | Confiance |
|---|---|---|
| Démarrage | disquette SmartBASIC en lecteur 1 : invite `]` avant 25 s émulées ; bannière « SmartBASIC V1.0 » en RAM `$0449` (`V` en 1108, `1` en 1109, `0` en 1111) | haute |
| Instructions | mots-clés relus en mémoire : ceux d'Applesoft (`HGR`, `HGR2`, `HPLOT`, `HCOLOR`, `DRAW`, `POKE`, `PEEK`, `CALL`, `HIMEM`, `LOMEM`…) plus `SPEED`, `RECALL`, `STORE`, `BREAK`, `NOBREAK` ; **aucun** accès à la VRAM ni aux registres du VDP (ni `VPOKE`, ni `OUT`, ni `SPRITE`) ; `AND`, `OR`, `NOT` logiques (`(5>3)` = 1) | haute |
| `HGR` / `HGR2` | R0 = `$02`, R1 = `$80` puis `$C0` (16 Ko, écran allumé, **interruption coupée**), R2 = `$06` (noms `$1800`), R3 = `$7F` (couleurs `$0000`), R4 = `$07` (motifs `$2000`), R5 = `$3F` (attributs des sprites `$1F80`), R6 = `$07` (motifs des sprites `$3800`), R7 = `$01` ; `HGR` garde 4 lignes de texte en bas | haute (journal du port de contrôle) |
| VRAM après `HGR2` | motifs 0, couleurs `$11`, noms 0–255 dans chaque tiers, 32 attributs de sprites à 0 (Y = 0 : sprites transparents sur les lignes 1–8, qui comptent dans la limite de 4 par ligne), motifs des sprites à 0 | haute |
| Mode texte | R1 = `$E0` (interruption active), curseur clignotant par R2 `$02`/`$06` toutes les 0,2 s ; aucune lecture d'état en `HGR2` | haute |
| EOS | table de sauts en RAM : `$FD1A` → `JP $E000` (`WRITE_VRAM` : HL tampon, DE adresse, BC nombre), `$FD1D` → `JP $E01A` (`READ_VRAM`), `$FD20` → `JP $E034` (`WRITE_REGISTER` : B registre, C valeur, copies de R0/R1 en `$FD61`/`$FD62`), `$FD23`, `$FD26` (`FILL_VRAM`) ; boucle `OUTI`, `NOP`, `NOP`, `JR NZ` : 36 cycles (10 µs à 3,58 MHz) entre deux accès | haute (manuel + code relu) |
| `CALL` et `LOMEM:` | `POKE 27712,201:CALL 27712` revient au BASIC ; `LOMEM:` fonctionne dans un programme en cours ; `LOMEM` d'origine `$6C2C` (27 692), zone libre au-dessus remplie de `$FF` ; programme rangé sous `$D184`, vers le bas | haute |
| Mémoire | `FRE(0)` = 25 944 sans programme ; variable numérique 10 octets, chaîne 8 + texte, tableau 8 (+ 2 par dimension supplémentaire) + 5 par élément ; `REM XYZ` = 13 octets, `DATA "0F1E",255,12` = 23 octets (index des lignes compris : 4 octets par ligne) | haute |
| Vitesse | boucle `FOR` vide de 1 000 tours : 0,67 s | moyenne |
| Disquettes | `D5` = lecteur 1 (SmartBASIC), `D6` = lecteur 2 ; `CATALOG,D6`, `LOAD NOM,D6`, `RUN NOM,D6` lisent une disquette EOS produite par l'éditeur ; programmes en fichiers texte de type `A`, lignes terminées par CR, tokenisés au chargement ; `SAVE`/`INIT` donnent *I/O Error* dans MAME | haute |
| Format EOS | blocs de 1 Ko = secteurs logiques 2b et 2b + 1, entrelacement physique 0, 5, 2, 7, 4, 1, 6, 3 sur 8 secteurs par piste (relu sur la disquette SmartBASIC) ; répertoire au bloc 1, entrées de 26 octets (nom terminé par `$03`, attribut, début, blocs alloués et utilisés, octets du dernier bloc, date), volume signé `$55 $AA $00 $FF` | haute |
| Saisie au clavier | une touche frappée juste après `LOAD` est perdue ; une ligne tapée moins de ≈ 1 s après la précédente perd parfois son premier caractère (« 280 … » devenu « 80 … ») ; 1,5 s par ligne : programme intact | moyenne |

**Désaccord consigné** : aucun avec `inception.md` (qui ne traite pas de
SmartBASIC).

**Vérification** (`sprite-verify adam-smartbasic`, 2026-12-12) : programme
exporté, la ligne `END` remplacée par un saut vers des lignes ajoutées
(appels, puis `FRE(0)` et un témoin poke-és dans les 3 octets libres après
la routine) ; disquette de test (programme complété, `RUN NOM,D6`) ou
saisie au clavier ; capture 280×216 avec la bordure comparée au modèle
(sprites du TMS9918A ou `tms_graphic2::Screen`, même sauvegarde de fond que
la routine).

| Cas | Programme | Résultat |
|---|---|---|
| `hw-sprite`, 5 sprites 16×16 (4 par ligne) + 3 appels sans effet (Y = 200, sprite 9, frame 3) | disquette ; mémoire 4 497 octets réels, 6 469 estimés sans marge | **0 pixel différent** |
| même programme **tapé au clavier** | 1,5 s par ligne ; 4 507 réels | **0 pixel différent** |
| `hw-sprite`, disquette exportée **telle quelle**, exemple (sprite 0 au centre) | `RUN NOM,D6`, capture 90 s après | **0 pixel différent** |
| `hw-composite`, plans superposés (3 et 2 plans) | 4 172 réels, 5 838 estimés | **0 pixel différent** |
| `hw-composite`, grille × couches (3 objets de 4 sprites matériels) | 4 961 réels, 6 677 estimés | **0 pixel différent** |
| `sw-graphic2`, fond opaque 64×32, sprites 24×16 (2 frames) et 8×56, 3 tampons, restaurations dont une répétée, 4 appels ignorés | 12 640 réels, 14 422 estimés | **0 pixel différent** |
| `sw-graphic2`, disquette exportée telle quelle, exemple (tampon 0) | capture 90 s après | **0 pixel différent** |
| programme du manuel utilisateur : `examples/c64-multicolore.rsprite` converti en `sw-graphic2` (réparé), disquette exportée telle quelle, options par défaut | capture 90 s après (figure du manuel) | **0 pixel différent** |
| plus long programme accepté : sprite 16×16 de 48 frames, `fonds=0`, `exemple=non` | 226 lignes ; 24 710 réels, 25 736 estimés (+ 512 de marge ≤ 25 944) ; `FRE(0)` = 1 234 | **0 pixel différent** |

Statut de `adam-smartbasic` : **validé par émulateur**. Non essayé sur
matériel ; SmartBASIC v1.0 seulement.

### [hector] Micronique Hector HRX, MX40c, MX80c (et 2HR, 2HR+) — écran haute résolution (demande de l'utilisateur, 2026-12-12, ADR-081)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur.
L'Hector n'a **aucun sprite matériel** ; le profil ne propose que des
sprites logiciels dessinés dans la mémoire vidéo.

**Sources** (lues le 2026-12-12) :

- **MAME 0.264**, `src/mame/hec2hrp/` : `hec2hrp_v.cpp` (`hector_hr` :
  228 lignes de 64 octets, 4 pixels de 2 bits par octet, pixel de gauche
  dans les bits 1–0 ; `set_visible_area(0, 243, 0, 227)` ; mode BR 32
  octets par ligne pour la compatibilité Hector 1 ; mode 80 colonnes 1 bit
  du MX80c), `hec2hrp_m.cpp` (`color_a_w` en `$1000` : couleur 0 = bits
  2–0, couleur 2 = bits 5–3, bits 6–7 = moteur et écriture de la cassette ;
  `color_b_w` en `$1800` : couleur 1 = bits 2–0, couleur 3 = bits 5–3,
  **bit 6 = demi-teinte de la couleur 2 seulement**, bit 7 = son ;
  `switch_bank_w` : sur le HRX et le MX, écrire en `$0800` place la
  mémoire vidéo en `$C000`–`$FFFF`, en `$0808` la RAM de programme ;
  `init_palette` : stylos 0–7 à 255, 8–15 à 128 ; couleurs initiales noir,
  rouge, blanc, jaune), `hec2hrp.cpp` (pilotes `hec2hr`, `hec2hrp`,
  `hec2hrx`, `hec2mdhrx`, `hec2mx40`, `hec2mx80`), `formats/hect_tap.cpp`
  (fichier `.k7` = suite de blocs `[longueur][octets]`, longueur 0 = 256) ;
- **ROM du HRX de l'utilisateur** (`hec2hrx` de `hec2hrp.zip`, SHA-1
  `744336b2acc76acd7c245b562bdc96dca155b066`, extraite temporairement sous
  `target/verify/hector-dasm` pour le désassemblage par `z88dk-dis`, puis
  supprimée) : effacement de l'écran en `$1548` (`LD HL,$C000`, `LDIR` de
  `$3900` octets : 228 lignes) ; `COLOR` en `$0BC9` (codes en
  `$FE64`–`$FE67`), écriture des registres en `$19E1`/`$065E`
  (`$1000` = c0 | c2 << 3, `$1800` = c1 | c3 << 3 | demi-teinte << 6,
  bits de cassette et de son conservés) ; `BRIGHT` en `$0BE4` ; chargeur
  de cassette en `$021C` : en-tête de 5 octets (adresse, longueur, type),
  type `$FF` = données, `$FD` = **exécution** (BC = adresse, la
  « longueur » non nulle devient SP, saut par `RET`, interruptions
  masquées), `$FE` = remplissage, `$FC` = saut ; la ROM du 2HR+ (même
  archive) efface `$39C0` octets (231 lignes) et rend la main au menu sur
  le type `$FD` ;
- **Micronique, *Auto-formation sur Hector HRX*** (manuel, scan DjVu du
  site DCHector, pages 19–20, lues par OCR) : `COLOR` choisit « parmi les 8
  couleurs de base » les 4 de l'écran (0 noir, 1 rouge, 2 vert, 3 jaune, 4
  bleu, 5 magenta, 6 cyan, 7 blanc) ; `BRIGHT` « n'est active que sur la
  couleur numéro 2 » ;
- **D. Contant, *Désassemblage du Forth Hector*** (v1.2, 2021, site
  DCHector) : mots `COLOR` → `$0BC9`, `BRIGHT` → `$0BE4` (concorde avec la
  ROM) ;
- **Wikipedia (en), *Hector (microcomputer)*** : 2HR, 2HR+, HRX, MX,
  « 243 × 231 in 4 colours », Z80A, HRX 64 Ko et Forth en ROM, MX : BASIC
  3X, Forth, Logo, assembleur ;
- **T. Conte, *Don't Wake Cthulhu*** (jeu amateur pour HRX, GPL-3.0, lu sans
  copie) : même ordre des pixels, mêmes registres, en-têtes `.k7` `$FF` et
  `$FD` : corrobore les points ci-dessus.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Sprites | aucun sprite matériel : logiciel seulement | MAME, manuel | haute |
| Mémoire vidéo | `$C000`, 64 octets par ligne, lignes consécutives ; HRX/MX : banque (`$0800` vidéo, `$0808` programme) ; 2HR/2HR+ : fixe | MAME, ROM du HRX | haute |
| Pixels | 2 bits, pixel de gauche dans les bits 1–0 | MAME, jeu amateur ; **validé par émulateur** | haute |
| Lignes, colonnes | 228 lignes ; 256 pixels en mémoire, 244 affichés par MAME | MAME ; ROM du HRX (228 lignes effacées) | haute (lignes), moyenne (244 colonnes : MAME seul) |
| Couleurs | 4 registres communs à l'écran parmi 8 (bit 0 rouge, bit 1 vert, bit 2 bleu) ; demi-teinte du registre 2 seulement → 15 couleurs distinctes, 4 à la fois | MAME, ROM, manuel Micronique | haute |
| Couleurs d'affichage | celles de MAME (255 et 128 par composante) ; signal réel non mesuré | MAME | moyenne |
| Écriture des registres | `$1000` avant `$1800` (MAME : `color_a_w` efface la demi-teinte) ; bits de cassette et de son à 0 | MAME | haute |
| Ratio des pixels | **non mesuré** (affiché carré dans l'éditeur) | — | faible |
| Modèles | HRX, MX40c, MX80c, HRX à mini-disque : même mode, **validés par émulateur** ; 2HR, 2HR+ : même mode d'après MAME, non lancés (leur ROM n'exécute pas la cassette) | MAME | haute (HRX, MX), moyenne (2HR, 2HR+) |

**Désaccords** : Micronique et Wikipedia annoncent 243×231 ; MAME affiche
244×228 et la ROM du HRX efface 228 lignes, celle du 2HR+ 231. Décision :
228 lignes et 244 colonnes affichées (ce que montre l'émulateur de
vérification) ; la routine accepte toute position dont le sprite tient dans
la mémoire de la ligne (`x + w ≤ 256`) et de l'écran (`y + h ≤ 228`).

**Mesure en émulateur (sonde, 2026-12-12)** : une cassette d'essai
(registres `$1000` = `$08`, `$1800` = `$3A`, mémoire vidéo remplie de
`$E4`) donne, de gauche à droite, noir, vert, rouge, blanc : registre 0 =
bits 1–0, ordre des registres et couleurs confirmés. Démarrage : menu
« 1 FORTH 2 CASSETTE 3 CARTOUCHE 4 DISQUETTE 5 HECTOR 1 » (HRX ; MX : plus
« 6 ASSEMBLEX 7 BASIC 3X 8 MONITRIX ») ; la ROM coupe le moteur de la
cassette au démarrage, ce qui arrête la cassette de MAME : la lecture se
relance par Lua (`cassettes[":cassette"]:play()`), comme l'utilisateur la
relance par le menu des images de MAME.

**Vérification** (`sprite-verify hector`, 2026-12-12, MAME 0.264, ROM de
l'utilisateur lues en place dans `~/Emulations/Hector` par `-rompath`,
sans fenêtre ; cassettes de `hector-asm` assemblées par sjasmplus 1.21.0 ;
capture 244×228 comparée exactement au modèle, lui-même vérifié contre une
peinture directe de l'image éditée) :

| Cas | Contenu | Pilotes | Résultat |
|---|---|---|---|
| 1 | 16×16, palette noir, rouge, blanc, jaune, trous ; 4 copies en x = 4, 25, 50, 75 (décalages 0 à 3) | `hec2hrx`, `hec2mx40`, `hec2mx80`, `hec2mdhrx` | **0 pixel différent** |
| 2 | 13×9, palette bleu, noir, magenta demi-teinte, cyan (`$1800` = `$70`) | les quatre | **0 pixel différent** |
| 3 | 13×9 en (0, 0), (231, 0), (0, 219), (231, 219), (243, 100) ; positions refusées (250, 40) et (100, 220) | `hec2hrx` | **0 pixel différent** (rien de dessiné aux positions refusées) |
| 4 | 96×64, cassette de 53 blocs (12 861 octets de programme et de données), 4 copies sur deux rangées | `hec2hrx` | **0 pixel différent** |

**Non vérifié** : matériel réel ; 2HR et 2HR+ (même mode d'après MAME, mais
leur ROM charge la cassette sans l'exécuter) ; ratio des pixels ; couleurs
du signal réel ; mode BR (Hector 1) et mode 80 colonnes du MX80c (non
proposés).

### [hector-forth] Micronique Hector HRX, MX40c, MX80c — programme pour le Forth en ROM (demande de l'utilisateur, 2026-12-12, ADR-082)

Export `hector-forth` : programme pour le Forth en ROM du HRX et du MX qui
affiche les sprites du mode `sw-hr` (section `[hector]`), sans code
machine. Tous les faits ci-dessous ont été relevés le 2026-12-12 dans
MAME 0.264 par le mode sonde de `sprite-verify hector-forth` (saisie au
clavier par `natkeyboard`, relecture de la mémoire et des écritures de
registres par Lua), ROM de l'utilisateur lues en place, ou relus dans le
désassemblage puis confirmés dans l'émulateur.

**Sources** :

- **ROM de l'utilisateur** (`hec2hrp.zip`, lu en place, rien extrait dans
  le dépôt) : `hec2hrx/hector2hrx.rom` SHA-1
  `744336b2acc76acd7c245b562bdc96dca155b066` (Forth en `$2000`–`$3FFF`) ;
  `hec2mx40/mx40c_page1.rom` SHA-1 `062aa6df0b554b85774d4b5edeea8496a4baca35`
  (Forth dans la page 1, `$2000`–`$3FFF`, 73 octets différents de celui du
  HRX : octets de remplissage et `COLD`, qui passe en mode rapide `FAST` sur
  le MX et en mode lent `SLOW` sur le HRX) ; `hec2mx80/mx80c_page1.rom`
  SHA-1 `5de291bf3ae0320915133b99f1a088cb56c41658` ;
- **D. Contant, *Désassemblage du Forth Hector*** (v1.2, 2021, DCHector) :
  structure des mots, variables système (table copiée par `COLD` de `$2F38`
  en `$FF42`), `R/W` en `$3361`, `?STACK`, `RST $18`, `WORD`, `QUERY`
  (`TIB` = `$FE00`) ; relu contre la ROM du HRX ;
- **MAME 0.264**, `src/lib/formats/hect_tap.cpp` (fichier `.for` = suite
  d'enregistrements de 822 octets, chacun précédé de 768 périodes de
  synchronisation ; bits de 27 ou 50 échantillons à 44 100 Hz) ;
  `src/mame/hec2hrp/hec2hrp_m.cpp` (`color_a_w` : bit 6 de `$1000` à 0 →
  cassette arrêtée ; à 1 → seulement « moteur permis », la lecture n'est pas
  relancée) ; `hec2hrp.cpp` (RAM de programme `$C000`–`$FFFF` hors des
  zones partagées, mémoire vidéo = zone `:hector_videoram`).

**Relevés** :

| Point | Valeur | Méthode | Confiance |
|---|---|---|---|
| Dialecte | « Forth Pampuk » (bannière), **fig-FORTH** : en-tête compte\|`$80` + nom (dernier caractère \|`$80`), lien, code ; `n VARIABLE nom` avec valeur initiale (`1 VARIABLE XX XX @ .` affiche 1) ; `<BUILDS DOES>`, `ENDIF`, `MINUS`, `-DUP`, `S->D`, `WORD ( c -- )` (mot rangé en `HERE`), `DIGIT ( c base -- n vrai \| faux )` ; en plus `EXIT`, `PICK`, `ROLL`, `2DUP`, `2SWAP`, `NOT`, `J`, `CASE`…`ENDCASE` ; invite « OUI », erreurs en français (« N'EXISTE PAS », « LA PILE EST VIDE », « DICTIONNAIRE PLEIN ») | dictionnaire relu en mémoire, essais tapés | haute |
| Dictionnaire | 307 mots dans `FORTH`, **mêmes noms et mêmes adresses** sur `hec2hrx`, `hec2mx40`, `hec2mx80` ; `0BRANCH` s'appelle `OBRANCH` ; `-->` **non immédiat** (une définition ne peut pas franchir un écran) ; mots de l'éditeur (`H L P M`…) dans le vocabulaire `EDITOR` | parcours des liens depuis `CONTEXT` (`$FF6E`) | haute |
| Mots de l'Hector | `COLOR ( c0 c1 c2 c3 -- )` → `$FE64`–`$FE67` puis `$1000` = c0 \| c2 << 3, `$1800` = c1 \| c3 << 3 \| demi-teinte << 6 ; `0 BRIGHT` → demi-teinte de la couleur 2 (`4 0 5 6 COLOR` : `$1000` = `$2C`, `$1800` = `$30`, puis `$70` après `0 BRIGHT`) ; `VC@ ( a -- c )`, `VC! ( c a -- )`, `VFILL ( a n c -- )` (`-16384 64 228 VFILL` remplit la première ligne de `$E4`) ; `FAST`, `SLOW` | écritures de registres relevées, mémoire vidéo relue | haute |
| Banque vidéo | `VC@`, `VC!`, `VFILL`, `VCMOVE` passent par `RST $18` : écriture en `$0800`, appel, écriture en `$0808`. Variables du Forth (`$FF42`–`$FFB6`), pile de retour (`R0` = `$FF42`), tampon d'entrée (`$FE00`) et tampons d'écran : RAM de programme. Essai `: BK 0 2048 C! 85 -16384 C! 0 2056 C! ;` : en mode lent (HRX au démarrage) l'octet va dans la **RAM** (`?STACK`, exécuté à chaque primitive, écrit `$0808`) ; en mode rapide il va dans la mémoire vidéo (mais les interruptions de la ROM finissent par `$0808`). `: BK2 0 2048 C! ;` puis `FAST` : la machine se **bloque** (`;S` lit la pile de retour dans la mémoire vidéo). Décision : `VC@`/`VC!` seulement | essais tapés, mémoire relue | haute |
| Mémoire libre | après `COLD` : `HERE` = `$6000` (24 576), `FIRST` = `$DDBC` (56 764), `LIMIT` = `$FE00` (65 024 ; 10 tampons de 826 octets) ; `?STACK` : « DICTIONNAIRE PLEIN » si `HERE` > `FIRST` → **32 188 octets** ; pile de données sous `S0` = `$5FF0` ; `$4000`–`$5FB5` jamais écrit (`$5000` sert de témoin au test) | `HERE U. FIRST U. LIMIT U.`, désassemblage | haute |
| Écrans et cassette | `B/BUF` = 798 (21 lignes de `C/L` = 38), `C/NAME` = 24 : `R/W` lit ou écrit **822 octets** d'un seul tenant après au moins 512 périodes de synchronisation ; `BLOCK` lit l'enregistrement suivant **quel que soit son nom** (si la dernière touche n'est pas « O » ; sinon « LECTURE PRETE » et choix O/N/R/P) ; `-->` = `0 IN ! 1 BLK +!` | désassemblage, essais | haute |
| Fichier `.for` de MAME | se charge correctement par `1 LOAD` (essai : deux écrans lus, même résultat qu'un son WAV produit indépendamment) | essai | haute |
| Moteur | la ROM coupe le moteur (bit 6 de `$1000` à 0) après chaque écran ; MAME arrête alors la cassette et ne la relance pas : l'utilisateur la relance à chaque écran ; `sprite-verify` la relance quand le bit revient à 1. Lancée avant `1 LOAD`, le premier enregistrement passe sans être lu | essais | haute |
| Casse | les majuscules envoyées par le clavier naturel de MAME arrivent en **minuscules** (`: ZQ …` tapé avec Maj : `: zq …` dans le tampon `$FE00`) ; le Forth accepte les noms dans les deux casses (rangés en majuscules) mais `DIGIT` refuse `a`–`f` : `HX` les ramène en majuscules | tampon d'entrée et en-tête relus | haute |
| Écho | l'écho de la saisie et « OUI » sont écrits dans l'**écran graphique** : un dessin doit être fait par un mot (comme `DEMO`) et non ligne par ligne au clavier | captures | haute |
| Vitesse | 10 000 tours de `-16000 VC@ -16000 VC!` : HRX (lent) ≈ 5,7 s, HRX après `FAST` ≈ 1,84 s, MX (rapide au démarrage) ≈ 1,84 s, temps émulé | chronométrage par Lua | moyenne (émulateur) |

**Vérification** (`sprite-verify hector-forth`, 2026-12-12, MAME 0.264,
ROM de l'utilisateur lues en place dans `~/Emulations/Hector`, sans
fenêtre) : programmes exportés par `hector-forth`, chargés par la cassette
`.for` (`1 LOAD`) ou tapés (`.fth`) ; un mot de test (`COULEURS FOND`, puis
les appels du cas, témoin en `$5000`) ou `DEMO`. Comparés au modèle
`forth::hector::Model` : mémoire vidéo entière (228 × 64 octets) et
capture 244×228 ; dernières écritures de `$1000`/`$1800` ; `HERE` après
chargement = fin calculée par `dictionary_bytes` ; mots de la ROM employés
présents dans le dictionnaire relu.

| Cas | Contenu | Chargement, pilotes | Résultat |
|---|---|---|---|
| 1 | 16×16 (2 frames) et 13×9, palette par défaut ; quatre décalages ; 2 tampons (`AFFICHE` superposés, `RESTAURE`) ; (240, 212) et (0, 219) acceptés ; 7 appels refusés (x + w > 256, y + h > 228, x ou y négatif, sprite 2, frame 1 du sprite 1, frame 2) | cassette (8 écrans), `hec2hrx`, `hec2mx40`, `hec2mx80` | **0 octet, 0 pixel différent** ; `HERE` = `$6AF0` = calcul |
| 2 | 13×9 (3 frames), palette bleu, noir, magenta demi-teinte, cyan (`$1000` = `$2C`, `$1800` = `$70`), tampon, bords (231, 219), (243, 30), (244, 30) refusé | **texte tapé** (118 lignes), `hec2hrx` ; cassette, `hec2mx40` | **0 octet, 0 pixel différent** ; `HERE` = `$67EE` = calcul |
| 3 | `DEMO` : 4 copies, animation de 2 frames avec le tampon 0 | cassette, `hec2hrx`, `hec2mx80` | **0 octet, 0 pixel différent** |
| 4 | plus grand programme admis : 3 frames 64×60 et 30 frames 8×8, données de `$6072` à `$D4F7` (au-delà de `$C000`), 93 écrans ; dernières frames affichées | cassette, `hec2hrx` | **0 octet, 0 pixel différent** ; `HERE` = `$DD00` = calcul (60 octets sous la fin admise `$DD3C`) |
| 5 | projet du manuel : `examples/spectrum-perso.rsprite` converti (réparé), options par défaut, `DEMO` | cassette (10 écrans), `hec2hrx` | **0 octet, 0 pixel différent** (capture du manuel) |

Essai complémentaire par la sonde (`HECTOR_FORTH_PROBE`, 2026-12-12,
`hec2hrx`) : après le chargement du programme du cas 5, l'exemple `BOUGE`
du manuel utilisateur (`: BOUGE COULEURS FOND 150 50 DO I 120 0 0 0
AFFICHE 0 RESTAURE LOOP 150 120 0 0 0 AFFICHE ;` puis `BOUGE`) laisse le
sprite en (150, 120) sur le motif ; capture examinée visuellement, non
comparée au pixel (l'écho de la saisie s'y écrit).

**Non vérifié** : matériel réel ; HRX à mini-disque (`hec2mdhrx`) ; un
programme au-delà de `FIRST` (refusé par l'exporteur avant ; message de la
ROM lu dans le désassemblage) ; lecture depuis disquette.

### [lynx] Camputers Lynx 48K, 96K et 128K — écran à trois plans de bits (demande de l'utilisateur, 2026-12-13, ADR-084)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur.
Le Lynx n'a **aucun sprite matériel** : le profil ne propose que des
sprites logiciels dessinés dans la mémoire vidéo. Le BASIC du Lynx n'a pas
d'export dans cette tranche (voir « BASIC » plus bas).

**Sources** (lues le 2026-12-13) :

- **MAME 0.264**, `src/mame/camputers/camplynx.cpp` : `lynx48k_update_row`
  et `lynx128k_update_row` (trois plans d'un bit par pixel, **pixel de
  gauche dans le bit 7**, couleur = bleu, rouge, vert ; plan « vert
  alternatif » affiché à la place du vert si le bit 4 du port `$80` est à
  1) ; palette `RGB_3BIT` (8 couleurs pleines) ; `port7f_w` (48K, 96K :
  valeur XOR `$31`, bits d'écriture des banques 1 à 4 et de lecture de la
  ROM, de la RAM et de la vidéo), `port82_w` (128K : XOR `$8C`), `port80_w`
  (bits 2 et 3 : banques vidéo protégées en écriture ; bit 5 : accès du
  processeur à la vidéo ; bit 4 : vert alternatif) ; `bank6_w` (48K :
  adresse `A & $5FFF`, bit 14 : rouge ou bleu ; banque 3 : vert ou vert
  alternatif) et `bank1_w` (128K : rouge en `$0000`–`$3FFF`, bleu
  `$4000`–`$7FFF`, vert `$8000`–`$BFFF`, vert alternatif `$C000`–`$FFFF`
  de la RAM vidéo) ; horloges : Z80A à 4 MHz (48K, 96K : 24 MHz / 6) ou
  6 MHz (128K : 24 MHz / 4) ; pilotes `lynx48k` (jeux de ROM 1 et 2),
  `lynx96k`, `lynx128k` ;
- **MAME 0.264**, `src/lib/formats/camplynx_cas.cpp` : fichier `.tap` =
  nom entre guillemets, type (`B` BASIC, `M` code machine), puis le bloc ;
  pour `M`, longueur, adresse, octets, somme, `E`, adresse d'exécution ;
  MAME ajoute lui-même les amorces de synchronisation (zéros et `$A5`) ;
  4 000 Hz (48K, 96K) ou 8 000 Hz (128K) ;
- **ROM de l'utilisateur**, lues en place sans copie
  (`~/Emulations/Retrobios/retrobios/bios/Camputers/Lynx`,
  `-verifyroms` : bonnes ; désassemblage d'extraits temporaires sous
  `target/verify/rom-tmp`, supprimés ensuite) : 48K jeu 1 `lynx48-1.ic46`
  SHA-1 `7ded5184561168e159a30fa8e9d3fde5e52aa91a`, `lynx48-2.ic45`
  `c08a78ecb4eb05baa4c52488fce3648cd2688744` ; jeu 2 `lynx4811.ic46`
  `c7b30a28d99b38dbe63a1314c78e3e614287143b`, `lynx4812.ic45`
  `259d124f05367a96f891790f9418cc9c7798e2f8` ; 96K `lynx9646.ic46`
  `77a4af7557382003d697d08f364839e2dc28f063`, `lynx9645.ic45`
  `3fca46bd68422d34c6cd801dd904507e52bd8846`, `lynx9644.ic44`
  `c372a8d26399b9b45e615b674d61ccda76491b8b` ; 128K `lynx128-1.ic1`
  `36567c2fbd9cf72f758e8cb80c21cb4d82040752`, `lynx128-2.ic2`
  `e12a7ebea3fae5eb375c03e848dbb81070d9d189`, `lynx128-3.ic3`
  `1092367b2af51c72ce9be367179240d692aeb131`. Relevé :
  - table du 6845 en `$0056` (48K, 96K) : `2F 20 26 33 4D 02 3F 44 00 03
    03 03 00 00 07 DF` (R1 = 32 octets par ligne, R6 = 63 rangées de
    R9 + 1 = 4 lignes : **252 lignes**) ;
  - affichage d'un caractère `OUTB` (`$085E` sur le 48K et le 96K, `$0851`
    sur le 128K) : bit 0 de l'encre → plan dont l'adresse est en `$628E`
    (bleu), bit 1 → `$6290` (rouge), bit 2 → `$6292` (vert) : **numéro de
    couleur = bleu + 2 × rouge + 4 × vert** ;
  - **lecture-modification-écriture de la vidéo par la ROM** : le
    processeur ne peut lire la mémoire vidéo que pendant que la ROM est
    lue (aucune combinaison du port `$7F` ne rend lisibles à la fois la
    vidéo et la RAM de l'utilisateur ; sur le 128K, la lecture vidéo
    remplace toute la mémoire, et la ROM survit par une copie de ses
    routines `$0030`–`$005F` dans les 256 premiers octets, non affichés,
    du plan rouge) ; routine `$08B6` du 48K et du 96K (`A` = port `$7F`,
    `A'` = port `$80`, `HL + BC` = adresse, `(HL) = ((HL) AND E) OR D`,
    puis ports remis à 0 ; préserve `HL`, `DE`), octets identiques dans
    les jeux 1 et 2 du 48K et dans le 96K ; routines `$0AF2` (rouge, bleu)
    et `$0AF7` (vert) du 128K (`HL` = adresse, `E`, `D` ; préservent `BC`,
    `DE`, `HL` ; interruptions masquées pendant l'accès, rétablies si
    `$61E3` = 0) ;
  - effacement `CLS` (`$08E5` sur le 48K) : port `$80` = `$20`, port `$7F`
    = `$23` (banque 2 : bleu en `$8000`, rouge en `$C000`) ou `$25`
    (banque 3 : vert en `$C000`) depuis la ROM ;
  - mémoire de l'utilisateur (`$0DCB`) : pile en `$9FF8` si la RAM
    s'arrête en `$9FFF` (48K réel), sinon jusqu'à `$DFF8` ;
  - sauvegarde du code machine (`$3F15`) et `MLOAD` (`$3F6A`–`$3FC3` ;
    `$5ECD`/`$5F32` sur le 128K) : format `.tap` ci-dessus ; `MLOAD` vérifie la somme, lit `E`
    ou `N` (bloc suivant), puis saute à l'adresse d'exécution (0 : retour
    au BASIC) ;
  - points d'entrée `INBLUE` (`$0069`) et `INGREEN` (`$0070`) aux mêmes
    adresses sur les trois modèles (vecteurs vers `$0B2C`/`$0B31` sur le
    128K) ;
- **z88dk** (<https://github.com/z88dk/z88dk>, `lib/target/lynx/def/lynx.def`, `src/appmake/lynx.c`,
  `lib/target/lynx/classic/lynx_crt0.asm`) : adresses de la ROM d'après la
  lettre *Lynx User* (`INBLUE`, `INGREEN`…), programme chargé en `$7000`,
  fichier `.tap` de même structure (le checksum y est écrit sur 2 octets :
  le second serait lu par `MLOAD` comme l'octet de fin) ;
- **ChibiAkumas**, *Z80 Assembly programming for the Camputers Lynx*
  (<https://www.chibiakumas.com/z80/CamputersLynx.php>) : 256×252 en 8
  couleurs, trois plans plus un vert alternatif dans 32 Ko de RAM vidéo,
  rouge et bleu dans une banque, vert et vert alternatif dans l'autre ;
  valeurs des ports pour écrire chaque plan ; lire la vidéo depuis la RAM
  hors de la ROM est « virtually impossible » ; recommande d'attendre le
  retour de trame (bit 6 du port `$80`) avant d'écrire, sans quoi des
  pixels noirs apparaissent sur le matériel ; concorde avec MAME ;
- **Wikipedia (en), *Camputers Lynx*** : « 256 x 252, 8 colours » ; Z80A à
  4 MHz, 6 MHz sur les modèles de 128 et 192 Ko ; 48, 96 ou 128 Ko
  (mars 1983 pour le 48K).

**Mesures en émulateur** (sondes Lua du mode sonde de `sprite-verify
lynx`, 2026-12-13) :

- registres du 6845 écrits par la ROM : 48K et 96K R0 = 47, R1 = 32, R4 =
  77, R5 = 2, R6 = 63, R9 = 3, R12:R13 = 0 → **256×252** (capture de MAME
  256×252) ; 128K R0 = 95, R1 = 64, R4 = 70, R5 = 28, R6 = 63, R9 = 3,
  R12:R13 = 64 → **512×252** (capture 512×252) : sur le 128K, la ligne `y`
  commence à l'octet `$100 + 64y` de chaque plan ;
- variables : 48K et 96K `$628E` = `$8000` (bleu), `$6290` = `$C000`
  (rouge), `$6292` = `$C000` (vert) ; 128K `$6290` = `$0100` (rouge),
  `$628E` = `$4100` (bleu), `$6292` = `$8100` (vert), `$61DF` = `$C100`
  (vert alternatif), copies des ports `$61E4` (port `$80`) = 0 et `$61E5`
  (port `$82`) = 0, `$61E3` = 1 ;
- sur le 128K, les octets `$0030`–`$005F` lus avec le port `$82` à `$EE`,
  `$CE`, `$2E` ou `$0E` sont ceux de la ROM : copie dans la zone cachée
  du plan rouge confirmée ;
- BASIC prêt : interruptions masquées (IFF1 = 0) sur les trois modèles ;
  pile `$DFDA` (MAME a plus de RAM qu'un 48K réel : la règle de `$0DCB`
  place la pile haut) ;
- jeu de ROM 2 du 48K (`-bios 2`) : le BASIC affiche en boucle
  « NOT YET IMPLEMENTED » dès la mise sous tension, sans frappe (capture à
  5 s) ; jeu non utilisé pour la vérification.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Sprites | aucun sprite matériel : logiciel seulement | MAME, ChibiAkumas | haute |
| Plans, pixels | 3 plans (bleu, rouge, vert) d'un bit, pixel de gauche dans le bit 7 | MAME ; **validé par émulateur** | haute |
| Couleurs | 8 à la fois sans attribut ; numéro = bleu + 2 × rouge + 4 × vert (numéros de `INK`/`PAPER`) | ROM (`OUTB`), MAME | haute |
| Couleurs d'affichage | celles de MAME (0 ou 255 par composante) ; signal réel non mesuré | MAME | moyenne |
| Écran 48K, 96K | 256×252, 32 octets par ligne, ligne `y` à `32y` ; bleu en `$8000`, rouge et vert en `$C000` (banques 2 et 3) | ROM (6845), MAME, mesure | haute |
| Écran 128K | 512×252, 64 octets par ligne, ligne `y` à `$100 + 64y` ; rouge `$0000`, bleu `$4000`, vert `$8000` (port `$82`) | MAME, mesure | haute |
| Accès du processeur | écriture directe (ports) ; lecture par la ROM seulement : routines `$08B6`, `$0AF2`, `$0AF7` | ROM, MAME, ChibiAkumas | haute |
| Écriture pendant l'affichage | pixels noirs possibles sur le matériel (ChibiAkumas) ; pas d'attente du retour de trame dans la routine | ChibiAkumas | faible (non mesuré) |
| Ratio des pixels | 48K et 96K : **non mesuré**, affiché carré ; 128K : deux fois plus étroits que ceux du 48K (R0 = 95 contre 47 pour une même durée de ligne) | MAME | faible (48K), moyenne (128K, relatif) |
| Modèles | 48K (jeu 1) et 96K : même écran, **validés par émulateur** ; 128K : écran de 512 pixels, **validé par émulateur** ; 48K jeu 2 : non vérifié | MAME | haute |
| Cassette | `.tap` « `"NOM"` `M` longueur adresse octets somme `E` exécution » | ROM, MAME, z88dk | haute |

**Désaccords** : aucun sur l'écran (ROM, MAME, ChibiAkumas et Wikipedia :
256×252). z88dk écrit la somme sur 2 octets ; la ROM n'en lit qu'un :
l'export écrit un octet. Attente du retour de trame : ChibiAkumas signale
des pixels noirs si l'on écrit pendant l'affichage ; MAME ne reproduit pas
cet effet et la routine n'attend pas (la routine de la ROM `$08B6` non
plus) : non vérifié sur matériel.

**Vérification** (`sprite-verify lynx`, 2026-12-13, MAME 0.264, ROM de
l'utilisateur lues en place par `-rompath`, sans fenêtre ; cassettes de
`lynx-asm` assemblées par sjasmplus 1.21.0, chargées par `MLOAD
"EXEMPLE"` tapé au clavier ; capture de l'écran entier comparée exactement
au modèle, lui-même vérifié contre une peinture directe de l'image
éditée ; fond : motif aux 8 couleurs) :

| Cas | Contenu | Pilotes | Résultat |
|---|---|---|---|
| 1 | 16×16, 8 couleurs, trous ; 4 copies en x = 8, 35, 61, 95 (décalages 0, 3, 5, 7) | `lynx48k`, `lynx96k` (256×252) ; `lynx128k` (512×252) | **0 pixel différent** |
| 2 | 13×9 (2 octets par ligne), 8 couleurs, trous | `lynx48k`, `lynx96k` ; `lynx128k` | **0 pixel différent** |
| 3 | 13×9 aux quatre coins, en x + w = largeur avec décalage 3, en (largeur − 21, 120) ; positions refusées (largeur − 12, 40) et (100, 244) | `lynx48k` ; `lynx128k` | **0 pixel différent** (rien de dessiné aux positions refusées) |
| 4 | 96×64 (4 copies ; deux rangées sur le 48K) | `lynx48k` ; `lynx128k` | **0 pixel différent** |

**BASIC** : exporté par `lynx-basic` (RESERVE, MLOAD, CALL) ; faits établis
dans la ROM et mesures : section `[lynx-basic]` ci-dessous, ADR-085.

**Non vérifié** : matériel réel ; jeu de ROM 2 du 48K (MAME n'y démarre
pas un BASIC utilisable) ; ROM danoise et Scorpion du 96K ; disquette du
128K ; ratio des pixels ; couleurs du signal réel ; plan vert alternatif
(non proposé) ; artefacts d'écriture pendant l'affichage.

### [lynx-basic] Camputers Lynx 48K, 96K et 128K — programme Lynx BASIC avec code machine (`lynx-basic`, demande de l'utilisateur, 2026-12-13, ADR-085)

**Sources** : ROM de l'utilisateur (`lynx48k.zip`, `lynx96k.zip`,
`lynx128k.zip`), lues en place par MAME ; désassemblage fait sur une copie
temporaire sous `target/verify/`, supprimée ensuite ; MAME 0.264
(`camplynx.cpp`, `camplynx_cas.cpp`) ; **mesures** dans MAME par des sondes
Lua (mémoire du programme après une frappe lente, variables système,
sondes d'écriture). Aucune documentation imprimée du BASIC n'a été
consultée : la syntaxe ci-dessous est celle que la ROM accepte ou refuse
(*Syntax error*, *Number out of range*), relevée dans l'émulateur.

**Mots-clés** (mêmes jetons sur les trois modèles) : table des
instructions en `$1417` (48K, 96K) ou `$13A5` (128K), des fonctions et
opérateurs en `$11E1` ou `$116F`. Jeton d'instruction = rang dans la table
(`INK` `06`, `PAPER` `07`, `DPOKE` `0A`, `POKE` `0C`, `END` `0D`,
`GOTO` `10`, `GOSUB` `11`, `RETURN` `12`, `CLS` `13`, `REM` `17`, `PRINT`
`1D`, `LOAD` `1E`, `SAVE` `1F`, `CALL` `24`, `RESERVE` `3D`, `MLOAD`
`49`) ; fonction ou opérateur = `$80` + rang (`HL` `84`, `HIMEM` `88`,
`PEEK` `A7`, `DPEEK` `A8`, `+` `C8`, `=` `CF`…). Le 128K ajoute `FTEXT`,
`BREAK`, `LOW`, `FAST`, `OLD`. Exécution : table d'adresses en `$15F6`
(`CALL` `$205F`, `RESERVE` `$2A4E` sur le 48K et le 96K, `$3DC7` sur le
128K, `DPOKE` `$238C`, `POKE` `$2385`, `MLOAD` `$3F62`, `SAVE` `$0BCB`,
`LOAD` `$0C8F`).

**Syntaxe établie** :

- **une instruction par ligne** : pas de séparateur `:` (`A=0:B=1` est
  refusé) ; la boucle d'exécution (`$24BE`) passe à la ligne suivante par
  l'octet de longueur ;
- variables numériques d'**une lettre** (`AB=1` refusé) ; `IF S<3 THEN
  100` refusé (il faut `THEN GOTO`) ;
- `POKE a,v`, `DPOKE a,v` (mot, octet de poids faible d'abord) ;
- `CALL a[,v]` : `IX` = `a`, `HL` = `v` (ou `a` sans second argument),
  `DE` = pointeur du texte BASIC, adresse de retour `$2070` empilée, puis
  `JP (IX)` ; au retour, `LD ($61F4),HL` : la valeur rendue est lue par la
  fonction `HL` ; l'interpréteur ne réutilise ni `DE` ni `IX` après
  l'instruction ; le BASIC tourne interruptions masquées (IFF1 = 0) ;
- `RESERVE n` : `HIMEM` = `n` ; déplace les 256 octets du haut de la pile
  sous `n` et ajuste `$61EE` et `SP` (utilisable dans un programme en
  cours) ; *Number out of range* si `n` dépasse la pile sauvée + 2 ou si
  `n` ≤ fin du programme (`$621F`) + `$200` (mesuré : `$621F` = `$694E`,
  `RESERVE 27470` refusé, `RESERVE 27471` accepté) ;
- `MLOAD "NOM"` (`$3F62`) : lit les en-têtes de la cassette jusqu'au nom
  voulu (les autres sont passés), charge le bloc `M` (somme vérifiée),
  puis, si l'adresse d'exécution vaut 0, revient au BASIC : le programme
  continue à la ligne suivante ;
- `PAPER n` puis `CLS` : écran entier à la couleur `n` (mesuré : `PAPER 3`
  donne un écran magenta sur le 128K).

**Mémoire du programme** : `($61FA)` = début (`$694D` sur le 48K et le
96K, `$69E6` sur le 128K) ; `($61FC)` = adresse de l'octet de fin `$80` ;
ligne = numéro sur 5 octets (nombre BCD), longueur de la ligne entière
(en-tête et `$0D` compris), jetons, `$0D`. Nombres : zéro `80 00 00 00
00`, sinon `$C0 + e` puis 8 chiffres BCD (mesuré : 12 → `C1 12 00 00 00`,
28672 → `C4 28 67 20 00`, 65535 → `C4 65 53 50 00`). Expressions en
notation polonaise inverse entre `$7D` et `$7F` (constante `$7E` + 5
octets, variable = rang de A à Z). Le programme tokenisé par l'export est
**identique octet pour octet** à celui que la ROM produit quand on tape le
`.bas` (cas 3 ci-dessous).

**Cassette du programme** (`SAVE` `$0BC5`/`$0BCB`, identique sur le 128K) :
`"NOM"`, `B`, longueur sur 2 octets (`$80` final compris), programme, puis
3 octets (décalage du lancement automatique, 0 = aucun). Pas de somme.
`LOAD` charge en `($61FA)` et règle `($61FC)`. MAME lit plusieurs blocs
`B` et `M` à la suite dans un même `.tap`.

**HIMEM mesuré** (`PRINT HIMEM`, `PRINT MEM`, MAME 0.264) :

| Machine | HIMEM | MEM | Début du programme |
|---|---|---|---|
| `lynx48k` de MAME (64 Ko de RAM émulés) | 57336 (`$DFF8`) | 30366 | `$694D` |
| `lynx96k` | 57336 | 30366 | `$694D` |
| `lynx128k` | 57336 | 30213 | `$69E6` |
| 48K réel (test de la RAM `$0DCB` forcé, voir ci-dessous) | 40952 (`$9FF8`) | 13982 | `$694D` |

Le test de la RAM de la ROM (`$0DCB`) complémente `$BFF8` et relit
`$9FF8` : sur un 48K, `$BFF8` est un écho de `$9FF8` et la pile est placée
en `$9FF8`. MAME 0.264 donne 64 Ko au pilote `lynx48k` : une sonde de
lecture rend le complément à cette seule lecture, et la ROM place alors
`HIMEM` en 40952 comme sur un 48K. **Limite de l'export** : début du
programme + taille du programme + 513 octets (la réserve de `RESERVE`
plus l'octet de fin) ≤ base du bloc de code, bloc collé sous 40952
(`memoire=48`, par défaut, pour le 48K et le 96K) ou 57336 (`memoire=96`,
96K seulement ; `sw-128k`).

**Bloc de code** (assemblé à l'adresse 0, relogé par une table, comparé à
sjasmplus 1.21 à une adresse quelconque dans `basic::lynx::tests`) :
`JP lyb_draw`, paramètres en base+3 (sprite), +4 (frame), +5 (x, mot),
+7 (y), préambule, `lynx_draw` de `lynx-asm`, table des sprites et frames
`lynx-planar`. `HL` rendu : 0 dessiné, 1 hors de l'écran (rien d'écrit,
`Cy` de `lynx_draw`), 2 sprite ou frame inexistant ; `DE`, `IX`, `IY`
préservés (l'interpréteur ne les exige pas, par prudence).

**Vérification** (`sprite-verify lynx-basic`, 2026-12-13, MAME 0.264, ROM
lues en place, sans fenêtre ; frappe lente au clavier émulé de `LOAD
"NOM"` ou du `.bas`, puis `RUN` ; programme en mémoire relu et comparé au
bloc `B` ; valeurs de `HL` relevées par une sonde d'écriture sur `$61F4`
au retour de chaque `CALL` (PC `$2070`) ; fin détectée quand la ligne en
cours est la boucle `GOTO` finale, donc après le retour au BASIC de tous
les `CALL` ; écran entier comparé au modèle : papier, puis frames du
modèle `native::lynx::Screen` aux positions du programme simulé) :

| Cas | Contenu | Machines | Résultat |
|---|---|---|---|
| 1 | exemple exporté : sprite 16×16 de 3 frames et 13×9 de 2 frames, 8 couleurs et trous, x = 8, 27, 53, 79… (décalages 0, 3, 5, 7), papier 1 ; `LOAD` puis `RUN` | 48K réel, `lynx48k`, `lynx96k` ; `lynx128k` | programme identique, `HL` 0 ×5, **0 pixel différent** |
| 2 | fond opaque 64×40 aux 8 couleurs, puis frames à trous par-dessus (décalages 1, 2, 4, 6), 2 positions refusées, sprite 2 et frame 2 inexistants (lignes de test tapées après `LOAD`), papier 2 | 48K réel ; `lynx128k` | `HL` = 0, 0, 0, 0, 0, 1, 1, 2, 2 comme attendu, **0 pixel différent** |
| 3 | programme du cas 1 **tapé au clavier** (33 lignes), puis `RUN` : `MLOAD` passe le bloc `B` de la cassette | 48K réel ; `lynx128k` | programme en mémoire identique au bloc exporté, **0 pixel différent** |
| 4 | proche de la limite : sprite 96×85 (3 frames) et 8×13, 3 octets libres, bloc de 12 859 octets sous 40952 | 48K réel | **0 pixel différent** |
| 4 | idem, `memoire=96` : 96×200 (3 frames) et 8×4, 3 octets libres, bloc de 29 383 octets | `lynx96k` | **0 pixel différent** |
| 4 | idem, 128K : 96×197 (3 frames) et 8×17, 3 octets libres, bloc de 29 108 octets | `lynx128k` | **0 pixel différent** |
| manuel | `examples/spectrum-perso.rsprite` converti (réparé), `papier=1`, cassette exportée telle quelle (programme du manuel utilisateur) | 48K réel, `lynx96k` | **0 pixel différent** |

Dans les cas 4, un octet de plus (une ligne de plus au second sprite) est
refusé par l'export. Durée : 30 à 360 s de temps émulé par exécution, 45 s en tout (MAME sans limitation de vitesse), aucun processus `mame` restant (`ps`).

**Non vérifié** : matériel réel ; vrai 48K autrement que par la sonde du
test de la RAM ; ROM danoise et Scorpion du 96K, jeu 2 du 48K ; `BREAK`
pendant la boucle finale ; interaction avec un programme de l'utilisateur
plus long que l'exemple (la limite est recalculée à l'export) ;
documentation imprimée du BASIC (syntaxe établie par la ROM seulement).

### [atari8] Atari 600XL et 800XL — joueurs du GTIA et écrans bitmap d'ANTIC (demande de l'utilisateur, 2026-12-13, ADR-086)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur
(« avec un export BASIC si possible »). Identifiant `atari-xl`, distinct de
l'Atari ST (`atari`, `[atari-st]`). Première tranche : profil, sprites
matériels et logiciels, exports natifs et 6502, vérification dans MAME ;
l'export Atari BASIC fera l'objet d'une deuxième tranche (technique
recommandée dans ADR-086).

**Sources** (lues le 2026-12-13) :

- **Altirra Hardware Reference Manual** (Avery Lee, édition du
  2026-01-02, virtualdub.org) :
  - § 4.3 et 4.5 : champ de jeu normal de 160 horloges couleur ; modes
    bitmap D (160×96, 2 bits par pixel, 2 lignes de balayage par ligne), E
    (160×192, 2 bits) et F (320×192, 1 bit), 40 octets par ligne ;
  - § 4.6 : une liste d'affichage ne franchit pas une frontière de 1 Ko ;
    une ligne d'écran ne franchit pas une frontière de 4 Ko (compteur
    d'adresse de 12 bits : rechargement `LMS` nécessaire) ;
  - § 4.13 : `PMBASE` (`$D407`) aligné sur **2 Ko** en simple ligne, **1 Ko**
    en double ligne ; missiles en +`$300` (+`$180`), joueurs en +`$400`
    (+`$200`) par pas de `$100` (`$80`) ; données lues sur les lignes de
    balayage **8 à 247** ;
  - § 6.2 : position horizontale en horloges couleur, zone visible
    `$22`–`$DD`, champ de jeu normal `$30`–`$CF` ; position verticale par
    ligne de balayage, 8 à 247 ;
  - § 6.3 : registre de couleur = teinte (bits 7–4) et luminance
    (bits 3–1), **bit 0 ignoré** : 16 × 8 = **128 couleurs** ;
  - § 6.5 : joueur de 8 bits, un bit par horloge couleur ; `SIZEPn` :
    `00` ×1, `01` ×2, `10` ×1, `11` ×4 ;
  - § 6.7 : priorités (`PRIOR`) ; bit 4 : les missiles prennent la couleur
    de `COLPF3` (cinquième joueur) ; bit 5 : « the resultant color is the
    bitwise OR » des registres des joueurs 0 et 1 (2 et 3) qui se
    recouvrent ;
  - § 6.8 : mode F : fond `COLPF2`, pixel allumé = teinte de `COLPF2` et
    luminance de `COLPF1`.
- **MAME 0.264** (sources de la version installée) :
  - `src/mame/atari/gtia.cpp` : couleurs des joueurs et du champ de jeu,
    priorités ; la zone commune d'une paire multicolore reçoit le stylo
    `EOR` (`$FF`, affiché `#FFFF9D`) et non le OU des registres ; en mode F,
    fond et teinte lus dans `COLBK` ;
  - `src/mame/atari/antic.cpp` : modes D, E, F, DMA des joueurs ;
  - `src/mame/atari/atari400.cpp` : palette `atari_colors` (pen = valeur du
    registre), pilotes `a600xl` (16 Ko) et `a800xl` (64 Ko, NTSC), tous deux
    marqués `MACHINE_IMPERFECT_GRAPHICS` ; `-listmedia` : pas de
    chargement direct de `.xex`.
- **Mapping the Atari** (Ian Chadwick, édition XL) : registres fantômes de
  l'OS recopiés à chaque VBI : `SDMCTL` 559 (→ `DMACTL`), `SDLSTL`
  560/561, `GPRIOR` 623 (→ `PRIOR`), `PCOLR0`–`PCOLR3` 704–707,
  `COLOR0`–`COLOR4` 708–712 ; `SAVMSC` (`$58`/`$59`), `ATRACT` (`$4D`),
  `CRITIC` (`$42`), `RUNAD` (`$2E0`), `RAMTOP` (106).
- **Format binaire de l'Atari DOS 2** (`.xex`) : `$FFFF`, puis segments
  (début, fin, octets) ; un segment écrit en `RUNAD` donne l'adresse de
  lancement.
- **ROM de l'utilisateur** (lues en place, CRC contrôlé, liens
  symboliques aux noms de MAME créés sous `target/verify/atari8/roms` et
  supprimés après chaque exécution) : `ROM_BASIC_B` (BASIC révision B, CRC
  `f0202fb3`, `co60302a.rom`), `ATARIXL.ROM` (OS du 800XL, révision 2,
  `1f9cd270`, `co61598b.rom`), `ROM_OS_BB00R1` (OS du 600XL, révision 1,
  `643bcc98`, `co62024.rom`).

**Décisions** (`profiles::atari8`, `native::atari8`) :

- palette physique de 128 codes **pairs** (`$00`, `$02`… `$FE`), RVB de la
  palette de MAME ; un code impair n'existe pas (refusé) ;
- `hw-player` : 8 pixels de large, 1 à 240 lignes, index 0 transparent,
  index 1 = couleur du joueur (`COLPMn`, propre au sprite) ; au plus
  4 joueurs plus le cinquième, aucune limite par ligne ; agrandissement et
  résolution double ligne réglés à l'export ;
- `hw-multicolor` : paire de joueurs superposés, index 1 (pair), 2
  (impair), 3 (les deux) ; entrée 3 = (entrée 1 OU entrée 2), **recalculée**
  par l'éditeur (`PaletteRule::Gtia(PlayerOr)`) ; écart signalé par
  `palette.gtia` ;
- `sw-gr7`, `sw-gr15` : 4 registres communs (`COLBK`, `COLPF0`–`COLPF2`),
  valeur du pixel = index ; `sw-gr8` : 2 entrées, entrée 1 = teinte de
  l'entrée 0 et luminance choisie (`PaletteRule::Gtia(HiresLuma)`) ;
  transparence par masque ;
- ratios des pixels (joueur et GRAPHICS 15 deux fois plus larges que hauts,
  GRAPHICS 7 et 8 carrés) : approximations, **non mesurées** ;
- organisations de mémoire de l'exemple : `memoire=64` (programme
  `$2000`–`$77FF`, joueurs `$7800`, liste d'affichage `$8100`, écran
  `$81F0`–`$9FEF`) et `memoire=16` (`$0800`–`$17FF`, `$1800`, `$2100`,
  `$21F0`–`$3FEF`) ; rechargement `LMS` à la ligne d'écran qui commence en
  `$9000` (`$3000`) ; chaque ligne reste dans un bloc de 4 Ko (test
  `layouts_keep_antic_lines_inside_4k_blocks`).

**Vérification** (`sprite-verify atari8`, 2026-12-13, MAME 0.264 sans
fenêtre ; le script Lua attend 6 s de temps émulé et `CRITIC` = 0, écrit
les segments du `.xex`, efface les drapeaux I et D, et part de `RUNAD` ; la
pile n'est pas touchée, sans quoi le VBI de l'OS ne recopie plus les
registres fantômes ; fin détectée sur la boucle finale ; capture de 335×239
= horloges 44 à 211, 2 pixels par horloge, lignes de balayage 15 à 253 ;
comparaison des lignes 15 à 246 à la scène attendue : bordure `COLBK`,
écran du modèle `native::atari8::Screen` (concordant avec la peinture
directe de l'image éditée), joueurs par priorité 0 > 1 > 2 > 3 >
cinquième > champ de jeu) :

| Cas | Contenu | Pilotes | Résultat |
|---|---|---|---|
| `joueurs-16k` | joueurs 0 à 3 (×1, ×2, ×4, ×1) et cinquième joueur, 8×24, simple ligne, `memoire=16` | `a800xl`, `a600xl` | **0 pixel différent** |
| `joueurs-double` | joueurs 8×24 en double ligne (48 lignes de balayage), `memoire=64` | `a800xl` | **0 pixel différent** |
| `paires` | deux paires multicolores 8×24 (×1, ×2), `memoire=16` ; zone commune comparée à la couleur `EOR` de MAME | `a800xl`, `a600xl` | **0 pixel différent** |
| `gr15-16k` | ANTIC E, 16×16 à 4 couleurs et trous, décalages 0 à 3, `memoire=16` | `a800xl`, `a600xl` | **0 pixel différent** |
| `gr15-bords` | ANTIC E, 13×9 aux bords de l'écran, deux positions refusées (rien d'écrit) | `a800xl` | **0 pixel différent** |
| `gr7` | ANTIC D, 13×9 | `a800xl` | **0 pixel différent** |
| `gr8` | ANTIC F, 24×20, décalages 0, 3, 5, 7 | `a800xl` | **0 pixel différent** |

Aucun processus `mame` restant (`ps`), répertoire des liens supprimé.

**Désaccords avec MAME 0.264** (documentés, contournés) : couleur de la
zone commune multicolore (`EOR` au lieu du OU : le OU n'est validé que par
les tests, statut `validé par tests` pour `hw-multicolor`) ; mode F :
`COLBK` au lieu de `COLPF2` (l'exemple écrit la même valeur dans les deux
registres) ; ligne de balayage 247 laissée noire (non comparée).

**Non vérifié** : matériel réel ; ratios des pixels ; couleurs PAL ;
artefacts NTSC de GRAPHICS 8 ; modes 9 à 11 du GTIA ; 600XL étendu à
64 Ko (organisation `memoire=64` essayée seulement sur `a800xl`). Export
BASIC : section `[atari-basic]` ci-dessous (ADR-087).

### [atari-basic] Atari 600XL et 800XL — programme Atari BASIC avec code machine en `DATA` (`atari-basic`, demande de l'utilisateur, 2026-12-13, ADR-087)

**Sources** : ROM de l'utilisateur (`co60302a.rom` BASIC révision B,
`co61598b.rom` OS du 800XL, `co62024.rom` OS du 600XL ; CRC contrôlés,
passées à MAME par des liens symboliques temporaires sous `target/verify/`,
supprimés après chaque exécution, jamais copiées) ; MAME 0.264 (`a800xl`,
`a600xl`, BASIC intégré, sans disque) ; **mesures** par des sondes Lua de
`sprite-verify atari-basic` (programme tapé au clavier par `natkeyboard`,
copie de la mémoire, variables système, appels CIO relevés par une sonde de
lecture sur `CIOV` `$E456`). Aucun manuel imprimé n'a été consulté pour les
mesures ci-dessous ; les noms des variables système sont ceux de l'*Altirra
Hardware Reference Manual* et du manuel de l'OS.

**Mémoire et écran** (mesurés, sans DOS) :

| Fait | Mesure | Conséquence |
|---|---|---|
| `MEMLO` = `LOMEM` | `$0700` (800XL et 600XL) | programme en `VNTP` = `$0800` (256 octets de tampon de tokenisation) |
| `RAMSIZ` (740) | `$A0` (800XL, BASIC en `$A000`), `$40` (600XL de 16 Ko) | test `IF PEEK(740)<160` ou `<64` ; option `memoire` |
| `GRAPHICS n+16` | liste d'affichage en `RAMTOP × 256 − $1068` (GRAPHICS 7) ou `− $1FCA` (8, 15), écran juste au-dessus (`SAVMSC`), 40 octets par ligne, lignes consécutives | fin du programme + 64 octets de pile ≤ liste d'affichage |
| Rechargement `LMS` | GRAPHICS 8 et 15 : ligne 94 ; avec `RAMTOP` = `$98` ou `$9C`, lignes 42 et 145 (ou 17 et 119) à cheval sur 4 Ko ; GRAPHICS 7 : ligne 48 avec `$98`, 23 avec `$9C` ; `$A0`, `$90`, `$80` : aucune | `RAMTOP` abaissé d'un **multiple de 4 Ko** |
| Écritures au-dessus de `RAMTOP` | aucune (2 Ko remplis de `$55` sous `$A000` avec `RAMTOP` = `$90`, puis `GRAPHICS 7`, `8+16`, `15`, `0` et 70 lignes affichées : 0 octet changé) | bloc de code et joueurs sûrs au-dessus de `RAMTOP` |
| 600XL, `RAMTOP` = `$30`, `GRAPHICS 7+16` | `SDLST` = `$1F98`, `SAVMSC` = `$2060` | programme de 6 Ko au plus en GRAPHICS 7 et sous les joueurs, 2 Ko en GRAPHICS 8 et 15 |

**`USR`** (mesuré) : `USR(a, a1, …, an)` empile, pour la routine, chaque
argument converti en entier de 16 bits, **octet fort d'abord**, `a1` en
premier, puis le **nombre d'arguments** au sommet ; la routine doit tout
dépiler et rend sa valeur dans `$D4`/`$D5`.

**Programme en mémoire** (relevé après frappe, et dans les écritures CIO
d'un `SAVE "C:"`) : table des noms (dernière lettre + `$80`, fin `$00`),
table des valeurs (8 octets : type `$00`, rang, valeur nulle), lignes
`[numéro, 2 octets][longueur de la ligne][fin de l'instruction][jeton]…`,
instructions terminées par `$14` (`:`) ou `$16` (fin de ligne), `IF … THEN`
terminée par `$1B` sans `$14` ; `REM` (`$00`) et `DATA` (`$01`) gardent leur
texte jusqu'à `$9B` ; `LET` implicite `$36`, `=` numérique `$2D`, constante
`$0E` + 6 octets BCD en base 100 (exposant `$40 + e`), chaîne `$0F` +
longueur, variable `$80 + rang` ; `(` d'une fonction `$3A`, `,` d'arguments
`$3C`, `)` `$2C`, `,` d'instruction `$12` ; jetons employés : `PEEK` `$46`,
`USR` `$3F`, `INT` `$50`, `+` `$25`, `-` `$26`, `*` `$24`, `/` `$27`, `<`
`$20`, `<>` `$1E`, `TO` `$19`, `THEN` `$1B` ; instructions `REM` 0, `DATA`
1, `COLOR` 3, `IF` 7, `FOR` 8, `NEXT` 9, `GOTO` `$0A`, `END` `$15`, `POKE`
`$1F`, `PRINT` `$20`, `READ` `$22`, `GRAPHICS` `$2B`, `PLOT` `$2C`,
`DRAWTO` `$2F`. Après les lignes, la ligne directe `00 80 03`. Fichier de
`SAVE` : 7 mots (`LOMEM`, `VNTP`, `VNTD`, `VVTP`, `STMTAB`, `STMCUR`,
`STARP`, moins `LOMEM`) puis la mémoire de `VNTP` à `STARP`.

**Défaut de la révision B** (observé) : la création de la variable `R`
alors que la mémoire à déplacer (fin de la table des noms, table des
variables, lignes, ligne directe) faisait **512 octets** a corrompu le
programme (lignes 10 à 90 déplacées après la dernière, table des variables
décalée d'un octet) ; avec 521 octets, rien. Les routines de déplacement
(`EXPAND`, `CONTRACT`) sont décrites dans *The Atari BASIC Source Book*
(Wilkinson, O'Brien, Laughton, 1983, révision A). Parade : variables toutes
créées à la deuxième ligne du programme (déplacement < 256 octets), puis
lignes ajoutées en fin de table (seule la ligne directe, 3 octets, est
déplacée). Les lignes de test de `sprite-verify`, insérées avant la boucle
finale, déplacent la fin du programme : la cible refuse un cas où ce
déplacement serait multiple de 256.

**Frappe** : l'éditeur d'écran perd le 108ᵉ caractère d'une ligne logique
de 109 ou 110 caractères tapée (une ligne de 108 passe) : lignes produites
de **104** caractères au plus. Frappe vérifiée : une touche toutes les
0,06 s, 0,8 s après chaque retour.

**Vérification** (`sprite-verify atari-basic`, 2026-12-13, MAME 0.264) :
programme `_lst.txt` exporté tapé au clavier, mémoire `VNTP`–`STARP` et
pointeurs comparés au `.BAS` exporté ; `SAVE "C:"` relevé (en-tête et
mémoire jusqu'à la ligne directe) et comparé au `.BAS` ; lignes de test
(codes `R` rangés en page 6 par `POKE 1536,USR(…)`) tapées avant la
boucle finale ; `RUN` ; attente de la boucle finale (`STMCUR`) ; capture
comparée à la scène attendue (modèle `native::atari8::Screen`, joueurs,
codes calculés indépendamment du bloc), lignes de balayage 8 à 246.

| Cas | Contenu | Pilotes | Résultat |
|---|---|---|---|
| `manuel` | `examples/spectrum-perso.rsprite` converti en GRAPHICS 15 (réparé), options par défaut : 97 lignes, 9 082 octets | `a800xl` | programme identique, **0 pixel différent** |
| `gr15` | 16×16 (2 frames) et 13×9, décalages 0 à 3, 9 codes R (2, 2, 1, 0, 1, 3, 0, 0, 1), `SAVE "C:"` | `a800xl` | programme et `SAVE` identiques, codes conformes, **0 pixel différent** |
| `gr7-16k` | 13×9 (2 frames), `memoire=16`, codes 0, 1, 0 | `a800xl`, `a600xl` | idem |
| `gr8` | 24×20 et 9×5 (3 frames), codes 0, 1, 0 | `a800xl` | idem |
| `joueurs-16k` | 8×24 (3 frames) et 8×16 (2 frames) en joueurs 0 à 3 et missiles, `memoire=16`, codes 2, 3, 3, 1, 3, 0, `SAVE "C:"` | `a800xl`, `a600xl` | idem |
| `joueurs-double` | 8×24 (2 frames), `lignes=2`, codes 1, 0 | `a800xl` | idem |
| `paires-16k` | paire multicolore 8×24 (2 frames), `memoire=16`, codes 3, 3 ; zone commune comparée à la couleur `EOR` de MAME | `a800xl`, `a600xl` | idem |

Aucun processus `mame` restant (`ps`), liens des ROM supprimés.

**Non vérifié** : matériel réel ; `LOAD` du `.BAS` et `ENTER` du `.lst`
(pas de DOS ni d'image de disque dans l'environnement de test : le `.BAS`
n'est vérifié que comme copie exacte de la mémoire et d'un `SAVE "C:"`,
le `.lst` que comme texte vérifié aux fins de ligne près) ; BASIC
révisions A et C ; programme modifié ou complété par l'utilisateur (une
ligne insérée au milieu peut déclencher le défaut de la révision B) ;
mêmes désaccords avec MAME que `[atari8]` (couleur `EOR`, ligne 247).

### [dragon] Dragon 32 et Dragon 64 — écrans graphiques du VDG MC6847 (demande de l'utilisateur, 2026-12-13, ADR-088)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur.
Identifiant `dragon` (aucun profil MC6847/SAM n'existait ; le profil
`tandy` est le Tandy 1000, un compatible PC, sans rapport avec le
TRS-80 Color Computer). Tranche : profil, sprites logiciels masqués dans
les cinq modes `PMODE` du BASIC, exports natifs et 6809, programme
d'exemple sur cassette `.cas`, vérification dans MAME. Pas d'export BASIC
dans cette tranche (fait ensuite : section `[dragon-basic]` ci-dessous,
ADR-089).

**Sources** (lues le 2026-12-13) :

- **Dragon 32 Information for Machine Code Users** (Dragon Data Ltd,
  mars 1983, copie de colorcomputerarchive.com) : carte mémoire (`$0400`–
  `$05FF` écran texte, `$0600`–`$7FFF` écrans graphiques, programme et
  variables, `$8000`–`$BFFF` ROM du BASIC, `$C000`–`$DFFF` cartouche,
  `$FF00` PIA 0, `$FF20` PIA 1, `$FFC0`–`$FFDF` registres du SAM, vecteurs
  lus en `$BFF0`–`$BFFF`) ; PIA 1, port B (`$FF22`) : bit 0 imprimante
  occupée, bit 1 son 1 bit, bit 2 détection de la taille de la RAM, bit 3
  **CSS**, bit 4 **GM0** (INT/EXT), bit 5 **GM1**, bit 6 **GM2**, bit 7
  **A/G** ; blocs de cassette (`BLKIN`, `BLKOUT`, types 0 en-tête, 1
  données, `$FF` fin, somme de contrôle) ; extension à 64 Ko (les 32 Ko
  hauts exigent de couper les ROM du BASIC).
- **MAME 0.264** (sources de la version installée, étiquette `mame0264`) :
  - `src/devices/video/mc6847.cpp` : modes graphiques (GM2–GM0 : `000` CG1,
    `001` RG1, `010` CG2, `011` RG2, `100` CG3, `101` RG3, `110` CG6, `111`
    RG6) ; `emit_graphics` : **pixel de gauche dans les bits de poids
    fort** ; palette `s_palette` : vert `#30D200`, jaune `#C1E500`, bleu
    `#4C3AB4`, rouge `#9A3236`, chamois `#BFC8AD`, cyan `#41AF71`, magenta
    `#C84EF0`, orange `#D47F00`, noir `#263016` ; 4 couleurs : index =
    4 × CSS + valeur ; 2 couleurs : noir et vert (CSS 0) ou noir et chamois
    (CSS 1) ; bordure des modes graphiques : vert (CSS 0) ou chamois
    (CSS 1) ; `MC6847_PAL` : lignes de remplissage PAL noires et
    **simulation du décodeur PAL** (`process_artifacts_pal` : mélange des
    lignes paires et impaires dans les modes à 4 couleurs, option
    `Artifacting` du port `:vdg:artifacting`, 0 `Off`, 1 `Standard` par
    défaut, 2 `Reverse`) ;
  - `src/devices/machine/6883sam.cpp` : écritures en `$FFC0`–`$FFDF`
    (adresse paire = bit à 0, impaire = bit à 1) : V0–V2 (`$FFC0`–`$FFC5`),
    F0–F6 = adresse de l'écran / **512** (`$FFC6`–`$FFD3`), P1, R0–R1,
    M0–M1, TY ;
  - `src/mame/dragon/dragon.cpp`, `src/mame/trs/coco12.cpp`,
    `coco.cpp` : `pia1_pb_changed` recopie CSS (`$08`), GM0 (`$10`), GM1
    (`$20`), GM2 (`$40`), A/G (`$80`) vers le VDG ; 6809E à
    14,218 MHz / 16 ; pilote `dragon32` (32 Ko, cartouche DragonDOS
    branchée par défaut), `dragon64` (64 Ko, ACIA 6551 en `$FF04`–`$FF07`,
    deux ROM du BASIC choisies par le bit 2 du port B du PIA 1) ; aucun
    drapeau d'émulation imparfaite ;
  - `src/lib/formats/coco_cas.cpp` : cassette `.cas` = suite d'octets
    (amorce de `$55`, blocs `$55 $3C` type longueur données somme `$55`) ;
    `-listmedia` du `dragon32` : cassette (`.wav`, `.flac`, `.cas`),
    cartouche, disquette ; pas de chargement rapide.
- **Fiches techniques Motorola MC6847 et MC6883** : références d'origine des
  deux circuits ; **non relues pour cette tranche** : les faits ci-dessus
  viennent de MAME et du document de Dragon Data, et les mesures ci-dessous
  les confirment.
- **ROM de l'utilisateur** (jeux complets de MAME en zip, lus **en place**
  par `-rompath`, sans copie ni extraction) : `dragon32.zip` (`d32.rom`
  CRC `e3879310`, `ddos10.rom`), `dragon64.zip` (`d64_1.rom` `60a4634c`,
  `d64_2.rom` `17893a42`, `ddos10.rom`).

**Mesures** (sondes de `sprite-verify dragon`, MAME 0.264, 2026-12-13) :
avec la cartouche DragonDOS, `TXTTAB` = `$2401`, page graphique du BASIC en
`$0C00` (`$BA`), `MEMSIZ` = `$7FFE`, pile `S` = `$7F2A` (Dragon 32 et
Dragon 64 au démarrage) ; sur le Dragon 64, après `EXEC 48000`, bannière du
BASIC du mode 64K, `MEMSIZ` = `$BFF0`, `S` = `$BF1C`, `TXTTAB` inchangé ;
capture de 372×293 : écran actif de 256 points à partir de la colonne 58,
192 lignes à partir de la ligne 50 (25 lignes de remplissage PAL et 25 de
bordure), bordure latérale de la couleur de CSS, remplissage noir.

**Décisions** (`profiles::dragon`, `native::dragon`) :

- palette physique de 9 codes (0 vert … 7 orange, 8 noir), RVB de MAME ;
- 10 modes `sw-pmode{0..4}-css{0,1}`, un par **PMODE du BASIC et jeu de
  couleurs** : PMODE 0 (RG2, 128×96, 2 couleurs, 16 octets par ligne),
  1 (CG3, 128×96, 4 couleurs, 32), 2 (RG3, 128×192, 2 couleurs, 16),
  3 (CG6, 128×192, 4 couleurs, 32), 4 (RG6, 256×192, 2 couleurs, 32) ;
  mode SAM V = 3, 4, 5, 6, 6 ; palette **imposée** (`PaletteRule::Fixed`)
  car CSS est commun à tout l'écran : changer de jeu = convertir vers
  l'autre mode (pertes signalées) ;
- aucun sprite matériel : sprites logiciels masqués, positionnés au pixel
  près par P blocs **pré-décalés** (P = 4 ou 8 pixels par octet) ;
  transparence par masque ; aucune couleur réservée ;
- **exclus** : modes semi-graphiques (SG4, SG6 du VDG ; SG8, SG12, SG24 de
  la combinaison SAM/VDG), car ce sont des modes texte à couleur par case
  de caractère, et les modes CG1, RG1 et CG2 (64×64 ou 128×64), absents
  des `PMODE` du BASIC ; possibles plus tard ;
- **artefacts de couleur** : le Dragon est une machine PAL ; les couleurs
  d'artefact NTSC du PMODE 4 (Color Computer) n'y existent pas sous cette
  forme, et la simulation PAL de MAME (mélange vertical de chrominance) est
  un effet du téléviseur : **non modélisés** (PMODE 4 = 2 couleurs) ;
- ratios des pixels (carrés en PMODE 4, 1 et 0, deux fois plus larges en
  PMODE 3 et 2) : approximations **non mesurées** ;
- différences Dragon 32 / Dragon 64 : mêmes circuits vidéo et mêmes modes ;
  seule la mémoire de l'exemple change : option `memoire=32` (Dragon 32,
  ou Dragon 64 en mode 32K : programme de `$2600` à `$7B00` au plus,
  1 Ko sous la pile mesurée) ou `memoire=64` (Dragon 64 après
  `EXEC 48000` : jusqu'à `$BB00`) ; écran en `$0C00` (F = 6, au-dessus de
  la zone de travail de DragonDOS) ; frame trop grande : pas d'exemple, le
  manifeste le dit.

**Formats** : `dragon-bitmap` (`.dgb`, en-tête 2 + 3P octets : h, P, puis
pour chaque décalage L et position du bloc sur 2 octets, poids fort
d'abord ; puis P blocs, masque et données par ligne ; écran = (écran AND
masque) OR données) ; `dragon-asm` : routine `dragon_draw` (6809E,
vasm6809_oldstyle, relogeable, la même pour tous les modes), programme
d'exemple `exemple.s` dont le binaire (assemblé par
`vasm6809_oldstyle -Fbin`) est **identique** aux octets de `exemple.cas`
construite par l'éditeur (en-tête type 2 = code machine, chargement
`$2600`, entrée `$2676`) ; le programme masque IRQ et FIRQ, règle le SAM
(V, F) et le PIA (A/G, GM, CSS, bits 0–2 conservés), remplit l'écran d'un
motif, pose la frame à quatre positions de décalages différents, puis
boucle (`BRA *`).

**Vérification** (`sprite-verify dragon`, 2026-12-13, MAME 0.264 sans
fenêtre ; à 4 s de temps émulé, `Artifacting` = `Off`, frappe de
`CLOADM"EXEMPLE":EXEC` (précédée de `EXEC 48000` en `memoire=64`) ; fin
quand le 6809 tourne 10 images de suite sur la boucle finale ; mémoire
chargée relue et comparée au binaire de vasm ; capture de 372×293,
comparaison des 192 lignes actives sur toute la largeur (372 × 192 =
71 424 pixels) : bordures de la couleur de CSS et écran du modèle
`native::dragon::Screen`, concordant avec la peinture directe de l'image
éditée) :

| Cas | Contenu | Pilotes | Résultat |
|---|---|---|---|
| `sw-pmode4-css0`, `sw-pmode4-css1` | 16×16, 2 couleurs et trous, décalages 0, 3, 5, 7 | `dragon32` ; `dragon64` | **0 pixel différent** |
| `sw-pmode3-css0` | 16×16, 4 couleurs et trous, décalages 0 à 3 | `dragon32`, `dragon64` | **0 pixel différent** |
| `sw-pmode3-css1`, `sw-pmode2-css0`, `sw-pmode2-css1` | 13×9 (largeur impaire) ou 16×16 | `dragon32` ; `dragon32` ; `dragon64` | **0 pixel différent** |
| `sw-pmode1-css0`, `sw-pmode1-css1`, `sw-pmode0-css0`, `sw-pmode0-css1` | 13×9 ou 16×16 sur 96 lignes (2 lignes de balayage par ligne) | `dragon32`, `dragon64` en alternance | **0 pixel différent** |
| `sw-pmode3-css0-bords`, `sw-pmode4-css1-bords`, `sw-pmode1-css1-bords` | 13×9 aux quatre coins et au bord droit, deux positions refusées (rien d'écrit) | `dragon32` | **0 pixel différent** |
| `sw-pmode4-64k` | 120×96 en PMODE 4 (24 647 octets chargés, refusé avec `memoire=32`), `memoire=64` après `EXEC 48000` | `dragon64` | **0 pixel différent** |

15 exécutions comparées, mémoire chargée identique au binaire dans toutes.
Contre-épreuve informative : `sw-pmode3-css0` avec `Artifacting` =
`Standard` : **316 pixels changés** par la simulation PAL de MAME (non
comptés ; montre que la comparaison voit l'effet). Aucun processus `mame`
restant (`ps`).

**Désaccords et réserves** : le noir de MAME est `#263016` (vert très
sombre, valeur du circuit selon MAME), couleurs du signal réel **non
mesurées** ; la simulation PAL de MAME est désactivée pour la comparaison.

**Non vérifié** : matériel réel ; ratios des pixels ; couleurs PAL du
téléviseur ; Dragon 64 en mode 32K avec plus de 32 Ko de programme ;
Dragon 32 sans DragonDOS (l'exemple n'en dépend pas : il règle le SAM
lui-même) ; Dragon 200, Tano Dragon et CoCo (non visés).

### [dragon-basic] Dragon 32 et Dragon 64 — programme Dragon BASIC avec code machine en `DATA` (`dragon-basic`, demande de l'utilisateur, 2026-12-13, ADR-089)

**Sources** : ROM de l'utilisateur (jeux `dragon32.zip` et `dragon64.zip`
de MAME, lus en place par `-rompath`, jamais copiés ni extraits ; voir
`[dragon]`) ; MAME 0.264 (`dragon32`, `dragon64`, cartouche DragonDOS
branchée par défaut, retirée par `-ext ""`) ; **mesures** par des sondes
Lua lancées par `sprite-verify dragon` en mode sonde (`DRAGON_PROBE`,
`DRAGON_EXT`) : texte tapé par `natkeyboard`, variables de la page 0,
registres à l'entrée de `USR0`, copie de la RAM. Les noms des variables
(`TXTTAB`, `BEGGRP`…) sont les noms usuels du Color BASIC du Color
Computer, donnés pour la lisibilité ; aucune source n'a été lue pour eux :
seules comptent les adresses et les valeurs, toutes relevées dans
l'émulateur. Aucun manuel imprimé n'a été consulté pour les mesures
ci-dessous.

**Mémoire et écran** (mesurés) :

| Fait | Mesure | Conséquence |
|---|---|---|
| Variables en page 0 | `TXTTAB` `$19`, `VARTAB` `$1B`, `ARYTAB` `$1D`, `ARYEND` `$1F`, `FRETOP` `$21`, `STRTAB` `$23`, `MEMSIZ` `$27`, `CURLIN` `$68`, `PMODE` `$B6`, `ENDGRP` `$B7`, `HORBYT` `$B9`, `BEGGRP` `$BA` | mêmes adresses sur `dragon32` et `dragon64` |
| Pages graphiques | avec DragonDOS : `BEGGRP` = `$0C00`, `TXTTAB` = `$2401` (`PCLEAR 4`) ; sans DOS : `$0600`, `$1E01` ; PMODE 0 : 16 octets par ligne, `ENDGRP` `$1200` ; PMODE 1 : 32, `$1800` ; PMODE 2 : 16, `$1800` ; PMODE 3 : 32, `$2400` | `PCLEAR 1`, `2` ou `4` selon le mode ; écran lu dans `BEGGRP` à chaque appel |
| `PCLEAR` dans un programme | `PCLEAR 2` : programme déplacé en `$1801`, exécution poursuivie ; `PCLEAR 4` : `$2401` | `PCLEAR` en tête du programme |
| `MEMSIZ` | `$7FFE` au démarrage (Dragon 32, Dragon 64 en mode 32K) ; `$BFF0` après `EXEC 48000` sur le Dragon 64 (programme en mémoire conservé) | dernier octet du bloc en `$7FFE` ou `$BFF0` |
| `CLEAR 200,&H6FFF` | `MEMSIZ` = `$6FFE`, `FRETOP` = `$6F36` | `CLEAR 200,B−1` laisse `B` et au-delà au code |
| Mode 32K, `$BFF0` | ROM (écriture sans effet) | test `POKE 49136,85` / `170` et `PEEK` du programme `memoire=64` |

**`USR0`** (mesuré) : après `DEFUSR0=&H7000`, `R=USR0(5)` appelle la
routine par `JSR` avec `D` = `$0029`, `X` = `$004F` (adresse de `FPA0`),
`DP` = 0 ; `FPA0` = `83 A0 00 00 00`, signe `00`, `VALTYP` (`$06`) = 0,
octet de garde `$63` = 0 ; la valeur rendue est le contenu de `FPA0` au
retour (`USR0(1234)` avec un simple `RTS` rend 1234).

**Couleurs du BASIC** (mesurées par `PCLS`, `COLOR`, `LINE`, puis lecture
de la page) : en PMODE 1 et 3, couleur `c` → valeur de pixel
`(c − 1) AND 3` ; en PMODE 0, 2 et 4, `c AND 1` ; CSS ne change pas les
valeurs. `COLOR 2,3:PCLS` remplit avec la couleur de fond 3.

**Programme en mémoire et frappe** : lignes `[adresse de la suivante, 2
octets, poids fort d'abord][numéro, 2 octets][texte tokenisé]$00`, fin
`00 00` ; jetons `$80`–`$CD` (instructions, de `FOR` à `USING`) et
`$FF $80`–`$FF $A1` (fonctions, de `SGN` à `USR`), relevés en tapant
chaque mot ; `GOTO` = `$81 $BC`, `GOSUB` = `$81 $BD`, `DEFUSR0` =
`$98 $FF $A1 '0'`, `<>` = `$CC $CA`, `ELSE` rangé `: $84`, `'` rangé
`: $83`, `?` = `PRINT` ; `DATA` et `REM` gardent leur texte ; espaces
conservés sauf après le numéro. Une ligne tapée garde ses **249**
premiers caractères (ligne de 260 caractères : 249 rangés). Le clavier
n'est lu que quand le BASIC attend une saisie : touches perdues si la
ligne suivante arrive pendant l'analyse d'une ligne longue (environ
0,12 s après la fin de la frappe) ou pendant la remise à jour des liens
après une ligne insérée au milieu d'un programme de 20 Ko (observé : `RUN`
tapé aussitôt après est devenu `N`). Après `END`, `CURLIN` garde le numéro
de la ligne.

**Cassette** (`CSAVE` relevé, `CLOAD` vérifié) : en-tête de 15 octets
(`PROG    `, type 0, ASCII 0, trous 0, adresses d'exécution et de
chargement 0) ; données = mémoire de `TXTTAB` à `VARTAB − 1` (par
exemple `24 09 00 0A 82 20 41 00 00 00` pour `10 REM A`) ; `CLOAD` refait
les liens pour le `TXTTAB` courant (fichier écrit pour `$1E01`, chargé en
`$2401` avec DragonDOS : identique au texte tokenisé pour `$2401`).

**Décisions** (`basic::dragon`, `export::DragonBasic`) : voir ADR-089 ;
bloc = 300 octets de code relogeable (entrée + `dragon_draw` inchangée),
table et frames `dragon-bitmap` ; `S` en `B+2`, `F` en `B+3`, position
`X+256*Y` ; code rendu dans `FPA0` : 0 affiché, 1 hors de l'écran, 2
sprite ou frame inexistant, 3 argument refusé (chaîne, négatif, non
entier, 65 536 ou plus) ; mémoire : programme + 35 octets de variables +
256 de pile sous `FRETOP` = `B − 202`, calculé avec DragonDOS.

**Vérification** (`sprite-verify dragon-basic`, 2026-12-13, MAME 0.264
sans fenêtre, `Artifacting` = `Off`) : programme `.bas` tapé (ligne par
ligne, attente que `VARTAB` change puis 1,5 s) ou `.cas` chargé par
`CLOAD"SPRITES"` (`EXEC 48000` d'abord en mode 64K) ; mémoire `TXTTAB`–
`VARTAB` comparée au texte tokenisé par l'éditeur pour le `TXTTAB` mesuré ;
lignes de test (codes rangés dans l'écran texte par
`POKE 1504+k,USR0(…)`) tapées avant la boucle finale ; `RUN` ; attente de
la boucle finale (`CURLIN`) ; codes et capture (372×293, 192 lignes
actives sur toute la largeur) comparés au modèle (`PCLS`, bandes,
`native::dragon::Screen`, codes calculés sans le bloc de code).

| Cas | Contenu | Exécutions | Résultat |
|---|---|---|---|
| `manuel` | `examples/spectrum-perso.rsprite` converti en PMODE 3 CSS 0 (réparé), options par défaut : 45 lignes, 8 271 octets | `dragon32` tapé | programme identique, **0 pixel différent** (lecture des `DATA` : 29 s) |
| `pmode4-css1` | 16×16 (2 frames) et 13×9, 11 codes (2, 2, 3, 3, 3, 3, 1, 1, 1, 0, 0 : S = 9, F = 9, −1, 0,5, 65 536, 1E9, 65 535, x = 250, y = 190, coins) | `dragon32` tapé, `dragon64` `CLOAD` | identique, codes conformes, **0 pixel différent** |
| `pmode1-css0-sansdos` | PMODE 1 (128×96), 13×9 (2 frames), 6 codes (2, 1, 0, 1, 3 pour `USR0("A")`, 0) | `dragon32` tapé **sans DragonDOS** (`BEGGRP` = `$0600`), `dragon64` `CLOAD` | idem |
| `pmode3-css1` | 16×16 et 13×9 (3 frames), `ligne=100`, `pas=5` | `dragon32` `CLOAD` | identique, **0 pixel différent** |
| `pmode0-css1` | PMODE 0 (128×96, 2 couleurs), 13×9 (2 frames) | `dragon64` tapé | idem |
| `pmode2-css0` | PMODE 2, 16×16 (2 frames) | `dragon32` `CLOAD` | idem |
| `pmode4-64k` | PMODE 4, 40×32 (2 frames, bloc de 6 375 octets, refusé en `memoire=32`), `memoire=64`, codes 0, 1 | `dragon64` : `EXEC 48000` puis `CLOAD` (19 768 octets) | idem, `MEMSIZ` final `$A708` |
| `refus-32k` | programme `memoire=64` en mode 32K | `dragon32` tapé, `dragon64` `CLOAD` | message `MODE 64K REQUIS (EXEC 48000)` affiché, arrêt (`END`) |
| `limite` | PMODE 4, sprite le plus haut accepté pour chaque largeur de 8 à 64, celui qui laisse le moins de place : **5 octets** libres annoncés | `dragon32` `CLOAD` (17 233 octets) | identique, **0 pixel différent** |

14 exécutions, tous les programmes identiques au texte tokenisé, 36 codes
conformes. Aucun processus `mame` restant (`ps`) ; répertoires de travail
sous `target/verify/dragon-basic/` seulement, sans ROM.

**Non vérifié** : matériel réel ; frappe d'un programme en mode 64K
(chargé par `CLOAD` seulement) ; DragonDOS avec un programme sur
disquette ; programme modifié ou complété par l'utilisateur ; Dragon 200,
Tano Dragon, CoCo.

### [electron] Acorn Electron — écrans graphiques de l'ULA (demande de l'utilisateur, 2026-12-13, ADR-090)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur.
Identifiant `electron` (aucun profil BBC Micro ni Electron n'existait ; le
profil `archimedes` est l'Archimedes, VIDC1, sans rapport). Tranche :
profil, sprites logiciels masqués dans les modes graphiques 0, 1, 2, 4 et
5, exports natifs et 6502, programme d'exemple sur cassette `.uef`,
vérification dans MAME. Pas d'export BBC BASIC dans cette tranche
(technique recommandée : ADR-090 ; fait ensuite : section
`[electron-basic]` ci-dessous, ADR-091).

**Sources** (lues le 2026-12-13) :

- **The Advanced User Guide for the Acorn Electron** (A. C. Dickens et
  M. A. Holmes, Adder Publishing pour Acornsoft, 1984, 2e édition 2008,
  ISBN 0 947929 03 7 ; PDF de rigpix.com, texte extrait par `pdftotext`) :
  chapitre 14.1 « The ULA and its registers » : `&FE02`/`&FE03` (figure
  14.2, adresse du début de l'écran, incrémentée ou décrémentée d'une
  ligne de texte au défilement) ; `&FE07` (figure 14.6 et texte : bits 1–2
  cassette ou son, bits 3–5 **mode 0 à 6**, « l'autre mode (7) n'existe
  que sur le BBC Micro », bit 6 moteur, bit 7 voyant CAPS LOCK) ;
  `&FE08`–`&FE0F` (figures 14.7a, b, c : bits des couleurs logiques 0 et 8
  en 2 couleurs, 0, 2, 8 et 10 en 4 couleurs, 0 à 15 en 16 couleurs,
  **logique négative** ; « le curseur et les couleurs clignotantes sont
  entièrement produits par logiciel ») ; chapitre 11.5 (blocs de données
  avec CRC de 16 bits) ; `OSBYTE &84` (`HIMEM`), `OSBYTE &F2` (copie de
  `&FE07` en mémoire).
- **Electron User Guide** (Acorn, chapitre 20 « Graphics », copie de
  acornelectron.co.uk) : modes 0 à 6, résolutions, couleurs, mémoire de
  l'écran (20, 20, 20, 16, 10, 10, 8 Ko), **modes 3 et 6 textes seuls**,
  palette du démarrage, 16 « couleurs physiques » du BASIC dont 8
  clignotantes.
- **Acorn Electron Hardware** (pastraiser.com) : tableau des modes, début
  câblé de l'écran (`&3000`, `&3000`, `&3000`, `&4000`, `&5800`, `&5800`,
  `&6000`), ordre des pixels, adresse de début / 2, multiple de 64 ; lignes
  vides des modes 3 et 6 toujours noires.
- **Electron Technical Information** (Thomas Harte, mdfs.net) : carte des
  registres de l'ULA, minimums du début de l'écran par mode, renvoi au
  guide avancé pour les registres de palette.
- **MAME 0.264** (sources de la version installée, étiquette
  `mame0264`) :
  - `src/mame/acorn/electron.cpp` : 6502 à 2 ou 1 MHz, 32 Ko de RAM ;
    palette de 8 couleurs `set_pen_color(i ^ 7, R = bit 0, V = bit 1,
    B = bit 2)` (composantes 0 ou 255, logique négative) ; écran
    `set_raw(16 MHz, 1024, 0, 640, 312, 0, 256)` : **640×256 sans
    bordure** (la version avec bordure est en commentaire) ; carte
    d'extension `plus3` par défaut, qui porte elle-même un `plus1` ;
    pilotes marqués `MACHINE_IMPERFECT_GRAPHICS` ;
  - `src/mame/acorn/electron_v.cpp` : tables `m_map4` (bits 4 et 0) et
    `m_map16` (bits 6, 4, 2, 0) : **pixels entrelacés** ; cellules de
    8 lignes ; débordement en `&8000` ramené au début câblé ; changements
    de mode et de palette immédiats ;
  - `src/mame/acorn/electron_m.cpp` : décodage de `&FE02`, `&FE03`,
    `&FE07` (mode = bits 5–3, cassette ou son = bits 2–1) et des registres
    de palette (bits des figures 14.7, logique négative) ;
  - `src/lib/formats/uef_cas.cpp` : UEF (`UEF File!`, version, morceaux
    `0x0100` données, `0x0110` porteuse en cycles de 2 400 Hz, gzip
    accepté), octets à 1 200 bauds, bit de départ 0, 8 bits poids faible
    d'abord, bit d'arrêt 1.
- **ROM de l'utilisateur** (jeux complets de MAME en zip, lus **en place**
  par `-rompath`, sans copie ni extraction) : `electron.zip`
  (`os_basic.ic2`, CRC `b997f9cb`, système et BBC BASIC II),
  `electron_plus1.zip`, `electron_plus3.zip`.

**Mesures** (sondes de `sprite-verify electron` en mode sonde, MAME 0.264,
2026-12-13 ; `PAGE` lu en `&18`, `HIMEM` en `&06`/`&07`, mode, type de
carte de l'écran et octets par rangée dans la mémoire de travail du
système en `&355`, `&356`, `&352`) : `PAGE` = `&0E00` sans extension et
avec le Plus 1, `&1D00` avec le Plus 3 (ADFS) ; au démarrage (mode 6)
`HIMEM` = `&6000` ; après `MODE 1` et `MODE 2`, `HIMEM` = `&3000`, 640
octets par rangée ; après `MODE 5`, `&5800`, 320 octets par rangée ;
capture de 640×256 (les 256 lignes actives, sans bordure) ; MAME tourne
à environ 3 800 % de la vitesse réelle.

**Décisions** (`profiles::electron`, `native::electron`) :

- palette physique de **8 codes** (code = R + 2V + 4B : 0 noir, 1 rouge,
  2 vert, 3 jaune, 4 bleu, 5 magenta, 6 cyan, 7 blanc), RVB de MAME ;
- 5 modes `sw-mode0` (640×256, 2 couleurs, 80 octets par ligne),
  `sw-mode1` (320×256, 4 couleurs, 80), `sw-mode2` (160×256,
  16 couleurs logiques, 80), `sw-mode4` (320×256, 2 couleurs, 40),
  `sw-mode5` (160×256, 4 couleurs, 40) ; palette **libre**
  (`PaletteRule::Free`) de 2, 4 ou 16 entrées parmi les 8 couleurs, car
  les registres de palette associent n'importe quelle couleur physique à
  chaque couleur logique ; une palette par projet (les registres sont
  communs à tout l'écran) ; palettes par défaut = palettes du démarrage
  (en mode 2, couleurs 8 à 15 ramenées à 0 à 7) ;
- aucun sprite matériel : sprites logiciels masqués, positionnés au pixel
  près par P blocs **pré-décalés** (P = 8, 4 ou 2 pixels par octet) ;
  transparence par masque ; aucune couleur réservée ;
- **exclus** : modes 3 et 6 (deux lignes noires après chaque rangée de
  8 lignes, textes seuls pour le BASIC ; un sprite y serait coupé) ;
  couleurs clignotantes (logicielles) ; défilement matériel (l'exemple
  remet le début de l'écran au début câblé ; la routine n'enroule pas en
  `&8000`) ;
- ratios des pixels calculés à partir des résolutions (mode 0 : 1:2 ;
  modes 1 et 4 : 1:1 ; modes 2 et 5 : 2:1), **non mesurés** ;
- mémoire de l'exemple : option `memoire=cassette` (`PAGE` = `&E00`,
  Electron seul ou avec le Plus 1) ou `memoire=plus3` (`&1D00`) ; le
  programme doit finir sous l'écran du mode (`&3000` ou `&5800`) ; sinon
  pas d'exemple, le manifeste le dit.

**Formats** : `electron-bitmap` (`.elk`, en-tête 3 + 3P octets : h sur
2 octets, P, puis pour chaque décalage L et position du bloc sur 2 octets,
poids faible d'abord ; puis P blocs rangés **par colonne d'octets** : pour
chaque colonne, h octets de masque puis h octets de données ; écran =
(écran AND masque) OR données) ; `electron-asm` : routine
`electron_draw` (6502, vasm6502_oldstyle, relogeable, la même pour tous
les modes ; parcours d'une colonne cellule par cellule : `+ 1` dans la
cellule, `+ rangée` à la cellule suivante), programme d'exemple
`exemple.s` dont le binaire (assemblé par `vasm6502_oldstyle -Fbin`) est
**identique** aux octets de `exemple.uef` construite par l'éditeur
(fichier CFS `EXEMPLE`, blocs de 256 octets, CRC CCITT de valeur initiale
0, chargement `&FFFF0E00` ou `&FFFF1D00`, entrée `+ &186`) ; le programme
lit la copie de `&FE07` (`OSBYTE &F2`), masque les interruptions, écrit
le mode (bits 5–3, autres bits conservés), le début de l'écran
(`&FE02`/`&FE03`), les 8 registres de palette, remplit l'écran d'un
motif de toutes les couleurs logiques, pose la frame à quatre positions
(décalages et lignes dans la cellule différents), puis boucle (`JMP *`).

**Vérification** (`sprite-verify electron`, 2026-12-13, MAME 0.264 sans
fenêtre ; à 4 s de temps émulé, frappe de `*RUN EXEMPLE` (précédée de
`*TAPE` avec le Plus 3) ; fin quand le 6502 tourne 10 images de suite sur
la boucle finale ; mémoire chargée relue et comparée au binaire de vasm ;
capture de 640×256 comparée **entièrement** (163 840 pixels) à l'écran du
modèle `native::electron::Screen`, concordant avec la peinture directe de
l'image éditée ; couleur attendue = couleur physique de l'entrée de la
palette du sprite) :

| Cas | Contenu | Configurations | Résultat |
|---|---|---|---|
| `sw-mode0-16-cassette`, `sw-mode0-13-plus3` | 16×16, 2 couleurs et trous ; 13×11, palette (bleu, jaune) | Electron seul ; Plus 3 | **0 pixel différent** |
| `sw-mode1-16-cassette`, `sw-mode1-13-plus3` | 16×16, 4 couleurs et trous ; 13×11, palette (bleu, cyan, rouge, jaune) | Electron seul et Plus 1 ; Plus 3 | **0 pixel différent** |
| `sw-mode2-16-cassette`, `sw-mode2-13-cassette` | 16×16, 16 couleurs logiques ; 13×11, 16 entrées toutes réaffectées | Electron seul ; Plus 1 | **0 pixel différent** |
| `sw-mode4-16-plus3`, `sw-mode4-13-cassette` | 16×16 et 13×11, 2 couleurs | Plus 3 ; Electron seul | **0 pixel différent** |
| `sw-mode5-16-cassette`, `sw-mode5-13-plus3` | 16×16, palette (vert, noir, blanc, magenta) ; 13×11 | Electron seul ; Plus 3 | **0 pixel différent** |
| `sw-mode1-bords`, `sw-mode2-bords`, `sw-mode4-bords` | 13×11 aux quatre coins et au bord droit (ligne 7 d'une cellule), deux positions refusées (une colonne de trop, une ligne de trop : rien d'écrit) | Electron seul | **0 pixel différent** |
| `sw-mode1-grand` | 40×64 en mode 1 (6 088 octets chargés, refusé avec `memoire=plus3`), `memoire=cassette` | Electron seul | **0 pixel différent** |

15 exécutions comparées, mémoire chargée identique au binaire dans toutes,
boucle finale atteinte dans toutes (de 23,7 à 92,3 s de temps émulé, surtout
le chargement de la cassette). Contre-épreuve informative :
`sw-mode2-13-cassette` comparé avec la palette du démarrage au lieu de la
palette écrite : **163 840 pixels différents** (montre que la comparaison
voit les registres de palette). Aucun processus `mame` restant (`ps`) ;
répertoires de travail sous `target/verify/electron/` seulement, sans ROM.

**Désaccords et réserves** : le *User Guide* parle de 16 couleurs
physiques ; le guide avancé et MAME n'en ont que 8, les 8 autres étant des
alternances produites par le système : le profil suit le matériel (8).
MAME marque l'Electron « graphismes imparfaits » (`MACHINE_IMPERFECT_GRAPHICS`)
et capture l'écran sans bordure ; ses couleurs sont des composantes
pleines (0 ou 255), couleurs du signal réel **non mesurées**.

**Non vérifié** : matériel réel ; ratios des pixels ; modes 3 et 6 ;
défilement matériel ; disquette ADFS ; Electron à 64 Ko (Slogger) ;
BBC Micro et Master (non visés).

### [electron-basic] Acorn Electron — programme BBC BASIC avec code machine en `DATA` (`electron-basic`, demande de l'utilisateur, 2026-12-13, ADR-091)

**Sources** : ROM de l'utilisateur (jeux `electron.zip`, `electron_plus1.zip`
et `electron_plus3.zip` de MAME, lus en place par `-rompath`, jamais copiés
ni extraits ; BBC BASIC II dans `os_basic.ic2`, voir `[electron]`) ;
MAME 0.264 (pilote `electron`, `-exp ""` pour l'Electron seul, `-exp plus1`,
Plus 3 par défaut) ; **mesures** par des sondes Lua lancées par
`sprite-verify electron` en mode sonde (`ELECTRON_PROBE`, `ELECTRON_EXP`,
`ELECTRON_CASS`) : texte tapé par `natkeyboard`, page zéro et variables
résidentes, copie de la RAM et de la ROM (relue dans l'émulateur, jamais
écrite dans le dépôt), sonde de lecture sur la cible de `WRCHV`
(`&020E`/`&020F`, `&DE2D`) pour relever le texte affiché. Le guide avancé
(`[electron]`) donne le rôle de `PAGE`, `HIMEM` et des modes ; les adresses
et les formats ci-dessous ont tous été relevés dans l'émulateur.

**Mémoire et variables** (mesurées, Electron seul) :

| Fait | Mesure | Conséquence |
|---|---|---|
| Page zéro du BASIC | `LOMEM` `&00`/`&01`, `VARTOP` `&02`/`&03`, pile du BASIC `&04`/`&05`, `HIMEM` `&06`/`&07`, pointeur du texte `&0B`/`&0C` (`&0700` en mode direct), `TOP` `&12`/`&13`, `PAGE` (poids fort) `&18` | fin de la vérification détectée par le pointeur du texte |
| `PAGE` | `&0E00` (seul, Plus 1), `&1D00` (Plus 3) | option `memoire` comme `electron-asm` |
| `HIMEM` | `&6000` au démarrage (mode 6) ; `&3000` après `MODE 1` et `MODE 2` ; `&5800` après `MODE 5` | contrôle `IF &<écran>-TOP<n` avant `MODE` |
| Variables résidentes | `@%` `&0400`, `A%` `&0404` … `Z%` `&0468` (4 octets, poids faible d'abord) : `C%` `&040C`, `F%` `&0418`, `S%` `&044C`, `X%` `&0460`, `Y%` `&0464` | le point d'entrée lit `S%`, `F%`, `X%`, `Y%` et `C%` sur 32 bits |
| `USR` | `LDA #5:LDX #0:LDY #0:CLC:RTS` rend `&32000005` : P × 2²⁴ + Y × 2¹⁶ + X × 2⁸ + A | `R%=USR(C%) AND 255` |
| `DIM C% n` | première réservation du tas : `C%` = `TOP` (= `LOMEM`) ; mesuré dans les 8 exécutions de la vérification | bloc en `C%` = `TOP` ; code relogeable |
| `A$` (chaîne de `DATA`) | `VARTOP` − `C%` − bloc = **244** octets dans les 8 exécutions (première ligne `DATA`, la plus longue) | 264 octets réservés |
| Lecture des `DATA` | `READ A$` d'une chaîne non entre guillemets : espaces de tête retirés ; `EVAL("&"+MID$(A$,J%,2))` rend l'octet | chargeur hexadécimal, somme de contrôle |

**Programme en mémoire et frappe** (mesurés) :

- ligne : `&0D`, numéro sur 2 octets (**poids fort d'abord**), longueur de
  `&0D` à la fin du texte, texte tokenisé ; fin `&0D &FF` ; `TOP` après
  `&FF` ; **aucune adresse** (programme indépendant de `PAGE`) ; texte
  rangé juste après les chiffres du numéro, espace compris (`10 REM AB` →
  `0D 00 0A 09 20 F4 20 41 42`) ;
- une ligne tapée garde ses **238** premiers caractères (bloc d'`OSWORD 0`
  en `&37`, tampon `&0700`, longueur maximale `&EE`) : `170 REM` suivi de
  237 `A` est rangé avec 230 `A`, sept bips pour les autres ;
- numéros après `GOTO`, `GOSUB`, `THEN`, `ELSE`, `RESTORE` : `&8D` puis
  trois octets (`GOTO 20` → `8D 54 54 40`) ; numéros jusqu'à 32 767 ;
- table des mots-clés relue en ROM à partir de `&8071` (texte, jeton,
  drapeaux ; 121 entrées cherchées jusqu'à `WIDTH`, puis les formes
  d'instruction de `PAGE`, `PTR`, `TIME`, `LOMEM`, `HIMEM`, jeton + `&40`) ;
  `TOP` n'y est pas : il est rangé `TO` (`&B8`) + `P` ;
- règles de la routine de tokenisation (relue en `&8951`–`&8A96` et
  vérifiée sur 17 lignes tapées) : recherche dans l'ordre de la ROM,
  abréviation par `.`, mot-clé conditionnel non remplacé s'il est suivi
  d'une lettre ou d'un chiffre (`TIMER`, `ENDX`, `CLSX`), `REM`, `DATA` et
  `*` en début d'instruction : reste de la ligne tel quel ; `FN` et `PROC` :
  nom recopié ; constantes `&` hexadécimales et chaînes recopiées ;
- le clavier, tapé ligne par ligne (attente que `TOP` change, puis 0,5 s),
  n'a perdu aucune touche (programmes de 33 à 39 lignes identiques au texte
  tokenisé) ; frappe sans attente non essayée.

**Cassette** : `SAVE` écrit la mémoire de `PAGE` à `TOP − 1` dans un
fichier du système de fichiers cassette, chargement `&FFFF0E00`, exécution
`&FFFF8023` ; l'export écrit le même fichier (`native::electron::uef_file`,
chargement = `PAGE` visé) ; `LOAD "NOM"` et `CHAIN "NOM"` le chargent au
`PAGE` courant (`&1D00` avec le Plus 3, après `*TAPE`) : mémoire identique
au texte tokenisé.

**Décisions** (`basic::electron`, `export::ElectronBasic`) : voir ADR-091 ;
bloc = 618 octets de code relogeable (point d'entrée de 222 octets,
descripteur de l'écran de 6 octets, `electron_draw` inchangée), table
(N ≤ 127, frames ≤ 255) et frames `electron-bitmap` ; codes rendus dans A :
0 affiché, 1 hors de l'écran, 2 sprite ou frame inexistant (y compris
négatif ou ≥ 256), 3 argument refusé (`X%` hors de 0–65 535, `Y%` hors de
0–255) ; place : bloc + 264 (`A$`) + 256 (pile) entre `TOP` et l'écran du
mode, contrôlée à l'export pour le `PAGE` visé et au lancement.

**Vérification** (`sprite-verify electron-basic`, 2026-12-13, MAME 0.264
sans fenêtre) : programme `.bas` tapé ou `.uef` chargé par `LOAD "SPRITES"`
(cas à lignes de test) ou `CHAIN "SPRITES"` (`*TAPE` d'abord avec le
Plus 3) ; mémoire `PAGE`–`TOP` comparée au texte tokenisé par l'éditeur ;
lignes de test (codes rangés par `?&C0n=USR(C%)`) tapées avant la boucle
finale ; `RUN` ; attente que le pointeur du texte reste 30 images dans la
ligne de la boucle finale ; codes et capture (640×256) comparés au modèle
(`MODE` : écran à 0, bandes `GCOL`/`MOVE`/`DRAW`,
`native::electron::Screen`, codes calculés sans le bloc de code, palette
`VDU 19`).

| Cas | Contenu | Exécutions | Résultat |
|---|---|---|---|
| `manuel` | `examples/spectrum-perso.rsprite` converti en mode 5 (réparé), options par défaut : 39 lignes, 6 499 octets, bloc de 2 878 | Electron seul, tapé | programme identique, **0 pixel différent** (lecture des `DATA` et affichage : 39 s) |
| `mode1-codes` | mode 1, palette 4, 6, 1, 3 ; 16×16 (2 frames) et 13×11 ; 14 codes (2, 2, 2, 2 : S = 9, F = 9, S = −1, S = 256 ; 3, 3, 3, 3 : X = −1, 65 536, Y = 256, −1 ; 1, 1, 1 : X = 65 535, bord droit, bas ; 0, 0 : coins ; 2 : F = −1) | Electron seul tapé, Plus 1 `LOAD` | identique, codes conformes, **0 pixel différent** |
| `mode2-plus3` | mode 2, 16 couleurs avec doublons ; 9×7 (2 frames), `memoire=plus3` ; 6 codes (0, 1, 0, 1 aux bords droit et bas, 2, 2) | Plus 3 : `*TAPE`, `LOAD` (`PAGE` = `&1D00`) | idem |
| `mode0` | mode 0, palette 4, 3 ; 16×16 et 13×11 (2 frames), `ligne=100`, `pas=5` | Electron seul, `CHAIN` | identique, **0 pixel différent** |
| `mode4` | mode 4, palette du démarrage ; 16×16 (2 frames) | Plus 1, tapé | idem |
| `mode5-plus3` | mode 5, palette 2, 0, 7, 5 ; 13×11 (3 frames), `memoire=plus3` | Plus 3 : `*TAPE`, `CHAIN` | idem |
| `refus-plus3` | mode 1, `memoire=cassette`, 16×16 (2 frames) : 1 848 octets libres avec `PAGE` = `&E00`, ne tient pas en `&1D00` | Plus 3 : `*TAPE`, `CHAIN` | message `MEMOIRE INSUFFISANTE` affiché, retour au mode direct (`HIMEM` resté `&6000` : `MODE` jamais exécuté) |
| `limite` | mode 1, sprite le plus haut accepté pour chaque largeur de 8 à 40, celui qui laisse le moins de place : **2 octets** libres annoncés | Electron seul, `CHAIN` (5 694 octets) | identique, **0 pixel différent** |

9 exécutions, tous les programmes identiques au texte tokenisé, 34 codes
conformes (20 appels distincts). Aucun processus `mame` restant (`ps`) ;
répertoires de travail sous `target/verify/electron-basic/` seulement,
sans ROM.

**Non vérifié** : matériel réel ; disquette ADFS (Plus 3) ; frappe sans
attente entre les lignes ; programme modifié ou complété par
l'utilisateur ; BBC Micro et Master (même BASIC, autre écran et autre
`PAGE`).

### [ef9345] Thomson EF9345 — cellules de caractère, jeux redéfinis, mémoire vidéo privée (2026-12-14, ADR-092)

Processeur vidéo de l'Alice 32 et de l'Alice 90 (section `[alice]`
ci-dessous) et du Philips VG 5000 (section `[vg5000]`, ADR-094), aussi
employé par le Minitel (non traité). Module `sprite_hardware::ef9345` :
règles des cellules, budget `ef9345.characters`, codage des jeux
redéfinis, palette, jeux des blocs libres 4 à 7 (`BICHROME_UPPER`,
`QUADRICHROME_UPPER`) et modes de sprites (`sprite_mode`), communs aux
deux machines ; formats `.alc`/`.vgc` et `.alf`/`.vgf`, modèle de l'écran
(`Screen`) dans `sprite_formats::native::ef9345`.

**Sources** (lues le 2026-12-14) :

- **Fiche technique** SGS-Thomson *EF9345 — HMOS2 single chip
  semi-graphic display processor* (mars 1995, 38 pages ; PDF
  <https://www.goto10.fr/minitel/specifications/ef9345.pdf>, texte
  extrait par `pdftotext -layout`) : « General description » (formats 40
  et 80 caractères par rangée, « 3 x 100 user definable character
  generator in memory », « 8 x 100 semi-graphic quadrichrome
  characters », jeux redéfinis « available only in 40 characters per row
  format », points émis à 8 MHz en 40 colonnes, 12 MHz en 80, 50 ou 60 Hz,
  312 ou 262 lignes selon `TGS0`) ; « Memory organization » (blocs de
  1 Ko `Z` 0 à 15, lignes `Y` = 0, 1, 8 à 31, colonnes `X` = 0 à 39 ;
  figure 11 : transcodage logique → physique, `Z` = bits 13–10 de
  l'adresse physique) ; « 40 char/row character codes » (codes longs C,
  B, A dans trois blocs successifs, figures 13 à 16 ; « C byte value
  ranges from 00 to 03 and 20 to 7F » pour un jeu redéfini ; quadrichrome :
  A = jeu ordonné de 4 couleurs, « higher ranking bits are ignored »,
  « completed with implicit white value », tranche décalée de 2 bits à la
  fois ; attribut R : demi-résolution verticale) ; « User defined
  character generator in memory : DOR register » (cellule de 10 tranches
  × 8 points, 4 cellules par tampon de 40 octets, figures 21 à 23 ;
  tranche `NT` du code `C` en `Y = C/4`, `X = 4·NT + C mod 4`) ; registres
  R0 à R7 (R0 : commande en écriture, état en lecture, bit 7 `BUSY` ; une
  commande part quand on accède à un registre avec `XQR = 1`, bit 3 de
  l'adresse ; « While Busy is set … Write COMMAND or any other register
  access are ineffective » ; « at power on, the busy state is
  undeterminated ») ; tableau 4 des commandes (KRF `$00`/`$01`, OCT
  `$30`…, IND `$80 + r`) ; registres indirects TGS (1), MAT (2), PAT (3),
  DOR (4), ROR (7), figure 37 ; figure 41 : application type avec 8 Ko.
- **MAME 0.264** (étiquette `mame0264`, sources lues :
  `src/devices/video/ef9345.cpp` et `.h`) : `indexram` (adresse = `X` +
  32·`Y`… avec `b0` → bit 11, `b1` → bit 12, `d0` → bit 13, `d1` ignoré :
  correspondance **identique** à la figure 11 pour les blocs 0 à 7, les
  seuls qu'occupent 8 Ko) ; `bichrome40` (bit 0 de la tranche = point de
  gauche), `quadrichrome40` (couleurs = 4 premiers bits de A, sinon 7,
  bits 1–0 = point double de gauche), `makechar_24x40` (sélection du jeu
  par B et DOR : G'0 `Z` = DOR3–0, G'10/G'11 `Z`3–1 = DOR6–4 et `Z`0 = B4,
  quadrichrome `Z`3 = DOR7, `Z`2 = B5, `Z`1 = B3, `Z`0 = B4) ;
  `ef9345_exec` (KRF écrit `a`, `a + $800`, `a + $1000`, soit les blocs Z,
  Z+1, Z+2 ; OCT ; IND) ; rangée 0 de l'écran = rangée de service (`Y` =
  `TGS5`), rangée `r` du bulk en `Y` = `YOR` + `r` − 1 (moins 24 au-delà
  de 31).
- **Wikipedia** « Thomson EF9345 »
  (<https://en.wikipedia.org/wiki/Thomson_EF9345>) : résumé des formats et
  des machines (confiance secondaire, sans chiffre retenu).

**Décisions** (`ef9345.rs`) : format **40 colonnes en codes longs**
seulement ; deux sortes de cellules redéfinies : **bichrome** (8×10
points, 2 couleurs : bit à 1 = avant-plan, bits 6–4 de A ; à 0 = fond,
bits 2–0) et **quadrichrome** (4×10 points doubles, 4 couleurs = les
4 premiers bits de A, dans l'ordre des codes) ; un jeu = un bloc de 1 Ko
= 100 caractères ; le caractère 0 du premier jeu est **vide** (cellules
unies) ; en bichrome, un motif et son inverse partagent un caractère
(couleurs échangées dans A ; point en haut à gauche = fond). Budget compté
sur **toutes les frames** du sprite (diagnostic `ef9345.characters`).

**Exclus (documenté)** : 80 colonnes (aucun jeu redéfini, d'après la
fiche) ; codes courts et variables (sous-ensembles des codes longs) ;
quadrichrome en demi-résolution verticale ; double hauteur, double
largeur, clignotement, négatif, soulignement, masquage, incrustation
(attributs laissés à 0) ; jeux de la ROM (G0, G10, G11, G20, G21 : voir
`BAD_DUMP` dans `[alice]`) ; accès à la mémoire vidéo par DMA ou par le
pointeur auxiliaire (inutile ici).

**Désaccords et réserves** : MAME **n'applique pas** l'état `BUSY` aux
écritures (toute écriture est prise) alors que la fiche les déclare
ineffectives pendant une commande : la routine attend la fin de chaque
commande (bit 7 de R0) comme l'exige la fiche ; un oubli ne se verrait pas
dans MAME. MAME ignore `d1` (blocs 8 à 15, 16 Ko) : sans effet avec 8 Ko.
MAME n'applique pas l'attribut d'incrustation (« insert ») aux cellules
quadrichromes : laissé à 0. Confiance : **haute** (fiche du fabricant et
MAME concordants pour tout ce qui est retenu).

### [alice] Matra Alice 32 et Alice 90 — sprites en caractères redéfinis de l'EF9345 (demande de l'utilisateur, 2026-12-14, ADR-092)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur.
Identifiant `alice` (aucun profil n'existait ; l'Alice dérive du TRS-80
MC-10, mais son MC6847 est remplacé par l'EF9345, section `[ef9345]`).
Tranche : profil, deux modes de sprites logiciels, exports natifs et
6803, programme d'exemple sur cassette `.c10`, vérification dans MAME ;
export BASIC dans la tranche suivante (`[alice-basic]`, ADR-093).

**Sources** (lues le 2026-12-14) :

- **MAME 0.264** `src/mame/trs/mc10.cpp` : pilotes `alice32` (1984,
  « Matra & Hachette ») et `alice90` (1985, **clone** d'`alice32`,
  `#define rom_alice90 rom_alice32` : mêmes ROM) ; MC6803 ; RAM en
  `$3000` (`install_ram(0x3000, …)`) : 8 Ko par défaut, option 24 Ko
  (`alice32`), 32 Ko (`alice90`) ; EF9345 en `map(0xbf20, 0xbf29)`
  (registre = bits 2–0 de l'adresse, `XQR` = bit 3) ; écran
  `set_refresh_hz(60)`, `set_size(336, 270)` ; `PALETTE(…).set_entries(8)`
  (palette par défaut de MAME : bit 0 rouge, bit 1 vert, bit 2 bleu,
  composantes 0 ou 255) ; ROM `alice32.rom` (16 Ko, CRC `c3854ddf`) et
  `charset.rom` (8 Ko, CRC `b2f49eb3`, **`BAD_DUMP`**, commentaire « from
  dcvg5k ») ; pilotes marqués `MACHINE_IMPERFECT_GRAPHICS` ; cassette
  `alice32_cassette_formats` (`.cas`, `.c10`, `.k7`, lecteur de
  `coco_cas.cpp`).
- **Wikipedia** « Matra Alice » (<https://en.wikipedia.org/wiki/Matra_Alice>)
  et **CPCWiki** « Matra Alice » (<https://cpcwiki.eu/index.php/Matra_Alice>) :
  Alice 32 = 8 Ko de RAM, **8 Ko de mémoire vidéo**, 16 Ko de ROM ;
  Alice 90 = 32 Ko de RAM, même mémoire vidéo, clavier complet (confiance
  moyenne, concordant avec MAME).
- **ROM de l'utilisateur** : `alice32.zip` (jeu de MAME, `alice32.rom`
  `c3854ddf` et `charset.rom` `b2f49eb3`), lu **en place** par
  `-rompath`, sans copie ni extraction.

**Mesures** (sondes de `sprite-verify alice` en mode sonde, MAME 0.264,
2026-12-14) : écran « MICROCOLOR BASIC 1.0 / COPYRIGHT 1982 MICROSOFT » ;
`PRINT MEM` = 7 238 (8 Ko) ; registres de l'EF9345 après le démarrage du
BASIC : `TGS` = `$10`, `MAT` = `$28`, `PAT` = `$67`, `DOR` = `$13`,
`ROR` = `$08` ; page en codes longs dans les blocs 0, 1, 2 (C, B, A) ;
jeu semi-graphique G'11 redéfini par le BASIC dans le bloc 3 ; blocs 4 à
7 vides ; début du programme BASIC `$3346` ; pile `S` = `$4F90` (8 Ko),
`$8F90` (`alice32 -ramsize 24K`), `$AF90` (`alice90`) ; `MEMSIZ` =
`$4FFE`, `$8FFE`, `$AFFE`. `CLOADM` lit une cassette au format du Color
Computer (bloc d'en-tête : nom sur 8 octets, type 2, deux octets nuls,
adresse d'exécution, adresse de chargement, poids fort d'abord) ;
**l'Alice n'a pas de commande du moteur** : le script de MAME doit lancer
la lecture (`play()`) ; `CLOADM:EXEC` sur une ligne fonctionne. Capture de
336×270 (une marge de 8 points et de 10 lignes autour des 25 rangées de
40 cellules).

**Décisions** (`profiles::alice`) :

- palette fixe de **8 couleurs** (code R + 2V + 4B, RVB 0 ou 255 comme
  MAME) ; palette du projet de 8 entrées, libres (une couleur par
  cellule est choisie par l'octet A, sans registre de palette) ;
- 2 modes : `sw-bichrome` (320×240, cellules 8×10, 2 couleurs par
  cellule, jeux G'0, G'10, G'11 dans les blocs 4, 6, 7, `DOR` = `$34`,
  **300 caractères**) et `sw-quadrichrome` (160×240 en points doubles,
  cellules 4×10, 4 couleurs par cellule, jeux Q4 à Q7 dans les blocs 4 à
  7, `DOR` = `$13` inchangé, **400 caractères**) ; cellule entièrement
  opaque ou entièrement transparente (transparence par masque) ; taille
  en cellules entières jusqu'à l'écran ; positionnement **à la cellule
  près** ;
- ratio des pixels **calculé** : point de 125 ns sur une ligne de 52 µs
  utiles d'un téléviseur 625 lignes non entrelacé, environ 0,92 : retenu
  carré (bichrome), large 2:1 en quadrichrome ; non mesuré ;
- `DOR` = `$34` en bichrome **déplace** le jeu G'11 du BASIC (bloc 3 →
  bloc 7) : les semi-graphiques du BASIC ne s'affichent plus tant que
  `DOR` n'est pas remis à `$13` ; le quadrichrome garde `$13` ;
- mémoire de l'exemple : option `memoire` = `8` (Alice 32, défaut),
  `24` (Alice 32 avec extension de 16 Ko) ou `32` (Alice 90) ; programme
  chargé en `$3400` (au-dessus du programme BASIC vide) et fini avant
  `$4E00`, `$8E00` ou `$AE00` (sous la pile du BASIC) ; sinon pas
  d'exemple, le manifeste le dit.

**Formats** : `alice-chars` (`.alc` : N sur 2 octets puis 12 octets par
caractère, R6, R7 et 10 tranches ; `.alf` : W, H en cellules, puis C, B, A
par cellule, B = 0 transparente) ; `alice-asm` : routines `alice_chars` et
`alice_draw` (MC6803, `vasm6800_oldstyle -m6803` ; attente de `BUSY`
avant chaque accès ; interruptions masquées ; détruisent A, B, X ; non
relogeables, variables à la suite du code), programme d'exemple
`exemple.s` dont le binaire est **identique** aux octets de `exemple.c10`
construite par l'éditeur à partir du code pré-assemblé (369 octets,
`ALICE_EXAMPLE_CODE`, 50 octets de poids fort relogés à l'org), d'une
table de paramètres, de la table des caractères et de la première
frame ; le programme règle `DOR` et `ROR`, charge les caractères, remplit
les 25 rangées de cellules unies, pose la frame à quatre positions au plus
puis boucle.

**Vérification** (`sprite-verify alice`, 2026-12-14, MAME 0.264 sans
fenêtre ; à 4 s de temps émulé, frappe de `CLOADM:EXEC` et lecture de la
cassette ; fin quand le 6803 tourne 10 images de suite sur la boucle
finale ; mémoire chargée relue et comparée au binaire de vasm, hors des
variables du programme ; capture de 336×270 comparée **entièrement**
(90 720 pixels) au modèle `native::alice::Screen`, lui-même confronté à
la peinture directe de l'image éditée) :

| Cas | Contenu | Pilotes | Résultat |
|---|---|---|---|
| `bichrome-32` | 32×20, paires de couleurs (0,7) (1,6) (3,4) (2,5), motif et inverse, cellules unies et transparente | `alice32`, `alice90` | **0 pixel différent** |
| `bichrome-40` | 40×30, diagonales, cellules transparentes | `alice32` | **0 pixel différent** |
| `quadrichrome-12` | 12×20, 4 couleurs par cellule, cellule de 2 couleurs (complétée de blanc) et transparente | `alice32`, `alice90` | **0 pixel différent** |
| `bichrome-bords` | 32×20 aux quatre coins et au centre, deux positions refusées (une colonne, une rangée de trop : rien d'écrit) | `alice32` | **0 pixel différent** |
| `quadrichrome-bords` | 12×20, mêmes bords et refus | `alice90` | **0 pixel différent** |
| `bichrome-plein` | 320×240, 300 caractères (G'0, G'10, G'11 pleins), trop grand pour `memoire=8`, `memoire=24` | `alice32 -ramsize 24K`, `alice90` | **0 pixel différent** |
| `quadrichrome-plein` | 160×240, 400 caractères (Q4 à Q7 pleins), `memoire=32` | `alice90` | **0 pixel différent** |

10 exécutions comparées, mémoire chargée identique au binaire dans toutes,
boucle finale atteinte dans toutes (de 39,2 à 85,1 s de temps émulé,
surtout la cassette). Aucun processus `mame` restant (`ps`) ; répertoires
de travail sous `target/verify/alice/` seulement, sans ROM.

**Désaccords et réserves** :

- MAME règle l'écran à **60 Hz** (`set_refresh_hz(60)`) alors que l'Alice
  est une machine française (SECAM/PÉRITEL, 50 Hz) et que le BASIC écrit
  `TGS` = `$10` (bit 0 = 0 : 312 lignes, 50 Hz d'après la fiche) : sans
  effet sur l'image capturée, mais les durées émulées ne sont pas celles
  du matériel ;
- `charset.rom` est marqué **`BAD_DUMP`** (copie du jeu du VG5000) :
  l'éditeur n'affiche **aucun** caractère de la ROM (fond = caractère
  vide redéfini), la vérification n'en dépend pas ; la rangée de service
  et le texte du BASIC, eux, peuvent différer du matériel ;
- MAME n'applique pas l'état `BUSY` (section `[ef9345]`) ;
- `MACHINE_IMPERFECT_GRAPHICS` ; couleurs du signal réel, ratio des
  pixels et clavier non mesurés ; rien d'essayé sur matériel ;
- le premier modèle « Alice » (1983, MC6847, pilote `alice`) n'est
  **pas** visé : il n'a pas d'EF9345.

### [alice-basic] Matra Alice 32 et Alice 90 — programme Micro Color BASIC sans code machine (`alice-basic`, demande de l'utilisateur, 2026-12-14, ADR-093)

**Sources** : ROM de l'utilisateur (jeu `alice32.zip` de MAME, lu en place
par `-rompath`, jamais copié ni extrait ; voir `[alice]`) ; MAME 0.264
(pilotes `alice32`, `alice32 -ramsize 24K`, `alice90`) ; fiche technique
de l'EF9345 (SGS-Thomson, tableau 4 « temps d'exécution » et note 4, voir
`[ef9345]`) ; **mesures** par des sondes Lua lancées par
`sprite-verify alice` en mode sonde (`ALICE_PROBE`) : texte tapé par
`natkeyboard`, page zéro du BASIC, copie de la RAM et de la ROM (relue
dans l'émulateur, jamais écrite dans le dépôt), sonde d'écriture sur
`$BF20`–`$BF2F`, mémoire vidéo lue par l'espace `videoram` de l'EF9345.
Aucune ROM d'une autre machine (MC-10, Color Computer) n'a été ouverte :
la table des mots-clés et les règles de tokenisation ont été relevées dans
la ROM de l'Alice, dans l'émulateur.

**BASIC et mémoire** (mesurés, Alice 32 en 8 Ko sauf mention) :

| Fait | Mesure | Conséquence |
|---|---|---|
| Version | bannière du *Micro Color BASIC 1.0* ; table des mots-clés en ROM à `$E045` : **73** mots, jetons `$80`–`$C8` (`FOR` … `MEM`), fonctions sur un octet ; ni `ELSE`, ni `'`, `USR` présent (`$B4`) | tokeniseur de l'éditeur (`basic::alice::KEYWORDS`) |
| Nombres | `10 PRINT &H10` → `?SN ERROR IN 10` | `DATA` et adresses en décimal |
| Page zéro | `TXTTAB` `$93` (= `$3346` sur les trois configurations), `VARTAB` `$95`, `ARYTAB` `$97`, `ARYEND` `$99`, `FRETOP` `$9B`, `MEMSIZ` `$A1` (`$4FFE`, `$8FFE`, `$AFFE` au démarrage), `CURLIN` `$E2` (`$FFFF` en mode direct) | contrôle de la RAM par `PEEK(161)*256+PEEK(162)` ; fin de la vérification par `CURLIN` |
| `CLEAR n,h` | `CLEAR 100,16000` : `MEMSIZ` = `$3E7F` (h − 1), `FRETOP` = `MEMSIZ` − 100, pile du 6803 juste sous `FRETOP` (`S` = `$3E11`) ; au démarrage `FRETOP` = `$4F9A` (100 octets de chaînes) | bloc des frames au-dessus de `h` ; un second `RUN` repasse le contrôle de la RAM (`MEMSIZ` = B − 2) |
| Ligne tapée | **127** premiers caractères gardés (numéro compris) ; `64000 END` → `?SN ERROR` | lignes produites ≤ 127 caractères, numéros ≤ 63 999 |
| Clavier (`natkeyboard`) | tape `A`–`Z`, `0`–`9`, espace et `!"#$%&'()*+,-./:;<=>?@` ; `[\]^_` et au-delà perdus | textes des `REM` et messages réduits à ces caractères (`alice_basic_text`) |
| EF9345 et ROM | 0 écriture dans `$BF20`–`$BF2F` en 1 s de `10 GOTO 10` ; `PRINT` après des `POKE` dans les registres écrit à la place du curseur (la ROM repositionne R6/R7) ; défilement du texte par recopie (`ROR` reste `$08`) | le programme ne sauve aucun registre ; `ROR` = 8 écrit au début |
| RAM libre de `$3000`–`$31FF` | lue `$FF` sauf `$3008`–`$301C` (variables de la ROM) | codes de la vérification rangés en `$3100` |

**Programme en mémoire et cassette** (mesurés) :

- ligne : adresse de la ligne suivante (2 octets, **poids fort d'abord**),
  numéro (2 octets), texte tokenisé, `$00` ; fin = deux octets nuls ;
  tokenisation de Microsoft : espaces qui suivent le numéro retirés, autres
  espaces gardés, mots-clés remplacés à toute position hors des chaînes,
  `?` = `PRINT` (`$86`), reste de la ligne tel quel après `REM`, texte d'un
  `DATA` gardé jusqu'au `:` (lignes tapées par les sondes, toutes reproduites
  par `basic::alice::tests::crunch_matches_the_rom`) ;
- `CSAVE` écrit un en-tête de 15 octets (nom sur 8, type 0, drapeaux 0 et
  0, `$0000`, puis la **longueur du programme**, poids fort d'abord : `$000A`
  pour 10 octets) et la mémoire de `TXTTAB` à `VARTAB − 1` ; l'export écrit
  la même cassette `.c10` (`native::alice::c10_basic`) ; `CLOAD"NOM"` la
  charge en `$3346` (lecture lancée par `play()`, l'Alice ne commande pas
  le moteur).

**Temps d'exécution et `BUSY`** : la fiche donne, en unités d'environ
1 µs, 2 pour `IND`, 4 pour `KRF` et `OCT` en écriture, plus au pire 104 µs
de suspension (note 4 : dernière et première ligne d'une rangée
affichée) ; elle impose d'attendre la fin d'une commande avant d'accéder
de nouveau aux registres. Le programme n'interroge pas `BUSY`
(`PEEK(48928)>127`) : mesuré dans les 11 exécutions de la vérification,
l'écart le plus court entre l'accès à `$BF28` et l'accès suivant aux
registres est de **7 250 µs** (bichrome et quadrichrome pleins sur
l'Alice 90 ; 8 069 µs sur l'Alice 32), soit plus de 60 fois le pire
cas de la fiche. MAME n'émule pas `BUSY` (`[ef9345]`) : la mesure porte sur
le temps du BASIC (horloge du 6803 émulée), pas sur le circuit.

**Décisions** (`basic::alice`, `export::AliceBasic`) : voir ADR-093 ;
famille D, sans code machine ; `CLEAR 100,B−1` ; `DOR` et `ROR` par
`IND` ; caractères en `DATA` (R6, R7, 10 tranches) écrits par `OCT` ;
bloc B (table des sprites, adresses absolues des frames, frames `.alf`)
recopié par `POKE` ; somme de contrôle ; sous-programme `GOSUB` : code 3
si `S`, `F`, `X` ou `Y` est négatif ou non entier, 2 si le sprite ou la
frame n'existe pas, 1 si la frame déborde, 0 affichée (une commande `KRF`
par cellule opaque) ; place : programme + 7 × 16 octets de variables
(+ 47 pour `DIM Q(7)`) + 256 de pile + 100 de chaînes sous B, contrôlée à
l'export pour `memoire` et, pour 24 et 32, au lancement (`MEMSIZ` du
démarrage).

**Vérification** (`sprite-verify alice-basic`, 2026-12-14, MAME 0.264
sans fenêtre) : programme `.bas` tapé (ligne par ligne, attente que
`VARTAB` change puis 1 s) ou `.c10` chargé par `CLOAD"SPRITES"` ; mémoire
`TXTTAB`–`VARTAB` comparée au texte tokenisé par l'éditeur ; lignes de
test (codes rangés par `POKE 12544+k,R`) tapées avant la boucle finale ;
`$3100`–`$311F` remplis de `$FF`, `RUN` ; accès aux registres de
l'EF9345 comptés (sonde d'écriture) tant que `CURLIN` ≠ `$FFFF` ;
attente que `CURLIN` reste 30 images sur la boucle finale ; codes, nombre
d'accès et capture (336×270) comparés au modèle (`native::alice::Screen` :
caractères et frames encodés par `alice-chars`, `DOR`, fond (colonne +
rangée) mod 8, appels simulés d'après le texte).

| Cas | Contenu | Exécutions | Résultat |
|---|---|---|---|
| `manuel` | `examples/spectrum-perso.rsprite` converti en bichrome (réparé), options par défaut : 26 lignes, 1 337 octets, 6 caractères | `alice32` tapé | programme identique, 2 276 accès = attendus, **0 pixel différent** (`RUN` → boucle : 27 s) |
| `bichrome` | 32×20 (2 frames) et 16×10 ; 11 codes (2, 2 : S = 9, F = 9 ; 3, 3, 3 : X = −1, X = 0,5, S = 0,5 ; 1, 1 : bord droit, bas ; 0 : coin bas droit ; 1 : X = 1E9 ; 0 ; 2 : frame absente) | `alice32` tapé, `alice90` `CLOAD` | identique, codes conformes, 2 313 accès, **0 pixel différent** |
| `quadrichrome` | 12×20 (2 frames) et 8×10, `ligne=100`, `pas=5` ; 9 codes | `alice32` `CLOAD`, `alice90` tapé | identique, codes conformes, 2 453 accès, **0 pixel différent** |
| `memoire24` | bichrome 320×80 (2 frames, trop grand pour 8 Ko), `memoire=24` | `alice32 -ramsize 24K` `CLOAD` (9 701 octets) | identique, 6 936 accès, **0 pixel différent** |
| `refus-8k` | bichrome 16×10, `memoire=24` | `alice32` (8 Ko) tapé et `CLOAD` | `MEMOIRE INSUFFISANTE (24 KO REQUIS)` affiché, retour au mode direct, `MEMSIZ` resté `$4FFE` (`CLEAR` jamais exécuté) |
| `bichrome-plein` | 320×240, 300 caractères (G'0, G'10, G'11 pleins), `memoire=32` | `alice90` `CLOAD` (22 962 octets) | identique, 16 180 accès, **0 pixel différent** (`RUN` → boucle : 198 s) |
| `quadrichrome-plein` | 160×240, 400 caractères (Q4–Q7 pleins), `memoire=32` | `alice90` `CLOAD` (24 533 octets) | identique, 19 280 accès, **0 pixel différent** |
| `limite` | bichrome, `memoire=8`, sprite le plus haut accepté pour chaque largeur, celui qui laisse le moins de place : **4 octets** libres annoncés | `alice32` `CLOAD` (5 703 octets) | identique, 4 656 accès, **0 pixel différent** ; `FRETOP` − `ARYEND` = 260 octets mesurés (256 de pile prévus + 4) |

11 exécutions (4 programmes tapés, 7 chargés par `CLOAD`), tous les
programmes identiques au texte tokenisé, 20 codes conformes, accès aux
registres de l'EF9345 égaux à ceux des `POKE` du programme dans les 9
exécutions affichées (la ROM n'y ajoute rien), **0 pixel différent** sur
90 720. Aucun processus `mame` restant (`ps`) ; répertoires de travail
sous `target/verify/alice-basic/` seulement, sans ROM.

**Désaccords et réserves** :

- l'absence d'attente de `BUSY` repose sur la fiche et sur le temps du
  BASIC mesuré dans l'émulateur ; MAME n'applique pas `BUSY` : un défaut
  de temps ne s'y verrait pas ; rien d'essayé sur matériel ;
- MAME à 60 Hz (voir `[alice]`) : les durées mesurées (27 s, 198 s) sont
  celles de l'émulateur ;
- l'effet d'un défilement du texte du BASIC sur les sprites posés n'est
  pas vérifié (documenté comme à éviter) ;
- en bichrome, `DOR` = `$34` reste en place à la fin : le jeu G'11 du
  BASIC est remplacé (manifeste, manuel).

### [vg5000] Philips VG 5000 — sprites en caractères redéfinis de l'EF9345 (demande de l'utilisateur, 2026-12-14, ADR-094)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur.
Identifiant `vg5000`. Même processeur vidéo que l'Alice (section
`[ef9345]`) : ni bitmap ni sprite matériel, sprites en caractères
redéfinis ; processeur Z80. Tranche : profil, deux modes (ceux de
l'Alice), exports natifs et Z80, programme d'exemple sur cassette `.k7`,
vérification dans MAME ; export BASIC dans la tranche suivante
(`[vg5000-basic]`, ADR-095, qui suit la recommandation de l'ADR-094).

**Sources** (lues le 2026-12-14) :

- **MAME 0.264** `src/mame/philips/vg5k.cpp` (le pilote s'appelle `vg5k`) :
  Z80 à `XTAL(4'000'000)` ; RAM en `$4000` : 16 Ko par défaut, options
  `32K` et `48K` (`-ramsize`, extension installée en `$8000`) ; EF9345 par
  les ports d'E/S `map(0x8f, 0x8f).w(ef9345_offset_w)` (adresse) et
  `map(0xcf, 0xcf).rw(ef9345_io_r, ef9345_io_w)` (donnée ; registre = bits
  2–0 de l'adresse, `XQR` = bit 3) ; interruption `irq_timer` périodique
  de **20 ms**, ligne tenue **100 µs** ; état d'attente simulé sur M1 ;
  écran `set_refresh_hz(50)`, `set_size(336, 300)`, zone visible
  336×270 ; `PALETTE` de 8 entrées ; ROM `vg5k11.bin` (BIOS `v11`, CRC
  `a6f4a0ea`) et `vg5k10.bin` (BIOS `v10`, CRC `57983260`, **`BAD_DUMP`**),
  `charset.rom` (CRC `b2f49eb3`, **`BAD_DUMP`**) ; pilote marqué
  `MACHINE_NOT_WORKING` ; cassettes `.k7` seulement.
- **MAME 0.264** `src/lib/formats/vg5k_cas.cpp` : format `.k7` (en-tête
  synchronisé par `$D3`, données par `$D6` ; taille d'un bloc = longueur lue
  4 octets avant le premier `$D6` + 20).
- **ROM 1.1 et 1.0 désassemblées** (`z88dk-dis`, extraction temporaire sous
  `target/verify/`, supprimée) : démarrage en `$1000`, taille de la RAM
  par écriture et relecture, pile en haut de la RAM ; `IX` = `$47FA` ;
  table d'initialisation de l'EF9345 en `$1179` (TGS, MAT, PAT, DOR,
  ROR) ; interruption `RST $38` (`IM 1`) en `$0038` : appel du crochet
  `$47D0` (30 × `RET`), `DEC (IX+0)`, et une fois sur 10 (rechargé de
  `IX+2` = 10) test **et remise à 0** du bit 0 de `IX+1` (`$47FB`) ; s'il
  était à 1, **recopie de toute la page** depuis la copie en RAM
  (`$4000`, 2 octets par cellule, commandes `KRG`, `MAT` réécrit) ;
  toujours `INC (IX+6)` (`$4800`), puis `EI`/`RET` (`$0186`) ; mêmes
  adresses dans les deux versions. `SETET`/`SETEG` (`$0D85`) : pointeur
  auxiliaire, bloc 3 (ET = G'0) ou bloc 2 (EG = G'10), commande `OCT`
  `$34`, puis `IX+1` = 1. `CSAVE` (`$1EC1`–`$1F27`) : 10 × `$D3`, en-tête
  de 22 octets (`$4810`), 10 × `$D6`, données, 10 × `$00` ; en-tête : type,
  nom sur 6 octets, 9 octets mis à 0 (`$1C45`, l'octet 13 recevant le
  drapeau de lancement automatique), adresse, longueur, somme des
  données sur 16 bits, poids faible d'abord.
- **Triceraprog**, « VG5000µ, arrangement de la mémoire vidéo »
  (<https://triceraprog.fr/en/vg5000m-arrangement-de-la-memoire-video.html>) :
  organisation de la mémoire vidéo du VG 5000 et usage qu'en fait la ROM
  (source secondaire, confiance moyenne ; chaque fait retenu est confirmé
  par la ROM désassemblée ou par une mesure).
- **ROM de l'utilisateur** : `vg5k.zip` (jeu de MAME) dans
  `Philips/VG5000`, lu **en place** par `-rompath`.

**Mesures** (sondes de `sprite-verify vg5000` en mode sonde, MAME 0.264,
2026-12-14, BIOS `v11` et `v10`, 16, 32 et 48 Ko) : écran « VG 5000 BASIC
version 1.1 / 13758 octets disponibles / Ok! » sur marge cyan ;
registres après le démarrage : `TGS` = `$00`, `MAT` = `$6E`, `PAT` =
`$F7` (**codes courts**), `DOR` = `$13`, `ROR` = `$08` ; `$47FA`… :
compteur, `$47FB` = `$00`, `$47FC` = `$0A`, `$47FD` = `$6E` ; début du
programme BASIC `$49FC` ; haut de la mémoire `$7FFC`, `$BFFC`, `$FFFC` et
pile `$7FBE`, `$BFBE`, `$FFBE` (16, 32, 48 Ko : l'extension est vue) ;
mémoire vidéo : page en codes courts dans les blocs 0 et 1, 8 octets dans
le bloc 3 (jeu ET), blocs 2 et 4 à 7 vides. `CLOADM` est refusé
(« Opérande mal adapté ») : `CLOAD"NOM"` charge un fichier de type `'M'` à
l'adresse de son en-tête, sans le lancer (« Trouvé:NOM ») ; le script
lance la lecture (`play()`). Le compteur `$4800` avance d'environ
**3 par image** dans MAME : la ligne d'interruption reste active 100 µs,
plus longtemps que la routine quand elle ne recopie pas l'écran (la
routine est donc reprise ; effet propre à l'émulation, sans conséquence
pour les sprites).

**Décisions** (`profiles::vg5000`, `ef9345`) :

- mêmes **modes, jeux et règles que l'Alice** (`sw-bichrome` : G'0,
  G'10, G'11 dans les blocs 4, 6, 7, `DOR` = `$34`, 300 caractères ;
  `sw-quadrichrome` : Q4 à Q7 dans les blocs 4 à 7, `DOR` = `$13`,
  400 caractères ; cellule entière opaque ou transparente ; positionnement
  à la cellule ; palette de 8 couleurs) : même circuit, mêmes blocs
  libres ; les constantes et la construction des modes sont **partagées**
  (`ef9345::BICHROME_UPPER`, `QUADRICHROME_UPPER`, `sprite_mode`) ;
- le BASIC laisse l'EF9345 en **codes courts**, où G'11 et les
  quadrichromes sont inaccessibles (fiche) : le programme passe en
  **codes longs** (`PAT` = `$77`), page dans les blocs 0 à 2 (le bloc 2
  des caractères de `SETEG` est écrasé ; ceux de `SETET`, bloc 3, restent),
  et éteint le curseur (`MAT` = `$2E` : bit 6 à 0, sinon l'EF9345
  complémente la cellule du pointeur principal ; marge cyan conservée) ;
- **recopie de l'écran par la ROM** : le programme masque les
  interruptions pendant sa préparation, remet à 0 le bit 0 de `$47FB`,
  écrit la page, puis **rétablit les interruptions** et ne fait plus
  rien qui passe par l'écran du BASIC ; la routine d'interruption de la
  ROM continue de tourner (compteur `$4800`) ; écarté : masquer les interruptions pour toujours (le
  système ne tourne plus), écrire dans la copie en RAM (codes courts
  seulement, sans G'11 ni quadrichrome) ;
- routines **relogeables** (sauts relatifs seulement, aucune variable ;
  `LD A,I` garde `IFF2` pour rendre les interruptions telles qu'à
  l'entrée) ; `IX` préservé (l'interruption de la ROM l'emploie) ;
- programme d'exemple en `$5000` (au-dessus du programme BASIC vide), fini
  avant `$7E00` (sous la pile du BASIC de 16 Ko) : le plus gros exemple
  possible (400 caractères) occupe 8 078 octets, il tient dans le VG 5000
  de base : **pas d'option `memoire`** ; l'exemple fonctionne aussi avec
  les extensions.

**Formats** : `vg5000-chars` (`.vgc`, `.vgf` : **mêmes octets** que
`.alc`, `.alf` d'`alice-chars`, fonction commune `ef9345_chars_export`) ;
`vg5000-asm` : routines `vg5000_chars` et `vg5000_draw` (Z80, sjasmplus,
192 octets ; attente de la fin de chaque commande, bit 7 de R0, par
`IN ($CF)` après `OUT ($8F),$20` ; interruptions masquées pendant
l'appel), `exemple.asm` dont le binaire (`sjasmplus --raw`) est
**identique** aux octets de `exemple.k7` construite par l'éditeur à
partir du code pré-assemblé (374 octets, `VG5000_EXAMPLE_CODE`), d'une
table de paramètres, des caractères et de la première frame ; `CLOAD"SPRITE"`
puis `CALL 20672` (`$50C0`).

**Vérification** (`sprite-verify vg5000`, 2026-12-14, MAME 0.264 sans
fenêtre ; à 3 s de temps émulé, frappe de `CLOAD"SPRITE"` et lecture de
la cassette ; quand la zone chargée a la somme attendue, frappe de `CALL
20672` ; dès que le Z80 est sur la boucle finale, 100 images d'attente ;
contrôles : compteur `$4800` avancé d'au moins une unité par image,
`$47FB` à 0, processeur dans la boucle ou l'interruption ; mémoire relue
et comparée au binaire de sjasmplus ; capture de 336×270 comparée
**entièrement** (90 720 pixels) au modèle `native::ef9345::Screen`
réglé comme le programme, lui-même confronté à la peinture directe de
l'image éditée) :

| Cas | Contenu | Machines | Résultat |
|---|---|---|---|
| `bichrome-32` | 32×20, paires de couleurs (0,7) (1,6) (3,4) (2,5), motif et inverse, cellules unies et transparente | BASIC 1.1 et 1.0, 16 Ko | **0 pixel différent** |
| `bichrome-40` | 40×30, diagonales, cellules transparentes | 1.1, 16 Ko | **0 pixel différent** |
| `quadrichrome-12` | 12×20, 4 couleurs par cellule, cellule de 2 couleurs et transparente | 1.1 et 1.0, 16 Ko | **0 pixel différent** |
| `bichrome-bords` | 32×20 aux quatre coins et au centre, deux positions refusées (rien d'écrit) | 1.1, 16 Ko | **0 pixel différent** |
| `quadrichrome-bords` | 12×20, mêmes bords et refus | 1.0, 16 Ko | **0 pixel différent** |
| `bichrome-plein` | 320×240, 300 caractères (G'0, G'10, G'11 pleins), 6 878 octets | 1.1 en 16, 32 et 48 Ko | **0 pixel différent** |
| `quadrichrome-plein` | 160×240, 400 caractères (Q4 à Q7 pleins), 8 078 octets | 1.1 en 16 Ko, 1.0 en 48 Ko | **0 pixel différent** |
| `recopie` | 32×20, puis bit 0 de `$47FB` mis à 1 par le script | 1.1, 16 Ko | **0 pixel différent** avant ; après 30 images, **2 667 pixels différents** (page réécrite par la ROM, qui a remis le bit à 0) : cas négatif attendu |

13 exécutions, mémoire chargée identique au binaire dans toutes, boucle
atteinte dans toutes (de 23,0 à 61,4 s de temps émulé, surtout la
cassette), 297 interruptions comptées en 2 s après la boucle, `$47FB` = 0.
Aucun processus `mame` restant (`ps`) ; répertoires de travail sous
`target/verify/vg5000/` seulement, sans ROM.

**Désaccords et réserves** :

- ROM 1.0 et `charset.rom` marquées **`BAD_DUMP`** dans MAME, pilote
  **`MACHINE_NOT_WORKING`** : la vérification ne dépend d'aucun caractère
  de la ROM (toutes les cellules sont redéfinies) et les résultats sont
  identiques avec les deux ROM ; la rangée de service et le texte du BASIC
  peuvent différer du matériel ;
- MAME n'applique pas `BUSY` (section `[ef9345]`) ; l'attente est faite
  comme l'exige la fiche ;
- la fréquence de l'interruption (20 ms) et sa durée (100 µs) sont celles
  de MAME ; l'origine matérielle du signal n'est pas vérifiée (la
  solution retenue n'en dépend pas : elle coupe la recopie par le
  drapeau, quelle que soit la cadence) ;
- un programme qui revient au BASIC ou affiche par `PRINT` remet le
  drapeau à 1 : la page de sprites est alors réécrite en codes courts
  (cas `recopie`) ; couleurs du signal, ratio des pixels non mesurés ;
  rien d'essayé sur matériel.

### [vg5000-basic] Philips VG 5000 — programme BASIC qui dépose un bloc de code Z80 et l'appelle par `CALL` (`vg5000-basic`, demande de l'utilisateur, 2026-12-14, ADR-095)

**Sources** : ROM 1.1 et 1.0 de l'utilisateur (jeu `vg5k.zip` de MAME,
lu en place par `-rompath`, jamais copié ni extrait dans le dépôt ; voir
`[vg5000]`) ; MAME 0.264 (pilote `vg5k`, `-ramsize 16K`, `32K`, `48K`) ;
**mesures** par des sondes Lua lancées par `sprite-verify` : texte tapé
par `natkeyboard`, variables du BASIC, mémoire du programme relue dans
l'émulateur, ROM désassemblées dans l'émulateur (jamais écrites dans le
dépôt ; les copies temporaires sous `target/verify/` ont été effacées),
sondes d'écriture sur les ports `$8F`/`$CF` et sur `$47FB`. Aucun autre
fichier de ROM n'a été ouvert.

**BASIC et mémoire** (mesurés, ROM 1.1 et 1.0 identiques sauf mention) :

| Fait | Mesure | Conséquence |
|---|---|---|
| Accès à l'EF9345 | la table des mots-clés n'a **ni `OUT` ni `INP`** ; `POKE`, `PEEK`, `CALL`, `USR` présents | famille A du manuel : bloc de code machine en `DATA`, appelé par `CALL` (famille D de l'Alice impossible) |
| Mots-clés | table en `$209E`, mêmes octets dans les deux ROM : **96** mots, jetons `$80` (`END`) à `$DF` (`MID$`) ; `?` → `$94` (`PRINT`) ; caractères `$30`–`$3B` recopiés sans recherche de mot-clé | tokeniseur de l'éditeur (`basic::vg5000::KEYWORDS`, `crunch`) |
| Numéros de ligne | après `GOTO`, `GOSUB`, `RESTORE`, `THEN` (et `GO TO`, `GO SUB`, listes de `ON … GOTO`) : `$0E` + 2 octets poids faible d'abord, espaces supprimés ; `GOTO 0` reste en ASCII | `basic::vg5000::line_ref` |
| Nombres | `&"hhhh"` lu (0 à 65 535) ; `POKE 40000,1` et `CALL 40000` refusés (« Appel de fonction incorrecte ») ; `POKE -25536,1` écrit en `$9C40` ; même borne pour `PEEK` et `CLEAR` | `DATA` décimales ; adresses ≥ `$8000` écrites négatives (`signed`) |
| `CALL a` | `JP a` écrit en `$47D3` ; à l'entrée `DE` = a (mesuré `DE` = 28672 pour `CALL 28672`), `HL` = pointeur du texte (`$0FAD` dans les deux ROM) | le code retrouve B dans `DE`, rend `HL` |
| Variables | `TXTTAB` `$488E` (= `$49FC`), `CURLIN` `$488C` (`$FFFF` en mode direct), `$4895` = début de la pile et des chaînes (`MEMSIZ` − 50 au démarrage), `MEMSIZ` `$491F` = `$7FFC`, `$BFFC`, `$FFFC` (16, 32, 48 Ko), `VARTAB` `$49D8`, `ARYTAB` `$49DA` | contrôle de la RAM par `PEEK(18719)+256*PEEK(18720)` ; fin de la vérification par `CURLIN` |
| `CLEAR n,h` | `CLEAR 50,28671` : `MEMSIZ` = `$6FFF`, `$4895` = `$6FCD` | `CLEAR 50,B−1` protège le bloc |
| Ligne tapée | **129** premiers caractères gardés (tampon `$4898`–`$4918` ; la ROM 1.0 valide la ligne au 130ᵉ) ; `65529 END` rangé, pas `65530` | lignes ≤ 129 caractères, numéros ≤ 65 529 |
| Taille d'une variable simple | `ARYTAB` − `VARTAB` = **54** octets pour 9 variables (6 chacune) | `VARIABLE_SIZE` = 6 |
| Cassette | `CSAVE"NOM"` : en-tête de type `' '`, adresse `TXTTAB`, longueur `VARTAB` − `TXTTAB` ; `CLOAD"NOM"` range le programme au `TXTTAB` courant, refait les liens, affiche « Trouvé:NOM » | `native::vg5000::k7_basic` |
| ROM et EF9345 | après `CALL` et retour au BASIC, une boucle qui n'affiche rien : 0 écriture dans l'EF9345 et 0 mise à 1 du bit 0 de `$47FB` en 10 s ; tout `PRINT` ou retour à « Ok! » met le bit à 1 | programme fini par `N GOTO N`, aucun `PRINT` après `CALL B` |

**Programme en mémoire** : pour chaque ligne, adresse de la suivante (2
octets, **poids faible d'abord**), numéro (2 octets, poids faible
d'abord), texte tokenisé, `$00` ; fin = deux octets nuls (lignes tapées par
les sondes, toutes reproduites par
`basic::vg5000::tests::crunch_matches_the_rom`).

**Décisions** (`basic::vg5000`, `export::Vg5000Basic`) : voir ADR-095 ;
`CLEAR 50,B−1` ; bloc B collé sous le `MEMSIZ` de départ de la RAM visée
(`memoire`) : code Z80 indépendant de son adresse (316 octets d'entrée +
192 octets de `vg5000_chars`/`vg5000_draw` inchangés), descripteur,
caractères `.vgc`, table des sprites, frames `.vgf`, lu depuis des `DATA`
décimales avec somme de contrôle ; `POKE B+9,fond:CALL B` (préparation) ;
sous-programme `GOSUB` : code 3 si un argument est négatif, non entier
ou au-delà de 255, sinon `CALL B+2` et `R=PEEK(B+10)` (0 affiché, 1 hors
de l'écran, 2 sprite ou frame inexistant) ; place : `TXTTAB` + programme
+ 9 × 6 octets de variables + 256 de pile + 50 de chaînes ≤ B − 1,
contrôlée à l'export pour `memoire` et, pour 32 et 48, au lancement
(`MEMSIZ` du démarrage).

**Vérification** (`sprite-verify vg5000-basic`, 2026-12-14, MAME 0.264
sans fenêtre) : programme `.bas` tapé (ligne par ligne) ou `.k7` chargé
par `CLOAD"SPRITE"` ; mémoire `TXTTAB`–`VARTAB` comparée au texte
tokenisé par l'éditeur ; lignes de test (codes rangés par `POKE B-40+k,R`
dans l'espace des chaînes, rempli de `$FF` avant `RUN`) tapées avant la
boucle finale ; attente que `CURLIN` reste 30 images sur la boucle
finale, puis 100 images observées : écritures sur les ports de l'EF9345,
écritures de `$47FB`, interruptions (compteur `$4800`) ; `VARTAB`,
`ARYTAB`, `MEMSIZ`, pile relevés ; codes et capture (336×270, 90 720
pixels) comparés au modèle (`native::ef9345::Screen` : caractères et
frames encodés par `vg5000-chars`, `DOR`, fond, appels simulés d'après le
texte). Refus : message relevé dans la copie de l'écran en `$4000`,
retour au mode direct.

| Cas | Contenu | Exécutions | Résultat |
|---|---|---|---|
| `manuel` | `examples/spectrum-perso.rsprite` converti en bichrome (réparé), options par défaut : 33 lignes, 2 730 octets, bloc de 637 octets | 1.1, 16 Ko, tapé | programme identique, **0 pixel différent** (`RUN` → boucle : 8 s) |
| `bichrome` | 32×20 (2 frames) et 16×10 ; 13 codes (2, 2 : S = 9, F = 9 ; 3, 3, 3 : X = −1, X = 0,5, S = 0,5 ; 1, 1 : bord droit, bas ; 0 : coin bas droit ; 3 : X = 256 ; 0, 2 : second sprite, frame absente ; 1, 1 : X = 255, Y = 255) | 1.1 tapé, 1.0 `CLOAD` (2 803 octets) | identique, codes conformes, **0 pixel différent** |
| `quadrichrome` | 12×20 (2 frames) et 8×10, `ligne=100`, `pas=5`, sans exemple (fond noir) ; les 9 premiers codes | 1.0 tapé, 1.1 `CLOAD` (2 951 octets) | identique, codes conformes, **0 pixel différent** |
| `memoire32` | bichrome 320×80 (2 frames, trop grand pour 16 Ko), `memoire=32` : bloc au-delà de `$8000` (adresses négatives) | 1.1, 32 Ko, `CLOAD` (11 090 octets) | identique, `MEMSIZ` = `$B373` = B − 1, **0 pixel différent** |
| `refus-16k` | programme `memoire=48` | 1.1 16 Ko tapé, 1.0 16 Ko `CLOAD`, 1.1 32 Ko `CLOAD` (2 558 octets) | `MEMOIRE INSUFFISANTE (48 KO REQUIS)` affiché, retour au mode direct, `MEMSIZ` resté `$7FFC` ou `$BFFC` (`CLEAR` jamais exécuté) |
| `bichrome-plein` | 320×240, 300 caractères (G'0, G'10, G'11 pleins), `memoire=48` | 1.1, 48 Ko, `CLOAD` (24 340 octets) | identique, **0 pixel différent** (`RUN` → boucle : 54 s) |
| `quadrichrome-plein` | 160×240, 400 caractères (Q4 à Q7 pleins), `memoire=48` | 1.0, 48 Ko, `CLOAD` (25 897 octets) | identique, **0 pixel différent** (60 s) |
| `limite` | bichrome, `memoire=16`, projet qui laisse le moins de place : **9 octets** libres annoncés | 1.1, 16 Ko, `CLOAD` (10 532 octets) | identique, **0 pixel différent** ; `MEMSIZ` = B − 1, pile intacte |

12 exécutions (4 programmes tapés, 8 chargés par `CLOAD`), tous les
programmes identiques au texte tokenisé, 22 codes conformes (dans les deux
exécutions de chaque cas) ; dans les 9 exécutions affichées : boucle
finale avec **0 écriture** dans l'EF9345 et **0 demande de recopie**
(`$47FB` = 0) pendant 100 images, 298 à 300 interruptions comptées,
variables 54 octets comme prévu, `MEMSIZ` = B − 1, **0 pixel différent**
sur 90 720 ; message de refus dans les 3 autres. Durée totale : 42 s.
Aucun processus `mame` restant (`ps`) ; répertoires de travail sous
`target/verify/vg5000-basic/` seulement, sans ROM.

**Non-régression** (contre a9e55c3, arbre de travail temporaire sous
`target/`, supprimé ensuite) : 688 projets (172 modes × 4 tailles
importées d'un PNG), 2 073 commandes `validate`, `info`, `exporters` et
4 671 exports comparés, plus les projets d'exemple : 11 différences, toutes
dues à `vg5000-basic` (8 sorties `exporters` des projets VG 5000, listes
globales `exporters` avec et sans `--options`, 2 lignes de la matrice).

**Désaccords et réserves** :

- ROM 1.0 et `charset.rom` marquées `BAD_DUMP`, pilote
  `MACHINE_NOT_WORKING` (`[vg5000]`) : résultats identiques avec les deux
  ROM ; rien d'essayé sur matériel ;
- les durées (8 s, 54 s, 60 s de `RUN` à la boucle) sont celles de
  l'émulateur ;
- `DATA` décimales : environ 3,4 octets de programme par octet du bloc
  (moins pour des octets nuls) ; un écran plein de caractères exige une
  extension : 48 Ko pour les deux écrans pleins vérifiés ;
- un `PRINT` après `CALL B` ou un retour au BASIC relance la recopie de
  la ROM et efface les sprites (vérifié pour `vg5000-asm`, cas `recopie`
  de `[vg5000]`) : documenté, non testé ici.

### [exl100] Exelvision EXL 100 — sprites logiciels dans le mode graphique du TMS3556 (demande de l'utilisateur, 2026-12-14, ADR-096)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur.
Identifiant `exl100`. Processeur TMS7020 (famille TMS7000), processeur
vidéo Texas Instruments **TMS3556** à mémoire vidéo séparée, aucun sprite
matériel. Tranche : profil, un mode, exports natifs et TMS7020, programme
d'exemple, vérification dans MAME ; export BASIC dans une tranche
ultérieure (recommandation : ADR-096).

**Sources** (lues le 2026-12-14) :

- **Fiche préliminaire TMS 3556** (Texas Instruments, *Video Display
  Processor*, 14 pages numérisées en GIF par ti99.com :
  <https://www.ti99.com/exelvision/website/index.php?page=TMS3556-1>,
  pages 1 à 9 et 14 lues) : 320 × 250 points, 8 couleurs, 25 rangées de
  40 caractères de 8 × 10, 4 générateurs de 128 caractères, jusqu'à 64 Ko
  de mémoire, pointeurs auto-incrémentés `ACMP` et `ACMPxy`, bus `MP0` =
  bit de poids fort ; 15 registres d'écriture et un d'état : R0 pointeur
  (`RT` : registre, `AC` : registre suivant), R1 `COL` (poids faible de
  l'adresse), R2 `ROW` (poids fort), R3 état, R4 `CM1` (base de temps :
  `BT1` entrelacement…), R5 `CM2` (décodeur : `DC1` à `DC8`, dont `DC5`
  « mosaïque/alphanumérique du générateur 3 »), R6 `CM3` (`CT1` mode
  graphique, `CT2` mode texte, `CT4` accès coupé pendant l'affichage,
  `CT5`, `CT6`), R7 `CM4` (couleur de marge `BM GM RM` dans les bits 7 à
  5), R8 `BAMT`, R9 `BAMP`, R10 `BAPA`, R11 à R14 `BAGC0` à `BAGC3`, R15
  `BAMTF` ; initialiser le pointeur coûte 4 transferts, puis 1 par octet.
  **Mode graphique** : « chaque point programmable individuellement dans
  l'une des 8 couleurs », `CM4` sans effet, couleur de marge « définie
  dans la mémoire de page à la fin de chaque ligne » ; mode mixte ligne à
  ligne. Les formats détaillés sont renvoyés au *TMS3556 users manual*,
  **introuvable**.
- **ti99.com, pages Exelvision** : « Les composants »
  (<https://www.ti99.com/exelvision/website/index.php?page=composants> :
  mode graphique 320 × 250, 8 couleurs, sans contrainte de proximité,
  30 500 octets ; texte 25 × 40, 128 caractères redéfinissables ; 32 Ko de
  DRAM vidéo, option 64 Ko jamais commercialisée ; TMS7020 avec 128 octets
  de RAM interne et 2 Ko de ROM, 2 Ko de RAM statique dont la moitié pour
  le BASIC), « Organisation mémoire »
  (`index.php?page=organisation-memoire` : sous ExelBASIC, générateur 0 en
  `>0500`, générateur 1 de `>0A00` à `>0F00`, programme BASIC de
  l'utilisateur à partir de `>0F00`, fin de l'écran en `>7FFF` ; RAM du
  CPU : variables système en `>C000`, moniteur en `>C300`), « ExelBASIC »
  (`index.php?page=exelbasic` : `CALL EXEC(adresse,…)`, exemple
  `CALL POKE(50432,…)` puis `CALL EXEC(50432)` d'un code en `>C500` ;
  `CALL HRON`/`HROFF`, `PLOT`, `LINE`), « ExelBASIC+ »
  (`index.php?page=exelbasic2` : version qui « reconnaît 64Ko de mémoire
  utilisateur »). Sources secondaires de passionnés (confiance moyenne :
  chaque fait retenu est confirmé par la ROM ou par une mesure).
- **Exelmax** (manuel de l'assembleur, 60 pages,
  <https://p7398.webmo.fr/httpdocs/exelvision/website/telechargement/exelmax.pdf>) :
  syntaxe Texas Instruments (`>` hexadécimal, `%` immédiat, `@` direct,
  `*` indirect, étiquettes de 6 caractères, `AORG`, `BYTE`, `DATA`,
  `TEXT`, `EQU`, `END`).
- **MAME 0.264** `src/mame/ti/exelv.cpp` : TMS7020 « EXL » à
  4,9152 MHz, dont le code `>D7` est remplacé par **`LVDP`** (`imm8`
  ignoré, lecture de `P40` puis de `P36` dans `A`) ; TMS3556 sur les
  ports `>0124` (`P36`, lecture de VRAM), `>0125` (`P37`, registre),
  `>0128` (`P40`, initialisation de la lecture), `>012D` (`P45`,
  écriture de registre), `>012E` (`P46`, écriture de VRAM) ; cartouche en
  `>0200`–`>7FFF` ; RAM de 2 Ko en `>C000`–`>C7FF` ; pilote
  **`MACHINE_NOT_WORKING`** ; notes du pilote : « exelbas works »,
  « exelbasp Cyan screen, hangs at start » ; cassette sans moteur ni
  `.k7`. `src/devices/video/tms3556.cpp` et `.h` (interfaces
  « mostly guesswork full of hacks » selon leur auteur) : registres
  d'adresse = `(ROW << 8 | COL) + 1` (`+ 2` pour `BAGC0`–`BAGC3`) ;
  `CM3 >> 6` : 1 texte, 2 graphique, 3 mixte ; ligne graphique = 40 × 3
  octets (bleu, vert, rouge ; bit 7 à gauche) + 2 octets, couleur de
  marge suivante dans les bits 7–5 du premier ; image de 336 × 252 (marges
  de 8 colonnes et d'une ligne), palette `RGB_3BIT`. Le générateur 3
  mosaïque y est choisi par un bit de `CM4`, la fiche le place dans `CM2`
  (`DC5`) : **désaccord non tranché**, raison de l'exclusion du texte.
  `src/devices/cpu/tms7000/` (`tms7000op.cpp`, `7000dasm.cpp`) : jeu
  d'instructions et désassembleur, source des codes de
  `sprite_formats::tms7000`.
- **ROM de l'utilisateur** (répertoire `Exelvision`, lues en place par
  `-rompath` et `-cart`) : `exl100.zip` (jeu `exl100` de MAME : `exl100in.bin`,
  `exl100_7041.bin`), `EXELBAS.ROM` et `EXLBASPL.ROM` (32 768 octets ; 512
  octets de remplissage `>FF` puis les 32 256 octets des cartouches
  `exelbas` et `exelbasp` de la liste logicielle de MAME, SHA-1
  identiques). Désassemblage par le débogueur de MAME (`dasm`, sans
  fenêtre, fichiers sous `target/verify/`, supprimés) : routine de pointeur
  de la ROM interne en `>F920`–`>F96E` (dans `PUSH ST`/`DINT` ; lecture :
  `DECD`, `COL`, `ROW`, lecture fictive `P40` puis `P36`, `BAMP` écrit
  deux fois par `MOVP %>09,P45` ; écriture : pointeur = adresse) ; tracé de
  point en `>FB68` : masque pris dans la table `>80 >40 …` (bit 7 =
  point de gauche), groupe = x / 8, décalage 3 × groupe, ligne × `>7A`
  (122), puis trois `LVDP`/`MOVP A,P46` pour les bits de couleur 4, 2, 1 :
  **ordre bleu, vert, rouge et 122 octets par ligne confirmés par la ROM
  elle-même**, indépendamment de MAME ; la cartouche emploie aussi `MPY
  %>52` (rangée de texte de 82 octets) et `MPY %>A` (10 lignes par
  rangée).

**Mesures dans MAME** (sondes Lua de `sprite-verify exl100`, 2026-12-14) :

- ExelBASIC démarre (écran cyan, ligne d'état bleue « RADIAN ») ; état
  laissé : `CM1` = `>10`, `CM2` = `>C8`, `CM3` = `>C8` (**mode mixte**),
  `CM4` = `>C0`, `BAPA` = `>77FE`, `BAGC0` = `>0500`, `BAGC3` = `>0A00`,
  `BAMT` = `BAMTF` = `>FFFF` ; page du texte en `>77FE`.
- ExelBASIC+ (`EXLBASPL.ROM`) **ne démarre pas** dans MAME 0.264 (PC
  bloqué en `>FECB`, aucune écriture en VRAM en 20 s) : non vérifiable.
- `CALL HRON` → erreur 1, `CALL HRON(n)` → erreur 3 pour tout n essayé :
  le mode graphique du BASIC n'est pas atteint (hypothèse non prouvée :
  la page de 30 500 octets ne tient pas avec le programme BASIC dans
  32 Ko de VRAM).
- `CALL EXEC(50432)` d'un code écrit en `>C500` : exécuté, retour propre
  au BASIC ; rien d'autre n'est écrit par le BASIC en `>C400`–`>C7FF` ;
  `SP` = `>5C` à l'entrée (pile dans le fichier de registres).
- Clavier : la frappe par `natkeyboard` répète des touches ; touches de la
  matrice `X0`–`X7` de `exelv.cpp` tenues 0,15 s puis relâchées 0,25 s :
  fiable (`SHIFT` frappé seul avant `5` donne `(`, avant `#` donne `)`).
- Défaut de rendu de MAME 0.264 : `tms3556_device::draw_line` recopie la
  ligne par `memmove(ln2, ln, TOTAL_WIDTH)` avec `ln2 = &bmp.pix(line,
  1)` (colonne 1 de la même ligne) et une longueur en octets pour des
  points de 16 bits : les **168 premiers points** de chaque ligne de la
  capture sont décalés d'une colonne vers la droite. `sprite-verify`
  applique exactement cette transformation à l'image du modèle, et
  compare en plus la page relue en VRAM octet à octet (le point 168 perdu
  dans la capture y est vérifié). **Confirmé** par DCExel 2024.05.12
  (section `[exl100-dcexel]`) : ses captures des mêmes programmes sont
  identiques au modèle **sans** cette transformation (0 pixel différent),
  et diffèrent de 5 263 à 5 487 pixels du modèle qui l'applique ; le
  décalage est bien propre à MAME.

**Décisions** :

- **Un mode, `sw-graphic`** : 320 × 250, palette imposée des 8 couleurs
  (index = code = 4 × bleu + 2 × vert + rouge, RVB tout ou rien comme
  `RGB_3BIT` de MAME ; signal réel non mesuré), transparence par masque,
  taille libre jusqu'à l'écran, grille 8 × 10 ; ratio des pixels non
  mesuré (carré).
- **Exclus** : texte et mosaïque (format des attributs non documenté,
  désaccord MAME/fiche sur `DC5`), mixte (mêmes règles de couleur, mais
  page partagée avec le BASIC : prévu avec l'export BASIC), entrelacement
  (non émulé), 64 Ko de VRAM (jamais vendus).
- **Programme d'exemple** en `>C500`–`>C7FF` (768 octets), lancé par
  `CALL EXEC(50432)`, page graphique en VRAM `>0100` (fin en `>7823`, sous
  32 Ko), `BAPA` écrit comme la cartouche (`COL`/`ROW` = adresse − 1),
  `CM3` = `>88` ; ne rend pas la main au BASIC (son programme en VRAM est
  écrasé). Chargement réel (cassette, `CALL POKE`) non traité dans cette
  tranche : dans MAME, le script écrit les octets en RAM.
- **Assembleur** : aucun assembleur TMS7000 installé (vasm sans module
  TMS7000 ; rien dans le répertoire de vbcc de l'utilisateur ni dans
  `/usr/local/bin`) ; mini-assembleur interne `sprite_formats::tms7000`
  (codes de la table du TMS7000, identiques au désassembleur de MAME),
  contrôlé par le désassemblage de MAME du code chargé.

**Vérification** : `sprite-verify exl100` (2026-12-14, MAME 0.264, pilote
`exl100`, ExelBASIC) : 4 cas (16 × 16 aux 8 couleurs et trous, programme
de l'export ; 13 × 9 aux bords, 2 positions acceptées et 2 refusées, marge
magenta ; 320 × 1 aux lignes 0, 125, 249 et une colonne refusée ; 48 × 16
de 388 octets, programme de 751 octets) : 160/160 instructions du
désassemblage de MAME identiques au listage de l'encodeur, RAM relue
identique au binaire, résultats des appels conformes, page de 30 500
octets relue en VRAM **identique** au modèle, **0 pixel différent** sur
84 672 dans chaque capture. Statut : **validé par émulateur** pour
`exl100-bitmap` et `exl100-asm` ; rien sur matériel ; pilote MAME
préliminaire. Contre-vérification (2026-12-14) dans **DCExel 2024.05.12**
(`sprite-verify exl100-dcexel`, section `[exl100-dcexel]`) : les 4 mêmes
programmes, déposés cette fois par un chargeur ExelBASIC **tapé**
(`CALL POKE` puis `CALL EXEC(50432)`), donnent **0 pixel différent** sur
l'image entière de DCExel (336 × 270) ; statut précisé : **validé par
émulateur (MAME 0.264 et DCExel 2024.05.12)**.

### [exl100-basic] Exelvision EXL 100 — programme ExelBASIC (demande de l'utilisateur, 2026-12-14, ADR-097)

Exporteur `exl100-basic` (exigence F81) : programme **ExelBASIC**
(cartouche `EXELBAS.ROM`) à taper, qui dépose par `CALL POKE` la routine
`EXLDRW` de `exl100-asm` (inchangée) et deux entrées TMS7020, construit
une **page mixte** du TMS3556 dans la VRAM libre et affiche par `CALL
EXEC`. ExelBASIC+ (`EXLBASPL.ROM`) ne démarre pas dans MAME 0.264 : hors
périmètre de cette tranche, mesuré et pris en charge ensuite dans DCExel
(section `[exl100-dcexel]`, ADR-098).

**Sources** : faits **mesurés** dans MAME 0.264 (pilote `exl100`,
`MACHINE_NOT_WORKING`, ROM et cartouche de l'utilisateur lues en place
par `-rompath` et `-cart`) par des sondes du mode sonde de
`sprite-verify exl100` (frappe touche par touche, relevés de la VRAM, de
la RAM, des registres du TMS3556 par une écoute du port `P45`) et par le
débogueur de MAME (`dasm` de la cartouche) ; rendu du mode mixte lu dans
`src/devices/video/tms3556.cpp` (MAME 0.264, `draw_line_mixed`,
`draw_line_text_common`, `interrupt_start_vblank`). Aucune documentation
d'ExelBASIC n'a été trouvée : tout ce qui suit est mesuré, pas lu.

**ExelBASIC** :

| Fait | Mesure | Conséquence |
|---|---|---|
| Programme | tokenisé **en VRAM** à partir de `>0F00` : `>80 >03`, longueur (2 octets, **poids fort d'abord**) de la suite ; par ligne : numéro (2 octets, **poids faible d'abord**), longueur `L` (comprise), jetons, `>00` ; lignes par numéro ; sentinelle `32767 END` = `FF 7F 03 86 00` | `basic::exl100::tokenize` ; vérifié octet à octet après la frappe |
| Jetons | `REM` `>82` (texte `CA n …`), `END` `>86`, `ON` `>91`, `GOTO` `>92`, `GOSUB` `>93`, `RETURN` `>94`, `CALL` `>95` (nom `CA n …`), `FOR` `>9B`, `NEXT` `>9C`, `IF` `>9D`, `ELSE` `>9E` (précédé d'un `>00`), `THEN` `>AA`, `TO` `>AB`, `STEP` `>AC`, `,` `>AD`, `;` `>AE`, `)` `>AF`, `OR` `>B0`, `AND` `>B1`, `<>` `>B3`, `<=` `>B4`, `>=` `>B5`, `=` `>B6`, `<` `>B7`, `>` `>B8`, `+` `>BA`, `-` `>BB`, `*` `>BC`, `/` `>BD`, `(` `>C0`, `INT` `>DF` ; `:` = `>00` ; espaces non rangés | `basic::exl100::KEYWORDS` |
| Nombres | `>C0 + n`, exposant (`>40` + puissance de 100), paires de chiffres BCD, paires nulles de fin omises : 5 → `C2 40 05`, 100 → `C2 41 01`, 255 → `C3 41 02 55`, 50432 → `C4 42 05 04 32`, 0 → `C2 00 00`, 0,5 → `C2 3F 50` | `basic::exl100::number` (entiers seulement) |
| Numéros de ligne | après `GOTO`, `GOSUB`, `THEN`, `ELSE` et dans la liste d'`ON … GOSUB` : `>CB` + 2 octets poids faible d'abord | idem |
| Variables | jeton = **rang** de la première frappe (`>20`, `>21`…) ; table des noms sous la page de texte (`>77FE`), créée à la frappe : `2 + Σ (1 + longueur)` octets ; au `RUN`, après le programme : table (rang, adresse) de 3 octets et valeurs de 9 octets (BCD), soit `12 n + 1` octets pour `n` variables numériques | place réservée ; vérifié : rien d'écrit au-delà |
| Ligne tapée | **80 caractères** gardés, numéro compris (le 81ᵉ remplace le 80ᵉ) ; numéros 1 à **32 766** (`32767` : `Err 1`) ; erreurs affichées `Err n` | lignes ≤ 80 caractères |
| `CALL POKE(a,o1,o2,…)` | écrit plusieurs octets dans la RAM du TMS7020 ; `CALL PEEK(a,V1,…)` les relit | dépôt du code et des frames, paramètres, code rendu |
| `CALL EXEC(a)` | traitement en `>43BC` de la cartouche : évalue l'adresse, `CALL *R79`, puis reprend ; **aucun paramètre** supplémentaire n'est lu | paramètres par `CALL POKE`, résultat par `CALL PEEK` |
| Pointeurs du TMS3556 | une routine qui déplace le pointeur (comme `EXLDRW`) appelée au milieu d'une ligne ou dans un `GOSUB` : le BASIC continue normalement (il repositionne le pointeur à chaque lecture du programme) ; `A` et `B` peuvent être détruits | code appelé sans précaution de plus que `EXLDRW` |
| Registres du TMS3556 pendant un programme | 235 000 écritures de registres de la frappe de `RUN` à la boucle finale, **aucune** de `CM3`, `CM4` ni `BAPA` (seulement `BAMP`, pointeurs) ; `CM3` = `>C8` (mode mixte) laissé par la cartouche | la page reste affichée tant que le programme tourne |
| Retour au BASIC | cas `retour` : boucle finale remplacée par `END` : 2 s après, l'écran montre toujours la page des sprites (0 pixel différent du modèle) ; le BASIC écrit sa page de texte (`>77FE`) sans la montrer | le programme ne rend pas la main (boucle finale) |
| RAM `>C500`–`>C7FF` | non employée par ExelBASIC (ADR-096) | code + tampon de frame |
| Pile | `SP` de `>5A` à `>5E` dans la boucle d'un programme ; `INIT` empile 8 octets, `DRAW` et `EXLDRW` 17 (plus le retour de `CALL EXEC`) | pile sous `>7F` (fin des 128 registres du TMS7020) |

Clavier (frappe touche par touche, `natkeyboard` peu fiable sur ce
pilote) : lettres, chiffres, `_ / ? + . # % ~ * < >` directs ; `SHIFT`
frappé **seul** avant la touche (verrouillage d'une frappe) donne
`- : , = ; ) ( " @ $` (sur `_ / ? + . # 5 3 % 6`) ; maintenir `SHIFT`
n'est pas fiable.

**Mode mixte du TMS3556** (MAME 0.264, `draw_line_mixed`) : la page est
une suite de **rangées de texte** (40 × 2 octets `nom_haut`, `nom_bas` +
2 octets, 10 lignes affichées) et de **lignes graphiques** (122 octets) ;
le premier octet de fin d'une rangée ou d'une ligne donne la couleur de
marge (bits 7–5) et le bit **`C/G`** (bit 4 : 1 = l'élément suivant est
une ligne graphique) ; en haut de l'image, `C/G` est remis à 0 : la page
**commence toujours par une rangée de texte** ; la couleur de marge et le
fond des caractères sont remis à `CM4` à chaque image. Caractère `>00 >20`
(générateur 0, espace, fond = marge) : rangée entière de la couleur de
marge (vérifié par la capture). Un `INIT` qui change `BAPA` au milieu
d'une image ne laisse aucune trace : le compteur de lignes de caractères
est remis à 0 à chaque image.

**Décisions** (`basic::exl100`, `export::Exl100Basic`) : voir ADR-097.
Code en `>C500` (447 octets) : `DRAW` (contrôle `ligne + h ≤ H`, appel
d'`EXLDRW` sur la frame du tampon et la bande, code dans `PRES` ;
`R3:R4` et `R5:R6` sauvés puis rendus, voir ci-dessous), `EXLDRW`
(193 octets, inchangée), paramètres `PX`, `PY`, `PRES`, `PF` (fond),
puis `INIT` et `TROW` (construction de la page : rangées d'espaces, bande
remplie, octets de fin et bits `C/G`, puis `CM3` = `>C8`, `CM4`, `BAPA`) ;
le **tampon de frame commence en `INIT`** (`>C5F9`, 519 octets) : la
préparation n'est appelée qu'une fois et la première frame déposée la
recouvre. Page placée sous la table des noms (32 octets laissés pour de
nouveaux noms), au-dessus du programme, de ses variables, d'une marge de
16 octets et d'une réserve (option `reserve`, 256 par défaut) : `T`
rangées de texte (au moins 2 ; `⌈T/2⌉` en haut), bande de `250 − 10 T`
lignes, `T` le plus petit qui tienne. Sous-programme : `R` = 3 si un
argument est négatif, non entier ou au-delà de 255, 2 si le sprite ou la
frame n'existe pas, sinon frame redéposée par les `CALL POKE` de son
sous-programme (aiguillage `ON K GOSUB`, en tranches `IF K>a AND K<b THEN
ON K-a GOSUB …` au-delà d'une ligne), `CALL POKE(PX,X,Y)`, `CALL
EXEC(DRAW)`, `CALL PEEK(PRES,R)` (0 affiché, 1 hors de la bande, rien
d'écrit). Refus à l'export : frame de plus de 519 octets, bande plus
basse que le plus haut sprite, programme trop grand pour la VRAM même
avec la plus petite page (10 lignes) — avec l'excédent et une piste.

**Vérification** (`sprite-verify exl100-basic`, 2026-12-14, MAME 0.264
sans fenêtre, `-debug -debugger none`) : chaque ligne du `.bas` frappée
touche par touche (0,1 s d'appui, 0,15 s de pause), attente que la
longueur du programme en VRAM change ; programme relu en VRAM comparé à
la tokenisation de l'éditeur ; lignes de test (`S=…:F=…:X=…:Y=…:GOSUB
d:CALL POKE(PRES,R)`) puis `RUN` ; écoute des écritures du CPU en `PRES`
(octet du bloc, code de `DRAW`, `R` de chaque ligne de test) ; bloc relu
et désassemblé par MAME dès son dernier octet écrit ; après les codes
attendus, 100 images d'observation, puis VRAM, RAM, page de texte du
BASIC (aucun `Err`) et capture (336 × 252, défaut de recopie des lignes
de MAME appliqué comme pour `[exl100]`).

| Cas | Contenu | Résultat |
|---|---|---|
| `manuel` | projet du manuel utilisateur : `examples/spectrum-perso.rsprite` converti en `sw-graphic` (réparé), options par défaut : 65 lignes, 4 461 caractères, 5 622 octets tokenisés ; page de 5 + 4 rangées, bande de 160 lignes ; frame de 516 octets | programme identique ; 201/201 instructions identiques ; 2 écritures conformes ; page de 20 258 octets identique ; variables dans la zone prévue, 0 octet changé ailleurs ; **0 pixel différent** (capture du manuel) |
| `bords` | 16 × 16 en 2 frames (8 couleurs, trous) et 13 × 9, exemple, `reserve=400` : 66 lignes, 4 277 caractères, 4 974 octets tokenisés ; bande de 160 lignes ; 9 lignes de test : (0, 0) → 0 ; coin bas droit → 0 ; X = 39 (2 groupes) → 1 ; Y = H − h + 1 → 1 ; S = 9, F = 2 → 2 ; S = −1, X = 1/2, Y = 256 → 3 | programmes (4 974 et 5 423 octets) identiques ; 201/201 instructions ; 17 écritures conformes ; page identique ; **0 pixel différent** |
| `limite` | 8 × 128 (516 octets, tampon de 519), sans exemple, `reserve=0` : 67 lignes, 5 664 octets ; 4 tests : (0, 0) → 0, (39, H − 128) → 0, X = 40 → 1, Y = H − 127 → 1 | identiques, 9 écritures conformes, page identique, **0 pixel différent** |
| `retour` | 13 × 9, exemple, boucle finale retapée en `END` (mesure) | programme identique ; 2 s après `END`, écran encore sur la page des sprites (0 pixel différent), page de texte du BASIC non affichée ; dans cette page (relue en VRAM), **rien après `RUN`** |

Refus de l'export vérifiés sans émulateur (même cible, cas `refus`, et
tests unitaires) : 8 × 129 (520 octets, tampon de 519) ; 8 × 127 en
3 frames (bande de 110 lignes, 17 de trop) ; 8 × 127 en 8 frames (VRAM :
2 105 octets de trop). 4 exécutions, 43 à 70 s chacune ; aucun processus
`mame` restant (`ps`) ; répertoires de travail sous
`target/verify/exl100-basic/` seulement, sans ROM.

**Registres du BASIC** (relevé par le cas `retour`) : une première version
de `DRAW` ne sauvait pas `R3:R4` (elle y range l'adresse de la frame ;
`EXLDRW` les rend tels qu'elle les reçoit). Tout s'affichait juste, mais
après `END` la page de texte du BASIC se remplissait de
`TAN(TAN(TAN(…` : ExelBASIC garde un pointeur dans `R3:R4` d'un
`CALL EXEC` à l'autre. `DRAW` empile donc `R5`, `R6`, `R3`, `R4` et les
rend ; la cible vérifie maintenant qu'aucun caractère ne suit `RUN` dans
cette page.

**Non-régression** (contre d5f4c75, arbre de travail temporaire sous
`target/`, supprimé ensuite) : 692 projets (173 modes × 4 tailles
importées d'un PNG), 7 457 commandes (`import-png`, `validate`, `info`,
`exporters`, exports, listes globales, matrices) dont 4 684 exports
comparés : 15 différences, toutes dues à `exl100-basic` (listes
`exporters` avec et sans `--options`, ligne EXL 100 de la matrice, et
pour les 4 projets EXL 100 la sortie `exporters` et l'export
`exl100-basic` absent de l'ancien binaire). Comparaison faite avant la correction
de `DRAW` (sauvegarde de `R3:R4`) ; les changements suivants ne touchent
que `basic/exl100.rs`, ses tests et `sprite-verify` (aucun autre
exporteur), et n'ont pas été recomparés.

**Désaccords et réserves** :

- pilote MAME `MACHINE_NOT_WORKING` ; rien sur matériel ; aucune
  documentation d'ExelBASIC consultée : jetons et dispositions relevés par
  sondes, **contre-vérifiés dans DCExel 2024.05.12** (section
  `[exl100-dcexel]` : mêmes programmes tapés, état sauvé relu, 0 pixel
  différent) ;
- **limite de 117 octets tokenisés par ligne** (`Err 27` à la frappe
  au-delà ; trouvée dans DCExel, confirmée dans MAME) : la première
  version de l'exporteur ne la connaissait pas ; une frame riche en zéros
  (noir opaque) pouvait donner des `CALL POKE` de 29 petits nombres
  (131 octets), refusés à la frappe : programme incomplet. Corrigé
  (section `[exl100-dcexel]`) ; les 4 cas ci-dessus n'avaient aucune
  ligne au-delà (programmes relus identiques) ;
- le programme est **tapé** : aucune image de cassette (`.wav`) n'est
  produite, MAME ne gérant ni moteur ni `.k7` pour ce pilote (ADR-096) :
  format non vérifiable ici ;
- `CALL POKE` en décimal : environ 4 octets de programme en VRAM par
  octet de frame ; la VRAM est partagée entre programme, variables et
  page : bande de 160 lignes pour les cas `manuel` et `bords`, 230 au plus en
  théorie, refus au-delà ;
- une frame est redéposée à chaque affichage (lent : dans le cas
  cas `bords`, de `RUN` à la fin des 100 images d'observation, 6 s pour le
  dépôt du code, la préparation et 7 frames de 132 et 76 octets) ;
  position au groupe de 8 points ; pas de sauvegarde du fond ;
- retour au BASIC (`END`, erreur) : la page des sprites reste affichée,
  le BASIC travaille « en aveugle » ; le programme finit donc par une
  boucle ;
- **ExelBASIC+** (`EXLBASPL.ROM`) : ne démarre pas dans MAME 0.264 ;
  mesuré depuis dans **DCExel 2024.05.12** et pris en charge par l'option
  `cartouche=basicplus` (section `[exl100-dcexel]`, ADR-098).

### [exl100-dcexel] Exelvision EXL 100 — contre-vérification dans DCExel, ExelBASIC+ (demande de l'utilisateur, 2026-12-14, ADR-098)

Cible `sprite-verify exl100-dcexel` (exigence F82) : les cas de
`exl100` (`exl100-asm`) et de `exl100-basic` rejoués dans un second
émulateur, **DCExel 2024.05.12** (Daniel Coulom, <http://dcexel.free.fr>,
Windows, sous wine 9.0) ; mesure et prise en charge d'**ExelBASIC+**
(`EXLBASPL.ROM`), qui ne démarre pas dans MAME 0.264.

**Licence de DCExel** (notice de l'archive) : usage privé ; les fichiers
et captures produits par DCExel sont exclusivement à usage privé ;
rediffusion de l'émulateur seulement par lien vers son site. Donc :
l'exécutable est extrait de l'archive de l'utilisateur
(`~/Emulations/Exelvision/dcexel_20240512.zip`, lue en place) dans
`target/verify-cache/exl100-dcexel/dcexel/` (recréé à chaque exécution,
jamais dans le dépôt ni les archives) ; cartouches copiées dans ce dossier
le temps d'une exécution puis effacées ; captures et états sauvés gardés
sous `target/verify/exl100-dcexel/` ; **aucune capture ni aucun fichier de
DCExel dans le dépôt ou les manuels** : les résultats ne sont rapportés
qu'en texte.

**Pilotage** (comme dcmoto, `[thomson-video]`) : serveur Xephyr isolé
(`:70`, 1280 × 1024), préfixe wine jetable, souris et clavier par XTest
(pilote Python `dcx.py`). Démarrage : boîte « A propos » (licence) fermée
par OK ; **Outils → Paramètres** : « Accélération matérielle » décochée
(cochée, DirectDraw lisse l'image verticalement : 11 041 pixels de
couleurs intermédiaires au premier essai) ; taille 100 %, VRAM de 32 Ko
(« Ram VDP 64K » décochée, réglage par défaut), processeur à 2 455 kHz
(défaut) ; **Outils → Périphériques** : cartouche chargée (« Charger »,
boîte de fichiers), « Hardreset », OK. Frappe : **Fichier → Simuler le
clavier** → fichier texte (fins de ligne CR LF ; le premier caractère du
fichier est perdu, d'où une ligne vide en tête) ; la touche Échap
(réinitialisation de DCExel) n'est jamais envoyée. Capture :
`import -window root` du serveur Xephyr. État : touche **F11**
(« Sauver état ») : fichier `dcexel01.mrx` relu (format non documenté :
RAM `>C000`–`>C7FF` à l'octet `>7E4`, VRAM de 32 Ko à `>1AFE4`, image de
la cartouche à `>2AFE4`, relevés en déposant des octets connus ; la
cartouche sert de témoin).

**Image** : 336 × 270 points (8 + 320 + 8 colonnes, 10 + 250 + 10
lignes : DCExel montre 10 lignes de marge en haut et en bas, MAME une
seule), doublée exactement (carrés 2 × 2 uniformes, vérifiés un à un) à
partir du point (2, 21) de la fenêtre ; 8 couleurs RVB tout ou rien
(`RGB_3BIT`), comme le profil. **Pas de décalage** des 168 premiers points
de chaque ligne : les captures sont comparées au modèle brut (0 pixel
différent) ; le même modèle décalé comme MAME en diffère de 5 263 à
5 487 pixels : le défaut est propre à MAME (`[exl100]`).

**Limite de 117 octets tokenisés** (`Err 27`) : un chargeur dont une ligne
`CALL POKE` de 27 petits nombres (122 octets) a été refusée à la frappe
(cas `largeur-320` : sprite absent, 688 pixels différents) a fait mesurer
la limite : 117 octets tokenisés (fin `>00` comprise, sans numéro ni
octet de longueur) acceptés, 118 refusés par `Err 27`, pour un
`CALL POKE` comme pour une affectation `A=1+1+…` (même nombre d'arguments
accepté ou refusé selon la taille des nombres : c'est bien la taille qui
compte), sous ExelBASIC dans DCExel **et dans MAME 0.264** (même frappe),
et sous ExelBASIC+. En mode direct, la limite est plus basse (`Err 27`
dès 19 valeurs). **Correction de `exl100-basic`** : les `CALL POKE` sont
coupés aussi à 117 octets (`Dialect::max_tokens`), `tokenize` refuse une
ligne plus longue ; seules changent les lignes qui étaient refusées
(programmes jusque-là incomplets : frames riches en zéros, noir opaque) ;
cas `noir` ajouté à `exl100-basic` (MAME : programme relu identique,
page identique, 0 pixel différent) et à cette cible.

**ExelBASIC+** (mesures dans DCExel ; état sauvé relu) :

| Fait | Mesure | Conséquence |
|---|---|---|
| Démarrage | « exelbasic + » dans la bande d'état, curseur rouge ; MAME 0.264 reste bloqué | DCExel seul référence |
| Programme | même format qu'ExelBASIC (en-tête `80 03`, longueur, lignes, sentinelle), mais en **`>0FDD`** : `>0F00`–`>0F4F` = ligne en cours de frappe, `>0F50`–… = ligne tokenisée en cours, puis quelques dessins de caractères et le tampon d'affichage des nombres | `Dialect::ExelBasicPlus::program_start` |
| Jetons | identiques pour tous les mots employés (`REM`, `END`, `STOP`, `PRINT`, `ON`, `GOTO`, `GOSUB`, `RETURN`, `CALL`, `FOR`, `NEXT`, `IF`, `ELSE`, `THEN`, `TO`, `STEP`, `OR`, `AND`, `INT`, opérateurs) ; `FRE` ajouté (`>E7`) | même table ; test `tokenize_matches_the_vram_of_exelbasic_plus` (436 octets identiques) |
| Nombres, numéros de ligne, variables | même codage ; table des noms sous `>77FE`, `2 + Σ (1 + longueur)` octets ; au `RUN`, `12 n + 1` octets après le programme | idem ExelBASIC |
| Limites | 80 caractères (le 81ᵉ remplace le 80ᵉ) ; numéros jusqu'à 32 766 (`32767` : `Err 1`) ; 117 octets tokenisés | idem |
| Page de texte | `>77FE` (adresse lue dans la RAM, `>C1DB`–`>C1DC`, et non plus constante dans la ROM ; VRAM de 32 Ko) | idem |
| Mémoire libre | `PRINT FRE(0)` = 26 518 pour un programme de 129 octets : exactement l'écart entre la fin du programme et le bas de la table des noms | calcul de la page inchangé |
| RAM du TMS7020 | ExelBASIC+ range en `>C2E0`–`>C5F7` une table de dessins de caractères (`0` à `DEL`, 10 octets chacun, de bas en haut) ; `>C5F8`–`>C7FF` restent libres (remplis de `>A5`, intacts après un programme à `FOR` et `GOSUB` imbriqués) | le bloc en `>C500` recouvre les dessins de `f` à `DEL` : sans effet sur le texte du mode texte (minuscules `a` à `h` affichées juste après écrasement de `>C500`–`>C509`, dessins de `f` et `g`) ; usage de la table non établi (probablement le texte en mode graphique) : signalé dans le manifeste |
| `CALL POKE`, `CALL PEEK`, `CALL EXEC` | mêmes noms (table des 16 sous-programmes à `>7592` de la ROM) ; comportement vérifié par les programmes complets | générateur inchangé |
| Registres, TMS3556 | avec `R3:R4` et `R5:R6` rendus par `DRAW`, les lignes de test qui suivent les affichages s'exécutent normalement ; la page mixte reste affichée jusqu'à la boucle finale (0 pixel différent) : rien n'indique une réécriture de `CM3`, `CM4` ou `BAPA` | idem |

Mots propres à ExelBASIC+ (`FRE`, graphisme, etc.) : non employés (le
programme n'en a pas besoin ; leur sémantique n'est pas documentée ici).

**Vérification** : `sprite-verify exl100-dcexel` (2026-12-14) :

- `exl100` : 4 cas (`export-16x16` 501 octets, `bords-13x9` 448,
  `largeur-320` 536, `grand-48x16` 751) déposés par un chargeur ExelBASIC
  tapé (lignes de `CALL POKE` ≤ 80 caractères et ≤ 117 octets
  tokenisés, puis `CALL EXEC(50432)` et `RUN`) : **0 pixel différent**
  sur 336 × 270, 15 à 20 s après le début de la frappe ;
- `exl100-basic`, cartouche ExelBASIC : cas `manuel`, `bords`, `limite`,
  `noir` (le cas `retour` reste propre à MAME) : programme, lignes de test
  et `RUN` tapés ; codes `R` contrôlés par le programme lui-même (une
  ligne de test dont le code diffère affiche une marque à un endroit où
  elle change l'écran) ; **0 pixel différent** ; état sauvé relu :
  programme tokenisé identique, page mixte identique octet à octet, rien
  d'écrit hors des variables, `DRAW` et `EXLDRW` intacts, tampon = dernière
  frame ;
- `exl100-basic`, **`cartouche=basicplus`**, cartouche ExelBASIC+ : mêmes
  4 cas, mêmes contrôles : programme relu en `>0FDD` identique, page
  identique, **0 pixel différent**.

Durée : 12 exécutions de 57 à 87 s (exécution complète du 2026-12-14 : 0 pixel différent dans les 12). Après chaque exécution, aucun
processus `wine`, `wineserver`, `dcexel` ni `Xephyr` restant (`ps`).

**Non-régression contre 601f242** (2026-12-14, CLI de 601f242 construite
dans un worktree temporaire sous `target/`, supprimé après) : 5 projets
EXL 100 (personnage du manuel, scène MSX1 et planche C64 converties,
16 × 16 et 32 × 32 vides), 4 langues, `exl100-basic` (défaut et
`exemple=non`, `reserve=0`), `exl100-asm`, `exl100-bitmap`, `code-c` :
sorties **identiques** pour 3 projets sur 5 ; seules diffèrent celles
des deux projets vides (frames de zéros), dont chaque ancien `.bas`
contient une ligne de 127 octets tokenisés (ligne 400 ou 410), refusée
par le BASIC (`Err 27`) : le programme d'avant ne pouvait pas être
tapé ; le nouveau a des lignes plus courtes, donc plus de lignes, une
bande un peu plus basse et les constantes du bloc qui en découlent.
`exporters --options` : une seule ligne nouvelle (`cartouche`) dans
chaque langue. Cibles MAME relancées après les modifications :
`sprite-verify exl100` (4 cas) et `sprite-verify exl100-basic` (5 cas
dont `noir`, plus les refus) : **RÉUSSI**, 0 pixel différent partout,
programmes relus identiques, 201/201 instructions désassemblées.

**Cassette** : non traitée. DCExel lit et écrit des cassettes (Outils →
Périphériques, « Cassette ») dans son propre conteneur ; le format
d'enregistrement d'ExelBASIC (`SAVE`) n'est pas établi depuis la ROM et
aucune documentation n'est disponible ; le déduire de fichiers écrits par
DCExel ne donnerait que le conteneur de DCExel, non diffusable et sans
référence matérielle. Les programmes restent à taper.

**Statuts** : `exl100-bitmap`, `exl100-asm`, `exl100-basic` (ExelBASIC) :
**validé par émulateur (MAME 0.264 et DCExel 2024.05.12)** ;
`exl100-basic` avec `cartouche=basicplus` : **validé par émulateur
(DCExel 2024.05.12)** ; rien sur matériel.

**Réserves** : DCExel est fermé (Windows, sans source) : son exactitude
n'est pas connue ; MAME et DCExel s'accordent sur ExelBASIC, ExelBASIC+
ne repose que sur DCExel ; format de l'état sauvé relevé, non documenté ;
usage de la table de caractères d'ExelBASIC+ en `>C2E0`–`>C5F7` non
établi.

### [aquarius] Mattel Aquarius et Aquarius II — sprites en blocs semi-graphiques (demande de l'utilisateur, 2026-12-14, ADR-099)

Machine absente du cahier d'inception : ajout demandé par l'utilisateur.
Identifiant `aquarius`, un mode `sw-blocks`. Tranche : profil (Aquarius
et Aquarius II), exports `aquarius-blocks` et `aquarius-asm`, programme
d'exemple sur cassette `.caq`, vérification dans MAME ; export BASIC dans
une tranche ultérieure (recommandation : ADR-099 ; fait : `[aquarius-basic]`, ADR-100).

**Sources** (lues le 2026-12-14) :

- **MAME 0.264** `src/mame/mattel/aquarius.cpp`, `aquarius.h`,
  `aquarius_v.cpp` : Z80 à 7,159 09 MHz / 2 ; ROM en `$0000`–`$2FFF`
  (région de 12 Ko mise à zéro : `$2000`–`$2FFF` lit 0 sur l'Aquarius),
  caractères en `$3000`–`$33FF`, couleurs en `$3400`–`$37FF`, RAM du
  BASIC en `$3800`–`$3FFF`, `$4000`–`$FFFF` par le connecteur
  d'extension (brouillage par le port `$FF`) ; ports `$FC` cassette et
  son, `$FD` synchro et mode CP/M, `$FE` imprimante, `$FF` clavier.
  Vidéo : `set_raw(7.15909_MHz_XTAL, 458, 0, 352, 262, 0, 232)` (PAL :
  312 lignes), table de 44 × 29 tuiles de 8 × 8 dont 2 tuiles de bord à
  gauche, en haut et à droite et 2 en bas (bas : 29 − 25 − 2), faites de
  `videoram[0]`/`colorram[0]` ; zone utile de 40 × 25 en tuile (2, 2) ;
  `aquarius_pens` : point à 0 = quartet bas (papier), point à 1 = quartet
  haut (encre) ; glyphes 8 × 8, 1 bit par point, bit 7 à gauche.
  Jeux : `aquarius` (BIOS `s2` par défaut, `aq_s2.u2` CRC `5cfa5b42` ; `s1`,
  `aq.u2` CRC `28d0fdbd` ; caractères `aq2.u5` CRC `e117f57c`),
  `aquariusp` (PAL, codeur TEA1002 à 8,867 238 MHz), `aquarius_ar` (arabe :
  caractères `xz-2120-1_v1.2.u5` de 4 Ko, réglage « Character ROM »
  (G)raphics par défaut ou (A)rabic), `aquarius2` (Radofin, parent
  `aquarius`, même configuration ; `aq2_1.rom` 8 Ko CRC `5cfa5b42`,
  `aq2_2.rom` **4 Ko CRC `c95117c6`** en `$2000`, `aq2.u5`).
  `src/devices/video/tea1002.cpp` (luminance, phase, amplitude, `m_tint`
  = −6°, conversion tronquée) : source des 16 valeurs RVB du profil.
  `src/lib/formats/aquarius_caq.cpp` : `.caq` = suite d'octets, chaque
  octet codé en un bit de départ 0, 8 bits de poids fort d'abord, 2 bits
  d'arrêt 1 ; bit 0 = 900 Hz, bit 1 = 1 800 Hz ; 0,5 s de silence.
  `src/devices/bus/aquarius/` : cartes `mini` (Mini Expander, **avec
  16 Ko par défaut**), `ram4`, `ram16`, `ram16p`, `ram32` (RAM depuis
  `$4000`, `$FF` au-delà).
- **ROM de l'utilisateur** (`~/Emulations/Retrobios/retrobios/bios/Mattel/Aquarius`,
  lues en place par `-rompath`) : `aquarius.zip`, `aquariusp.zip`,
  `aquarius_ar.zip` acceptés par `mame -verifyroms`. Le `aquarius2.zip`
  de ce répertoire est **refusé** : il contient `aq2_1.rom` = CRC
  `28d0fdbd` (ROM S1) et `aq2_2.rom` = 8 Ko CRC `5cfa5b42` (ROM S2) au
  lieu du BASIC étendu de 4 Ko. Le bon jeu est
  **`.variants/aquarius2.zip.e8ce522e`** (signalé par le coordinateur, seul
  fichier lu dans `.variants`) : `aq2.u5` `e117f57c`, `aq2_1.rom` 8 Ko
  `5cfa5b42` (= S2), `aq2_2.rom` 4 Ko `c95117c6` (SHA-1
  `6ee8571a93b9b371dfdd26334ae886a69c5b3daf`), accepté par `mame
  -verifyroms`. `sprite-verify aquarius` le passe à MAME par un **lien
  symbolique temporaire** `target/verify/aquarius/roms-aquarius2/aquarius2.zip`
  → ce fichier (variable `AQUARIUS2_ZIP` pour un autre chemin), répertoire
  placé avant le répertoire d'origine dans `-rompath`
  (`roms-aquarius2;…/Mattel/Aquarius` : le parent `aquarius.zip` reste lu
  en place) et supprimé à la fin de chaque exécution ; rien n'est copié.
  Aucune cartouche « Extended BASIC » (liste logicielle `aquarius_cart` :
  `extended basic.bin`, 16 Ko, CRC `0dba1241`) n'est présente.
- **Désassemblage des ROM S2 et S1** (z88dk-dis, extraction temporaire
  sous `target/verify/`, supprimée) : démarrage `$0000` → `$1FE1` → `$0041`
  (`SP` = `$38A0`, `CLS`, bloc de 81 octets copié en `$3803`) ; `$3803` =
  `JP` (crochet de `RST $38` et saut de **`USR`**, adresse en `$3804`–`$3805`
  = 14340–14341) ; `TXTTAB` en `$384F` (S2 : `$3901`, S1 : `$38FA`),
  `VARTAB` en `$38D6`, haut de la mémoire trouvé au démarrage en `$38AD`,
  `$384B` = haut − 50 ; contrôle « OM » en `$0BA9` ; S2 : recherche
  d'une ROM d'extension en `$2000` (signature, `$0141`) et saut en `$2010`
  par `$1FE8`. `CLS` (`$1E45`) : `$20` et couleur `$06` sur `$3000`–`$33FE`
  et `$3400`–`$37FE` ; texte dans les colonnes 1 à 38 des rangées 1 à 24
  (défilement `$1DFE`) ; **la rangée 0 n'est jamais écrite**.
  `PSET`/`PRESET`/`POINT` (`$1A4F`, `$1A4C`, `$1A68`) : x 0–79, y 0–71,
  cellule `$3028 + 40·(y / 3) + x / 2`, bit pris dans la table `$1ACA` =
  `01 02 04 08 10 40` d'indice `(y mod 3)·2 + x mod 2`, `$A0` écrit
  d'abord si la cellule n'est pas semi-graphique, couleurs non touchées.
  Tokeniseur `$04C0` (table des mots clés en `$0245`, jetons `$80`–`$CA`,
  identique en S1 et S2) ; saisie d'une ligne limitée à **72 caractères**
  (`$0DEA`). `CSAVE` (`$1C08`) : nom de 6 octets, synchronisation (12 ×
  `$FF`, `$00`, `$1BBC`), nom, synchronisation, octets `TXTTAB` à
  `VARTAB − 1` (`$1D38`), 15 × `$00`. `CLOAD` (`$1C2C`) : « Press <PLAY> »,
  attente de `RETURN`, synchronisation (6 × `$FF` au moins puis `$00`),
  nom comparé, lecture jusqu'au **dixième `$00` consécutif** (`$1D51`),
  `VARTAB` = adresse suivante, liens refaits (`$0480`).
- **BASIC étendu de l'Aquarius II** (`aq2_2.rom`, désassemblé par
  z88dk-dis après extraction temporaire sous `target/verify/`, supprimée ;
  rien d'écrit dans le dépôt) : signature en `$2000`, lancé par la S2 en
  `$2010` ; affiche « Extended BASIC », installe son crochet en `$3806`
  (`$2024`), garde `$3900`–`$3948` (sauts `C3` en `$390B`, `$390E`,
  `$393E`, variables `$3931`–`$3935`), range `$00` en `$3948` et pose
  **`TXTTAB` = `$3949`** (`$2036`), puis rend la main au BASIC S2
  (`$0402`). Table de mots clés en `$20B1` (fin `$80`) : `XOR`, `EDIT`,
  `LOCATE`, `MENU`, `CLS`, `LINE`, `CIRCLE`, `GET`, `PUT`, `DRAW`.
  Le reste (vidéo, ROM de caractères, `CLOAD`, `USR`, jetons `$80`–`$CA`)
  est celui de la S2 : `aq2_1.rom` a le CRC de la S2.
- **ROM de caractères** `aq2.u5` (lue en mémoire, rien d'écrit) : `$A0`–`$BF`
  et `$E0`–`$FF` = les 64 motifs de 2 × 3 blocs (colonnes de 4 points,
  rangées de 3, 2, 3 lignes ; bits haut gauche 0, haut droite 1, milieu
  2 et 3, bas gauche 4, bas droite 6 ; bits 7 et 5 à 1), conformes à la
  table de `PSET`. Autres codes : graphismes divers et ASCII, non retenus.
- **z88dk** `src/appmake/aquarius.c` (source secondaire) : même
  synchronisation et BASIC en `$3901`.

**Décisions** : mode unique `sw-blocks` (320 × 192, rangées 1 à 24) ;
contrainte générique `Constraint::Mosaic` (blocs unis, 2 couleurs et
masque uniforme par cellule) ; réparation assistée par couleur majoritaire
de chaque bloc ; ratio des pixels 12:7 (point de 1 / 7,159 09 MHz, pixel
carré NTSC à 135/11 MHz) ; pas de mode « caractères » (glyphes de la ROM
à recopier dans le dépôt) ; RAM 4 (défaut), 8, 20 ou 36 Ko (option
`memoire`) ; programme d'exemple relogeable lancé par deux lignes BASIC
(`USR`), car `TXTTAB` diffère entre S1 et S2.

**Mesures dans MAME** (sondes de `sprite-verify aquarius`, 2026-12-14) :
`TXTTAB` = `$3901` (S2), `$38FA` (S1) ; haut de la mémoire `$3FFF`,
`$4FFF`, `$7FFF`, `$BFFF` (sans carte, `ram4`, `ram16`, `ram32`) ;
`$384B` = haut − 50 ; **Aquarius II** (`aquarius2`) : écran « Extended
BASIC / Copyright © 1982 by Microsoft Inc. S2 », `TXTTAB` = `$3949`,
haut de la mémoire identique (`$3FFF` sans carte, `$7FFF` avec `ram16` :
MAME émule la même RAM de base que l'Aquarius ; la RAM de base du modèle
réel n'est pas établie par une source primaire), `$3803` = `JP $0697`
(vecteur de `USR` par défaut) ; mots clés tapés `XOR:EDIT:LOCATE:MENU:CLS:LINE:CIRCLE:GET:PUT:DRAW`
rangés en jetons **`$CF` à `$D8`** (dans cet ordre) ; `X=USR(0)`,
`POKE`, `PRINT PEEK(…)` donnent les jetons de la S2 (`$B5`, `$94`,
`$95`, `$C1`). `CLOAD` affiche « Press <PLAY> » puis « Press
RETURN key to start » ; une frappe envoyée avant ce message est perdue
(le script attend la fin de la frappe). Les deux lignes de lancement
**tapées** sont rangées octet pour octet comme les produit l'éditeur
(S2 et S1, liens compris). **Limite de mémoire** (4 Ko) : mesurée d'abord sur la S2 (1 613 octets
chargés admis, 25 de plus fonctionnent encore, 26 donnent « ?OM Error in
10 », 100 font écraser la pile par `CLOAD`), puis sur l'Aquarius II, dont
le programme commence 72 octets plus haut : l'éditeur borne désormais le
programme avec le `TXTTAB` de l'Aquarius II (`max_program`), soit
**1 541 octets** chargés pour 4 Ko, valables sur les trois ROM ; sur
l'Aquarius II, 1 541 + 25 octets fonctionnent, 1 541 + 26 échouent (même
marge de 25 octets que la S2) ; la S2 et la S1 gardent 72 et 79 octets de
plus.

**Cas vérifiés** (`sprite-verify aquarius`, MAME 0.264, ROM lues en place,
cassette `.caq` de l'export chargée par `CLOAD"SPRITE"` puis `RUN`, binaire
de sjasmplus identique à celui de la cassette ; mémoire relue de `TXTTAB`
à la fin, octet des refus compris ; capture de 352 × 232 comparée **en
entier**, bordure comprise, au modèle de l'écran et à la peinture directe
de l'image éditée) :

| Cas | Configurations | Pixels différents |
|---|---|---|
| `frappe` | lignes de lancement tapées : S2, S1, Aquarius II (4 Ko) | octets identiques (liens pour `$3901`, `$38FA`, `$3949`) |
| `petit` (16×16 : blocs, cellule unie, transparente, motif en L) | S2, S1, PAL, arabe (G), Aquarius II — 4 Ko | 0 |
| `motifs` (64×64 : 64 motifs, 32 codes canoniques, 16 encres et papiers dont 15) | S2, S1, Aquarius II — 4 Ko | 0 |
| `bords` (coins, centre, une colonne et une rangée de trop) | S2, S1, Aquarius II — 4 Ko ; refus relus `0x60` | 0 |
| `memoire-4` (320×120, 1 485 octets) | S2, S1, Aquarius II — 4 Ko | 0 |
| `limite` (remplissage jusqu'à 1 541 octets) | S2, S1, Aquarius II — 4 Ko | 0 |
| `plein` (320×192, 2 205 octets) | S2 8 Ko, S2 20 Ko, S1 36 Ko, Aquarius II 20 Ko | 0 |

Au total **24 exécutions** dans MAME (dont 3 frappes ; 7 sur l'Aquarius
II), 0 pixel différent, 0 non exécutée ; programme chargé en `TXTTAB` =
`$3949` et boucle atteinte en `$3A0A` sur l'Aquarius II. Les couleurs 0 et
15 (même noir dans MAME) et les 16 valeurs RVB du profil sont confirmées
par les captures.

**Non-régression** (contre e67aa1c, arbre de travail temporaire sous
`target/`, supprimé ensuite ; refaite après l'ajout de l'Aquarius II) :
692 projets (173 modes × 4 tailles importées d'un PNG), 7 461 commandes
dont 4 684 exports : aucune différence hors de la machine `aquarius` ; listes globales : `profiles`
gagne `aquarius` et son mode, `exporters` (avec et sans `--options`)
gagne `aquarius-blocks` et `aquarius-asm`, la matrice (Markdown et LaTeX)
gagne la ligne de l'Aquarius ; 3 projets d'exemple, 32 commandes :
aucune différence (première passe ; non refaite pour l'Aquarius II, qui
ne touche que le code de l'Aquarius).

**Statut** : `aquarius-blocks` et `aquarius-asm` **validés par émulateur**
(Aquarius S2 et S1, NTSC, PAL, arabe en jeu (G)raphics, **Aquarius II**
avec son BASIC étendu ; 4 à 36 Ko) ; matériel réel non vérifié ; commandes
du BASIC étendu (`LOCATE`, `CIRCLE`…) non employées ni vérifiées dans leur
effet (seuls leurs jetons sont relevés) ;
couleurs et ratio du signal réel non mesurés ; jeu arabe (A)rabic exclu
(il remplace les mosaïques `$A0`–`$BF`).

### [aquarius-basic] Mattel Aquarius et Aquarius II — programme BASIC sans code machine (`aquarius-basic`, demande de l'utilisateur, 2026-12-14, ADR-100)

**Sources** : ROM de l'utilisateur (voir `[aquarius]` ; jeu `aquarius.zip`
lu en place par `-rompath`, `aquarius2` par le lien temporaire vers
`.variants/aquarius2.zip.e8ce522e`, supprimé après chaque exécution) ;
ROM S2 et S1 (`aq_s2.u2`, `aq.u2`) **désassemblées** par `z88dk-dis`
après extraction temporaire sous `target/verify/`, supprimée ensuite
(rien dans le dépôt) ; **mesures** dans MAME 0.264 par une sonde Lua
lancée par `sprite-verify aquarius` (mode sonde `AQUARIUS_PROBE`) et par
la cible `aquarius-basic` elle-même.

**BASIC** (adresses de la ROM S2 ; routines identiques dans la S1) :

| Fait | Source | Conséquence |
|---|---|---|
| Table de dispatch des instructions en `$01D5` : `POKE` `$0B6D`, `CLEAR` `$0CCD`, `RESTORE` `$0C05`, `READ` `$08BE`, `END` `$0C21` | désassemblage | routines lues ci-dessous |
| `POKE`/`PEEK` : adresse convertie en entier de −32 768 à 32 767 (`$0682`), refus de `$0000`–`$2FFF` (`$0B88`) | désassemblage ; `POKE 12287,1` → « ?FC Error », `PEEK(-16385)` lit `$BFFF` (mesuré) | adresses ≥ `$8000` écrites négatives (`basic_address`) |
| `CLEAR n,h` : `MEMSIZ` (`$38AD`) = `h`, pile et chaînes en `h − n` (`$384B`), variables effacées, `RESTORE`, pile replacée ; `h` passe par `$067B` (refus des négatifs) | désassemblage ; `CLEAR 50,15000` → `MEMSIZ` 15 000, `$384B` 14 950 ; `CLEAR 50,40000` → « ?FC Error » (mesuré) | `CLEAR 50,M`, `M` ≤ 32 767 : avec 36 Ko, bloc au-delà de `$8000`, `M` = 32 767 |
| Contrôle « OM » (`$0BA9`) : pile − (`ARYEND` + 2c) ≥ 48 | désassemblage | marge de pile de 128 octets |
| Ligne tapée : 72 caractères (`$0DEA`) ; numéros ≤ 65 529 (« 65530 END » devient la ligne 6553) | désassemblage, mesuré | lignes ≤ 72 caractères, `ligne` ≤ 65 529 |
| `RESTORE n` : numéro en chiffres seulement (`$069C`) | désassemblage | `DATA` lues une fois, dans l'ordre |
| `CURLIN` `$384D` (`$FFFF` en mode direct), `TXTTAB` `$384F`, `VARTAB` `$38D6`, `ARYEND` `$38DA` | désassemblage, mesuré | fin de la vérification par `CURLIN` |
| BASIC étendu de l'Aquarius II : `XOR`, `CLS`, `LINE`, `GET`, `PUT` dans un `REM`, une chaîne ou des `DATA` restent du texte | mesuré (`aquarius2`) | texte des `REM` libre ; aucun mot clé étendu dans le code |
| Adresse sans RAM : lue comme une constante (122 sur la S2, 85 sur l'Aquarius II dans MAME) | mesuré | contrôle de la RAM par **deux** valeurs (85 puis 170) |
| Après `CLOAD`, `VARTAB` = `TXTTAB` + programme + 7 (fin de la cassette jusqu'au dixième nul) | mesuré dans les 13 chargements (826 à 15 539 octets, trois ROM) | `CLOAD_SLACK` = 7 dans l'estimation |

**Marge de mémoire** : cas `limite` (programme `memoire=4` annoncé à 2
octets libres), tapé sur l'Aquarius II et allongé d'une ligne `REM`
(`AQUARIUS_BASIC_PAD`) : il tourne encore avec 18 octets de plus ; avec
19, 20, 21, 23, 25, 32 ou 40 de plus, « ?OM Error » dans la boucle `FOR`
du sous-programme. L'estimation est donc prudente de 16 octets pour un
programme tapé, 9 pour un programme chargé par `CLOAD`.

**Cas vérifiés** (`sprite-verify aquarius-basic`, 2026-12-14 ; programme
tapé par `natkeyboard` ou chargé par `CLOAD"SPRITE"`, puis `RUN` ;
mémoire de `TXTTAB` à `VARTAB − 1` comparée au programme tokenisé par
l'éditeur pour le `TXTTAB` de la ROM — plus 7 octets nuls après
`CLOAD` ; `MEMSIZ` comparé au `CLEAR` du programme ; codes `R` rangés par
les lignes de test dans l'espace des chaînes ; capture de 352 × 232
comparée **en entier**, bordure comprise, au modèle de l'écran calculé
avec l'encodeur de `aquarius-blocks`) :

| Cas | Exécutions | Résultat |
|---|---|---|
| `manuel` (projet du manuel converti, options par défaut) | S2 4 Ko tapé ; Aquarius II 4 Ko `CLOAD` | 0 pixel |
| `codes` (32×16 à 2 frames, 16×16 ; 12 codes : inexistants, négatifs, non entiers, hors de l'écran, coins, `X` = 10⁹) | S2 tapé ; S1 `CLOAD` ; Aquarius II tapé — 4 Ko | codes conformes, 0 pixel |
| `motifs` (64×64, 64 motifs, 16 encres et papiers ; `ligne=1000`, `pas=5`) | S1, Aquarius II — 4 Ko `CLOAD` | 0 pixel |
| `limite` (2 octets libres annoncés) | Aquarius II `CLOAD` et tapé ; S2 et S1 `CLOAD` — 4 Ko | 0 pixel |
| `memoire-8` (320×64) | S2 8 Ko `CLOAD` | 0 pixel |
| `memoire-20` (320×192) | S2 et Aquarius II 20 Ko `CLOAD` | 0 pixel |
| `memoire-36` (320×192, 2 frames ; bloc en adresses négatives) | S1 et Aquarius II 36 Ko `CLOAD` | code conforme, 0 pixel |
| `refus-20k` (programme `memoire=36`) | S2 20 Ko `CLOAD` | « MEMOIRE INSUFFISANTE (36 KO REQUIS) » |
| `refus-4k` (programme `memoire=8`) | Aquarius II 4 Ko tapé | « MEMOIRE INSUFFISANTE (8 KO REQUIS) » |

Au total **18 exécutions** (5 tapées, 13 par `CLOAD` ; 8 sur l'Aquarius
II), 0 non exécutée, **0 pixel différent**, programmes en mémoire
identiques au programme tokenisé ; refus de l'éditeur (sans émulateur) :
320×192 refusé avec `memoire=4` (piste `memoire=8`) et `memoire=8` (piste
`memoire=20`), deux frames plein écran refusées avec `memoire=20` (piste
`memoire=36`). Capture du cas `manuel` (S2) : `aquarius-basic.png` du
manuel utilisateur ; refus `refus-20k` : `aquarius-basic-refus.png`.

**Non-régression** : contre 1f23bae (voir F84) : seules les sorties
qui listent ou produisent `aquarius-basic` changent.

**Statut** : `aquarius-basic` **validé par émulateur** (MAME 0.264 ; ROM
S2, S1, Aquarius II ; 4 à 36 Ko) ; matériel réel non vérifié ; contrôle
de la RAM par le dernier octet seulement.

### [atari-st] Atari ST / STE — sprites logiciels en bitplans (jalon 4)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Basse résolution | 320×200, 16 couleurs, 4 bitplans **entrelacés par mots** : pour chaque groupe de 16 pixels, mots des plans 0, 1, 2, 3 ; bit 15 = pixel de gauche ; 160 octets par ligne, 32 000 octets | haute (vérifiée dans Hatari) |
| Moyenne résolution | 640×200, 4 couleurs, 2 bitplans entrelacés, 160 octets par ligne ; pixels deux fois plus hauts que larges | haute (vérifiée dans Hatari) |
| Palette ST | 16 registres `$FF8240`–`$FF825E`, `0000 0RRR 0GGG 0BBB` (512 couleurs) ; XBIOS `Setpalette` (6), `Setcolor` (7) | haute |
| Palette STE | 4 bits par composante ; chaque quartet stocké avec le **bit de poids faible en tête** (`b3` = bit 0, `b2–b0` = bits 3–1) ; valeur ST `v` = niveau STE `2v` | haute (vérifiée dans Hatari avec des niveaux impairs) |
| Résolution | XBIOS `Getrez` (4), `Setscreen(-1, -1, rez)` (5), `Physbase` (2) | haute |
| Sprites | aucun sprite matériel ; blitter du STE non utilisé | haute |

Sources : Atari ST Internals (Data Becker, 1985), documentation XBIOS de
TOS <https://freemint.github.io/tos.hyp/en/xbios_screen.html>, listes des
registres vidéo ST/STE (<https://www.atari-forum.com/wiki/index.php?title=Hardware_registers_listing>).
Ces références n'ont pas été relues pendant cette passe : les règles ST
(disposition des bitplans, format de palette, appels XBIOS) et l'ordre des
bits de la palette STE sont **confirmés par l'exécution dans Hatari**.

Décision : modes `sw-low` et `sw-med` pour l'ST (`atari-st`) et l'STE
(`atari-ste`) ; largeur multiple de 16 (groupes de bitplans), position au
pixel près (la routine 68000 décale les données à l'exécution). La haute
résolution (640×400 monochrome) et le blitter restent prévus.

### [atari-stos] Atari ST / STE — programmes STOS Basic (2026-12-06, ADR-067)

Demande de l'utilisateur : générer des programmes STOS Basic pour l'Atari
ST et le STE, sur le modèle d'AMOS. Fichiers fournis (dans
`~/Emulations/Atari`, lus par `unzip -p`, jamais copiés dans le dépôt) :
`stoscompiler.zip` (« STOS and Compiler » : STOS Basic **2.6**,
`BASIC206.BIN`, chargeur `BASIC208.TOS`, compilateur, manuel numérisé) et
l'archive de la version française de Mandarin (quatre disquettes `.STX` :
STOS Basic **2.5**, `BASIC205.PRG`/`BASIC205.BIN`, jeux, accessoires,
disquette « TOS1.62_updater »). Sources de STOS 2.06 publiées par
Clickteam ([stos-source], `STOS206.zip`, SHA-256 `1fbade24…`, et
`STOSCompiler206.zip`, `6488ca16…`), lues hors du dépôt.

| Point | Valeur retenue | Source | Confiance |
|---|---|---|---|
| Fichier `.BAS` | `Lionpoulos`, mot long LPRG (source + banques), 16 mots longs (longueur du source avec le mot nul final ; banques 1 à 15 : type sur 8 bits + longueur sur 24 bits ; `$81` = données), source, banques ; gros-boutiste | [stos-source] (`BASIC.S`, `save`/`load`) ; 28 programmes de l'utilisateur | haute (27 fichiers sur 28 reconstruits à l'identique ; `ORBIT.BAS` a 368 octets sans objet après son source) |
| Lignes et jetons | longueur paire (en-tête compris), numéro, jetons, `0` ; variable `$FA` (alignement, mot long : longueur du nom + `$80` pour `$`, `$40` pour `#`, `$20` pour un tableau ; nom en majuscules), entiers `$FE`, hexadécimaux `$FD`, binaires `$FB`, chaînes `$FC`, flottants `$FF` (non produits), branchements `$98`–`$9F` + mot long nul | [stos-source] (`tokenise`, `detok`) | haute (7 133 lignes sur 7 138 retokenisées à l'identique, 5 avec un flottant, 0 écart) |
| Table des mots-clés | 362 entrées à l'octet `$2B91` de `BASIC206.BIN`, `minitok` (25) à `$2B3C` ; identiques dans `BASIC205.BIN` ; jetons `$A0xx` et `$B8xx` à deux octets ; extensions `.EXA`, `.EXC`, `.EXF` lues pour la retokenisation | interpréteurs de l'utilisateur | haute |
| Particularités de la saisie | mot-clé reconnu en tête de nom (`TOTAL` = `to` + `TAL`), table `minitok` dans un nom (`COLOR` = `COL` + `or`), nombres qui sautent les espaces ; l'export n'écrit que des noms d'une lettre et vérifie le listing | [stos-source] ; retokenisation | haute |
| Banque de sprites | `$19861987`, positions des blocs basse/moyenne/haute (depuis l'octet 4), nombres d'images ; blocs de 8 octets (position, largeur/16, hauteur, point chaud) ; masque (1 = transparent) puis plans entrelacés ; `PALT` + 16 mots après la basse résolution ; type `$81`, multiple de 256 | manuel ([stos-manual], annexe F) ; `SPRITES.S` ; accessoire `SPRITE.ACB` | haute (7 banques réencodées à l'identique) |
| `.MBK` | `Lionpoubnk`, numéro (mot long), type et longueur, banque | `BASIC.S` (`savembk`) ; `.MBK` des disquettes | haute |
| Couleurs | ST : `palette` (16 valeurs ; la routine masque par `$777`, 512 couleurs) ; STE : `colour i,$xyz`, valeur passée telle quelle à XBIOS `Setcolor` : mot du registre du STE, 4 096 couleurs | [stos-source] ; capture Hatari | haute (niveaux impairs vus dans les captures STE) |
| Taille des sprites | tampon de dessin `sizebuf` = 2 500 mots (`(largeur/16 + 1) × hauteur × plans`) ; au-delà, débordement (`getdecor`/`absolu`) | `SPRITES.S` ; marque `SpBuff` de `SPRIT101.BIN` (2.5 et 2.6) ; sondes Hatari | haute pour la règle ; l'affichage au-delà dépend de la mémoire écrasée |
| Lancement | `AUTOEXEC.BAS` du dossier courant lancé au démarrage (`cd11`) ; `BASIC208.TOS` fixe le chemin `\STOS` et charge `BASIC???.BIN` | `BASIC.S` ; Hatari | haute |
| Longueur des lignes | `loadasc` lit 500 octets (499 caractères) ; tampon tokenisé de 736 octets ; l'export s'en tient à 255 caractères | `BASIC.S` | haute (marge propre au générateur) |

Sondes de taille (`STOS_SIZE`, banque construite sans les limites de
l'export ; Hatari, ST, STOS 2.6) : 64×64, 128×128, 128×150, 128×199,
192×128 et 256×64 en basse résolution affichés sans écart (au-delà de
2 500 mots à partir de 128×128 : débordement sans effet visible ici),
256×150 et 320×200 (basse) et 640×200 (moyenne) **jamais affichés**.
Décision : l'export refuse tout sprite de plus de 2 500 mots, en donnant
la hauteur maximale à sa largeur (basse résolution : 16 et 32 → 200,
48 → 156, 64 → 125, 96 → 89, 128 → 69, 320 → 29 ; moyenne : jusqu'à
80 → 200, 96 → 178, 128 → 138, 320 → 59, 640 → 30).

Vérification `sprite-verify stos-tokens` (sans émulateur) puis
`sprite-verify stos` (Hatari 2.4.1 dans Xephyr ; ST : `tos.img`, TOS 1.02
USA ; STE : `TOS v2.06 (1991)(Atari)(Mega-STE)(FR).img`) le 2026-12-06 :
programme exporté, ligne de repères `plot` insérée avant la boucle,
lancé comme `AUTOEXEC.BAS` depuis une disquette **temporaire** avec STOS
(effacée après chaque cas), ou chargé en tapant `load` dans l'éditeur de
STOS depuis la disquette `.ST` exportée placée telle quelle dans le
lecteur B ; captures comparées point par point à l'écran attendu.

| Cas | Machine, mode | Contenu | Résultat |
|---|---|---|---|
| `st-basse` | ST, `sw-low` | 48×21, STOS 2.6 | 0 pixel différent |
| `st-moyenne` | ST, `sw-med` | 48×21 | 0 |
| `st-anim` | ST, `sw-low` | 32×16, 2 frames, chacune vue | 0 |
| `st-stos25` | ST, `sw-low` | 48×21, STOS 2.5 de Mandarin | 0 |
| `ste-basse` | STE, `sw-low` | 48×21, niveaux impairs (`colour`) | 0 |
| `ste-moyenne` | STE, `sw-med` | 48×21, niveaux impairs | 0 |
| `st-tampon` | ST, `sw-low` | 48×156 (2 496 mots) | 0 |
| `ste-tampon` | STE, `sw-med` | 112×156 (2 496 mots) | 0 |
| `st-asc-mbk` | ST, `sw-low` | `load` du `.ASC` puis du `.MBK` (lecteur B), `run` | 0 |
| `st-bas-b` | ST, `sw-med` | `load` du `.BAS` (lecteur B), `run` | 0 |

Repli STE prévu par la demande (TOS 1.62 de la disquette de mise à jour) :
non nécessaire, et impossible avec ce fichier : la disquette
« TOS1.62_updater » ne contient pas de TOS mais `STOSNEW.PRG` et
`STE_FIX.PRG`, une mise à jour de STOS 2.5 pour le STE (non essayée). Le
STE a été vérifié avec la TOS 2.06, STOS 2.6.

Statut : « validé par émulateur » (ST et STE, basse et moyenne
résolution). Non vérifiés : matériel réel, STE avec TOS 1.06 ou 1.62,
STOS 2.5 sur STE, haute résolution (non proposée). Disquettes MSX
(`native::fat12` commun) identiques à l'octet près : `cmp.py` contre le
CLI de 4bcd9ce, 1 599 exports identiques, 0 différent, 159 refus
identiques.

### [archimedes-vidc] Acorn Archimedes — VIDC1 sous RISC OS (jalon 5)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Modes | 9 : 320×256, 16 couleurs, 160 octets par ligne ; 12 : 640×256, 16 couleurs, 320 octets ; 13 : 320×256, 256 couleurs, 320 octets (valeurs lues par `OS_ReadVduVariables`) | haute (mesurées dans MAME) |
| Ordre des pixels | **pixel de gauche dans les bits de poids faible** (quartet faible en 4 bpp ; fiche VIDC § 6.3.2) ; mots petits-boutiens | très haute (fiche, vérifiée) |
| Adresse de l'écran | `OS_ReadVduVariables`, variable 148 (`ScreenStart`) ; dépend de la mémoire allouée (`&1FEC000` sur l'aa310 émulé) | haute |
| Palette | 16 registres de 12 bits (R = D0–3, V = D4–7, B = D8–11) ; `VDU 19,l,16,r,g,b` garde les 4 bits forts ; affichage `v × 17` | très haute (fiche, MAME, vérifiée) |
| 256 couleurs | bits 0–3 du pixel → registre (R0–2, V0–1, B0–2) ; bits 4, 5, 6, 7 → R3, V2, V3, B3 ; palette par défaut de RISC OS : registre i = (R (i&3)\|(i&4), V i&3, B (i&3)\|((i&8)>>1)) | très haute (fiche ; 256/256 valeurs vérifiées) |
| Sprites matériels | aucun, hormis le pointeur (32 pixels, 2 bpp, 3 couleurs) | très haute (fiche § 6.3.5) |

Sources : fiche technique du VIDC (Acorn, 1986)
<https://archive.computerhistory.org/resources/text/Acorn/Acorn_VIDCdatasheet.pdf>,
RISC OS PRM (chapitre VDU), code de MAME `acorn_vidc.cpp`
<https://github.com/mamedev/mame/blob/master/src/devices/machine/acorn_vidc.cpp>,
<https://en.wikipedia.org/wiki/VIDC1>.

Décision : modes `archimedes/sw-mode9`, `sw-mode12` et `sw-mode13` (ce
dernier avec la palette fixe par défaut de RISC OS). Le **mode 15**
(640×256, 256 couleurs) est refusé par l'A310 émulé (« Bad screen mode »,
mémoire écran de 80 Kio) : il reste prévu, de même que les registres
« teinte » reprogrammés et le format natif Sprite de RISC OS. Rapport des
pixels : carré nominal (XEig = YEig) en modes 9/13, 1:2 en mode 12.

### [msx2plus-yjk] MSX2+ — SCREEN 12 (YJK) du V9958 (jalon 5)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Groupes | 4 pixels horizontaux alignés sur 4 ; un octet par pixel : Y du pixel en bits 7–3 ; bits 2–0 : K bas, K haut, J bas, J haut (octets 0 à 3) ; J et K signés sur 6 bits | très haute (grauw, vérifiée dans openMSX) |
| Couleur | R = Y + J, V = Y + K, **B = (5Y − 2J − K + 2) / 4** (division tronquée), bornées à 0…31 ; 19 268 couleurs distinctes (même nombre avec ou sans le `+ 2`) | haute : formule d'openMSX (`BitmapConverter.cc`, `yjk2rgb`), dont le commentaire indique un arrondi différent de la fiche du V9958, confirmé sur turbo R (issue openMSX n° 1394) ; mesurée par la ligne d'étalonnage |
| Activation | R#0 = `&0E` (G7), R#1 = `&40`, R#2 = `&1F`, R#8 = `&08`, R#9 = `&80` (212 lignes), **R#25 = `&08`** (YJK, YAE = 0) | haute (vérifiée) |
| VRAM | 256 octets par ligne, adresse 256 × ligne + x ; A16–A14 dans R#14, puis octet bas et `(A13–A8) \| &40` sur le port `&99`, données sur `&98` | très haute (V9938/V9958, vérifiée) |
| Rendu d'openMSX | niveaux 5 → 8 bits **non linéaires** (0, 11, 21, 30, … 247, 255) ; capture brute 320×240, écran 256×212 en (36, 14) | mesurée (openMSX 19.1) |

Sources : <https://map.grauw.nl/articles/yjk/>, V9958 Technical Data Book
(registre 25), code d'openMSX
<https://github.com/openMSX/openMSX/blob/master/src/video/BitmapConverter.cc>
et <https://github.com/openMSX/openMSX/issues/1394>.

Décision : mode `msx2plus/sw-yjk` (couleur directe 5-5-5 limitée par la
contrainte `YjkGroups` : un groupe est entièrement opaque ou entièrement
transparent, et ses couleurs doivent partager une chrominance). La
réparation assistée uniformise le masque du groupe puis choisit la
chrominance minimisant l'erreur. Désaccord consigné : la formule de la
fiche technique (sans arrondi) diffère d'un niveau de bleu pour certains
triplets ; l'éditeur suit openMSX et la mesure. SCREEN 10/11 (YJK + YAE)
reste prévu ; sprites matériels : voir [msx2plus-sprites].

### [msx2plus-sprites] MSX2+ et turbo R — sprites matériels en mode 2 (2026-11-26)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Sprites du V9958 | identiques à ceux du V9938 : mode 2, 32 sprites, 8 par ligne, une couleur par ligne (bits EC, CC, IC), table de couleurs 512 octets avant la table d'attributs, palette de 16 entrées parmi 512 | très haute : fiche technique du V9958 (Yamaha, 1988 : seuls les registres R#25–R#27, le YJK et le défilement horizontal sont ajoutés) ; vérifiée dans openMSX 19.1 sur les deux machines |
| Combinaison OU (CC) | même règle que sur MSX2 : un sprite combiné n'apparaît que sur les lignes où un sprite de plan inférieur à CC = 0 est présent (modèle d'openMSX, voir [v9938]) | haute (vérifiée dans openMSX sur les deux machines) |

Décision : le mode `hw-sprite-m2` du MSX2 (constante
`msx2::HW_SPRITE_M2`) est repris tel quel par `msx2plus` et `msx-turbo-r`,
avec les exporteurs `msx2-sprites` et `msx2-rom` (octets identiques à ceux
du MSX2, test `msx2_hw_sprites_are_shared_by_msx2plus_and_turbo_r`). La
cartouche d'exemple programme le VDP directement (Graphic 4) ; sur turbo R
elle s'exécute en Z80, mode dans lequel le BIOS lance une cartouche (voir
[msx-turbo-r]).

Vérification (2026-11-26) : `sprite-verify msx2plus` et `sprite-verify
turbor` exécutent, après SCREEN 12, les cartouches de `sprite-verify msx2`
(trois sprites, une couleur par ligne, palette personnalisée) et
`msx2-or` (combinaison OU, comparée au rendu de scène de l'éditeur) sur
openMSX 19.1, machines C-BIOS MSX2+ et Panasonic FS-A1GT (BIOS réel) :
**0 pixel différent** dans les quatre cas.

### [msx2plus-bitmap] MSX2+ et turbo R — SCREEN 5 à 8 (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Modes bitmap du V9958 | Graphic 4 à 7 identiques à ceux du V9938 (registres de mode, organisation de la VRAM, palette 512 couleurs, SCREEN 8 en `GGGRRRBB`) tant que le YJK est coupé (R#25 bit YJK = 0) | très haute : fiche technique du V9958 (le YJK ne s'applique qu'à Graphic 7, avec R#25) ; vérifiée |
| R#25 au lancement d'une cartouche | YJK coupé : la cartouche d'exemple `msx2-bitmap-asm` n'écrit pas R#25 | haute : vérifiée sur C-BIOS MSX2+ et sur le BIOS réel du FS-A1GT (SCREEN 8 affiché en `GGGRRRBB`) ; un programme qui aurait activé le YJK avant devrait remettre R#25 à 0 |

Décision : les constantes `msx2::SCREEN5` à `SCREEN8` sont reprises par
`msx2plus::MODES` (donc par `msx-turbo-r`), avec les exporteurs
`msx2-bitmap` et `msx2-bitmap-asm` (octets identiques à ceux du MSX2, test
`msx2_modes_are_shared_by_msx2plus_and_turbo_r`).

Vérification (2026-11-28) : `sprite-verify msx2plus` et `sprite-verify
turbor` exécutent aussi les cartouches de `sprite-verify msx2-sw` (sprite
masqué en deux positions sur un fond à motif, palette de test) dans les
quatre modes, sur openMSX 19.1 (C-BIOS MSX2+ ; Panasonic FS-A1GT) :
**0 pixel différent** dans les huit cas.

### [msx2plus-yae] MSX2+ et turbo R — SCREEN 10/11, YJK + palette (2026-11-28)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Registres | R#0 = `&0E` (Graphic 7), R#25 = `&18` (bits YJK et YAE) ; VRAM : 256 octets par ligne, un par pixel | très haute : fiche technique du V9958 (Yamaha, 1988) ; vérifiée |
| Octet | bit 3 = attribut A ; A = 1 : couleur de palette, index = bits 7–4 ; A = 0 : couleur YJK, Y = bits 7–4 (Y 5 bits **pair**) ; bits 2–0 : chrominance du groupe de 4 (K bas, K haut, J bas, J haut), toujours présente | très haute : fiche du V9958 ; code d'openMSX (`BitmapConverter`, mode YAE) ; vérifiée |
| Couleurs | YJK : formule de [msx2plus-yjk] à Y pair, **12 499** couleurs distinctes (décompte exhaustif avec la formule d'openMSX ; 19 268 en SCREEN 12) ; palette : 16 parmi 512 (3 bits par composante, comme le MSX2) | haute (décompte calculé, formule vérifiée) |
| Niveaux affichés par openMSX | palette 3 bits `v` → niveau 5 bits `v << 2 \| v >> 1` du même convertisseur que le YJK (mesuré : 0, 39, 82, 115, 155, 186, 224, 255 = niveaux YJK 0, 4, 9, 13, 18, 22, 27, 31) | haute (mesure openMSX, identique sur les deux machines) ; non vérifié sur matériel |
| SCREEN 10 / SCREEN 11 | même registre, même mémoire, même affichage ; ils ne diffèrent que par les instructions graphiques du BASIC (index de palette en SCREEN 10, octets bruts en SCREEN 11) | haute (documentation MSX2+ ; l'éditeur ne produit pas de BASIC) |

Décision : un seul mode `sw-yae` (« SCREEN 10/11 ») pour `msx2plus` et
`msx-turbo-r`, en couleur directe 5-5-5 avec la contrainte
`Constraint::YjkPalette` et la palette du sprite comme 16 couleurs de
palette (codes 3-3-3). Un pixel est un pixel de palette si sa couleur est
exactement celle d'une entrée (première égale), sinon un pixel YJK.
Masque choisi pour ne jamais altérer la chrominance du décor : groupe
transparent conservé ; groupe contenant un pixel YJK entièrement opaque ;
groupe de pixels de palette masqué pixel par pixel avec le masque `&07`
(bits 7–3 remplacés, bits de chrominance de l'écran gardés). Exporteurs
`msx2plus-yae` (`.yae` masque/octet, au format de `msx2-bitmap` en SCREEN 8,
et `.pal`) et `msx2plus-yae-asm` (routine `msx2_bmp_draw`, cartouche avec
R#25 = `&18`) ; module `sprite_hardware::yae`, ADR-046. Les scènes ne
vérifient pas la règle des groupes (limite documentée). Modifier une entrée
de palette dans l'éditeur recolore les pixels de cette couleur (une seule
édition annulable).

Vérification (2026-11-28) : `sprite-verify msx2plus` et `sprite-verify
turbor` (cible `msx2plus-yae`, openMSX 19.1, C-BIOS MSX2+ et Panasonic
FS-A1GT) : sprite 48×16 avec groupes YJK, mixtes, de palette masqués et
transparents, trois positions dont deux qui se chevauchent, fond YJK de
chrominance non nulle (`&52`) ; ligne d'étalonnage (gris de palette 0–7,
Y pairs à J = K = 0, Y impairs par J = 1) ; comparaison exacte de l'écran
256×212 au modèle de la VRAM décodé : **0 pixel différent** sur les deux
machines. Tests : `yjk::tests::yae_even_luma_and_attribute`,
`yae::tests::groups_positive_and_negative`,
`validate::tests::yae_groups_positive_and_negative`,
`native::msx2plus::tests::yae_reference_vector`,
`convert::tests::rgba_to_screen_10_11_is_compliant`.

### [msx-turbo-r] MSX turbo R — mêmes modes que le MSX2+ (jalon 5, 2026-11-23 ; vérifié le 2026-11-26)

| Point | Valeur retenue | Confiance |
|---|---|---|
| VDP | **V9958** avec **128 Kio** de VRAM, comme le MSX2+ | très haute : configurations openMSX 19.1 `Panasonic_FS-A1ST.xml` et `Panasonic_FS-A1GT.xml` (`<version>V9958</version>`, `<vram>128</vram>`, identiques à `C-BIOS_MSX2+.xml`) |
| Processeur | R800 (jeu d'instructions Z80 plus multiplications) et Z80 de compatibilité ; **une cartouche est lancée en mode Z80** (relevé d'openMSX : `get_active_cpu` = `z80`), la cartouche d'exemple passe en mode R800 ROM par `CHGCPU` (`&0180`, A = `&81`) si la version du BIOS (`&002D`) vaut au moins 3 | très haute (vérifiée, FS-A1GT émulé) ; correction de l'hypothèse antérieure « le BIOS démarre en mode R800 », vraie pour le BASIC mais pas pour l'appel d'une cartouche |
| Accès au VDP depuis le R800 | le contrôleur S1990 ralentit les accès aux ports `&98`–`&9B` pour respecter la cadence du V9958 : la routine `yjk_draw`, sans attente, enchaîne ses `OUT` sans perte | haute : vérifiée dans openMSX 19.1 (réglage `too_fast_vram_access` = `real`, qui émule la perte des accès trop rapides) ; non vérifiée sur matériel |
| Modes | ceux du MSX2+ : SCREEN 12 (`sw-yjk`, voir [msx2plus-yjk]), sprites matériels en mode 2 (`hw-sprite-m2`, voir [msx2plus-sprites]) SCREEN 5 à 8 (voir [msx2plus-bitmap]) et SCREEN 10/11 (`sw-yae`, voir [msx2plus-yae]) | très haute (même VDP) |

Correction du cahier : aucun mode 512×512 en 256 couleurs ; le V9958
plafonne à 512×212 (424 lignes entrelacées) en 16 couleurs et à 256×212 en
256 couleurs (SCREEN 8) ou en YJK.

Décision : la machine `msx-turbo-r` réutilise les modes du MSX2+
(`msx2plus::MODES`) et ses exporteurs. Jusqu'au 2026-11-26, un **statut
propre à la machine** (`Exporter::status_for`, comme le TI-99/4A pour
`msx1-patterns`) l'empêchait d'hériter du statut du MSX2+ :

- `msx2plus-yjk` et `msx2plus-rom` : **validés par émulateur** depuis le
  2026-11-26 (surcharges de `status_for` retirées : même statut que sur
  MSX2+) ; les octets sont identiques à ceux du MSX2+ (test
  `turbo_r_shares_msx2plus_yjk_bytes_with_its_own_status`).

Vérification : `sprite-verify turbor` lance la cartouche de
[msx2plus-yjk] sur la machine openMSX Panasonic FS-A1GT (ou FS-A1ST),
**deux fois** : telle que le BIOS la lance (Z80), puis avec passage en
mode R800 ROM (`YjkExample::r800`) ; le processeur actif et le réglage
`too_fast_vram_access` sont relevés par openMSX au moment de la capture.
Résultat le 2026-11-26 (openMSX 19.1, FS-A1GT, microprogramme SHA-1
`e779c338…`, police kanji `5aff2d9b…`, fournis par l'utilisateur) :
**0 pixel différent** (256×212) en Z80 **et** en R800, table des niveaux
strictement croissante. Les ROM sont cherchées par SHA-1 dans
`~/.openMSX/share/systemroms`, ou `$OPENMSX_SYSTEMROMS` s'il est défini.
La cartouche exportée (`msx2plus-rom`) passe en R800 sur turbo R.

### [atari-falcon] Atari Falcon 030 — Videl (jalon 5)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Changement de mode | XBIOS `VsetMode(-1)` (88) lit le mode ; `VsetScreen(-1, -1, 3, mode)` (5) le change ; mode `$113` = 256 couleurs, 40 colonnes, VGA, lignes doublées (320×240) ; `$114` = couleur vraie, même géométrie | haute (vérifiée dans Hatari) |
| 256 couleurs | **8 bitplans entrelacés par groupes de 16 pixels** (8 mots, plan 0 = bit de poids faible), comme sur l'ST ; 320 octets par ligne | haute (vérifiée) |
| Palette | 256 registres, 6 bits par composante (262 144 couleurs) ; `VsetRGB(index, nombre, tableau)` (93) avec des longs `$00RRGGBB` | haute (vérifiée) |
| Couleur vraie | un mot gros-boutiste par pixel, **RGB 565** (`RRRRRGGG GGGBBBBB`) ; 640 octets par ligne ; Hatari affiche les composantes décalées (31 → 248, 63 → 252) | haute (vérifiée) |

Sources : documentation XBIOS du Falcon (`VsetMode`, `VsetScreen`, `VsetRGB`,
<https://freemint.github.io/tos.hyp/en/xbios_video.html>, non relue pendant
cette passe) ; formats établis par un essai (mots `$F800`, `$07E0`, `$001F`)
puis vérifiés par `sprite-verify` dans Hatari 2.4.1 avec la TOS 4.04 de
l'utilisateur.

Décision : modes `atari-falcon/sw-256` et `sw-tc` en 320×240 VGA ; autres
résolutions (640×480, RGB/TV, overscan, 2/4/16 couleurs) prévues.

### [sam-tech] SAM Coupé — MODE 4 logiciel (jalon 3)

| Point | Valeur retenue | Confiance |
|---|---|---|
| Écran | 256×192, 4 bits par pixel, **128 octets par ligne**, linéaire, quartet **fort = pixel de gauche** ; 24 576 octets | haute |
| CLUT | 16 registres, port `n·256 + &F8` (OUT (C) avec B = n), valeur 7 bits : b6 G1, b5 R1, b4 B1, b3 demi-teinte, b2 G0, b1 R0, b0 B0 | haute |
| Palette | 128 couleurs ; niveau par composante sur 3 bits `c = 4·c1 + 2·c0 + demi-teinte`, rendu SimCoupe `round(c·255/7)` | haute (structure), moyenne (niveaux analogiques exacts) |
| Mémoire | `VMPR` (port 252) : bits 6–5 = mode − 1, bits 4–0 page écran ; `LMPR` (port 250) : bits 4–0 page en `&0000`, bit 5 RAM en page 0 | haute |
| Sprites | aucun sprite matériel : affichage logiciel masqué `(écran AND masque) OR donnée` | haute |
| Transparence | masque binaire par pixel (quartet `F` = transparent) | décision de format |

Sources : SAM Coupé Technical Manual v3.0
<https://sam.speccy.cz/systech/sam-coupe_tech-man_v3-0.txt>, code de
SimCoupe 1.2.15, <https://www.worldofsam.org/>.

**MODE 1 à 3 (jalon 5)** :

| Point | Valeur retenue | Confiance |
|---|---|---|
| MODE 1 | 256×192, disposition de l'écran du Spectrum (6144 octets de bitmap, 768 attributs) en tête de la page écran ; `VMPR = $00 \| page` | haute (vérifiée) |
| MODE 2 | 256×192, bitmap linéaire de 32 octets par ligne, un attribut par cellule 8×1 à `+$2000` (32 octets par ligne) ; `VMPR = $20 \| page` | haute (vérifiée) |
| Attributs | `F B P2 P1 P0 I2 I1 I0` ; encre = CLUT(INK + 8 × BRIGHT), papier = CLUT(PAPER + 8 × BRIGHT) : **résolu** (point non confirmé jusqu'ici) | haute (vérifiée dans SimCoupe avec une CLUT personnalisée) |
| MODE 3 | 512×192, 2 bits par pixel, bits 7–6 = pixel de gauche, 128 octets par ligne ; `VMPR = $40 \| page` ; **les valeurs de pixel 1 et 2 affichent les entrées 2 et 1 de la CLUT** | haute pour la disposition ; permutation 1/2 vérifiée dans SimCoupe (dont le SSX enregistre la CLUT dans l'ordre 0, 2, 1, 3), non confirmée sur matériel |

Décision : modes `sw-mode1` (contrainte `BrightHalves` 8×8 : deux index de
la même moitié de la CLUT, contrairement au Spectrum dont le noir est
commun aux deux luminosités), `sw-mode2` (`BrightHalves` 8×1) et `sw-mode3`
(4 couleurs, l'index du sprite étant l'entrée de la CLUT et la valeur écrite
`[0, 2, 1, 3][index]`). MODE 1 réutilise le format et la routine
`zx_draw_masked` du Spectrum, l'écran étant projeté en `&4000` (LMPR =
`$23`). Le profil
`sw-mode4` impose une largeur paire (deux pixels par octet) ; les
positions de la routine `sam_draw_masked` sont des colonnes d'octets
(granularité 2 pixels).

## Vérifications en émulateur (jalons 2 à 5)

L'outil `sprite-verify` (`cargo run -p sprite-verify -- <cible>`, cibles
`spectrum`, `c64`, `c64-composite`, `cpc`, `cpcplus`, `cpcplus-composite`, `cpcplus-basic`, `msx1`, `msx1-composite`, `msx2`, `msx2-or`, `msx2-composite`, `msx2plus`, `turbor`, `sam`,
`amiga`, `amiga-composite`, `aga`, `aga-composite`, `amiga-sw`, `archimedes`, `atari`, `next`, `next-composite`, `oric`, `rp6502`, `rp6502-basic`, `rp6502-composite`, `thomson`, `cga`, `ega`, `gwbasic`, `tandy`, `vga`, `plus4`, `plus4-basic`, `adam`, `hector`, `alice`, `alice-basic` ou `all`) exécute les exports dans de vrais émulateurs et compare
l'écran pixel par pixel (ou octet par octet) à un modèle indépendant de
l'écran attendu. Chaque vérification contrôle aussi que les données
exportées redonnent le dessin (« dessin ↔ données »). Fichiers, captures et
rapport : `target/verify/<cible>/`. Résultats du **2026-11-22** :

| Export | Émulateur | Méthode | Résultat |
|---|---|---|---|
| `zx-linear` + routine `zx_draw_masked` (`zx-asm`) | Fuse 1.6.0 (`fuse-sdl`, machine 48K, ROM libre OpenSE) | programme Z80 assemblé par sjasmplus 1.21 en `.sna`, fond rayé, sprite 24×16 masqué en (ligne 16, colonne 2) et (ligne 101, colonne 20) ; capture de la fenêtre X11 ; comparaison des 256×192 pixels | **0 pixel différent** |
| `c64-raw` (haute résolution et multicolore) | VICE 3.7.1 (`x64sc`, palette externe Pepto, filtre CRT désactivé) | `.prg` : `SYS 2061`, chargeur 6502 assemblé à la main, bloc en `$2000` ; `-autostartprgmode 1 -limitcycles -exitscreenshot` | **0 écart** dans les deux modes |
| `plus4-bitmap` + `plus4-asm` (haute résolution et multicolore, `sprite-verify plus4`, 2026-12-12) | VICE 3.7.1 (`xplus4`, modèles `plus4pal` et `c16pal`, noyau PAL 318004-03 de l'utilisateur, palette du profil en `.vpl`, sans filtre) | `.prg` d'exemple de l'export assemblé par vasm (`10 SYS4109`, bitmap `$2000`, matrices `$0800`/`$0C00`) ; `-autostartprgmode 1 -limitcycles -exitscreenshot` ; écran entier comparé au modèle `native::plus4::Screen` | **0 écart** dans les quatre cas (voir `[ted]`) |
| `plus4-basic` (BASIC 3.5, haute résolution et multicolore, `sprite-verify plus4-basic`, 2026-12-12) | VICE 3.7.1 (`xplus4`, `plus4pal` et `c16pal`, ROM de l'utilisateur) | `.bas` exporté, tokenisé par l'éditeur, lignes d'appel ajoutées après le chargement ; exemple livré arrêté après quelques tours ; écran entier comparé au modèle `native::plus4::Screen` | **0 écart** dans les cinq cas pilotés, exemples exacts (voir `[ted-basic]`) |
| `coleco-rom` + `tms-graphic2` + `msx1-patterns` (Coleco ADAM, `hw-sprite`, `hw-composite`, `sw-graphic2`, `sprite-verify adam`, 2026-12-12) | MAME 0.264 (pilote `adam`, ROM de l'utilisateur lues en place, sans fenêtre) | cartouche `.rom` d'exemple assemblée par sjasmplus (en-tête `$55 $AA`), `-cart1`, capture après 3 s émulées ; 280×216 avec la bordure comparés au modèle (`tms_graphic2::Screen`, sprites du TMS9918A) | **0 pixel différent** dans les cinq cas (voir `[adam]`) ; ColecoVision non émulé (BIOS absent) |
| `hector-asm` + `hector-hr` (Micronique Hector, `sw-hr`, `sprite-verify hector`, 2026-12-12) | MAME 0.264 (pilotes `hec2hrx`, `hec2mx40`, `hec2mx80`, `hec2mdhrx`, ROM de l'utilisateur lues en place, sans fenêtre) | cassette `.k7` d'exemple assemblée par sjasmplus, chargée par le menu « 2 CASSETTE » de la ROM et exécutée (bloc `$FD`) ; capture 244×228 comparée au modèle `native::hector::Screen` | **0 pixel différent** dans les quatre cas (voir `[hector]`) ; 2HR+ non exécuté |
| `hector-forth` (Micronique Hector, Forth en ROM, `sw-hr`, `sprite-verify hector-forth`, 2026-12-12) | MAME 0.264 (pilotes `hec2hrx`, `hec2mx40`, `hec2mx80`, ROM de l'utilisateur lues en place, sans fenêtre) | cassette `.for` exportée chargée par « 1 FORTH » et `1 LOAD` (relancée à chaque écran) ou `.fth` tapé au clavier ; mot de test ou `DEMO` ; mémoire vidéo et capture 244×228 comparées au modèle `forth::hector::Model`, registres, `HERE` | **0 octet et 0 pixel différent** dans les 9 chargements (voir `[hector-forth]`) |
| `adam-smartbasic` (Coleco ADAM, SmartBASIC v1.0, `hw-sprite`, `hw-composite`, `sw-graphic2`, `sprite-verify adam-smartbasic`, 2026-12-12) | MAME 0.264 (pilote `adam`, ROM de l'utilisateur, SmartBASIC v1.0 TOSEC extrait dans un répertoire temporaire, sans fenêtre) | programme exporté chargé par `RUN NOM,D6` depuis une disquette EOS ou tapé au clavier, lignes d'appel ajoutées ; disquettes exportées telles quelles (exemples) ; 280×216 avec la bordure comparés au modèle | **0 pixel différent** dans les neuf cas (voir `[adam-smartbasic]`) |
| `c64-raw`, mode composé `hw-composite` (`sprite-verify c64-composite`, 2026-12-04) | VICE 3.7.1 (`x64sc`, palette Pepto) | `.prg` : chargeur 6502, trois blocs en `$2000`–`$20BF` (pointeurs 128–130), contour haute résolution devant, corps multicolore (`$D01C` = `%010`), couche haute résolution derrière, même X/Y ; X = 160 puis X = 161 | **0 écart** aux deux abscisses (point (a) du § 2.2 confirmé dans VICE) |
| `a2-basic` (famille A) et `a2-basic-ext` (famille B), HGR, LGR, DLGR (2026-11-28) | MAME 0.264 (apple2e, slots 4 et 6 vides) | programme saisi touche par touche par le clavier naturel : chargement des `DATA`, `CALL 24576` ou `&`, fond, frames 0 et 1, appels hors écran (zones témoins), sauvegarde et restauration du fond ; capture 560×192 | **0 point différent** dans les six cas |
| `thomson-basic` (famille A), MO5, TO8 (attributs, bitmap 4, bitmap 16), TO9 (2026-11-28) | dcmoto 2026.01.14 (wine, Xephyr) | programme tapé par la simulation du clavier (presse-papiers) : chargement des `DATA`, `EXEC`, fond plein écran, frames 0 et 1, appels hors écran et hors table, sauvegarde et restauration du fond ; capture comparée au modèle | **0 pixel différent** dans les six cas ; TO7/70 non vérifié |
| `dai-basic` (famille A), modes 88, 176 et 352 points en 16 et 4 couleurs (2026-11-29) | MAME 0.264 (dai, sans fenêtre) | programme tapé par `natkeyboard` (Lua, attente après chaque retour chariot) : chargement des `DATA` en mode texte, `MODE`, `CALLM`, sauvegarde et restauration du fond, appels hors image et hors table ; mémoire vidée, champs de la liste d'affichage comparés au modèle | **0 champ différent** dans les sept cas ; exemple sans erreur |
| `rp6502-xram` et `rp6502-asm`, modes 4 et 5 (2026-11-29) | RP6502-EMU v0.44 (sans fenêtre) | ROM `.rp6502` écrite par l'éditeur (programme 65C02, XRAM préchargée) ; captures après 100 et 400 images | **0 pixel différent** dans les seize captures (huit modes, deux frames) |
| `rp6502-basic` (famille D), modes 4 et 5 (2026-11-29) | RP6502-EMU v0.44 + Microsoft BASIC v0.1 (sans fenêtre) | programme installé sur le disque, `RUN ":…"` : chargement des `DATA` en XRAM, `xreg` par `POKE`/`WAIT`, sous-programmes position et image ; capture | **0 pixel différent** dans les quatre cas ; exemple sans erreur |
| `ep-basic` (famille A), modes PIXEL et LPIXEL 2, 4, 16 et 256 couleurs (2026-11-29) | MAME 0.264 (ep128, cartouche IS-BASIC 2.1, sans fenêtre) | programme tapé par `natkeyboard` : `ALLOCATE`/`CODE`, chargement des `DATA`, relogement, `GRAPHICS`, `SET PALETTE`/`SET BIAS`, `USR`, sauvegarde et restauration du fond, appels hors page et hors table ; RAM vidéo et LPT relues, capture | **0 octet** et **0 pixel différents** dans les neuf cas ; exemple conforme |
| `sam-basic` (famille A) et `sam-basic-ext` (famille B), MODE 1 à 4 (2026-11-28) | SimCoupe (ROM 3.0, SAMDOS intégré) | disquette `.mgt` tokenisée par l'éditeur, `BOOT` : chargement des `DATA`, `CALL` ou procédures, fond, frames 0 et 1, appels hors écran et hors table (zones témoins), sauvegarde et restauration du fond ; mémoire écran brute (`SaveSSX`) | **0 octet différent** dans les six cas |
| `oric-basic` (famille A) et `oric-basic-ext` (famille B), HIRES (2026-11-28) | Oricutron (Atmos, ROM 1.1b) | cassette BASIC tokenisée par l'éditeur, lancement automatique : chargement des `DATA`, `CALL B` ou `!`, fond, frames 0 et 1, appels hors écran et hors table (zones témoins), sauvegarde et restauration du fond | **0 point différent** dans les trois cas |
| `ql-basic` (famille A) et `ql-basic-ext` (famille B), MODE 4 et MODE 8 (2026-11-28) | sQLux (ROM Minerva 1.98) | programme dans `MDV1`, `LRUN` : `RESPR`, chargement des `DATA`, `CALL` ou procédure `SPRITE`, fond, frames 0 et 1, appels hors écran (zones témoins) | **0 point différent** dans les quatre cas |
| `c64-basic-sprites` (famille D) et `c64-basic` (famille A), haute résolution et multicolore (2026-11-28) | VICE 3.7.1 (`x64sc`, palette Pepto) | `.prg` de l'export (tokenisation identique à petcat) : chargement des `DATA`, quatre sprites matériels (x > 255, chevauchement, frame 1), agrandissement, `DATA` décimales, appels hors limites | **0 pixel différent** dans les cinq cas |
| `c64-basic-sprites` (famille D) et `c64-basic` (famille A), mode composé `hw-composite` (`sprite-verify c64-basic-composite`, 2026-12-04) | VICE 3.7.1 (`x64sc`, palette Pepto) | `.prg` de l'export : trois couches sur les sprites matériels 0–2, 4–6 (frame 1, X impair > 255), sprite d'une couche ; famille A agrandie (routine `c64c`) et trois appels hors limites ; couches uniques mélangées (forme composée) et multicolores (forme simple) | **0 pixel différent** dans les quatre cas |
| `msx-basic-sprites` (famille D), mode composé `hw-composite` de MSX1, MSX2, MSX2+, turbo R (`sprite-verify msx-basic-composite`, 2026-12-04) | msxec 20241224 (`-m0`, `-m1`, `-m2`, Disk BASIC 1.0) ; openMSX 19.1 (FS-A1GT, ROM de l'utilisateur) | disquette `.dsk` lancée par `AUTOEXEC.BAS` : sous-programme « composer » ; MSX1 objets de 3 et 2 plans ; MSX2 OU à 4 et 3 plans (bit CC par `COLOR SPRITE$`), superposition à 3 plans, frame 1 ; sprites d'un plan (forme simple) | **0 pixel différent** dans les sept cas |
| `msx-basic` (famille A), SCREEN 5–8, 10, 12 (2026-11-28) | msxec 20241224 (ROM MSX2 et MSX2+ de Microsoft, Disk BASIC 1.0) ; openMSX 19.1 (FS-A1GT) | disquette `.dsk` : chargement et relogement du bloc sous `HIMEM`, fond `&5A`, frames 0 et 1, appels hors écran ; capture (msxec) ou VRAM relue (openMSX) | **0 écart** dans les 11 cas |
| `msx-basic-sprites` (famille D), MSX1, MSX2, MSX2+, turbo R (2026-11-28) | msxec 20241224 (ROM MSX BASIC 1983/1985/1988, Disk BASIC 1.0) ; openMSX 19.1 (FS-A1GT) | disquette `.dsk` lancée par `AUTOEXEC.BAS` : chargement des `DATA`, trois plans dont deux qui se chevauchent | **0 pixel différent** dans les quatre cas |
| `zx-basic` (famille A) et `zx-boriel` (famille C, Boriel 1.18.7), ZX Spectrum 48K (2026-11-28) | ZXSEC 20241224 (ROM 48K de Sinclair) | cassette `.tap` lancée seule : chargement, fond à motif, frames 0 et 1 en deux positions, appel hors écran | **0 point différent** dans les deux cas |
| `cpc-basic` et `cpc-basic-ext` (BASIC, familles A et B), modes 0 à 2 (2026-11-28) | cpcec 20241224 | disquette `.dsk` lancée seule : chargement des `DATA`, fond à motif, frames 0 et 1 en deux positions, appel hors écran | **0 pixel différent** dans les six cas |
| `cpc-linear` + `cpc_draw_masked` (`cpc-asm`) | cpcec 20241224 | `.sna` (sjasmplus `SAVECPCSNA`) : mode, encres, fond, sprite masqué en deux positions dont une qui franchit une rangée de caractères (`+&C050`) ; capture X11 | **0 pixel différent** en modes 0, 1 et 2 |
| `cpcplus-asic` + exemple `cpcplus-cpr` | cpcec (`-m3`, CPC 6128 Plus) | cartouche `.cpr` (sjasmplus `SAVECPR`) : déverrouillage ASIC, données en `&4000`, palette `&6422`, positions, agrandissement | **0 pixel différent** à ×1, ×2, ×4 |
| `msx1-patterns` + exemple `msx1-rom` | msxec 20241224 (`-m0`) **et** openMSX 19.1 (C-BIOS MSX1) | cartouche ROM : Graphic 1, sprites 16×16, trois sprites dont deux superposés (priorité) | **0 pixel différent** dans les deux émulateurs |
| `msx1-rom` et `msx1-patterns`, mode composé `hw-composite` (`sprite-verify msx1-composite`, 2026-12-04) | msxec 20241224 (`-m0`) **et** openMSX 19.1 (C-BIOS MSX1) | cas 1 : cartouche exportée, objets de 3 et 2 plans (pile permutée) ; cas 2 : 5 plans sur les lignes 108–115, règle « un sprite compte sur toute sa hauteur » | **0 pixel différent** dans les deux cas et les deux émulateurs ; règle concurrente : 51 pixels d'écart ; lignes = région `scene.per-line` |
| `msx2-sprites` + exemple `msx2-rom` | msxec (`-m1`) **et** openMSX 19.1 (C-BIOS MSX2) | Graphic 4, sprites mode 2, une couleur par ligne, palette personnalisée (R#16, port `#9A`) | **0 pixel différent** dans les deux émulateurs |
| `msx2-sprites`, combinaison OU (scène, bit CC) | openMSX 19.1 et msxec | scène de trois sprites dont un combiné (5 OU 10 = 15) ; comparaison avec `render_scene` ; depuis le 2026-12-04, table de couleurs `-scene1.col` exportée (bit CC posé par l'export) | openMSX : **0 pixel différent** sur tout l'écran ; msxec : 0 écart sur les lignes avec sprite CC = 0, 85 pixels divergents ailleurs (voir [v9938]) |
| `msx2-rom` et `msx2-sprites`, mode composé `hw-composite` (`sprite-verify msx2-composite`, 2026-12-04) | msxec 20241224 (`-m1`) **et** openMSX 19.1 (C-BIOS MSX2 et MSX2+) | cas 1 : cartouche exportée, OU 1-2-4-8 (4 plans), OU à codes libres (3 plans), superposition (3 plans) ; cas 2 : 9 sprites sur les lignes 112–115, plan de base vide sur 4 lignes | **0 pixel différent** dans les deux cas et les deux émulateurs (cas 1 aussi sur MSX2+) ; règles concurrentes : 42 et 237 pixels d'écart ; lignes = région `scene.per-line` ; cas 1 aussi sur turbo R (openMSX, Panasonic FS-A1GT, `OPENMSX_SYSTEMROMS`), 0 pixel différent |
| `msx2plus-yjk` + `yjk_draw` (`msx2plus-rom`) | openMSX 19.1 (C-BIOS MSX2+, `HOME` jetable) | cartouche : SCREEN 12 par les registres du VDP, fond YJK (J = 3, K = −4), ligne 0 d'étalonnage (Y = 0…31, J = K = 0), sprite 32×24 (chrominance différente par groupe, groupes transparents) en trois positions dont deux qui se chevauchent ; capture brute, écran en (36, 14) ; niveaux 5 → 8 bits lus sur la ligne d'étalonnage | **0 pixel différent** (256×212) |
| même cartouche sur MSX turbo R (2026-11-26) | openMSX 19.1 (Panasonic FS-A1GT, ROM système de l'utilisateur) | exécutée en Z80 (lancement par le BIOS) puis en R800 ROM (`CHGCPU`) ; processeur et `too_fast_vram_access` (`real`) relevés à la capture | **0 pixel différent** dans les deux cas |
| `msx2-sprites` + exemple `msx2-rom`, et combinaison OU, sur MSX2+ et turbo R (2026-11-26) | openMSX 19.1 (C-BIOS MSX2+ ; Panasonic FS-A1GT) | cartouches de `msx2` et `msx2-or` sur les deux machines | **0 pixel différent** dans les quatre cas |
| `msx2-bitmap` + exemple `msx2-bitmap-asm`, SCREEN 5 à 8, sur MSX2+ et turbo R (2026-11-28) | openMSX 19.1 (C-BIOS MSX2+ ; Panasonic FS-A1GT) | cartouches de `msx2-sw` dans les quatre modes ; capture double | **0 pixel différent** dans les huit cas |
| `msx2plus-yae` + exemple `msx2plus-yae-asm`, SCREEN 10/11 (2026-11-28) | openMSX 19.1 (C-BIOS MSX2+ ; Panasonic FS-A1GT) | groupes YJK, mixtes, palette masquée, transparents ; fond YJK ; tables de niveaux palette et YJK lues sur la ligne d'étalonnage | **0 pixel différent** sur les deux machines |
| `sam-linear` + `sam_draw_masked` (`sam-asm`) | SimCoupe 1.2.15 | fichier `.sbt` (sjasmplus `OUTPUT`) chargé en `&8000` : CLUT, écran MODE 4 en page 4, sprite masqué 16×16 en trois positions (coin, milieu, bord droit) ; touche F7 (`SaveSSX`, XTest) : écran brut + CLUT | **0 octet différent** sur 24 576 + 16 octets |
| `atari-planar` + `st_draw_masked` (`atari-asm`) | Hatari 2.4.1 (machine ST, TOS 1.02 fournie par l'utilisateur) | programme GEMDOS (vasm `-Ftos`) dans le dossier `AUTO` d'une disquette FAT12 de 720 Ko générée par l'outil (TOS 1.02 ne gère pas le disque dur émulé) ; résolution et palette par XBIOS, fond de bitplans, sprite 32×16 masqué en (0, 0), (37, 21), (270, 180) en basse résolution et (0, 0), (37, 21), (590, 180) en moyenne ; capture par la console `hconsole` (`screenshot`, 640×400) | **0 pixel différent** en basse et moyenne résolution (ST) ; **STE** (machine STE, TOS 2.06 fournie par l'utilisateur, palette à niveaux impairs, comparaison RVB à ± 4) : **0 pixel différent** |
| `next-sprites` + exemple `next-nex` | CSpect 4.5.1 sous mono (`-w1 -zxnext -nodelay -sound -tv`) | `.nex` (sjasmplus `SAVENEX`) : palette différente de la palette par défaut (8 bits) ou placée à l'offset 2 (4 bits), deux motifs, quatre sprites dont un recouvrement et un à x = 272 (bit X8) ; activation de la fenêtre puis F5 (XTest), capture 640×512 | **0 pixel différent** sur l'écran ULA 256×192, en 8 et en 4 bits |
| `next-sprites` + `next-nex`, sprites relatifs `hw-composite-4bit` et `hw-composite-8bit` (`sprite-verify next-composite`, 2026-12-04) | CSpect 4.5.1 sous mono (même lancement) | deux `.nex` : 4 bits, palette de 256 entrées réécrite (16 tranches distinctes), 21 sprites (groupe composite aux offsets 0 à 3, groupe unifié en miroir X, groupe unifié agrandi ×2, groupe composite à ancre en miroir X, décalages −128 et +127, relatif avant toute ancre) ; 8 bits, 12 sprites (tuile omise, groupe unifié en miroir Y, ancre invisible) ; modèle tiré de l'image composée, écarts comptés par groupe | **0 pixel différent** sur l'écran ULA dans les deux programmes ; règles « dernière ancre », plage −128…127, visibilité ET, miroir non transmis en composite **confirmées** |
| `cpcplus-cpr` et `cpcplus-asic`, méta-sprites `hw-composite-x1/x2/x4` (`sprite-verify cpcplus-composite`, 2026-12-04) | cpcec (`-m3`, Plus, Xephyr) | cartouche exportée assemblée par sjasmplus ; objet 48×32 à tuile omise à ×1, ×2, ×4 ; objet 256×16 (16 sprites sur les mêmes lignes) ; capture comparée à l'image composée | **0 écart** dans les quatre cas ; unité de X (pixels du mode 2) **établie** ; aucune limite par ligne dans cpcec |
| `cpcplus-basic` (BASIC, famille D), modes `hw-sprite-x2`, `hw-composite-x1/x2/x4` (`sprite-verify cpcplus-basic`, 2026-12-04) | cpcec (`-m3`, Plus, cartouche système, Xephyr) | disquette `.dsk` lancée seule (F1, `RUN"`) : `MEMORY &3FFF`, déverrouillage, RMR2 `&B8`/`&A0`, palette et motifs par `POKE`, sous-programmes afficher/cacher ; sprite simple, méta-sprites 32×32, 48×32 à tuile omise, 64×64 (16 tuiles), animation de 2 frames, exemple livré ; écran entier comparé | **0 écart** dans les six cas ; RAM `&4000` intacte après `&A0` |
| `rp6502-asm`, `rp6502-xram`, `rp6502-basic`, méta-sprites `hw-composite-1/2/4/8bpp` (`sprite-verify rp6502-composite`, 2026-12-04) | RP6502-EMU v0.44 (sans fenêtre) | ROM écrite par l'éditeur, deux objets dont un méta-sprite à tuile omise et tuiles de bord réduites, deux frames ; exemple BASIC arrêté après le premier déplacement | **0 pixel différent** dans les huit captures et dans le cas BASIC |
| `sam-linear` + `sam-asm`, MODE 1, 2 et 3 (jalon 5) | SimCoupe 1.2.15 | `.sbt` par mode (CLUT personnalisée, fond bitmap et attributs, sprite masqué en trois positions) ; F7 (`SaveSSX`, mémoire écran brute + CLUT) et F9 (`SavePNG`, écran rendu 512×384) | **0 octet différent** (mémoire) et **0 pixel différent** (rendu) dans les trois modes, après prise en compte de la permutation 1/2 du MODE 3 |
| `amiga-aga-sprite` (16, 32, 64 px, attaché 64) | FS-UAE 3.0.3 (A1200, Kickstart 40.063 fournie par l'utilisateur) | bloc d'amorçage chargeant la suite de la disquette (`DoIO`, `CMD_READ`) ; Copper : `FMODE` $0/$4/$C, `BPLCON4` $0011, $0033, $0022, couleurs 24 bits par `BPLCON3` (banques 0 et 1, LOCT) ; structures telles qu'exportées et mots de contrôle réécrits ; capture dans Xephyr | **0 pixel différent** (comparaison RVB ± 3) dans les quatre cas |
| `oric-hires` + routine 6502 (`oric-asm`) | Oricutron 1.2 (git `002279f`, copie privée de l'exécutable, ROM Atmos 1.1b issue du jar JOric de l'utilisateur ; rendu logiciel) | cassette `.tap` produite par vasm `vasm6502_oldstyle` (en-tête compris), chargée par `CLOAD""` automatique : écran HIRES, attributs d'encre et de papier variables en début de ligne, sprite 18×16 masqué en trois positions ; capture dans Xephyr | **0 pixel différent** (240×200) |
| `falcon-sprite` + exemple `falcon-asm` | Hatari 2.4.1 (machine Falcon, moniteur VGA, TOS 4.04 de l'utilisateur) | programme GEMDOS sur disquette `AUTO` : `VsetScreen` `$113`/`$114`, `VsetRGB` (palette personnalisée), fond, sprite 32×16 masqué en (0, 0), (37, 21), (270, 220) ; capture `hconsole` 640×480 | **0 pixel différent** en 256 couleurs et en couleur vraie |
| `archimedes-sprite` + routine ARM2 (`archimedes-asm`) | MAME 0.264 (`aa310`, RISC OS 3.10, ROM fournies par l'utilisateur ; `-noreadconfig`, répertoires jetables, `-str 120`) | script Lua : F12, binaire écrit à `&8000` et relu, `Go 8000`, `video:snapshot()` ; programme : `VDU 22`, palette `VDU 19` personnalisée (modes 9/12), `OS_ReadVduVariables`, fond, sprite 24×16 masqué en trois positions | **0 pixel différent** en modes 9, 12 et 13 |
| `vga-linear` + routine x86 (`vga-asm`) | DOSBox 0.74-3 (machine `svga_s3`, configuration et `HOME` jetables, rendu `surface`, `scaler=none`) | programme `.COM` (vasm `vasmx86_std`) lancé par `[autoexec]` : mode 13h, palette DAC personnalisée, fond, sprite 25×20 masqué en (0, 0), (131, 77), (295, 180) ; fenêtre de 320×200 capturée dans Xephyr | **0 pixel différent** (couleurs DAC ± 4) |
| `cga-linear` + routines x86 (`cga-asm`), 160×100 et 320×200 (`sprite-verify cga`, 2026-12-08) | DOSBox 0.74-3 (machine `cga`, configuration et `HOME` jetables, rendu `surface`, `scaler=none`, `aspect=false`) | programme `.COM` d'exemple (vasm `vasmx86_std`) lancé par `[autoexec]`. 160×100 : mode 3, 6845 reprogrammé, cellules `DEh` d'attribut `1Eh`, sprite 13×10 à 16 couleurs masqué en (0, 0), (64, 41), (146, 90) ; fenêtre 640×400 (4×4 points par pixel). 320×200 : mode et `3D9h` lus dans le `.pal`, fond contenant les quatre valeurs, sprite 25×20 masqué en (0, 0), (132, 77), (292, 180), une fois par jeu (palettes 0 et 1, mode 5, avec et sans intensité, fonds 1, 0, 9, 4, 8, 14) ; fenêtre 320×200 | **0 pixel différent** dans les sept cas ; la neige n'est pas émulée (synchronisation exécutée, non validée) |
| `ega-planar` + routine x86 (`ega-asm`), modes 0Dh et 10h (`sprite-verify ega`, 2026-12-08) | DOSBox 0.74-3 (machine `ega`, mêmes réglages que `cga`) | programme `.COM` d'exemple (vasm `vasmx86_std`) lancé par `[autoexec]` : mode BIOS, palette éventuelle (`INT 10h AX=1002h`), fond plan par plan (octets 55h, 33h, 0Fh, 96h : huit valeurs par octet). 0Dh : sprite 21×13 à 16 couleurs masqué (largeur non multiple de 8) en (0, 0), (136, 93), (296, 187), palette du BIOS puis registres remappés 38 07 3F 28 10 15 2A 0F 31 22 1C 08 20 3B 16 05 (bits 3 et 5 mêlés) ; fenêtre 320×200. 10h : sprite 37×29 en (0, 0), (304, 161), (600, 321), palette du BIOS puis palette 05 1C 33 0A 21 38 0F 26 3D 14 2B 02 19 30 07 1E ; fenêtre 640×350 | **0 pixel différent** dans les quatre cas ; en 0Dh, DOSBox applique la règle des 200 lignes (bits 3 et 5 ignorés) |
| `pc-gwbasic` (GW-BASIC 3.23), 160×100, 320×200, 0Dh, 10h (`sprite-verify gwbasic`, 2026-12-08) | DOSBox 0.74-3 (machines `cga` et `ega`, mêmes réglages que `cga`) ; `GWBASIC.EXE` 3.23 lu en place dans l'image de sa disquette, copié le temps du lancement | `GWBASIC PROG.BAS` lancé par `[autoexec]` : programme exporté (`exemple=non`) suivi de lignes qui tracent un fond (bandes `LINE …,BF` ou attributs par `POKE`), affichent un sprite permanent (`T=255`), affichent en sauvant puis restaurent dans deux tampons, à des abscisses impaires ; 160×100 (13×10×3 et 6×4×2), les six jeux du 320×200 (`SCREEN 1,0`/`1,1`, `COLOR`, `OUT &H3D9`), DATA hexadécimales et décimales, 30 frames (deux lignes `ON … GOSUB`), 0Dh (21×13×3, 9×7×2), 10h (37×29×2, 11×6×2, palette `(23i+5) mod 64`), plus grand programme accepté (22 frames de 40×30, 40 394 caractères) ; programmes livrés avec exemple en 320×200 et 160×100 (frame cherchée sur le trajet) | **0 pixel différent** dans les douze cas ; `FRE(0)` = 2 869 octets à la fin du cas `memoire` |
| `tandy-linear` + routine x86 (`tandy-asm`), Video II 640×200×16 (`sprite-verify tandy`, 2026-12-08) | DOSBox-X 2024.03.01 (machine `tandy`, génération EX/HX ; `output=surface`, `scaler=none`, `aspect=false`, sans menu) | programme `.COM` d'exemple (vasm `vasmx86_std`) lancé par `[autoexec]` : contrôles, mode 0Ah, palette, registres 2, 3, 5 et 6845, fond d'octets 5Ah/C3h (quatre valeurs), sprite 21×13 à 16 couleurs masqué (largeur impaire) en (0, 0), (318, 93), (618, 187), palette identité puis registres 3 A 1 8 F 6 D 4 B 2 9 0 7 E 5 C ; fenêtre 640×400 (lignes doublées) ; cas négatif sur machine `cga` | **0 pixel différent** dans les deux cas ; refus correct (texte gris sur noir, aucun autre pixel). Second modèle du mode, pas un SL/TL/RL : statut des exports « validé par tests » |
| `ql-linear` + routine 68008 (`ql-asm`), MODE 4 et MODE 8 (2026-11-26) | sQLux (ROM Minerva 1.98) | programme relogeable en `MDV1`, lancé par la commande de démarrage du BASIC (`RESPR`, `LBYTES`, `CALL`) ; superviseur, interruptions masquées, fond, sprite masqué en trois positions ; fenêtre 512×256 capturée dans Xephyr | **0 point différent** dans les deux modes |
| `gs-shr` + routine 65816 (`gs-asm`), super haute résolution 320×200 (2026-11-26) | MAME 0.264 (`apple2gs` ROM 03, `apple2gsr1` ROM 01) | binaire brut injecté par Lua en `$00:2000` (PB = 0) ; NEWVIDEO avant l'image, SCB à 0, palette 0 de test, sprite en trois positions ; capture 704×231 | **0 point différent** avec les deux ROM |
| `gs-shr` + `gs-asm`, palette par ligne `sw-shr320-scb` (2026-11-28) | MAME 0.264 (`apple2gs` ROM 03, `apple2gsr1` ROM 01) | sprite dont chaque ligne a sa palette, ligne vide, 16 palettes ; modèle avec les 200 SCB | **0 point différent** avec les deux ROM |
| `gs-shr` + `gs-asm`, remplissage `sw-shr320-fill` (2026-11-28) | MAME 0.264 (`apple2gs` ROM 03, `apple2gsr1` ROM 01) | points 0 nombreux, fond à 0 en tête de ligne ; règle `fillmode_init` de MAME | **0 point différent** avec les deux ROM |
| `gs-shr` + `gs-asm`, mode 640 `sw-shr640` (2026-11-28) | MAME 0.264 (`apple2gs` ROM 03, `apple2gsr1` ROM 01) | palette standard : octets et positions ; palette distincte : répartition des sous-palettes | palette standard : **0 point différent** ; palette distincte : 0 avec la répartition de MAME, 28 800 avec celle d'Apple (désaccord MAME / Apple, Clemens, KEGS) |
| `a2-hgr` + routine 6502 (`a2-asm`), haute résolution (2026-11-26) | MAME 0.264 (`apple2e`, slots 4 et 6 vides) | binaire injecté par Lua en `$6000` ; fond à bit 7 levé, sprite des 6 couleurs en trois positions ; capture 560×192 comparée au modèle rendu par l'algorithme de MAME | **0 colonne différente** |
| `a2-lores` + routine 6502 (`a2-asm`), basse et double basse résolution (2026-11-26) | MAME 0.264 (`apple2e`, slots 4 et 6 vides) | binaire injecté par Lua en `$6000` ; pages texte principale et auxiliaire remplies, sprite des 16 couleurs en trois positions ; capture 560×192 comparée aux blocs attendus | **0 point différent** (LGR et DLGR) |
| `a2-dhgr` + routine 6502 (`a2-asm`), double haute résolution (2026-11-26) | MAME 0.264 (`apple2e`, slots 4 et 6 vides) | binaire injecté par Lua en `$6000` ; pages haute résolution des deux mémoires remplies, sprite des 16 couleurs en trois positions ; capture 560×192 comparée au modèle rendu par l'algorithme de MAME | **0 colonne différente** |
| `thomson-linear` + routine 6809 (`thomson-asm`) | dcmoto 2026.01.14 sous wine (préfixe jetable), dans un serveur **Xephyr** dédié | cartouche MEMO5/MEMO7 (vasm `vasm6809_oldstyle`) : fond des deux banques, palette et mode TO8, sprite masqué en trois positions ; dcmoto piloté **à la souris seulement** (menus Paramètres, Supports amovibles, Démarrage à froid) ; capture de l'écran Xephyr | **0 pixel différent** sur MO5, TO7/70, TO8 attributs, bitmap 4 et bitmap 16, TO9 attributs (jalon 5) ; **TO7 8 couleurs non vérifié** (démarrage par touche du menu) ; TO9 bitmap 4/16 : échec, modes non exposés |
| `amiga-planar` + `amiga_draw_masked` (`amiga-asm`), modes OCS 320×256 32 et 16 couleurs, 640×256 16 couleurs, AGA 320×256 256 couleurs | FS-UAE 3.0.3 (A500 + Kickstart 1.3 ; A1200 + Kickstart 40.063) | bloc d'amorçage qui lit le programme d'exemple (assemblé avec `-Fbin`) sur la disquette et l'appelle ; fond, deux repères, sprite 48×20 en trois positions (deux qui se chevauchent, décalages variés) ; haute résolution capturée à l'échelle 2 × 4 ; `.iff` relu par `ilbmtoppm` | **0 pixel différent** dans les quatre modes |
| `amiga-planar` + `amiga_draw_masked` **et** `amiga_blit_masked` (`amiga-asm`), modes OCS EHB et HAM6 en plus des quatre précédents (2026-11-24) | FS-UAE 3.0.3 (A500 + Kickstart 1.3 ; A1200 + Kickstart 40.063) | même programme, dessin au 68000 ou au blitter (données recopiées en mémoire Chip) ; EHB : 64 couleurs de test toutes distinctes, sprite sur les index 0–61 ; HAM6 : sprite en couleur directe (registres de base après chaque pixel transparent, puis rouge, vert, bleu modifiés), fond et repères en registres de base ; comparaison RVB ± 4 ; `.bob` décodé (opérations HAM6 comprises) ; `.iff` relu par `ilbmtoppm` (HAM : comparaison des quartets forts, car `ilbmtoppm` ne remplace que les 4 bits forts de la composante 8 bits) | **0 pixel différent** dans les six modes avec les deux routines (voir le rapport `target/verify/amiga-sw/`) |
| `amiga-planar` + les deux routines, mode AGA HAM8 (2026-11-25) | FS-UAE 3.0.3 (A1200 + Kickstart 3.1) | même programme (`BPLCON0 = $0A10`) ; 64 registres de base de test distincts, sprite en couleur directe (registres de base après chaque pixel transparent, puis 6 bits forts du rouge, du vert, du bleu modifiés), fond et repères = registres 62 et 63 (valeurs de pixel `$F8`, `$FC`) ; `.bob` décodé (opérations HAM8) ; `.iff` non relu (désaccord ilbmtoppm ci-dessus) | **0 pixel différent** avec les deux routines |
| `amiga-sprite` (simple et attaché) | FS-UAE 3.0.3 (A500, Kickstart 1.3, sans mémoire lente) | bloc d'amorçage ADF (vasm 68000) : `AllocMem` Chip, liste Copper, 1 bitplan avec deux repères (mesure de l'échelle), structures en (0, 0) **telles qu'exportées** et avec mots de contrôle réécrits en (37, 21) et (250, 200) (bits H0, HSTART[8], VSTOP[8]) ; capture X11 | **0 pixel différent** sur 320×256 dans les deux modes |
| `amiga-sprite`, paires attachées juxtaposées `hw-composite` (`sprite-verify amiga-composite`, 2026-12-04) | FS-UAE 3.0.3 (A500, Kickstart 1.3, Xephyr) | même bloc d'amorçage ; structures de la frame 0 telles qu'exportées (sprite pair puis impair par colonne, `HSTART + 16·c`) ; 2 colonnes en (0, 0) et recopiées en (117, 201) (HSTART impair, H8 sur une colonne, VSTOP = 257), 4 colonnes (8 canaux), 4 colonnes dont une omise ; registres 17–31 chargés depuis la palette | **0 pixel différent** sur 320×256 dans les trois cas ; décodage inverse sans écart |
| `amiga-aga-sprite`, colonnes attachées `hw-composite-16/32/64` (`sprite-verify aga-composite`, 2026-12-04) | FS-UAE 3.0.3 (A1200, Kickstart 3.1, Xephyr) | bloc d'amorçage et Copper de la cible `aga` ; structures de la frame 0 telles qu'exportées ; 2 colonnes de 32 recopiées en (117, 201) avec `BPLCON4 = $0032` (`osprm=2`), 4 colonnes de 64 (8 canaux), 4 colonnes de 64 dont une omise (`$0013`, `osprm=3`), 2 colonnes de 16 et copie | **0 pixel différent** sur 320×256 dans les quatre cas (± 3 par composante) ; décodage inverse sans écart |

Ces exports ont le statut « validé par émulateur ». Aucun n'est encore
« validé sur matériel réel ». Précautions d'automatisation :

- **tous les émulateurs tournent dans un serveur X imbriqué Xephyr** démarré
  par `sprite-verify` (1280×1024, sans gestionnaire de fenêtres) : une
  capture de fenêtre ne peut plus enregistrer une fenêtre de l'utilisateur
  qui la recouvrirait, et les touches simulées n'atteignent jamais son
  bureau (`SPRITE_VERIFY_DISPLAY` permet de choisir un autre affichage) ;
  batterie complète rejouée dans Xephyr le 2026-11-22 : 14 cibles réussies ;
- cible `dai` (2026-11-23) : six modes graphiques dans MAME 0.264 (dai),
  comparaison exacte, **0 pixel différent** ;
- cible `enterprise` (2026-11-23, étendue le 2026-11-25) : modes PIXEL et
  LPIXEL 2, 4, 16 et 256 couleurs et ATTRIBUTE dans MAME 0.264 (ep128),
  comparaison exacte des couleurs, **0 pixel différent** dans les neuf modes ;
- cible `msx2-sw` (2026-11-23) : SCREEN 5 à 8 dans openMSX 19.1 (C-BIOS
  MSX2), **0 pixel différent** dans les quatre modes ;
- cible `cpcplus` étendue le 2026-11-23 aux modes logiciels 0, 1, 2 (cpcec
  `-m3`, cartouche `cpcplus_sw_example_cpr`, 16, 4 et 2 encres 12 bits hors
  des 27 couleurs du CPC) : **0 pixel différent** sur l'écran entier dans les
  trois modes, couleur du fond identique à l'encre demandée ; les sprites
  matériels ×1/×2/×4 restent à 0 écart ;
- cible `atari` rejouée le 2026-11-23 après l'harmonisation de la
  recherche des TOS (`~/Emulations/Atari`, puis
  `/media/<utilisateur>/SHARE/bios/atarist` ; TOS STE limitée à 1.06–2.xx) :
  ST basse et moyenne résolution, STE (TOS 2.06), Falcon 256 couleurs et
  couleur vraie (TOS 4.04) : **0 pixel différent** ; une TOS STE ou Falcon
  manquante fait désormais échouer la cible ;
- SimCoupe, openMSX et Hatari sont lancés avec un `HOME` jetable, FS-UAE
  avec un `base_dir` jetable, dcmoto avec un préfixe wine jetable (la
  configuration de l'utilisateur n'est jamais modifiée) ;
- FS-UAE (paquet snap) ignore les signaux venant de l'extérieur de son
  confinement et est fermé par `xkill` sur sa fenêtre.

Non vérifié en émulateur : PC (formats génériques), TI-99/4A (même VDP que
le MSX1, non émulé ici), générateurs de code C/Rust/Python (compilation
vérifiée quand les outils sont présents). Retro Virtual Machine ne
s'automatise pas en ligne de commande. MAME n'est utilisé que pour
l'Archimedes (pilote `aa310`, RISC OS 3.10), seule machine dont les ROM
sont disponibles dans cet environnement. Le turbo R est vérifié depuis le
2026-11-26 (cible `turbor`, ROM système FS-A1GT fournies par l'utilisateur).

---

## Familles prévues (non éditables)

Les informations ci-dessous sont **consignées** pour préparer les phases
suivantes ; aucun profil éditable n'en dérive encore.

### SAM Coupé — confiance haute (modes), moyenne (attributs)

MODE 4 est implémenté depuis le jalon 3, MODE 1 à 3 depuis le jalon 5
(voir [sam-tech]).

- MODE 1 : 256×192, attributs 8×8 identiques au Spectrum (les 6912 premiers
  octets ont la disposition d'un `.SCR`).
- MODE 2 : 256×192, bitmap linéaire, 2 couleurs par cellule **8×1** ;
  6144 octets de bitmap, 2048 de remplissage, 6144 d'attributs.
- MODE 3 : 512×192, 2 bpp, 4 couleurs parmi 128.
- MODE 4 : 256×192, 4 bpp, 16 couleurs parmi 128.
- Palette : 128 couleurs = 2 bits R, G, B + 1 bit *half-bright* commun.
  Octet CLUT : b6 G1, b5 R1, b4 B1, b3 half-bright, b2 G0, b1 R0, b0 B0.
- **Correction** : « 259×192 » est une coquille pour **256×192**.
- Non confirmé : correspondance exacte attribut → CLUT en MODE 1/2 (sources
  divergentes) ; à vérifier dans le manuel technique officiel.
- Sources : <https://en.wikipedia.org/wiki/SAM_Coup%C3%A9>,
  <https://www.worldofsam.org/node/950>,
  <https://sam.speccy.cz/systech/sam-coupe_tech-man_v3-0.txt>.

### ZX Spectrum Next — confiance haute

Les sprites matériels sont implémentés depuis le jalon 4 (voir
[next-sprites]), les sprites relatifs depuis l'ADR-058 ([next-relative]) ;
ULA amélioré et Layer 2 restent prévus.

- 128 sprites 16×16 ; mémoire de motifs 16 Ko = 64 motifs 8 bits ou 128 motifs
  4 bits. **Correction** : « 64 ou 128 sprites simultanés » confond nombre de
  sprites et nombre de motifs.
- Au moins 100 sprites non agrandis par ligne (budget de 1600 pixels/ligne).
- Agrandissement ×2/×4/×8, miroir, rotation 90°, sprites ancrés/relatifs,
  index transparent réglable (registre 0x4B, défaut 0xE3).
- Layer 2 : 256×192 8 bpp (ligne par ligne) ; 320×256 8 bpp et 640×256 4 bpp
  (colonne par colonne).
- ULA : Timex haute résolution 512×192, Timex hi-colour 8×1, LoRes 128×96.
- Palette : entrées RRRGGGBB + 9ᵉ bit bleu (512 couleurs), 256 simultanées.
- Sources : <https://wiki.specnext.dev/Sprites>, <https://wiki.specnext.dev/Layer_2>,
  <https://wiki.specnext.dev/Palettes>, <https://wiki.specnext.dev/Video_Modes>.

### Oric-1 / Atmos — confiance haute

Le mode HIRES est implémenté depuis le jalon 4 (voir [oric-hires]) ; les
points ci-dessous (valeurs 32–63, inversion) y sont résolus.

- HIRES 240×200 : 40 octets × 200 lignes, 6 pixels par octet.
- Bit 7 : inversion de l'octet. Bit 6 = 1 : 6 pixels dans les bits 5–0.
  Bits 6 et 5 à 0 : **attribut série** (0–7 encre, 16–23 papier…), affiché
  comme 6 pixels de papier et valable jusqu'à la fin de la ligne.
- Conséquence : 2 couleurs par cellule 6×1 et tout changement de couleur
  coûte une cellule. Le cahier (« 2 couleurs par 6 pixels ») est conforme.
- Non confirmé : effet exact de l'inversion sur les couleurs.
- Sources : <https://www.defence-force.org/computing/oric/coding/part_7/index.htm>.

### Thomson TO7, TO7/70, MO5, TO8, TO9, TO9+ — confiance haute (modes), moyenne (8×1 sur MO5)

MO5, TO7, TO7/70 et TO8 (attributs, bitmap 4, bitmap 16) sont implémentés
depuis le jalon 4 (voir [thomson-video]) ; le TO9/TO9+ reprend le mode
attributs du TO8 depuis le jalon 5 (`TO9_MODES`) ; ses modes bitmap et les
autres modes du TO8 restent prévus.

- TO7 : 320×200, 8 couleurs, 2 couleurs par 8×1.
- TO7/70, MO5 : 320×200, 16 couleurs, contrainte de proximité 8×1.
- TO8, TO9, TO9+, MO6 : **mêmes 8 modes** et même palette de 4096 couleurs
  (EF9369) : 160×200 16 c. ; 160×200 4 pages 5 c. ; 160×200 4 pages 2 c. ;
  320×200 16 c. avec contrainte ; 320×200 4 c. sans contrainte (« bitmap 4 ») ;
  320×200 2 pages 3 c. ; 320×200 2 c. ; 640×200 2 c.
- **Correction** : le TO9 n'ajoute pas un mode 320×200 4 couleurs au TO8 ; les
  deux ont les mêmes modes (le TO9 est d'ailleurs antérieur).
- Sources : <https://fr.wikipedia.org/wiki/Thomson_TO9>,
  <https://fr.wikipedia.org/wiki/Thomson_TO8>,
  <https://en.wikipedia.org/wiki/Thomson_TO7>,
  <https://fr.wikipedia.org/wiki/Thomson_MO5>.

### Enterprise 64/128 (Nick) — confiance haute (PIXEL, LPIXEL, ATTRIBUTE)

> Mode PIXEL implémenté au jalon 5, LPIXEL et ATTRIBUTE le 2026-11-25 (voir
> [enterprise-nick] plus haut). **Correction** confirmée : le mode
> ATTRIBUTE a des cellules 8×1 (une entrée de LPT par ligne), pas 8×8
> « comme le Spectrum ». L'entrelacé 640×512 et les palettes par bande de
> lignes restent prévus.
> Enterprise 64 vérifié le 2026-12-13 dans le pilote `ep64` (voir
> [enterprise-ep64]) : même Nick et mêmes modes, mais la page zéro d'EXOS
> est un segment vidéo et l'IS-BASIC n'a que 44 285 octets libres ; options
> `memoire` d'`ep-asm` et d'`ep-basic`.

### DAI Imagination Machine — confiance haute (modes graphiques)

> Modes graphiques 88, 176 et 352 points en 4 et 16 couleurs implémentés au
> jalon 5, 528 points le 2026-11-26 (voir [dai-pgg] plus haut).
> **Correction** n° 11 révisée : 528 points existe aussi en mode graphique
> (bits 5–4 = 11) ; la hauteur de 240 lignes de l'infobox n'a pas de source
> primaire, mais c'est celle que retient l'éditeur pour que la liste
> d'affichage tienne en mémoire. Restent prévus : modes caractères,
> changement de registre de couleur en cours d'écran.

### TI-99/4A — confiance haute

> Sprites matériels implémentés au jalon 2 (voir les sections détaillées
> plus haut) ; les autres modes restent prévus.

- Même VDP TMS9918A que le MSX1 : règles de sprites identiques. Profil
  `ti99/hw-sprite` (jalon 2) : il reprend les règles du profil MSX1, et
  l'export `msx1-patterns` lui est commun.
- Graphic II logiciel (`sw-graphic2`, « bitmap mode ») depuis le
  2026-12-12 (ADR-079) : voir `[tms9918-graphic2]` ; données
  `tms-graphic2` seules, validées par tests (non émulé).

### Amstrad CPC Plus / GX4000 (ASIC) — confiance haute

> Sprites matériels implémentés au jalon 2 (voir les sections détaillées
> plus haut) ; les autres modes restent prévus.

- 16 sprites 16×16, 4 bits/pixel, valeur 0 transparente → 15 couleurs prises
  dans des registres dédiés (palette 12 bits, 4096 couleurs).
- Pixel non agrandi = largeur d'un pixel mode 2. Registre d'agrandissement
  (`&6004 + 8n`) : bits 3–2 X, bits 1–0 Y ; `00` caché, `01` ×1, `10` ×2,
  `11` ×4.
- **Correction** : « choisir sprite mode 2, mode 1 ou mode 0 » désigne en
  réalité l'**agrandissement horizontal** ×1/×2/×4 (largeur d'un pixel mode
  2/1/0), indépendant du mode écran.
- Données : `&4000 + &100·n`, un pixel par octet (quartet bas), 16 octets par
  ligne.
- Méta-sprites (tuiles 16×16 juxtaposées) depuis l'ADR-060 ([meta-sprites]).
- Source : <https://oldwiki.cpcwiki.eu/index.php/Arnold_V_Specs_Revised>.

### MSX2 (V9938) — confiance haute

> Sprites matériels implémentés au jalon 2 et modes bitmap SCREEN 5 à 8 au
> jalon 5 (voir [v9938] et [v9938-bitmap] plus haut) ; les modes à motifs
> hérités du MSX1 restent prévus.

- Sprites mode 2 (SCREEN 4–8) : 32 sprites, **8 par ligne** ; table de
  couleurs de 16 octets par sprite (une couleur par ligne : bit 7 EC, bit 6
  CC, bit 5 IC, bits 3–0 couleur). CC = 1 : couleurs combinées par OU avec le
  sprite prioritaire de CC = 0.
- Palette 16 entrées × 9 bits (512 couleurs).
- SCREEN 5 256×212 16 c. ; 6 512×212 4 c. ; 7 512×212 16 c. ; 8 256×212
  256 couleurs fixes (octet GGGRRRBB).
- Sources : V9938 Technical Data Book <https://map.grauw.nl/resources/video/v9938/v9938.xhtml>,
  MSX2 Technical Handbook ch. 4.

### MSX2+ (V9958) — confiance haute

- **Correction** : pas de « 16 millions de couleurs ». SCREEN 12 (YJK) :
  19 268 couleurs ; SCREEN 10/11 (YJK+YAE) : 12 499 couleurs YJK + 16 de
  palette ; 256×212 (les deux modes sont implémentés et vérifiés, voir
  [msx2plus-yjk] et [msx2plus-yae]).
- Encodage YJK par groupe de 4 pixels (un octet par pixel) : bits 7–3 = Y du
  pixel ; bits 2–0 = K bas, K haut, J bas, J haut pour les octets 1 à 4.
  J et K signés sur 6 bits. R = Y+J, G = Y+K, B = (5Y−2J−K+2)/4 (arrondi
  d'openMSX, voir [msx2plus-yjk]).
- SCREEN 12 est implémenté depuis le jalon 5 (voir [msx2plus-yjk]) ;
  SCREEN 10/11 et les sprites matériels restent prévus.
- Source : <https://map.grauw.nl/articles/yjk/>.

### MSX turbo R — confiance haute

- Même VDP V9958 que le MSX2+. **Correction** : aucun mode 512×512 en 256
  couleurs ; maximum 512×212 (424 entrelacé) en 4 ou 16 couleurs.
- Implémenté au jalon 5 avec les modes du MSX2+ (voir [msx-turbo-r]) ;
  vérifié dans openMSX 19.1 (FS-A1GT, Z80 et R800) le 2026-11-26.
- Source : <https://en.wikipedia.org/wiki/MSX_turbo_R>.

### Amiga OCS/ECS/AGA — confiance haute

Les sprites AGA (16/32/64 pixels, palette 24 bits) sont implémentés depuis
le jalon 4 (voir [amiga-aga]), les bitplans OCS et AGA au jalon 5 (voir
[amiga-planar]), EHB, HAM6 et la routine blitter le 2026-11-24, HAM8 le
2026-11-25 (voir [amiga-ham-ehb]) ; écrans entrelacés, 640×256 en
256 couleurs et SPRES restent prévus.

> Sprites matériels implémentés au jalon 2 (voir les sections détaillées
> plus haut) ; les autres modes restent prévus.

- OCS/ECS : 8 sprites de 16 pixels, hauteur libre, 2 bpp (3 couleurs +
  transparent) ; paires 0/1, 2/3, 4/5, 6/7 partageant les registres 17–19,
  21–23, 25–27, 29–31 ; paire attachée : 15 couleurs + transparent ; palette
  12 bits. Paires attachées juxtaposées (objets de 32 à 64 pixels) depuis
  l'ADR-061 ([amiga-attached-columns]) ; sur l'AGA, colonnes de 16, 32 ou
  64 pixels (objets jusqu'à 256 pixels) depuis l'ADR-063
  ([amiga-aga-columns]).
- **Correction** : sur ECS, les sprites ne sont pas toujours en basse
  résolution (pixels de 70 ns en superhires).
- AGA : largeur 16/32/64 (FMODE), résolution des sprites sélectionnable
  indépendamment de l'écran, banque de couleurs sélectionnable, palette
  256 × 24 bits.
- Sources : <https://wiki.amigaos.net/wiki/Hardware_Sprites>, Amiga Hardware
  Reference Manual (chapitre Sprites).

### Atari ST / STE / Falcon 030 — confiance haute (modes), moyenne (détails)

ST et STE (basse et moyenne résolution) sont implémentés depuis le jalon 4
(voir [atari-st]) ; haute résolution, blitter et Falcon restent prévus.

- ST : 512 couleurs (3 bits/composante) ; 320×200 16 c., 640×200 4 c.,
  640×400 mono ; basse résolution = 4 plans entrelacés par mots de 16 bits.
- STE : 4096 couleurs (bit de poids faible stocké en tête, ordre « 0 3 2 1 ») ;
  blitter.
- Falcon : palette 262 144 couleurs (18 bits), 1/2/4/8 bpp + true colour
  16 bits ; jusqu'à 640×480 selon le moniteur.
- Non confirmé : résolutions exactes du true colour Falcon.

### Acorn Archimedes (VIDC1) — confiance haute

Les modes 9, 12 et 13 sont implémentés depuis le jalon 5 (voir
[archimedes-vidc]).

- 16 registres de palette × 12 bits (4096 couleurs) ; 1/2/4/8 bpp ; en 256
  couleurs, 4 bits par couleur sont fixés par le matériel.
- Un **pointeur matériel** de 32 pixels de large, 2 bpp (transparent + 3
  couleurs) : unique sprite matériel de la machine.
- Non vérifié : format de fichier Sprite de RISC OS.

### PC MCGA / VGA — confiance haute

Le mode 13h est implémenté depuis le jalon 5 (voir [pc-vga]).

- **Correction** : la palette est de **262 144 couleurs** (DAC 18 bits,
  6 bits/composante), pas 16 millions. MCGA : 320×200 256 c. (+ 640×480
  mono) ; VGA ajoute 640×480 16 c.
- Sources : <https://en.wikipedia.org/wiki/Multi-Color_Graphics_Array>,
  <https://en.wikipedia.org/wiki/Video_Graphics_Array>.

---

## Récapitulatif des corrections du cahier d'inception

| # | Formulation du cahier | Correction | Statut dans le code |
|---|---|---|---|
| 1 | SAM : « 259×192 » | 256×192 | appliqué (`sam.rs`, MODE 1 à 4) |
| 2 | C64 : « couleur 0 réservée pour la transparence » | motif de bits 0/00, pas la couleur noire | appliqué (`c64.rs`) |
| 3 | C64 : multicolore « en regroupant les sprites par paire » | bit par sprite `$D01C` | appliqué (`c64.rs`) |
| 4 | CPC : 160/320/640×256 | 200 lignes en standard | appliqué (`cpc.rs`) |
| 5 | CPC+ : « sprite mode 2/1/0 » | agrandissement ×1/×2/×4 | appliqué (`cpcplus.rs`, modes `hw-sprite-x1/x2/x4`) |
| 6 | MSX1 : mode « contraintes Spectrum » | inexistant (8×1 en SCREEN 2) | consigné |
| 7 | MSX2+ : « 16 millions de couleurs ? » | 19 268 (YJK) / 12 499 + 16 | appliqué à SCREEN 12 (`msx2plus.rs`, `sw-yjk`) et à SCREEN 10/11 (`sw-yae`, 2026-11-28) |
| 8 | turbo R : 512×512 256 couleurs | inexistant | appliqué (mode non proposé ; le turbo R reprend les modes du MSX2+) |
| 9 | TO9 = TO8 + 320×200 4 c. | modes identiques TO8/TO9 | appliqué au TO8 (bitmap 4) ; TO9 : mode attributs (`TO9_MODES`), modes bitmap prévus |
| 10 | Enterprise : 320×256 « comme Spectrum » | attributs 8×1 | appliqué (mode `sw-attr`, cellules 8×1 avec une entrée de LPT par ligne, vérifié dans MAME le 2026-11-25) |
| 11 | DAI : 528×240 | 528 points existe aussi en graphique (bits 5–4 = 11, MAME) ; 240 lignes : aucune source primaire | appliqué partiellement : modes `sw-528-16` et `sw-528-4` de 240 lignes, hauteur choisie pour que la liste d'affichage tienne au-dessus de `&4000` (vérifiés dans MAME le 2026-11-26) |
| 12 | MCGA : « 256 parmi 16 millions » | parmi 262 144 | appliqué (`vga.rs`, `sw-mode13h`) |
| 13 | Next : « 64 ou 128 sprites » | 128 sprites ; 64/128 = motifs | appliqué (`next.rs`) |
| 14 | Amiga ECS : sprites « dépendent résolution écran » | résolution des sprites propre (SPRES de BPLCON3, AGA) | consigné ; l'éditeur suppose des pixels de 140 ns |

## Points non résolus

- SAM Coupé : permutation des entrées 1 et 2 en MODE 3 à confirmer sur matériel (observée dans SimCoupe).
- CPC : dimensions d'overscan.
- Oric : signification exacte des valeurs 32–63 et effet de l'inversion sur
  la couleur.
- Atari : adresse des registres de palette, résolutions true colour Falcon.
- RISC OS : format des fichiers Sprite.
- Tandy 1000 SL/TL/RL : séquence Video II (registre 3 compris) et adresse physique de la page à confirmer sur matériel ; signature distinguant un SL/TL/RL d'un EX/HX.
- DAI : résolution verticale des modes 528 et inférieurs (l'éditeur retient 240 lignes en 528 points pour une raison de mémoire, non par une limite matérielle établie).
