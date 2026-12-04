//! Thomson MO5, TO7, TO7/70, TO8 : sprites logiciels masqués.
//!
//! Référence : `[thomson-video]` dans `docs/hardware/verification.md`.
//!
//! Mémoire vidéo : banques « forme » et « couleur », 40 octets par ligne,
//! bit 7 = pixel de gauche. Une frame est encodée ligne par ligne :
//!
//! - **attributs 8×1** (`Format::Attr`) : pour chaque octet (8 pixels),
//!   4 octets `masque, forme, couleur, conserver` ; banque forme :
//!   `écran = (écran AND masque) OR forme` (masque à 1 = pixel
//!   transparent) ; banque couleur, seulement si `masque ≠ $FF` :
//!   `écran = (écran AND conserver) OR couleur`. Dans un groupe à deux
//!   couleurs opaques, la plus petite est le fond et la plus grande la
//!   forme ; dans un groupe à une seule couleur, elle devient la forme et
//!   la couleur de fond de l'écran est **conservée** (`conserver` = bits du
//!   fond). Les pixels transparents d'un groupe touché prennent les
//!   couleurs du nouvel octet couleur (limite matérielle, comme le color
//!   clash du Spectrum) ;
//! - **bitmap 4** (`Format::Bitmap4`, TO8 `$21`) : par octet, `masque,
//!   forme, couleur` ; pixel = bit forme × 2 + bit couleur ;
//! - **bitmap 16** (`Format::Bitmap16`, TO8 `$7B`, 160×200) : par groupe
//!   de 4 pixels, `masque forme, forme, masque couleur, couleur` ; pixels 0
//!   et 1 = quartets fort et faible de l'octet forme, pixels 2 et 3 = ceux
//!   de l'octet couleur.

use crate::error::FormatError;
use sprite_core::{Frame, Point, Transparency};
use sprite_i18n::tr;

/// Format d'encodage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Attributs 8×1, disposition de l'octet couleur.
    Attr(AttrLayout),
    /// TO8 bitmap 4.
    Bitmap4,
    /// TO8 bitmap 16.
    Bitmap16,
}

/// Disposition de l'octet couleur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttrLayout {
    /// MO5 : quartet fort = forme, quartet faible = fond (`P B V R`).
    Mo5,
    /// TO7/70 et TO8 : `/P fond, /P forme, BVR forme, BVR fond`.
    To770,
    /// TO7 : comme le TO7/70, 8 couleurs (bits P écrits à 1).
    To7,
}

impl AttrLayout {
    /// Octet couleur pour (forme, fond) et bits du fond.
    pub fn byte(self, forme: u32, fond: u32) -> u8 {
        match self {
            AttrLayout::Mo5 => ((forme & 15) << 4 | (fond & 15)) as u8,
            AttrLayout::To770 | AttrLayout::To7 => {
                let p = |c: u32| u32::from(self == AttrLayout::To7 || c & 8 == 0);
                (p(fond) << 7 | p(forme) << 6 | (forme & 7) << 3 | (fond & 7)) as u8
            }
        }
    }

    /// Bits de l'octet couleur qui portent la couleur de fond.
    pub fn fond_bits(self) -> u8 {
        match self {
            AttrLayout::Mo5 => 0x0F,
            AttrLayout::To770 | AttrLayout::To7 => 0x87,
        }
    }

    /// Décode un octet couleur en (forme, fond).
    pub fn decode(self, b: u8) -> (u32, u32) {
        let b = u32::from(b);
        match self {
            AttrLayout::Mo5 => (b >> 4, b & 15),
            AttrLayout::To770 => (
                (b >> 3 & 7) | u32::from(b & 0x40 == 0) << 3,
                (b & 7) | u32::from(b & 0x80 == 0) << 3,
            ),
            AttrLayout::To7 => (b >> 3 & 7, b & 7),
        }
    }
}

impl Format {
    /// Octets de données par unité (octet d'écran ou groupe de 4 pixels).
    pub fn stride(self) -> usize {
        match self {
            Format::Attr(_) | Format::Bitmap16 => 4,
            Format::Bitmap4 => 3,
        }
    }

    /// Pixels par unité.
    pub fn pixels_per_unit(self) -> u32 {
        match self {
            Format::Bitmap16 => 4,
            _ => 8,
        }
    }
}

fn opaque(frame: &Frame, p: Point, t: Transparency) -> Option<u32> {
    frame
        .is_opaque(p, t)
        .then(|| frame.pixels.get(p).unwrap_or(0))
}

/// Encode une frame.
///
/// # Erreurs
/// Largeur non multiple de l'unité, plus de deux couleurs dans un groupe
/// 8×1, index trop grand.
pub fn encode_frame(
    frame: &Frame,
    format: Format,
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let ppu = format.pixels_per_unit();
    if !size.width.is_multiple_of(ppu) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} : multiple de {ppu} requis",
            size.width
        )));
    }
    let max = match format {
        Format::Bitmap4 => 3,
        Format::Attr(AttrLayout::To7) => 7,
        _ => 15,
    };
    let mut out = Vec::new();
    for y in 0..size.height as i32 {
        for u in 0..(size.width / ppu) as i32 {
            let px: Vec<Option<u32>> = (0..ppu as i32)
                .map(|k| opaque(frame, Point::new(u * ppu as i32 + k, y), t))
                .collect();
            if let Some((k, v)) = px
                .iter()
                .enumerate()
                .find_map(|(k, v)| v.filter(|&v| v > max).map(|v| (k, v)))
            {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!(
                        "pixel ({}, {y}) : index {v} > {max}",
                        u * ppu as i32 + k as i32
                    ),
                });
            }
            match format {
                Format::Attr(layout) => {
                    let mut colours: Vec<u32> = px.iter().flatten().copied().collect();
                    colours.sort_unstable();
                    colours.dedup();
                    // Forme = la plus grande couleur du groupe (la seule s'il n'y
                    // en a qu'une) ; fond = la plus petite.
                    let forme = colours.last().copied();
                    let mut mask = 0u8;
                    let mut form = 0u8;
                    for (k, v) in px.iter().enumerate() {
                        let bit = 0x80u8 >> k;
                        match v {
                            None => mask |= bit,
                            Some(v) if Some(*v) == forme => form |= bit,
                            Some(_) => {}
                        }
                    }
                    let (colour, keep) = match colours.as_slice() {
                        [] => (0, 0xFF),
                        [c] => (layout.byte(*c, 0) & !layout.fond_bits(), layout.fond_bits()),
                        [fond, forme] => (layout.byte(*forme, *fond), 0),
                        _ => {
                            return Err(FormatError::NotCompliant {
                                count: 1,
                                first: tr!(
                                    "groupe 8×1 (octet {u}, ligne {y}) : {} couleurs (2 au plus)",
                                    colours.len()
                                ),
                            });
                        }
                    };
                    out.extend([mask, form, colour, keep]);
                }
                Format::Bitmap4 => {
                    let (mut mask, mut f, mut c) = (0u8, 0u8, 0u8);
                    for (k, v) in px.iter().enumerate() {
                        let bit = 0x80u8 >> k;
                        match v {
                            None => mask |= bit,
                            Some(v) => {
                                if v & 2 != 0 {
                                    f |= bit;
                                }
                                if v & 1 != 0 {
                                    c |= bit;
                                }
                            }
                        }
                    }
                    out.extend([mask, f, c]);
                }
                Format::Bitmap16 => {
                    let nib = |k: usize| -> (u8, u8) {
                        match px[k] {
                            None => (0x0F, 0),
                            Some(v) => (0, v as u8),
                        }
                    };
                    let (m0, v0) = nib(0);
                    let (m1, v1) = nib(1);
                    let (m2, v2) = nib(2);
                    let (m3, v3) = nib(3);
                    out.extend([m0 << 4 | m1, v0 << 4 | v1, m2 << 4 | m3, v2 << 4 | v3]);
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

    fn frame(values: &[Option<u32>]) -> Frame {
        let mut f = Frame::new(Size::new(values.len() as u32, 1), 0).unwrap();
        for (x, v) in values.iter().enumerate() {
            let p = Point::new(x as i32, 0);
            let ink = v.map_or(Ink::Erase, Ink::Color);
            f.paint(p, ink, Transparency::Mask);
        }
        f
    }

    #[test]
    fn attribute_vectors() {
        // MO5 : couleurs 2 (fond) et 9 (forme), deux pixels transparents.
        let f = frame(&[
            Some(9),
            Some(2),
            Some(9),
            None,
            None,
            Some(2),
            Some(2),
            Some(9),
        ]);
        let b = encode_frame(&f, Format::Attr(AttrLayout::Mo5), Transparency::Mask).unwrap();
        assert_eq!(b, vec![0b0001_1000, 0b1010_0001, 0x92, 0x00]);
        // Une seule couleur : forme = 5, fond conservé.
        let g = frame(&[Some(5), None, None, None, None, None, None, None]);
        let b = encode_frame(&g, Format::Attr(AttrLayout::Mo5), Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x7F, 0x80, 0x50, 0x0F]);
        // TO7/70 : forme 9 (pastel rouge → /P = 0), fond 2 (vert saturé → /P = 1).
        assert_eq!(AttrLayout::To770.byte(9, 2), 0b1000_1010);
        assert_eq!(AttrLayout::To770.decode(0b1000_1010), (9, 2));
        assert_eq!(AttrLayout::To7.byte(5, 3), 0b1110_1011);
        // Trois couleurs : refus.
        let h = frame(&[Some(1), Some(2), Some(3), None, None, None, None, None]);
        assert!(encode_frame(&h, Format::Attr(AttrLayout::Mo5), Transparency::Mask).is_err());
        // Groupe vide : rien à écrire dans la banque couleur.
        let e = frame(&[None; 8]);
        assert_eq!(
            encode_frame(&e, Format::Attr(AttrLayout::Mo5), Transparency::Mask).unwrap(),
            vec![0xFF, 0, 0, 0xFF]
        );
    }

    #[test]
    fn bitmap_vectors() {
        let f = frame(&[Some(3), Some(2), Some(1), Some(0), None, None, None, None]);
        assert_eq!(
            encode_frame(&f, Format::Bitmap4, Transparency::Mask).unwrap(),
            vec![0x0F, 0b1100_0000, 0b1010_0000]
        );
        let g = frame(&[Some(0xA), None, Some(0x3), Some(0xF)]);
        assert_eq!(
            encode_frame(&g, Format::Bitmap16, Transparency::Mask).unwrap(),
            vec![0x0F, 0xA0, 0x00, 0x3F]
        );
        assert!(encode_frame(&frame(&[Some(4); 8]), Format::Bitmap4, Transparency::Mask).is_err());
    }
}
