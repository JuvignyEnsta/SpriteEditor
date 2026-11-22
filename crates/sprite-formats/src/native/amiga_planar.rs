//! Amiga (OCS/ECS et AGA) : sprite logiciel en bitplans avec masque, et
//! image IFF ILBM.
//!
//! Référence : `[amiga-planar]` dans `docs/hardware/verification.md`.
//!
//! Disposition d'une frame (mots de 16 bits **gros-boutistes**, bit 15 =
//! pixel de gauche du mot) : pour chaque ligne, de haut en bas, `planes`
//! rangées de `largeur / 16` mots (plan 0 = bit de poids faible de l'index),
//! puis **une rangée de masque** (bit à 1 = pixel opaque). Un pixel
//! transparent a des bits de plans nuls. C'est exactement l'ordre du
//! chunk `BODY` d'un fichier ILBM non compressé avec `masking = 1`
//! (`mskHasMask`) : le fichier `.iff` exporté reprend ces octets tels quels.

use crate::error::FormatError;
use sprite_core::{Frame, Point, Transparency};

/// Taille en octets d'une frame.
pub fn frame_len(width: u32, height: u32, planes: u32) -> usize {
    (width / 16 * 2 * (planes + 1) * height) as usize
}

/// Encode une frame avec `planes` bitplans (1 à 8).
///
/// # Erreurs
/// Largeur non multiple de 16, nombre de plans invalide, index trop grand.
pub fn encode_frame(frame: &Frame, planes: u32, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(16) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} : multiple de 16 requis (mots des bitplans)",
            size.width
        )));
    }
    if !(1..=8).contains(&planes) {
        return Err(FormatError::Unsupported(format!("{planes} bitplans")));
    }
    let words = (size.width / 16) as usize;
    let max = (1u32 << planes) - 1;
    let mut out = Vec::with_capacity(frame_len(size.width, size.height, planes));
    for y in 0..size.height as i32 {
        // rows[0..planes] = plans, rows[planes] = masque.
        let mut rows = vec![vec![0u16; words]; planes as usize + 1];
        for x in 0..size.width as i32 {
            let p = Point::new(x, y);
            if !frame.is_opaque(p, t) {
                continue;
            }
            let v = frame.pixels.get(p).unwrap_or(0);
            if v > max {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!("pixel ({x}, {y}) : index {v} > {max}"),
                });
            }
            let (w, bit) = (x as usize / 16, 0x8000u16 >> (x % 16));
            rows[planes as usize][w] |= bit;
            for (n, row) in rows.iter_mut().take(planes as usize).enumerate() {
                if v >> n & 1 != 0 {
                    row[w] |= bit;
                }
            }
        }
        for row in rows {
            out.extend(row.iter().flat_map(|w| w.to_be_bytes()));
        }
    }
    Ok(out)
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
    if !width.is_multiple_of(16) || bytes.len() != frame_len(width, height, planes) {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            frame_len(width, height, planes)
        )));
    }
    let row_bytes = (width / 8) as usize;
    let mut out = Vec::with_capacity((width * height) as usize);
    for line in bytes.chunks_exact(row_bytes * (planes as usize + 1)) {
        let bit = |row: usize, x: usize| line[row * row_bytes + x / 8] >> (7 - x % 8) & 1;
        for x in 0..width as usize {
            out.push((bit(planes as usize, x) != 0).then(|| {
                (0..planes as usize)
                    .map(|n| u32::from(bit(n, x)) << n)
                    .sum()
            }));
        }
    }
    Ok(out)
}

/// Palette OCS/ECS : `entries` mots gros-boutistes (valeurs des registres
/// `COLOR00…`, code `$0RGB`), entrées absentes à 0.
pub fn encode_palette_ocs(codes: &[u32], entries: usize) -> Vec<u8> {
    (0..entries)
        .flat_map(|i| (codes.get(i).copied().unwrap_or(0) as u16 & 0xFFF).to_be_bytes())
        .collect()
}

/// Palette AGA pour un programme : 256 mots des **quartets forts**
/// (`BPLCON3.LOCT = 0`) puis 256 mots des **quartets faibles** (`LOCT = 1`),
/// registres `COLOR00…31` de chacune des 8 banques dans l'ordre.
pub fn encode_palette_aga_split(codes: &[u32]) -> Vec<u8> {
    let nib = |c: u32, shift: u32| {
        ((c >> (16 + shift) & 15) << 8 | (c >> (8 + shift) & 15) << 4 | (c >> shift & 15)) as u16
    };
    let mut out = Vec::with_capacity(1024);
    for shift in [4, 0] {
        for i in 0..256 {
            out.extend(nib(codes.get(i).copied().unwrap_or(0), shift).to_be_bytes());
        }
    }
    out
}

/// Fichier IFF ILBM d'une frame : `BMHD` (masque `mskHasMask`, sans
/// compression), `CMAP` (2^planes entrées RVB 8 bits), `CAMG` (`$8000` en
/// haute résolution) et `BODY` (= [`encode_frame`]).
///
/// `rgb` : couleurs `$RRGGBB` de la palette.
///
/// # Erreurs
/// Celles d'[`encode_frame`].
pub fn ilbm(
    frame: &Frame,
    planes: u32,
    t: Transparency,
    rgb: &[u32],
    hires: bool,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let body = encode_frame(frame, planes, t)?;
    let mut bmhd = Vec::with_capacity(20);
    bmhd.extend((size.width as u16).to_be_bytes());
    bmhd.extend((size.height as u16).to_be_bytes());
    bmhd.extend([0, 0, 0, 0]); // x, y
    bmhd.extend([planes as u8, 1, 0, 0]); // nPlanes, masking, compression, pad
    bmhd.extend([0, 0]); // transparentColor
    bmhd.extend(if hires { [1, 2] } else { [1, 1] }); // xAspect, yAspect
    bmhd.extend((if hires { 640u16 } else { 320 }).to_be_bytes());
    bmhd.extend(256u16.to_be_bytes());
    let cmap: Vec<u8> = (0..1usize << planes)
        .flat_map(|i| {
            let c = rgb.get(i).copied().unwrap_or(0);
            [(c >> 16) as u8, (c >> 8) as u8, c as u8]
        })
        .collect();
    let camg = (if hires { 0x8000u32 } else { 0 }).to_be_bytes();
    let mut form = b"ILBM".to_vec();
    for (id, data) in [
        (b"BMHD", &bmhd[..]),
        (b"CMAP", &cmap[..]),
        (b"CAMG", &camg[..]),
        (b"BODY", &body[..]),
    ] {
        form.extend(id);
        form.extend((data.len() as u32).to_be_bytes());
        form.extend(data);
        if data.len() % 2 == 1 {
            form.push(0);
        }
    }
    let mut out = b"FORM".to_vec();
    out.extend((form.len() as u32).to_be_bytes());
    out.extend(form);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(16, 2), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 5);
        f.pixels.set(Point::new(1, 0), 2);
        for x in 2..16 {
            f.paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
        }
        f.paint(Point::new(15, 0), Ink::Color(7), Transparency::Mask);
        for x in 0..16 {
            f.paint(Point::new(x, 1), Ink::Erase, Transparency::Mask);
        }
        let b = encode_frame(&f, 3, Transparency::Mask).unwrap();
        // Ligne 0 : plan 0 = pixels 0 et 15 → 8001 ; plan 1 = pixels 1, 15 →
        // 4001 ; plan 2 = pixels 0, 15 → 8001 ; masque C001. Ligne 1 : vide.
        assert_eq!(
            b,
            vec![
                0x80, 0x01, 0x40, 0x01, 0x80, 0x01, 0xC0, 0x01, 0, 0, 0, 0, 0, 0, 0, 0
            ]
        );
        let d = decode_frame(&b, 16, 2, 3).unwrap();
        assert_eq!(&d[..3], &[Some(5), Some(2), None]);
        assert_eq!(d[15], Some(7));
        assert!(d[16..].iter().all(Option::is_none));
        assert!(encode_frame(&f, 2, Transparency::Mask).is_err()); // index 5 > 3
        assert_eq!(
            encode_palette_ocs(&[0xF00, 0x123], 3),
            vec![0x0F, 0x00, 0x01, 0x23, 0, 0]
        );
        let aga = encode_palette_aga_split(&[0x12_34_56]);
        assert_eq!(&aga[..2], &[0x01, 0x35]);
        assert_eq!(&aga[512..514], &[0x02, 0x46]);
        let iff = ilbm(&f, 3, Transparency::Mask, &[0xFF0000], false).unwrap();
        assert_eq!(&iff[..4], b"FORM");
        assert_eq!(&iff[8..16], b"ILBMBMHD");
        assert_eq!(iff[16 + 4 + 8], 3); // nPlanes
        assert_eq!(iff[16 + 4 + 9], 1); // mskHasMask
        assert_eq!(&iff[iff.len() - b.len()..], &b[..]);
        assert_eq!(
            u32::from_be_bytes(iff[4..8].try_into().unwrap()) as usize,
            iff.len() - 8
        );
    }
}
