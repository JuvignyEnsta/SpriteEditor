//! ZX Spectrum Next : motifs de sprites 8 et 4 bits, palette 9 bits.
//!
//! Référence : `[next-sprites]` dans `docs/hardware/verification.md`.
//!
//! - Motif 8 bits : 256 octets, un octet par pixel (index de palette),
//!   lignes de haut en bas, pixels de gauche à droite ; la valeur `$E3`
//!   (registre `$4B` par défaut) est transparente.
//! - Motif 4 bits : 128 octets, deux pixels par octet, **quartet fort =
//!   pixel de gauche** ; la valeur 3 (quartet bas de `$4B`) est
//!   transparente ; à l'affichage, index = `offset × 16 + quartet`.
//! - Palette : deux octets par entrée, tels qu'écrits dans NextReg `$44` :
//!   `RRRGGGBB`, puis `0000000B` (bit bleu de poids faible). C'est aussi la
//!   disposition des fichiers `.nxp` de 512 octets.
//! - Envoi au matériel : motifs sur le port `$5B` après sélection du motif
//!   par le port `$303B` ; attributs sur le port `$57`.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point};
use sprite_hardware::profiles::next::palette_bytes;
use sprite_i18n::tr;

/// Encode une frame 16×16 en motif 8 bits (`four_bit = false`) ou 4 bits.
///
/// # Erreurs
/// Taille différente de 16×16 ou index hors limites (> 255, > 15).
pub fn encode_pattern(frame: &Frame, four_bit: bool) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if (size.width, size.height) != (16, 16) {
        return Err(FormatError::Unsupported(tr!(
            "un motif de sprite Next mesure 16×16 (et non {}×{})",
            size.width,
            size.height
        )));
    }
    let max = if four_bit { 15 } else { 255 };
    let mut out = Vec::with_capacity(if four_bit { 128 } else { 256 });
    for y in 0..16 {
        for x in (0..16).step_by(if four_bit { 2 } else { 1 }) {
            let get = |x: i32| -> Result<u8, FormatError> {
                let v = frame.pixels.get(Point::new(x, y)).unwrap_or(0);
                if v > max {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("pixel ({x}, {y}) : index {v} > {max}"),
                    });
                }
                Ok(v as u8)
            };
            out.push(if four_bit {
                get(x)? << 4 | get(x + 1)?
            } else {
                get(x)?
            });
        }
    }
    Ok(out)
}

/// Décode un motif en index (256 valeurs).
///
/// # Erreurs
/// Longueur différente de 128 (4 bits) ou 256 (8 bits).
pub fn decode_pattern(bytes: &[u8], four_bit: bool) -> Result<Vec<u32>, FormatError> {
    match (four_bit, bytes.len()) {
        (false, 256) => Ok(bytes.iter().map(|&b| u32::from(b)).collect()),
        (true, 128) => Ok(bytes
            .iter()
            .flat_map(|&b| [u32::from(b >> 4), u32::from(b & 15)])
            .collect()),
        (_, n) => Err(FormatError::Corrupt(tr!("motif de {n} octets"))),
    }
}

/// Palette : deux octets par entrée (format NextReg `$44` / `.nxp`).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    codes.iter().flat_map(|c| palette_bytes(c.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::Size;

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(16, 16), 0xE3).unwrap();
        f.pixels.set(Point::new(0, 0), 0x1C);
        f.pixels.set(Point::new(1, 0), 0x0F);
        let b = encode_pattern(&f, false).unwrap();
        assert_eq!(b.len(), 256);
        assert_eq!(&b[..3], &[0x1C, 0x0F, 0xE3]);
        assert_eq!(decode_pattern(&b, false).unwrap()[1], 0x0F);
        // 4 bits : rejet de 0x1C, puis motif valide.
        assert!(encode_pattern(&f, true).is_err());
        let mut g = Frame::new(Size::new(16, 16), 3).unwrap();
        g.pixels.set(Point::new(0, 0), 0xA);
        g.pixels.set(Point::new(15, 15), 0x1);
        let b = encode_pattern(&g, true).unwrap();
        assert_eq!(b.len(), 128);
        assert_eq!(b[0], 0xA3);
        assert_eq!(b[127], 0x31);
        assert_eq!(decode_pattern(&b, true).unwrap()[0], 0xA);
        assert!(encode_pattern(&Frame::new(Size::new(8, 8), 0).unwrap(), false).is_err());
        // Palette : magenta 9 bits 111 000 111 → E3 01.
        assert_eq!(
            encode_palette(&[HwColor(0b111_000_111), HwColor(0b000_111_010)]),
            vec![0xE3, 0x01, 0x1D, 0x00]
        );
    }
}
