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
use sprite_i18n::tr;

/// Encode une frame avec `planes` bitplans (1, 2, 4 ou 8 — 8 pour le
/// Falcon en 256 couleurs).
///
/// # Erreurs
/// Largeur non multiple de 16, nombre de plans invalide ou index trop grand.
pub fn encode_frame(frame: &Frame, planes: u32, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(16) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} : multiple de 16 requis (groupes de 16 pixels)",
            size.width
        )));
    }
    if !matches!(planes, 1 | 2 | 4 | 8) {
        return Err(FormatError::Unsupported(format!("{planes} bitplans")));
    }
    let max = (1u32 << planes) - 1;
    let mut words = Vec::new();
    for y in 0..size.height as i32 {
        for g in 0..(size.width / 16) as i32 {
            let mut mask = 0u16;
            let mut plane = [0u16; 8];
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

/// Encode une frame Falcon en couleur vraie : pour chaque pixel, un mot de
/// masque (`$FFFF` transparent, `$0000` opaque) puis la couleur en
/// **RGB 565** (`RRRRRGGG GGGBBBBB`), mots gros-boutistes.
///
/// # Erreurs
/// Composante non représentable sur 5/6/5 bits.
pub fn encode_frame_tc(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let mut out = Vec::with_capacity((size.width * size.height * 4) as usize);
    for p in size.rect().points() {
        if !frame.is_opaque(p, t) {
            out.extend([0xFF, 0xFF, 0, 0]);
            continue;
        }
        let c = sprite_core::Rgba8::from_u32(frame.pixels.get(p).unwrap_or(0));
        // Couleur représentable : niveaux 5/6/5 étendus sur 8 bits par le
        // modèle de l'éditeur (`expand_level`), comme pour le RGB 565 du PC.
        let (r5, g6, b5) = (
            u32::from(c.r >> 3),
            u32::from(c.g >> 2),
            u32::from(c.b >> 3),
        );
        use sprite_hardware::model::expand_level;
        if expand_level(r5, 5) != c.r || expand_level(g6, 6) != c.g || expand_level(b5, 5) != c.b {
            return Err(FormatError::NotCompliant {
                count: 1,
                first: tr!(
                    "pixel ({}, {}) : couleur non représentable en RGB 565",
                    p.x,
                    p.y
                ),
            });
        }
        let w = (r5 << 11 | g6 << 5 | b5) as u16;
        out.extend([0, 0]);
        out.extend(w.to_be_bytes());
    }
    Ok(out)
}

/// Palette Falcon pour `VsetRGB` : 256 longs gros-boutistes `$00RRGGBB`
/// (composantes 6 bits placées dans les bits 7–2).
pub fn encode_palette_falcon(codes: &[HwColor]) -> Vec<u8> {
    (0..256)
        .flat_map(|i| {
            codes
                .get(i)
                .map_or(0, |c| sprite_hardware::profiles::atari::falcon_vsetrgb(c.0))
                .to_be_bytes()
        })
        .collect()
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
        return Err(FormatError::Corrupt(tr!(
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
        // Couleur vraie : rouge pur opaque, puis transparent.
        let mut t = Frame::new(Size::new(2, 1), 0).unwrap();
        t.paint(
            Point::new(0, 0),
            Ink::Color(sprite_core::Rgba8::rgb(255, 4, 8).to_u32()),
            Transparency::Mask,
        );
        t.paint(Point::new(1, 0), Ink::Erase, Transparency::Mask);
        assert_eq!(
            encode_frame_tc(&t, Transparency::Mask).unwrap(),
            vec![0, 0, 0xF8, 0x21, 0xFF, 0xFF, 0, 0]
        );
        assert_eq!(
            &encode_palette_falcon(&[HwColor(63 << 12 | 1 << 6 | 2)])[..4],
            &[0, 0xFC, 0x04, 0x08]
        );
        assert_eq!(
            encode_palette(&[HwColor(7 << 6), HwColor(0x1FF)], 3, false),
            vec![0x07, 0x00, 0x07, 0x77, 0, 0]
        );
    }
}
