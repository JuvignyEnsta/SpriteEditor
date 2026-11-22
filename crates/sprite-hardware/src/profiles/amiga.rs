//! Commodore Amiga OCS/ECS — sprites matériels (DMA sprites).
//!
//! Règles (référence `amiga-hrm`, voir `docs/hardware/verification.md`) :
//!
//! - 8 sprites de **16 pixels de large**, hauteur libre ;
//! - 2 bits par pixel : `00` transparent, `01`/`10`/`11` = trois registres
//!   de couleur **partagés par une paire de sprites** (17–19 pour les
//!   sprites 0/1, 21–23 pour 2/3, etc.), palette de 4096 couleurs ;
//! - pixels basse résolution sur OCS (et par défaut sur ECS).
//!
//! Sprites **attachés** (mode `hw-sprite-attached`) : une paire de canaux
//! (pair + impair, bit ATTACH du sprite impair) forme un sprite de 4 bits
//! par pixel, 15 couleurs + transparent, registres 17–31 (paire 0/1).
//!
//! Non géré pour l'instant : réutilisation verticale d'un canal, mode
//! superhires ECS.
//!
//! Code matériel des couleurs : `r << 8 | g << 4 | b` (registres COLORxx).

use crate::model::*;
use sprite_core::{Size, Transparency};

const ROLES: &[SlotRole] = &[
    SlotRole::Transparent,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
];

const ATTACHED_ROLES: &[SlotRole] = &[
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

const ATTACHED_DEFAULT: &[u32] = &[
    0x000, 0xFFF, 0xDDD, 0xBBB, 0x999, 0x777, 0x555, 0x333, 0xF00, 0x0F0, 0x00F, 0xFF0, 0x0FF,
    0xF0F, 0xF80, 0x8F0,
];

/// Modes de l'Amiga OCS/ECS.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "hw-sprite",
        name: "Sprite matériel 16 pixels, 3 couleurs + transparent",
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(320, 256)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 4,
                g_bits: 4,
                b_bits: 4,
            },
            max_entries: 4,
            rule: PaletteRule::Roles(ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Aligned {
            width_multiple: 16,
            max: Size::new(16, 256),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(16, 8),
        constraints: &[],
        limits: Some(HardwareLimits {
            max_sprites: 8,
            max_per_line: None,
            uniform_size: false,
            or_combine: false,
            notes: "Les 8 canaux peuvent partager une ligne ; une paire de sprites partage ses 3 couleurs.",
        }),
        default_palette: &[0x000, 0xE44, 0x000, 0xEEC],
        support: SupportLevel::NativeExport,
        notes: "Index 0 transparent ; index 1–3 = registres partagés par la paire de sprites (17–19 pour 0/1). Ratio de pixel approché (basse résolution PAL).",
        references: &["amiga-hrm"],
    },
    ModeProfile {
        id: "hw-sprite-attached",
        name: "Sprites attachés (paire de canaux) : 16 pixels, 15 couleurs + transparent",
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(320, 256)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 4,
                g_bits: 4,
                b_bits: 4,
            },
            max_entries: 16,
            rule: PaletteRule::Roles(ATTACHED_ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Aligned {
            width_multiple: 16,
            max: Size::new(16, 256),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(16, 8),
        constraints: &[],
        limits: Some(HardwareLimits {
            max_sprites: 4,
            max_per_line: None,
            uniform_size: false,
            or_combine: false,
            notes: "Chaque sprite attaché occupe deux canaux (pair + impair) : 4 sprites attachés au plus.",
        }),
        default_palette: ATTACHED_DEFAULT,
        support: SupportLevel::NativeExport,
        notes: "Index 0 transparent ; index 1–15 = registres 17–31 (paire 0/1). Bits 0–1 dans le sprite pair, bits 2–3 dans le sprite impair (ATTACH).",
        references: &["amiga-hrm"],
    },
];
