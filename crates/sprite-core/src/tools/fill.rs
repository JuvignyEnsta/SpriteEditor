//! Remplissage de zone (« pot de peinture »).
//!
//! La zone est l'ensemble connexe (4- ou 8-connexité) des pixels ayant la
//! même **encre visible** que le pixel de départ : même valeur *et* même état
//! d'opacité. Ainsi un pixel transparent n'est pas confondu avec un pixel
//! opaque de même valeur sous-jacente.

use crate::frame::{Frame, Transparency};
use crate::geom::Point;

/// Connexité du remplissage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Connectivity {
    /// Voisins horizontaux et verticaux.
    #[default]
    Four,
    /// Voisins incluant les diagonales.
    Eight,
}

/// Retourne les points de la zone à remplir depuis `start` (vide si hors
/// limites).
pub fn flood_region(
    frame: &Frame,
    start: Point,
    transparency: Transparency,
    connectivity: Connectivity,
) -> Vec<Point> {
    let Some(target) = frame.ink_at(start, transparency) else {
        return Vec::new();
    };
    let size = frame.size();
    let mut visited = vec![false; size.area()];
    let mut stack = vec![start];
    let mut out = Vec::new();
    let neighbours: &[(i32, i32)] = match connectivity {
        Connectivity::Four => &[(1, 0), (-1, 0), (0, 1), (0, -1)],
        Connectivity::Eight => &[
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ],
    };
    while let Some(p) = stack.pop() {
        let Some(i) = frame.pixels.index_of(p) else {
            continue;
        };
        if visited[i] || frame.ink_at(p, transparency) != Some(target) {
            continue;
        }
        visited[i] = true;
        out.push(p);
        for &(dx, dy) in neighbours {
            stack.push(p.offset(dx, dy));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Ink;
    use crate::geom::Size;
    use crate::tools::{paint_points, shapes::rect_outline};

    #[test]
    fn fill_inside_box_only() {
        let mut f = Frame::new(Size::new(10, 10), 0).unwrap();
        paint_points(
            &mut f,
            rect_outline(Point::new(2, 2), Point::new(7, 7)),
            Ink::Color(1),
            Transparency::None,
        );
        let inside = flood_region(&f, Point::new(4, 4), Transparency::None, Connectivity::Four);
        assert_eq!(inside.len(), 16);
        let outside = flood_region(&f, Point::new(0, 0), Transparency::None, Connectivity::Four);
        assert_eq!(outside.len(), 100 - 36);
    }

    #[test]
    fn transparent_and_opaque_are_distinct() {
        let mut f = Frame::new(Size::new(4, 1), 3).unwrap();
        f.paint(Point::new(2, 0), Ink::Erase, Transparency::Mask);
        let r = flood_region(&f, Point::new(0, 0), Transparency::Mask, Connectivity::Four);
        assert_eq!(r.len(), 2);
    }

    #[test]
    fn eight_connectivity_crosses_diagonals() {
        let mut f = Frame::new(Size::new(3, 3), 0).unwrap();
        for p in [
            Point::new(1, 0),
            Point::new(0, 1),
            Point::new(2, 1),
            Point::new(1, 2),
        ] {
            f.paint(p, Ink::Color(1), Transparency::None);
        }
        let four = flood_region(&f, Point::new(0, 0), Transparency::None, Connectivity::Four);
        let eight = flood_region(
            &f,
            Point::new(0, 0),
            Transparency::None,
            Connectivity::Eight,
        );
        assert_eq!(four.len(), 1);
        assert_eq!(eight.len(), 5);
    }
}
