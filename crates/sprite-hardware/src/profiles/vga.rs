//! PC MCGA / VGA — sprites logiciels en mode 13h.
//!
//! Règles (référence `pc-vga`, voir `docs/hardware/verification.md`) :
//!
//! - mode 13h (BIOS `INT 10h`, `AX = 0013h`) : 320×200, 256 couleurs,
//!   **un octet par pixel**, mémoire linéaire en `A000:0000`
//!   (`y × 320 + x`), 64 000 octets ;
//! - DAC : 256 registres de 3 × 6 bits (262 144 couleurs) ; écriture par
//!   le port `3C8h` (index de départ) puis trois octets par couleur (R, V,
//!   B, 0–63) sur `3C9h`, index auto-incrémenté ;
//! - aucun sprite matériel ; transparence par masque logiciel ;
//! - pixels non carrés sur un écran 4:3 (rapport 5:6), approchés ici par
//!   des pixels carrés.

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

/// Palette VGA par défaut des 16 premières entrées (couleurs EGA du BIOS),
/// complétée par une rampe de gris ; codes `r << 12 | g << 6 | b` (6 bits).
const fn rgb6(r: u32, g: u32, b: u32) -> u32 {
    r << 12 | g << 6 | b
}

const fn build() -> [u32; 256] {
    let ega: [(u32, u32, u32); 16] = [
        (0, 0, 0),
        (0, 0, 42),
        (0, 42, 0),
        (0, 42, 42),
        (42, 0, 0),
        (42, 0, 42),
        (42, 21, 0),
        (42, 42, 42),
        (21, 21, 21),
        (21, 21, 63),
        (21, 63, 21),
        (21, 63, 63),
        (63, 21, 21),
        (63, 21, 63),
        (63, 63, 21),
        (63, 63, 63),
    ];
    let mut out = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        out[i] = if i < 16 {
            rgb6(ega[i].0, ega[i].1, ega[i].2)
        } else {
            let g = (i as u32 - 16) * 63 / 239;
            rgb6(g, g, g)
        };
        i += 1;
    }
    out
}

static DEFAULT: [u32; 256] = build();

/// Modes du PC MCGA / VGA.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-mode13h",
    name: ts!("Logiciel, mode 13h (320×200, 256 couleurs parmi 262 144)"),
    kind: SpriteKind::Software,
    screen: Some(Size::new(320, 200)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Rgb {
            r_bits: 6,
            g_bits: 6,
            b_bits: 6,
        },
        max_entries: 256,
        rule: PaletteRule::Free,
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Any {
        max: Size::new(320, 200),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(8, 8),
    constraints: &[],
    limits: None,
    default_palette: &DEFAULT,
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Un octet par pixel ; masque logiciel ; palette DAC 6 bits par composante. Pixels réels 5:6 sur écran 4:3 (approchés carrés)."
    ),
    references: &["pc-vga"],
    composition: None,
}];

/// Les trois octets DAC (R, V, B, 0–63) d'un code `r << 12 | g << 6 | b`.
pub fn dac_bytes(code: u32) -> [u8; 3] {
    [
        (code >> 12 & 63) as u8,
        (code >> 6 & 63) as u8,
        (code & 63) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette() {
        assert_eq!(dac_bytes(DEFAULT[15]), [63, 63, 63]);
        assert_eq!(dac_bytes(DEFAULT[6]), [42, 21, 0]);
        assert_eq!(dac_bytes(DEFAULT[255]), [63, 63, 63]);
    }
}
