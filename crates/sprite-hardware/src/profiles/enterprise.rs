//! Enterprise 64/128 — sprites logiciels dans le mode PIXEL de la puce Nick.
//!
//! Règles (référence `enterprise-nick`, voir `docs/hardware/verification.md`) :
//!
//! - Nick affiche ce que décrit une table de paramètres de lignes (LPT) ; les
//!   profils retiennent un écran de 256 lignes en mode PIXEL, 40 créneaux de
//!   2 octets par ligne (marges 11 et 51) : **80 octets par ligne**, adresse
//!   Nick d'un octet `y × 80 + x / pixels_par_octet` ;
//! - 2, 4, 16 ou 256 couleurs : 640, 320, 160 ou 80 pixels par ligne ;
//! - un octet de couleur Nick vaut `G0 R0 B0 G1 R1 B1 G2 R2` du bit 7 au
//!   bit 0, où l'indice 2 est le poids fort (rouge et vert sur 3 bits, bleu
//!   sur 2). Le code matériel de l'éditeur est `r << 5 | g << 2 | b`
//!   (« RRRGGGBB »), converti vers l'octet Nick par l'encodeur ;
//! - les couleurs 0 à 7 (COL0–COL7) appartiennent à l'entrée de LPT ; en
//!   16 couleurs, les couleurs 8 à 15 valent `8 × FIXBIAS + (n − 8)` en
//!   octets Nick : un bloc de 8 couleurs **commun à tout l'écran** qui ne
//!   diffère que par les bits de poids fort de R, V et B
//!   ([`PaletteRule::NickFixBias`]) ;
//! - en 256 couleurs, l'octet de l'écran est la couleur : mode modélisé en
//!   couleur directe 3-3-2.
//!
//! Non géré pour l'instant : mode ATTRIBUTE (cellules 8×1), LPIXEL, mode
//! entrelacé 640×512, palettes différentes selon les bandes de lignes.

use crate::model::*;
use sprite_core::{Size, Transparency};

/// Palette physique : 256 couleurs, rouge et vert sur 3 bits, bleu sur 2.
const RGB332: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 3,
    g_bits: 3,
    b_bits: 2,
};

/// Code éditeur `RRRGGGBB`.
const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r << 5 | g << 2 | b
}

/// Palette par défaut : noir, blanc, rouge, vert, bleu, jaune, cyan, magenta,
/// puis le bloc FIXBIAS 0 (octets Nick 0 à 7 : combinaisons des bits de
/// poids fort, niveaux 4 sur 7 en rouge et vert, 2 sur 3 en bleu). Simple
/// point de départ.
const DEFAULT_16: &[u32] = &[
    rgb(0, 0, 0),
    rgb(7, 7, 3),
    rgb(7, 0, 0),
    rgb(0, 7, 0),
    rgb(0, 0, 3),
    rgb(7, 7, 0),
    rgb(0, 7, 3),
    rgb(7, 0, 3),
    rgb(0, 0, 0),
    rgb(4, 0, 0),
    rgb(0, 4, 0),
    rgb(4, 4, 0),
    rgb(0, 0, 2),
    rgb(4, 0, 2),
    rgb(0, 4, 2),
    rgb(4, 4, 2),
];

/// Mode PIXEL indexé : 8, 4 ou 2 pixels par octet (2, 4 ou 16 couleurs,
/// 640, 320 ou 160 pixels sur les 80 octets d'une ligne).
const fn pixel_mode(
    id: &'static str,
    name: &'static str,
    pixels_per_byte: u32,
    rule: PaletteRule,
    notes: &'static str,
) -> ModeProfile {
    let width = 80 * pixels_per_byte;
    let inks = 1usize << (8 / pixels_per_byte);
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(width, 256)),
        pixel_aspect: match pixels_per_byte {
            8 => PixelAspect::TALL,
            4 => PixelAspect::SQUARE,
            _ => PixelAspect::WIDE,
        },
        color: ColorModel::Indexed {
            physical: RGB332,
            max_entries: inks,
            rule,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: pixels_per_byte,
            max: Size::new(width, 256),
        },
        default_size: if width == 640 {
            Size::new(32, 16)
        } else {
            Size::new(16, 16)
        },
        grid: Size::new(pixels_per_byte, 8),
        constraints: &[],
        limits: None,
        default_palette: DEFAULT_16.split_at(inks).0,
        support: SupportLevel::NativeExport,
        notes,
        references: &["enterprise-nick"],
    }
}

/// Modes de l'Enterprise (mode PIXEL de Nick, écran de 256 lignes).
pub const MODES: &[ModeProfile] = &[
    pixel_mode(
        "sw-pixel2",
        "Logiciel, PIXEL 2 couleurs (640×256)",
        8,
        PaletteRule::Free,
        "8 pixels par octet (bit 7 = gauche), 80 octets par ligne ; couleurs COL0 et COL1 de la LPT.",
    ),
    pixel_mode(
        "sw-pixel4",
        "Logiciel, PIXEL 4 couleurs (320×256)",
        4,
        PaletteRule::Free,
        "4 pixels par octet, bits entrelacés (pixel i : bits 3−i et 7−i), 80 octets par ligne ; COL0 à COL3.",
    ),
    pixel_mode(
        "sw-pixel16",
        "Logiciel, PIXEL 16 couleurs (160×256)",
        2,
        PaletteRule::NickFixBias,
        "2 pixels par octet, bits entrelacés ; couleurs 0–7 libres, 8–15 = bloc FIXBIAS commun à l'écran.",
    ),
    ModeProfile {
        id: "sw-pixel256",
        name: "Logiciel, PIXEL 256 couleurs (80×256)",
        kind: SpriteKind::Software,
        screen: Some(Size::new(80, 256)),
        pixel_aspect: PixelAspect { x: 4, y: 1 },
        color: ColorModel::Direct {
            r_bits: 3,
            g_bits: 3,
            b_bits: 2,
            alpha: false,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(80, 256),
        },
        default_size: Size::new(8, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: &[],
        support: SupportLevel::NativeExport,
        notes: "Un octet de couleur Nick par pixel (G0 R0 B0 G1 R1 B1 G2 R2), 80 octets par ligne.",
        references: &["enterprise-nick"],
    },
];

/// Pixels par octet d'un mode, `None` hors des modes PIXEL.
pub fn pixels_per_byte(mode_id: &str) -> Option<u32> {
    match mode_id {
        "sw-pixel2" => Some(8),
        "sw-pixel4" => Some(4),
        "sw-pixel16" => Some(2),
        "sw-pixel256" => Some(1),
        _ => None,
    }
}

/// Octet de couleur Nick d'un code éditeur `RRRGGGBB`.
///
/// Bits de l'octet Nick (7 → 0) : G0 R0 B0 G1 R1 B1 G2 R2, l'indice 2 étant
/// le poids fort (rouge et vert : bits 2, 1, 0 ; bleu : bits 1, 0, notés ici
/// B1 B0).
pub fn nick_color(code: u32) -> u8 {
    let (r, g, b) = (code >> 5 & 7, code >> 2 & 7, code & 3);
    let bit = |v: u32, k: u32| ((v >> k) & 1) as u8;
    bit(r, 2)
        | bit(g, 2) << 1
        | bit(b, 1) << 2
        | bit(r, 1) << 3
        | bit(g, 1) << 4
        | bit(b, 0) << 5
        | bit(r, 0) << 6
        | bit(g, 0) << 7
}

/// Code éditeur `RRRGGGBB` d'un octet de couleur Nick (inverse de
/// [`nick_color`]).
pub fn code_of_nick(byte: u8) -> u32 {
    let b = u32::from(byte);
    let bit = |k: u32| (b >> k) & 1;
    let r = bit(0) << 2 | bit(3) << 1 | bit(6);
    let g = bit(1) << 2 | bit(4) << 1 | bit(7);
    let bl = bit(2) << 1 | bit(5);
    rgb(r, g, bl)
}

/// FIXBIAS (0–31) d'une palette de 16 couleurs dont les entrées 8 à 15
/// forment un bloc valide, `None` sinon.
pub fn fixbias(codes: &[u32]) -> Option<u8> {
    let block = codes.get(8..16)?;
    let first = nick_color(*block.first()?);
    let bias = first >> 3;
    block
        .iter()
        .enumerate()
        .all(|(n, &c)| nick_color(c) == (bias << 3) | n as u8)
        .then_some(bias)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nick_color_bits() {
        // Vecteurs du dossier (code de MAME) : &49 = rouge vif, &92 = vert
        // vif, &24 = bleu vif, &01 = rouge de poids fort seul.
        assert_eq!(nick_color(rgb(7, 0, 0)), 0x49);
        assert_eq!(nick_color(rgb(0, 7, 0)), 0x92);
        assert_eq!(nick_color(rgb(0, 0, 3)), 0x24);
        assert_eq!(nick_color(rgb(4, 0, 0)), 0x01);
        for b in 0..=255u8 {
            assert_eq!(nick_color(code_of_nick(b)), b);
        }
        // Palette par défaut : bloc FIXBIAS 0.
        assert_eq!(fixbias(DEFAULT_16), Some(0));
        let mut bad = DEFAULT_16.to_vec();
        bad[9] = rgb(7, 7, 3);
        assert_eq!(fixbias(&bad), None);
    }
}
