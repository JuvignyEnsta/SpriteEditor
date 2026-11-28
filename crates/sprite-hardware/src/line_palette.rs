//! Palettes par ligne (Apple IIGS, super haute résolution : un SCB par
//! ligne choisit l'une des 16 palettes de 16 couleurs).
//!
//! Modèle de l'éditeur (référence `iigs-scb`, voir
//! `docs/hardware/verification.md`) : mode indexé à 256 entrées, entrée
//! `palette × 16 + couleur` ; une ligne (du sprite comme de l'écran) n'a
//! qu'**une palette** : tous ses pixels opaques ont le même `index / 16`.
//! Ce module regroupe la règle, la construction de palettes à partir d'une
//! image (regroupement des lignes en 16 classes) et l'approximation d'une
//! ligne dans la meilleure palette.

use crate::model::PhysicalPalette;
use sprite_core::{HwColor, Px, Rgba8};

/// Palette d'une valeur de pixel (`index / taille`).
pub fn bank_of(v: Px, bank: u8) -> u32 {
    v / u32::from(bank.max(1))
}

/// Palettes distinctes des valeurs `values` (ordre croissant).
pub fn banks(values: impl IntoIterator<Item = Px>, bank: u8) -> Vec<u32> {
    let mut b: Vec<u32> = values.into_iter().map(|v| bank_of(v, bank)).collect();
    b.sort_unstable();
    b.dedup();
    b
}

/// Écart quadratique entre deux couleurs.
fn dist(a: Rgba8, b: Rgba8) -> u32 {
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2) as u32;
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// Entrée de la palette `bank` (couleurs `colors`, groupes de `size`) la
/// plus proche de `c` : `(index global, écart)`.
pub fn nearest_in_bank(c: Rgba8, colors: &[Rgba8], bank: u32, size: u8) -> Option<(Px, u32)> {
    let start = bank as usize * usize::from(size);
    let end = (start + usize::from(size)).min(colors.len());
    (start..end)
        .map(|i| (i as Px, dist(colors[i], c)))
        .min_by_key(|&(_, e)| e)
}

/// Meilleure palette pour une ligne de couleurs : `(palette, écart total)`.
pub fn best_bank(row: &[Rgba8], colors: &[Rgba8], size: u8) -> Option<(u32, u32)> {
    let n = colors.len().div_ceil(usize::from(size.max(1))) as u32;
    (0..n)
        .filter_map(|b| {
            row.iter()
                .map(|&c| nearest_in_bank(c, colors, b, size).map(|(_, e)| e))
                .sum::<Option<u32>>()
                .map(|e| (b, e))
        })
        .min_by_key(|&(_, e)| e)
}

/// Construit `banks` palettes de `size` couleurs pour des lignes de
/// couleurs (pixels opaques de chaque ligne) : classes initiales de lignes
/// consécutives, puis quelques itérations « palette de chaque classe
/// (coupe médiane) / chaque ligne dans la palette la plus fidèle ». Les
/// palettes vides sont complétées par du noir ; le résultat a toujours
/// `banks × size` entrées.
pub fn build_banks(
    rows: &[Vec<Rgba8>],
    physical: PhysicalPalette,
    banks: usize,
    size: usize,
) -> Vec<HwColor> {
    let rows: Vec<&Vec<Rgba8>> = rows.iter().filter(|r| !r.is_empty()).collect();
    let black = physical.nearest(Rgba8::BLACK);
    let mut assign: Vec<usize> = (0..rows.len())
        .map(|i| i * banks / rows.len().max(1))
        .collect();
    let mut codes = vec![black; banks * size];
    for _ in 0..4 {
        for b in 0..banks {
            let mut counts: std::collections::BTreeMap<u32, (Rgba8, usize)> =
                std::collections::BTreeMap::new();
            for (r, _) in rows.iter().zip(&assign).filter(|(_, a)| **a == b) {
                for &c in r.iter() {
                    let q = physical.to_rgba(physical.nearest(c)).unwrap_or(c);
                    counts.entry(q.to_rgb24()).or_insert((q, 0)).1 += 1;
                }
            }
            let uniq: Vec<(Rgba8, usize)> = counts.into_values().collect();
            let mut bank = crate::quantize::free_palette(physical, size, None, &uniq);
            bank.resize(size, black);
            codes[b * size..(b + 1) * size].copy_from_slice(&bank);
        }
        let colors: Vec<Rgba8> = codes
            .iter()
            .map(|&c| physical.to_rgba(c).unwrap_or(Rgba8::BLACK))
            .collect();
        let next: Vec<usize> = rows
            .iter()
            .map(|r| best_bank(r, &colors, size as u8).map_or(0, |(b, _)| b as usize))
            .collect();
        if next == assign {
            break;
        }
        assign = next;
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::*;

    const RGB12: PhysicalPalette = PhysicalPalette::Rgb {
        r_bits: 4,
        g_bits: 4,
        b_bits: 4,
    };

    #[test]
    fn banks_and_best_bank() {
        assert_eq!(banks([3, 17, 20, 255], 16), vec![0, 1, 15]);
        // Deux palettes : rouges (0) et bleus (1).
        let colors: Vec<Rgba8> = (0..32)
            .map(|i| {
                if i < 16 {
                    Rgba8::rgb(255, 0, 0)
                } else {
                    Rgba8::rgb(0, 0, 255)
                }
            })
            .collect();
        let row = [Rgba8::rgb(10, 0, 240), Rgba8::rgb(0, 20, 250)];
        assert_eq!(best_bank(&row, &colors, 16).map(|b| b.0), Some(1));
    }

    #[test]
    fn build_banks_separates_rows() {
        // 20 lignes rouges puis 20 lignes vertes, 2 palettes de 4 couleurs.
        let mut rows = vec![vec![Rgba8::rgb(255, 0, 0), Rgba8::rgb(204, 0, 0)]; 20];
        rows.extend(vec![vec![Rgba8::rgb(0, 255, 0), Rgba8::rgb(0, 170, 0)]; 20]);
        let codes = build_banks(&rows, RGB12, 2, 4);
        assert_eq!(codes.len(), 8);
        let colors: Vec<Rgba8> = codes.iter().map(|&c| RGB12.to_rgba(c).unwrap()).collect();
        let b_red = best_bank(&rows[0], &colors, 4).unwrap();
        let b_green = best_bank(&rows[30], &colors, 4).unwrap();
        assert_ne!(b_red.0, b_green.0);
        assert_eq!(b_red.1 + b_green.1, 0);
    }
}
