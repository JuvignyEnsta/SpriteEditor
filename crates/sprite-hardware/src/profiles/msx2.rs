//! MSX2 (VDP Yamaha V9938) — sprites matériels en mode 2 et sprites
//! logiciels dans les modes bitmap SCREEN 5 à 8.
//!
//! Règles des sprites matériels (référence `v9938`, voir
//! `docs/hardware/verification.md`) :
//!
//! - 32 sprites, **8 par ligne de balayage**, taille 8×8 ou 16×16 commune
//!   (registre de mode), agrandissement ×2 global ;
//! - **une couleur par ligne de sprite** : table de couleurs de 16 octets par
//!   sprite (bit 7 EC, bit 6 CC, bit 5 IC, bits 3–0 code couleur) ;
//! - code couleur 0 = transparent ;
//! - palette de 16 entrées choisies parmi 512 couleurs (3 bits par
//!   composante). Code matériel : `r << 6 | g << 3 | b` (0–7 chacun).
//!
//! Combinaison des couleurs par OU (bit CC, MSX2 Technical Handbook, ch. 4,
//! § 5.3.2, figure 4.68) : gérée dans les scènes (case « OU » des
//! placements, ADR-018) et dans le mode composé `hw-composite` (ADR-057).
//! Non géré : décalage EC (32 pixels à gauche), bit IC (collisions).
//!
//! ## Mode composé (`hw-composite`, ADR-057)
//!
//! Un objet est formé de plusieurs plans du mode 2 à la **même position**
//! ([`HW_COMPOSITE_M2`]) ; l'image est dessinée en codes de couleur (0
//! transparent, 1 à 15) et la décomposition ([`crate::compose`]) donne, pour
//! chaque plan, son motif et sa table de couleurs (code et bit CC par ligne).
//! Deux techniques, au choix pour chaque sprite :
//!
//! - **superposition** (CC = 0) : N plans donnent N couleurs par ligne, le
//!   plus petit numéro devant ;
//! - **OU** (CC = 1 sur les plans qui suivent le plan de base) : là où les
//!   plans se recouvrent, le VDP affiche le OU de leurs codes ; avec des
//!   codes 1, 2, 4 et 8, 4 plans donnent les 15 couleurs sur chaque ligne.
//!   Les codes sont fixes pour tout le sprite ou choisis ligne par ligne.
//!
//! Chaque plan est un sprite : N plans comptent N sprites sur chaque ligne de
//! l'objet (8 au plus par ligne, plans à CC = 1 compris). Un sprite sans
//! couches (`layers` absent) est un plan unique superposé : la conversion
//! depuis `hw-sprite-m2` est sans perte. Le MSX2+ et le turbo R (V9958)
//! reprennent ce mode tel quel.
//!
//! ## Grille × couches (ADR-075)
//!
//! L'image d'un sprite composé peut mesurer un **multiple** de 8×8 pixels
//! (jusqu'à 256×208, la plus grande hauteur multiple de 16 qui tienne dans
//! les 212 lignes de SCREEN 5 à 8). Elle est découpée en tuiles de la taille
//! des sprites du VDP : **16×16** si les deux dimensions sont multiples de
//! 16, **8×8** sinon (taille globale, bit SI de R#1 ; l'agrandissement, bit
//! MAG, reste distinct et double tous les décalages). Chaque plan couvre
//! toute l'image ; chacune de ses tuiles non vides (dans au moins une frame)
//! est un sprite matériel avec **sa propre** table de couleurs de 16 octets
//! (la décomposition par ligne se fait tuile par tuile), placé en
//! `X + T·colonne`, `Y + T·ligne`. Les numéros sont attribués **case par
//! case** (ligne par ligne), puis plan par plan dans la case : un groupe OU
//! est formé des tuiles d'une même case, plan de base (CC = 0) en tête, car
//! un plan à CC = 1 prend la priorité du plan à CC = 0 de numéro inférieur
//! le plus proche (MSX2 Technical Handbook, ch. 4, § 5.3.2 ; openMSX,
//! `SpriteConverter::drawMode2`, ADR-057) ; numérotés couche par couche, les plans à CC = 1 de la première
//! case suivraient le plan de base de la dernière case et ne se combineraient
//! avec rien. En OU, la tuile du plan de base d'une case est gardée dès que
//! la case a une tuile occupée (sinon ses plans à CC = 1 pourraient se
//! trouver en tête de ligne, non affichés). Budgets du V9938 : 32 sprites en
//! tout et **8 par ligne**, plans à CC = 1 compris ; un sprite compte sur
//! toute sa plage verticale (openMSX, `SpriteChecker::checkSprites2` :
//! seule la plage de Y est testée, pas le motif ; constaté par
//! `sprite-verify msx2-composite`).
//!
//! Pièges de coordonnées de la table d'attributs (MSX2 Technical Handbook,
//! ch. 4, § 5.3.2 ; V9938 Technical Data Book), pour **chaque** tuile :
//! l'octet Y vaut la ligne du haut − 1 (comme en mode 1) ; c'est **216
//! (&D8)** qui arrête la lecture de la table en sprite mode 2 (« setting this
//! value to 216 (D8H) causes sprites after this sprite plane not to be
//! displayed »), et non 208 comme en mode 1 : une tuile dont la ligne du haut
//! serait 217 (ou −39) doit être cachée autrement (octet Y = 217 : ligne
//! 218, sous les 212 lignes ; erreur de scène `scene.v9938-y216`) ; X tient
//! sur 8 bits ; le bit EC est dans l'octet de couleur de **chaque ligne**
//! (non géré). La table de couleurs d'un sprite est placée 512 octets avant
//! la table d'attributs, 16 octets par sprite, dans l'ordre des numéros.
//!
//! Modes bitmap (référence `v9938-bitmap`) : page 0 de la VRAM, lignes
//! consécutives, adresse d'un octet `y × octets_par_ligne + x / pixels_par_octet`
//! (moins de 64 Kio : `&0000–&D3FF` au plus) :
//!
//! | Mode | VDP | Écran | Couleurs | Octet |
//! |---|---|---|---|---|
//! | SCREEN 5 | Graphic 4 | 256×212 | 16 parmi 512 | 2 pixels, quartet fort = gauche ; 128 octets/ligne |
//! | SCREEN 6 | Graphic 5 | 512×212 | 4 parmi 512 | 4 pixels, bits 7–6 = gauche ; 128 octets/ligne |
//! | SCREEN 7 | Graphic 6 | 512×212 | 16 parmi 512 | 2 pixels, quartet fort = gauche ; 256 octets/ligne |
//! | SCREEN 8 | Graphic 7 | 256×212 | 256 fixes | 1 pixel `GGGRRRBB` ; 256 octets/ligne |
//!
//! SCREEN 8 n'a pas de palette : chaque octet est une couleur (vert et rouge
//! sur 3 bits, bleu sur 2) ; il est modélisé en couleur directe 3-3-2.
//! SCREEN 6 et 7 ont des pixels deux fois moins larges que hauts (512
//! colonnes sur la largeur de l'écran).

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r << 6 | g << 3 | b
}

/// Palette par défaut du V9938 au démarrage (valeurs R, G, B de 0 à 7).
pub const DEFAULT_PALETTE: &[u32] = &[
    rgb(0, 0, 0),
    rgb(0, 0, 0),
    rgb(1, 6, 1),
    rgb(3, 7, 3),
    rgb(1, 1, 7),
    rgb(2, 3, 7),
    rgb(5, 1, 1),
    rgb(2, 6, 7),
    rgb(7, 1, 1),
    rgb(7, 3, 3),
    rgb(6, 6, 1),
    rgb(6, 6, 4),
    rgb(1, 4, 1),
    rgb(6, 2, 5),
    rgb(5, 5, 5),
    rgb(7, 7, 7),
];

const SIZES: &[Size] = &[Size::new(8, 8), Size::new(16, 16)];

/// Palette physique du V9938 : 512 couleurs, 3 bits par composante.
const RGB333: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 3,
    g_bits: 3,
    b_bits: 3,
};

/// Mode bitmap indexé (SCREEN 5, 6, 7) : `inks` couleurs de la palette.
const fn bitmap_mode(
    id: &'static str,
    name: &'static str,
    screen_width: u32,
    inks: usize,
    pixels_per_byte: u32,
    notes: &'static str,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(screen_width, 212)),
        pixel_aspect: if screen_width == 512 {
            PixelAspect::TALL
        } else {
            PixelAspect::SQUARE
        },
        color: ColorModel::Indexed {
            physical: RGB333,
            max_entries: inks,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: pixels_per_byte,
            max: Size::new(screen_width, 212),
        },
        default_size: if screen_width == 512 {
            Size::new(32, 16)
        } else {
            Size::new(16, 16)
        },
        grid: Size::new(pixels_per_byte, 8),
        constraints: &[],
        limits: None,
        default_palette: if inks == 4 {
            DEFAULT_PALETTE.split_at(4).0
        } else {
            DEFAULT_PALETTE
        },
        support: SupportLevel::NativeExport,
        notes,
        references: &["v9938-bitmap", "v9938"],
        composition: None,
    }
}

/// Sprites matériels en mode 2 du V9938, identiques sur le V9958 du MSX2+
/// et du MSX turbo R : ces profils réutilisent cette constante.
pub const HW_SPRITE_M2: ModeProfile = ModeProfile {
    id: "hw-sprite-m2",
    name: ts!("Sprite matériel mode 2 (une couleur par ligne)"),
    kind: SpriteKind::Hardware,
    screen: Some(Size::new(256, 212)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Rgb {
            r_bits: 3,
            g_bits: 3,
            b_bits: 3,
        },
        max_entries: 16,
        rule: PaletteRule::Free,
    },
    transparency: Transparency::Index(0),
    size_rule: SizeRule::OneOf(SIZES),
    default_size: Size::new(16, 16),
    grid: Size::new(16, 1),
    constraints: &[Constraint::ColorsPerSpriteLine { max: 1 }],
    limits: Some(HardwareLimits {
        max_sprites: Some(32),
        max_per_line: Some(8),
        uniform_size: true,
        or_combine: true,
        notes: ts!(
            "Taille et agrandissement communs. Combinaison OU (bit CC) : dans les scènes (case « OU ») et dans le mode composé hw-composite."
        ),
    }),
    default_palette: DEFAULT_PALETTE,
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Index 0 = transparent ; chaque ligne du sprite n'utilise qu'une entrée de palette (1–15)."
    ),
    references: &["v9938"],
    composition: None,
};

/// Plans au plus d'un objet composé du mode 2 : 8, le nombre de sprites que le
/// V9938 affiche sur une ligne (MSX2 Technical Handbook, ch. 4, § 5.3.1).
pub const PER_LINE: u8 = 8;

/// Plans au plus d'un groupe OU : 4 (codes de couleur de 4 bits).
pub const MAX_OR_PLANES: u8 = 4;

/// Sprites du V9938 en sprite mode 2 : 32 (MSX2 Technical Handbook, ch. 4,
/// § 5.3).
pub const SPRITE_COUNT: u8 = 32;

/// Valeur de l'octet Y de la table d'attributs qui **arrête** la lecture de
/// la table en sprite mode 2 : 216 (&D8), et non 208 comme en mode 1 (MSX2
/// Technical Handbook, ch. 4, § 5.3.2 : « setting this value to 216 (D8H)
/// causes sprites after this sprite plane not to be displayed » ; constaté
/// dans msxec et openMSX par `sprite-verify msx2-composite`, cas de l'octet
/// Y 216, ADR-075). Sur 212 lignes, un octet Y de 208 désigne la ligne 209,
/// visible.
pub const Y_TERMINATOR: u8 = 216;

/// Octet Y de la table d'attributs d'un sprite du mode 2 dont la ligne du
/// haut à l'écran est `top` : `top − 1` modulo 256, comme en mode 1
/// ([`super::msx1::attribute_y`]).
///
/// ```
/// use sprite_hardware::profiles::msx2::{attribute_y, Y_TERMINATOR};
/// assert_eq!(attribute_y(0), 255);
/// assert_eq!(attribute_y(217), Y_TERMINATOR);
/// assert_eq!(attribute_y(-39), Y_TERMINATOR);
/// assert_ne!(attribute_y(209), Y_TERMINATOR); // 208 n'arrête rien en mode 2
/// ```
pub const fn attribute_y(top: i32) -> u8 {
    super::msx1::attribute_y(top)
}

/// Sprites matériels **composés** du mode 2 (ADR-057) : plans superposés ou
/// combinés par OU (bit CC), voir le commentaire du module et
/// [`crate::compose`]. Repris tel quel par le MSX2+ et le turbo R.
pub const HW_COMPOSITE_M2: ModeProfile = ModeProfile {
    id: "hw-composite",
    name: ts!("Sprites matériels composés mode 2 (plans superposés ou combinés par OU)"),
    constraints: &[],
    // Grille × couches (ADR-075) : multiple de 8×8, tuiles de 16×16 si les
    // deux dimensions en sont multiples ; 208 = plus grande hauteur multiple
    // de 16 dans les 212 lignes de SCREEN 5 à 8.
    size_rule: SizeRule::TileMultiple {
        tile: Size::new(8, 8),
        large_tile: Some(Size::new(16, 16)),
        max: Size::new(256, 208),
        max_tiles: SPRITE_COUNT as u32,
        max_per_row: PER_LINE as u32,
    },
    notes: ts!(
        "Image en codes de couleur (0 transparent, 1–15), répartie entre les plans ligne par ligne. Superposition : N plans = N couleurs par ligne, le plus petit numéro devant. OU (bit CC) : là où les plans se recouvrent, le VDP affiche le OU de leurs codes (codes 1, 2, 4, 8 : 15 couleurs avec 4 plans). Image de 8×8, de 16×16 ou multiple de 8×8 (grille de tuiles de 16×16 si les deux dimensions sont multiples de 16, sinon de 8×8 ; 256×208 au plus) : chaque tuile non vide d'un plan est un sprite matériel avec sa propre table de couleurs par ligne, numéroté case par case (plan de base puis plans en OU de la case). 32 sprites en tout et 8 par ligne : les tuiles occupées d'une même rangée, plans à CC = 1 compris."
    ),
    composition: Some(CompositionRule::V9938Planes {
        per_line: PER_LINE,
        max_or: MAX_OR_PLANES,
    }),
    ..HW_SPRITE_M2
};

/// Modes du MSX2 : sprites matériels (simples, puis composés), puis modes
/// bitmap logiciels.
pub const MODES: &[ModeProfile] = &[
    HW_SPRITE_M2,
    HW_COMPOSITE_M2,
    SCREEN5,
    SCREEN6,
    SCREEN7,
    SCREEN8,
];

/// SCREEN 5 (Graphic 4), repris par le MSX2+ et le MSX turbo R.
pub const SCREEN5: ModeProfile = bitmap_mode(
    "sw-screen5",
    ts!("Logiciel, SCREEN 5 (256×212, 16 couleurs parmi 512)"),
    256,
    16,
    2,
    ts!("Graphic 4 : 2 pixels par octet (largeur paire), 128 octets par ligne ; masque logiciel."),
);

/// SCREEN 6 (Graphic 5), repris par le MSX2+ et le MSX turbo R.
pub const SCREEN6: ModeProfile = bitmap_mode(
    "sw-screen6",
    ts!("Logiciel, SCREEN 6 (512×212, 4 couleurs parmi 512)"),
    512,
    4,
    4,
    ts!(
        "Graphic 5 : 4 pixels par octet (largeur multiple de 4), 128 octets par ligne ; masque logiciel."
    ),
);

/// SCREEN 7 (Graphic 6), repris par le MSX2+ et le MSX turbo R.
pub const SCREEN7: ModeProfile = bitmap_mode(
    "sw-screen7",
    ts!("Logiciel, SCREEN 7 (512×212, 16 couleurs parmi 512)"),
    512,
    16,
    2,
    ts!(
        "Graphic 6 : 2 pixels par octet (largeur paire), 256 octets par ligne ; 128 Kio de VRAM ; masque logiciel."
    ),
);

/// SCREEN 8 (Graphic 7), repris par le MSX2+ et le MSX turbo R (YJK coupé,
/// R#25 = 0).
pub const SCREEN8: ModeProfile = ModeProfile {
    id: "sw-screen8",
    name: ts!("Logiciel, SCREEN 8 (256×212, 256 couleurs fixes)"),
    kind: SpriteKind::Software,
    screen: Some(Size::new(256, 212)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Direct {
        r_bits: 3,
        g_bits: 3,
        b_bits: 2,
        alpha: false,
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Any {
        max: Size::new(256, 212),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(8, 8),
    constraints: &[],
    limits: None,
    default_palette: &[],
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Graphic 7 : un octet GGGRRRBB par pixel, 256 octets par ligne ; 128 Kio de VRAM ; masque logiciel."
    ),
    references: &["v9938-bitmap", "v9938"],
    composition: None,
};

/// Géométrie VRAM d'un mode bitmap : (pixels par octet, octets par ligne,
/// valeur du registre R#0). `None` pour un mode qui n'est pas bitmap.
///
/// R#0 porte les bits M5–M3 du mode : Graphic 4 = `&06`, Graphic 5 = `&08`,
/// Graphic 6 = `&0A`, Graphic 7 = `&0E` (V9938 Technical Data Book,
/// registres de mode).
pub fn bitmap_layout(mode_id: &str) -> Option<(u32, u32, u8)> {
    match mode_id {
        "sw-screen5" => Some((2, 128, 0x06)),
        "sw-screen6" => Some((4, 128, 0x08)),
        "sw-screen7" => Some((2, 256, 0x0A)),
        "sw-screen8" => Some((1, 256, 0x0E)),
        _ => None,
    }
}
