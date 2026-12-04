//! Fenêtre « Scènes » : composition de sprites placés, aperçu, limites
//! matérielles en contexte (sprites par ligne, nombre total, color clash de
//! l'image assemblée) et sprites composites.
//!
//! Les modifications portent sur un **brouillon** de la scène, enregistré
//! dans l'historique (une étape) dès qu'aucun glisser ni saisie n'est en
//! cours.

use crate::app::EditorApp;
use eframe::egui::{self, Color32, Pos2, Rect as ERect, RichText, Sense, Stroke, StrokeKind, Vec2};
use sprite_core::{Edit, Placement, Point, Scene, Size};
use sprite_hardware::Severity;
use sprite_hardware::scene::validate_scene;
use sprite_i18n::{t, tr};
use sprite_render::{Background, render_scene};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// État de la fenêtre des scènes.
#[derive(Default)]
pub struct SceneState {
    /// Fenêtre ouverte.
    pub open: bool,
    /// Scène affichée.
    pub index: usize,
    /// Placement sélectionné.
    pub selected: Option<usize>,
    /// Brouillon en cours d'édition.
    pub draft: Option<Scene>,
    /// Glisser en cours : (placement, point de départ dans la scène,
    /// position de départ du placement).
    pub drag: Option<(usize, Point, Point)>,
    /// Texture de l'aperçu.
    pub texture: Option<egui::TextureHandle>,
    /// Clé de l'aperçu rendu.
    pub key: u64,
    /// Zoom de l'aperçu.
    pub zoom: u32,
}

impl EditorApp {
    fn scene_screen(&self) -> Size {
        self.doc
            .mode()
            .and_then(|m| m.screen)
            .unwrap_or(Size::new(320, 200))
    }

    fn commit_scene(&mut self, scene: Scene) {
        let i = self.scenes.index;
        let mut p = self.doc.project.clone();
        match p.scenes.get_mut(i) {
            Some(s) if *s != scene => *s = scene,
            _ => return,
        }
        let before = Box::new(self.doc.project.clone());
        if let Err(e) = self.doc.execute(Edit::Project {
            before,
            after: Box::new(p),
        }) {
            self.notify(e);
        }
    }

    fn add_scene(&mut self) {
        let mut p = self.doc.project.clone();
        let n = p.scenes.len();
        p.scenes
            .push(Scene::new(tr!("Scène {}", n + 1), self.scene_screen()));
        let before = Box::new(self.doc.project.clone());
        if self
            .doc
            .execute(Edit::Project {
                before,
                after: Box::new(p),
            })
            .is_ok()
        {
            self.scenes.index = n;
            self.scenes.draft = None;
            self.scenes.selected = None;
        }
    }

    fn remove_scene(&mut self) {
        let mut p = self.doc.project.clone();
        if self.scenes.index >= p.scenes.len() {
            return;
        }
        p.scenes.remove(self.scenes.index);
        let before = Box::new(self.doc.project.clone());
        if let Err(e) = self.doc.execute(Edit::Project {
            before,
            after: Box::new(p),
        }) {
            self.notify(e);
        }
        self.scenes.index = self.scenes.index.saturating_sub(1);
        self.scenes.draft = None;
        self.scenes.selected = None;
    }

    /// Affiche la fenêtre des scènes si elle est ouverte.
    pub fn scene_window(&mut self, ctx: &egui::Context) {
        if !self.scenes.open {
            return;
        }
        let mut open = true;
        egui::Window::new(t("Scènes et sprites composites"))
            // Identifiant indépendant de la langue.
            .id(egui::Id::new("fenetre-scenes"))
            .open(&mut open)
            .default_size([900.0, 560.0])
            .resizable(true)
            .show(ctx, |ui| self.scene_ui(ui));
        self.scenes.open = open;
    }

    fn scene_ui(&mut self, ui: &mut egui::Ui) {
        let Some(mode) = self.doc.mode() else {
            ui.label(t("Mode inconnu."));
            return;
        };
        if self.scenes.zoom == 0 {
            self.scenes.zoom = 2;
        }
        // Sélecteur de scène.
        ui.horizontal(|ui| {
            let names: Vec<String> = self
                .doc
                .project
                .scenes
                .iter()
                .map(|s| s.name.clone())
                .collect();
            let current = names
                .get(self.scenes.index)
                .cloned()
                .unwrap_or_else(|| "—".into());
            egui::ComboBox::from_id_salt("scene-choix")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        if ui.selectable_label(self.scenes.index == i, n).clicked() {
                            self.scenes.index = i;
                            self.scenes.draft = None;
                            self.scenes.selected = None;
                        }
                    }
                });
            if ui.button(t("+ Scène")).clicked() {
                self.add_scene();
            }
            if ui
                .add_enabled(
                    !names.is_empty(),
                    egui::Button::new(t("Supprimer la scène")),
                )
                .clicked()
            {
                self.remove_scene();
            }
            ui.separator();
            ui.label("Zoom");
            ui.add(egui::DragValue::new(&mut self.scenes.zoom).range(1..=8));
        });
        if self.doc.project.scenes.is_empty() {
            ui.label(t("Aucune scène. Une scène place des sprites sur l'écran de la machine pour vérifier les limites matérielles en contexte (sprites par ligne, nombre total, color clash entre sprites) ou pour assembler un sprite composite."));
            return;
        }
        self.scenes.index = self.scenes.index.min(self.doc.project.scenes.len() - 1);
        let mut draft = match self.scenes.draft.take() {
            Some(d) => d,
            None => self.doc.project.scenes[self.scenes.index].clone(),
        };

        ui.horizontal(|ui| {
            ui.label(t("Nom"));
            ui.text_edit_singleline(&mut draft.name);
            ui.label(tr!("Taille {}×{}", draft.size.width, draft.size.height));
            if ui
                .button(t("+ Placer le sprite courant"))
                .on_hover_text(t(
                    "Ajoute la frame courante au centre de la scène, devant les autres",
                ))
                .clicked()
                && let Some(s) = self.doc.sprite()
            {
                let at = Point::new(
                    (draft.size.width as i32 - s.size.width as i32) / 2,
                    (draft.size.height as i32 - s.size.height as i32) / 2,
                );
                draft.placements.insert(
                    0,
                    Placement {
                        sprite: s.id,
                        anim: self.doc.cursor.anim,
                        frame: self.doc.cursor.frame,
                        at,
                        combine: false,
                    },
                );
                self.scenes.selected = Some(0);
            }
        });
        if let Some(l) = mode.limits {
            ui.label(
                RichText::new(tr!(
                    "Limites : {}{}{}. Le placement 1 est devant (priorité la plus haute).",
                    l.count_label(),
                    l.max_per_line
                        .map_or_else(String::new, |n| tr!(", {n} par ligne")),
                    if l.uniform_size {
                        t(", taille commune")
                    } else {
                        ""
                    }
                ))
                .weak(),
            );
        } else if mode.attribute_block().is_some() {
            ui.label(
                RichText::new(t(
                    "Écran à attributs : le color clash est vérifié sur l'image assemblée.",
                ))
                .weak(),
            );
        }

        let or_capable = mode.limits.is_some_and(|l| l.or_combine);
        let sprites: Vec<(u64, String, usize, Vec<usize>)> = self
            .doc
            .project
            .sprites()
            .map(|(_, s)| {
                (
                    s.id,
                    s.name.clone(),
                    s.animations.len(),
                    s.animations.iter().map(|a| a.len()).collect(),
                )
            })
            .collect();

        ui.columns(2, |cols| {
            // Liste des placements.
            egui::ScrollArea::vertical()
                .id_salt("placements")
                .show(&mut cols[0], |ui| {
                    let mut action: Option<(usize, &str)> = None;
                    for (i, pl) in draft.placements.iter_mut().enumerate() {
                        let selected = self.scenes.selected == Some(i);
                        egui::Frame::group(ui.style())
                            .stroke(if selected {
                                Stroke::new(2.0, Color32::from_rgb(230, 120, 30))
                            } else {
                                ui.visuals().widgets.noninteractive.bg_stroke
                            })
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .selectable_label(selected, format!("{}", i + 1))
                                        .clicked()
                                    {
                                        self.scenes.selected = Some(i);
                                    }
                                    let name = sprites
                                        .iter()
                                        .find(|s| s.0 == pl.sprite)
                                        .map_or(t("(supprimé)"), |s| s.1.as_str());
                                    egui::ComboBox::from_id_salt(("pl-sprite", i))
                                        .width(110.0)
                                        .selected_text(name)
                                        .show_ui(ui, |ui| {
                                            for s in &sprites {
                                                ui.selectable_value(&mut pl.sprite, s.0, &s.1);
                                            }
                                        });
                                    let (anims, frames) = sprites
                                        .iter()
                                        .find(|s| s.0 == pl.sprite)
                                        .map_or((1, 1), |s| {
                                            (s.2, s.3.get(pl.anim).copied().unwrap_or(1))
                                        });
                                    ui.label(t("anim"));
                                    // Affichage à partir de 1, comme les diagnostics.
                                    ui.add(
                                        egui::DragValue::new(&mut pl.anim)
                                            .range(0..=anims.saturating_sub(1))
                                            .custom_formatter(|v, _| format!("{}", v as usize + 1))
                                            .custom_parser(|t| {
                                                t.trim().parse::<f64>().ok().map(|v| v - 1.0)
                                            }),
                                    );
                                    ui.label(t("frame"));
                                    ui.add(
                                        egui::DragValue::new(&mut pl.frame)
                                            .range(0..=frames.saturating_sub(1))
                                            .custom_formatter(|v, _| format!("{}", v as usize + 1))
                                            .custom_parser(|t| {
                                                t.trim().parse::<f64>().ok().map(|v| v - 1.0)
                                            }),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("x");
                                    ui.add(egui::DragValue::new(&mut pl.at.x).range(-512..=1024));
                                    ui.label("y");
                                    ui.add(egui::DragValue::new(&mut pl.at.y).range(-512..=1024));
                                    if ui
                                        .small_button(t("Devant"))
                                        .on_hover_text(t("Plus prioritaire (affiché devant)"))
                                        .clicked()
                                    {
                                        action = Some((i, "up"));
                                    }
                                    if ui
                                        .small_button(t("Derrière"))
                                        .on_hover_text(t("Moins prioritaire (affiché derrière)"))
                                        .clicked()
                                    {
                                        action = Some((i, "down"));
                                    }
                                    // Visible aussi hors MSX2 quand la marque est restée
                                    // (projet converti) : elle doit pouvoir être retirée.
                                    if or_capable || pl.combine {
                                        ui.checkbox(&mut pl.combine, t("OU")).on_hover_text(if or_capable {
                                            t("Combiner par OU avec le sprite plus prioritaire (bit CC du V9938)")
                                        } else {
                                            t("Cette machine ne combine pas les sprites : décocher pour retirer la marque")
                                        });
                                    }
                                    if ui.small_button(t("Retirer")).clicked() {
                                        action = Some((i, "del"));
                                    }
                                });
                            });
                    }
                    match action {
                        Some((i, "up")) if i > 0 => {
                            draft.placements.swap(i, i - 1);
                            self.scenes.selected = Some(i - 1);
                        }
                        Some((i, "down")) if i + 1 < draft.placements.len() => {
                            draft.placements.swap(i, i + 1);
                            self.scenes.selected = Some(i + 1);
                        }
                        Some((i, "del")) => {
                            draft.placements.remove(i);
                            self.scenes.selected = None;
                        }
                        _ => {}
                    }
                });
            // Aperçu.
            self.scene_preview(&mut cols[1], &mut draft);
        });

        // Diagnostics de la scène (sur l'état enregistré).
        let diags = validate_scene(&self.doc.project, self.scenes.index);
        ui.separator();
        if diags.is_empty() {
            ui.label(
                RichText::new(t("Scène conforme aux limites de la machine."))
                    .color(Color32::from_rgb(40, 160, 60)),
            );
        }
        for d in diags.iter().take(30) {
            let c = if d.severity == Severity::Error {
                Color32::from_rgb(220, 50, 40)
            } else {
                Color32::from_rgb(220, 150, 20)
            };
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    if d.severity == Severity::Error {
                        "✖"
                    } else {
                        "⚠"
                    },
                    d.message
                ))
                .color(c),
            )
            .on_hover_text(d.suggestion.clone().unwrap_or_default());
        }

        // Enregistrement du brouillon quand aucune interaction n'est en cours.
        let busy = ui.ctx().is_using_pointer()
            || ui.ctx().wants_keyboard_input()
            || self.scenes.drag.is_some();
        if busy {
            self.scenes.draft = Some(draft);
        } else {
            self.commit_scene(draft);
            self.scenes.draft = None;
        }
    }

    fn scene_preview(&mut self, ui: &mut egui::Ui, draft: &mut Scene) {
        let Some(mode) = self.doc.mode() else { return };
        // Rendu du brouillon (projet temporaire) avec mise en cache.
        let mut tmp = self.doc.project.clone();
        if let Some(s) = tmp.scenes.get_mut(self.scenes.index) {
            *s = draft.clone();
        }
        let mut h = DefaultHasher::new();
        self.doc.revision.hash(&mut h);
        format!("{draft:?}").hash(&mut h);
        let key = h.finish();
        if (key != self.scenes.key || self.scenes.texture.is_none())
            && let Ok(img) = render_scene(
                &tmp,
                mode,
                self.scenes.index,
                Background::Solid(sprite_core::Rgba8::rgb(24, 24, 32)),
            )
        {
            let color = egui::ColorImage::from_rgba_unmultiplied(
                [img.size.width as usize, img.size.height as usize],
                &img.to_rgba_bytes(),
            );
            match &mut self.scenes.texture {
                Some(t) => t.set(color, egui::TextureOptions::NEAREST),
                None => {
                    self.scenes.texture = Some(ui.ctx().load_texture(
                        "scene",
                        color,
                        egui::TextureOptions::NEAREST,
                    ))
                }
            }
            self.scenes.key = key;
        }
        let z = self.scenes.zoom as f32;
        let px = Vec2::new(
            z * mode.pixel_aspect.x as f32,
            z * mode.pixel_aspect.y as f32,
        );
        let size = Vec2::new(
            draft.size.width as f32 * px.x,
            draft.size.height as f32 * px.y,
        );
        egui::ScrollArea::both()
            .id_salt("apercu-scene")
            .show(ui, |ui| {
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                if let Some(t) = &self.scenes.texture {
                    painter.image(
                        t.id(),
                        rect,
                        ERect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                let to_rect = |r: sprite_core::Rect| {
                    ERect::from_min_size(
                        rect.min + Vec2::new(r.x as f32 * px.x, r.y as f32 * px.y),
                        Vec2::new(r.width as f32 * px.x, r.height as f32 * px.y),
                    )
                };
                // Surimpressions des diagnostics du brouillon.
                for d in validate_scene(&tmp, self.scenes.index) {
                    if let Some(r) = d.location.region {
                        let er = to_rect(r);
                        if d.code == "scene.per-line" {
                            painter.rect_filled(
                                er,
                                0.0,
                                Color32::from_rgba_unmultiplied(255, 0, 0, 50),
                            );
                        } else if d.severity == Severity::Error {
                            painter.rect_stroke(
                                er,
                                0.0,
                                Stroke::new(2.0, Color32::RED),
                                StrokeKind::Inside,
                            );
                        }
                    }
                }
                // Cadres des placements.
                let rects: Vec<sprite_core::Rect> = draft
                    .placements
                    .iter()
                    .map(|pl| {
                        let s = self
                            .doc
                            .project
                            .sprite_by_id(pl.sprite)
                            .map_or(Size::new(8, 8), |(_, s)| s.size);
                        sprite_core::Rect::new(pl.at.x, pl.at.y, s.width, s.height)
                    })
                    .collect();
                for (i, r) in rects.iter().enumerate() {
                    let sel = self.scenes.selected == Some(i);
                    painter.rect_stroke(
                        to_rect(*r),
                        0.0,
                        Stroke::new(
                            if sel { 2.0 } else { 1.0 },
                            if sel {
                                Color32::from_rgb(230, 120, 30)
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 90)
                            },
                        ),
                        StrokeKind::Outside,
                    );
                }
                // Glisser-déposer des placements.
                let to_scene = |p: Pos2| {
                    let d = p - rect.min;
                    Point::new((d.x / px.x).floor() as i32, (d.y / px.y).floor() as i32)
                };
                if (resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked())
                    && let Some(pos) = resp.interact_pointer_pos()
                {
                    let p = to_scene(pos);
                    let hit = rects.iter().position(|r| r.contains(p));
                    self.scenes.selected = hit;
                    if let (Some(i), true) = (hit, resp.drag_started()) {
                        self.scenes.drag = Some((i, p, draft.placements[i].at));
                    }
                }
                if let (Some((i, start, at0)), Some(pos)) =
                    (self.scenes.drag, resp.interact_pointer_pos())
                {
                    let p = to_scene(pos);
                    if let Some(pl) = draft.placements.get_mut(i) {
                        pl.at = Point::new(at0.x + p.x - start.x, at0.y + p.y - start.y);
                    }
                }
                if resp.drag_stopped() {
                    self.scenes.drag = None;
                }
            });
    }
}
