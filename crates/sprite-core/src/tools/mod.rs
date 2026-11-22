//! Algorithmes d'édition sans état graphique.
//!
//! Les fonctions de tracé ([`shapes`]) retournent des **listes de points**
//! (sans doublon) ; l'application les « tamponne » avec un pinceau
//! ([`brush`]) puis peint chaque point avec [`crate::Frame::paint`]. Ce
//! découplage permet de tester chaque algorithme isolément et d'appliquer les
//! règles matérielles (mode strict/assisté) après coup, sur la frame
//! résultante.

pub mod brush;
pub mod clipboard;
pub mod fill;
pub mod filter;
pub mod shapes;
pub mod spray;
pub mod transform;

use crate::frame::{Frame, Ink, Transparency};
use crate::geom::Point;

/// Peint tous les `points` avec `ink`. Retourne le nombre de pixels
/// effectivement modifiés.
pub fn paint_points(
    frame: &mut Frame,
    points: impl IntoIterator<Item = Point>,
    ink: Ink,
    transparency: Transparency,
) -> usize {
    points
        .into_iter()
        .filter(|&p| frame.paint(p, ink, transparency))
        .count()
}
