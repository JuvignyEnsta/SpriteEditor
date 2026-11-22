//! Amstrad CPC Plus / GX4000 — sprites matériels de l'ASIC.
//!
//! Règles (référence `cpc-asic`, voir `docs/hardware/verification.md`) :
//!
//! - 16 sprites de 16×16 pixels, 4 bits par pixel, valeur 0 transparente ;
//! - 15 couleurs **partagées par tous les sprites** (registres de couleur des
//!   sprites 1–15) prises dans une palette de 4096 couleurs (12 bits) ;
//! - agrandissement par sprite et par axe (×1, ×2, ×4). Un pixel non agrandi
//!   a la largeur d'un pixel du mode 2 : les « modes de sprite » du cahier
//!   correspondent à l'agrandissement horizontal ×1 (pixel 1:2), ×2 (1:1),
//!   ×4 (2:1). Les données du sprite sont les mêmes ; seul le registre
//!   d'agrandissement change.
//!
//! Code matériel des couleurs : `r << 8 | g << 4 | b` (0–15 chacun).

use crate::model::*;
use sprite_core::{Size, Transparency};

const ROLES: &[SlotRole] = &[
    SlotRole::Transparent,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
];

const DEFAULT: &[u32] = &[
    0x000, 0x000, 0x00F, 0xF00, 0xF0F, 0x0F0, 0x0FF, 0xFF0, 0xFFF, 0x777, 0x007, 0x700, 0x070,
    0xF70, 0x7F7, 0xFCA,
];

const LIMITS: HardwareLimits = HardwareLimits {
    max_sprites: 16,
    max_per_line: None,
    uniform_size: false,
    or_combine: false,
    notes: "Aucune limite par ligne documentée (spécification Arnold V) ; agrandissement ×1/×2/×4 par axe et par sprite.",
};

const fn mode(
    id: &'static str,
    name: &'static str,
    aspect: PixelAspect,
    screen_width: u32,
    notes: &'static str,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Hardware,
        // Largeur de l'écran exprimée en pixels de sprite pour cet
        // agrandissement (640 pixels « mode 2 » de large).
        screen: Some(Size::new(screen_width, 200)),
        pixel_aspect: aspect,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 4,
                g_bits: 4,
                b_bits: 4,
            },
            max_entries: 16,
            rule: PaletteRule::Roles(ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Fixed(Size::new(16, 16)),
        default_size: Size::new(16, 16),
        grid: Size::new(4, 4),
        constraints: &[],
        limits: Some(LIMITS),
        default_palette: DEFAULT,
        support: SupportLevel::NativeExport,
        notes,
        references: &["cpc-asic"],
    }
}

/// Modes du CPC Plus (un par agrandissement horizontal, données identiques).
pub const MODES: &[ModeProfile] = &[
    mode(
        "hw-sprite-x1",
        "Sprite ASIC 16×16, agrandissement ×1 (pixel « mode 2 »)",
        PixelAspect::TALL,
        640,
        "Index 0 transparent, 15 couleurs partagées par les 16 sprites. Registre d'agrandissement : &05.",
    ),
    mode(
        "hw-sprite-x2",
        "Sprite ASIC 16×16, agrandissement ×2 (pixel « mode 1 »)",
        PixelAspect::SQUARE,
        320,
        "Index 0 transparent, 15 couleurs partagées par les 16 sprites. Registre d'agrandissement : &09.",
    ),
    mode(
        "hw-sprite-x4",
        "Sprite ASIC 16×16, agrandissement ×4 (pixel « mode 0 »)",
        PixelAspect::WIDE,
        160,
        "Index 0 transparent, 15 couleurs partagées par les 16 sprites. Registre d'agrandissement : &0D.",
    ),
];

/// Valeur du registre d'agrandissement (X ×1/×2/×4, Y ×1) pour un mode.
pub fn magnification_register(mode_id: &str) -> Option<u8> {
    let x: u8 = match mode_id {
        "hw-sprite-x1" => 1,
        "hw-sprite-x2" => 2,
        "hw-sprite-x4" => 3,
        _ => return None,
    };
    Some(x << 2 | 1)
}
