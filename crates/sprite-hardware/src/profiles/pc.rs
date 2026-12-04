//! PC moderne : modes sans limite matérielle artificielle.
//!
//! Sert de profil de référence pour valider le noyau. Les seules règles sont
//! la quantification des composantes (RGB 16 bits 5-6-5) et la disponibilité
//! d'un canal alpha.

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

const MAX: Size = Size::new(4096, 4096);

/// Palette par défaut du mode indexé : 16 couleurs de départ (RGB 24 bits).
const DEFAULT_INDEXED: &[u32] = &[
    0x000000, 0xFFFFFF, 0x880000, 0xAAFFEE, 0xCC44CC, 0x00CC55, 0x0000AA, 0xEEEE77, 0xDD8855,
    0x664400, 0xFF7777, 0x333333, 0x777777, 0xAAFF66, 0x0088FF, 0xBBBBBB,
];

/// Modes du PC moderne.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "rgba32",
        name: ts!("RGBA 32 bits (alpha 8 bits)"),
        kind: SpriteKind::Generic,
        screen: None,
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Direct {
            r_bits: 8,
            g_bits: 8,
            b_bits: 8,
            alpha: true,
        },
        transparency: Transparency::Alpha,
        size_rule: SizeRule::Any { max: MAX },
        default_size: Size::new(32, 32),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: &[],
        support: SupportLevel::NativeExport,
        notes: ts!("Couleurs 24 bits et alpha gradué. Aucune limite hors ressources."),
        references: &["pc-modern"],
        composition: None,
    },
    ModeProfile {
        id: "rgb24",
        name: ts!("RGB 24 bits + masque 1 bit"),
        kind: SpriteKind::Generic,
        screen: None,
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Direct {
            r_bits: 8,
            g_bits: 8,
            b_bits: 8,
            alpha: false,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any { max: MAX },
        default_size: Size::new(32, 32),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: &[],
        support: SupportLevel::NativeExport,
        notes: ts!("16,7 millions de couleurs, transparence binaire par masque."),
        references: &["pc-modern"],
        composition: None,
    },
    ModeProfile {
        id: "rgb565",
        name: ts!("RGB 16 bits (5-6-5) + masque"),
        kind: SpriteKind::Generic,
        screen: None,
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Direct {
            r_bits: 5,
            g_bits: 6,
            b_bits: 5,
            alpha: false,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any { max: MAX },
        default_size: Size::new(32, 32),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: &[],
        support: SupportLevel::NativeExport,
        notes: ts!("65 536 couleurs : chaque composante doit être représentable sur 5/6/5 bits."),
        references: &["pc-modern"],
        composition: None,
    },
    ModeProfile {
        id: "indexed8",
        name: ts!("Indexé 256 couleurs (palette 24 bits) + masque"),
        kind: SpriteKind::Generic,
        screen: None,
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 8,
                g_bits: 8,
                b_bits: 8,
            },
            max_entries: 256,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any { max: MAX },
        default_size: Size::new(32, 32),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: DEFAULT_INDEXED,
        support: SupportLevel::NativeExport,
        notes: ts!("Jusqu'à 256 entrées choisies parmi 16,7 millions de couleurs."),
        references: &["pc-modern"],
        composition: None,
    },
];
