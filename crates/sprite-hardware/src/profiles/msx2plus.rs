//! MSX2+ (V9958) — sprites logiciels en SCREEN 12 (YJK).
//!
//! Règles (référence `msx2plus-yjk`, voir `docs/hardware/verification.md`
//! et [`crate::yjk`]) : 256×212, un octet par pixel en VRAM (256 octets par
//! ligne), groupes de 4 pixels à chrominance commune ; 19 268 couleurs
//! (composantes 5 bits). Les sprites matériels du V9958 sont ceux du V9938
//! (MSX2) ; SCREEN 10/11 (YJK + palette) restent prévus.

use crate::model::*;
use sprite_core::{Size, Transparency};

/// Modes du MSX2+.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-yjk",
    name: "Logiciel, SCREEN 12 (256×212, YJK, 19 268 couleurs)",
    kind: SpriteKind::Software,
    screen: Some(Size::new(256, 212)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Direct {
        r_bits: 5,
        g_bits: 5,
        b_bits: 5,
        alpha: false,
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Aligned {
        width_multiple: 4,
        max: Size::new(256, 212),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(4, 1),
    constraints: &[Constraint::YjkGroups],
    limits: None,
    default_palette: &[],
    support: SupportLevel::NativeExport,
    notes: "Groupes de 4 pixels à chrominance (J, K) commune : couleurs exprimables en YJK, masque par groupe entier. Position par groupes de 4 pixels.",
    references: &["msx2plus-yjk"],
}];
