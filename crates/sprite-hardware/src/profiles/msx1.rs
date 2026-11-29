//! MSX1 (VDP TMS9918A/TMS9928A/TMS9929A) — sprites matériels.
//!
//! Règles (référence `tms9918`, voir `docs/hardware/verification.md`) :
//!
//! - 32 plans de sprites, **au plus 4 sur une même ligne** (le 5ᵉ n'est pas
//!   affiché et positionne un drapeau d'état) ;
//! - taille 8×8 ou 16×16 (globale, registre 1), agrandissement ×2 optionnel ;
//! - **une seule couleur par sprite** (table d'attributs) ; le bit `0` du
//!   motif est transparent ;
//! - 15 couleurs + transparent (code 0).
//!
//! Un sprite multicolore s'obtient en superposant plusieurs plans (sprite
//! composite, phase 3).
//!
//! Couleurs RGB : approximation courante des sorties du TMS9918A.

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};

const fn c(code: u32, name: &'static str, rgb: u32) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::from_rgb24(rgb),
    }
}

/// Palette physique du TMS9918A (code 0 = transparent).
pub const PALETTE: &[PaletteColor] = &[
    c(0, "transparent", 0x000000),
    c(1, "noir", 0x000000),
    c(2, "vert moyen", 0x21C842),
    c(3, "vert clair", 0x5EDC78),
    c(4, "bleu foncé", 0x5455ED),
    c(5, "bleu clair", 0x7D76FC),
    c(6, "rouge foncé", 0xD4524D),
    c(7, "cyan", 0x42EBF5),
    c(8, "rouge moyen", 0xFC5554),
    c(9, "rouge clair", 0xFF7978),
    c(10, "jaune foncé", 0xD4C154),
    c(11, "jaune clair", 0xE6CE80),
    c(12, "vert foncé", 0x21B03B),
    c(13, "magenta", 0xC95BBA),
    c(14, "gris", 0xCCCCCC),
    c(15, "blanc", 0xFFFFFF),
];

const ROLES: &[SlotRole] = &[SlotRole::Transparent, SlotRole::PerSprite];

const SIZES: &[Size] = &[Size::new(8, 8), Size::new(16, 16)];

/// Modes du MSX1.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "hw-sprite",
    name: "Sprite matériel monochrome 8×8 / 16×16",
    kind: SpriteKind::Hardware,
    screen: Some(Size::new(256, 192)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Fixed(PALETTE),
        max_entries: 2,
        rule: PaletteRule::Roles(ROLES),
    },
    transparency: Transparency::Index(0),
    size_rule: SizeRule::OneOf(SIZES),
    default_size: Size::new(16, 16),
    grid: Size::new(8, 8),
    constraints: &[],
    limits: Some(HardwareLimits {
        max_sprites: Some(32),
        max_per_line: Some(4),
        uniform_size: true,
        or_combine: false,
        notes: "Taille 8×8 ou 16×16 commune à tous les sprites ; agrandissement ×2 global.",
    }),
    default_palette: &[0, 15],
    support: SupportLevel::NativeExport,
    notes: "Index 0 = transparent ; index 1 = couleur du sprite (attribut, 1–15).",
    references: &["tms9918"],
}];
