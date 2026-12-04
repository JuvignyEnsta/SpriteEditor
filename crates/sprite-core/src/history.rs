//! Historique annuler/rétablir par transactions réversibles.
//!
//! Chaque modification du projet est décrite par un [`Edit`] qui contient
//! **l'état avant et l'état après** de la partie modifiée : l'appliquer « en
//! avant » rejoue la modification, « en arrière » l'annule. Les éditions
//! coûteuses en mémoire (frames) utilisent un [`FrameDelta`] creux quand peu
//! de pixels changent.
//!
//! Un trait de pinceau continu est enregistré comme **une seule** édition :
//! l'application capture la frame au début du trait puis enregistre le delta
//! à la fin (voir [`FrameDelta::between`]).
//!
//! La capacité est d'au moins [`History::MIN_CAPACITY`] = 32 étapes (exigence
//! du cahier), 256 par défaut.

use crate::color::{HwColor, Rgba8};
use crate::error::CoreError;
use crate::frame::{Frame, Px};
use crate::palette::{Palette, SCRATCH_MAX};
use crate::project::{AnimRef, FrameRef, Project, Sheet, SpriteRef};
use crate::sprite::Sprite;
use sprite_i18n::{t, tr, ts};
use std::collections::VecDeque;

/// Changement d'un pixel (index linéaire, avant, après).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelChange {
    /// Index linéaire `y × width + x`.
    pub index: u32,
    /// Valeur avant.
    pub before: Px,
    /// Valeur après.
    pub after: Px,
}

/// Changement d'un bit de masque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaskChange {
    /// Index linéaire.
    pub index: u32,
    /// Opacité avant.
    pub before: bool,
    /// Opacité après.
    pub after: bool,
}

/// Différence entre deux états d'une frame.
#[derive(Debug, Clone, PartialEq)]
pub enum FrameDelta {
    /// Peu de changements : liste des pixels et bits de masque modifiés.
    Sparse {
        /// Pixels modifiés.
        pixels: Vec<PixelChange>,
        /// Bits de masque modifiés.
        mask: Vec<MaskChange>,
    },
    /// Changement global (taille, présence du masque, métadonnées, ou plus
    /// d'un quart des pixels) : copie complète avant/après.
    Full {
        /// Frame avant.
        before: Box<Frame>,
        /// Frame après.
        after: Box<Frame>,
    },
}

impl FrameDelta {
    /// Calcule la différence `before → after`. `None` si les frames sont
    /// identiques.
    pub fn between(before: &Frame, after: &Frame) -> Option<FrameDelta> {
        if before == after {
            return None;
        }
        let same_shape = before.size() == after.size()
            && before.mask.is_some() == after.mask.is_some()
            && before.duration_ms == after.duration_ms
            && before.events == after.events;
        if same_shape {
            let pixels: Vec<PixelChange> = before
                .pixels
                .data()
                .iter()
                .zip(after.pixels.data())
                .enumerate()
                .filter(|(_, (b, a))| b != a)
                .map(|(i, (&b, &a))| PixelChange {
                    index: i as u32,
                    before: b,
                    after: a,
                })
                .collect();
            let mask: Vec<MaskChange> = match (&before.mask, &after.mask) {
                (Some(mb), Some(ma)) => mb
                    .data()
                    .iter()
                    .zip(ma.data())
                    .enumerate()
                    .filter(|(_, (b, a))| b != a)
                    .map(|(i, (&b, &a))| MaskChange {
                        index: i as u32,
                        before: b,
                        after: a,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            if (pixels.len() + mask.len()) * 4 <= before.size().area() {
                return Some(FrameDelta::Sparse { pixels, mask });
            }
        }
        Some(FrameDelta::Full {
            before: Box::new(before.clone()),
            after: Box::new(after.clone()),
        })
    }

    fn apply(&self, frame: &mut Frame, forward: bool) -> Result<(), CoreError> {
        match self {
            FrameDelta::Full { before, after } => {
                *frame = if forward { after } else { before }.as_ref().clone();
            }
            FrameDelta::Sparse { pixels, mask } => {
                let data = frame.pixels.data_mut();
                for c in pixels {
                    let slot = data
                        .get_mut(c.index as usize)
                        .ok_or_else(|| CoreError::BadReference(tr!("pixel {}", c.index)))?;
                    *slot = if forward { c.after } else { c.before };
                }
                if !mask.is_empty() {
                    let m = frame
                        .mask
                        .as_mut()
                        .ok_or_else(|| CoreError::Invariant(t("masque absent").into()))?;
                    let data = m.data_mut();
                    for c in mask {
                        let slot = data
                            .get_mut(c.index as usize)
                            .ok_or_else(|| CoreError::BadReference(tr!("masque {}", c.index)))?;
                        *slot = if forward { c.after } else { c.before };
                    }
                }
            }
        }
        Ok(())
    }
}

/// Modification réversible du projet.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// Modification du contenu d'une frame.
    Frame {
        /// Frame visée.
        at: FrameRef,
        /// Différence.
        delta: FrameDelta,
    },
    /// Insertion d'une frame à `index`.
    InsertFrame {
        /// Animation visée.
        anim: AnimRef,
        /// Position d'insertion.
        index: usize,
        /// Frame insérée.
        frame: Box<Frame>,
    },
    /// Suppression de la frame `index` (la frame est conservée pour
    /// l'annulation).
    RemoveFrame {
        /// Animation visée.
        anim: AnimRef,
        /// Position.
        index: usize,
        /// Frame supprimée.
        frame: Box<Frame>,
    },
    /// Déplacement d'une frame.
    MoveFrame {
        /// Animation visée.
        anim: AnimRef,
        /// Position d'origine.
        from: usize,
        /// Position finale.
        to: usize,
    },
    /// Changement d'une entrée de palette (affecte tous les sprites qui
    /// partagent la palette).
    PaletteEntry {
        /// Index de palette.
        palette: usize,
        /// Index d'entrée.
        index: usize,
        /// Avant.
        before: HwColor,
        /// Après.
        after: HwColor,
    },
    /// Remplacement complet d'une palette (ajout/suppression d'entrées).
    Palette {
        /// Index de palette.
        palette: usize,
        /// Avant.
        before: Palette,
        /// Après.
        after: Palette,
    },
    /// Remplacement de la palette temporaire d'une palette (voir
    /// [`Palette::scratch`]) : ne touche ni aux entrées ni aux pixels.
    ScratchPalette {
        /// Index de palette.
        palette: usize,
        /// Couleurs avant.
        before: Vec<Rgba8>,
        /// Couleurs après (au plus [`crate::palette::SCRATCH_MAX`]).
        after: Vec<Rgba8>,
    },
    /// Remplacement d'un sprite (renommage, redimensionnement, animations,
    /// couleurs propres…).
    Sprite {
        /// Sprite visé.
        at: SpriteRef,
        /// Avant.
        before: Box<Sprite>,
        /// Après.
        after: Box<Sprite>,
    },
    /// Insertion d'un sprite dans une planche.
    InsertSprite {
        /// Planche.
        sheet: usize,
        /// Position.
        index: usize,
        /// Sprite.
        sprite: Box<Sprite>,
    },
    /// Suppression d'un sprite.
    RemoveSprite {
        /// Planche.
        sheet: usize,
        /// Position.
        index: usize,
        /// Sprite supprimé.
        sprite: Box<Sprite>,
    },
    /// Insertion d'une planche.
    InsertSheet {
        /// Position.
        index: usize,
        /// Planche.
        sheet: Box<Sheet>,
    },
    /// Suppression d'une planche.
    RemoveSheet {
        /// Position.
        index: usize,
        /// Planche supprimée.
        sheet: Box<Sheet>,
    },
    /// Remplacement du projet entier (conversion de machine, import massif).
    Project {
        /// Avant.
        before: Box<Project>,
        /// Après.
        after: Box<Project>,
    },
    /// Groupe d'éditions annulées/rétablies ensemble.
    Batch {
        /// Libellé affiché.
        label: String,
        /// Éditions dans l'ordre d'application.
        edits: Vec<Edit>,
    },
}

impl Edit {
    /// Libellé court pour l'interface (traduit dans la langue courante).
    pub fn label(&self) -> String {
        match self {
            Edit::Frame { .. } => t("dessin").into(),
            Edit::InsertFrame { .. } => t("insertion de frame").into(),
            Edit::RemoveFrame { .. } => t("suppression de frame").into(),
            Edit::MoveFrame { .. } => t("déplacement de frame").into(),
            Edit::PaletteEntry { .. } => t("couleur de palette").into(),
            Edit::Palette { .. } => t("palette").into(),
            Edit::ScratchPalette { .. } => t("palette temporaire").into(),
            Edit::Sprite { .. } => t("modification du sprite").into(),
            Edit::InsertSprite { .. } => t("ajout de sprite").into(),
            Edit::RemoveSprite { .. } => t("suppression de sprite").into(),
            Edit::InsertSheet { .. } => t("ajout de planche").into(),
            Edit::RemoveSheet { .. } => t("suppression de planche").into(),
            Edit::Project { .. } => t("transformation du projet").into(),
            Edit::Batch { label, .. } => label.clone(),
        }
    }

    /// Applique l'édition en avant (`forward = true`) ou l'annule.
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`] si l'édition ne correspond plus au projet
    /// (ne doit pas arriver si l'historique est rejoué dans l'ordre).
    pub fn apply(&self, project: &mut Project, forward: bool) -> Result<(), CoreError> {
        match self {
            Edit::Frame { at, delta } => delta.apply(project.frame_mut(*at)?, forward),
            Edit::InsertFrame { anim, index, frame } => {
                insert_or_remove_frame(project, *anim, *index, frame, forward)
            }
            Edit::RemoveFrame { anim, index, frame } => {
                insert_or_remove_frame(project, *anim, *index, frame, !forward)
            }
            Edit::MoveFrame { anim, from, to } => {
                let (a, b) = if forward { (*from, *to) } else { (*to, *from) };
                project.animation_mut(*anim)?.move_frame(a, b)
            }
            Edit::PaletteEntry {
                palette,
                index,
                before,
                after,
            } => {
                let slot = project
                    .palettes
                    .get_mut(*palette)
                    .and_then(|p| p.entries.get_mut(*index))
                    .ok_or_else(|| CoreError::BadReference(tr!("palette {palette}:{index}")))?;
                *slot = if forward { *after } else { *before };
                Ok(())
            }
            Edit::Palette {
                palette,
                before,
                after,
            } => {
                let slot = project
                    .palettes
                    .get_mut(*palette)
                    .ok_or_else(|| CoreError::BadReference(tr!("palette {palette}")))?;
                *slot = if forward { after } else { before }.clone();
                Ok(())
            }
            Edit::ScratchPalette {
                palette,
                before,
                after,
            } => {
                let colors = if forward { after } else { before };
                if colors.len() > SCRATCH_MAX {
                    return Err(CoreError::Invariant(tr!(
                        "palette temporaire de {} couleurs (au plus {SCRATCH_MAX})",
                        colors.len()
                    )));
                }
                let slot = project
                    .palettes
                    .get_mut(*palette)
                    .ok_or_else(|| CoreError::BadReference(tr!("palette {palette}")))?;
                slot.scratch.clone_from(colors);
                Ok(())
            }
            Edit::Sprite { at, before, after } => {
                *project.sprite_mut(*at)? = if forward { after } else { before }.as_ref().clone();
                Ok(())
            }
            Edit::InsertSprite {
                sheet,
                index,
                sprite,
            } => insert_or_remove_sprite(project, *sheet, *index, sprite, forward),
            Edit::RemoveSprite {
                sheet,
                index,
                sprite,
            } => insert_or_remove_sprite(project, *sheet, *index, sprite, !forward),
            Edit::InsertSheet { index, sheet } => {
                insert_or_remove_sheet(project, *index, sheet, forward)
            }
            Edit::RemoveSheet { index, sheet } => {
                insert_or_remove_sheet(project, *index, sheet, !forward)
            }
            Edit::Project { before, after } => {
                *project = if forward { after } else { before }.as_ref().clone();
                Ok(())
            }
            Edit::Batch { edits, .. } => {
                let ordered: Vec<&Edit> = if forward {
                    edits.iter().collect()
                } else {
                    edits.iter().rev().collect()
                };
                for (done, e) in ordered.iter().enumerate() {
                    if let Err(err) = e.apply(project, forward) {
                        // Atomicité : on défait uniquement les éditions déjà
                        // appliquées, en ordre inverse.
                        for prev in ordered[..done].iter().rev() {
                            prev.apply(project, !forward)?;
                        }
                        return Err(err);
                    }
                }
                Ok(())
            }
        }
    }
}

fn insert_or_remove_frame(
    project: &mut Project,
    anim: AnimRef,
    index: usize,
    frame: &Frame,
    insert: bool,
) -> Result<(), CoreError> {
    let a = project.animation_mut(anim)?;
    if insert {
        if index > a.frames.len() {
            return Err(CoreError::BadReference(tr!("insertion frame {index}")));
        }
        a.frames.insert(index, frame.clone());
    } else {
        if index >= a.frames.len() {
            return Err(CoreError::BadReference(tr!("frame {index}")));
        }
        if a.frames.len() == 1 {
            return Err(CoreError::WouldBeEmpty(ts!(
                "une animation garde au moins une frame"
            )));
        }
        a.frames.remove(index);
    }
    Ok(())
}

fn insert_or_remove_sprite(
    project: &mut Project,
    sheet: usize,
    index: usize,
    sprite: &Sprite,
    insert: bool,
) -> Result<(), CoreError> {
    let sh = project
        .sheets
        .get_mut(sheet)
        .ok_or_else(|| CoreError::BadReference(tr!("planche {sheet}")))?;
    if insert {
        if index > sh.sprites.len() {
            return Err(CoreError::BadReference(tr!("insertion sprite {index}")));
        }
        sh.sprites.insert(index, sprite.clone());
    } else {
        if index >= sh.sprites.len() {
            return Err(CoreError::BadReference(tr!("sprite {index}")));
        }
        sh.sprites.remove(index);
    }
    Ok(())
}

fn insert_or_remove_sheet(
    project: &mut Project,
    index: usize,
    sheet: &Sheet,
    insert: bool,
) -> Result<(), CoreError> {
    if insert {
        if index > project.sheets.len() {
            return Err(CoreError::BadReference(tr!("insertion planche {index}")));
        }
        project.sheets.insert(index, sheet.clone());
    } else {
        if index >= project.sheets.len() {
            return Err(CoreError::BadReference(tr!("planche {index}")));
        }
        if project.sheets.len() == 1 {
            return Err(CoreError::WouldBeEmpty(ts!(
                "un projet garde au moins une planche"
            )));
        }
        project.sheets.remove(index);
    }
    Ok(())
}

/// Pile d'annulation/rétablissement bornée.
#[derive(Debug, Clone)]
pub struct History {
    undo: VecDeque<(u64, Edit)>,
    redo: Vec<(u64, Edit)>,
    capacity: usize,
    next_id: u64,
    saved_state: u64,
    /// Identifiant de l'état atteint quand toutes les éditions conservées
    /// sont annulées : 0 au départ, puis l'id de la dernière édition sortie
    /// de l'historique par dépassement de capacité.
    base_state: u64,
}

impl Default for History {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

impl History {
    /// Capacité minimale garantie (exigence du cahier : au moins 32 pas).
    pub const MIN_CAPACITY: usize = 32;
    /// Capacité par défaut.
    pub const DEFAULT_CAPACITY: usize = 256;

    /// Crée un historique ; la capacité est relevée à
    /// [`History::MIN_CAPACITY`] si nécessaire.
    pub fn new(capacity: usize) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            capacity: capacity.max(Self::MIN_CAPACITY),
            next_id: 1,
            saved_state: 0,
            base_state: 0,
        }
    }

    /// Applique `edit` au projet puis l'enregistre.
    ///
    /// # Erreurs
    /// Erreur d'application ; le projet n'est alors pas modifié (les
    /// [`Edit::Batch`] sont atomiques).
    pub fn execute(&mut self, project: &mut Project, edit: Edit) -> Result<(), CoreError> {
        edit.apply(project, true)?;
        self.record(edit);
        Ok(())
    }

    /// Enregistre une édition **déjà appliquée** au projet (ex. trait de
    /// pinceau dessiné en direct). Vide la pile de rétablissement.
    pub fn record(&mut self, edit: Edit) {
        let id = self.next_id;
        self.next_id += 1;
        self.undo.push_back((id, edit));
        if self.undo.len() > self.capacity
            && let Some((dropped, _)) = self.undo.pop_front()
        {
            self.base_state = dropped;
        }
        self.redo.clear();
    }

    /// Annule la dernière édition. Retourne son libellé, `None` si rien à
    /// annuler.
    ///
    /// # Erreurs
    /// Incohérence entre l'historique et le projet.
    pub fn undo(&mut self, project: &mut Project) -> Result<Option<String>, CoreError> {
        let Some((id, edit)) = self.undo.pop_back() else {
            return Ok(None);
        };
        edit.apply(project, false)?;
        let label = edit.label();
        self.redo.push((id, edit));
        Ok(Some(label))
    }

    /// Rétablit la dernière édition annulée.
    ///
    /// # Erreurs
    /// Incohérence entre l'historique et le projet.
    pub fn redo(&mut self, project: &mut Project) -> Result<Option<String>, CoreError> {
        let Some((id, edit)) = self.redo.pop() else {
            return Ok(None);
        };
        edit.apply(project, true)?;
        let label = edit.label();
        self.undo.push_back((id, edit));
        Ok(Some(label))
    }

    /// Nombre d'étapes annulables.
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// Nombre d'étapes rétablissables.
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// Capacité effective.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Marque l'état courant comme sauvegardé.
    pub fn mark_saved(&mut self) {
        self.saved_state = self.current_state();
    }

    /// Vrai si le projet a changé depuis la dernière sauvegarde.
    pub fn is_dirty(&self) -> bool {
        self.saved_state != self.current_state()
    }

    /// Vide l'historique (nouveau projet chargé).
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.saved_state = 0;
        self.base_state = 0;
    }

    fn current_state(&self) -> u64 {
        self.undo.back().map_or(self.base_state, |(id, _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Ink, Transparency};
    use crate::geom::{Point, Size};

    fn project() -> Project {
        Project::new(
            "t",
            "m",
            "x",
            Palette::new("p", vec![HwColor(0), HwColor(1), HwColor(2)]),
            Size::new(8, 8),
            0,
        )
        .unwrap()
    }

    fn fr() -> FrameRef {
        SpriteRef::new(0, 0).anim(0).frame(0)
    }

    fn draw(p: &mut Project, h: &mut History, x: i32, v: u32) {
        let before = p.frame(fr()).unwrap().clone();
        let f = p.frame_mut(fr()).unwrap();
        f.paint(
            Point::new(x % 8, x / 8 % 8),
            Ink::Color(v),
            Transparency::None,
        );
        let after = f.clone();
        if let Some(delta) = FrameDelta::between(&before, &after) {
            h.record(Edit::Frame { at: fr(), delta });
        }
    }

    #[test]
    fn undo_redo_at_least_32_mixed_steps() {
        let mut p = project();
        let original = p.clone();
        let mut h = History::new(8); // relevé à 32
        assert_eq!(h.capacity(), 32);
        let mut states = vec![p.clone()];
        for i in 0..32 {
            match i % 4 {
                0 | 1 => draw(&mut p, &mut h, i, 1 + (i as u32 % 2)),
                2 => {
                    let before = p.palettes[0].entries[1];
                    let edit = Edit::PaletteEntry {
                        palette: 0,
                        index: 1,
                        before,
                        after: HwColor(10 + i as u32),
                    };
                    h.execute(&mut p, edit).unwrap()
                }
                _ => {
                    let f = p.frame(fr()).unwrap().clone();
                    h.execute(
                        &mut p,
                        Edit::InsertFrame {
                            anim: fr().anim,
                            index: 1,
                            frame: Box::new(f),
                        },
                    )
                    .unwrap()
                }
            }
            states.push(p.clone());
        }
        assert_eq!(h.undo_len(), 32);
        for expected in states.iter().rev().skip(1) {
            h.undo(&mut p).unwrap().unwrap();
            assert_eq!(&p, expected);
        }
        assert_eq!(p, original);
        assert!(h.undo(&mut p).unwrap().is_none());
        for expected in states.iter().skip(1) {
            h.redo(&mut p).unwrap().unwrap();
            assert_eq!(&p, expected);
        }
    }

    #[test]
    fn scratch_palette_edit_is_one_undo_step_and_leaves_entries_alone() {
        let mut p = project();
        let mut h = History::default();
        let entries = p.palettes[0].entries.clone();
        let colors = vec![Rgba8::rgb(1, 2, 3), Rgba8::rgb(4, 5, 6)];
        h.execute(
            &mut p,
            Edit::ScratchPalette {
                palette: 0,
                before: Vec::new(),
                after: colors.clone(),
            },
        )
        .unwrap();
        assert_eq!(p.palettes[0].scratch, colors);
        assert_eq!(p.palettes[0].entries, entries);
        assert!(h.is_dirty(), "la palette temporaire est enregistrée");
        assert_eq!(
            Edit::ScratchPalette {
                palette: 0,
                before: Vec::new(),
                after: Vec::new()
            }
            .label(),
            t("palette temporaire")
        );
        h.undo(&mut p).unwrap();
        assert!(p.palettes[0].scratch.is_empty());
        h.redo(&mut p).unwrap();
        assert_eq!(p.palettes[0].scratch, colors);
        // Au-delà de 256 cases ou palette absente : refus, projet intact.
        let too_many = Edit::ScratchPalette {
            palette: 0,
            before: colors.clone(),
            after: vec![Rgba8::BLACK; SCRATCH_MAX + 1],
        };
        assert!(h.execute(&mut p, too_many).is_err());
        let missing = Edit::ScratchPalette {
            palette: 3,
            before: Vec::new(),
            after: Vec::new(),
        };
        assert!(h.execute(&mut p, missing).is_err());
        assert_eq!(p.palettes[0].scratch, colors);
    }

    #[test]
    fn capacity_drops_oldest() {
        let mut p = project();
        let mut h = History::new(32);
        for i in 0..40 {
            draw(&mut p, &mut h, i, 1 + (i as u32 % 2));
        }
        assert_eq!(h.undo_len(), 32);
    }

    #[test]
    fn new_edit_clears_redo_and_dirty_tracking() {
        let mut p = project();
        let mut h = History::default();
        assert!(!h.is_dirty());
        draw(&mut p, &mut h, 0, 1);
        assert!(h.is_dirty());
        h.mark_saved();
        assert!(!h.is_dirty());
        h.undo(&mut p).unwrap();
        assert!(h.is_dirty());
        h.redo(&mut p).unwrap();
        assert!(!h.is_dirty());
        h.undo(&mut p).unwrap();
        draw(&mut p, &mut h, 3, 2);
        assert_eq!(h.redo_len(), 0);
    }

    #[test]
    fn dirty_after_capacity_overflow_and_full_undo() {
        let mut p = project();
        let mut h = History::new(32);
        for i in 0..40 {
            draw(&mut p, &mut h, i, 1 + (i as u32 % 2));
        }
        while h.undo(&mut p).unwrap().is_some() {}
        // Les 8 premières éditions sont perdues : le projet diffère encore
        // de l'état enregistré (initial).
        assert!(h.is_dirty());
        h.mark_saved();
        assert!(!h.is_dirty());
    }

    #[test]
    fn cannot_remove_last_frame() {
        let mut p = project();
        let mut h = History::default();
        let f = p.frame(fr()).unwrap().clone();
        let r = h.execute(
            &mut p,
            Edit::RemoveFrame {
                anim: fr().anim,
                index: 0,
                frame: Box::new(f),
            },
        );
        assert!(r.is_err());
        assert_eq!(h.undo_len(), 0);
    }

    #[test]
    fn delta_full_when_mask_appears() {
        let a = Frame::new(Size::new(4, 4), 0).unwrap();
        let mut b = a.clone();
        b.paint(Point::new(0, 0), Ink::Erase, Transparency::Mask);
        assert!(matches!(
            FrameDelta::between(&a, &b),
            Some(FrameDelta::Full { .. })
        ));
        assert!(FrameDelta::between(&a, &a).is_none());
    }
}
