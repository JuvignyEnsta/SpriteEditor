//! Palette logique.
//!
//! Une [`Palette`] est la **palette logique** partagée par un ou plusieurs
//! sprites : une liste ordonnée de [`HwColor`] (codes de la palette physique
//! de la machine). L'index d'une entrée est la valeur stockée dans les pixels
//! des modes indexés. Le nombre maximal d'entrées, le caractère fixe ou
//! modifiable de la palette et le rôle de chaque entrée (partagée, propre au
//! sprite, transparente) sont des règles du profil matériel, pas du noyau.
//!
//! ## Palette temporaire
//!
//! Chaque palette porte aussi une **palette temporaire** ([`Palette::scratch`]) :
//! un nuancier de 0 à [`SCRATCH_MAX`] couleurs d'affichage où l'auteur range
//! des couleurs à reprendre dans les modes en couleur directe (PC, HAM de
//! l'Amiga…). Elle n'est **jamais** lue par le rendu, la validation ni les
//! exports : les pixels des modes directs portent leur couleur, pas un
//! index dans ce nuancier. Elle est enregistrée dans le fichier de projet
//! (format 3) pour que l'auteur la retrouve ; l'éditeur y range des couleurs
//! déjà arrondies à la profondeur du mode.

use crate::color::{HwColor, Rgba8};
use serde::{Deserialize, Serialize};

/// Nombre maximal de cases d'une palette temporaire.
pub const SCRATCH_MAX: usize = 256;

/// Palette logique nommée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    /// Nom affiché.
    pub name: String,
    /// Entrées : index logique → code de couleur matériel.
    pub entries: Vec<HwColor>,
    /// Palette temporaire (au plus [`SCRATCH_MAX`] couleurs d'affichage),
    /// sans effet sur les pixels ni sur les exports ; voir la documentation
    /// du module. Absente des fichiers de format 1 et 2 (vide).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scratch: Vec<Rgba8>,
}

impl Palette {
    /// Crée une palette (palette temporaire vide).
    pub fn new(name: impl Into<String>, entries: Vec<HwColor>) -> Self {
        Self {
            name: name.into(),
            entries,
            scratch: Vec::new(),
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
