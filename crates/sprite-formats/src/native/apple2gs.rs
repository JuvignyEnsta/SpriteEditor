//! Apple IIGS, super haute résolution 320×200 : sprites logiciels masqués
//! (`gs-shr`).
//!
//! Référence : `[iigs-shr]` dans `docs/hardware/verification.md` (Apple IIGS
//! Hardware Reference, code de MAME `screen_update_GS`).
//!
//! - **Données** : pour chaque frame, lignes de haut en bas ; pour chaque
//!   octet de la ligne (2 points, quartet de poids fort = point de gauche),
//!   un octet de **masque** puis un octet de **données**. Masque : quartet
//!   `$F` = point transparent (écran conservé), `$0` = point opaque ;
//!   données d'un point transparent = 0. Affichage : `écran = (écran AND
//!   masque) OR données`.
//! - **Palette** (`.pal`) : 16 mots `$0RGB` en **petit-boutiste** (octet bas
//!   `G << 4 | B`, octet haut `R`), à copier en `$E1:9E00` (palette 0).

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};

/// Encode une frame : couples (masque, données) par octet.
///
/// # Erreurs
/// Largeur impaire, index ≥ 16.
pub fn encode_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(2) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} impaire",
            size.width
        )));
    }
    let mut out = Vec::with_capacity((size.width * size.height) as usize);
    for y in 0..size.height as i32 {
        for bx in (0..size.width as i32).step_by(2) {
            let (mut mask, mut data) = (0u8, 0u8);
            for (k, shift) in [(0, 4), (1, 0)] {
                let p = Point::new(bx + k, y);
                if !frame.is_opaque(p, t) {
                    mask |= 0x0F << shift;
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                if v >= 16 {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("point ({}, {}) : index {v} ≥ 16", p.x, p.y),
                    });
                }
                data |= (v as u8) << shift;
            }
            out.extend([mask, data]);
        }
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_frame`] : `None` = transparent, sinon index.
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    if !width.is_multiple_of(2) || bytes.len() != (width * height) as usize {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            width * height
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for pair in bytes.chunks_exact(2) {
        let (mask, data) = (pair[0], pair[1]);
        for shift in [4, 0] {
            out.push((mask >> shift & 0x0F == 0).then_some(u32::from(data >> shift & 0x0F)));
        }
    }
    Ok(out)
}

/// Palette 0 : 16 mots `$0RGB` petit-boutistes (entrées absentes à 0).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    (0..16)
        .flat_map(|i| (codes.get(i).map_or(0, |c| c.0) as u16 & 0x0FFF).to_le_bytes())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(4, 1), 0).unwrap();
        f.ensure_mask();
        for (x, v) in [Some(3), None, Some(10), Some(15)].iter().enumerate() {
            f.paint(
                Point::new(x as i32, 0),
                v.map_or(Ink::Erase, Ink::Color),
                Transparency::Mask,
            );
        }
        // Octet 0 : point 3 à gauche, droite transparente → masque &0F,
        // données &30 ; octet 1 : points 10 et 15 → &00, &AF.
        let b = encode_frame(&f, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x0F, 0x30, 0x00, 0xAF]);
        assert_eq!(
            decode_frame(&b, 4, 1).unwrap(),
            vec![Some(3), None, Some(10), Some(15)]
        );
        // Palette : $0F70 (orange) → 70 0F.
        assert_eq!(&encode_palette(&[HwColor(0xF70)])[..4], &[0x70, 0x0F, 0, 0]);
        assert!(
            encode_frame(&Frame::new(Size::new(3, 1), 0).unwrap(), Transparency::Mask).is_err()
        );
    }
}
