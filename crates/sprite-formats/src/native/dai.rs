//! DAI Personal Computer : sprites logiciels pour les modes graphiques du
//! générateur graphique programmable.
//!
//! Référence : `[dai-pgg]` dans `docs/hardware/verification.md` (PCRM ch. 3,
//! code de MAME `dai_v.cpp`).
//!
//! - **Données** : pour chaque frame, lignes de haut en bas ; pour chaque
//!   champ de 8 points (de gauche à droite), 3 octets : **masque**, **octet
//!   haut**, **octet bas**. Masque : bit `7 − k` à 1 = point `k`
//!   transparent. Affichage par champ : `haut = (haut AND masque) OR
//!   donnée_haute`, de même pour l'octet bas.
//! - **4 couleurs** : point `k` = bit `7 − k` ; octet haut = bit 1 de
//!   l'index du registre (0–3), octet bas = bit 0.
//! - **16 couleurs** : octet haut = motif (bit `7 − k` à 1 = avant-plan),
//!   octet bas = avant-plan (bits 7–4) et fond (bits 3–0). L'avant-plan est
//!   **toujours la couleur du premier point du champ** : aucun point de fond
//!   ne précède un point d'avant-plan, si bien que la règle d'extension du
//!   fond du matériel (le fond du champ précédent se prolonge jusqu'au
//!   premier point d'avant-plan) n'a jamais d'effet. Un champ est
//!   entièrement opaque (masque `00`) ou entièrement transparent (`FF`,
//!   données nulles).
//! - **Dans la liste d'affichage** : pour une ligne dont l'octet de mode est
//!   à l'adresse `L` (impaire), octet haut du champ `i` en `L − 2 − 2i`,
//!   octet bas en `L − 3 − 2i` ; ligne suivante en `L − (2 + 2 × champs)`.
//! - **Palette** (4 couleurs) : les numéros de couleur (0–15) des 4
//!   registres, un octet chacun.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};
use sprite_i18n::tr;

/// Encode une frame (largeur multiple de 8) : 3 octets par champ.
/// `sixteen` : mode 16 couleurs (valeurs = numéros de couleur 0–15), sinon
/// 4 couleurs (valeurs = index de registre 0–3).
///
/// # Erreurs
/// Largeur non multiple de 8, valeur hors du mode, champ 16 couleurs
/// partiellement transparent ou à plus de 2 couleurs.
pub fn encode_frame(frame: &Frame, sixteen: bool, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(8) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} non multiple de 8",
            size.width
        )));
    }
    let max = if sixteen { 15 } else { 3 };
    let mut out = Vec::with_capacity((size.width / 8 * size.height * 3) as usize);
    for y in 0..size.height as i32 {
        for fx in 0..(size.width / 8) as i32 {
            let mut values = [None; 8];
            for (k, v) in values.iter_mut().enumerate() {
                let p = Point::new(fx * 8 + k as i32, y);
                if frame.is_opaque(p, t) {
                    let value = frame.pixels.get(p).unwrap_or(0);
                    if value > max {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: tr!("point ({}, {}) : valeur {value} > {max}", p.x, p.y),
                        });
                    }
                    *v = Some(value as u8);
                }
            }
            let at = |k: usize| format!("champ ({}, {y})", fx * 8 + k as i32);
            if sixteen {
                if values.iter().all(Option::is_none) {
                    out.extend([0xFF, 0x00, 0x00]);
                    continue;
                }
                if values.iter().any(Option::is_none) {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("{} partiellement transparent", at(0)),
                    });
                }
                let fg = values[0].unwrap_or(0);
                let bg = values
                    .iter()
                    .flatten()
                    .copied()
                    .find(|&c| c != fg)
                    .unwrap_or(fg);
                if values.iter().flatten().any(|&c| c != fg && c != bg) {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: tr!("{} : plus de 2 couleurs", at(0)),
                    });
                }
                let pattern = values
                    .iter()
                    .enumerate()
                    .fold(0u8, |acc, (k, v)| acc | u8::from(*v == Some(fg)) << (7 - k));
                out.extend([0x00, pattern, fg << 4 | bg]);
            } else {
                let (mut mask, mut high, mut low) = (0u8, 0u8, 0u8);
                for (k, v) in values.iter().enumerate() {
                    let bit = 7 - k;
                    match v {
                        None => mask |= 1 << bit,
                        Some(v) => {
                            high |= (v >> 1 & 1) << bit;
                            low |= (v & 1) << bit;
                        }
                    }
                }
                out.extend([mask, high, low]);
            }
        }
    }
    Ok(out)
}

/// Couleur ou index affiché par le point `k` (0–7) d'un champ (octets haut
/// et bas) : en 16 couleurs, numéro de couleur ; en 4 couleurs, index de
/// registre.
pub fn field_value(high: u8, low: u8, k: u32, sixteen: bool) -> u32 {
    let bit = 7 - k;
    if sixteen {
        if high >> bit & 1 == 1 {
            u32::from(low >> 4)
        } else {
            u32::from(low & 0x0F)
        }
    } else {
        u32::from(high >> bit & 1) << 1 | u32::from(low >> bit & 1)
    }
}

/// Décodeur inverse de [`encode_frame`] : `None` = transparent, sinon numéro
/// de couleur (16 couleurs) ou index de registre (4 couleurs).
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    sixteen: bool,
) -> Result<Vec<Option<u32>>, FormatError> {
    let expected = (width / 8 * height * 3) as usize;
    if !width.is_multiple_of(8) || bytes.len() != expected {
        return Err(FormatError::Corrupt(tr!(
            "{} octets au lieu de {expected}",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity((width * height) as usize);
    for f in bytes.chunks_exact(3) {
        let (mask, high, low) = (f[0], f[1], f[2]);
        for k in 0..8 {
            out.push((mask >> (7 - k) & 1 == 0).then(|| field_value(high, low, k, sixteen)));
        }
    }
    Ok(out)
}

/// Palette des 4 registres (mode 4 couleurs) : un numéro de couleur par
/// registre.
pub fn encode_registers(codes: &[HwColor]) -> Vec<u8> {
    codes.iter().take(4).map(|c| (c.0 & 0x0F) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    fn frame(values: &[Option<u32>]) -> Frame {
        let mut f = Frame::new(Size::new(values.len() as u32, 1), 0).unwrap();
        f.ensure_mask();
        for (x, v) in values.iter().enumerate() {
            let ink = v.map_or(Ink::Erase, Ink::Color);
            f.paint(Point::new(x as i32, 0), ink, Transparency::Mask);
        }
        f
    }

    #[test]
    fn reference_vectors() {
        // 16 couleurs : [3, 3, 9, 3, 9, 9, 9, 3] → avant-plan 3 (premier
        // point), fond 9 : motif 1101 0001, couleurs &39.
        let v: Vec<_> = [3, 3, 9, 3, 9, 9, 9, 3].map(Some).to_vec();
        let b = encode_frame(&frame(&v), true, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x00, 0xD1, 0x39]);
        assert_eq!(decode_frame(&b, 8, 1, true).unwrap(), v);
        // Champ d'une couleur : motif &FF, avant-plan = fond.
        let b = encode_frame(&frame(&[Some(7); 8]), true, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x00, 0xFF, 0x77]);
        // Champ transparent ; champ partiel ou à 3 couleurs refusé.
        assert_eq!(
            encode_frame(&frame(&[None; 8]), true, Transparency::Mask).unwrap(),
            vec![0xFF, 0x00, 0x00]
        );
        let mut partial = vec![Some(1); 8];
        partial[3] = None;
        assert!(encode_frame(&frame(&partial), true, Transparency::Mask).is_err());
        let mut three = vec![Some(1); 8];
        three[5] = Some(2);
        three[6] = Some(4);
        assert!(encode_frame(&frame(&three), true, Transparency::Mask).is_err());
        // 4 couleurs : [0, 1, 2, 3, ∅, 3, 2, 1] → masque &08, haut 0011 0110,
        // bas 0101 0101 (bit 3 transparent).
        let v = vec![
            Some(0),
            Some(1),
            Some(2),
            Some(3),
            None,
            Some(3),
            Some(2),
            Some(1),
        ];
        let b = encode_frame(&frame(&v), false, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x08, 0x36, 0x55]);
        assert_eq!(decode_frame(&b, 8, 1, false).unwrap(), v);
        assert_eq!(
            encode_registers(&[HwColor(0), HwColor(5), HwColor(10), HwColor(15)]),
            vec![0, 5, 10, 15]
        );
    }
}
