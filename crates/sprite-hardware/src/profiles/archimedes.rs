//! Acorn Archimedes (VIDC1) — sprites logiciels sous RISC OS.
//!
//! Règles (référence `archimedes-vidc`, voir `docs/hardware/verification.md`,
//! d'après la fiche technique du VIDC, le PRM de RISC OS et le code de MAME,
//! vérifiées dans MAME `aa310` avec RISC OS 3.10) :
//!
//! - mémoire écran linéaire, adresse lue par `OS_ReadVduVariables`
//!   (variable 148, `ScreenStart`) ; **pixel de gauche dans les bits de
//!   poids faible** (quartet faible en 4 bits par pixel) ;
//! - mode 9 : 320×256, 16 couleurs, 160 octets par ligne ; mode 12 :
//!   640×256, 16 couleurs, 320 octets par ligne ; mode 13 : 320×256,
//!   256 couleurs, 320 octets par ligne ;
//! - palette : 16 registres de 12 bits (4 bits par composante, 4096
//!   couleurs), réglés par `VDU 19,l,16,r,g,b` (4 bits forts de chaque
//!   composante) ;
//! - 256 couleurs (VIDC1) : les bits 0–3 du pixel choisissent un registre
//!   qui fournit R0–2, V0–1, B0–2 ; les bits 4, 5, 6, 7 fournissent R3, V2,
//!   V3, B3. L'éditeur ne propose que la palette par défaut de RISC OS
//!   (registre i : R = (i & 3) | (i & 4), V = i & 3, B = (i & 3) |
//!   ((i & 8) >> 1)).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

/// Couleur (R, V, B sur 4 bits) affichée par l'octet `p` en mode 256
/// couleurs avec la palette par défaut de RISC OS.
pub const fn mode13_rgb4(p: u32) -> (u32, u32, u32) {
    let r = (p & 3) | (p & 4) | ((p >> 4) & 1) << 3;
    let g = (p & 3) | ((p >> 5) & 3) << 2;
    let b = (p & 3) | ((p >> 3) & 1) << 2 | ((p >> 7) & 1) << 3;
    (r, g, b)
}

const fn mode13_colour(p: u32) -> PaletteColor {
    let (r, g, b) = mode13_rgb4(p);
    PaletteColor {
        code: p,
        name: ts!("couleur 256 (palette par défaut)"),
        rgb: Rgba8::rgb((r * 17) as u8, (g * 17) as u8, (b * 17) as u8),
    }
}

const fn build13() -> [PaletteColor; 256] {
    let mut out = [mode13_colour(0); 256];
    let mut i = 0;
    while i < 256 {
        out[i] = mode13_colour(i as u32);
        i += 1;
    }
    out
}

const fn identity256() -> [u32; 256] {
    let mut out = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        out[i] = i as u32;
        i += 1;
    }
    out
}

/// Palette fixe du mode 256 couleurs (palette par défaut de RISC OS).
pub static MODE13_PALETTE: [PaletteColor; 256] = build13();
static IDENTITY256: [u32; 256] = identity256();

/// Palette par défaut des modes 16 couleurs (codes 12 bits `r << 8 | g << 4
/// | b`) : couleurs du bureau de RISC OS.
static DEFAULT16: [u32; 16] = [
    0xFFF, 0xDDD, 0xBBB, 0x999, 0x777, 0x555, 0x333, 0x000, 0x049, 0xEE0, 0x0C0, 0xD00, 0xEEB,
    0x085, 0xFB0, 0x0BF,
];

const RGB12: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 4,
    g_bits: 4,
    b_bits: 4,
};

const fn mode16(
    id: &'static str,
    name: &'static str,
    screen: Size,
    aspect: PixelAspect,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(screen),
        pixel_aspect: aspect,
        color: ColorModel::Indexed {
            physical: RGB12,
            max_entries: 16,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 2,
            max: screen,
        },
        default_size: Size::new(16, 16),
        grid: Size::new(2, 8),
        constraints: &[],
        limits: None,
        default_palette: &DEFAULT16,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "4 bits par pixel, quartet faible = pixel de gauche (largeur paire) ; palette de 16 couleurs parmi 4096 réglée par VDU 19."
        ),
        references: &["archimedes-vidc"],
        composition: None,
    }
}

/// Modes de l'Archimedes (VIDC1).
pub const MODES: &[ModeProfile] = &[
    mode16(
        "sw-mode9",
        ts!("Logiciel, mode 9 (320×256, 16 couleurs parmi 4096)"),
        Size::new(320, 256),
        PixelAspect::SQUARE,
    ),
    mode16(
        "sw-mode12",
        ts!("Logiciel, mode 12 (640×256, 16 couleurs parmi 4096)"),
        Size::new(640, 256),
        PixelAspect::TALL,
    ),
    ModeProfile {
        id: "sw-mode13",
        name: ts!("Logiciel, mode 13 (320×256, 256 couleurs, palette par défaut)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(320, 256)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(&MODE13_PALETTE),
            max_entries: 256,
            rule: PaletteRule::Fixed(&IDENTITY256),
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(320, 256),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: &IDENTITY256,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Un octet par pixel ; palette fixe par défaut de RISC OS (les 16 registres « teinte » ne sont pas modifiés)."
        ),
        references: &["archimedes-vidc"],
        composition: None,
    },
];

/// Composantes 8 bits (R, V, B) à passer à `VDU 19,l,16,r,g,b` pour un code
/// 12 bits (les 4 bits forts sont seuls retenus par le VIDC).
pub fn vdu19_rgb(code: u32) -> [u8; 3] {
    [
        ((code >> 8 & 15) * 17) as u8,
        ((code >> 4 & 15) * 17) as u8,
        ((code & 15) * 17) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode13_default_palette() {
        // Octet 0 : noir ; 255 : blanc ; bit 4 = R3, bit 7 = B3.
        assert_eq!(MODE13_PALETTE[0].rgb, Rgba8::rgb(0, 0, 0));
        assert_eq!(MODE13_PALETTE[255].rgb, Rgba8::rgb(255, 255, 255));
        assert_eq!(mode13_rgb4(0x10), (8, 0, 0));
        assert_eq!(mode13_rgb4(0x80), (0, 0, 8));
        assert_eq!(vdu19_rgb(0xF08), [255, 0, 136]);
    }
}
