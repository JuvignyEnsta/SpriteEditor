//! Apple //e, haute résolution : sprites logiciels masqués (`a2-hgr`).
//!
//! Référence : `[apple2-hgr]` dans `docs/hardware/verification.md` et
//! `sprite_hardware::profiles::apple2`.
//!
//! - **Points** : le point logique `x` couvre les points de l'écran `2x`
//!   (pair) et `2x + 1` (impair) ; noir = aucun, blanc = les deux, violet
//!   ou bleu = le point pair, vert ou orange = le point impair. Le point de
//!   l'écran `d` est le bit `d mod 7` de l'octet `d / 7` (bit 0 = gauche).
//! - **Bit 7** d'un octet : 1 si l'octet porte du bleu ou de l'orange, 0 s'il
//!   porte du violet ou du vert ; s'il ne porte que du noir ou du blanc, il
//!   est **conservé** de l'écran (bit 7 du masque à 1) pour ne pas changer
//!   les couleurs du décor voisin.
//! - **Données** : pour chaque frame et chaque ligne, les `n` octets de
//!   **masque** puis les `n` octets de **données** (`n = 2 × largeur / 7`) ;
//!   masque : bit à 1 = l'écran est conservé ; `écran = (écran AND masque)
//!   OR données`.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};
use sprite_hardware::profiles::apple2::hgr_group;

/// Encode une frame (lignes de masques puis de données).
///
/// # Erreurs
/// Largeur non multiple de 7, index sans couleur ou couleur inconnue, deux
/// groupes de couleurs dans un octet.
pub fn encode_frame(
    frame: &Frame,
    codes: &[HwColor],
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(7) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} non multiple de 7",
            size.width
        )));
    }
    let n = (2 * size.width / 7) as usize;
    let mut out = Vec::with_capacity(2 * n * size.height as usize);
    for y in 0..size.height as i32 {
        let (mut mask, mut data) = (vec![0u8; n], vec![0u8; n]);
        // Groupes vus par octet (bit 0 : groupe 0, bit 1 : groupe 1) et
        // présence de points opaques.
        let mut groups = vec![0u8; n];
        let mut opaque = vec![false; n];
        for d in 0..(2 * size.width) {
            let (b, bit) = ((d / 7) as usize, d % 7);
            let p = Point::new((d / 2) as i32, y);
            if !frame.is_opaque(p, t) {
                mask[b] |= 1 << bit;
                continue;
            }
            opaque[b] = true;
            let v = frame.pixels.get(p).unwrap_or(0);
            let code =
                codes
                    .get(v as usize)
                    .map(|c| c.0)
                    .ok_or_else(|| FormatError::NotCompliant {
                        count: 1,
                        first: format!("point ({}, {y}) : index {v} sans couleur", p.x),
                    })?;
            let odd_dot = d % 2 == 1;
            let lit = match (code, hgr_group(code)) {
                (0, _) => false,
                (5, _) => true,
                (_, Some((g, odd))) => {
                    if odd == odd_dot {
                        groups[b] |= 1 << u8::from(g);
                        true
                    } else {
                        false
                    }
                }
                _ => {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("point ({}, {y}) : couleur {code} inconnue", p.x),
                    });
                }
            };
            if lit {
                data[b] |= 1 << bit;
            }
        }
        for b in 0..n {
            match groups[b] {
                3 => {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!(
                            "ligne {y}, octet {b} : violet ou vert et bleu ou orange dans le même octet"
                        ),
                    });
                }
                2 => data[b] |= 0x80,
                1 => {}
                // Noir et blanc seulement (ou rien) : bit 7 de l'écran gardé.
                _ => mask[b] |= 0x80,
            }
            if !opaque[b] {
                mask[b] = 0xFF;
            }
        }
        out.extend(mask);
        out.extend(data);
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_frame`] : `None` = transparent, sinon code
/// de couleur (0 noir, 1 violet, 2 vert, 3 bleu, 4 orange, 5 blanc).
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    let n = (2 * width / 7) as usize;
    if !width.is_multiple_of(7) || bytes.len() != 2 * n * height as usize {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            2 * n * height as usize
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for line in bytes.chunks_exact(2 * n) {
        let (mask, data) = line.split_at(n);
        let dot = |d: u32| {
            let (b, bit) = ((d / 7) as usize, d % 7);
            (
                mask[b] >> bit & 1 == 1,
                data[b] >> bit & 1 == 1,
                data[b] & 0x80 != 0,
            )
        };
        for x in 0..width {
            let (me, e, ge) = dot(2 * x);
            let (mo, o, go) = dot(2 * x + 1);
            let colour = match (e, o) {
                (false, false) => 0,
                (true, true) => 5,
                (true, false) => {
                    if ge {
                        3
                    } else {
                        1
                    }
                }
                (false, true) => {
                    if go {
                        4
                    } else {
                        2
                    }
                }
            };
            out.push((!(me && mo)).then_some(colour));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vectors() {
        let codes: Vec<HwColor> = (0..6).map(HwColor).collect();
        let v = [Some(1), Some(2), Some(5), Some(4), Some(3), None, Some(0)];
        let mut f = Frame::new(Size::new(7, 1), 0).unwrap();
        f.ensure_mask();
        for (x, c) in v.iter().enumerate() {
            f.paint(
                Point::new(x as i32, 0),
                c.map_or(Ink::Erase, Ink::Color),
                Transparency::Mask,
            );
        }
        // Octet 0 (points 0–6) : violet (bit 0), vert (bit 3), blanc (bits 4,
        // 5), point pair de l'orange éteint → &39, groupe 0. Octet 1 (points
        // 7–13) : orange (bit 0), bleu (bit 1), transparent (bits 3, 4 du
        // masque), noir → &83 (bit 7 : bleu/orange), masque &18.
        let b = encode_frame(&f, &codes, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x00, 0x18, 0x39, 0x83]);
        assert_eq!(decode_frame(&b, 7, 1).unwrap(), v.to_vec());
        // Noir et blanc seuls : bit 7 de l'écran conservé.
        let mut g = Frame::new(Size::new(7, 1), 5).unwrap();
        g.ensure_mask();
        let b = encode_frame(&g, &codes, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x80, 0x80, 0x7F, 0x7F]);
        // Deux groupes dans l'octet 0 : refus.
        f.paint(Point::new(3, 0), Ink::Color(3), Transparency::Mask);
        assert!(encode_frame(&f, &codes, Transparency::Mask).is_err());
    }
}
