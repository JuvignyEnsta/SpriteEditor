//! Sprites composés : décomposition d'une image en sprites matériels.
//!
//! Un sprite composé (`sprite_core::Sprite::layers`) est dessiné comme
//! **une seule image** dans une palette logique étendue où chaque index
//! désigne une couche (`sprite_core::LayerKind::indices`). Ce module en tire
//! les sprites matériels, sans GUI et de façon **déterministe** :
//!
//! - [`decompose_frame`] : décomposition « au mieux » d'une frame (toujours
//!   des couches, plus la liste des problèmes localisés) ; elle sert à
//!   l'aperçu matériel et à la réparation ; [`decompose_sprite_frame`] y
//!   ajoute le budget d'une grille × couches (sprite entier nécessaire) ;
//! - [`decompose`] : décomposition stricte pour les exports (couches prêtes
//!   pour les encodeurs des modes simples, ou diagnostics) ;
//! - [`hardware_indices`] : ce que le circuit affiche, couches empilées selon
//!   la priorité matérielle, exprimé en index de l'image composée ;
//! - [`sprite_diagnostics`], [`frame_diagnostics`] : diagnostics de la
//!   validation (pile de couches, pixels non représentables) ;
//! - [`snap_pairs`] : peinture par paires de la couche multicolore ;
//! - [`repair`], [`repair_sprite`] : réparation explicite (mode assisté) ;
//! - [`grid_sprites`], [`grid_hidden`], [`grid_row_counts`] : sprites
//!   matériels d'une grille × couches (ADR-073 pour le C64, ADR-074 pour le
//!   TMS9918A, ADR-075 pour le V9938/V9958) et ceux que le circuit n'affiche
//!   pas.
//!
//! ## Commodore 64 ([`CompositionRule::C64MulticolorHires`])
//!
//! Références : C. Bauer, *The MOS 6567/6569 video controller (VIC-II)*
//! (`vic-ii.txt`), § 3.8 ; C64-Wiki, *Sprite* ; clé `c64-vic` de
//! `docs/hardware/verification.md`. L'image mesure 24×21 pixels **haute
//! résolution** (ou un multiple, voir « Grille × couches » ci-dessous). Index 0 : transparent ; 1, 2, 3 : couche multicolore
//! (`$D025`, `$D027+n`, `$D026`) ; `3 + k` : couche haute résolution de rang
//! `k` (`$D027+n`). La pile va de l'avant vers l'arrière : la couche de rang
//! `r` devient le sprite matériel `base + r`, car le sprite de plus petit
//! numéro est devant (vic-ii.txt § 3.8.2). Toutes les couches ont la même
//! position et le même agrandissement.
//!
//! Règles de décomposition :
//!
//! 1. un pixel d'index `3 + k` va dans la couche haute résolution `k`
//!    (bit 1), et nulle part ailleurs ;
//! 2. dans la couche multicolore, la paire de pixels (x pair, x + 1) prend
//!    l'index multicolore commun des pixels de la paire qui en ont un : un
//!    sprite multicolore affiche ses pixels doubles en largeur (vic-ii.txt
//!    § 3.8, « the sprite's horizontal resolution is halved ») ;
//! 3. quand la paire a une valeur multicolore `v`, chacun de ses deux pixels
//!    doit valoir `v` ou appartenir à une couche haute résolution **placée
//!    devant** la couche multicolore ; sinon le circuit afficherait `v` à sa
//!    place : un pixel transparent ou d'un autre index multicolore donne
//!    `compose.c64-mc-pair`, un pixel d'une couche haute résolution placée
//!    **derrière** donne `compose.c64-hidden` ;
//! 4. un index qui n'appartient à aucune couche de la pile (couche absente)
//!    donne `compose.no-layer`.
//!
//! Choix « au mieux » (documentés, utilisés par l'aperçu et la réparation) :
//! deux index multicolores différents dans une paire → l'index du pixel de
//! **gauche** ; un pixel transparent ou masqué dans une paire multicolore
//! → la paire garde sa valeur multicolore ; un index sans couche n'est
//! affiché par aucune couche.
//!
//! Propriété (testée) : pour toute frame sans problème, [`hardware_indices`]
//! redonne exactement l'image composée.
//!
//! ### Grille × couches (ADR-073)
//!
//! L'image peut mesurer un multiple de 24×21 (jusqu'à 192×168,
//! [`CompositionRule::grid_tile`]). Les règles ci-dessus s'appliquent à toute
//! l'image (une paire ne chevauche jamais deux tuiles : 24 est pair) ; chaque
//! couche se découpe ensuite en tuiles de 24×21 depuis le coin supérieur
//! gauche, et chaque tuile **occupée** (la couche y a un pixel dans au moins
//! une frame du sprite) devient un sprite matériel placé à la position de
//! l'objet + `(24·col, 21·ligne)`, avec la couleur propre de la couche
//! ([`grid_sprites`]). Les numéros sont attribués couche par couche, de
//! l'avant vers l'arrière : la priorité entre couches reste celle de la pile,
//! d'une tuile à l'autre. Budget : 8 sprites en tout ; les tuiles au-delà
//! donnent `compose.grid-budget` (sprite : [`grid_diagnostics`] ; frame,
//! localisé sur la tuile : [`decompose_sprite_frame`]) et ne sont pas
//! affichées par l'aperçu matériel. Une image de 24×21 donne exactement un
//! sprite par couche, comme avant la grille.
//!
//! ## TMS9918A, MSX1 et TI-99/4A ([`CompositionRule::PriorityOverlay`])
//!
//! Références : MSX2 Technical Handbook, ch. 4, § 5.2.1 (*Number of sprites
//! to be displayed*) ; MSX Red Book, ch. 2 (*Sprites*, *VDP Status
//! Register*) ; TI VDP Programmer's Guide ; clé `tms9918` de
//! `docs/hardware/verification.md` (ADR-056). L'image a la taille des
//! sprites du mode (8×8 ou 16×16). Index 0 : transparent ; `k` : plan de rang
//! `k` (1 à 32), dont la couleur est l'octet 3 de sa table d'attributs. La
//! pile va de l'avant vers l'arrière : la couche de rang `r` devient le plan
//! `base + r`, car le plan de plus petit numéro est devant (« sprites with
//! the smallest numbers have the highest priority »). Tous les plans ont la
//! même position ; taille et agrandissement sont globaux.
//!
//! Règles de décomposition :
//!
//! 1. un pixel d'index `k` va dans le plan `k` (bit 1 du motif), et nulle
//!    part ailleurs : les autres plans sont transparents à cet endroit, si
//!    bien qu'**aucun pixel n'est jamais caché** par un autre plan de l'objet
//!    (il n'y a pas de pixels doubles comme sur le C64) ;
//! 2. le VDP n'affiche que les 4 premiers sprites d'une ligne (« up to 4
//!    sprites are placed in their order priority ») et compte un sprite sur
//!    toutes les lignes de sa plage verticale, motif vide compris (constaté
//!    dans openMSX et msxec, `sprite-verify msx1-composite`). Tous les plans
//!    d'un objet couvrent les mêmes lignes : ceux de rang 4 et plus (5ᵉ plan
//!    et suivants) ne sont **jamais** affichés. Un pixel d'un tel plan donne
//!    `compose.tms-line-limit` (le pixel serait perdu) ; une pile de plus de
//!    4 plans reçoit un avertissement `compose.tms-per-line` ;
//! 3. un index qui n'appartient à aucun plan de la pile donne
//!    `compose.no-layer`.
//!
//! Choix « au mieux » : un pixel d'un plan non affiché ou sans couche est
//! transparent dans l'aperçu matériel et après réparation.
//!
//! ### Grille × couches (ADR-074)
//!
//! L'image peut mesurer un multiple de 8×8 (jusqu'à 256×192,
//! [`CompositionRule::grid_tile`]) : tuiles de 16×16 si ses deux dimensions
//! sont multiples de 16, de 8×8 sinon (taille globale des sprites, registre
//! 1). La règle 1 s'applique à toute l'image ; chaque plan se découpe ensuite
//! en tuiles et chaque tuile **occupée** (dans au moins une frame) devient un
//! sprite matériel de la couleur du plan, placé à la position de l'objet +
//! `(16·col, 16·ligne)` ([`grid_sprites`], numérotation plan par plan puis
//! tuile par tuile ligne par ligne, comme sur le C64). La règle 2 devient une
//! règle **par rangée de tuiles** : les tuiles d'une rangée couvrent les
//! mêmes lignes, le VDP n'affiche que les 4 premières par numéro
//! ([`grid_hidden`]) ; au-delà, `compose.grid-line` (sprite : par rangée,
//! [`grid_diagnostics`] ; frame : par tuile, [`decompose_sprite_frame`]). Au-delà
//! de 32 sprites en tout, `compose.grid-budget`. L'avertissement
//! `compose.tms-per-line` ne s'applique qu'aux images d'une seule tuile
//! ([`sprite_stack_diagnostics`]). Une image de 8×8 ou de 16×16 donne
//! exactement un sprite par plan, comme avant la grille.
//!
//! ## V9938/V9958, MSX2, MSX2+ et turbo R ([`CompositionRule::V9938Planes`])
//!
//! Références : MSX2 Technical Handbook, ch. 4, § 5.3.1 (*Number of sprites
//! to be displayed*) et § 5.3.2 (*Sprite colour table*, bit CC, figure
//! 4.68) ; V9938 Technical Data Book ; code d'openMSX
//! (`SpriteConverter::drawMode2`, `SpriteChecker::checkSprites2`) ; clé
//! `v9938` de `docs/hardware/verification.md` (ADR-057). L'image a la taille
//! des sprites du mode (8×8 ou 16×16) et ses pixels sont des **codes de
//! couleur** (0 transparent, 1 à 15) : la palette du sprite est la palette du
//! VDP. Chaque plan a, pour chaque ligne, un octet de la table de couleurs
//! (bit 6 CC, bits 3–0 code) ; la pile va de l'avant vers l'arrière et la
//! couche de rang `r` devient le plan `n + r` (plus petit numéro devant). La
//! technique ([`V9938Combine`]) est commune aux plans :
//!
//! 1. **superposition** (CC = 0 sur toutes les lignes) : sur chaque ligne,
//!    les couleurs employées sont rangées par code croissant et la `k`-ième
//!    va au plan `k` ; un pixel va dans un seul plan. Plus de couleurs que
//!    de plans sur une ligne : `compose.v9938-line-colours` (au mieux, les
//!    couleurs les plus employées sont gardées, à égalité le plus petit code) ;
//! 2. **OU à codes fixes** : le plan `r` a le code `c_r` sur toutes ses
//!    lignes, le premier plan CC = 0, les suivants CC = 1 ; un pixel de code
//!    `v` met à 1 le bit de chaque plan dont le code est inclus dans `v`
//!    (`c_r & !v == 0`). Le VDP affiche le OU des codes des plans qui se
//!    recouvrent : `v` est représentable si ce OU vaut `v`, sinon
//!    `compose.v9938-or-code` (au mieux, le VDP affiche le OU obtenu) ;
//! 3. **OU à codes libres par ligne** : pour chaque ligne, la décomposition
//!    cherche `k` codes (k = 0, 1, … jusqu'au nombre de plans, au plus 4),
//!    parmi les combinaisons de codes croissants 1 à 15 prises dans l'ordre
//!    lexicographique, dont les OU couvrent toutes les couleurs de la ligne ;
//!    la première trouvée est retenue (recherche exhaustive, donc
//!    déterministe ; 1 941 combinaisons au plus, ensembles de OU
//!    précalculés). Les plans sans code sur la ligne y ont le code 0 et un
//!    motif vide. Aucune combinaison : `compose.v9938-or-line` (au mieux,
//!    celle des combinaisons de taille maximale qui représente le plus de
//!    pixels, la première à égalité).
//!
//! Affichage ([`hardware_indices`]), d'après openMSX : sur une ligne, les
//! plans qui précèdent le premier plan à CC = 0 ne sont pas affichés ; pour
//! chaque pixel, le premier plan (de l'avant vers l'arrière, à partir de ce
//! plan) qui a un bit à 1 et un code non nul donne sa couleur, combinée par
//! OU avec les plans suivants **à CC = 1** qui ont un bit à 1 au même
//! endroit (jusqu'au prochain plan à CC = 0). Le plan de base couvre toutes
//! les lignes de l'objet, même là où son motif est vide : les plans à CC = 1
//! y sont donc affichés (règle d'openMSX ; msxec affiche de toute façon les
//! plans à CC = 1, voir ADR-018). Les plans à CC = 1 comptent dans la
//! limite de 8 sprites par ligne. Le bit IC (pas de collision) est laissé à
//! 0 : les lignes à CC = 1 ne provoquent déjà aucune collision avec leur plan
//! de base (§ 5.3.3), et les pixels de plans superposés ne se recouvrent
//! jamais. Le bit EC (décalage de 32 pixels) est laissé à 0.
//!
//! Propriété (testée) : pour toute frame sans problème, [`hardware_indices`]
//! redonne exactement l'image composée, pour les trois techniques.
//!
//! ### Grille × couches (ADR-075)
//!
//! L'image peut mesurer un multiple de 8×8 (jusqu'à 256×208,
//! [`CompositionRule::grid_tile`]) : tuiles de 16×16 si ses deux dimensions
//! sont multiples de 16, de 8×8 sinon (taille globale des sprites, bit SI du
//! registre 1 ; l'agrandissement MAG est distinct). Chaque plan couvre toute
//! l'image ; la décomposition choisit les codes **tuile par tuile** sur
//! chaque ligne (une colonne de tuiles = un octet de couleur par ligne,
//! [`LayerPixels::line_attr`]) et chaque tuile **occupée** d'un plan (dans au
//! moins une frame) devient un sprite matériel avec sa propre table de
//! couleurs par ligne. Numérotation **case par case** (ligne par ligne), puis
//! plan par plan dans la case ([`grid_sprites`]) : c'est la seule qui laisse
//! les plans à CC = 1 d'une case juste après son plan de base, condition du
//! OU (une numérotation plan par plan mettrait le plan de base de la case
//! suivante entre les deux et casserait la chaîne CC). En OU, la tuile du
//! plan de base d'une case occupée est **toujours gardée**, même vide : elle
//! porte la ligne à CC = 0 sans laquelle les plans à CC = 1 de la case ne
//! seraient pas affichés. Le OU ne joue qu'entre sprites qui se recouvrent :
//! les tuiles de cases différentes ne se recouvrent jamais. Budgets : 32
//! sprites en tout (`compose.grid-budget`) et 8 par ligne
//! (`compose.grid-line`, par rangée de tuiles, plans à CC = 1 compris :
//! un sprite compte sur toute sa plage verticale, motif vide compris). La
//! réparation rend transparents les pixels qui mettent un bit dans une tuile
//! non affichée (sinon la tuile resterait occupée). Propriété (testée) : pour
//! toute frame sans problème de grille, l'image affichée — par
//! [`hardware_indices`] et par un modèle indépendant du VDP appliqué aux
//! sprites exportés — est l'image composée.
//!
//! ## ZX Spectrum Next, sprites relatifs ([`CompositionRule::NextRelative`])
//!
//! Références : wiki.specnext.dev/Sprites (*Relative Sprites*, *Composite
//! Sprites*, *Unified Sprites*) ; VHDL du cœur `sprites.vhd` (l. 756–804 :
//! attributs d'un sprite relatif ; l. 900–948 : mémorisation de l'ancre ;
//! l. 907–915 : temps de tracé) ; clé `next-sprites` de
//! `docs/hardware/verification.md` (ADR-058). L'image mesure de 16×16 à
//! 128×128 pixels par pas de 16 ; ses pixels sont des **index de la palette
//! des sprites** (256 entrées). Elle est découpée en tuiles de 16×16 ; chaque
//! couche de la pile est une tuile (colonne, ligne) et devient un sprite
//! matériel. La première couche est l'**ancre** (sprite ordinaire), les
//! suivantes des sprites **relatifs**, rangés juste après elle dans la table
//! des attributs : le module ne retient que la **dernière ancre rencontrée**
//! dans l'ordre 0 → 127. Un relatif est placé en `ancre + (16·Δcol,
//! 16·Δligne)` ; ses X et Y de 8 bits sont signés (−128 à 127) : avec une
//! image d'au plus 128 pixels de côté, les décalages restent dans −112…112.
//! Les tuiles ne se recouvrent jamais : l'ordre de la pile ne change pas
//! l'image, seulement le choix de l'ancre.
//!
//! Règles de décomposition :
//!
//! 1. un pixel va dans la tuile qui le contient ; une case de la grille
//!    absente de la pile (tuile omise) ne peut avoir que des pixels
//!    transparents, sinon `compose.next-no-tile` ;
//! 2. **8 bits** : le motif reçoit l'index tel quel (octet `$E3`
//!    transparent, registre `$4B` par défaut), offset de palette 0 ;
//! 3. **4 bits** : la tuile d'offset `o` affiche l'entrée `16·o + q` pour un
//!    quartet `q` du motif, et le quartet 3 (quartet bas de `$4B`) est
//!    transparent (VHDL l. 963–971) : un pixel d'index `v` ≠ 3 doit vérifier
//!    `v / 16 = o` (sinon `compose.next-slice` : la tuile emploierait plus de
//!    16 couleurs) et `v mod 16 ≠ 3` (sinon `compose.next-nibble` : le pixel
//!    serait transparent). Une tuile a donc 15 couleurs + transparent ; avec
//!    des offsets différents, un méta-sprite 32×32 en emploie jusqu'à 60.
//!
//! Choix « au mieux » (aperçu matériel et réparation) : le circuit affiche
//! `16·o + (v mod 16)` pour un pixel hors de sa tranche, rien pour un quartet
//! 3 ou une tuile omise.
//!
//! Propriété (testée) : pour toute frame sans problème, [`hardware_indices`]
//! redonne exactement l'image composée.
//!
//! ## Méta-sprites juxtaposés, CPC Plus et RP6502 ([`CompositionRule::Tiles`])
//!
//! Références : *Arnold V Specs Revised* (clé `cpc-asic` de
//! `docs/hardware/verification.md`) ; documentation du VGA du Picocomputer
//! (`vga.html`, *Mode 5*, `mode5_csprite_t`) et micrologiciel v0.44 (clé
//! `rp6502-vga`) ; ADR-060. L'image est découpée en tuiles de côté `s` (16
//! sur le CPC Plus, la taille fixe d'un sprite de l'ASIC ; 64 sur le
//! RP6502, la taille maximale d'un sprite personnalisé), ligne par ligne à
//! partir du coin supérieur gauche ; la tuile de la case (c, l) couvre les
//! pixels `s·c … min(s·c + s, largeur) − 1` et de même en hauteur (au bord
//! droit ou bas, une tuile du RP6502 est réduite au reste, multiple de 4).
//! Chaque couche de la pile est une tuile ([`LayerKind::Tile`]) et devient un
//! sprite matériel du mode simple de la cible, placé à la position de
//! l'objet plus celle de sa case (`LayerFrame::offset`). Les pixels sont des
//! index de la palette du mode, 0 transparent ; les tuiles ne se recouvrent
//! pas et ont toutes la même palette (palette commune des sprites de l'ASIC ;
//! palette du sprite sur le RP6502) et le même agrandissement (CPC Plus).
//!
//! Règles de décomposition :
//!
//! 1. un pixel va dans la tuile qui le contient, tel quel ;
//! 2. un pixel opaque d'une case absente de la pile (tuile omise) ne serait
//!    pas affiché : `compose.no-tile` ;
//! 3. CPC Plus : 16 tuiles au plus (16 sprites, `compose.stack`) ; aucune
//!    limite par ligne (aucune n'est documentée ; constaté dans cpcec avec 16
//!    tuiles sur les mêmes lignes). RP6502 : aucun nombre fixe ; le budget de
//!    cycles par ligne, publié pour le RP6502-FPGA seulement, n'est pas
//!    modélisé.
//!
//! Choix « au mieux » : un pixel d'une case sans tuile est transparent dans
//! l'aperçu matériel et après réparation.
//!
//! Propriété (testée) : pour toute frame sans problème, [`hardware_indices`]
//! redonne exactement l'image composée.
//!
//! ## Colonnes de paires attachées, Amiga OCS/ECS (`TileTarget::AmigaAttached`)
//!
//! Références : *Amiga Hardware Reference Manual*, nœuds 00C3 (*Sprite
//! Priority* : « the lowest numbered sprite has the highest priority »),
//! 00C4 (*Reusing Sprite DMA Channels*), 00C5 (*Overlapped Sprites* :
//! « placing two sprites next to each other », figure 4-12) et 00C6
//! (*Attached Sprites* : paires 1→0, 3→2, 5→4, 7→6, bit ATTACH dans le
//! second mot de contrôle du sprite impair, registres 17–31, « any or all of
//! these attachments can be active during the same display field ») ; clé
//! `amiga-hrm` de `docs/hardware/verification.md` ; ADR-061. Même règle
//! [`CompositionRule::Tiles`] que les méta-sprites, avec des tuiles qui sont
//! des **colonnes** de 16 pixels sur toute la hauteur de l'image (une seule
//! rangée, `LayerKind::Tile { col, row: 0 }`). La couche de rang `r` devient
//! la paire attachée `r` : sprite pair `2r` (bits 0–1 de chaque pixel),
//! sprite impair `2r + 1` (bits 2–3, ATTACH), placée en `HSTART + 16·col`
//! (pixels basse résolution, résolution de `HSTART`), au même `VSTART` et
//! `VSTOP` que les autres colonnes. Une colonne coûte donc **deux** canaux
//! DMA sur 8 ([`CompositionRule::sprites_per_layer`]) : 4 colonnes au plus,
//! soit un objet de 64 pixels de large au plus. Toutes les colonnes affichent
//! les registres 17–31, communs à toutes les paires attachées : elles ont la
//! palette du sprite (15 couleurs + transparent) et n'ajoutent aucune
//! couleur. Les colonnes ne se recouvrent pas : la priorité (le plus petit
//! numéro devant) ne change pas l'image. La réutilisation verticale d'un
//! canal (nœud 00C4 : au moins une ligne d'écart entre deux usages) n'est
//! pas proposée.
//!
//! ## Colonnes de paires attachées, Amiga AGA (ADR-063)
//!
//! Même règle avec `chipset: AmigaChipset::Aga` (référence `amiga-aga` :
//! spécification AA, registres `FMODE`, `BPLCON4`, `SPRxPOS`/`SPRxCTL`) :
//! les colonnes ont la largeur `W` des sprites fixée par `FMODE` (bits 3–2 =
//! `00`, `01`, `11` pour 16, 32 ou 64 pixels), commune à tous les sprites de
//! l'écran, d'où un objet de `4·W` pixels au plus (256 en 64 pixels). La
//! colonne `c` est placée en `HSTART + W·c` ; le mode simple de chaque
//! colonne est `amiga-aga/hw-sprite-attached-W`. Toutes les paires attachées
//! lisent la banque de 16 registres choisie par OSPRM (`BPLCON4` bits 3–0) :
//! registres `OSPRM × 16 + 1…15`, communs à toutes les colonnes, en 24 bits.

use crate::model::{AmigaChipset, CompositionRule, ModeProfile, TileTarget};
use crate::profiles::{amiga, c64, cpcplus, msx1, msx2, next, rp6502};
use crate::repair::RepairOutcome;
use crate::validate::{Diagnostic, Location, Severity, diag};
use sprite_core::{
    Frame, HwColor, LayerKind, LayerStack, Palette, Point, Project, Px, Raster, Rect, Size, Sprite,
    SpriteRef, V9938Combine,
};
use sprite_i18n::{t, tr};
use std::borrow::Cow;

/// Pile de couches d'un sprite sans couches (`layers` absent) dans un mode
/// composé : C64, **une couche multicolore** (le sprite multicolore simple) ;
/// TMS9918A, **un plan** d'index 1 (le sprite monochrome simple) ; V9938,
/// **un plan superposé** (le sprite simple du mode 2, une couleur par ligne) ;
/// Spectrum Next, **une ancre** en (0, 0) (le sprite 16×16 simple ; pour une
/// image plus grande, voir [`default_stack_for`]) ; méta-sprite juxtaposé,
/// **une tuile** en (0, 0).
pub fn default_stack(rule: CompositionRule) -> LayerStack {
    match rule {
        CompositionRule::NextRelative { .. } => next_grid(Size::new(16, 16), false),
        CompositionRule::Tiles { .. } => LayerStack::new([LayerKind::Tile { col: 0, row: 0 }]),
        CompositionRule::C64MulticolorHires { .. } => LayerStack::new([LayerKind::C64Multicolor]),
        CompositionRule::PriorityOverlay { .. } => {
            LayerStack::new([LayerKind::TmsPlane { slot: 1 }])
        }
        CompositionRule::V9938Planes { .. } => LayerStack::new([LayerKind::V9938Plane {
            slot: 1,
            combine: V9938Combine::Overlay,
        }]),
    }
}

/// Pile par défaut d'un sprite de taille `size` : [`default_stack`], sauf
/// pour les règles à tuiles, où c'est la **grille complète** des tuiles de
/// l'image ([`tile_grid`] : Spectrum Next, groupe composite et offsets 0 ;
/// CPC Plus et RP6502, tuiles ligne par ligne).
pub fn default_stack_for(rule: CompositionRule, size: Size) -> LayerStack {
    if rule.is_tiled() {
        tile_grid(rule, size)
    } else {
        default_stack(rule)
    }
}

/// Grille complète des tuiles d'une image de taille `size` pour une règle à
/// tuiles : [`next_grid`] (groupe composite) sur le Spectrum Next ; sinon une
/// [`LayerKind::Tile`] par case de la taille [`CompositionRule::tile_size`]
/// (`⌈largeur / largeur de tuile⌉` colonnes, `⌈hauteur / hauteur de tuile⌉`
/// lignes), ligne par ligne ; sur l'Amiga, une seule rangée de colonnes de
/// 16 pixels (OCS/ECS) ou de 16, 32 ou 64 pixels (AGA). Pour une règle sans
/// tuiles : [`default_stack`].
///
/// ```
/// use sprite_core::{LayerKind, Size};
/// use sprite_hardware::compose::tile_grid;
/// use sprite_hardware::model::{AmigaChipset, CompositionRule, TileTarget};
/// let rule = CompositionRule::Tiles { target: TileTarget::Rp6502 { bpp: 4 } };
/// // 96×64 : tuiles de 64 pixels au plus, la seconde colonne en fait 32.
/// let g = tile_grid(rule, Size::new(96, 64));
/// assert_eq!(g.len(), 2);
/// assert_eq!(g.layers[1].kind, LayerKind::Tile { col: 1, row: 0 });
/// // Amiga : colonnes attachées de 16 pixels sur toute la hauteur.
/// let amiga = CompositionRule::Tiles {
///     target: TileTarget::AmigaAttached { chipset: AmigaChipset::Ocs, width: 16 },
/// };
/// let g = tile_grid(amiga, Size::new(48, 100));
/// assert_eq!(g.len(), 3);
/// assert_eq!(g.layers[2].kind, LayerKind::Tile { col: 2, row: 0 });
/// ```
pub fn tile_grid(rule: CompositionRule, size: Size) -> LayerStack {
    match rule {
        CompositionRule::NextRelative { .. } => next_grid(size, false),
        CompositionRule::Tiles { target } => {
            let tile = target.tile_size();
            let cols = size.width.div_ceil(tile.width).clamp(1, 255) as u8;
            let rows = size.height.div_ceil(tile.height).clamp(1, 255) as u8;
            LayerStack::new(
                (0..rows).flat_map(|row| (0..cols).map(move |col| LayerKind::Tile { col, row })),
            )
        }
        _ => default_stack(rule),
    }
}

/// Cases `(colonne, ligne)` des tuiles d'une pile (Spectrum Next ou
/// méta-sprite juxtaposé), dans l'ordre de la pile.
pub fn stack_tiles(stack: &LayerStack) -> Vec<(u8, u8)> {
    stack.layers.iter().filter_map(|l| l.kind.tile()).collect()
}

/// Pixels de la case (colonne, ligne) d'une grille de tuiles de taille
/// `tile`, rognés à l'image de taille `size` (rectangle vide si la case est
/// hors de l'image).
///
/// ```
/// use sprite_core::{Rect, Size};
/// use sprite_hardware::compose::tile_cell;
/// // Colonne attachée de l'Amiga : 16 pixels de large, toute la hauteur.
/// let c = tile_cell(Size::new(16, 256), 2, 0, Size::new(64, 40));
/// assert_eq!(c, Rect::new(32, 0, 16, 40));
/// ```
pub fn tile_cell(tile: Size, col: u8, row: u8, size: Size) -> Rect {
    let (x0, y0) = (u32::from(col) * tile.width, u32::from(row) * tile.height);
    let w = size.width.saturating_sub(x0).min(tile.width);
    let h = size.height.saturating_sub(y0).min(tile.height);
    Rect::new(x0 as i32, y0 as i32, w, h)
}

/// Rang de la tuile qui contient le pixel `p` de l'image, pour une règle à
/// tuiles ; `None` si la case est absente de la pile ou si la règle n'a pas
/// de tuiles.
pub fn tile_rank(rule: CompositionRule, stack: &LayerStack, p: Point) -> Option<usize> {
    let tile = rule.tile_size()?;
    if p.x < 0 || p.y < 0 {
        return None;
    }
    let (col, row) = (p.x as u32 / tile.width, p.y as u32 / tile.height);
    stack.layers.iter().position(|l| {
        l.kind
            .tile()
            .is_some_and(|(c, r)| u32::from(c) == col && u32::from(r) == row)
    })
}

/// Pile sans les tuiles **entièrement transparentes dans toutes les frames**
/// du sprite (option « omettre les tuiles vides ») : elles n'occupent alors
/// aucun sprite matériel. Spectrum Next : [`next_omit_empty`] (l'ancre
/// retirée est remplacée). Méta-sprite juxtaposé : les tuiles restantes
/// gardent leur ordre ; une pile dont toutes les tuiles sont vides garde sa
/// première tuile. Sans effet pour les règles sans tuiles.
///
/// ```
/// use sprite_core::{LayerKind, Point, Size, Sprite};
/// use sprite_hardware::compose::{omit_empty_tiles, tile_grid};
/// use sprite_hardware::model::{CompositionRule, TileTarget};
/// let rule = CompositionRule::Tiles { target: TileTarget::CpcPlus { x_mag: 1 } };
/// let mut s = Sprite::new("s", Size::new(32, 16), 0).unwrap();
/// s.animations[0].frames[0].pixels.set(Point::new(20, 3), 5);
/// let kept = omit_empty_tiles(rule, &tile_grid(rule, s.size), &s);
/// assert_eq!(kept.layers.len(), 1);
/// assert_eq!(kept.layers[0].kind, LayerKind::Tile { col: 1, row: 0 });
/// ```
pub fn omit_empty_tiles(rule: CompositionRule, stack: &LayerStack, sprite: &Sprite) -> LayerStack {
    match rule {
        CompositionRule::NextRelative { .. } => next_omit_empty(rule, stack, sprite),
        CompositionRule::Tiles { target } => {
            let tile = target.tile_size();
            let empty = |c: u8, r: u8| {
                let cell = tile_cell(tile, c, r, sprite.size);
                sprite.animations.iter().flat_map(|a| &a.frames).all(|f| {
                    cell.points()
                        .all(|p| f.pixels.get(p).is_none_or(|v| v == 0))
                })
            };
            let mut kept: Vec<LayerKind> = stack
                .layers
                .iter()
                .map(|l| l.kind)
                .filter(|k| k.tile().is_none_or(|(c, r)| !empty(c, r)))
                .collect();
            if kept.is_empty() {
                kept.extend(stack.layers.first().map(|l| l.kind));
            }
            LayerStack::new(kept)
        }
        _ => stack.clone(),
    }
}

/// Pile effective d'un sprite : sa pile, ou [`default_stack_for`] sa taille
/// s'il n'en a pas.
pub fn effective_stack(rule: CompositionRule, sprite: &Sprite) -> Cow<'_, LayerStack> {
    match &sprite.layers {
        Some(stack) => Cow::Borrowed(stack),
        None => Cow::Owned(default_stack_for(rule, sprite.size)),
    }
}

/// Côté d'une tuile du Spectrum Next (motif de sprite 16×16).
pub const NEXT_TILE: u32 = 16;

/// Grille complète des tuiles d'une image de taille `size` (colonnes
/// `⌈largeur / 16⌉`, lignes `⌈hauteur / 16⌉`), ligne par ligne : la tuile
/// (0, 0) est l'ancre (`unified` : groupe unifié), les autres des relatifs ;
/// offsets de palette à 0.
///
/// ```
/// use sprite_core::{LayerKind, Size};
/// use sprite_hardware::compose::next_grid;
/// let g = next_grid(Size::new(48, 32), false);
/// assert_eq!(g.len(), 6);
/// assert_eq!(g.layers[0].kind, LayerKind::NextAnchor { col: 0, row: 0, palette_offset: 0, unified: false });
/// assert_eq!(g.layers[5].kind, LayerKind::NextRelative { col: 2, row: 1, palette_offset: 0 });
/// ```
pub fn next_grid(size: Size, unified: bool) -> LayerStack {
    let cols = size.width.div_ceil(NEXT_TILE).clamp(1, 255) as u8;
    let rows = size.height.div_ceil(NEXT_TILE).clamp(1, 255) as u8;
    let tiles: Vec<(u8, u8, u8)> = (0..rows)
        .flat_map(|row| (0..cols).map(move |col| (col, row, 0)))
        .collect();
    next_stack(&tiles, unified)
}

/// Réécrit les tuiles `tiles` (colonne, ligne, offset) en pile du Spectrum
/// Next : la première devient l'ancre (type `unified`), les autres des
/// relatifs.
pub fn next_stack(tiles: &[(u8, u8, u8)], unified: bool) -> LayerStack {
    LayerStack::new(
        tiles
            .iter()
            .enumerate()
            .map(|(i, &(col, row, palette_offset))| {
                if i == 0 {
                    LayerKind::NextAnchor {
                        col,
                        row,
                        palette_offset,
                        unified,
                    }
                } else {
                    LayerKind::NextRelative {
                        col,
                        row,
                        palette_offset,
                    }
                }
            }),
    )
}

/// Tuiles (colonne, ligne, offset) d'une pile du Spectrum Next, dans l'ordre
/// de la pile.
pub fn next_tiles(stack: &LayerStack) -> Vec<(u8, u8, u8)> {
    stack
        .layers
        .iter()
        .filter_map(|l| l.kind.next_tile())
        .collect()
}

/// Type (unifié ou non) du groupe d'une pile du Spectrum Next : celui de son
/// ancre ; faux sans ancre.
pub fn next_unified(stack: &LayerStack) -> bool {
    stack
        .layers
        .iter()
        .any(|l| matches!(l.kind, LayerKind::NextAnchor { unified: true, .. }))
}

/// Rang de la tuile qui contient le pixel `p` de l'image (Spectrum Next,
/// tuiles de 16×16) ; `None` si la case est absente de la pile ou si la pile
/// n'a pas de tuiles. Pour toute règle à tuiles, voir [`tile_rank`].
pub fn next_tile_rank(stack: &LayerStack, p: Point) -> Option<usize> {
    if p.x < 0 || p.y < 0 {
        return None;
    }
    let (col, row) = (p.x as u32 / NEXT_TILE, p.y as u32 / NEXT_TILE);
    stack.layers.iter().position(|l| {
        l.kind
            .next_tile()
            .is_some_and(|(c, r, _)| u32::from(c) == col && u32::from(r) == row)
    })
}

/// Valeur transparente de l'image d'un mode du Spectrum Next : `$E3` en
/// 8 bits (registre `$4B` par défaut), 3 en 4 bits (son quartet bas).
fn next_transparent(four_bit: bool) -> Px {
    if four_bit { 3 } else { 0xE3 }
}

/// Pixels de la case (colonne, ligne) de la grille des tuiles.
fn tile_rect(col: u8, row: u8) -> Rect {
    Rect::new(
        i32::from(col) * 16,
        i32::from(row) * 16,
        NEXT_TILE,
        NEXT_TILE,
    )
}

/// Vrai si toutes les frames du sprite sont transparentes dans la tuile
/// (colonne, ligne).
fn next_tile_empty(sprite: &Sprite, col: u8, row: u8, transparent: Px) -> bool {
    sprite.animations.iter().flat_map(|a| &a.frames).all(|f| {
        tile_rect(col, row)
            .points()
            .all(|p| f.pixels.get(p).is_none_or(|v| v == transparent))
    })
}

/// Pile sans les tuiles **entièrement transparentes dans toutes les frames**
/// du sprite (option « omettre les tuiles vides ») : elles n'occupent alors
/// aucun sprite matériel. Si l'ancre est retirée, la première tuile restante
/// la remplace (même type de groupe). Une pile dont toutes les tuiles sont
/// vides garde sa première tuile. Sans effet hors du Spectrum Next.
pub fn next_omit_empty(rule: CompositionRule, stack: &LayerStack, sprite: &Sprite) -> LayerStack {
    let CompositionRule::NextRelative { four_bit, .. } = rule else {
        return stack.clone();
    };
    let transparent = next_transparent(four_bit);
    let tiles = next_tiles(stack);
    let mut kept: Vec<(u8, u8, u8)> = tiles
        .iter()
        .copied()
        .filter(|&(c, r, _)| !next_tile_empty(sprite, c, r, transparent))
        .collect();
    if kept.is_empty() {
        kept.extend(tiles.first().copied());
    }
    next_stack(&kept, next_unified(stack))
}

/// 4 bits : offset de palette de chaque tuile déduit des pixels (la tranche
/// de 16 entrées la plus employée par ses pixels opaques dans toutes les
/// frames, la plus basse à égalité) ; une tuile vide garde son offset. Sans
/// effet en 8 bits et hors du Spectrum Next.
pub fn next_deduce_offsets(
    rule: CompositionRule,
    stack: &LayerStack,
    sprite: &Sprite,
) -> LayerStack {
    let CompositionRule::NextRelative { four_bit: true, .. } = rule else {
        return stack.clone();
    };
    let tiles: Vec<(u8, u8, u8)> = next_tiles(stack)
        .into_iter()
        .map(|(col, row, offset)| {
            let mut counts = [0usize; 16];
            for f in sprite.animations.iter().flat_map(|a| &a.frames) {
                for p in tile_rect(col, row).points() {
                    if let Some(v) = f.pixels.get(p).filter(|&v| v != 3 && v < 256) {
                        counts[(v / 16) as usize] += 1;
                    }
                }
            }
            let best = (0..16u8)
                .filter(|&s| counts[usize::from(s)] > 0)
                .max_by_key(|&s| (counts[usize::from(s)], std::cmp::Reverse(s)));
            (col, row, best.unwrap_or(offset))
        })
        .collect();
    next_stack(&tiles, next_unified(stack))
}

/// Nombre de sprites matériels (canaux) qu'occupe un sprite dans `mode` :
/// dans un mode composé, le nombre de couches multiplié par
/// [`CompositionRule::sprites_per_layer`] (une colonne attachée de l'Amiga
/// occupe deux canaux, sprite pair et sprite impair) ; pour une grille ×
/// couches (C64, ADR-073), le nombre de tuiles occupées de toutes les couches
/// ([`grid_sprites`]) ; 1 sinon.
///
/// ```
/// use sprite_core::{Size, Sprite};
/// use sprite_hardware::{compose::channels, find_mode};
/// let (_, mode) = find_mode("amiga-ocs", "hw-composite").unwrap();
/// let s = Sprite::new("s", Size::new(48, 16), 0).unwrap();
/// assert_eq!(channels(mode, &s), 6); // 3 colonnes × 2 canaux
/// ```
pub fn channels(mode: &ModeProfile, sprite: &Sprite) -> usize {
    mode.composition.map_or(1, |rule| {
        if rule.grid_tile(sprite.size).is_some() {
            return grid_sprites(rule, &effective_stack(rule, sprite), sprite)
                .len()
                .max(1);
        }
        effective_stack(rule, sprite).len().max(1) * rule.sprites_per_layer()
    })
}

/// Sprites matériels qui couvrent chaque ligne de l'image d'un sprite (une
/// entrée par ligne, `sprite.size.height` entrées) : [`channels`] sur toutes
/// les lignes, sauf pour les règles à tuiles (Spectrum Next, CPC Plus,
/// RP6502, Amiga) et les grilles × couches (C64) où une tuile ne compte que
/// sur les lignes de sa rangée (une colonne attachée de l'Amiga : deux canaux
/// sur toute la hauteur).
pub fn channels_per_row(mode: &ModeProfile, sprite: &Sprite) -> Vec<usize> {
    let h = sprite.size.height as usize;
    if let Some((rule, tile)) = mode
        .composition
        .and_then(|r| r.grid_tile(sprite.size).map(|t| (r, t)))
    {
        let sprites = grid_sprites(rule, &effective_stack(rule, sprite), sprite);
        let side = tile.height.max(1) as usize;
        return (0..h)
            .map(|y| {
                sprites
                    .iter()
                    .filter(|g| usize::from(g.row) == y / side)
                    .count()
            })
            .collect();
    }
    match mode.composition.and_then(|r| r.tile_size().map(|s| (r, s))) {
        Some((rule, tile)) => {
            let tiles = stack_tiles(&effective_stack(rule, sprite));
            let side = tile.height as usize;
            let per = rule.sprites_per_layer();
            (0..h)
                .map(|y| {
                    per * tiles
                        .iter()
                        .filter(|&&(_, r)| y / side == usize::from(r))
                        .count()
                })
                .collect()
        }
        None => vec![channels(mode, sprite); h],
    }
}

/// Sprite matériel d'une **grille × couches** (ADR-073) : la tuile
/// (`col`, `row`) de la couche de rang `rank` de la pile.
///
/// Voir [`CompositionRule::grid_tile`] et [`grid_sprites`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSprite {
    /// Rang de la couche dans la pile (0 = devant).
    pub rank: usize,
    /// Nature de la couche.
    pub kind: LayerKind,
    /// Colonne de la tuile (0 = gauche) : décalage `largeur de tuile · col`.
    pub col: u8,
    /// Ligne de la tuile (0 = haut) : décalage `hauteur de tuile · row`.
    pub row: u8,
}

/// Nombre de colonnes et de lignes de tuiles de taille `tile` d'une image de
/// taille `size` (`⌈largeur / largeur de tuile⌉`, de même en hauteur ; au
/// moins 1 × 1, au plus 255 × 255).
///
/// ```
/// use sprite_core::Size;
/// use sprite_hardware::compose::grid_cells;
/// assert_eq!(grid_cells(Size::new(24, 21), Size::new(48, 42)), (2, 2));
/// assert_eq!(grid_cells(Size::new(24, 21), Size::new(24, 21)), (1, 1));
/// ```
pub fn grid_cells(tile: Size, size: Size) -> (u32, u32) {
    (
        size.width.div_ceil(tile.width.max(1)).clamp(1, 255),
        size.height.div_ceil(tile.height.max(1)).clamp(1, 255),
    )
}

/// Sprites matériels d'un sprite d'une **grille × couches** (règle dotée de
/// [`CompositionRule::grid_tile`]), dans l'ordre des numéros de sprites :
/// couche par couche, de l'avant vers l'arrière, puis tuile par tuile ligne
/// par ligne. Le `k`-ième élément est le sprite matériel `n + k` (`n` =
/// premier sprite utilisé). Le résultat n'est **pas** borné par le budget :
/// les éléments de rang `CompositionRule::total_sprites` et au-delà sont les
/// tuiles en surnombre (`compose.grid-budget`). Vide pour une règle sans
/// grille.
///
/// Règles (ADR-073) :
///
/// - une tuile d'une couche est **occupée** si la couche y a au moins un
///   pixel dans **une** frame du sprite (toutes les animations) : la même
///   attribution vaut pour toutes les frames, si bien qu'une animation ne
///   change que les pointeurs de sprites, jamais les numéros, les couleurs ni
///   `$D01C` ; une tuile vide dans toutes les frames est omise ;
/// - une image d'**une seule** tuile (24×21 sur le C64) donne exactement un
///   sprite par couche, vide ou non, comme avant la grille (les exports des
///   projets existants ne changent pas) ; dans une grille de plusieurs tuiles,
///   une couche vide partout n'occupe aucun sprite (sauf si toutes le sont :
///   la première couche garde alors sa tuile (0, 0), un objet a au moins un
///   sprite) ;
/// - les numéros sont attribués couche par couche : toute tuile d'une couche
///   est devant toute tuile des couches placées derrière elle (le plus petit
///   numéro est devant sur le VIC-II, vic-ii.txt § 3.8.2) ; les tuiles d'une
///   même couche ne se recouvrent pas, leur ordre ne change pas l'image ;
/// - **V9938** (ADR-075) : numéros attribués **case par case** (ligne par
///   ligne), puis plan par plan dans la case. La priorité des plans est
///   gardée là où elle compte (deux tuiles de cases différentes ne se
///   recouvrent pas) et le groupe OU d'une case est consécutif, plan de base
///   (CC = 0) en tête : un plan à CC = 1 se combine avec le plan à CC = 0 de
///   numéro inférieur le plus proche (MSX2 Technical Handbook, ch. 4,
///   § 5.3.2 ; openMSX `SpriteConverter::drawMode2` n'ajoute au plan de base
///   que les plans à CC = 1 qui le suivent immédiatement). En OU, la tuile du
///   plan de base d'une case est gardée dès qu'une tuile de la case est
///   occupée.
///
/// ```
/// use sprite_core::{LayerKind, LayerStack, Point, Size, Sprite};
/// use sprite_hardware::compose::grid_sprites;
/// use sprite_hardware::model::CompositionRule;
/// let rule = CompositionRule::C64MulticolorHires { max_sprites: 8 };
/// let stack = LayerStack::new([LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor]);
/// let mut s = Sprite::new("s", Size::new(48, 21), 0).unwrap();
/// s.animations[0].frames[0].pixels.set(Point::new(30, 0), 4); // contour, tuile (1, 0)
/// s.animations[0].frames[0].pixels.set(Point::new(2, 5), 2); // corps, tuile (0, 0)
/// let g = grid_sprites(rule, &stack, &s);
/// assert_eq!(g.len(), 2);
/// assert_eq!((g[0].rank, g[0].col), (0, 1)); // sprite n : contour, devant
/// assert_eq!((g[1].rank, g[1].col), (1, 0)); // sprite n+1 : corps
/// ```
pub fn grid_sprites(rule: CompositionRule, stack: &LayerStack, sprite: &Sprite) -> Vec<GridSprite> {
    let Some(tile) = rule.grid_tile(sprite.size) else {
        return Vec::new();
    };
    let (cols, rows) = grid_cells(tile, sprite.size);
    let single = |rank: usize, kind: LayerKind| GridSprite {
        rank,
        kind,
        col: 0,
        row: 0,
    };
    if cols * rows == 1 {
        return stack
            .layers
            .iter()
            .enumerate()
            .map(|(rank, l)| single(rank, l.kind))
            .collect();
    }
    let cells = (cols * rows) as usize;
    let cell_of = |x: i32, y: i32| (y as u32 / tile.height * cols + x as u32 / tile.width) as usize;
    let mut used = vec![vec![false; cells]; stack.len()];
    let frames = sprite.animations.iter().flat_map(|a| &a.frames);
    if rule.index_per_layer() {
        // Un index désigne une couche : la tuile est occupée là où l'image
        // porte un index de la couche (pour la couche multicolore du C64, une
        // paire ne chevauche jamais deux tuiles : 24 est pair).
        for f in frames {
            for p in f.size().rect().points() {
                if let Some(r) = f.pixels.get(p).and_then(|v| stack.layer_of(v))
                    && let Some(cell) = used[r].get_mut(cell_of(p.x, p.y))
                {
                    *cell = true;
                }
            }
        }
    } else {
        // Couches sans index propre (V9938, ADR-075) : pixels non nuls de
        // chaque couche décomposée (tuile par tuile), ramenés aux coordonnées
        // de l'image.
        for f in frames {
            let w = f.size().width.max(1);
            for lp in decompose_frame(rule, stack, f).layers {
                let lw = lp.frame.size().width.max(1);
                for p in lp.frame.size().rect().points() {
                    if lp.frame.pixels.get(p).unwrap_or(0) != 0
                        && let Some(cell) = used
                            .get_mut(lp.rank)
                            .and_then(|u| u.get_mut(cell_of((p.x as u32 * w / lw) as i32, p.y)))
                    {
                        *cell = true;
                    }
                }
            }
        }
    }
    let v9938 = matches!(rule, CompositionRule::V9938Planes { .. });
    if v9938 && v9938_technique(stack).is_or() {
        // V9938 en OU (ADR-075) : le plan de base (CC = 0) d'une case est
        // gardé dès que la case a une tuile occupée ; sans lui, les plans à
        // CC = 1 de la case suivraient un autre plan de base ou, en tête de
        // ligne, ne seraient pas affichés.
        for cell in 0..cells {
            if used.iter().any(|u| u.get(cell).copied().unwrap_or(false))
                && let Some(base) = used.first_mut().and_then(|u| u.get_mut(cell))
            {
                *base = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut push = |rank: usize, col: u32, row: u32| {
        if used[rank][(row * cols + col) as usize] {
            out.push(GridSprite {
                rank,
                kind: stack.layers[rank].kind,
                col: col as u8,
                row: row as u8,
            });
        }
    };
    if v9938 {
        // V9938 (ADR-075) : case par case, puis plan par plan dans la case.
        // Un plan à CC = 1 se combine avec le plan à CC = 0 de numéro
        // inférieur le plus proche (MSX2 Technical Handbook, ch. 4, § 5.3.2) :
        // le groupe OU d'une case doit être consécutif, plan de base en tête.
        for row in 0..rows {
            for col in 0..cols {
                for rank in 0..stack.len() {
                    push(rank, col, row);
                }
            }
        }
    } else {
        for rank in 0..stack.len() {
            for row in 0..rows {
                for col in 0..cols {
                    push(rank, col, row);
                }
            }
        }
    }
    if out.is_empty() {
        out.extend(stack.layers.first().map(|l| single(0, l.kind)));
    }
    out
}

/// Sprites matériels d'une grille × couches **non affichés** par le circuit,
/// avec la raison (ADR-073, ADR-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridHidden {
    /// Numéro au-delà du nombre de sprites de la machine
    /// (`CompositionRule::total_sprites`) : `compose.grid-budget`.
    Budget,
    /// Au-delà des `per_line` premiers sprites de sa rangée de tuiles
    /// (TMS9918A : 4 par ligne) ; `position` est son rang dans la rangée
    /// (0 = premier, toujours au moins `per_line`) : `compose.grid-line`.
    Line {
        /// Rang du sprite parmi ceux de sa rangée, dans l'ordre des numéros.
        position: usize,
    },
}

/// Sprites matériels d'une grille × couches que le circuit n'affiche pas :
/// `(numéro, raison)` dans l'ordre des numéros (`sprites` = résultat de
/// [`grid_sprites`] pour une image de taille `size`).
///
/// - tout sprite de numéro au moins `CompositionRule::total_sprites` est en
///   surnombre ([`GridHidden::Budget`]) : il n'existe pas dans la table ;
/// - pour une règle limitée par ligne (TMS9918A, 4 par ligne) et une image de
///   **plusieurs** tuiles, les tuiles d'une même rangée couvrent exactement
///   les mêmes lignes (même Y de l'objet, même hauteur, rangées alignées) :
///   le VDP n'affiche que les `per_line` premières par numéro (« up to 4
///   sprites are placed in their order priority », MSX2 Technical Handbook,
///   ch. 4, § 5.2.1), les suivantes ne le sont sur **aucune** de leurs lignes
///   ([`GridHidden::Line`]). Seuls les sprites dans le budget total comptent.
///   Une image d'une seule tuile garde la règle par plan d'ADR-056
///   (`compose.tms-line-limit`, plans de rang 4 et plus).
///
/// Les sprites d'**autres** objets sur les mêmes lignes comptent aussi ; ils
/// sont vérifiés par les scènes (`scene.per-line`).
///
/// ```
/// use sprite_core::{LayerKind, LayerStack, Point, Size, Sprite};
/// use sprite_hardware::compose::{grid_hidden, grid_sprites, GridHidden};
/// use sprite_hardware::model::CompositionRule;
/// let rule = CompositionRule::PriorityOverlay { max_sprites: 32, per_line: 4 };
/// // 80×16 : une rangée de 5 tuiles de 16×16 sur un plan.
/// let mut s = Sprite::new("s", Size::new(80, 16), 0).unwrap();
/// s.layers = Some(LayerStack::new([LayerKind::TmsPlane { slot: 1 }]));
/// for col in 0..5 {
///     s.animations[0].frames[0].pixels.set(Point::new(16 * col, 3), 1);
/// }
/// let g = grid_sprites(rule, s.layers.as_ref().unwrap(), &s);
/// assert_eq!(grid_hidden(rule, s.size, &g), vec![(4, GridHidden::Line { position: 4 })]);
/// ```
pub fn grid_hidden(
    rule: CompositionRule,
    size: Size,
    sprites: &[GridSprite],
) -> Vec<(usize, GridHidden)> {
    let max = rule.total_sprites();
    let per_line = rule
        .per_line()
        .filter(|_| rule.is_multi_tile(size))
        .unwrap_or(usize::MAX);
    let mut on_row: std::collections::BTreeMap<u8, usize> = std::collections::BTreeMap::new();
    let mut out = Vec::new();
    for (number, g) in sprites.iter().enumerate() {
        if number >= max {
            out.push((number, GridHidden::Budget));
            continue;
        }
        let position = on_row.entry(g.row).or_default();
        if *position >= per_line {
            out.push((
                number,
                GridHidden::Line {
                    position: *position,
                },
            ));
        }
        *position += 1;
    }
    out
}

/// Sprites matériels par rangée de tuiles d'une grille × couches (une entrée
/// par rangée de la grille d'une image de taille `size`) : tuiles occupées de
/// toutes les couches dans le budget total. C'est ce que le VDP compte sur
/// chaque ligne de la rangée (TMS9918A : 4 au plus).
///
/// ```
/// use sprite_core::{LayerKind, LayerStack, Point, Size, Sprite};
/// use sprite_hardware::compose::{grid_row_counts, grid_sprites};
/// use sprite_hardware::model::CompositionRule;
/// let rule = CompositionRule::PriorityOverlay { max_sprites: 32, per_line: 4 };
/// let mut s = Sprite::new("s", Size::new(32, 32), 0).unwrap();
/// s.layers = Some(LayerStack::new([
///     LayerKind::TmsPlane { slot: 1 },
///     LayerKind::TmsPlane { slot: 2 },
/// ]));
/// let f = &mut s.animations[0].frames[0];
/// f.pixels.set(Point::new(0, 0), 1); // plan 1, tuile (0, 0)
/// f.pixels.set(Point::new(20, 0), 2); // plan 2, tuile (1, 0)
/// f.pixels.set(Point::new(20, 20), 2); // plan 2, tuile (1, 1)
/// let g = grid_sprites(rule, s.layers.as_ref().unwrap(), &s);
/// assert_eq!(grid_row_counts(rule, s.size, &g), vec![2, 1]);
/// ```
pub fn grid_row_counts(rule: CompositionRule, size: Size, sprites: &[GridSprite]) -> Vec<usize> {
    let Some(tile) = rule.grid_tile(size) else {
        return Vec::new();
    };
    let (_, rows) = grid_cells(tile, size);
    let mut out = vec![0; rows as usize];
    for g in sprites.iter().take(rule.total_sprites()) {
        if let Some(n) = out.get_mut(usize::from(g.row)) {
            *n += 1;
        }
    }
    out
}

/// Décomposition d'une frame **d'un sprite** : [`decompose_frame`], puis,
/// pour une grille × couches ([`CompositionRule::grid_tile`]), les budgets
/// de sprites matériels ([`grid_hidden`]) : les tuiles en surnombre (au-delà
/// de `CompositionRule::total_sprites`) et, sur le TMS9918A, celles qui
/// dépassent 4 sprites sur leur rangée, ne sont pas affichées. Leurs pixels
/// sont retirés des couches décomposées (l'aperçu matériel et la réparation
/// les montrent transparents ou recouverts) et chaque tuile cachée qui a des
/// pixels dans la frame donne un problème `compose.grid-budget` ou
/// `compose.grid-line` localisé sur sa case. Identique à [`decompose_frame`]
/// pour les autres techniques et dans les budgets.
///
/// Propriété (testée) : une frame sans problème est redonnée exactement par
/// [`hardware_indices`].
pub fn decompose_sprite_frame(
    rule: CompositionRule,
    stack: &LayerStack,
    sprite: &Sprite,
    frame: &Frame,
) -> Decomposition {
    let mut d = decompose_frame(rule, stack, frame);
    let size = frame.size();
    let Some(tile) = rule.grid_tile(size) else {
        return d;
    };
    let max = rule.total_sprites();
    let per_line = rule.per_line().unwrap_or(usize::MAX);
    let sprites = grid_sprites(rule, stack, sprite);
    for (number, why) in grid_hidden(rule, size, &sprites) {
        let Some(g) = sprites.get(number) else {
            continue;
        };
        let cell = tile_cell(tile, g.col, g.row, size);
        let Some(lp) = d.layers.iter_mut().find(|l| l.rank == g.rank) else {
            continue;
        };
        let lw = lp.frame.size().width;
        let (x0, x1) = (
            cell.x as u32 * lw / size.width.max(1),
            (cell.x as u32 + cell.width) * lw / size.width.max(1),
        );
        let mut lost = 0usize;
        for y in cell.y..cell.y + cell.height as i32 {
            for x in x0..x1 {
                let p = Point::new(x as i32, y);
                if lp.frame.pixels.get(p).unwrap_or(0) != 0 {
                    lp.frame.pixels.set(p, 0);
                    lost += 1;
                }
            }
        }
        if lost > 0 {
            let pixels = if rule.index_per_layer() {
                cell.points()
                    .filter(|&p| frame.pixels.get(p).is_some_and(|v| g.kind.owns(v)))
                    .count()
            } else {
                lost
            };
            let problem = match why {
                GridHidden::Budget => ComposeProblem::GridBudget {
                    rank: g.rank,
                    kind: g.kind,
                    col: g.col,
                    row: g.row,
                    number,
                    max,
                    pixels,
                },
                GridHidden::Line { position } => ComposeProblem::GridLine {
                    rank: g.rank,
                    kind: g.kind,
                    col: g.col,
                    row: g.row,
                    position,
                    per_line,
                    pixels,
                },
            };
            d.issues.push(ComposeIssue {
                problem,
                region: cell,
            });
        }
    }
    d
}

/// Diagnostics de budget d'une grille × couches (erreurs localisées sur le
/// sprite) :
///
/// - `compose.grid-budget` : plus de sprites matériels que la machine n'en a
///   ([`grid_sprites`]), avec le détail par couche ;
/// - `compose.grid-line` (TMS9918A, image de plusieurs tuiles) : une rangée de
///   tuiles a plus de sprites que le VDP n'en affiche par ligne
///   ([`grid_row_counts`]), une erreur par rangée, localisée sur ses lignes.
///
/// Vide dans les budgets, pour les autres techniques, et quand la pile a
/// déjà trop de couches (signalé par [`stack_diagnostics`]). Les pixels
/// perdus sont localisés frame par frame par [`decompose_sprite_frame`].
pub fn grid_diagnostics(
    rule: CompositionRule,
    stack: &LayerStack,
    sprite: &Sprite,
    loc: Location,
) -> Vec<Diagnostic> {
    let max = rule.total_sprites();
    let Some(tile) = rule.grid_tile(sprite.size) else {
        return Vec::new();
    };
    if stack.len() > max {
        return Vec::new();
    }
    let sprites = grid_sprites(rule, stack, sprite);
    let mut out = Vec::new();
    if sprites.len() > max {
        let detail: Vec<String> = stack
            .layers
            .iter()
            .enumerate()
            .map(|(rank, l)| {
                tr!(
                    "{} : {} tuile(s)",
                    layer_label(l.kind, &l.name),
                    sprites.iter().filter(|g| g.rank == rank).count()
                )
            })
            .collect();
        out.push(diag(
            Severity::Error,
            "compose.grid-budget",
            tr!(
                "{} sprites matériels pour {max} (tuiles non vides de toutes les couches : {}) ; les tuiles n+{max} et suivantes ne seraient pas affichées",
                sprites.len(),
                detail.join(", ")
            ),
            Some(t(
                "réduire l'image, effacer les tuiles en trop, retirer une couche, ou réparer (pixels des tuiles en surnombre effacés)",
            )),
            loc,
        ));
    }
    if let Some(per_line) = rule.per_line().filter(|_| rule.is_multi_tile(sprite.size)) {
        for (row, &n) in grid_row_counts(rule, sprite.size, &sprites)
            .iter()
            .enumerate()
        {
            if n <= per_line {
                continue;
            }
            let cell = tile_cell(tile, 0, row as u8, sprite.size);
            let tiles: Vec<String> = sprites
                .iter()
                .take(max)
                .filter(|g| usize::from(g.row) == row)
                .skip(per_line)
                .map(|g| {
                    let label = stack
                        .layers
                        .get(g.rank)
                        .map(|l| layer_label(l.kind, &l.name))
                        .unwrap_or_default();
                    format!("{label} ({}, {})", g.col, g.row)
                })
                .collect();
            out.push(diag(
                Severity::Error,
                "compose.grid-line",
                tr!(
                    "rangée de tuiles {row} (lignes {} à {} de l'image) : {n} sprites matériels sur chacune de ses lignes (tuiles occupées de tous les plans), le VDP n'en affiche que {per_line} par ligne ; non affichées : {}",
                    cell.y,
                    cell.y + cell.height as i32 - 1,
                    tiles.join(", ")
                ),
                Some(t(
                    "regrouper les couleurs d'une rangée sur moins de plans, effacer des tuiles, réduire la largeur, ou réparer (pixels des tuiles en trop effacés)",
                )),
                Location {
                    region: Some(Rect::new(0, cell.y, sprite.size.width, cell.height)),
                    ..loc
                },
            ));
        }
    }
    out
}

/// Diagnostics de la pile de couches d'un sprite de taille `size` :
/// [`stack_diagnostics`], sans l'avertissement `compose.tms-per-line` pour une
/// grille de plusieurs tuiles (ADR-074) : les plans d'une grille ne couvrent
/// pas tous les mêmes lignes, la limite par ligne y est vérifiée tuile par
/// tuile ([`grid_diagnostics`], `compose.grid-line`).
pub fn sprite_stack_diagnostics(
    rule: CompositionRule,
    stack: &LayerStack,
    size: Size,
    loc: Location,
) -> Vec<Diagnostic> {
    let mut out = stack_diagnostics(rule, stack, loc);
    if rule.is_multi_tile(size) {
        out.retain(|d| d.code != "compose.tms-per-line");
    }
    out
}

/// Libellé d'une couche (« Multicolore », « Haute résolution 2 », « Plan
/// 3 », « Ancre (0, 0) », « Relatif (1, 0) », « Tuile (1, 0) »), suivi de son nom libre s'il
/// y en a un, dans la langue courante.
pub fn layer_label(kind: LayerKind, name: &str) -> String {
    let base = match kind {
        LayerKind::C64Multicolor => t("Multicolore").to_owned(),
        LayerKind::C64Hires { slot } => tr!("Haute résolution {slot}"),
        LayerKind::TmsPlane { slot } => tr!("Plan {slot}"),
        LayerKind::V9938Plane { slot, combine } => match combine {
            V9938Combine::Overlay => tr!("Plan {slot}"),
            V9938Combine::OrCode(code) => tr!("Plan {slot} (OU, code {code})"),
            V9938Combine::OrFree => tr!("Plan {slot} (OU, code par ligne)"),
        },
        LayerKind::NextAnchor {
            col, row, unified, ..
        } => {
            if unified {
                tr!("Ancre ({col}, {row}), groupe unifié")
            } else {
                tr!("Ancre ({col}, {row})")
            }
        }
        LayerKind::NextRelative { col, row, .. } => tr!("Relatif ({col}, {row})"),
        LayerKind::Tile { col, row } => tr!("Tuile ({col}, {row})"),
    };
    if name.is_empty() {
        base
    } else {
        format!("{base} « {name} »")
    }
}

/// Remplace la pile de couches d'un sprite par `stack` et **efface** les
/// pixels dont l'index n'appartient plus à aucune couche (index de couche 1
/// à [`CompositionRule::max_index`] : 10 sur le C64, 32 sur le TMS9918A ; les
/// autres index sont signalés par la validation). Sur le V9938, aucun pixel
/// n'est effacé : l'image est en codes de couleur et les pixels que la
/// nouvelle pile ne représente pas sont signalés par la validation (et
/// réparables en mode assisté) ; de même pour les tuiles (Spectrum Next :
/// tuiles omises, pixels hors de la tranche d'une tuile ; méta-sprites du CPC
/// Plus et du RP6502 : tuiles omises). Une pile égale à
/// [`default_stack_for`] la taille du sprite est enregistrée comme `None`
/// (sprite simple, ou grille complète des tuiles). Retourne le nombre de pixels
/// effacés.
///
/// ```
/// use sprite_core::{LayerKind, LayerStack, Point, Size, Sprite};
/// use sprite_hardware::compose::set_layers;
/// use sprite_hardware::model::CompositionRule;
/// let rule = CompositionRule::C64MulticolorHires { max_sprites: 8 };
/// let mut s = Sprite::new("s", Size::new(24, 21), 0).unwrap();
/// s.animations[0].frames[0].pixels.set(Point::new(0, 0), 2);
/// let erased = set_layers(rule, &mut s, LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
/// assert_eq!(erased, 1);
/// assert!(s.layers.is_some());
/// ```
pub fn set_layers(rule: CompositionRule, sprite: &mut Sprite, stack: LayerStack) -> usize {
    let max = rule.max_index();
    let mut erased = 0;
    let frames = sprite
        .animations
        .iter_mut()
        .flat_map(|a| &mut a.frames)
        .filter(|_| rule.index_per_layer());
    for frame in frames {
        for v in frame.pixels.data_mut() {
            if *v != 0 && *v <= max && stack.layer_of(*v).is_none() {
                *v = 0;
                erased += 1;
            }
        }
    }
    sprite.layers = (stack != default_stack_for(rule, sprite.size)).then_some(stack);
    erased
}

/// Lit une pile de couches écrite de l'avant vers l'arrière, éléments
/// séparés par des virgules : `mc` (couche multicolore C64), `hiresK`
/// (couche haute résolution C64 de rang K, 1 à 7), `planK` (plan TMS9918A
/// de rang K, 1 à 32), et pour le V9938 `supK` (plan K superposé), `orK=C`
/// (plan K combiné par OU, code fixe C de 1 à 15) ou `orK` (plan K combiné
/// par OU, code choisi ligne par ligne) ; pour le Spectrum Next, `aC.L`
/// (ancre en colonne C, ligne L, groupe composite), `uC.L` (ancre d'un
/// groupe unifié) et `rC.L` (tuile relative), suivis au besoin de `/O`
/// (offset de palette O, 0 à 15) ; pour les méta-sprites juxtaposés (CPC
/// Plus, RP6502), `tC.L` (tuile en colonne C, ligne L), et pour les colonnes
/// attachées de l'Amiga, `tC.0` (colonne C). Exemples :
/// `hires1,mc,hires2`, `plan1,plan2,plan3`, `or1=1,or2=2,or3=4,or4=8`,
/// `sup1,sup2`, `a0.0/1,r1.0/2,r0.1,r1.1/3`, `t0.0,t1.0,t1.1`. Les types
/// admis par le mode sont vérifiés par [`stack_diagnostics`].
///
/// # Erreurs
/// Élément inconnu (message dans la langue courante).
///
/// ```
/// use sprite_core::LayerKind;
/// use sprite_hardware::compose::{parse_stack, stack_spec};
/// let s = parse_stack("hires1, mc").unwrap();
/// assert_eq!(s.layers[1].kind, LayerKind::C64Multicolor);
/// assert_eq!(stack_spec(&s), "hires1,mc");
/// assert!(parse_stack("hires1,xx").is_err());
/// let t = parse_stack("plan2,plan1").unwrap();
/// assert_eq!(t.layers[0].kind, LayerKind::TmsPlane { slot: 2 });
/// assert_eq!(stack_spec(&t), "plan2,plan1");
/// let m = parse_stack("or1=1,or2=2,or3").unwrap();
/// assert_eq!(stack_spec(&m), "or1=1,or2=2,or3");
/// assert_eq!(stack_spec(&parse_stack("sup2,sup1").unwrap()), "sup2,sup1");
/// assert!(parse_stack("or1=x").is_err());
/// let n = parse_stack("u1.0/2, r0.0, r1.1/15").unwrap();
/// assert_eq!(
///     n.layers[0].kind,
///     LayerKind::NextAnchor { col: 1, row: 0, palette_offset: 2, unified: true }
/// );
/// assert_eq!(stack_spec(&n), "u1.0/2,r0.0,r1.1/15");
/// assert!(parse_stack("a0.x").is_err());
/// let t = parse_stack("t1.0, t0.1").unwrap();
/// assert_eq!(t.layers[0].kind, LayerKind::Tile { col: 1, row: 0 });
/// assert_eq!(stack_spec(&t), "t1.0,t0.1");
/// assert!(parse_stack("t1.0/2").is_err());
/// ```
pub fn parse_stack(text: &str) -> Result<LayerStack, String> {
    let kinds = text
        .split(',')
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| match w.to_ascii_lowercase().as_str() {
            "mc" => Ok(LayerKind::C64Multicolor),
            other => {
                let slot = |prefix: &str| other.strip_prefix(prefix)?.parse::<u8>().ok();
                let or = || -> Option<LayerKind> {
                    let rest = other.strip_prefix("or")?;
                    let (slot, combine) = match rest.split_once('=') {
                        Some((k, c)) => (k.parse().ok()?, V9938Combine::OrCode(c.parse().ok()?)),
                        None => (rest.parse().ok()?, V9938Combine::OrFree),
                    };
                    Some(LayerKind::V9938Plane { slot, combine })
                };
                let tile = || -> Option<LayerKind> {
                    let kind = other.chars().next()?;
                    let rest = other.get(1..)?;
                    let (pos, offset) = match rest.split_once('/') {
                        Some(_) if kind == 't' => return None,
                        Some((p, o)) => (p, o.parse::<u8>().ok()?),
                        None => (rest, 0),
                    };
                    let (c, r) = pos.split_once('.')?;
                    let (col, row) = (c.parse::<u8>().ok()?, r.parse::<u8>().ok()?);
                    match kind {
                        't' => Some(LayerKind::Tile { col, row }),
                        'a' | 'u' => Some(LayerKind::NextAnchor {
                            col,
                            row,
                            palette_offset: offset,
                            unified: kind == 'u',
                        }),
                        'r' => Some(LayerKind::NextRelative {
                            col,
                            row,
                            palette_offset: offset,
                        }),
                        _ => None,
                    }
                };
                slot("hires")
                    .map(|slot| LayerKind::C64Hires { slot })
                    .or_else(|| slot("plan").map(|slot| LayerKind::TmsPlane { slot }))
                    .or_else(|| {
                        slot("sup").map(|slot| LayerKind::V9938Plane {
                            slot,
                            combine: V9938Combine::Overlay,
                        })
                    })
                    .or_else(or)
                    .or_else(tile)
                    .ok_or_else(|| {
                        tr!(
                            "couche « {w} » inconnue (attendu : mc ou hires1 à hires7 sur le C64, plan1 à plan32 sur le TMS9918A, sup1 à sup8, or1 à or4 ou or1=code à or4=code sur le V9938, aC.L, uC.L ou rC.L, suivis de /offset, sur le Spectrum Next, tC.L sur le CPC Plus et le RP6502, tC.0 sur l'Amiga)"
                        )
                    })
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LayerStack::new(kinds))
}

/// Écriture d'une pile au format lu par [`parse_stack`].
pub fn stack_spec(stack: &LayerStack) -> String {
    stack
        .layers
        .iter()
        .map(|l| match l.kind {
            LayerKind::C64Multicolor => "mc".to_owned(),
            LayerKind::C64Hires { slot } => format!("hires{slot}"),
            LayerKind::TmsPlane { slot } => format!("plan{slot}"),
            LayerKind::V9938Plane { slot, combine } => match combine {
                V9938Combine::Overlay => format!("sup{slot}"),
                V9938Combine::OrCode(code) => format!("or{slot}={code}"),
                V9938Combine::OrFree => format!("or{slot}"),
            },
            LayerKind::NextAnchor {
                col,
                row,
                palette_offset,
                unified,
            } => {
                let k = if unified { 'u' } else { 'a' };
                next_spec(k, col, row, palette_offset)
            }
            LayerKind::NextRelative {
                col,
                row,
                palette_offset,
            } => next_spec('r', col, row, palette_offset),
            LayerKind::Tile { col, row } => format!("t{col}.{row}"),
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Écriture d'une tuile du Spectrum Next pour [`stack_spec`].
fn next_spec(kind: char, col: u8, row: u8, offset: u8) -> String {
    if offset == 0 {
        format!("{kind}{col}.{row}")
    } else {
        format!("{kind}{col}.{row}/{offset}")
    }
}

/// Problème de représentation d'un pixel ou d'une paire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeProblem {
    /// Index qui n'appartient à aucune couche de la pile.
    NoLayer {
        /// Index du pixel.
        index: Px,
    },
    /// Paire multicolore incohérente : deux index multicolores différents,
    /// ou un pixel transparent à côté d'un pixel multicolore (le circuit
    /// afficherait la couleur multicolore sur les deux).
    McPair {
        /// Index du pixel de gauche (x pair).
        left: Px,
        /// Index du pixel de droite.
        right: Px,
    },
    /// Pixel d'une couche haute résolution placée **derrière** la couche
    /// multicolore, masqué par la valeur multicolore de sa paire.
    Hidden {
        /// Index du pixel masqué.
        index: Px,
        /// Valeur multicolore de la paire, affichée à sa place.
        by: Px,
    },
    /// TMS9918A : pixel d'un plan qui n'est pas affiché, parce que le VDP
    /// n'affiche que les 4 premiers sprites d'une ligne et que tous les plans
    /// de l'objet couvrent les mêmes lignes.
    LineLimit {
        /// Index du pixel (= rang du plan dans la palette).
        index: Px,
        /// Rang du plan dans la pile (0 = devant ; 4 et plus ici).
        rank: usize,
    },
    /// V9938, superposition : la ligne emploie plus de couleurs qu'il n'y a
    /// de plans (un plan n'a qu'une couleur par ligne) ; ce pixel, d'une des
    /// couleurs écartées, n'est pas affiché.
    LineColours {
        /// Code du pixel perdu.
        index: Px,
        /// Nombre de couleurs de la ligne.
        colours: usize,
        /// Nombre de plans.
        planes: usize,
    },
    /// V9938, OU à codes fixes : le code du pixel n'est pas un OU des codes
    /// des plans ; le VDP affiche `shown` (OU des codes inclus dans
    /// `index`, éventuellement 0).
    OrCode {
        /// Code du pixel.
        index: Px,
        /// Code affiché à sa place.
        shown: Px,
    },
    /// V9938, OU à codes libres : aucun choix de codes des plans ne donne
    /// toutes les couleurs de la ligne par OU ; ce pixel n'est pas
    /// représenté (le VDP affiche `shown`).
    OrLine {
        /// Code du pixel.
        index: Px,
        /// Code affiché à sa place.
        shown: Px,
        /// Nombre de couleurs de la ligne.
        colours: usize,
        /// Nombre de plans.
        planes: usize,
    },
    /// Spectrum Next : pixel opaque dans une case de la grille qui n'a pas de
    /// tuile dans la pile (tuile omise) ; il ne serait pas affiché.
    NextNoTile {
        /// Index du pixel.
        index: Px,
        /// Colonne de la case.
        col: u8,
        /// Ligne de la case.
        row: u8,
    },
    /// Spectrum Next, 4 bits : pixel hors de la tranche de 16 entrées de sa
    /// tuile (la tuile emploierait plus de 16 couleurs) ; le circuit affiche
    /// `16·offset + (index mod 16)`.
    NextSlice {
        /// Index du pixel.
        index: Px,
        /// Offset de palette de la tuile.
        offset: u8,
        /// Colonne de la tuile.
        col: u8,
        /// Ligne de la tuile.
        row: u8,
    },
    /// Spectrum Next, 4 bits : pixel d'index `v ≠ 3` de quartet bas 3, valeur
    /// transparente d'un motif 4 bits (quartet bas de `$4B`) : il ne serait
    /// pas affiché.
    NextNibble {
        /// Index du pixel.
        index: Px,
    },
    /// Méta-sprite juxtaposé (CPC Plus, RP6502) : pixel opaque dans une case
    /// de la grille qui n'a pas de tuile dans la pile (tuile omise) ; il ne
    /// serait pas affiché.
    NoTile {
        /// Index du pixel.
        index: Px,
        /// Colonne de la case.
        col: u8,
        /// Ligne de la case.
        row: u8,
    },
    /// Grille × couches (C64, TMS9918A, V9938) : tuile d'une couche en surnombre (son
    /// numéro de sprite dépasse le budget de la machine) ; ses pixels ne
    /// seraient pas affichés.
    GridBudget {
        /// Rang de la couche dans la pile.
        rank: usize,
        /// Nature de la couche.
        kind: LayerKind,
        /// Colonne de la tuile.
        col: u8,
        /// Ligne de la tuile.
        row: u8,
        /// Rang du sprite matériel de la tuile (`n + number`), au moins `max`.
        number: usize,
        /// Sprites matériels de la machine (8 sur le VIC-II).
        max: usize,
        /// Pixels de la couche dans la tuile, pour cette frame.
        pixels: usize,
    },
    /// Grille × couches du TMS9918A ou du V9938 (ADR-074, ADR-075) : tuile
    /// d'une couche au-delà des `per_line` premiers sprites de sa rangée (toutes les tuiles d'une
    /// rangée couvrent les mêmes lignes) ; ses pixels ne seraient pas
    /// affichés.
    GridLine {
        /// Rang de la couche dans la pile.
        rank: usize,
        /// Nature de la couche.
        kind: LayerKind,
        /// Colonne de la tuile.
        col: u8,
        /// Ligne de la tuile.
        row: u8,
        /// Rang du sprite parmi ceux de sa rangée (0 = premier), au moins
        /// `per_line`.
        position: usize,
        /// Sprites affichés au plus par ligne (4 sur le TMS9918A, 8 sur le
        /// V9938).
        per_line: usize,
        /// Pixels de la couche dans la tuile, pour cette frame.
        pixels: usize,
    },
}

impl ComposeProblem {
    /// Code stable du diagnostic correspondant.
    pub fn code(self) -> &'static str {
        match self {
            ComposeProblem::NoLayer { .. } => "compose.no-layer",
            ComposeProblem::McPair { .. } => "compose.c64-mc-pair",
            ComposeProblem::Hidden { .. } => "compose.c64-hidden",
            ComposeProblem::LineLimit { .. } => "compose.tms-line-limit",
            ComposeProblem::LineColours { .. } => "compose.v9938-line-colours",
            ComposeProblem::OrCode { .. } => "compose.v9938-or-code",
            ComposeProblem::OrLine { .. } => "compose.v9938-or-line",
            ComposeProblem::NextNoTile { .. } => "compose.next-no-tile",
            ComposeProblem::NextSlice { .. } => "compose.next-slice",
            ComposeProblem::NextNibble { .. } => "compose.next-nibble",
            ComposeProblem::NoTile { .. } => "compose.no-tile",
            ComposeProblem::GridBudget { .. } => "compose.grid-budget",
            ComposeProblem::GridLine { .. } => "compose.grid-line",
        }
    }
}

/// Problème localisé (coordonnées de l'image composée : pixel, ou paire de
/// pixels 2×1 de la couche multicolore).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComposeIssue {
    /// Nature du problème.
    pub problem: ComposeProblem,
    /// Pixel ou paire concernés.
    pub region: Rect,
}

/// Pixels d'une couche décomposée, dans le **mode simple** de la couche :
/// C64 haute résolution 24×21 (index 0/1) ou multicolore 12×21 (index 0 à
/// 3, valeur de la paire de bits) ; plan TMS9918A 8×8 ou 16×16 (index 0/1) ;
/// plan V9938 8×8 ou 16×16 (pixel = code de couleur de la ligne là où le bit
/// du motif est à 1, 0 ailleurs : une couleur par ligne, comme un sprite du
/// mode `hw-sprite-m2`) ; tuile du Spectrum Next 16×16 (8 bits : index tel
/// quel, `$E3` transparent ; 4 bits : quartet `index mod 16`, 3 transparent,
/// comme un sprite des modes `hw-sprite-8bit` et `hw-sprite-4bit`) ; tuile
/// d'un méta-sprite juxtaposé (CPC Plus 16×16, RP6502 64×64 au plus, plus
/// petite au bord droit ou bas de l'image) : index tels quels, 0 transparent.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerPixels {
    /// Rang dans la pile (0 = devant).
    pub rank: usize,
    /// Nature de la couche.
    pub kind: LayerKind,
    /// Pixels dans le mode simple.
    pub frame: Frame,
    /// Faux si le circuit n'affiche jamais la couche : plan TMS9918A de rang
    /// 4 ou plus (5ᵉ sprite de chacune de ses lignes). Toujours vrai sur le
    /// C64 et le V9938.
    pub displayed: bool,
    /// V9938 : octet de la table de couleurs des sprites pour chaque ligne
    /// de la frame (bit 6 CC, bits 3–0 code couleur ; EC et IC à 0). Vide
    /// pour les autres techniques. Grille × couches de plusieurs colonnes de
    /// tuiles (ADR-075) : un octet par ligne **et par colonne de tuiles**
    /// (chaque tuile est un sprite matériel qui a sa propre table), rangés
    /// ligne par ligne, `cols · y + colonne` ; la largeur d'une colonne est
    /// la largeur de la frame divisée par `cols` = `line_attrs.len() /
    /// hauteur`. Lire avec [`LayerPixels::line_attr`].
    pub line_attrs: Vec<u8>,
    /// Coin supérieur gauche de la couche dans l'image composée : (0, 0) pour
    /// les couches superposées (C64, TMS9918A, V9938) ; celui de la case de
    /// la tuile sinon (Spectrum Next, méta-sprite juxtaposé).
    pub origin: Point,
}

impl LayerPixels {
    /// V9938 : octet de la table de couleurs qui s'applique au pixel `p` de
    /// la couche (celui de sa ligne, et, dans une grille × couches de
    /// plusieurs colonnes, de la colonne de tuiles qui le contient, voir
    /// [`LayerPixels::line_attrs`]) ; 0 hors de la frame ou pour les autres
    /// techniques.
    ///
    /// ```
    /// use sprite_core::{Frame, LayerKind, LayerStack, Point, Size, V9938Combine};
    /// use sprite_hardware::compose::decompose_frame;
    /// use sprite_hardware::model::CompositionRule;
    /// let rule = CompositionRule::V9938Planes { per_line: 8, max_or: 4 };
    /// let stack = LayerStack::new([LayerKind::V9938Plane { slot: 1, combine: V9938Combine::Overlay }]);
    /// // 32×16 : deux tuiles de 16×16, une couleur par ligne dans chacune.
    /// let mut f = Frame::new(Size::new(32, 16), 0).unwrap();
    /// f.pixels.set(Point::new(3, 0), 5);
    /// f.pixels.set(Point::new(20, 0), 9);
    /// let d = decompose_frame(rule, &stack, &f);
    /// assert!(d.issues.is_empty());
    /// assert_eq!(d.layers[0].line_attr(Point::new(3, 0)), 5);
    /// assert_eq!(d.layers[0].line_attr(Point::new(20, 0)), 9);
    /// ```
    pub fn line_attr(&self, p: Point) -> u8 {
        let size = self.frame.size();
        let h = size.height.max(1) as usize;
        let cols = self.line_attrs.len() / h;
        if cols == 0 || p.x < 0 || p.y < 0 || p.y as u32 >= size.height {
            return 0;
        }
        let tw = (size.width as usize / cols).max(1);
        let col = (p.x as usize / tw).min(cols - 1);
        self.line_attrs
            .get(p.y as usize * cols + col)
            .copied()
            .unwrap_or(0)
    }
}

/// Format des motifs d'un groupe de sprites relatifs du Spectrum Next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextFormat {
    /// Motifs 8 bits (un octet par pixel, `$E3` transparent).
    Bits8,
    /// Motifs 4 bits (un quartet par pixel, 3 transparent, offset de palette
    /// par tuile).
    Bits4,
}

impl NextFormat {
    /// Valeur transparente de l'image composée : `$E3` ou 3.
    pub fn transparent(self) -> Px {
        next_transparent(self == NextFormat::Bits4)
    }
}

/// Décomposition d'une frame : une entrée par couche de la pile (dans
/// l'ordre de la pile) et les problèmes rencontrés (vides si la frame est
/// représentable).
#[derive(Debug, Clone, PartialEq)]
pub struct Decomposition {
    /// Couches, de l'avant vers l'arrière.
    pub layers: Vec<LayerPixels>,
    /// Problèmes, dans l'ordre de balayage (ligne par ligne).
    pub issues: Vec<ComposeIssue>,
    /// Spectrum Next : format des motifs (couches = tuiles) ; `None` pour les
    /// autres techniques (couches superposées, 0 transparent).
    pub next: Option<NextFormat>,
}

/// Rang de la couche multicolore et ensemble des rangs haute résolution
/// placés devant elle.
fn mc_rank(stack: &LayerStack) -> Option<usize> {
    stack
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::C64Multicolor)
}

/// Décompose une frame « au mieux » selon la règle et la pile (voir la
/// documentation du module pour les règles et les choix). Ne modifie pas la
/// frame ; ne panique pas sur une taille inattendue (la taille est vérifiée
/// par ailleurs, `sprite.size`).
///
/// ```
/// use sprite_core::{Frame, LayerKind, LayerStack, Point, Size};
/// use sprite_hardware::compose::decompose_frame;
/// use sprite_hardware::model::CompositionRule;
/// let rule = CompositionRule::C64MulticolorHires { max_sprites: 8 };
/// // Contour haute résolution (index 4) devant un corps multicolore.
/// let stack = LayerStack::new([LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor]);
/// let mut f = Frame::new(Size::new(24, 21), 0).unwrap();
/// f.pixels.set(Point::new(2, 0), 2);
/// f.pixels.set(Point::new(3, 0), 2);
/// f.pixels.set(Point::new(4, 0), 4);
/// let d = decompose_frame(rule, &stack, &f);
/// assert!(d.issues.is_empty());
/// assert_eq!(d.layers[0].frame.pixels.get(Point::new(4, 0)), Some(1));
/// assert_eq!(d.layers[1].frame.pixels.get(Point::new(1, 0)), Some(2));
/// ```
pub fn decompose_frame(rule: CompositionRule, stack: &LayerStack, frame: &Frame) -> Decomposition {
    match rule {
        CompositionRule::C64MulticolorHires { .. } => decompose_c64(stack, frame),
        // Grille de plusieurs tuiles (ADR-074) : la limite par ligne se
        // vérifie tuile par tuile (`decompose_sprite_frame`), pas par plan.
        CompositionRule::PriorityOverlay { per_line, .. } => {
            let per_line = if rule.is_multi_tile(frame.size()) {
                usize::MAX
            } else {
                usize::from(per_line)
            };
            decompose_tms(stack, frame, per_line, rule.max_index())
        }
        // Grille de plusieurs colonnes de tuiles (ADR-075) : codes choisis
        // tuile par tuile, une table de couleurs par sprite matériel.
        CompositionRule::V9938Planes { .. } => decompose_v9938(
            stack,
            frame,
            rule.grid_tile(frame.size())
                .filter(|_| rule.is_multi_tile(frame.size())),
        ),
        CompositionRule::NextRelative { four_bit, .. } => decompose_next(stack, frame, four_bit),
        CompositionRule::Tiles { target } => decompose_tiles(target.tile_size(), stack, frame),
    }
}

/// Décomposition d'un méta-sprite juxtaposé (voir la documentation du
/// module) : une tuile de taille `tile` au plus par couche (colonne entière
/// sur l'Amiga), prise à sa place dans l'image, index tels quels.
fn decompose_tiles(tile: Size, stack: &LayerStack, frame: &Frame) -> Decomposition {
    let size = frame.size();
    let at = |p: Point| frame.pixels.get(p).unwrap_or(0);
    let mut layers = Vec::with_capacity(stack.len());
    for (rank, layer) in stack.layers.iter().enumerate() {
        let Some((col, row)) = layer.kind.tile() else {
            continue;
        };
        let cell = tile_cell(tile, col, row, size);
        // Case hors de l'image : signalée par `tile_diagnostics`.
        let pixels = Raster::from_fn(Size::new(cell.width, cell.height), |p| {
            at(Point::new(cell.x + p.x, cell.y + p.y))
        });
        if let Ok(pixels) = pixels {
            layers.push(LayerPixels {
                rank,
                kind: layer.kind,
                frame: layer_frame(pixels, frame),
                displayed: true,
                line_attrs: Vec::new(),
                origin: Point::new(cell.x, cell.y),
            });
        }
    }
    let tiles = stack_tiles(stack);
    let mut issues = Vec::new();
    for p in size.rect().points() {
        let v = at(p);
        if v == 0 {
            continue;
        }
        let (col, row) = (p.x as u32 / tile.width, p.y as u32 / tile.height);
        if !tiles
            .iter()
            .any(|&(c, r)| (u32::from(c), u32::from(r)) == (col, row))
        {
            issues.push(ComposeIssue {
                problem: ComposeProblem::NoTile {
                    index: v,
                    col: col.min(255) as u8,
                    row: row.min(255) as u8,
                },
                region: Rect::new(p.x, p.y, 1, 1),
            });
        }
    }
    Decomposition {
        layers,
        issues,
        next: None,
    }
}

/// Décomposition Spectrum Next (voir la documentation du module) : une tuile
/// 16×16 par couche, prise à sa place dans l'image.
fn decompose_next(stack: &LayerStack, frame: &Frame, four_bit: bool) -> Decomposition {
    let transparent = next_transparent(four_bit);
    let at = |p: Point| frame.pixels.get(p).unwrap_or(transparent);
    let tile = Size::new(NEXT_TILE, NEXT_TILE);
    let mut layers = Vec::with_capacity(stack.len());
    for (rank, layer) in stack.layers.iter().enumerate() {
        let Some((col, row, _)) = layer.kind.next_tile() else {
            continue;
        };
        let origin = tile_rect(col, row);
        let pixels = Raster::from_fn(tile, |p| {
            let v = at(Point::new(origin.x + p.x, origin.y + p.y));
            if four_bit { v & 15 } else { v }
        });
        if let Ok(pixels) = pixels {
            layers.push(LayerPixels {
                rank,
                kind: layer.kind,
                frame: layer_frame(pixels, frame),
                displayed: true,
                line_attrs: Vec::new(),
                origin: Point::new(origin.x, origin.y),
            });
        }
    }
    let mut issues = Vec::new();
    for p in frame.size().rect().points() {
        let v = at(p);
        // Transparent ; au-delà de 255 : `frame.index-range` le signale.
        if v == transparent || v > 255 {
            continue;
        }
        let (col, row) = ((p.x / 16) as u8, (p.y / 16) as u8);
        let tile = next_tile_rank(stack, p).and_then(|r| stack.layers[r].kind.next_tile());
        let problem = match tile {
            None => ComposeProblem::NextNoTile { index: v, col, row },
            Some(_) if four_bit && v & 15 == 3 => ComposeProblem::NextNibble { index: v },
            Some((_, _, offset)) if four_bit && v / 16 != Px::from(offset) => {
                ComposeProblem::NextSlice {
                    index: v,
                    offset,
                    col,
                    row,
                }
            }
            Some(_) => continue,
        };
        issues.push(ComposeIssue {
            problem,
            region: Rect::new(p.x, p.y, 1, 1),
        });
    }
    Decomposition {
        layers,
        issues,
        next: Some(if four_bit {
            NextFormat::Bits4
        } else {
            NextFormat::Bits8
        }),
    }
}

/// Frame d'une couche décomposée (sans masque ni événements).
fn layer_frame(pixels: Raster<Px>, source: &Frame) -> Frame {
    Frame {
        pixels,
        mask: None,
        duration_ms: source.duration_ms,
        events: Vec::new(),
    }
}

/// Décomposition TMS9918A (voir la documentation du module) : un plan par
/// couche, bit 1 là où l'image porte l'index du plan.
fn decompose_tms(stack: &LayerStack, frame: &Frame, per_line: usize, max: Px) -> Decomposition {
    let size = frame.size();
    let at = |p: Point| frame.pixels.get(p).unwrap_or(0);
    let mut layers = Vec::with_capacity(stack.len());
    for (rank, layer) in stack.layers.iter().enumerate() {
        if let Ok(pixels) = Raster::from_fn(size, |p| Px::from(layer.kind.owns(at(p)))) {
            layers.push(LayerPixels {
                rank,
                kind: layer.kind,
                frame: layer_frame(pixels, frame),
                displayed: rank < per_line,
                line_attrs: Vec::new(),
                origin: Point::new(0, 0),
            });
        }
    }
    let mut issues = Vec::new();
    for p in size.rect().points() {
        let v = at(p);
        if v == 0 || v > max {
            // Au-delà de la palette du mode : `frame.index-range` le signale.
            continue;
        }
        let problem = match stack.layer_of(v) {
            None => ComposeProblem::NoLayer { index: v },
            Some(rank) if rank >= per_line => ComposeProblem::LineLimit { index: v, rank },
            Some(_) => continue,
        };
        issues.push(ComposeIssue {
            problem,
            region: Rect::new(p.x, p.y, 1, 1),
        });
    }
    Decomposition {
        layers,
        issues,
        next: None,
    }
}

fn decompose_c64(stack: &LayerStack, frame: &Frame) -> Decomposition {
    let size = frame.size();
    let (w, h) = (size.width as i32, size.height as i32);
    let at = |x: i32, y: i32| frame.pixels.get(Point::new(x, y)).unwrap_or(0);
    let mc = mc_rank(stack);
    let is_mc = |v: Px| mc.is_some() && (1..=3).contains(&v);
    // Couche haute résolution devant (true) ou derrière (false) la couche
    // multicolore ; `None` si l'index n'est pas haute résolution de la pile.
    let hires_front = |v: Px| -> Option<bool> {
        let r = stack.layer_of(v)?;
        match stack.layers[r].kind {
            LayerKind::C64Hires { .. } => Some(mc.is_none_or(|m| r < m)),
            LayerKind::C64Multicolor
            | LayerKind::TmsPlane { .. }
            | LayerKind::V9938Plane { .. }
            | LayerKind::NextAnchor { .. }
            | LayerKind::NextRelative { .. }
            | LayerKind::Tile { .. } => None,
        }
    };
    let mut issues = Vec::new();
    let mut layers = Vec::with_capacity(stack.len());
    for (rank, layer) in stack.layers.iter().enumerate() {
        let pixels = match layer.kind {
            // Un plan TMS9918A ou V9938, une tuile du Next n'ont rien à faire
            // ici (`compose.stack`) : décomposés comme une couche d'un index.
            LayerKind::C64Hires { .. }
            | LayerKind::TmsPlane { .. }
            | LayerKind::V9938Plane { .. }
            | LayerKind::NextAnchor { .. }
            | LayerKind::NextRelative { .. }
            | LayerKind::Tile { .. } => {
                Raster::from_fn(size, |p| Px::from(layer.kind.owns(at(p.x, p.y))))
            }
            LayerKind::C64Multicolor => {
                Raster::from_fn(Size::new(size.width.div_ceil(2).max(1), size.height), |p| {
                    let (l, r) = (at(2 * p.x, p.y), at(2 * p.x + 1, p.y));
                    match (is_mc(l), is_mc(r)) {
                        (true, _) => l,
                        (false, true) => r,
                        (false, false) => 0,
                    }
                })
            }
        };
        if let Ok(pixels) = pixels {
            layers.push(LayerPixels {
                rank,
                kind: layer.kind,
                frame: layer_frame(pixels, frame),
                displayed: true,
                line_attrs: Vec::new(),
                origin: Point::new(0, 0),
            });
        }
    }
    for y in 0..h {
        // Index sans couche (au-delà de l'index 10, `frame.index-range` les
        // signale déjà).
        for x in 0..w {
            let v = at(x, y);
            let max = LayerKind::C64_HIRES_BASE + Px::from(c64::SPRITE_COUNT - 1);
            if v != 0 && v <= max && stack.layer_of(v).is_none() {
                issues.push(ComposeIssue {
                    problem: ComposeProblem::NoLayer { index: v },
                    region: Rect::new(x, y, 1, 1),
                });
            }
        }
        if mc.is_none() {
            continue;
        }
        for x0 in (0..w).step_by(2) {
            let l = at(x0, y);
            let r = if x0 + 1 < w { at(x0 + 1, y) } else { l };
            let value = match (is_mc(l), is_mc(r)) {
                (true, _) => l,
                (false, true) => r,
                (false, false) => continue,
            };
            let pair = Rect::new(x0, y, if x0 + 1 < w { 2 } else { 1 }, 1);
            let mut pair_bad = false;
            for (x, v) in [(x0, l), (x0 + 1, r)] {
                if x >= w || v == value {
                    continue;
                }
                match hires_front(v) {
                    Some(true) => {}
                    Some(false) => issues.push(ComposeIssue {
                        problem: ComposeProblem::Hidden {
                            index: v,
                            by: value,
                        },
                        region: Rect::new(x, y, 1, 1),
                    }),
                    // Transparent ou autre index multicolore. Un index sans
                    // couche est déjà signalé (`NoLayer`).
                    None if v == 0 || is_mc(v) => pair_bad = true,
                    None => {}
                }
            }
            if pair_bad {
                issues.push(ComposeIssue {
                    problem: ComposeProblem::McPair { left: l, right: r },
                    region: pair,
                });
            }
        }
    }
    Decomposition {
        layers,
        issues,
        next: None,
    }
}

/// Bit CC (combinaison OU) d'un octet de la table de couleurs des sprites du
/// mode 2 (V9938, MSX2 Technical Handbook, ch. 4, figure 4.67).
pub const V9938_CC: u8 = 0x40;

/// Pile V9938 de quatre plans combinés par OU, de codes fixes 1, 2, 4 et 8
/// (plan de base de code 1 devant) : elle représente les 15 codes de couleur
/// sur chaque ligne, sans perte.
pub fn v9938_or_stack() -> LayerStack {
    LayerStack::new((0..4u8).map(|k| LayerKind::V9938Plane {
        slot: k + 1,
        combine: V9938Combine::OrCode(1 << k),
    }))
}

/// Technique d'une pile V9938 : celle de son premier plan (la validation
/// exige qu'elle soit commune, `compose.stack`) ; superposition pour une
/// pile sans plan V9938.
pub fn v9938_technique(stack: &LayerStack) -> V9938Combine {
    stack
        .layers
        .iter()
        .find_map(|l| match l.kind {
            LayerKind::V9938Plane { combine, .. } => Some(combine),
            _ => None,
        })
        .unwrap_or(V9938Combine::Overlay)
}

/// Ensemble (bit `v` à 1 pour le code `v`) des OU de toutes les
/// sous-parties de `codes`, 0 compris : les codes qu'un groupe OU de plans de
/// ces codes peut afficher.
///
/// ```
/// use sprite_hardware::compose::or_closure;
/// assert_eq!(or_closure(&[1, 2]), 0b1111); // 0, 1, 2, 3
/// assert_eq!(or_closure(&[1, 2, 4, 8]), 0xFFFF);
/// assert_eq!(or_closure(&[5]), 1 | 1 << 5);
/// ```
pub fn or_closure(codes: &[u8]) -> u16 {
    let mut set: u16 = 1;
    for &c in codes {
        let c = usize::from(c & 15);
        let mut add = 0u16;
        for v in (0..16).filter(|v| set & (1 << v) != 0) {
            add |= 1 << (v | c);
        }
        set |= add;
    }
    set
}

/// Table des combinaisons de codes : `[k]` = combinaisons de `k` codes
/// croissants, chacune avec l'ensemble de ses OU (bit `v` posé quand `v`
/// est un OU de codes de la combinaison).
type OrTable = [Vec<(Vec<u8>, u16)>; 5];

/// Combinaisons de codes croissants (1 à 15) de 0 à 4 codes, dans l'ordre
/// lexicographique, avec l'ensemble de leurs OU ; rangées par nombre de
/// codes. Calculées une fois (1 941 combinaisons).
fn or_combinations() -> &'static OrTable {
    static TABLE: std::sync::OnceLock<OrTable> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: OrTable = Default::default();
        fn walk(start: u8, current: &mut Vec<u8>, table: &mut OrTable) {
            table[current.len()].push((current.clone(), or_closure(current)));
            if current.len() == 4 {
                return;
            }
            for c in start..=15 {
                current.push(c);
                walk(c + 1, current, table);
                current.pop();
            }
        }
        walk(1, &mut Vec::new(), &mut table);
        // `walk` parcourt en profondeur : l'ordre lexicographique est
        // conservé à l'intérieur de chaque taille.
        table
    })
}

/// Codes des plans sur une ligne, choisis selon la technique, et nature des
/// pixels non représentables.
struct V9938Line {
    /// Code de chaque plan (0 : plan vide sur la ligne).
    codes: Vec<u8>,
    /// Superposition seulement : couleurs gardées (les autres sont perdues).
    kept: u16,
    /// Nombre de couleurs de la ligne.
    colours: usize,
}

/// Choisit les codes des `n` plans d'une ligne dont `counts[v]` donne le
/// nombre de pixels de code `v` (voir la documentation du module).
fn v9938_line_codes(
    combine: V9938Combine,
    fixed: &[u8],
    n: usize,
    counts: &[usize; 16],
) -> V9938Line {
    let used: Vec<u8> = (1..16u8).filter(|&v| counts[usize::from(v)] > 0).collect();
    let mask: u16 = used.iter().fold(0, |m, &v| m | 1 << v);
    let colours = used.len();
    match combine {
        V9938Combine::Overlay => {
            let mut kept = used.clone();
            if kept.len() > n {
                kept.sort_by_key(|&v| (std::cmp::Reverse(counts[usize::from(v)]), v));
                kept.truncate(n);
                kept.sort_unstable();
            }
            let mut codes = kept.clone();
            codes.resize(n, 0);
            V9938Line {
                codes,
                kept: kept.iter().fold(0, |m, &v| m | 1 << v),
                colours,
            }
        }
        V9938Combine::OrCode(_) => V9938Line {
            codes: fixed.to_vec(),
            kept: mask,
            colours,
        },
        V9938Combine::OrFree => {
            let table = or_combinations();
            let max = n.min(4);
            let found = (0..=max).find_map(|k| {
                table[k]
                    .iter()
                    .find(|(_, set)| mask & !set == 0)
                    .map(|(c, _)| c.clone())
            });
            let mut codes = found.unwrap_or_else(|| {
                // Au mieux : la combinaison de taille maximale qui représente
                // le plus de pixels (la première à égalité).
                let score = |set: u16| -> usize {
                    used.iter()
                        .filter(|&&v| set & (1 << v) != 0)
                        .map(|&v| counts[usize::from(v)])
                        .sum()
                };
                let mut best: Option<(&Vec<u8>, usize)> = None;
                for (c, set) in &table[max] {
                    let sc = score(*set);
                    if best.is_none_or(|(_, b)| sc > b) {
                        best = Some((c, sc));
                    }
                }
                best.map(|(c, _)| c.clone()).unwrap_or_default()
            });
            codes.resize(n, 0);
            V9938Line {
                codes,
                kept: mask,
                colours,
            }
        }
    }
}

/// Décomposition V9938 (voir la documentation du module) : un plan par
/// couche, avec l'octet de la table de couleurs de chaque ligne. Pour une
/// grille × couches (ADR-075, `tile` = tuile de l'image, plusieurs
/// colonnes), le choix des codes se fait **tuile par tuile** : chaque
/// tranche de ligne de largeur `tile.width` a ses propres octets de couleur
/// (chaque tuile est un sprite matériel avec sa propre table de 16 octets),
/// rangés dans [`LayerPixels::line_attrs`] ligne par ligne, colonne de
/// tuiles par colonne (`cols · y + colonne`). Une image d'une seule colonne
/// de tuiles (8×8, 16×16, ou grille d'une colonne) a un octet par ligne,
/// comme avant la grille.
fn decompose_v9938(stack: &LayerStack, frame: &Frame, tile: Option<Size>) -> Decomposition {
    let size = frame.size();
    let n = stack.len();
    let combine = v9938_technique(stack);
    let or = combine.is_or();
    let fixed: Vec<u8> = stack
        .layers
        .iter()
        .map(|l| match l.kind {
            LayerKind::V9938Plane {
                combine: V9938Combine::OrCode(c),
                ..
            } if c <= 15 => c,
            _ => 0,
        })
        .collect();
    // Largeur d'une tranche de ligne (tuile) et nombre de tranches.
    let tw = tile
        .map_or(size.width, |t| t.width)
        .clamp(1, size.width.max(1));
    let cols = size.width.div_ceil(tw).max(1);
    let mut planes: Vec<Raster<Px>> = (0..n).filter_map(|_| Raster::new(size, 0).ok()).collect();
    let mut attrs = vec![Vec::with_capacity((size.height * cols) as usize); n];
    let mut issues = Vec::new();
    for y in 0..size.height as i32 {
        for col in 0..cols {
            let x0 = (col * tw) as i32;
            let x1 = ((col + 1) * tw).min(size.width) as i32;
            let row: Vec<Px> = (x0..x1)
                .map(|x| frame.pixels.get(Point::new(x, y)).unwrap_or(0))
                .collect();
            let mut counts = [0usize; 16];
            for &v in row.iter().filter(|&&v| (1..16).contains(&v)) {
                counts[v as usize] += 1;
            }
            let line = v9938_line_codes(combine, &fixed, n, &counts);
            for (r, a) in attrs.iter_mut().enumerate() {
                let cc = if or && r > 0 { V9938_CC } else { 0 };
                a.push(cc | line.codes[r]);
            }
            for (dx, &v) in row.iter().enumerate() {
                // 0 : transparent ; au-delà de 15 : `frame.index-range`.
                if v == 0 || v > 15 {
                    continue;
                }
                let p = Point::new(x0 + dx as i32, y);
                let mut shown: Px = 0;
                for (r, &c) in line.codes.iter().enumerate() {
                    let hit = if or {
                        c != 0 && Px::from(c) & !v == 0
                    } else {
                        c != 0 && Px::from(c) == v && line.kept & (1 << v) != 0
                    };
                    if hit {
                        if let Some(plane) = planes.get_mut(r) {
                            plane.set(p, Px::from(c));
                        }
                        shown |= Px::from(c);
                    }
                }
                if shown == v {
                    continue;
                }
                let problem = match combine {
                    V9938Combine::Overlay => ComposeProblem::LineColours {
                        index: v,
                        colours: line.colours,
                        planes: n,
                    },
                    V9938Combine::OrCode(_) => ComposeProblem::OrCode { index: v, shown },
                    V9938Combine::OrFree => ComposeProblem::OrLine {
                        index: v,
                        shown,
                        colours: line.colours,
                        planes: n,
                    },
                };
                issues.push(ComposeIssue {
                    problem,
                    region: Rect::new(p.x, p.y, 1, 1),
                });
            }
        }
    }
    let layers = stack
        .layers
        .iter()
        .zip(planes)
        .zip(attrs)
        .enumerate()
        .map(|(rank, ((layer, pixels), line_attrs))| LayerPixels {
            rank,
            kind: layer.kind,
            frame: layer_frame(pixels, frame),
            displayed: true,
            line_attrs,
            origin: Point::new(0, 0),
        })
        .collect();
    Decomposition {
        layers,
        issues,
        next: None,
    }
}

/// Code affiché par le VDP au point `p` d'après les plans V9938 décomposés
/// (règle d'openMSX, voir la documentation du module). Un plan masqué dans
/// l'éditeur (`visible` faux) garde sa place dans la ligne (il reste le plan
/// de base des plans à CC = 1) mais n'a plus aucun pixel.
fn v9938_shown(layers: &[LayerPixels], p: Point, visible: &impl Fn(usize) -> bool) -> Px {
    let attr = |l: &LayerPixels| l.line_attr(p);
    let bit = |l: &LayerPixels| visible(l.rank) && l.frame.pixels.get(p).is_some_and(|v| v != 0);
    let Some(first) = layers.iter().position(|l| attr(l) & V9938_CC == 0) else {
        return 0;
    };
    for (i, l) in layers.iter().enumerate().skip(first) {
        let code = Px::from(attr(l) & 15);
        if code == 0 || !bit(l) {
            continue;
        }
        let mut colour = code;
        for next in layers[i + 1..]
            .iter()
            .take_while(|m| attr(m) & V9938_CC != 0)
        {
            if bit(next) {
                colour |= Px::from(attr(next) & 15);
            }
        }
        return colour;
    }
    0
}

/// Vrai si l'index `px` peut être peint dans un sprite de pile `stack` :
/// index d'une couche de la pile (C64, TMS9918A) ; sur le V9938, tout code
/// 1 à 15, sauf en OU à codes fixes où seuls les OU des codes des plans sont
/// représentables (la décomposition attribue les pixels aux plans) ;
/// Spectrum Next, tout index 0 à 255, sauf en 4 bits ceux de quartet bas 3
/// autres que 3 (transparents dans un motif 4 bits ; la tranche de chaque
/// tuile est vérifiée par la décomposition, qui connaît la position) ;
/// méta-sprite juxtaposé, tout index de la palette de la cible (la case est
/// vérifiée par la décomposition).
pub fn paintable(rule: CompositionRule, stack: &LayerStack, px: Px) -> bool {
    if rule.index_per_layer() {
        return stack.layer_of(px).is_some();
    }
    if let CompositionRule::NextRelative { four_bit, .. } = rule {
        return px <= 255 && (!four_bit || px & 15 != 3 || px == 3);
    }
    if let CompositionRule::Tiles { target } = rule {
        return px <= target.max_index();
    }
    if !(1..=15).contains(&px) {
        return false;
    }
    match v9938_technique(stack) {
        V9938Combine::OrCode(_) => {
            let codes: Vec<u8> = stack
                .layers
                .iter()
                .filter_map(|l| match l.kind {
                    LayerKind::V9938Plane {
                        combine: V9938Combine::OrCode(c),
                        ..
                    } => Some(c),
                    _ => None,
                })
                .collect();
            or_closure(&codes) & (1 << px) != 0
        }
        V9938Combine::Overlay | V9938Combine::OrFree => true,
    }
}

/// Image affichée par le circuit, en **index de l'image composée** (0 =
/// transparent), à la taille de `frame` (la frame décomposée) : les
/// couches de `decomposition` sont empilées selon la priorité matérielle
/// (rang 0 devant), sans les couches que le circuit n'affiche pas
/// ([`LayerPixels::displayed`]). Seules les couches dont le rang satisfait
/// `visible` sont affichées (visibilité des couches dans l'éditeur ; elle ne
/// modifie jamais les données, et masquer une couche ne fait pas apparaître
/// un plan TMS9918A au-delà du 4ᵉ). V9938 : la valeur est le code affiché,
/// OU des plans compris (voir la documentation du module). Spectrum Next :
/// chaque tuile à sa place, `16·offset + quartet` en 4 bits ; la valeur
/// transparente est alors celle du mode (`$E3` ou 3) et non 0. Méta-sprite
/// juxtaposé : chaque tuile à sa place, index tels quels, 0 transparent.
pub fn hardware_indices(
    decomposition: &Decomposition,
    frame: &Frame,
    visible: impl Fn(usize) -> bool,
) -> Raster<Px> {
    if let Some(format) = decomposition.next {
        return next_shown(decomposition, frame, format, &visible);
    }
    if decomposition
        .layers
        .iter()
        .any(|l| matches!(l.kind, LayerKind::Tile { .. }))
    {
        return tiles_shown(decomposition, frame, &visible);
    }
    let v9938 = decomposition
        .layers
        .iter()
        .any(|l| matches!(l.kind, LayerKind::V9938Plane { .. }));
    let shown = |p: Point| -> Px {
        if v9938 {
            return v9938_shown(&decomposition.layers, p, &visible);
        }
        for lp in decomposition
            .layers
            .iter()
            .filter(|l| l.displayed && visible(l.rank))
        {
            match lp.kind {
                LayerKind::C64Hires { .. }
                | LayerKind::TmsPlane { .. }
                | LayerKind::V9938Plane { .. }
                | LayerKind::NextAnchor { .. }
                | LayerKind::NextRelative { .. }
                | LayerKind::Tile { .. } => {
                    if lp.frame.pixels.get(p) == Some(1) {
                        return lp.kind.indices().first().copied().unwrap_or(0);
                    }
                }
                LayerKind::C64Multicolor => {
                    let v = lp.frame.pixels.get(Point::new(p.x / 2, p.y)).unwrap_or(0);
                    if v != 0 {
                        return v;
                    }
                }
            }
        }
        0
    };
    let mut out = frame.pixels.clone();
    for p in frame.size().rect().points() {
        out.set(p, shown(p));
    }
    out
}

/// Image affichée par les tuiles du Spectrum Next (voir
/// [`hardware_indices`]).
fn next_shown(
    d: &Decomposition,
    frame: &Frame,
    format: NextFormat,
    visible: &impl Fn(usize) -> bool,
) -> Raster<Px> {
    let transparent = format.transparent();
    let mut out = frame.pixels.clone();
    for v in out.data_mut() {
        *v = transparent;
    }
    for lp in d.layers.iter().filter(|l| l.displayed && visible(l.rank)) {
        let Some((col, row, offset)) = lp.kind.next_tile() else {
            continue;
        };
        let origin = tile_rect(col, row);
        for p in lp.frame.size().rect().points() {
            let v = lp.frame.pixels.get(p).unwrap_or(transparent);
            let shown = match format {
                NextFormat::Bits8 if v == transparent => continue,
                NextFormat::Bits8 => v,
                NextFormat::Bits4 if v == 3 => continue,
                NextFormat::Bits4 => Px::from(offset) * 16 + v,
            };
            out.set(Point::new(origin.x + p.x, origin.y + p.y), shown);
        }
    }
    out
}

/// Image affichée par les tuiles d'un méta-sprite juxtaposé (voir
/// [`hardware_indices`]) : 0 partout, puis les pixels opaques de chaque tuile
/// visible à sa place.
fn tiles_shown(d: &Decomposition, frame: &Frame, visible: &impl Fn(usize) -> bool) -> Raster<Px> {
    let mut out = frame.pixels.clone();
    for v in out.data_mut() {
        *v = 0;
    }
    for lp in d.layers.iter().filter(|l| l.displayed && visible(l.rank)) {
        for p in lp.frame.size().rect().points() {
            let v = lp.frame.pixels.get(p).unwrap_or(0);
            if v != 0 {
                out.set(Point::new(lp.origin.x + p.x, lp.origin.y + p.y), v);
            }
        }
    }
    out
}

/// Sprite matériel prêt pour un encodeur de mode simple : une couche, ou,
/// dans une grille × couches (C64, ADR-073), une tuile occupée d'une couche.
///
/// [`decompose`] rend ces sprites **dans l'ordre des numéros de sprites
/// matériels** : le `k`-ième est le sprite `base + k` (le plus petit numéro
/// est devant sur le VIC-II, le TMS9918A et le V9938).
#[derive(Debug, Clone, PartialEq)]
pub struct LayerFrame {
    /// Rang de la couche dans la pile (0 = devant). Hors grille × couches,
    /// c'est aussi la position du sprite dans le résultat de [`decompose`].
    pub rank: usize,
    /// Nature de la couche.
    pub kind: LayerKind,
    /// Mode simple de la couche (`c64/hw-hires`, `c64/hw-multicolor`,
    /// `msx1/hw-sprite`, `msx2/hw-sprite-m2`, `spectrum-next/hw-sprite-8bit`
    /// ou `hw-sprite-4bit`, `cpc-plus/hw-sprite-x1/x2/x4`,
    /// `rp6502/hw-m5c-1/2/4/8bpp`, `amiga-ocs/hw-sprite-attached`,
    /// `amiga-aga/hw-sprite-attached-16/32/64`), dont
    /// l'encodeur existant sert tel quel.
    pub mode: &'static ModeProfile,
    /// Pixels dans le mode simple.
    pub frame: Frame,
    /// Palette de la couche dans le mode simple, avec les **codes
    /// effectifs** (couleurs propres comprises) : C64 haute résolution
    /// `[transparent, $D027+n]`, multicolore `[transparent, $D025, $D027+n,
    /// $D026]` ; plan TMS9918A `[transparent, couleur d'attribut]` ; plan
    /// V9938 : les 16 entrées de la palette du VDP (les pixels sont des
    /// codes de couleur) ; tuile du Next : les 256 entrées (8 bits) ou les 16
    /// entrées de la tranche de la tuile (4 bits) ; tuile d'un méta-sprite :
    /// la palette entière du sprite (palette commune de l'ASIC, palette du
    /// sprite sur le RP6502 ; registres 17–31 communs sur l'Amiga).
    pub palette: Palette,
    /// Décalage de la couche par rapport au coin supérieur gauche de l'image
    /// composée, en pixels : (0, 0) sur le C64, le TMS9918A et le V9938
    /// (couches superposées) ; `(16·col, 16·ligne)` pour une tuile du Spectrum
    /// Next (le décalage d'un relatif par rapport à l'ancre est la différence
    /// des deux) ; coin de la case de la tuile pour un méta-sprite juxtaposé
    /// (CPC Plus : `(16·col, 16·ligne)` en pixels de sprite, soit
    /// `16·agrandissement·col` pixels du mode 2 et `16·ligne` lignes ;
    /// RP6502 : `(64·col, 64·ligne)` pixels du canevas ; colonne attachée de
    /// l'Amiga : `(16·col, 0)` pixels basse résolution, à ajouter à `HSTART`) ;
    /// tuile d'une grille × couches du C64 : `(24·col, 21·ligne)` pixels haute
    /// résolution (×2 avec l'agrandissement, multicolore comprise).
    pub offset: Point,
    /// V9938 : octet de la table de couleurs des sprites de chaque ligne
    /// (bit 6 CC, bits 3–0 code ; voir [`LayerPixels::line_attrs`]) ; vide
    /// pour les autres techniques.
    pub line_attrs: Vec<u8>,
    /// Case `(colonne, ligne)` du sprite matériel dans la grille de l'image :
    /// tuile d'une grille × couches (C64, ADR-073, `(0, 0)` pour une image
    /// de 24×21 ; TMS9918A, ADR-074, `(0, 0)` pour une image de 8×8 ou de
    /// 16×16), tuile du Spectrum Next ou d'un méta-sprite juxtaposé ; `None`
    /// pour les couches superposées sans grille (V9938).
    pub cell: Option<(u8, u8)>,
}

/// Mode simple d'une couche (encodeur réutilisé) et identifiant de ce mode.
fn simple_mode(
    rule: CompositionRule,
    kind: LayerKind,
) -> (&'static str, Option<&'static ModeProfile>) {
    let four = matches!(rule, CompositionRule::NextRelative { four_bit: true, .. });
    if let (LayerKind::Tile { .. }, CompositionRule::Tiles { target }) = (kind, rule) {
        let (machine, id) = target.simple_mode();
        let modes = match target {
            TileTarget::CpcPlus { .. } => cpcplus::MODES,
            TileTarget::Rp6502 { .. } => rp6502::MODES,
            TileTarget::AmigaAttached {
                chipset: AmigaChipset::Ocs,
                ..
            } => amiga::MODES,
            TileTarget::AmigaAttached {
                chipset: AmigaChipset::Aga,
                ..
            } => amiga::aga::MODES,
        };
        debug_assert!(matches!(
            machine,
            "cpc-plus" | "rp6502" | "amiga-ocs" | "amiga-aga"
        ));
        return (id, modes.iter().find(|m| m.id == id));
    }
    let (modes, id) = match kind {
        LayerKind::C64Multicolor => (c64::MODES, "hw-multicolor"),
        LayerKind::C64Hires { .. } => (c64::MODES, "hw-hires"),
        LayerKind::TmsPlane { .. } => (msx1::HW_MODES, "hw-sprite"),
        LayerKind::V9938Plane { .. } => (msx2::MODES, "hw-sprite-m2"),
        LayerKind::NextAnchor { .. } | LayerKind::NextRelative { .. } if four => {
            (next::MODES, "hw-sprite-4bit")
        }
        LayerKind::NextAnchor { .. } | LayerKind::NextRelative { .. } => {
            (next::MODES, "hw-sprite-8bit")
        }
        // Tuile hors d'une règle à tuiles : refusée par `stack_diagnostics`.
        LayerKind::Tile { .. } => return ("", None),
    };
    (id, modes.iter().find(|m| m.id == id))
}

/// Décompose une frame d'un sprite pour l'export : couches prêtes pour les
/// encodeurs des modes simples, ou diagnostics (localisés dans `loc`) si la
/// frame n'est pas représentable ou si le mode n'a pas de règle de
/// composition.
///
/// # Erreurs
/// Diagnostics de sévérité [`Severity::Error`].
pub fn decompose(
    mode: &'static ModeProfile,
    project: &Project,
    sprite: &Sprite,
    frame: &Frame,
    loc: Location,
) -> Result<Vec<LayerFrame>, Vec<Diagnostic>> {
    let Some(rule) = mode.composition else {
        return Err(vec![diag(
            Severity::Error,
            "compose.no-rule",
            tr!("le mode {} n'a pas de sprites composés", mode.id),
            None,
            loc,
        )]);
    };
    let stack = effective_stack(rule, sprite);
    // Les avertissements (plans jamais affichés mais vides) n'empêchent pas
    // l'export.
    let mut errors: Vec<Diagnostic> = sprite_stack_diagnostics(rule, &stack, sprite.size, loc)
        .into_iter()
        .chain(tile_diagnostics(rule, &stack, sprite.size, loc))
        .chain(grid_diagnostics(rule, &stack, sprite, loc))
        .filter(|d| d.severity == Severity::Error)
        .collect();
    let d = decompose_sprite_frame(rule, &stack, sprite, frame);
    errors.extend(issue_diagnostics(&d.issues, loc));
    if !errors.is_empty() {
        return Err(errors);
    }
    let tile_format = d.next;
    let ctx = crate::context::ColorContext::for_sprite(mode, project, sprite);
    let code = |i: Px| ctx.codes.get(i as usize).copied().unwrap_or(HwColor(0));
    // Grille × couches : une entrée par sprite matériel (tuile occupée d'une
    // couche), dans l'ordre des numéros ; ailleurs, une par couche.
    let cells: Vec<Option<(u8, u8)>>;
    let layers = match rule.grid_tile(sprite.size) {
        Some(tile) => {
            let sprites = grid_sprites(rule, &stack, sprite);
            cells = sprites.iter().map(|g| Some((g.col, g.row))).collect();
            grid_tile_layers(&d.layers, &sprites, tile, frame)
        }
        None => {
            cells = d.layers.iter().map(|l| l.kind.tile()).collect();
            d.layers
        }
    };
    let mut out = Vec::with_capacity(layers.len());
    for (lp, cell) in layers.into_iter().zip(cells) {
        let entries = match lp.kind {
            LayerKind::C64Multicolor => vec![code(0), code(1), code(2), code(3)],
            LayerKind::C64Hires { slot } => {
                vec![code(0), code(LayerKind::C64_HIRES_BASE + Px::from(slot))]
            }
            LayerKind::TmsPlane { slot } => vec![code(0), code(Px::from(slot))],
            LayerKind::V9938Plane { .. } => ctx.codes.clone(),
            LayerKind::NextAnchor { palette_offset, .. }
            | LayerKind::NextRelative { palette_offset, .. } => match tile_format {
                Some(NextFormat::Bits4) => {
                    let first = Px::from(palette_offset) * 16;
                    (first..first + 16).map(code).collect()
                }
                _ => ctx.codes.clone(),
            },
            LayerKind::Tile { .. } => ctx.codes.clone(),
        };
        let offset = lp.origin;
        let (id, simple) = simple_mode(rule, lp.kind);
        let Some(simple) = simple else {
            return Err(vec![diag(
                Severity::Error,
                "compose.internal",
                tr!("mode simple {id} introuvable"),
                None,
                loc,
            )]);
        };
        out.push(LayerFrame {
            rank: lp.rank,
            kind: lp.kind,
            mode: simple,
            frame: lp.frame,
            palette: Palette::new(layer_label(lp.kind, ""), entries),
            offset,
            line_attrs: lp.line_attrs,
            cell,
        });
    }
    Ok(out)
}

/// Découpe des couches décomposées (pleine image) en tuiles d'une grille ×
/// couches : une [`LayerPixels`] par sprite matériel de `sprites`, dans
/// l'ordre, réduite à la case de sa tuile (dans les coordonnées de la couche :
/// 12×21 paires pour la couche multicolore du C64), d'origine le coin de la
/// case dans l'image composée. Pour une image d'une seule tuile, chaque
/// couche est redonnée telle quelle.
fn grid_tile_layers(
    layers: &[LayerPixels],
    sprites: &[GridSprite],
    tile: Size,
    frame: &Frame,
) -> Vec<LayerPixels> {
    let size = frame.size();
    let w = size.width.max(1);
    sprites
        .iter()
        .filter_map(|g| {
            let lp = layers.iter().find(|l| l.rank == g.rank)?;
            let cell = tile_cell(tile, g.col, g.row, size);
            let lw = lp.frame.size().width;
            let x0 = cell.x as u32 * lw / w;
            let tw = cell.width * lw / w;
            let pixels = Raster::from_fn(Size::new(tw.max(1), cell.height.max(1)), |p| {
                lp.frame
                    .pixels
                    .get(Point::new(x0 as i32 + p.x, cell.y + p.y))
                    .unwrap_or(0)
            })
            .ok()?;
            // V9938 : table de couleurs propre à la tuile (ADR-075), lue à
            // sa colonne sur chacune de ses lignes.
            let line_attrs = if lp.line_attrs.is_empty() {
                Vec::new()
            } else {
                (cell.y..cell.y + cell.height as i32)
                    .map(|y| lp.line_attr(Point::new(cell.x, y)))
                    .collect()
            };
            Some(LayerPixels {
                rank: lp.rank,
                kind: lp.kind,
                frame: layer_frame(pixels, frame),
                displayed: lp.displayed,
                line_attrs,
                origin: Point::new(cell.x, cell.y),
            })
        })
        .collect()
}

/// Diagnostics de la pile de couches (code `compose.stack`, erreurs) : trop
/// de couches, type de couche étranger à la technique, rang hors limites
/// (haute résolution C64 : 1 à 7 ; plan TMS9918A : 1 à 32), pile vide.
/// TMS9918A : une pile de plus de 4 plans reçoit en plus l'**avertissement**
/// `compose.tms-per-line` (seuls les 4 premiers plans de la pile sont affichés ;
/// les pixels des plans suivants sont des erreurs `compose.tms-line-limit` des
/// frames). V9938 : 8 plans au plus (8 sprites par ligne), rangs 1 à 8
/// distincts, technique commune à tous les plans, 4 plans au plus en OU,
/// codes fixes de 1 à 15. Spectrum Next : 128 tuiles au plus, une ancre en
/// tête et une seule, tuiles distinctes, offsets de palette de 0 à 15 (0 en
/// 8 bits), décalages des relatifs dans −128…127 (la position des tuiles dans
/// l'image est vérifiée par [`tile_diagnostics`]). Méta-sprite juxtaposé :
/// tuiles distinctes, 16 au plus sur le CPC Plus (16 sprites de l'ASIC) ;
/// aucun nombre fixe sur le RP6502 ; Amiga, 4 colonnes au plus (deux canaux
/// DMA sur 8 par colonne attachée).
pub fn stack_diagnostics(
    rule: CompositionRule,
    stack: &LayerStack,
    loc: Location,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut push = |message: String, suggestion: &str| {
        out.push(diag(
            Severity::Error,
            "compose.stack",
            message,
            Some(suggestion),
            loc,
        ));
    };
    if stack.is_empty() {
        push(
            t("sprite composé sans couche").to_owned(),
            t("ajouter une couche (dialogue « Couches… »)"),
        );
    }
    for l in stack.layers.iter().filter(|l| !rule.admits(l.kind)) {
        push(
            tr!(
                "couche « {} » étrangère à la technique de ce mode",
                layer_label(l.kind, &l.name)
            ),
            t("recréer les couches dans le dialogue « Couches… »"),
        );
    }
    match rule {
        CompositionRule::C64MulticolorHires { max_sprites } => {
            if stack.len() > usize::from(max_sprites) {
                push(
                    tr!(
                        "{} couches pour {max_sprites} sprites matériels : chaque couche est un sprite du VIC-II",
                        stack.len()
                    ),
                    t("retirer des couches"),
                );
            }
            for l in &stack.layers {
                if let LayerKind::C64Hires { slot } = l.kind
                    && !(1..max_sprites).contains(&slot)
                {
                    push(
                        tr!(
                            "rang de couche haute résolution {slot} hors de 1 à {}",
                            max_sprites - 1
                        ),
                        t("recréer la couche dans le dialogue « Couches… »"),
                    );
                }
            }
        }
        CompositionRule::PriorityOverlay {
            max_sprites,
            per_line,
        } => {
            if stack.len() > usize::from(max_sprites) {
                push(
                    tr!(
                        "{} plans pour {max_sprites} sprites matériels : chaque plan est un sprite du VDP",
                        stack.len()
                    ),
                    t("retirer des plans"),
                );
            }
            for l in &stack.layers {
                if let LayerKind::TmsPlane { slot } = l.kind
                    && !(1..=max_sprites).contains(&slot)
                {
                    push(
                        tr!("rang de plan {slot} hors de 1 à {max_sprites}"),
                        t("recréer le plan dans le dialogue « Couches… »"),
                    );
                }
            }
            if stack.len() > usize::from(per_line) {
                out.push(diag(
                    Severity::Warning,
                    "compose.tms-per-line",
                    tr!(
                        "{} plans : l'objet occupe {} sprites sur chacune de ses lignes, mais le VDP n'en affiche que {per_line} par ligne ; seuls les {per_line} premiers plans de la pile (devant) seront affichés",
                        stack.len(),
                        stack.len()
                    ),
                    Some(t(
                        "garder 4 plans au plus (le multiplexage par alternance d'images n'est pas géré)",
                    )),
                    loc,
                ));
            }
        }
        CompositionRule::V9938Planes { per_line, max_or } => {
            if stack.len() > usize::from(per_line) {
                push(
                    tr!(
                        "{} plans : le VDP n'affiche que {per_line} sprites par ligne et tous les plans de l'objet couvrent les mêmes lignes",
                        stack.len()
                    ),
                    t("retirer des plans"),
                );
            }
            let mut seen = Vec::new();
            let technique = v9938_technique(stack);
            let same = |a: V9938Combine, b: V9938Combine| {
                std::mem::discriminant(&a) == std::mem::discriminant(&b)
            };
            for l in &stack.layers {
                let LayerKind::V9938Plane { slot, combine } = l.kind else {
                    continue;
                };
                if !(1..=per_line).contains(&slot) || seen.contains(&slot) {
                    push(
                        tr!("rang de plan {slot} hors de 1 à {per_line} ou en double"),
                        t("recréer le plan dans le dialogue « Couches… »"),
                    );
                }
                seen.push(slot);
                if !same(combine, technique) {
                    push(
                        tr!(
                            "plan {slot} : technique différente de celle du premier plan (superposition, OU à codes fixes et OU à codes libres ne se mélangent pas dans un objet)"
                        ),
                        t("choisir une seule technique dans le dialogue « Couches… »"),
                    );
                }
                if let V9938Combine::OrCode(code) = combine
                    && !(1..=15).contains(&code)
                {
                    push(
                        tr!("plan {slot} : code couleur {code} hors de 1 à 15"),
                        t("choisir un code de 1 à 15 (1, 2, 4 et 8 donnent les 15 couleurs)"),
                    );
                }
            }
            if technique.is_or() && stack.len() > usize::from(max_or) {
                push(
                    tr!(
                        "{} plans combinés par OU : {max_or} au plus (codes de 4 bits ; 4 plans de codes 1, 2, 4 et 8 donnent déjà les 15 couleurs)",
                        stack.len()
                    ),
                    t("retirer des plans"),
                );
            }
        }
        CompositionRule::NextRelative {
            four_bit,
            max_sprites,
        } => next_stack_rules(four_bit, max_sprites, stack, &mut push),
        CompositionRule::Tiles {
            target: target @ TileTarget::AmigaAttached { .. },
        } => {
            let max = target.max_sprites().map_or(8, usize::from);
            if stack.len() * target.sprites_per_tile() > max {
                push(
                    tr!(
                        "{} colonnes attachées = {} canaux DMA pour {max} : chaque colonne est une paire de sprites (0/1, 2/3, 4/5, 6/7), soit {} colonnes au plus",
                        stack.len(),
                        stack.len() * target.sprites_per_tile(),
                        max / target.sprites_per_tile()
                    ),
                    t("réduire la largeur de l'objet ou omettre les colonnes vides"),
                );
            }
            tile_duplicates(stack, &mut push);
        }
        CompositionRule::Tiles { target } => {
            if let Some(max) = target.max_sprites()
                && stack.len() > usize::from(max)
            {
                push(
                    tr!(
                        "{} tuiles pour {max} sprites matériels : chaque tuile est un sprite",
                        stack.len()
                    ),
                    t("réduire l'image ou omettre les tuiles vides"),
                );
            }
            tile_duplicates(stack, &mut push);
        }
    }
    out
}

/// Tuiles en double d'une pile de méta-sprite (voir [`stack_diagnostics`]).
fn tile_duplicates(stack: &LayerStack, push: &mut impl FnMut(String, &str)) {
    let tiles = stack_tiles(stack);
    for (i, &(col, row)) in tiles.iter().enumerate() {
        if tiles[..i].contains(&(col, row)) {
            push(
                tr!("tuile ({col}, {row}) en double"),
                t("recréer les tuiles dans le dialogue « Couches… »"),
            );
        }
    }
}

/// Règles de pile du Spectrum Next (voir [`stack_diagnostics`]).
fn next_stack_rules(
    four_bit: bool,
    max_sprites: u8,
    stack: &LayerStack,
    push: &mut impl FnMut(String, &str),
) {
    if stack.len() > usize::from(max_sprites) {
        push(
            tr!(
                "{} tuiles pour {max_sprites} sprites matériels : chaque tuile est un sprite",
                stack.len()
            ),
            t("réduire l'image ou omettre les tuiles vides"),
        );
    }
    match stack.layers.first().map(|l| l.kind) {
        Some(LayerKind::NextAnchor { .. }) | None => {}
        Some(_) => push(
            t("la première tuile de la pile doit être l'ancre : les relatifs suivent la dernière ancre rencontrée").to_owned(),
            t("recréer les tuiles dans le dialogue « Couches… »"),
        ),
    }
    let anchors = stack
        .layers
        .iter()
        .filter(|l| matches!(l.kind, LayerKind::NextAnchor { .. }))
        .count();
    if anchors > 1 {
        push(
            tr!("{anchors} ancres : un sprite composé n'a qu'une ancre, en tête de pile"),
            t("recréer les tuiles dans le dialogue « Couches… »"),
        );
    }
    let tiles = next_tiles(stack);
    let anchor = tiles.first().copied();
    for (i, &(col, row, offset)) in tiles.iter().enumerate() {
        if tiles[..i].iter().any(|&(c, r, _)| (c, r) == (col, row)) {
            push(
                tr!("tuile ({col}, {row}) en double"),
                t("recréer les tuiles dans le dialogue « Couches… »"),
            );
        }
        if offset > 15 {
            push(
                tr!("tuile ({col}, {row}) : offset de palette {offset} hors de 0 à 15"),
                t("choisir un offset de 0 à 15"),
            );
        } else if !four_bit && offset != 0 {
            push(
                tr!("tuile ({col}, {row}) : offset de palette {offset} en 8 bits"),
                t("en 8 bits, garder l'offset 0 (une seule palette de 256 couleurs)"),
            );
        }
        if let Some((ac, ar, _)) = anchor.filter(|_| i > 0) {
            let dx = (i32::from(col) - i32::from(ac)) * 16;
            let dy = (i32::from(row) - i32::from(ar)) * 16;
            if !(-128..=127).contains(&dx) || !(-128..=127).contains(&dy) {
                push(
                    tr!(
                        "tuile ({col}, {row}) : décalage ({dx}, {dy}) par rapport à l'ancre hors de −128…127 (X et Y signés de 8 bits)"
                    ),
                    t(
                        "choisir une ancre plus proche, ou réduire l'image (128 pixels de côté au plus)",
                    ),
                );
            }
        }
    }
}

/// Diagnostics de position des tuiles (Spectrum Next, méta-sprites
/// juxtaposés) dans une image de taille `size` (code `compose.stack`,
/// erreurs) : une tuile dont la case (côté·col, côté·ligne) est hors de
/// l'image. Vide pour les autres techniques.
pub fn tile_diagnostics(
    rule: CompositionRule,
    stack: &LayerStack,
    size: Size,
    loc: Location,
) -> Vec<Diagnostic> {
    let Some(tile) = rule.tile_size() else {
        return Vec::new();
    };
    stack_tiles(stack)
        .into_iter()
        .filter(|&(c, r)| {
            u32::from(c) * tile.width >= size.width || u32::from(r) * tile.height >= size.height
        })
        .map(|(c, r)| {
            diag(
                Severity::Error,
                "compose.stack",
                tr!(
                    "tuile ({c}, {r}) hors de l'image {}×{}",
                    size.width,
                    size.height
                ),
                Some(t("recréer les tuiles dans le dialogue « Couches… »")),
                loc,
            )
        })
        .collect()
}

/// Regroupe les problèmes en diagnostics : un par ligne et par code pour
/// les paires et les pixels masqués (zone englobante des pixels fautifs de
/// la ligne), un par index pour les index sans couche (zone englobante).
/// Le regroupement par ligne permet au mode strict d'accepter une
/// correction progressive (voir `Diagnostic::covered_by`).
fn issue_diagnostics(issues: &[ComposeIssue], loc: Location) -> Vec<Diagnostic> {
    use std::collections::BTreeMap;
    // (code, clé) → (nombre, zone, premier problème)
    let mut groups: BTreeMap<(&'static str, i64), (usize, Rect, ComposeIssue)> = BTreeMap::new();
    for issue in issues {
        let key = match issue.problem {
            ComposeProblem::NoLayer { index } => i64::from(index),
            ComposeProblem::NoTile { .. }
            | ComposeProblem::NextNoTile { .. }
            | ComposeProblem::NextSlice { .. }
            | ComposeProblem::NextNibble { .. }
            | ComposeProblem::McPair { .. }
            | ComposeProblem::Hidden { .. }
            | ComposeProblem::LineLimit { .. }
            | ComposeProblem::LineColours { .. }
            | ComposeProblem::OrCode { .. }
            | ComposeProblem::OrLine { .. } => i64::from(issue.region.y),
            // Une entrée par tuile en surnombre ou cachée par la limite par
            // ligne.
            ComposeProblem::GridBudget { rank, col, row, .. }
            | ComposeProblem::GridLine { rank, col, row, .. } => {
                ((rank as i64) << 16) | (i64::from(row) << 8) | i64::from(col)
            }
        };
        groups
            .entry((issue.problem.code(), key))
            .and_modify(|(n, r, _)| {
                *n += 1;
                *r = union(*r, issue.region);
            })
            .or_insert((1, issue.region, *issue));
    }
    let mut out: Vec<Diagnostic> = groups
        .into_values()
        .map(|(count, region, first)| {
            let loc = Location {
                region: Some(region),
                ..loc
            };
            let (message, suggestion) = match first.problem {
                ComposeProblem::NoLayer { index } => (
                    tr!(
                        "{count} pixel(s) utilisent l'index {index}, qui n'appartient à aucune couche du sprite"
                    ),
                    t("ajouter la couche correspondante (dialogue « Couches… ») ou repeindre ces pixels"),
                ),
                ComposeProblem::McPair { left, right } => (
                    tr!(
                        "ligne {} : {count} paire(s) multicolore(s) incohérente(s) ; première : pixels {} et {} (index {left} et {right}) — un sprite multicolore affiche ses pixels deux par deux",
                        first.region.y,
                        first.region.x,
                        first.region.x + 1
                    ),
                    t("peindre les deux pixels de la paire du même index multicolore, ou mettre un pixel d'une couche haute résolution placée devant ; réparation : uniformiser la paire"),
                ),
                ComposeProblem::Hidden { index, by } => (
                    tr!(
                        "ligne {} : {count} pixel(s) d'une couche haute résolution placée derrière sont masqués par la couche multicolore ; premier : pixel {} (index {index} sous l'index {by})",
                        first.region.y,
                        first.region.x
                    ),
                    t("placer cette couche devant la couche multicolore, ou rendre la paire multicolore transparente"),
                ),
                ComposeProblem::LineLimit { index, rank } => (
                    tr!(
                        "ligne {} : {count} pixel(s) de plans non affichés ; premier : pixel {} (index {index}, plan placé en position {} de la pile) — le VDP n'affiche que 4 sprites par ligne et tous les plans de l'objet couvrent les mêmes lignes",
                        first.region.y,
                        first.region.x,
                        rank + 1
                    ),
                    t("monter ce plan parmi les 4 premiers de la pile, repeindre ces pixels avec un des 4 premiers plans, ou réparer (pixels rendus transparents)"),
                ),
                ComposeProblem::LineColours { index, colours, planes } => (
                    tr!(
                        "ligne {} : {colours} couleurs pour {planes} plan(s) superposé(s) — un plan n'a qu'une couleur par ligne ; {count} pixel(s) non affichés, premier : pixel {} (code {index})",
                        first.region.y,
                        first.region.x
                    ),
                    t("ajouter un plan (8 au plus), réduire les couleurs de la ligne, passer à la combinaison OU, ou réparer (pixels des couleurs les moins employées rendus transparents)"),
                ),
                ComposeProblem::OrCode { index, shown } => (
                    tr!(
                        "ligne {} : {count} pixel(s) dont le code n'est pas un OU des codes des plans ; premier : pixel {} (code {index}, affiché {shown})",
                        first.region.y,
                        first.region.x
                    ),
                    t("choisir des codes de plans qui couvrent ce code (1, 2, 4 et 8 donnent les 15 couleurs), repeindre ces pixels, ou réparer (code affiché par le VDP)"),
                ),
                ComposeProblem::OrLine { index, shown, colours, planes } => (
                    tr!(
                        "ligne {} : aucun choix de {planes} code(s) de plans ne donne par OU les {colours} couleurs de la ligne ; {count} pixel(s) non représentés, premier : pixel {} (code {index}, affiché {shown})",
                        first.region.y,
                        first.region.x
                    ),
                    t("ajouter un plan (4 au plus en OU), réduire les couleurs de la ligne, ou réparer (code affiché par le VDP)"),
                ),
                ComposeProblem::NextNoTile { index, col, row } => (
                    tr!(
                        "ligne {} : {count} pixel(s) dans une case sans tuile ; premier : pixel {} (index {index}, case ({col}, {row})) — une tuile omise n'est pas affichée",
                        first.region.y,
                        first.region.x
                    ),
                    t("rajouter la tuile (dialogue « Couches… », sans omettre les tuiles vides), effacer ces pixels, ou réparer (pixels rendus transparents)"),
                ),
                ComposeProblem::NoTile { index, col, row } => (
                    tr!(
                        "ligne {} : {count} pixel(s) dans une case sans tuile ; premier : pixel {} (index {index}, case ({col}, {row})) — une tuile omise n'est pas affichée",
                        first.region.y,
                        first.region.x
                    ),
                    t("rajouter la tuile (dialogue « Couches… », « Grille complète »), effacer ces pixels, ou réparer (pixels rendus transparents)"),
                ),
                ComposeProblem::NextSlice { index, offset, col, row } => (
                    tr!(
                        "ligne {} : {count} pixel(s) hors de la tranche de 16 couleurs de leur tuile ; premier : pixel {} (index {index}, tuile ({col}, {row}) d'offset {offset} : entrées {} à {}) — une tuile 4 bits n'a que 15 couleurs + transparent",
                        first.region.y,
                        first.region.x,
                        u32::from(offset) * 16,
                        u32::from(offset) * 16 + 15
                    ),
                    t("repeindre avec une couleur de la tranche de la tuile, changer l'offset de la tuile (dialogue « Couches… », « Déduire les offsets »), ou réparer (couleur que le circuit affiche)"),
                ),
                ComposeProblem::GridBudget { kind, col, row, number, max, pixels, .. } => (
                    tr!(
                        "couche « {} », tuile ({col}, {row}) : sprite matériel n+{number}, au-delà des {max} de la machine ; {pixels} pixel(s) de la couche dans cette tuile ne seraient pas affichés",
                        layer_label(kind, "")
                    ),
                    t("réduire l'image, effacer cette tuile, retirer une couche, ou réparer (pixels des tuiles en surnombre effacés)"),
                ),
                ComposeProblem::GridLine { kind, col, row, position, per_line, pixels, .. } => (
                    tr!(
                        "couche « {} », tuile ({col}, {row}) : {}ᵉ sprite matériel de sa rangée, le VDP n'en affiche que {per_line} par ligne ; {pixels} pixel(s) de la couche dans cette tuile ne seraient pas affichés",
                        layer_label(kind, ""),
                        position + 1
                    ),
                    t("regrouper les couleurs de la rangée sur moins de plans, effacer cette tuile, ou réparer (pixels des tuiles en trop effacés)"),
                ),
                ComposeProblem::NextNibble { index } => (
                    tr!(
                        "ligne {} : {count} pixel(s) d'index de quartet bas 3 ; premier : pixel {} (index {index}) — le quartet 3 est transparent dans un motif 4 bits",
                        first.region.y,
                        first.region.x
                    ),
                    t("choisir une autre entrée de la tranche (les entrées 16·k + 3 sont transparentes), ou réparer (pixels rendus transparents)"),
                ),
            };
            diag(Severity::Error, first.problem.code(), message, Some(suggestion), loc)
        })
        .collect();
    // Ordre stable : par ligne puis par code (les groupes d'index après).
    out.sort_by_key(|d| {
        (
            d.location.region.map_or(i32::MAX, |r| r.y),
            d.code,
            d.location.region.map_or(0, |r| r.x),
        )
    });
    out
}

fn union(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = a.right().max(b.right());
    let y1 = a.bottom().max(b.bottom());
    Rect::new(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32)
}

/// Diagnostics de décomposition d'une frame (pixels non représentables),
/// localisés dans `loc`. Vide si le mode n'a pas de règle de composition.
pub fn frame_diagnostics(
    mode: &ModeProfile,
    sprite: &Sprite,
    frame: &Frame,
    loc: Location,
) -> Vec<Diagnostic> {
    let Some(rule) = mode.composition else {
        return Vec::new();
    };
    let stack = effective_stack(rule, sprite);
    let d = decompose_sprite_frame(rule, &stack, sprite, frame);
    issue_diagnostics(&d.issues, loc)
}

/// Diagnostics d'un sprite d'un mode composé : pile de couches, puis
/// chaque frame. Un sprite qui porte des couches dans un mode **sans**
/// composition reçoit un avertissement `sprite.layers-ignored`.
pub fn sprite_diagnostics(
    mode: &ModeProfile,
    project: &Project,
    sref: SpriteRef,
) -> Vec<Diagnostic> {
    let Ok(sprite) = project.sprite(sref) else {
        return Vec::new();
    };
    let base = Location {
        sprite: Some(sref),
        ..Location::default()
    };
    let Some(rule) = mode.composition else {
        if sprite.layers.is_some() {
            return vec![diag(
                Severity::Warning,
                "sprite.layers-ignored",
                t(
                    "le sprite a des couches, mais ce mode n'a pas de sprites composés : elles sont ignorées",
                ),
                Some(t(
                    "convertir le projet vers un mode composé, ou supprimer les couches",
                )),
                base,
            )];
        }
        return Vec::new();
    };
    let stack = effective_stack(rule, sprite);
    let mut out = sprite_stack_diagnostics(rule, &stack, sprite.size, base);
    out.extend(tile_diagnostics(rule, &stack, sprite.size, base));
    out.extend(grid_diagnostics(rule, &stack, sprite, base));
    for (ai, anim) in sprite.animations.iter().enumerate() {
        for (fi, frame) in anim.frames.iter().enumerate() {
            let loc = Location {
                anim: Some(ai),
                frame: Some(fi),
                ..base
            };
            let d = decompose_sprite_frame(rule, &stack, sprite, frame);
            out.extend(issue_diagnostics(&d.issues, loc));
        }
    }
    out
}

/// Peinture par paires de la couche multicolore : après un trait qui a
/// changé un seul des deux pixels d'une paire, le second suit, pour que la
/// paire reste représentable :
///
/// - pixel peint d'un index multicolore `v` → l'autre pixel prend `v`, sauf
///   s'il appartient à une couche haute résolution placée devant (il reste
///   visible par-dessus) ;
/// - pixel multicolore effacé → l'autre pixel est effacé s'il était
///   multicolore.
///
/// Les paires dont les deux pixels ont changé ne sont pas touchées (le
/// trait les a peintes entièrement). Retourne le nombre de pixels modifiés.
/// Sans effet hors d'un mode composé ou sans couche multicolore.
pub fn snap_pairs(
    rule: CompositionRule,
    stack: &LayerStack,
    before: &Frame,
    after: &mut Frame,
) -> usize {
    match rule {
        CompositionRule::C64MulticolorHires { .. } => {}
        // Pas de pixels doubles sur le TMS9918A, le V9938, le Next ni les
        // méta-sprites juxtaposés.
        CompositionRule::PriorityOverlay { .. }
        | CompositionRule::V9938Planes { .. }
        | CompositionRule::NextRelative { .. }
        | CompositionRule::Tiles { .. } => return 0,
    }
    let Some(mc) = mc_rank(stack) else {
        return 0;
    };
    if before.size() != after.size() {
        return 0;
    }
    let size = after.size();
    let is_mc = |v: Px| (1..=3).contains(&v);
    let front = |v: Px| {
        stack
            .layer_of(v)
            .is_some_and(|r| r < mc && matches!(stack.layers[r].kind, LayerKind::C64Hires { .. }))
    };
    let mut changed = 0;
    for y in 0..size.height as i32 {
        for x0 in (0..size.width as i32 - 1).step_by(2) {
            let (pl, pr) = (Point::new(x0, y), Point::new(x0 + 1, y));
            let get = |f: &Frame, p| f.pixels.get(p).unwrap_or(0);
            let cl = get(before, pl) != get(after, pl);
            let cr = get(before, pr) != get(after, pr);
            let (p, q) = match (cl, cr) {
                (true, false) => (pl, pr),
                (false, true) => (pr, pl),
                _ => continue,
            };
            let (v, old, other) = (get(after, p), get(before, p), get(after, q));
            let new_other = if is_mc(v) {
                (!front(other) && other != v).then_some(v)
            } else if v == 0 && is_mc(old) {
                is_mc(other).then_some(0)
            } else {
                None
            };
            if let Some(n) = new_other {
                after.pixels.set(q, n);
                changed += 1;
            }
        }
    }
    changed
}

/// Réparation explicite d'une frame d'un sprite composé : la frame devient
/// **ce que le circuit affichera** ([`hardware_indices`] de la
/// décomposition au mieux). Concrètement : paire multicolore incohérente
/// → index du pixel de gauche sur les deux pixels (pixel transparent :
/// valeur multicolore de la paire) ; pixel masqué d'une couche placée
/// derrière → valeur multicolore affichée ; index sans couche → transparent ;
/// pixel d'un plan TMS9918A non affiché (5ᵉ plan ou suivant) → transparent ;
/// V9938, pixel non représentable → code affiché par le VDP (0 pour une
/// couleur écartée en superposition, OU des codes obtenus en combinaison OU) ;
/// Spectrum Next, pixel hors de la tranche de sa tuile → `16·offset + (index
/// mod 16)`, pixel de quartet 3 ou d'une case sans tuile → transparent ;
/// méta-sprite juxtaposé, pixel d'une case sans tuile → transparent.
/// Les pixels des couches haute résolution placées devant ne changent pas.
/// `None` si la frame n'a aucun problème.
pub fn repair(rule: CompositionRule, stack: &LayerStack, frame: &Frame) -> Option<RepairOutcome> {
    repair_decomposed(&decompose_frame(rule, stack, frame), frame)
}

/// Réparation explicite d'une frame **d'un sprite** : comme [`repair`], avec
/// en plus le budget d'une grille × couches ([`decompose_sprite_frame`]) :
/// les pixels des tuiles en surnombre, que le circuit n'afficherait pas,
/// deviennent ce qu'il affiche (transparents, ou la couche placée derrière).
/// `None` si la frame n'a aucun problème.
///
/// ```
/// use sprite_core::{LayerKind, LayerStack, Point, Size, Sprite};
/// use sprite_hardware::compose::repair_sprite;
/// use sprite_hardware::model::CompositionRule;
/// let rule = CompositionRule::C64MulticolorHires { max_sprites: 8 };
/// // 9 tuiles haute résolution occupées (72×63) : la dernière est en trop.
/// let mut s = Sprite::new("s", Size::new(72, 63), 0).unwrap();
/// s.layers = Some(LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
/// for row in 0..3 {
///     for col in 0..3 {
///         s.animations[0].frames[0].pixels.set(Point::new(24 * col, 21 * row), 4);
///     }
/// }
/// let stack = s.layers.clone().unwrap();
/// let fixed = repair_sprite(rule, &stack, &s, &s.animations[0].frames[0]).unwrap();
/// assert_eq!(fixed.changed, 1);
/// assert_eq!(fixed.frame.pixels.get(Point::new(48, 42)), Some(0));
/// ```
///
/// V9938 (ADR-075) : un pixel dont la décomposition met un bit dans une
/// tuile non affichée devient **transparent** (et non le code affiché par
/// les autres plans) : en OU, ce code affiché contient souvent le code du
/// plan caché, et la décomposition de la frame réparée occuperait de nouveau
/// la tuile en trop ; transparent, il n'occupe plus aucun plan et la frame
/// réparée tient dans les budgets.
pub fn repair_sprite(
    rule: CompositionRule,
    stack: &LayerStack,
    sprite: &Sprite,
    frame: &Frame,
) -> Option<RepairOutcome> {
    let d = decompose_sprite_frame(rule, stack, sprite, frame);
    let mut outcome = repair_decomposed(&d, frame)?;
    if rule.index_per_layer() || !rule.is_multi_tile(frame.size()) {
        return Some(outcome);
    }
    let Some(tile) = rule.grid_tile(frame.size()) else {
        return Some(outcome);
    };
    let full = decompose_frame(rule, stack, frame);
    let sprites = grid_sprites(rule, stack, sprite);
    let mut cleared = 0usize;
    for (number, _) in grid_hidden(rule, frame.size(), &sprites) {
        let Some(g) = sprites.get(number) else {
            continue;
        };
        let Some(lp) = full.layers.iter().find(|l| l.rank == g.rank) else {
            continue;
        };
        for p in tile_cell(tile, g.col, g.row, frame.size()).points() {
            if lp.frame.pixels.get(p).unwrap_or(0) != 0
                && outcome.frame.pixels.get(p).unwrap_or(0) != 0
            {
                outcome.frame.pixels.set(p, 0);
                cleared += 1;
            }
        }
    }
    if cleared > 0 {
        outcome.changed = frame
            .pixels
            .data()
            .iter()
            .zip(outcome.frame.pixels.data())
            .filter(|(a, b)| a != b)
            .count();
        outcome.actions.push(tr!(
            "{cleared} pixel(s) qui emploient une tuile non affichée rendus transparents (V9938 : sinon la tuile resterait occupée)"
        ));
    }
    Some(outcome)
}

/// Réparation d'après une décomposition au mieux (voir [`repair`]).
fn repair_decomposed(d: &Decomposition, frame: &Frame) -> Option<RepairOutcome> {
    if d.issues.is_empty() {
        return None;
    }
    let shown = hardware_indices(d, frame, |_| true);
    let mut out = frame.clone();
    let mut changed = 0;
    for p in frame.size().rect().points() {
        let (old, new) = (frame.pixels.get(p).unwrap_or(0), shown.get(p).unwrap_or(0));
        if old != new {
            out.pixels.set(p, new);
            changed += 1;
        }
    }
    let count = |code: &str| d.issues.iter().filter(|i| i.problem.code() == code).count();
    let mut actions = Vec::new();
    let pairs = count("compose.c64-mc-pair");
    if pairs > 0 {
        actions.push(tr!("{pairs} paire(s) multicolore(s) uniformisée(s)"));
    }
    let hidden = count("compose.c64-hidden");
    if hidden > 0 {
        actions.push(tr!(
            "{hidden} pixel(s) masqués remplacés par la couleur multicolore affichée"
        ));
    }
    let beyond = count("compose.tms-line-limit");
    if beyond > 0 {
        actions.push(tr!(
            "{beyond} pixel(s) de plans non affichés (au-delà de 4 sprites par ligne) rendus transparents"
        ));
    }
    let colours = count("compose.v9938-line-colours");
    if colours > 0 {
        actions.push(tr!(
            "{colours} pixel(s) de couleurs en surnombre sur leur ligne rendus transparents"
        ));
    }
    let or = count("compose.v9938-or-code") + count("compose.v9938-or-line");
    if or > 0 {
        actions.push(tr!(
            "{or} pixel(s) remplacés par le code que le VDP affiche (OU des plans)"
        ));
    }
    let slice = count("compose.next-slice");
    if slice > 0 {
        actions.push(tr!(
            "{slice} pixel(s) ramenés dans la tranche de 16 couleurs de leur tuile (couleur affichée par le circuit)"
        ));
    }
    let lost = count("compose.next-nibble") + count("compose.next-no-tile");
    if lost > 0 {
        actions.push(tr!(
            "{lost} pixel(s) non affichés par le circuit (quartet 3, case sans tuile) rendus transparents"
        ));
    }
    let cells = count("compose.no-tile");
    if cells > 0 {
        actions.push(tr!(
            "{cells} pixel(s) de cases sans tuile (non affichés) rendus transparents"
        ));
    }
    let budget: usize = d
        .issues
        .iter()
        .filter_map(|i| match i.problem {
            ComposeProblem::GridBudget { pixels, .. } => Some(pixels),
            _ => None,
        })
        .sum();
    if budget > 0 {
        actions.push(tr!(
            "{budget} pixel(s) de tuiles en surnombre (au-delà des sprites matériels de la machine) remplacés par ce que le circuit affiche"
        ));
    }
    let line: usize = d
        .issues
        .iter()
        .filter_map(|i| match i.problem {
            ComposeProblem::GridLine { pixels, .. } => Some(pixels),
            _ => None,
        })
        .sum();
    if line > 0 {
        actions.push(tr!(
            "{line} pixel(s) de tuiles au-delà de la limite de sprites par ligne remplacés par ce que le circuit affiche"
        ));
    }
    let orphans = count("compose.no-layer");
    if orphans > 0 {
        actions.push(tr!("{orphans} pixel(s) sans couche rendus transparents"));
    }
    Some(RepairOutcome {
        frame: out,
        changed,
        actions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::find_mode;
    use crate::model::default_palette;
    use proptest::prelude::*;

    const RULE: CompositionRule = CompositionRule::C64MulticolorHires { max_sprites: 8 };

    fn hires(slot: u8) -> LayerKind {
        LayerKind::C64Hires { slot }
    }

    fn frame_from(rows: &[&[Px]]) -> Frame {
        let mut f = Frame::new(Size::new(24, 21), 0).unwrap();
        for (y, row) in rows.iter().enumerate() {
            for (x, &v) in row.iter().enumerate() {
                f.pixels.set(Point::new(x as i32, y as i32), v);
            }
        }
        f
    }

    fn codes(d: &Decomposition) -> Vec<&'static str> {
        d.issues.iter().map(|i| i.problem.code()).collect()
    }

    #[test]
    fn front_outline_over_multicolor_body() {
        let stack = LayerStack::new([hires(1), LayerKind::C64Multicolor]);
        // Paire (0,1) : contour 4 à gauche, corps 2 à droite → paire = 2.
        let f = frame_from(&[&[4, 2, 1, 1, 3, 3, 0, 0, 4, 0]]);
        let d = decompose_frame(RULE, &stack, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        let mc = &d.layers[1].frame;
        assert_eq!(mc.size(), Size::new(12, 21));
        let row: Vec<Px> = (0..5)
            .map(|x| mc.pixels.get(Point::new(x, 0)).unwrap())
            .collect();
        assert_eq!(row, vec![2, 1, 3, 0, 0]);
        let hi = &d.layers[0].frame;
        assert_eq!(hi.pixels.get(Point::new(0, 0)), Some(1));
        assert_eq!(hi.pixels.get(Point::new(8, 0)), Some(1));
        assert_eq!(hi.pixels.get(Point::new(1, 0)), Some(0));
        let shown = hardware_indices(&d, &f, |_| true);
        assert_eq!(shown, f.pixels);
    }

    /// Vecteur de la figure « couches d'un sprite composé » du manuel
    /// utilisateur (`docs/user-manual/figures/c64-compose.tex`) : l'image
    /// composée est valide et ses trois couches sont celles dessinées.
    #[test]
    fn manual_figure_vector() {
        let stack = LayerStack::new([hires(1), LayerKind::C64Multicolor, hires(2)]);
        let f = frame_from(&[
            &[0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0],
            &[0, 4, 1, 1, 2, 2, 2, 2, 1, 1, 4, 0],
            &[5, 4, 1, 1, 4, 3, 3, 4, 1, 1, 4, 5],
            &[0, 4, 2, 2, 2, 2, 2, 2, 2, 2, 4, 0],
            &[0, 0, 4, 4, 0, 5, 5, 0, 4, 4, 0, 0],
        ]);
        let d = decompose_frame(RULE, &stack, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        let rows = |l: usize, w: i32| -> Vec<Vec<Px>> {
            (0..5)
                .map(|y| {
                    (0..w)
                        .map(|x| d.layers[l].frame.pixels.get(Point::new(x, y)).unwrap())
                        .collect()
                })
                .collect()
        };
        assert_eq!(
            rows(0, 12),
            vec![
                vec![0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0],
                vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0],
                vec![0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0],
                vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0],
                vec![0, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0, 0],
            ]
        );
        assert_eq!(
            rows(1, 6),
            vec![
                vec![0, 0, 0, 0, 0, 0],
                vec![0, 1, 2, 2, 1, 0],
                vec![0, 1, 3, 3, 1, 0],
                vec![0, 2, 2, 2, 2, 0],
                vec![0, 0, 0, 0, 0, 0],
            ]
        );
        let behind: Vec<(i32, i32)> = Size::new(24, 21)
            .rect()
            .points()
            .filter(|&p| d.layers[2].frame.pixels.get(p) == Some(1))
            .map(|p| (p.x, p.y))
            .collect();
        assert_eq!(behind, vec![(0, 2), (11, 2), (5, 4), (6, 4)]);
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
    }

    #[test]
    fn multicolor_pair_must_be_uniform() {
        let stack = LayerStack::new([LayerKind::C64Multicolor]);
        // Deux index multicolores différents ; puis un demi-pixel.
        let bad = frame_from(&[&[1, 2], &[3, 0]]);
        let d = decompose_frame(RULE, &stack, &bad);
        assert_eq!(
            codes(&d),
            vec!["compose.c64-mc-pair", "compose.c64-mc-pair"]
        );
        assert_eq!(d.issues[0].region, Rect::new(0, 0, 2, 1));
        assert_eq!(
            d.issues[0].problem,
            ComposeProblem::McPair { left: 1, right: 2 }
        );
        let good = frame_from(&[&[1, 1], &[0, 0, 3, 3]]);
        assert!(decompose_frame(RULE, &stack, &good).issues.is_empty());
    }

    #[test]
    fn hires_behind_is_hidden_by_multicolor() {
        let stack = LayerStack::new([LayerKind::C64Multicolor, hires(1)]);
        // Paire (0,1) : 2 et 4 (4 derrière) → masqué ; paire (2,3) : 4 4 → visible.
        let f = frame_from(&[&[2, 4, 4, 4]]);
        let d = decompose_frame(RULE, &stack, &f);
        assert_eq!(codes(&d), vec!["compose.c64-hidden"]);
        assert_eq!(d.issues[0].region, Rect::new(1, 0, 1, 1));
        // Même image, couche devant : valide.
        let front = LayerStack::new([hires(1), LayerKind::C64Multicolor]);
        assert!(decompose_frame(RULE, &front, &f).issues.is_empty());
    }

    #[test]
    fn index_without_layer_is_reported() {
        // Couches haute résolution seules : les index multicolores et
        // l'index 6 (rang 3 absent) n'ont pas de couche.
        let stack = LayerStack::new([hires(1), hires(2)]);
        let f = frame_from(&[&[4, 5, 6, 1]]);
        let d = decompose_frame(RULE, &stack, &f);
        assert_eq!(codes(&d), vec!["compose.no-layer", "compose.no-layer"]);
        // Sans couche multicolore, aucune contrainte de paire.
        let ok = frame_from(&[&[4, 5, 0, 4]]);
        let d = decompose_frame(RULE, &stack, &ok);
        assert!(d.issues.is_empty());
        assert_eq!(hardware_indices(&d, &ok, |_| true), ok.pixels);
    }

    #[test]
    fn hidden_layers_are_not_shown() {
        let stack = LayerStack::new([hires(1), LayerKind::C64Multicolor]);
        let f = frame_from(&[&[4, 2, 2, 2]]);
        let d = decompose_frame(RULE, &stack, &f);
        let without_outline = hardware_indices(&d, &f, |r| r != 0);
        // Sous le contour, la paire multicolore réapparaît.
        assert_eq!(without_outline.get(Point::new(0, 0)), Some(2));
        let without_body = hardware_indices(&d, &f, |r| r != 1);
        assert_eq!(without_body.get(Point::new(1, 0)), Some(0));
        assert_eq!(without_body.get(Point::new(0, 0)), Some(4));
    }

    #[test]
    fn stack_rules() {
        let loc = Location::default();
        let nine = LayerStack::new((1..=8).map(hires).chain([LayerKind::C64Multicolor]));
        let d = stack_diagnostics(RULE, &nine, loc);
        // 9 couches et rang 8 hors limites.
        assert_eq!(d.len(), 2);
        assert!(d.iter().all(|x| x.code == "compose.stack"));
        let eight = LayerStack::new((1..=7).map(hires).chain([LayerKind::C64Multicolor]));
        assert!(stack_diagnostics(RULE, &eight, loc).is_empty());
        let zero = LayerStack::new([hires(0)]);
        assert_eq!(stack_diagnostics(RULE, &zero, loc).len(), 1);
    }

    #[test]
    fn diagnostics_are_grouped_by_row() {
        let stack = LayerStack::new([LayerKind::C64Multicolor]);
        let f = frame_from(&[&[1, 2, 0, 0, 3, 0], &[], &[2, 0]]);
        let loc = Location::default();
        let d = issue_diagnostics(&decompose_frame(RULE, &stack, &f).issues, loc);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].location.region, Some(Rect::new(0, 0, 6, 1)));
        assert!(d[0].message.contains("2 paire(s)"), "{}", d[0].message);
        assert_eq!(d[1].location.region, Some(Rect::new(0, 2, 2, 1)));
    }

    #[test]
    fn snapping_keeps_pairs_representable() {
        let stack = LayerStack::new([hires(1), LayerKind::C64Multicolor]);
        let before = frame_from(&[&[0, 0, 4, 0, 1, 1]]);
        let mut after = before.clone();
        after.pixels.set(Point::new(0, 0), 2); // peint un pixel : la paire suit
        after.pixels.set(Point::new(3, 0), 3); // l'autre pixel est un contour devant
        after.pixels.set(Point::new(4, 0), 0); // efface la moitié d'une paire
        assert_eq!(snap_pairs(RULE, &stack, &before, &mut after), 2);
        let row: Vec<Px> = (0..6)
            .map(|x| after.pixels.get(Point::new(x, 0)).unwrap())
            .collect();
        assert_eq!(row, vec![2, 2, 4, 3, 0, 0]);
        assert!(decompose_frame(RULE, &stack, &after).issues.is_empty());
        // Sans couche multicolore : rien à faire.
        let hires_only = LayerStack::new([hires(1)]);
        let mut a2 = before.clone();
        a2.pixels.set(Point::new(0, 0), 4);
        assert_eq!(snap_pairs(RULE, &hires_only, &before, &mut a2), 0);
    }

    #[test]
    fn repair_gives_the_hardware_image() {
        let stack = LayerStack::new([LayerKind::C64Multicolor, hires(1)]);
        let f = frame_from(&[&[1, 2, 3, 0, 2, 4, 7]]);
        let out = repair(RULE, &stack, &f).unwrap();
        let row: Vec<Px> = (0..8)
            .map(|x| out.frame.pixels.get(Point::new(x, 0)).unwrap())
            .collect();
        assert_eq!(row, vec![1, 1, 3, 3, 2, 2, 0, 0]);
        assert_eq!(out.changed, 4);
        assert_eq!(out.actions.len(), 3);
        assert!(decompose_frame(RULE, &stack, &out.frame).issues.is_empty());
        assert!(repair(RULE, &stack, &out.frame).is_none());
    }

    #[test]
    fn decompose_builds_simple_mode_layers_with_effective_colors() {
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let mut p = Project::new(
            "t",
            "c64",
            "hw-composite",
            default_palette(mode),
            Size::new(24, 21),
            0,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(LayerStack::new([hires(2), LayerKind::C64Multicolor]));
        s.own_colors.insert(5, HwColor(14));
        s.own_colors.insert(2, HwColor(10));
        s.animations[0].frames[0].pixels.set(Point::new(0, 0), 5);
        let sprite = p.sheets[0].sprites[0].clone();
        let layers = decompose(
            mode,
            &p,
            &sprite,
            &sprite.animations[0].frames[0],
            Location::default(),
        )
        .unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].mode.id, "hw-hires");
        assert_eq!(layers[0].palette.entries, vec![HwColor(0), HwColor(14)]);
        assert_eq!(layers[1].mode.id, "hw-multicolor");
        assert_eq!(
            layers[1].palette.entries,
            vec![HwColor(0), HwColor(11), HwColor(10), HwColor(12)]
        );
        // Frame invalide : diagnostics.
        let mut bad = sprite.animations[0].frames[0].clone();
        bad.pixels.set(Point::new(4, 0), 1);
        assert!(decompose(mode, &p, &sprite, &bad, Location::default()).is_err());
        // Mode simple : pas de composition.
        let (_, simple) = find_mode("c64", "hw-hires").unwrap();
        assert!(decompose(simple, &p, &sprite, &bad, Location::default()).is_err());
    }

    #[test]
    fn channels_count_layers() {
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let (_, simple) = find_mode("c64", "hw-multicolor").unwrap();
        let mut s = Sprite::new("s", Size::new(24, 21), 0).unwrap();
        assert_eq!(channels(mode, &s), 1);
        s.layers = Some(LayerStack::new([
            hires(1),
            LayerKind::C64Multicolor,
            hires(2),
        ]));
        assert_eq!(channels(mode, &s), 3);
        assert_eq!(channels(simple, &s), 1);
    }

    const TMS: CompositionRule = CompositionRule::PriorityOverlay {
        max_sprites: 32,
        per_line: 4,
    };

    fn plan(slot: u8) -> LayerKind {
        LayerKind::TmsPlane { slot }
    }

    fn tms_frame(rows: &[&[Px]]) -> Frame {
        let mut f = Frame::new(Size::new(16, 16), 0).unwrap();
        for (y, row) in rows.iter().enumerate() {
            for (x, &v) in row.iter().enumerate() {
                f.pixels.set(Point::new(x as i32, y as i32), v);
            }
        }
        f
    }

    #[test]
    fn tms_planes_split_the_image_without_hidden_pixels() {
        // Pile réordonnée : le rang (priorité) ne change pas le sens des index.
        let stack = LayerStack::new([plan(3), plan(1), plan(2)]);
        let f = tms_frame(&[&[1, 2, 3, 0, 3], &[0, 0, 2]]);
        let d = decompose_frame(TMS, &stack, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(d.layers.len(), 3);
        assert!(d.layers.iter().all(|l| l.displayed));
        let bits = |l: usize| -> Vec<Px> {
            (0..5)
                .map(|x| d.layers[l].frame.pixels.get(Point::new(x, 0)).unwrap())
                .collect()
        };
        assert_eq!(bits(0), vec![0, 0, 1, 0, 1]); // plan 3
        assert_eq!(bits(1), vec![1, 0, 0, 0, 0]); // plan 1
        assert_eq!(bits(2), vec![0, 1, 0, 0, 0]); // plan 2
        assert_eq!(d.layers[0].frame.size(), Size::new(16, 16));
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
        // Masquer une couche ne montre rien d'autre à sa place.
        let shown = hardware_indices(&d, &f, |r| r != 1);
        assert_eq!(shown.get(Point::new(0, 0)), Some(0));
        assert_eq!(shown.get(Point::new(1, 0)), Some(2));
    }

    #[test]
    fn tms_fifth_plane_is_never_displayed() {
        let stack = LayerStack::new([plan(1), plan(2), plan(3), plan(4), plan(5)]);
        let loc = Location::default();
        // Pile de 5 plans : avertissement, pas d'erreur.
        let sd = stack_diagnostics(TMS, &stack, loc);
        assert_eq!(sd.len(), 1);
        assert_eq!(sd[0].code, "compose.tms-per-line");
        assert_eq!(sd[0].severity, Severity::Warning);
        // Plan 5 vide : rien n'est perdu.
        let ok = tms_frame(&[&[1, 2, 3, 4]]);
        let d = decompose_frame(TMS, &stack, &ok);
        assert!(d.issues.is_empty());
        assert!(!d.layers[4].displayed);
        // Pixels du plan 5 : perdus (erreur localisée par ligne).
        let bad = tms_frame(&[&[1, 5, 5], &[], &[5]]);
        let d = decompose_frame(TMS, &stack, &bad);
        assert_eq!(
            codes(&d),
            vec!["compose.tms-line-limit"; 3],
            "{:?}",
            d.issues
        );
        assert_eq!(
            d.issues[0].problem,
            ComposeProblem::LineLimit { index: 5, rank: 4 }
        );
        let shown = hardware_indices(&d, &bad, |_| true);
        assert_eq!(shown.get(Point::new(1, 0)), Some(0));
        let diags = issue_diagnostics(&d.issues, loc);
        assert_eq!(diags.len(), 2, "une erreur par ligne");
        assert_eq!(diags[0].location.region, Some(Rect::new(1, 0, 2, 1)));
        // Le même plan monté parmi les 4 premiers : affiché.
        let front = LayerStack::new([plan(5), plan(1), plan(2), plan(3), plan(4)]);
        assert!(decompose_frame(TMS, &front, &bad).issues.is_empty());
        // Réparation : pixels perdus rendus transparents.
        let out = repair(TMS, &stack, &bad).unwrap();
        assert_eq!(out.changed, 3);
        assert!(decompose_frame(TMS, &stack, &out.frame).issues.is_empty());
    }

    #[test]
    fn tms_stack_rules() {
        let loc = Location::default();
        assert!(stack_diagnostics(TMS, &LayerStack::new([plan(1), plan(32)]), loc).is_empty());
        let zero = stack_diagnostics(TMS, &LayerStack::new([plan(0)]), loc);
        assert_eq!(zero.len(), 1);
        assert_eq!(zero[0].code, "compose.stack");
        let big = stack_diagnostics(TMS, &LayerStack::new([plan(33)]), loc);
        assert_eq!(big[0].code, "compose.stack");
        // Couche C64 dans un mode TMS9918A, et inversement : refusées.
        let foreign = stack_diagnostics(TMS, &LayerStack::new([hires(1)]), loc);
        assert!(foreign.iter().any(|d| d.code == "compose.stack"));
        let foreign = stack_diagnostics(RULE, &LayerStack::new([plan(1)]), loc);
        assert!(foreign.iter().any(|d| d.code == "compose.stack"));
        // 33 plans : trop de sprites matériels.
        let many = LayerStack::new((1..=33).map(plan));
        assert!(
            stack_diagnostics(TMS, &many, loc)
                .iter()
                .any(|d| d.code == "compose.stack" && d.severity == Severity::Error)
        );
        // Pas de peinture par paires.
        let before = tms_frame(&[]);
        let mut after = tms_frame(&[&[1]]);
        assert_eq!(
            snap_pairs(TMS, &LayerStack::new([plan(1)]), &before, &mut after),
            0
        );
    }

    #[test]
    fn tms_index_without_plane_is_reported_and_set_layers_erases_it() {
        let stack = LayerStack::new([plan(1), plan(2)]);
        let f = tms_frame(&[&[1, 2, 7, 32]]);
        let d = decompose_frame(TMS, &stack, &f);
        assert_eq!(codes(&d), vec!["compose.no-layer", "compose.no-layer"]);
        let mut s = Sprite::new("s", Size::new(16, 16), 0).unwrap();
        s.animations[0].frames[0] = f;
        // Index 7 et 32 sans plan, index 2 retiré : trois pixels effacés.
        assert_eq!(set_layers(TMS, &mut s, LayerStack::new([plan(1)])), 3);
        // Pile par défaut (plan 1) : enregistrée comme sprite simple.
        assert_eq!(s.layers, None);
        assert_eq!(
            set_layers(TMS, &mut s, LayerStack::new([plan(2), plan(1)])),
            0
        );
        assert!(s.layers.is_some());
        assert_eq!(
            channels(find_mode("msx1", "hw-composite").unwrap().1, &s),
            2
        );
    }

    #[test]
    fn tms_decompose_builds_msx1_planes_with_attribute_colours() {
        for machine in ["msx1", "ti99"] {
            let (_, mode) = find_mode(machine, "hw-composite").unwrap();
            let mut p = Project::new(
                "t",
                machine,
                "hw-composite",
                default_palette(mode),
                Size::new(8, 8),
                0,
            )
            .unwrap();
            let s = &mut p.sheets[0].sprites[0];
            s.layers = Some(LayerStack::new([plan(2), plan(1)]));
            s.own_colors.insert(2, HwColor(13));
            s.animations[0].frames[0].pixels.set(Point::new(7, 7), 2);
            let sprite = p.sheets[0].sprites[0].clone();
            let layers = decompose(
                mode,
                &p,
                &sprite,
                &sprite.animations[0].frames[0],
                Location::default(),
            )
            .unwrap();
            assert_eq!(layers.len(), 2);
            assert!(layers.iter().all(|l| l.mode.id == "hw-sprite"));
            assert_eq!(layers[0].palette.entries, vec![HwColor(0), HwColor(13)]);
            assert_eq!(layers[1].palette.entries, vec![HwColor(0), HwColor(15)]);
            assert_eq!(layers[0].frame.pixels.get(Point::new(7, 7)), Some(1));
            assert_eq!(layers[1].frame.pixels.get(Point::new(7, 7)), Some(0));
        }
    }

    #[test]
    fn manual_figure_vector_tms() {
        // Vecteur de la figure « plans superposés » du manuel utilisateur
        // (`docs/user-manual/figures/tms-plans.tex`) : trois plans, image
        // valide, chaque pixel dans un seul plan.
        let stack = LayerStack::new([plan(1), plan(2), plan(3)]);
        let f = tms_frame(&[
            &[0, 0, 1, 1, 1, 1, 0, 0],
            &[0, 1, 2, 2, 2, 2, 1, 0],
            &[1, 2, 3, 2, 2, 3, 2, 1],
            &[1, 2, 2, 2, 2, 2, 2, 1],
            &[1, 2, 3, 3, 3, 3, 2, 1],
            &[0, 1, 2, 2, 2, 2, 1, 0],
            &[0, 0, 1, 1, 1, 1, 0, 0],
        ]);
        let d = decompose_frame(TMS, &stack, &f);
        assert!(d.issues.is_empty());
        let count = |l: usize| {
            d.layers[l]
                .frame
                .pixels
                .data()
                .iter()
                .filter(|&&v| v == 1)
                .count()
        };
        assert_eq!((count(0), count(1), count(2)), (18, 20, 6));
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
    }

    const V9938: CompositionRule = CompositionRule::V9938Planes {
        per_line: 8,
        max_or: 4,
    };

    fn m2(slot: u8, combine: V9938Combine) -> LayerKind {
        LayerKind::V9938Plane { slot, combine }
    }

    fn or_codes(codes: &[u8]) -> LayerStack {
        LayerStack::new(
            codes
                .iter()
                .enumerate()
                .map(|(i, &c)| m2(i as u8 + 1, V9938Combine::OrCode(c))),
        )
    }

    fn uniform(n: u8, combine: V9938Combine) -> LayerStack {
        LayerStack::new((1..=n).map(|slot| m2(slot, combine)))
    }

    fn row(d: &Decomposition, layer: usize, y: i32, w: i32) -> Vec<Px> {
        (0..w)
            .map(|x| d.layers[layer].frame.pixels.get(Point::new(x, y)).unwrap())
            .collect()
    }

    #[test]
    fn or_combinations_are_exhaustive_and_ordered() {
        let table = or_combinations();
        let sizes: Vec<usize> = table.iter().map(Vec::len).collect();
        assert_eq!(sizes, vec![1, 15, 105, 455, 1365]);
        assert_eq!(table[2][0].0, vec![1, 2]);
        assert_eq!(table[2][1].0, vec![1, 3]);
        assert_eq!(table[4].last().unwrap().0, vec![12, 13, 14, 15]);
        assert_eq!(or_closure(&[]), 1);
        assert_eq!(or_closure(&[3, 12]), 1 | 1 << 3 | 1 << 12 | 1 << 15);
    }

    #[test]
    fn v9938_or_1_2_4_8_represents_every_code() {
        let stack = v9938_or_stack();
        let f = tms_frame(&[&(0..16).collect::<Vec<Px>>()]);
        let d = decompose_frame(V9938, &stack, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        // Plan de code 2 : pixels dont le bit 1 est à 1, valeur = code.
        assert_eq!(
            row(&d, 1, 0, 16),
            (0..16)
                .map(|v| if v & 2 != 0 { 2 } else { 0 })
                .collect::<Vec<_>>()
        );
        // CC : plan de base à 0, suivants à 1, codes fixes sur chaque ligne.
        assert_eq!(d.layers[0].line_attrs[0], 1);
        assert_eq!(d.layers[3].line_attrs[5], V9938_CC | 8);
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
        for v in 1..16 {
            assert!(paintable(V9938, &stack, v));
        }
        assert!(!paintable(V9938, &stack, 16));
    }

    #[test]
    fn v9938_fixed_codes_report_codes_that_are_not_an_or() {
        let stack = or_codes(&[1, 2]);
        let f = tms_frame(&[&[1, 2, 3, 4, 5]]);
        let d = decompose_frame(V9938, &stack, &f);
        assert_eq!(codes(&d), vec!["compose.v9938-or-code"; 2]);
        assert_eq!(
            d.issues[0].problem,
            ComposeProblem::OrCode { index: 4, shown: 0 }
        );
        assert_eq!(
            d.issues[1].problem,
            ComposeProblem::OrCode { index: 5, shown: 1 }
        );
        let shown = hardware_indices(&d, &f, |_| true);
        assert_eq!(shown.get(Point::new(4, 0)), Some(1));
        assert!(paintable(V9938, &stack, 3));
        assert!(!paintable(V9938, &stack, 4));
        let out = repair(V9938, &stack, &f).unwrap();
        assert_eq!(out.changed, 2);
        assert!(decompose_frame(V9938, &stack, &out.frame).issues.is_empty());
    }

    #[test]
    fn v9938_overlay_gives_one_colour_per_plane_and_line() {
        let stack = uniform(2, V9938Combine::Overlay);
        // Ligne 0 : codes 9 et 3 → plan 0 = 3, plan 1 = 9 (codes croissants).
        // Ligne 1 : trois couleurs pour deux plans, la moins employée (7,
        // puis à égalité le plus grand code) est perdue.
        let f = tms_frame(&[&[9, 3, 3, 9], &[5, 5, 6, 6, 7]]);
        let d = decompose_frame(V9938, &stack, &f);
        assert_eq!(row(&d, 0, 0, 4), vec![0, 3, 3, 0]);
        assert_eq!(row(&d, 1, 0, 4), vec![9, 0, 0, 9]);
        assert_eq!(d.layers[0].line_attrs[..2], [3, 5]);
        assert_eq!(d.layers[1].line_attrs[..2], [9, 6]);
        assert_eq!(codes(&d), vec!["compose.v9938-line-colours"]);
        assert_eq!(
            d.issues[0].problem,
            ComposeProblem::LineColours {
                index: 7,
                colours: 3,
                planes: 2
            }
        );
        assert_eq!(d.issues[0].region, Rect::new(4, 1, 1, 1));
        let shown = hardware_indices(&d, &f, |_| true);
        assert_eq!(shown.get(Point::new(4, 1)), Some(0));
        assert_eq!(shown.get(Point::new(0, 0)), Some(9));
        // Superposition : CC à 0 partout ; masquer un plan n'en montre pas un
        // autre à sa place (les pixels ne se recouvrent pas).
        assert!(
            d.layers
                .iter()
                .all(|l| l.line_attrs.iter().all(|a| a & V9938_CC == 0))
        );
        let hidden = hardware_indices(&d, &f, |r| r != 0);
        assert_eq!(hidden.get(Point::new(1, 0)), Some(0));
        assert_eq!(hidden.get(Point::new(0, 0)), Some(9));
    }

    #[test]
    fn v9938_free_codes_are_searched_per_line() {
        let stack = uniform(2, V9938Combine::OrFree);
        let f = tms_frame(&[
            &[5, 7, 2],   // codes 2 et 5 (OU : 7)
            &[3, 12, 15], // codes 3 et 12
            &[1, 2, 4],   // impossible avec deux codes
            &[],          // ligne vide : codes 0
            &[6],         // un seul code
        ]);
        let d = decompose_frame(V9938, &stack, &f);
        let attrs = |r: usize| d.layers[r].line_attrs[..5].to_vec();
        assert_eq!(attrs(0)[..2], [2, 3]);
        assert_eq!(attrs(1)[..2], [V9938_CC | 5, V9938_CC | 12]);
        assert_eq!(attrs(0)[3..], [0, 6]);
        assert_eq!(attrs(1)[3..], [V9938_CC, V9938_CC]);
        // Ligne 2 : au mieux, codes (1, 2) — deux pixels sur trois.
        assert_eq!(attrs(0)[2], 1);
        assert_eq!(codes(&d), vec!["compose.v9938-or-line"]);
        assert_eq!(
            d.issues[0].problem,
            ComposeProblem::OrLine {
                index: 4,
                shown: 0,
                colours: 3,
                planes: 2
            }
        );
        let shown = hardware_indices(&d, &f, |_| true);
        for (x, y, v) in [(0, 0, 5), (1, 0, 7), (2, 0, 2), (2, 1, 15), (0, 4, 6)] {
            assert_eq!(shown.get(Point::new(x, y)), Some(v), "({x}, {y})");
        }
        // Trois plans : la ligne 2 devient représentable.
        let three = uniform(3, V9938Combine::OrFree);
        assert!(decompose_frame(V9938, &three, &f).issues.is_empty());
    }

    #[test]
    fn v9938_cc_planes_show_where_the_base_pattern_is_empty() {
        // Plan de base (code 1) vide sur la ligne 0 : les plans à CC = 1
        // restent affichés (règle d'openMSX : le plan de base couvre la ligne).
        let stack = or_codes(&[1, 2, 4]);
        let f = tms_frame(&[&[2, 6, 4], &[1, 3, 7]]);
        let d = decompose_frame(V9938, &stack, &f);
        assert!(d.issues.is_empty());
        assert_eq!(row(&d, 0, 0, 3), vec![0, 0, 0]);
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
        // Plan de base masqué dans l'éditeur : il garde sa place, les plans à
        // CC = 1 restent affichés (sans son code).
        let hidden = hardware_indices(&d, &f, |r| r != 0);
        assert_eq!(hidden.get(Point::new(1, 1)), Some(2));
        assert_eq!(hidden.get(Point::new(2, 1)), Some(6));
        assert_eq!(hidden.get(Point::new(0, 1)), Some(0));
    }

    #[test]
    fn v9938_leading_cc_planes_are_not_displayed() {
        // Plans à CC = 1 sans plan à CC = 0 avant eux sur la ligne : non
        // affichés (openMSX, `drawMode2`).
        let lp = |rank: usize, code: u8, cc: bool| LayerPixels {
            rank,
            kind: m2(rank as u8 + 1, V9938Combine::OrFree),
            frame: Frame::from_parts(
                Raster::from_fn(Size::new(8, 1), |_| Px::from(code)).unwrap(),
                None,
            )
            .unwrap(),
            displayed: true,
            line_attrs: vec![if cc { V9938_CC | code } else { code }],
            origin: Point::new(0, 0),
        };
        let f = Frame::new(Size::new(8, 1), 0).unwrap();
        let only_cc = Decomposition {
            layers: vec![lp(0, 2, true), lp(1, 4, true)],
            issues: Vec::new(),
            next: None,
        };
        assert_eq!(
            hardware_indices(&only_cc, &f, |_| true).get(Point::new(0, 0)),
            Some(0)
        );
        let base_after = Decomposition {
            layers: vec![lp(0, 2, true), lp(1, 4, false), lp(2, 8, true)],
            issues: Vec::new(),
            next: None,
        };
        // Le plan 0 (CC = 1, avant tout plan à CC = 0) est ignoré ; le plan 1
        // s'affiche, combiné avec le plan 2.
        assert_eq!(
            hardware_indices(&base_after, &f, |_| true).get(Point::new(0, 0)),
            Some(12)
        );
    }

    #[test]
    fn v9938_stack_rules() {
        let loc = Location::default();
        assert!(stack_diagnostics(V9938, &v9938_or_stack(), loc).is_empty());
        assert!(stack_diagnostics(V9938, &uniform(8, V9938Combine::Overlay), loc).is_empty());
        let errors = |s: &LayerStack| {
            stack_diagnostics(V9938, s, loc)
                .iter()
                .filter(|d| d.code == "compose.stack" && d.severity == Severity::Error)
                .count()
        };
        assert_eq!(errors(&uniform(9, V9938Combine::Overlay)), 2); // 9 plans, rang 9
        assert_eq!(errors(&uniform(5, V9938Combine::OrFree)), 1); // 5 plans en OU
        assert_eq!(errors(&or_codes(&[1, 0])), 1);
        assert_eq!(errors(&or_codes(&[1, 16])), 1);
        let mixed = LayerStack::new([m2(1, V9938Combine::OrCode(1)), m2(2, V9938Combine::OrFree)]);
        assert_eq!(errors(&mixed), 1);
        let dup = LayerStack::new([m2(1, V9938Combine::Overlay), m2(1, V9938Combine::Overlay)]);
        assert_eq!(errors(&dup), 1);
        assert!(errors(&LayerStack::new([plan(1)])) > 0);
        assert!(
            stack_diagnostics(TMS, &v9938_or_stack(), loc)
                .iter()
                .any(|d| d.code == "compose.stack")
        );
        // Aucune peinture par paires ; aucun pixel effacé par `set_layers`.
        let mut s = Sprite::new("s", Size::new(16, 16), 0).unwrap();
        s.animations[0].frames[0].pixels.set(Point::new(0, 0), 9);
        assert_eq!(set_layers(V9938, &mut s, or_codes(&[1, 2])), 0);
        assert!(s.layers.is_some());
        assert_eq!(set_layers(V9938, &mut s, default_stack(V9938)), 0);
        assert_eq!(s.layers, None);
        assert_eq!(
            s.animations[0].frames[0].pixels.get(Point::new(0, 0)),
            Some(9)
        );
        let before = tms_frame(&[]);
        let mut after = tms_frame(&[&[1]]);
        assert_eq!(snap_pairs(V9938, &v9938_or_stack(), &before, &mut after), 0);
    }

    #[test]
    fn v9938_decompose_builds_mode_2_planes_with_cc_bits() {
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            let (_, mode) = find_mode(machine, "hw-composite").unwrap();
            let mut p = Project::new(
                "t",
                machine,
                "hw-composite",
                default_palette(mode),
                Size::new(16, 16),
                0,
            )
            .unwrap();
            let s = &mut p.sheets[0].sprites[0];
            s.layers = Some(or_codes(&[1, 2, 4]));
            s.animations[0].frames[0].pixels.set(Point::new(3, 2), 7);
            let sprite = p.sheets[0].sprites[0].clone();
            let layers = decompose(
                mode,
                &p,
                &sprite,
                &sprite.animations[0].frames[0],
                Location::default(),
            )
            .unwrap();
            assert_eq!(layers.len(), 3);
            assert!(layers.iter().all(|l| l.mode.id == "hw-sprite-m2"));
            assert_eq!(layers[0].palette.entries.len(), 16);
            assert_eq!(layers[2].line_attrs[2], V9938_CC | 4);
            assert_eq!(layers[0].line_attrs[2], 1);
            for (i, l) in layers.iter().enumerate() {
                assert_eq!(l.frame.pixels.get(Point::new(3, 2)), Some(1 << i));
            }
            assert_eq!(channels(mode, &sprite), 3);
            // Code 8 non représentable avec 1, 2, 4 : export refusé.
            let mut bad = sprite.animations[0].frames[0].clone();
            bad.pixels.set(Point::new(0, 0), 8);
            assert!(decompose(mode, &p, &sprite, &bad, Location::default()).is_err());
        }
    }

    /// Vecteur de la figure « OU des plans » du manuel utilisateur
    /// (`docs/user-manual/figures/v9938-or.tex`) : trois plans de codes 1, 2
    /// et 4, chaque pixel est le OU des plans qui l'ont.
    #[test]
    fn manual_figure_vector_v9938() {
        let f = tms_frame(&[
            &[0, 1, 3, 3, 3, 3, 1, 0],
            &[1, 3, 7, 6, 6, 7, 3, 1],
            &[2, 6, 4, 4, 4, 4, 6, 2],
            &[0, 2, 6, 5, 5, 6, 2, 0],
        ]);
        let stack = or_codes(&[1, 2, 4]);
        let d = decompose_frame(V9938, &stack, &f);
        assert!(d.issues.is_empty());
        let bits = |l: usize| -> Vec<Vec<u8>> {
            (0..4)
                .map(|y| row(&d, l, y, 8).iter().map(|&v| u8::from(v != 0)).collect())
                .collect()
        };
        assert_eq!(
            bits(0),
            vec![
                vec![0, 1, 1, 1, 1, 1, 1, 0],
                vec![1, 1, 1, 0, 0, 1, 1, 1],
                vec![0, 0, 0, 0, 0, 0, 0, 0],
                vec![0, 0, 0, 1, 1, 0, 0, 0],
            ]
        );
        assert_eq!(
            bits(1),
            vec![
                vec![0, 0, 1, 1, 1, 1, 0, 0],
                vec![0, 1, 1, 1, 1, 1, 1, 0],
                vec![1, 1, 0, 0, 0, 0, 1, 1],
                vec![0, 1, 1, 0, 0, 1, 1, 0],
            ]
        );
        assert_eq!(
            bits(2),
            vec![
                vec![0, 0, 0, 0, 0, 0, 0, 0],
                vec![0, 0, 1, 1, 1, 1, 0, 0],
                vec![0, 1, 1, 1, 1, 1, 1, 0],
                vec![0, 0, 1, 1, 1, 1, 0, 0],
            ]
        );
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
    }

    const NEXT4: CompositionRule = CompositionRule::NextRelative {
        four_bit: true,
        max_sprites: 128,
    };
    const NEXT8: CompositionRule = CompositionRule::NextRelative {
        four_bit: false,
        max_sprites: 128,
    };

    /// Frame `w`×`h` transparente (index `t`) avec les pixels donnés.
    fn next_frame(w: u32, h: u32, t: Px, pixels: &[(i32, i32, Px)]) -> Frame {
        let mut f = Frame::new(Size::new(w, h), t).unwrap();
        for &(x, y, v) in pixels {
            f.pixels.set(Point::new(x, y), v);
        }
        f
    }

    #[test]
    fn next_default_stack_is_the_full_grid() {
        let mut s = Sprite::new("s", Size::new(48, 32), 3).unwrap();
        let stack = effective_stack(NEXT4, &s).into_owned();
        assert_eq!(stack, next_grid(Size::new(48, 32), false));
        assert_eq!(stack.len(), 6);
        assert_eq!(default_stack(NEXT4), next_grid(Size::new(16, 16), false));
        // Grille complète : enregistrée comme `None` ; aucun pixel effacé.
        s.animations[0].frames[0].pixels.set(Point::new(40, 20), 37);
        assert_eq!(set_layers(NEXT4, &mut s, stack.clone()), 0);
        assert_eq!(s.layers, None);
        let unified = next_grid(Size::new(48, 32), true);
        assert!(next_unified(&unified));
        assert_eq!(set_layers(NEXT4, &mut s, unified), 0);
        assert!(s.layers.is_some());
        let (_, mode) = find_mode("spectrum-next", "hw-composite-4bit").unwrap();
        assert_eq!(channels(mode, &s), 6);
        let rows = channels_per_row(mode, &s);
        assert_eq!(rows.len(), 32);
        assert!(rows.iter().all(|&n| n == 3));
        assert_eq!(next_tile_rank(&stack, Point::new(47, 31)), Some(5));
        assert_eq!(next_tile_rank(&stack, Point::new(48, 0)), None);
    }

    #[test]
    fn next_four_bit_tiles_use_their_palette_slice() {
        // 32×32, offsets 0, 1, 2, 3 : chaque tuile peint dans sa tranche.
        let stack = next_stack(&[(0, 0, 0), (1, 0, 1), (0, 1, 2), (1, 1, 3)], false);
        let f = next_frame(
            32,
            32,
            3,
            &[
                (0, 0, 1),
                (15, 15, 15),
                (16, 0, 16),
                (31, 15, 31),
                (0, 16, 34),
                (16, 16, 63),
            ],
        );
        let d = decompose_frame(NEXT4, &stack, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(d.next, Some(NextFormat::Bits4));
        assert_eq!(d.layers.len(), 4);
        // Quartets : index mod 16 ; transparent 3.
        assert_eq!(d.layers[1].frame.pixels.get(Point::new(0, 0)), Some(0));
        assert_eq!(d.layers[1].frame.pixels.get(Point::new(15, 15)), Some(15));
        assert_eq!(d.layers[3].frame.pixels.get(Point::new(0, 0)), Some(15));
        assert_eq!(d.layers[3].frame.pixels.get(Point::new(1, 1)), Some(3));
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
        // Tuile masquée : transparente (3), les autres inchangées.
        let hidden = hardware_indices(&d, &f, |r| r != 1);
        assert_eq!(hidden.get(Point::new(16, 0)), Some(3));
        assert_eq!(hidden.get(Point::new(0, 0)), Some(1));
        assert!(paintable(NEXT4, &stack, 3));
        assert!(!paintable(NEXT4, &stack, 19));
        assert!(paintable(NEXT4, &stack, 255));
        assert!(!paintable(NEXT4, &stack, 256));
        assert!(paintable(NEXT8, &stack, 0xE3));
    }

    #[test]
    fn next_four_bit_problems_are_located_and_repaired() {
        let stack = next_stack(&[(0, 0, 0), (1, 0, 2)], false);
        // (16, 0) : index 5 dans la tuile d'offset 2 (tranche 32–47) ;
        // (1, 0) : index 19, quartet 3 ; tuile (0, 1) absente : pixel perdu.
        let f = next_frame(
            32,
            32,
            3,
            &[(16, 0, 5), (17, 0, 40), (1, 0, 19), (4, 20, 7)],
        );
        let d = decompose_frame(NEXT4, &stack, &f);
        assert_eq!(
            codes(&d),
            vec![
                "compose.next-nibble",
                "compose.next-slice",
                "compose.next-no-tile"
            ]
        );
        assert_eq!(
            d.issues[1].problem,
            ComposeProblem::NextSlice {
                index: 5,
                offset: 2,
                col: 1,
                row: 0
            }
        );
        let shown = hardware_indices(&d, &f, |_| true);
        assert_eq!(shown.get(Point::new(16, 0)), Some(37));
        assert_eq!(shown.get(Point::new(1, 0)), Some(3));
        assert_eq!(shown.get(Point::new(4, 20)), Some(3));
        let diags = issue_diagnostics(&d.issues, Location::default());
        assert_eq!(diags.len(), 3);
        assert!(
            diags.iter().any(|d| d.message.contains("entrées 32 à 47")),
            "{diags:?}"
        );
        let out = repair(NEXT4, &stack, &f).unwrap();
        assert_eq!(out.changed, 3);
        assert_eq!(out.actions.len(), 2);
        assert!(decompose_frame(NEXT4, &stack, &out.frame).issues.is_empty());
        // Offsets déduits des pixels : la tuile (1, 0) passe à la tranche 0
        // (index 5) ou 2 (index 40) : égalité, la plus basse.
        let mut s = Sprite::new("s", Size::new(32, 32), 3).unwrap();
        s.animations[0].frames[0] = f.clone();
        let deduced = next_deduce_offsets(NEXT4, &stack, &s);
        assert_eq!(next_tiles(&deduced), vec![(0, 0, 1), (1, 0, 0)]);
        assert_eq!(next_deduce_offsets(NEXT8, &stack, &s), stack);
    }

    #[test]
    fn next_eight_bit_tiles_keep_the_raw_index() {
        let stack = next_grid(Size::new(32, 16), false);
        let f = next_frame(32, 16, 0xE3, &[(0, 0, 0), (16, 0, 0x1C), (31, 15, 255)]);
        let d = decompose_frame(NEXT8, &stack, &f);
        assert!(d.issues.is_empty());
        assert_eq!(d.layers[0].frame.pixels.get(Point::new(1, 1)), Some(0xE3));
        assert_eq!(d.layers[1].frame.pixels.get(Point::new(0, 0)), Some(0x1C));
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
        // En 8 bits, l'offset reste 0.
        let bad = next_stack(&[(0, 0, 1)], false);
        let sd = stack_diagnostics(NEXT8, &bad, Location::default());
        assert_eq!(sd.len(), 1);
        assert!(stack_diagnostics(NEXT4, &bad, Location::default()).is_empty());
    }

    #[test]
    fn next_stack_rules() {
        let loc = Location::default();
        let errors = |rule, s: &LayerStack| {
            stack_diagnostics(rule, s, loc)
                .iter()
                .filter(|d| d.code == "compose.stack" && d.severity == Severity::Error)
                .count()
        };
        assert_eq!(errors(NEXT4, &next_grid(Size::new(128, 128), true)), 0);
        // Relatif en tête, deux ancres, tuile en double, offset 16.
        let no_anchor = LayerStack::new([LayerKind::NextRelative {
            col: 0,
            row: 0,
            palette_offset: 0,
        }]);
        assert_eq!(errors(NEXT4, &no_anchor), 1);
        assert_eq!(errors(NEXT4, &parse_stack("a0.0,a1.0").unwrap()), 1);
        assert_eq!(errors(NEXT4, &parse_stack("a0.0,r0.0").unwrap()), 1);
        assert_eq!(errors(NEXT4, &parse_stack("a0.0,r1.0/16").unwrap()), 1);
        // Décalage de 144 pixels (colonne 9) : hors de −128…127 ; −128 admis.
        assert_eq!(errors(NEXT4, &parse_stack("a0.0,r9.0").unwrap()), 1);
        assert_eq!(errors(NEXT4, &parse_stack("a8.0,r0.0").unwrap()), 0);
        assert_eq!(errors(NEXT4, &parse_stack("a0.8,r0.0").unwrap()), 0);
        assert_eq!(errors(NEXT4, &parse_stack("a0.0,r0.8").unwrap()), 1);
        // Couches étrangères refusées dans les deux sens.
        assert!(errors(NEXT4, &LayerStack::new([plan(1)])) > 0);
        assert!(errors(TMS, &next_grid(Size::new(16, 16), false)) > 0);
        // 129 tuiles : trop de sprites.
        let many: Vec<(u8, u8, u8)> = (0..129u32)
            .map(|i| ((i % 9) as u8, (i / 9) as u8, 0))
            .collect();
        assert!(errors(NEXT4, &next_stack(&many, false)) > 0);
        // Tuile hors de l'image.
        let td = tile_diagnostics(
            NEXT4,
            &next_grid(Size::new(48, 32), false),
            Size::new(32, 32),
            loc,
        );
        assert_eq!(td.len(), 2);
        assert!(
            tile_diagnostics(TMS, &LayerStack::new([plan(1)]), Size::new(1, 1), loc).is_empty()
        );
        // Pas de peinture par paires.
        let before = next_frame(16, 16, 3, &[]);
        let mut after = next_frame(16, 16, 3, &[(0, 0, 1)]);
        assert_eq!(
            snap_pairs(NEXT4, &default_stack(NEXT4), &before, &mut after),
            0
        );
    }

    #[test]
    fn next_empty_tiles_can_be_omitted() {
        // 48×32 : seules les tuiles (1, 0) et (2, 1) ont des pixels.
        let mut s = Sprite::new("s", Size::new(48, 32), 0xE3).unwrap();
        s.animations[0].frames[0].pixels.set(Point::new(20, 3), 9);
        s.animations[0].duplicate_frame(0).unwrap();
        s.animations[0].frames[1].pixels.set(Point::new(40, 30), 9);
        let grid = next_grid(Size::new(48, 32), true);
        let kept = next_omit_empty(NEXT8, &grid, &s);
        assert_eq!(next_tiles(&kept), vec![(1, 0, 0), (2, 1, 0)]);
        assert_eq!(
            kept.layers[0].kind,
            LayerKind::NextAnchor {
                col: 1,
                row: 0,
                palette_offset: 0,
                unified: true
            }
        );
        // Relatif (2, 1) à (+16, +16) de l'ancre : admis ; image valide.
        assert!(stack_diagnostics(NEXT8, &kept, Location::default()).is_empty());
        for f in &s.animations[0].frames {
            assert!(decompose_frame(NEXT8, &kept, f).issues.is_empty());
        }
        // Un pixel peint ensuite dans une case omise est signalé.
        let f = next_frame(48, 32, 0xE3, &[(0, 0, 1)]);
        assert_eq!(
            codes(&decompose_frame(NEXT8, &kept, &f)),
            vec!["compose.next-no-tile"]
        );
        // Sprite vide : la première tuile est gardée.
        let empty = Sprite::new("e", Size::new(32, 32), 0xE3).unwrap();
        assert_eq!(next_omit_empty(NEXT8, &grid, &empty).len(), 1);
    }

    #[test]
    fn next_decompose_builds_tiles_with_slices_and_offsets() {
        let (_, mode) = find_mode("spectrum-next", "hw-composite-4bit").unwrap();
        let mut p = Project::new(
            "t",
            "spectrum-next",
            "hw-composite-4bit",
            default_palette(mode),
            Size::new(32, 16),
            3,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(next_stack(&[(1, 0, 2), (0, 0, 0)], false));
        s.animations[0].frames[0].pixels.set(Point::new(17, 1), 33);
        let sprite = p.sheets[0].sprites[0].clone();
        let layers = decompose(
            mode,
            &p,
            &sprite,
            &sprite.animations[0].frames[0],
            Location::default(),
        )
        .unwrap();
        assert_eq!(layers.len(), 2);
        assert!(layers.iter().all(|l| l.mode.id == "hw-sprite-4bit"));
        assert_eq!(layers[0].offset, Point::new(16, 0));
        assert_eq!(layers[1].offset, Point::new(0, 0));
        assert_eq!(layers[0].palette.entries.len(), 16);
        assert_eq!(layers[0].palette.entries[0], p.palettes[0].entries[32]);
        assert_eq!(layers[0].frame.pixels.get(Point::new(1, 1)), Some(1));
        // Tuile hors de l'image : export refusé.
        let mut q = sprite.clone();
        q.layers = Some(next_stack(&[(0, 0, 0), (2, 0, 0)], false));
        assert!(
            decompose(
                mode,
                &p,
                &q,
                &q.animations[0].frames[0],
                Location::default()
            )
            .is_err()
        );
        let (_, m8) = find_mode("spectrum-next", "hw-composite-8bit").unwrap();
        let mut r = Sprite::new("r", Size::new(16, 16), 0xE3).unwrap();
        r.animations[0].frames[0].pixels.set(Point::new(0, 0), 200);
        let l8 = decompose(m8, &p, &r, &r.animations[0].frames[0], Location::default()).unwrap();
        assert_eq!(l8[0].mode.id, "hw-sprite-8bit");
        assert_eq!(l8[0].palette.entries.len(), 256);
    }

    const CPC1: CompositionRule = CompositionRule::Tiles {
        target: TileTarget::CpcPlus { x_mag: 1 },
    };
    const RP4: CompositionRule = CompositionRule::Tiles {
        target: TileTarget::Rp6502 { bpp: 4 },
    };

    fn tile(col: u8, row: u8) -> LayerKind {
        LayerKind::Tile { col, row }
    }

    #[test]
    fn meta_sprite_default_stack_is_the_full_grid() {
        // CPC Plus : tuiles 16×16 ; 48×32 → 3 × 2 tuiles, ligne par ligne.
        let g = default_stack_for(CPC1, Size::new(48, 32));
        assert_eq!(
            stack_tiles(&g),
            vec![(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)]
        );
        assert_eq!(default_stack(CPC1).layers[0].kind, tile(0, 0));
        // RP6502 : tuiles de 64 au plus, bord réduit au reste.
        let g = tile_grid(RP4, Size::new(132, 64));
        assert_eq!(stack_tiles(&g), vec![(0, 0), (1, 0), (2, 0)]);
        assert_eq!(
            tile_cell(Size::new(64, 64), 2, 0, Size::new(132, 64)),
            Rect::new(128, 0, 4, 64)
        );
        assert_eq!(
            tile_cell(Size::new(64, 64), 3, 0, Size::new(132, 64)).width,
            0
        );
        assert!(CPC1.is_tiled() && RP4.is_tiled());
        assert_eq!(CPC1.tile_size(), Some(Size::new(16, 16)));
        assert_eq!(RP4.tile_size(), Some(Size::new(64, 64)));
        assert_eq!(CPC1.per_line(), None);
        assert_eq!(CPC1.total_sprites(), 16);
        assert_eq!(CPC1.max_index(), 15);
        assert_eq!(RP4.max_index(), 15);
        // set_layers : la grille complète est enregistrée comme `None`.
        let mut s = Sprite::new("s", Size::new(32, 16), 0).unwrap();
        let grid = tile_grid(CPC1, s.size);
        set_layers(CPC1, &mut s, grid);
        assert_eq!(s.layers, None);
        set_layers(CPC1, &mut s, LayerStack::new([tile(1, 0)]));
        assert!(s.layers.is_some());
        assert_eq!(layer_label(tile(1, 0), ""), "Tuile (1, 0)");
    }

    #[test]
    fn meta_sprite_tiles_are_placed_and_omitted_tiles_reported() {
        let mut f = Frame::new(Size::new(32, 32), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 1);
        f.pixels.set(Point::new(17, 3), 15);
        f.pixels.set(Point::new(31, 31), 7);
        let full = tile_grid(CPC1, f.size());
        let d = decompose_frame(CPC1, &full, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(d.layers.len(), 4);
        assert_eq!(d.layers[1].origin, Point::new(16, 0));
        assert_eq!(d.layers[1].frame.pixels.get(Point::new(1, 3)), Some(15));
        assert_eq!(d.layers[3].frame.pixels.get(Point::new(15, 15)), Some(7));
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
        // Tuile masquée dans l'éditeur : ses pixels disparaissent de l'aperçu.
        let hidden = hardware_indices(&d, &f, |r| r != 1);
        assert_eq!(hidden.get(Point::new(17, 3)), Some(0));
        // Tuile (1, 1) omise : son pixel n'est pas affiché.
        let partial = LayerStack::new([tile(0, 0), tile(1, 0), tile(0, 1)]);
        let d = decompose_frame(CPC1, &partial, &f);
        assert_eq!(d.issues.len(), 1);
        assert_eq!(
            d.issues[0].problem,
            ComposeProblem::NoTile {
                index: 7,
                col: 1,
                row: 1
            }
        );
        assert_eq!(d.issues[0].problem.code(), "compose.no-tile");
        let diags = frame_diag(CPC1, &partial, &f);
        assert!(
            diags[0].message.contains("case (1, 1)"),
            "{}",
            diags[0].message
        );
        let fixed = repair(CPC1, &partial, &f).unwrap();
        assert_eq!(fixed.changed, 1);
        assert_eq!(fixed.frame.pixels.get(Point::new(31, 31)), Some(0));
        // Peinture : tout index de la palette de la cible.
        assert!(paintable(CPC1, &partial, 15));
        assert!(!paintable(CPC1, &partial, 16));
        assert!(paintable(RP4, &partial, 15) && !paintable(RP4, &partial, 16));
        assert_eq!(snap_pairs(CPC1, &partial, &f, &mut f.clone()), 0);
    }

    fn frame_diag(rule: CompositionRule, stack: &LayerStack, f: &Frame) -> Vec<Diagnostic> {
        issue_diagnostics(&decompose_frame(rule, stack, f).issues, Location::default())
    }

    #[test]
    fn meta_sprite_stack_rules() {
        let loc = Location::default();
        // CPC Plus : 16 tuiles au plus (16 sprites de l'ASIC).
        let sixteen = tile_grid(CPC1, Size::new(64, 64));
        assert!(stack_diagnostics(CPC1, &sixteen, loc).is_empty());
        let seventeen = tile_grid(CPC1, Size::new(80, 64));
        let d = stack_diagnostics(CPC1, &seventeen, loc);
        assert!(
            d[0].message.starts_with("20 tuiles pour 16 sprites"),
            "{}",
            d[0].message
        );
        // RP6502 : pas de nombre fixe.
        let many = tile_grid(RP4, Size::new(256, 256));
        assert_eq!(many.len(), 16);
        assert!(stack_diagnostics(RP4, &many, loc).is_empty());
        // Tuile en double, tuile d'une autre technique, case hors de l'image.
        let dup = LayerStack::new([tile(0, 0), tile(0, 0)]);
        assert_eq!(stack_diagnostics(CPC1, &dup, loc).len(), 1);
        let foreign = LayerStack::new([LayerKind::TmsPlane { slot: 1 }]);
        assert!(!stack_diagnostics(CPC1, &foreign, loc).is_empty());
        assert!(!stack_diagnostics(NEXT4, &LayerStack::new([tile(0, 0)]), loc).is_empty());
        let out = LayerStack::new([tile(0, 0), tile(2, 0)]);
        assert_eq!(
            tile_diagnostics(CPC1, &out, Size::new(32, 16), loc).len(),
            1
        );
        assert!(tile_diagnostics(RP4, &out, Size::new(132, 16), loc).is_empty());
    }

    #[test]
    fn meta_sprite_empty_tiles_can_be_omitted_and_rows_counted() {
        let (_, mode) = find_mode("cpc-plus", "hw-composite-x2").unwrap();
        let mut s = Sprite::new("s", Size::new(48, 32), 0).unwrap();
        s.animations[0].frames[0].pixels.set(Point::new(40, 2), 3);
        let mut second = s.animations[0].frames[0].clone();
        second.pixels.set(Point::new(40, 2), 0);
        second.pixels.set(Point::new(0, 20), 4);
        s.animations[0].frames.push(second);
        let kept = omit_empty_tiles(CPC1, &tile_grid(CPC1, s.size), &s);
        assert_eq!(stack_tiles(&kept), vec![(2, 0), (0, 1)]);
        // Tout est vide : la première tuile reste.
        let blank = Sprite::new("b", Size::new(32, 32), 0).unwrap();
        assert_eq!(
            omit_empty_tiles(CPC1, &tile_grid(CPC1, blank.size), &blank).len(),
            1
        );
        // Sans couches : grille complète, 3 tuiles par rangée de 16 lignes.
        assert_eq!(channels(mode, &s), 6);
        s.layers = Some(kept);
        assert_eq!(channels(mode, &s), 2);
        let rows = channels_per_row(mode, &s);
        assert_eq!(rows.len(), 32);
        assert_eq!((rows[0], rows[15], rows[16], rows[31]), (1, 1, 1, 1));
    }

    #[test]
    fn meta_sprite_decompose_builds_simple_mode_tiles() {
        let (_, mode) = find_mode("rp6502", "hw-composite-4bpp").unwrap();
        let mut p = Project::new(
            "t",
            "rp6502",
            "hw-composite-4bpp",
            default_palette(mode),
            Size::new(96, 72),
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(95, 71), 9);
        let sprite = p.sheets[0].sprites[0].clone();
        let layers = decompose(
            mode,
            &p,
            &sprite,
            &sprite.animations[0].frames[0],
            Location::default(),
        )
        .unwrap();
        assert_eq!(layers.len(), 4);
        assert!(layers.iter().all(|l| l.mode.id == "hw-m5c-4bpp"));
        let sizes: Vec<(u32, u32)> = layers
            .iter()
            .map(|l| (l.frame.size().width, l.frame.size().height))
            .collect();
        assert_eq!(sizes, vec![(64, 64), (32, 64), (64, 8), (32, 8)]);
        assert_eq!(layers[3].offset, Point::new(64, 64));
        assert_eq!(layers[3].frame.pixels.get(Point::new(31, 7)), Some(9));
        assert!(layers.iter().all(mode_accepts));
        assert_eq!(layers[0].palette.entries.len(), 16);
        // CPC Plus ×4 : tuiles du mode hw-sprite-x4, palette commune.
        let (_, cpc) = find_mode("cpc-plus", "hw-composite-x4").unwrap();
        let q = Project::new(
            "q",
            "cpc-plus",
            cpc.id,
            default_palette(cpc),
            Size::new(32, 16),
            0,
        )
        .unwrap();
        let s = &q.sheets[0].sprites[0];
        let l = decompose(cpc, &q, s, &s.animations[0].frames[0], Location::default()).unwrap();
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|t| t.mode.id == "hw-sprite-x4"));
        assert_eq!(l[1].offset, Point::new(16, 0));
        assert_eq!(l[1].palette.entries.len(), 16);
        // Pile de 17 tuiles : export refusé.
        let mut big = s.clone();
        big.size = Size::new(16, 16);
        big.layers = Some(LayerStack::new((0..17).map(|i| tile(i, 0))));
        assert!(
            decompose(
                cpc,
                &q,
                &big,
                &s.animations[0].frames[0],
                Location::default()
            )
            .is_err()
        );
    }

    fn mode_accepts(l: &LayerFrame) -> bool {
        l.mode.size_rule.accepts(l.frame.size())
    }

    #[test]
    fn meta_sprite_stack_spec_roundtrip() {
        let s = parse_stack("t0.0, t2.1").unwrap();
        assert_eq!(s.layers[1].kind, tile(2, 1));
        assert_eq!(stack_spec(&s), "t0.0,t2.1");
        assert!(parse_stack("t0").is_err());
    }

    const AMIGA: CompositionRule = CompositionRule::Tiles {
        target: TileTarget::AmigaAttached {
            chipset: AmigaChipset::Ocs,
            width: 16,
        },
    };

    /// Amiga : colonnes de 16 pixels sur toute la hauteur, une seule rangée ;
    /// 4 colonnes au plus, deux canaux par colonne ; index 0 à 15.
    #[test]
    fn amiga_columns_geometry_and_cost() {
        assert!(AMIGA.is_tiled());
        assert_eq!(AMIGA.tile_size(), Some(Size::new(16, 256)));
        assert_eq!(AMIGA.max_layers(), 4);
        assert_eq!(AMIGA.total_sprites(), 8);
        assert_eq!(AMIGA.sprites_per_layer(), 2);
        assert_eq!(AMIGA.max_index(), 15);
        assert_eq!(AMIGA.per_line(), None);
        assert_eq!(CPC1.sprites_per_layer(), 1);
        let g = default_stack_for(AMIGA, Size::new(64, 200));
        assert_eq!(stack_tiles(&g), vec![(0, 0), (1, 0), (2, 0), (3, 0)]);
        assert_eq!(
            tile_cell(Size::new(16, 256), 3, 0, Size::new(64, 200)),
            Rect::new(48, 0, 16, 200)
        );
        assert_eq!(
            tile_rank(AMIGA, &g, Point::new(47, 199)),
            Some(2),
            "toute la hauteur appartient à la colonne"
        );
        let (_, mode) = find_mode("amiga-ocs", "hw-composite").unwrap();
        assert_eq!(mode.composition, Some(AMIGA));
        let mut s = Sprite::new("s", Size::new(48, 20), 0).unwrap();
        assert_eq!(channels(mode, &s), 6);
        assert_eq!(channels_per_row(mode, &s), vec![6; 20]);
        s.layers = Some(LayerStack::new([tile(0, 0), tile(2, 0)]));
        assert_eq!(channels(mode, &s), 4);
        assert!(paintable(AMIGA, &g, 15) && !paintable(AMIGA, &g, 16));
    }

    /// Amiga : pile de plus de 4 colonnes (8 canaux), colonne hors de l'image
    /// (y compris une rangée autre que 0), colonne en double.
    #[test]
    fn amiga_column_stack_rules() {
        let loc = Location::default();
        let four = LayerStack::new((0..4).map(|c| tile(c, 0)));
        assert!(stack_diagnostics(AMIGA, &four, loc).is_empty());
        let five = LayerStack::new((0..5).map(|c| tile(c, 0)));
        let d = stack_diagnostics(AMIGA, &five, loc);
        assert_eq!(d.len(), 1);
        assert!(
            d[0].message
                .starts_with("5 colonnes attachées = 10 canaux DMA pour 8"),
            "{}",
            d[0].message
        );
        let dup = LayerStack::new([tile(1, 0), tile(1, 0)]);
        assert_eq!(stack_diagnostics(AMIGA, &dup, loc).len(), 1);
        let out = LayerStack::new([tile(0, 0), tile(2, 0), tile(0, 1)]);
        assert_eq!(
            tile_diagnostics(AMIGA, &out, Size::new(32, 256), loc).len(),
            2
        );
        let foreign = LayerStack::new([LayerKind::C64Multicolor]);
        assert!(!stack_diagnostics(AMIGA, &foreign, loc).is_empty());
    }

    /// Amiga : décomposition en paires attachées (mode simple
    /// `hw-sprite-attached`), décalage `16·col`, colonne vide omise et pixel
    /// dans une colonne omise signalé ; palette commune des 16 registres.
    #[test]
    fn amiga_decompose_builds_attached_pairs() {
        let (_, mode) = find_mode("amiga-ocs", "hw-composite").unwrap();
        let mut p = Project::new(
            "t",
            "amiga-ocs",
            "hw-composite",
            default_palette(mode),
            Size::new(64, 10),
            0,
        )
        .unwrap();
        {
            let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
            f.pixels.set(Point::new(0, 0), 1);
            f.pixels.set(Point::new(17, 9), 15);
            f.pixels.set(Point::new(63, 5), 7);
        }
        let s = p.sheets[0].sprites[0].clone();
        let kept = omit_empty_tiles(AMIGA, &tile_grid(AMIGA, s.size), &s);
        assert_eq!(stack_tiles(&kept), vec![(0, 0), (1, 0), (3, 0)]);
        p.sheets[0].sprites[0].layers = Some(kept);
        let s = p.sheets[0].sprites[0].clone();
        let f = &s.animations[0].frames[0];
        let layers = decompose(mode, &p, &s, f, Location::default()).unwrap();
        assert_eq!(layers.len(), 3);
        assert!(layers.iter().all(|l| l.mode.id == "hw-sprite-attached"));
        assert!(layers.iter().all(mode_accepts));
        let offsets: Vec<Point> = layers.iter().map(|l| l.offset).collect();
        assert_eq!(
            offsets,
            vec![Point::new(0, 0), Point::new(16, 0), Point::new(48, 0)]
        );
        assert_eq!(layers[2].frame.pixels.get(Point::new(15, 5)), Some(7));
        assert_eq!(layers[1].frame.pixels.get(Point::new(1, 9)), Some(15));
        assert!(layers.iter().all(|l| l.palette.entries.len() == 16));
        assert_eq!(layers[0].palette.entries, layers[2].palette.entries);
        let d = decompose_frame(AMIGA, &effective_stack(AMIGA, &s), f);
        assert_eq!(hardware_indices(&d, f, |_| true), f.pixels);
        // Un pixel dans la colonne omise : refusé à l'export, réparable.
        let mut g = f.clone();
        g.pixels.set(Point::new(40, 2), 3);
        let err = decompose(mode, &p, &s, &g, Location::default()).unwrap_err();
        assert_eq!(err[0].code, "compose.no-tile");
        let fixed = repair(AMIGA, &effective_stack(AMIGA, &s), &g).unwrap();
        assert_eq!(fixed.frame.pixels.get(Point::new(40, 2)), Some(0));
    }

    /// Amiga AGA (ADR-063) : colonnes de 16, 32 ou 64 pixels (FMODE), 4 au
    /// plus, deux canaux chacune ; décomposition en paires attachées du mode
    /// simple `hw-sprite-attached-W`, décalage `W·col`, colonne omise.
    #[test]
    fn aga_columns_follow_the_fmode_width() {
        for w in [16u32, 32, 64] {
            let id = format!("hw-composite-{w}");
            let (_, mode) = find_mode("amiga-aga", &id).unwrap();
            let rule = mode.composition.unwrap();
            assert_eq!(rule.tile_size(), Some(Size::new(w, 256)), "{id}");
            assert_eq!(rule.max_layers(), 4);
            assert_eq!(rule.total_sprites(), 8);
            assert_eq!(rule.sprites_per_layer(), 2);
            assert_eq!(rule.max_index(), 15);
            let g = default_stack_for(rule, Size::new(4 * w, 30));
            assert_eq!(stack_tiles(&g), vec![(0, 0), (1, 0), (2, 0), (3, 0)]);
            assert_eq!(
                tile_rank(rule, &g, Point::new(2 * w as i32 + 1, 29)),
                Some(2)
            );
            let s = Sprite::new("s", Size::new(3 * w, 20), 0).unwrap();
            assert_eq!(channels(mode, &s), 6, "{id}");
            assert_eq!(channels_per_row(mode, &s), vec![6; 20]);
            let five = LayerStack::new((0..5).map(|c| tile(c, 0)));
            assert!(
                stack_diagnostics(rule, &five, Location::default())[0]
                    .message
                    .starts_with("5 colonnes attachées = 10 canaux DMA pour 8")
            );
        }
        // Objet de 4 colonnes de 64 pixels, colonne 2 vide et omise.
        let (_, mode) = find_mode("amiga-aga", "hw-composite-64").unwrap();
        let rule = mode.composition.unwrap();
        let mut p = Project::new(
            "t",
            "amiga-aga",
            "hw-composite-64",
            default_palette(mode),
            Size::new(256, 8),
            0,
        )
        .unwrap();
        {
            let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
            f.pixels.set(Point::new(0, 0), 1);
            f.pixels.set(Point::new(64, 7), 15);
            f.pixels.set(Point::new(255, 3), 9);
        }
        let s = p.sheets[0].sprites[0].clone();
        let kept = omit_empty_tiles(rule, &tile_grid(rule, s.size), &s);
        assert_eq!(stack_tiles(&kept), vec![(0, 0), (1, 0), (3, 0)]);
        p.sheets[0].sprites[0].layers = Some(kept);
        let s = p.sheets[0].sprites[0].clone();
        let f = &s.animations[0].frames[0];
        let layers = decompose(mode, &p, &s, f, Location::default()).unwrap();
        assert_eq!(layers.len(), 3);
        assert!(
            layers
                .iter()
                .all(|l| l.mode.id == "hw-sprite-attached-64" && l.frame.size().width == 64)
        );
        assert!(layers.iter().all(mode_accepts));
        let offsets: Vec<i32> = layers.iter().map(|l| l.offset.x).collect();
        assert_eq!(offsets, vec![0, 64, 192]);
        assert_eq!(layers[2].frame.pixels.get(Point::new(63, 3)), Some(9));
        assert!(layers.iter().all(|l| l.palette.entries.len() == 16));
        let d = decompose_frame(rule, &effective_stack(rule, &s), f);
        assert_eq!(hardware_indices(&d, f, |_| true), f.pixels);
        let mut g = f.clone();
        g.pixels.set(Point::new(130, 2), 3);
        let err = decompose(mode, &p, &s, &g, Location::default()).unwrap_err();
        assert_eq!(err[0].code, "compose.no-tile");
    }

    // --- Grille × couches du C64 (ADR-073) ---------------------------------

    /// Sprite C64 composé de taille `size`, de pile `kinds`, d'une frame dont
    /// les pixels `(x, y, index)` sont donnés.
    fn grid_sprite(size: Size, kinds: &[LayerKind], pixels: &[(i32, i32, Px)]) -> Sprite {
        let mut s = Sprite::new("g", size, 0).unwrap();
        s.layers = Some(LayerStack::new(kinds.iter().copied()));
        for &(x, y, v) in pixels {
            s.animations[0].frames[0].pixels.set(Point::new(x, y), v);
        }
        s
    }

    fn grid_of(s: &Sprite) -> Vec<(usize, u8, u8)> {
        grid_sprites(RULE, s.layers.as_ref().unwrap(), s)
            .iter()
            .map(|g| (g.rank, g.col, g.row))
            .collect()
    }

    #[test]
    fn grid_tiles_are_numbered_layer_by_layer_and_empty_tiles_omitted() {
        // 48×42 : contour haute résolution devant (tuiles (1,0) et (0,1)),
        // corps multicolore (tuile (0,0)), couche haute résolution 2 vide.
        let s = grid_sprite(
            Size::new(48, 42),
            &[hires(1), LayerKind::C64Multicolor, hires(2)],
            &[(30, 0, 4), (0, 25, 4), (2, 3, 1), (3, 3, 1)],
        );
        assert_eq!(
            grid_of(&s),
            vec![(0, 1, 0), (0, 0, 1), (1, 0, 0)],
            "couche vide d'une grille : aucun sprite"
        );
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        assert_eq!(channels(mode, &s), 3);
        let rows = channels_per_row(mode, &s);
        assert_eq!(rows.len(), 42);
        assert_eq!((rows[0], rows[20], rows[21], rows[41]), (2, 2, 1, 1));
        // Grille entièrement vide : la première couche garde un sprite.
        let empty = grid_sprite(Size::new(48, 42), &[hires(1), hires(2)], &[]);
        assert_eq!(grid_of(&empty), vec![(0, 0, 0)]);
        // Une frame 2 qui occupe la tuile (1,1) du corps : la même
        // attribution vaut pour toutes les frames.
        let mut s2 = s.clone();
        let mut f = s2.animations[0].frames[0].clone();
        f.pixels.set(Point::new(40, 30), 2);
        s2.animations[0].frames.push(f);
        assert_eq!(
            grid_of(&s2),
            vec![(0, 1, 0), (0, 0, 1), (1, 0, 0), (1, 1, 1)]
        );
        // 24×21 : exactement une tuile par couche, vide ou non.
        let one = grid_sprite(
            Size::new(24, 21),
            &[hires(1), LayerKind::C64Multicolor],
            &[],
        );
        assert_eq!(grid_of(&one), vec![(0, 0, 0), (1, 0, 0)]);
    }

    #[test]
    fn grid_budget_accepts_eight_sprites_and_locates_the_ninth() {
        // 96×42 = 4×2 tuiles haute résolution pleines : 8 sprites, admis.
        let full: Vec<(i32, i32, Px)> = (0..8).map(|i| (24 * (i % 4), 21 * (i / 4), 4)).collect();
        let ok = grid_sprite(Size::new(96, 42), &[hires(1)], &full);
        let stack = ok.layers.clone().unwrap();
        assert!(grid_diagnostics(RULE, &stack, &ok, Location::default()).is_empty());
        let f = &ok.animations[0].frames[0];
        let d = decompose_sprite_frame(RULE, &stack, &ok, f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(hardware_indices(&d, f, |_| true), f.pixels);
        // Une couche multicolore derrière, d'une tuile : 9 sprites.
        let mut px = full.clone();
        px.extend([(50, 30, 2), (51, 30, 2)]);
        let bad = grid_sprite(
            Size::new(96, 42),
            &[hires(1), LayerKind::C64Multicolor],
            &px,
        );
        let stack = bad.layers.clone().unwrap();
        let sd = grid_diagnostics(RULE, &stack, &bad, Location::default());
        assert_eq!(sd.len(), 1);
        assert_eq!(sd[0].code, "compose.grid-budget");
        assert_eq!(sd[0].severity, Severity::Error);
        assert!(
            sd[0].message.contains("9 sprites matériels pour 8"),
            "{}",
            sd[0].message
        );
        let f = &bad.animations[0].frames[0];
        let d = decompose_sprite_frame(RULE, &stack, &bad, f);
        assert_eq!(codes(&d), vec!["compose.grid-budget"]);
        assert_eq!(d.issues[0].region, Rect::new(48, 21, 24, 21));
        assert!(matches!(
            d.issues[0].problem,
            ComposeProblem::GridBudget {
                rank: 1,
                col: 2,
                row: 1,
                number: 8,
                max: 8,
                pixels: 2,
                ..
            }
        ));
        // Le circuit ne montre pas la tuile en surnombre.
        let shown = hardware_indices(&d, f, |_| true);
        assert_eq!(shown.get(Point::new(50, 30)), Some(0));
        // Diagnostics : sprite (budget) et frame (tuile localisée).
        let mut project = Project::new(
            "g",
            "c64",
            "hw-composite",
            default_palette(find_mode("c64", "hw-composite").unwrap().1),
            Size::new(96, 42),
            0,
        )
        .unwrap();
        project.sheets[0].sprites[0] = bad.clone();
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let all = sprite_diagnostics(mode, &project, SpriteRef::new(0, 0));
        let mut got: Vec<&str> = all.iter().map(|d| d.code).collect();
        got.sort_unstable();
        assert_eq!(got, vec!["compose.grid-budget", "compose.grid-budget"]);
        assert!(all.iter().any(|d| d.location.frame == Some(0)
            && d.location.region == Some(Rect::new(48, 21, 24, 21))
            && d.message.contains("tuile (2, 1)")));
        // Export refusé proprement.
        let loc = Location::default();
        assert!(decompose(mode, &project, &bad, f, loc).is_err());
        // Réparation : la tuile en surnombre est vidée, le sprite redevient
        // conforme.
        let fixed = repair_sprite(RULE, &stack, &bad, f).unwrap();
        assert_eq!(fixed.changed, 2);
        let mut repaired = bad.clone();
        repaired.animations[0].frames[0] = fixed.frame;
        assert!(grid_diagnostics(RULE, &stack, &repaired, loc).is_empty());
        project.sheets[0].sprites[0] = repaired.clone();
        assert!(sprite_diagnostics(mode, &project, SpriteRef::new(0, 0)).is_empty());
    }

    #[test]
    fn grid_priority_holds_between_tiles_of_different_layers() {
        // 48×21. Couche haute résolution 1 DERRIÈRE la couche multicolore :
        // dans la tuile (1,0), un pixel haute résolution sous une paire
        // multicolore est masqué (le sprite du corps a un plus petit numéro,
        // même s'il occupe une autre colonne que d'autres tuiles du contour).
        let s = grid_sprite(
            Size::new(48, 21),
            &[LayerKind::C64Multicolor, hires(1)],
            &[(0, 0, 4), (24, 0, 4), (25, 0, 2), (26, 4, 1), (27, 4, 1)],
        );
        assert_eq!(grid_of(&s), vec![(0, 1, 0), (1, 0, 0), (1, 1, 0)]);
        let stack = s.layers.clone().unwrap();
        let d = decompose_sprite_frame(RULE, &stack, &s, &s.animations[0].frames[0]);
        assert_eq!(codes(&d), vec!["compose.c64-hidden"]);
        // Devant : tout est représentable.
        let front = grid_sprite(
            Size::new(48, 21),
            &[hires(1), LayerKind::C64Multicolor],
            &[(0, 0, 4), (24, 0, 4), (25, 0, 2)],
        );
        let stack = front.layers.clone().unwrap();
        let f = &front.animations[0].frames[0];
        let d = decompose_sprite_frame(RULE, &stack, &front, f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(hardware_indices(&d, f, |_| true), f.pixels);
    }

    #[test]
    fn grid_decompose_gives_one_hardware_sprite_per_occupied_tile() {
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        // 48×42 multicolore (tuiles (0,0) et (1,1)) + haute résolution devant
        // (tuile (1,0)).
        let s = grid_sprite(
            Size::new(48, 42),
            &[hires(1), LayerKind::C64Multicolor],
            &[(26, 1, 4), (2, 0, 1), (3, 0, 1), (46, 41, 3), (47, 41, 3)],
        );
        let mut project = Project::new(
            "g",
            "c64",
            "hw-composite",
            default_palette(mode),
            Size::new(48, 42),
            0,
        )
        .unwrap();
        project.sheets[0].sprites[0] = s.clone();
        let layers = decompose(
            mode,
            &project,
            &s,
            &s.animations[0].frames[0],
            Location::default(),
        )
        .unwrap();
        type Summary<'a> = (usize, &'a str, Point, Option<(u8, u8)>, Size);
        let summary: Vec<Summary<'_>> = layers
            .iter()
            .map(|l| (l.rank, l.mode.id, l.offset, l.cell, l.frame.size()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    0,
                    "hw-hires",
                    Point::new(24, 0),
                    Some((1, 0)),
                    Size::new(24, 21)
                ),
                (
                    1,
                    "hw-multicolor",
                    Point::new(0, 0),
                    Some((0, 0)),
                    Size::new(12, 21)
                ),
                (
                    1,
                    "hw-multicolor",
                    Point::new(24, 21),
                    Some((1, 1)),
                    Size::new(12, 21)
                ),
            ]
        );
        assert_eq!(layers[0].frame.pixels.get(Point::new(2, 1)), Some(1));
        assert_eq!(layers[1].frame.pixels.get(Point::new(1, 0)), Some(1));
        assert_eq!(layers[2].frame.pixels.get(Point::new(11, 20)), Some(3));
        // Toutes les tuiles d'une couche ont la même couleur propre.
        assert_eq!(layers[1].palette.entries, layers[2].palette.entries);
        // 24×21 : une entrée par couche, à l'origine, comme avant la grille.
        let one = grid_sprite(
            Size::new(24, 21),
            &[hires(1), LayerKind::C64Multicolor],
            &[(0, 0, 4)],
        );
        project.sheets[0].sprites[0] = one.clone();
        let layers = decompose(
            mode,
            &project,
            &one,
            &one.animations[0].frames[0],
            Location::default(),
        )
        .unwrap();
        assert_eq!(layers.len(), 2);
        assert!(
            layers
                .iter()
                .all(|l| l.offset == Point::new(0, 0) && l.cell == Some((0, 0)))
        );
    }

    // --- Grille × couches du TMS9918A (ADR-074) ----------------------------

    /// Sprite TMS9918A composé de taille `size`, de plans `slots` (de l'avant
    /// vers l'arrière), d'une frame dont les pixels `(x, y, index)` sont
    /// donnés.
    fn tms_grid(size: Size, slots: &[u8], pixels: &[(i32, i32, Px)]) -> Sprite {
        let kinds: Vec<LayerKind> = slots.iter().map(|&s| plan(s)).collect();
        grid_sprite(size, &kinds, pixels)
    }

    fn tms_grid_of(s: &Sprite) -> Vec<(usize, u8, u8)> {
        grid_sprites(TMS, s.layers.as_ref().unwrap(), s)
            .iter()
            .map(|g| (g.rank, g.col, g.row))
            .collect()
    }

    #[test]
    fn tms_grid_tile_follows_the_image_size() {
        for (size, tile) in [
            ((8, 8), 8),
            ((16, 16), 16),
            ((32, 32), 16),
            ((48, 16), 16),
            ((24, 16), 8),
            ((16, 8), 8),
            ((256, 192), 16),
        ] {
            let size = Size::new(size.0, size.1);
            assert_eq!(TMS.grid_tile(size), Some(Size::new(tile, tile)), "{size:?}");
        }
        assert!(!TMS.is_multi_tile(Size::new(8, 8)));
        assert!(!TMS.is_multi_tile(Size::new(16, 16)));
        assert!(TMS.is_multi_tile(Size::new(16, 8)));
        // Le profil accepte les multiples de 8 jusqu'à l'écran.
        let (_, mode) = find_mode("msx1", "hw-composite").unwrap();
        for ok in [(8, 8), (16, 16), (24, 8), (64, 16), (256, 192)] {
            assert!(mode.size_rule.accepts(Size::new(ok.0, ok.1)), "{ok:?}");
        }
        for bad in [(12, 16), (16, 20), (264, 16), (16, 200)] {
            assert!(!mode.size_rule.accepts(Size::new(bad.0, bad.1)), "{bad:?}");
        }
    }

    #[test]
    fn tms_grid_tiles_are_numbered_plane_by_plane_and_empty_tiles_omitted() {
        // 32×32 : plan 2 devant (tuile (1, 0)), plan 1 derrière (tuiles
        // (0, 0) et (1, 1)) ; tuile (0, 1) vide, plan 3 vide.
        let s = tms_grid(
            Size::new(32, 32),
            &[2, 1, 3],
            &[(20, 3, 2), (0, 0, 1), (31, 31, 1)],
        );
        assert_eq!(tms_grid_of(&s), vec![(0, 1, 0), (1, 0, 0), (1, 1, 1)]);
        let (_, mode) = find_mode("msx1", "hw-composite").unwrap();
        assert_eq!(channels(mode, &s), 3);
        let rows = channels_per_row(mode, &s);
        assert_eq!(rows.len(), 32);
        assert!(rows[..16].iter().all(|&n| n == 2) && rows[16..].iter().all(|&n| n == 1));
        // Occupation par union des frames : une seconde frame occupe (0, 1).
        let mut t = s.clone();
        let mut f1 = Frame::new(Size::new(32, 32), 0).unwrap();
        f1.pixels.set(Point::new(3, 20), 1);
        t.animations[0].frames.push(f1);
        assert_eq!(
            tms_grid_of(&t),
            vec![(0, 1, 0), (1, 0, 0), (1, 0, 1), (1, 1, 1)]
        );
        // Une image d'une seule tuile garde un sprite par plan, vide ou non.
        let one = tms_grid(Size::new(16, 16), &[1, 2, 3], &[(0, 0, 1)]);
        assert_eq!(tms_grid_of(&one), vec![(0, 0, 0), (1, 0, 0), (2, 0, 0)]);
        assert_eq!(channels(mode, &one), 3);
    }

    #[test]
    fn tms_grid_priority_holds_between_tiles_of_different_planes() {
        // Plan 1 devant : sa tuile (1, 0) a un numéro plus petit que la tuile
        // (0, 0) du plan 2, et l'image matérielle redonne l'image composée.
        let s = tms_grid(Size::new(32, 16), &[1, 2], &[(16, 0, 1), (0, 0, 2)]);
        let g = grid_sprites(TMS, s.layers.as_ref().unwrap(), &s);
        assert_eq!((g[0].rank, g[0].col), (0, 1));
        assert_eq!((g[1].rank, g[1].col), (1, 0));
        let f = &s.animations[0].frames[0];
        let d = decompose_sprite_frame(TMS, s.layers.as_ref().unwrap(), &s, f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(hardware_indices(&d, f, |_| true), f.pixels);
    }

    #[test]
    fn tms_grid_four_sprites_per_line_positive_and_negative() {
        let loc = Location::default();
        // 64×16 sur un plan : 4 tuiles sur la rangée, dans la limite.
        let full: Vec<(i32, i32, Px)> = (0..4).map(|c| (16 * c, 5, 1)).collect();
        let ok = tms_grid(Size::new(64, 16), &[1], &full);
        let stack = ok.layers.clone().unwrap();
        assert!(grid_diagnostics(TMS, &stack, &ok, loc).is_empty());
        let (_, mode) = find_mode("msx1", "hw-composite").unwrap();
        let mut project = Project::new(
            "g",
            "msx1",
            "hw-composite",
            default_palette(mode),
            ok.size,
            0,
        )
        .unwrap();
        project.sheets[0].sprites[0] = ok.clone();
        assert!(sprite_diagnostics(mode, &project, SpriteRef::new(0, 0)).is_empty());
        // Un second plan sur la même rangée : 5 sprites, la tuile du plan 2
        // (numéro 4, 5ᵉ de la rangée) n'est pas affichée.
        let mut px = full.clone();
        px.push((40, 2, 2));
        let bad = tms_grid(Size::new(64, 16), &[1, 2], &px);
        let stack = bad.layers.clone().unwrap();
        let g = grid_sprites(TMS, &stack, &bad);
        assert_eq!(
            grid_hidden(TMS, bad.size, &g),
            vec![(4, GridHidden::Line { position: 4 })]
        );
        assert_eq!(grid_row_counts(TMS, bad.size, &g), vec![5]);
        let sd = grid_diagnostics(TMS, &stack, &bad, loc);
        assert_eq!(sd.len(), 1);
        assert_eq!(sd[0].code, "compose.grid-line");
        assert_eq!(sd[0].severity, Severity::Error);
        assert_eq!(sd[0].location.region, Some(Rect::new(0, 0, 64, 16)));
        assert!(sd[0].message.contains("Plan 2 (2, 0)"), "{}", sd[0].message);
        let f = &bad.animations[0].frames[0];
        let d = decompose_sprite_frame(TMS, &stack, &bad, f);
        assert_eq!(d.issues.len(), 1);
        assert_eq!(d.issues[0].region, Rect::new(32, 0, 16, 16));
        assert!(matches!(
            d.issues[0].problem,
            ComposeProblem::GridLine {
                rank: 1,
                col: 2,
                row: 0,
                position: 4,
                per_line: 4,
                pixels: 1,
                ..
            }
        ));
        // L'aperçu matériel n'affiche pas la tuile ; la réparation l'efface.
        let shown = hardware_indices(&d, f, |_| true);
        assert_eq!(shown.get(Point::new(40, 2)), Some(0));
        assert_eq!(shown.get(Point::new(32, 5)), Some(1));
        let fixed = repair_sprite(TMS, &stack, &bad, f).unwrap();
        assert_eq!(fixed.changed, 1);
        assert_eq!(fixed.frame.pixels.get(Point::new(40, 2)), Some(0));
        // Cinq plans sur cinq rangées différentes : chaque rangée a un sprite,
        // aucune erreur ni avertissement (contrairement à une image 16×16).
        let five = tms_grid(
            Size::new(16, 80),
            &[1, 2, 3, 4, 5],
            &[(0, 0, 1), (0, 16, 2), (0, 32, 3), (0, 48, 4), (0, 64, 5)],
        );
        let stack = five.layers.clone().unwrap();
        assert!(grid_diagnostics(TMS, &stack, &five, loc).is_empty());
        assert!(
            sprite_stack_diagnostics(TMS, &stack, five.size, loc).is_empty(),
            "plus de compose.tms-per-line en grille"
        );
        assert_eq!(
            stack_diagnostics(TMS, &stack, loc)[0].code,
            "compose.tms-per-line"
        );
        let d = decompose_sprite_frame(TMS, &stack, &five, &five.animations[0].frames[0]);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        // Image d'une seule tuile : la règle par plan d'ADR-056 demeure.
        let single = tms_grid(Size::new(16, 16), &[1, 2, 3, 4, 5], &[(0, 0, 5)]);
        let stack = single.layers.clone().unwrap();
        assert_eq!(
            sprite_stack_diagnostics(TMS, &stack, single.size, loc)[0].code,
            "compose.tms-per-line"
        );
        let d = decompose_sprite_frame(TMS, &stack, &single, &single.animations[0].frames[0]);
        assert_eq!(d.issues[0].problem.code(), "compose.tms-line-limit");
    }

    #[test]
    fn tms_grid_total_budget_of_32_sprites() {
        // 64×192 plein sur un plan : 4 tuiles par rangée × 12 rangées = 48
        // sprites ; les numéros 32 à 47 (rangées 8 à 11) sont en surnombre.
        let pixels: Vec<(i32, i32, Px)> = (0..12)
            .flat_map(|r| (0..4).map(move |c| (16 * c, 16 * r, 1)))
            .collect();
        let s = tms_grid(Size::new(64, 192), &[1], &pixels);
        let stack = s.layers.clone().unwrap();
        let g = grid_sprites(TMS, &stack, &s);
        assert_eq!(g.len(), 48);
        let hidden = grid_hidden(TMS, s.size, &g);
        assert_eq!(hidden.len(), 16);
        assert!(
            hidden
                .iter()
                .all(|&(n, w)| n >= 32 && w == GridHidden::Budget)
        );
        let sd = grid_diagnostics(TMS, &stack, &s, Location::default());
        assert_eq!(sd.len(), 1);
        assert_eq!(sd[0].code, "compose.grid-budget");
        assert!(
            sd[0].message.contains("48 sprites matériels pour 32"),
            "{}",
            sd[0].message
        );
        let f = &s.animations[0].frames[0];
        let d = decompose_sprite_frame(TMS, &stack, &s, f);
        assert_eq!(d.issues.len(), 16);
        assert!(
            d.issues
                .iter()
                .all(|i| i.problem.code() == "compose.grid-budget")
        );
        assert_eq!(d.issues[0].region, Rect::new(0, 128, 16, 16));
        // 64×128 : 32 sprites, dans le budget.
        let s = tms_grid(Size::new(64, 128), &[1], &pixels[..32]);
        let stack = s.layers.clone().unwrap();
        assert!(grid_diagnostics(TMS, &stack, &s, Location::default()).is_empty());
    }

    #[test]
    fn tms_grid_decompose_gives_one_entry_per_tile_with_offsets() {
        let (_, mode) = find_mode("msx1", "hw-composite").unwrap();
        // 32×16 : plan 1 en (0, 0) et (1, 0), plan 2 en (1, 0) seulement.
        let s = tms_grid(
            Size::new(32, 16),
            &[1, 2],
            &[(1, 0, 1), (17, 15, 1), (16, 0, 2)],
        );
        let mut project = Project::new(
            "g",
            "msx1",
            "hw-composite",
            default_palette(mode),
            Size::new(32, 16),
            0,
        )
        .unwrap();
        project.sheets[0].sprites[0] = s.clone();
        let layers = decompose(
            mode,
            &project,
            &s,
            &s.animations[0].frames[0],
            Location::default(),
        )
        .unwrap();
        type Entry = (usize, Point, Option<(u8, u8)>, Size);
        let summary: Vec<Entry> = layers
            .iter()
            .map(|l| (l.rank, l.offset, l.cell, l.frame.size()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (0, Point::new(0, 0), Some((0, 0)), Size::new(16, 16)),
                (0, Point::new(16, 0), Some((1, 0)), Size::new(16, 16)),
                (1, Point::new(16, 0), Some((1, 0)), Size::new(16, 16)),
            ]
        );
        assert_eq!(layers[0].frame.pixels.get(Point::new(1, 0)), Some(1));
        assert_eq!(layers[1].frame.pixels.get(Point::new(1, 15)), Some(1));
        assert_eq!(layers[2].frame.pixels.get(Point::new(0, 0)), Some(1));
        assert_eq!(layers[0].mode.id, "hw-sprite");
        // Couleur de chaque tuile : celle de son plan.
        assert_eq!(layers[0].palette.entries, layers[1].palette.entries);
        assert_ne!(layers[1].palette.entries, layers[2].palette.entries);
        // 16×16 : une entrée par plan, à l'origine, comme avant la grille.
        let one = tms_grid(Size::new(16, 16), &[1, 2], &[(0, 0, 1)]);
        project.sheets[0].sprites[0] = one.clone();
        let layers = decompose(
            mode,
            &project,
            &one,
            &one.animations[0].frames[0],
            Location::default(),
        )
        .unwrap();
        assert_eq!(layers.len(), 2);
        assert!(layers.iter().all(|l| l.offset == Point::new(0, 0)));
    }

    // --- Grille × couches du V9938 (ADR-075) ------------------------------

    /// Modèle **indépendant** du VDP en sprite mode 2 (règle d'openMSX,
    /// ADR-057), appliqué aux sprites matériels rendus par [`decompose`] dans
    /// l'ordre des numéros, chacun à son décalage et avec sa propre table de
    /// couleurs : sur chaque ligne, les 8 premiers sprites dont la plage
    /// verticale la couvre ; ceux à CC = 1 placés avant le premier à CC = 0 ne
    /// sont pas affichés ; pour chaque pixel, le premier sprite qui a un bit
    /// et un code non nul donne son code, OU ceux des sprites à CC = 1
    /// consécutifs qui le suivent et ont un bit au même endroit.
    fn vdp_mode2(layers: &[LayerFrame], size: Size) -> Raster<Px> {
        let mut out = Raster::new(size, 0).unwrap();
        for y in 0..size.height as i32 {
            let on: Vec<&LayerFrame> = layers
                .iter()
                .filter(|l| y >= l.offset.y && y < l.offset.y + l.frame.size().height as i32)
                .take(8)
                .collect();
            let attr = |l: &LayerFrame| {
                l.line_attrs
                    .get((y - l.offset.y) as usize)
                    .copied()
                    .unwrap_or(0)
            };
            let bit = |l: &LayerFrame, x: i32| {
                l.frame
                    .pixels
                    .get(Point::new(x - l.offset.x, y - l.offset.y))
                    .is_some_and(|v| v != 0)
            };
            let Some(first) = on.iter().position(|l| attr(l) & V9938_CC == 0) else {
                continue;
            };
            for x in 0..size.width as i32 {
                for (i, l) in on.iter().enumerate().skip(first) {
                    let code = attr(l) & 15;
                    if code == 0 || !bit(l, x) {
                        continue;
                    }
                    let mut c = code;
                    for m in on[i + 1..].iter().take_while(|m| attr(m) & V9938_CC != 0) {
                        if bit(m, x) {
                            c |= attr(m) & 15;
                        }
                    }
                    out.set(Point::new(x, y), Px::from(c));
                    break;
                }
            }
        }
        out
    }

    /// Projet `machine/hw-composite` (V9938/V9958) dont le sprite 0 est `s`.
    fn v9938_project(machine: &str, s: &Sprite) -> Project {
        let (_, mode) = find_mode(machine, "hw-composite").unwrap();
        let mut p = Project::new(
            "g",
            machine,
            "hw-composite",
            default_palette(mode),
            s.size,
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0] = s.clone();
        p
    }

    /// Sprites matériels exportés de la frame 0 de `s` (`decompose`).
    fn v9938_export(machine: &str, s: &Sprite) -> Result<Vec<LayerFrame>, Vec<Diagnostic>> {
        let (_, mode) = find_mode(machine, "hw-composite").unwrap();
        let p = v9938_project(machine, s);
        decompose(mode, &p, s, &s.animations[0].frames[0], Location::default())
    }

    fn v9938_grid_of(s: &Sprite) -> Vec<(usize, u8, u8)> {
        grid_sprites(V9938, s.layers.as_ref().unwrap(), s)
            .iter()
            .map(|g| (g.rank, g.col, g.row))
            .collect()
    }

    #[test]
    fn v9938_grid_tile_follows_the_image_size_and_profile() {
        for (size, tile) in [
            ((8, 8), 8),
            ((16, 16), 16),
            ((32, 32), 16),
            ((64, 16), 16),
            ((24, 16), 8),
            ((256, 208), 16),
        ] {
            let size = Size::new(size.0, size.1);
            assert_eq!(
                V9938.grid_tile(size),
                Some(Size::new(tile, tile)),
                "{size:?}"
            );
        }
        assert!(!V9938.is_multi_tile(Size::new(16, 16)));
        assert!(V9938.is_multi_tile(Size::new(32, 16)));
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            let (_, mode) = find_mode(machine, "hw-composite").unwrap();
            for ok in [(8, 8), (16, 16), (24, 8), (128, 16), (256, 208)] {
                assert!(mode.size_rule.accepts(Size::new(ok.0, ok.1)), "{ok:?}");
            }
            for bad in [(12, 16), (16, 20), (264, 16), (16, 216)] {
                assert!(!mode.size_rule.accepts(Size::new(bad.0, bad.1)), "{bad:?}");
            }
            // Le mode simple reste 8×8 ou 16×16.
            let (_, simple) = find_mode(machine, "hw-sprite-m2").unwrap();
            assert!(!simple.size_rule.accepts(Size::new(32, 16)));
        }
    }

    /// Les couleurs se choisissent tuile par tuile : deux tuiles d'une même
    /// ligne ont chacune leur table, un seul plan suffit là où il en faudrait
    /// deux pour toute la largeur.
    #[test]
    fn v9938_grid_line_colours_are_chosen_tile_by_tile() {
        let s = grid_sprite(
            Size::new(32, 16),
            &[m2(1, V9938Combine::Overlay)],
            &[(0, 0, 5), (31, 0, 9), (3, 7, 2)],
        );
        let stack = s.layers.clone().unwrap();
        let f = &s.animations[0].frames[0];
        let d = decompose_sprite_frame(V9938, &stack, &s, f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(d.layers[0].line_attrs.len(), 2 * 16);
        assert_eq!(d.layers[0].line_attr(Point::new(0, 0)), 5);
        assert_eq!(d.layers[0].line_attr(Point::new(16, 0)), 9);
        assert_eq!(hardware_indices(&d, f, |_| true), f.pixels);
        let layers = v9938_export("msx2", &s).unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].line_attrs.len(), 16);
        assert_eq!((layers[0].line_attrs[0], layers[1].line_attrs[0]), (5, 9));
        assert_eq!(layers[0].line_attrs[7], 2);
        assert_eq!(layers[1].offset, Point::new(16, 0));
        assert_eq!(vdp_mode2(&layers, s.size), f.pixels);
        // Une image d'une seule tuile garde un octet par ligne.
        let one = grid_sprite(Size::new(16, 16), &[m2(1, V9938Combine::Overlay)], &[]);
        let d = decompose_frame(
            V9938,
            one.layers.as_ref().unwrap(),
            &one.animations[0].frames[0],
        );
        assert_eq!(d.layers[0].line_attrs.len(), 16);
    }

    /// Numérotation case par case, plan de base en tête ; en OU, la tuile du
    /// plan de base d'une case occupée est gardée même vide ; les tuiles
    /// vides des autres plans et les cases vides sont omises.
    #[test]
    fn v9938_grid_numbers_cell_by_cell_and_keeps_the_or_base() {
        // 48×16, OU 1, 2, 4 : case 0 codes 3 (plans 1 et 2), case 1 vide,
        // case 2 code 4 seul (plan 3 ; plan de base vide mais gardé).
        let s = grid_sprite(
            Size::new(48, 16),
            &[
                m2(1, V9938Combine::OrCode(1)),
                m2(2, V9938Combine::OrCode(2)),
                m2(3, V9938Combine::OrCode(4)),
            ],
            &[(2, 2, 3), (40, 5, 4)],
        );
        assert_eq!(
            v9938_grid_of(&s),
            vec![(0, 0, 0), (1, 0, 0), (0, 2, 0), (2, 2, 0)]
        );
        let layers = v9938_export("msx2plus", &s).unwrap();
        let cc: Vec<bool> = layers
            .iter()
            .map(|l| l.line_attrs[5] & V9938_CC != 0)
            .collect();
        assert_eq!(cc, vec![false, true, false, true]);
        assert_eq!(vdp_mode2(&layers, s.size), s.animations[0].frames[0].pixels);
        // Superposition : pas de tuile de base imposée.
        let o = grid_sprite(
            Size::new(48, 16),
            &[m2(1, V9938Combine::Overlay), m2(2, V9938Combine::Overlay)],
            &[(2, 2, 3), (3, 2, 7), (40, 5, 4)],
        );
        assert_eq!(v9938_grid_of(&o), vec![(0, 0, 0), (1, 0, 0), (0, 2, 0)]);
    }

    /// Le OU n'agit qu'entre sprites qui se recouvrent : deux cases voisines
    /// en OU ne se combinent pas, et une numérotation couche par couche
    /// casserait les groupes (le plan à CC = 1 de la case 0 suivrait le plan
    /// de base de la case 1).
    #[test]
    fn v9938_grid_or_groups_do_not_mix_between_cells() {
        let s = grid_sprite(
            Size::new(32, 16),
            &[
                m2(1, V9938Combine::OrCode(1)),
                m2(2, V9938Combine::OrCode(2)),
                m2(3, V9938Combine::OrCode(4)),
                m2(4, V9938Combine::OrCode(8)),
            ],
            &[(0, 0, 3), (15, 0, 15), (16, 0, 12), (31, 0, 1), (20, 9, 6)],
        );
        let f = &s.animations[0].frames[0];
        let stack = s.layers.clone().unwrap();
        let d = decompose_sprite_frame(V9938, &stack, &s, f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(hardware_indices(&d, f, |_| true), f.pixels);
        let layers = v9938_export("msx-turbo-r", &s).unwrap();
        let cells: Vec<_> = layers.iter().map(|l| (l.rank, l.cell)).collect();
        assert_eq!(
            cells,
            vec![
                (0, Some((0, 0))),
                (1, Some((0, 0))),
                (2, Some((0, 0))),
                (3, Some((0, 0))),
                (0, Some((1, 0))),
                (1, Some((1, 0))),
                (2, Some((1, 0))),
                (3, Some((1, 0))),
            ]
        );
        assert_eq!(vdp_mode2(&layers, s.size), f.pixels);
        // Contre-épreuve : les mêmes sprites rangés couche par couche
        // donnent une autre image (le OU de la case 0 est perdu).
        let mut by_layer = layers.clone();
        by_layer.sort_by_key(|l| l.rank);
        assert_ne!(vdp_mode2(&by_layer, s.size), f.pixels);
    }

    /// 8 sprites par ligne (plans à CC = 1 compris) : 8 tuiles sur une
    /// rangée passent, une 9ᵉ est refusée, cachée par l'aperçu et effacée
    /// par la réparation ; 32 sprites en tout.
    #[test]
    fn v9938_grid_eight_per_line_and_32_in_total() {
        let loc = Location::default();
        let overlay = [m2(1, V9938Combine::Overlay), m2(2, V9938Combine::Overlay)];
        // 128×16 : 8 tuiles d'un plan sur la rangée.
        let eight: Vec<(i32, i32, Px)> = (0..8).map(|c| (16 * c, 4, 3)).collect();
        let ok = grid_sprite(Size::new(128, 16), &overlay, &eight);
        let stack = ok.layers.clone().unwrap();
        assert!(grid_diagnostics(V9938, &stack, &ok, loc).is_empty());
        let layers = v9938_export("msx2", &ok).unwrap();
        assert_eq!(layers.len(), 8);
        assert_eq!(
            vdp_mode2(&layers, ok.size),
            ok.animations[0].frames[0].pixels
        );
        // Une 2ᵉ couleur sur la ligne 4 de la tuile 7 : 9 sprites sur la rangée.
        let mut nine = eight.clone();
        nine.push((113, 4, 9));
        let bad = grid_sprite(Size::new(128, 16), &overlay, &nine);
        let d = grid_diagnostics(V9938, &stack, &bad, loc);
        let line = d.iter().find(|d| d.code == "compose.grid-line").unwrap();
        assert_eq!(line.location.region, Some(Rect::new(0, 0, 128, 16)));
        assert!(line.message.contains("que 8 par ligne"), "{}", line.message);
        assert!(v9938_export("msx2", &bad).is_err());
        let f = &bad.animations[0].frames[0];
        let dd = decompose_sprite_frame(V9938, &stack, &bad, f);
        assert!(
            dd.issues
                .iter()
                .any(|i| i.problem.code() == "compose.grid-line")
        );
        let fixed = repair_sprite(V9938, &stack, &bad, f).unwrap();
        assert_eq!(fixed.frame.pixels.get(Point::new(113, 4)), Some(0));
        assert_eq!(fixed.frame.pixels.get(Point::new(112, 4)), Some(3));
        // 32 sprites : 8×4 rangées passent, une tuile de plus non.
        let mut all: Vec<(i32, i32, Px)> = Vec::new();
        for r in 0..4 {
            for c in 0..8 {
                all.push((16 * c, 16 * r, 1));
            }
        }
        let full = grid_sprite(Size::new(128, 80), &overlay, &all);
        assert!(grid_diagnostics(V9938, &stack, &full, loc).is_empty());
        all.push((0, 64, 2));
        let over = grid_sprite(Size::new(128, 80), &overlay, &all);
        let d = grid_diagnostics(V9938, &stack, &over, loc);
        assert!(d.iter().any(|d| d.code == "compose.grid-budget"), "{d:?}");
        let (_, mode) = find_mode("msx2", "hw-composite").unwrap();
        assert_eq!(channels(mode, &over), 33);
    }

    fn arb_stack() -> impl Strategy<Value = LayerStack> {
        // Couche multicolore présente ou non, à une position quelconque,
        // 0 à 3 couches haute résolution de rangs distincts.
        (any::<bool>(), 0usize..4, 0usize..4).prop_map(|(mc, n, pos)| {
            let mut kinds: Vec<LayerKind> = (1..=n as u8).map(hires).collect();
            if mc || kinds.is_empty() {
                kinds.insert(pos.min(kinds.len()), LayerKind::C64Multicolor);
            }
            LayerStack::new(kinds)
        })
    }

    proptest! {
        /// Pour toute frame **valide**, l'empilement matériel des couches
        /// décomposées redonne l'image composée ; pour toute frame, la
        /// réparation donne une frame valide.
        #[test]
        fn hardware_image_equals_valid_composed_image(
            stack in arb_stack(),
            seed in prop::collection::vec(0u32..8, 24 * 21),
        ) {
            let f = Frame::from_parts(
                Raster::from_fn(Size::new(24, 21), |p| seed[(p.y * 24 + p.x) as usize]).unwrap(),
                None,
            ).unwrap();
            let d = decompose_frame(RULE, &stack, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair(RULE, &stack, &f).map_or(f, |r| r.frame);
            let d2 = decompose_frame(RULE, &stack, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
        }

        /// Même propriété pour une grille × couches du C64 (72×42, 6 tuiles
        /// par couche, budget de 8 sprites souvent dépassé) : décomposition
        /// d'une frame d'un sprite, réparation comprise.
        #[test]
        fn grid_hardware_image_equals_valid_composed_image(
            stack in arb_stack(),
            seed in prop::collection::vec(0u32..8, 72 * 42),
            blank in prop::collection::vec(any::<bool>(), 6),
        ) {
            let size = Size::new(72, 42);
            // Tuiles vidées au hasard, pour que le budget soit tantôt tenu.
            let pixels = Raster::from_fn(size, |p| {
                let cell = (p.y / 21 * 3 + p.x / 24) as usize;
                if blank[cell] { 0 } else { seed[(p.y * 72 + p.x) as usize] }
            }).unwrap();
            let mut sprite = Sprite::new("g", size, 0).unwrap();
            sprite.layers = Some(stack.clone());
            sprite.animations[0].frames[0] = Frame::from_parts(pixels, None).unwrap();
            let f = sprite.animations[0].frames[0].clone();
            let d = decompose_sprite_frame(RULE, &stack, &sprite, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair_sprite(RULE, &stack, &sprite, &f).map_or(f, |r| r.frame);
            sprite.animations[0].frames[0] = fixed.clone();
            let d2 = decompose_sprite_frame(RULE, &stack, &sprite, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
        }

        /// Même propriété pour les plans du TMS9918A (1 à 6 plans de rangs
        /// distincts dans un ordre quelconque, index 0 à 8).
        #[test]
        fn tms_hardware_image_equals_valid_composed_image(
            slots in prop::sample::subsequence((1u8..=8).collect::<Vec<_>>(), 1..=6).prop_shuffle(),
            seed in prop::collection::vec(0u32..9, 16 * 16),
        ) {
            let stack = LayerStack::new(slots.into_iter().map(plan));
            let f = Frame::from_parts(
                Raster::from_fn(Size::new(16, 16), |p| seed[(p.y * 16 + p.x) as usize]).unwrap(),
                None,
            ).unwrap();
            let d = decompose_frame(TMS, &stack, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair(TMS, &stack, &f).map_or(f, |r| r.frame);
            let d2 = decompose_frame(TMS, &stack, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
        }

        /// Même propriété pour une grille × couches du TMS9918A (48×32, 6
        /// tuiles de 16×16, 1 à 6 plans, tuiles vidées au hasard) : budgets
        /// par ligne tantôt tenus, tantôt dépassés ; la réparation donne
        /// toujours une frame valide.
        #[test]
        fn tms_grid_hardware_image_equals_valid_composed_image(
            slots in prop::sample::subsequence((1u8..=8).collect::<Vec<_>>(), 1..=6).prop_shuffle(),
            seed in prop::collection::vec(0u32..9, 48 * 32),
            blank in prop::collection::vec(any::<bool>(), 6),
        ) {
            let size = Size::new(48, 32);
            let stack = LayerStack::new(slots.into_iter().map(plan));
            let pixels = Raster::from_fn(size, |p| {
                let cell = (p.y / 16 * 3 + p.x / 16) as usize;
                if blank[cell] { 0 } else { seed[(p.y * 48 + p.x) as usize] }
            }).unwrap();
            let mut sprite = Sprite::new("g", size, 0).unwrap();
            sprite.layers = Some(stack.clone());
            sprite.animations[0].frames[0] = Frame::from_parts(pixels, None).unwrap();
            let f = sprite.animations[0].frames[0].clone();
            let d = decompose_sprite_frame(TMS, &stack, &sprite, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair_sprite(TMS, &stack, &sprite, &f).map_or(f, |r| r.frame);
            sprite.animations[0].frames[0] = fixed.clone();
            let d2 = decompose_sprite_frame(TMS, &stack, &sprite, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
            prop_assert!(grid_diagnostics(TMS, &stack, &sprite, Location::default()).is_empty());
        }

        /// Même propriété pour les tuiles du Spectrum Next en 4 bits (32×32,
        /// offsets quelconques, tuiles omises ou non, index 0 à 63).
        #[test]
        fn next_hardware_image_equals_valid_composed_image(
            offsets in prop::collection::vec(0u8..4, 4),
            omit in prop::collection::vec(any::<bool>(), 4),
            seed in prop::collection::vec(0u32..64, 32 * 32),
        ) {
            let mut tiles: Vec<(u8, u8, u8)> = (0..4u8)
                .filter(|&i| i == 0 || !omit[usize::from(i)])
                .map(|i| (i % 2, i / 2, offsets[usize::from(i)]))
                .collect();
            let n = tiles.len();
            tiles.rotate_left(usize::from(offsets[0]) % n);
            let stack = next_stack(&tiles, omit[0]);
            let f = Frame::from_parts(
                Raster::from_fn(Size::new(32, 32), |p| seed[(p.y * 32 + p.x) as usize]).unwrap(),
                None,
            ).unwrap();
            let d = decompose_frame(NEXT4, &stack, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair(NEXT4, &stack, &f).map_or(f, |r| r.frame);
            let d2 = decompose_frame(NEXT4, &stack, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
        }

        /// Même propriété pour les méta-sprites juxtaposés (RP6502 4 bits,
        /// image 72×40 : tuiles de 64×64 et du bord, omises ou non, dans un
        /// ordre quelconque ; index 0 à 15).
        #[test]
        fn meta_sprite_hardware_image_equals_valid_composed_image(
            omit in prop::collection::vec(any::<bool>(), 4),
            turn in 0usize..4,
            seed in prop::collection::vec(0u32..16, 72 * 40),
        ) {
            let mut kinds: Vec<LayerKind> = stack_tiles(&tile_grid(RP4, Size::new(72, 40)))
                .into_iter()
                .enumerate()
                .filter(|&(i, _)| i == 0 || !omit[i])
                .map(|(_, (c, r))| tile(c, r))
                .collect();
            let n = kinds.len();
            kinds.rotate_left(turn % n);
            let stack = LayerStack::new(kinds);
            let f = Frame::from_parts(
                Raster::from_fn(Size::new(72, 40), |p| seed[(p.y * 72 + p.x) as usize]).unwrap(),
                None,
            ).unwrap();
            let d = decompose_frame(RP4, &stack, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair(RP4, &stack, &f).map_or(f, |r| r.frame);
            let d2 = decompose_frame(RP4, &stack, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
        }

        /// Grille × couches du V9938 (48×32, 6 tuiles de 16×16, trois
        /// techniques, tuiles vidées au hasard) : sans problème, l'aperçu
        /// matériel **et** le modèle indépendant du VDP appliqué aux sprites
        /// exportés redonnent l'image ; la réparation donne toujours une
        /// frame valide.
        #[test]
        fn v9938_grid_hardware_image_equals_valid_composed_image(
            technique in 0u8..3,
            n in 1u8..=4,
            fixed in prop::collection::vec(1u8..16, 4),
            seed in prop::collection::vec(0u32..16, 48 * 32),
            blank in prop::collection::vec(any::<bool>(), 6),
            sparse in 0u32..4,
        ) {
            let size = Size::new(48, 32);
            let stack = match technique {
                0 => uniform(n, V9938Combine::Overlay),
                1 => or_codes(&fixed[..usize::from(n)]),
                _ => uniform(n, V9938Combine::OrFree),
            };
            let pixels = Raster::from_fn(size, |p| {
                let cell = (p.y / 16 * 3 + p.x / 16) as usize;
                let v = seed[(p.y * 48 + p.x) as usize];
                // Pixels clairsemés : moins de couleurs par ligne de tuile.
                if blank[cell] || v % 4 < sparse { 0 } else { v }
            }).unwrap();
            let mut sprite = Sprite::new("g", size, 0).unwrap();
            sprite.layers = Some(stack.clone());
            sprite.animations[0].frames[0] = Frame::from_parts(pixels, None).unwrap();
            let f = sprite.animations[0].frames[0].clone();
            let d = decompose_sprite_frame(V9938, &stack, &sprite, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair_sprite(V9938, &stack, &sprite, &f).map_or(f, |r| r.frame);
            sprite.animations[0].frames[0] = fixed.clone();
            let d2 = decompose_sprite_frame(V9938, &stack, &sprite, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels.clone());
            if grid_diagnostics(V9938, &stack, &sprite, Location::default()).is_empty() {
                let layers = v9938_export("msx2", &sprite).unwrap();
                prop_assert_eq!(vdp_mode2(&layers, size), fixed.pixels);
            }
        }

        /// Même propriété pour les plans du V9938, dans les trois techniques
        /// (1 à 4 plans en OU, 1 à 8 en superposition ; codes 0 à 15).
        #[test]
        fn v9938_hardware_image_equals_valid_composed_image(
            technique in 0u8..3,
            n in 1u8..=8,
            fixed in prop::collection::vec(1u8..16, 4),
            seed in prop::collection::vec(0u32..16, 16 * 16),
        ) {
            let stack = match technique {
                0 => uniform(n, V9938Combine::Overlay),
                1 => or_codes(&fixed[..usize::from(n.min(4))]),
                _ => uniform(n.min(4), V9938Combine::OrFree),
            };
            let f = Frame::from_parts(
                Raster::from_fn(Size::new(16, 16), |p| seed[(p.y * 16 + p.x) as usize]).unwrap(),
                None,
            ).unwrap();
            let d = decompose_frame(V9938, &stack, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair(V9938, &stack, &f).map_or(f, |r| r.frame);
            let d2 = decompose_frame(V9938, &stack, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
        }
    }
}
