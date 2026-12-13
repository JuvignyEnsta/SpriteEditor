//! Réduction de couleurs.
//!
//! Algorithme **median cut** pondéré : on part d'une boîte contenant toutes
//! les couleurs (avec leur nombre d'occurrences) et on coupe récursivement la
//! boîte de plus grande étendue au niveau de sa médiane pondérée, jusqu'à
//! obtenir le nombre de couleurs voulu. Chaque boîte donne sa moyenne
//! pondérée. Le résultat est déterministe (tri stable, départage par valeur).

use crate::model::PhysicalPalette;
use sprite_core::{HwColor, Rgba8};
use std::collections::BTreeMap;

/// Palette libre calculée à partir de couleurs pondérées : réduction par
/// median cut au nombre d'entrées disponibles, projection sur la palette
/// physique, suppression des doublons (ordre conservé). Si le mode réserve
/// une entrée transparente (`transparent = Some((index, code))`), cette
/// entrée est conservée à sa place et n'est jamais attribuée à une couleur
/// de l'image.
pub fn free_palette(
    physical: PhysicalPalette,
    max_entries: usize,
    transparent: Option<(usize, HwColor)>,
    colors: &[(Rgba8, usize)],
) -> Vec<HwColor> {
    let room = max_entries.saturating_sub(usize::from(transparent.is_some()));
    let reduced = median_cut(colors, room);
    let mut seen = std::collections::HashSet::new();
    let mut codes: Vec<HwColor> = reduced
        .into_iter()
        .map(|c| physical.nearest(c))
        .filter(|c| seen.insert(*c))
        .collect();
    if let Some((t, keep)) = transparent {
        codes.insert(t.min(codes.len()), keep);
    }
    codes
}

/// Palette d'une règle [`PaletteRule::BackgroundAndSet`](crate::model::PaletteRule::BackgroundAndSet)
/// (CGA 320×200) la plus proche de couleurs pondérées : essaie chaque jeu
/// imposé avec chaque couleur de fond de la palette physique et garde la
/// combinaison qui minimise la somme pondérée des distances (au carré) de
/// chaque couleur à la plus proche des entrées ; à égalité, le premier jeu
/// et le plus petit code de fond. Résultat : fond, puis les codes du jeu ;
/// vide si `sets` est vide ou la palette physique non énumérable.
pub fn background_and_set_palette(
    physical: PhysicalPalette,
    sets: &[crate::model::ColorSet],
    colors: &[(Rgba8, usize)],
) -> Vec<HwColor> {
    let Some(backgrounds) = physical.enumerate(4096) else {
        return Vec::new();
    };
    let rgb = |c: u32| physical.to_rgba(HwColor(c)).unwrap_or(Rgba8::BLACK);
    let mut best: Option<(u64, Vec<HwColor>)> = None;
    for set in sets {
        let fixed: Vec<Rgba8> = set.codes.iter().map(|&c| rgb(c)).collect();
        for &(bg, bg_rgb) in &backgrounds {
            let cost: u64 = colors
                .iter()
                .map(|&(c, n)| {
                    let d = fixed
                        .iter()
                        .chain(std::iter::once(&bg_rgb))
                        .map(|k| u64::from(k.distance2(c)))
                        .min()
                        .unwrap_or(0);
                    d * n as u64
                })
                .sum();
            if best.as_ref().is_none_or(|(b, _)| cost < *b) {
                let codes = std::iter::once(bg)
                    .chain(set.codes.iter().map(|&c| HwColor(c)))
                    .collect();
                best = Some((cost, codes));
            }
        }
    }
    best.map(|(_, c)| c).unwrap_or_default()
}

/// Palette d'une règle
/// [`PaletteRule::SharedThenFixed`](crate::model::PaletteRule::SharedThenFixed)
/// (TED multicolore) : les `shared` registres communs reçoivent les
/// couleurs physiques les plus fréquentes de `colors` (couleur, poids ;
/// chaque couleur ramenée à la plus proche de la palette physique, à
/// égalité de poids le plus petit code), à défaut les entrées de `default`
/// ; puis les codes imposés `fixed`.
///
/// ```
/// use sprite_core::{HwColor, Rgba8};
/// use sprite_hardware::profiles::plus4::{CODES, PHYSICAL};
/// use sprite_hardware::quantize::shared_then_fixed_palette;
/// let colours = [(Rgba8::rgb(255, 255, 255), 10), (Rgba8::BLACK, 3)];
/// let p = shared_then_fixed_palette(PHYSICAL, 2, &CODES, &[HwColor(0), HwColor(0x71)], &colours);
/// assert_eq!(&p[..2], &[HwColor(0x71), HwColor(0)]);
/// assert_eq!(p.len(), 123);
/// ```
pub fn shared_then_fixed_palette(
    physical: PhysicalPalette,
    shared: u8,
    fixed: &[u32],
    default: &[HwColor],
    colors: &[(Rgba8, usize)],
) -> Vec<HwColor> {
    let mut weight: BTreeMap<HwColor, usize> = BTreeMap::new();
    for &(c, n) in colors {
        *weight.entry(physical.nearest(c)).or_default() += n;
    }
    let mut ranked: Vec<(HwColor, usize)> = weight.into_iter().collect();
    ranked.sort_by_key(|&(code, n)| (std::cmp::Reverse(n), code));
    let shared = usize::from(shared);
    let mut out: Vec<HwColor> = ranked.into_iter().map(|(c, _)| c).take(shared).collect();
    for i in out.len()..shared {
        out.push(default.get(i).copied().unwrap_or(HwColor(0)));
    }
    out.extend(fixed.iter().map(|&c| HwColor(c)));
    out
}

/// Palette d'une règle [`PaletteRule::Slots`](crate::model::PaletteRule::Slots)
/// (registres communs aux couleurs possibles propres, Hector HR) la plus
/// proche de couleurs pondérées : parmi toutes les combinaisons d'un code
/// par registre, celle qui minimise la somme pondérée des distances (au
/// carré) de chaque couleur à l'entrée la plus proche ; à égalité, celle
/// qui diffère de `default` sur le moins de registres, puis la première
/// dans l'ordre des listes. Au-delà de 2²⁰ combinaisons, choix glouton
/// registre par registre (même critère). Sans couleur, `default` est rendue
/// telle quelle si elle respecte les listes.
///
/// ```
/// use sprite_core::{HwColor, Rgba8};
/// use sprite_hardware::profiles::hector::{PHYSICAL, SLOTS};
/// use sprite_hardware::quantize::slots_palette;
/// let d = [HwColor(0), HwColor(1), HwColor(7), HwColor(3)];
/// // Bleu sombre : seule l'entrée 2 peut le prendre (demi-teinte).
/// let colours = [(Rgba8::rgb(0, 0, 128), 5), (Rgba8::rgb(0, 255, 0), 3)];
/// let p = slots_palette(PHYSICAL, SLOTS, &d, &colours);
/// assert_eq!(p[2], HwColor(12));
/// assert!(p.contains(&HwColor(2)));
/// ```
pub fn slots_palette(
    physical: PhysicalPalette,
    slots: &[&[u32]],
    default: &[HwColor],
    colors: &[(Rgba8, usize)],
) -> Vec<HwColor> {
    let rgb = |c: u32| physical.to_rgba(HwColor(c)).unwrap_or(Rgba8::BLACK);
    let fallback = |i: usize, s: &[u32]| {
        default
            .get(i)
            .map(|c| c.0)
            .filter(|c| s.contains(c))
            .or_else(|| s.first().copied())
            .unwrap_or(0)
    };
    let cost = |codes: &[u32]| -> u64 {
        colors
            .iter()
            .map(|&(c, n)| {
                let d = codes
                    .iter()
                    .map(|&k| u64::from(rgb(k).distance2(c)))
                    .min()
                    .unwrap_or(0);
                d * n as u64
            })
            .sum()
    };
    let changes = |codes: &[u32]| {
        codes
            .iter()
            .enumerate()
            .filter(|&(i, c)| default.get(i).is_none_or(|d| d.0 != *c))
            .count()
    };
    let combos: u64 = slots.iter().map(|s| s.len().max(1) as u64).product();
    let mut best: Vec<u32> = slots
        .iter()
        .enumerate()
        .map(|(i, s)| fallback(i, s))
        .collect();
    if colors.is_empty() || slots.iter().any(|s| s.is_empty()) {
        return best.into_iter().map(HwColor).collect();
    }
    if combos <= 1 << 20 {
        let mut idx = vec![0usize; slots.len()];
        let mut key = (cost(&best), changes(&best));
        loop {
            let codes: Vec<u32> = idx.iter().zip(slots).map(|(&i, s)| s[i]).collect();
            let k = (cost(&codes), changes(&codes));
            if k < key {
                key = k;
                best = codes;
            }
            // Combinaison suivante (dernier registre le plus rapide).
            let mut pos = slots.len();
            loop {
                if pos == 0 {
                    return best.into_iter().map(HwColor).collect();
                }
                pos -= 1;
                idx[pos] += 1;
                if idx[pos] < slots[pos].len() {
                    break;
                }
                idx[pos] = 0;
            }
        }
    }
    for (i, s) in slots.iter().enumerate() {
        let mut key = (cost(&best), changes(&best));
        for &c in *s {
            let mut trial = best.clone();
            trial[i] = c;
            let k = (cost(&trial), changes(&trial));
            if k < key {
                key = k;
                best = trial;
            }
        }
    }
    best.into_iter().map(HwColor).collect()
}

/// Palette Extra Half-Brite de l'Amiga (64 entrées) : 32 registres choisis
/// comme une palette libre ([`free_palette`] sur la palette 12 bits), complétés
/// par du noir s'il y a moins de 32 couleurs, puis leurs 32 demi-teintes
/// ([`crate::profiles::amiga::half_brite`]). Les couleurs sombres ne sont pas
/// recherchées parmi les demi-teintes (choix simple et déterministe).
pub fn half_brite_palette(physical: PhysicalPalette, colors: &[(Rgba8, usize)]) -> Vec<HwColor> {
    let mut codes = free_palette(physical, 32, None, colors);
    codes.resize(32, HwColor(0));
    let halves: Vec<HwColor> = codes
        .iter()
        .map(|c| HwColor(crate::profiles::amiga::half_brite(c.0)))
        .collect();
    codes.extend(halves);
    codes
}

/// Compte les couleurs distinctes (alpha ignoré), triées par valeur RGB.
pub fn unique_colors(colors: impl IntoIterator<Item = Rgba8>) -> Vec<(Rgba8, usize)> {
    let mut map: BTreeMap<u32, usize> = BTreeMap::new();
    for c in colors {
        *map.entry(c.to_rgb24()).or_default() += 1;
    }
    map.into_iter()
        .map(|(v, n)| (Rgba8::from_rgb24(v), n))
        .collect()
}

/// Réduit `colors` (couleur, poids) à au plus `max` couleurs.
pub fn median_cut(colors: &[(Rgba8, usize)], max: usize) -> Vec<Rgba8> {
    if max == 0 || colors.is_empty() {
        return Vec::new();
    }
    if colors.len() <= max {
        return colors.iter().map(|(c, _)| *c).collect();
    }
    let mut boxes: Vec<Vec<(Rgba8, usize)>> = vec![colors.to_vec()];
    while boxes.len() < max {
        // Boîte divisible de plus grande étendue.
        let candidate = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .max_by_key(|(i, b)| (extent(b).0, std::cmp::Reverse(*i)));
        let Some((idx, _)) = candidate else {
            break;
        };
        let mut b = boxes.swap_remove(idx);
        let (_, channel) = extent(&b);
        b.sort_by_key(|(c, _)| (channel_value(*c, channel), c.to_rgb24()));
        let total: usize = b.iter().map(|(_, n)| n).sum();
        let mut acc = 0;
        let mut cut = 1;
        for (i, (_, n)) in b.iter().enumerate() {
            acc += n;
            if acc * 2 >= total {
                cut = (i + 1).clamp(1, b.len() - 1);
                break;
            }
        }
        let right = b.split_off(cut);
        boxes.push(b);
        boxes.push(right);
    }
    let mut out: Vec<Rgba8> = boxes.iter().map(|b| average(b)).collect();
    out.sort_by_key(|c| c.to_rgb24());
    out.dedup();
    out
}

fn channel_value(c: Rgba8, ch: usize) -> u8 {
    match ch {
        0 => c.r,
        1 => c.g,
        _ => c.b,
    }
}

/// Étendue maximale de la boîte et canal correspondant.
fn extent(b: &[(Rgba8, usize)]) -> (u8, usize) {
    (0..3)
        .map(|ch| {
            let min = b
                .iter()
                .map(|(c, _)| channel_value(*c, ch))
                .min()
                .unwrap_or(0);
            let max = b
                .iter()
                .map(|(c, _)| channel_value(*c, ch))
                .max()
                .unwrap_or(0);
            (max - min, ch)
        })
        .max_by_key(|&(e, ch)| (e, std::cmp::Reverse(ch)))
        .unwrap_or((0, 0))
}

fn average(b: &[(Rgba8, usize)]) -> Rgba8 {
    let total: u64 = b.iter().map(|(_, n)| *n as u64).sum::<u64>().max(1);
    let sum = |f: fn(Rgba8) -> u8| {
        (b.iter().map(|(c, n)| f(*c) as u64 * *n as u64).sum::<u64>() + total / 2) / total
    };
    Rgba8::rgb(sum(|c| c.r) as u8, sum(|c| c.g) as u8, sum(|c| c.b) as u8)
}

/// Palette d'une règle [`PaletteRule::Gtia`](crate::model::PaletteRule::Gtia)
/// (Atari 8 bits) la plus proche de couleurs pondérées : recherche
/// exhaustive des entrées libres (paire multicolore : les deux registres
/// des joueurs, 128 × 128 combinaisons ; GRAPHICS 8 : le fond et la
/// luminance, 128 × 8), l'entrée calculée étant refaite par
/// [`GtiaPalette::normalize`](crate::model::GtiaPalette::normalize). Critère :
/// somme pondérée des distances (au carré) de chaque couleur à l'entrée
/// opaque la plus proche ; à égalité, le moins d'écarts à `default`, puis
/// la première combinaison. Sans couleur, `default` complétée.
///
/// ```
/// use sprite_core::{HwColor, Rgba8};
/// use sprite_hardware::model::GtiaPalette;
/// use sprite_hardware::profiles::atari8::PHYSICAL;
/// use sprite_hardware::quantize::gtia_palette;
/// let rgb = |c: u32| PHYSICAL.to_rgba(HwColor(c)).unwrap();
/// let colours = [(rgb(0x46), 4), (rgb(0x88), 4), (rgb(0xCE), 2)];
/// let d = [HwColor(0), HwColor(0x1A), HwColor(0x1A), HwColor(0x1A)];
/// let p = gtia_palette(PHYSICAL, GtiaPalette::PlayerOr, &d, &colours);
/// assert_eq!(p, vec![HwColor(0), HwColor(0x46), HwColor(0x88), HwColor(0xCE)]);
/// ```
pub fn gtia_palette(
    physical: PhysicalPalette,
    rule: crate::model::GtiaPalette,
    default: &[HwColor],
    colors: &[(Rgba8, usize)],
) -> Vec<HwColor> {
    use crate::model::GtiaPalette;
    let rgb = |c: u32| physical.to_rgba(HwColor(c)).unwrap_or(Rgba8::BLACK);
    let defaults: Vec<u32> = rule.normalize(&default.iter().map(|c| c.0).collect::<Vec<_>>());
    if colors.is_empty() {
        return defaults.into_iter().map(HwColor).collect();
    }
    // Entrées opaques de chaque règle (l'entrée 0 de la paire est
    // transparente).
    let opaque = |codes: &[u32]| -> Vec<u32> {
        match rule {
            GtiaPalette::PlayerOr => codes[1..4].to_vec(),
            GtiaPalette::HiresLuma => codes[..2].to_vec(),
        }
    };
    let cost = |codes: &[u32]| -> u64 {
        let set = opaque(codes);
        colors
            .iter()
            .map(|&(c, n)| {
                set.iter()
                    .map(|&k| u64::from(rgb(k).distance2(c)))
                    .min()
                    .unwrap_or(0)
                    * n as u64
            })
            .sum()
    };
    let changes = |codes: &[u32]| codes.iter().zip(&defaults).filter(|(a, b)| a != b).count();
    let mut best = defaults.clone();
    let mut key = (cost(&best), changes(&best));
    let mut consider = |codes: Vec<u32>| {
        let k = (cost(&codes), changes(&codes));
        if k < key {
            key = k;
            best = codes;
        }
    };
    match rule {
        GtiaPalette::PlayerOr => {
            for a in (0..256).step_by(2) {
                for b in (0..256).step_by(2) {
                    consider(rule.normalize(&[defaults[0], a, b, 0]));
                }
            }
        }
        GtiaPalette::HiresLuma => {
            for a in (0..256).step_by(2) {
                for l in (0..16).step_by(2) {
                    consider(rule.normalize(&[a, l]));
                }
            }
        }
    }
    best.into_iter().map(HwColor).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_entry_is_reserved() {
        let phys = PhysicalPalette::Rgb {
            r_bits: 3,
            g_bits: 3,
            b_bits: 3,
        };
        let colours = unique_colors([
            Rgba8::rgb(255, 0, 0),
            Rgba8::rgb(0, 0, 255),
            Rgba8::rgb(255, 255, 0),
        ]);
        let p = free_palette(phys, 16, Some((0, HwColor(0))), &colours);
        assert_eq!(p.len(), 4);
        assert_eq!(p[0], HwColor(0));
        // Aucune couleur de l'image dans l'entrée transparente.
        assert!(!p[1..].contains(&HwColor(0)) || colours.iter().any(|(c, _)| *c == Rgba8::BLACK));
        let q = free_palette(phys, 2, Some((0, HwColor(7))), &colours);
        assert_eq!(q.len(), 2);
        assert_eq!(q[0], HwColor(7));
    }

    #[test]
    fn few_colors_are_kept() {
        let u = unique_colors([Rgba8::BLACK, Rgba8::WHITE, Rgba8::BLACK]);
        assert_eq!(u, vec![(Rgba8::BLACK, 2), (Rgba8::WHITE, 1)]);
        assert_eq!(median_cut(&u, 4).len(), 2);
    }

    #[test]
    fn reduces_to_max_and_is_deterministic() {
        let colors: Vec<Rgba8> = (0..=255u8).map(|v| Rgba8::rgb(v, 255 - v, v / 2)).collect();
        let u = unique_colors(colors);
        let a = median_cut(&u, 8);
        assert!(a.len() <= 8 && a.len() >= 7);
        assert_eq!(a, median_cut(&u, 8));
    }

    #[test]
    fn two_clusters_give_two_centres() {
        let mut v = vec![(Rgba8::rgb(250, 0, 0), 10), (Rgba8::rgb(255, 5, 0), 10)];
        v.push((Rgba8::rgb(0, 0, 250), 10));
        v.push((Rgba8::rgb(0, 5, 255), 10));
        let r = median_cut(&v, 2);
        assert_eq!(r.len(), 2);
        assert!(r.iter().any(|c| c.r > 200) && r.iter().any(|c| c.b > 200));
    }
}
