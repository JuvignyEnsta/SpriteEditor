//! MSX2+ (V9958) — sprites logiciels en SCREEN 12 (YJK).
//!
//! Règles (référence `msx2plus-yjk`, voir `docs/hardware/verification.md`
//! et [`crate::yjk`]) : 256×212, un octet par pixel en VRAM (256 octets par
//! ligne), groupes de 4 pixels à chrominance commune ; 19 268 couleurs
//! (composantes 5 bits). Les sprites matériels du V9958 sont ceux du V9938
//! (MSX2) : le mode [`super::msx2::HW_SPRITE_M2`] est repris tel quel
//! (référence `msx2plus-sprites`), comme les modes bitmap SCREEN 5 à 8
//! ([`super::msx2::SCREEN5`]…, YJK coupé) ; SCREEN 10/11 (YJK + palette)
//! restent prévus.
//!
//! Le **MSX turbo R** (Panasonic FS-A1ST, FS-A1GT) utilise le même V9958
//! avec 128 Ko de VRAM : son profil réutilise [`MODES`] tel quel
//! (référence `msx-turbo-r`).

use crate::model::*;
use sprite_core::{Size, Transparency};

/// Modes du MSX2+ (et du MSX turbo R, même VDP) : SCREEN 12, puis les
/// sprites matériels et les modes bitmap SCREEN 5 à 8 du MSX2.
pub const MODES: &[ModeProfile] = &[
    SW_YJK,
    super::msx2::HW_SPRITE_M2,
    super::msx2::SCREEN5,
    super::msx2::SCREEN6,
    super::msx2::SCREEN7,
    super::msx2::SCREEN8,
];

/// SCREEN 12 (YJK), mode propre au V9958.
const SW_YJK: ModeProfile = ModeProfile {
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
};
