//! État global de l'application, boucle de mise à jour, menus et
//! raccourcis.

use crate::dialogs::Dialog;
use crate::document::{Document, EditMode, StrokeOutcome};
use crate::icons::Icons;
use crate::tools::{Tool, ToolSettings};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use sprite_core::playback::Player;
use sprite_core::tools::clipboard::Clip;
use sprite_core::tools::spray::Spray;
use sprite_core::{Ink, Point, Project, Rect, Rgba8};
use sprite_formats::{load_project, save_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{default_fill, default_palette};
use sprite_render::OnionSkin;
use std::collections::HashMap;
use std::path::PathBuf;

/// Réglages d'affichage.
pub struct ViewState {
    /// Zoom entier (taille d'un pixel logique à l'écran, avant ratio).
    pub zoom: u32,
    /// Grille visible.
    pub show_grid: bool,
    /// Pas de grille personnalisé (sinon grille du mode).
    pub grid_override: Option<(u32, u32)>,
    /// Damier (sinon couleur unie).
    pub checker: bool,
    /// Taille des cases du damier en pixels logiques (`None` = automatique :
    /// taille des blocs d'attributs du mode, 8×8 sur Spectrum, sinon 4).
    pub checker_cell: Option<u32>,
    /// Voile en damier sur les blocs d'attributs, visible même sous les
    /// pixels opaques (repère des limites de couleur).
    pub block_overlay: bool,
    /// Couleur de fond unie.
    pub bg_color: [u8; 3],
    /// Table lumineuse active.
    pub onion_enabled: bool,
    /// Réglages de la table lumineuse.
    pub onion: OnionSkin,
    /// Encadre les blocs en erreur.
    pub show_clash: bool,
    /// Applique le ratio de pixel du mode.
    pub apply_aspect: bool,
    /// Aperçu NTSC de la haute résolution Apple II (couleurs et franges d'un
    /// moniteur couleur) ; sans effet dans les autres modes.
    pub ntsc_preview: bool,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            zoom: 16,
            show_grid: true,
            grid_override: None,
            checker: true,
            checker_cell: None,
            block_overlay: false,
            bg_color: [40, 40, 48],
            onion_enabled: false,
            onion: OnionSkin::default(),
            show_clash: true,
            apply_aspect: true,
            ntsc_preview: false,
        }
    }
}

/// Déplacement d'une sélection en cours.
pub struct MoveState {
    /// Contenu soulevé.
    pub clip: Clip,
    /// Zone d'origine.
    pub origin: Rect,
    /// Point de départ du glisser.
    pub start: Point,
}

/// État d'interaction du canevas.
#[derive(Default)]
pub struct CanvasState {
    /// Texture de la vue.
    pub texture: Option<egui::TextureHandle>,
    /// Clé de la dernière vue rendue.
    pub texture_key: u64,
    /// Bouton et point de départ de l'action en cours.
    pub action: Option<(egui::PointerButton, Point)>,
    /// Dernier point peint.
    pub last: Option<Point>,
    /// Sommets d'une forme multi-clics.
    pub vertices: Vec<Point>,
    /// Aérographe actif.
    pub spray: Option<Spray>,
    /// Pixel survolé.
    pub hover: Option<Point>,
    /// Sélection rectangulaire.
    pub selection: Option<Rect>,
    /// Déplacement de sélection.
    pub moving: Option<MoveState>,
    /// Zone mise en évidence (diagnostic sélectionné).
    pub highlight: Option<Rect>,
    /// Décalage de défilement à imposer (déplacement au bouton du milieu).
    pub scroll_to: Option<egui::Vec2>,
    /// Décalage de défilement courant.
    pub scroll: egui::Vec2,
    /// Compteur de traits d'aérographe (graine reproductible).
    pub spray_count: u64,
}

/// Application.
pub struct EditorApp {
    /// Document ouvert.
    pub doc: Document,
    /// Icônes.
    pub icons: Icons,
    /// Outil actif.
    pub tool: Tool,
    /// Réglages des outils.
    pub settings: ToolSettings,
    /// Encre du bouton gauche.
    pub primary: Ink,
    /// Encre du bouton droit.
    pub secondary: Ink,
    /// Couleur en cours d'édition dans le sélecteur des modes en couleur
    /// directe (gauche, droite) : encre produite et valeur **saisie**, non
    /// arrondie. Tant que l'encre n'a pas changé ailleurs, le sélecteur
    /// repart de la valeur saisie ; sinon l'arrondi à la profondeur du mode,
    /// réinjecté à chaque image, rendrait la saisie au clavier inutilisable.
    pub picker_edit: [Option<(Ink, egui::Color32)>; 2],
    /// Mode strict/assisté.
    pub edit_mode: EditMode,
    /// Affichage.
    pub view: ViewState,
    /// Canevas.
    pub canvas: CanvasState,
    /// Lecteur d'animation.
    pub player: Player,
    /// Presse-papiers.
    pub clipboard: Option<Clip>,
    /// Message de la barre d'état.
    pub status: String,
    /// Dialogue ouvert.
    pub dialog: Option<Dialog>,
    /// Miniatures (clé : frame, valeur : révision et texture).
    pub thumbs: HashMap<(usize, usize, usize, usize), (u64, egui::TextureHandle)>,
    /// Diagnostic sélectionné dans la liste.
    pub selected_diag: Option<usize>,
    /// Fermeture confirmée.
    pub allow_close: bool,
    /// Fenêtre des scènes.
    pub scenes: crate::scene_view::SceneState,
}

/// Action différée nécessitant de confirmer l'abandon des modifications.
#[derive(Debug, Clone)]
pub enum PendingAction {
    /// Nouveau projet.
    New,
    /// Ouvrir un fichier.
    Open,
    /// Quitter.
    Quit,
}

impl EditorApp {
    /// Construit l'application (ouvre `path` si fourni).
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        Self::with_context(&cc.egui_ctx, path)
    }

    /// Construit l'application à partir d'un simple contexte egui (sans
    /// fenêtre eframe) : utilisé par `new` et par les tests d'interface.
    pub fn with_context(egui_ctx: &egui::Context, path: Option<PathBuf>) -> Self {
        let icons = Icons::load(egui_ctx);
        let mut app = Self {
            doc: Document::new(default_project(), None),
            icons,
            tool: Tool::Brush,
            settings: ToolSettings::default(),
            primary: Ink::Color(0),
            secondary: Ink::Erase,
            picker_edit: [None, None],
            edit_mode: EditMode::Assisted,
            view: ViewState::default(),
            canvas: CanvasState::default(),
            player: Player::new(Default::default(), Default::default()),
            clipboard: None,
            status: "Bienvenue : Fichier > Nouveau pour choisir une machine cible.".into(),
            dialog: None,
            thumbs: HashMap::new(),
            selected_diag: None,
            allow_close: false,
            scenes: Default::default(),
        };
        app.reset_inks();
        if let Some(p) = path {
            app.open_path(p);
        }
        app
    }

    /// Choisit des encres par défaut adaptées au mode courant.
    pub fn reset_inks(&mut self) {
        let Some(ctx) = self.doc.color_context() else {
            return;
        };
        if ctx.is_direct() {
            self.primary = Ink::Color(Rgba8::WHITE.to_u32());
        } else {
            self.primary = Ink::Color(ctx.paintable.iter().copied().find(|&i| i != 0).unwrap_or(0));
        }
        self.secondary = Ink::Erase;
    }

    /// Remplace le document courant.
    pub fn set_document(&mut self, doc: Document) {
        self.doc = doc;
        self.canvas = CanvasState::default();
        self.thumbs.clear();
        self.player = Player::new(Default::default(), Default::default());
        self.selected_diag = None;
        self.scenes = crate::scene_view::SceneState {
            open: self.scenes.open,
            ..Default::default()
        };
        if self.doc.mode().is_some() {
            let w = self
                .doc
                .sprite()
                .map_or(16, |s| s.size.width.max(s.size.height));
            self.view.zoom = (512 / w.max(1)).clamp(2, 32);
            // Le pas de grille par défaut est lu dans le mode à l'affichage.
            self.view.grid_override = None;
            self.view.checker_cell = None;
        }
        self.adapt_to_mode();
        self.reset_inks();
    }

    /// Choisit le mode d'édition et l'affichage adaptés au mode cible : mode
    /// « attributs » et damier des blocs pour les écrans à attributs.
    pub fn adapt_to_mode(&mut self) {
        let clash = self.doc.supports_clash();
        if clash {
            self.edit_mode = EditMode::Clash;
        } else if self.edit_mode == EditMode::Clash {
            self.edit_mode = EditMode::Assisted;
        }
        self.view.block_overlay = clash;
    }

    /// Affiche un message dans la barre d'état.
    pub fn notify(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
    }

    /// Traite le résultat d'un trait ou d'une transformation.
    pub fn report_outcome(&mut self, outcome: StrokeOutcome) {
        match outcome {
            StrokeOutcome::Unchanged => {}
            StrokeOutcome::Committed(None) => {}
            StrokeOutcome::Committed(Some(w)) => {
                self.notify(format!(
                    "⚠ Non conforme (mode assisté) : {w}. Voir Diagnostics > Réparer."
                ));
            }
            StrokeOutcome::Rejected(r) => {
                self.notify(format!("⛔ Refusé (mode strict) : {r}"));
            }
        }
    }

    /// Ouvre un fichier projet.
    pub fn open_path(&mut self, path: PathBuf) {
        match load_project(&path) {
            Ok(p) => {
                let msg = format!("Projet ouvert : {}", path.display());
                self.set_document(Document::new(p, Some(path)));
                if self.doc.mode().is_none() {
                    self.notify(format!(
                        "Projet ouvert mais machine/mode inconnus ({}/{}) : édition limitée.",
                        self.doc.project.machine, self.doc.project.mode
                    ));
                } else {
                    self.notify(msg);
                }
            }
            Err(e) => {
                self.dialog = Some(Dialog::Message(format!(
                    "Impossible d'ouvrir {} :\n{e}",
                    path.display()
                )));
            }
        }
    }

    /// Enregistre (demande un chemin si nécessaire).
    pub fn save(&mut self, save_as: bool) {
        let path = match (&self.doc.path, save_as) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter(
                    "Projet de sprites",
                    &[sprite_formats::project_file::EXTENSION],
                )
                .set_file_name(format!(
                    "{}.{}",
                    self.doc.project.name,
                    sprite_formats::project_file::EXTENSION
                ))
                .save_file(),
        };
        let Some(mut path) = path else { return };
        if path.extension().is_none() {
            path.set_extension(sprite_formats::project_file::EXTENSION);
        }
        match save_project(&path, &self.doc.project) {
            Ok(()) => {
                self.doc.history.mark_saved();
                self.notify(format!("Enregistré : {}", path.display()));
                self.doc.path = Some(path);
            }
            Err(e) => {
                self.dialog = Some(Dialog::Message(format!("Échec de l'enregistrement :\n{e}")))
            }
        }
    }

    /// Exécute une action après confirmation éventuelle.
    pub fn request(&mut self, action: PendingAction) {
        if self.doc.history.is_dirty() {
            self.dialog = Some(Dialog::ConfirmDiscard(action));
        } else {
            self.perform(action);
        }
    }

    /// Exécute une action sans confirmation.
    pub fn perform(&mut self, action: PendingAction) {
        match action {
            PendingAction::New => self.dialog = Some(Dialog::new_project()),
            PendingAction::Open => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter(
                        "Projet de sprites",
                        &[sprite_formats::project_file::EXTENSION, "json"],
                    )
                    .pick_file()
                {
                    self.open_path(p);
                }
            }
            PendingAction::Quit => {
                self.allow_close = true;
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let sc = |m: Modifiers, k: Key| KeyboardShortcut::new(m, k);
        let pressed = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));
        if pressed(sc(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)) {
            self.save(true);
        }
        if pressed(sc(Modifiers::COMMAND, Key::S)) {
            self.save(false);
        }
        if pressed(sc(Modifiers::COMMAND, Key::O)) {
            self.request(PendingAction::Open);
        }
        if pressed(sc(Modifiers::COMMAND, Key::N)) {
            self.request(PendingAction::New);
        }
        if pressed(sc(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z))
            || pressed(sc(Modifiers::COMMAND, Key::Y))
        {
            self.redo();
        }
        if pressed(sc(Modifiers::COMMAND, Key::Z)) {
            self.undo();
        }
        if pressed(sc(Modifiers::COMMAND, Key::C)) {
            self.copy(false);
        }
        if pressed(sc(Modifiers::COMMAND, Key::X)) {
            self.copy(true);
        }
        if pressed(sc(Modifiers::COMMAND, Key::V)) {
            self.paste();
        }
        if pressed(sc(Modifiers::COMMAND, Key::E)) {
            self.scenes.open = !self.scenes.open;
        }
        if pressed(sc(Modifiers::COMMAND, Key::A)) {
            self.canvas.selection = self.doc.sprite().map(|s| s.size.rect());
            self.tool = Tool::Select;
        }
        let plain = |k: Key| sc(Modifiers::NONE, k);
        let tools = [
            (Key::B, Tool::Brush),
            (Key::E, Tool::Eraser),
            (Key::L, Tool::Line),
            (Key::R, Tool::Rect),
            (Key::C, Tool::Circle),
            (Key::P, Tool::Polygon),
            (Key::F, Tool::Fill),
            (Key::A, Tool::Spray),
            (Key::I, Tool::Picker),
            (Key::S, Tool::Select),
        ];
        for (k, t) in tools {
            if pressed(plain(k)) {
                self.tool = t;
                self.canvas.vertices.clear();
            }
        }
        if pressed(plain(Key::G)) {
            self.view.show_grid = !self.view.show_grid;
        }
        if pressed(plain(Key::K)) {
            self.view.block_overlay = !self.view.block_overlay;
        }
        if pressed(plain(Key::O)) {
            self.view.onion_enabled = !self.view.onion_enabled;
        }
        if pressed(plain(Key::Plus)) || pressed(plain(Key::Equals)) {
            self.view.zoom = (self.view.zoom + 1).min(64);
        }
        if pressed(plain(Key::Minus)) {
            self.view.zoom = self.view.zoom.saturating_sub(1).max(1);
        }
        if pressed(plain(Key::Space)) {
            self.toggle_play();
        }
        if pressed(plain(Key::Comma)) {
            self.step_frame(-1);
        }
        if pressed(plain(Key::Period)) {
            self.step_frame(1);
        }
        if pressed(plain(Key::Delete)) {
            self.clear_selection();
        }
        if pressed(plain(Key::Escape)) {
            self.canvas.vertices.clear();
            self.canvas.selection = None;
        }
    }

    /// Annule.
    pub fn undo(&mut self) {
        let msg = self
            .doc
            .undo()
            .map_or_else(|| "Rien à annuler".into(), |l| format!("Annulé : {l}"));
        self.notify(msg);
    }

    /// Rétablit.
    pub fn redo(&mut self) {
        let msg = self
            .doc
            .redo()
            .map_or_else(|| "Rien à rétablir".into(), |l| format!("Rétabli : {l}"));
        self.notify(msg);
    }

    /// Copie (ou coupe) la sélection.
    pub fn copy(&mut self, cut: bool) {
        let Some(sel) = self.canvas.selection else {
            self.notify("Aucune sélection (outil Sélection, S).");
            return;
        };
        let Some(mode) = self.doc.mode() else { return };
        let Some(frame) = self.doc.frame() else {
            return;
        };
        self.clipboard = Clip::copy(frame, sel, mode.transparency);
        if cut {
            self.doc.begin_stroke();
            if let Some(f) = self.doc.stroke_frame() {
                Clip::clear(f, sel, mode.transparency);
            }
            let o = self.doc.end_stroke(self.edit_mode);
            self.report_outcome(o);
        }
        self.notify(if cut {
            "Sélection coupée"
        } else {
            "Sélection copiée"
        });
    }

    /// Colle le presse-papiers (au coin de la sélection, sinon en (0, 0)).
    pub fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else {
            self.notify("Presse-papiers vide");
            return;
        };
        let Some(mode) = self.doc.mode() else { return };
        let at = self
            .canvas
            .selection
            .map_or(Point::new(0, 0), |r| Point::new(r.x, r.y));
        self.doc.begin_stroke();
        if let Some(f) = self.doc.stroke_frame() {
            clip.paste(f, at, mode.transparency);
        }
        let o = self.doc.end_stroke(self.edit_mode);
        self.canvas.selection = Some(Rect::new(
            at.x,
            at.y,
            clip.pixels.width(),
            clip.pixels.height(),
        ));
        self.tool = Tool::Select;
        self.report_outcome(o);
    }

    /// Efface la sélection.
    pub fn clear_selection(&mut self) {
        let (Some(sel), Some(mode)) = (self.canvas.selection, self.doc.mode()) else {
            return;
        };
        self.doc.begin_stroke();
        if let Some(f) = self.doc.stroke_frame() {
            Clip::clear(f, sel, mode.transparency);
        }
        let o = self.doc.end_stroke(self.edit_mode);
        self.report_outcome(o);
    }

    /// Lecture/pause.
    pub fn toggle_play(&mut self) {
        let n = self.frame_count();
        if self.player.playing {
            self.player.pause();
            self.doc.cursor.frame = self.player.frame.min(n.saturating_sub(1));
        } else {
            self.doc.cancel_stroke();
            self.player.frame = self.doc.cursor.frame;
            self.player.play(n);
        }
    }

    /// Image précédente/suivante.
    pub fn step_frame(&mut self, delta: isize) {
        let n = self.frame_count();
        self.player.frame = self.doc.cursor.frame;
        self.player.step_by(delta, n);
        self.doc.cursor.frame = self.player.frame;
    }

    /// Nombre de frames de l'animation courante.
    pub fn frame_count(&self) -> usize {
        self.doc
            .project
            .animation(self.doc.cursor.anim_ref())
            .map_or(0, |a| a.len())
    }

    fn menus(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("Fichier", |ui| {
                if ui.button("Nouveau…  (Ctrl+N)").clicked() {
                    self.request(PendingAction::New);
                    ui.close();
                }
                if ui.button("Ouvrir…  (Ctrl+O)").clicked() {
                    self.request(PendingAction::Open);
                    ui.close();
                }
                if ui.button("Enregistrer  (Ctrl+S)").clicked() {
                    self.save(false);
                    ui.close();
                }
                if ui.button("Enregistrer sous…  (Ctrl+Maj+S)").clicked() {
                    self.save(true);
                    ui.close();
                }
                ui.separator();
                if ui.button("Importer un PNG…").clicked() {
                    self.dialog = Some(Dialog::import(self));
                    ui.close();
                }
                if ui.button("Exporter…").clicked() {
                    self.dialog = Some(Dialog::export(self));
                    ui.close();
                }
                ui.separator();
                if ui.button(sprite_i18n::t("Préférences…")).clicked() {
                    self.dialog = Some(Dialog::Preferences(sprite_i18n::lang()));
                    ui.close();
                }
                ui.separator();
                if ui.button("Quitter").clicked() {
                    self.request(PendingAction::Quit);
                    ui.close();
                }
            });
            ui.menu_button("Édition", |ui| {
                if ui.button("Annuler  (Ctrl+Z)").clicked() {
                    self.undo();
                    ui.close();
                }
                if ui.button("Rétablir  (Ctrl+Y)").clicked() {
                    self.redo();
                    ui.close();
                }
                ui.separator();
                if ui.button("Copier  (Ctrl+C)").clicked() {
                    self.copy(false);
                    ui.close();
                }
                if ui.button("Couper  (Ctrl+X)").clicked() {
                    self.copy(true);
                    ui.close();
                }
                if ui.button("Coller  (Ctrl+V)").clicked() {
                    self.paste();
                    ui.close();
                }
                if ui.button("Effacer la sélection  (Suppr)").clicked() {
                    self.clear_selection();
                    ui.close();
                }
                ui.separator();
                ui.radio_value(
                    &mut self.edit_mode,
                    EditMode::Strict,
                    "Mode strict (refuse les opérations non conformes)",
                );
                ui.radio_value(
                    &mut self.edit_mode,
                    EditMode::Assisted,
                    "Mode assisté (avertit et propose une réparation)",
                );
                let clash = self.doc.supports_clash();
                ui.add_enabled_ui(clash, |ui| {
                    ui.radio_value(
                        &mut self.edit_mode,
                        EditMode::Clash,
                        "Mode attributs (la couleur peinte devient l'encre du bloc 8×8)",
                    );
                });
            });
            ui.menu_button("Image", |ui| crate::dialogs::image_menu(self, ui));
            ui.menu_button("Affichage", |ui| {
                ui.checkbox(&mut self.view.show_grid, "Grille  (G)");
                ui.checkbox(&mut self.view.checker, "Fond en damier");
                ui.checkbox(
                    &mut self.view.block_overlay,
                    "Damier des blocs d'attributs  (K)",
                );
                ui.checkbox(&mut self.view.onion_enabled, "Table lumineuse  (O)");
                ui.checkbox(
                    &mut self.view.show_clash,
                    "Encadrer les blocs non conformes",
                );
                ui.checkbox(
                    &mut self.view.apply_aspect,
                    "Respecter le ratio des pixels du mode",
                );
                ui.separator();
                if ui.button("Zoom +  (+)").clicked() {
                    self.view.zoom = (self.view.zoom + 1).min(64);
                }
                if ui.button("Zoom −  (−)").clicked() {
                    self.view.zoom = self.view.zoom.saturating_sub(1).max(1);
                }
            });
            ui.menu_button("Scènes", |ui| {
                if ui
                    .button("Scènes et sprites composites…  (Ctrl+E)")
                    .clicked()
                {
                    self.scenes.open = true;
                    ui.close();
                }
            });
            ui.menu_button("Machine", |ui| {
                if ui
                    .button("Convertir vers une autre machine/mode…")
                    .clicked()
                {
                    self.dialog = Some(Dialog::convert(self));
                    ui.close();
                }
                if ui.button("Informations sur le mode").clicked() {
                    self.dialog = Some(Dialog::ModeInfo);
                    ui.close();
                }
            });
            ui.menu_button("Aide", |ui| {
                if ui.button("Raccourcis clavier").clicked() {
                    self.dialog = Some(Dialog::Shortcuts);
                    ui.close();
                }
                if ui.button("À propos").clicked() {
                    self.dialog = Some(Dialog::About);
                    ui.close();
                }
            });
        });
    }
}

/// Projet affiché au démarrage : PC moderne RGBA 32×32.
pub fn default_project() -> Project {
    let fallback = || {
        Project::new(
            "Sans titre",
            "pc-modern",
            "rgba32",
            sprite_core::Palette::new("Palette 1", Vec::new()),
            sprite_core::Size::new(32, 32),
            0,
        )
    };
    let built = find_mode("pc-modern", "rgba32").map(|(_, mode)| {
        Project::new(
            "Sans titre",
            "pc-modern",
            "rgba32",
            default_palette(mode),
            mode.default_size,
            default_fill(mode),
        )
    });
    match built {
        Some(Ok(p)) => p,
        _ => match fallback() {
            Ok(p) => p,
            // 32×32 est une taille valide : ce cas ne peut pas se produire.
            Err(_) => unreachable!("taille par défaut invalide"),
        },
    }
}

impl eframe::App for EditorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Fermeture : confirmation si modifications non enregistrées.
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.doc.history.is_dirty()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::ConfirmDiscard(PendingAction::Quit));
        }
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.doc.title()));

        // Lecture de l'animation.
        if self.player.playing {
            let dt = ctx.input(|i| i.stable_dt) as f64;
            let n = self.frame_count();
            let anim = self
                .doc
                .project
                .animation(self.doc.cursor.anim_ref())
                .ok()
                .cloned();
            if let Some(anim) = anim {
                self.player.loop_mode = anim.loop_mode;
                self.player.direction = anim.direction;
                self.player.tick(dt, n, |i| anim.frame_duration(i));
            }
            ctx.request_repaint();
        }

        if self.dialog.is_none() {
            self.shortcuts(ctx);
        }

        egui::TopBottomPanel::top("menus").show(ctx, |ui| self.menus(ui));
        egui::TopBottomPanel::top("barre").show(ctx, |ui| self.top_bar(ui));
        egui::TopBottomPanel::bottom("etat").show(ctx, |ui| self.status_bar(ui));
        egui::TopBottomPanel::bottom("timeline")
            .resizable(true)
            .default_height(150.0)
            .show(ctx, |ui| self.timeline(ui));
        egui::SidePanel::left("arbre")
            .resizable(true)
            .default_width(230.0)
            .show(ctx, |ui| self.left_panel(ui));
        egui::SidePanel::left("outils")
            .resizable(false)
            .exact_width(76.0)
            .show(ctx, |ui| self.tool_strip(ui));
        egui::SidePanel::right("proprietes")
            .resizable(true)
            .default_width(300.0)
            .show(ctx, |ui| self.right_panel(ui));
        egui::CentralPanel::default().show(ctx, |ui| self.canvas_panel(ui));

        self.scene_window(ctx);
        crate::dialogs::show(self, ctx);
    }
}
