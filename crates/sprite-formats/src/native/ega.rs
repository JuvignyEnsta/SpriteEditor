//! PC EGA : sprites masqués des modes 0Dh (320×200, 16 couleurs RGBI) et
//! 10h (640×350, 16 couleurs parmi 64), en quatre plans de bits.
//!
//! Référence : `[pc-ega]` dans `docs/hardware/verification.md` (*IBM
//! Enhanced Graphics Adapter*, Technical Reference, 1984 : plans, registres
//! Map Mask et Read Map Select, ordre des bits, palette) ; règles du
//! profil : `sprite_hardware::profiles::ega`.
//!
//! ## Mémoire écran
//!
//! Quatre plans (C0 à C3) à la même adresse `A000:0000`, `L` octets par
//! ligne et par plan (`L` = 40 en 0Dh, 80 en 10h), lignes consécutives (pas
//! d'entrelacement) : l'octet du pixel `(x, y)` est à `L × y + x / 8`, le
//! pixel de **gauche** dans le **bit 7**. La valeur d'un pixel est
//! `C3 C2 C1 C0` (plan 0 = bit de poids faible), un index des 16 registres
//! de palette. Écriture : le registre *Map Mask* (port `3C4h`, index 2)
//! choisit les plans écrits ; lecture : *Read Map Select* (`3CEh`, index 4)
//! choisit le plan lu (mode d'écriture 0, *Bit Mask* = FFh, laissés par le
//! BIOS).
//!
//! ## Frame (`.egs`)
//!
//! Lignes de haut en bas, `⌈largeur / 8⌉` octets d'écran par ligne ; pour
//! chacun **cinq octets** : masque (bit à 1 = pixel transparent), puis les
//! octets des plans 0, 1, 2 et 3 (bits à 0 sous le masque). Une largeur non
//! multiple de 8 est complétée à droite par des pixels transparents.
//! Affichage, plan par plan : `plan = (plan AND masque) OR donnée`.
//!
//! ## Palette (`.pal`, mode 10h)
//!
//! Seize octets : les valeurs des registres de palette 0 à 15 (`r g b R V
//! B`, 0 à 63), dans l'ordre attendu par `INT 10h`, `AX = 1002h` (qui lit
//! un dix-septième octet, la bordure, que le programme d'exemple ajoute).
//! Le mode 0Dh n'a pas de fichier de palette : palette du BIOS, index =
//! code RGBI.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};
use sprite_i18n::tr;

/// Octets par ligne et par plan du mode 0Dh.
pub const ROW_BYTES_0DH: usize = 40;
/// Octets par ligne et par plan du mode 10h.
pub const ROW_BYTES_10H: usize = 80;
/// Octets par octet d'écran dans une frame (masque + 4 plans).
pub const GROUP_BYTES: usize = 5;

/// Adresse (décalage dans `A000h`, la même pour les quatre plans) de
/// l'octet qui contient le pixel `x` (arrondi à l'octet) de la ligne `y`.
pub fn offset(row_bytes: usize, x: u32, y: u32) -> usize {
    row_bytes * y as usize + x as usize / 8
}

/// Longueur d'une frame de `width` × `height` pixels.
pub fn frame_len(width: u32, height: u32) -> usize {
    width.div_ceil(8) as usize * height as usize * GROUP_BYTES
}

/// Encode une frame (index 0 à 15).
///
/// # Erreurs
/// Index supérieur à 15 (`NotCompliant`).
pub fn encode_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let bytes = size.width.div_ceil(8);
    let mut out = Vec::with_capacity(frame_len(size.width, size.height));
    for y in 0..size.height {
        for b in 0..bytes {
            let mut group = [0u8; GROUP_BYTES];
            for k in 0..8 {
                let bit = 7 - k;
                let p = Point::new((8 * b + k) as i32, y as i32);
                if p.x >= size.width as i32 || !frame.is_opaque(p, t) {
                    group[0] |= 1 << bit;
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                if v > 15 {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: tr!("pixel ({}, {}) : index {v} > 15", p.x, p.y),
                    });
                }
                for (plane, byte) in group[1..].iter_mut().enumerate() {
                    *byte |= ((v >> plane & 1) as u8) << bit;
                }
            }
            out.extend(group);
        }
    }
    Ok(out)
}

/// Décode une frame : `None` = transparent, sinon l'index (0 à 15).
///
/// # Erreurs
/// Longueur différente de [`frame_len`], bit de plan sous le masque.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    if bytes.len() != frame_len(width, height) {
        return Err(FormatError::Corrupt(tr!("{} octets", bytes.len())));
    }
    let per_row = width.div_ceil(8) as usize * GROUP_BYTES;
    let mut out = Vec::with_capacity((width * height) as usize);
    for row in bytes.chunks_exact(per_row.max(1)).take(height as usize) {
        for x in 0..width as usize {
            let g = &row[GROUP_BYTES * (x / 8)..GROUP_BYTES * (x / 8 + 1)];
            let bit = 7 - (x % 8);
            let v = (0..4).fold(0u32, |v, p| v | u32::from(g[1 + p] >> bit & 1) << p);
            out.push(if g[0] >> bit & 1 == 1 {
                if v != 0 {
                    return Err(FormatError::Corrupt(tr!("donnée sous le masque")));
                }
                None
            } else {
                Some(v)
            });
        }
    }
    Ok(out)
}

/// Fichier `.pal` du mode 10h : les 16 registres de palette (entrées
/// absentes à 0).
///
/// # Erreurs
/// Plus de 16 entrées ou code supérieur à 63.
pub fn encode_palette(codes: &[HwColor]) -> Result<[u8; 16], FormatError> {
    let mut out = [0u8; 16];
    if codes.len() > 16 {
        return Err(FormatError::NotCompliant {
            count: codes.len() - 16,
            first: tr!("palette EGA : {} entrées (16 registres)", codes.len()),
        });
    }
    for (i, c) in codes.iter().enumerate() {
        out[i] = u8::try_from(c.0).ok().filter(|&v| v < 64).ok_or_else(|| {
            FormatError::NotCompliant {
                count: 1,
                first: tr!("palette EGA : entrée {i}, code {} > 63", c.0),
            }
        })?;
    }
    Ok(out)
}

/// Modèle de la routine sur une image des quatre plans : applique une
/// frame de `width_bytes` octets d'écran par ligne à partir de l'octet
/// `start` (`L × y + x / 8`), `row_bytes` octets par ligne. Décodeur
/// inverse des tests et de `sprite-verify`.
pub fn apply_masked(
    planes: &mut [Vec<u8>; 4],
    data: &[u8],
    width_bytes: usize,
    row_bytes: usize,
    start: usize,
) {
    if width_bytes == 0 {
        return;
    }
    for (r, row) in data.chunks_exact(GROUP_BYTES * width_bytes).enumerate() {
        for (i, g) in row.chunks_exact(GROUP_BYTES).enumerate() {
            let a = start + r * row_bytes + i;
            for (p, plane) in planes.iter_mut().enumerate() {
                if let Some(b) = plane.get_mut(a) {
                    *b = (*b & g[0]) | g[1 + p];
                }
            }
        }
    }
}

/// Valeur (0 à 15) du pixel `(x, y)` d'une image des quatre plans.
pub fn pixel_value(planes: &[Vec<u8>; 4], row_bytes: usize, x: u32, y: u32) -> u8 {
    let a = offset(row_bytes, x, y);
    let bit = 7 - (x % 8);
    planes.iter().enumerate().fold(0, |v, (p, plane)| {
        v | (plane.get(a).map_or(0, |b| b >> bit & 1)) << p
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    fn frame(w: u32, h: u32, px: &[Option<u32>]) -> Frame {
        let mut f = Frame::new(Size::new(w, h), 0).unwrap();
        for (i, p) in px.iter().enumerate() {
            let pt = Point::new((i as u32 % w) as i32, (i as u32 / w) as i32);
            f.paint(pt, p.map_or(Ink::Erase, Ink::Color), Transparency::Mask);
        }
        f
    }

    #[test]
    fn reference_vectors() {
        // 10 pixels : 1, transparent, 15, 0, 6, 9, 2, 12 | 5, transparent.
        let px = [
            Some(1),
            None,
            Some(15),
            Some(0),
            Some(6),
            Some(9),
            Some(2),
            Some(12),
            Some(5),
            None,
        ];
        let f = frame(10, 1, &px);
        let b = encode_frame(&f, Transparency::Mask).unwrap();
        // Masque 0100 0000 ; plan 0 (bit 0) : 1,_,15,0,6,9,2,12 → 1010 0100 ;
        // plan 1 : 0,_,1,0,1,0,1,0 → 0010 1010 ; plan 2 : 0,_,1,0,1,0,0,1 →
        // 0010 1001 ; plan 3 : 0,_,1,0,0,1,0,1 → 0010 0101. Second octet :
        // pixel 5 (0101) puis 7 pixels transparents.
        assert_eq!(
            b,
            vec![0x40, 0xA4, 0x2A, 0x29, 0x25, 0x7F, 0x80, 0x00, 0x80, 0x00]
        );
        assert_eq!(decode_frame(&b, 10, 1).unwrap(), px.to_vec());
        // Index hors palette, données sous le masque, longueur fausse.
        let bad = frame(1, 1, &[Some(16)]);
        assert!(encode_frame(&bad, Transparency::Mask).is_err());
        assert!(decode_frame(&[0x80, 0x80, 0, 0, 0], 1, 1).is_err());
        assert!(decode_frame(&[0x00; 4], 1, 1).is_err());
    }

    #[test]
    fn addresses() {
        assert_eq!(offset(ROW_BYTES_0DH, 0, 1), 40);
        assert_eq!(offset(ROW_BYTES_0DH, 319, 199), 199 * 40 + 39);
        assert_eq!(offset(ROW_BYTES_10H, 8, 2), 161);
        assert_eq!(offset(ROW_BYTES_10H, 639, 349), 349 * 80 + 79);
        assert_eq!(frame_len(10, 3), 2 * 3 * 5);
    }

    #[test]
    fn palette_file() {
        let codes: Vec<HwColor> = [0, 1, 2, 3, 4, 5, 0x14, 7, 0x38, 0x3F]
            .map(HwColor)
            .to_vec();
        assert_eq!(
            encode_palette(&codes).unwrap(),
            [0, 1, 2, 3, 4, 5, 0x14, 7, 0x38, 0x3F, 0, 0, 0, 0, 0, 0]
        );
        assert!(encode_palette(&[HwColor(64)]).is_err());
        assert!(encode_palette(&[HwColor(0); 17]).is_err());
    }

    #[test]
    fn masked_application() {
        // Fond de valeur 10 (plans 1 et 3) ; frame de 9×2 en (8, 1) du 0Dh.
        let mut planes = [
            vec![0x00; 8000],
            vec![0xFF; 8000],
            vec![0x00; 8000],
            vec![0xFF; 8000],
        ];
        let mut px = vec![Some(3); 18];
        px[1] = None;
        px[9] = Some(0);
        let f = frame(9, 2, &px);
        let data = encode_frame(&f, Transparency::Mask).unwrap();
        apply_masked(
            &mut planes,
            &data,
            2,
            ROW_BYTES_0DH,
            offset(ROW_BYTES_0DH, 8, 1),
        );
        assert_eq!(pixel_value(&planes, ROW_BYTES_0DH, 8, 1), 3);
        assert_eq!(pixel_value(&planes, ROW_BYTES_0DH, 9, 1), 10);
        assert_eq!(pixel_value(&planes, ROW_BYTES_0DH, 16, 1), 3);
        assert_eq!(pixel_value(&planes, ROW_BYTES_0DH, 17, 1), 10);
        assert_eq!(pixel_value(&planes, ROW_BYTES_0DH, 8, 2), 0);
        assert_eq!(pixel_value(&planes, ROW_BYTES_0DH, 7, 1), 10);
    }
}
