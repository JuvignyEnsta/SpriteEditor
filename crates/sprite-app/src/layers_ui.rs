//! Sprites composés dans l'interface (ADR-055) :
//!
//! - panneau « Couches » : liste des couches de l'avant vers l'arrière, avec
//!   le numéro de sprite matériel, un œil par couche (affichage seulement,
//!   jamais enregistré), l'aperçu matériel et le coût en sprites ;
//! - dialogue « Couches du sprite composé » : création d'un sprite composé ou
//!   conversion du sprite courant (couche multicolore oui/non, couches haute
//!   résolution, ordre libre) ; l'application est **une** étape annulable ;
//! - groupes de la palette : une ligne d'entrées par couche, avec un en-tête.
//!
//! Les règles (nombre de couches, sens des index) viennent de
//! `sprite_hardware::compose` ; ce module ne fait que les présenter.

use crate::app::EditorApp;
use eframe::egui::{self, Color32, RichText, Vec2};
use sprite_core::{LayerKind, LayerStack, Px, Sprite, SpriteRef};
use sprite_hardware::ModeProfile;
use sprite_hardware::compose::{effective_stack, layer_label, set_layers, stack_diagnostics};
use sprite_hardware::model::CompositionRule;
use sprite_hardware::validate::Location;
use sprite_i18n::{t, tr};

/// État du dialogue des couches.
pub struct LayersState {
    /// Sprite converti (`None` : nouveau sprite composé).
    target: Option<SpriteRef>,
    /// Couches en préparation, de l'avant vers l'arrière.
    draft: Vec<LayerKind>,
    /// Règle de composition du mode.
    rule: CompositionRule,
}

impl LayersState {
    /// Dialogue de création : par défaut, un contour haute résolution devant
    /// un corps multicolore (la combinaison classique).
    pub fn for_new(rule: CompositionRule) -> Self {
        Self {
            target: None,
            draft: vec![LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor],
            rule,
        }
    }

    /// Dialogue de conversion du sprite `r`, partant de sa pile effective.
    pub fn for_sprite(rule: CompositionRule, r: SpriteRef, sprite: &Sprite) -> Self {
        Self {
            target: Some(r),
            draft: effective_stack(rule, sprite)
                .layers
                .iter()
                .map(|l| l.kind)
                .collect(),
            rule,
        }
    }
}

/// Plus petit rang haute résolution libre (1 à `max - 1`).
fn free_slot(draft: &[LayerKind], max: usize) -> Option<u8> {
    (1..max as u8).find(|s| !draft.contains(&LayerKind::C64Hires { slot: *s }))
}

/// Texte du coût d'une pile de `k` couches sur un circuit de `max` sprites.
fn cost_text(k: usize, max: usize) -> String {
    tr!(
        "{k} sprite(s) matériel(s) sur {max} ; {} objet(s) de ce type au plus sur une ligne sans multiplexage",
        max / k.max(1)
    )
}

/// Pixels des frames de `sprite` dont l'index n'a plus de couche dans
/// `stack` (index de couche 1 à 10 ; les autres sont signalés ailleurs).
fn orphan_pixels(sprite: &Sprite, stack: &LayerStack) -> usize {
    let max = LayerKind::C64_HIRES_BASE + 7;
    sprite
        .animations
        .iter()
        .flat_map(|a| &a.frames)
        .flat_map(|f| f.pixels.data())
        .filter(|&&v| v != 0 && v <= max && stack.layer_of(v).is_none())
        .count()
}

/// Corps du dialogue ; retourne `true` pour le fermer.
pub fn layers_body(app: &mut EditorApp, ui: &mut egui::Ui, st: &mut LayersState) -> bool {
    let max = st.rule.max_layers();
    match st.target.and_then(|r| app.doc.project.sprite(r).ok()) {
        Some(s) => ui.label(tr!("Couches du sprite « {} »", s.name)),
        None => ui.label(t("Nouveau sprite composé")),
    };
    ui.label(
        RichText::new(t(
            "La couche du haut est devant : elle reçoit le plus petit numéro de sprite matériel. Une couche haute résolution placée derrière la couche multicolore n'est visible que là où celle-ci est transparente.",
        ))
        .weak(),
    );
    let mut has_mc = st.draft.contains(&LayerKind::C64Multicolor);
    if ui
        .checkbox(
            &mut has_mc,
            t("Couche multicolore (3 couleurs, pixels doubles en largeur)"),
        )
        .changed()
    {
        if has_mc {
            if st.draft.len() < max {
                st.draft.push(LayerKind::C64Multicolor);
            }
        } else {
            st.draft.retain(|k| *k != LayerKind::C64Multicolor);
        }
    }
    let can_add = st.draft.len() < max && free_slot(&st.draft, max).is_some();
    if ui
        .add_enabled(can_add, egui::Button::new(t("+ Couche haute résolution")))
        .clicked()
        && let Some(slot) = free_slot(&st.draft, max)
    {
        st.draft.insert(0, LayerKind::C64Hires { slot });
    }
    let mut action: Option<(usize, isize)> = None; // (rang, −1 haut, +1 bas, 0 supprimer)
    egui::Grid::new("couches-brouillon")
        .striped(true)
        .show(ui, |ui| {
            let n = st.draft.len();
            for (r, kind) in st.draft.iter().enumerate() {
                ui.label(tr!("sprite n+{r}"));
                ui.label(layer_label(*kind, ""));
                if ui
                    .add_enabled(r > 0, egui::Button::new("↑"))
                    .on_hover_text(t("Placer devant"))
                    .clicked()
                {
                    action = Some((r, -1));
                }
                if ui
                    .add_enabled(r + 1 < n, egui::Button::new("↓"))
                    .on_hover_text(t("Placer derrière"))
                    .clicked()
                {
                    action = Some((r, 1));
                }
                if ui
                    .add_enabled(n > 1, egui::Button::new("✕"))
                    .on_hover_text(t("Retirer la couche"))
                    .clicked()
                {
                    action = Some((r, 0));
                }
                ui.end_row();
            }
        });
    match action {
        Some((r, 0)) => {
            st.draft.remove(r);
        }
        Some((r, d)) => {
            let to = (r as isize + d) as usize;
            st.draft.swap(r, to);
        }
        None => {}
    }
    ui.label(cost_text(st.draft.len(), max));
    let stack = LayerStack::new(st.draft.iter().copied());
    let problems = stack_diagnostics(st.rule, &stack, Location::default());
    for d in &problems {
        ui.colored_label(Color32::from_rgb(220, 50, 40), d.message.as_str());
    }
    let orphans = st
        .target
        .and_then(|r| app.doc.project.sprite(r).ok())
        .map_or(0, |s| orphan_pixels(s, &stack));
    if orphans > 0 {
        ui.colored_label(
            Color32::from_rgb(220, 140, 30),
            tr!("{orphans} pixel(s) appartiennent à des couches retirées : ils seront effacés."),
        );
    }
    ui.label(
        RichText::new(t(
            "L'opération est enregistrée comme une étape annulable (Ctrl+Z).",
        ))
        .weak(),
    );
    let mut close = false;
    ui.horizontal(|ui| {
        let label = if st.target.is_some() {
            t("Appliquer")
        } else {
            t("Créer")
        };
        if ui
            .add_enabled(problems.is_empty(), egui::Button::new(label))
            .clicked()
        {
            match apply(app, st, stack.clone()) {
                Ok(msg) => app.notify(msg),
                Err(e) => app.notify(e),
            }
            close = true;
        }
        if ui.button(t("Annuler")).clicked() {
            close = true;
        }
    });
    close
}

/// Applique la pile : conversion du sprite visé (pixels des couches
/// retirées effacés) ou création d'un sprite composé.
///
/// # Erreurs
/// Message pour la barre d'état (pile invalide, sprite introuvable).
fn apply(app: &mut EditorApp, st: &LayersState, stack: LayerStack) -> Result<String, String> {
    stack.check().map_err(|e| e.to_string())?;
    match st.target {
        Some(r) => {
            let mut sprite = app
                .doc
                .project
                .sprite(r)
                .map_err(|e| e.to_string())?
                .clone();
            let erased = set_layers(st.rule, &mut sprite, stack.clone());
            app.doc.replace_sprite(r, sprite)?;
            app.reset_inks();
            Ok(if erased > 0 {
                tr!("Couches modifiées ; {erased} pixel(s) de couches retirées effacés.")
            } else {
                t("Couches modifiées.").to_owned()
            })
        }
        None => {
            let sheet = app.doc.cursor.sprite.sheet;
            let n = app
                .doc
                .project
                .sheets
                .get(sheet)
                .map_or(0, |s| s.sprites.len());
            let mut sprite = app
                .new_sprite_for_mode(tr!("composé{}", n + 1))
                .ok_or_else(|| t("Impossible de créer le sprite.").to_owned())?;
            set_layers(st.rule, &mut sprite, stack.clone());
            app.doc.insert_new_sprite(sheet, n, sprite)?;
            app.doc.cursor.sprite = SpriteRef::new(sheet, n);
            app.doc.cursor.anim = 0;
            app.doc.cursor.frame = 0;
            app.reset_inks();
            Ok(tr!("Sprite composé de {} couche(s) créé.", stack.len()))
        }
    }
}

/// Groupes d'entrées de la palette : `(en-tête, index)`. Hors d'un mode
/// composé, un seul groupe sans en-tête ; sinon le premier groupe contient
/// l'index transparent, puis un groupe par couche (de l'avant vers
/// l'arrière, « Multicolore — sprite n+1 »…), puis les index sans couche.
pub(crate) fn palette_groups(
    mode: &ModeProfile,
    sprite: Option<&Sprite>,
    entries: usize,
) -> Vec<(Option<String>, Vec<usize>)> {
    let (Some(rule), Some(sprite)) = (mode.composition, sprite) else {
        return vec![(None, (0..entries).collect())];
    };
    let stack = effective_stack(rule, sprite);
    let mut groups = vec![(None, vec![0])];
    for (r, layer) in stack.layers.iter().enumerate() {
        let indices: Vec<usize> = layer
            .kind
            .indices()
            .into_iter()
            .map(|i| i as usize)
            .filter(|&i| i < entries)
            .collect();
        groups.push((
            Some(tr!(
                "{} — sprite n+{r}",
                layer_label(layer.kind, &layer.name)
            )),
            indices,
        ));
    }
    let orphans: Vec<usize> = (1..entries)
        .filter(|&i| stack.layer_of(i as Px).is_none())
        .collect();
    if !orphans.is_empty() {
        groups.push((Some(t("Sans couche (non affichés)").to_owned()), orphans));
    }
    groups
}

impl EditorApp {
    /// Panneau « Couches » d'un sprite d'un mode composé.
    pub fn layers_panel(&mut self, ui: &mut egui::Ui) {
        let Some(rule) = self.doc.mode().and_then(|m| m.composition) else {
            return;
        };
        let Some(sprite) = self.doc.sprite().cloned() else {
            return;
        };
        let ctx = self.doc.color_context();
        let stack = effective_stack(rule, &sprite).into_owned();
        ui.label(cost_text(stack.len(), rule.max_layers()));
        for (r, layer) in stack.layers.iter().enumerate() {
            ui.horizontal(|ui| {
                let bit = 1u32 << r.min(31);
                let mut visible = self.view.hidden_layers & bit == 0;
                if ui
                    .checkbox(&mut visible, "")
                    .on_hover_text(t(
                        "Afficher la couche (affichage seulement : les données ne changent pas)",
                    ))
                    .changed()
                {
                    self.view.hidden_layers ^= bit;
                }
                // Couleur propre de la couche ($D027+n).
                let own: Option<Px> = match layer.kind {
                    LayerKind::C64Multicolor => Some(2),
                    LayerKind::C64Hires { slot } => {
                        Some(LayerKind::C64_HIRES_BASE + Px::from(slot))
                    }
                };
                if let (Some(i), Some(ctx)) = (own, ctx.as_ref()) {
                    let c = ctx.rgba(i);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 0.0, Color32::from_rgb(c.r, c.g, c.b));
                }
                ui.label(tr!(
                    "sprite n+{r} : {}",
                    layer_label(layer.kind, &layer.name)
                ));
            });
        }
        ui.checkbox(
            &mut self.view.hardware_preview,
            t("Aperçu matériel (couches décomposées, écarts surlignés)"),
        )
        .on_hover_text(t(
            "Montre ce que le VIC-II affichera ; un pixel surligné en magenta ne peut pas être représenté (voir les diagnostics).",
        ));
        if self.view.hidden_layers != 0 && ui.button(t("Tout afficher")).clicked() {
            self.view.hidden_layers = 0;
        }
        if ui.button(t("Couches…")).clicked() {
            self.dialog = Some(crate::dialogs::Dialog::Layers(LayersState::for_sprite(
                rule,
                self.doc.cursor.sprite,
                &sprite,
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialogs::Dialog;
    use sprite_core::{Point, Project};
    use sprite_hardware::find_mode;
    use sprite_hardware::model::default_palette;

    fn composite_app() -> (egui::Context, EditorApp) {
        let ctx = egui::Context::default();
        let mut app = EditorApp::with_context(&ctx, None);
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let p = Project::new(
            "t",
            "c64",
            "hw-composite",
            default_palette(mode),
            mode.default_size,
            0,
        )
        .unwrap();
        app.set_document(crate::document::Document::new(p, None));
        (ctx, app)
    }

    fn rule() -> CompositionRule {
        CompositionRule::C64MulticolorHires { max_sprites: 8 }
    }

    #[test]
    fn palette_is_grouped_by_layer() {
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let mut s = Sprite::new("s", sprite_core::Size::new(24, 21), 0).unwrap();
        s.layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 2 },
            LayerKind::C64Multicolor,
        ]));
        let g = palette_groups(mode, Some(&s), 11);
        assert_eq!(g[0], (None, vec![0]));
        assert_eq!(g[1].1, vec![5]);
        assert_eq!(g[2].1, vec![1, 2, 3]);
        // Index sans couche : 4, 6 à 10.
        assert_eq!(g[3].1, vec![4, 6, 7, 8, 9, 10]);
        let (_, simple) = find_mode("c64", "hw-multicolor").unwrap();
        assert_eq!(
            palette_groups(simple, Some(&s), 4),
            vec![(None, vec![0, 1, 2, 3])]
        );
    }

    #[test]
    fn converting_a_sprite_is_one_undo_step_and_erases_orphans() {
        let (_, mut app) = composite_app();
        // Sprite simple (multicolore) avec une paire peinte.
        app.doc.begin_stroke();
        let f = app.doc.stroke_frame().unwrap();
        f.pixels.set(Point::new(0, 0), 2);
        f.pixels.set(Point::new(1, 0), 2);
        app.doc.end_stroke(crate::document::EditMode::Strict);
        let r = app.doc.cursor.sprite;
        let before = app.doc.project.clone();
        // Couches haute résolution seules : la paire multicolore est effacée.
        let mut st = LayersState::for_sprite(rule(), r, app.doc.sprite().unwrap());
        st.draft = vec![LayerKind::C64Hires { slot: 1 }];
        let stack = LayerStack::new(st.draft.iter().copied());
        assert_eq!(orphan_pixels(app.doc.sprite().unwrap(), &stack), 2);
        apply(&mut app, &st, stack).unwrap();
        let s = app.doc.sprite().unwrap();
        assert!(s.layers.is_some());
        assert_eq!(
            s.animations[0].frames[0].pixels.get(Point::new(0, 0)),
            Some(0)
        );
        app.undo();
        assert_eq!(app.doc.project, before);
    }

    #[test]
    fn creating_a_composite_sprite_and_panel_render() {
        let (ctx, mut app) = composite_app();
        let st = LayersState::for_new(rule());
        let stack = LayerStack::new(st.draft.iter().copied());
        apply(&mut app, &st, stack).unwrap();
        assert_eq!(app.doc.project.sheets[0].sprites.len(), 2);
        assert_eq!(app.doc.cursor.sprite, SpriteRef::new(0, 1));
        assert_eq!(
            app.doc
                .sprite()
                .unwrap()
                .layers
                .as_ref()
                .map(LayerStack::len),
            Some(2)
        );
        // L'encre par défaut appartient à une couche du sprite.
        let ink = match app.primary {
            sprite_core::Ink::Color(v) => v,
            sprite_core::Ink::Erase => 0,
        };
        let stack = app.doc.sprite().unwrap().layers.clone().unwrap();
        assert!(stack.layer_of(ink).is_some());
        // Rendu sans fenêtre : panneaux, palette groupée, dialogue.
        app.dialog = Some(Dialog::Layers(LayersState::for_sprite(
            rule(),
            app.doc.cursor.sprite,
            app.doc.sprite().unwrap(),
        )));
        app.view.hardware_preview = true;
        app.view.hidden_layers = 1;
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::SidePanel::left("g").show(ctx, |ui| app.left_panel(ui));
                egui::SidePanel::right("d").show(ctx, |ui| app.right_panel(ui));
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_panel(ui));
                crate::dialogs::show(&mut app, ctx);
            });
        }
        assert!(matches!(app.dialog, Some(Dialog::Layers(_))));
        // L'affichage seul ne crée aucune étape d'historique.
        assert_eq!(app.doc.history.undo_len(), 1);
    }

    #[test]
    fn strokes_snap_multicolor_pairs() {
        let (_, mut app) = composite_app();
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(4, 2), 3);
        // Le mode strict accepte : la paire a été complétée.
        let out = app.doc.end_stroke(crate::document::EditMode::Strict);
        assert_eq!(out, crate::document::StrokeOutcome::Committed(None));
        let f = app.doc.frame().unwrap();
        assert_eq!(f.pixels.get(Point::new(5, 2)), Some(3));
        assert_eq!(app.doc.history.undo_len(), 1);
    }

    #[test]
    fn strict_mode_rejects_a_hidden_pixel() {
        let (_, mut app) = composite_app();
        let r = app.doc.cursor.sprite;
        let mut s = app.doc.sprite().unwrap().clone();
        // Couche haute résolution derrière la couche multicolore.
        s.layers = Some(LayerStack::new([
            LayerKind::C64Multicolor,
            LayerKind::C64Hires { slot: 1 },
        ]));
        s.animations[0].frames[0].pixels.set(Point::new(0, 0), 1);
        s.animations[0].frames[0].pixels.set(Point::new(1, 0), 1);
        app.doc.replace_sprite(r, s).unwrap();
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(1, 0), 4);
        assert!(matches!(
            app.doc.end_stroke(crate::document::EditMode::Strict),
            crate::document::StrokeOutcome::Rejected(_)
        ));
        assert_eq!(
            app.doc.frame().unwrap().pixels.get(Point::new(1, 0)),
            Some(1)
        );
        // La réparation assistée existe pour une frame fautive.
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(1, 0), 4);
        app.doc.end_stroke(crate::document::EditMode::Assisted);
        assert!(matches!(Dialog::repair(&app), Dialog::Repair { .. }));
    }
}
