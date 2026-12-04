//! Enterprise 64/128 (Nick), modes PIXEL, LPIXEL et ATTRIBUTE : sprites
//! logiciels masqués.
//!
//! Référence : `[enterprise-nick]` dans `docs/hardware/verification.md`
//! (Nick Chip Programmers Guide, code de MAME `nick.cpp`).
//!
//! - **Données** : pour chaque frame, lignes de haut en bas ; pour chaque
//!   octet de la ligne (codé comme la RAM vidéo du mode), un octet de
//!   **masque** puis un octet de **données**. Masque : bits à 1 = pixel
//!   transparent (l'écran est conservé) ; donnée d'un pixel transparent = 0.
//!   Affichage : `écran = (écran AND masque) OR donnée`.
//! - **Codage d'un octet** (pixel 0 = gauche) :
//!   - 2 couleurs : pixel `i` = bit `7 − i` ;
//!   - 4 couleurs : pixel `i` (0–3) = `bit(3 − i) × 2 + bit(7 − i)` ;
//!   - 16 couleurs : pixel 0 = `b7 + 2·b3 + 4·b5 + 8·b1`, pixel 1 =
//!     `b6 + 2·b2 + 4·b4 + 8·b0` ;
//!   - 256 couleurs : l'octet est l'octet de couleur Nick
//!     ([`sprite_hardware::profiles::enterprise::nick_color`]).
//! - **LPIXEL** : mêmes octets que PIXEL ([`encode_frame`]) ; seule la
//!   ligne de l'écran change (40 octets au lieu de 80).
//! - **ATTRIBUTE** ([`encode_frame_attr`]) : par cellule de 8 points × 1
//!   ligne, trois octets **masque, attribut, motif**. Masque `&00` (cellule
//!   opaque) ou `&FF` (transparente : attribut et motif à 0) ; attribut =
//!   `fond << 4 | avant-plan` (couleurs 0–15) ; motif : bit 7 = point de
//!   gauche, 1 = avant-plan (MAME `do_attr` : `bg = buf1 >> 4`,
//!   `fg = buf1 & 15`, bit à 1 → `fg`). Le **fond est toujours la couleur du
//!   premier point** (encodage déterministe) ; une cellule d'une seule
//!   couleur a fond = avant-plan et motif 0.
//! - **Palette** : les 8 octets COL0–COL7 de l'entrée de LPT (octets de
//!   couleur Nick des entrées 0 à 7) ; en 16 couleurs, FIXBIAS (port `&80`)
//!   donne les entrées 8 à 15.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Rgba8, Transparency};
use sprite_hardware::model::{expand_level, reduce_level};
use sprite_hardware::profiles::enterprise::{code_of_nick, nick_color};
use sprite_i18n::tr;

/// Bits (du poids fort au poids faible) qui portent le pixel `i` d'un octet
/// pour un mode de `pixels_per_byte` pixels par octet.
fn pixel_bits(pixels_per_byte: u32, i: u32) -> &'static [u32] {
    const P2: [[u32; 1]; 8] = [[7], [6], [5], [4], [3], [2], [1], [0]];
    const P4: [[u32; 2]; 4] = [[3, 7], [2, 6], [1, 5], [0, 4]];
    const P16: [[u32; 4]; 2] = [[1, 5, 3, 7], [0, 4, 2, 6]];
    match pixels_per_byte {
        8 => &P2[i as usize],
        4 => &P4[i as usize],
        _ => &P16[i as usize],
    }
}

/// Valeur (index de palette, ou octet de couleur en 256 couleurs) du pixel
/// `i` (de gauche à droite) d'un octet de RAM vidéo PIXEL ou LPIXEL.
pub fn pixel_value(byte: u8, pixels_per_byte: u32, i: u32) -> u32 {
    if pixels_per_byte == 1 {
        return u32::from(byte);
    }
    pixel_bits(pixels_per_byte, i)
        .iter()
        .fold(0u32, |acc, &k| acc << 1 | u32::from(byte >> k & 1))
}

/// Octet de couleur Nick d'une couleur directe 3-3-2 (mode 256 couleurs).
///
/// # Erreurs
/// Composante qui n'est pas un niveau exact 3-3-2.
pub fn nick_byte_of_rgba(c: Rgba8) -> Result<u8, FormatError> {
    let (r, g, b) = (
        reduce_level(c.r, 3),
        reduce_level(c.g, 3),
        reduce_level(c.b, 2),
    );
    if expand_level(r, 3) != c.r || expand_level(g, 3) != c.g || expand_level(b, 2) != c.b {
        return Err(FormatError::NotCompliant {
            count: 1,
            first: tr!(
                "couleur ({}, {}, {}) non représentable en 3-3-2",
                c.r,
                c.g,
                c.b
            ),
        });
    }
    Ok(nick_color(r << 5 | g << 2 | b))
}

/// Couleur directe 3-3-2 d'un octet de couleur Nick.
pub fn rgba_of_nick_byte(byte: u8) -> Rgba8 {
    let code = code_of_nick(byte);
    Rgba8::rgb(
        expand_level(code >> 5 & 7, 3),
        expand_level(code >> 2 & 7, 3),
        expand_level(code & 3, 2),
    )
}

/// Encode une frame : couples (masque, donnée) par octet, lignes de haut en
/// bas. `pixels_per_byte` vaut 8, 4, 2 (index de palette) ou 1 (couleurs
/// directes 3-3-2).
///
/// # Erreurs
/// Largeur non multiple de `pixels_per_byte`, index trop grand ou couleur
/// non représentable.
pub fn encode_frame(
    frame: &Frame,
    pixels_per_byte: u32,
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !matches!(pixels_per_byte, 1 | 2 | 4 | 8) || !size.width.is_multiple_of(pixels_per_byte) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} non multiple de {pixels_per_byte}",
            size.width
        )));
    }
    let colours = 1u32 << (8 / pixels_per_byte);
    let mut out = Vec::with_capacity((size.width / pixels_per_byte * size.height * 2) as usize);
    for y in 0..size.height as i32 {
        for bx in 0..(size.width / pixels_per_byte) as i32 {
            let (mut mask, mut data) = (0u8, 0u8);
            for i in 0..pixels_per_byte {
                let p = Point::new(bx * pixels_per_byte as i32 + i as i32, y);
                if pixels_per_byte == 1 {
                    if frame.is_opaque(p, t) {
                        let v = frame.pixels.get(p).unwrap_or(0);
                        data = nick_byte_of_rgba(Rgba8::from_u32(v)).map_err(|_| {
                            FormatError::NotCompliant {
                                count: 1,
                                first: tr!(
                                    "pixel ({}, {}) : couleur non représentable en 3-3-2",
                                    p.x,
                                    p.y
                                ),
                            }
                        })?;
                    } else {
                        mask = 0xFF;
                    }
                    continue;
                }
                let bits = pixel_bits(pixels_per_byte, i);
                if !frame.is_opaque(p, t) {
                    for &k in bits {
                        mask |= 1 << k;
                    }
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                if v >= colours {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("pixel ({}, {}) : index {v} ≥ {colours}", p.x, p.y),
                    });
                }
                let n = bits.len() as u32;
                for (j, &k) in bits.iter().enumerate() {
                    if (v >> (n - 1 - j as u32)) & 1 == 1 {
                        data |= 1 << k;
                    }
                }
            }
            out.push(mask);
            out.push(data);
        }
    }
    Ok(out)
}

/// Décodeur inverse de [`encode_frame`] : `None` = transparent, sinon index
/// (2, 4, 16 couleurs) ou octet de couleur Nick (256 couleurs).
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    pixels_per_byte: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    if !matches!(pixels_per_byte, 1 | 2 | 4 | 8) || !width.is_multiple_of(pixels_per_byte) {
        return Err(FormatError::Corrupt(tr!(
            "largeur {width} incompatible avec {pixels_per_byte} pixel(s) par octet"
        )));
    }
    let expected = (width / pixels_per_byte * height * 2) as usize;
    if bytes.len() != expected {
        return Err(FormatError::Corrupt(tr!(
            "{} octets au lieu de {expected}",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for pair in bytes.chunks_exact(2) {
        let (mask, data) = (pair[0], pair[1]);
        if pixels_per_byte == 1 {
            out.push((mask != 0xFF).then_some(u32::from(data)));
            continue;
        }
        for i in 0..pixels_per_byte {
            let bits = pixel_bits(pixels_per_byte, i);
            if bits.iter().all(|&k| mask >> k & 1 == 1) {
                out.push(None);
            } else {
                let v = bits
                    .iter()
                    .fold(0u32, |acc, &k| acc << 1 | u32::from(data >> k & 1));
                out.push(Some(v));
            }
        }
    }
    Ok(out)
}

/// Encode une frame ATTRIBUTE : par cellule 8×1, lignes de haut en bas,
/// (masque, attribut, motif). `codes` : codes des entrées de palette ; deux
/// index de même code comptent pour une seule couleur (le premier est
/// employé), comme dans le validateur.
///
/// # Erreurs
/// Largeur non multiple de 8, cellule partiellement transparente, plus de
/// 2 couleurs dans une cellule, index ≥ 16.
pub fn encode_frame_attr(
    frame: &Frame,
    codes: &[HwColor],
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(8) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} non multiple de 8",
            size.width
        )));
    }
    // Index canonique : premier index de même code.
    let canon = |v: u32| -> u32 {
        codes
            .get(v as usize)
            .and_then(|c| codes.iter().position(|o| o == c))
            .map_or(v, |i| i as u32)
    };
    let bad = |x: i32, y: i32, why: &str| FormatError::NotCompliant {
        count: 1,
        first: format!("cellule ({x}, {y}) : {why}"),
    };
    let mut out = Vec::with_capacity((size.width / 8 * size.height * 3) as usize);
    for y in 0..size.height as i32 {
        for cx in (0..size.width as i32).step_by(8) {
            let px: Vec<Option<u32>> = (0..8)
                .map(|i| {
                    let p = Point::new(cx + i, y);
                    frame
                        .is_opaque(p, t)
                        .then(|| canon(frame.pixels.get(p).unwrap_or(0)))
                })
                .collect();
            if px.iter().all(Option::is_none) {
                out.extend([0xFF, 0, 0]);
                continue;
            }
            let Some(px) = px.into_iter().collect::<Option<Vec<u32>>>() else {
                return Err(bad(cx, y, "partiellement transparente"));
            };
            if let Some(v) = px.iter().find(|&&v| v >= 16) {
                return Err(bad(cx, y, &format!("index {v} ≥ 16")));
            }
            let paper = px[0];
            let ink = px.iter().copied().find(|&v| v != paper).unwrap_or(paper);
            if px.iter().any(|&v| v != paper && v != ink) {
                return Err(bad(cx, y, sprite_i18n::t("plus de 2 couleurs")));
            }
            let pattern = px
                .iter()
                .enumerate()
                .filter(|&(_, &v)| v != paper)
                .fold(0u8, |acc, (i, _)| acc | 0x80 >> i);
            out.extend([0x00, (paper << 4 | ink) as u8, pattern]);
        }
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_frame_attr`] : `None` = transparent, sinon
/// couleur 0–15.
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame_attr(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    let expected = (width / 8 * height * 3) as usize;
    if !width.is_multiple_of(8) || bytes.len() != expected {
        return Err(FormatError::Corrupt(tr!(
            "{} octets au lieu de {expected} ({width}×{height}, cellules de 8 points)",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for cell in bytes.chunks_exact(3) {
        let (mask, attr, pattern) = (cell[0], cell[1], cell[2]);
        for i in 0..8 {
            out.push((mask != 0xFF).then(|| {
                u32::from(if pattern & (0x80 >> i) != 0 {
                    attr & 15
                } else {
                    attr >> 4
                })
            }));
        }
    }
    Ok(out)
}

/// Les 8 octets COL0–COL7 d'une entrée de LPT : octets de couleur Nick des
/// entrées 0 à 7 (0 pour les entrées absentes).
pub fn lpt_palette(codes: &[HwColor]) -> [u8; 8] {
    std::array::from_fn(|i| codes.get(i).map_or(0, |c| nick_color(c.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    fn frame(width: u32, values: &[Option<u32>]) -> Frame {
        let mut f = Frame::new(Size::new(width, 1), 0).unwrap();
        f.ensure_mask();
        for (x, v) in values.iter().enumerate() {
            let ink = v.map_or(Ink::Erase, Ink::Color);
            f.paint(Point::new(x as i32, 0), ink, Transparency::Mask);
        }
        f
    }

    #[test]
    fn reference_vectors() {
        // 4 couleurs : pixels [0, 1, 2, 3] → &53 (dossier : Nick Chip
        // Programmers Guide, tables de MAME).
        let b = encode_frame(
            &frame(4, &[Some(0), Some(1), Some(2), Some(3)]),
            4,
            Transparency::Mask,
        )
        .unwrap();
        assert_eq!(b, vec![0x00, 0x53]);
        // 16 couleurs : pixels [5, 10] → &A5 ; pixel 1 transparent → masque &55.
        let b = encode_frame(&frame(2, &[Some(5), Some(10)]), 2, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x00, 0xA5]);
        let b = encode_frame(&frame(2, &[Some(5), None]), 2, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x55, 0xA0]);
        assert_eq!(decode_frame(&b, 2, 1, 2).unwrap(), vec![Some(5), None]);
        // 2 couleurs : bit 7 = gauche.
        let v = [
            Some(1),
            Some(0),
            None,
            Some(1),
            Some(0),
            Some(0),
            Some(0),
            Some(1),
        ];
        let b = encode_frame(&frame(8, &v), 8, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x20, 0x91]);
        assert_eq!(decode_frame(&b, 8, 1, 8).unwrap(), v.to_vec());
        // 4 couleurs, aller-retour avec transparence.
        let v = [Some(3), None, Some(2), Some(1)];
        let b = encode_frame(&frame(4, &v), 4, Transparency::Mask).unwrap();
        assert_eq!(decode_frame(&b, 4, 1, 4).unwrap(), v.to_vec());
        // 256 couleurs : rouge vif = &49.
        let red = Rgba8::rgb(255, 0, 0).to_u32();
        let b = encode_frame(&frame(2, &[Some(red), None]), 1, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x00, 0x49, 0xFF, 0x00]);
        assert_eq!(rgba_of_nick_byte(0x49), Rgba8::rgb(255, 0, 0));
        assert!(nick_byte_of_rgba(Rgba8::rgb(100, 0, 0)).is_err());
        // Index hors du mode.
        assert!(encode_frame(&frame(4, &[Some(4); 4]), 4, Transparency::Mask).is_err());
    }

    #[test]
    fn attribute_reference_vectors() {
        let codes: Vec<HwColor> = (0..16).map(|i| HwColor(i * 7)).collect();
        let t = Transparency::Mask;
        // Fond = 3 (premier point), avant-plan = 9 aux points 2, 4, 5 :
        // attribut &39, motif 0010 1100 = &2C ; cellule transparente :
        // FF 00 00 ; cellule unie 6 : attribut &66, motif 0.
        let mut v: Vec<Option<u32>> = [3, 3, 9, 3, 9, 9, 3, 3].map(Some).to_vec();
        v.extend([None; 8]);
        v.extend([Some(6); 8]);
        let b = encode_frame_attr(&frame(24, &v), &codes, t).unwrap();
        assert_eq!(b, vec![0x00, 0x39, 0x2C, 0xFF, 0, 0, 0x00, 0x66, 0x00]);
        assert_eq!(decode_frame_attr(&b, 24, 1).unwrap(), v);
        // Deux index de même code : une seule couleur (le premier).
        let mut same = codes.clone();
        same[12] = same[1];
        let w = [1, 12, 1, 5, 5, 12, 1, 1].map(Some);
        let b = encode_frame_attr(&frame(8, &w), &same, t).unwrap();
        assert_eq!(b, vec![0x00, 0x15, 0x18]);
        // Refus : cellule partiellement transparente, 3 couleurs.
        let mut part = [Some(1); 8];
        part[3] = None;
        assert!(encode_frame_attr(&frame(8, &part), &codes, t).is_err());
        let three = [1, 2, 3, 1, 1, 1, 1, 1].map(Some);
        assert!(encode_frame_attr(&frame(8, &three), &codes, t).is_err());
    }
}
