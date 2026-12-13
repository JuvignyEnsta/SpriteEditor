//! Outils de construction de palette (copie, TSV, dégradé) et palette
//! temporaire des modes en couleur directe.
//!
//! Toutes les règles (droits sur les entrées, arrondi matériel, dégradé HAM
//! en escalier) sont dans `sprite_hardware::palette_tools` : ce module ne
//! fait que choisir les index et les couleurs, montrer l'aperçu **arrondi**
//! et exécuter l'édition retournée (une seule étape d'annulation).

use crate::app::EditorApp;
use crate::color_wheel::{PANEL_WHEEL_SIZE, hsv_wheel};
use crate::panels::checker_swatch;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2};
use sprite_core::color::Hsv;
use sprite_core::palette::SCRATCH_MAX;
use sprite_core::{Edit, HwColor, Ink, Rgba8};
use sprite_hardware::ColorContext;
use sprite_hardware::color_wheel;
use sprite_hardware::model::PaletteRule;
use sprite_hardware::palette_tools::{
    EntryAccess, GradientSpace, PaletteScope, describe_scratch, ham_base_index, scratch_extend,
    scratch_gradient, scratch_gradient_bounds, snap_scratch,
};
use sprite_i18n::{t, tr};

/// Outil de palette affiché.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaletteOp {
    /// Copie d'une entrée vers une autre.
    #[default]
    Copy,
    /// Retouche en teinte, saturation, valeur.
    Hsv,
    /// Dégradé entre deux entrées.
    Gradient,
}

/// Extrémité d'un dégradé de palette temporaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    /// Encre gauche.
    Primary,
    /// Encre droite.
    Secondary,
    /// Case de la palette temporaire.
    Scratch(usize),
}

/// État des outils de palette (choix en cours, non enregistré).
#[derive(Debug, Clone)]
pub struct PaletteToolsState {
    /// Outil affiché.
    pub op: PaletteOp,
    /// Copie : entrée source.
    pub copy_from: usize,
    /// Copie : entrée destination.
    pub copy_to: usize,
    /// TSV : entrée retouchée.
    pub hsv_index: usize,
    /// TSV : teinte (degrés), saturation et valeur (pour cent).
    pub hsv: [f32; 3],
    /// Entrée et code dont viennent les curseurs TSV : quand ils changent
    /// ailleurs, les curseurs repartent de la couleur de l'entrée.
    pub hsv_source: Option<(usize, usize, HwColor)>,
    /// Dégradé : première entrée.
    pub grad_from: usize,
    /// Dégradé : dernière entrée.
    pub grad_to: usize,
    /// Dégradé : espace d'interpolation.
    pub grad_space: GradientSpace,
    /// Palette temporaire : case sélectionnée (Maj+clic).
    pub scratch_selected: Option<usize>,
    /// Palette temporaire : couleur en cours de retouche de la case
    /// sélectionnée (teinte en degrés, saturation et valeur en %).
    pub scratch_hsv: [f32; 3],
    /// Case et couleur dont viennent les curseurs de la palette temporaire.
    pub scratch_source: Option<(usize, usize, Rgba8)>,
    /// Dégradé de palette temporaire : départ.
    pub sgrad_from: Endpoint,
    /// Dégradé de palette temporaire : arrivée.
    pub sgrad_to: Endpoint,
    /// Dégradé de palette temporaire : nombre de couleurs voulu.
    pub sgrad_colors: usize,
    /// Dégradé de palette temporaire : espace d'interpolation (hors HAM).
    pub sgrad_space: GradientSpace,
}

impl Default for PaletteToolsState {
    fn default() -> Self {
        Self {
            op: PaletteOp::default(),
            copy_from: 0,
            copy_to: 1,
            hsv_index: 0,
            hsv: [0.0, 0.0, 0.0],
            hsv_source: None,
            grad_from: 0,
            grad_to: 3,
            grad_space: GradientSpace::Rgb,
            scratch_selected: None,
            scratch_hsv: [0.0, 0.0, 0.0],
            scratch_source: None,
            sgrad_from: Endpoint::Primary,
            sgrad_to: Endpoint::Secondary,
            sgrad_colors: 8,
            sgrad_space: GradientSpace::Rgb,
        }
    }
}

/// Curseurs TSV (teinte 0–360°, saturation et valeur 0–100 %) ; vrai si
/// l'un d'eux a bougé.
fn hsv_sliders(ui: &mut egui::Ui, v: &mut [f32; 3]) -> bool {
    let mut changed = false;
    for (k, (label, max, suffix)) in [
        (t("Teinte"), 360.0, "°"),
        (t("Saturation"), 100.0, " %"),
        (t("Valeur"), 100.0, " %"),
    ]
    .into_iter()
    .enumerate()
    {
        ui.horizontal(|ui| {
            ui.label(label);
            changed |= ui
                .add(
                    egui::Slider::new(&mut v[k], 0.0..=max)
                        .suffix(suffix)
                        .fixed_decimals(0),
                )
                .changed();
        });
    }
    changed
}

fn hsv_of(v: [f32; 3]) -> Hsv {
    Hsv {
        h: v[0],
        s: v[1] / 100.0,
        v: v[2] / 100.0,
    }
}

fn sliders_of(c: Rgba8) -> [f32; 3] {
    sliders_of_hsv(c.to_hsv())
}

/// Valeurs des curseurs TSV (degrés, %, %) d'une couleur TSV.
fn sliders_of_hsv(h: Hsv) -> [f32; 3] {
    [h.h, h.s * 100.0, h.v * 100.0]
}

/// Diamètre de la roue dans le panneau latéral : la largeur disponible,
/// sans dépasser [`PANEL_WHEEL_SIZE`].
fn panel_wheel_size(ui: &egui::Ui) -> f32 {
    ui.available_width().clamp(100.0, PANEL_WHEEL_SIZE)
}

/// Case de couleur (damier sous les couleurs translucides).
fn swatch(ui: &mut egui::Ui, c: Rgba8, size: f32, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if c.a < 255 {
        checker_swatch(ui, rect);
    }
    ui.painter().rect_filled(
        rect,
        0.0,
        Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a),
    );
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::BLACK),
        StrokeKind::Inside,
    );
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

fn warn(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).color(Color32::from_rgb(220, 120, 40)));
}

fn index_field(ui: &mut egui::Ui, label: &str, value: &mut usize, len: usize) {
    ui.label(label);
    ui.add(egui::DragValue::new(value).range(0..=len.saturating_sub(1)));
}

impl EditorApp {
    fn current_palette(&self) -> usize {
        self.doc.sprite().map_or(0, |s| s.palette)
    }

    /// Outils de construction de la palette courante : palette logique d'un
    /// mode indexé, registres de base HAM ou palette de SCREEN 10/11.
    pub fn palette_tools_ui(&mut self, ui: &mut egui::Ui) {
        let Some(mode) = self.doc.mode() else { return };
        let pal_idx = self.current_palette();
        let sprite = self.doc.sprite().map(|_| self.doc.cursor.sprite);
        let Ok(scope) = PaletteScope::new(mode, &self.doc.project, pal_idx, sprite) else {
            return;
        };
        egui::CollapsingHeader::new(t("Outils de palette"))
            .id_salt("outils-palette")
            .default_open(false)
            .show(ui, |ui| self.palette_tools_body(ui, &scope));
    }

    fn palette_tools_body(&mut self, ui: &mut egui::Ui, scope: &PaletteScope) {
        if scope.is_fixed() {
            ui.label(
                RichText::new(t(
                    "Palette imposée par le matériel : copie, TSV et dégradé indisponibles.",
                ))
                .weak(),
            );
            return;
        }
        let len = scope.codes.len();
        if len == 0 {
            return;
        }
        ui.label(RichText::new(rule_note(scope)).weak());
        ui.horizontal(|ui| {
            let st = &mut self.palette_tools.op;
            ui.selectable_value(st, PaletteOp::Copy, t("Copier"));
            ui.selectable_value(st, PaletteOp::Hsv, t("TSV"));
            ui.selectable_value(st, PaletteOp::Gradient, t("Dégradé"));
        });
        let mut apply: Option<(Vec<(usize, HwColor)>, String)> = None;
        let mut error: Option<String> = None;
        match self.palette_tools.op {
            PaletteOp::Copy => {
                let st = &mut self.palette_tools;
                ui.horizontal(|ui| {
                    index_field(ui, t("Copier l'index"), &mut st.copy_from, len);
                    index_field(ui, t("vers l'index"), &mut st.copy_to, len);
                });
                let (from, to) = (st.copy_from.min(len - 1), st.copy_to.min(len - 1));
                ui.horizontal(|ui| {
                    if let Some(c) = scope.rgba(from) {
                        swatch(ui, c, 22.0, &scope.physical.describe(scope.codes[from]));
                    }
                    ui.label("→");
                    if let Some(c) = scope.rgba(to) {
                        swatch(ui, c, 22.0, &scope.physical.describe(scope.codes[to]));
                    }
                });
                match scope.copy(from, to) {
                    Ok(changes) => {
                        if ui.button(t("Copier")).clicked() {
                            apply = Some((changes, tr!("copie de l'entrée {from} vers {to}")));
                        }
                    }
                    Err(e) => error = Some(e.to_string()),
                }
            }
            PaletteOp::Hsv => {
                let st = &mut self.palette_tools;
                ui.horizontal(|ui| index_field(ui, t("Index"), &mut st.hsv_index, len));
                let index = st.hsv_index.min(len - 1);
                let code = scope.codes[index];
                let original = scope.rgba(index).unwrap_or(Rgba8::BLACK);
                if st.hsv_source != Some((scope.palette, index, code)) {
                    st.hsv = sliders_of(original);
                    st.hsv_source = Some((scope.palette, index, code));
                }
                if color_wheel::wheel_supported(&scope.physical) {
                    let mut wanted = hsv_of(st.hsv);
                    let code = color_wheel::snap(&scope.physical, wanted);
                    let marker =
                        color_wheel::marker(&scope.physical, code, wanted).unwrap_or(wanted);
                    let paint = |h: Hsv| color_wheel::snapped_rgba(&scope.physical, h);
                    if hsv_wheel(
                        ui,
                        panel_wheel_size(ui),
                        &mut wanted,
                        marker,
                        &paint,
                        color_wheel::posterized(&scope.physical),
                    )
                    .changed
                    {
                        st.hsv = sliders_of_hsv(wanted);
                    }
                }
                hsv_sliders(ui, &mut st.hsv);
                let wanted = hsv_of(st.hsv).to_rgba(255);
                let rounded = scope.round(wanted);
                let shown = scope.physical.to_rgba(rounded).unwrap_or(wanted);
                ui.horizontal(|ui| {
                    swatch(ui, original, 22.0, t("Couleur actuelle"));
                    ui.label("→");
                    swatch(ui, wanted, 22.0, t("Couleur demandée"));
                    ui.label("≈");
                    swatch(ui, shown, 22.0, t("Couleur disponible la plus proche"));
                    ui.label(scope.physical.describe(rounded));
                });
                match scope.hsv(index, hsv_of(st.hsv)) {
                    Ok(changes) => {
                        if ui
                            .add_enabled(rounded != code, egui::Button::new(t("Appliquer")))
                            .clicked()
                        {
                            apply = Some((changes, tr!("entrée {index} en TSV")));
                        }
                    }
                    Err(e) => error = Some(e.to_string()),
                }
            }
            PaletteOp::Gradient => {
                let st = &mut self.palette_tools;
                ui.horizontal(|ui| {
                    index_field(ui, t("De l'index"), &mut st.grad_from, len);
                    index_field(ui, t("à l'index"), &mut st.grad_to, len);
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut st.grad_space, GradientSpace::Rgb, "RGB");
                    ui.radio_value(&mut st.grad_space, GradientSpace::Hsv, t("TSV"));
                });
                let (from, to) = (st.grad_from.min(len - 1), st.grad_to.min(len - 1));
                match scope.gradient(from, to, st.grad_space) {
                    Ok(plan) => {
                        let (lo, hi) = (from.min(to), from.max(to));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 1.0;
                            for i in lo..=hi {
                                let code = plan
                                    .changes
                                    .iter()
                                    .find(|(k, _)| *k == i)
                                    .map_or(scope.codes[i], |&(_, c)| c);
                                let c = scope.physical.to_rgba(code).unwrap_or(Rgba8::BLACK);
                                swatch(
                                    ui,
                                    c,
                                    18.0,
                                    &tr!("index {i} — {}", scope.physical.describe(code)),
                                );
                            }
                        });
                        if plan.repeated {
                            warn(
                                ui,
                                tr!(
                                    "Après arrondi à la palette physique ({} couleurs), des couleurs voisines se répètent.",
                                    scope.physical.len()
                                ),
                            );
                        }
                        if !plan.skipped.is_empty() {
                            warn(
                                ui,
                                tr!(
                                    "Entrées laissées telles quelles (transparente, bloc FIXBIAS ou demi-teinte) : {}",
                                    plan.skipped
                                        .iter()
                                        .map(usize::to_string)
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                ),
                            );
                        }
                        if ui
                            .button(tr!("Appliquer le dégradé ({} entrées)", plan.changes.len()))
                            .clicked()
                        {
                            apply = Some((plan.changes, tr!("dégradé des entrées {lo} à {hi}")));
                        }
                    }
                    Err(e) => error = Some(e.to_string()),
                }
            }
        }
        if let Some(e) = error {
            warn(ui, e);
        }
        if let Some((changes, label)) = apply {
            match scope.edit(&self.doc.project, &changes, &label) {
                Ok(Some(edit)) => {
                    if let Err(e) = self.doc.execute(edit) {
                        self.notify(e);
                    }
                }
                Ok(None) => self.notify(t("Palette inchangée.")),
                Err(e) => self.notify(e.to_string()),
            }
        }
    }

    /// Palette temporaire d'un mode en couleur directe : jamais exportée,
    /// enregistrée avec le projet.
    pub fn scratch_palette_ui(&mut self, ui: &mut egui::Ui, ctx: &ColorContext) {
        egui::CollapsingHeader::new(t("Palette temporaire"))
            .id_salt("palette-temporaire")
            .default_open(true)
            .show(ui, |ui| self.scratch_body(ui, ctx));
    }

    fn scratch_body(&mut self, ui: &mut egui::Ui, ctx: &ColorContext) {
        let pal_idx = self.current_palette();
        let Some(scratch) = self
            .doc
            .project
            .palettes
            .get(pal_idx)
            .map(|p| p.scratch.clone())
        else {
            return;
        };
        let mode = ctx.mode;
        ui.label(tr!(
            "{}/{} couleurs (palette {}) — enregistrées avec le projet, jamais exportées",
            scratch.len(),
            SCRATCH_MAX,
            pal_idx + 1
        ));
        ui.label(
            RichText::new(t(
                "Clic : encre gauche ; clic droit : encre droite ; Maj+clic : sélectionner la case.",
            ))
            .weak(),
        );
        if self
            .palette_tools
            .scratch_selected
            .is_some_and(|i| i >= scratch.len())
        {
            self.palette_tools.scratch_selected = None;
        }
        let mut new_scratch: Option<Vec<Rgba8>> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(1.0);
            for (i, &c) in scratch.iter().enumerate() {
                let mut tip = tr!("case {i} — {}", describe_scratch(mode, c));
                if mode.ham().is_some() {
                    tip.push_str(&match ham_base_index(ctx, c) {
                        Some(k) => tr!(" — registre de base COLOR{k:02}"),
                        None => t(" — pas un registre de base").to_owned(),
                    });
                }
                let resp = swatch(ui, c, 20.0, &tip);
                let selected = self.palette_tools.scratch_selected == Some(i);
                let primary = self.primary == Ink::Color(c.to_u32());
                if selected || primary {
                    ui.painter().rect_stroke(
                        resp.rect,
                        0.0,
                        Stroke::new(
                            if selected { 3.0 } else { 2.0 },
                            if selected {
                                Color32::from_rgb(40, 120, 230)
                            } else {
                                Color32::from_rgb(230, 60, 40)
                            },
                        ),
                        StrokeKind::Inside,
                    );
                }
                if resp.clicked() {
                    if ui.input(|inp| inp.modifiers.shift) {
                        self.palette_tools.scratch_selected = Some(i);
                    } else {
                        self.primary = Ink::Color(c.to_u32());
                    }
                }
                if resp.secondary_clicked() {
                    self.secondary = Ink::Color(c.to_u32());
                }
            }
        });
        let full = scratch.len() >= SCRATCH_MAX;
        ui.horizontal_wrapped(|ui| {
            for (label, ink) in [
                (t("+ encre gauche"), self.primary),
                (t("+ encre droite"), self.secondary),
            ] {
                let Ink::Color(v) = ink else {
                    ui.add_enabled(false, egui::Button::new(label))
                        .on_disabled_hover_text(t("Encre transparente"));
                    continue;
                };
                if ui.add_enabled(!full, egui::Button::new(label)).clicked() {
                    let c = snap_scratch(ctx, Rgba8::from_u32(v));
                    match scratch_extend(&scratch, &[c]) {
                        Ok(after) => new_scratch = Some(after),
                        Err(e) => self.notify(e.to_string()),
                    }
                }
            }
            if ui
                .add_enabled(
                    self.palette_tools.scratch_selected.is_some(),
                    egui::Button::new(t("− case")),
                )
                .clicked()
                && let Some(i) = self.palette_tools.scratch_selected.take()
            {
                let mut after = scratch.clone();
                after.remove(i);
                new_scratch = Some(after);
            }
            if ui
                .add_enabled(!scratch.is_empty(), egui::Button::new(t("Vider")))
                .clicked()
            {
                self.palette_tools.scratch_selected = None;
                new_scratch = Some(Vec::new());
            }
        });
        if let Some(i) = self.palette_tools.scratch_selected
            && let Some(&c) = scratch.get(i)
        {
            ui.separator();
            ui.label(tr!("Case {i} : {}", describe_scratch(mode, c)));
            let st = &mut self.palette_tools;
            if st.scratch_source != Some((pal_idx, i, c)) {
                st.scratch_hsv = sliders_of(c);
                st.scratch_source = Some((pal_idx, i, c));
            }
            let physical = mode.color.physical();
            if color_wheel::wheel_supported(&physical) {
                let mut hsv = hsv_of(st.scratch_hsv);
                let marker = color_wheel::marker_of(snap_scratch(ctx, hsv.to_rgba(255)), hsv);
                let paint = |h: Hsv| snap_scratch(ctx, h.to_rgba(255));
                if hsv_wheel(
                    ui,
                    panel_wheel_size(ui),
                    &mut hsv,
                    marker,
                    &paint,
                    color_wheel::posterized(&physical),
                )
                .changed
                {
                    st.scratch_hsv = sliders_of_hsv(hsv);
                }
            }
            let mut wanted = hsv_of(st.scratch_hsv).to_rgba(c.a);
            ui.horizontal(|ui| {
                ui.label(t("Sélecteur :"));
                let mut picked = Color32::from_rgba_unmultiplied(wanted.r, wanted.g, wanted.b, 255);
                if egui::color_picker::color_edit_button_srgba(
                    ui,
                    &mut picked,
                    egui::color_picker::Alpha::Opaque,
                )
                .changed()
                {
                    let [r, g, b, _] = picked.to_srgba_unmultiplied();
                    wanted = Rgba8::new(r, g, b, c.a);
                    st.scratch_hsv = sliders_of(wanted);
                }
            });
            hsv_sliders(ui, &mut st.scratch_hsv);
            let wanted = hsv_of(st.scratch_hsv).to_rgba(c.a);
            let rounded = snap_scratch(ctx, wanted);
            ui.horizontal(|ui| {
                swatch(ui, c, 22.0, t("Couleur actuelle"));
                ui.label("→");
                swatch(ui, wanted, 22.0, t("Couleur demandée"));
                ui.label("≈");
                swatch(ui, rounded, 22.0, t("Couleur arrondie au mode"));
                ui.label(describe_scratch(mode, rounded));
            });
            if ui
                .add_enabled(
                    rounded != c,
                    egui::Button::new(tr!("Appliquer à la case {i}")),
                )
                .clicked()
            {
                let mut after = scratch.clone();
                after[i] = rounded;
                new_scratch = Some(after);
            }
        }
        ui.separator();
        self.scratch_gradient_ui(ui, ctx, &scratch, &mut new_scratch);
        if let Some(after) = new_scratch
            && after != scratch
            && let Err(e) = self.doc.execute(Edit::ScratchPalette {
                palette: pal_idx,
                before: scratch,
                after,
            })
        {
            self.notify(e);
        }
    }

    fn endpoint_color(&self, e: Endpoint, scratch: &[Rgba8]) -> Option<Rgba8> {
        match e {
            Endpoint::Primary => match self.primary {
                Ink::Color(v) => Some(Rgba8::from_u32(v)),
                Ink::Erase => None,
            },
            Endpoint::Secondary => match self.secondary {
                Ink::Color(v) => Some(Rgba8::from_u32(v)),
                Ink::Erase => None,
            },
            Endpoint::Scratch(i) => scratch.get(i).copied(),
        }
    }

    fn scratch_gradient_ui(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &ColorContext,
        scratch: &[Rgba8],
        new_scratch: &mut Option<Vec<Rgba8>>,
    ) {
        let mode = ctx.mode;
        ui.label(RichText::new(t("Dégradé")).strong());
        let st = &mut self.palette_tools;
        for (label, end, salt) in [
            (t("De"), &mut st.sgrad_from, "degrade-de"),
            (t("À"), &mut st.sgrad_to, "degrade-a"),
        ] {
            ui.horizontal(|ui| {
                ui.label(label);
                let text = |e: Endpoint| match e {
                    Endpoint::Primary => t("encre gauche").to_owned(),
                    Endpoint::Secondary => t("encre droite").to_owned(),
                    Endpoint::Scratch(i) => tr!("case {i}"),
                };
                egui::ComboBox::from_id_salt(salt)
                    .selected_text(text(*end))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(end, Endpoint::Primary, text(Endpoint::Primary));
                        ui.selectable_value(end, Endpoint::Secondary, text(Endpoint::Secondary));
                        if !scratch.is_empty() {
                            let i = match *end {
                                Endpoint::Scratch(i) => i,
                                _ => 0,
                            };
                            ui.selectable_value(
                                end,
                                Endpoint::Scratch(i),
                                t("case de la palette temporaire"),
                            );
                        }
                    });
                if let Endpoint::Scratch(i) = end {
                    ui.add(egui::DragValue::new(i).range(0..=scratch.len().saturating_sub(1)));
                }
            });
        }
        let (from, to) = (st.sgrad_from, st.sgrad_to);
        let (Some(a), Some(b)) = (
            self.endpoint_color(from, scratch),
            self.endpoint_color(to, scratch),
        ) else {
            warn(
                ui,
                t("Choisir deux couleurs : encre transparente ou case absente."),
            );
            return;
        };
        let (min, max) = scratch_gradient_bounds(ctx, a, b);
        let free = SCRATCH_MAX - scratch.len();
        let st = &mut self.palette_tools;
        ui.horizontal(|ui| {
            ui.label(t("Couleurs :"));
            ui.add(egui::DragValue::new(&mut st.sgrad_colors).range(min..=max.max(min)));
            if mode.ham().is_some() {
                ui.label(RichText::new(tr!("({min} à {max} en escalier)")).weak());
            }
        });
        if mode.ham().is_none() {
            ui.horizontal(|ui| {
                ui.radio_value(&mut st.sgrad_space, GradientSpace::Rgb, "RGB");
                ui.radio_value(&mut st.sgrad_space, GradientSpace::Hsv, t("TSV"));
            });
        }
        let g = scratch_gradient(ctx, a, b, st.sgrad_colors, st.sgrad_space);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            for &c in &g.colors {
                swatch(ui, c, 14.0, &describe_scratch(mode, c));
            }
        });
        if let Some(ham) = g.ham {
            ui.label(
                RichText::new(tr!(
                    "{} : une seule composante change d'une couleur à la suivante ; peint de gauche à droite, chaque pixel après le premier est un pixel « modifier ».",
                    ham.label()
                ))
                .weak(),
            );
            if !g.exact_end {
                warn(
                    ui,
                    t(
                        "HAM8 : la couleur d'arrivée garde les 2 bits faibles de chaque composante du départ (seul un registre de base donnerait la couleur exacte).",
                    ),
                );
            }
            let start = g.colors[0];
            if ham_base_index(ctx, start).is_none() {
                warn(
                    ui,
                    tr!(
                        "La couleur de départ ({}) n'est pas un registre de base : le premier pixel d'une ligne (ou après un pixel transparent) doit en être un.",
                        describe_scratch(mode, start)
                    ),
                );
                let room = ctx.base.len() < ham.base_entries();
                if ui
                    .add_enabled(
                        room,
                        egui::Button::new(t("Ajouter la couleur de départ aux registres de base")),
                    )
                    .on_disabled_hover_text(t(
                        "Registres de base pleins : en remplacer un (Maj+clic).",
                    ))
                    .clicked()
                {
                    self.add_ham_base(ham, start);
                }
            }
        }
        if g.repeated {
            warn(
                ui,
                t("Après arrondi à la profondeur du mode, des couleurs voisines se répètent."),
            );
        }
        let n = g.colors.len();
        if ui
            .add_enabled(
                n <= free,
                egui::Button::new(tr!("Ajouter le dégradé ({n} cases)")),
            )
            .on_disabled_hover_text(tr!("{free} case(s) libre(s) sur {SCRATCH_MAX}"))
            .clicked()
        {
            match scratch_extend(scratch, &g.colors) {
                Ok(after) => *new_scratch = Some(after),
                Err(e) => self.notify(e.to_string()),
            }
        }
    }

    /// Ajoute `c` aux registres de base Hold-And-Modify de la palette
    /// courante (une étape d'annulation).
    fn add_ham_base(&mut self, ham: sprite_hardware::ham::HamMode, c: Rgba8) {
        let pal_idx = self.current_palette();
        let Some(before) = self.doc.project.palettes.get(pal_idx).cloned() else {
            return;
        };
        let mut after = before.clone();
        after
            .entries
            .push(HwColor(sprite_hardware::ham::code_of(ham, c)));
        if let Err(e) = self.doc.execute(Edit::Palette {
            palette: pal_idx,
            before,
            after,
        }) {
            self.notify(e);
        }
    }
}

/// Rappel de la règle des entrées de la palette, s'il y en a une.
fn rule_note(scope: &PaletteScope) -> String {
    let rule = match scope.mode.color {
        sprite_hardware::model::ColorModel::Indexed { rule, .. } => Some(rule),
        sprite_hardware::model::ColorModel::Direct { .. } => None,
    };
    let yae = scope
        .mode
        .constraints
        .contains(&sprite_hardware::model::Constraint::YjkPalette);
    let transparent = (0..scope.codes.len()).find(|&i| scope.access(i) == EntryAccess::Transparent);
    let mut notes: Vec<String> = Vec::new();
    match rule {
        Some(PaletteRule::HalfBrite) => notes.push(
            t("Extra Half-Brite : seules les entrées 0 à 31 sont modifiables ; l'entrée n + 32 (demi-teinte) suit l'entrée n.").to_owned(),
        ),
        Some(PaletteRule::NickFixBias) => notes.push(
            t("Enterprise : les outils ne modifient que les entrées 0 à 7 ; le bloc FIXBIAS (8 à 15) se règle entrée par entrée (Maj+clic).").to_owned(),
        ),
        Some(PaletteRule::BackgroundAndSet(_)) => notes.push(
            t("CGA 320×200 : les outils ne modifient que le fond (entrée 0) ; les entrées 1 à 3 changent ensemble par la liste « Palette du mode ».").to_owned(),
        ),
        Some(PaletteRule::SharedThenFixed { .. }) => notes.push(
            t("Plus/4 multicolore : les entrées 0 et 1 sont les registres communs $FF15 et $FF16 (Maj+clic pour les choisir) ; les entrées suivantes sont les 121 couleurs du TED.").to_owned(),
        ),
        Some(PaletteRule::Slots(slots)) if slots.windows(2).all(|w| w[0] == w[1]) => notes.push(
            t("Les entrées sont les registres de couleur communs à tout l'écran (Maj+clic pour en choisir la couleur).").to_owned(),
        ),
        Some(PaletteRule::Gtia(g)) => notes.push(tr!("Atari 8 bits : {}.", g.describe())),
        Some(PaletteRule::Slots(_)) => notes.push(
            t("Hector : les 4 entrées sont les registres de couleur communs à tout l'écran ; seule l'entrée 2 admet une demi-teinte (Maj+clic pour choisir).").to_owned(),
        ),
        Some(PaletteRule::Roles(_)) => notes.push(
            t("Registres matériels : un registre propre au sprite ne change que le sprite courant.").to_owned(),
        ),
        _ => {}
    }
    if yae {
        notes.push(t("SCREEN 10/11 : les pixels de palette suivent leur entrée.").to_owned());
    }
    if let Some(i) = transparent {
        notes.push(tr!(
            "L'entrée {i} est transparente : les outils ne la modifient pas (un dégradé la saute)."
        ));
    }
    // Rappel : arrondi matériel.
    notes.push(tr!(
        "Les couleurs produites sont arrondies à la palette physique ({} couleurs).",
        scope.physical.len()
    ));
    notes.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use sprite_core::Project;
    use sprite_hardware::find_mode;
    use sprite_hardware::model::{default_fill, default_palette};

    fn app_for(machine: &str, mode_id: &str) -> (egui::Context, EditorApp) {
        let (_, mode) = find_mode(machine, mode_id).unwrap();
        let mut project = Project::new(
            "t",
            machine,
            mode_id,
            default_palette(mode),
            mode.default_size,
            default_fill(mode),
        )
        .unwrap();
        project.palettes[0].scratch = vec![Rgba8::rgb(0, 0, 0), Rgba8::rgb(255, 255, 255)];
        let ctx = egui::Context::default();
        let mut app = EditorApp::with_context(&ctx, None);
        app.set_document(Document::new(project, None));
        (ctx, app)
    }

    /// Affiche le panneau des couleurs, puis le corps des outils de palette
    /// (repliés par défaut dans le panneau), sur quelques images.
    fn show_colors(ctx: &egui::Context, app: &mut EditorApp) {
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.right_panel(ui);
                    let mode = app.doc.mode().unwrap();
                    let sprite = Some(app.doc.cursor.sprite);
                    if let Ok(scope) = PaletteScope::new(mode, &app.doc.project, 0, sprite) {
                        app.palette_tools_body(ui, &scope);
                    }
                });
            });
        }
    }

    #[test]
    fn panels_render_for_every_palette_rule() {
        for (machine, mode, op) in [
            ("cpc", "sw-mode0", PaletteOp::Gradient),
            ("zx-spectrum", "sw-attr8x8", PaletteOp::Copy),
            ("amiga-ocs", "sw-ehb", PaletteOp::Hsv),
            ("c64", "hw-multicolor", PaletteOp::Copy),
            ("enterprise", "sw-pixel16", PaletteOp::Gradient),
            ("msx2plus", "sw-yae", PaletteOp::Hsv),
            ("amiga-ocs", "sw-ham6", PaletteOp::Gradient),
            ("amiga-aga", "sw-ham8", PaletteOp::Copy),
            ("pc-modern", "rgba32", PaletteOp::Copy),
            ("pc-modern", "rgb565", PaletteOp::Copy),
        ] {
            let (ctx, mut app) = app_for(machine, mode);
            app.palette_tools.op = op;
            app.palette_tools.scratch_selected = Some(1);
            app.palette_tools.sgrad_from = Endpoint::Scratch(0);
            app.palette_tools.sgrad_to = Endpoint::Scratch(1);
            show_colors(&ctx, &mut app);
            // L'affichage seul ne modifie jamais le projet.
            assert!(!app.doc.history.is_dirty(), "{machine}/{mode}");
        }
    }

    #[test]
    fn ham_base_register_added_in_one_undo_step() {
        let (_, mut app) = app_for("amiga-ocs", "sw-ham6");
        let ham = sprite_hardware::ham::HamMode::Ham6;
        let before = app.doc.project.palettes[0].entries.len();
        app.add_ham_base(ham, Rgba8::rgb(0x11, 0x22, 0x33));
        assert_eq!(app.doc.project.palettes[0].entries.len(), before + 1);
        assert_eq!(
            app.doc.project.palettes[0].entries.last(),
            Some(&HwColor(0x123))
        );
        app.doc.undo();
        assert_eq!(app.doc.project.palettes[0].entries.len(), before);
    }
}
