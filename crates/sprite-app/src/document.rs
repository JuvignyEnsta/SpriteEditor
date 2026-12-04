//! Document ouvert : projet, historique, sélection courante et traits en
//! cours.
//!
//! Toute modification passe par ce module, qui garantit :
//! - l'enregistrement dans l'historique (annuler/rétablir) ;
//! - la règle du **mode strict** (un trait qui ajoute une erreur de
//!   conformité est annulé ; dans un mode composé, les erreurs de
//!   décomposition du sprite comptent aussi) ;
//! - la **peinture par paires** de la couche multicolore d'un sprite composé
//!   (`sprite_hardware::compose::snap_pairs`), appliquée pendant le trait ;
//! - l'invalidation des caches (rendu, validation) via `revision`.

use sprite_core::{
    AnimRef, Edit, Frame, FrameDelta, FrameRef, History, Project, Sprite, SpriteRef,
};
use sprite_hardware::clash::{resolve_attribute_clash, supports_clash};
use sprite_hardware::compose::frame_diagnostics;
use sprite_hardware::validate::{Location, Report, new_errors, validate_frame, validate_project};
use sprite_hardware::{ColorContext, ModeProfile, find_mode};
use sprite_i18n::{t, tr};
use std::path::PathBuf;

/// Mode d'édition vis-à-vis des contraintes matérielles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditMode {
    /// Opération refusée si elle crée une erreur de conformité.
    Strict,
    /// Opération acceptée avec avertissement ; réparation proposée.
    Assisted,
    /// Comportement des écrans à attributs (Spectrum) : la couleur peinte
    /// devient l'encre du bloc 8×8 et recolore ses pixels d'encre ; le bloc
    /// reste toujours conforme (voir `sprite_hardware::clash`).
    Clash,
}

impl EditMode {
    /// Libellé court pour l'interface.
    pub fn label(self) -> &'static str {
        match self {
            EditMode::Strict => t("Mode strict"),
            EditMode::Assisted => t("Mode assisté"),
            EditMode::Clash => t("Mode attributs (color clash)"),
        }
    }
}

/// Résultat de la fin d'un trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrokeOutcome {
    /// Aucun pixel modifié.
    Unchanged,
    /// Trait enregistré ; éventuel avertissement (mode assisté).
    Committed(Option<String>),
    /// Trait refusé (mode strict) avec la raison.
    Rejected(String),
}

/// Sélection courante dans le projet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Cursor {
    /// Sprite.
    pub sprite: SpriteRef,
    /// Animation.
    pub anim: usize,
    /// Frame.
    pub frame: usize,
}

impl Cursor {
    /// Référence de frame.
    pub fn frame_ref(&self) -> FrameRef {
        self.sprite.anim(self.anim).frame(self.frame)
    }
    /// Référence d'animation.
    pub fn anim_ref(&self) -> AnimRef {
        self.sprite.anim(self.anim)
    }
}

struct PendingStroke {
    at: FrameRef,
    before: Frame,
}

/// Document ouvert.
pub struct Document {
    /// Projet.
    pub project: Project,
    /// Fichier associé.
    pub path: Option<PathBuf>,
    /// Historique.
    pub history: History,
    /// Compteur de révisions (incrémenté à chaque modification).
    pub revision: u64,
    /// Sélection courante.
    pub cursor: Cursor,
    stroke: Option<PendingStroke>,
    report: Report,
    report_revision: u64,
}

impl Document {
    /// Ouvre un projet.
    pub fn new(project: Project, path: Option<PathBuf>) -> Self {
        let mut d = Self {
            project,
            path,
            history: History::default(),
            revision: 1,
            cursor: Cursor::default(),
            stroke: None,
            report: Report::default(),
            report_revision: 0,
        };
        d.clamp_cursor();
        d
    }

    /// Profil du mode cible (`None` si inconnu).
    pub fn mode(&self) -> Option<&'static ModeProfile> {
        find_mode(&self.project.machine, &self.project.mode).map(|(_, m)| m)
    }

    /// Sprite courant.
    pub fn sprite(&self) -> Option<&Sprite> {
        self.project.sprite(self.cursor.sprite).ok()
    }

    /// Frame courante.
    pub fn frame(&self) -> Option<&Frame> {
        self.project.frame(self.cursor.frame_ref()).ok()
    }

    /// Contexte de couleur du sprite courant.
    pub fn color_context(&self) -> Option<ColorContext> {
        let mode = self.mode()?;
        Some(ColorContext::for_sprite(
            mode,
            &self.project,
            self.sprite()?,
        ))
    }

    /// Ramène la sélection dans les limites du projet.
    pub fn clamp_cursor(&mut self) {
        let c = &mut self.cursor;
        let sheets = self.project.sheets.len();
        c.sprite.sheet = c.sprite.sheet.min(sheets.saturating_sub(1));
        // Cherche un sprite existant (planche courante d'abord).
        if self
            .project
            .sheets
            .get(c.sprite.sheet)
            .is_some_and(|s| s.sprites.is_empty())
            && let Some(si) = self
                .project
                .sheets
                .iter()
                .position(|s| !s.sprites.is_empty())
        {
            c.sprite.sheet = si;
        }
        let n_sprites = self
            .project
            .sheets
            .get(c.sprite.sheet)
            .map_or(0, |s| s.sprites.len());
        c.sprite.sprite = c.sprite.sprite.min(n_sprites.saturating_sub(1));
        let n_anims = self
            .project
            .sprite(c.sprite)
            .map_or(0, |s| s.animations.len());
        c.anim = c.anim.min(n_anims.saturating_sub(1));
        let n_frames = self
            .project
            .animation(c.sprite.anim(c.anim))
            .map_or(0, |a| a.len());
        c.frame = c.frame.min(n_frames.saturating_sub(1));
    }

    fn touched(&mut self) {
        self.revision += 1;
    }

    /// Applique et enregistre une édition.
    ///
    /// # Erreurs
    /// Message français si l'édition est impossible.
    pub fn execute(&mut self, edit: Edit) -> Result<(), String> {
        self.history
            .execute(&mut self.project, edit)
            .map_err(|e| e.to_string())?;
        self.touched();
        self.clamp_cursor();
        Ok(())
    }

    /// Annule.
    pub fn undo(&mut self) -> Option<String> {
        self.cancel_stroke();
        let r = match self.history.undo(&mut self.project) {
            Ok(label) => label,
            // Incohérence historique/projet : on la signale plutôt que de l'ignorer.
            Err(e) => Some(tr!("échec de l'annulation : {e}")),
        };
        self.touched();
        self.clamp_cursor();
        r
    }

    /// Rétablit.
    pub fn redo(&mut self) -> Option<String> {
        self.cancel_stroke();
        let r = match self.history.redo(&mut self.project) {
            Ok(label) => label,
            Err(e) => Some(tr!("échec du rétablissement : {e}")),
        };
        self.touched();
        self.clamp_cursor();
        r
    }

    /// Débute un trait sur la frame courante (capture de l'état initial).
    pub fn begin_stroke(&mut self) {
        if self.stroke.is_some() {
            return;
        }
        let at = self.cursor.frame_ref();
        if let Ok(f) = self.project.frame(at) {
            self.stroke = Some(PendingStroke {
                at,
                before: f.clone(),
            });
        }
    }

    /// Accès modifiable à la frame du trait en cours.
    pub fn stroke_frame(&mut self) -> Option<&mut Frame> {
        let at = self.stroke.as_ref()?.at;
        self.revision += 1;
        self.project.frame_mut(at).ok()
    }

    /// Abandonne le trait en cours (restaure la frame).
    pub fn cancel_stroke(&mut self) {
        if let Some(s) = self.stroke.take() {
            if let Ok(f) = self.project.frame_mut(s.at) {
                *f = s.before;
            }
            self.touched();
        }
    }

    /// Termine le trait : enregistre le delta ou le refuse en mode strict.
    pub fn end_stroke(&mut self, mode: EditMode) -> StrokeOutcome {
        self.apply_live_rules(mode);
        let Some(s) = self.stroke.take() else {
            return StrokeOutcome::Unchanged;
        };
        let Ok(after) = self.project.frame(s.at).cloned() else {
            return StrokeOutcome::Unchanged;
        };
        self.touched();
        let Some(delta) = FrameDelta::between(&s.before, &after) else {
            return StrokeOutcome::Unchanged;
        };
        let check = self.new_errors(&s.before, &after);
        match (mode, check) {
            (EditMode::Strict, Some(msg)) => {
                if let Ok(f) = self.project.frame_mut(s.at) {
                    *f = s.before;
                }
                StrokeOutcome::Rejected(msg)
            }
            (_, warning) => {
                self.history.record(Edit::Frame { at: s.at, delta });
                StrokeOutcome::Committed(warning)
            }
        }
    }

    /// Remplace une frame entière (transformation) avec contrôle strict.
    pub fn replace_frame(&mut self, at: FrameRef, mut new: Frame, mode: EditMode) -> StrokeOutcome {
        let Ok(before) = self.project.frame(at).cloned() else {
            return StrokeOutcome::Unchanged;
        };
        if mode == EditMode::Clash
            && let Some(ctx) = self.color_context()
        {
            resolve_attribute_clash(&ctx, &before, &mut new);
        }
        let Some(delta) = FrameDelta::between(&before, &new) else {
            return StrokeOutcome::Unchanged;
        };
        let check = self.new_errors(&before, &new);
        if let (EditMode::Strict, Some(msg)) = (mode, &check) {
            return StrokeOutcome::Rejected(msg.clone());
        }
        match self.execute(Edit::Frame { at, delta }) {
            Ok(()) => StrokeOutcome::Committed(check),
            Err(e) => StrokeOutcome::Rejected(e),
        }
    }

    /// Insère un sprite neuf (création, duplication, import) en lui
    /// attribuant un **identifiant stable inédit** : un sprite dupliqué ne
    /// garde jamais l'identifiant de l'original (les scènes le référencent).
    ///
    /// # Erreurs
    /// Position invalide.
    pub fn insert_new_sprite(
        &mut self,
        sheet: usize,
        index: usize,
        mut sprite: Sprite,
    ) -> Result<(), String> {
        sprite.id = self.project.next_sprite_id();
        self.execute(Edit::InsertSprite {
            sheet,
            index,
            sprite: Box::new(sprite),
        })
    }

    /// Vrai si le mode « attributs » s'applique au mode cible.
    pub fn supports_clash(&self) -> bool {
        self.mode().is_some_and(|m| supports_clash(m.constraints))
    }

    /// Règles appliquées au trait en cours, pendant le dessin (aperçu
    /// immédiat ; idempotent) : en mode [`EditMode::Clash`], la règle du
    /// color clash ; dans un mode composé, quel que soit le mode d'édition,
    /// la peinture par paires de la couche multicolore. Retourne le nombre
    /// de pixels modifiés en plus du trait.
    pub fn apply_live_rules(&mut self, mode: EditMode) -> usize {
        let Some(ctx) = self.color_context() else {
            return 0;
        };
        let composition = self.mode().and_then(|m| m.composition);
        let stack = composition.zip(self.sprite()).map(|(rule, s)| {
            (
                rule,
                sprite_hardware::compose::effective_stack(rule, s).into_owned(),
            )
        });
        let Some(stroke) = self.stroke.as_ref() else {
            return 0;
        };
        let Ok(frame) = self.project.frame_mut(stroke.at) else {
            return 0;
        };
        let mut n = 0;
        if mode == EditMode::Clash {
            n += resolve_attribute_clash(&ctx, &stroke.before, frame);
        }
        if let Some((rule, stack)) = stack {
            n += sprite_hardware::compose::snap_pairs(rule, &stack, &stroke.before, frame);
        }
        if n > 0 {
            self.revision += 1;
        }
        n
    }

    /// Remplace un sprite (redimensionnement, couleurs propres…).
    ///
    /// # Erreurs
    /// Référence invalide.
    pub fn replace_sprite(&mut self, at: SpriteRef, new: Sprite) -> Result<(), String> {
        let before = self.project.sprite(at).map_err(|e| e.to_string())?.clone();
        if before == new {
            return Ok(());
        }
        self.execute(Edit::Sprite {
            at,
            before: Box::new(before),
            after: Box::new(new),
        })
    }

    /// Premier message d'erreur de conformité apparu entre `before` et
    /// `after` (sur la frame courante), `None` si aucune erreur nouvelle.
    fn new_errors(&self, before: &Frame, after: &Frame) -> Option<String> {
        let mode = self.mode()?;
        let ctx = self.color_context()?;
        let sprite = self.sprite()?;
        let check = |f: &Frame| {
            let mut d = validate_frame(mode, &ctx, f, Location::default());
            d.extend(frame_diagnostics(mode, sprite, f, Location::default()));
            d
        };
        let (b, a) = (check(before), check(after));
        new_errors(&b, &a)
            .first()
            .map(|d| format!("{} ({})", d.message, d.location.describe(None)))
    }

    /// Rapport de validation (recalculé si le projet a changé et qu'aucun
    /// trait n'est en cours).
    pub fn report(&mut self) -> &Report {
        if self.report_revision != self.revision && self.stroke.is_none() {
            self.report = validate_project(&self.project);
            self.report_revision = self.revision;
        }
        &self.report
    }

    /// Titre de la fenêtre.
    pub fn title(&self) -> String {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map_or_else(
            || self.project.name.clone(),
            |n| n.to_string_lossy().into_owned(),
        );
        tr!(
            "{}{} — Éditeur de sprites rétro",
            if self.history.is_dirty() { "• " } else { "" },
            name
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Point, Transparency};
    use sprite_hardware::model::default_palette;

    fn spectrum() -> Document {
        let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
        let p = Project::new(
            "t",
            "zx-spectrum",
            "sw-attr8x8",
            default_palette(mode),
            sprite_core::Size::new(8, 8),
            0,
        )
        .unwrap();
        Document::new(p, None)
    }

    fn paint(d: &mut Document, x: i32, v: u32) {
        d.begin_stroke();
        d.stroke_frame()
            .unwrap()
            .paint(Point::new(x, 0), Ink::Color(v), Transparency::Mask);
    }

    #[test]
    fn strict_mode_rejects_clash_and_assisted_accepts() {
        let mut d = spectrum();
        paint(&mut d, 0, 2);
        assert_eq!(
            d.end_stroke(EditMode::Strict),
            StrokeOutcome::Committed(None)
        );
        paint(&mut d, 1, 4); // 3ᵉ couleur dans le bloc
        assert!(matches!(
            d.end_stroke(EditMode::Strict),
            StrokeOutcome::Rejected(_)
        ));
        assert_eq!(d.frame().unwrap().pixels.get(Point::new(1, 0)), Some(0));
        paint(&mut d, 1, 4);
        assert!(matches!(
            d.end_stroke(EditMode::Assisted),
            StrokeOutcome::Committed(Some(_))
        ));
        assert!(d.report().has_errors());
        d.undo();
        assert!(!d.report().has_errors());
    }

    #[test]
    fn strict_mode_accepts_partial_fix_of_a_ham_row() {
        use sprite_hardware::ham::{HamMode, rgba_of};
        let (_, mode) = find_mode("amiga-ocs", "sw-ham6").unwrap();
        let p = Project::new(
            "t",
            "amiga-ocs",
            "sw-ham6",
            default_palette(mode),
            sprite_core::Size::new(16, 1),
            sprite_hardware::model::default_fill(mode),
        )
        .unwrap();
        assert!(
            !p.palettes[0]
                .entries
                .iter()
                .any(|c| [0x00F, 0x80F, 0x8AF].contains(&c.0))
        );
        let mut d = Document::new(p, None);
        let ink = |c: u32| Ink::Color(rgba_of(HamMode::Ham6, c).to_u32());
        let stroke = |d: &mut Document, x: i32, i: Ink| {
            d.begin_stroke();
            d.stroke_frame()
                .unwrap()
                .paint(Point::new(x, 0), i, Transparency::Mask);
        };
        // Noir (registre 0), bleu, rouge, vert modifiés : conforme.
        for (x, c) in [(1, 0x00F), (2, 0x80F), (3, 0x8AF)] {
            stroke(&mut d, x, ink(c));
            assert_eq!(
                d.end_stroke(EditMode::Strict),
                StrokeOutcome::Committed(None)
            );
        }
        // Effacer le pixel 0 rend le pixel 1 inaccessible : refusé en strict.
        stroke(&mut d, 0, Ink::Erase);
        assert!(matches!(
            d.end_stroke(EditMode::Strict),
            StrokeOutcome::Rejected(_)
        ));
        // En assisté : deux pixels fautifs (1 et 3).
        stroke(&mut d, 0, Ink::Erase);
        d.end_stroke(EditMode::Assisted);
        stroke(&mut d, 2, Ink::Erase);
        d.end_stroke(EditMode::Assisted);
        assert!(d.report().has_errors());
        // Correction partielle en strict (pixel 1 → registre 0) : acceptée,
        // bien que le diagnostic de la ligne change (1 pixel au lieu de 2).
        stroke(&mut d, 1, ink(0x000));
        assert!(matches!(
            d.end_stroke(EditMode::Strict),
            StrokeOutcome::Committed(_)
        ));
        stroke(&mut d, 3, ink(0x000));
        assert_eq!(
            d.end_stroke(EditMode::Strict),
            StrokeOutcome::Committed(None)
        );
        assert!(!d.report().has_errors());
    }

    #[test]
    fn clash_mode_keeps_blocks_conformant() {
        let mut d = spectrum();
        paint(&mut d, 0, 2);
        assert_eq!(
            d.end_stroke(EditMode::Clash),
            StrokeOutcome::Committed(None)
        );
        paint(&mut d, 1, 4); // vert dans un bloc noir + rouge
        assert_eq!(
            d.end_stroke(EditMode::Clash),
            StrokeOutcome::Committed(None)
        );
        assert!(!d.report().has_errors());
        let f = d.frame().unwrap();
        // L'ancienne encre rouge est devenue verte.
        assert_eq!(f.pixels.get(Point::new(0, 0)), Some(4));
        assert_eq!(f.pixels.get(Point::new(1, 0)), Some(4));
        // Une seule étape d'historique par trait, annulable.
        d.undo();
        assert_eq!(d.frame().unwrap().pixels.get(Point::new(0, 0)), Some(2));
    }

    #[test]
    fn new_and_duplicated_sprites_get_fresh_ids() {
        let mut d = spectrum();
        let original = d.sprite().unwrap().clone();
        d.insert_new_sprite(0, 1, original.clone()).unwrap(); // duplication
        d.insert_new_sprite(0, 2, Sprite::new("neuf", original.size, 0).unwrap())
            .unwrap();
        let ids: Vec<u64> = d.project.sprites().map(|(_, s)| s.id).collect();
        assert_eq!(ids, vec![1, 2, 3]);
        d.undo();
        d.redo();
        let ids: Vec<u64> = d.project.sprites().map(|(_, s)| s.id).collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    #[test]
    fn stroke_is_a_single_history_step() {
        let mut d = spectrum();
        d.begin_stroke();
        for x in 0..8 {
            d.stroke_frame()
                .unwrap()
                .paint(Point::new(x, 3), Ink::Color(1), Transparency::Mask);
        }
        d.end_stroke(EditMode::Strict);
        assert_eq!(d.history.undo_len(), 1);
    }
}
