//! Acorn Archimedes (VIDC1) : sprite masqué 4 ou 8 bits par pixel.
//!
//! Référence : `[archimedes-vidc]` dans `docs/hardware/verification.md`.
//!
//! Frame : lignes de haut en bas ; pour chaque octet de l'écran, **masque
//! puis donnée**. 4 bits par pixel (modes 9, 12) : deux pixels par octet,
//! **quartet faible = pixel de gauche** ; quartet de masque `F` = pixel
//! transparent. 8 bits par pixel (mode 13) : un octet par pixel, masque
//! `$FF` (transparent) ou `$00`. Affichage : `écran = (écran AND masque) OR
//! donnée`, octet par octet.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};
use sprite_hardware::profiles::archimedes::vdu19_rgb;
use sprite_i18n::tr;

/// Encode une frame en 4 bits par pixel (`eight_bit = false`) ou 8.
///
/// # Erreurs
/// Largeur impaire en 4 bits, index hors limites.
pub fn encode_frame(
    frame: &Frame,
    eight_bit: bool,
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !eight_bit && !size.width.is_multiple_of(2) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} impaire",
            size.width
        )));
    }
    let max = if eight_bit { 255 } else { 15 };
    let pixel = |p: Point| -> Result<Option<u8>, FormatError> {
        if !frame.is_opaque(p, t) {
            return Ok(None);
        }
        let v = frame.pixels.get(p).unwrap_or(0);
        if v > max {
            return Err(FormatError::NotCompliant {
                count: 1,
                first: format!("pixel ({}, {}) : index {v} > {max}", p.x, p.y),
            });
        }
        Ok(Some(v as u8))
    };
    let mut out = Vec::new();
    for y in 0..size.height as i32 {
        if eight_bit {
            for x in 0..size.width as i32 {
                out.extend(match pixel(Point::new(x, y))? {
                    None => [0xFF, 0],
                    Some(v) => [0, v],
                });
            }
        } else {
            for b in 0..(size.width / 2) as i32 {
                let (mut m, mut d) = (0u8, 0u8);
                for (k, shift) in [(0, 0u8), (1, 4u8)] {
                    match pixel(Point::new(b * 2 + k, y))? {
                        None => m |= 0x0F << shift,
                        Some(v) => d |= v << shift,
                    }
                }
                out.extend([m, d]);
            }
        }
    }
    Ok(out)
}

/// Palette des modes 16 couleurs : 16 × (R, V, B) sur 8 bits pour
/// `VDU 19,l,16,r,g,b` (le VIDC1 garde les 4 bits forts).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    (0..16)
        .flat_map(|i| codes.get(i).map_or([0; 3], |c| vdu19_rgb(c.0)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(4, 1), 0).unwrap();
        f.paint(Point::new(0, 0), Ink::Color(0xA), Transparency::Mask);
        f.paint(Point::new(1, 0), Ink::Color(0x3), Transparency::Mask);
        f.paint(Point::new(2, 0), Ink::Erase, Transparency::Mask);
        f.paint(Point::new(3, 0), Ink::Color(0xF), Transparency::Mask);
        // Quartet faible = pixel de gauche : octet 0 = $3A ; octet 1 = masque $0F, donnée $F0.
        assert_eq!(
            encode_frame(&f, false, Transparency::Mask).unwrap(),
            vec![0x00, 0x3A, 0x0F, 0xF0]
        );
        let b8 = encode_frame(&f, true, Transparency::Mask).unwrap();
        assert_eq!(&b8[..6], &[0x00, 0x0A, 0x00, 0x03, 0xFF, 0x00]);
        assert_eq!(&encode_palette(&[HwColor(0xF08)])[..3], &[255, 0, 136]);
    }
}
