//! MSX2 (V9938) : sprites en mode 2 — motifs, table de couleurs et palette.
//!
//! Référence : `[v9938]` dans `docs/hardware/verification.md`.
//!
//! - **Motifs** : identiques au TMS9918 (8 octets en 8×8 ; 32 octets en
//!   16×16, blocs haut-gauche, bas-gauche, haut-droit, bas-droit ; bit 7 =
//!   pixel de gauche ; 1 = pixel coloré).
//! - **Table de couleurs** : 16 octets par sprite, un par ligne : bits 3–0 =
//!   code couleur (index de palette) de la ligne, bits 7–4 à 0 (EC, CC, IC non
//!   utilisés). Lignes vides : 0. En 8×8, seuls les octets 0–7 sont lus ; les
//!   octets 8–15 sont écrits à 0.
//! - **Palette** : 16 entrées × 2 octets, à envoyer sur le port #9A après
//!   avoir écrit 0 dans R#16 : octet 1 = `0 R2 R1 R0 0 B2 B1 B0`, octet 2 =
//!   `0 0 0 0 0 G2 G1 G0`.

use crate::error::FormatError;
use crate::native::msx1;
use sprite_core::{Frame, HwColor, Point};
use sprite_i18n::tr;

/// Motif d'une frame : pixels non transparents (index ≠ 0) → bit 1.
///
/// # Erreurs
/// Taille autre que 8×8 / 16×16.
pub fn encode_pattern(frame: &Frame) -> Result<Vec<u8>, FormatError> {
    let mut binary = frame.clone();
    for v in binary.pixels.data_mut() {
        *v = u32::from(*v != 0);
    }
    msx1::encode_pattern(&binary)
}

/// Table de couleurs (16 octets) d'une frame. `codes` donne la couleur
/// matérielle de chaque index : comme le validateur, deux index de même
/// couleur sont équivalents (le premier rencontré sur la ligne est écrit).
///
/// # Erreurs
/// Ligne à plusieurs couleurs matérielles ou index > 15.
pub fn encode_colors(frame: &Frame, codes: &[HwColor]) -> Result<[u8; 16], FormatError> {
    let size = frame.size();
    let mut out = [0u8; 16];
    for y in 0..size.height.min(16) {
        let mut colour: Option<(u32, Option<HwColor>)> = None;
        for x in 0..size.width {
            let v = frame
                .pixels
                .get(Point::new(x as i32, y as i32))
                .unwrap_or(0);
            if v == 0 {
                continue;
            }
            let code = codes.get(v as usize).copied();
            let clash = colour.is_some_and(|(_, c)| c != code || code.is_none());
            if v > 15 || clash {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: tr!("ligne {y} : plusieurs couleurs ou index {v} > 15"),
                });
            }
            colour.get_or_insert((v, code));
        }
        out[y as usize] = colour.map_or(0, |(v, _)| v as u8);
    }
    Ok(out)
}

/// Palette au format des registres V9938 (2 octets par entrée).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    codes
        .iter()
        .flat_map(|c| {
            let r = (c.0 >> 6) & 7;
            let g = (c.0 >> 3) & 7;
            let b = c.0 & 7;
            [(r << 4 | b) as u8, g as u8]
        })
        .collect()
}

/// Reconstruit les index d'une frame à partir du motif et de la table de
/// couleurs (décodeur inverse).
///
/// # Erreurs
/// Motif invalide.
pub fn decode(pattern: &[u8], colors: &[u8; 16]) -> Result<Vec<u32>, FormatError> {
    let (size, bits) = msx1::decode_pattern(pattern)?;
    Ok(bits
        .iter()
        .enumerate()
        .map(|(i, &b)| {
            let y = i / size.width as usize;
            if b == 1 { (colors[y] & 0x0F) as u32 } else { 0 }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::Size;

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(16, 16), 0).unwrap();
        for x in 0..8 {
            f.pixels.set(Point::new(x, 0), 5);
        }
        f.pixels.set(Point::new(15, 15), 9);
        let pat = encode_pattern(&f).unwrap();
        assert_eq!((pat[0], pat[31]), (0xFF, 0x01));
        let codes: Vec<HwColor> = (0..16).map(|i| HwColor(i * 7)).collect();
        let col = encode_colors(&f, &codes).unwrap();
        assert_eq!(col[0], 5);
        assert_eq!(col[1], 0);
        assert_eq!(col[15], 9);
        assert_eq!(decode(&pat, &col).unwrap(), f.pixels.data().to_vec());
        // Palette : R=1, G=6, B=1 → 0x11, 0x06 ; R=7 G=7 B=7 → 0x77, 0x07.
        assert_eq!(
            encode_palette(&[HwColor(1 << 6 | 6 << 3 | 1), HwColor(0x1FF)]),
            vec![0x11, 0x06, 0x77, 0x07]
        );
    }

    #[test]
    fn two_colours_on_a_line_refused_but_duplicate_entries_accepted() {
        let mut f = Frame::new(Size::new(8, 8), 0).unwrap();
        f.pixels.set(Point::new(0, 3), 2);
        f.pixels.set(Point::new(1, 3), 4);
        let distinct: Vec<HwColor> = (0..16).map(HwColor).collect();
        assert!(encode_colors(&f, &distinct).is_err());
        // Entrées 2 et 4 de même couleur : une seule couleur matérielle.
        let mut same = distinct.clone();
        same[4] = same[2];
        assert_eq!(encode_colors(&f, &same).unwrap()[3], 2);
    }
}
