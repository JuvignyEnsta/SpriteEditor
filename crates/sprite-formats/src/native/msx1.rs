//! MSX1 (TMS9918A) : motifs de sprites pour la table des générateurs de
//! sprites.
//!
//! Référence : `[tms9918]` dans `docs/hardware/verification.md`.
//!
//! - 8×8 : 8 octets, un par ligne, bit 7 = pixel de gauche ;
//! - 16×16 : 32 octets = 4 blocs de 8 octets dans l'ordre **haut-gauche,
//!   bas-gauche, haut-droit, bas-droit**. Le numéro de motif d'un sprite
//!   16×16 dans la table d'attributs doit être un multiple de 4.
//!
//! Bit 1 = couleur du sprite (index logique 1), bit 0 = transparent. La
//! couleur (code 1–15) est un attribut du plan, listée dans le manifeste.

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size};
use sprite_i18n::tr;

/// Encode un motif.
///
/// # Erreurs
/// Taille autre que 8×8/16×16, index > 1.
pub fn encode_pattern(frame: &Frame) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let quadrants: &[(i32, i32)] = match (size.width, size.height) {
        (8, 8) => &[(0, 0)],
        (16, 16) => &[(0, 0), (0, 8), (8, 0), (8, 8)],
        _ => {
            return Err(FormatError::Unsupported(tr!(
                "un sprite TMS9918 mesure 8×8 ou 16×16"
            )));
        }
    };
    let mut out = Vec::with_capacity(quadrants.len() * 8);
    for &(qx, qy) in quadrants {
        for y in 0..8 {
            let mut b = 0u8;
            for x in 0..8 {
                let v = frame.pixels.get(Point::new(qx + x, qy + y)).unwrap_or(0);
                match v {
                    0 => {}
                    1 => b |= 0x80 >> x,
                    _ => {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: format!("pixel ({}, {}) : index {v} > 1", qx + x, qy + y),
                        });
                    }
                }
            }
            out.push(b);
        }
    }
    Ok(out)
}

/// Décode un motif de 8 ou 32 octets.
///
/// # Erreurs
/// Longueur incorrecte.
pub fn decode_pattern(bytes: &[u8]) -> Result<(Size, Vec<u32>), FormatError> {
    let (size, quadrants): (Size, &[(usize, usize)]) = match bytes.len() {
        8 => (Size::new(8, 8), &[(0, 0)]),
        32 => (Size::new(16, 16), &[(0, 0), (0, 8), (8, 0), (8, 8)]),
        n => return Err(FormatError::Corrupt(tr!("motif de {n} octets"))),
    };
    let w = size.width as usize;
    let mut out = vec![0u32; size.area()];
    for (q, &(qx, qy)) in quadrants.iter().enumerate() {
        for y in 0..8 {
            let b = bytes[q * 8 + y];
            for x in 0..8 {
                out[(qy + y) * w + qx + x] = (b >> (7 - x) & 1) as u32;
            }
        }
    }
    Ok((size, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::Raster;

    #[test]
    fn quadrant_order_reference_vector() {
        let mut f = Frame::new(Size::new(16, 16), 0).unwrap();
        for x in 8..16 {
            f.pixels.set(Point::new(x, 0), 1); // première ligne du quadrant haut-droit
        }
        f.pixels.set(Point::new(0, 8), 1); // première ligne du quadrant bas-gauche
        let b = encode_pattern(&f).unwrap();
        assert_eq!(b.len(), 32);
        assert_eq!(b[0], 0x00);
        assert_eq!(b[8], 0x80);
        assert_eq!(b[16], 0xFF);
        assert_eq!(b[24], 0x00);
    }

    #[test]
    fn roundtrip_and_errors() {
        let px = Raster::from_fn(Size::new(16, 16), |p| ((p.x * 3 + p.y * 5) % 2) as u32).unwrap();
        let f = Frame::from_parts(px.clone(), None).unwrap();
        let (size, dec) = decode_pattern(&encode_pattern(&f).unwrap()).unwrap();
        assert_eq!(size, Size::new(16, 16));
        assert_eq!(dec, px.data());
        assert!(encode_pattern(&Frame::new(Size::new(8, 16), 0).unwrap()).is_err());
    }
}
