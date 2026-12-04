//! Couches matérielles d'un sprite composé.
//!
//! Un **sprite composé** est dessiné comme une seule image (une frame par
//! image d'animation), dans une palette logique étendue où **chaque index
//! désigne une couche**. La pile de couches ([`LayerStack`]) dit quelles
//! couches existent et dans quel ordre de priorité ; la décomposition de
//! l'image en sprites matériels est une fonction déterministe du crate
//! `sprite-hardware` (`compose::decompose`), appelée par la validation,
//! l'aperçu matériel et les exports. C'est l'« option C » de
//! `docs/requirements/proposition-composition-sprites.md` (ADR-055).
//!
//! Le noyau ne fait que **stocker** la pile : les règles (nombre de couches,
//! types admis, sens de chaque index) sont celles du mode cible et sont
//! vérifiées par `sprite-hardware`. Les invariants structurels vérifiés ici
//! ([`LayerStack::check`]) sont indépendants de la machine : au moins une
//! couche, au plus [`MAX_LAYERS`], pas deux couches qui revendiquent le même
//! index.
//!
//! Techniques couvertes : Commodore 64 (couche multicolore et couches haute
//! résolution, ADR-055) et TMS9918A du MSX1 et du TI-99/4A (plans
//! monochromes superposés, ADR-056).
//!
//! La visibilité d'une couche dans l'éditeur n'est **pas** stockée ici : c'est
//! un réglage d'affichage de l'application, qui ne modifie jamais les
//! données (même principe que la table lumineuse).

use crate::error::CoreError;
use crate::frame::Px;
use serde::{Deserialize, Serialize};
use sprite_i18n::tr;

/// Nombre maximal de couches d'une pile (borne de sûreté, indépendante de la
/// machine) : 32, le nombre de plans de sprites du TMS9918A (MSX1,
/// TI-99/4A) ; le C64 en admet 8 au plus.
pub const MAX_LAYERS: usize = 32;

/// Nature d'une couche, propre à une technique de composition.
///
/// Chaque variante fixe les **index de la palette logique** qui
/// appartiennent à la couche ([`LayerKind::indices`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerKind {
    /// Commodore 64 : sprite multicolore (pixels doubles en largeur). Index
    /// 1 (`$D025`, partagé), 2 (`$D027+n`, propre au sprite) et 3 (`$D026`,
    /// partagé).
    C64Multicolor,
    /// Commodore 64 : sprite haute résolution numéro `slot` (1 à 7) de la
    /// pile ; un seul index, `3 + slot`, de couleur `$D027+n` propre.
    C64Hires {
        /// Rang de la couche haute résolution (1 à 7). Il fixe l'index de
        /// palette de la couche, **pas** sa priorité : réordonner la pile ne
        /// change donc jamais le sens des pixels.
        slot: u8,
    },
    /// TMS9918A (MSX1, TI-99/4A) : plan de sprite monochrome de rang `slot`
    /// (1 à 32) ; un seul index, `slot`, dont la couleur est celle de
    /// l'octet 3 de la table d'attributs du plan (propre au sprite, code 0
    /// transparent).
    TmsPlane {
        /// Rang du plan (1 à 32). Il fixe l'index de palette du plan
        /// (`slot`), **pas** sa priorité : réordonner la pile ne change donc
        /// jamais le sens des pixels.
        slot: u8,
    },
}

impl LayerKind {
    /// Premier index de palette d'une couche haute résolution C64 : la
    /// couche de rang `slot` a l'index `C64_HIRES_BASE + slot`.
    pub const C64_HIRES_BASE: Px = 3;

    /// Index de palette logique qui appartiennent à la couche.
    ///
    /// ```
    /// use sprite_core::layers::LayerKind;
    /// assert_eq!(LayerKind::C64Multicolor.indices(), vec![1, 2, 3]);
    /// assert_eq!(LayerKind::C64Hires { slot: 2 }.indices(), vec![5]);
    /// assert_eq!(LayerKind::TmsPlane { slot: 3 }.indices(), vec![3]);
    /// ```
    pub fn indices(self) -> Vec<Px> {
        match self {
            LayerKind::C64Multicolor => vec![1, 2, 3],
            LayerKind::C64Hires { slot } => vec![Self::C64_HIRES_BASE + Px::from(slot)],
            LayerKind::TmsPlane { slot } => vec![Px::from(slot)],
        }
    }

    /// Vrai si l'index `px` appartient à la couche.
    pub fn owns(self, px: Px) -> bool {
        match self {
            LayerKind::C64Multicolor => (1..=3).contains(&px),
            LayerKind::C64Hires { slot } => px == Self::C64_HIRES_BASE + Px::from(slot),
            LayerKind::TmsPlane { slot } => px == Px::from(slot),
        }
    }
}

/// Couche d'un sprite composé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    /// Nature (et donc index de palette) de la couche.
    pub kind: LayerKind,
    /// Nom libre affiché dans l'éditeur (vide : nom par défaut).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

impl Layer {
    /// Couche sans nom.
    pub fn new(kind: LayerKind) -> Self {
        Self {
            kind,
            name: String::new(),
        }
    }
}

/// Pile de couches d'un sprite composé, **de l'avant vers l'arrière** : la
/// couche 0 est devant (elle recevra le plus petit numéro de sprite
/// matériel sur les machines où ce numéro donne la priorité, comme le
/// VIC-II).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerStack {
    /// Couches, de l'avant vers l'arrière.
    pub layers: Vec<Layer>,
}

impl LayerStack {
    /// Pile formée des couches données (de l'avant vers l'arrière).
    pub fn new(kinds: impl IntoIterator<Item = LayerKind>) -> Self {
        Self {
            layers: kinds.into_iter().map(Layer::new).collect(),
        }
    }

    /// Nombre de couches.
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    /// Vrai si la pile est vide (état invalide, voir [`Self::check`]).
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Rang (0 = devant) de la couche qui possède l'index `px`, `None` si
    /// aucune couche ne le possède.
    ///
    /// ```
    /// use sprite_core::layers::{LayerKind, LayerStack};
    /// let s = LayerStack::new([LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor]);
    /// assert_eq!(s.layer_of(4), Some(0));
    /// assert_eq!(s.layer_of(2), Some(1));
    /// assert_eq!(s.layer_of(5), None);
    /// ```
    pub fn layer_of(&self, px: Px) -> Option<usize> {
        self.layers.iter().position(|l| l.kind.owns(px))
    }

    /// Vérifie les invariants structurels : au moins une couche, au plus
    /// [`MAX_LAYERS`], et deux couches ne revendiquent jamais le même index.
    ///
    /// # Erreurs
    /// [`CoreError::Invariant`] décrivant le premier problème.
    pub fn check(&self) -> Result<(), CoreError> {
        if self.layers.is_empty() {
            return Err(CoreError::Invariant(tr!("pile de couches vide")));
        }
        if self.layers.len() > MAX_LAYERS {
            return Err(CoreError::Invariant(tr!(
                "{} couches (au plus {MAX_LAYERS})",
                self.layers.len()
            )));
        }
        for (i, a) in self.layers.iter().enumerate() {
            for b in &self.layers[i + 1..] {
                if let Some(px) = a.kind.indices().into_iter().find(|&px| b.kind.owns(px)) {
                    return Err(CoreError::Invariant(tr!(
                        "deux couches revendiquent l'index {px}"
                    )));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices_are_tied_to_the_kind_not_the_rank() {
        let front = LayerStack::new([LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor]);
        let back = LayerStack::new([LayerKind::C64Multicolor, LayerKind::C64Hires { slot: 1 }]);
        assert_eq!(front.layer_of(4), Some(0));
        assert_eq!(back.layer_of(4), Some(1));
        // Index 0 (transparent) n'appartient à aucune couche.
        assert_eq!(front.layer_of(0), None);
    }

    #[test]
    fn check_refuses_empty_and_duplicate_stacks() {
        assert!(LayerStack::new([]).check().is_err());
        let dup = LayerStack::new([
            LayerKind::C64Hires { slot: 2 },
            LayerKind::C64Hires { slot: 2 },
        ]);
        assert!(dup.check().is_err());
        let two_mc = LayerStack::new([LayerKind::C64Multicolor, LayerKind::C64Multicolor]);
        assert!(two_mc.check().is_err());
        let ok = LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
            LayerKind::C64Hires { slot: 2 },
        ]);
        assert!(ok.check().is_ok());
        let many = LayerStack::new((0..33).map(|_| LayerKind::C64Multicolor));
        assert!(many.check().is_err());
        // 32 plans TMS9918A distincts : la limite matérielle, admise.
        let planes = LayerStack::new((1..=32).map(|slot| LayerKind::TmsPlane { slot }));
        assert!(planes.check().is_ok());
        let more = LayerStack::new((1..=33).map(|slot| LayerKind::TmsPlane { slot }));
        assert!(more.check().is_err());
        let dup = LayerStack::new([
            LayerKind::TmsPlane { slot: 1 },
            LayerKind::TmsPlane { slot: 1 },
        ]);
        assert!(dup.check().is_err());
    }

    #[test]
    fn tms_planes_own_their_slot_index() {
        let s = LayerStack::new([
            LayerKind::TmsPlane { slot: 3 },
            LayerKind::TmsPlane { slot: 1 },
        ]);
        assert_eq!(s.layer_of(3), Some(0));
        assert_eq!(s.layer_of(1), Some(1));
        assert_eq!(s.layer_of(2), None);
        assert_eq!(s.layer_of(0), None);
        // Sérialisation : variante ajoutée à la fin, les piles C64 du
        // format 4 se relisent à l'identique.
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#"{"TmsPlane":{"slot":3}}"#), "{json}");
        assert_eq!(serde_json::from_str::<LayerStack>(&json).unwrap(), s);
    }

    #[test]
    fn serde_roundtrip_and_compact_names() {
        let mut s = LayerStack::new([LayerKind::C64Multicolor, LayerKind::C64Hires { slot: 3 }]);
        s.layers[1].name = "contour".into();
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("\"name\":\"\""));
        assert_eq!(serde_json::from_str::<LayerStack>(&json).unwrap(), s);
    }
}
