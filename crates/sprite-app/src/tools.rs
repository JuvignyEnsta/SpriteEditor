//! Outils de dessin : identifiants, réglages et état d'un tracé en cours.

use crate::icons::{Glyph, Icon, ids};
use sprite_core::Point;
use sprite_core::tools::brush::{Brush, BrushShape};
use sprite_core::tools::fill::Connectivity;
use sprite_core::tools::shapes;
use sprite_core::tools::spray::Spray;
use sprite_i18n::t;

/// Outil actif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// Pinceau (taille réglable).
    Brush,
    /// Gomme.
    Eraser,
    /// Ligne droite.
    Line,
    /// Ligne brisée (clics successifs, double-clic ou Entrée pour finir).
    Polyline,
    /// Rectangle.
    Rect,
    /// Rectangle plein.
    RectFilled,
    /// Ellipse inscrite.
    Ellipse,
    /// Ellipse pleine.
    EllipseFilled,
    /// Cercle (centre + rayon).
    Circle,
    /// Arc de cercle (centre + rayon, angles réglables).
    Arc,
    /// Polygone libre (clics successifs).
    Polygon,
    /// Polygone régulier (centre + rayon).
    RegularPolygon,
    /// Remplissage.
    Fill,
    /// Aérographe.
    Spray,
    /// Pipette.
    Picker,
    /// Sélection rectangulaire / déplacement.
    Select,
}

impl Tool {
    /// Outils dans l'ordre de la barre.
    pub const ALL: [Tool; 16] = [
        Tool::Brush,
        Tool::Eraser,
        Tool::Line,
        Tool::Polyline,
        Tool::Rect,
        Tool::RectFilled,
        Tool::Circle,
        Tool::Ellipse,
        Tool::EllipseFilled,
        Tool::Arc,
        Tool::Polygon,
        Tool::RegularPolygon,
        Tool::Fill,
        Tool::Spray,
        Tool::Picker,
        Tool::Select,
    ];

    /// Libellé et raccourci.
    pub fn label(self) -> &'static str {
        match self {
            Tool::Brush => t("Pinceau (B)"),
            Tool::Eraser => t("Gomme (E)"),
            Tool::Line => t("Ligne droite (L)"),
            Tool::Polyline => t("Ligne brisée (clic par sommet, double-clic/Entrée pour finir)"),
            Tool::Rect => t("Rectangle (R)"),
            Tool::RectFilled => t("Rectangle plein"),
            Tool::Ellipse => t("Ellipse"),
            Tool::EllipseFilled => t("Ellipse pleine"),
            Tool::Circle => t("Cercle (C) : centre puis rayon"),
            Tool::Arc => t("Arc de cercle : centre puis rayon"),
            Tool::Polygon => t("Polygone (P) : clic par sommet, double-clic/Entrée pour fermer"),
            Tool::RegularPolygon => t("Polygone régulier : centre puis rayon"),
            Tool::Fill => t("Remplissage (F)"),
            Tool::Spray => t("Aérographe (A)"),
            Tool::Picker => t("Pipette (I)"),
            Tool::Select => t("Sélection / déplacement (S)"),
        }
    }

    /// Icône.
    pub fn icon(self) -> Icon {
        match self {
            Tool::Brush => ids::BRUSH,
            Tool::Eraser => ids::ERASER,
            Tool::Line => ids::LINE,
            Tool::Polyline => ids::POLYLINE,
            Tool::Rect => Icon::Drawn(Glyph::Rect),
            Tool::RectFilled => Icon::Drawn(Glyph::RectFilled),
            Tool::Ellipse => Icon::Drawn(Glyph::Ellipse),
            Tool::EllipseFilled => Icon::Drawn(Glyph::EllipseFilled),
            Tool::Circle => ids::CIRCLE,
            Tool::Arc => ids::ARC,
            Tool::Polygon => ids::POLYGON,
            Tool::RegularPolygon => ids::REGULAR_POLYGON,
            Tool::Fill => ids::FILL,
            Tool::Spray => ids::SPRAY,
            Tool::Picker => Icon::Drawn(Glyph::Picker),
            Tool::Select => Icon::Drawn(Glyph::Select),
        }
    }

    /// Outil « glisser une forme » (aperçu puis validation au relâchement).
    pub fn is_drag_shape(self) -> bool {
        matches!(
            self,
            Tool::Line
                | Tool::Rect
                | Tool::RectFilled
                | Tool::Ellipse
                | Tool::EllipseFilled
                | Tool::Circle
                | Tool::Arc
                | Tool::RegularPolygon
        )
    }

    /// Outil à sommets multiples.
    pub fn is_multi_click(self) -> bool {
        matches!(self, Tool::Polyline | Tool::Polygon)
    }
}

/// Réglages des outils (saisie précise dans le panneau).
#[derive(Debug, Clone)]
pub struct ToolSettings {
    /// Pinceau.
    pub brush: Brush,
    /// Remplissage.
    pub connectivity: Connectivity,
    /// Polygones et polygones réguliers remplis.
    pub filled_polygon: bool,
    /// Nombre de côtés du polygone régulier.
    pub sides: u32,
    /// Rotation du polygone régulier (degrés).
    pub polygon_rotation: f64,
    /// Angle de départ de l'arc (degrés, sens horaire).
    pub arc_start: f64,
    /// Angle de fin de l'arc.
    pub arc_end: f64,
    /// Rayon de l'aérographe.
    pub spray_radius: u32,
    /// Débit de l'aérographe (points/s).
    pub spray_rate: f64,
    /// Graine de l'aérographe (reproductibilité).
    pub spray_seed: u64,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            brush: Brush {
                shape: BrushShape::Square,
                size: 1,
            },
            connectivity: Connectivity::Four,
            filled_polygon: false,
            sides: 6,
            polygon_rotation: -90.0,
            arc_start: 180.0,
            arc_end: 360.0,
            spray_radius: 4,
            spray_rate: 60.0,
            spray_seed: 1,
        }
    }
}

impl ToolSettings {
    /// Nouvel aérographe selon les réglages.
    pub fn spray(&self) -> Spray {
        Spray::new(self.spray_radius, self.spray_rate, self.spray_seed)
    }

    /// Points d'une forme glissée de `a` à `b` (avant pinceau).
    pub fn drag_shape(&self, tool: Tool, a: Point, b: Point) -> Vec<Point> {
        let radius = || {
            let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
            (dx * dx + dy * dy).sqrt()
        };
        match tool {
            Tool::Line => shapes::line(a, b),
            Tool::Rect => shapes::rect_outline(a, b),
            Tool::RectFilled => shapes::rect_filled(a, b),
            Tool::Ellipse => shapes::ellipse_outline(a, b),
            Tool::EllipseFilled => shapes::ellipse_filled(a, b),
            Tool::Circle => shapes::circle_outline(a, radius().round() as i32),
            Tool::Arc => shapes::arc(a, radius().round() as i32, self.arc_start, self.arc_end),
            Tool::RegularPolygon => {
                let v = shapes::regular_polygon_vertices(
                    a,
                    radius(),
                    self.sides,
                    self.polygon_rotation,
                );
                if self.filled_polygon {
                    shapes::polygon_filled(&v)
                } else {
                    shapes::polygon_outline(&v)
                }
            }
            _ => Vec::new(),
        }
    }

    /// Points d'une forme à sommets.
    pub fn multi_shape(&self, tool: Tool, vertices: &[Point]) -> Vec<Point> {
        match tool {
            Tool::Polyline => shapes::polyline(vertices),
            Tool::Polygon if self.filled_polygon => shapes::polygon_filled(vertices),
            Tool::Polygon => shapes::polygon_outline(vertices),
            _ => Vec::new(),
        }
    }
}
