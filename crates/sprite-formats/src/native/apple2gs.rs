//! Apple IIGS, super haute résolution 320×200 : sprites logiciels masqués
//! (`gs-shr`).
//!
//! Référence : `[iigs-shr]` dans `docs/hardware/verification.md` (Apple IIGS
//! Hardware Reference, code de MAME `screen_update_GS`).
//!
//! - **Données** : pour chaque frame, lignes de haut en bas ; pour chaque
//!   octet de la ligne (2 points, quartet de poids fort = point de gauche),
//!   un octet de **masque** puis un octet de **données**. Masque : quartet
//!   `$F` = point transparent (écran conservé), `$0` = point opaque ;
//!   données d'un point transparent = 0. Affichage : `écran = (écran AND
//!   masque) OR données`.
//! - **Palette** (`.pal`) : 16 mots `$0RGB` en **petit-boutiste** (octet bas
//!   `G << 4 | B`, octet haut `R`), à copier en `$E1:9E00` (palette 0).
//!
//! **Palette par ligne** (`sw-shr320-scb`, référence `[iigs-scb]`,
//! [`encode_frame_scb`]) : pour chaque ligne, un octet de **palette**
//! (numéro 0–15 à écrire dans le SCB de la ligne d'écran, `$FF` pour une
//! ligne entièrement transparente, dont le SCB n'est pas touché), puis les
//! couples (masque, données) comme ci-dessus, données = `index & 15`. Les
//! 16 palettes (`.pal`, [`encode_palettes`]) : 512 octets à copier en
//! `$E1:9E00`, palette `n` en `$E1:9E00 + 32 n`.
//!
//! **Mode remplissage** (`sw-shr320-fill`, référence `[iigs-fill]`,
//! [`encode_frame_fill`]) : même disposition, octet de ligne `$20`
//! (bit 5 = remplissage, palette 0) ou `$FF` ; l'index 0 est écrit tel
//! quel et le VGC affiche la couleur du point de gauche.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};

/// Encode une frame : couples (masque, données) par octet.
///
/// # Erreurs
/// Largeur impaire, index ≥ 16.
pub fn encode_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(2) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} impaire",
            size.width
        )));
    }
    let mut out = Vec::with_capacity((size.width * size.height) as usize);
    for y in 0..size.height as i32 {
        for bx in (0..size.width as i32).step_by(2) {
            let (mut mask, mut data) = (0u8, 0u8);
            for (k, shift) in [(0, 4), (1, 0)] {
                let p = Point::new(bx + k, y);
                if !frame.is_opaque(p, t) {
                    mask |= 0x0F << shift;
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                if v >= 16 {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("point ({}, {}) : index {v} ≥ 16", p.x, p.y),
                    });
                }
                data |= (v as u8) << shift;
            }
            out.extend([mask, data]);
        }
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_frame`] : `None` = transparent, sinon index.
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    if !width.is_multiple_of(2) || bytes.len() != (width * height) as usize {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            width * height
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for pair in bytes.chunks_exact(2) {
        let (mask, data) = (pair[0], pair[1]);
        for shift in [4, 0] {
            out.push((mask >> shift & 0x0F == 0).then_some(u32::from(data >> shift & 0x0F)));
        }
    }
    Ok(out)
}

/// Encode une frame à palette par ligne : par ligne, octet de palette
/// (`$FF` si la ligne est entièrement transparente) puis couples (masque,
/// données).
///
/// # Erreurs
/// Largeur impaire, index ≥ 256, ligne à plusieurs palettes.
pub fn encode_frame_scb(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(2) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} impaire",
            size.width
        )));
    }
    let mut out = Vec::with_capacity((size.height * (size.width + 1)) as usize);
    for y in 0..size.height as i32 {
        let mut bank = None;
        let mut line = Vec::with_capacity(size.width as usize);
        for bx in (0..size.width as i32).step_by(2) {
            let (mut mask, mut data) = (0u8, 0u8);
            for (k, shift) in [(0, 4), (1, 0)] {
                let p = Point::new(bx + k, y);
                if !frame.is_opaque(p, t) {
                    mask |= 0x0F << shift;
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                if v >= 256 {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("point ({}, {}) : index {v} ≥ 256", p.x, p.y),
                    });
                }
                match bank {
                    None => bank = Some(v >> 4),
                    Some(b) if b != v >> 4 => {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: format!(
                                "ligne {y} : palettes {b} et {} (une seule palette par ligne)",
                                v >> 4
                            ),
                        });
                    }
                    _ => {}
                }
                data |= ((v & 15) as u8) << shift;
            }
            line.extend([mask, data]);
        }
        out.push(bank.map_or(0xFF, |b| b as u8));
        out.extend(line);
    }
    Ok(out)
}

/// Encode une frame en mode remplissage : comme [`encode_frame_scb`] (index
/// 0 à 15), octet de ligne `$20` (remplissage, palette 0) au lieu du numéro
/// de palette.
///
/// # Erreurs
/// Largeur impaire, index ≥ 16.
pub fn encode_frame_fill(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if let Some(p) = size
        .rect()
        .points()
        .find(|&p| frame.is_opaque(p, t) && frame.pixels.get(p).is_some_and(|v| v >= 16))
    {
        return Err(FormatError::NotCompliant {
            count: 1,
            first: format!("point ({}, {}) : index ≥ 16", p.x, p.y),
        });
    }
    let mut out = encode_frame_scb(frame, t)?;
    let per_line = size.width as usize + 1;
    for line in out.chunks_exact_mut(per_line) {
        if line[0] != 0xFF {
            line[0] = 0x20;
        }
    }
    Ok(out)
}

/// Encode une frame du mode 640 : par ligne, octet de ligne `$80` (mode
/// 640, palette 0 ; `$FF` pour une ligne vide), puis par octet de 4 points
/// (bits 7–6 = point de gauche) un **masque** (`%11` par point transparent)
/// et les **données** : valeur 2 bits = position de la couleur du point
/// dans la sous-palette de sa colonne (`shr640_value`, codes `codes` de la
/// palette du sprite).
///
/// # Erreurs
/// Largeur non multiple de 4, couleur absente de la sous-palette de sa
/// colonne.
pub fn encode_frame_640(
    frame: &Frame,
    t: Transparency,
    codes: &[HwColor],
) -> Result<Vec<u8>, FormatError> {
    use sprite_hardware::profiles::apple2gs::{shr640_base, shr640_value};
    let size = frame.size();
    if !size.width.is_multiple_of(4) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} : multiple de 4 requis",
            size.width
        )));
    }
    let mut out = Vec::with_capacity((size.height * (size.width / 2 + 1)) as usize);
    for y in 0..size.height as i32 {
        let mut any = false;
        let mut line = Vec::with_capacity(size.width as usize / 2);
        for bx in (0..size.width as i32).step_by(4) {
            let (mut mask, mut data) = (0u8, 0u8);
            for k in 0..4 {
                let p = Point::new(bx + k, y);
                let shift = 6 - 2 * k as u8;
                if !frame.is_opaque(p, t) {
                    mask |= 0b11 << shift;
                    continue;
                }
                any = true;
                let v = frame.pixels.get(p).unwrap_or(0);
                let Some(value) = shr640_value(codes, v, p.x as u32) else {
                    let base = shr640_base(p.x as u32);
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!(
                            "point ({}, {}) : la couleur de l'entrée {v} manque à la sous-palette {base}–{} de sa colonne",
                            p.x,
                            p.y,
                            base + 3
                        ),
                    });
                };
                data |= (value as u8) << shift;
            }
            line.extend([mask, data]);
        }
        out.push(if any { 0x80 } else { 0xFF });
        out.extend(line);
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_frame_640`] : `None` = transparent, sinon
/// entrée (sous-palette de la colonne + valeur).
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame_640(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    use sprite_hardware::profiles::apple2gs::shr640_base;
    let per_line = (width / 2) as usize + 1;
    if !width.is_multiple_of(4) || bytes.len() != per_line * height as usize {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            per_line * height as usize
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for line in bytes.chunks_exact(per_line) {
        for (b, pair) in line[1..].chunks_exact(2).enumerate() {
            for k in 0..4u32 {
                let shift = 6 - 2 * k;
                let x = 4 * b as u32 + k;
                out.push(
                    (pair[0] >> shift & 3 == 0)
                        .then(|| shr640_base(x) + u32::from(pair[1] >> shift & 3)),
                );
            }
        }
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_frame_scb`] : `None` = transparent, sinon
/// index global (`palette × 16 + couleur`).
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame_scb(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    let per_line = width as usize + 1;
    if !width.is_multiple_of(2) || bytes.len() != per_line * height as usize {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            per_line * height as usize
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for line in bytes.chunks_exact(per_line) {
        let bank = u32::from(line[0] & 15) * 16;
        for v in decode_frame(&line[1..], width, 1)? {
            out.push(v.map(|i| bank + i));
        }
    }
    Ok(out)
}

/// Les 16 palettes : 256 mots `$0RGB` petit-boutistes (entrées absentes à
/// 0), palette `n` aux octets `32 n` à `32 n + 31`.
pub fn encode_palettes(codes: &[HwColor]) -> Vec<u8> {
    (0..256)
        .flat_map(|i| (codes.get(i).map_or(0, |c| c.0) as u16 & 0x0FFF).to_le_bytes())
        .collect()
}

/// Palette 0 : 16 mots `$0RGB` petit-boutistes (entrées absentes à 0).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    (0..16)
        .flat_map(|i| (codes.get(i).map_or(0, |c| c.0) as u16 & 0x0FFF).to_le_bytes())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(4, 1), 0).unwrap();
        f.ensure_mask();
        for (x, v) in [Some(3), None, Some(10), Some(15)].iter().enumerate() {
            f.paint(
                Point::new(x as i32, 0),
                v.map_or(Ink::Erase, Ink::Color),
                Transparency::Mask,
            );
        }
        // Octet 0 : point 3 à gauche, droite transparente → masque &0F,
        // données &30 ; octet 1 : points 10 et 15 → &00, &AF.
        let b = encode_frame(&f, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x0F, 0x30, 0x00, 0xAF]);
        assert_eq!(
            decode_frame(&b, 4, 1).unwrap(),
            vec![Some(3), None, Some(10), Some(15)]
        );
        // Palette : $0F70 (orange) → 70 0F.
        assert_eq!(&encode_palette(&[HwColor(0xF70)])[..4], &[0x70, 0x0F, 0, 0]);
        assert!(
            encode_frame(&Frame::new(Size::new(3, 1), 0).unwrap(), Transparency::Mask).is_err()
        );
    }

    /// Vecteur de référence à palette par ligne : ligne 0 en palette 2,
    /// ligne 1 transparente, ligne 2 en palette 15 ; refus d'une ligne à
    /// deux palettes.
    #[test]
    fn scb_reference_vectors() {
        let t = Transparency::Mask;
        let mut f = Frame::new(Size::new(4, 3), 0).unwrap();
        f.ensure_mask();
        let rows = [
            [Some(0x23), None, Some(0x2A), Some(0x2F)],
            [None, None, None, None],
            [Some(0xF1), Some(0xF0), None, Some(0xFE)],
        ];
        for (y, row) in rows.iter().enumerate() {
            for (x, v) in row.iter().enumerate() {
                f.paint(
                    Point::new(x as i32, y as i32),
                    v.map_or(Ink::Erase, Ink::Color),
                    t,
                );
            }
        }
        let b = encode_frame_scb(&f, t).unwrap();
        assert_eq!(
            b,
            vec![
                0x02, 0x0F, 0x30, 0x00, 0xAF, // palette 2
                0xFF, 0xFF, 0x00, 0xFF, 0x00, // ligne vide : SCB non touché
                0x0F, 0x00, 0x10, 0xF0, 0x0E, // palette 15
            ]
        );
        let flat: Vec<Option<u32>> = rows.iter().flatten().copied().collect();
        assert_eq!(decode_frame_scb(&b, 4, 3).unwrap(), flat);
        f.paint(Point::new(1, 0), Ink::Color(0x35), t);
        assert!(encode_frame_scb(&f, t).is_err());
        // Remplissage : octet de ligne $20, index 0 conservé.
        let mut g = Frame::new(Size::new(4, 2), 0).unwrap();
        g.ensure_mask();
        for (x, v) in [Some(7), Some(0), Some(0), Some(9)].iter().enumerate() {
            g.paint(Point::new(x as i32, 0), v.map_or(Ink::Erase, Ink::Color), t);
            g.paint(Point::new(x as i32, 1), Ink::Erase, t);
        }
        assert_eq!(
            encode_frame_fill(&g, t).unwrap(),
            vec![0x20, 0x00, 0x70, 0x00, 0x09, 0xFF, 0xFF, 0x00, 0xFF, 0x00]
        );
        g.paint(Point::new(0, 0), Ink::Color(0x17), t);
        assert!(encode_frame_fill(&g, t).is_err());
        // Mode 640 : colonnes 0..3 → entrées 8–11, 12–15, 0–3, 4–7.
        let mut h = Frame::new(Size::new(8, 1), 0).unwrap();
        h.ensure_mask();
        for (x, v) in [
            Some(9),
            Some(15),
            None,
            Some(4),
            Some(8),
            Some(12),
            Some(3),
            None,
        ]
        .iter()
        .enumerate()
        {
            h.paint(Point::new(x as i32, 0), v.map_or(Ink::Erase, Ink::Color), t);
        }
        // Octet 0 : valeurs 1, 3, —, 0 → masque %00 00 11 00, données
        // %01 11 00 00 ; octet 1 : 0, 0, 3, — → %00000011, %00001100.
        // 16 codes distincts : seule l'entrée elle-même porte sa couleur.
        let codes640: Vec<HwColor> = (0..16).map(|i| HwColor(0x100 * i + 1)).collect();
        let e = encode_frame_640(&h, t, &codes640).unwrap();
        assert_eq!(e, vec![0x80, 0x0C, 0x70, 0x03, 0x0C]);
        assert_eq!(
            decode_frame_640(&e, 8, 1).unwrap(),
            vec![
                Some(9),
                Some(15),
                None,
                Some(4),
                Some(8),
                Some(12),
                Some(3),
                None
            ]
        );
        h.paint(Point::new(0, 0), Ink::Color(0), t);
        assert!(encode_frame_640(&h, t, &codes640).is_err());
        // Entrée 0 de même code que l'entrée 8 : couleur présente, valeur 0.
        let mut same = codes640.clone();
        same[8] = same[0];
        assert_eq!(encode_frame_640(&h, t, &same).unwrap()[2] >> 6, 0);
        // Palettes : entrée 17 (palette 1, couleur 1) aux octets 34–35.
        let mut codes = vec![HwColor(0); 18];
        codes[17] = HwColor(0xF70);
        let p = encode_palettes(&codes);
        assert_eq!(p.len(), 512);
        assert_eq!(&p[34..36], &[0x70, 0x0F]);
    }
}
