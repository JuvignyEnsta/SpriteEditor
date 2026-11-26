//! Apple //e : sprites logiciels masqués en haute résolution (`a2-hgr`) et
//! en basse résolution (`a2-lores`, LGR et DLGR) et en double haute
//! résolution (`a2-dhgr`).
//!
//! **Double haute résolution** ([`encode_dhgr`]) : le point logique `x`
//! couvre les points de l'écran `4x … 4x + 3`, allumés selon le motif de sa
//! couleur (`sprite_hardware::profiles::apple2::dhgr_pattern`, bit `k` =
//! point `4x + k`) ; le point `d` est dans la colonne `d / 14`, octet de la
//! mémoire **auxiliaire** (bits 0–6 = points 0–6 de la colonne) puis
//! principale (points 7–13). Pour chaque frame et chaque ligne : `n` masques
//! et `n` données auxiliaires, puis `n` masques et `n` données principales
//! (`n = 2 × largeur / 7` colonnes) ; le bit 7, inutilisé, est conservé de
//! l'écran (bit 7 des masques à 1).
//!
//! **Basse résolution** ([`encode_lores`]) : pour chaque frame et chaque
//! **rangée de texte** (2 lignes de blocs ; une dernière rangée incomplète
//! est complétée par des blocs transparents), LGR : les `n` octets de masque
//! puis les `n` octets de données (`n` = largeur) ; DLGR : `n` masques et
//! `n` données de la mémoire **auxiliaire** (blocs pairs), puis `n` masques
//! et `n` données de la mémoire principale (blocs impairs), `n` = largeur
//! / 2. Quartet faible = bloc du haut ; masque : quartet `$F` = bloc
//! transparent. En mémoire auxiliaire, la couleur `c` est stockée **tournée
//! d'un bit vers la droite** (MAME l'affiche tournée d'un bit vers la
//! gauche, `rotl4(…, 1)`).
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
use sprite_hardware::profiles::apple2::{dhgr_pattern, hgr_group};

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

/// Encode une frame en double haute résolution (lignes : masques et données
/// auxiliaires, puis masques et données principaux).
///
/// # Erreurs
/// Largeur non multiple de 7, index ≥ 16.
pub fn encode_dhgr(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(7) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} non multiple de 7",
            size.width
        )));
    }
    let n = (2 * size.width / 7) as usize;
    let mut out = Vec::with_capacity(4 * n * size.height as usize);
    for y in 0..size.height as i32 {
        let mut planes = [
            [vec![0x80u8; n], vec![0u8; n]],
            [vec![0x80u8; n], vec![0u8; n]],
        ];
        for d in 0..4 * size.width {
            let (col, k) = ((d / 14) as usize, d % 14);
            let (plane, bit) = if k < 7 { (0, k) } else { (1, k - 7) };
            let p = Point::new((d / 4) as i32, y);
            if !frame.is_opaque(p, t) {
                planes[plane][0][col] |= 1 << bit;
                continue;
            }
            let v = frame.pixels.get(p).unwrap_or(0);
            if v >= 16 {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!("point ({}, {y}) : index {v} ≥ 16", p.x),
                });
            }
            if dhgr_pattern(v) >> (d % 4) & 1 == 1 {
                planes[plane][1][col] |= 1 << bit;
            }
        }
        for [mask, data] in planes {
            out.extend(mask);
            out.extend(data);
        }
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_dhgr`] : `None` = transparent, sinon couleur
/// 0–15.
///
/// # Erreurs
/// Longueur incohérente avec la taille, motif d'un point sans couleur.
pub fn decode_dhgr(bytes: &[u8], width: u32, height: u32) -> Result<Vec<Option<u32>>, FormatError> {
    let n = (2 * width / 7) as usize;
    if !width.is_multiple_of(7) || bytes.len() != 4 * n * height as usize {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            4 * n * height as usize
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for line in bytes.chunks_exact(4 * n) {
        let plane = |d: u32| {
            let (col, k) = ((d / 14) as usize, d % 14);
            let (base, bit) = if k < 7 { (0, k) } else { (2 * n, k - 7) };
            (
                line[base + col] >> bit & 1 == 1,
                line[base + n + col] >> bit & 1 == 1,
            )
        };
        for x in 0..width {
            let dots: Vec<(bool, bool)> = (0..4).map(|k| plane(4 * x + k)).collect();
            if dots.iter().all(|&(m, _)| m) {
                out.push(None);
                continue;
            }
            let pattern = dots
                .iter()
                .enumerate()
                .fold(0u32, |a, (k, &(_, on))| a | u32::from(on) << k);
            let colour = (0..16)
                .find(|&c| dhgr_pattern(c) == pattern)
                .ok_or_else(|| FormatError::Corrupt(format!("motif {pattern:04b} sans couleur")))?;
            out.push(Some(colour));
        }
    }
    Ok(out)
}

/// Rotation de 4 bits d'un bit vers la droite (stockage d'une couleur en
/// mémoire auxiliaire de la double basse résolution).
pub fn rotr4(c: u8) -> u8 {
    (c >> 1 | c << 3) & 0x0F
}

/// Encode une frame basse résolution (LGR si `double` est faux, DLGR
/// sinon).
///
/// # Erreurs
/// Largeur impaire en DLGR, index ≥ 16.
pub fn encode_lores(frame: &Frame, double: bool, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if double && !size.width.is_multiple_of(2) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} impaire",
            size.width
        )));
    }
    let rows = size.height.div_ceil(2);
    let mut out = Vec::new();
    // Un plan (LGR, ou auxiliaire / principal en DLGR) : blocs x0, x0 + pas…
    let plane =
        |out: &mut Vec<u8>, r: u32, x0: u32, step: u32, aux: bool| -> Result<(), FormatError> {
            let n = (size.width - x0).div_ceil(step);
            let (mut masks, mut data) = (vec![0u8; n as usize], vec![0u8; n as usize]);
            for k in 0..n {
                for half in 0..2u32 {
                    let p = Point::new((x0 + k * step) as i32, (2 * r + half) as i32);
                    let shift = 4 * half;
                    if !size.contains(p) || !frame.is_opaque(p, t) {
                        masks[k as usize] |= 0x0F << shift;
                        continue;
                    }
                    let v = frame.pixels.get(p).unwrap_or(0);
                    if v >= 16 {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: format!("bloc ({}, {}) : index {v} ≥ 16", p.x, p.y),
                        });
                    }
                    let c = if aux { rotr4(v as u8) } else { v as u8 };
                    data[k as usize] |= c << shift;
                }
            }
            out.extend(masks);
            out.extend(data);
            Ok(())
        };
    for r in 0..rows {
        if double {
            plane(&mut out, r, 0, 2, true)?;
            plane(&mut out, r, 1, 2, false)?;
        } else {
            plane(&mut out, r, 0, 1, false)?;
        }
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_lores`] : `None` = transparent, sinon
/// couleur 0–15 (couleur affichée, rotation de la mémoire auxiliaire
/// défaite).
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_lores(
    bytes: &[u8],
    width: u32,
    height: u32,
    double: bool,
) -> Result<Vec<Option<u32>>, FormatError> {
    let rows = height.div_ceil(2) as usize;
    let per_row = 2 * width as usize;
    if bytes.len() != rows * per_row || (double && !width.is_multiple_of(2)) {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            rows * per_row
        )));
    }
    let mut out = vec![None; (width * height) as usize];
    for (r, row) in bytes.chunks_exact(per_row).enumerate() {
        let planes: Vec<(&[u8], u32, u32, bool)> = if double {
            let n = width as usize / 2;
            vec![(&row[..2 * n], 0, 2, true), (&row[2 * n..], 1, 2, false)]
        } else {
            vec![(row, 0, 1, false)]
        };
        for (plane, x0, step, aux) in planes {
            let n = plane.len() / 2;
            let (masks, data) = plane.split_at(n);
            for k in 0..n {
                for half in 0..2u32 {
                    let y = 2 * r as u32 + half;
                    if y >= height || masks[k] >> (4 * half) & 0x0F == 0x0F {
                        continue;
                    }
                    let mut c = data[k] >> (4 * half) & 0x0F;
                    if aux {
                        c = (c << 1 | c >> 3) & 0x0F;
                    }
                    let x = x0 + k as u32 * step;
                    out[(y * width + x) as usize] = Some(u32::from(c));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn dhgr_reference_vectors() {
        let t = Transparency::Mask;
        let v = [Some(1), Some(15), None, Some(0), Some(2), Some(6), None];
        let mut f = Frame::new(Size::new(7, 1), 0).unwrap();
        f.ensure_mask();
        for (x, c) in v.iter().enumerate() {
            f.paint(Point::new(x as i32, 0), c.map_or(Ink::Erase, Ink::Color), t);
        }
        // Motifs : 1 → 8 (point 3), 15 → points 4–7, 2 → 1 (point 16), 6 → 3
        // (points 20, 21). Colonne 0 : auxiliaire points 3–6 = &78,
        // principal point 7 = &01, transparents 8–11 = masque &1E (+ bit 7).
        // Colonne 1 : auxiliaire points 16, 20 = &44, principal point 21 =
        // &01, transparents 24–27 = masque &78 (+ bit 7).
        let b = encode_dhgr(&f, t).unwrap();
        assert_eq!(b, vec![0x80, 0x80, 0x78, 0x44, 0x9E, 0xF8, 0x01, 0x01]);
        assert_eq!(decode_dhgr(&b, 7, 1).unwrap(), v.to_vec());
        assert!(encode_dhgr(&Frame::new(Size::new(6, 1), 0).unwrap(), t).is_err());
    }

    #[test]
    fn lores_reference_vectors() {
        let t = Transparency::Mask;
        let mut f = Frame::new(Size::new(2, 2), 0).unwrap();
        f.ensure_mask();
        let v = [Some(1), Some(15), Some(9), None];
        for (i, c) in v.iter().enumerate() {
            f.paint(
                Point::new(i as i32 % 2, i as i32 / 2),
                c.map_or(Ink::Erase, Ink::Color),
                t,
            );
        }
        // LGR : colonne 0 = haut 1, bas 9 → &91 ; colonne 1 = haut 15, bas
        // transparent → masque &F0, données &0F.
        let b = encode_lores(&f, false, t).unwrap();
        assert_eq!(b, vec![0x00, 0xF0, 0x91, 0x0F]);
        assert_eq!(decode_lores(&b, 2, 2, false).unwrap(), v.to_vec());
        // DLGR : bloc auxiliaire (colonne paire) 1 → stocké 8, 9 → stocké
        // &C ; bloc principal 15, transparent.
        let b = encode_lores(&f, true, t).unwrap();
        assert_eq!(b, vec![0x00, 0xC8, 0xF0, 0x0F]);
        assert_eq!(decode_lores(&b, 2, 2, true).unwrap(), v.to_vec());
        assert_eq!(rotr4(1), 8);
        // Hauteur impaire : dernière rangée complétée par du transparent.
        let g = Frame::new(Size::new(1, 1), 6).unwrap();
        assert_eq!(encode_lores(&g, false, t).unwrap(), vec![0xF0, 0x06]);
    }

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
