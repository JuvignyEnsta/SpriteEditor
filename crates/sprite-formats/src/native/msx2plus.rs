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
//!
//! **SCREEN 10/11** ([`encode_frame_yae`], référence `[msx2plus-yae]`) :
//! même disposition (masque puis octet VRAM, 256 octets par ligne), règles
//! de `sprite_hardware::yae` : groupe transparent → `$FF`/`$00` ; groupe
//! avec un pixel YJK → masque `$00`, octets complets (attribut A = 0, Y
//! pair en bits 7–4 ; pixels de palette : index en bits 7–4, A = 1) ;
//! groupe de pixels de palette → masque `$07` (bits de chrominance de
//! l'écran conservés), donnée `index << 4 | $08`, et `$FF`/`$00` pour ses
//! pixels transparents. Ce format est celui de `msx2-bitmap` en SCREEN 8 :
//! la routine `msx2_bmp_draw` l'affiche (lecture, AND, OR, écriture).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Rgba8, Transparency};
use sprite_hardware::{yae, yjk};
use sprite_i18n::tr;

/// Encode une frame.
///
/// # Erreurs
/// Largeur non multiple de 4, groupe partiellement transparent ou sans
/// chrominance commune.
pub fn encode_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(4) {
        return Err(FormatError::Unsupported(tr!(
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
                        first: tr!(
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

/// Encode une frame de SCREEN 10/11 ; `palette` : couleurs d'affichage
/// des entrées de la palette du sprite (`yae::palette_rgba`).
///
/// # Erreurs
/// Largeur non multiple de 4, groupe non conforme (pixel YJK à côté d'un
/// pixel transparent, chrominance commune introuvable à luminance paire).
pub fn encode_frame_yae(
    frame: &Frame,
    t: Transparency,
    palette: &[Rgba8],
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(4) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} : multiple de 4 requis",
            size.width
        )));
    }
    let mut out = Vec::with_capacity((size.width * size.height * 2) as usize);
    for y in 0..size.height as i32 {
        for g in 0..(size.width / 4) as i32 {
            let colours: [Option<Rgba8>; 4] = std::array::from_fn(|k| {
                let p = Point::new(g * 4 + k as i32, y);
                frame
                    .is_opaque(p, t)
                    .then(|| Rgba8::from_u32(frame.pixels.get(p).unwrap_or(0)))
            });
            let pairs = yae::encode_group(&colours, palette).map_err(|e| {
                FormatError::NotCompliant {
                    count: 1,
                    first: match e {
                        yae::GroupProblem::PartialMask => tr!(
                            "groupe ({}, {y}) : couleur YJK (hors palette) à côté d'un pixel transparent",
                            g * 4
                        ),
                        yae::GroupProblem::Colors => tr!(
                            "groupe ({}, {y}) : couleurs YJK sans chrominance commune à luminance paire",
                            g * 4
                        ),
                    },
                }
            })?;
            for (m, d) in pairs {
                out.extend([m, d]);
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

    /// Vecteur de référence SCREEN 10/11 : un groupe YJK + palette, un
    /// groupe de palette masqué pixel par pixel.
    #[test]
    fn yae_reference_vector() {
        let palette = yae::palette_rgba_of(&[
            sprite_core::HwColor(0),
            sprite_core::HwColor(7 << 6),
            sprite_core::HwColor(0x1FF),
        ]);
        let yjk = |y: i32| yae::rgba5(yjk::to_rgb5(y, -7, 5)).to_u32();
        let mut f = Frame::new(Size::new(8, 1), 0).unwrap();
        let t = Transparency::Mask;
        f.paint(Point::new(0, 0), Ink::Color(yjk(20)), t);
        f.paint(Point::new(1, 0), Ink::Color(palette[1].to_u32()), t);
        f.paint(Point::new(2, 0), Ink::Color(yjk(10)), t);
        f.paint(Point::new(3, 0), Ink::Color(palette[2].to_u32()), t);
        f.paint(Point::new(4, 0), Ink::Color(palette[2].to_u32()), t);
        f.paint(Point::new(5, 0), Ink::Erase, t);
        f.paint(Point::new(6, 0), Ink::Color(palette[1].to_u32()), t);
        f.paint(Point::new(7, 0), Ink::Erase, t);
        let b = encode_frame_yae(&f, t, &palette).unwrap();
        // K = 5 (000101), J = −7 (111001) : bits 2–0 = 5, 0, 1, 7.
        assert_eq!(
            b,
            [
                0x00,
                20 << 3 | 5, // YJK, Y = 20
                0x00,
                0x18, // palette 1, A = 1, K haut = 0
                0x00,
                10 << 3 | 1, // YJK, Y = 10
                0x00,
                0x28 | 7, // palette 2, J haut = 7
                0x07,
                0x28, // palette 2, chrominance de l'écran gardée
                0xFF,
                0x00, // transparent
                0x07,
                0x18, // palette 1
                0xFF,
                0x00,
            ]
        );
        // Pixel YJK à côté d'un pixel transparent : refusé.
        f.paint(Point::new(4, 0), Ink::Color(yjk(20)), t);
        assert!(encode_frame_yae(&f, t, &palette).is_err());
    }
}
