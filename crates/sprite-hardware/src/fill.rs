//! Mode remplissage de l'Apple IIGS (« fill mode », bit 5 du SCB d'une
//! ligne, mode 320 seulement).
//!
//! Règle (référence `iigs-fill`, voir `docs/hardware/verification.md`) :
//! sur une ligne en remplissage, un point d'index **0** n'affiche pas
//! l'entrée 0 de la palette mais **la couleur du point de gauche** (qui peut
//! lui-même être un point 0, d'où des aplats : seuls les bords sont
//! dessinés).
//!
//! Modèle de l'éditeur : l'index 0 d'un sprite est un point de remplissage ;
//! son affichage se calcule de gauche à droite sur la ligne. Le premier
//! point opaque d'une suite (bord gauche du sprite, ou après un point
//! transparent) ne peut pas valoir 0 : son voisin de gauche est le décor,
//! inconnu (diagnostic `fill.start`).

use crate::context::{ColorContext, INVALID_COLOR};
use sprite_core::{Frame, Point, Px, Rgba8, Transparency};

/// Valeur de pixel « remplissage ».
pub const FILL: Px = 0;

/// Couleurs affichées d'une frame en mode remplissage, ligne par ligne
/// (`None` = point transparent) ; un point 0 en début de suite, dont la
/// couleur dépend du décor, est rendu en [`INVALID_COLOR`].
pub fn display_colors(frame: &Frame, ctx: &ColorContext, t: Transparency) -> Vec<Option<Rgba8>> {
    colors(frame, ctx, t, false)
}

/// Comme [`display_colors`], mais un point 0 en début de suite prend la
/// couleur que lui donnerait la réparation ([`replacement`]) : couleurs de
/// départ d'une conversion, qui ne doit pas propager une couleur invalide.
pub fn resolved_colors(frame: &Frame, ctx: &ColorContext, t: Transparency) -> Vec<Option<Rgba8>> {
    colors(frame, ctx, t, true)
}

fn colors(frame: &Frame, ctx: &ColorContext, t: Transparency, resolve: bool) -> Vec<Option<Rgba8>> {
    let size = frame.size();
    let mut out = Vec::with_capacity((size.width * size.height) as usize);
    for y in 0..size.height as i32 {
        let mut last: Option<Rgba8> = None;
        for x in 0..size.width as i32 {
            let p = Point::new(x, y);
            if !frame.is_opaque(p, t) {
                last = None;
                out.push(None);
                continue;
            }
            let v = frame.pixels.get(p).unwrap_or(0);
            let c = if v == FILL {
                last.unwrap_or_else(|| {
                    if resolve {
                        ctx.rgba(replacement(frame, t, p))
                    } else {
                        INVALID_COLOR
                    }
                })
            } else {
                ctx.rgba(v)
            };
            last = Some(c);
            out.push(Some(c));
        }
    }
    out
}

/// Index explicite (1 à 15, jamais le remplissage) le plus proche de `c`.
pub fn quantize_explicit(ctx: &ColorContext, c: Rgba8) -> Px {
    let dist = |a: Rgba8| {
        let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
        d(a.r, c.r) + d(a.g, c.g) + d(a.b, c.b)
    };
    (1..ctx.colors.len() as Px)
        .min_by_key(|&i| dist(ctx.rgba(i)))
        .unwrap_or(1)
}

/// Points de remplissage en début de suite sur la ligne `y` (voisin de
/// gauche transparent ou hors du sprite).
pub fn start_points(frame: &Frame, t: Transparency, y: i32) -> Vec<Point> {
    let mut out = Vec::new();
    let mut previous_opaque = false;
    for x in 0..frame.size().width as i32 {
        let p = Point::new(x, y);
        let opaque = frame.is_opaque(p, t);
        if opaque && !previous_opaque && frame.pixels.get(p) == Some(FILL) {
            out.push(p);
        }
        previous_opaque = opaque;
    }
    out
}

/// Valeur de remplacement d'un point 0 en début de suite : premier index
/// non nul à sa droite dans la même suite (l'aplat garde sa couleur), sinon
/// l'index 1.
pub fn replacement(frame: &Frame, t: Transparency, p: Point) -> Px {
    (p.x + 1..frame.size().width as i32)
        .map(|x| Point::new(x, p.y))
        .take_while(|&q| frame.is_opaque(q, t))
        .filter_map(|q| frame.pixels.get(q))
        .find(|&v| v != FILL)
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find_mode;
    use crate::model::default_palette;
    use sprite_core::{Ink, Size};

    #[test]
    fn fill_propagates_left_colour() {
        let (_, mode) = find_mode("apple2gs", "sw-shr320-fill").unwrap();
        let pal = default_palette(mode);
        let ctx = ColorContext::new(mode, &pal, None);
        let t = Transparency::Mask;
        let mut f = Frame::new(Size::new(6, 1), 0).unwrap();
        f.ensure_mask();
        for (x, v) in [Some(0), Some(7), Some(0), Some(0), None, Some(0)]
            .iter()
            .enumerate()
        {
            f.paint(Point::new(x as i32, 0), v.map_or(Ink::Erase, Ink::Color), t);
        }
        let d = display_colors(&f, &ctx, t);
        let red = ctx.rgba(7);
        assert_eq!(d[0], Some(INVALID_COLOR));
        assert_eq!(&d[1..4], &[Some(red); 3]);
        assert_eq!(d[4], None);
        assert_eq!(d[5], Some(INVALID_COLOR));
        assert_eq!(
            start_points(&f, t, 0),
            vec![Point::new(0, 0), Point::new(5, 0)]
        );
        // Conversion : couleur de l'aplat (7), sinon l'index 1.
        let r = resolved_colors(&f, &ctx, t);
        assert_eq!(r[0], Some(red));
        assert_eq!(r[5], Some(ctx.rgba(1)));
        assert_eq!(replacement(&f, t, Point::new(0, 0)), 7);
        assert_eq!(replacement(&f, t, Point::new(5, 0)), 1);
    }
}
