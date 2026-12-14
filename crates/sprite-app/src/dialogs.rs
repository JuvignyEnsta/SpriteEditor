//! Fenêtres de dialogue : nouveau projet, conversion (avec aperçu des
//! pertes), export, import PNG, réparation assistée, transformations,
//! édition de palette, informations et aide.

use crate::app::{EditorApp, PendingAction};
use crate::color_wheel::{self, PickerView};
use crate::document::{Document, EditMode, StrokeOutcome};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2};
use sprite_core::tools::filter::{FilterKind, apply_filter};
use sprite_core::tools::transform::{self, Anchor};
use sprite_core::{CoreError, Edit, Frame, FrameRef, HwColor, Project, Rgba8, Size, SpriteRef};
use sprite_formats::export::{ExportScope, exporters_for, run_export, write_outputs};
use sprite_formats::import::{ImportOptions, PaletteStrategy, import_png};
use sprite_hardware::color_wheel::wheel_supported;
use sprite_hardware::convert::{Conversion, ConversionOptions, convert_project};
use sprite_hardware::model::{
    ColorModel, Constraint, PaletteRule, PhysicalPalette, default_fill, default_palette,
};
use sprite_hardware::palette_tools::PaletteScope;
use sprite_hardware::repair::{RepairOutcome, repair_sprite_frame};
use sprite_hardware::validate::validate_project;
use sprite_hardware::{Severity, machines};
use sprite_i18n::{t, tr};
use std::path::PathBuf;

/// État du dialogue « nouveau projet ».
pub struct NewProjectState {
    name: String,
    machine: usize,
    mode: usize,
    width: u32,
    height: u32,
}

/// État du dialogue de conversion.
pub struct ConvertState {
    machine: usize,
    mode: usize,
    repair: bool,
    preview: Option<Conversion>,
    error: Option<String>,
}

/// État du dialogue d'export.
pub struct ExportState {
    exporter: usize,
    current_sprite: bool,
    dir: String,
    result: Option<String>,
}

/// État du dialogue d'import.
pub struct ImportState {
    path: String,
    slice: bool,
    cell_w: u32,
    cell_h: u32,
    rebuild: bool,
    result: Option<String>,
}

/// Paramètres de redimensionnement.
pub struct ResizeState {
    width: u32,
    height: u32,
    scale: bool,
    anchor: Anchor,
    whole_sheet: bool,
    /// Taille du sprite courant à l'ouverture (référence du facteur).
    reference: Size,
}

/// Dialogue ouvert.
pub enum Dialog {
    /// Message simple.
    Message(String),
    /// Confirmation d'abandon des modifications.
    ConfirmDiscard(PendingAction),
    /// Nouveau projet.
    NewProject(NewProjectState),
    /// Conversion de machine.
    Convert(ConvertState),
    /// Export.
    Export(ExportState),
    /// Import PNG.
    Import(ImportState),
    /// Réparation assistée d'une frame.
    Repair {
        /// Frame visée.
        at: FrameRef,
        /// Résultat calculé.
        outcome: RepairOutcome,
    },
    /// Redimensionnement.
    Resize(ResizeState),
    /// Décalage de n pixels.
    Shift {
        /// Décalage horizontal.
        dx: i32,
        /// Décalage vertical.
        dy: i32,
        /// Bouclage.
        wrap: bool,
        /// Toutes les frames de l'animation.
        all: bool,
    },
    /// Rotation d'un angle quelconque.
    Rotate {
        /// Angle en degrés.
        angle: f64,
        /// Toutes les frames de l'animation.
        all: bool,
    },
    /// Édition d'une entrée de palette.
    PaletteEntry {
        /// Index logique.
        index: usize,
        /// Registre propre au sprite.
        per_sprite: bool,
        /// Page affichée pour les grandes palettes physiques (par pages de
        /// 256 couleurs) ; `None` = page de la couleur courante.
        page: Option<usize>,
    },
    /// Informations sur le mode.
    ModeInfo,
    /// Raccourcis.
    Shortcuts,
    /// À propos.
    About,
    /// Préférences (langue) ; l'état est la langue choisie.
    Preferences(sprite_i18n::Lang),
    /// Couches d'un sprite composé : création d'un sprite composé ou
    /// conversion du sprite courant.
    Layers(crate::layers_ui::LayersState),
}

impl Dialog {
    /// Dialogue « nouveau projet ».
    pub fn new_project() -> Self {
        Dialog::NewProject(NewProjectState {
            name: t("Nouveau projet").into(),
            machine: 0,
            mode: 0,
            width: 32,
            height: 32,
        })
    }

    /// Dialogue de conversion.
    pub fn convert(_app: &EditorApp) -> Self {
        Dialog::Convert(ConvertState {
            machine: 0,
            mode: 0,
            repair: false,
            preview: None,
            error: None,
        })
    }

    /// Dialogue d'export.
    pub fn export(app: &EditorApp) -> Self {
        let dir = app.doc.path.as_ref().and_then(|p| p.parent()).map_or_else(
            || "export".into(),
            |p| p.join("export").display().to_string(),
        );
        Dialog::Export(ExportState {
            exporter: 0,
            current_sprite: false,
            dir,
            result: None,
        })
    }

    /// Dialogue d'import.
    pub fn import(app: &EditorApp) -> Self {
        let size = app.doc.sprite().map_or(Size::new(16, 16), |s| s.size);
        Dialog::Import(ImportState {
            path: String::new(),
            slice: false,
            cell_w: size.width,
            cell_h: size.height,
            rebuild: false,
            result: None,
        })
    }

    /// Dialogue de réparation de la frame courante (message si rien à faire).
    pub fn repair(app: &EditorApp) -> Self {
        let at = app.doc.cursor.frame_ref();
        let (Some(mode), Some(ctx), Some(sprite), Some(frame)) = (
            app.doc.mode(),
            app.doc.color_context(),
            app.doc.sprite(),
            app.doc.frame(),
        ) else {
            return Dialog::Message(t("Aucune frame à réparer.").into());
        };
        match repair_sprite_frame(mode, &ctx, sprite, frame) {
            Some(outcome) => Dialog::Repair { at, outcome },
            None => Dialog::Message(t("Rien à réparer automatiquement dans cette frame.").into()),
        }
    }
}

/// Menu « Image ».
pub fn image_menu(app: &mut EditorApp, ui: &mut egui::Ui) {
    if ui.button(t("Décaler de n pixels…")).clicked() {
        app.dialog = Some(Dialog::Shift {
            dx: 1,
            dy: 0,
            wrap: true,
            all: false,
        });
        ui.close();
    }
    if ui.button(t("Miroir horizontal")).clicked() {
        apply_frame_op(app, false, |f, _| transform::flip_horizontal(f));
        ui.close();
    }
    if ui.button(t("Miroir vertical")).clicked() {
        apply_frame_op(app, false, |f, _| transform::flip_vertical(f));
        ui.close();
    }
    if ui.button(t("Rotation 90° horaire")).clicked() {
        rotate_quarter(app, true);
        ui.close();
    }
    if ui.button(t("Rotation 90° antihoraire")).clicked() {
        rotate_quarter(app, false);
        ui.close();
    }
    if ui.button(t("Rotation d'un angle…")).clicked() {
        app.dialog = Some(Dialog::Rotate {
            angle: 15.0,
            all: false,
        });
        ui.close();
    }
    ui.separator();
    if ui
        .button(t("Redimensionner le sprite / la planche…"))
        .clicked()
    {
        let size = app.doc.sprite().map_or(Size::new(16, 16), |s| s.size);
        app.dialog = Some(Dialog::Resize(ResizeState {
            width: size.width,
            height: size.height,
            scale: false,
            anchor: Anchor::TopLeft,
            whole_sheet: false,
            reference: size,
        }));
        ui.close();
    }
    ui.separator();
    if ui.button(t("Flouter (sélection ou frame)")).clicked() {
        filter(app, FilterKind::Blur);
        ui.close();
    }
    if ui.button(t("Accentuer (sélection ou frame)")).clicked() {
        filter(app, FilterKind::Sharpen);
        ui.close();
    }
    ui.separator();
    if ui.button(t("Réparer la frame (mode assisté)…")).clicked() {
        app.dialog = Some(Dialog::repair(app));
        ui.close();
    }
    if ui.button(t("Supprimer le masque de la frame")).clicked() {
        let at = app.doc.cursor.frame_ref();
        if let Some(mut f) = app.doc.frame().cloned() {
            f.mask = None;
            let o = app.doc.replace_frame(at, f, app.edit_mode);
            app.report_outcome(o);
        }
        ui.close();
    }
}

fn filter(app: &mut EditorApp, kind: FilterKind) {
    let (Some(mode), Some(ctx), Some(frame)) =
        (app.doc.mode(), app.doc.color_context(), app.doc.frame())
    else {
        return;
    };
    let region = app.canvas.selection.unwrap_or(frame.size().rect());
    let out = apply_filter(
        frame,
        region,
        kind,
        mode.transparency,
        |v| ctx.rgba(v),
        |c| ctx.quantize(c),
    );
    let at = app.doc.cursor.frame_ref();
    let o = app.doc.replace_frame(at, out, app.edit_mode);
    app.report_outcome(o);
    app.notify(t(
        "Filtre appliqué puis réindexé dans les couleurs autorisées.",
    ));
}

/// Applique une opération à la frame courante ou à toutes les frames de
/// l'animation courante.
fn apply_frame_op(
    app: &mut EditorApp,
    all: bool,
    op: impl Fn(&Frame, sprite_core::Transparency) -> Result<Frame, CoreError>,
) {
    let Some(mode) = app.doc.mode() else { return };
    let t = mode.transparency;
    if !all {
        let at = app.doc.cursor.frame_ref();
        let Some(f) = app.doc.frame() else { return };
        match op(f, t) {
            Ok(new) => {
                let o = app.doc.replace_frame(at, new, app.edit_mode);
                app.report_outcome(o);
            }
            Err(e) => app.notify(e.to_string()),
        }
        return;
    }
    let r = app.doc.cursor.sprite;
    let Some(mut s) = app.doc.sprite().cloned() else {
        return;
    };
    let ai = app.doc.cursor.anim;
    let Some(anim) = s.animations.get_mut(ai) else {
        return;
    };
    match transform::map_frames(&anim.frames, |f| op(f, t)) {
        Ok(frames) => {
            anim.frames = frames;
            commit_sprite(app, r, s);
        }
        Err(e) => app.notify(e.to_string()),
    }
}

/// Enregistre un sprite transformé, avec la règle du mode strict.
fn commit_sprite(app: &mut EditorApp, r: SpriteRef, new: sprite_core::Sprite) {
    let mut trial = app.doc.project.clone();
    let before_errors = validate_project(&trial).error_count();
    if let Ok(s) = trial.sprite_mut(r) {
        *s = new.clone();
    }
    let after = validate_project(&trial);
    if after.error_count() > before_errors {
        let first = after
            .diagnostics
            .iter()
            .find(|d| d.severity == Severity::Error)
            .map(|d| d.message.clone())
            .unwrap_or_default();
        if app.edit_mode == EditMode::Strict {
            app.report_outcome(StrokeOutcome::Rejected(first));
            return;
        }
        app.report_outcome(StrokeOutcome::Committed(Some(first)));
    }
    if let Err(e) = app.doc.replace_sprite(r, new) {
        app.notify(e);
    }
}

fn rotate_quarter(app: &mut EditorApp, cw: bool) {
    let Some(sprite) = app.doc.sprite().cloned() else {
        return;
    };
    if sprite.size.width == sprite.size.height {
        apply_frame_op(app, false, |f, _| transform::rotate_quarter(f, cw));
        return;
    }
    // Sprite non carré : toutes les frames tournent et la taille est transposée.
    let mut s = sprite;
    for a in &mut s.animations {
        match transform::map_frames(&a.frames, |f| transform::rotate_quarter(f, cw)) {
            Ok(fr) => a.frames = fr,
            Err(e) => {
                app.notify(e.to_string());
                return;
            }
        }
    }
    s.size = Size::new(s.size.height, s.size.width);
    let r = app.doc.cursor.sprite;
    commit_sprite(app, r, s);
    app.notify(t(
        "Sprite non carré : rotation appliquée à toutes les frames (taille transposée).",
    ));
}

fn resize_sprite(
    s: &sprite_core::Sprite,
    st: &ResizeState,
    t: sprite_core::Transparency,
) -> Result<sprite_core::Sprite, CoreError> {
    let mut out = s.clone();
    let (w, h) = if st.whole_sheet && st.scale {
        // Changement de résolution de la planche : le facteur demandé pour le
        // sprite courant (taille cible / taille de référence) est appliqué à
        // chaque sprite.
        let scale = |v: u32, num: u32, den: u32| {
            ((v as u64 * num as u64 + den as u64 / 2) / den.max(1) as u64).max(1) as u32
        };
        (
            scale(s.size.width, st.width, st.reference.width),
            scale(s.size.height, st.height, st.reference.height),
        )
    } else {
        (st.width, st.height)
    };
    let size = Size::new(w, h);
    for a in &mut out.animations {
        a.frames = transform::map_frames(&a.frames, |f| {
            if st.scale {
                transform::scale_nearest(f, size)
            } else {
                transform::resize_canvas(f, size, st.anchor, t)
            }
        })?;
    }
    out.size = size;
    Ok(out)
}

fn machine_mode_picker(ui: &mut egui::Ui, id: &str, machine: &mut usize, mode: &mut usize) {
    let ms = machines();
    *machine = (*machine).min(ms.len().saturating_sub(1));
    egui::ComboBox::from_id_salt((id, "machine"))
        .width(260.0)
        .selected_text(t(ms[*machine].name))
        .show_ui(ui, |ui| {
            for (i, m) in ms.iter().enumerate() {
                let editable = m.modes.iter().any(|md| md.support.is_editable());
                let label = if editable {
                    t(m.name).to_string()
                } else {
                    tr!("{} (prévue)", t(m.name))
                };
                if ui
                    .add_enabled(editable, egui::Button::selectable(*machine == i, label))
                    .clicked()
                {
                    *machine = i;
                    *mode = 0;
                }
            }
        });
    let m = &ms[*machine];
    if m.modes.is_empty() {
        ui.label(t("Aucun mode spécifié."));
        return;
    }
    *mode = (*mode).min(m.modes.len() - 1);
    egui::ComboBox::from_id_salt((id, "mode"))
        .width(360.0)
        .selected_text(t(m.modes[*mode].name))
        .show_ui(ui, |ui| {
            for (i, md) in m.modes.iter().enumerate() {
                let label = format!("{} — {}", t(md.name), md.support.label());
                if ui
                    .add_enabled(
                        md.support.is_editable(),
                        egui::Button::selectable(*mode == i, label),
                    )
                    .clicked()
                {
                    *mode = i;
                }
            }
        });
}

/// Affiche le dialogue courant.
pub fn show(app: &mut EditorApp, ctx: &egui::Context) {
    let Some(mut dialog) = app.dialog.take() else {
        return;
    };
    let mut open = true;
    let mut close = false;
    // Le texte français sert d'identifiant stable de la fenêtre : elle ne
    // change pas d'identité quand la langue change.
    let title = match &dialog {
        Dialog::Message(_) => sprite_i18n::ts!("Information"),
        Dialog::ConfirmDiscard(_) => sprite_i18n::ts!("Modifications non enregistrées"),
        Dialog::NewProject(_) => sprite_i18n::ts!("Nouveau projet"),
        Dialog::Convert(_) => sprite_i18n::ts!("Convertir vers une autre machine"),
        Dialog::Export(_) => sprite_i18n::ts!("Exporter"),
        Dialog::Import(_) => sprite_i18n::ts!("Importer un PNG"),
        Dialog::Repair { .. } => sprite_i18n::ts!("Réparation assistée"),
        Dialog::Resize(_) => sprite_i18n::ts!("Redimensionner"),
        Dialog::Shift { .. } => sprite_i18n::ts!("Décaler"),
        Dialog::Rotate { .. } => sprite_i18n::ts!("Rotation"),
        Dialog::PaletteEntry { .. } => sprite_i18n::ts!("Couleur de palette"),
        Dialog::ModeInfo => sprite_i18n::ts!("Mode cible"),
        Dialog::Shortcuts => sprite_i18n::ts!("Raccourcis clavier"),
        Dialog::About => sprite_i18n::ts!("À propos"),
        Dialog::Preferences(_) => sprite_i18n::ts!("Préférences"),
        Dialog::Layers(_) => sprite_i18n::ts!("Couches du sprite composé"),
    };
    egui::Window::new(t(title))
        .id(egui::Id::new(title))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(480.0)
        // Une fenêtre plus haute que l'écran rendrait ses boutons
        // inaccessibles : on borne sa hauteur et on fait défiler le contenu.
        .max_height((ctx.content_rect().height() - 80.0).max(200.0))
        .vscroll(true)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            close = dialog_body(app, ui, &mut dialog);
        });
    if open && !close && app.dialog.is_none() {
        app.dialog = Some(dialog);
    }
}

/// Corps d'un dialogue ; retourne `true` pour le fermer.
fn dialog_body(app: &mut EditorApp, ui: &mut egui::Ui, dialog: &mut Dialog) -> bool {
    match dialog {
        Dialog::Message(m) => {
            ui.label(m.as_str());
            ui.button(t("OK")).clicked()
        }
        Dialog::ConfirmDiscard(action) => {
            ui.label(t("Le projet a des modifications non enregistrées."));
            let mut close = false;
            ui.horizontal(|ui| {
                if ui.button(t("Enregistrer")).clicked() {
                    app.save(false);
                    if !app.doc.history.is_dirty() {
                        let a = action.clone();
                        app.perform(a);
                    }
                    close = true;
                }
                if ui.button(t("Abandonner les modifications")).clicked() {
                    let a = action.clone();
                    app.perform(a);
                    close = true;
                }
                if ui.button(t("Annuler")).clicked() {
                    close = true;
                }
            });
            close
        }
        Dialog::NewProject(st) => new_project_body(app, ui, st),
        Dialog::Layers(st) => crate::layers_ui::layers_body(app, ui, st),
        Dialog::Convert(st) => convert_body(app, ui, st),
        Dialog::Export(st) => export_body(app, ui, st),
        Dialog::Import(st) => import_body(app, ui, st),
        Dialog::Repair { at, outcome } => {
            ui.label(tr!("{} pixel(s) modifié(s) :", outcome.changed));
            for a in &outcome.actions {
                ui.label(format!("• {a}"));
            }
            ui.label(
                RichText::new(t(
                    "La réparation est enregistrée comme une étape annulable (Ctrl+Z).",
                ))
                .weak(),
            );
            let mut close = false;
            ui.horizontal(|ui| {
                if ui.button(t("Appliquer")).clicked() {
                    let o = app
                        .doc
                        .replace_frame(*at, outcome.frame.clone(), EditMode::Assisted);
                    app.report_outcome(o);
                    app.notify(t("Frame réparée."));
                    close = true;
                }
                if ui.button(t("Annuler")).clicked() {
                    close = true;
                }
            });
            close
        }
        Dialog::Resize(st) => {
            let rule = app
                .doc
                .mode()
                .map(|m| m.size_rule.describe())
                .unwrap_or_default();
            ui.label(tr!("Règle du mode : {rule}"));
            ui.horizontal(|ui| {
                ui.label(t("Taille"));
                ui.add(egui::DragValue::new(&mut st.width).range(1..=4096));
                ui.label("×");
                ui.add(egui::DragValue::new(&mut st.height).range(1..=4096));
            });
            ui.radio_value(&mut st.scale, false, t("Agrandir/rogner le canevas"));
            ui.radio_value(
                &mut st.scale,
                true,
                t("Mettre à l'échelle (plus proche voisin)"),
            );
            if !st.scale {
                ui.horizontal(|ui| {
                    ui.label(t("Ancre"));
                    ui.radio_value(&mut st.anchor, Anchor::TopLeft, t("haut-gauche"));
                    ui.radio_value(&mut st.anchor, Anchor::Center, t("centre"));
                    ui.radio_value(&mut st.anchor, Anchor::BottomCenter, t("bas-centre"));
                });
            }
            ui.checkbox(
                &mut st.whole_sheet,
                t("Appliquer à tous les sprites de la planche (mise à l'échelle : même facteur pour chaque sprite)"),
            );
            let mut close = false;
            ui.horizontal(|ui| {
                if ui.button(t("Appliquer")).clicked() {
                    close = true;
                    let Some(mode) = app.doc.mode() else { return };
                    let size = Size::new(st.width, st.height);
                    if !mode.size_rule.accepts(size) && app.edit_mode == EditMode::Strict {
                        app.report_outcome(StrokeOutcome::Rejected(tr!(
                            "taille non permise ({rule})"
                        )));
                        return;
                    }
                    let targets: Vec<SpriteRef> = if st.whole_sheet {
                        let si = app.doc.cursor.sprite.sheet;
                        (0..app
                            .doc
                            .project
                            .sheets
                            .get(si)
                            .map_or(0, |s| s.sprites.len()))
                            .map(|i| SpriteRef::new(si, i))
                            .collect()
                    } else {
                        vec![app.doc.cursor.sprite]
                    };
                    let mut edits = Vec::new();
                    for r in targets {
                        let Ok(s) = app.doc.project.sprite(r) else {
                            continue;
                        };
                        match resize_sprite(s, st, mode.transparency) {
                            Ok(new) => edits.push(Edit::Sprite {
                                at: r,
                                before: Box::new(s.clone()),
                                after: Box::new(new),
                            }),
                            Err(e) => {
                                app.notify(e.to_string());
                                return;
                            }
                        }
                    }
                    if let Err(e) = app.doc.execute(Edit::Batch {
                        label: t("redimensionnement").into(),
                        edits,
                    }) {
                        app.notify(e);
                    }
                }
                if ui.button(t("Annuler")).clicked() {
                    close = true;
                }
            });
            close
        }
        Dialog::Shift { dx, dy, wrap, all } => {
            ui.horizontal(|ui| {
                ui.label("Δx");
                ui.add(egui::DragValue::new(dx).range(-4096..=4096));
                ui.label("Δy");
                ui.add(egui::DragValue::new(dy).range(-4096..=4096));
            });
            ui.checkbox(wrap, t("Boucler (ce qui sort revient de l'autre côté)"));
            ui.checkbox(all, t("Toutes les frames de l'animation"));
            let mut close = false;
            ui.horizontal(|ui| {
                if ui.button(t("Appliquer")).clicked() {
                    let (dx, dy, wrap) = (*dx, *dy, *wrap);
                    apply_frame_op(app, *all, move |f, t| transform::shift(f, dx, dy, wrap, t));
                    close = true;
                }
                if ui.button(t("Annuler")).clicked() {
                    close = true;
                }
            });
            close
        }
        Dialog::Rotate { angle, all } => {
            ui.horizontal(|ui| {
                ui.label(t("Angle (°, sens horaire)"));
                ui.add(egui::DragValue::new(angle).range(-360.0..=360.0));
            });
            ui.label(RichText::new(t("Interpolation au plus proche voisin : aucune couleur hors palette n'est créée.")).weak());
            ui.checkbox(all, t("Toutes les frames de l'animation"));
            let mut close = false;
            ui.horizontal(|ui| {
                if ui.button(t("Appliquer")).clicked() {
                    let a = *angle;
                    apply_frame_op(app, *all, move |f, t| transform::rotate(f, a, t));
                    close = true;
                }
                if ui.button(t("Annuler")).clicked() {
                    close = true;
                }
            });
            close
        }
        Dialog::PaletteEntry {
            index,
            per_sprite,
            page,
        } => palette_entry_body(app, ui, *index, *per_sprite, page),
        Dialog::ModeInfo => {
            mode_info(app, ui);
            ui.button(t("Fermer")).clicked()
        }
        Dialog::Shortcuts => {
            egui::Grid::new("raccourcis").striped(true).show(ui, |ui| {
                for (k, v) in [
                    ("Ctrl+N / Ctrl+O", t("Nouveau / Ouvrir")),
                    (t("Ctrl+S / Ctrl+Maj+S"), t("Enregistrer / Enregistrer sous")),
                    (t("Ctrl+Z / Ctrl+Y (Ctrl+Maj+Z)"), t("Annuler / Rétablir")),
                    ("Ctrl+C / Ctrl+X / Ctrl+V", t("Copier / Couper / Coller")),
                    (t("Ctrl+A / Suppr / Échap"), t("Tout sélectionner / Effacer / Désélectionner")),
                    ("B E L R C P F A I S", t("Pinceau, Gomme, Ligne, Rectangle, Cercle, Polygone, Remplissage, Aérographe, Pipette, Sélection")),
                    (t("Entrée / double-clic / clic droit"), t("Terminer une ligne brisée ou un polygone")),
                    (t("+ / − / Ctrl+molette"), "Zoom"),
                    (t("Bouton du milieu"), t("Défiler le canevas")),
                    ("G / O / K", t("Grille / Table lumineuse / Damier des blocs d'attributs")),
                    ("Ctrl+E", t("Scènes et sprites composites")),
                    (t("Espace"), t("Lecture / pause")),
                    (", / .", t("Frame précédente / suivante")),
                    (t("Clic gauche / droit"), t("Peindre avec l'encre gauche / droite")),
                ] {
                    ui.label(RichText::new(k).monospace());
                    ui.label(v);
                    ui.end_row();
                }
            });
            ui.button(t("Fermer")).clicked()
        }
        Dialog::Preferences(choice) => {
            ui.label(sprite_i18n::t(
                "Langue de l'interface et des textes produits :",
            ));
            for lang in sprite_i18n::Lang::ALL {
                ui.radio_value(choice, lang, lang.native_name());
            }
            ui.separator();
            let mut close = false;
            ui.horizontal(|ui| {
                if ui.button(t("OK")).clicked() {
                    sprite_i18n::set_lang(*choice);
                    let config = sprite_i18n::config::Config { language: *choice };
                    app.status = match config.save() {
                        Ok(()) => sprite_i18n::tr!("Langue : {}", choice.native_name()),
                        Err(e) => sprite_i18n::tr!(
                            "Langue : {} (configuration non enregistrée : {e})",
                            choice.native_name()
                        ),
                    };
                    close = true;
                }
                if ui.button(sprite_i18n::t("Annuler")).clicked() {
                    close = true;
                }
            });
            close
        }
        Dialog::About => {
            ui.label(RichText::new(t("Éditeur de sprites rétro")).heading());
            ui.label(tr!("Version {}", env!("CARGO_PKG_VERSION")));
            ui.label(t(
                "Édition contrainte par les capacités réelles des machines cibles.",
            ));
            ui.label(t(
                "Icônes : planche fournie avec le projet (imgs/icons.png).",
            ));
            ui.label(t(
                "Manuels : docs/user-manual et docs/developer-manual (LaTeX/TikZ).",
            ));
            ui.button(t("Fermer")).clicked()
        }
    }
}

fn new_project_body(app: &mut EditorApp, ui: &mut egui::Ui, st: &mut NewProjectState) -> bool {
    ui.horizontal(|ui| {
        ui.label(t("Nom"));
        ui.text_edit_singleline(&mut st.name);
    });
    let before = (st.machine, st.mode);
    machine_mode_picker(ui, "nouveau", &mut st.machine, &mut st.mode);
    let m = &machines()[st.machine];
    let Some(mode) = m.modes.get(st.mode) else {
        return ui.button(t("Annuler")).clicked();
    };
    if before != (st.machine, st.mode)
        || (st.width, st.height) == (32, 32) && !mode.size_rule.accepts(Size::new(32, 32))
    {
        st.width = mode.default_size.width;
        st.height = mode.default_size.height;
    }
    ui.label(RichText::new(t(mode.notes)).weak());
    ui.horizontal(|ui| {
        ui.label(t("Taille du premier sprite"));
        ui.add(egui::DragValue::new(&mut st.width).range(1..=4096));
        ui.label("×");
        ui.add(egui::DragValue::new(&mut st.height).range(1..=4096));
        ui.label(RichText::new(mode.size_rule.describe()).weak());
    });
    let size = Size::new(st.width, st.height);
    let ok = mode.support.is_editable() && mode.size_rule.accepts(size);
    if !mode.size_rule.accepts(size) {
        ui.colored_label(
            Color32::from_rgb(220, 50, 40),
            t("Taille non permise par ce mode."),
        );
    }
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.add_enabled(ok, egui::Button::new(t("Créer"))).clicked() {
            match Project::new(
                st.name.clone(),
                m.id,
                mode.id,
                default_palette(mode),
                size,
                default_fill(mode),
            ) {
                Ok(p) => {
                    app.set_document(Document::new(p, None));
                    app.notify(tr!("Nouveau projet {} / {}", t(m.name), t(mode.name)));
                }
                Err(e) => app.notify(e.to_string()),
            }
            close = true;
        }
        if ui.button(t("Annuler")).clicked() {
            close = true;
        }
    });
    close
}

fn convert_body(app: &mut EditorApp, ui: &mut egui::Ui, st: &mut ConvertState) -> bool {
    ui.label(tr!(
        "Source : {} / {}",
        app.doc.project.machine,
        app.doc.project.mode
    ));
    let before = (st.machine, st.mode, st.repair);
    machine_mode_picker(ui, "conversion", &mut st.machine, &mut st.mode);
    ui.checkbox(
        &mut st.repair,
        t("Réparer automatiquement les contraintes de bloc (color clash)"),
    );
    if before != (st.machine, st.mode, st.repair) {
        st.preview = None;
    }
    let m = &machines()[st.machine];
    let mut close = false;
    if ui.button(t("Prévisualiser les pertes")).clicked()
        && let Some(mode) = m.modes.get(st.mode)
    {
        match convert_project(
            &app.doc.project,
            m.id,
            mode.id,
            ConversionOptions {
                repair_blocks: st.repair,
            },
        ) {
            Ok(c) => {
                st.preview = Some(c);
                st.error = None;
            }
            Err(e) => st.error = Some(e.to_string()),
        }
    }
    if let Some(e) = &st.error {
        ui.colored_label(Color32::from_rgb(220, 50, 40), e);
    }
    if let Some(c) = &st.preview {
        ui.separator();
        if c.losses.is_empty() {
            ui.label(t("Aucune perte détectée."));
        }
        for l in &c.losses {
            ui.label(format!("• {l}"));
        }
        ui.label(tr!(
            "Après conversion : {} erreur(s), {} avertissement(s) de conformité.",
            c.report.error_count(),
            c.report.count(Severity::Warning)
        ));
        ui.label(RichText::new(t("Le projet d'origine n'est pas modifié tant que vous n'appliquez pas ; la conversion est annulable.")).weak());
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(st.preview.is_some(), egui::Button::new(t("Appliquer")))
            .clicked()
        {
            if let Some(c) = st.preview.take() {
                let before = Box::new(app.doc.project.clone());
                match app.doc.execute(Edit::Project {
                    before,
                    after: Box::new(c.project),
                }) {
                    Ok(()) => {
                        app.canvas = Default::default();
                        app.thumbs.clear();
                        app.adapt_to_mode();
                        app.reset_inks();
                        app.notify(t("Projet converti (Ctrl+Z pour revenir)."));
                    }
                    Err(e) => app.notify(e),
                }
            }
            close = true;
        }
        if ui.button(t("Annuler")).clicked() {
            close = true;
        }
    });
    close
}

fn export_body(app: &mut EditorApp, ui: &mut egui::Ui, st: &mut ExportState) -> bool {
    let list = exporters_for(&app.doc.project);
    if list.is_empty() {
        ui.label(t("Aucun exporteur pour ce mode."));
        return ui.button(t("Fermer")).clicked();
    }
    st.exporter = st.exporter.min(list.len() - 1);
    let (machine, mode) = (
        app.doc.project.machine.clone(),
        app.doc.project.mode.clone(),
    );
    egui::ComboBox::from_id_salt("exporteur")
        .width(420.0)
        .selected_text(t(list[st.exporter].name()))
        .show_ui(ui, |ui| {
            for (i, e) in list.iter().enumerate() {
                ui.selectable_value(
                    &mut st.exporter,
                    i,
                    format!(
                        "{} — {}",
                        t(e.name()),
                        t(e.status_for(&machine, &mode).label())
                    ),
                );
            }
        });
    let e = list[st.exporter];
    ui.label(RichText::new(tr!("Statut : {}", t(e.status_for(&machine, &mode).label()))).strong());
    ui.label(RichText::new(t(e.description())).weak());
    ui.checkbox(&mut st.current_sprite, t("Uniquement le sprite courant"));
    ui.horizontal(|ui| {
        ui.label(t("Répertoire"));
        ui.text_edit_singleline(&mut st.dir);
        if ui.button("…").clicked()
            && let Some(d) = rfd::FileDialog::new().pick_folder()
        {
            st.dir = d.display().to_string();
        }
    });
    if e.is_native() && app.doc.report().data_errors().next().is_some() {
        ui.colored_label(Color32::from_rgb(220, 50, 40), t("Le projet n'est pas conforme : l'export natif sera refusé. Corrigez les erreurs (Diagnostics)."));
    }
    if let Some(r) = &st.result {
        ui.separator();
        ui.label(r.as_str());
    }
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(t("Exporter")).clicked() {
            let scope = if st.current_sprite {
                ExportScope::Sprite(app.doc.cursor.sprite)
            } else {
                ExportScope::Project
            };
            st.result = Some(match run_export(&app.doc.project, e.id(), &scope) {
                Ok(files) => {
                    let dir = PathBuf::from(&st.dir);
                    match write_outputs(&dir, &files) {
                        Ok(()) => tr!(
                            "{} fichier(s) écrit(s) dans {} :\n{}",
                            files.len(),
                            dir.display(),
                            files
                                .iter()
                                .map(|f| tr!("  {} ({} octets)", f.name, f.bytes.len()))
                                .collect::<Vec<_>>()
                                .join("\n")
                        ),
                        Err(err) => tr!("Échec d'écriture : {err}"),
                    }
                }
                Err(err) => tr!("Échec : {err}"),
            });
        }
        if ui.button(t("Fermer")).clicked() {
            close = true;
        }
    });
    close
}

fn import_body(app: &mut EditorApp, ui: &mut egui::Ui, st: &mut ImportState) -> bool {
    ui.horizontal(|ui| {
        ui.label(t("Fichier PNG"));
        ui.text_edit_singleline(&mut st.path);
        if ui.button("…").clicked()
            && let Some(p) = rfd::FileDialog::new()
                .add_filter("PNG", &["png"])
                .pick_file()
        {
            st.path = p.display().to_string();
        }
    });
    ui.checkbox(
        &mut st.slice,
        t("Découper en cellules (une frame par cellule)"),
    );
    if st.slice {
        ui.horizontal(|ui| {
            ui.label(t("Cellule"));
            ui.add(egui::DragValue::new(&mut st.cell_w).range(1..=4096));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut st.cell_h).range(1..=4096));
        });
    }
    let free = app.doc.mode().is_some_and(|m| {
        matches!(
            m.color,
            ColorModel::Indexed {
                rule: PaletteRule::Free
                    | PaletteRule::Roles(_)
                    | PaletteRule::NickFixBias
                    | PaletteRule::HalfBrite
                    | PaletteRule::BackgroundAndSet(_)
                    | PaletteRule::SharedThenFixed { .. }
                    | PaletteRule::Slots(_)
                    | PaletteRule::Gtia(_),
                ..
            }
        ) || m.base_palette().is_some()
    });
    ui.add_enabled(
        free,
        egui::Checkbox::new(
            &mut st.rebuild,
            t("Calculer une nouvelle palette depuis l'image"),
        ),
    );
    ui.label(RichText::new(t("L'image est ajoutée comme nouveau sprite. Elle peut être non conforme : elle sera signalée et ne pourra pas être exportée nativement avant correction.")).weak());
    if let Some(r) = &st.result {
        ui.label(r.as_str());
    }
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(t("Importer")).clicked() {
            match do_import(app, st) {
                Ok(msg) => {
                    app.notify(msg);
                    close = true;
                }
                Err(e) => st.result = Some(e),
            }
        }
        if ui.button(t("Annuler")).clicked() {
            close = true;
        }
    });
    close
}

fn do_import(app: &mut EditorApp, st: &ImportState) -> Result<String, String> {
    let mode = app.doc.mode().ok_or(t("mode inconnu"))?;
    let bytes = std::fs::read(&st.path).map_err(|e| tr!("lecture de {} : {e}", st.path))?;
    let pal_idx = app.doc.sprite().map_or(0, |s| s.palette);
    let current = app
        .doc
        .project
        .palettes
        .get(pal_idx)
        .cloned()
        .ok_or(t("palette absente"))?;
    let opts = ImportOptions {
        cell: st.slice.then_some(Size::new(st.cell_w, st.cell_h)),
        palette: if st.rebuild {
            PaletteStrategy::Rebuild
        } else {
            PaletteStrategy::MapToCurrent
        },
        ..ImportOptions::default()
    };
    let r = import_png(&bytes, mode, &current, None, &opts).map_err(|e| e.to_string())?;
    let first = r.frames.first().ok_or(t("aucune frame"))?;
    let name = PathBuf::from(&st.path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("import")
        .to_owned();
    let mut sprite = sprite_core::Sprite::new(name, first.size(), 0).map_err(|e| e.to_string())?;
    sprite.animations[0].frames = r.frames.clone();
    let mut p = app.doc.project.clone();
    sprite.palette = if st.rebuild {
        p.palettes.push(sprite_core::Palette::new(
            tr!("Import {}", p.palettes.len() + 1),
            r.palette.entries.clone(),
        ));
        p.palettes.len() - 1
    } else {
        pal_idx
    };
    let sheet = app.doc.cursor.sprite.sheet;
    let index = p.sheets.get(sheet).map_or(0, |s| s.sprites.len());
    // Identifiant stable inédit (référencé par les scènes).
    sprite.id = p.next_sprite_id();
    if let Some(sh) = p.sheets.get_mut(sheet) {
        sh.sprites.push(sprite);
    }
    let before = Box::new(app.doc.project.clone());
    app.doc.execute(Edit::Project {
        before,
        after: Box::new(p),
    })?;
    app.doc.cursor.sprite = SpriteRef::new(sheet, index);
    app.doc.cursor.anim = 0;
    app.doc.cursor.frame = 0;
    app.doc.clamp_cursor();
    let errors = app.doc.report().error_count();
    Ok(tr!(
        "{} frame(s) importée(s). {} {} erreur(s) de conformité.",
        r.frames.len(),
        r.notes.join(" ; "),
        errors
    ))
}

fn palette_entry_body(
    app: &mut EditorApp,
    ui: &mut egui::Ui,
    index: usize,
    per_sprite: bool,
    page: &mut Option<usize>,
) -> bool {
    let Some(mode) = app.doc.mode() else {
        return true;
    };
    // Modes indexés, et palette d'un mode direct (registres de base
    // Hold-And-Modify, palette de SCREEN 10/11).
    if !mode.color.is_indexed() && mode.base_palette().is_none() {
        return true;
    }
    let physical = mode
        .base_palette()
        .map_or(mode.color.physical(), |(p, _)| p);
    let half_brite = matches!(
        mode.color,
        ColorModel::Indexed {
            rule: PaletteRule::HalfBrite,
            ..
        }
    );
    let pal_idx = app.doc.sprite().map_or(0, |s| s.palette);
    let shared = app
        .doc
        .project
        .sprites()
        .filter(|(_, s)| s.palette == pal_idx)
        .count();
    let current = app
        .doc
        .color_context()
        .and_then(|c| c.codes.get(index).or(c.base.get(index)).copied())
        .unwrap_or(HwColor(0));
    ui.label(tr!("Index {index} : {}", physical.describe(current)));
    if half_brite && index < 32 {
        ui.label(tr!(
            "Extra Half-Brite : l'entrée {} (demi-teinte) suit automatiquement.",
            index + 32
        ));
    }
    if per_sprite {
        ui.label(t(
            "Registre propre au sprite : la couleur ne concerne que le sprite courant.",
        ));
    } else {
        ui.label(tr!(
            "Palette partagée par {shared} sprite(s) : tous seront affectés."
        ));
    }
    // Grandes palettes RGB (512 couleurs et plus : Amiga, Atari STE,
    // CPC Plus, MSX2…) : roue aimantée par défaut, liste sur demande.
    let view = if wheel_supported(&physical) {
        color_wheel::view_toggle(ui)
    } else {
        PickerView::List
    };
    let chosen = match view {
        PickerView::Wheel => {
            color_wheel::physical_wheel(ui, &physical, current, color_wheel::DIALOG_WHEEL_SIZE)
        }
        PickerView::List => match physical.enumerate(4096) {
            Some(mut list) => {
                // Registres aux couleurs propres (Hector : demi-teinte sur
                // l'entrée 2 seulement) : seules les couleurs admises.
                if let Some(allowed) = slot_colours(mode, index) {
                    list.retain(|(c, _)| allowed.contains(&c.0));
                    ui.label(t(
                        "Registre commun à l'écran : seules les couleurs qu'il admet sont proposées.",
                    ));
                }
                physical_color_grid(ui, &physical, &list, current, page)
            }
            None => nearest_color_picker(ui, &physical, current),
        },
    };
    if let Some(code) = chosen {
        // Règles du mode (registre propre, demi-teinte qui suit, pixels de
        // SCREEN 10/11 qui suivent l'entrée) : sprite_hardware::palette_tools,
        // communes au dialogue et aux outils de palette.
        let sprite = app.doc.sprite().map(|_| app.doc.cursor.sprite);
        let edit = PaletteScope::new(mode, &app.doc.project, pal_idx, sprite).and_then(|scope| {
            scope.edit(
                &app.doc.project,
                &[(index, code)],
                &tr!("entrée de palette {index}"),
            )
        });
        match edit {
            Ok(Some(edit)) => {
                if let Err(e) = app.doc.execute(edit) {
                    app.notify(e);
                }
            }
            Ok(None) => {}
            Err(e) => app.notify(e.to_string()),
        }
    }
    let mut close = false;
    ui.horizontal(|ui| {
        if per_sprite
            && ui
                .button(t("Utiliser la valeur de la palette partagée"))
                .clicked()
        {
            let r = app.doc.cursor.sprite;
            if let Some(mut s) = app.doc.sprite().cloned() {
                s.own_colors.remove(&(index as u32));
                if let Err(e) = app.doc.replace_sprite(r, s) {
                    app.notify(e);
                }
            }
        }
        if ui.button(t("Fermer")).clicked() {
            close = true;
        }
    });
    close
}

/// Couleurs admises par l'entrée `index` d'un mode à registres aux couleurs
/// propres ([`PaletteRule::Slots`]) ; `None` pour les autres règles.
fn slot_colours(mode: &sprite_hardware::ModeProfile, index: usize) -> Option<&'static [u32]> {
    match mode.color {
        ColorModel::Indexed {
            rule: PaletteRule::Slots(slots),
            ..
        } => slots.get(index).copied(),
        _ => None,
    }
}

/// Nombre de couleurs physiques affichées par page dans le sélecteur.
const PALETTE_PAGE: usize = 256;

/// Grille de choix d'une couleur physique ; retourne la couleur cliquée.
///
/// Au-delà de [`PALETTE_PAGE`] couleurs (Amiga OCS, EF9369 des Thomson :
/// 4096 couleurs), la liste est découpée en pages de 16×16 pour que la
/// fenêtre garde une taille raisonnable et que ses boutons restent
/// accessibles. Un sélecteur RGB libre permet aussi de viser directement
/// la couleur physique la plus proche.
fn physical_color_grid(
    ui: &mut egui::Ui,
    physical: &PhysicalPalette,
    list: &[(HwColor, Rgba8)],
    current: HwColor,
    page: &mut Option<usize>,
) -> Option<HwColor> {
    let mut chosen = None;
    let position = |code: HwColor| list.iter().position(|(c, _)| *c == code);
    let shown = if list.len() > PALETTE_PAGE {
        let pages = list.len().div_ceil(PALETTE_PAGE);
        let p = page.get_or_insert_with(|| position(current).unwrap_or(0) / PALETTE_PAGE);
        *p = (*p).min(pages - 1);
        let start = *p * PALETTE_PAGE;
        let end = (start + PALETTE_PAGE).min(list.len());
        let digits = format!("{:X}", physical.len().saturating_sub(1)).len();
        ui.horizontal(|ui| {
            ui.label(t("Page :"));
            if ui.add_enabled(*p > 0, egui::Button::new("◀")).clicked() {
                *p -= 1;
            }
            ui.add(egui::Slider::new(p, 0..=pages - 1).show_value(false));
            if ui
                .add_enabled(*p + 1 < pages, egui::Button::new("▶"))
                .clicked()
            {
                *p += 1;
            }
            ui.label(tr!(
                "{} / {pages} (codes ${:0digits$X} à ${:0digits$X})",
                *p + 1,
                list[start].0.0,
                list[end - 1].0.0,
            ));
        });
        ui.horizontal(|ui| {
            ui.label(t("Couleur la plus proche de :"));
            if let Some(code) = nearest_color_picker(ui, physical, current) {
                if let Some(i) = position(code) {
                    *page = Some(i / PALETTE_PAGE);
                }
                chosen = Some(code);
            }
        });
        let p = page.unwrap_or(0);
        &list[p * PALETTE_PAGE..((p + 1) * PALETTE_PAGE).min(list.len())]
    } else {
        list
    };
    let (cols, cell) = if list.len() > 64 {
        (16, 18.0)
    } else {
        (9, 28.0)
    };
    egui::Grid::new("physique")
        .spacing([1.0, 1.0])
        .show(ui, |ui| {
            for (i, (code, rgb)) in shown.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_rgb(rgb.r, rgb.g, rgb.b));
                if *code == current {
                    ui.painter().rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(2.0, Color32::from_rgb(230, 60, 40)),
                        StrokeKind::Inside,
                    );
                }
                if resp.on_hover_text(physical.describe(*code)).clicked() {
                    chosen = Some(*code);
                }
                if (i + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
    chosen
}

fn mode_info(app: &EditorApp, ui: &mut egui::Ui) {
    let Some((m, mode)) =
        sprite_hardware::find_mode(&app.doc.project.machine, &app.doc.project.mode)
    else {
        ui.label(t("Mode inconnu."));
        return;
    };
    egui::Grid::new("infos-mode").striped(true).show(ui, |ui| {
        let mut row = |k: &str, v: String| {
            ui.label(RichText::new(k).strong());
            ui.label(v);
            ui.end_row();
        };
        row(t("Machine"), format!("{} ({})", t(m.name), m.models.join(", ")));
        row(t("Mode"), format!("{} [{}]", t(mode.name), mode.id));
        row(t("Type"), tr!("sprite {}", mode.kind.label()));
        row(
            t("Écran"),
            mode.screen
                .map_or_else(|| t("libre").into(), |s| format!("{}×{}", s.width, s.height)),
        );
        row(
            t("Ratio de pixel"),
            format!("{}:{}", mode.pixel_aspect.x, mode.pixel_aspect.y),
        );
        row(
            t("Couleurs"),
            match mode.color {
                ColorModel::Indexed {
                    physical,
                    max_entries,
                    ..
                } => tr!("{max_entries} simultanées parmi {}", physical.len()),
                ColorModel::Direct {
                    r_bits,
                    g_bits,
                    b_bits,
                    alpha,
                } => tr!(
                    "directes {r_bits}-{g_bits}-{b_bits}{}",
                    if alpha { t(" + alpha") } else { "" }
                ),
            },
        );
        row(
            t("Transparence"),
            match mode.transparency {
                sprite_core::Transparency::None => t("aucune").into(),
                sprite_core::Transparency::Index(i) => tr!("index logique {i}"),
                sprite_core::Transparency::Mask => t("masque 1 bit (optionnel)").into(),
                sprite_core::Transparency::Alpha => t("alpha 8 bits").into(),
            },
        );
        row(t("Taille des sprites"), mode.size_rule.describe());
        row(
            t("Contraintes"),
            mode.constraints
                .iter()
                .map(|c| match c {
                    Constraint::ColorsPerBlock { block, max } => {
                        tr!("{max} couleurs par bloc {}×{}", block.width, block.height)
                    }
                    Constraint::SpectrumAttributes => {
                        t("attributs 8×8 (encre, papier, BRIGHT commun)").into()
                    }
                    Constraint::YjkGroups => {
                        t("groupes YJK de 4×1 (chrominance commune, masque par groupe)").into()
                    }
                    Constraint::Shr640Columns => {
                        t("mode 640 : colonne 4n → entrées 8–11, 4n+1 → 12–15, 4n+2 → 0–3, 4n+3 → 4–7").into()
                    }
                    Constraint::FillMode => {
                        t("remplissage : l'index 0 répète la couleur du point de gauche ; le premier point de chaque suite a une couleur").into()
                    }
                    Constraint::LinePalette { bank } => tr!(
                        "une palette de {bank} couleurs par ligne (SCB), dans le sprite comme à l'écran"
                    ),
                    Constraint::YjkPalette => {
                        t("16 couleurs de palette (masque au pixel près) ou YJK à luminance paire (chrominance commune par groupe de 4×1, groupe opaque)").into()
                    }
                    Constraint::UniformBlockMask { block } => tr!(
                        "masque par bloc {}×{} (entièrement opaque ou transparent)",
                        block.width, block.height
                    ),
                    Constraint::BrightHalves { block } => tr!(
                        "attributs {}×{} (2 couleurs de la même moitié de la CLUT)",
                        block.width, block.height
                    ),
                    Constraint::ColorsPerSpriteLine { max } => {
                        tr!("{max} couleur(s) par ligne de sprite")
                    }
                    Constraint::SharedColorsPerBlock { block, shared, max } => tr!(
                        "{max} couleurs propres par bloc {}×{} en plus des {shared} couleurs communes à l'écran (entrées 0 à {})",
                        block.width,
                        block.height,
                        shared.saturating_sub(1)
                    ),
                    Constraint::AppleHgrGroups => {
                        t("un groupe de couleurs (violet/vert ou bleu/orange) par octet de 7 points")
                            .to_owned()
                    }
                    Constraint::HoldAndModify(ham) => tr!(
                        "{} : {} registres de base ; sinon une seule composante changée par rapport au pixel de gauche",
                        ham.label(),
                        ham.base_entries()
                    ),
                    Constraint::Ef9345Characters { max, .. } => tr!(
                        "au plus {max} caractères redéfinis pour les cellules différentes de toutes les frames"
                    ),
                    Constraint::Mosaic(l) => tr!(
                        "caractères semi-graphiques : cellule de {}×{} en {}×{} blocs unis (largeurs {}, hauteurs {})",
                        l.cell.width,
                        l.cell.height,
                        l.columns.len(),
                        l.rows.len(),
                        l.columns.iter().map(u32::to_string).collect::<Vec<_>>().join(", "),
                        l.rows.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
                    ),
                })
                .collect::<Vec<_>>()
                .join(", "),
        );
        row(
            t("Limites matérielles"),
            mode.limits.map_or_else(
                || "—".into(),
                |l| {
                    format!(
                        "{}{} — {}",
                        l.count_label(),
                        l.max_per_line
                            .map_or_else(String::new, |n| tr!(", {n} par ligne")),
                        t(l.notes)
                    )
                },
            ),
        );
        row(t("Statut"), mode.support.label().into());
        row(t("Références"), mode.references.join(", "));
    });
    ui.label(RichText::new(t(mode.notes)).weak());
    if !m.planned.is_empty() {
        ui.separator();
        ui.label(t("Modes prévus pour cette machine :"));
        for p in m.planned {
            ui.label(format!("• {} — {}", t(p.name), t(p.remark)));
        }
    }
}

/// Sélecteur RVB d'egui qui retourne la couleur physique la plus proche de
/// la couleur choisie. La valeur **saisie** (avant arrondi) est gardée dans
/// la mémoire temporaire d'egui tant que le code courant est celui qu'elle a
/// produit : sinon le code arrondi, réinjecté à chaque image, remplacerait
/// les chiffres tapés au clavier dans les champs R, V, B.
fn nearest_color_picker(
    ui: &mut egui::Ui,
    physical: &PhysicalPalette,
    current: HwColor,
) -> Option<HwColor> {
    let id = ui.id().with("couleur-saisie");
    let typed: Option<(HwColor, [u8; 3])> = ui.data(|d| d.get_temp(id));
    let mut c = match typed {
        Some((code, t)) if code == current => t,
        _ => {
            let rgb = physical.to_rgba(current).unwrap_or(Rgba8::BLACK);
            [rgb.r, rgb.g, rgb.b]
        }
    };
    if !ui.color_edit_button_srgb(&mut c).changed() {
        return None;
    }
    let code = physical.nearest(Rgba8::rgb(c[0], c[1], c[2]));
    ui.data_mut(|d| d.insert_temp(id, (code, c)));
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_hardware::model::{default_fill, default_palette};

    /// Affiche le dialogue courant sur un écran de `w`×`h` points et
    /// retourne le rectangle occupé par sa fenêtre.
    fn dialog_rect(app: &mut EditorApp, ctx: &egui::Context, w: f32, h: f32) -> egui::Rect {
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
            ..Default::default()
        };
        // Plusieurs passes : egui mesure le contenu avant de fixer la taille.
        for _ in 0..4 {
            let _ = ctx.run(input(), |ctx| show(app, ctx));
        }
        ctx.memory(|m| m.area_rect(egui::Id::new("Couleur de palette")))
            .expect("fenêtre de couleur affichée")
    }

    /// Régression : avec 4096 couleurs physiques (Amiga OCS, EF9369 des
    /// Thomson), la grille débordait de l'écran et masquait « Fermer ».
    #[test]
    fn large_physical_palettes_fit_on_screen() {
        let mut tested = 0;
        for machine in machines() {
            for mode in machine.modes {
                let ColorModel::Indexed { physical, .. } = mode.color else {
                    continue;
                };
                if physical.len() <= PALETTE_PAGE as u64 || physical.len() > 4096 {
                    continue;
                }
                let project = Project::new(
                    "t",
                    machine.id,
                    mode.id,
                    default_palette(mode),
                    mode.default_size,
                    default_fill(mode),
                )
                .unwrap();
                let ctx = egui::Context::default();
                // Vue « Liste » (la roue est la vue par défaut des palettes
                // RGB : voir `wheel_is_the_default_and_fits_on_screen`).
                color_wheel::set_picker_view(&ctx, PickerView::List);
                let mut app = EditorApp::with_context(&ctx, None);
                app.set_document(Document::new(project, None));
                app.dialog = Some(Dialog::PaletteEntry {
                    index: 1,
                    per_sprite: false,
                    page: None,
                });
                let (w, h) = (1024.0, 600.0);
                let rect = dialog_rect(&mut app, &ctx, w, h);
                assert!(
                    rect.min.y >= 0.0 && rect.max.y <= h && rect.max.x <= w,
                    "{}/{} : fenêtre {rect:?} hors de l'écran {w}×{h}",
                    machine.id,
                    mode.id
                );
                // Grille paginée : 16 lignes de 18 points, plus l'en-tête,
                // doivent tenir sans défilement sur cet écran.
                assert!(
                    rect.height() < h - 80.0,
                    "{}/{} : {rect:?}",
                    machine.id,
                    mode.id
                );
                assert!(matches!(
                    app.dialog,
                    Some(Dialog::PaletteEntry { page: Some(_), .. })
                ));
                tested += 1;
            }
        }
        assert!(tested >= 2, "au moins Amiga OCS et Thomson EF9369");
    }

    /// Palettes RGB d'au moins 512 couleurs (palette logique d'un mode
    /// indexé, registres de base HAM, palette de SCREEN 10/11) : la roue
    /// est affichée par défaut (aucune page de liste), et le dialogue tient
    /// sur un écran de 1024×600 sans modifier le projet.
    #[test]
    fn wheel_is_the_default_and_fits_on_screen() {
        let mut tested = Vec::new();
        for machine in machines() {
            for mode in machine.modes {
                let physical = mode
                    .base_palette()
                    .map_or(mode.color.physical(), |(p, _)| p);
                if (!mode.color.is_indexed() && mode.base_palette().is_none())
                    || !wheel_supported(&physical)
                {
                    continue;
                }
                let project = Project::new(
                    "t",
                    machine.id,
                    mode.id,
                    default_palette(mode),
                    mode.default_size,
                    default_fill(mode),
                )
                .unwrap();
                let ctx = egui::Context::default();
                let mut app = EditorApp::with_context(&ctx, None);
                app.set_document(Document::new(project, None));
                app.dialog = Some(Dialog::PaletteEntry {
                    index: 1,
                    per_sprite: false,
                    page: None,
                });
                let (w, h) = (1024.0, 600.0);
                let rect = dialog_rect(&mut app, &ctx, w, h);
                assert!(
                    rect.min.y >= 0.0 && rect.max.y <= h && rect.max.x <= w,
                    "{}/{} : fenêtre {rect:?} hors de l'écran {w}×{h}",
                    machine.id,
                    mode.id
                );
                assert!(
                    matches!(app.dialog, Some(Dialog::PaletteEntry { page: None, .. })),
                    "{}/{} : la liste paginée ne doit pas être affichée",
                    machine.id,
                    mode.id
                );
                assert_eq!(color_wheel::picker_view(&ctx), PickerView::Wheel);
                assert!(!app.doc.history.is_dirty(), "{}/{}", machine.id, mode.id);
                tested.push(machine.id);
            }
        }
        for id in [
            "amiga-ocs",
            "atari-ste",
            "cpc-plus",
            "msx2",
            "spectrum-next",
        ] {
            assert!(tested.contains(&id), "{id} : {tested:?}");
        }
    }
}
