//! Projet : racine du modèle éditable.
//!
//! Hiérarchie : [`Project`] → [`Sheet`] (planche) → [`crate::Sprite`] →
//! [`crate::Animation`] → [`crate::Frame`]. Le projet référence la machine et
//! le mode cibles par **identifiants stables** (chaînes) définis par le crate
//! `sprite-hardware` ; le noyau ne les interprète pas.
//!
//! Les références ([`SpriteRef`], [`AnimRef`], [`FrameRef`]) sont des
//! chemins d'indices. Elles restent valides tant que l'historique est rejoué
//! dans l'ordre (propriété garantie par [`crate::History`]).

use crate::animation::Animation;
use crate::error::CoreError;
use crate::frame::Frame;
use crate::geom::Size;
use crate::palette::Palette;
use crate::scene::Scene;
use crate::sprite::Sprite;
use serde::{Deserialize, Serialize};
use sprite_i18n::{t, tr};

/// Planche de sprites.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    /// Nom de la planche.
    pub name: String,
    /// Sprites de la planche (peut être vide).
    pub sprites: Vec<Sprite>,
}

/// Référence vers un sprite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct SpriteRef {
    /// Index de planche.
    pub sheet: usize,
    /// Index du sprite dans la planche.
    pub sprite: usize,
}

/// Référence vers une animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct AnimRef {
    /// Sprite propriétaire.
    pub sprite: SpriteRef,
    /// Index de l'animation.
    pub anim: usize,
}

/// Référence vers une frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct FrameRef {
    /// Animation propriétaire.
    pub anim: AnimRef,
    /// Index de la frame.
    pub frame: usize,
}

impl SpriteRef {
    /// Construit une référence.
    pub const fn new(sheet: usize, sprite: usize) -> Self {
        Self { sheet, sprite }
    }
    /// Référence de l'animation `anim` de ce sprite.
    pub const fn anim(self, anim: usize) -> AnimRef {
        AnimRef { sprite: self, anim }
    }
}

impl AnimRef {
    /// Référence de la frame `frame` de cette animation.
    pub const fn frame(self, frame: usize) -> FrameRef {
        FrameRef { anim: self, frame }
    }
}

/// Projet éditable complet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Nom du projet.
    pub name: String,
    /// Identifiant stable de la machine cible (ex. `"zx-spectrum"`).
    pub machine: String,
    /// Identifiant stable du mode cible dans la machine (ex. `"sw-attr8x8"`).
    pub mode: String,
    /// Palettes logiques partagées (au moins une).
    pub palettes: Vec<Palette>,
    /// Planches (au moins une).
    pub sheets: Vec<Sheet>,
    /// Notes libres de l'auteur.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Scènes (compositions de sprites placés), pour vérifier les limites
    /// matérielles en contexte et construire des sprites composites.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
}

impl Project {
    /// Crée un projet avec une planche contenant un sprite de taille `size`
    /// rempli de `fill`, et la palette donnée.
    ///
    /// # Erreurs
    /// Taille invalide.
    ///
    /// ```
    /// use sprite_core::{Project, Palette, Size};
    /// let p = Project::new("démo", "pc-modern", "rgba32", Palette::new("p", vec![]),
    ///                      Size::new(16, 16), 0).unwrap();
    /// assert!(p.check().is_ok());
    /// ```
    pub fn new(
        name: impl Into<String>,
        machine: impl Into<String>,
        mode: impl Into<String>,
        palette: Palette,
        size: Size,
        fill: u32,
    ) -> Result<Self, CoreError> {
        let mut p = Self {
            name: name.into(),
            machine: machine.into(),
            mode: mode.into(),
            palettes: vec![palette],
            sheets: vec![Sheet {
                name: t("Planche 1").into(),
                sprites: vec![Sprite::new("sprite1", size, fill)?],
            }],
            notes: String::new(),
            scenes: Vec::new(),
        };
        p.assign_ids();
        Ok(p)
    }

    /// Prochain identifiant de sprite libre (> tous les identifiants
    /// existants).
    pub fn next_sprite_id(&self) -> u64 {
        self.sprites().map(|(_, s)| s.id).max().unwrap_or(0) + 1
    }

    /// Attribue un identifiant unique aux sprites qui n'en ont pas (`0`) ou
    /// dont l'identifiant est en double (le premier garde le sien).
    pub fn assign_ids(&mut self) {
        let mut seen = std::collections::HashSet::new();
        let mut next = self.next_sprite_id();
        for sheet in &mut self.sheets {
            for s in &mut sheet.sprites {
                if s.id == 0 || !seen.insert(s.id) {
                    s.id = next;
                    seen.insert(next);
                    next += 1;
                }
            }
        }
    }

    /// Recherche un sprite par identifiant stable.
    pub fn sprite_by_id(&self, id: u64) -> Option<(SpriteRef, &Sprite)> {
        self.sprites().find(|(_, s)| s.id == id)
    }

    /// Vérifie tous les invariants structurels (indépendants de la machine).
    ///
    /// # Erreurs
    /// [`CoreError::Invariant`] décrivant le premier problème.
    pub fn check(&self) -> Result<(), CoreError> {
        if self.palettes.is_empty() {
            return Err(CoreError::Invariant(t("aucune palette").into()));
        }
        if self.sheets.is_empty() {
            return Err(CoreError::Invariant(t("aucune planche").into()));
        }
        for palette in &self.palettes {
            if palette.scratch.len() > crate::palette::SCRATCH_MAX {
                return Err(CoreError::Invariant(tr!(
                    "palette « {} » : palette temporaire de {} couleurs (au plus {})",
                    palette.name,
                    palette.scratch.len(),
                    crate::palette::SCRATCH_MAX
                )));
            }
        }
        for sheet in &self.sheets {
            for s in &sheet.sprites {
                s.check()?;
                if s.palette >= self.palettes.len() {
                    return Err(CoreError::Invariant(tr!(
                        "sprite « {} » : palette {} inexistante",
                        s.name,
                        s.palette
                    )));
                }
            }
        }
        Ok(())
    }

    /// Accès à un sprite.
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`].
    pub fn sprite(&self, r: SpriteRef) -> Result<&Sprite, CoreError> {
        self.sheets
            .get(r.sheet)
            .and_then(|s| s.sprites.get(r.sprite))
            .ok_or_else(|| CoreError::BadReference(format!("{r:?}")))
    }

    /// Accès modifiable à un sprite.
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`].
    pub fn sprite_mut(&mut self, r: SpriteRef) -> Result<&mut Sprite, CoreError> {
        self.sheets
            .get_mut(r.sheet)
            .and_then(|s| s.sprites.get_mut(r.sprite))
            .ok_or_else(|| CoreError::BadReference(format!("{r:?}")))
    }

    /// Accès à une animation.
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`].
    pub fn animation(&self, r: AnimRef) -> Result<&Animation, CoreError> {
        self.sprite(r.sprite)?
            .animations
            .get(r.anim)
            .ok_or_else(|| CoreError::BadReference(format!("{r:?}")))
    }

    /// Accès modifiable à une animation.
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`].
    pub fn animation_mut(&mut self, r: AnimRef) -> Result<&mut Animation, CoreError> {
        self.sprite_mut(r.sprite)?
            .animations
            .get_mut(r.anim)
            .ok_or_else(|| CoreError::BadReference(format!("{r:?}")))
    }

    /// Accès à une frame.
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`].
    pub fn frame(&self, r: FrameRef) -> Result<&Frame, CoreError> {
        self.animation(r.anim)?
            .frames
            .get(r.frame)
            .ok_or_else(|| CoreError::BadReference(format!("{r:?}")))
    }

    /// Accès modifiable à une frame.
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`].
    pub fn frame_mut(&mut self, r: FrameRef) -> Result<&mut Frame, CoreError> {
        self.animation_mut(r.anim)?
            .frames
            .get_mut(r.frame)
            .ok_or_else(|| CoreError::BadReference(format!("{r:?}")))
    }

    /// Itère sur toutes les frames avec leur référence.
    pub fn frames(&self) -> impl Iterator<Item = (FrameRef, &Frame)> {
        self.sheets.iter().enumerate().flat_map(|(si, sheet)| {
            sheet.sprites.iter().enumerate().flat_map(move |(pi, sp)| {
                sp.animations.iter().enumerate().flat_map(move |(ai, an)| {
                    an.frames
                        .iter()
                        .enumerate()
                        .map(move |(fi, f)| (SpriteRef::new(si, pi).anim(ai).frame(fi), f))
                })
            })
        })
    }

    /// Itère sur tous les sprites avec leur référence.
    pub fn sprites(&self) -> impl Iterator<Item = (SpriteRef, &Sprite)> {
        self.sheets.iter().enumerate().flat_map(|(si, sheet)| {
            sheet
                .sprites
                .iter()
                .enumerate()
                .map(move |(pi, sp)| (SpriteRef::new(si, pi), sp))
        })
    }

    /// Taille d'un sprite (raccourci).
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`].
    pub fn sprite_size(&self, r: SpriteRef) -> Result<Size, CoreError> {
        Ok(self.sprite(r)?.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> Project {
        Project::new("t", "m", "x", Palette::new("p", vec![]), Size::new(8, 8), 0).unwrap()
    }

    #[test]
    fn access_and_iterate() {
        let p = demo();
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        assert!(p.frame(fr).is_ok());
        assert!(p.frame(SpriteRef::new(0, 1).anim(0).frame(0)).is_err());
        assert_eq!(p.frames().count(), 1);
        assert_eq!(p.sprites().count(), 1);
    }

    #[test]
    fn check_detects_size_mismatch() {
        let mut p = demo();
        p.sheets[0].sprites[0].animations[0]
            .frames
            .push(Frame::new(Size::new(4, 4), 0).unwrap());
        assert!(p.check().is_err());
    }

    #[test]
    fn check_detects_bad_palette_ref() {
        let mut p = demo();
        p.sheets[0].sprites[0].palette = 3;
        assert!(p.check().is_err());
    }
}
