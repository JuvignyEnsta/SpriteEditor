//! Commodore 64 — sprites matériels du VIC-II (MOS 6567/6569).
//!
//! Règles (référence `c64-vic`, voir `docs/hardware/verification.md`) :
//!
//! - 8 sprites matériels de **24×21** pixels, 63 octets de données (3 octets
//!   par ligne, bit de poids fort = pixel de gauche), stockés dans des blocs
//!   de 64 octets ;
//! - **haute résolution** : 1 bit par pixel ; `0` = transparent, `1` =
//!   couleur propre du sprite (`$D027+n`) ;
//! - **multicolore** (bit du sprite dans `$D01C`) : paires de bits, 12×21
//!   pixels deux fois plus larges ; `00` transparent, `01` = multicolore 0
//!   partagé (`$D025`), `10` = couleur propre (`$D027+n`), `11` = multicolore
//!   1 partagé (`$D026`).
//!
//! Correction du cahier : le mode multicolore est un réglage **par sprite**,
//! il ne s'obtient pas « en regroupant les sprites par paire » ; la
//! superposition de deux sprites est une technique distincte (mode composé
//! `hw-composite` ci-dessous). La « couleur 0 » transparente est le **motif
//! de bits** `0`/`00`, pas la couleur noire n° 0 de la palette.
//!
//! ## Mode composé (`hw-composite`, ADR-055)
//!
//! Un sprite composé superpose, à la **même position** et avec le **même
//! agrandissement**, au plus une couche multicolore et des couches haute
//! résolution, 8 sprites matériels au plus (« only display up to 8 sprites
//! within one raster line », vic-ii.txt § 3.8.1). Le sprite de plus petit
//! numéro est devant (« Sprite 0 has the highest and sprite 7 the lowest
//! priority », § 3.8.2 ; C64-Wiki : « a sprite with a lower number will
//! always overlap […] a sprite with a higher number »). L'image est dessinée
//! en pixels haute résolution (24×21) dans une palette de 11 index :
//!
//! | index | couche | registre |
//! |---|---|---|
//! | 0 | — | transparent |
//! | 1, 2, 3 | multicolore | `$D025` (partagé), `$D027+n` (propre), `$D026` (partagé) |
//! | 3 + k | haute résolution de rang k (1 ≤ k ≤ 7) | `$D027+n` (propre) |
//!
//! Les règles de décomposition sont dans [`crate::compose`]. Un sprite sans
//! couches (`layers` absent) est un sprite multicolore simple : la
//! conversion depuis `hw-multicolor` est donc sans perte.
//!
//! ## Grille × couches (ADR-073)
//!
//! L'image d'un sprite composé peut mesurer un **multiple** de 24×21 pixels
//! (jusqu'à 192×168). Chaque couche couvre toute l'image et se découpe en
//! tuiles de 24×21 depuis le coin supérieur gauche ; chaque tuile non vide
//! (dans au moins une frame du sprite) est un sprite matériel, placé en
//! `X + 24·colonne`, `Y + 21·ligne` (×2 avec l'agrandissement `$D01D`/
//! `$D017`, commun à toutes les tuiles), avec la couleur propre de sa couche.
//! Les numéros sont attribués couche par couche, de l'avant vers l'arrière :
//! toute tuile d'une couche est devant toute tuile des couches suivantes.
//! Le total des tuiles de toutes les couches ne dépasse pas 8 ; le VIC-II
//! n'a pas d'autre limite par ligne (« only display up to 8 sprites within
//! one raster line », § 3.8.1, est déjà le nombre total de sprites). Les X
//! sont sur 9 bits (bit 8 dans `$D010`), par tuile.
//!
//! Couleurs RGB : palette « Pepto » (approximation courante du signal
//! VIC-II).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

const fn c(code: u32, name: &'static str, rgb: u32) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::from_rgb24(rgb),
    }
}

/// Palette physique (codes 0–15 du VIC-II).
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x000000),
    c(1, ts!("blanc"), 0xFFFFFF),
    c(2, ts!("rouge"), 0x68372B),
    c(3, ts!("cyan"), 0x70A4B2),
    c(4, ts!("violet"), 0x6F3D86),
    c(5, ts!("vert"), 0x588D43),
    c(6, ts!("bleu"), 0x352879),
    c(7, ts!("jaune"), 0xB8C76F),
    c(8, ts!("orange"), 0x6F4F25),
    c(9, ts!("marron"), 0x433900),
    c(10, ts!("rouge clair"), 0x9A6759),
    c(11, ts!("gris foncé"), 0x444444),
    c(12, ts!("gris moyen"), 0x6C6C6C),
    c(13, ts!("vert clair"), 0x9AD284),
    c(14, ts!("bleu clair"), 0x6C5EB5),
    c(15, ts!("gris clair"), 0x959595),
];

/// Rôles des index en haute résolution : 0 transparent, 1 couleur propre.
pub const HIRES_ROLES: &[SlotRole] = &[SlotRole::Transparent, SlotRole::PerSprite];

/// Rôles des index en multicolore (index = valeur de la paire de bits).
pub const MULTI_ROLES: &[SlotRole] = &[
    SlotRole::Transparent,
    SlotRole::Shared,
    SlotRole::PerSprite,
    SlotRole::Shared,
];

/// Rôles des index du mode composé (voir le tableau du module) : 0
/// transparent ; 1 et 3 partagés (`$D025`, `$D026`) ; 2 et 4 à 10 propres à
/// chaque sprite matériel (`$D027+n`).
pub const COMPOSITE_ROLES: &[SlotRole] = &[
    SlotRole::Transparent,
    SlotRole::Shared,
    SlotRole::PerSprite,
    SlotRole::Shared,
    SlotRole::PerSprite,
    SlotRole::PerSprite,
    SlotRole::PerSprite,
    SlotRole::PerSprite,
    SlotRole::PerSprite,
    SlotRole::PerSprite,
    SlotRole::PerSprite,
];

/// Nombre de sprites matériels du VIC-II, donc de couches d'un sprite
/// composé (et de tuiles non vides en tout dans une grille × couches).
pub const SPRITE_COUNT: u8 = 8;

/// Tuile d'une grille × couches du mode composé (ADR-073) : la taille d'un
/// sprite matériel, 24×21 pixels haute résolution (12×21 paires pour la
/// couche multicolore).
pub const GRID_TILE: Size = Size::new(24, 21);

const LIMITS: HardwareLimits = HardwareLimits {
    max_sprites: Some(8),
    max_per_line: None,
    uniform_size: false,
    or_combine: false,
    notes: ts!(
        "Les 8 sprites peuvent partager une même ligne ; au-delà, multiplexage \
            logiciel. Agrandissement ×2 horizontal/vertical indépendant ($D01D/$D017)."
    ),
};

/// Modes du C64.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "hw-hires",
        name: ts!("Sprite matériel haute résolution 24×21"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(320, 200)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: 2,
            rule: PaletteRule::Roles(HIRES_ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Fixed(Size::new(24, 21)),
        default_size: Size::new(24, 21),
        grid: Size::new(8, 21),
        constraints: &[],
        limits: Some(LIMITS),
        default_palette: &[0, 1],
        support: SupportLevel::NativeExport,
        notes: ts!("Index 0 = transparent (bit 0) ; index 1 = couleur propre du sprite ($D027+n)."),
        references: &["c64-vic"],
        composition: None,
    },
    ModeProfile {
        id: "hw-multicolor",
        name: ts!("Sprite matériel multicolore 12×21 (pixels doubles)"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(160, 200)),
        pixel_aspect: PixelAspect::WIDE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: 4,
            rule: PaletteRule::Roles(MULTI_ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Fixed(Size::new(12, 21)),
        default_size: Size::new(12, 21),
        grid: Size::new(4, 21),
        constraints: &[],
        limits: Some(LIMITS),
        default_palette: &[0, 11, 1, 12],
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Index = paire de bits : 0 transparent, 1 = $D025 (partagé), \
                2 = $D027+n (propre au sprite), 3 = $D026 (partagé)."
        ),
        references: &["c64-vic"],
        composition: None,
    },
    ModeProfile {
        id: "hw-composite",
        name: ts!("Sprites matériels composés (multicolore + couches haute résolution)"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(320, 200)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: 11,
            rule: PaletteRule::Roles(COMPOSITE_ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::TileMultiple {
            tile: GRID_TILE,
            large_tile: None,
            max: Size::new(192, 168),
            max_tiles: SPRITE_COUNT as u32,
            max_per_row: SPRITE_COUNT as u32,
        },
        default_size: GRID_TILE,
        grid: Size::new(2, 21),
        constraints: &[],
        limits: Some(LIMITS),
        default_palette: &[0, 11, 1, 12, 0, 1, 7, 2, 5, 6, 4],
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Image en pixels haute résolution, 24×21 ou multiple de 24×21 (grille de tuiles, 192×168 \
                au plus). Index 0 transparent ; 1, 2, 3 = couche multicolore ($D025 partagé, $D027+n \
                propre, $D026 partagé), dont les deux pixels d'une paire ont la même valeur ; 3 + k = \
                couche haute résolution k ($D027+n propre). Chaque couche couvre toute l'image ; \
                chacune de ses tuiles de 24×21 non vides est un sprite matériel (8 au plus en tout), \
                placé à la position de l'objet + (24·colonne, 21·ligne), numéroté couche par couche, \
                le plus petit numéro devant ; même agrandissement pour tous."
        ),
        references: &["c64-vic"],
        composition: Some(CompositionRule::C64MulticolorHires {
            max_sprites: SPRITE_COUNT,
        }),
    },
];
