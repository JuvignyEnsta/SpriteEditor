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
//!
//! ## Sprites relatifs (modes `hw-composite-8bit` et `hw-composite-4bit`)
//!
//! ADR-058 ; règles dans `crate::compose` (`CompositionRule::NextRelative`).
//! Établies d'après wiki.specnext.dev/Sprites (*Relative Sprites*) et le VHDL
//! `sprites.vhd` (l. 756–804 : attributs d'un relatif ; l. 900–948 :
//! mémorisation de la dernière ancre), puis vérifiées dans CSpect
//! (`sprite-verify next-composite`) :
//!
//! - un sprite est **relatif** quand le bit E (bit 6 de l'attribut 3) est à 1
//!   et les bits 7–6 de l'attribut 4 valent `01` ; tout autre sprite est une
//!   **ancre** dont le module garde position, visibilité, offset de palette,
//!   motif, format (bit H) et type (bit T) ;
//! - les X et Y d'un relatif sont des décalages signés de 8 bits (−128 à
//!   127) ; l'attribut 2 porte l'offset de palette (bits 7–4), les miroirs,
//!   la rotation et PR (bit 0 : offset relatif à celui de l'ancre) ;
//!   l'attribut 4 vaut `0 1 N6 XX YY PO` (composite) ;
//! - `T = 0` composite, `T = 1` unifié (le VHDL, l. 924, tranche le désaccord
//!   du wiki) ; en unifié, rotation, miroirs et agrandissement de l'ancre
//!   transforment les décalages des relatifs et s'appliquent à leurs motifs ;
//! - l'image composée mesure de 16×16 à 128×128 pixels par pas de 16 : avec
//!   l'ancre dans l'image, les décalages restent dans −112…112.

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

/// Palette par défaut des sprites relatifs 4 bits : 256 entrées, 16 tranches
/// de 16. Tranche 0 : la palette 4 bits par défaut (conversion sans perte
/// depuis `hw-sprite-4bit`) ; tranches 1 à 15 : l'identité RGB332.
const fn build_composite4() -> [u32; 256] {
    let mut out = build256();
    let mut i = 0;
    while i < 16 {
        out[i] = DEFAULT_4BIT[i];
        i += 1;
    }
    out
}

static DEFAULT_COMPOSITE_4BIT: [u32; 256] = build_composite4();

/// Sprites matériels au plus (et tuiles au plus d'un sprite composé).
pub const SPRITE_COUNT: u8 = 128;

const LIMITS: HardwareLimits = HardwareLimits {
    max_sprites: Some(128),
    max_per_line: Some(100),
    uniform_size: true,
    or_combine: false,
    notes: ts!(
        "128 sprites ; au moins 100 sprites non agrandis par ligne (budget de cycles, davantage selon la synchronisation vidéo) ; le sprite 127 est devant par défaut."
    ),
};

const COMPOSITE_LIMITS: HardwareLimits = HardwareLimits {
    uniform_size: false,
    notes: ts!(
        "128 sprites (une tuile 16×16 par sprite) ; au moins 100 sprites non agrandis par ligne, une tuile comptant sur les 16 lignes de sa rangée ; le sprite 127 est devant par défaut."
    ),
    ..LIMITS
};

/// Taille des images composées : de 16×16 à 128×128 par pas de 16 (tuiles
/// entières, décalages des relatifs dans −112…112).
const COMPOSITE_SIZE: SizeRule = SizeRule::Grid {
    step: 16,
    min: 16,
    max: 128,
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
    ModeProfile {
        id: "hw-composite-8bit",
        name: ts!("Sprites relatifs 8 bits (ancre + relatifs, 256 couleurs parmi 512)"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(256, 192)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: RGB9,
            max_entries: 256,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Index(0xE3),
        size_rule: COMPOSITE_SIZE,
        default_size: Size::new(32, 32),
        grid: Size::new(16, 16),
        constraints: &[],
        limits: Some(COMPOSITE_LIMITS),
        default_palette: &DEFAULT_8BIT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Image de 16×16 à 128×128 (pas de 16) découpée en tuiles 16×16 : la première tuile de la pile est l'ancre, les suivantes des sprites relatifs (décalages signés de 8 bits). Un octet par pixel, index transparent $E3, une seule palette de 256 couleurs. Type composite ou unifié (rotation, miroirs et agrandissement de l'ancre appliqués au groupe)."
        ),
        references: &["next-sprites"],
        composition: Some(CompositionRule::NextRelative {
            four_bit: false,
            max_sprites: SPRITE_COUNT,
        }),
    },
    ModeProfile {
        id: "hw-composite-4bit",
        name: ts!("Sprites relatifs 4 bits (ancre + relatifs, 16 couleurs par tuile)"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(256, 192)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: RGB9,
            max_entries: 256,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Index(3),
        size_rule: COMPOSITE_SIZE,
        default_size: Size::new(32, 32),
        grid: Size::new(16, 16),
        constraints: &[],
        limits: Some(COMPOSITE_LIMITS),
        default_palette: &DEFAULT_COMPOSITE_4BIT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Image en index de la palette des sprites (256 entrées, 16 tranches de 16) découpée en tuiles 16×16 ; chaque tuile a son offset de palette et n'emploie que sa tranche (15 couleurs + transparent : le quartet 3 est transparent). Index transparent 3. Ancre puis relatifs, type composite ou unifié."
        ),
        references: &["next-sprites"],
        composition: Some(CompositionRule::NextRelative {
            four_bit: true,
            max_sprites: SPRITE_COUNT,
        }),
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
        // Palette des relatifs 4 bits : tranche 0 = palette 4 bits.
        assert_eq!(DEFAULT_COMPOSITE_4BIT[..16], DEFAULT_4BIT);
        assert_eq!(DEFAULT_COMPOSITE_4BIT[16..], DEFAULT_8BIT[16..]);
    }
}
