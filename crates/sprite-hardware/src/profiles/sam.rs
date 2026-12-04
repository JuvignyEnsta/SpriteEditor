//! SAM Coupé — sprites logiciels en MODE 1 à 4.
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
//! Modes 1 à 3 (jalon 5) :
//!
//! - MODE 1 : 256×192, **disposition de l'écran du Spectrum** (bitmap de
//!   6144 octets puis 768 attributs), attributs 8×8 ;
//! - MODE 2 : 256×192, bitmap **linéaire** (32 octets par ligne), un
//!   attribut par cellule **8×1** à `+$2000` (32 octets par ligne) ;
//! - octet d'attribut (MODE 1 et 2) : `F B P2 P1 P0 I2 I1 I0` ; encre =
//!   CLUT(INK + 8 × BRIGHT), papier = CLUT(PAPER + 8 × BRIGHT) : les deux
//!   couleurs d'un bloc sont dans la même moitié de la CLUT ;
//! - MODE 3 : 512×192, 2 bits par pixel, 128 octets par ligne, bits 7–6 =
//!   pixel de gauche, 4 couleurs (entrées 0–3 de la CLUT).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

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
        name: ts!("couleur SAM"),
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
const fn attr_mode(id: &'static str, name: &'static str, block: Size) -> ModeProfile {
    ModeProfile {
        id,
        name,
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
            width_multiple: 8,
            max: Size::new(256, 192),
        },
        default_size: Size::new(16, 16),
        grid: block,
        constraints: if block.height == 8 {
            ATTR_8X8
        } else {
            ATTR_8X1
        },
        limits: None,
        default_palette: DEFAULT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Index 0–7 : encre/papier avec BRIGHT = 0 ; 8–15 : BRIGHT = 1. Deux couleurs par bloc, de la même moitié de la CLUT. Position par octets (8 pixels)."
        ),
        references: &["sam-tech"],
        composition: None,
    }
}

const ATTR_8X8: &[Constraint] = &[Constraint::BrightHalves {
    block: Size::new(8, 8),
}];
const ATTR_8X1: &[Constraint] = &[Constraint::BrightHalves {
    block: Size::new(8, 1),
}];

/// Modes du SAM Coupé (MODE 1 à 4).
pub const MODES: &[ModeProfile] = &[
    attr_mode(
        "sw-mode1",
        ts!("Logiciel, MODE 1 (256×192, attributs 8×8 comme le Spectrum)"),
        Size::new(8, 8),
    ),
    attr_mode(
        "sw-mode2",
        ts!("Logiciel, MODE 2 (256×192, attributs 8×1)"),
        Size::new(8, 1),
    ),
    ModeProfile {
        id: "sw-mode3",
        name: ts!("Logiciel, MODE 3 (512×192, 4 couleurs parmi 128)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(512, 192)),
        pixel_aspect: PixelAspect::TALL,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(&PALETTE),
            max_entries: 4,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 4,
            max: Size::new(512, 192),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(4, 8),
        constraints: &[],
        limits: None,
        default_palette: &[0, 34, 68, 127],
        support: SupportLevel::NativeExport,
        notes: ts!(
            "2 bits par pixel (bits 7–6 = pixel de gauche), 4 pixels par octet : largeur multiple de 4. Transparence par masque logiciel."
        ),
        references: &["sam-tech"],
        composition: None,
    },
    ModeProfile {
        id: "sw-mode4",
        name: ts!("Logiciel, MODE 4 (256×192, 16 couleurs parmi 128)"),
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
        notes: ts!(
            "2 pixels par octet (quartet fort à gauche) : largeur paire pour un export aligné. Transparence par masque logiciel."
        ),
        references: &["sam-tech"],
        composition: None,
    },
];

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
