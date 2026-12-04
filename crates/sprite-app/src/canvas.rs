//! Canevas zoomé : rendu pixel-perfect, grille, défilement, interactions des
//! outils, aperçus et surimpressions de diagnostics.
//!
//! Le rendu de la frame (texture) n'est recalculé que si la **clé de vue**
//! change (révision du document, frame affichée, options d'affichage), pas à
//! chaque mouvement de souris.

use crate::app::{EditorApp, MoveState};
use crate::tools::Tool;
use eframe::egui::{
    self, Color32, PointerButton, Pos2, Rect as ERect, Sense, Stroke, StrokeKind, Vec2,
};
use sprite_core::tools::clipboard::Clip;
use sprite_core::tools::fill::flood_region;
use sprite_core::tools::paint_points;
use sprite_core::{Ink, Point, Rect, Rgba8, Size};
use sprite_i18n::t;
use sprite_render::{Background, ViewOptions, render_view};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

impl EditorApp {
    /// Taille à l'écran d'un pixel logique.
    pub fn pixel_size(&self) -> Vec2 {
        let z = self.view.zoom.max(1) as f32;
        match (self.view.apply_aspect, self.doc.mode()) {
            (true, Some(m)) => Vec2::new(z * m.pixel_aspect.x as f32, z * m.pixel_aspect.y as f32),
            _ => Vec2::splat(z),
        }
    }

    /// Pas de grille effectif.
    pub fn grid_step(&self) -> (u32, u32) {
        self.view
            .grid_override
            .or_else(|| self.doc.mode().map(|m| (m.grid.width, m.grid.height)))
            .unwrap_or((8, 8))
    }

    /// Taille des cases du damier : réglage manuel, sinon taille des blocs
    /// d'attributs du mode (8 sur Spectrum), sinon 4.
    pub fn checker_cell(&self) -> u32 {
        self.view.checker_cell.unwrap_or_else(|| {
            self.doc
                .mode()
                .and_then(|m| m.attribute_block())
                .map_or(4, |b| b.width.min(b.height))
        })
    }

    /// Fond en damier aligné sur les blocs d'attributs.
    pub fn checker_background(&self) -> Background {
        match Background::CHECKER {
            Background::Checker { light, dark, .. } => Background::Checker {
                cell: self.checker_cell(),
                light,
                dark,
            },
            other => other,
        }
    }

    /// Taille des blocs pour le voile en damier (blocs de contrainte, sinon
    /// pas de grille).
    fn overlay_block(&self) -> (u32, u32) {
        self.doc
            .mode()
            .and_then(|m| m.attribute_block())
            .map_or_else(|| self.grid_step(), |b| (b.width, b.height))
    }

    /// Frame affichée (frame du lecteur pendant la lecture).
    pub fn displayed_frame(&self) -> usize {
        if self.player.playing {
            self.player.frame
        } else {
            self.doc.cursor.frame
        }
    }

    fn view_options(&self) -> ViewOptions {
        ViewOptions {
            background: if self.view.checker {
                self.checker_background()
            } else {
                let [r, g, b] = self.view.bg_color;
                Background::Solid(Rgba8::rgb(r, g, b))
            },
            onion: (self.view.onion_enabled && !self.player.playing).then_some(self.view.onion),
            ntsc: self.view.ntsc_preview,
            layers: sprite_render::LayerView {
                hidden: self.view.hidden_layers,
                hardware: self.view.hardware_preview,
            },
        }
    }

    fn refresh_texture(&mut self, ctx: &egui::Context) {
        let Some(mode) = self.doc.mode() else { return };
        let frame = self.displayed_frame();
        let opts = self.view_options();
        let mut h = DefaultHasher::new();
        self.doc.revision.hash(&mut h);
        self.doc.cursor.hash(&mut h);
        frame.hash(&mut h);
        format!("{opts:?}").hash(&mut h);
        let key = h.finish();
        if key == self.canvas.texture_key && self.canvas.texture.is_some() {
            return;
        }
        let Ok(img) = render_view(
            &self.doc.project,
            mode,
            self.doc.cursor.sprite,
            self.doc.cursor.anim,
            frame,
            &opts,
        ) else {
            return;
        };
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [img.size.width as usize, img.size.height as usize],
            &img.to_rgba_bytes(),
        );
        match &mut self.canvas.texture {
            Some(t) => t.set(color, egui::TextureOptions::NEAREST),
            None => {
                self.canvas.texture =
                    Some(ctx.load_texture("canevas", color, egui::TextureOptions::NEAREST));
            }
        }
        self.canvas.texture_key = key;
    }

    /// Couleur d'affichage d'une encre (pour les aperçus).
    pub fn ink_color(&self, ink: Ink) -> Color32 {
        match (ink, self.doc.color_context()) {
            (Ink::Color(v), Some(ctx)) => {
                let c = ctx.rgba(v);
                Color32::from_rgba_unmultiplied(c.r, c.g, c.b, 255)
            }
            _ => Color32::from_rgba_unmultiplied(255, 255, 255, 160),
        }
    }

    /// Panneau central.
    pub fn canvas_panel(&mut self, ui: &mut egui::Ui) {
        if self.doc.mode().is_none() {
            ui.centered_and_justified(|ui| {
                ui.label(t("Machine/mode inconnus de cette version : le projet est conservé tel quel mais ne peut pas être édité. Créez un nouveau projet ou utilisez une version du logiciel qui connaît ce mode."));
            });
            return;
        }
        let Some(size) = self.doc.sprite().map(|s| s.size) else {
            ui.centered_and_justified(|ui| {
                ui.label(t("Aucun sprite : ajoutez-en un dans le panneau de gauche."));
            });
            return;
        };
        self.refresh_texture(ui.ctx());

        // Zoom à la molette avec Ctrl (egui convertit Ctrl+molette en zoom).
        if ui.rect_contains_pointer(ui.max_rect()) {
            let z = ui.input(|i| i.zoom_delta());
            if z > 1.01 {
                self.view.zoom = (self.view.zoom + 1).min(64);
            } else if z < 0.99 {
                self.view.zoom = self.view.zoom.saturating_sub(1).max(1);
            }
        }

        let px = self.pixel_size();
        let canvas_size = Vec2::new(size.width as f32 * px.x, size.height as f32 * px.y);
        let mut area = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                scroll_bar: true,
                drag: false,
                mouse_wheel: true,
            });
        if let Some(off) = self.canvas.scroll_to.take() {
            area = area.scroll_offset(off);
        }
        let out = area.show(ui, |ui| {
            let avail = ui.available_size();
            let pad = Vec2::new(
                ((avail.x - canvas_size.x) / 2.0).max(8.0),
                ((avail.y - canvas_size.y) / 2.0).max(8.0),
            );
            let (outer, response) =
                ui.allocate_exact_size(canvas_size + pad * 2.0, Sense::click_and_drag());
            let rect = ERect::from_min_size(outer.min + pad, canvas_size);
            self.draw_canvas(ui, rect, size, px);
            self.interact(ui, &response, rect, size, px);
        });
        self.canvas.scroll = out.state.offset;
    }

    fn to_pixel(rect: ERect, px: Vec2, pos: Pos2) -> Point {
        let d = pos - rect.min;
        Point::new((d.x / px.x).floor() as i32, (d.y / px.y).floor() as i32)
    }

    fn pixel_rect(rect: ERect, px: Vec2, p: Point) -> ERect {
        ERect::from_min_size(
            rect.min + Vec2::new(p.x as f32 * px.x, p.y as f32 * px.y),
            px,
        )
    }

    fn area_rect(rect: ERect, px: Vec2, r: Rect) -> ERect {
        ERect::from_min_size(
            rect.min + Vec2::new(r.x as f32 * px.x, r.y as f32 * px.y),
            Vec2::new(r.width as f32 * px.x, r.height as f32 * px.y),
        )
    }

    fn draw_canvas(&mut self, ui: &egui::Ui, rect: ERect, size: Size, px: Vec2) {
        let painter = ui.painter_at(rect.expand(4.0));
        painter.rect_filled(rect.expand(1.0), 0.0, Color32::BLACK);
        if let Some(t) = &self.canvas.texture {
            painter.image(
                t.id(),
                rect,
                ERect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        // Voile en damier des blocs d'attributs (une case sur deux assombrie).
        if self.view.block_overlay {
            let (bw, bh) = self.overlay_block();
            let shade = Color32::from_rgba_unmultiplied(0, 0, 0, 56);
            for by in (0..size.height).step_by(bh.max(1) as usize) {
                for bx in (0..size.width).step_by(bw.max(1) as usize) {
                    if ((bx / bw.max(1)) + (by / bh.max(1))) % 2 == 1 {
                        let r = Rect::new(bx as i32, by as i32, bw, bh)
                            .intersect(size.rect())
                            .unwrap_or_default();
                        painter.rect_filled(Self::area_rect(rect, px, r), 0.0, shade);
                    }
                }
            }
        }
        // Grille des pixels (zoom fort) puis grille des blocs.
        if px.x.min(px.y) >= 12.0 {
            let s = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 40));
            for x in 1..size.width {
                let fx = rect.left() + x as f32 * px.x;
                painter.line_segment([Pos2::new(fx, rect.top()), Pos2::new(fx, rect.bottom())], s);
            }
            for y in 1..size.height {
                let fy = rect.top() + y as f32 * px.y;
                painter.line_segment([Pos2::new(rect.left(), fy), Pos2::new(rect.right(), fy)], s);
            }
        }
        if self.view.show_grid {
            let (gw, gh) = self.grid_step();
            let s = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 90, 255, 150));
            for x in (gw..size.width).step_by(gw.max(1) as usize) {
                let fx = rect.left() + x as f32 * px.x;
                painter.line_segment([Pos2::new(fx, rect.top()), Pos2::new(fx, rect.bottom())], s);
            }
            for y in (gh..size.height).step_by(gh.max(1) as usize) {
                let fy = rect.top() + y as f32 * px.y;
                painter.line_segment([Pos2::new(rect.left(), fy), Pos2::new(rect.right(), fy)], s);
            }
        }
        // Blocs non conformes de la frame affichée.
        if self.view.show_clash && !self.player.playing {
            let c = self.doc.cursor;
            let frame = self.displayed_frame();
            let regions: Vec<Rect> = self
                .doc
                .report()
                .for_frame(c.sprite, c.anim, frame)
                .filter(|d| d.severity == sprite_hardware::Severity::Error)
                .filter_map(|d| d.location.region)
                .collect();
            for r in regions {
                painter.rect_stroke(
                    Self::area_rect(rect, px, r),
                    0.0,
                    Stroke::new(2.0, Color32::RED),
                    StrokeKind::Inside,
                );
            }
        }
        if let Some(h) = self.canvas.highlight {
            painter.rect_stroke(
                Self::area_rect(rect, px, h),
                0.0,
                Stroke::new(3.0, Color32::YELLOW),
                StrokeKind::Outside,
            );
        }
        // Aperçus.
        let hover = self.canvas.hover;
        let preview: Vec<Point> = match (self.canvas.action, hover) {
            (Some((_, start)), Some(p)) if self.tool.is_drag_shape() => {
                let pts = self.settings.drag_shape(self.tool, start, p);
                if matches!(self.tool, Tool::RectFilled | Tool::EllipseFilled)
                    || (self.tool == Tool::RegularPolygon && self.settings.filled_polygon)
                {
                    pts
                } else {
                    self.settings.brush.stamp(&pts)
                }
            }
            (_, Some(p)) if self.tool.is_multi_click() && !self.canvas.vertices.is_empty() => {
                let mut v = self.canvas.vertices.clone();
                v.push(p);
                self.settings
                    .brush
                    .stamp(&self.settings.multi_shape(self.tool, &v))
            }
            (None, Some(p)) if matches!(self.tool, Tool::Brush | Tool::Eraser) => {
                self.settings.brush.stamp(&[p])
            }
            _ => Vec::new(),
        };
        if !preview.is_empty() {
            let ink = match self.canvas.action {
                Some((PointerButton::Secondary, _)) => self.secondary,
                _ => self.primary,
            };
            let color = if self.tool == Tool::Eraser {
                Color32::from_rgba_unmultiplied(255, 255, 255, 120)
            } else {
                self.ink_color(ink).gamma_multiply(0.75)
            };
            for p in preview.into_iter().filter(|p| size.contains(*p)) {
                painter.rect_filled(Self::pixel_rect(rect, px, p), 0.0, color);
            }
        }
        // Sélection et contenu déplacé.
        if let Some(m) = &self.canvas.moving {
            if let (Some(p), Some(ctx)) = (hover, self.doc.color_context()) {
                let (dx, dy) = (p.x - m.start.x, p.y - m.start.y);
                for q in m.clip.pixels.size().rect().points() {
                    if m.clip.opaque.get(q) == Some(true)
                        && let Some(v) = m.clip.pixels.get(q)
                    {
                        let c = ctx.rgba(v);
                        let at = Point::new(m.origin.x + q.x + dx, m.origin.y + q.y + dy);
                        painter.rect_filled(
                            Self::pixel_rect(rect, px, at),
                            0.0,
                            Color32::from_rgb(c.r, c.g, c.b),
                        );
                    }
                }
                let r = Rect::new(
                    m.origin.x + dx,
                    m.origin.y + dy,
                    m.origin.width,
                    m.origin.height,
                );
                painter.rect_stroke(
                    Self::area_rect(rect, px, r),
                    0.0,
                    Stroke::new(1.5, Color32::WHITE),
                    StrokeKind::Outside,
                );
            }
        } else if let Some(sel) = self.canvas.selection {
            let r = Self::area_rect(rect, px, sel);
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.5, Color32::BLACK),
                StrokeKind::Outside,
            );
            painter.rect_stroke(
                r.expand(1.5),
                0.0,
                Stroke::new(1.0, Color32::WHITE),
                StrokeKind::Outside,
            );
        }
        if let (Some((_, start)), Some(p), Tool::Select, None) =
            (self.canvas.action, hover, self.tool, &self.canvas.moving)
        {
            let r = Self::area_rect(rect, px, Rect::from_corners(start, p));
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, Color32::YELLOW),
                StrokeKind::Outside,
            );
        }
        // Point d'ancrage.
        if let Some(s) = self.doc.sprite() {
            let o = rect.min
                + Vec2::new(
                    (s.origin.x as f32 + 0.5) * px.x,
                    (s.origin.y as f32 + 0.5) * px.y,
                );
            let st = Stroke::new(1.0, Color32::from_rgb(0, 200, 120));
            painter.line_segment([o - Vec2::new(6.0, 0.0), o + Vec2::new(6.0, 0.0)], st);
            painter.line_segment([o - Vec2::new(0.0, 6.0), o + Vec2::new(0.0, 6.0)], st);
        }
    }

    fn interact(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        rect: ERect,
        size: Size,
        px: Vec2,
    ) {
        let pointer = ui.input(|i| i.pointer.clone());
        let pos = pointer.hover_pos();
        self.canvas.hover = pos
            .filter(|_| response.hovered() || self.canvas.action.is_some())
            .map(|p| Self::to_pixel(rect, px, p));

        // Défilement au bouton du milieu.
        if response.dragged_by(PointerButton::Middle) {
            self.canvas.scroll_to = Some(self.canvas.scroll - response.drag_delta());
        }
        if self.player.playing {
            // Pendant la lecture, les outils sont inactifs : un clic sur le
            // canevas met la lecture en pause (et le dit) au lieu d'être
            // ignoré sans explication (la touche Espace lance la lecture).
            let clicked = [PointerButton::Primary, PointerButton::Secondary]
                .into_iter()
                .any(|b| pointer.button_pressed(b) && response.hovered());
            if clicked {
                self.toggle_play();
                self.notify(t(
                    "Lecture mise en pause pour dessiner (Espace : lecture / pause).",
                ));
            }
            return;
        }
        let Some(p) = self.canvas.hover else {
            return;
        };
        let Some(mode) = self.doc.mode() else { return };
        let t = mode.transparency;

        // Fin d'une forme multi-clics.
        let finish_multi = self.tool.is_multi_click()
            && !self.canvas.vertices.is_empty()
            && (pointer.button_double_clicked(PointerButton::Primary)
                || pointer.button_pressed(PointerButton::Secondary)
                || ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if finish_multi {
            let mut v = std::mem::take(&mut self.canvas.vertices);
            v.dedup();
            let pts = self
                .settings
                .brush
                .stamp(&self.settings.multi_shape(self.tool, &v));
            self.commit_points(pts, self.primary);
            return;
        }

        let pressed = [PointerButton::Primary, PointerButton::Secondary]
            .into_iter()
            .find(|b| pointer.button_pressed(*b) && response.hovered());
        if let Some(button) = pressed {
            self.press(button, p);
        }
        if let Some((button, _)) = self.canvas.action {
            if pointer.button_down(button) {
                self.drag(button, p, ui.input(|i| i.stable_dt) as f64);
                if self.tool == Tool::Spray {
                    ui.ctx().request_repaint();
                }
            } else {
                self.release(button, p, size, t);
            }
        }
    }

    fn ink_for(&self, button: PointerButton) -> Ink {
        if self.tool == Tool::Eraser {
            return Ink::Erase;
        }
        if button == PointerButton::Secondary {
            self.secondary
        } else {
            self.primary
        }
    }

    fn press(&mut self, button: PointerButton, p: Point) {
        let Some(mode) = self.doc.mode() else { return };
        let t = mode.transparency;
        let ink = self.ink_for(button);
        match self.tool {
            Tool::Brush | Tool::Eraser => {
                self.doc.begin_stroke();
                let pts = self.settings.brush.stamp(&[p]);
                if let Some(f) = self.doc.stroke_frame() {
                    paint_points(f, pts, ink, t);
                }
                self.doc.apply_live_rules(self.edit_mode);
                self.canvas.last = Some(p);
                self.canvas.action = Some((button, p));
            }
            Tool::Spray => {
                self.doc.begin_stroke();
                self.canvas.spray_count += 1;
                let mut s = self.settings.spray();
                s = sprite_core::tools::spray::Spray::new(
                    s.radius,
                    s.rate_per_second,
                    self.settings
                        .spray_seed
                        .wrapping_add(self.canvas.spray_count),
                );
                self.canvas.spray = Some(s);
                self.canvas.action = Some((button, p));
            }
            Tool::Fill => {
                if let Some(f) = self.doc.frame() {
                    let region = flood_region(f, p, t, self.settings.connectivity);
                    self.commit_points(region, ink);
                }
            }
            Tool::Picker => {
                if let Some(found) = self.doc.frame().and_then(|f| f.ink_at(p, t)) {
                    if button == PointerButton::Secondary {
                        self.secondary = found;
                    } else {
                        self.primary = found;
                    }
                }
            }
            Tool::Polyline | Tool::Polygon => {
                if button == PointerButton::Primary {
                    if self.canvas.vertices.is_empty() {
                        self.canvas.vertices.push(p);
                    }
                    if self.canvas.vertices.last() != Some(&p) {
                        self.canvas.vertices.push(p);
                    }
                }
            }
            Tool::Select => {
                let inside = self.canvas.selection.is_some_and(|s| s.contains(p));
                if inside && button == PointerButton::Primary {
                    if let (Some(sel), Some(frame)) = (self.canvas.selection, self.doc.frame())
                        && let Some(clip) = Clip::copy(frame, sel, t)
                    {
                        self.doc.begin_stroke();
                        if let Some(f) = self.doc.stroke_frame() {
                            Clip::clear(f, sel, t);
                        }
                        self.canvas.moving = Some(MoveState {
                            clip,
                            origin: sel,
                            start: p,
                        });
                    }
                } else {
                    self.canvas.selection = None;
                }
                self.canvas.action = Some((button, p));
            }
            _ if self.tool.is_drag_shape() => {
                self.canvas.action = Some((button, p));
            }
            _ => {}
        }
    }

    fn drag(&mut self, button: PointerButton, p: Point, dt: f64) {
        let Some(mode) = self.doc.mode() else { return };
        let t = mode.transparency;
        let ink = self.ink_for(button);
        match self.tool {
            Tool::Brush | Tool::Eraser => {
                let last = self.canvas.last.unwrap_or(p);
                if last != p {
                    let pts = self
                        .settings
                        .brush
                        .stamp(&sprite_core::tools::shapes::line(last, p));
                    if let Some(f) = self.doc.stroke_frame() {
                        paint_points(f, pts, ink, t);
                    }
                    self.doc.apply_live_rules(self.edit_mode);
                    self.canvas.last = Some(p);
                }
            }
            Tool::Spray => {
                let pts = self
                    .canvas
                    .spray
                    .as_mut()
                    .map(|s| s.emit(p, dt))
                    .unwrap_or_default();
                if !pts.is_empty()
                    && let Some(f) = self.doc.stroke_frame()
                {
                    paint_points(f, pts, ink, t);
                }
                self.doc.apply_live_rules(self.edit_mode);
            }
            _ => {}
        }
    }

    fn release(
        &mut self,
        button: PointerButton,
        p: Point,
        size: Size,
        t: sprite_core::Transparency,
    ) {
        let Some((_, start)) = self.canvas.action.take() else {
            return;
        };
        let ink = self.ink_for(button);
        match self.tool {
            Tool::Brush | Tool::Eraser | Tool::Spray => {
                let o = self.doc.end_stroke(self.edit_mode);
                self.report_outcome(o);
                self.canvas.spray = None;
            }
            Tool::Select => {
                if let Some(m) = self.canvas.moving.take() {
                    let (dx, dy) = (p.x - m.start.x, p.y - m.start.y);
                    let at = Point::new(m.origin.x + dx, m.origin.y + dy);
                    if let Some(f) = self.doc.stroke_frame() {
                        m.clip.paste(f, at, t);
                    }
                    let o = self.doc.end_stroke(self.edit_mode);
                    self.report_outcome(o);
                    self.canvas.selection =
                        Some(Rect::new(at.x, at.y, m.origin.width, m.origin.height));
                } else {
                    self.canvas.selection = Rect::from_corners(start, p).intersect(size.rect());
                }
            }
            tool if tool.is_drag_shape() => {
                let pts = self.settings.drag_shape(tool, start, p);
                let filled = matches!(tool, Tool::RectFilled | Tool::EllipseFilled)
                    || (tool == Tool::RegularPolygon && self.settings.filled_polygon);
                let pts = if filled {
                    pts
                } else {
                    self.settings.brush.stamp(&pts)
                };
                self.commit_points(pts, ink);
            }
            _ => {}
        }
    }

    /// Peint une liste de points en une seule opération d'historique.
    pub fn commit_points(&mut self, pts: Vec<Point>, ink: Ink) {
        let Some(mode) = self.doc.mode() else { return };
        self.doc.begin_stroke();
        if let Some(f) = self.doc.stroke_frame() {
            paint_points(f, pts, ink, mode.transparency);
        }
        let o = self.doc.end_stroke(self.edit_mode);
        self.report_outcome(o);
    }
}
