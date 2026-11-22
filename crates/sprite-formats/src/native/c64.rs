//! Commodore 64 : données brutes de sprites VIC-II (blocs de 64 octets).
//!
//! Référence : `[c64-vic]` dans `docs/hardware/verification.md`.
//!
//! Chaque frame produit un bloc de **64 octets** : 21 lignes × 3 octets
//! (63 octets) puis un octet de remplissage à `0x00`. Ce bloc peut être
//! copié tel quel à une adresse multiple de 64 de la banque VIC et désigné
//! par le pointeur de sprite (`adresse / 64`).
//!
//! - **Haute résolution** (24×21) : 1 bit par pixel, bit 7 du premier octet
//!   d'une ligne = pixel de gauche ; index logique 1 → bit 1, index 0 → bit 0.
//! - **Multicolore** (12×21) : 2 bits par pixel, paire de bits 7–6 du premier
//!   octet = pixel de gauche ; la paire vaut l'index logique (0 transparent,
//!   1 `$D025`, 2 `$D027+n`, 3 `$D026`).
//!
//! Les registres de couleur ne font pas partie du bloc : ils sont listés
//! dans le manifeste.

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size};

/// Taille d'un bloc de sprite.
pub const BLOCK_SIZE: usize = 64;

/// Encode une frame en bloc de 64 octets.
///
/// # Erreurs
/// Taille différente de 24×21 (hires) / 12×21 (multicolore), ou index hors
/// limites.
pub fn encode_sprite(frame: &Frame, multicolor: bool) -> Result<[u8; BLOCK_SIZE], FormatError> {
    let (w, bits, max) = if multicolor { (12, 2, 3) } else { (24, 1, 1) };
    if frame.size() != Size::new(w, 21) {
        return Err(FormatError::Unsupported(format!(
            "un sprite C64 {} mesure {w}×21",
            if multicolor {
                "multicolore"
            } else {
                "haute résolution"
            }
        )));
    }
    let per_byte = 8 / bits;
    let mut out = [0u8; BLOCK_SIZE];
    for y in 0..21u32 {
        for x in 0..w {
            let v = frame
                .pixels
                .get(Point::new(x as i32, y as i32))
                .unwrap_or(0);
            if v > max {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!("pixel ({x}, {y}) : index {v} > {max}"),
                });
            }
            let byte = (y * 3 + x / per_byte) as usize;
            let shift = 8 - bits * (x % per_byte + 1);
            out[byte] |= (v as u8) << shift;
        }
    }
    Ok(out)
}

/// Décode un bloc en index logiques (ligne par ligne).
///
/// # Erreurs
/// Bloc de taille incorrecte.
pub fn decode_sprite(block: &[u8], multicolor: bool) -> Result<Vec<u32>, FormatError> {
    if block.len() < 63 {
        return Err(FormatError::Corrupt(format!(
            "bloc de {} octets",
            block.len()
        )));
    }
    let (w, bits) = if multicolor { (12u32, 2u32) } else { (24, 1) };
    let per_byte = 8 / bits;
    let mask = (1u8 << bits) - 1;
    let mut out = Vec::with_capacity((w * 21) as usize);
    for y in 0..21 {
        for x in 0..w {
            let b = block[(y * 3 + x / per_byte) as usize];
            let shift = 8 - bits * (x % per_byte + 1);
            out.push(((b >> shift) & mask) as u32);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sprite_core::Raster;

    #[test]
    fn hires_reference_vector() {
        let mut f = Frame::new(Size::new(24, 21), 0).unwrap();
        for x in 0..24 {
            f.pixels.set(Point::new(x, 0), 1);
        }
        f.pixels.set(Point::new(0, 1), 1);
        f.pixels.set(Point::new(23, 20), 1);
        let b = encode_sprite(&f, false).unwrap();
        assert_eq!(&b[0..4], &[0xFF, 0xFF, 0xFF, 0x80]);
        assert_eq!(b[62], 0x01);
        assert_eq!(b[63], 0x00);
    }

    #[test]
    fn multicolor_reference_vector() {
        let mut f = Frame::new(Size::new(12, 21), 0).unwrap();
        for (x, v) in [1u32, 2, 3, 0].iter().enumerate() {
            f.pixels.set(Point::new(x as i32, 0), *v);
        }
        let b = encode_sprite(&f, true).unwrap();
        assert_eq!(b[0], 0b01_10_11_00);
        assert!(encode_sprite(&Frame::new(Size::new(24, 21), 0).unwrap(), true).is_err());
    }

    #[test]
    fn out_of_range_index_refused() {
        let mut f = Frame::new(Size::new(24, 21), 0).unwrap();
        f.pixels.set(Point::new(3, 3), 2);
        assert!(matches!(
            encode_sprite(&f, false),
            Err(FormatError::NotCompliant { .. })
        ));
    }

    proptest! {
        #[test]
        fn roundtrip(seed in any::<u64>(), multi in any::<bool>()) {
            let (w, max) = if multi { (12, 4) } else { (24, 2) };
            let px = Raster::from_fn(Size::new(w, 21), |p| ((seed >> ((p.x * 7 + p.y * 3) % 60)) as u32) % max).unwrap();
            let f = Frame::from_parts(px.clone(), None).unwrap();
            let b = encode_sprite(&f, multi).unwrap();
            prop_assert_eq!(decode_sprite(&b, multi).unwrap(), px.data().to_vec());
        }
    }
}
