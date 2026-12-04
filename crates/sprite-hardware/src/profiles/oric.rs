//! Oric-1 / Atmos — sprites logiciels en mode HIRES.
//!
//! Règles (référence `oric-hires`, voir `docs/hardware/verification.md`,
//! d'après le manuel de l'Atmos, la ROM 1.1 désassemblée et le code
//! d'Oricutron) :
//!
//! - HIRES : `$A000`–`$BF3F`, 200 lignes de 40 octets, 240×200 pixels,
//!   6 pixels par octet ;
//! - octet avec bits 6 et 5 à 0 : **attribut série** (0–7 encre, 16–23
//!   papier, 8–15 jeux de caractères/clignotement, 24–31 mode vidéo) ; sa
//!   cellule s'affiche en couleur de papier ; sinon octet de données :
//!   bits 5–0 = pixels, **bit 5 = pixel de gauche**, 1 = encre, 0 = papier ;
//! - bit 7 : vidéo inverse de la seule cellule (encre et papier → `7 − c`) ;
//! - au début de chaque ligne : encre 7 (blanc), papier 0 (noir).
//!
//! L'éditeur modélise un sprite HIRES à deux couleurs logiques (papier =
//! index 0, encre = index 1) avec masque ; les couleurs réelles sont celles
//! des attributs de la ligne à l'endroit où le sprite est affiché (gérés
//! par le programme).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

const fn c(code: u32, name: &'static str, r: u8, g: u8, b: u8) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::rgb(r, g, b),
    }
}

/// Les 8 couleurs de l'ULA (valeurs d'Oricutron).
pub static PALETTE: [PaletteColor; 8] = [
    c(0, ts!("noir"), 0, 0, 0),
    c(1, ts!("rouge"), 255, 0, 0),
    c(2, ts!("vert"), 0, 255, 0),
    c(3, ts!("jaune"), 255, 255, 0),
    c(4, ts!("bleu"), 0, 0, 255),
    c(5, ts!("magenta"), 255, 0, 255),
    c(6, ts!("cyan"), 0, 255, 255),
    c(7, ts!("blanc"), 255, 255, 255),
];

/// Modes de l'Oric-1 / Atmos.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-hires",
    name: ts!("Logiciel, HIRES 240×200 (encre/papier de la ligne, cellules de 6 pixels)"),
    kind: SpriteKind::Software,
    screen: Some(Size::new(240, 200)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Fixed(&PALETTE),
        max_entries: 2,
        rule: PaletteRule::Free,
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Aligned {
        width_multiple: 6,
        max: Size::new(240, 200),
    },
    default_size: Size::new(12, 16),
    grid: Size::new(6, 1),
    constraints: &[],
    limits: None,
    default_palette: &[0, 7],
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Index 0 = papier, 1 = encre (couleurs d'aperçu : celles des attributs de la ligne à l'affichage). Position par cellules de 6 pixels ; le bit 6 de chaque octet exporté est à 1 (jamais un attribut)."
    ),
    references: &["oric-hires"],
    composition: None,
}];

/// Décode une cellule (octet) d'une ligne HIRES : met à jour `(encre,
/// papier)` si c'est un attribut et renvoie les 6 index de couleur
/// affichés.
pub fn decode_cell(byte: u8, ink: &mut u8, paper: &mut u8) -> [u8; 6] {
    let inverse = byte & 0x80 != 0;
    let v = byte & 0x7F;
    if v & 0x60 == 0 {
        match v {
            0..=7 => *ink = v,
            16..=23 => *paper = v - 16,
            _ => {}
        }
        let p = if inverse { 7 - *paper } else { *paper };
        return [p; 6];
    }
    let (i, p) = if inverse {
        (7 - *ink, 7 - *paper)
    } else {
        (*ink, *paper)
    };
    let mut out = [p; 6];
    for (k, o) in out.iter_mut().enumerate() {
        if v & (0x20 >> k) != 0 {
            *o = i;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells() {
        let (mut ink, mut paper) = (7, 0);
        // Bit 5 = pixel de gauche.
        assert_eq!(decode_cell(0x60, &mut ink, &mut paper), [7, 0, 0, 0, 0, 0]);
        // Attribut encre rouge : cellule en papier, encre changée.
        assert_eq!(decode_cell(1, &mut ink, &mut paper), [0; 6]);
        assert_eq!(decode_cell(0x41, &mut ink, &mut paper), [0, 0, 0, 0, 0, 1]);
        // Inverse : encre 1 → 6, papier 0 → 7.
        assert_eq!(decode_cell(0xC1, &mut ink, &mut paper), [7, 7, 7, 7, 7, 6]);
        // Attribut papier bleu inversé : cellule en 7 − 4 = 3.
        assert_eq!(decode_cell(0x80 | 20, &mut ink, &mut paper), [3; 6]);
        assert_eq!(paper, 4);
    }
}
