//! Sinclair QL, MODE 4 et MODE 8 : sprites logiciels masqués (`ql-linear`).
//!
//! Référence : `[ql-screen]` dans `docs/hardware/verification.md` (QL
//! Technical Guide, code de sQLux `emulatorUpdatePixelBufferQL`).
//!
//! - **Données** : pour chaque frame, lignes de haut en bas ; pour chaque
//!   mot de 16 bits de la ligne (8 points en MODE 4, 4 en MODE 8), un **mot
//!   de masque** puis un **mot de données**, chacun écrit comme en mémoire
//!   (octet pair puis octet impair, soit gros-boutiste). Masque : bits à 1 =
//!   l'écran est conservé ; données d'un point transparent = 0. Affichage :
//!   `écran = (écran AND masque) OR données`, mot par mot.
//! - **MODE 4** : point `i` (0 = gauche) = bit `7 − i` des deux octets ;
//!   octet pair = vert, octet impair = rouge (noir 00, rouge 01, vert 10,
//!   blanc 11 en (vert, rouge)).
//! - **MODE 8** : point `k` (0–3) = paire de bits `(7 − 2k, 6 − 2k)` ;
//!   octet pair = (vert, clignotement), octet impair = (rouge, bleu) ;
//!   couleur `G × 4 + R × 2 + B`. Le bit de clignotement des points opaques
//!   est écrit à 0.
//! - Les points sont des index de palette ; `codes` donne la couleur QL de
//!   chaque index (`sprite_hardware::profiles::ql::PALETTE`).

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};
use sprite_i18n::tr;

/// Bits (octet pair, octet impair) d'une couleur QL `code` au point `i`
/// d'un mot, et masque des bits de ce point.
fn point_bits(mode8: bool, code: u32, i: u32) -> (u8, u8, u8) {
    if mode8 {
        let hi = 7 - 2 * i;
        let even = ((code >> 2 & 1) as u8) << hi;
        let odd = ((code >> 1 & 1) as u8) << hi | ((code & 1) as u8) << (hi - 1);
        (even, odd, 0b11 << (hi - 1))
    } else {
        let b = 7 - i;
        (
            ((code >> 2 & 1) as u8) << b,
            ((code >> 1 & 1) as u8) << b,
            1 << b,
        )
    }
}

/// Encode une frame : couples (masque, données) de mots de 16 bits.
///
/// # Erreurs
/// Largeur non multiple de 8 (MODE 4) ou de 4 (MODE 8), index sans couleur
/// dans `codes`, couleur hors du mode (MODE 4 : noir, rouge, vert, blanc).
pub fn encode_frame(
    frame: &Frame,
    mode8: bool,
    codes: &[HwColor],
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let per = if mode8 { 4 } else { 8 };
    if !size.width.is_multiple_of(per) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} non multiple de {per}",
            size.width
        )));
    }
    let bad = |p: Point, why: String| FormatError::NotCompliant {
        count: 1,
        first: tr!("point ({}, {}) : {why}", p.x, p.y),
    };
    let mut out = Vec::with_capacity((size.width / per * size.height * 4) as usize);
    for y in 0..size.height as i32 {
        for wx in 0..(size.width / per) as i32 {
            let (mut me, mut mo, mut de, mut dd) = (0u8, 0u8, 0u8, 0u8);
            for i in 0..per {
                let p = Point::new(wx * per as i32 + i as i32, y);
                if !frame.is_opaque(p, t) {
                    let (_, _, m) = point_bits(mode8, 0, i);
                    me |= m;
                    mo |= m;
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                let code = codes
                    .get(v as usize)
                    .ok_or_else(|| bad(p, tr!("index {v} sans couleur")))?
                    .0;
                if code > 7 || (!mode8 && ![0, 2, 4, 7].contains(&code)) {
                    return Err(bad(p, tr!("couleur {code} hors du mode")));
                }
                let (e, o, _) = point_bits(mode8, code, i);
                de |= e;
                dd |= o;
            }
            out.extend([me, mo, de, dd]);
        }
    }
    Ok(out)
}

/// Décodeur inverse d'[`encode_frame`] : `None` = transparent, sinon couleur
/// QL (`G × 4 + R × 2 + B`).
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    mode8: bool,
) -> Result<Vec<Option<u32>>, FormatError> {
    let per = if mode8 { 4 } else { 8 };
    let expected = (width / per * height * 4) as usize;
    if !width.is_multiple_of(per) || bytes.len() != expected {
        return Err(FormatError::Corrupt(tr!(
            "{} octets au lieu de {expected}",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for w in bytes.chunks_exact(4) {
        let (me, de, dd) = (w[0], w[2], w[3]);
        for i in 0..per {
            out.push(if mode8 {
                let hi = 7 - 2 * i;
                (me >> (hi - 1) & 3 != 3).then(|| {
                    u32::from(de >> hi & 1) << 2
                        | u32::from(dd >> hi & 1) << 1
                        | u32::from(dd >> (hi - 1) & 1)
                })
            } else {
                let b = 7 - i;
                (me >> b & 1 == 0).then(|| {
                    let (g, r) = (u32::from(de >> b & 1), u32::from(dd >> b & 1));
                    // Vert + rouge = blanc (7).
                    g << 2 | r << 1 | (g & r)
                })
            });
        }
    }
    Ok(out)
}

/// Écran QL de 32 Ko (`$20000`) décodé en couleurs QL, 128 octets par ligne,
/// pour la vérification (clignotement ignoré).
pub fn decode_screen(screen: &[u8], mode8: bool) -> Vec<u32> {
    let mut out = Vec::with_capacity(screen.len() * 4);
    for w in screen.chunks_exact(2) {
        let word = [0u8, 0, w[0], w[1]];
        let px = decode_frame(&word, if mode8 { 4 } else { 8 }, 1, mode8).unwrap_or_default();
        out.extend(px.into_iter().map(|c| c.unwrap_or(0)));
    }
    out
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
        let t = Transparency::Mask;
        // MODE 4, palette (noir, rouge, vert, blanc) : points 0, 1, 2, 3, 3,
        // 2, 1, transparent → vert 0011 1100 = &3C, rouge 0101 1010 = &5A,
        // masque &01 dans les deux octets.
        let m4: Vec<HwColor> = [0, 2, 4, 7].map(HwColor).to_vec();
        let v = [
            Some(0),
            Some(1),
            Some(2),
            Some(3),
            Some(3),
            Some(2),
            Some(1),
            None,
        ];
        let b = encode_frame(&frame(8, &v), false, &m4, t).unwrap();
        assert_eq!(b, vec![0x01, 0x01, 0x3C, 0x5A]);
        let back = decode_frame(&b, 8, 1, false).unwrap();
        assert_eq!(back, v.map(|x| x.map(|i| m4[i as usize].0)).to_vec());
        // MODE 8 : cyan (5), magenta (3), transparent, jaune (6) → octet pair
        // (vert, clignotement) 1000 0010 = &82, impair (rouge, bleu)
        // 0111 0010 = &72, masque &0C.
        let m8: Vec<HwColor> = (0..8).map(HwColor).collect();
        let v = [Some(5), Some(3), None, Some(6)];
        let b = encode_frame(&frame(4, &v), true, &m8, t).unwrap();
        assert_eq!(b, vec![0x0C, 0x0C, 0x82, 0x72]);
        assert_eq!(decode_frame(&b, 4, 1, true).unwrap(), v.to_vec());
        // Refus : largeur, couleur hors du MODE 4.
        assert!(encode_frame(&frame(4, &[Some(0); 4]), false, &m4, t).is_err());
        let bad: Vec<HwColor> = [0, 1, 4, 7].map(HwColor).to_vec();
        assert!(encode_frame(&frame(8, &[Some(1); 8]), false, &bad, t).is_err());
        // Écran : mot &3C5A en MODE 4.
        assert_eq!(
            decode_screen(&[0x3C, 0x5A], false),
            vec![0, 2, 4, 7, 7, 4, 2, 0]
        );
    }
}
