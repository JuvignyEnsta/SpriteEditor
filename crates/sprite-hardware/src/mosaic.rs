//! Caractères **semi-graphiques en mosaïque** : cellule de caractère
//! découpée en blocs, chaque bloc entièrement allumé (encre) ou éteint
//! (papier).
//!
//! Une [`MosaicLayout`] décrit le découpage d'une cellule en colonnes et en
//! rangées de blocs, de tailles éventuellement **inégales** : sur le Mattel
//! Aquarius ([`crate::profiles::aquarius`]), la cellule de 8×8 points a
//! 2 colonnes de 4 points et 3 rangées de 3, 2 et 3 lignes (glyphes `$A0`
//! à `$BF` et `$E0` à `$FF` de la ROM de caractères `aq2.u5`, relevés le
//! 2026-12-14 ; section `[aquarius]` de `docs/hardware/verification.md`).
//! Les blocs n'ayant pas tous la même hauteur, le sprite est dessiné en
//! points de l'écran et la règle [`crate::model::Constraint::Mosaic`]
//! vérifie que chaque bloc est **uni**.
//!
//! La règle ne dépend que du découpage : elle ne reproduit aucun octet de
//! ROM. Le code du caractère correspondant à un motif de blocs est propre à
//! chaque machine (voir [`crate::profiles::aquarius::mosaic_code`]).

use sprite_core::{Frame, Point, Px, Rect, Size, Transparency};

/// Découpage d'une cellule en blocs de mosaïque.
///
/// Invariants : la somme de `columns` vaut `cell.width`, celle de `rows`
/// vaut `cell.height`, et `columns.len() × rows.len()` ≤ 8 (un motif tient
/// dans un octet, voir [`MosaicLayout::pattern`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MosaicLayout {
    /// Taille de la cellule de caractère (points).
    pub cell: Size,
    /// Largeurs des colonnes de blocs, de gauche à droite (points).
    pub columns: &'static [u32],
    /// Hauteurs des rangées de blocs, de haut en bas (lignes).
    pub rows: &'static [u32],
}

impl MosaicLayout {
    /// Nombre de blocs d'une cellule.
    pub const fn blocks(&self) -> usize {
        self.columns.len() * self.rows.len()
    }

    /// Vrai si les invariants du découpage sont tenus.
    pub fn is_consistent(&self) -> bool {
        self.columns.iter().sum::<u32>() == self.cell.width
            && self.rows.iter().sum::<u32>() == self.cell.height
            && self.blocks() <= 8
            && !self.columns.is_empty()
            && !self.rows.is_empty()
    }

    /// Rectangles des blocs d'une cellule dont le coin supérieur gauche est
    /// `origin`, **rangée par rangée** (bloc `k` = rangée `k / colonnes`,
    /// colonne `k mod colonnes`).
    ///
    /// ```
    /// use sprite_core::{Point, Rect};
    /// use sprite_hardware::profiles::aquarius::MOSAIC;
    /// let b = MOSAIC.block_rects(Point::new(8, 0));
    /// assert_eq!(b.len(), 6);
    /// assert_eq!(b[3], Rect::new(12, 3, 4, 2)); // rangée du milieu, à droite
    /// assert_eq!(b[5], Rect::new(12, 5, 4, 3));
    /// ```
    pub fn block_rects(&self, origin: Point) -> Vec<Rect> {
        let mut out = Vec::with_capacity(self.blocks());
        let mut y = origin.y;
        for &h in self.rows {
            let mut x = origin.x;
            for &w in self.columns {
                out.push(Rect::new(x, y, w, h));
                x += w as i32;
            }
            y += h as i32;
        }
        out
    }

    /// Valeurs des blocs de la cellule `origin` de `frame` (une par bloc,
    /// dans l'ordre de [`MosaicLayout::block_rects`]) si chaque bloc est
    /// **uni** au sens de `same` (comparaison de deux valeurs de pixel, ex.
    /// même code matériel) ; sinon le nombre de blocs non unis.
    ///
    /// Les pixels transparents ne sont pas examinés : un bloc dont les pixels
    /// opaques sont unis est accepté (le masque par cellule est une autre
    /// règle, [`crate::model::Constraint::UniformBlockMask`]). Un bloc sans
    /// pixel opaque donne `None`.
    pub fn cell_values(
        &self,
        frame: &Frame,
        origin: Point,
        transparency: Transparency,
        same: impl Fn(Px, Px) -> bool,
    ) -> Result<Vec<Option<Px>>, u32> {
        let mut values = Vec::with_capacity(self.blocks());
        let mut broken = 0;
        for rect in self.block_rects(origin) {
            let rect = rect.intersect(frame.size().rect()).unwrap_or_default();
            let mut first: Option<Px> = None;
            let mut uniform = true;
            for p in rect.points() {
                if !frame.is_opaque(p, transparency) {
                    continue;
                }
                let Some(v) = frame.pixels.get(p) else {
                    continue;
                };
                match first {
                    None => first = Some(v),
                    Some(f) if !same(f, v) => uniform = false,
                    Some(_) => {}
                }
            }
            if !uniform {
                broken += 1;
            }
            values.push(first);
        }
        if broken > 0 { Err(broken) } else { Ok(values) }
    }

    /// Motif d'une cellule : bit `k` à 1 si le bloc `k` (ordre de
    /// [`MosaicLayout::block_rects`]) est allumé, d'après `lit(k)`.
    pub fn pattern(&self, lit: impl Fn(usize) -> bool) -> u8 {
        (0..self.blocks())
            .filter(|&k| lit(k))
            .fold(0u8, |acc, k| acc | (1 << k))
    }
}

/// Nombre de blocs non unis de la cellule `origin` (0 si la cellule est
/// conforme) ; la comparaison des pixels est faite par `same`.
pub fn broken_blocks(
    layout: MosaicLayout,
    frame: &Frame,
    origin: Point,
    transparency: Transparency,
    same: impl Fn(Px, Px) -> bool,
) -> u32 {
    layout
        .cell_values(frame, origin, transparency, same)
        .err()
        .unwrap_or(0)
}

/// Couleur retenue pour un bloc non uni par la réparation assistée : la
/// valeur la plus fréquente parmi ses pixels opaques (égalité : la plus
/// petite valeur), `None` si le bloc n'a aucun pixel opaque.
pub fn majority(frame: &Frame, rect: Rect, transparency: Transparency) -> Option<Px> {
    let mut counts: std::collections::BTreeMap<Px, usize> = std::collections::BTreeMap::new();
    for p in rect
        .intersect(frame.size().rect())
        .unwrap_or_default()
        .points()
    {
        if frame.is_opaque(p, transparency)
            && let Some(v) = frame.pixels.get(p)
        {
            *counts.entry(v).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(v, n)| (n, std::cmp::Reverse(v)))
        .map(|(v, _)| v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::aquarius::MOSAIC;
    use sprite_core::Ink;

    #[test]
    fn aquarius_layout_is_consistent() {
        assert!(MOSAIC.is_consistent());
        assert_eq!(MOSAIC.blocks(), 6);
        let rects = MOSAIC.block_rects(Point::new(0, 0));
        let area: u32 = rects.iter().map(|r| r.width * r.height).sum();
        assert_eq!(area, 64);
        assert_eq!(rects[0], Rect::new(0, 0, 4, 3));
        assert_eq!(rects[2], Rect::new(0, 3, 4, 2));
        assert_eq!(rects[4], Rect::new(0, 5, 4, 3));
    }

    #[test]
    fn uniform_blocks_are_detected_and_majority_is_stable() {
        let mut f = Frame::new(Size::new(8, 8), 1).unwrap();
        // Bloc 3 (rangée du milieu, à droite) allumé.
        for p in Rect::new(4, 3, 4, 2).points() {
            f.paint(p, Ink::Color(2), Transparency::Mask);
        }
        let same = |a: Px, b: Px| a == b;
        let v = MOSAIC
            .cell_values(&f, Point::new(0, 0), Transparency::Mask, same)
            .unwrap();
        assert_eq!(
            v,
            vec![Some(1), Some(1), Some(1), Some(2), Some(1), Some(1)]
        );
        assert_eq!(MOSAIC.pattern(|k| v[k] == Some(2)), 0b1000);
        // Un point de travers dans le bloc 0 : un bloc non uni.
        f.paint(Point::new(1, 1), Ink::Color(2), Transparency::Mask);
        assert_eq!(
            broken_blocks(MOSAIC, &f, Point::new(0, 0), Transparency::Mask, same),
            1
        );
        assert_eq!(
            majority(&f, Rect::new(0, 0, 4, 3), Transparency::Mask),
            Some(1)
        );
        // Égalité : la plus petite valeur.
        let mut g = Frame::new(Size::new(2, 1), 3).unwrap();
        g.paint(Point::new(1, 0), Ink::Color(2), Transparency::Mask);
        assert_eq!(
            majority(&g, Rect::new(0, 0, 2, 1), Transparency::Mask),
            Some(2)
        );
    }
}
