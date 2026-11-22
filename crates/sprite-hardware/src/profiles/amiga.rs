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

/// Amiga AGA (A1200, A4000) : sprites de 16, 32 ou 64 pixels de large
/// (`FMODE` bits 3–2 = `00`, `01`, `11`), simples (3 couleurs) ou attachés
/// (15 couleurs), palette de 16,7 millions de couleurs (24 bits).
///
/// Référence `amiga-aga` (spécification « Advanced Amiga (AA) Chip Set »,
/// code de WinUAE, voir `docs/hardware/verification.md`).
pub mod aga {
    use super::{ATTACHED_ROLES, ROLES};
    use crate::model::*;
    use sprite_core::{Size, Transparency};

    const RGB24: PhysicalPalette = PhysicalPalette::Rgb {
        r_bits: 8,
        g_bits: 8,
        b_bits: 8,
    };

    /// Palette simple par défaut (24 bits) : transparent, rouge, noir, crème.
    const SIMPLE_DEFAULT: &[u32] = &[0x000000, 0xEE4444, 0x000000, 0xEEEECC];
    /// Palette attachée par défaut : niveaux de gris puis couleurs vives.
    const ATTACHED_DEFAULT: &[u32] = &[
        0x000000, 0xFFFFFF, 0xDDDDDD, 0xBBBBBB, 0x999999, 0x777777, 0x555555, 0x333333, 0xFF0000,
        0x00FF00, 0x0000FF, 0xFFFF00, 0x00FFFF, 0xFF00FF, 0xFF8800, 0x88FF00,
    ];

    const fn mode(id: &'static str, name: &'static str, width: u32, attached: bool) -> ModeProfile {
        ModeProfile {
            id,
            name,
            kind: SpriteKind::Hardware,
            screen: Some(Size::new(320, 256)),
            pixel_aspect: PixelAspect::SQUARE,
            color: ColorModel::Indexed {
                physical: RGB24,
                max_entries: if attached { 16 } else { 4 },
                rule: PaletteRule::Roles(if attached { ATTACHED_ROLES } else { ROLES }),
            },
            transparency: Transparency::Index(0),
            size_rule: SizeRule::Aligned {
                width_multiple: width,
                max: Size::new(width, 256),
            },
            default_size: Size::new(width, 16),
            grid: Size::new(16, 8),
            constraints: &[],
            limits: Some(HardwareLimits {
                max_sprites: if attached { 4 } else { 8 },
                max_per_line: None,
                uniform_size: true,
                or_combine: false,
                notes: "8 canaux (4 paires attachées) ; la largeur (FMODE) est commune à tous les sprites.",
            }),
            default_palette: if attached {
                ATTACHED_DEFAULT
            } else {
                SIMPLE_DEFAULT
            },
            support: SupportLevel::NativeExport,
            notes: if attached {
                "Paire attachée : 15 couleurs + transparent, registres OSPRM × 16 + 1…15 (17–31 avec BPLCON4 = $0011). Couleurs 24 bits."
            } else {
                "Index 0 transparent ; 1–3 = registres ESPRM/OSPRM × 16 + paire × 4 + 1…3 (17–19 pour la paire 0 avec BPLCON4 = $0011). Couleurs 24 bits."
            },
            references: &["amiga-aga"],
        }
    }

    /// Modes AGA.
    pub const MODES: &[ModeProfile] = &[
        mode(
            "hw-sprite-16",
            "Sprite matériel 16 pixels, 3 couleurs + transparent (24 bits)",
            16,
            false,
        ),
        mode(
            "hw-sprite-32",
            "Sprite matériel 32 pixels (FMODE $4), 3 couleurs + transparent",
            32,
            false,
        ),
        mode(
            "hw-sprite-64",
            "Sprite matériel 64 pixels (FMODE $C), 3 couleurs + transparent",
            64,
            false,
        ),
        mode(
            "hw-sprite-attached-16",
            "Sprites attachés 16 pixels, 15 couleurs + transparent",
            16,
            true,
        ),
        mode(
            "hw-sprite-attached-32",
            "Sprites attachés 32 pixels (FMODE $4), 15 couleurs + transparent",
            32,
            true,
        ),
        mode(
            "hw-sprite-attached-64",
            "Sprites attachés 64 pixels (FMODE $C), 15 couleurs + transparent",
            64,
            true,
        ),
    ];

    /// Largeur (16, 32, 64) et mode attaché d'un mode AGA.
    pub fn layout(mode: &str) -> Option<(u32, bool)> {
        let attached = mode.contains("attached");
        let width = mode.rsplit('-').next()?.parse().ok()?;
        matches!(width, 16 | 32 | 64).then_some((width, attached))
    }

    /// Valeur des bits 3–2 de `FMODE` pour une largeur (le code `10` est
    /// évité : WinUAE n'y lit que le premier mot de chaque long mot).
    pub fn fmode_sprite_bits(width: u32) -> u16 {
        match width {
            32 => 0x0004,
            64 => 0x000C,
            _ => 0,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn layouts() {
            assert_eq!(layout("hw-sprite-64"), Some((64, false)));
            assert_eq!(layout("hw-sprite-attached-32"), Some((32, true)));
            assert_eq!(layout("hw-sprite"), None);
            assert_eq!(fmode_sprite_bits(64), 0x000C);
        }
    }
}
