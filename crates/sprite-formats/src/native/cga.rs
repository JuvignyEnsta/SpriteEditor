//! PC CGA : sprites masqués du 160×100 en 16 couleurs (texte 80×25
//! modifié) et du 320×200 en 4 couleurs (modes BIOS 4 et 5).
//!
//! Référence : `[pc-cga]` dans `docs/hardware/verification.md` (registres
//! et mémoire : notes CGA de John Elliott ; 160×100 : programme
//! `cgax16demo`) ; règles du profil : `sprite_hardware::profiles::cga`.
//!
//! ## 160×100 (`.cgt`)
//!
//! Mémoire écran en `B800:0000`, 100 rangées de 80 cellules, 160 octets
//! par rangée ; cellule `c` de la rangée `y` : caractère `DEh` à
//! `160 × y + 2 × c`, **attribut** à `160 × y + 2 × c + 1`. Le pixel
//! `x = 2c` (gauche) est le quartet **haut** de l'attribut (couleur de
//! fond), le pixel `x = 2c + 1` (droite) le quartet **bas** (encre). Codes
//! RGBI `I R V B`.
//!
//! Frame : rangées de haut en bas, `⌈largeur / 2⌉` cellules par rangée ;
//! pour chaque cellule **deux octets** : masque puis attribut. Quartet du
//! masque `Fh` = pixel transparent (quartet d'attribut à 0), `0h` = pixel
//! opaque. Une largeur impaire est complétée à droite par un pixel
//! transparent. Affichage :
//! `attribut = (attribut AND masque) OR donnée`, à la cellule près.
//!
//! ## 320×200 (`.cgs` + `.pal`)
//!
//! Mémoire écran en `B800:0000`, 80 octets par ligne, **entrelacée** : la
//! ligne `y` commence à `2000h × (y AND 1) + 80 × (y >> 1)` (lignes paires
//! dans les 8 premiers kilo-octets, impaires à partir de `2000h`). Quatre
//! pixels par octet, **2 bits par pixel, pixel de gauche dans les bits
//! 7–6** ; la valeur est l'index de palette (0 = fond).
//!
//! Frame : lignes de haut en bas, `⌈largeur / 4⌉` octets d'écran par ligne ;
//! pour chacun **deux octets** : masque puis donnée. Bits du masque `11` =
//! pixel transparent (donnée `00`), `00` = pixel opaque ; largeur complétée
//! à droite par des pixels transparents. Affichage :
//! `écran = (écran AND masque) OR donnée`, à l'octet près (4 pixels).
//!
//! Fichier `.pal` (2 octets) : mode BIOS à demander (`INT 10h`, `AX = 0004h`
//! ou `0005h`) puis valeur du registre de sélection de couleur `3D9h`
//! (bits 0–3 fond, bit 4 intensité, bit 5 palette).

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};
use sprite_hardware::profiles::cga::Mode4Palette;
use sprite_i18n::tr;

/// Octets par rangée de la mémoire écran du 160×100 (80 cellules).
pub const TEXT_ROW_BYTES: usize = 160;
/// Octets par ligne du 320×200.
pub const MODE4_ROW_BYTES: usize = 80;
/// Décalage de la banque des lignes impaires du 320×200.
pub const MODE4_ODD_BANK: usize = 0x2000;

/// Adresse (décalage dans `B800h`) de l'**attribut** de la cellule qui
/// contient le pixel `x` (arrondi à la cellule) de la rangée `y` du
/// 160×100.
pub fn text_attr_offset(x: u32, y: u32) -> usize {
    y as usize * TEXT_ROW_BYTES + (x as usize / 2) * 2 + 1
}

/// Adresse (décalage dans `B800h`) de l'octet qui contient le pixel `x`
/// (arrondi à l'octet) de la ligne `y` du 320×200.
pub fn mode4_offset(x: u32, y: u32) -> usize {
    MODE4_ODD_BANK * (y as usize & 1) + MODE4_ROW_BYTES * (y as usize >> 1) + x as usize / 4
}

fn pixel(
    frame: &Frame,
    p: Point,
    t: Transparency,
    max: u32,
    label: &str,
) -> Result<Option<u32>, FormatError> {
    if p.x >= frame.size().width as i32 || !frame.is_opaque(p, t) {
        return Ok(None);
    }
    let v = frame.pixels.get(p).unwrap_or(0);
    if v > max {
        return Err(FormatError::NotCompliant {
            count: 1,
            first: tr!("pixel ({}, {}) : {label} {v} > {max}", p.x, p.y),
        });
    }
    Ok(Some(v))
}

/// Encode une frame du 160×100. `codes` donne le code RGBI de chaque index
/// (palette imposée : identité).
///
/// # Erreurs
/// Index sans couleur ou code supérieur à 15.
pub fn encode_text_frame(
    frame: &Frame,
    t: Transparency,
    codes: &[HwColor],
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let cells = size.width.div_ceil(2);
    let mut out = Vec::with_capacity((cells * size.height * 2) as usize);
    for y in 0..size.height {
        for c in 0..cells {
            let (mut mask, mut attr) = (0u8, 0u8);
            for (half, shift) in [(0, 4), (1, 0)] {
                let p = Point::new((2 * c + half) as i32, y as i32);
                match pixel(frame, p, t, u32::MAX, "index")? {
                    None => mask |= 0x0F << shift,
                    Some(i) => {
                        let code = codes
                            .get(i as usize)
                            .map(|c| c.0)
                            .filter(|&c| c <= 15)
                            .ok_or_else(|| FormatError::NotCompliant {
                                count: 1,
                                first: tr!(
                                    "pixel ({}, {}) : index {i} sans couleur RGBI",
                                    p.x,
                                    p.y
                                ),
                            })?;
                        attr |= (code as u8) << shift;
                    }
                }
            }
            out.extend([mask, attr]);
        }
    }
    Ok(out)
}

/// Encode une frame du 320×200 (index 0 à 3).
///
/// # Erreurs
/// Index supérieur à 3.
pub fn encode_mode4_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let bytes = size.width.div_ceil(4);
    let mut out = Vec::with_capacity((bytes * size.height * 2) as usize);
    for y in 0..size.height {
        for b in 0..bytes {
            let (mut mask, mut data) = (0u8, 0u8);
            for k in 0..4 {
                let shift = 6 - 2 * k;
                match pixel(
                    frame,
                    Point::new((4 * b + k) as i32, y as i32),
                    t,
                    3,
                    "index",
                )? {
                    None => mask |= 3 << shift,
                    Some(v) => data |= (v as u8) << shift,
                }
            }
            out.extend([mask, data]);
        }
    }
    Ok(out)
}

/// Fichier `.pal` du 320×200 : mode BIOS puis valeur de `3D9h`.
///
/// # Erreurs
/// Palette qui n'est pas « fond + un des six jeux ».
pub fn encode_mode4_palette(codes: &[HwColor]) -> Result<[u8; 2], FormatError> {
    let p = Mode4Palette::from_codes(codes).ok_or_else(|| FormatError::NotCompliant {
        count: 1,
        first: tr!(
            "palette CGA 320×200 : le fond puis l'un des six jeux de couleurs fixes sont attendus"
        ),
    })?;
    Ok([p.bios_mode(), p.color_select()])
}

/// Applique des paires (masque, donnée) à une mémoire écran :
/// `écran = (écran AND masque) OR donnée`. `per_row` paires par ligne,
/// adresse de la ligne `r` donnée par `row_addr(r)` et pas de `step`
/// octets entre deux paires (1 en 320×200, 2 en 160×100). Modèle de
/// l'écran (décodeur inverse) des tests et de `sprite-verify`.
pub fn apply_masked(
    screen: &mut [u8],
    data: &[u8],
    per_row: usize,
    step: usize,
    row_addr: impl Fn(usize) -> usize,
) {
    if per_row == 0 {
        return;
    }
    for (r, row) in data.chunks_exact(2 * per_row).enumerate() {
        let base = row_addr(r);
        for (i, pair) in row.chunks_exact(2).enumerate() {
            if let Some(b) = screen.get_mut(base + i * step) {
                *b = (*b & pair[0]) | pair[1];
            }
        }
    }
}

/// Décode une frame du 320×200 : `None` = transparent, sinon l'index ;
/// `largeur × hauteur` valeurs.
///
/// # Erreurs
/// Longueur différente de `2 × ⌈largeur / 4⌉ × hauteur`, masque partiel.
pub fn decode_mode4_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    let per_row = width.div_ceil(4) as usize;
    if bytes.len() != 2 * per_row * height as usize {
        return Err(FormatError::Corrupt(tr!("{} octets", bytes.len())));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for row in bytes.chunks_exact(2 * per_row) {
        for x in 0..width as usize {
            let (m, d) = (row[2 * (x / 4)], row[2 * (x / 4) + 1]);
            let shift = 6 - 2 * (x % 4);
            out.push(match (m >> shift & 3, d >> shift & 3) {
                (3, 0) => None,
                (0, v) => Some(u32::from(v)),
                _ => return Err(FormatError::Corrupt(tr!("masque partiel"))),
            });
        }
    }
    Ok(out)
}

/// Décode une frame du 160×100 : `None` = transparent, sinon le code RGBI.
///
/// # Erreurs
/// Longueur différente de `2 × ⌈largeur / 2⌉ × hauteur`, masque partiel.
pub fn decode_text_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    let per_row = width.div_ceil(2) as usize;
    if bytes.len() != 2 * per_row * height as usize {
        return Err(FormatError::Corrupt(tr!("{} octets", bytes.len())));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for row in bytes.chunks_exact(2 * per_row) {
        for x in 0..width as usize {
            let (m, a) = (row[2 * (x / 2)], row[2 * (x / 2) + 1]);
            let shift = if x % 2 == 0 { 4 } else { 0 };
            out.push(match (m >> shift & 15, a >> shift & 15) {
                (15, 0) => None,
                (0, v) => Some(u32::from(v)),
                _ => return Err(FormatError::Corrupt(tr!("masque partiel"))),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    fn frame(w: u32, h: u32, px: &[Option<u32>]) -> Frame {
        let mut f = Frame::new(Size::new(w, h), 0).unwrap();
        for (i, v) in px.iter().enumerate() {
            let p = Point::new((i as u32 % w) as i32, (i as u32 / w) as i32);
            let ink = v.map_or(Ink::Erase, Ink::Color);
            f.paint(p, ink, Transparency::Mask);
        }
        f
    }

    #[test]
    fn mode4_reference_vectors() {
        // 5 pixels : 1, transparent, 3, 0 | 2 (+ 3 pixels de bourrage).
        let f = frame(5, 1, &[Some(1), None, Some(3), Some(0), Some(2)]);
        let b = encode_mode4_frame(&f, Transparency::Mask).unwrap();
        // Octet 1 : masque 00 11 00 00 = 30h, donnée 01 00 11 00 = 4Ch.
        // Octet 2 : masque 00 11 11 11 = 3Fh, donnée 10 00 00 00 = 80h.
        assert_eq!(b, vec![0x30, 0x4C, 0x3F, 0x80]);
        assert_eq!(
            decode_mode4_frame(&b, 5, 1).unwrap(),
            vec![Some(1), None, Some(3), Some(0), Some(2)]
        );
        let bad = frame(1, 1, &[Some(4)]);
        assert!(encode_mode4_frame(&bad, Transparency::Mask).is_err());
        assert!(decode_mode4_frame(&[0x40, 0x00], 1, 1).is_err());
        assert!(decode_mode4_frame(&[0x00], 1, 1).is_err());
    }

    #[test]
    fn text_reference_vectors() {
        let codes: Vec<HwColor> = (0..16).map(HwColor).collect();
        // Cellule 1 : 12 | 6 ; cellule 2 : transparent | 15 ; cellule 3 : 9 | bourrage.
        let f = frame(5, 1, &[Some(12), Some(6), None, Some(15), Some(9)]);
        let b = encode_text_frame(&f, Transparency::Mask, &codes).unwrap();
        assert_eq!(b, vec![0x00, 0xC6, 0xF0, 0x0F, 0x0F, 0x90]);
        assert_eq!(
            decode_text_frame(&b, 5, 1).unwrap(),
            vec![Some(12), Some(6), None, Some(15), Some(9)]
        );
        // Index sans couleur RGBI.
        let f = frame(1, 1, &[Some(3)]);
        assert!(encode_text_frame(&f, Transparency::Mask, &codes[..2]).is_err());
    }

    #[test]
    fn interleaved_addresses() {
        assert_eq!(mode4_offset(0, 0), 0);
        assert_eq!(mode4_offset(0, 1), 0x2000);
        assert_eq!(mode4_offset(4, 2), 81);
        assert_eq!(mode4_offset(319, 199), 0x2000 + 80 * 99 + 79);
        assert_eq!(text_attr_offset(0, 0), 1);
        assert_eq!(text_attr_offset(3, 1), 160 + 3);
        assert_eq!(text_attr_offset(159, 99), 99 * 160 + 159);
    }

    #[test]
    fn palette_file() {
        let codes = |c: [u32; 4]| c.map(HwColor).to_vec();
        assert_eq!(
            encode_mode4_palette(&codes([1, 2, 4, 6])).unwrap(),
            [4, 0x01]
        );
        assert_eq!(
            encode_mode4_palette(&codes([0, 11, 13, 15])).unwrap(),
            [4, 0x30]
        );
        assert_eq!(
            encode_mode4_palette(&codes([14, 11, 12, 15])).unwrap(),
            [5, 0x1E]
        );
        assert!(encode_mode4_palette(&codes([0, 3, 5, 6])).is_err());
    }

    #[test]
    fn masked_application() {
        let mut screen = vec![0xFFu8; 0x4000];
        // Sprite de 4×2 pixels en (0, 1) : lignes 1 (banque impaire) et 2.
        let data = [0x0F, 0x50, 0x00, 0x00];
        apply_masked(&mut screen, &data, 1, 1, |r| mode4_offset(0, 1 + r as u32));
        assert_eq!(screen[0x2000], 0x5F);
        assert_eq!(screen[80], 0x00);
        assert_eq!(screen[0], 0xFF);
    }
}
