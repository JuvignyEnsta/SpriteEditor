//! Atari ST/STE : sprite en bitplans entrelacés + masque, palette.
//!
//! Référence : `[atari-st]` dans `docs/hardware/verification.md`.
//!
//! Disposition (mots de 16 bits **gros-boutistes**, comme la mémoire écran
//! du ST) : pour chaque frame, lignes de haut en bas ; pour chaque groupe
//! de 16 pixels d'une ligne, **un mot de masque** (bit à 1 = pixel opaque)
//! suivi de `planes` mots de bitplans (plan 0 = bit de poids faible de
//! l'index de couleur). Bit 15 = pixel de gauche du groupe. Un pixel
//! transparent a des bits de plans nuls. Affichage :
//! `écran = (écran AND NOT masque) OR plan`, plan par plan, après décalage
//! de `x mod 16` bits vers la droite.
//!
//! Palette : 2ᵖˡᵃⁿˢ mots, valeurs des registres `$FF8240 + 2n`.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};
use sprite_hardware::profiles::atari::hardware_word;

/// Encode une frame avec `planes` bitplans (1, 2 ou 4).
///
/// # Erreurs
/// Largeur non multiple de 16, nombre de plans invalide ou index trop grand.
pub fn encode_frame(frame: &Frame, planes: u32, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(16) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} : multiple de 16 requis (groupes de 16 pixels)",
            size.width
        )));
    }
    if !matches!(planes, 1 | 2 | 4) {
        return Err(FormatError::Unsupported(format!("{planes} bitplans")));
    }
    let max = (1u32 << planes) - 1;
    let mut words = Vec::new();
    for y in 0..size.height as i32 {
        for g in 0..(size.width / 16) as i32 {
            let mut mask = 0u16;
            let mut plane = [0u16; 4];
            for k in 0..16 {
                let p = Point::new(g * 16 + k, y);
                if !frame.is_opaque(p, t) {
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                if v > max {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("pixel ({}, {y}) : index {v} > {max}", p.x),
                    });
                }
                let bit = 0x8000u16 >> k;
                mask |= bit;
                for (n, w) in plane.iter_mut().enumerate().take(planes as usize) {
                    if v >> n & 1 != 0 {
                        *w |= bit;
                    }
                }
            }
            words.push(mask);
            words.extend_from_slice(&plane[..planes as usize]);
        }
    }
    Ok(words.iter().flat_map(|w| w.to_be_bytes()).collect())
}

/// Décode une frame : `None` = transparent, sinon index.
///
/// # Erreurs
/// Longueur incohérente.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    planes: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    let groups = width / 16;
    let expected = (groups * height * (1 + planes) * 2) as usize;
    if bytes.len() != expected || !width.is_multiple_of(16) {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {expected}",
            bytes.len()
        )));
    }
    let words: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let mut out = Vec::with_capacity((width * height) as usize);
    for chunk in words.chunks_exact(1 + planes as usize) {
        for k in 0..16 {
            let bit = 0x8000u16 >> k;
            out.push((chunk[0] & bit != 0).then(|| {
                chunk[1..]
                    .iter()
                    .enumerate()
                    .map(|(n, w)| u32::from(w & bit != 0) << n)
                    .sum()
            }));
        }
    }
    Ok(out)
}

/// Palette : `entries` mots gros-boutistes (registres `$FF8240 + 2n`),
/// entrées absentes à 0 (noir).
pub fn encode_palette(codes: &[HwColor], entries: usize, ste: bool) -> Vec<u8> {
    (0..entries)
        .flat_map(|i| {
            codes
                .get(i)
                .map_or(0, |c| hardware_word(c.0, ste))
                .to_be_bytes()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(16, 1), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 0xF);
        f.pixels.set(Point::new(1, 0), 0x1);
        f.pixels.set(Point::new(2, 0), 0x6);
        for x in 3..16 {
            f.paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
        }
        f.paint(Point::new(15, 0), Ink::Color(0x8), Transparency::Mask);
        let b = encode_frame(&f, 4, Transparency::Mask).unwrap();
        // masque E001 ; plan 0 : pixels 0 et 1 → C000 ; plan 1 : pixels 0, 2
        // → A000 ; plan 2 : pixels 0, 2 → A000 ; plan 3 : pixels 0, 15 → 8001.
        assert_eq!(
            b,
            vec![0xE0, 0x01, 0xC0, 0x00, 0xA0, 0x00, 0xA0, 0x00, 0x80, 0x01]
        );
        let d = decode_frame(&b, 16, 1, 4).unwrap();
        assert_eq!(&d[..4], &[Some(15), Some(1), Some(6), None]);
        assert_eq!(d[15], Some(8));
        assert!(encode_frame(&f, 2, Transparency::Mask).is_err()); // index 15 > 3
        assert!(
            encode_frame(
                &Frame::new(Size::new(8, 1), 0).unwrap(),
                4,
                Transparency::Mask
            )
            .is_err()
        );
        assert_eq!(
            encode_palette(&[HwColor(7 << 6), HwColor(0x1FF)], 3, false),
            vec![0x07, 0x00, 0x07, 0x77, 0, 0]
        );
    }
}
