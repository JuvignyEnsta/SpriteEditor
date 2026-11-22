# Vérification matérielle — sources, arbitrages et corrections du cahier

> Ce document trace, machine par machine, les **références consultées**, les
> **décisions** prises dans le code et les **désaccords** avec
> `conception/inception.md`. La formulation du cahier est conservée ; chaque
> correction est expliquée. Les clés entre crochets (`[zx-ula]`) sont celles
> utilisées dans le champ `references` des profils (`crates/sprite-hardware`).
>
> Date de la passe de vérification : **2026-11-22**. Méthode : recherche
> documentaire (manuels techniques, wikis de référence, datasheets),
> confrontation des sources, puis tests de conformité dans le code. Aucune
> vérification sur émulateur ni sur matériel réel n'a encore été faite.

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
   (sprite composite, prévue en phase 3).

Palette d'affichage : valeurs « Pepto » (approximation du signal VIC-II).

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

Palette d'affichage : valeurs approchées couramment publiées pour le
TMS9918A (variantes selon la source vidéo).

---

## Familles prévues (non éditables)

Les informations ci-dessous sont **consignées** pour préparer les phases
suivantes ; aucun profil éditable n'en dérive encore.

### SAM Coupé — confiance haute (modes), moyenne (attributs)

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

- HIRES 240×200 : 40 octets × 200 lignes, 6 pixels par octet.
- Bit 7 : inversion de l'octet. Bit 6 = 1 : 6 pixels dans les bits 5–0.
  Bits 6 et 5 à 0 : **attribut série** (0–7 encre, 16–23 papier…), affiché
  comme 6 pixels de papier et valable jusqu'à la fin de la ligne.
- Conséquence : 2 couleurs par cellule 6×1 et tout changement de couleur
  coûte une cellule. Le cahier (« 2 couleurs par 6 pixels ») est conforme.
- Non confirmé : effet exact de l'inversion sur les couleurs.
- Sources : <https://www.defence-force.org/computing/oric/coding/part_7/index.htm>.

### Thomson TO7, TO7/70, MO5, TO8, TO9, TO9+ — confiance haute (modes), moyenne (8×1 sur MO5)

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

### Enterprise 64/128 (Nick) — confiance moyenne-haute

- Bitmap : 640×256 2 c. (640×512 entrelacé), 320×256 4 c., 160×256 16 c.,
  80×256 256 c. ; modes LPIXEL à demi-résolution horizontale.
- Mode attributs : 320×256, bitmap 2 couleurs + un octet d'attribut par
  octet de bitmap (fond = quartet haut, encre = quartet bas).
- **Correction** : ce mode attribut est en cellules **8×1**, pas 8×8 « comme
  le Spectrum ».
- Palette : octet G2 R2 B1 G1 R1 B0 G0 R0 (256 couleurs) ; le mode peut
  changer à chaque ligne de la table des paramètres.
- Sources : <https://en.wikipedia.org/wiki/Enterprise_(computer)>,
  documentation Nick traduite <https://gist.github.com/TomHarte/561f5bc2459fa546e550a705715c76cb>.

### DAI Imagination Machine — confiance haute (manuel), faible (528×240)

- Résolution horizontale choisie **par ligne** : 88, 176 ou 352 points
  graphiques (528 en mode texte 66 caractères). Zone graphique maximale
  352×260. 16 couleurs.
- Mode 4 couleurs : 2 bits par point → 4 registres rechargeables à chaque
  ligne. Mode 16 couleurs : 2 couleurs par champ de 8 points.
- **Correction** : « 528×240 » n'apparaît que dans une infobox Wikipédia ;
  528 est la largeur du mode texte. Non confirmé.
- Sources : DAI Personal Computer Reference Manual ch. 3
  <https://electrickery.nl/comp/dai/PCRM/PCRM_c03.html>.

### TI-99/4A — confiance haute

- Même VDP TMS9918A que le MSX1 : règles de sprites identiques. Le profil
  `msx1/hw-sprite` sera réutilisé après ajout des formats propres au TI.

### Amstrad CPC Plus / GX4000 (ASIC) — confiance haute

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
- Source : <https://oldwiki.cpcwiki.eu/index.php/Arnold_V_Specs_Revised>.

### MSX2 (V9938) — confiance haute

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
  palette ; 256×212.
- Encodage YJK par groupe de 4 pixels (un octet par pixel) : bits 7–3 = Y du
  pixel ; bits 2–0 = K bas, K haut, J bas, J haut pour les octets 1 à 4.
  J et K signés sur 6 bits. R = Y+J, G = Y+K, B = (5Y−2J−K)/4.
- Un encodeur YJK devra donc optimiser chaque groupe 4×1 : pas de RGB libre
  par pixel.
- Source : <https://map.grauw.nl/articles/yjk/>.

### MSX turbo R — confiance haute

- Même VDP V9958 que le MSX2+. **Correction** : aucun mode 512×512 en 256
  couleurs ; maximum 512×212 (424 entrelacé) en 4 ou 16 couleurs.
- Source : <https://en.wikipedia.org/wiki/MSX_turbo_R>.

### Amiga OCS/ECS/AGA — confiance haute

- OCS/ECS : 8 sprites de 16 pixels, hauteur libre, 2 bpp (3 couleurs +
  transparent) ; paires 0/1, 2/3, 4/5, 6/7 partageant les registres 17–19,
  21–23, 25–27, 29–31 ; paire attachée : 15 couleurs + transparent ; palette
  12 bits.
- **Correction** : sur ECS, les sprites ne sont pas toujours en basse
  résolution (pixels de 70 ns en superhires).
- AGA : largeur 16/32/64 (FMODE), résolution des sprites sélectionnable
  indépendamment de l'écran, banque de couleurs sélectionnable, palette
  256 × 24 bits.
- Sources : <https://wiki.amigaos.net/wiki/Hardware_Sprites>, Amiga Hardware
  Reference Manual (chapitre Sprites).

### Atari ST / STE / Falcon 030 — confiance haute (modes), moyenne (détails)

- ST : 512 couleurs (3 bits/composante) ; 320×200 16 c., 640×200 4 c.,
  640×400 mono ; basse résolution = 4 plans entrelacés par mots de 16 bits.
- STE : 4096 couleurs (bit de poids faible stocké en tête, ordre « 0 3 2 1 ») ;
  blitter.
- Falcon : palette 262 144 couleurs (18 bits), 1/2/4/8 bpp + true colour
  16 bits ; jusqu'à 640×480 selon le moniteur.
- Non confirmé : résolutions exactes du true colour Falcon.

### Acorn Archimedes (VIDC1) — confiance haute

- 16 registres de palette × 12 bits (4096 couleurs) ; 1/2/4/8 bpp ; en 256
  couleurs, 4 bits par couleur sont fixés par le matériel.
- Un **pointeur matériel** de 32 pixels de large, 2 bpp (transparent + 3
  couleurs) : unique sprite matériel de la machine.
- Non vérifié : format de fichier Sprite de RISC OS.

### PC MCGA / VGA — confiance haute

- **Correction** : la palette est de **262 144 couleurs** (DAC 18 bits,
  6 bits/composante), pas 16 millions. MCGA : 320×200 256 c. (+ 640×480
  mono) ; VGA ajoute 640×480 16 c.
- Sources : <https://en.wikipedia.org/wiki/Multi-Color_Graphics_Array>,
  <https://en.wikipedia.org/wiki/Video_Graphics_Array>.

---

## Récapitulatif des corrections du cahier d'inception

| # | Formulation du cahier | Correction | Statut dans le code |
|---|---|---|---|
| 1 | SAM : « 259×192 » | 256×192 | prévu (non éditable) |
| 2 | C64 : « couleur 0 réservée pour la transparence » | motif de bits 0/00, pas la couleur noire | appliqué (`c64.rs`) |
| 3 | C64 : multicolore « en regroupant les sprites par paire » | bit par sprite `$D01C` | appliqué (`c64.rs`) |
| 4 | CPC : 160/320/640×256 | 200 lignes en standard | appliqué (`cpc.rs`) |
| 5 | CPC+ : « sprite mode 2/1/0 » | agrandissement ×1/×2/×4 | consigné |
| 6 | MSX1 : mode « contraintes Spectrum » | inexistant (8×1 en SCREEN 2) | consigné |
| 7 | MSX2+ : « 16 millions de couleurs ? » | 19 268 (YJK) / 12 499 + 16 | consigné |
| 8 | turbo R : 512×512 256 couleurs | inexistant | consigné |
| 9 | TO9 = TO8 + 320×200 4 c. | modes identiques TO8/TO9 | consigné |
| 10 | Enterprise : 320×256 « comme Spectrum » | attributs 8×1 | consigné |
| 11 | DAI : 528×240 | non confirmé (528 = mode texte) | consigné |
| 12 | MCGA : « 256 parmi 16 millions » | parmi 262 144 | consigné |
| 13 | Next : « 64 ou 128 sprites » | 128 sprites ; 64/128 = motifs | consigné |
| 14 | Amiga ECS : sprites « dépendent résolution écran » | résolution des sprites propre (70 ns en superhires) | consigné |

## Points non résolus

- SAM Coupé : correspondance attribut → CLUT en MODE 1/2.
- CPC : dimensions d'overscan.
- Oric : signification exacte des valeurs 32–63 et effet de l'inversion sur
  la couleur.
- Atari : adresse des registres de palette, résolutions true colour Falcon.
- RISC OS : format des fichiers Sprite.
- DAI : résolution verticale des modes 528 et inférieurs.
