//! Presse-papiers de pixels (copier/couper/coller une sélection
//! rectangulaire).

use crate::error::CoreError;
use crate::frame::{Frame, Ink, Px, Transparency};
use crate::geom::{Point, Rect};
use crate::raster::Raster;

/// Contenu copié : valeurs et opacité de chaque pixel.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// Valeurs de pixels.
    pub pixels: Raster<Px>,
    /// Opacité (`true` = pixel collé).
    pub opaque: Raster<bool>,
}

impl Clip {
    /// Copie la zone `rect` de la frame (rognée). `None` si la zone est vide.
    pub fn copy(frame: &Frame, rect: Rect, transparency: Transparency) -> Option<Clip> {
        let r = rect.intersect(frame.size().rect())?;
        let pixels = frame.pixels.crop(r)?;
        let opaque = Raster::from_fn(r.size(), |p| {
            frame.is_opaque(p.offset(r.x, r.y), transparency)
        })
        .ok()?;
        Some(Clip { pixels, opaque })
    }

    /// Colle le contenu avec son coin supérieur gauche en `at`. Les pixels
    /// transparents du presse-papiers ne modifient pas la destination.
    /// Retourne le nombre de pixels modifiés.
    pub fn paste(&self, frame: &mut Frame, at: Point, transparency: Transparency) -> usize {
        let mut n = 0;
        for p in self.pixels.size().rect().points() {
            if self.opaque.get(p) != Some(true) {
                continue;
            }
            if let Some(v) = self.pixels.get(p)
                && frame.paint(p.offset(at.x, at.y), Ink::Color(v), transparency)
            {
                n += 1;
            }
        }
        n
    }

    /// Efface la zone `rect` de la frame (pour « couper »).
    pub fn clear(frame: &mut Frame, rect: Rect, transparency: Transparency) {
        for p in rect.points() {
            frame.paint(p, Ink::Erase, transparency);
        }
    }

    /// Construit un clip à partir de pixels entièrement opaques.
    ///
    /// # Erreurs
    /// Taille invalide.
    pub fn from_pixels(pixels: Raster<Px>) -> Result<Clip, CoreError> {
        let opaque = Raster::new(pixels.size(), true)?;
        Ok(Clip { pixels, opaque })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Size;

    #[test]
    fn copy_paste_respects_transparency() {
        let mut src = Frame::new(Size::new(4, 4), 2).unwrap();
        src.paint(Point::new(1, 1), Ink::Erase, Transparency::Index(0));
        let clip = Clip::copy(&src, Rect::new(0, 0, 2, 2), Transparency::Index(0)).unwrap();
        let mut dst = Frame::new(Size::new(4, 4), 7).unwrap();
        assert_eq!(
            clip.paste(&mut dst, Point::new(2, 2), Transparency::Index(0)),
            3
        );
        assert_eq!(dst.pixels.get(Point::new(3, 3)), Some(7));
        assert_eq!(dst.pixels.get(Point::new(2, 2)), Some(2));
        assert!(Clip::copy(&src, Rect::new(10, 10, 2, 2), Transparency::None).is_none());
    }
}
