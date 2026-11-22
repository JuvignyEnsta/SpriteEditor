//! Icônes de la barre d'outils.
//!
//! La planche `assets/icons.png` (fournie avec le projet, cases de 32×32)
//! contient les icônes de la table lumineuse, des frames et de plusieurs
//! outils. Les outils sans icône dans la planche utilisent un bouton vierge
//! de la même planche sur lequel un pictogramme vectoriel est dessiné, pour
//! garder un style homogène.

use eframe::egui::{
    self, Color32, Pos2, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle, Vec2,
};
use sprite_formats::png_io::decode_png;

const SHEET: &[u8] = include_bytes!("../assets/icons.png");
const CELL: f32 = 32.0;

/// Icône de la planche ou pictogramme dessiné.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Case `(colonne, ligne)` de la planche.
    Sheet(u8, u8),
    /// Pictogramme dessiné sur un bouton vierge.
    Drawn(Glyph),
}

/// Pictogrammes vectoriels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    /// Gomme.
    Eraser,
    /// Rectangle.
    Rect,
    /// Rectangle plein.
    RectFilled,
    /// Ellipse pleine.
    EllipseFilled,
    /// Ellipse (contour).
    Ellipse,
    /// Sélection rectangulaire.
    Select,
    /// Pipette.
    Picker,
    /// Lecture.
    Play,
    /// Pause.
    Pause,
    /// Arrêt.
    Stop,
    /// Image précédente.
    StepBack,
    /// Image suivante.
    StepForward,
    /// Supprimer.
    Delete,
    /// Déplacer à gauche.
    Left,
    /// Déplacer à droite.
    Right,
}

/// Icônes utilisées par l'interface.
pub mod ids {
    use super::{Glyph, Icon};
    /// Table lumineuse.
    pub const ONION: Icon = Icon::Sheet(0, 0);
    /// Table lumineuse (enfoncée).
    pub const ONION_ON: Icon = Icon::Sheet(2, 0);
    /// Cercle.
    pub const CIRCLE: Icon = Icon::Sheet(1, 0);
    /// Insérer une copie avant.
    pub const FRAME_INSERT_BEFORE: Icon = Icon::Sheet(0, 1);
    /// Ajouter à la fin.
    pub const FRAME_APPEND_END: Icon = Icon::Sheet(1, 1);
    /// Insérer au début.
    pub const FRAME_INSERT_START: Icon = Icon::Sheet(0, 2);
    /// Dupliquer après.
    pub const FRAME_DUPLICATE: Icon = Icon::Sheet(1, 2);
    /// Zoom.
    pub const ZOOM: Icon = Icon::Sheet(0, 3);
    /// Ligne droite.
    pub const LINE: Icon = Icon::Sheet(0, 4);
    /// Ligne brisée.
    pub const POLYLINE: Icon = Icon::Sheet(1, 4);
    /// Arc.
    pub const ARC: Icon = Icon::Sheet(0, 5);
    /// Remplissage.
    pub const FILL: Icon = Icon::Sheet(1, 5);
    /// Aérographe.
    pub const SPRAY: Icon = Icon::Sheet(0, 6);
    /// Pinceau.
    pub const BRUSH: Icon = Icon::Sheet(1, 6);
    /// Polygone.
    pub const POLYGON: Icon = Icon::Sheet(0, 7);
    /// Polygone régulier.
    pub const REGULAR_POLYGON: Icon = Icon::Sheet(1, 7);
    /// Gomme.
    pub const ERASER: Icon = Icon::Drawn(Glyph::Eraser);
}

const BLANK: (u8, u8) = (0, 8);
const BLANK_PRESSED: (u8, u8) = (2, 1);

/// Planche d'icônes chargée en texture.
pub struct Icons {
    texture: Option<TextureHandle>,
    size: Vec2,
}

impl Icons {
    /// Charge la planche (une erreur de décodage donne des boutons sans
    /// image, l'application reste utilisable).
    pub fn load(ctx: &egui::Context) -> Self {
        match decode_png(SHEET) {
            Ok(img) => {
                let size = Vec2::new(img.size.width as f32, img.size.height as f32);
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [img.size.width as usize, img.size.height as usize],
                    &img.to_rgba_bytes(),
                );
                let texture = ctx.load_texture("icones", color, egui::TextureOptions::NEAREST);
                Self {
                    texture: Some(texture),
                    size,
                }
            }
            Err(_) => Self {
                texture: None,
                size: Vec2::new(1.0, 1.0),
            },
        }
    }

    fn uv(&self, col: u8, row: u8) -> Rect {
        let min = Pos2::new(
            col as f32 * CELL / self.size.x,
            row as f32 * CELL / self.size.y,
        );
        Rect::from_min_size(min, Vec2::new(CELL / self.size.x, CELL / self.size.y))
    }

    /// Bouton d'icône (32×32). `selected` dessine l'état enfoncé.
    pub fn button(&self, ui: &mut egui::Ui, icon: Icon, selected: bool, tooltip: &str) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
        let painter = ui.painter_at(rect);
        let (cell, glyph) = match icon {
            Icon::Sheet(c, r) => ((c, r), None),
            Icon::Drawn(g) => (if selected { BLANK_PRESSED } else { BLANK }, Some(g)),
        };
        match &self.texture {
            Some(tex) => {
                painter.image(tex.id(), rect, self.uv(cell.0, cell.1), Color32::WHITE);
            }
            None => {
                painter.rect_filled(rect, 2.0, Color32::from_gray(200));
            }
        }
        if let Some(g) = glyph {
            draw_glyph(&painter, rect.shrink(8.0), g);
        }
        if selected && matches!(icon, Icon::Sheet(..)) {
            painter.rect_stroke(
                rect.shrink(1.0),
                0.0,
                Stroke::new(2.0, Color32::from_rgb(230, 60, 40)),
                StrokeKind::Inside,
            );
        }
        if response.hovered() {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, Color32::from_rgb(40, 90, 200)),
                StrokeKind::Inside,
            );
        }
        response.on_hover_text(tooltip)
    }
}

/// Dessine un pictogramme noir/rouge dans `r`.
pub fn draw_glyph(p: &egui::Painter, r: Rect, g: Glyph) {
    let ink = Stroke::new(1.5, Color32::BLACK);
    let red = Color32::from_rgb(200, 30, 30);
    let c = r.center();
    match g {
        Glyph::Eraser => {
            let pts = vec![
                Pos2::new(r.left(), r.bottom() - 5.0),
                Pos2::new(r.left() + 9.0, r.top() + 2.0),
                Pos2::new(r.right(), r.top() + 9.0),
                Pos2::new(r.right() - 9.0, r.bottom()),
            ];
            p.add(egui::Shape::convex_polygon(
                pts.clone(),
                Color32::from_rgb(240, 150, 170),
                ink,
            ));
        }
        Glyph::Rect => {
            p.rect_stroke(r.shrink(1.0), 0.0, ink, StrokeKind::Inside);
        }
        Glyph::RectFilled => {
            p.rect_filled(r.shrink(1.0), 0.0, red);
            p.rect_stroke(r.shrink(1.0), 0.0, ink, StrokeKind::Inside);
        }
        Glyph::Ellipse => {
            p.add(egui::Shape::ellipse_stroke(
                c,
                Vec2::new(r.width() / 2.0, r.height() / 3.0),
                ink,
            ));
        }
        Glyph::EllipseFilled => {
            p.add(egui::Shape::ellipse_filled(
                c,
                Vec2::new(r.width() / 2.0, r.height() / 3.0),
                red,
            ));
            p.add(egui::Shape::ellipse_stroke(
                c,
                Vec2::new(r.width() / 2.0, r.height() / 3.0),
                ink,
            ));
        }
        Glyph::Select => {
            p.add(egui::Shape::dashed_line(
                &[
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ],
                ink,
                3.0,
                2.0,
            ));
        }
        Glyph::Picker => {
            p.line_segment(
                [r.left_bottom(), r.right_top()],
                Stroke::new(3.0, Color32::DARK_GRAY),
            );
            p.circle_filled(Pos2::new(r.left() + 2.0, r.bottom() - 2.0), 2.5, red);
        }
        Glyph::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![r.left_top(), Pos2::new(r.right(), c.y), r.left_bottom()],
                Color32::from_rgb(20, 140, 40),
                ink,
            ));
        }
        Glyph::Pause => {
            p.rect_filled(
                Rect::from_min_max(r.left_top(), Pos2::new(r.left() + 5.0, r.bottom())),
                0.0,
                Color32::BLACK,
            );
            p.rect_filled(
                Rect::from_min_max(Pos2::new(r.right() - 5.0, r.top()), r.right_bottom()),
                0.0,
                Color32::BLACK,
            );
        }
        Glyph::Stop => {
            p.rect_filled(r.shrink(1.0), 0.0, red);
        }
        Glyph::StepBack => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(r.right(), r.top()),
                    Pos2::new(r.left() + 4.0, c.y),
                    r.right_bottom(),
                ],
                Color32::BLACK,
                Stroke::NONE,
            ));
            p.rect_filled(
                Rect::from_min_max(r.left_top(), Pos2::new(r.left() + 3.0, r.bottom())),
                0.0,
                Color32::BLACK,
            );
        }
        Glyph::StepForward => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    r.left_top(),
                    Pos2::new(r.right() - 4.0, c.y),
                    r.left_bottom(),
                ],
                Color32::BLACK,
                Stroke::NONE,
            ));
            p.rect_filled(
                Rect::from_min_max(Pos2::new(r.right() - 3.0, r.top()), r.right_bottom()),
                0.0,
                Color32::BLACK,
            );
        }
        Glyph::Delete => {
            let s = Stroke::new(3.0, red);
            p.line_segment([r.left_top(), r.right_bottom()], s);
            p.line_segment([r.right_top(), r.left_bottom()], s);
        }
        Glyph::Left => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(r.right(), r.top()),
                    Pos2::new(r.left(), c.y),
                    r.right_bottom(),
                ],
                Color32::BLACK,
                Stroke::NONE,
            ));
        }
        Glyph::Right => {
            p.add(egui::Shape::convex_polygon(
                vec![r.left_top(), Pos2::new(r.right(), c.y), r.left_bottom()],
                Color32::BLACK,
                Stroke::NONE,
            ));
        }
    }
}
