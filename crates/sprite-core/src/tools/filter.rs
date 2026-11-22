//! Filtres de convolution **réindexés** (flou, netteté).
//!
//! Un filtre calcule de nouvelles couleurs en RGB ; pour respecter la
//! palette du mode, chaque résultat est **reprojeté** par la fonction
//! `quantize` fournie par l'appelant (en général : couleur la plus proche
//! parmi les entrées autorisées de la palette logique). Les pixels
//! transparents ne participent pas et ne sont pas modifiés.

use crate::color::Rgba8;
use crate::frame::{Frame, Px, Transparency};
use crate::geom::{Point, Rect};

/// Filtre disponible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    /// Flou par moyenne 3×3.
    Blur,
    /// Accentuation (noyau laplacien 3×3, centre 5, croix -1).
    Sharpen,
}

/// Applique le filtre dans `region` (rognée à la frame) et retourne la
/// nouvelle frame. `to_rgba` convertit une valeur de pixel en couleur
/// d'affichage ; `quantize` reprojette une couleur calculée vers une valeur
/// de pixel autorisée.
pub fn apply_filter(
    frame: &Frame,
    region: Rect,
    kind: FilterKind,
    transparency: Transparency,
    to_rgba: impl Fn(Px) -> Rgba8,
    quantize: impl Fn(Rgba8) -> Px,
) -> Frame {
    let mut out = frame.clone();
    let Some(region) = region.intersect(frame.size().rect()) else {
        return out;
    };
    let kernel: [(i32, i32, i32); 9] = match kind {
        FilterKind::Blur => [
            (-1, -1, 1),
            (0, -1, 1),
            (1, -1, 1),
            (-1, 0, 1),
            (0, 0, 1),
            (1, 0, 1),
            (-1, 1, 1),
            (0, 1, 1),
            (1, 1, 1),
        ],
        FilterKind::Sharpen => [
            (-1, -1, 0),
            (0, -1, -1),
            (1, -1, 0),
            (-1, 0, -1),
            (0, 0, 5),
            (1, 0, -1),
            (-1, 1, 0),
            (0, 1, -1),
            (1, 1, 0),
        ],
    };
    for p in region.points() {
        if !frame.is_opaque(p, transparency) {
            continue;
        }
        let (mut r, mut g, mut b, mut wsum) = (0i32, 0i32, 0i32, 0i32);
        for &(dx, dy, w) in &kernel {
            let q = Point::new(p.x + dx, p.y + dy);
            // Les voisins absents ou transparents sont remplacés par le
            // pixel central (bord « étendu »), ce qui évite d'assombrir.
            let src = if frame.is_opaque(q, transparency) {
                q
            } else {
                p
            };
            let Some(v) = frame.pixels.get(src) else {
                continue;
            };
            let c = to_rgba(v);
            r += w * c.r as i32;
            g += w * c.g as i32;
            b += w * c.b as i32;
            wsum += w;
        }
        if wsum == 0 {
            continue;
        }
        let clamp = |v: i32| (v / wsum).clamp(0, 255) as u8;
        let alpha = frame.pixels.get(p).map_or(255, |v| to_rgba(v).a);
        let new = quantize(Rgba8::new(clamp(r), clamp(g), clamp(b), alpha));
        out.pixels.set(p, new);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::nearest_index;
    use crate::frame::Ink;
    use crate::geom::Size;

    const PAL: [Rgba8; 3] = [Rgba8::BLACK, Rgba8::rgb(128, 128, 128), Rgba8::WHITE];

    fn to_rgba(v: Px) -> Rgba8 {
        PAL[v as usize]
    }
    fn quantize(c: Rgba8) -> Px {
        nearest_index(&PAL, c).unwrap_or(0) as Px
    }

    #[test]
    fn blur_stays_in_palette() {
        let mut f = Frame::new(Size::new(5, 5), 0).unwrap();
        for x in 2..5 {
            for y in 0..5 {
                f.paint(Point::new(x, y), Ink::Color(2), Transparency::None);
            }
        }
        let out = apply_filter(
            &f,
            f.size().rect(),
            FilterKind::Blur,
            Transparency::None,
            to_rgba,
            quantize,
        );
        assert!(out.pixels.data().iter().all(|&v| v < 3));
        // La frontière devient grise.
        assert_eq!(out.pixels.get(Point::new(2, 2)), Some(1));
        assert_eq!(out.pixels.get(Point::new(0, 2)), Some(0));
    }

    #[test]
    fn sharpen_uniform_is_identity_and_transparent_untouched() {
        let mut f = Frame::new(Size::new(4, 4), 1).unwrap();
        f.paint(Point::new(0, 0), Ink::Erase, Transparency::Mask);
        let out = apply_filter(
            &f,
            Rect::new(0, 0, 4, 4),
            FilterKind::Sharpen,
            Transparency::Mask,
            to_rgba,
            quantize,
        );
        assert_eq!(out, f);
    }
}
