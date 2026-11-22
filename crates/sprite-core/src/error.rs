//! Erreurs du noyau.
//!
//! Les erreurs distinguent les problèmes d'**invariants** (données
//! incohérentes, référence invalide) des erreurs d'**usage** (paramètre hors
//! limites). Les messages sont rédigés en français car ils peuvent remonter
//! jusqu'à l'utilisateur.

use crate::geom::Size;
use thiserror::Error;

/// Erreur produite par une opération du noyau.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CoreError {
    /// Les dimensions d'un tampon ne correspondent pas à la taille annoncée.
    #[error("dimensions incohérentes : attendu {expected:?}, obtenu {actual} éléments")]
    SizeMismatch {
        /// Taille annoncée.
        expected: Size,
        /// Nombre d'éléments réellement fournis.
        actual: usize,
    },
    /// Une taille nulle a été demandée (largeur ou hauteur égale à 0).
    #[error("taille invalide {0:?} : largeur et hauteur doivent être ≥ 1")]
    EmptySize(Size),
    /// Une taille dépasse la limite de sécurité du noyau.
    #[error("taille {0:?} trop grande (limite {max}×{max})", max = crate::geom::MAX_DIMENSION)]
    TooLarge(Size),
    /// Référence vers une planche/un sprite/une animation/une frame inexistante.
    #[error("référence invalide : {0}")]
    BadReference(String),
    /// Opération qui viderait une collection devant rester non vide.
    #[error("opération refusée : {0}")]
    WouldBeEmpty(&'static str),
    /// Invariant de structure de projet violé.
    #[error("projet incohérent : {0}")]
    Invariant(String),
}
