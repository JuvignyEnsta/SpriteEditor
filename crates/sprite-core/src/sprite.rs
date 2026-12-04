//! Sprite : objet graphique animé.

use crate::animation::Animation;
use crate::color::HwColor;
use crate::error::CoreError;
use crate::frame::{Frame, Px};
use crate::geom::{Point, Size};
use crate::layers::LayerStack;
use serde::{Deserialize, Serialize};
use sprite_i18n::{t, tr};
use std::collections::BTreeMap;

/// Sprite d'une planche.
///
/// Invariants (vérifiés par [`Sprite::check`]) : taille valide, au moins une
/// animation, chaque animation a au moins une frame, chaque frame a la taille
/// du sprite.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sprite {
    /// Identifiant stable dans le projet (référencé par les scènes). `0` =
    /// pas encore attribué ; voir [`crate::Project::assign_ids`].
    #[serde(default)]
    pub id: u64,
    /// Nom unique dans la planche (recommandé).
    pub name: String,
    /// Taille en pixels logiques.
    pub size: Size,
    /// Point d'ancrage (origine) relatif au coin supérieur gauche.
    #[serde(default)]
    pub origin: Point,
    /// Index de la palette logique du projet utilisée par ce sprite.
    #[serde(default)]
    pub palette: usize,
    /// Couleurs propres au sprite pour les entrées de palette de rôle
    /// « propre au sprite » (ex. registre de couleur individuel `$D027+n` du
    /// C64). Clé : index logique ; valeur : code matériel. Ces valeurs
    /// remplacent l'entrée de la palette partagée lors du rendu.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own_colors: BTreeMap<u32, HwColor>,
    /// Animations (au moins une).
    pub animations: Vec<Animation>,
    /// Couches matérielles d'un **sprite composé** (`None` : sprite simple).
    /// Seuls les modes dotés d'une règle de composition
    /// (`sprite_hardware::model::CompositionRule`) les lisent ; le projet
    /// garde l'image composée, les exports produisent les couches. Absent
    /// des fichiers de format 1 à 3 ; omis quand il vaut `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<LayerStack>,
}

impl Sprite {
    /// Crée un sprite avec une animation « défaut » d'une frame remplie de
    /// `fill`.
    ///
    /// # Erreurs
    /// Taille invalide.
    pub fn new(name: impl Into<String>, size: Size, fill: Px) -> Result<Self, CoreError> {
        Ok(Self {
            id: 0,
            name: name.into(),
            size,
            origin: Point::default(),
            palette: 0,
            own_colors: BTreeMap::new(),
            animations: vec![Animation::new(t("défaut"), Frame::new(size, fill)?)],
            layers: None,
        })
    }

    /// Vérifie les invariants du sprite (y compris ceux de sa pile de
    /// couches, voir [`LayerStack::check`]).
    ///
    /// # Erreurs
    /// [`CoreError::Invariant`] décrivant le premier problème trouvé.
    pub fn check(&self) -> Result<(), CoreError> {
        if let Some(Err(e)) = self.layers.as_ref().map(LayerStack::check) {
            let what = match e {
                CoreError::Invariant(what) => what,
                other => other.to_string(),
            };
            return Err(CoreError::Invariant(tr!(
                "sprite « {} » : {what}",
                self.name
            )));
        }
        if !self.size.is_valid() {
            return Err(CoreError::Invariant(tr!(
                "sprite « {} » : taille {:?} invalide",
                self.name,
                self.size
            )));
        }
        if self.animations.is_empty() {
            return Err(CoreError::Invariant(tr!(
                "sprite « {} » sans animation",
                self.name
            )));
        }
        for anim in &self.animations {
            if anim.frames.is_empty() {
                return Err(CoreError::Invariant(tr!(
                    "animation « {} » du sprite « {} » sans frame",
                    anim.name,
                    self.name
                )));
            }
            if !(anim.fps.is_finite() && anim.fps > 0.0) {
                return Err(CoreError::Invariant(tr!(
                    "animation « {} » : FPS {} invalide",
                    anim.name,
                    anim.fps
                )));
            }
            for (i, f) in anim.frames.iter().enumerate() {
                f.check()?;
                if f.size() != self.size {
                    return Err(CoreError::Invariant(tr!(
                        "sprite « {} », animation « {} », frame {} : taille {:?} ≠ {:?}",
                        self.name,
                        anim.name,
                        i,
                        f.size(),
                        self.size
                    )));
                }
            }
        }
        Ok(())
    }

    /// Nombre total de frames, toutes animations confondues.
    pub fn frame_count(&self) -> usize {
        self.animations.iter().map(Animation::len).sum()
    }
}
