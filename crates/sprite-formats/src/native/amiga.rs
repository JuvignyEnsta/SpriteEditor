//! Amiga OCS/ECS : structure de sprite DMA en mémoire Chip.
//!
//! Référence : `[amiga-hrm]` dans `docs/hardware/verification.md`.
//!
//! Mots de 16 bits **gros-boutistes** :
//!
//! 1. `SPRxPOS` = `VSTART[7:0] << 8 | HSTART[8:1]` ;
//! 2. `SPRxCTL` = `VSTOP[7:0] << 8 | VSTART[8] << 2 | VSTOP[8] << 1 |
//!    HSTART[0]` (bit 7 ATTACH à 0), avec `VSTOP = VSTART + hauteur` ;
//! 3. pour chaque ligne : `SPRxDATA` (bit de poids faible de la couleur) puis
//!    `SPRxDATB` (bit de poids fort), bit 15 = pixel de gauche ;
//! 4. deux mots nuls de fin.
//!
//! Position exportée par défaut : `VSTART = $2C`, `HSTART = $80` (coin
//! supérieur gauche d'une fenêtre d'affichage standard `DIWSTRT = $2C81`).
//! Une routine qui déplace le sprite réécrit simplement les deux premiers
//! mots.

use crate::error::FormatError;
use sprite_core::{Frame, Point};

/// VSTART par défaut (première ligne visible d'un affichage standard).
pub const DEFAULT_VSTART: u16 = 0x2C;
/// HSTART par défaut (bord gauche d'un affichage standard).
pub const DEFAULT_HSTART: u16 = 0x80;

/// Mots de contrôle pour une position et une hauteur.
pub fn control_words(hstart: u16, vstart: u16, height: u16) -> (u16, u16) {
    let vstop = vstart + height;
    let pos = (vstart & 0xFF) << 8 | (hstart >> 1) & 0xFF;
    let ctl =
        (vstop & 0xFF) << 8 | ((vstart >> 8) & 1) << 2 | ((vstop >> 8) & 1) << 1 | (hstart & 1);
    (pos, ctl)
}

/// Encode une frame (16 pixels de large) en structure de sprite complète.
///
/// # Erreurs
/// Largeur ≠ 16, index > 3.
pub fn encode_sprite(frame: &Frame, hstart: u16, vstart: u16) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if size.width != 16 {
        return Err(FormatError::Unsupported(
            "un sprite Amiga mesure 16 pixels de large".into(),
        ));
    }
    let (pos, ctl) = control_words(hstart, vstart, size.height as u16);
    let mut words = vec![pos, ctl];
    for y in 0..size.height as i32 {
        let (mut a, mut b) = (0u16, 0u16);
        for x in 0..16 {
            let v = frame.pixels.get(Point::new(x, y)).unwrap_or(0);
            if v > 3 {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!("pixel ({x}, {y}) : index {v} > 3"),
                });
            }
            let bit = 0x8000u16 >> x;
            if v & 1 != 0 {
                a |= bit;
            }
            if v & 2 != 0 {
                b |= bit;
            }
        }
        words.push(a);
        words.push(b);
    }
    words.extend([0, 0]);
    Ok(words.iter().flat_map(|w| w.to_be_bytes()).collect())
}

/// Encode une frame 4 bits par pixel en paire de sprites attachés :
/// `(structure du sprite pair, structure du sprite impair)`. Le sprite pair
/// porte les bits 0–1 de la couleur, l'impair les bits 2–3 et le bit
/// ATTACH (bit 7 de `SPRxCTL`). Les deux sont à la même position.
///
/// # Erreurs
/// Largeur ≠ 16, index > 15.
pub fn encode_attached(
    frame: &Frame,
    hstart: u16,
    vstart: u16,
) -> Result<(Vec<u8>, Vec<u8>), FormatError> {
    let mut low = frame.clone();
    let mut high = frame.clone();
    for (i, &v) in frame.pixels.data().iter().enumerate() {
        if v > 15 {
            return Err(FormatError::NotCompliant {
                count: 1,
                first: format!("pixel {} : index {v} > 15", i),
            });
        }
        low.pixels.data_mut()[i] = v & 3;
        high.pixels.data_mut()[i] = v >> 2;
    }
    let even = encode_sprite(&low, hstart, vstart)?;
    let mut odd = encode_sprite(&high, hstart, vstart)?;
    // ATTACH : bit 7 du mot SPRxCTL (octet de poids faible du 2ᵉ mot).
    odd[3] |= 0x80;
    Ok((even, odd))
}

/// Décode une paire attachée en index 0–15.
///
/// # Erreurs
/// Structures incohérentes ou bit ATTACH absent.
pub fn decode_attached(even: &[u8], odd: &[u8]) -> Result<Vec<u32>, FormatError> {
    if odd.get(3).is_none_or(|b| b & 0x80 == 0) {
        return Err(FormatError::Corrupt(
            "bit ATTACH absent du sprite impair".into(),
        ));
    }
    let mut odd_clean = odd.to_vec();
    odd_clean[3] &= 0x7F;
    let (_, lo) = decode_sprite(even)?;
    let (_, hi) = decode_sprite(&odd_clean)?;
    Ok(lo.iter().zip(&hi).map(|(l, h)| l | h << 2).collect())
}

/// Décode une structure de sprite : `(hauteur, index par pixel)`.
///
/// # Erreurs
/// Structure tronquée ou incohérente.
pub fn decode_sprite(bytes: &[u8]) -> Result<(u16, Vec<u32>), FormatError> {
    let words: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    if words.len() < 4 {
        return Err(FormatError::Corrupt(
            "structure de sprite trop courte".into(),
        ));
    }
    let vstart = (words[0] >> 8) | ((words[1] >> 2) & 1) << 8;
    let vstop = (words[1] >> 8) | ((words[1] >> 1) & 1) << 8;
    let height = vstop.wrapping_sub(vstart);
    let needed = 2 + 2 * height as usize + 2;
    if words.len() != needed {
        return Err(FormatError::Corrupt(format!(
            "{} mots au lieu de {needed}",
            words.len()
        )));
    }
    let mut out = Vec::with_capacity(16 * height as usize);
    for y in 0..height as usize {
        let (a, b) = (words[2 + 2 * y], words[3 + 2 * y]);
        for x in 0..16 {
            let bit = 0x8000u16 >> x;
            out.push(u32::from(a & bit != 0) | u32::from(b & bit != 0) << 1);
        }
    }
    Ok((height, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Raster, Size};

    #[test]
    fn reference_vector() {
        let mut f = Frame::new(Size::new(16, 2), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 1); // DATA bit 15
        f.pixels.set(Point::new(1, 0), 2); // DATB bit 14
        f.pixels.set(Point::new(15, 1), 3); // les deux, bit 0
        let b = encode_sprite(&f, DEFAULT_HSTART, DEFAULT_VSTART).unwrap();
        assert_eq!(
            b,
            vec![
                0x2C, 0x40, // POS : VSTART $2C, HSTART $80 >> 1
                0x2E, 0x00, // CTL : VSTOP $2E
                0x80, 0x00, 0x40, 0x00, // ligne 0
                0x00, 0x01, 0x00, 0x01, // ligne 1
                0x00, 0x00, 0x00, 0x00, // fin
            ]
        );
        assert_eq!(decode_sprite(&b).unwrap(), (2, f.pixels.data().to_vec()));
    }

    #[test]
    fn attached_pair_reference_vector() {
        let mut f = Frame::new(Size::new(16, 1), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 0b1101); // impair B=1 A=1 ; pair B=0 A=1
        f.pixels.set(Point::new(15, 0), 0b0110); // impair A=1 ; pair B=1
        let (even, odd) = encode_attached(&f, DEFAULT_HSTART, DEFAULT_VSTART).unwrap();
        assert_eq!(&even[4..8], &[0x80, 0x00, 0x00, 0x01]);
        assert_eq!(&odd[4..8], &[0x80, 0x01, 0x80, 0x00]);
        assert_eq!(odd[3], 0x80); // ATTACH
        assert_eq!(even[3], 0x00);
        assert_eq!(
            decode_attached(&even, &odd).unwrap(),
            f.pixels.data().to_vec()
        );
        assert!(decode_attached(&even, &even).is_err());
    }

    #[test]
    fn ninth_bits_of_positions() {
        // VSTART 255, hauteur 2 → VSTOP 257 (bit 8) ; HSTART impair.
        let (pos, ctl) = control_words(0x101, 255, 2);
        assert_eq!(pos, 0xFF80);
        assert_eq!(ctl, 0x0100 | 0b011);
    }

    #[test]
    fn roundtrip_random() {
        for seed in 0..20u32 {
            let px = Raster::from_fn(Size::new(16, 7), |p| {
                (seed.wrapping_mul(31) ^ (p.x * 7 + p.y * 13) as u32) % 4
            })
            .unwrap();
            let f = Frame::from_parts(px.clone(), None).unwrap();
            let b = encode_sprite(&f, 0x90, 0x40).unwrap();
            assert_eq!(decode_sprite(&b).unwrap().1, px.data().to_vec());
        }
    }
}
