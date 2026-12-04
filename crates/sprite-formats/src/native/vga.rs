//! PC MCGA / VGA mode 13h : sprite masqué (un octet par pixel) et palette
//! DAC.
//!
//! Référence : `[pc-vga]` dans `docs/hardware/verification.md`.
//!
//! - Frame : lignes de haut en bas, pixels de gauche à droite ; pour chaque
//!   pixel **deux octets** : masque (`$FF` = transparent, `$00` = opaque)
//!   puis couleur (index 0–255, 0 si transparent). Affichage :
//!   `écran = (écran AND masque) OR couleur` (un `LODSW` lit les deux
//!   octets : masque dans `AL`, couleur dans `AH`).
//! - Palette : 768 octets, trois par entrée (R, V, B sur 6 bits, 0–63), à
//!   envoyer sur le port `3C9h` après l'index 0 sur `3C8h`.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Transparency};
use sprite_hardware::profiles::vga::dac_bytes;
use sprite_i18n::tr;

/// Encode une frame.
///
/// # Erreurs
/// Index > 255.
pub fn encode_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let mut out = Vec::with_capacity((size.width * size.height * 2) as usize);
    for p in size.rect().points() {
        if frame.is_opaque(p, t) {
            let v = frame.pixels.get(p).unwrap_or(0);
            if v > 255 {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!("pixel ({}, {}) : index {v} > 255", p.x, p.y),
                });
            }
            out.extend([0x00, v as u8]);
        } else {
            out.extend([0xFF, 0x00]);
        }
    }
    Ok(out)
}

/// Palette DAC de 768 octets (entrées absentes : noir).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    (0..256)
        .flat_map(|i| codes.get(i).map_or([0; 3], |c| dac_bytes(c.0)))
        .collect()
}

/// Décode une frame : `None` = transparent.
///
/// # Erreurs
/// Longueur différente de `2 × largeur × hauteur`.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    if bytes.len() != (width * height * 2) as usize {
        return Err(FormatError::Corrupt(tr!("{} octets", bytes.len())));
    }
    Ok(bytes
        .chunks_exact(2)
        .map(|c| (c[0] != 0xFF).then_some(u32::from(c[1])))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Point, Size};

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(3, 1), 0).unwrap();
        f.paint(Point::new(0, 0), Ink::Color(200), Transparency::Mask);
        f.paint(Point::new(1, 0), Ink::Erase, Transparency::Mask);
        f.paint(Point::new(2, 0), Ink::Color(0), Transparency::Mask);
        let b = encode_frame(&f, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x00, 200, 0xFF, 0x00, 0x00, 0x00]);
        assert_eq!(
            decode_frame(&b, 3, 1).unwrap(),
            vec![Some(200), None, Some(0)]
        );
        let pal = encode_palette(&[HwColor(63 << 12 | 1 << 6 | 2)]);
        assert_eq!(pal.len(), 768);
        assert_eq!(&pal[..4], &[63, 1, 2, 0]);
    }
}
