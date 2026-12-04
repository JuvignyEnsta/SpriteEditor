//! Animation : suite ordonnée de frames avec cadence et mode de lecture.

use crate::error::CoreError;
use crate::frame::Frame;
use serde::{Deserialize, Serialize};
use sprite_i18n::tr;

/// Mode de répétition d'une animation (exigence du cahier : cyclique,
/// ping-pong, sans répétition).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LoopMode {
    /// Retour au début après la dernière frame.
    #[default]
    Loop,
    /// Aller-retour `0 1 2 … n-1 n-2 … 1 0 1 …` (extrémités non répétées).
    PingPong,
    /// Une seule lecture, arrêt sur la dernière frame.
    Once,
}

/// Sens de lecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PlayDirection {
    /// De la première à la dernière frame.
    #[default]
    Forward,
    /// De la dernière à la première frame.
    Reverse,
}

/// Animation d'un sprite. Invariant : au moins une frame, toutes de la taille
/// du sprite propriétaire (vérifié par [`crate::Project::check`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    /// Nom (ex. « attente », « marche »).
    pub name: String,
    /// Frames dans l'ordre de lecture.
    pub frames: Vec<Frame>,
    /// Cadence en images par seconde (> 0).
    pub fps: f32,
    /// Mode de répétition.
    #[serde(default)]
    pub loop_mode: LoopMode,
    /// Sens de lecture par défaut (exporté dans les métadonnées).
    #[serde(default)]
    pub direction: PlayDirection,
}

impl Animation {
    /// Cadence par défaut d'une nouvelle animation.
    pub const DEFAULT_FPS: f32 = 8.0;

    /// Crée une animation d'une frame.
    pub fn new(name: impl Into<String>, first: Frame) -> Self {
        Self {
            name: name.into(),
            frames: vec![first],
            fps: Self::DEFAULT_FPS,
            loop_mode: LoopMode::default(),
            direction: PlayDirection::default(),
        }
    }

    /// Nombre de frames.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Toujours faux pour une animation valide (au moins une frame).
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Insère une copie de la frame `source` juste après elle (« créer une
    /// frame en recopiant la précédente »). Retourne l'index de la copie.
    ///
    /// # Erreurs
    /// [`CoreError::BadReference`] si `source` n'existe pas.
    pub fn duplicate_frame(&mut self, source: usize) -> Result<usize, CoreError> {
        let copy = self
            .frames
            .get(source)
            .cloned()
            .ok_or_else(|| CoreError::BadReference(tr!("frame {source}")))?;
        self.frames.insert(source + 1, copy);
        Ok(source + 1)
    }

    /// Déplace la frame `from` à la position `to` (indices après retrait).
    ///
    /// # Erreurs
    /// Indices hors limites.
    pub fn move_frame(&mut self, from: usize, to: usize) -> Result<(), CoreError> {
        if from >= self.frames.len() || to >= self.frames.len() {
            return Err(CoreError::BadReference(tr!("déplacement {from}→{to}")));
        }
        let f = self.frames.remove(from);
        self.frames.insert(to, f);
        Ok(())
    }

    /// Durée d'affichage de la frame `index` en secondes.
    pub fn frame_duration(&self, index: usize) -> f64 {
        match self.frames.get(index).and_then(|f| f.duration_ms) {
            Some(ms) => ms as f64 / 1000.0,
            None => 1.0 / self.fps.max(0.01) as f64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Size;

    #[test]
    fn duplicate_and_move() {
        let mut a = Animation::new("a", Frame::new(Size::new(2, 2), 0).unwrap());
        a.frames[0].events.push("x".into());
        assert_eq!(a.duplicate_frame(0).unwrap(), 1);
        assert_eq!(a.frames[1].events, vec!["x".to_string()]);
        a.frames[1].events.clear();
        a.move_frame(1, 0).unwrap();
        assert!(a.frames[0].events.is_empty());
        assert!(a.move_frame(0, 5).is_err());
        assert!(a.duplicate_frame(9).is_err());
    }
}
