//! Panneaux : barre supérieure, outils, arbre du projet, couleurs et
//! propriétés, diagnostics, timeline et barre d'état.

use crate::app::EditorApp;
use crate::dialogs::Dialog;
use crate::document::EditMode;
use crate::icons::{Glyph, Icon, ids};
use crate::tools::Tool;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2};
use sprite_core::tools::brush::BrushShape;
use sprite_core::tools::fill::Connectivity;
use sprite_core::{
    Animation, Edit, Frame, HwColor, Ink, LoopMode, PlayDirection, Rgba8, Sheet, Sprite, SpriteRef,
};
use sprite_hardware::ham::HamMode;
use sprite_hardware::model::{ColorModel, PaletteRule, SlotRole, default_fill};
use sprite_hardware::{Severity, find_mode};
use sprite_i18n::{t, tr};
use sprite_render::{Background, Image, render_frame};

pub(crate) fn checker_swatch(ui: &mut egui::Ui, rect: egui::Rect) {
    let p = ui.painter();
    let h = rect.width() / 2.0;
    p.rect_filled(rect, 0.0, Color32::from_gray(200));
    p.rect_filled(
        egui::Rect::from_min_size(rect.min, Vec2::splat(h)),
        0.0,
        Color32::from_gray(120),
    );
    p.rect_filled(
        egui::Rect::from_min_size(rect.min + Vec2::splat(h), Vec2::splat(h)),
        0.0,
        Color32::from_gray(120),
    );
}

/// Champ texte validé à la perte du focus (une seule étape d'historique) :
/// retourne le nouveau texte s'il a changé.
fn text_commit(ui: &mut egui::Ui, id: egui::Id, current: &str, width: f32) -> Option<String> {
    let mut buf = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| current.to_owned());
    let resp = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(width));
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, buf));
        None
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
        (resp.lost_focus() && buf != current && !buf.trim().is_empty()).then_some(buf)
    }
}

impl EditorApp {
    /// Barre supérieure : projet, machine, mode, conformité, import/export.
    pub fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.doc.project.name).strong());
            ui.separator();
            let (machine, mode) = match find_mode(&self.doc.project.machine, &self.doc.project.mode) {
                Some((m, md)) => (t(m.name).to_string(), format!("{} — {}", t(md.name), md.support.label())),
                None => (self.doc.project.machine.clone(), tr!("{} (inconnu)", self.doc.project.mode)),
            };
            ui.label(tr!("Machine : {machine}"));
            if let Some((m, _)) = find_mode(&self.doc.project.machine, &self.doc.project.mode)
                && !m.models.is_empty() {
                    ui.label(RichText::new(format!("({})", m.models.join(", "))).weak());
                }
            ui.separator();
            ui.label(tr!("Mode : {mode}"));
            ui.separator();
            let errors = self.doc.report().error_count();
            let warnings = self.doc.report().count(Severity::Warning);
            let txt = if errors == 0 {
                RichText::new(tr!("✔ conforme ({warnings} avert.)")).color(Color32::from_rgb(40, 160, 60))
            } else {
                RichText::new(tr!("✖ {errors} erreur(s) de conformité")).color(Color32::from_rgb(220, 50, 40))
            };
            ui.label(txt);
            ui.separator();
            let clash = self.doc.supports_clash();
            egui::ComboBox::from_id_salt("mode-edition")
                .selected_text(self.edit_mode.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.edit_mode, EditMode::Strict, EditMode::Strict.label())
                        .on_hover_text(t("Refuse toute opération qui créerait une erreur de conformité."));
                    ui.selectable_value(&mut self.edit_mode, EditMode::Assisted, EditMode::Assisted.label())
                        .on_hover_text(t("Accepte l'opération, avertit et propose une réparation annulable."));
                    ui.add_enabled_ui(clash, |ui| {
                        ui.selectable_value(&mut self.edit_mode, EditMode::Clash, EditMode::Clash.label())
                            .on_hover_text(t("Comme sur la machine : la couleur peinte devient l'encre du bloc 8×8 et recolore ses pixels d'encre ; le papier reste."));
                    });
                });
            ui.separator();
            if ui.button(t("Importer PNG…")).clicked() {
                self.dialog = Some(Dialog::import(self));
            }
            if ui.button(t("Exporter…")).clicked() {
                self.dialog = Some(Dialog::export(self));
            }
        });
    }

    /// Barre d'outils verticale.
    pub fn tool_strip(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = Vec2::splat(2.0);
        egui::Grid::new("outils")
            .spacing([2.0, 2.0])
            .show(ui, |ui| {
                for (i, tool) in Tool::ALL.iter().enumerate() {
                    if self
                        .icons
                        .button(ui, tool.icon(), self.tool == *tool, tool.label())
                        .clicked()
                    {
                        self.tool = *tool;
                        self.canvas.vertices.clear();
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
                let onion = if self.view.onion_enabled {
                    ids::ONION_ON
                } else {
                    ids::ONION
                };
                if self
                    .icons
                    .button(ui, onion, false, t("Table lumineuse (O)"))
                    .clicked()
                {
                    self.view.onion_enabled = !self.view.onion_enabled;
                }
                let zoom =
                    self.icons
                        .button(ui, ids::ZOOM, false, t("Zoom + (clic droit : zoom −)"));
                if zoom.clicked() {
                    self.view.zoom = (self.view.zoom + 1).min(64);
                }
                if zoom.secondary_clicked() {
                    self.view.zoom = self.view.zoom.saturating_sub(1).max(1);
                }
                ui.end_row();
            });
        ui.separator();
        // Encres primaire / secondaire.
        ui.label(t("Encres"));
        for (label, secondary) in [(t("G"), false), (t("D"), true)] {
            ui.horizontal(|ui| {
                ui.label(label);
                let ink = if secondary {
                    self.secondary
                } else {
                    self.primary
                };
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                match ink {
                    Ink::Erase => checker_swatch(ui, rect),
                    Ink::Color(_) => {
                        ui.painter().rect_filled(rect, 0.0, self.ink_color(ink));
                    }
                }
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0, Color32::BLACK),
                    StrokeKind::Inside,
                );
                resp.on_hover_text(if secondary {
                    t("Encre du bouton droit")
                } else {
                    t("Encre du bouton gauche")
                });
            });
        }
        if ui
            .small_button(t("Échanger"))
            .on_hover_text(t("Échanger les encres"))
            .clicked()
        {
            std::mem::swap(&mut self.primary, &mut self.secondary);
        }
    }

    /// Barre d'état.
    pub fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            match (
                self.canvas.hover,
                self.doc.frame(),
                self.doc.color_context(),
                self.doc.mode(),
            ) {
                (Some(p), Some(f), Some(ctx), Some(mode)) if f.size().contains(p) => {
                    ui.label(format!("({}, {})", p.x, p.y));
                    let opaque = f.is_opaque(p, mode.transparency);
                    let v = f.pixels.get(p).unwrap_or(0);
                    let desc = if ctx.is_direct() {
                        let c = Rgba8::from_u32(v);
                        format!("#{:02X}{:02X}{:02X} α{}", c.r, c.g, c.b, c.a)
                    } else {
                        let code = ctx
                            .codes
                            .get(v as usize)
                            .copied()
                            .unwrap_or(HwColor(u32::MAX));
                        let bank = mode.line_palette().map_or_else(String::new, |b| {
                            tr!(
                                " (palette {}, couleur {})",
                                v / u32::from(b),
                                v % u32::from(b)
                            )
                        });
                        // Mode remplissage : l'index 0 n'affiche pas sa couleur.
                        let bank = if mode.fill_mode() && v == 0 {
                            t(" (remplissage)").to_owned()
                        } else {
                            bank
                        };
                        tr!("index {v}{bank} = {}", mode.color.physical().describe(code))
                    };
                    ui.label(if opaque {
                        desc
                    } else {
                        tr!("transparent ({desc})")
                    });
                    let (gw, gh) = self.grid_step();
                    ui.label(tr!(
                        "bloc ({}, {})",
                        p.x / gw.max(1) as i32,
                        p.y / gh.max(1) as i32
                    ));
                }
                _ => {
                    ui.label("(—, —)");
                }
            }
            ui.separator();
            ui.label(tr!("zoom ×{}", self.view.zoom));
            ui.separator();
            ui.label(tr!(
                "historique {}/{}",
                self.doc.history.undo_len(),
                self.doc.history.capacity()
            ));
            ui.separator();
            let e = self.doc.report().error_count();
            ui.label(tr!("{e} erreur(s) restante(s)"));
            ui.separator();
            ui.label(&self.status);
        });
    }

    /// Arbre planches → sprites → animations.
    pub fn left_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("Projet"));
        ui.horizontal(|ui| {
            if ui.button(t("+ Planche")).clicked() {
                self.add_sheet();
            }
            if ui.button(t("+ Sprite")).clicked() {
                self.add_sprite();
            }
        });
        if let Some(rule) = self.doc.mode().and_then(|m| m.composition)
            && ui
                .button(t("+ Sprite composé…"))
                .on_hover_text(t(
                    "Nouveau sprite fait de plusieurs sprites matériels superposés (couches)",
                ))
                .clicked()
        {
            // Taille du sprite qui sera créé (Spectrum Next : grille des tuiles).
            let size = self
                .new_sprite_for_mode(String::new())
                .map_or(sprite_core::Size::new(16, 16), |s| s.size);
            self.dialog = Some(crate::dialogs::Dialog::Layers(
                crate::layers_ui::LayersState::for_new(rule, size),
            ));
        }
        ui.horizontal(|ui| {
            if ui
                .button(t("Dupliquer"))
                .on_hover_text(t("Dupliquer le sprite courant"))
                .clicked()
            {
                self.duplicate_sprite();
            }
            if ui
                .button(t("Supprimer"))
                .on_hover_text(t("Supprimer le sprite courant"))
                .clicked()
            {
                self.remove_sprite();
            }
        });
        ui.separator();
        let cursor = self.doc.cursor;
        let mut select: Option<(SpriteRef, usize)> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (si, sheet) in self.doc.project.sheets.iter().enumerate() {
                egui::CollapsingHeader::new(format!("🗀 {} ({})", sheet.name, sheet.sprites.len()))
                    .id_salt(("planche", si))
                    .default_open(true)
                    .show(ui, |ui| {
                        for (pi, sprite) in sheet.sprites.iter().enumerate() {
                            let r = SpriteRef::new(si, pi);
                            let current = cursor.sprite == r;
                            let label = format!(
                                "{} {}×{}",
                                sprite.name, sprite.size.width, sprite.size.height
                            );
                            egui::CollapsingHeader::new(RichText::new(label).strong().color(
                                if current {
                                    Color32::from_rgb(230, 120, 30)
                                } else {
                                    ui.visuals().text_color()
                                },
                            ))
                            .id_salt(("sprite", si, pi))
                            .default_open(current)
                            .show(ui, |ui| {
                                for (ai, anim) in sprite.animations.iter().enumerate() {
                                    let sel = current && cursor.anim == ai;
                                    if ui
                                        .selectable_label(
                                            sel,
                                            tr!("▶ {} ({} fr.)", anim.name, anim.len()),
                                        )
                                        .clicked()
                                    {
                                        select = Some((r, ai));
                                    }
                                }
                            });
                        }
                    });
            }
        });
        if let Some((r, ai)) = select {
            self.doc.cancel_stroke();
            self.doc.cursor.sprite = r;
            self.doc.cursor.anim = ai;
            self.doc.cursor.frame = 0;
            self.doc.clamp_cursor();
            self.canvas.selection = None;
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(t("+ Animation")).clicked() {
                self.add_animation();
            }
            if ui.button(t("− Animation")).clicked() {
                self.remove_animation();
            }
        });
        let si = self.doc.cursor.sprite.sheet;
        if let Some(name) = self.doc.project.sheets.get(si).map(|s| s.name.clone()) {
            let mut renamed = None;
            ui.horizontal(|ui| {
                ui.label(t("Planche :"));
                renamed = text_commit(ui, egui::Id::new(("nom-planche", si)), &name, 140.0);
            });
            if let Some(new) = renamed {
                let mut p = self.doc.project.clone();
                p.sheets[si].name = new;
                let before = Box::new(self.doc.project.clone());
                if let Err(e) = self.doc.execute(Edit::Project {
                    before,
                    after: Box::new(p),
                }) {
                    self.notify(e);
                }
            }
        }
    }

    pub(crate) fn new_sprite_for_mode(&self, name: String) -> Option<Sprite> {
        let mode = self.doc.mode()?;
        let size = self.doc.sprite().map_or(mode.default_size, |s| s.size);
        let size = if mode.size_rule.accepts(size) {
            size
        } else {
            mode.default_size
        };
        let mut s = Sprite::new(name, size, default_fill(mode)).ok()?;
        s.palette = self.doc.sprite().map_or(0, |c| c.palette);
        Some(s)
    }

    fn add_sheet(&mut self) {
        let n = self.doc.project.sheets.len();
        let Some(mut sprite) = self.new_sprite_for_mode("sprite1".into()) else {
            return;
        };
        sprite.id = self.doc.project.next_sprite_id();
        let sheet = Sheet {
            name: tr!("Planche {}", n + 1),
            sprites: vec![sprite],
        };
        if self
            .doc
            .execute(Edit::InsertSheet {
                index: n,
                sheet: Box::new(sheet),
            })
            .is_ok()
        {
            self.doc.cursor.sprite = SpriteRef::new(n, 0);
            self.doc.cursor.anim = 0;
            self.doc.cursor.frame = 0;
        }
    }

    fn add_sprite(&mut self) {
        let sheet = self.doc.cursor.sprite.sheet;
        let n = self
            .doc
            .project
            .sheets
            .get(sheet)
            .map_or(0, |s| s.sprites.len());
        let Some(sprite) = self.new_sprite_for_mode(format!("sprite{}", n + 1)) else {
            return;
        };
        if self.doc.insert_new_sprite(sheet, n, sprite).is_ok() {
            self.doc.cursor.sprite = SpriteRef::new(sheet, n);
            self.doc.cursor.anim = 0;
            self.doc.cursor.frame = 0;
        }
    }

    fn duplicate_sprite(&mut self) {
        let r = self.doc.cursor.sprite;
        let Some(mut s) = self.doc.sprite().cloned() else {
            return;
        };
        s.name.push_str(t(" (copie)"));
        if self.doc.insert_new_sprite(r.sheet, r.sprite + 1, s).is_ok() {
            self.doc.cursor.sprite.sprite += 1;
        }
    }

    fn remove_sprite(&mut self) {
        let r = self.doc.cursor.sprite;
        let Some(s) = self.doc.sprite().cloned() else {
            return;
        };
        if let Err(e) = self.doc.execute(Edit::RemoveSprite {
            sheet: r.sheet,
            index: r.sprite,
            sprite: Box::new(s),
        }) {
            self.notify(e);
        }
    }

    fn add_animation(&mut self) {
        let r = self.doc.cursor.sprite;
        let Some(mut s) = self.doc.sprite().cloned() else {
            return;
        };
        let Some(mode) = self.doc.mode() else { return };
        let Ok(frame) = Frame::new(s.size, default_fill(mode)) else {
            return;
        };
        let n = s.animations.len();
        s.animations
            .push(Animation::new(format!("animation{}", n + 1), frame));
        if self.doc.replace_sprite(r, s).is_ok() {
            self.doc.cursor.anim = n;
            self.doc.cursor.frame = 0;
        }
    }

    fn remove_animation(&mut self) {
        let r = self.doc.cursor.sprite;
        let Some(mut s) = self.doc.sprite().cloned() else {
            return;
        };
        if s.animations.len() <= 1 {
            self.notify(t("Un sprite garde au moins une animation."));
            return;
        }
        s.animations.remove(self.doc.cursor.anim);
        if let Err(e) = self.doc.replace_sprite(r, s) {
            self.notify(e);
        }
    }

    /// Panneau de droite.
    pub fn right_panel(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::CollapsingHeader::new(t("Couleurs"))
                .id_salt("couleurs")
                .default_open(true)
                .show(ui, |ui| self.colors_ui(ui));
            egui::CollapsingHeader::new(t("Réglages de l'outil"))
                .id_salt("reglages-outil")
                .default_open(true)
                .show(ui, |ui| self.tool_settings_ui(ui));
            egui::CollapsingHeader::new(t("Sprite"))
                .id_salt("proprietes-sprite")
                .default_open(true)
                .show(ui, |ui| self.sprite_props_ui(ui));
            if self.doc.mode().is_some_and(|m| m.composition.is_some()) {
                egui::CollapsingHeader::new(t("Couches"))
                    .id_salt("couches")
                    .default_open(true)
                    .show(ui, |ui| self.layers_panel(ui));
            }
            egui::CollapsingHeader::new(t("Affichage"))
                .id_salt("affichage")
                .default_open(false)
                .show(ui, |ui| self.view_ui(ui));
            egui::CollapsingHeader::new(t("Diagnostics"))
                .id_salt("diagnostics")
                .default_open(true)
                .show(ui, |ui| self.diagnostics_ui(ui));
        });
    }

    fn colors_ui(&mut self, ui: &mut egui::Ui) {
        let Some(mode) = self.doc.mode() else { return };
        let Some(ctx) = self.doc.color_context() else {
            return;
        };
        match mode.color {
            ColorModel::Direct { alpha, .. } => {
                for (label, secondary) in [(t("Gauche"), false), (t("Droite"), true)] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        let ink = if secondary {
                            self.secondary
                        } else {
                            self.primary
                        };
                        let slot = usize::from(secondary);
                        let mut c = picker_start(ink, self.picker_edit[slot]);
                        let a = if alpha {
                            egui::color_picker::Alpha::BlendOrAdditive
                        } else {
                            egui::color_picker::Alpha::Opaque
                        };
                        if egui::color_picker::color_edit_button_srgba(ui, &mut c, a).changed() {
                            let [r, g, b, al] = c.to_srgba_unmultiplied();
                            let q = Ink::Color(ctx.quantize(Rgba8::new(
                                r,
                                g,
                                b,
                                if alpha { al } else { 255 },
                            )));
                            if secondary {
                                self.secondary = q
                            } else {
                                self.primary = q
                            }
                            self.picker_edit[slot] = Some((q, c));
                        }
                        if ui.small_button(t("transparent")).clicked() {
                            if secondary {
                                self.secondary = Ink::Erase
                            } else {
                                self.primary = Ink::Erase
                            }
                        }
                    });
                }
                ui.label(
                    RichText::new(t(
                        "Les couleurs choisies sont arrondies à la profondeur du mode.",
                    ))
                    .weak(),
                );
                if let Some(ham) = mode.ham() {
                    self.direct_palette_ui(ui, DirectPalette::Ham(ham), &ctx.base);
                } else if mode.base_palette().is_some() {
                    self.direct_palette_ui(ui, DirectPalette::Yae, &ctx.base);
                }
                ui.separator();
                self.scratch_palette_ui(ui, &ctx);
            }
            ColorModel::Indexed {
                physical,
                max_entries,
                rule,
            } => {
                let pal_idx = self.doc.sprite().map_or(0, |s| s.palette);
                let shared_by = self
                    .doc
                    .project
                    .sprites()
                    .filter(|(_, s)| s.palette == pal_idx)
                    .count();
                ui.label(tr!(
                    "Palette {} : {}/{} entrées ({}) — partagée par {} sprite(s)",
                    pal_idx + 1,
                    ctx.codes.len(),
                    max_entries,
                    match rule {
                        PaletteRule::Free => t("libre"),
                        PaletteRule::Fixed(_) => t("imposée par le matériel"),
                        PaletteRule::Roles(_) => t("registres matériels"),
                        PaletteRule::NickFixBias => t("libre (0–7) + bloc FIXBIAS (8–15)"),
                        PaletteRule::HalfBrite => t("libre (0–31) + demi-teintes (32–63)"),
                        PaletteRule::BackgroundAndSet(_) =>
                            t("fond libre (0) + jeu de couleurs fixes (1–3)"),
                        PaletteRule::SharedThenFixed { .. } =>
                            t("registres communs libres + couleurs imposées"),
                        PaletteRule::Slots(_) =>
                            t("registres communs à l'écran, couleurs admises propres à chacun"),
                        PaletteRule::Gtia(g) => g.describe(),
                    },
                    shared_by
                ));
                if let PaletteRule::BackgroundAndSet(sets) = rule {
                    self.color_set_ui(ui, mode, pal_idx, sets);
                }
                ui.label(RichText::new(t("Clic gauche : encre gauche ; clic droit : encre droite ; Maj+clic : éditer l'entrée.")).weak());
                let mut edit_entry: Option<usize> = None;
                // Mode composé : entrées groupées par couche (en-tête par
                // couche) ; sinon un seul groupe sans en-tête.
                let groups =
                    crate::layers_ui::palette_groups(mode, self.doc.sprite(), ctx.colors.len());
                for (gi, (header, indices)) in groups.iter().enumerate() {
                    if let Some(h) = header {
                        ui.label(RichText::new(h.as_str()).strong());
                    }
                    ui.horizontal_wrapped(|ui| {
                        if gi == 0 {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                            checker_swatch(ui, rect);
                            if resp.on_hover_text(t("Transparent / gomme")).clicked() {
                                self.primary = Ink::Erase;
                            }
                        }
                        for &i in indices {
                            let Some(c) = ctx.colors.get(i) else { continue };
                            let role = match rule {
                                PaletteRule::Roles(r) => r.get(i).copied(),
                                // Index transparent d'une palette libre (ex. MSX2).
                                _ if mode.transparency
                                    == sprite_core::Transparency::Index(i as u32) =>
                                {
                                    Some(SlotRole::Transparent)
                                }
                                _ => None,
                            };
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                            if role == Some(SlotRole::Transparent) {
                                checker_swatch(ui, rect);
                            } else {
                                ui.painter().rect_filled(
                                    rect,
                                    0.0,
                                    Color32::from_rgb(c.r, c.g, c.b),
                                );
                            }
                            let selected = self.primary == Ink::Color(i as u32);
                            ui.painter().rect_stroke(
                                rect,
                                0.0,
                                Stroke::new(
                                    if selected { 3.0 } else { 1.0 },
                                    if selected {
                                        Color32::from_rgb(230, 60, 40)
                                    } else {
                                        Color32::BLACK
                                    },
                                ),
                                StrokeKind::Inside,
                            );
                            let code = ctx.codes[i];
                            // Palettes par ligne (IIGS) : palette et couleur.
                            let bank = mode.line_palette().map_or_else(String::new, |b| {
                                tr!(
                                    " (palette {}, couleur {})",
                                    i / usize::from(b),
                                    i % usize::from(b)
                                )
                            });
                            // Mode remplissage : l'index 0 n'affiche pas sa couleur.
                            let bank = if mode.fill_mode() && i == 0 {
                                t(" (remplissage : répète le point de gauche)").to_owned()
                            } else {
                                bank
                            };
                            // Mode 640 : colonnes qui emploient cette entrée.
                            let bank = if mode
                                .constraints
                                .contains(&sprite_hardware::model::Constraint::Shr640Columns)
                            {
                                let k = [2, 3, 0, 1][(i / 4) % 4];
                                tr!(" (colonnes 4n+{k})")
                            } else {
                                bank
                            };
                            let tip = tr!(
                                "index {i}{bank} — {}{}",
                                physical.describe(code),
                                role.map_or_else(String::new, |r| format!(" — {}", r.label()))
                            );
                            let resp = resp.on_hover_text(tip);
                            let shift = ui.input(|inp| inp.modifiers.shift);
                            let fixed = match rule {
                                PaletteRule::Fixed(_) => true,
                                PaletteRule::SharedThenFixed { shared, .. } => {
                                    i >= usize::from(shared)
                                }
                                _ => false,
                            };
                            let derived = rule == PaletteRule::HalfBrite && i >= 32;
                            // Paire multicolore de l'Atari 8 bits : entrée 3 =
                            // OU des entrées 1 et 2, calculée par le GTIA.
                            let gtia_derived = matches!(
                                rule,
                                PaletteRule::Gtia(g) if g.derived_entry() == i
                                    && g == sprite_hardware::model::GtiaPalette::PlayerOr
                            );
                            let set_member =
                                matches!(rule, PaletteRule::BackgroundAndSet(_)) && i >= 1;
                            if resp.clicked() {
                                if shift && fixed {
                                    self.notify(t(
                                        "Palette imposée par le matériel : entrée non modifiable.",
                                    ));
                                } else if shift && set_member {
                                    self.notify(t(
                                        "Couleur du jeu fixe du matériel : choisir un autre jeu dans la liste « Palette du mode ».",
                                    ));
                                } else if shift && derived {
                                    self.notify(tr!(
                                        "Demi-teinte calculée par Denise : modifier l'entrée {}.",
                                        i - 32
                                    ));
                                } else if shift && gtia_derived {
                                    self.notify(
                                        sprite_hardware::palette_tools::PaletteToolError::GtiaDerived(i)
                                            .to_string(),
                                    );
                                } else if shift {
                                    edit_entry = Some(i)
                                } else if role != Some(SlotRole::Transparent) {
                                    self.primary = Ink::Color(i as u32)
                                } else {
                                    self.primary = Ink::Erase
                                }
                            }
                            if resp.secondary_clicked() {
                                self.secondary = if role == Some(SlotRole::Transparent) {
                                    Ink::Erase
                                } else {
                                    Ink::Color(i as u32)
                                };
                            }
                        }
                    });
                }
                if let Some(i) = edit_entry {
                    self.dialog = Some(Dialog::PaletteEntry {
                        index: i,
                        per_sprite: matches!(rule, PaletteRule::Roles(r) if r.get(i) == Some(&SlotRole::PerSprite)),
                        page: None,
                    });
                }
                if rule == PaletteRule::Free {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                ctx.codes.len() < max_entries,
                                egui::Button::new(t("+ entrée")),
                            )
                            .clicked()
                        {
                            let mut pal = self.doc.project.palettes[pal_idx].clone();
                            let before = pal.clone();
                            pal.entries.push(physical.nearest(Rgba8::WHITE));
                            if let Err(e) = self.doc.execute(Edit::Palette {
                                palette: pal_idx,
                                before,
                                after: pal,
                            }) {
                                self.notify(e);
                            }
                        }
                        if ui
                            .add_enabled(ctx.codes.len() > 1, egui::Button::new(t("− dernière")))
                            .on_hover_text(t(
                                "Les pixels utilisant cet index deviendront invalides (signalés)",
                            ))
                            .clicked()
                        {
                            let mut pal = self.doc.project.palettes[pal_idx].clone();
                            let before = pal.clone();
                            pal.entries.pop();
                            if let Err(e) = self.doc.execute(Edit::Palette {
                                palette: pal_idx,
                                before,
                                after: pal,
                            }) {
                                self.notify(e);
                            }
                        }
                    });
                }
                if matches!(rule, PaletteRule::Fixed(_)) {
                    ui.label(
                        RichText::new(t("Palette imposée par le matériel : non modifiable."))
                            .weak(),
                    );
                } else {
                    self.palette_tools_ui(ui);
                }
            }
        }
    }

    /// Palette d'un mode direct (registres de base Hold-And-Modify, palette
    /// de SCREEN 10/11) : clic = encre, Maj+clic = éditer l'entrée, boutons
    /// pour en ajouter ou retirer.
    /// Liste « Palette du mode » d'une règle fond + jeu imposé (CGA
    /// 320×200) : le jeu choisi remplace les entrées 1 à 3 en une seule
    /// étape d'annulation ; le fond (entrée 0) se règle par Maj+clic.
    fn color_set_ui(
        &mut self,
        ui: &mut egui::Ui,
        mode: &'static sprite_hardware::ModeProfile,
        pal_idx: usize,
        sets: &'static [sprite_hardware::model::ColorSet],
    ) {
        let sprite = self.doc.sprite().map(|_| self.doc.cursor.sprite);
        let Ok(scope) = sprite_hardware::palette_tools::PaletteScope::new(
            mode,
            &self.doc.project,
            pal_idx,
            sprite,
        ) else {
            return;
        };
        let current = scope.current_set();
        let mut chosen = current;
        ui.horizontal(|ui| {
            ui.label(t("Palette du mode"));
            egui::ComboBox::from_id_salt("jeu-couleurs")
                .selected_text(current.map_or(t("aucune (non conforme)"), |i| t(sets[i].name)))
                .show_ui(ui, |ui| {
                    for (i, set) in sets.iter().enumerate() {
                        ui.selectable_value(&mut chosen, Some(i), t(set.name));
                    }
                });
        });
        ui.label(
            RichText::new(t(
                "Entrée 0 : fond (Maj+clic pour le choisir parmi les 16 couleurs).",
            ))
            .weak(),
        );
        if let Some(i) = chosen.filter(|&i| Some(i) != current) {
            match scope.choose_set(&self.doc.project, i) {
                Ok(Some(edit)) => {
                    if let Err(e) = self.doc.execute(edit) {
                        self.notify(e);
                    }
                }
                Ok(None) => {}
                Err(e) => self.notify(e.to_string()),
            }
        }
    }

    fn direct_palette_ui(&mut self, ui: &mut egui::Ui, kind: DirectPalette, base: &[HwColor]) {
        let pal_idx = self.doc.sprite().map_or(0, |s| s.palette);
        ui.separator();
        ui.label(tr!(
            "{} : {}/{} (palette {})",
            kind.title(),
            base.len(),
            kind.max(),
            pal_idx + 1
        ));
        ui.label(RichText::new(kind.help()).weak());
        let mut edit_entry = None;
        ui.horizontal_wrapped(|ui| {
            for (i, &code) in base.iter().enumerate() {
                let c = kind.rgba(code);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_rgb(c.r, c.g, c.b));
                let selected = self.primary == Ink::Color(c.to_u32());
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(
                        if selected { 3.0 } else { 1.0 },
                        if selected {
                            Color32::from_rgb(230, 60, 40)
                        } else {
                            Color32::BLACK
                        },
                    ),
                    StrokeKind::Inside,
                );
                let resp = resp.on_hover_text(kind.hover(i, code));
                if resp.clicked() {
                    if ui.input(|inp| inp.modifiers.shift) {
                        edit_entry = Some(i);
                    } else {
                        self.primary = Ink::Color(c.to_u32());
                    }
                }
                if resp.secondary_clicked() {
                    self.secondary = Ink::Color(c.to_u32());
                }
            }
        });
        if let Some(index) = edit_entry {
            self.dialog = Some(Dialog::PaletteEntry {
                index,
                per_sprite: false,
                page: None,
            });
        }
        ui.horizontal(|ui| {
            let mut change: Option<bool> = None;
            if ui
                .add_enabled(base.len() < kind.max(), egui::Button::new(kind.add_label()))
                .clicked()
            {
                change = Some(true);
            }
            if ui
                .add_enabled(base.len() > 1, egui::Button::new(t("− dernier")))
                .on_hover_text(kind.remove_hint())
                .clicked()
            {
                change = Some(false);
            }
            if let Some(add) = change
                && let Some(before) = self.doc.project.palettes.get(pal_idx).cloned()
            {
                let mut after = before.clone();
                if add {
                    after.entries.push(kind.white());
                } else {
                    after.entries.pop();
                }
                if let Err(e) = self.doc.execute(Edit::Palette {
                    palette: pal_idx,
                    before,
                    after,
                }) {
                    self.notify(e);
                }
            }
        });
        self.palette_tools_ui(ui);
    }

    fn tool_settings_ui(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.settings;
        ui.label(RichText::new(self.tool.label()).strong());
        match self.tool {
            Tool::Brush
            | Tool::Eraser
            | Tool::Line
            | Tool::Polyline
            | Tool::Rect
            | Tool::Ellipse
            | Tool::Circle
            | Tool::Arc
            | Tool::Polygon
            | Tool::RegularPolygon => {
                ui.horizontal(|ui| {
                    ui.label(t("Épaisseur"));
                    ui.add(egui::DragValue::new(&mut s.brush.size).range(1..=32));
                    ui.radio_value(&mut s.brush.shape, BrushShape::Square, t("carrée"));
                    ui.radio_value(&mut s.brush.shape, BrushShape::Round, t("ronde"));
                });
            }
            _ => {}
        }
        match self.tool {
            Tool::Arc => {
                ui.horizontal(|ui| {
                    ui.label(t("Angles (°, sens horaire)"));
                    ui.add(egui::DragValue::new(&mut s.arc_start).range(-360.0..=720.0));
                    ui.label("→");
                    ui.add(egui::DragValue::new(&mut s.arc_end).range(-360.0..=720.0));
                });
            }
            Tool::RegularPolygon => {
                ui.horizontal(|ui| {
                    ui.label(t("Côtés"));
                    ui.add(egui::DragValue::new(&mut s.sides).range(3..=64));
                    ui.label(t("Rotation °"));
                    ui.add(egui::DragValue::new(&mut s.polygon_rotation).range(-360.0..=360.0));
                });
                ui.checkbox(&mut s.filled_polygon, t("Plein"));
            }
            Tool::Polygon => {
                ui.checkbox(&mut s.filled_polygon, t("Plein"));
            }
            Tool::Fill => {
                ui.radio_value(&mut s.connectivity, Connectivity::Four, t("4-connexité"));
                ui.radio_value(
                    &mut s.connectivity,
                    Connectivity::Eight,
                    t("8-connexité (diagonales)"),
                );
            }
            Tool::Spray => {
                ui.horizontal(|ui| {
                    ui.label(t("Rayon"));
                    ui.add(egui::DragValue::new(&mut s.spray_radius).range(1..=64));
                });
                ui.horizontal(|ui| {
                    ui.label(t("Points/seconde"));
                    ui.add(egui::DragValue::new(&mut s.spray_rate).range(1.0..=5000.0));
                });
                ui.horizontal(|ui| {
                    ui.label(t("Graine"));
                    ui.add(egui::DragValue::new(&mut s.spray_seed));
                });
            }
            Tool::Select => {
                ui.label(t("Glisser pour sélectionner ; glisser dans la sélection pour la déplacer. Ctrl+C/X/V, Suppr."));
            }
            _ => {}
        }
    }

    fn sprite_props_ui(&mut self, ui: &mut egui::Ui) {
        let r = self.doc.cursor.sprite;
        let Some(sprite) = self.doc.sprite().cloned() else {
            return;
        };
        let mut s = sprite.clone();
        ui.horizontal(|ui| {
            ui.label(t("Nom"));
            if let Some(n) = text_commit(ui, egui::Id::new(("nom-sprite", r)), &sprite.name, 160.0)
            {
                s.name = n;
            }
        });
        ui.label(tr!(
            "Taille : {}×{} (Image > Redimensionner)",
            s.size.width,
            s.size.height
        ));
        ui.horizontal(|ui| {
            ui.label(t("Origine"));
            ui.add(egui::DragValue::new(&mut s.origin.x).range(-4096..=4096));
            ui.add(egui::DragValue::new(&mut s.origin.y).range(-4096..=4096));
        });
        let n_pal = self.doc.project.palettes.len();
        ui.horizontal(|ui| {
            ui.label(t("Palette"));
            egui::ComboBox::from_id_salt("palette-sprite")
                .selected_text(format!("{}", s.palette + 1))
                .show_ui(ui, |ui| {
                    for i in 0..n_pal {
                        ui.selectable_value(
                            &mut s.palette,
                            i,
                            format!("{} — {}", i + 1, self.doc.project.palettes[i].name),
                        );
                    }
                });
            if ui
                .small_button(t("+ palette"))
                .on_hover_text(t("Nouvelle palette (copie de la courante) pour ce sprite"))
                .clicked()
            {
                let copy = self.doc.project.palettes[s.palette].clone();
                let mut p = self.doc.project.clone();
                p.palettes.push(sprite_core::Palette::new(
                    tr!("Palette {}", n_pal + 1),
                    copy.entries,
                ));
                if let Ok(sp) = p.sprite_mut(r) {
                    sp.palette = n_pal;
                }
                let before = Box::new(self.doc.project.clone());
                if let Err(e) = self.doc.execute(Edit::Project {
                    before,
                    after: Box::new(p),
                }) {
                    self.notify(e);
                }
            }
        });
        if !s.own_colors.is_empty() {
            ui.label(tr!("{} couleur(s) propre(s) au sprite", s.own_colors.len()));
        }
        if s != sprite
            && let Err(e) = self.doc.replace_sprite(r, s)
        {
            self.notify(e);
        }
    }

    fn view_ui(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.view.show_grid, t("Grille"));
        let (gw, gh) = self.grid_step();
        let (mut w, mut h) = (gw, gh);
        ui.horizontal(|ui| {
            ui.label(t("Pas"));
            let a = ui
                .add(egui::DragValue::new(&mut w).range(1..=256))
                .changed();
            let b = ui
                .add(egui::DragValue::new(&mut h).range(1..=256))
                .changed();
            if a || b {
                self.view.grid_override = Some((w, h));
            }
            if ui.small_button(t("défaut")).clicked() {
                self.view.grid_override = None;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Zoom");
            ui.add(egui::Slider::new(&mut self.view.zoom, 1..=64));
        });
        ui.checkbox(&mut self.view.checker, t("Damier"));
        if self.view.checker {
            let mut cell = self.checker_cell();
            ui.horizontal(|ui| {
                ui.label(t("Case du damier"));
                if ui
                    .add(egui::DragValue::new(&mut cell).range(1..=64))
                    .changed()
                {
                    self.view.checker_cell = Some(cell);
                }
                if ui
                    .small_button(t("auto"))
                    .on_hover_text(t("Taille des blocs d'attributs du mode (8×8 sur Spectrum)"))
                    .clicked()
                {
                    self.view.checker_cell = None;
                }
            });
        }
        ui.checkbox(
            &mut self.view.block_overlay,
            t("Damier des blocs d'attributs (K)"),
        )
        .on_hover_text(t(
            "Voile alterné sur les blocs : chaque case ne peut contenir qu'une encre et un papier.",
        ));
        if !self.view.checker {
            ui.horizontal(|ui| {
                ui.label(t("Fond"));
                ui.color_edit_button_srgb(&mut self.view.bg_color);
            });
        }
        ui.checkbox(&mut self.view.apply_aspect, t("Ratio des pixels du mode"));
        ui.checkbox(
            &mut self.view.show_clash,
            t("Encadrer les blocs non conformes"),
        );
        let ntsc = self
            .doc
            .mode()
            .is_some_and(|m| sprite_hardware::profiles::apple2::ntsc_preview(m.id).is_some());
        if ntsc {
            ui.checkbox(
                &mut self.view.ntsc_preview,
                t("Aperçu NTSC (franges du moniteur couleur)"),
            )
            .on_hover_text(
                t("Couleurs calculées comme par un moniteur couleur (algorithme de MAME) : franges aux \
                 transitions de couleur. Le dessin reste dans les couleurs du mode ; points transparents comptés noirs."),
            );
        }
        ui.separator();
        ui.checkbox(&mut self.view.onion_enabled, t("Table lumineuse"));
        ui.horizontal(|ui| {
            ui.label(t("Avant"));
            ui.add(egui::DragValue::new(&mut self.view.onion.before).range(0..=8));
            ui.label(t("Après"));
            ui.add(egui::DragValue::new(&mut self.view.onion.after).range(0..=8));
        });
        ui.add(egui::Slider::new(&mut self.view.onion.opacity, 0.05..=1.0).text(t("opacité")));
        ui.checkbox(
            &mut self.view.onion.tint,
            t("Teinter (rouge avant, bleu après)"),
        );
        ui.checkbox(&mut self.view.onion.wrap, t("Boucler aux extrémités"));
    }

    fn diagnostics_ui(&mut self, ui: &mut egui::Ui) {
        let project = self.doc.project.clone();
        let report = self.doc.report().clone();
        if report.diagnostics.is_empty() {
            ui.label(
                RichText::new(t("Aucun problème : le projet respecte la machine cible."))
                    .color(Color32::from_rgb(40, 160, 60)),
            );
            return;
        }
        let c = self.doc.cursor;
        ui.horizontal(|ui| {
            let has_frame_errors = report
                .for_frame(c.sprite, c.anim, c.frame)
                .any(|d| d.severity == Severity::Error);
            if ui
                .add_enabled(has_frame_errors, egui::Button::new(t("Réparer la frame…")))
                .on_hover_text(t("Aperçu de la réparation assistée, annulable"))
                .clicked()
            {
                self.dialog = Some(Dialog::repair(self));
            }
        });
        for (i, d) in report.diagnostics.iter().enumerate().take(300) {
            let color = match d.severity {
                Severity::Error => Color32::from_rgb(220, 50, 40),
                Severity::Warning => Color32::from_rgb(220, 150, 20),
                Severity::Info => ui.visuals().text_color(),
            };
            let text = RichText::new(format!(
                "{} {}",
                match d.severity {
                    Severity::Error => "✖",
                    Severity::Warning => "⚠",
                    Severity::Info => "ℹ",
                },
                d.message
            ))
            .color(color);
            let resp = ui.selectable_label(self.selected_diag == Some(i), text);
            let resp = resp.on_hover_text(tr!(
                "{}\n{}\ncode : {}",
                d.location.describe(Some(&project)),
                d.suggestion.clone().unwrap_or_default(),
                d.code
            ));
            if resp.clicked() && d.location.scene.is_some() {
                // Diagnostic de scène : coordonnées de la scène, ouvert dans
                // la fenêtre des scènes plutôt que sur le canevas du sprite.
                self.selected_diag = Some(i);
                self.scenes.open = true;
                self.scenes.index = d.location.scene.unwrap_or(0);
                self.scenes.selected = d.location.placement;
                self.scenes.draft = None;
            } else if resp.clicked() {
                self.selected_diag = Some(i);
                if let (Some(s), Some(a), Some(f)) =
                    (d.location.sprite, d.location.anim, d.location.frame)
                {
                    self.doc.cursor.sprite = s;
                    self.doc.cursor.anim = a;
                    self.doc.cursor.frame = f;
                    self.doc.clamp_cursor();
                } else if let Some(s) = d.location.sprite {
                    self.doc.cursor.sprite = s;
                    self.doc.clamp_cursor();
                }
                self.canvas.highlight = d.location.region;
            }
        }
        if report.diagnostics.len() > 300 {
            ui.label(tr!("… {} autres", report.diagnostics.len() - 300));
        }
    }

    fn thumbnail(
        &mut self,
        ctx: &egui::Context,
        key: (usize, usize, usize, usize),
        frame: &Frame,
    ) -> Option<egui::TextureHandle> {
        // Fond des vignettes : celui du canevas (damier ou couleur unie
        // choisie dans Affichage) ; il fait partie de la clé du cache.
        let background = if self.view.checker {
            self.checker_background()
        } else {
            let [r, g, b] = self.view.bg_color;
            Background::Solid(Rgba8::rgb(r, g, b))
        };
        if let Some((rev, bg, t)) = self.thumbs.get(&key)
            && *rev == self.doc.revision
            && *bg == background
        {
            return Some(t.clone());
        }
        let mode = self.doc.mode()?;
        let cctx = self.doc.color_context()?;
        let img = render_frame(frame, &cctx, mode.transparency);
        let mut bg = background.image(img.size);
        bg.draw(&img, 0, 0, 1.0);
        let Image { size, .. } = bg;
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [size.width as usize, size.height as usize],
            &bg.to_rgba_bytes(),
        );
        let tex = ctx.load_texture(
            format!("vignette{key:?}"),
            color,
            egui::TextureOptions::NEAREST,
        );
        self.thumbs
            .insert(key, (self.doc.revision, background, tex.clone()));
        Some(tex)
    }

    /// Timeline : propriétés de l'animation, lecture, vignettes des frames.
    pub fn timeline(&mut self, ui: &mut egui::Ui) {
        let aref = self.doc.cursor.anim_ref();
        let Ok(anim) = self.doc.project.animation(aref).cloned() else {
            ui.label(t("Aucune animation."));
            return;
        };
        ui.horizontal(|ui| {
            // Contrôles de lecture.
            if self
                .icons
                .button(
                    ui,
                    Icon::Drawn(Glyph::StepBack),
                    false,
                    t("Image précédente ( , )"),
                )
                .clicked()
            {
                self.step_frame(-1);
            }
            let play_icon = if self.player.playing {
                Glyph::Pause
            } else {
                Glyph::Play
            };
            if self
                .icons
                .button(
                    ui,
                    Icon::Drawn(play_icon),
                    self.player.playing,
                    t("Lecture / pause (Espace)"),
                )
                .clicked()
            {
                self.toggle_play();
            }
            if self
                .icons
                .button(
                    ui,
                    Icon::Drawn(Glyph::Stop),
                    false,
                    t("Arrêt (retour au début)"),
                )
                .clicked()
            {
                let n = self.frame_count();
                self.player.stop(n);
                self.doc.cursor.frame = self.player.frame;
            }
            if self
                .icons
                .button(
                    ui,
                    Icon::Drawn(Glyph::StepForward),
                    false,
                    t("Image suivante ( . )"),
                )
                .clicked()
            {
                self.step_frame(1);
            }
            ui.separator();
            // Propriétés de l'animation (modifiables).
            let mut a = anim.clone();
            ui.label(t("Animation"));
            if let Some(n) = text_commit(ui, egui::Id::new(("nom-anim", aref)), &anim.name, 100.0) {
                a.name = n;
            }
            ui.label("FPS");
            // La cadence n'est enregistrée qu'à la fin du glisser (une étape).
            let fps_id = egui::Id::new(("fps", aref));
            let mut fps = ui
                .data_mut(|d| d.get_temp::<f32>(fps_id))
                .unwrap_or(anim.fps);
            let resp = ui.add(egui::DragValue::new(&mut fps).range(0.5..=120.0).speed(0.2));
            if resp.dragged() || resp.has_focus() {
                ui.data_mut(|d| d.insert_temp(fps_id, fps));
            } else {
                ui.data_mut(|d| d.remove::<f32>(fps_id));
                a.fps = fps;
            }
            egui::ComboBox::from_id_salt("boucle")
                .selected_text(match a.loop_mode {
                    LoopMode::Loop => t("Boucle"),
                    LoopMode::PingPong => t("Ping-pong"),
                    LoopMode::Once => t("Une fois"),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut a.loop_mode, LoopMode::Loop, t("Boucle"));
                    ui.selectable_value(&mut a.loop_mode, LoopMode::PingPong, t("Ping-pong"));
                    ui.selectable_value(&mut a.loop_mode, LoopMode::Once, t("Une fois"));
                });
            let mut reverse = a.direction == PlayDirection::Reverse;
            ui.checkbox(&mut reverse, t("Sens inverse"));
            a.direction = if reverse {
                PlayDirection::Reverse
            } else {
                PlayDirection::Forward
            };
            if a != anim {
                let r = self.doc.cursor.sprite;
                if let Some(mut s) = self.doc.sprite().cloned() {
                    if let Some(slot) = s.animations.get_mut(self.doc.cursor.anim) {
                        *slot = a;
                    }
                    if let Err(e) = self.doc.replace_sprite(r, s) {
                        self.notify(e);
                    }
                }
            }
            ui.separator();
            ui.label(tr!("Frame {}/{}", self.displayed_frame() + 1, anim.len()));
        });
        ui.horizontal(|ui| {
            let cur = self.doc.cursor.frame;
            if self
                .icons
                .button(
                    ui,
                    ids::FRAME_DUPLICATE,
                    false,
                    t("Nouvelle frame : copie de la frame courante, insérée après"),
                )
                .clicked()
            {
                self.insert_frame(cur + 1, true);
            }
            if self
                .icons
                .button(
                    ui,
                    ids::FRAME_INSERT_BEFORE,
                    false,
                    t("Insérer une copie avant la frame courante"),
                )
                .clicked()
            {
                self.insert_frame(cur, true);
            }
            if self
                .icons
                .button(
                    ui,
                    ids::FRAME_INSERT_START,
                    false,
                    t("Insérer une frame vide au début"),
                )
                .clicked()
            {
                self.insert_frame(0, false);
            }
            if self
                .icons
                .button(
                    ui,
                    ids::FRAME_APPEND_END,
                    false,
                    t("Ajouter une frame vide à la fin"),
                )
                .clicked()
            {
                let n = self.frame_count();
                self.insert_frame(n, false);
            }
            if self
                .icons
                .button(
                    ui,
                    Icon::Drawn(Glyph::Left),
                    false,
                    t("Déplacer la frame vers la gauche"),
                )
                .clicked()
                && cur > 0
            {
                if let Err(e) = self.doc.execute(Edit::MoveFrame {
                    anim: aref,
                    from: cur,
                    to: cur - 1,
                }) {
                    self.notify(e);
                }
                self.doc.cursor.frame = cur - 1;
            }
            if self
                .icons
                .button(
                    ui,
                    Icon::Drawn(Glyph::Right),
                    false,
                    t("Déplacer la frame vers la droite"),
                )
                .clicked()
                && cur + 1 < anim.len()
            {
                if let Err(e) = self.doc.execute(Edit::MoveFrame {
                    anim: aref,
                    from: cur,
                    to: cur + 1,
                }) {
                    self.notify(e);
                }
                self.doc.cursor.frame = cur + 1;
            }
            if self
                .icons
                .button(
                    ui,
                    Icon::Drawn(Glyph::Delete),
                    false,
                    t("Supprimer la frame courante"),
                )
                .clicked()
                && let Ok(f) = self.doc.project.frame(self.doc.cursor.frame_ref()).cloned()
                && let Err(e) = self.doc.execute(Edit::RemoveFrame {
                    anim: aref,
                    index: cur,
                    frame: Box::new(f),
                })
            {
                self.notify(e);
            }
            ui.separator();
            // Vignettes : l'animation est relue ici, car les boutons
            // ci-dessus (déplacer, supprimer, insérer) ont pu la modifier
            // depuis la copie faite en tête de fonction ; sinon les vignettes
            // seraient calculées sur l'ancien ordre et mises en cache avec la
            // nouvelle révision (affichage en retard d'une modification).
            let Ok(anim) = self.doc.project.animation(aref).cloned() else {
                return;
            };
            let aspect = self
                .doc
                .mode()
                .map_or(1.0, |m| m.pixel_aspect.x as f32 / m.pixel_aspect.y as f32);
            let shown = self.displayed_frame();
            let mut clicked: Option<usize> = None;
            egui::ScrollArea::horizontal()
                .id_salt("vignettes")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (i, f) in anim.frames.iter().enumerate() {
                            let key = (aref.sprite.sheet, aref.sprite.sprite, aref.anim, i);
                            let Some(tex) = self.thumbnail(ui.ctx(), key, f) else {
                                continue;
                            };
                            let s = f.size();
                            let h = 64.0;
                            let w =
                                (h * s.width as f32 / s.height as f32 * aspect).clamp(16.0, 160.0);
                            ui.vertical(|ui| {
                                let resp = ui.add(
                                    egui::Image::from_texture((tex.id(), Vec2::new(w, h)))
                                        .sense(Sense::click()),
                                );
                                if i == shown {
                                    ui.painter().rect_stroke(
                                        resp.rect.expand(2.0),
                                        0.0,
                                        Stroke::new(2.0, Color32::from_rgb(230, 120, 30)),
                                        StrokeKind::Outside,
                                    );
                                }
                                if resp.clicked() {
                                    clicked = Some(i);
                                }
                                ui.label(format!("{}", i + 1));
                            });
                        }
                    });
                });
            if let Some(i) = clicked {
                self.doc.cancel_stroke();
                self.player.pause();
                self.doc.cursor.frame = i;
            }
        });
    }

    fn insert_frame(&mut self, index: usize, copy_current: bool) {
        let aref = self.doc.cursor.anim_ref();
        let Some(mode) = self.doc.mode() else { return };
        let frame = if copy_current {
            self.doc.frame().cloned()
        } else {
            self.doc
                .sprite()
                .and_then(|s| Frame::new(s.size, default_fill(mode)).ok())
        };
        let Some(frame) = frame else { return };
        if self
            .doc
            .execute(Edit::InsertFrame {
                anim: aref,
                index,
                frame: Box::new(frame),
            })
            .is_ok()
        {
            self.doc.cursor.frame = index;
        }
    }
}

/// Couleur de départ du sélecteur d'une encre en couleur directe : la valeur
/// saisie si l'encre est toujours celle qu'elle a produite (`edit`), sinon
/// la couleur de l'encre ; noir opaque pour l'encre transparente (une
/// couleur `Color32` transparente est prémultipliée et ferait perdre toute
/// composante saisie ensuite).
fn picker_start(ink: Ink, edit: Option<(Ink, Color32)>) -> Color32 {
    match (ink, edit) {
        (_, Some((produced, typed))) if produced == ink => typed,
        (Ink::Color(v), _) => {
            let c = Rgba8::from_u32(v);
            Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
        }
        (Ink::Erase, _) => Color32::BLACK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_keeps_typed_value_until_ink_changes_elsewhere() {
        // Valeur tapée 128 arrondie à 136 (4 bits) : le sélecteur garde 128.
        let typed = Color32::from_rgb(128, 0, 0);
        let produced = Ink::Color(Rgba8::rgb(136, 0, 0).to_u32());
        assert_eq!(picker_start(produced, Some((produced, typed))), typed);
        // Encre changée ailleurs (palette, pipette) : on repart de l'encre.
        let other = Ink::Color(Rgba8::rgb(0, 255, 0).to_u32());
        assert_eq!(
            picker_start(other, Some((produced, typed))),
            Color32::from_rgb(0, 255, 0)
        );
        // Encre transparente : noir opaque (pas de couleur prémultipliée).
        assert_eq!(picker_start(Ink::Erase, None), Color32::BLACK);
    }
}

/// Palette d'un mode en couleur directe.
#[derive(Debug, Clone, Copy)]
enum DirectPalette {
    /// Registres de base Hold-And-Modify (Amiga).
    Ham(HamMode),
    /// Palette de SCREEN 10/11 (V9958, 16 couleurs parmi 512).
    Yae,
}

impl DirectPalette {
    fn title(self) -> String {
        match self {
            Self::Ham(ham) => tr!("Registres de base {}", ham.label()),
            Self::Yae => t("Palette SCREEN 10/11").into(),
        }
    }
    fn help(self) -> &'static str {
        match self {
            Self::Ham(_) => t(
                "Une couleur de base est permise partout ; ailleurs, une seule composante peut changer par rapport au pixel de gauche. Maj+clic : éditer le registre.",
            ),
            Self::Yae => t(
                "Une couleur de la palette est permise partout (masquage au pixel près) ; les autres couleurs sont en YJK (luminance paire, chrominance commune par groupe de 4, groupe entièrement opaque). Maj+clic : éditer l'entrée ; les pixels de cette couleur la suivent.",
            ),
        }
    }
    fn max(self) -> usize {
        match self {
            Self::Ham(ham) => ham.base_entries(),
            Self::Yae => 16,
        }
    }
    fn rgba(self, code: HwColor) -> Rgba8 {
        match self {
            Self::Ham(ham) => sprite_hardware::ham::rgba_of(ham, code.0),
            Self::Yae => sprite_hardware::yae::PALETTE_PHYSICAL
                .to_rgba(code)
                .unwrap_or(Rgba8::BLACK),
        }
    }
    fn hover(self, i: usize, code: HwColor) -> String {
        match self {
            Self::Ham(ham) => {
                let digits = (ham.component_bits() * 3 / 4) as usize; // 3 en HAM6, 6 en HAM8
                format!("COLOR{i:02} — ${:0digits$X}", code.0)
            }
            Self::Yae => tr!(
                "entrée {i} — {}",
                sprite_hardware::yae::PALETTE_PHYSICAL.describe(code)
            ),
        }
    }
    fn add_label(self) -> &'static str {
        match self {
            Self::Ham(_) => t("+ registre"),
            Self::Yae => t("+ entrée"),
        }
    }
    fn remove_hint(self) -> &'static str {
        match self {
            Self::Ham(_) => {
                t("Les pixels qui utilisaient ce registre peuvent devenir inaccessibles (signalés)")
            }
            Self::Yae => t(
                "Les pixels de cette couleur ne sont plus des pixels de palette (signalés s'ils ne sont pas exprimables en YJK)",
            ),
        }
    }
    fn white(self) -> HwColor {
        match self {
            // Blanc : $FFF en HAM6, $FFFFFF en HAM8.
            Self::Ham(ham) => HwColor(sprite_hardware::ham::code_of(ham, Rgba8::WHITE)),
            Self::Yae => HwColor(0x1FF),
        }
    }
}
