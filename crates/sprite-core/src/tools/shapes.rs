//! Tracés géométriques entiers.
//!
//! Tous les algorithmes travaillent en coordonnées entières et retournent des
//! points **uniques**, dans un ordre déterministe. Les angles sont exprimés en
//! degrés, 0° vers la droite, croissants dans le **sens horaire à l'écran**
//! (l'axe `y` étant orienté vers le bas).

use crate::geom::{Point, Rect};
use std::collections::HashSet;

/// Supprime les doublons en conservant l'ordre de première apparition.
pub fn dedup(points: impl IntoIterator<Item = Point>) -> Vec<Point> {
    let mut seen = HashSet::new();
    points.into_iter().filter(|p| seen.insert(*p)).collect()
}

/// Segment de Bresenham de `a` à `b` inclus (tous octants).
///
/// ```
/// use sprite_core::{Point, tools::shapes::line};
/// let pts = line(Point::new(0, 0), Point::new(3, 1));
/// assert_eq!(pts.len(), 4);
/// assert_eq!(pts[0], Point::new(0, 0));
/// assert_eq!(pts[3], Point::new(3, 1));
/// ```
pub fn line(a: Point, b: Point) -> Vec<Point> {
    let dx = (b.x - a.x).abs();
    let dy = -(b.y - a.y).abs();
    let sx = if a.x < b.x { 1 } else { -1 };
    let sy = if a.y < b.y { 1 } else { -1 };
    let mut err = dx + dy;
    let (mut x, mut y) = (a.x, a.y);
    let mut out = Vec::with_capacity((dx.max(-dy) + 1) as usize);
    loop {
        out.push(Point::new(x, y));
        if x == b.x && y == b.y {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    out
}

/// Ligne brisée passant par `vertices` (ouverte).
pub fn polyline(vertices: &[Point]) -> Vec<Point> {
    match vertices {
        [] => Vec::new(),
        [p] => vec![*p],
        _ => dedup(vertices.windows(2).flat_map(|w| line(w[0], w[1]))),
    }
}

/// Polygone fermé (contour).
pub fn polygon_outline(vertices: &[Point]) -> Vec<Point> {
    if vertices.len() < 3 {
        return polyline(vertices);
    }
    let mut closed = vertices.to_vec();
    closed.push(vertices[0]);
    polyline(&closed)
}

/// Polygone plein (règle pair-impair, échantillonnage au centre des pixels),
/// contour inclus.
pub fn polygon_filled(vertices: &[Point]) -> Vec<Point> {
    let mut out = polygon_outline(vertices);
    if vertices.len() < 3 {
        return out;
    }
    let y_min = vertices.iter().map(|p| p.y).min().unwrap_or(0);
    let y_max = vertices.iter().map(|p| p.y).max().unwrap_or(0);
    for y in y_min..=y_max {
        let yc = y as f64 + 0.5;
        let mut xs: Vec<f64> = Vec::new();
        for i in 0..vertices.len() {
            let a = vertices[i];
            let b = vertices[(i + 1) % vertices.len()];
            let (ay, by) = (a.y as f64 + 0.5, b.y as f64 + 0.5);
            if (ay <= yc && by > yc) || (by <= yc && ay > yc) {
                let t = (yc - ay) / (by - ay);
                xs.push(a.x as f64 + 0.5 + t * (b.x - a.x) as f64);
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.chunks_exact(2) {
            let x0 = (pair[0] - 0.5).ceil() as i32;
            let x1 = (pair[1] - 0.5).floor() as i32;
            out.extend((x0..=x1).map(|x| Point::new(x, y)));
        }
    }
    dedup(out)
}

/// Sommets d'un polygone régulier de `sides ≥ 3` côtés, de centre `center`,
/// de rayon `radius` (distance centre-sommet) et de rotation `rotation_deg`.
pub fn regular_polygon_vertices(
    center: Point,
    radius: f64,
    sides: u32,
    rotation_deg: f64,
) -> Vec<Point> {
    let sides = sides.max(3);
    (0..sides)
        .map(|i| {
            let a = (rotation_deg + 360.0 * i as f64 / sides as f64).to_radians();
            Point::new(
                (center.x as f64 + radius * a.cos()).round() as i32,
                (center.y as f64 + radius * a.sin()).round() as i32,
            )
        })
        .collect()
}

/// Contour de rectangle défini par deux coins inclus.
pub fn rect_outline(a: Point, b: Point) -> Vec<Point> {
    let r = Rect::from_corners(a, b);
    let (x0, y0, x1, y1) = (r.x, r.y, r.right() - 1, r.bottom() - 1);
    polygon_outline(&[
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ])
}

/// Rectangle plein défini par deux coins inclus.
pub fn rect_filled(a: Point, b: Point) -> Vec<Point> {
    Rect::from_corners(a, b).points().collect()
}

/// Contour d'ellipse inscrite dans le rectangle de coins `a` et `b`
/// (algorithme du point milieu généralisé aux tailles paires/impaires,
/// variante d'A. Zingl).
pub fn ellipse_outline(a: Point, b: Point) -> Vec<Point> {
    let mut out = Vec::new();
    ellipse_impl(a, b, |x0, x1, y| {
        out.push(Point::new(x0, y));
        out.push(Point::new(x1, y));
    });
    dedup(out)
}

/// Ellipse pleine inscrite dans le rectangle de coins `a` et `b`.
pub fn ellipse_filled(a: Point, b: Point) -> Vec<Point> {
    let mut out = Vec::new();
    ellipse_impl(a, b, |x0, x1, y| {
        out.extend((x0..=x1).map(|x| Point::new(x, y)));
    });
    dedup(out)
}

/// Cercle de centre `c` et de rayon `r ≥ 0` (contour).
pub fn circle_outline(c: Point, r: i32) -> Vec<Point> {
    let r = r.max(0);
    ellipse_outline(c.offset(-r, -r), c.offset(r, r))
}

/// Disque de centre `c` et de rayon `r ≥ 0`.
pub fn circle_filled(c: Point, r: i32) -> Vec<Point> {
    let r = r.max(0);
    ellipse_filled(c.offset(-r, -r), c.offset(r, r))
}

/// Arc de cercle de centre `c`, rayon `r`, de `start_deg` à `end_deg` (sens
/// horaire à l'écran). Si `end_deg < start_deg`, l'arc passe par 0°.
pub fn arc(c: Point, r: i32, start_deg: f64, end_deg: f64) -> Vec<Point> {
    let r = r.max(0) as f64;
    let mut span = end_deg - start_deg;
    if span < 0.0 {
        span += 360.0;
    }
    span = span.min(360.0);
    // Pas angulaire assez fin pour ne pas laisser de trou (≈ ½ pixel).
    let steps = ((span.to_radians() * r * 2.0).ceil() as usize).max(1);
    let pts: Vec<Point> = (0..=steps)
        .map(|i| {
            let a = (start_deg + span * i as f64 / steps as f64).to_radians();
            Point::new(
                (c.x as f64 + r * a.cos()).round() as i32,
                (c.y as f64 + r * a.sin()).round() as i32,
            )
        })
        .collect();
    polyline(&pts)
}

/// Noyau de tracé d'ellipse : appelle `span(x_gauche, x_droite, y)` pour
/// chaque ligne de l'ellipse (deux lignes symétriques à chaque pas).
fn ellipse_impl(a: Point, b: Point, mut span: impl FnMut(i32, i32, i32)) {
    let (mut x0, mut x1) = (a.x.min(b.x) as i64, a.x.max(b.x) as i64);
    let (mut y0, mut y1) = (a.y.min(b.y) as i64, a.y.max(b.y) as i64);
    let w = x1 - x0;
    let h = y1 - y0;
    let b1 = h & 1;
    let mut dx = 4 * (1 - w) * h * h;
    let mut dy = 4 * (b1 + 1) * w * w;
    let mut err = dx + dy + b1 * w * w;
    y0 += (h + 1) / 2;
    y1 = y0 - b1;
    let a8 = 8 * w * w;
    let b8 = 8 * h * h;
    loop {
        span(x0 as i32, x1 as i32, y0 as i32);
        span(x0 as i32, x1 as i32, y1 as i32);
        let e2 = 2 * err;
        if e2 <= dy {
            y0 += 1;
            y1 -= 1;
            dy += a8;
            err += dy;
        }
        if e2 >= dx || 2 * err > dy {
            x0 += 1;
            x1 -= 1;
            dx += b8;
            err += dx;
        }
        if x0 > x1 {
            break;
        }
    }
    // Ellipses très aplaties : termine les pointes.
    while y0 - y1 <= h {
        span((x0 - 1) as i32, (x0 - 1) as i32, y0 as i32);
        span((x1 + 1) as i32, (x1 + 1) as i32, y0 as i32);
        span((x0 - 1) as i32, (x0 - 1) as i32, y1 as i32);
        span((x1 + 1) as i32, (x1 + 1) as i32, y1 as i32);
        y0 += 1;
        y1 -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn line_is_connected_and_symmetric() {
        let l = line(Point::new(0, 0), Point::new(7, 3));
        assert_eq!(l.len(), 8);
        for w in l.windows(2) {
            assert!((w[0].x - w[1].x).abs() <= 1 && (w[0].y - w[1].y).abs() <= 1);
        }
        let mut r = line(Point::new(7, 3), Point::new(0, 0));
        r.reverse();
        assert_eq!(r.len(), l.len());
    }

    #[test]
    fn rect_counts() {
        assert_eq!(rect_outline(Point::new(0, 0), Point::new(3, 2)).len(), 10);
        assert_eq!(rect_filled(Point::new(3, 2), Point::new(0, 0)).len(), 12);
        assert_eq!(rect_outline(Point::new(1, 1), Point::new(1, 1)).len(), 1);
    }

    #[test]
    fn circle_is_symmetric_and_within_radius() {
        let c = Point::new(10, 10);
        let pts = circle_outline(c, 5);
        let set: HashSet<_> = pts.iter().copied().collect();
        for p in &pts {
            let (dx, dy) = (p.x - c.x, p.y - c.y);
            assert!(set.contains(&Point::new(c.x - dx, c.y + dy)));
            assert!(set.contains(&Point::new(c.x + dx, c.y - dy)));
            let d = ((dx * dx + dy * dy) as f64).sqrt();
            assert!((d - 5.0).abs() < 1.0, "point {p:?} à distance {d}");
        }
        assert!(set.contains(&Point::new(15, 10)));
        assert!(set.contains(&Point::new(10, 5)));
    }

    #[test]
    fn filled_disc_contains_outline() {
        let c = Point::new(0, 0);
        let fill: HashSet<_> = circle_filled(c, 4).into_iter().collect();
        assert!(circle_outline(c, 4).iter().all(|p| fill.contains(p)));
        assert!(fill.contains(&c));
        assert!(!fill.contains(&Point::new(4, 4)));
    }

    #[test]
    fn ellipse_bounding_box() {
        let pts = ellipse_outline(Point::new(0, 0), Point::new(9, 4));
        assert_eq!(pts.iter().map(|p| p.x).min(), Some(0));
        assert_eq!(pts.iter().map(|p| p.x).max(), Some(9));
        assert_eq!(pts.iter().map(|p| p.y).min(), Some(0));
        assert_eq!(pts.iter().map(|p| p.y).max(), Some(4));
    }

    #[test]
    fn polygon_fill_square() {
        let sq = [
            Point::new(0, 0),
            Point::new(4, 0),
            Point::new(4, 4),
            Point::new(0, 4),
        ];
        assert_eq!(polygon_filled(&sq).len(), 25);
        assert_eq!(polygon_outline(&sq).len(), 16);
    }

    #[test]
    fn regular_hexagon() {
        let v = regular_polygon_vertices(Point::new(0, 0), 10.0, 6, 0.0);
        assert_eq!(v.len(), 6);
        assert_eq!(v[0], Point::new(10, 0));
        assert_eq!(v[3], Point::new(-10, 0));
    }

    #[test]
    fn arc_quarter() {
        let a = arc(Point::new(0, 0), 8, 0.0, 90.0);
        assert_eq!(a.first(), Some(&Point::new(8, 0)));
        assert_eq!(a.last(), Some(&Point::new(0, 8)));
        assert!(a.iter().all(|p| p.x >= 0 && p.y >= 0));
    }

    proptest! {
        #[test]
        fn line_endpoints_and_length(x0 in -50i32..50, y0 in -50i32..50, x1 in -50i32..50, y1 in -50i32..50) {
            let l = line(Point::new(x0, y0), Point::new(x1, y1));
            prop_assert_eq!(l[0], Point::new(x0, y0));
            prop_assert_eq!(*l.last().unwrap(), Point::new(x1, y1));
            prop_assert_eq!(l.len() as i32, (x1 - x0).abs().max((y1 - y0).abs()) + 1);
        }

        #[test]
        fn ellipse_points_unique_and_in_box(x0 in 0i32..30, y0 in 0i32..30, w in 0i32..30, h in 0i32..30) {
            let pts = ellipse_filled(Point::new(x0, y0), Point::new(x0 + w, y0 + h));
            let r = Rect::from_corners(Point::new(x0, y0), Point::new(x0 + w, y0 + h));
            prop_assert!(pts.iter().all(|p| r.contains(*p)));
            let set: HashSet<_> = pts.iter().collect();
            prop_assert_eq!(set.len(), pts.len());
        }
    }
}
