//! SAM Coupé MODE 1 à 4 : sprites logiciels masqués et CLUT.
//!
//! MODE 4 : sprite linéaire 4 bits par pixel (+ masque). MODE 1, 2, 3 :
//! voir [`encode_mode1`], [`encode_mode2`], [`encode_mode3`].
//!
//! Référence : `[sam-tech]` dans `docs/hardware/verification.md`.
//!
//! - Pour chaque frame : lignes de haut en bas, `largeur / 2` octets par
//!   ligne ; **quartet de poids fort = pixel de gauche** (comme la mémoire
//!   écran MODE 4, 128 octets par ligne).
//! - Sprite masqué : chaque octet de données est **précédé** de son masque ;
//!   quartet de masque `F` pour un pixel transparent (dont la donnée vaut 0),
//!   `0` pour un pixel opaque. Affichage : `écran = (écran AND masque) OR
//!   donnée`.
//! - Palette : 16 octets, valeurs CLUT (codes 0–127) des entrées 0 à 15.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};

/// Encode une frame.
///
/// # Erreurs
/// Largeur impaire ou index > 15.
pub fn encode_frame(frame: &Frame, masked: bool, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(2) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} impaire",
            size.width
        )));
    }
    let mut out =
        Vec::with_capacity((size.width / 2 * size.height * if masked { 2 } else { 1 }) as usize);
    for y in 0..size.height as i32 {
        for bx in 0..(size.width / 2) as i32 {
            let (mut mask, mut data) = (0u8, 0u8);
            for (k, shift) in [(0, 4u8), (1, 0u8)] {
                let p = Point::new(bx * 2 + k, y);
                if frame.is_opaque(p, t) {
                    let v = frame.pixels.get(p).unwrap_or(0);
                    if v > 15 {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: format!("pixel ({}, {y}) : index {v} > 15", p.x),
                        });
                    }
                    data |= (v as u8) << shift;
                } else {
                    mask |= 0x0F << shift;
                }
            }
            if masked {
                out.push(mask);
            }
            out.push(data);
        }
    }
    Ok(out)
}

/// Décode une frame : `None` = transparent, sinon index 0–15.
///
/// # Erreurs
/// Longueur incohérente.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    masked: bool,
) -> Result<Vec<Option<u32>>, FormatError> {
    let step = if masked { 2 } else { 1 };
    let expected = (width / 2 * height) as usize * step;
    if bytes.len() != expected || !width.is_multiple_of(2) {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {expected}",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for chunk in bytes.chunks_exact(step) {
        let (mask, data) = if masked {
            (chunk[0], chunk[1])
        } else {
            (0, chunk[0])
        };
        for shift in [4u8, 0] {
            out.push(if (mask >> shift) & 0x0F == 0x0F {
                None
            } else {
                Some(((data >> shift) & 0x0F) as u32)
            });
        }
    }
    Ok(out)
}

/// CLUT : 16 octets (codes des entrées 0 à 15, entrées absentes à 0).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    (0..16)
        .map(|i| codes.get(i).map_or(0, |c| (c.0 & 0x7F) as u8))
        .collect()
}

fn opaque_index(frame: &Frame, p: Point, t: Transparency) -> Result<Option<u32>, FormatError> {
    if !frame.is_opaque(p, t) {
        return Ok(None);
    }
    let v = frame.pixels.get(p).unwrap_or(0);
    if v > 15 {
        return Err(FormatError::NotCompliant {
            count: 1,
            first: format!("pixel ({}, {}) : index {v} > 15", p.x, p.y),
        });
    }
    Ok(Some(v))
}

fn check_halves(found: &[u32], what: &str) -> Result<(), FormatError> {
    if found.len() > 2 || found.windows(2).any(|w| w[0] / 8 != w[1] / 8) {
        return Err(FormatError::NotCompliant {
            count: 1,
            first: format!(
                "{what} : {} couleur(s) ou moitiés de CLUT mélangées",
                found.len()
            ),
        });
    }
    Ok(())
}

/// MODE 1 (disposition du Spectrum) : même format que `zx-linear` masqué.
///
/// Pour chaque ligne et chaque octet : masque (1 = transparent) puis
/// graphique (1 = encre), bit 7 = pixel de gauche ; puis un attribut par
/// bloc 8×8 (`F B P P P I I I`). Index de la CLUT : `INK + 8 × BRIGHT`
/// (encre) et `PAPER + 8 × BRIGHT` (papier). Deux index : papier = le plus
/// fréquent (égalité : le plus petit), encre = l'autre ; un seul index :
/// encre = cet index, papier = 0 de la même moitié ; bloc transparent :
/// `$07`. Affichage : routine `zx_draw_masked`, l'écran MODE 1 étant
/// projeté en `$4000`.
///
/// # Erreurs
/// Largeur non multiple de 8, bloc non conforme, index > 15.
pub fn encode_mode1(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(8) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} non multiple de 8",
            size.width
        )));
    }
    let cols = (size.width / 8) as i32;
    let rows = size.height.div_ceil(8) as i32;
    let mut attrs = Vec::new();
    let mut inks = Vec::new();
    for by in 0..rows {
        for bx in 0..cols {
            let mut counts = [0usize; 16];
            for y in by * 8..(by * 8 + 8).min(size.height as i32) {
                for x in bx * 8..bx * 8 + 8 {
                    if let Some(v) = opaque_index(frame, Point::new(x, y), t)? {
                        counts[v as usize] += 1;
                    }
                }
            }
            let found: Vec<u32> = (0..16).filter(|&v| counts[v as usize] > 0).collect();
            check_halves(&found, &format!("bloc ({}, {})", bx * 8, by * 8))?;
            let (attr, ink) = match found.as_slice() {
                [] => (0x07u8, None),
                [c] => (((c >> 3) << 6 | (c & 7)) as u8, Some(*c)),
                [a, b] => {
                    let (paper, ink) = if counts[*b as usize] > counts[*a as usize] {
                        (*b, *a)
                    } else {
                        (*a, *b)
                    };
                    (
                        ((ink >> 3) << 6 | (paper & 7) << 3 | (ink & 7)) as u8,
                        Some(ink),
                    )
                }
                _ => unreachable!("vérifié par check_halves"),
            };
            attrs.push(attr);
            inks.push(ink);
        }
    }
    let mut out = Vec::new();
    for y in 0..size.height as i32 {
        for c in 0..cols {
            let ink = inks[((y / 8) * cols + c) as usize];
            let (mut mask, mut gfx) = (0u8, 0u8);
            for k in 0..8 {
                match opaque_index(frame, Point::new(c * 8 + k, y), t)? {
                    None => mask |= 0x80 >> k,
                    Some(v) if Some(v) == ink => gfx |= 0x80 >> k,
                    Some(_) => {}
                }
            }
            out.extend([mask, gfx]);
        }
    }
    out.extend(attrs);
    Ok(out)
}

/// MODE 2 (bitmap linéaire, attributs 8×1) : pour chaque ligne et chaque
/// octet, 4 octets `masque, forme, attribut, conserver`. Bitmap :
/// `écran = (écran AND masque) OR forme` ; attribut (à `+$2000`), si
/// `masque ≠ $FF` : `attribut = (attribut AND conserver) OR attribut_sprite`.
/// Deux index : le plus petit est le papier, le plus grand l'encre ; un seul
/// index : encre et BRIGHT, papier de l'écran conservé (`conserver = $38`).
///
/// # Erreurs
/// Largeur non multiple de 8, cellule non conforme, index > 15.
pub fn encode_mode2(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(8) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} non multiple de 8",
            size.width
        )));
    }
    let mut out = Vec::new();
    for y in 0..size.height as i32 {
        for c in 0..(size.width / 8) as i32 {
            let px: Vec<Option<u32>> = (0..8)
                .map(|k| opaque_index(frame, Point::new(c * 8 + k, y), t))
                .collect::<Result<_, _>>()?;
            let mut found: Vec<u32> = px.iter().flatten().copied().collect();
            found.sort_unstable();
            found.dedup();
            check_halves(&found, &format!("cellule ({}, {y})", c * 8))?;
            let ink = found.last().copied();
            let (mut mask, mut form) = (0u8, 0u8);
            for (k, v) in px.iter().enumerate() {
                match v {
                    None => mask |= 0x80 >> k,
                    Some(v) if Some(*v) == ink => form |= 0x80 >> k,
                    Some(_) => {}
                }
            }
            let (attr, keep) = match found.as_slice() {
                [] => (0, 0xFF),
                [i] => (((i >> 3) << 6 | (i & 7)) as u8, 0x38),
                [p, i] => (((i >> 3) << 6 | (p & 7) << 3 | (i & 7)) as u8, 0),
                _ => unreachable!("vérifié par check_halves"),
            };
            out.extend([mask, form, attr, keep]);
        }
    }
    Ok(out)
}

/// Valeur de pixel MODE 3 qui affiche l'entrée `i` (0–3) de la CLUT : en
/// MODE 3, les valeurs 1 et 2 désignent respectivement les entrées 2 et 1
/// (comportement de SimCoupe, voir `verification.md`). La table est sa
/// propre inverse.
pub const MODE3_PIXEL_OF_ENTRY: [u8; 4] = [0, 2, 1, 3];

/// MODE 3 (512×192, 2 bits par pixel) : pour chaque ligne et chaque octet
/// (4 pixels, bits 7–6 = pixel de gauche) : masque (`11` = pixel
/// transparent) puis données. Même affichage que le MODE 4
/// (`sam_draw_masked`, 128 octets par ligne). L'index du sprite est
/// l'entrée de la CLUT ; la valeur écrite est [`MODE3_PIXEL_OF_ENTRY`].
///
/// # Erreurs
/// Largeur non multiple de 4, index > 3.
pub fn encode_mode3(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(4) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} non multiple de 4",
            size.width
        )));
    }
    let mut out = Vec::new();
    for y in 0..size.height as i32 {
        for b in 0..(size.width / 4) as i32 {
            let (mut mask, mut data) = (0u8, 0u8);
            for k in 0..4 {
                let shift = 6 - 2 * k as u8;
                match opaque_index(frame, Point::new(b * 4 + k, y), t)? {
                    None => mask |= 3 << shift,
                    Some(v) if v > 3 => {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: format!("pixel ({}, {y}) : index {v} > 3", b * 4 + k),
                        });
                    }
                    Some(v) => data |= MODE3_PIXEL_OF_ENTRY[v as usize] << shift,
                }
            }
            out.extend([mask, data]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    fn row(values: &[Option<u32>]) -> Frame {
        let mut f = Frame::new(sprite_core::Size::new(values.len() as u32, 1), 0).unwrap();
        for (x, v) in values.iter().enumerate() {
            f.paint(
                Point::new(x as i32, 0),
                v.map_or(Ink::Erase, Ink::Color),
                Transparency::Mask,
            );
        }
        f
    }

    #[test]
    fn mode1_to_3_vectors() {
        // MODE 2 : index 10 (papier) et 13 (encre), BRIGHT = 1, 2 transparents.
        let f = row(&[
            Some(13),
            Some(10),
            None,
            Some(13),
            None,
            Some(10),
            Some(10),
            Some(13),
        ]);
        assert_eq!(
            encode_mode2(&f, Transparency::Mask).unwrap(),
            vec![0b0010_1000, 0b1001_0001, 0x40 | 2 << 3 | 5, 0]
        );
        // Une seule couleur : encre 3, papier conservé.
        let g = row(&[Some(3), None, None, None, None, None, None, None]);
        assert_eq!(
            encode_mode2(&g, Transparency::Mask).unwrap(),
            vec![0x7F, 0x80, 0x03, 0x38]
        );
        // Moitiés mélangées : refus.
        assert!(
            encode_mode2(
                &row(&[Some(3), Some(11), None, None, None, None, None, None]),
                Transparency::Mask
            )
            .is_err()
        );
        // MODE 1 : une ligne, papier = 10 (le plus fréquent), encre = 13.
        let b = encode_mode1(&f, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0b0010_1000, 0b1001_0001, 0x40 | 2 << 3 | 5]);
        // MODE 3 : entrées 3, 0, T, 1 → valeurs 3, 0, T, 2 (1 et 2 permutées).
        let m = row(&[Some(3), Some(0), None, Some(1)]);
        assert_eq!(
            encode_mode3(&m, Transparency::Mask).unwrap(),
            vec![0b0000_1100, 0b1100_0010]
        );
    }

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(4, 1), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 0xA);
        f.pixels.set(Point::new(1, 0), 0x3);
        f.pixels.set(Point::new(2, 0), 0xF);
        f.paint(Point::new(3, 0), Ink::Erase, Transparency::Mask);
        let b = encode_frame(&f, true, Transparency::Mask).unwrap();
        // Octet 1 : masque 00, données A3 ; octet 2 : masque 0F (pixel droit transparent), données F0.
        assert_eq!(b, vec![0x00, 0xA3, 0x0F, 0xF0]);
        assert_eq!(
            decode_frame(&b, 4, 1, true).unwrap(),
            vec![Some(0xA), Some(3), Some(0xF), None]
        );
        assert_eq!(
            encode_frame(&f, false, Transparency::Mask).unwrap(),
            vec![0xA3, 0xF0]
        );
        assert_eq!(
            encode_palette(&[HwColor(80), HwColor(127)])[..3],
            [80, 127, 0]
        );
        assert!(
            encode_frame(
                &Frame::new(Size::new(3, 1), 0).unwrap(),
                false,
                Transparency::Mask
            )
            .is_err()
        );
    }
}
