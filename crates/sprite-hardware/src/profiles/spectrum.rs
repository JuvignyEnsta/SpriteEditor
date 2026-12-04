//! ZX Spectrum 16K/48K/128K/+2/+3 — sprites logiciels sur l'écran ULA.
//!
//! Règles (référence `zx-ula`, voir `docs/hardware/verification.md`) :
//!
//! - écran bitmap 256×192, 1 bit par pixel (encre/papier) ;
//! - attributs par bloc **8×8** : octet `F B P2 P1 P0 I2 I1 I0` (FLASH,
//!   BRIGHT, PAPER 3 bits, INK 3 bits) ;
//! - BRIGHT s'applique à l'encre **et** au papier du bloc ;
//! - 8 couleurs × 2 luminosités, le noir brillant étant identique au noir :
//!   15 couleurs visibles distinctes.
//!
//! Le Spectrum n'a **pas** de sprites matériels : la transparence est obtenue
//! par masque logiciel (optionnel).
//!
//! Palette logique fixe : index 0–7 = couleurs normales (`noir, bleu, rouge,
//! magenta, vert, cyan, jaune, blanc`), 8–15 = mêmes couleurs avec BRIGHT. Les
//! valeurs RGB (0xD7 / 0xFF) sont une approximation courante des émulateurs.

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

const fn c(code: u32, name: &'static str, rgb: u32) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::from_rgb24(rgb),
    }
}

/// Palette physique : codes 0–15 = `BRIGHT × 8 + couleur`.
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x000000),
    c(1, ts!("bleu"), 0x0000D7),
    c(2, ts!("rouge"), 0xD70000),
    c(3, ts!("magenta"), 0xD700D7),
    c(4, ts!("vert"), 0x00D700),
    c(5, ts!("cyan"), 0x00D7D7),
    c(6, ts!("jaune"), 0xD7D700),
    c(7, ts!("blanc"), 0xD7D7D7),
    c(8, ts!("noir (brillant)"), 0x000000),
    c(9, ts!("bleu brillant"), 0x0000FF),
    c(10, ts!("rouge brillant"), 0xFF0000),
    c(11, ts!("magenta brillant"), 0xFF00FF),
    c(12, ts!("vert brillant"), 0x00FF00),
    c(13, ts!("cyan brillant"), 0x00FFFF),
    c(14, ts!("jaune brillant"), 0xFFFF00),
    c(15, ts!("blanc brillant"), 0xFFFFFF),
];

const FIXED: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Décompose un code Spectrum en `(couleur 0–7, bright)`.
pub fn split_code(code: u32) -> (u8, bool) {
    ((code & 7) as u8, code & 8 != 0)
}

/// Modes du Spectrum.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-attr8x8",
    name: ts!("Logiciel, écran 256×192, attributs 8×8"),
    kind: SpriteKind::Software,
    screen: Some(Size::new(256, 192)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Fixed(PALETTE),
        max_entries: 16,
        rule: PaletteRule::Fixed(FIXED),
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Aligned {
        width_multiple: 8,
        max: Size::new(256, 192),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(8, 8),
    constraints: &[Constraint::SpectrumAttributes],
    limits: None,
    default_palette: FIXED,
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Sprite supposé aligné sur la grille des attributs (x et y multiples de 8). \
            Couleurs vérifiées sur les pixels opaques ; un bloc entièrement transparent \
            ne modifie pas les attributs. FLASH non géré (toujours 0)."
    ),
    references: &["zx-ula"],
    composition: None,
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bright_black_equals_black() {
        assert_eq!(PALETTE[0].rgb, PALETTE[8].rgb);
        assert_eq!(split_code(10), (2, true));
        assert_eq!(split_code(5), (5, false));
    }
}
