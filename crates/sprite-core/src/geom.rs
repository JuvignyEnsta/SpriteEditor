//! Géométrie entière.
//!
//! Convention de coordonnées utilisée dans tout le projet : l'origine `(0, 0)`
//! est le **coin supérieur gauche**, `x` croît vers la droite et `y` vers le
//! bas. Les unités sont des **pixels logiques** du mode cible (un pixel logique
//! peut être affiché plus large que haut, voir le ratio de pixel du profil
//! matériel).

use serde::{Deserialize, Serialize};

/// Dimension maximale (en pixels logiques) acceptée pour un sprite ou une
/// planche. Protège contre les allocations aberrantes lors du chargement de
/// fichiers corrompus.
pub const MAX_DIMENSION: u32 = 8192;

/// Point en pixels logiques (peut être négatif, par ex. hors canevas).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Point {
    /// Abscisse, croissante vers la droite.
    pub x: i32,
    /// Ordonnée, croissante vers le bas.
    pub y: i32,
}

impl Point {
    /// Construit un point.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Translation par `(dx, dy)`.
    pub const fn offset(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }
}

/// Taille en pixels logiques. Une taille valide pour un sprite a
/// `width ≥ 1` et `height ≥ 1` (voir [`Size::is_valid`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Size {
    /// Largeur en pixels logiques.
    pub width: u32,
    /// Hauteur en pixels logiques.
    pub height: u32,
}

impl Size {
    /// Construit une taille.
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Nombre de pixels (`width × height`).
    pub const fn area(self) -> usize {
        self.width as usize * self.height as usize
    }

    /// Vrai si la taille est non nulle et ne dépasse pas [`MAX_DIMENSION`].
    pub const fn is_valid(self) -> bool {
        self.width >= 1
            && self.height >= 1
            && self.width <= MAX_DIMENSION
            && self.height <= MAX_DIMENSION
    }

    /// Vrai si `p` est à l'intérieur de `[0, width) × [0, height)`.
    pub const fn contains(self, p: Point) -> bool {
        p.x >= 0 && p.y >= 0 && (p.x as u32) < self.width && (p.y as u32) < self.height
    }

    /// Rectangle couvrant toute la taille, à l'origine.
    pub const fn rect(self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }
}

/// Rectangle aligné sur les axes : `[x, x + width) × [y, y + height)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Rect {
    /// Abscisse du coin supérieur gauche.
    pub x: i32,
    /// Ordonnée du coin supérieur gauche.
    pub y: i32,
    /// Largeur (0 = rectangle vide).
    pub width: u32,
    /// Hauteur (0 = rectangle vide).
    pub height: u32,
}

impl Rect {
    /// Construit un rectangle.
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Rectangle englobant deux coins **inclus** (ordre indifférent).
    ///
    /// ```
    /// use sprite_core::{Point, Rect};
    /// let r = Rect::from_corners(Point::new(3, 4), Point::new(1, 2));
    /// assert_eq!(r, Rect::new(1, 2, 3, 3));
    /// ```
    pub fn from_corners(a: Point, b: Point) -> Self {
        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
        let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
        Self::new(x0, y0, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32)
    }

    /// Abscisse exclusive du bord droit.
    pub const fn right(self) -> i32 {
        self.x + self.width as i32
    }

    /// Ordonnée exclusive du bord inférieur.
    pub const fn bottom(self) -> i32 {
        self.y + self.height as i32
    }

    /// Vrai si le rectangle ne contient aucun pixel.
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Taille du rectangle.
    pub const fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    /// Vrai si `p` appartient au rectangle.
    pub const fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.right() && p.y < self.bottom()
    }

    /// Intersection de deux rectangles, `None` si elle est vide.
    pub fn intersect(self, other: Rect) -> Option<Rect> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32))
    }

    /// Itère sur tous les points du rectangle, ligne par ligne.
    pub fn points(self) -> impl Iterator<Item = Point> {
        let (x0, x1) = (self.x, self.right());
        (self.y..self.bottom()).flat_map(move |y| (x0..x1).map(move |x| Point::new(x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_intersection() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.intersect(b), Some(Rect::new(5, 5, 5, 5)));
        assert_eq!(a.intersect(Rect::new(10, 0, 2, 2)), None);
    }

    #[test]
    fn size_contains_bounds() {
        let s = Size::new(4, 3);
        assert!(s.contains(Point::new(3, 2)));
        assert!(!s.contains(Point::new(4, 0)));
        assert!(!s.contains(Point::new(-1, 0)));
        assert_eq!(s.rect().points().count(), 12);
    }
}
