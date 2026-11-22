//! Amstrad CPC 464/664/6128 — sprites logiciels, modes 0/1/2 du Gate Array.
//!
//! Règles (référence `cpc-ga`, voir `docs/hardware/verification.md`) :
//!
//! - 27 couleurs matérielles ; codes = **numéros de couleur firmware**
//!   0–26, avec `n = 9·V + 3·R + B` où chaque composante vaut 0, 1 ou 2
//!   (niveaux 0 %, 50 %, 100 %) ;
//! - mode 0 : 160×200, 16 encres, pixels 2:1 ; mode 1 : 320×200, 4 encres ;
//!   mode 2 : 640×200, 2 encres, pixels 1:2 ;
//! - encodage : 2, 4 ou 8 pixels par octet (voir l'encodeur
//!   `sprite-formats::native::cpc`).
//!
//! Correction du cahier : la résolution standard est de **200 lignes** ; 256
//! lignes ou plus ne s'obtiennent qu'en reprogrammant le CRTC (overscan),
//! hors du périmètre de ce profil.
//!
//! La transparence des sprites logiciels n'est pas matérielle : elle est
//! assurée par un masque (optionnel) appliqué par la routine d'affichage.

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};

const fn level(v: u32) -> u32 {
    match v {
        0 => 0x00,
        1 => 0x80,
        _ => 0xFF,
    }
}

const fn c(code: u32, name: &'static str) -> PaletteColor {
    let g = code / 9;
    let r = (code / 3) % 3;
    let b = code % 3;
    PaletteColor {
        code,
        name,
        rgb: Rgba8::rgb(level(r) as u8, level(g) as u8, level(b) as u8),
    }
}

/// Palette physique : 27 couleurs, code = numéro firmware.
pub const PALETTE: &[PaletteColor] = &[
    c(0, "noir"),
    c(1, "bleu"),
    c(2, "bleu vif"),
    c(3, "rouge"),
    c(4, "magenta"),
    c(5, "mauve"),
    c(6, "rouge vif"),
    c(7, "violet"),
    c(8, "magenta vif"),
    c(9, "vert"),
    c(10, "cyan"),
    c(11, "bleu ciel"),
    c(12, "jaune"),
    c(13, "blanc"),
    c(14, "bleu pastel"),
    c(15, "orange"),
    c(16, "rose"),
    c(17, "magenta pastel"),
    c(18, "vert vif"),
    c(19, "vert d'eau"),
    c(20, "cyan vif"),
    c(21, "vert citron"),
    c(22, "vert pastel"),
    c(23, "cyan pastel"),
    c(24, "jaune vif"),
    c(25, "jaune pastel"),
    c(26, "blanc brillant"),
];

/// Numéros matériels du Gate Array (commande `&40 + n`) indexés par numéro
/// firmware, tels qu'écrits sur le port `&7Fxx`.
pub const GATE_ARRAY_CODES: [u8; 27] = [
    0x54, 0x44, 0x55, 0x5C, 0x58, 0x5D, 0x4C, 0x45, 0x4D, 0x56, 0x46, 0x57, 0x5E, 0x40, 0x5F, 0x4E,
    0x47, 0x4F, 0x52, 0x42, 0x53, 0x5A, 0x59, 0x5B, 0x4A, 0x43, 0x4B,
];

/// Palette par défaut du firmware au démarrage (encres 0–15), d'après le
/// manuel de l'utilisateur. Les encres 14 et 15 clignotent par défaut ; on
/// retient leur première couleur.
const DEFAULT_16: &[u32] = &[1, 24, 20, 6, 26, 0, 2, 8, 10, 12, 14, 16, 18, 22, 1, 16];

/// Modes du CPC.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "sw-mode0",
        name: "Logiciel, mode 0 (160×200, 16 encres)",
        kind: SpriteKind::Software,
        screen: Some(Size::new(160, 200)),
        pixel_aspect: PixelAspect::WIDE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: 16,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 2,
            max: Size::new(160, 200),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(2, 8),
        constraints: &[],
        limits: None,
        default_palette: DEFAULT_16,
        support: SupportLevel::NativeExport,
        notes: "2 pixels par octet : la largeur doit être paire pour un export aligné.",
        references: &["cpc-ga"],
    },
    ModeProfile {
        id: "sw-mode1",
        name: "Logiciel, mode 1 (320×200, 4 encres)",
        kind: SpriteKind::Software,
        screen: Some(Size::new(320, 200)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: 4,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 4,
            max: Size::new(320, 200),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(4, 8),
        constraints: &[],
        limits: None,
        default_palette: &[1, 24, 20, 6],
        support: SupportLevel::NativeExport,
        notes: "4 pixels par octet : la largeur doit être multiple de 4.",
        references: &["cpc-ga"],
    },
    ModeProfile {
        id: "sw-mode2",
        name: "Logiciel, mode 2 (640×200, 2 encres)",
        kind: SpriteKind::Software,
        screen: Some(Size::new(640, 200)),
        pixel_aspect: PixelAspect::TALL,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: 2,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 8,
            max: Size::new(640, 200),
        },
        default_size: Size::new(32, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: &[1, 24],
        support: SupportLevel::NativeExport,
        notes: "8 pixels par octet : la largeur doit être multiple de 8.",
        references: &["cpc-ga"],
    },
];
