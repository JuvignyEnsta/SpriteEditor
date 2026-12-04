//! Erreurs du noyau.
//!
//! Les erreurs distinguent les problèmes d'**invariants** (données
//! incohérentes, référence invalide) des erreurs d'**usage** (paramètre hors
//! limites). Les messages peuvent remonter jusqu'à l'utilisateur : ils sont
//! rédigés en français (langue source) et traduits dans la langue courante
//! par `sprite_i18n::tr!` dans l'implémentation de `Display`.

use crate::geom::Size;
use sprite_i18n::{t, tr};
use std::fmt;

/// Erreur produite par une opération du noyau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// Les dimensions d'un tampon ne correspondent pas à la taille annoncée.
    SizeMismatch {
        /// Taille annoncée.
        expected: Size,
        /// Nombre d'éléments réellement fournis.
        actual: usize,
    },
    /// Une taille nulle a été demandée (largeur ou hauteur égale à 0).
    EmptySize(Size),
    /// Une taille dépasse la limite de sécurité du noyau.
    TooLarge(Size),
    /// Référence vers une planche/un sprite/une animation/une frame inexistante.
    BadReference(String),
    /// Opération qui viderait une collection devant rester non vide.
    WouldBeEmpty(&'static str),
    /// Invariant de structure de projet violé.
    Invariant(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let max = crate::geom::MAX_DIMENSION;
        f.write_str(&match self {
            CoreError::SizeMismatch { expected, actual } => {
                tr!("dimensions incohérentes : attendu {expected:?}, obtenu {actual} éléments")
            }
            CoreError::EmptySize(size) => {
                tr!("taille invalide {size:?} : largeur et hauteur doivent être ≥ 1")
            }
            CoreError::TooLarge(size) => tr!("taille {size:?} trop grande (limite {max}×{max})"),
            CoreError::BadReference(what) => tr!("référence invalide : {what}"),
            // Le motif est un littéral français marqué par `ts!` là où
            // l'erreur est créée : il est traduit ici, à l'affichage.
            CoreError::WouldBeEmpty(why) => tr!("opération refusée : {}", t(why)),
            CoreError::Invariant(what) => tr!("projet incohérent : {what}"),
        })
    }
}

impl std::error::Error for CoreError {}
