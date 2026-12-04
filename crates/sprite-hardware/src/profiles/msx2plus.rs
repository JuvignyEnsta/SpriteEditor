//! MSX2+ (V9958) — sprites logiciels en SCREEN 12 (YJK).
//!
//! Règles (référence `msx2plus-yjk`, voir `docs/hardware/verification.md`
//! et [`crate::yjk`]) : 256×212, un octet par pixel en VRAM (256 octets par
//! ligne), groupes de 4 pixels à chrominance commune ; 19 268 couleurs
//! (composantes 5 bits). Les sprites matériels du V9958 sont ceux du V9938
//! (MSX2) : les modes [`super::msx2::HW_SPRITE_M2`] et
//! [`super::msx2::HW_COMPOSITE_M2`] (sprites composés, ADR-057) sont repris
//! tels quels (référence `msx2plus-sprites`), comme les modes bitmap SCREEN 5 à 8
//! ([`super::msx2::SCREEN5`]…, YJK coupé).
//!
//! **SCREEN 10/11** (`sw-yae`, référence `msx2plus-yae`) : R#25 = `&18`
//! (YJK + YAE) ; chaque pixel est une des 16 couleurs de la palette (512
//! couleurs, comme le MSX2) ou une couleur YJK à luminance paire
//! ([`crate::yjk::Luma::Even`]). SCREEN 10 et SCREEN 11 ne diffèrent que
//! pour les instructions graphiques du BASIC (qui écrivent des index de
//! palette en SCREEN 10, des octets bruts en SCREEN 11) : la mémoire vidéo
//! et l'affichage sont les mêmes, d'où un seul mode.
//!
//! Le **MSX turbo R** (Panasonic FS-A1ST, FS-A1GT) utilise le même V9958
//! avec 128 Ko de VRAM : son profil réutilise [`MODES`] tel quel
//! (référence `msx-turbo-r`).

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

/// Modes du MSX2+ (et du MSX turbo R, même VDP) : SCREEN 12, puis les
/// sprites matériels et les modes bitmap SCREEN 5 à 8 du MSX2.
pub const MODES: &[ModeProfile] = &[
    SW_YJK,
    SW_YAE,
    super::msx2::HW_SPRITE_M2,
    super::msx2::HW_COMPOSITE_M2,
    super::msx2::SCREEN5,
    super::msx2::SCREEN6,
    super::msx2::SCREEN7,
    super::msx2::SCREEN8,
];

/// SCREEN 12 (YJK), mode propre au V9958.
const SW_YJK: ModeProfile = ModeProfile {
    id: "sw-yjk",
    name: ts!("Logiciel, SCREEN 12 (256×212, YJK, 19 268 couleurs)"),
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
    notes: ts!(
        "Groupes de 4 pixels à chrominance (J, K) commune : couleurs exprimables en YJK, masque par groupe entier. Position par groupes de 4 pixels."
    ),
    references: &["msx2plus-yjk"],
    composition: None,
};

/// SCREEN 10/11 (YJK + YAE) : couleur directe 5-5-5 limitée par la
/// contrainte [`Constraint::YjkPalette`] ; la palette du sprite donne les 16
/// couleurs de palette (codes `r << 6 | g << 3 | b`, comme le MSX2).
const SW_YAE: ModeProfile = ModeProfile {
    id: "sw-yae",
    name: ts!("Logiciel, SCREEN 10/11 (256×212, YJK + 16 couleurs de palette)"),
    constraints: &[Constraint::YjkPalette],
    default_palette: super::msx2::DEFAULT_PALETTE,
    notes: ts!(
        "Chaque pixel : une des 16 couleurs de la palette (512 couleurs) ou une couleur YJK à luminance paire (12 499 couleurs). Les pixels YJK d'un groupe de 4 partagent leur chrominance et rendent le groupe entièrement opaque ; un groupe de pixels de palette se masque pixel par pixel. Position par groupes de 4 pixels."
    ),
    references: &["msx2plus-yae", "msx2plus-yjk"],
    composition: None,
    ..SW_YJK
};
