//! Frame : une image d'animation.
//!
//! Une [`Frame`] contient les pixels ([`Px`]) et, si le mode cible le permet,
//! un masque binaire de transparence. Convention du masque : `true` =
//! **pixel opaque** (dessiné), `false` = pixel transparent (le fond reste
//! visible). Cette convention interne est indépendante de la convention des
//! exports natifs (souvent inversée pour les routines AND/OR), qui est
//! documentée dans chaque encodeur.

use crate::color::Rgba8;
use crate::error::CoreError;
use crate::geom::{Point, Size};
use crate::raster::Raster;
use serde::{Deserialize, Serialize};
use sprite_i18n::{t, tr};

/// Valeur de pixel stockée : index de palette logique (mode indexé) ou
/// `0xRRGGBBAA` (mode direct). Voir la documentation du crate.
pub type Px = u32;

/// Représentation de la transparence imposée par le mode cible.
///
/// Fourni par le profil matériel ; le noyau ne choisit jamais lui-même.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Transparency {
    /// Pas de transparence : tous les pixels sont opaques. « Effacer » peint
    /// la valeur `0` (couleur de fond / papier).
    None,
    /// Une valeur de pixel précise est transparente (ex. motif `00` des
    /// sprites matériels C64, couleur 0 des sprites TMS9918).
    Index(Px),
    /// Masque binaire séparé (sprites logiciels avec masque).
    Mask,
    /// Canal alpha 8 bits dans la valeur RGBA (modes directs avec alpha).
    Alpha,
}

/// « Encre » appliquée par un outil de dessin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ink {
    /// Peindre la valeur donnée (pixel rendu opaque si un masque existe).
    Color(Px),
    /// Rendre le pixel transparent selon la [`Transparency`] du mode.
    Erase,
}

/// Image d'une animation. Invariant : si `mask` est présent, il a la même
/// taille que `pixels`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// Pixels ligne par ligne.
    pub pixels: Raster<Px>,
    /// Masque binaire optionnel (`true` = opaque).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<Raster<bool>>,
    /// Durée spécifique de cette frame en millisecondes (sinon `1/fps`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    /// Événements libres associés à la frame (ex. « pas », « tir »),
    /// exportés dans les métadonnées.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<String>,
}

impl Frame {
    /// Nouvelle frame remplie de `fill`, sans masque.
    ///
    /// # Erreurs
    /// Taille invalide.
    pub fn new(size: Size, fill: Px) -> Result<Self, CoreError> {
        Ok(Self {
            pixels: Raster::new(size, fill)?,
            mask: None,
            duration_ms: None,
            events: Vec::new(),
        })
    }

    /// Construit une frame à partir de pixels et d'un masque optionnel.
    ///
    /// # Erreurs
    /// [`CoreError::Invariant`] si le masque n'a pas la taille des pixels.
    pub fn from_parts(pixels: Raster<Px>, mask: Option<Raster<bool>>) -> Result<Self, CoreError> {
        if let Some(m) = &mask
            && m.size() != pixels.size()
        {
            return Err(CoreError::Invariant(tr!(
                "masque {:?} ≠ pixels {:?}",
                m.size(),
                pixels.size()
            )));
        }
        Ok(Self {
            pixels,
            mask,
            duration_ms: None,
            events: Vec::new(),
        })
    }

    /// Taille de la frame.
    pub fn size(&self) -> Size {
        self.pixels.size()
    }

    /// Vérifie l'invariant masque/pixels.
    ///
    /// # Erreurs
    /// [`CoreError::Invariant`] en cas d'incohérence.
    pub fn check(&self) -> Result<(), CoreError> {
        match &self.mask {
            Some(m) if m.size() != self.pixels.size() => Err(CoreError::Invariant(
                t("le masque n'a pas la taille de la frame").into(),
            )),
            _ => Ok(()),
        }
    }

    /// Ajoute un masque entièrement opaque s'il n'existe pas.
    pub fn ensure_mask(&mut self) {
        if self.mask.is_none() {
            self.mask = Some(self.pixels.map(|_| true));
        }
    }

    /// Vrai si le pixel `p` est visible selon `transparency`. Hors limites :
    /// `false`.
    pub fn is_opaque(&self, p: Point, transparency: Transparency) -> bool {
        let Some(v) = self.pixels.get(p) else {
            return false;
        };
        match transparency {
            Transparency::None => true,
            Transparency::Index(t) => v != t,
            Transparency::Mask => self.mask.as_ref().and_then(|m| m.get(p)).unwrap_or(true),
            Transparency::Alpha => Rgba8::from_u32(v).a > 0,
        }
    }

    /// Applique `ink` au point `p` selon le modèle de transparence. Retourne
    /// `true` si la frame a changé. Hors limites : sans effet.
    ///
    /// Avec [`Transparency::Mask`], effacer crée le masque au besoin et
    /// conserve la valeur du pixel sous-jacent (non destructif).
    pub fn paint(&mut self, p: Point, ink: Ink, transparency: Transparency) -> bool {
        if !self.size().contains(p) {
            return false;
        }
        match (ink, transparency) {
            (Ink::Color(v), _) => {
                let old = self.pixels.set(p, v);
                let mask_changed = match self.mask.as_mut() {
                    Some(m) => m.set(p, true) == Some(false),
                    None => false,
                };
                old != Some(v) || mask_changed
            }
            (Ink::Erase, Transparency::None) => self.pixels.set(p, 0) != Some(0),
            (Ink::Erase, Transparency::Index(t)) => self.pixels.set(p, t) != Some(t),
            (Ink::Erase, Transparency::Alpha) => self.pixels.set(p, 0) != Some(0),
            (Ink::Erase, Transparency::Mask) => {
                self.ensure_mask();
                self.mask
                    .as_mut()
                    .is_some_and(|m| m.set(p, false) == Some(true))
            }
        }
    }

    /// Lit l'« encre » présente en `p` (pipette).
    pub fn ink_at(&self, p: Point, transparency: Transparency) -> Option<Ink> {
        let v = self.pixels.get(p)?;
        Some(if self.is_opaque(p, transparency) {
            Ink::Color(v)
        } else {
            Ink::Erase
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f() -> Frame {
        Frame::new(Size::new(4, 4), 1).unwrap()
    }

    #[test]
    fn erase_with_mask_is_non_destructive() {
        let mut fr = f();
        assert!(fr.paint(Point::new(1, 1), Ink::Erase, Transparency::Mask));
        assert!(!fr.is_opaque(Point::new(1, 1), Transparency::Mask));
        assert_eq!(fr.pixels.get(Point::new(1, 1)), Some(1));
        assert!(fr.paint(Point::new(1, 1), Ink::Color(1), Transparency::Mask));
        assert!(fr.is_opaque(Point::new(1, 1), Transparency::Mask));
    }

    #[test]
    fn transparency_index_is_profile_defined() {
        let mut fr = f();
        fr.paint(Point::new(0, 0), Ink::Erase, Transparency::Index(5));
        assert_eq!(fr.pixels.get(Point::new(0, 0)), Some(5));
        assert!(!fr.is_opaque(Point::new(0, 0), Transparency::Index(5)));
        // L'index 0 n'est pas transparent dans ce profil.
        fr.paint(Point::new(1, 0), Ink::Color(0), Transparency::Index(5));
        assert!(fr.is_opaque(Point::new(1, 0), Transparency::Index(5)));
    }

    #[test]
    fn out_of_bounds_paint_is_ignored() {
        let mut fr = f();
        assert!(!fr.paint(Point::new(-1, 0), Ink::Color(3), Transparency::None));
        assert!(!fr.paint(Point::new(1, 1), Ink::Color(1), Transparency::None));
    }

    #[test]
    fn mask_size_mismatch_is_rejected() {
        let px = Raster::new(Size::new(2, 2), 0).unwrap();
        let m = Raster::new(Size::new(3, 2), true).unwrap();
        assert!(Frame::from_parts(px, Some(m)).is_err());
    }
}
