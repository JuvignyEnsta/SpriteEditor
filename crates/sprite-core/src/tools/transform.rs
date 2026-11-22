//! Transformations géométriques de frames.
//!
//! Toutes les transformations utilisent le **plus proche voisin** : aucune
//! couleur nouvelle n'est créée, donc les index de palette restent valides et
//! les contraintes de couleur ne sont jamais violées par interpolation. Les
//! pixels « découverts » (décalage sans bouclage, rotation) sont effacés
//! selon le modèle de [`Transparency`] du mode.

use crate::error::CoreError;
use crate::frame::{Frame, Ink, Transparency};
use crate::geom::{Point, Size};

/// Point d'ancrage pour l'agrandissement/rognage du canevas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anchor {
    /// Coin supérieur gauche fixe.
    #[default]
    TopLeft,
    /// Centre fixe.
    Center,
    /// Bas-centre fixe (pratique pour des personnages posés au sol).
    BottomCenter,
}

/// Construit une frame de même métadonnées que `src` en évaluant, pour chaque
/// pixel de destination, le point source (`None` = pixel effacé).
fn remap(
    src: &Frame,
    size: Size,
    transparency: Transparency,
    mut source_of: impl FnMut(Point) -> Option<Point>,
) -> Result<Frame, CoreError> {
    let mut out = Frame::new(size, 0)?;
    out.duration_ms = src.duration_ms;
    out.events = src.events.clone();
    if src.mask.is_some() {
        out.ensure_mask();
    }
    for p in size.rect().points() {
        match source_of(p).filter(|s| src.size().contains(*s)) {
            Some(s) => {
                if let Some(v) = src.pixels.get(s) {
                    out.pixels.set(p, v);
                }
                if let (Some(dst), Some(m)) = (out.mask.as_mut(), src.mask.as_ref()) {
                    dst.set(p, m.get(s).unwrap_or(true));
                }
            }
            None => {
                out.paint(p, Ink::Erase, transparency);
            }
        }
    }
    Ok(out)
}

/// Décale le contenu de `(dx, dy)` pixels. Avec `wrap`, ce qui sort d'un côté
/// rentre de l'autre ; sinon les pixels découverts sont effacés.
///
/// # Erreurs
/// Aucune en pratique (taille conservée) ; propagées par sécurité.
pub fn shift(
    f: &Frame,
    dx: i32,
    dy: i32,
    wrap: bool,
    transparency: Transparency,
) -> Result<Frame, CoreError> {
    let s = f.size();
    let (w, h) = (s.width as i32, s.height as i32);
    remap(f, s, transparency, |p| {
        let (sx, sy) = (p.x - dx, p.y - dy);
        if wrap {
            Some(Point::new(sx.rem_euclid(w), sy.rem_euclid(h)))
        } else {
            Some(Point::new(sx, sy))
        }
    })
}

/// Miroir horizontal (gauche ↔ droite).
///
/// # Erreurs
/// Propagées par sécurité.
pub fn flip_horizontal(f: &Frame) -> Result<Frame, CoreError> {
    let w = f.size().width as i32;
    remap(f, f.size(), Transparency::None, |p| {
        Some(Point::new(w - 1 - p.x, p.y))
    })
}

/// Miroir vertical (haut ↔ bas).
///
/// # Erreurs
/// Propagées par sécurité.
pub fn flip_vertical(f: &Frame) -> Result<Frame, CoreError> {
    let h = f.size().height as i32;
    remap(f, f.size(), Transparency::None, |p| {
        Some(Point::new(p.x, h - 1 - p.y))
    })
}

/// Rotation exacte d'un quart de tour (sens horaire si `clockwise`). La
/// taille est transposée.
///
/// # Erreurs
/// Propagées par sécurité.
pub fn rotate_quarter(f: &Frame, clockwise: bool) -> Result<Frame, CoreError> {
    let s = f.size();
    let (w, h) = (s.width as i32, s.height as i32);
    remap(f, Size::new(s.height, s.width), Transparency::None, |p| {
        Some(if clockwise {
            Point::new(p.y, h - 1 - p.x)
        } else {
            Point::new(w - 1 - p.y, p.x)
        })
    })
}

/// Rotation d'un angle quelconque (degrés, sens horaire à l'écran) autour du
/// centre, au plus proche voisin, taille conservée.
///
/// # Erreurs
/// Propagées par sécurité.
pub fn rotate(f: &Frame, angle_deg: f64, transparency: Transparency) -> Result<Frame, CoreError> {
    let s = f.size();
    let cx = (s.width as f64 - 1.0) / 2.0;
    let cy = (s.height as f64 - 1.0) / 2.0;
    let (sin, cos) = (-angle_deg).to_radians().sin_cos();
    remap(f, s, transparency, |p| {
        let (x, y) = (p.x as f64 - cx, p.y as f64 - cy);
        Some(Point::new(
            (cx + x * cos - y * sin).round() as i32,
            (cy + x * sin + y * cos).round() as i32,
        ))
    })
}

/// Change la taille du canevas sans mise à l'échelle (rognage ou ajout de
/// pixels effacés), selon l'ancre.
///
/// # Erreurs
/// Taille invalide.
pub fn resize_canvas(
    f: &Frame,
    size: Size,
    anchor: Anchor,
    transparency: Transparency,
) -> Result<Frame, CoreError> {
    let old = f.size();
    let dw = size.width as i32 - old.width as i32;
    let dh = size.height as i32 - old.height as i32;
    let (ox, oy) = match anchor {
        Anchor::TopLeft => (0, 0),
        Anchor::Center => (dw / 2, dh / 2),
        Anchor::BottomCenter => (dw / 2, dh),
    };
    remap(f, size, transparency, |p| {
        Some(Point::new(p.x - ox, p.y - oy))
    })
}

/// Mise à l'échelle au plus proche voisin vers `size`.
///
/// # Erreurs
/// Taille invalide.
pub fn scale_nearest(f: &Frame, size: Size) -> Result<Frame, CoreError> {
    let old = f.size();
    remap(f, size, Transparency::None, |p| {
        Some(Point::new(
            (p.x as u64 * old.width as u64 / size.width as u64) as i32,
            (p.y as u64 * old.height as u64 / size.height as u64) as i32,
        ))
    })
}

/// Applique `op` à chaque frame d'une liste (utile pour transformer toute une
/// animation de manière cohérente).
///
/// # Erreurs
/// Première erreur rencontrée.
pub fn map_frames(
    frames: &[Frame],
    mut op: impl FnMut(&Frame) -> Result<Frame, CoreError>,
) -> Result<Vec<Frame>, CoreError> {
    frames.iter().map(&mut op).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Raster;

    fn numbered(w: u32, h: u32) -> Frame {
        let px = Raster::from_fn(Size::new(w, h), |p| (p.y * w as i32 + p.x) as u32 + 1).unwrap();
        Frame::from_parts(px, None).unwrap()
    }

    #[test]
    fn shift_wrap_and_clear() {
        let f = numbered(3, 1);
        let w = shift(&f, 1, 0, true, Transparency::None).unwrap();
        assert_eq!(w.pixels.data(), &[3, 1, 2]);
        let c = shift(&f, 1, 0, false, Transparency::Index(9)).unwrap();
        assert_eq!(c.pixels.data(), &[9, 1, 2]);
        let m = shift(&f, -2, 0, false, Transparency::Mask).unwrap();
        assert_eq!(m.mask.as_ref().unwrap().data(), &[true, false, false]);
    }

    #[test]
    fn flips_are_involutions() {
        let f = numbered(4, 3);
        assert_eq!(flip_horizontal(&flip_horizontal(&f).unwrap()).unwrap(), f);
        assert_eq!(flip_vertical(&flip_vertical(&f).unwrap()).unwrap(), f);
        assert_eq!(flip_horizontal(&f).unwrap().pixels.row(0), &[4, 3, 2, 1]);
    }

    #[test]
    fn quarter_rotations() {
        let f = numbered(3, 2); // 1 2 3 / 4 5 6
        let cw = rotate_quarter(&f, true).unwrap();
        assert_eq!(cw.size(), Size::new(2, 3));
        assert_eq!(cw.pixels.data(), &[4, 1, 5, 2, 6, 3]);
        let back = rotate_quarter(&cw, false).unwrap();
        assert_eq!(back, f);
    }

    #[test]
    fn rotate_zero_and_180() {
        let f = numbered(5, 5);
        assert_eq!(rotate(&f, 0.0, Transparency::None).unwrap(), f);
        let r = rotate(&f, 180.0, Transparency::None).unwrap();
        assert_eq!(r.pixels.get(Point::new(0, 0)), Some(25));
    }

    #[test]
    fn rotation_never_creates_new_values() {
        let f = numbered(6, 4);
        let r = rotate(&f, 33.0, Transparency::Index(0)).unwrap();
        assert!(r.pixels.data().iter().all(|&v| v <= 24));
    }

    #[test]
    fn resize_and_scale() {
        let f = numbered(2, 2);
        let big =
            resize_canvas(&f, Size::new(4, 4), Anchor::Center, Transparency::Index(0)).unwrap();
        assert_eq!(big.pixels.row(1), &[0, 1, 2, 0]);
        let s = scale_nearest(&f, Size::new(4, 4)).unwrap();
        assert_eq!(s.pixels.row(0), &[1, 1, 2, 2]);
        assert_eq!(s.pixels.row(3), &[3, 3, 4, 4]);
        let bc = resize_canvas(
            &f,
            Size::new(2, 3),
            Anchor::BottomCenter,
            Transparency::Index(0),
        )
        .unwrap();
        assert_eq!(bc.pixels.row(0), &[0, 0]);
    }
}
