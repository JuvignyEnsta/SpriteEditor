//! Gestion du *color clash* à la manière du matériel (mode « attributs »).
//!
//! Sur un écran à attributs (ZX Spectrum), chaque bloc 8×8 n'a qu'une
//! **encre** et un **papier**, et un bit BRIGHT commun. Dessiner avec une
//! couleur dans un bloc ne crée pas une troisième couleur : la couleur
//! devient l'encre du bloc, et **tous les pixels d'encre du bloc** prennent
//! cette couleur. C'est le comportement des logiciels de dessin de l'époque
//! et celui de la machine.
//!
//! [`resolve_attribute_clash`] applique cette règle à une frame modifiée,
//! par comparaison avec son état d'origine :
//!
//! 1. seuls les blocs dont un pixel a changé sont traités ;
//! 2. le **papier** est la couleur opaque la plus fréquente du bloc *avant*
//!    la modification (égalité : plus petit numéro) ; un bloc entièrement
//!    transparent prend comme papier la couleur la plus fréquente *après* ;
//! 3. l'**encre** est la couleur nouvellement peinte différente du papier
//!    (la plus fréquente) ; si l'on n'a peint qu'avec le papier, l'ancienne
//!    encre est conservée ;
//! 4. BRIGHT suit la couleur peinte (le noir est neutre) et s'applique au
//!    papier et à l'encre ;
//! 5. chaque pixel opaque du bloc devient papier (s'il avait la couleur du
//!    papier) ou encre (sinon). Les pixels transparents ne sont pas touchés.
//!
//! La résolution est **idempotente** : l'appliquer de nouveau au résultat ne
//! le change plus. Le résultat respecte toujours la contrainte
//! [`Constraint::SpectrumAttributes`] (vérifié par un test de propriété).
//! Les couleurs sont comparées par leur numéro 0–7 (le noir normal et le noir
//! brillant sont la même couleur).

use crate::context::ColorContext;
use crate::model::Constraint;
use sprite_core::{Frame, Point, Px, Rect, Size};
use std::collections::BTreeMap;

/// Couleur Spectrum : numéro 0–7 et BRIGHT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Zx {
    color: u8,
    bright: bool,
}

impl Zx {
    fn code(self) -> u32 {
        // Le noir est toujours rendu par le code 0 (même couleur que 8).
        if self.color == 0 {
            0
        } else {
            self.color as u32 + if self.bright { 8 } else { 0 }
        }
    }
}

/// Vrai si le mode est soumis aux attributs Spectrum (seule contrainte gérée
/// par la résolution automatique pour l'instant).
pub fn supports_clash(constraints: &[Constraint]) -> bool {
    constraints.contains(&Constraint::SpectrumAttributes)
}

fn zx_at(ctx: &ColorContext, frame: &Frame, p: Point) -> Option<Zx> {
    if !frame.is_opaque(p, ctx.mode.transparency) {
        return None;
    }
    let v = frame.pixels.get(p)?;
    let code = ctx.codes.get(v as usize)?.0;
    Some(Zx {
        color: (code & 7) as u8,
        bright: code & 8 != 0,
    })
}

/// Index logique de palette correspondant à un code matériel.
fn index_of(ctx: &ColorContext, code: u32) -> Option<Px> {
    ctx.codes
        .iter()
        .position(|c| c.0 == code)
        .or_else(|| {
            (code == 0)
                .then(|| ctx.codes.iter().position(|c| c.0 == 8))
                .flatten()
        })
        .map(|i| i as Px)
}

/// Couleur la plus fréquente (égalité : plus petit numéro), avec la
/// luminosité la plus fréquente pour ce numéro.
fn dominant(counts: &BTreeMap<u8, (usize, usize)>) -> Option<Zx> {
    counts
        .iter()
        .max_by_key(|(c, (n, _))| (*n, std::cmp::Reverse(**c)))
        .map(|(c, (n, bright))| Zx {
            color: *c,
            bright: *bright * 2 > *n,
        })
}

fn count(
    ctx: &ColorContext,
    frame: &Frame,
    block: Rect,
    only: Option<&dyn Fn(Point) -> bool>,
) -> BTreeMap<u8, (usize, usize)> {
    let mut m: BTreeMap<u8, (usize, usize)> = BTreeMap::new();
    for p in block.points() {
        if only.is_some_and(|f| !f(p)) {
            continue;
        }
        if let Some(z) = zx_at(ctx, frame, p) {
            let e = m.entry(z.color).or_default();
            e.0 += 1;
            if z.bright {
                e.1 += 1;
            }
        }
    }
    m
}

/// Applique la règle du color clash aux blocs modifiés entre `before` et
/// `after`. Retourne le nombre de pixels recolorés. Sans effet si le mode
/// n'est pas soumis aux attributs ou si les tailles diffèrent.
pub fn resolve_attribute_clash(ctx: &ColorContext, before: &Frame, after: &mut Frame) -> usize {
    if !supports_clash(ctx.mode.constraints) || before.size() != after.size() {
        return 0;
    }
    let size: Size = after.size();
    let t = ctx.mode.transparency;
    let mut recolored = 0;
    for by in (0..size.height).step_by(8) {
        for bx in (0..size.width).step_by(8) {
            let block = Rect::new(bx as i32, by as i32, 8, 8)
                .intersect(size.rect())
                .unwrap_or_default();
            let changed = |p: Point| {
                before.pixels.get(p) != after.pixels.get(p)
                    || before.is_opaque(p, t) != after.is_opaque(p, t)
            };
            if !block.points().any(changed) {
                continue;
            }
            let old = count(ctx, before, block, None);
            let new = count(ctx, after, block, Some(&changed));
            let Some(paper) = dominant(&old).or_else(|| dominant(&count(ctx, after, block, None)))
            else {
                continue; // bloc entièrement transparent
            };
            let mut new_ink_counts = new.clone();
            new_ink_counts.remove(&paper.color);
            let new_ink = dominant(&new_ink_counts);
            let mut old_ink_counts = old.clone();
            old_ink_counts.remove(&paper.color);
            let ink = new_ink.or_else(|| dominant(&old_ink_counts)).or_else(|| {
                // Aucune encre avant ni peinte : éventuelle couleur
                // secondaire présente après (bloc auparavant transparent).
                let mut all = count(ctx, after, block, None);
                all.remove(&paper.color);
                dominant(&all)
            });
            // BRIGHT : celui de la couleur peinte non noire, sinon celui du
            // bloc d'origine.
            let painted_bright = new
                .iter()
                .filter(|(c, _)| **c != 0)
                .max_by_key(|(c, (n, _))| (*n, std::cmp::Reverse(**c)))
                .map(|(_, (n, b))| *b * 2 > *n);
            let bright = painted_bright
                .or_else(|| ink.filter(|i| i.color != 0).map(|i| i.bright))
                .unwrap_or(paper.bright);
            let paper = Zx { bright, ..paper };
            let ink = ink.map(|i| Zx { bright, ..i });
            let (Some(paper_px), ink_px) = (
                index_of(ctx, paper.code()),
                ink.and_then(|i| index_of(ctx, i.code())),
            ) else {
                continue;
            };
            for p in block.points() {
                let Some(z) = zx_at(ctx, after, p) else {
                    continue;
                };
                let target = if z.color == paper.color {
                    Some(paper_px)
                } else {
                    ink_px
                };
                if let Some(v) = target
                    && after.pixels.get(p) != Some(v)
                {
                    after.pixels.set(p, v);
                    recolored += 1;
                }
            }
        }
    }
    recolored
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::find_mode;
    use crate::model::default_palette;
    use crate::validate::{Location, validate_frame};
    use proptest::prelude::*;
    use sprite_core::{Ink, Transparency};

    fn ctx() -> ColorContext {
        let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
        ColorContext::new(mode, &default_palette(mode), None)
    }

    fn paint(f: &mut Frame, x: i32, y: i32, v: Px) {
        f.paint(Point::new(x, y), Ink::Color(v), Transparency::Mask);
    }

    fn colors_in_block(f: &Frame) -> Vec<u32> {
        let mut v: Vec<u32> = f.pixels.data().to_vec();
        v.sort_unstable();
        v.dedup();
        v
    }

    #[test]
    fn third_colour_becomes_the_ink_of_the_block() {
        let c = ctx();
        // Papier noir, quelques pixels d'encre rouge.
        let mut before = Frame::new(Size::new(8, 8), 0).unwrap();
        for x in 0..3 {
            paint(&mut before, x, 0, 2);
        }
        let mut after = before.clone();
        paint(&mut after, 5, 5, 4); // vert
        let n = resolve_attribute_clash(&c, &before, &mut after);
        assert_eq!(n, 3); // les 3 pixels rouges deviennent verts
        assert_eq!(colors_in_block(&after), vec![0, 4]);
        assert!(validate_frame(c.mode, &c, &after, Location::default()).is_empty());
    }

    #[test]
    fn painting_with_paper_keeps_the_ink() {
        let c = ctx();
        let mut before = Frame::new(Size::new(8, 8), 1).unwrap(); // papier bleu
        paint(&mut before, 0, 0, 6); // encre jaune
        let mut after = before.clone();
        paint(&mut after, 0, 0, 1); // on repeint en papier
        resolve_attribute_clash(&c, &before, &mut after);
        assert_eq!(after.pixels.get(Point::new(0, 0)), Some(1));
        assert_eq!(colors_in_block(&after), vec![1]);
    }

    #[test]
    fn bright_follows_painted_colour_for_paper_and_ink() {
        let c = ctx();
        let mut before = Frame::new(Size::new(8, 8), 1).unwrap(); // bleu normal
        paint(&mut before, 0, 0, 2); // rouge normal
        let mut after = before.clone();
        paint(&mut after, 1, 1, 14); // jaune brillant
        resolve_attribute_clash(&c, &before, &mut after);
        // Papier bleu brillant (9), encre jaune brillant (14).
        assert_eq!(colors_in_block(&after), vec![9, 14]);
        assert!(validate_frame(c.mode, &c, &after, Location::default()).is_empty());
    }

    #[test]
    fn black_is_neutral_for_bright() {
        let c = ctx();
        let before = Frame::new(Size::new(8, 8), 0).unwrap(); // noir
        let mut after = before.clone();
        paint(&mut after, 2, 2, 10); // rouge brillant
        resolve_attribute_clash(&c, &before, &mut after);
        assert_eq!(colors_in_block(&after), vec![0, 10]);
    }

    #[test]
    fn untouched_blocks_and_transparency_are_preserved() {
        let c = ctx();
        let mut before = Frame::new(Size::new(16, 8), 1).unwrap();
        before.paint(Point::new(3, 3), Ink::Erase, Transparency::Mask);
        paint(&mut before, 9, 0, 2);
        paint(&mut before, 10, 0, 4); // bloc 2 déjà non conforme, non modifié
        let mut after = before.clone();
        paint(&mut after, 0, 0, 6);
        resolve_attribute_clash(&c, &before, &mut after);
        assert!(!after.is_opaque(Point::new(3, 3), Transparency::Mask));
        assert_eq!(after.pixels.get(Point::new(10, 0)), Some(4));
    }

    #[test]
    fn transparent_block_gets_painted_colour_as_paper() {
        let c = ctx();
        let mut before = Frame::new(Size::new(8, 8), 0).unwrap();
        for p in Size::new(8, 8).rect().points() {
            before.paint(p, Ink::Erase, Transparency::Mask);
        }
        let mut after = before.clone();
        paint(&mut after, 0, 0, 5);
        paint(&mut after, 1, 0, 3);
        paint(&mut after, 2, 0, 3);
        paint(&mut after, 3, 0, 4);
        resolve_attribute_clash(&c, &before, &mut after);
        assert!(validate_frame(c.mode, &c, &after, Location::default()).is_empty());
    }

    proptest! {
        /// Quelle que soit la suite de pixels peints, le résultat est conforme
        /// et la résolution est idempotente.
        #[test]
        fn always_conformant_and_idempotent(strokes in proptest::collection::vec((0i32..16, 0i32..16, 0u32..16, any::<bool>()), 1..60)) {
            let c = ctx();
            let mut frame = Frame::new(Size::new(16, 16), 0).unwrap();
            for (x, y, v, erase) in strokes {
                let before = frame.clone();
                if erase {
                    frame.paint(Point::new(x, y), Ink::Erase, Transparency::Mask);
                } else {
                    paint(&mut frame, x, y, v);
                }
                resolve_attribute_clash(&c, &before, &mut frame);
                prop_assert!(validate_frame(c.mode, &c, &frame, Location::default()).is_empty());
                let mut again = frame.clone();
                prop_assert_eq!(resolve_attribute_clash(&c, &before, &mut again), 0);
            }
        }
    }
}
