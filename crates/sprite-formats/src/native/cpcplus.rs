//! Amstrad CPC Plus (ASIC) : sprites matériels et palette des sprites.
//!
//! Référence : `[cpc-asic]` dans `docs/hardware/verification.md`.
//!
//! - **Données** : 256 octets par sprite, un pixel par octet dans le quartet
//!   bas (quartet haut à 0), 16 octets par ligne, lignes de haut en bas. À
//!   copier en `&4000 + &100·n` (ASIC déverrouillé, page des registres
//!   connectée).
//! - **Palette des sprites** : 15 entrées (couleurs 1 à 15) de 2 octets, à
//!   écrire à partir de `&6422` : octet pair = `RRRR BBBB`, octet impair =
//!   `0000 GGGG`.
//! - **Agrandissement** : registre `&6004 + 8·n`, bits 3–2 = X, bits 1–0 =
//!   Y (01 ×1, 10 ×2, 11 ×4 ; 00 = sprite caché), à écrire en dernier.
//! - **Encres de l'écran** (modes logiciels 0, 1, 2) : même format de 2
//!   octets, encre `n` en `&6400 + 2n`, bordure en `&6420` ; les octets de
//!   l'écran sont ceux du CPC ([`crate::native::cpc`]).

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Size};

/// Taille des données d'un sprite.
pub const SPRITE_BYTES: usize = 256;

/// Encode une frame 16×16.
///
/// # Erreurs
/// Taille différente de 16×16 ou index > 15.
pub fn encode_sprite(frame: &Frame) -> Result<[u8; SPRITE_BYTES], FormatError> {
    if frame.size() != Size::new(16, 16) {
        return Err(FormatError::Unsupported(
            "un sprite ASIC mesure 16×16".into(),
        ));
    }
    let mut out = [0u8; SPRITE_BYTES];
    for (i, p) in frame.size().rect().points().enumerate() {
        let v = frame.pixels.get(p).unwrap_or(0);
        if v > 15 {
            return Err(FormatError::NotCompliant {
                count: 1,
                first: format!("pixel ({}, {}) : index {v} > 15", p.x, p.y),
            });
        }
        out[i] = v as u8;
    }
    Ok(out)
}

/// Décode les données d'un sprite.
///
/// # Erreurs
/// Longueur incorrecte.
pub fn decode_sprite(bytes: &[u8]) -> Result<Vec<u32>, FormatError> {
    if bytes.len() != SPRITE_BYTES {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de 256",
            bytes.len()
        )));
    }
    Ok(bytes.iter().map(|b| (b & 0x0F) as u32).collect())
}

/// Registre de couleur de l'ASIC pour un code 12 bits `0xRGB` : octet pair
/// `RRRR BBBB`, octet impair `0000 GGGG`.
pub fn color_bytes(c: HwColor) -> [u8; 2] {
    let r = (c.0 >> 8) & 0xF;
    let g = (c.0 >> 4) & 0xF;
    let b = c.0 & 0xF;
    [(r << 4 | b) as u8, g as u8]
}

/// Palette des sprites (entrées 1 à 15, codes 12 bits `0xRGB`).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    codes
        .iter()
        .skip(1)
        .take(15)
        .flat_map(|&c| color_bytes(c))
        .collect()
}

/// Encres de l'écran d'un mode logiciel (entrées 0 à 15 au plus), à copier
/// en `&6400` : 2 octets par encre.
pub fn encode_inks(codes: &[HwColor]) -> Vec<u8> {
    codes
        .iter()
        .take(16)
        .flat_map(|&c| color_bytes(c))
        .collect()
}

/// Lecture d'un pixel (aide aux tests).
pub fn pixel(bytes: &[u8], p: Point) -> Option<u8> {
    bytes.get((p.y * 16 + p.x) as usize).map(|b| b & 0x0F)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(16, 16), 0).unwrap();
        f.pixels.set(Point::new(1, 0), 15);
        f.pixels.set(Point::new(0, 1), 3);
        let b = encode_sprite(&f).unwrap();
        assert_eq!(&b[0..2], &[0x00, 0x0F]);
        assert_eq!(b[16], 0x03);
        assert_eq!(decode_sprite(&b).unwrap(), f.pixels.data().to_vec());
        // Vert vif 0x0F0 → 00 0F (exemple de la spécification : &0F00 = vert).
        let pal = encode_palette(&[HwColor(0), HwColor(0x0F0), HwColor(0xF0A)]);
        assert_eq!(pal, vec![0x00, 0x0F, 0xFA, 0x00]);
        // Encres de l'écran : l'encre 0 est incluse (pas de transparence).
        let inks = encode_inks(&[HwColor(0x007), HwColor(0xFF0), HwColor(0xF0A)]);
        assert_eq!(inks, vec![0x07, 0x00, 0xF0, 0x0F, 0xFA, 0x00]);
        assert!(encode_sprite(&Frame::new(Size::new(8, 16), 0).unwrap()).is_err());
    }
}
