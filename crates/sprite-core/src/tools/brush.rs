//! Pinceaux : élargissement d'un tracé d'un pixel en tracé épais.

use crate::geom::Point;
use crate::tools::shapes::{circle_filled, dedup};

/// Forme de la pointe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BrushShape {
    /// Carré de côté `size`.
    #[default]
    Square,
    /// Disque de diamètre ≈ `size`.
    Round,
}

/// Pinceau : forme et taille (≥ 1 pixel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Brush {
    /// Forme.
    pub shape: BrushShape,
    /// Taille en pixels (1 = pixel unique).
    pub size: u32,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            shape: BrushShape::Square,
            size: 1,
        }
    }
}

impl Brush {
    /// Décalages relatifs couverts par la pointe, centrés sur `(0, 0)`.
    pub fn footprint(&self) -> Vec<Point> {
        let size = self.size.max(1) as i32;
        if size == 1 {
            return vec![Point::new(0, 0)];
        }
        match self.shape {
            BrushShape::Square => {
                let lo = -(size - 1) / 2;
                (lo..lo + size)
                    .flat_map(|y| (lo..lo + size).map(move |x| Point::new(x, y)))
                    .collect()
            }
            BrushShape::Round => circle_filled(Point::new(0, 0), (size - 1) / 2 + (size - 1) % 2),
        }
    }

    /// Tamponne la pointe sur chaque point du tracé.
    pub fn stamp(&self, path: &[Point]) -> Vec<Point> {
        let fp = self.footprint();
        dedup(
            path.iter()
                .flat_map(|p| fp.iter().map(move |o| p.offset(o.x, o.y))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footprints() {
        assert_eq!(Brush::default().footprint().len(), 1);
        let sq = Brush {
            shape: BrushShape::Square,
            size: 3,
        };
        assert_eq!(sq.footprint().len(), 9);
        let round = Brush {
            shape: BrushShape::Round,
            size: 5,
        };
        let fp = round.footprint();
        assert!(fp.contains(&Point::new(0, 0)));
        assert!(fp.contains(&Point::new(2, 0)));
        assert!(!fp.contains(&Point::new(2, 2)));
    }

    #[test]
    fn stamp_dedups() {
        let b = Brush {
            shape: BrushShape::Square,
            size: 2,
        };
        let pts = b.stamp(&[Point::new(0, 0), Point::new(1, 0)]);
        assert_eq!(pts.len(), 6);
    }
}
