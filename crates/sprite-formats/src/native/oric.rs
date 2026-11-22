//! Oric-1 / Atmos : sprite HIRES masqué (cellules de 6 pixels).
//!
//! Référence : `[oric-hires]` dans `docs/hardware/verification.md`.
//!
//! Par frame, ligne par ligne : les `w` octets de masque de la ligne, puis
//! ses `w` octets de données (`w` = largeur / 6). Octet de données : `$40`
//! (bit 6 à 1 : jamais un attribut) + pixels, **bit 5 = pixel de gauche**,
//! 1 = encre (index 1), 0 = papier (index 0). Masque : bit à 1 = pixel
//! transparent (l'écran est conservé) et bit 7 à 1 (l'inversion vidéo de la
//! cellule à l'écran est conservée) ; bit 6 à 0. Affichage :
//! `écran = (écran AND masque) OR donnée`.

use crate::error::FormatError;
use sprite_core::{Frame, Point, Transparency};

/// Encode une frame.
///
/// # Erreurs
/// Largeur non multiple de 6 ou index > 1.
pub fn encode_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(6) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} : multiple de 6 requis (cellules HIRES)",
            size.width
        )));
    }
    let cells = (size.width / 6) as i32;
    let mut out = Vec::with_capacity((cells as usize) * 2 * size.height as usize);
    for y in 0..size.height as i32 {
        let mut masks = Vec::with_capacity(cells as usize);
        let mut data = Vec::with_capacity(cells as usize);
        for c in 0..cells {
            let (mut m, mut d) = (0x80u8, 0x40u8);
            for k in 0..6 {
                let p = Point::new(c * 6 + k, y);
                let bit = 0x20u8 >> k;
                if !frame.is_opaque(p, t) {
                    m |= bit;
                    continue;
                }
                match frame.pixels.get(p).unwrap_or(0) {
                    0 => {}
                    1 => d |= bit,
                    v => {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: format!(
                                "pixel ({}, {y}) : index {v} > 1 (papier 0, encre 1)",
                                p.x
                            ),
                        });
                    }
                }
            }
            masks.push(m);
            data.push(d);
        }
        out.extend(masks);
        out.extend(data);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vector() {
        let mut f = Frame::new(Size::new(12, 1), 0).unwrap();
        for (x, v) in [(0, 1), (1, 0), (2, 1), (5, 1), (6, 1)] {
            f.paint(Point::new(x, 0), Ink::Color(v), Transparency::Mask);
        }
        for x in [3, 4] {
            f.paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
        }
        for x in 7..12 {
            f.paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
        }
        // Cellule 0 : pixels 1 0 1 T T 1 → masque $80 | 000110 = $86, données $40 | 101001 = $69.
        // Cellule 1 : 1 T T T T T → masque $80 | 011111 = $9F, données $60.
        assert_eq!(
            encode_frame(&f, Transparency::Mask).unwrap(),
            vec![0x86, 0x9F, 0x69, 0x60]
        );
        f.paint(Point::new(0, 0), Ink::Color(2), Transparency::Mask);
        assert!(encode_frame(&f, Transparency::Mask).is_err());
        assert!(
            encode_frame(&Frame::new(Size::new(8, 1), 0).unwrap(), Transparency::Mask).is_err()
        );
    }
}
