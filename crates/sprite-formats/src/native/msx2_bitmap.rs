//! MSX2 (V9938), modes bitmap SCREEN 5 à 8 : sprites logiciels masqués.
//!
//! Référence : `[v9938-bitmap]` dans `docs/hardware/verification.md`.
//!
//! - **Données** : pour chaque frame, lignes de haut en bas ; pour chaque
//!   octet de la ligne (codé comme la VRAM du mode), un octet de **masque**
//!   puis un octet de **données**. Masque : bits à 1 = pixel transparent
//!   (l'écran est conservé), bits à 0 = pixel opaque ; la donnée d'un pixel
//!   transparent vaut 0. Affichage : `VRAM = (VRAM AND masque) OR donnée`.
//! - **Codage d'un octet** :
//!   - SCREEN 5 et 7 (`pixels_per_byte` = 2) : quartet de poids fort = pixel
//!     de gauche, valeur = index de palette 0–15 ;
//!   - SCREEN 6 (4 pixels par octet) : bits 7–6 = pixel de gauche, puis
//!     5–4, 3–2, 1–0 ; index 0–3 ;
//!   - SCREEN 8 (1 pixel par octet) : couleur fixe `GGGRRRBB` (vert et rouge
//!     sur 3 bits, bleu sur 2).
//! - **Palette** (SCREEN 5, 6, 7) : 2 octets par entrée, à écrire sur le port
//!   `&9A` après R#16 = 0 : `0RRR0BBB` puis `00000GGG` (codes de l'éditeur
//!   `r << 6 | g << 3 | b`). SCREEN 8 n'a pas de palette.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Rgba8, Transparency};
use sprite_hardware::model::{expand_level, reduce_level};
use sprite_i18n::tr;

/// Octet `GGGRRRBB` de SCREEN 8 pour une couleur directe 3-3-2.
///
/// # Erreurs
/// Couleur dont une composante n'est pas un niveau exact 3-3-2 (le modèle de
/// l'éditeur étend les niveaux par `expand_level`).
pub fn screen8_byte(c: Rgba8) -> Result<u8, FormatError> {
    let (r, g, b) = (
        reduce_level(c.r, 3),
        reduce_level(c.g, 3),
        reduce_level(c.b, 2),
    );
    if expand_level(r, 3) != c.r || expand_level(g, 3) != c.g || expand_level(b, 2) != c.b {
        return Err(FormatError::NotCompliant {
            count: 1,
            first: tr!(
                "couleur ({}, {}, {}) non représentable en SCREEN 8 (3-3-2)",
                c.r,
                c.g,
                c.b
            ),
        });
    }
    Ok((g << 5 | r << 2 | b) as u8)
}

/// Couleur directe 3-3-2 d'un octet `GGGRRRBB` de SCREEN 8.
pub fn screen8_color(byte: u8) -> Rgba8 {
    let b = u32::from(byte);
    Rgba8::rgb(
        expand_level(b >> 2 & 7, 3),
        expand_level(b >> 5 & 7, 3),
        expand_level(b & 3, 2),
    )
}

/// Encode une frame : couples (masque, donnée) par octet VRAM, lignes de
/// haut en bas. `pixels_per_byte` vaut 2 (SCREEN 5, 7), 4 (SCREEN 6) ou 1
/// (SCREEN 8, pixels en couleur directe).
///
/// # Erreurs
/// Largeur non multiple de `pixels_per_byte`, index trop grand pour le mode
/// ou couleur non représentable (SCREEN 8).
pub fn encode_frame(
    frame: &Frame,
    pixels_per_byte: u32,
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !matches!(pixels_per_byte, 1 | 2 | 4) || !size.width.is_multiple_of(pixels_per_byte) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} non multiple de {pixels_per_byte}",
            size.width
        )));
    }
    let bits = 8 / pixels_per_byte;
    let max_index = if pixels_per_byte == 1 {
        u32::MAX
    } else {
        (1 << bits) - 1
    };
    let mut out = Vec::with_capacity((size.width / pixels_per_byte * size.height * 2) as usize);
    for y in 0..size.height as i32 {
        for bx in 0..(size.width / pixels_per_byte) as i32 {
            let (mut mask, mut data) = (0u8, 0u8);
            for k in 0..pixels_per_byte as i32 {
                let p = Point::new(bx * pixels_per_byte as i32 + k, y);
                let shift = 8 - bits * (k as u32 + 1);
                let field = ((1u32 << bits) - 1) as u8;
                if !frame.is_opaque(p, t) {
                    mask |= field << shift;
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                let value = if pixels_per_byte == 1 {
                    screen8_byte(Rgba8::from_u32(v)).map_err(|_| FormatError::NotCompliant {
                        count: 1,
                        first: tr!(
                            "pixel ({}, {}) : couleur non représentable en SCREEN 8",
                            p.x,
                            p.y
                        ),
                    })?
                } else if v > max_index {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("pixel ({}, {}) : index {v} > {max_index}", p.x, p.y),
                    });
                } else {
                    v as u8
                };
                data |= value << shift;
            }
            out.push(mask);
            out.push(data);
        }
    }
    Ok(out)
}

/// Décodeur inverse de [`encode_frame`] : `None` = pixel transparent, sinon
/// index (SCREEN 5, 6, 7) ou octet `GGGRRRBB` (SCREEN 8).
///
/// # Erreurs
/// Longueur incohérente avec la taille.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    pixels_per_byte: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    if !matches!(pixels_per_byte, 1 | 2 | 4) || !width.is_multiple_of(pixels_per_byte) {
        return Err(FormatError::Corrupt(tr!(
            "largeur {width} incompatible avec {pixels_per_byte} pixel(s) par octet"
        )));
    }
    let expected = (width / pixels_per_byte * height * 2) as usize;
    if bytes.len() != expected {
        return Err(FormatError::Corrupt(tr!(
            "{} octets au lieu de {expected}",
            bytes.len()
        )));
    }
    let bits = 8 / pixels_per_byte;
    let field = ((1u32 << bits) - 1) as u8;
    let mut out = Vec::with_capacity((width * height) as usize);
    for pair in bytes.chunks_exact(2) {
        let (mask, data) = (pair[0], pair[1]);
        for k in 0..pixels_per_byte {
            let shift = 8 - bits * (k + 1);
            if (mask >> shift) & field == field {
                out.push(None);
            } else {
                out.push(Some(u32::from((data >> shift) & field)));
            }
        }
    }
    Ok(out)
}

/// Palette pour le port `&9A` (R#16 = 0 puis 2 octets par entrée :
/// `0RRR0BBB`, `00000GGG`), entrées 0 à 15 au plus.
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    codes
        .iter()
        .take(16)
        .flat_map(|c| {
            let (r, g, b) = (c.0 >> 6 & 7, c.0 >> 3 & 7, c.0 & 7);
            [(r << 4 | b) as u8, g as u8]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    fn frame(width: u32, values: &[Option<u32>]) -> Frame {
        let mut f = Frame::new(Size::new(width, 1), 0).unwrap();
        f.ensure_mask();
        for (x, v) in values.iter().enumerate() {
            let p = Point::new(x as i32, 0);
            let ink = v.map_or(Ink::Erase, Ink::Color);
            f.paint(p, ink, Transparency::Mask);
        }
        f
    }

    #[test]
    fn reference_vectors() {
        // SCREEN 5/7 : 2 pixels par octet, quartet fort = gauche.
        let f = frame(4, &[Some(0xA), Some(0x3), None, Some(0xF)]);
        let b = encode_frame(&f, 2, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x00, 0xA3, 0xF0, 0x0F]);
        assert_eq!(
            decode_frame(&b, 4, 1, 2).unwrap(),
            vec![Some(0xA), Some(3), None, Some(0xF)]
        );
        // SCREEN 6 : 4 pixels par octet, bits 7–6 = gauche.
        let f = frame(4, &[Some(1), None, Some(2), Some(3)]);
        let b = encode_frame(&f, 4, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x30, 0x4B]);
        assert_eq!(
            decode_frame(&b, 4, 1, 4).unwrap(),
            vec![Some(1), None, Some(2), Some(3)]
        );
        // Index hors du mode refusé.
        assert!(encode_frame(&frame(4, &[Some(4); 4]), 4, Transparency::Mask).is_err());
        // SCREEN 8 : GGGRRRBB ; rouge vif = 000 111 00, vert vif = 111 000 00,
        // bleu vif = 000 000 11.
        let red = Rgba8::rgb(255, 0, 0).to_u32();
        let blue = Rgba8::rgb(0, 0, 255).to_u32();
        let f = frame(3, &[Some(red), None, Some(blue)]);
        let b = encode_frame(&f, 1, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x00, 0x1C, 0xFF, 0x00, 0x00, 0x03]);
        assert_eq!(screen8_byte(Rgba8::rgb(0, 255, 0)).unwrap(), 0xE0);
        assert_eq!(screen8_color(0x1C), Rgba8::rgb(255, 0, 0));
        assert!(screen8_byte(Rgba8::rgb(100, 0, 0)).is_err());
        // Palette : (r, g, b) = (7, 2, 5) → 0111 0101, 0000 0010.
        assert_eq!(
            encode_palette(&[HwColor(7 << 6 | 2 << 3 | 5)]),
            vec![0x75, 0x02]
        );
    }
}
