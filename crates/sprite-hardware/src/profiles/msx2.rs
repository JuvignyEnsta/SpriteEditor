//! MSX2 (VDP Yamaha V9938) — sprites matériels en mode 2.
//!
//! Règles (référence `v9938`, voir `docs/hardware/verification.md`) :
//!
//! - 32 sprites, **8 par ligne de balayage**, taille 8×8 ou 16×16 commune
//!   (registre de mode), agrandissement ×2 global ;
//! - **une couleur par ligne de sprite** : table de couleurs de 16 octets par
//!   sprite (bit 7 EC, bit 6 CC, bit 5 IC, bits 3–0 code couleur) ;
//! - code couleur 0 = transparent ;
//! - palette de 16 entrées choisies parmi 512 couleurs (3 bits par
//!   composante). Code matériel : `r << 6 | g << 3 | b` (0–7 chacun).
//!
//! Non géré pour l'instant : combinaison de couleurs par OU entre sprites
//! (bit CC), décalage EC.

use crate::model::*;
use sprite_core::{Size, Transparency};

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

/// Modes du MSX2.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "hw-sprite-m2",
    name: "Sprite matériel mode 2 (une couleur par ligne)",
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
        max_sprites: 32,
        max_per_line: Some(8),
        uniform_size: true,
        or_combine: true,
        notes: "Taille et agrandissement communs. Combinaison OU (CC) non gérée.",
    }),
    default_palette: DEFAULT_PALETTE,
    support: SupportLevel::NativeExport,
    notes: "Index 0 = transparent ; chaque ligne du sprite n'utilise qu'une entrée de palette (1–15).",
    references: &["v9938"],
}];
