//! SAM Coupé — sprites logiciels en MODE 4 (256×192, 16 couleurs).
//!
//! Règles (référence `sam-tech`, voir `docs/hardware/verification.md`) :
//!
//! - MODE 4 : 4 bits par pixel, 128 octets par ligne, mémoire linéaire
//!   (`y × 128 + x / 2`), **quartet de poids fort = pixel de gauche** ;
//!   24 576 octets (page paire + moitié de la suivante) ; VMPR (port 252) =
//!   `&60 | page` ;
//! - 16 couleurs simultanées (CLUT, port `n << 8 | &F8`) parmi **128** ;
//! - code couleur (7 bits) : b6 G1, b5 R1, b4 B1, b3 BRIGHT (demi-teinte
//!   commune), b2 G0, b1 R0, b0 B0. Couleur d'affichage (formule de
//!   SimCoupe) : composante sur 3 bits `c1 c0 BRIGHT`, niveau
//!   `arrondi(c × 255 / 7)`.
//!
//! Les modes 1 (attributs 8×8), 2 (8×1) et 3 (512×192, 4 couleurs) restent
//! prévus.

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};

const fn level(c3: u32) -> u8 {
    ((c3 * 255 + 3) / 7) as u8
}

const fn sam_colour(code: u32) -> PaletteColor {
    let bright = (code >> 3) & 1;
    let r = ((code >> 5) & 1) << 2 | ((code >> 1) & 1) << 1 | bright;
    let g = ((code >> 6) & 1) << 2 | ((code >> 2) & 1) << 1 | bright;
    let b = ((code >> 4) & 1) << 2 | (code & 1) << 1 | bright;
    PaletteColor {
        code,
        name: "couleur SAM",
        rgb: Rgba8::rgb(level(r), level(g), level(b)),
    }
}

const fn build() -> [PaletteColor; 128] {
    let mut out = [sam_colour(0); 128];
    let mut i = 0;
    while i < 128 {
        out[i] = sam_colour(i as u32);
        i += 1;
    }
    out
}

/// Palette physique : 128 couleurs, code = valeur écrite dans la CLUT.
pub static PALETTE: [PaletteColor; 128] = build();

/// CLUT par défaut (16 entrées).
const DEFAULT: &[u32] = &[
    0, 16, 32, 48, 64, 80, 96, 120, 8, 17, 34, 51, 68, 85, 102, 127,
];

/// Modes du SAM Coupé.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-mode4",
    name: "Logiciel, MODE 4 (256×192, 16 couleurs parmi 128)",
    kind: SpriteKind::Software,
    screen: Some(Size::new(256, 192)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Fixed(&PALETTE),
        max_entries: 16,
        rule: PaletteRule::Free,
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Aligned {
        width_multiple: 2,
        max: Size::new(256, 192),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(2, 8),
    constraints: &[],
    limits: None,
    default_palette: DEFAULT,
    support: SupportLevel::NativeExport,
    notes: "2 pixels par octet (quartet fort à gauche) : largeur paire pour un export aligné. Transparence par masque logiciel.",
    references: &["sam-tech"],
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simcoupe_levels() {
        // Niveaux mesurés dans SimCoupe : 0, 36, 73, 109, 146, 182, 219, 255.
        assert_eq!(PALETTE[0].rgb, Rgba8::rgb(0, 0, 0));
        assert_eq!(PALETTE[127].rgb, Rgba8::rgb(255, 255, 255));
        assert_eq!(PALETTE[8].rgb, Rgba8::rgb(36, 36, 36)); // demi-teinte seule
        assert_eq!(PALETTE[18].rgb, Rgba8::rgb(73, 0, 146)); // « cyan » erroné du manuel
        assert_eq!(PALETTE[80].rgb, Rgba8::rgb(0, 146, 146)); // vrai cyan
        assert_eq!(PALETTE[2].rgb.r, 73);
        assert_eq!(PALETTE[32].rgb.r, 146);
    }
}
