//! SAM Coupé MODE 4 : sprite linéaire 4 bits par pixel (+ masque) et CLUT.
//!
//! Référence : `[sam-tech]` dans `docs/hardware/verification.md`.
//!
//! - Pour chaque frame : lignes de haut en bas, `largeur / 2` octets par
//!   ligne ; **quartet de poids fort = pixel de gauche** (comme la mémoire
//!   écran MODE 4, 128 octets par ligne).
//! - Sprite masqué : chaque octet de données est **précédé** de son masque ;
//!   quartet de masque `F` pour un pixel transparent (dont la donnée vaut 0),
//!   `0` pour un pixel opaque. Affichage : `écran = (écran AND masque) OR
//!   donnée`.
//! - Palette : 16 octets, valeurs CLUT (codes 0–127) des entrées 0 à 15.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};

/// Encode une frame.
///
/// # Erreurs
/// Largeur impaire ou index > 15.
pub fn encode_frame(frame: &Frame, masked: bool, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(2) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} impaire",
            size.width
        )));
    }
    let mut out =
        Vec::with_capacity((size.width / 2 * size.height * if masked { 2 } else { 1 }) as usize);
    for y in 0..size.height as i32 {
        for bx in 0..(size.width / 2) as i32 {
            let (mut mask, mut data) = (0u8, 0u8);
            for (k, shift) in [(0, 4u8), (1, 0u8)] {
                let p = Point::new(bx * 2 + k, y);
                if frame.is_opaque(p, t) {
                    let v = frame.pixels.get(p).unwrap_or(0);
                    if v > 15 {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: format!("pixel ({}, {y}) : index {v} > 15", p.x),
                        });
                    }
                    data |= (v as u8) << shift;
                } else {
                    mask |= 0x0F << shift;
                }
            }
            if masked {
                out.push(mask);
            }
            out.push(data);
        }
    }
    Ok(out)
}

/// Décode une frame : `None` = transparent, sinon index 0–15.
///
/// # Erreurs
/// Longueur incohérente.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    masked: bool,
) -> Result<Vec<Option<u32>>, FormatError> {
    let step = if masked { 2 } else { 1 };
    let expected = (width / 2 * height) as usize * step;
    if bytes.len() != expected || !width.is_multiple_of(2) {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {expected}",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for chunk in bytes.chunks_exact(step) {
        let (mask, data) = if masked {
            (chunk[0], chunk[1])
        } else {
            (0, chunk[0])
        };
        for shift in [4u8, 0] {
            out.push(if (mask >> shift) & 0x0F == 0x0F {
                None
            } else {
                Some(((data >> shift) & 0x0F) as u32)
            });
        }
    }
    Ok(out)
}

/// CLUT : 16 octets (codes des entrées 0 à 15, entrées absentes à 0).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    (0..16)
        .map(|i| codes.get(i).map_or(0, |c| (c.0 & 0x7F) as u8))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(4, 1), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 0xA);
        f.pixels.set(Point::new(1, 0), 0x3);
        f.pixels.set(Point::new(2, 0), 0xF);
        f.paint(Point::new(3, 0), Ink::Erase, Transparency::Mask);
        let b = encode_frame(&f, true, Transparency::Mask).unwrap();
        // Octet 1 : masque 00, données A3 ; octet 2 : masque 0F (pixel droit transparent), données F0.
        assert_eq!(b, vec![0x00, 0xA3, 0x0F, 0xF0]);
        assert_eq!(
            decode_frame(&b, 4, 1, true).unwrap(),
            vec![Some(0xA), Some(3), Some(0xF), None]
        );
        assert_eq!(
            encode_frame(&f, false, Transparency::Mask).unwrap(),
            vec![0xA3, 0xF0]
        );
        assert_eq!(
            encode_palette(&[HwColor(80), HwColor(127)])[..3],
            [80, 127, 0]
        );
        assert!(
            encode_frame(
                &Frame::new(Size::new(3, 1), 0).unwrap(),
                false,
                Transparency::Mask
            )
            .is_err()
        );
    }
}
