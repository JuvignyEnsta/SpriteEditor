//! ZX Spectrum Next — sprites matériels 16×16 (8 bits et 4 bits).
//!
//! Règles (référence `next-sprites`, voir `docs/hardware/verification.md`,
//! établies d'après le wiki officiel et le VHDL du cœur `sprites.vhd`) :
//!
//! - 128 sprites de 16×16 pixels ; mémoire de motifs de 16 Ko : 64 motifs
//!   8 bits (256 octets, un octet par pixel) ou 128 motifs 4 bits (128
//!   octets, **quartet fort = pixel de gauche**) ;
//! - palette des sprites : 256 entrées de 9 bits (`RRRGGGBBB`, 512
//!   couleurs) ; un sprite 4 bits utilise les 16 entrées
//!   `offset × 16 … offset × 16 + 15` (offset dans l'attribut 2) ;
//! - transparence : la valeur **brute** du motif est comparée au registre
//!   `$4B` (défaut `$E3`) : octet entier en 8 bits, quartet bas (3) en
//!   4 bits ;
//! - au moins 100 sprites non agrandis par ligne (budget de cycles à
//!   28 MHz) ; ordre de tracé 0 → 127, le sprite 127 devant par défaut.

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

/// Code 9 bits (`r << 6 | g << 3 | b`) de l'entrée `i` de la palette par
/// défaut (identité RGB332, 3ᵉ bit bleu = B1 OU B0).
const fn identity(i: u32) -> u32 {
    let r = i >> 5 & 7;
    let g = i >> 2 & 7;
    let b2 = i & 3;
    let b = b2 << 1 | ((b2 >> 1) | (b2 & 1));
    r << 6 | g << 3 | b
}

const fn build256() -> [u32; 256] {
    let mut out = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        out[i] = identity(i as u32);
        i += 1;
    }
    out
}

static DEFAULT_8BIT: [u32; 256] = build256();
/// Palette 4 bits par défaut : les 16 premières entrées de l'identité ne
/// donnent que des noirs et des bleus ; on prend 16 couleurs distinctes de
/// l'identité (l'entrée 3 reste la couleur transparente `$03`).
static DEFAULT_4BIT: [u32; 16] = [
    identity(0x00),
    identity(0xFF),
    identity(0xE0),
    identity(0x03),
    identity(0x1C),
    identity(0xFC),
    identity(0x1F),
    identity(0xE7),
    identity(0x92),
    identity(0x6D),
    identity(0xF0),
    identity(0x8C),
    identity(0x13),
    identity(0xB6),
    identity(0x49),
    identity(0xF3),
];

const RGB9: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 3,
    g_bits: 3,
    b_bits: 3,
};

const LIMITS: HardwareLimits = HardwareLimits {
    max_sprites: Some(128),
    max_per_line: Some(100),
    uniform_size: true,
    or_combine: false,
    notes: ts!(
        "128 sprites ; au moins 100 sprites non agrandis par ligne (budget de cycles, davantage selon la synchronisation vidéo) ; le sprite 127 est devant par défaut."
    ),
};

/// Modes du Spectrum Next.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "hw-sprite-8bit",
        name: ts!("Sprite matériel 16×16, 256 couleurs parmi 512"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(256, 192)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: RGB9,
            max_entries: 256,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Index(0xE3),
        size_rule: SizeRule::Fixed(Size::new(16, 16)),
        default_size: Size::new(16, 16),
        grid: Size::new(16, 16),
        constraints: &[],
        limits: Some(LIMITS),
        default_palette: &DEFAULT_8BIT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Un octet par pixel ; index transparent $E3 (registre $4B par défaut). Palette par défaut : identité RGB332."
        ),
        references: &["next-sprites"],
        composition: None,
    },
    ModeProfile {
        id: "hw-sprite-4bit",
        name: ts!("Sprite matériel 16×16, 16 couleurs parmi 512"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(256, 192)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: RGB9,
            max_entries: 16,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Index(3),
        size_rule: SizeRule::Fixed(Size::new(16, 16)),
        default_size: Size::new(16, 16),
        grid: Size::new(16, 16),
        constraints: &[],
        limits: Some(LIMITS),
        default_palette: &DEFAULT_4BIT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Deux pixels par octet (quartet fort à gauche) ; quartet transparent 3 (quartet bas de $4B = $E3). Les 16 couleurs occupent une tranche de 16 entrées de la palette des sprites (offset choisi au placement)."
        ),
        references: &["next-sprites"],
        composition: None,
    },
];

/// Les deux octets à écrire dans NextReg `$44` pour un code 9 bits :
/// `RRRGGGBB`, puis `0000000B` (bit bleu de poids faible ; bits 7–1 à 0
/// pour les sprites).
pub fn palette_bytes(code: u32) -> [u8; 2] {
    let r = code >> 6 & 7;
    let g = code >> 3 & 7;
    let b = code & 7;
    [(r << 5 | g << 2 | b >> 1) as u8, (b & 1) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_palette() {
        // $E3 = magenta (R 7, G 0, B 3 → 9 bits 111 000 111).
        assert_eq!(DEFAULT_8BIT[0xE3], 7 << 6 | 7);
        assert_eq!(palette_bytes(DEFAULT_8BIT[0xE3]), [0xE3, 1]);
        // $02 : B1 B0 = 10 → bleu 9 bits 101.
        assert_eq!(DEFAULT_8BIT[2] & 7, 0b101);
        assert_eq!(palette_bytes(0), [0, 0]);
        assert_eq!(DEFAULT_4BIT[3], DEFAULT_8BIT[3]);
    }
}
