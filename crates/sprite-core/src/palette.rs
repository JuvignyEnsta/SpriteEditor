//! Palette logique.
//!
//! Une [`Palette`] est la **palette logique** partagée par un ou plusieurs
//! sprites : une liste ordonnée de [`HwColor`] (codes de la palette physique
//! de la machine). L'index d'une entrée est la valeur stockée dans les pixels
//! des modes indexés. Le nombre maximal d'entrées, le caractère fixe ou
//! modifiable de la palette et le rôle de chaque entrée (partagée, propre au
//! sprite, transparente) sont des règles du profil matériel, pas du noyau.

use crate::color::HwColor;
use serde::{Deserialize, Serialize};

/// Palette logique nommée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    /// Nom affiché.
    pub name: String,
    /// Entrées : index logique → code de couleur matériel.
    pub entries: Vec<HwColor>,
}

impl Palette {
    /// Crée une palette.
    pub fn new(name: impl Into<String>, entries: Vec<HwColor>) -> Self {
        Self {
            name: name.into(),
            entries,
        }
    }

    /// Nombre d'entrées.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vrai si la palette est vide.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Code matériel de l'entrée `index`.
    pub fn get(&self, index: usize) -> Option<HwColor> {
        self.entries.get(index).copied()
    }
}
