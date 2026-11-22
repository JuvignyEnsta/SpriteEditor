//! MSX2+ SCREEN 12 (YJK) : sprite masqué par groupes de 4 pixels.
//!
//! Référence : `[msx2plus-yjk]` dans `docs/hardware/verification.md`.
//!
//! Par frame, ligne par ligne, groupe de 4 pixels par groupe : pour chaque
//! pixel, **masque puis octet VRAM** ; masque `$FF` pour les 4 pixels d'un
//! groupe transparent (l'écran est conservé), `$00` sinon ; octets VRAM
//! d'un groupe opaque : Y du pixel en bits 7–3, chrominance commune en bits
//! 2–0 (K bas, K haut, J bas, J haut). La routine `yjk_draw` écrit les
//! groupes opaques et saute les autres (pas de lecture de la VRAM).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Rgba8, Transparency};
use sprite_hardware::yjk;

/// Encode une frame.
///
/// # Erreurs
/// Largeur non multiple de 4, groupe partiellement transparent ou sans
/// chrominance commune.
pub fn encode_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(4) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} : multiple de 4 requis",
            size.width
        )));
    }
    let mut out = Vec::with_capacity((size.width * size.height * 2) as usize);
    for y in 0..size.height as i32 {
        for g in 0..(size.width / 4) as i32 {
            let pts: Vec<Point> = (0..4).map(|k| Point::new(g * 4 + k, y)).collect();
            let opaque = pts.iter().filter(|&&p| frame.is_opaque(p, t)).count();
            match opaque {
                0 => out.extend([0xFF, 0x00].repeat(4)),
                4 => {
                    let cols: Vec<(u8, u8, u8)> = pts
                        .iter()
                        .map(|&p| {
                            let c = Rgba8::from_u32(frame.pixels.get(p).unwrap_or(0));
                            (c.r >> 3, c.g >> 3, c.b >> 3)
                        })
                        .collect();
                    let grp = yjk::solve(&cols).ok_or_else(|| FormatError::NotCompliant {
                        count: 1,
                        first: format!(
                            "groupe ({}, {y}) : couleurs sans chrominance YJK commune",
                            g * 4
                        ),
                    })?;
                    for b in yjk::encode(&grp) {
                        out.extend([0x00, b]);
                    }
                }
                _ => {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("groupe ({}, {y}) partiellement transparent", g * 4),
                    });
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
    use sprite_hardware::model::expand_level;

    #[test]
    fn reference_vector() {
        let mut f = Frame::new(Size::new(8, 1), 0).unwrap();
        for x in 0..4 {
            let (r, g, b) = yjk::to_rgb5([31, 20, 10, 0][x as usize], -7, 5);
            let c = Rgba8::rgb(
                expand_level(r.into(), 5),
                expand_level(g.into(), 5),
                expand_level(b.into(), 5),
            );
            f.paint(Point::new(x, 0), Ink::Color(c.to_u32()), Transparency::Mask);
        }
        for x in 4..8 {
            f.paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
        }
        let b = encode_frame(&f, Transparency::Mask).unwrap();
        assert_eq!(&b[..8], &[0, 31 << 3 | 5, 0, 20 << 3, 0, 10 << 3 | 1, 0, 7]);
        assert_eq!(&b[8..], &[0xFF, 0, 0xFF, 0, 0xFF, 0, 0xFF, 0]);
        f.paint(
            Point::new(5, 0),
            Ink::Color(Rgba8::rgb(255, 0, 0).to_u32()),
            Transparency::Mask,
        );
        assert!(encode_frame(&f, Transparency::Mask).is_err());
    }
}
