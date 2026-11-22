//! Amiga OCS/ECS : structure de sprite DMA en mémoire Chip.
//!
//! Référence : `[amiga-hrm]` dans `docs/hardware/verification.md`.
//!
//! Mots de 16 bits **gros-boutistes** :
//!
//! 1. `SPRxPOS` = `VSTART[7:0] << 8 | HSTART[8:1]` ;
//! 2. `SPRxCTL` = `VSTOP[7:0] << 8 | VSTART[8] << 2 | VSTOP[8] << 1 |
//!    HSTART[0]` (bit 7 ATTACH à 0), avec `VSTOP = VSTART + hauteur` ;
//! 3. pour chaque ligne : `SPRxDATA` (bit de poids faible de la couleur) puis
//!    `SPRxDATB` (bit de poids fort), bit 15 = pixel de gauche ;
//! 4. deux mots nuls de fin.
//!
//! Position exportée par défaut : `VSTART = $2C`, `HSTART = $80` (coin
//! supérieur gauche d'une fenêtre d'affichage standard `DIWSTRT = $2C81`).
//! Une routine qui déplace le sprite réécrit simplement les deux premiers
//! mots.

use crate::error::FormatError;
use sprite_core::{Frame, Point};

/// VSTART par défaut (première ligne visible d'un affichage standard).
pub const DEFAULT_VSTART: u16 = 0x2C;
/// HSTART par défaut (bord gauche d'un affichage standard).
pub const DEFAULT_HSTART: u16 = 0x80;

/// Mots de contrôle pour une position et une hauteur.
pub fn control_words(hstart: u16, vstart: u16, height: u16) -> (u16, u16) {
    let vstop = vstart + height;
    let pos = (vstart & 0xFF) << 8 | (hstart >> 1) & 0xFF;
    let ctl =
        (vstop & 0xFF) << 8 | ((vstart >> 8) & 1) << 2 | ((vstop >> 8) & 1) << 1 | (hstart & 1);
    (pos, ctl)
}

/// Encode une frame (16 pixels de large) en structure de sprite complète.
///
/// # Erreurs
/// Largeur ≠ 16, index > 3.
pub fn encode_sprite(frame: &Frame, hstart: u16, vstart: u16) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if size.width != 16 {
        return Err(FormatError::Unsupported(
            "un sprite Amiga mesure 16 pixels de large".into(),
        ));
    }
    let (pos, ctl) = control_words(hstart, vstart, size.height as u16);
    let mut words = vec![pos, ctl];
    for y in 0..size.height as i32 {
        let (mut a, mut b) = (0u16, 0u16);
        for x in 0..16 {
            let v = frame.pixels.get(Point::new(x, y)).unwrap_or(0);
            if v > 3 {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!("pixel ({x}, {y}) : index {v} > 3"),
                });
            }
            let bit = 0x8000u16 >> x;
            if v & 1 != 0 {
                a |= bit;
            }
            if v & 2 != 0 {
                b |= bit;
            }
        }
        words.push(a);
        words.push(b);
    }
    words.extend([0, 0]);
    Ok(words.iter().flat_map(|w| w.to_be_bytes()).collect())
}

/// Encode une frame 4 bits par pixel en paire de sprites attachés :
/// `(structure du sprite pair, structure du sprite impair)`. Le sprite pair
/// porte les bits 0–1 de la couleur, l'impair les bits 2–3 et le bit
/// ATTACH (bit 7 de `SPRxCTL`). Les deux sont à la même position.
///
/// # Erreurs
/// Largeur ≠ 16, index > 15.
pub fn encode_attached(
    frame: &Frame,
    hstart: u16,
    vstart: u16,
) -> Result<(Vec<u8>, Vec<u8>), FormatError> {
    let mut low = frame.clone();
    let mut high = frame.clone();
    for (i, &v) in frame.pixels.data().iter().enumerate() {
        if v > 15 {
            return Err(FormatError::NotCompliant {
                count: 1,
                first: format!("pixel {} : index {v} > 15", i),
            });
        }
        low.pixels.data_mut()[i] = v & 3;
        high.pixels.data_mut()[i] = v >> 2;
    }
    let even = encode_sprite(&low, hstart, vstart)?;
    let mut odd = encode_sprite(&high, hstart, vstart)?;
    // ATTACH : bit 7 du mot SPRxCTL (octet de poids faible du 2ᵉ mot).
    odd[3] |= 0x80;
    Ok((even, odd))
}

/// Décode une paire attachée en index 0–15.
///
/// # Erreurs
/// Structures incohérentes ou bit ATTACH absent.
pub fn decode_attached(even: &[u8], odd: &[u8]) -> Result<Vec<u32>, FormatError> {
    if odd.get(3).is_none_or(|b| b & 0x80 == 0) {
        return Err(FormatError::Corrupt(
            "bit ATTACH absent du sprite impair".into(),
        ));
    }
    let mut odd_clean = odd.to_vec();
    odd_clean[3] &= 0x7F;
    let (_, lo) = decode_sprite(even)?;
    let (_, hi) = decode_sprite(&odd_clean)?;
    Ok(lo.iter().zip(&hi).map(|(l, h)| l | h << 2).collect())
}

/// Décode une structure de sprite : `(hauteur, index par pixel)`.
///
/// # Erreurs
/// Structure tronquée ou incohérente.
pub fn decode_sprite(bytes: &[u8]) -> Result<(u16, Vec<u32>), FormatError> {
    let words: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    if words.len() < 4 {
        return Err(FormatError::Corrupt(
            "structure de sprite trop courte".into(),
        ));
    }
    let vstart = (words[0] >> 8) | ((words[1] >> 2) & 1) << 8;
    let vstop = (words[1] >> 8) | ((words[1] >> 1) & 1) << 8;
    let height = vstop.wrapping_sub(vstart);
    let needed = 2 + 2 * height as usize + 2;
    if words.len() != needed {
        return Err(FormatError::Corrupt(format!(
            "{} mots au lieu de {needed}",
            words.len()
        )));
    }
    let mut out = Vec::with_capacity(16 * height as usize);
    for y in 0..height as usize {
        let (a, b) = (words[2 + 2 * y], words[3 + 2 * y]);
        for x in 0..16 {
            let bit = 0x8000u16 >> x;
            out.push(u32::from(a & bit != 0) | u32::from(b & bit != 0) << 1);
        }
    }
    Ok((height, out))
}

/// Mots de contrôle AGA : `hstart35` en unités de 35 ns (11 bits ; 4 par
/// pixel basse résolution, `$200` = bord gauche de la fenêtre standard),
/// `vstart` sur 10 bits, `vstop = vstart + hauteur`.
///
/// `SPRxPOS` = `SV7–SV0 << 8 | SH10–SH3` ; `SPRxCTL` = `EV7–EV0 << 8 | ATT
/// (0) | SV9 << 6 | EV9 << 5 | SH1 << 4 | SH0 << 3 | SV8 << 2 | EV8 << 1 |
/// SH2`.
pub fn aga_control_words(hstart35: u16, vstart: u16, height: u16) -> (u16, u16) {
    let vstop = vstart + height;
    let pos = (vstart & 0xFF) << 8 | (hstart35 >> 3) & 0xFF;
    let ctl = (vstop & 0xFF) << 8
        | ((vstart >> 9) & 1) << 6
        | ((vstop >> 9) & 1) << 5
        | ((hstart35 >> 1) & 1) << 4
        | (hstart35 & 1) << 3
        | ((vstart >> 8) & 1) << 2
        | ((vstop >> 8) & 1) << 1
        | ((hstart35 >> 2) & 1);
    (pos, ctl)
}

/// Position AGA par défaut (`$200` en unités de 35 ns, ligne `$2C`).
pub const AGA_DEFAULT_HSTART35: u16 = DEFAULT_HSTART * 4;

/// Encode une frame en structure de sprite AGA de `width` pixels (16, 32
/// ou 64), 2 bits par pixel.
///
/// Unité de lecture DMA : `u = width / 8` octets. Ligne de contrôle :
/// `SPRxPOS` au début de la première unité, `SPRxCTL` au début de la
/// seconde, autres mots à 0 ; puis par ligne une unité `SPRxDATA` (bit 0
/// de la couleur) et une unité `SPRxDATB` (bit 1), bit de poids fort du
/// premier octet = pixel de gauche ; fin par deux unités nulles. La
/// structure doit être placée en mémoire Chip alignée sur `u` octets.
///
/// # Erreurs
/// Largeur différente de `width`, `width` invalide, index > 3.
pub fn encode_sprite_aga(
    frame: &Frame,
    width: u32,
    hstart35: u16,
    vstart: u16,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !matches!(width, 16 | 32 | 64) || size.width != width {
        return Err(FormatError::Unsupported(format!(
            "sprite AGA de {} pixels de large (16, 32 ou 64 attendus, largeur du mode {width})",
            size.width
        )));
    }
    let unit = (width / 8) as usize;
    let (pos, ctl) = aga_control_words(hstart35, vstart, size.height as u16);
    let mut out = vec![0u8; 2 * unit];
    out[0..2].copy_from_slice(&pos.to_be_bytes());
    out[unit..unit + 2].copy_from_slice(&ctl.to_be_bytes());
    for y in 0..size.height as i32 {
        let (mut a, mut b) = (vec![0u8; unit], vec![0u8; unit]);
        for x in 0..width as i32 {
            let v = frame.pixels.get(Point::new(x, y)).unwrap_or(0);
            if v > 3 {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!("pixel ({x}, {y}) : index {v} > 3"),
                });
            }
            let (byte, bit) = ((x / 8) as usize, 0x80u8 >> (x % 8));
            if v & 1 != 0 {
                a[byte] |= bit;
            }
            if v & 2 != 0 {
                b[byte] |= bit;
            }
        }
        out.extend(a);
        out.extend(b);
    }
    out.extend(vec![0u8; 2 * unit]);
    Ok(out)
}

/// Paire attachée AGA : `(sprite pair, sprite impair)` ; le sprite impair
/// porte les bits 2–3 et le bit ATTACH (bit 7 de `SPRxCTL`).
///
/// # Erreurs
/// Comme [`encode_sprite_aga`], index > 15.
pub fn encode_attached_aga(
    frame: &Frame,
    width: u32,
    hstart35: u16,
    vstart: u16,
) -> Result<(Vec<u8>, Vec<u8>), FormatError> {
    let mut low = frame.clone();
    let mut high = frame.clone();
    for (i, &v) in frame.pixels.data().iter().enumerate() {
        if v > 15 {
            return Err(FormatError::NotCompliant {
                count: 1,
                first: format!("pixel {i} : index {v} > 15"),
            });
        }
        low.pixels.data_mut()[i] = v & 3;
        high.pixels.data_mut()[i] = v >> 2;
    }
    let even = encode_sprite_aga(&low, width, hstart35, vstart)?;
    let mut odd = encode_sprite_aga(&high, width, hstart35, vstart)?;
    odd[(width / 8) as usize + 1] |= 0x80;
    Ok((even, odd))
}

/// Décode une structure AGA : `(hauteur, index par pixel)`.
///
/// # Erreurs
/// Longueur incohérente.
pub fn decode_sprite_aga(bytes: &[u8], width: u32) -> Result<(u16, Vec<u32>), FormatError> {
    let unit = (width / 8) as usize;
    if unit == 0 || bytes.len() < 4 * unit || !bytes.len().is_multiple_of(2 * unit) {
        return Err(FormatError::Corrupt(format!(
            "structure AGA de {} octets",
            bytes.len()
        )));
    }
    let h = bytes.len() / (2 * unit) - 2;
    let mut out = Vec::with_capacity(h * width as usize);
    for y in 0..h {
        let a = &bytes[(1 + y) * 2 * unit..][..unit];
        let b = &bytes[(1 + y) * 2 * unit + unit..][..unit];
        for x in 0..width as usize {
            let bit = 0x80u8 >> (x % 8);
            out.push(u32::from(a[x / 8] & bit != 0) | u32::from(b[x / 8] & bit != 0) << 1);
        }
    }
    Ok((h as u16, out))
}

/// Palette AGA : pour chaque entrée, le mot des 4 bits forts
/// (`R7–4 G7–4 B7–4`, écrit avec `BPLCON3.LOCT = 0`) puis celui des 4 bits
/// faibles (`R3–0 G3–0 B3–0`, écrit avec `LOCT = 1`), gros-boutistes.
pub fn encode_palette_aga(codes: &[u32]) -> Vec<u8> {
    codes
        .iter()
        .flat_map(|&c| {
            let (r, g, b) = (c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF);
            let hi = ((r >> 4) << 8 | (g >> 4) << 4 | (b >> 4)) as u16;
            let lo = ((r & 15) << 8 | (g & 15) << 4 | (b & 15)) as u16;
            [hi.to_be_bytes(), lo.to_be_bytes()].concat()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Raster, Size};

    #[test]
    fn aga_reference_vectors() {
        // Contrôle : HSTART35 = $205 (x lores 129, quart 1), VSTART = $12C (ligne 300),
        // hauteur 2 → VSTOP $12E.
        let (pos, ctl) = aga_control_words(0x205, 0x12C, 2);
        assert_eq!(pos, 0x2C40);
        // EV7-0 = $2E, SV8 = 1 (bit 2), EV8 = 1 (bit 1), SH2 = 1 (bit 0), SH0 = 1 (bit 3).
        assert_eq!(ctl, 0x2E00 | 1 << 3 | 1 << 2 | 1 << 1 | 1);
        // Structure 32 pixels, 1 ligne : pixel 0 = 1, pixel 31 = 2, pixel 8 = 3.
        let mut f = Frame::new(sprite_core::Size::new(32, 1), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 1);
        f.pixels.set(Point::new(31, 0), 2);
        f.pixels.set(Point::new(8, 0), 3);
        let b = encode_sprite_aga(&f, 32, AGA_DEFAULT_HSTART35, DEFAULT_VSTART).unwrap();
        assert_eq!(
            b,
            vec![
                0x2C, 0x40, 0, 0, 0x2D, 0x00, 0, 0, // POS, CTL (unités de 4 octets)
                0x80, 0x80, 0x00, 0x00, // DATA : pixels 0 et 8
                0x00, 0x80, 0x00, 0x01, // DATB : pixels 8 et 31
                0, 0, 0, 0, 0, 0, 0, 0, // fin
            ]
        );
        assert_eq!(decode_sprite_aga(&b, 32).unwrap().1[31], 2);
        let (_, odd) = encode_attached_aga(&f, 32, AGA_DEFAULT_HSTART35, DEFAULT_VSTART).unwrap();
        assert_eq!(odd[5], 0x80); // ATTACH dans le mot CTL (2ᵉ unité)
        assert!(encode_sprite_aga(&f, 64, 0, 0).is_err());
        assert_eq!(
            encode_palette_aga(&[0x123456]),
            vec![0x01, 0x35, 0x02, 0x46]
        );
    }

    #[test]
    fn reference_vector() {
        let mut f = Frame::new(Size::new(16, 2), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 1); // DATA bit 15
        f.pixels.set(Point::new(1, 0), 2); // DATB bit 14
        f.pixels.set(Point::new(15, 1), 3); // les deux, bit 0
        let b = encode_sprite(&f, DEFAULT_HSTART, DEFAULT_VSTART).unwrap();
        assert_eq!(
            b,
            vec![
                0x2C, 0x40, // POS : VSTART $2C, HSTART $80 >> 1
                0x2E, 0x00, // CTL : VSTOP $2E
                0x80, 0x00, 0x40, 0x00, // ligne 0
                0x00, 0x01, 0x00, 0x01, // ligne 1
                0x00, 0x00, 0x00, 0x00, // fin
            ]
        );
        assert_eq!(decode_sprite(&b).unwrap(), (2, f.pixels.data().to_vec()));
    }

    #[test]
    fn attached_pair_reference_vector() {
        let mut f = Frame::new(Size::new(16, 1), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 0b1101); // impair B=1 A=1 ; pair B=0 A=1
        f.pixels.set(Point::new(15, 0), 0b0110); // impair A=1 ; pair B=1
        let (even, odd) = encode_attached(&f, DEFAULT_HSTART, DEFAULT_VSTART).unwrap();
        assert_eq!(&even[4..8], &[0x80, 0x00, 0x00, 0x01]);
        assert_eq!(&odd[4..8], &[0x80, 0x01, 0x80, 0x00]);
        assert_eq!(odd[3], 0x80); // ATTACH
        assert_eq!(even[3], 0x00);
        assert_eq!(
            decode_attached(&even, &odd).unwrap(),
            f.pixels.data().to_vec()
        );
        assert!(decode_attached(&even, &even).is_err());
    }

    #[test]
    fn ninth_bits_of_positions() {
        // VSTART 255, hauteur 2 → VSTOP 257 (bit 8) ; HSTART impair.
        let (pos, ctl) = control_words(0x101, 255, 2);
        assert_eq!(pos, 0xFF80);
        assert_eq!(ctl, 0x0100 | 0b011);
    }

    #[test]
    fn roundtrip_random() {
        for seed in 0..20u32 {
            let px = Raster::from_fn(Size::new(16, 7), |p| {
                (seed.wrapping_mul(31) ^ (p.x * 7 + p.y * 13) as u32) % 4
            })
            .unwrap();
            let f = Frame::from_parts(px.clone(), None).unwrap();
            let b = encode_sprite(&f, 0x90, 0x40).unwrap();
            assert_eq!(decode_sprite(&b).unwrap().1, px.data().to_vec());
        }
    }
}
