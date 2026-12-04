//! Amstrad CPC : octets écran linéaires (modes 0/1/2) + masque optionnel.
//!
//! Référence : `[cpc-ga]` dans `docs/hardware/verification.md`.
//!
//! ## Codage d'un octet (Gate Array)
//!
//! | Mode | Pixels/octet | Bits d'encre → bits de l'octet |
//! |---|---|---|
//! | 0 | 2 | pixel gauche : b0→7, b1→3, b2→5, b3→1 ; pixel droit : b0→6, b1→2, b2→4, b3→0 |
//! | 1 | 4 | pixel *k* : b0→7−k, b1→3−k |
//! | 2 | 8 | pixel *k* : b0→7−k |
//!
//! ## Format « sprite linéaire » (`.cpcs`)
//!
//! Pour chaque frame : lignes de haut en bas, octets de gauche à droite
//! (`largeur / pixels_par_octet` octets par ligne). Si le sprite est masqué,
//! chaque octet de données est **précédé** de son octet de masque, dont tous
//! les bits d'un pixel transparent valent 1 (affichage :
//! `écran = (écran AND masque) OR données`) ; les données d'un pixel
//! transparent valent 0.
//!
//! Les lignes sont **consécutives** : la routine d'affichage doit passer
//! d'une ligne écran à la suivante (`+&800`, avec retour de `&3FB0` en fin de
//! rangée de caractères en configuration standard).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Transparency};
use sprite_i18n::tr;

/// Bits de l'octet, du pixel de gauche au pixel de droite, en mode 2.
const MODE2_BITS: [u8; 8] = [7, 6, 5, 4, 3, 2, 1, 0];

/// Mode écran CPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpcMode {
    /// 160×200, 16 encres.
    Mode0,
    /// 320×200, 4 encres.
    Mode1,
    /// 640×200, 2 encres.
    Mode2,
}

impl CpcMode {
    /// Mode correspondant à un identifiant de profil.
    pub fn from_profile(id: &str) -> Option<Self> {
        match id {
            "sw-mode0" => Some(CpcMode::Mode0),
            "sw-mode1" => Some(CpcMode::Mode1),
            "sw-mode2" => Some(CpcMode::Mode2),
            _ => None,
        }
    }

    /// Pixels par octet.
    pub fn pixels_per_byte(self) -> u32 {
        match self {
            CpcMode::Mode0 => 2,
            CpcMode::Mode1 => 4,
            CpcMode::Mode2 => 8,
        }
    }

    /// Numéro d'encre maximal.
    pub fn max_ink(self) -> u32 {
        match self {
            CpcMode::Mode0 => 15,
            CpcMode::Mode1 => 3,
            CpcMode::Mode2 => 1,
        }
    }

    /// Positions (bit de l'octet) des bits d'encre `b0, b1, …` du pixel `k`.
    pub fn bit_positions(self, k: u32) -> &'static [u8] {
        match (self, k) {
            (CpcMode::Mode0, 0) => &[7, 3, 5, 1],
            (CpcMode::Mode0, _) => &[6, 2, 4, 0],
            (CpcMode::Mode1, 0) => &[7, 3],
            (CpcMode::Mode1, 1) => &[6, 2],
            (CpcMode::Mode1, 2) => &[5, 1],
            (CpcMode::Mode1, _) => &[4, 0],
            (CpcMode::Mode2, k) => {
                let k = (k as usize).min(7);
                &MODE2_BITS[k..k + 1]
            }
        }
    }
}

/// Encode un groupe de pixels (encres) dans un octet.
pub fn encode_byte(mode: CpcMode, inks: &[u32]) -> u8 {
    let mut b = 0u8;
    for (k, &ink) in inks
        .iter()
        .enumerate()
        .take(mode.pixels_per_byte() as usize)
    {
        for (bit, &pos) in mode.bit_positions(k as u32).iter().enumerate() {
            if ink >> bit & 1 == 1 {
                b |= 1 << pos;
            }
        }
    }
    b
}

/// Décode un octet en encres.
pub fn decode_byte(mode: CpcMode, b: u8) -> Vec<u32> {
    (0..mode.pixels_per_byte())
        .map(|k| {
            mode.bit_positions(k)
                .iter()
                .enumerate()
                .map(|(bit, &pos)| ((b >> pos & 1) as u32) << bit)
                .sum()
        })
        .collect()
}

/// Encode une frame (voir la documentation du module).
///
/// # Erreurs
/// Largeur non alignée, encre hors limites.
pub fn encode_frame(
    mode: CpcMode,
    frame: &Frame,
    masked: bool,
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let ppb = mode.pixels_per_byte();
    let size = frame.size();
    if !size.width.is_multiple_of(ppb) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} non multiple de {ppb}",
            size.width
        )));
    }
    let mut out = Vec::new();
    for y in 0..size.height as i32 {
        for bx in 0..(size.width / ppb) as i32 {
            let mut inks = Vec::with_capacity(ppb as usize);
            let mut mask = 0u8;
            for k in 0..ppb as i32 {
                let p = Point::new(bx * ppb as i32 + k, y);
                let v = frame.pixels.get(p).unwrap_or(0);
                if frame.is_opaque(p, t) {
                    if v > mode.max_ink() {
                        return Err(FormatError::NotCompliant {
                            count: 1,
                            first: tr!("pixel ({}, {y}) : encre {v} > {}", p.x, mode.max_ink()),
                        });
                    }
                    inks.push(v);
                } else {
                    inks.push(0);
                    for &pos in mode.bit_positions(k as u32) {
                        mask |= 1 << pos;
                    }
                }
            }
            if masked {
                out.push(mask);
            }
            out.push(encode_byte(mode, &inks));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn mode0_reference_vectors() {
        assert_eq!(encode_byte(CpcMode::Mode0, &[1, 0]), 0x80);
        assert_eq!(encode_byte(CpcMode::Mode0, &[0, 1]), 0x40);
        assert_eq!(encode_byte(CpcMode::Mode0, &[2, 0]), 0x08);
        assert_eq!(encode_byte(CpcMode::Mode0, &[4, 0]), 0x20);
        assert_eq!(encode_byte(CpcMode::Mode0, &[8, 0]), 0x02);
        assert_eq!(encode_byte(CpcMode::Mode0, &[15, 15]), 0xFF);
        assert_eq!(encode_byte(CpcMode::Mode0, &[0, 8]), 0x01);
    }

    #[test]
    fn mode1_reference_vectors() {
        assert_eq!(encode_byte(CpcMode::Mode1, &[1, 0, 0, 0]), 0x80);
        assert_eq!(encode_byte(CpcMode::Mode1, &[2, 0, 0, 0]), 0x08);
        assert_eq!(encode_byte(CpcMode::Mode1, &[1, 1, 1, 1]), 0xF0);
        assert_eq!(encode_byte(CpcMode::Mode1, &[2, 2, 2, 2]), 0x0F);
        assert_eq!(encode_byte(CpcMode::Mode1, &[0, 0, 0, 3]), 0x11);
    }

    #[test]
    fn mode2_reference_vectors() {
        assert_eq!(encode_byte(CpcMode::Mode2, &[1, 0, 0, 0, 0, 0, 0, 1]), 0x81);
    }

    #[test]
    fn masked_frame() {
        let mut f = Frame::new(Size::new(4, 1), 3).unwrap();
        f.paint(Point::new(1, 0), Ink::Erase, Transparency::Mask);
        let b = encode_frame(CpcMode::Mode1, &f, true, Transparency::Mask).unwrap();
        // masque : bits du pixel 1 = 6 et 2 → 0x44 ; données : pixels 3,0,3,3.
        assert_eq!(b, vec![0x44, 0xBB]);
        assert!(
            encode_frame(
                CpcMode::Mode0,
                &Frame::new(Size::new(3, 1), 0).unwrap(),
                false,
                Transparency::Mask
            )
            .is_err()
        );
    }

    proptest! {
        #[test]
        fn byte_roundtrip(b in any::<u8>()) {
            for mode in [CpcMode::Mode0, CpcMode::Mode1, CpcMode::Mode2] {
                prop_assert_eq!(encode_byte(mode, &decode_byte(mode, b)), b);
            }
        }
    }
}
