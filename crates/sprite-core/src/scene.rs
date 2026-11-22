//! Scènes : compositions de sprites placés.
//!
//! Une [`Scene`] place des frames de sprites à des coordonnées de l'écran
//! cible. Elle sert à deux choses :
//!
//! - vérifier les limites **en contexte** (nombre de sprites matériels,
//!   sprites par ligne de balayage, color clash entre sprites voisins) ;
//! - construire des **sprites composites** (plusieurs sprites matériels
//!   superposés ou juxtaposés avec un positionnement relatif).
//!
//! Les placements référencent les sprites par leur **identifiant stable**
//! ([`crate::Sprite::id`]) : ajouter ou supprimer un sprite ne décale pas les
//! références. Ordre des placements = priorité d'affichage : le placement 0
//! est **devant** (comme le sprite matériel 0 des VDP et du VIC-II).

use crate::geom::{Point, Size};
use serde::{Deserialize, Serialize};

/// Frame d'un sprite placée dans une scène.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// Identifiant stable du sprite.
    pub sprite: u64,
    /// Index de l'animation.
    #[serde(default)]
    pub anim: usize,
    /// Index de la frame.
    #[serde(default)]
    pub frame: usize,
    /// Position du coin supérieur gauche du sprite dans la scène (pixels
    /// logiques).
    pub at: Point,
    /// Combinaison par OU avec les sprites plus prioritaires (bit CC des
    /// sprites MSX2) : là où ce sprite recouvre un sprite plus prioritaire,
    /// les index de couleur sont combinés par OU ; le sprite n'est affiché
    /// que sur les lignes où un sprite plus prioritaire non combiné est
    /// présent. Ignoré par les machines sans cette capacité.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub combine: bool,
}

/// Composition de sprites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene {
    /// Nom.
    pub name: String,
    /// Taille de la scène (en général l'écran du mode cible).
    pub size: Size,
    /// Placements, du plus prioritaire (devant) au moins prioritaire.
    pub placements: Vec<Placement>,
}

impl Scene {
    /// Scène vide.
    pub fn new(name: impl Into<String>, size: Size) -> Self {
        Self {
            name: name.into(),
            size,
            placements: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Palette, Project, Sprite};

    #[test]
    fn ids_are_stable_and_unique() {
        let mut p =
            Project::new("t", "m", "x", Palette::new("p", vec![]), Size::new(8, 8), 0).unwrap();
        assert_eq!(p.sheets[0].sprites[0].id, 1);
        p.sheets[0]
            .sprites
            .push(Sprite::new("b", Size::new(8, 8), 0).unwrap());
        let mut dup = p.sheets[0].sprites[0].clone();
        dup.name = "copie".into();
        p.sheets[0].sprites.push(dup);
        p.assign_ids();
        let ids: Vec<u64> = p.sprites().map(|(_, s)| s.id).collect();
        assert_eq!(ids, vec![1, 2, 3]);
        assert_eq!(
            p.sprite_by_id(3).map(|(_, s)| s.name.as_str()),
            Some("copie")
        );
        // Supprimer un sprite ne change pas les identifiants des autres.
        p.sheets[0].sprites.remove(0);
        assert_eq!(p.sprite_by_id(2).map(|(r, _)| r.sprite), Some(0));
        assert_eq!(p.next_sprite_id(), 4);
    }

    #[test]
    fn scene_serde_roundtrip() {
        let mut s = Scene::new("niveau", Size::new(256, 192));
        s.placements.push(Placement {
            sprite: 2,
            anim: 0,
            frame: 1,
            at: Point::new(-3, 40),
            combine: false,
        });
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Scene>(&json).unwrap(), s);
    }
}
