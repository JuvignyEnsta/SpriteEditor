//! SCREEN 10/11 du V9958 (MSX2+, MSX turbo R) : YJK + palette (bit A).
//!
//! Règles (référence `msx2plus-yae`, voir `docs/hardware/verification.md`
//! et [`crate::yjk`]) : R#25 = `&18` (YJK et YAE). Dans chaque octet de la
//! VRAM (un par pixel, 256 par ligne), le bit 3 est l'attribut A :
//!
//! - A = 1 : couleur de la **palette** (16 entrées parmi 512, comme le
//!   MSX2), index = bits 7–4 ;
//! - A = 0 : couleur **YJK** de luminance Y = bits 7–4 (Y pair sur 5 bits).
//!
//! Les bits 2–0 des 4 octets d'un groupe portent toujours la chrominance
//! (J, K) du groupe : les pixels YJK d'un groupe la partagent, les pixels
//! de palette l'ignorent.
//!
//! Modèle de l'éditeur : couleur directe ; un pixel est un pixel de palette
//! si sa couleur est **exactement** celle d'une entrée de la palette du
//! sprite (première entrée égale), sinon un pixel YJK (couleur 5-5-5).
//! Masque, choisi pour ne jamais altérer la chrominance du décor :
//!
//! - groupe entièrement transparent : conservé ;
//! - groupe contenant un pixel YJK : entièrement opaque, écrit en entier ;
//! - groupe de pixels de palette (et transparents) : chaque pixel de
//!   palette remplace les bits 7–3 de l'octet de l'écran et **garde ses
//!   bits 2–0** (chrominance du décor), masque `&07`.

use crate::context::ColorContext;
use crate::model::{PhysicalPalette, expand_level, reduce_level};
use crate::yjk::{self, Luma, YaePixel};
use sprite_core::{HwColor, Rgba8, Sprite};

/// Palette physique des entrées de palette (3 bits par composante).
pub const PALETTE_PHYSICAL: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 3,
    g_bits: 3,
    b_bits: 3,
};

/// Couleurs d'affichage des entrées de la palette d'un contexte (16 au
/// plus ; codes `r << 6 | g << 3 | b`).
pub fn palette_rgba(ctx: &ColorContext) -> Vec<Rgba8> {
    palette_rgba_of(&ctx.base)
}

/// Couleurs d'affichage de codes de palette.
pub fn palette_rgba_of(codes: &[HwColor]) -> Vec<Rgba8> {
    codes
        .iter()
        .take(16)
        .map(|&c| PALETTE_PHYSICAL.to_rgba(c).unwrap_or(Rgba8::BLACK))
        .collect()
}

/// Index de palette d'une couleur (première entrée égale), `None` pour un
/// pixel YJK.
pub fn palette_index(c: Rgba8, palette: &[Rgba8]) -> Option<u8> {
    palette
        .iter()
        .position(|p| p.to_rgb24() == c.to_rgb24())
        .map(|i| i as u8)
}

/// Copie de `sprite` dont les pixels de couleur `old` (y compris sous les
/// pixels transparents) prennent la couleur `new` ; `None` si aucun pixel
/// n'avait cette couleur. Sert à suivre une entrée de palette modifiée :
/// les pixels de palette sont stockés par leur couleur.
pub fn recolor(sprite: &Sprite, old: Rgba8, new: Rgba8) -> Option<Sprite> {
    recolor_map(sprite, &[(old, new)])
}

/// Comme [`recolor`] pour plusieurs entrées modifiées **en même temps**
/// (dégradé, copie) : chaque pixel est comparé aux anciennes couleurs une
/// seule fois (première paire `(ancienne, nouvelle)` égale), si bien qu'une
/// couleur déplacée vers l'ancienne couleur d'une autre entrée n'est pas
/// recolorée une seconde fois. L'alpha du pixel est conservé.
pub fn recolor_map(sprite: &Sprite, changes: &[(Rgba8, Rgba8)]) -> Option<Sprite> {
    let mut out = sprite.clone();
    let mut changed = false;
    for anim in &mut out.animations {
        for frame in &mut anim.frames {
            for v in frame.pixels.data_mut() {
                let c = Rgba8::from_u32(*v);
                if let Some((_, new)) = changes
                    .iter()
                    .find(|(old, _)| old.to_rgb24() == c.to_rgb24())
                {
                    let n = Rgba8::new(new.r, new.g, new.b, c.a).to_u32();
                    if n != *v {
                        *v = n;
                        changed = true;
                    }
                }
            }
        }
    }
    changed.then_some(out)
}

/// Composantes 5 bits d'une couleur.
fn rgb5(c: Rgba8) -> (u8, u8, u8) {
    let r = |v: u8| reduce_level(v, 5) as u8;
    (r(c.r), r(c.g), r(c.b))
}

/// Couleur 8 bits de composantes 5 bits.
pub fn rgba5(c: (u8, u8, u8)) -> Rgba8 {
    let e = |v: u8| expand_level(u32::from(v), 5);
    Rgba8::rgb(e(c.0), e(c.1), e(c.2))
}

/// Problème d'un groupe de 4 pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupProblem {
    /// Un pixel YJK dans un groupe qui contient un pixel transparent.
    PartialMask,
    /// Pixels YJK sans chrominance commune à luminance paire.
    Colors,
}

/// Vérifie un groupe (`None` = pixel transparent).
pub fn group_problem(colors: &[Option<Rgba8>], palette: &[Rgba8]) -> Option<GroupProblem> {
    let yjk: Vec<(u8, u8, u8)> = colors
        .iter()
        .flatten()
        .filter(|&&c| palette_index(c, palette).is_none())
        .map(|&c| rgb5(c))
        .collect();
    if yjk.is_empty() {
        return None;
    }
    if colors.iter().any(Option::is_none) {
        return Some(GroupProblem::PartialMask);
    }
    yjk::solve_luma(&yjk, Luma::Even)
        .is_none()
        .then_some(GroupProblem::Colors)
}

/// Sorte d'un pixel opaque : index de palette, ou composantes 5 bits YJK.
type Kind = Result<u8, (u8, u8, u8)>;

/// Couples (masque, octet VRAM) des 4 pixels d'un groupe complet.
///
/// # Erreurs
/// Le problème du groupe s'il n'est pas conforme ([`group_problem`]).
pub fn encode_group(
    colors: &[Option<Rgba8>; 4],
    palette: &[Rgba8],
) -> Result<[(u8, u8); 4], GroupProblem> {
    if colors.iter().all(Option::is_none) {
        return Ok([(0xFF, 0x00); 4]);
    }
    let kinds: Vec<Option<Kind>> = colors
        .iter()
        .map(|c| c.map(|c| palette_index(c, palette).ok_or_else(|| rgb5(c))))
        .collect();
    let yjk_cols: Vec<(u8, u8, u8)> = kinds.iter().flatten().filter_map(|k| k.err()).collect();
    if yjk_cols.is_empty() {
        // Pixels de palette seulement : chrominance de l'écran conservée.
        return Ok(std::array::from_fn(|i| match kinds[i] {
            Some(Ok(index)) => (
                0x07,
                yjk::yae_byte(YaePixel::Palette(index), i, 0, 0) & 0xF8,
            ),
            _ => (0xFF, 0x00),
        }));
    }
    if kinds.iter().any(Option::is_none) {
        return Err(GroupProblem::PartialMask);
    }
    let g = yjk::solve_luma(&yjk_cols, Luma::Even).ok_or(GroupProblem::Colors)?;
    let mut ys = g.y.iter();
    Ok(std::array::from_fn(|i| {
        let px = match kinds[i] {
            Some(Ok(index)) => YaePixel::Palette(index),
            _ => YaePixel::Yjk(ys.next().copied().unwrap_or(0)),
        };
        (0x00, yjk::yae_byte(px, i, g.j, g.k))
    }))
}

/// Écart quadratique entre deux couleurs (8 bits).
fn dist(a: Rgba8, b: Rgba8) -> u32 {
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2) as u32;
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// Couleur de palette la plus proche.
fn nearest_palette(c: Rgba8, palette: &[Rgba8]) -> Option<Rgba8> {
    palette.iter().copied().min_by_key(|&p| dist(p, c))
}

/// Approximation conforme d'un groupe : groupe partiellement transparent →
/// couleurs de palette les plus proches ; groupe opaque → la meilleure des
/// trois solutions « tout YJK », « tout palette » et « pixels déjà de
/// palette gardés, les autres en YJK » (écart quadratique total). Les
/// pixels transparents le restent. Sans palette, seul le YJK est possible.
pub fn approximate_group(colors: &[Option<Rgba8>], palette: &[Rgba8]) -> Vec<Option<Rgba8>> {
    if group_problem(colors, palette).is_none() {
        return colors.to_vec();
    }
    let partial = colors.iter().any(Option::is_none);
    if partial && !palette.is_empty() {
        return colors
            .iter()
            .map(|c| c.and_then(|c| nearest_palette(c, palette)))
            .collect();
    }
    let yjk_part = |keep_palette: bool| -> Vec<Option<Rgba8>> {
        let idx: Vec<usize> = (0..colors.len())
            .filter(|&i| {
                colors[i].is_some_and(|c| !keep_palette || palette_index(c, palette).is_none())
            })
            .collect();
        let cols: Vec<(u8, u8, u8)> = idx.iter().filter_map(|&i| colors[i].map(rgb5)).collect();
        let (g, _) = yjk::best_luma(&cols, Luma::Even);
        let mut out = colors.to_vec();
        for (n, &i) in idx.iter().enumerate() {
            let y = i32::from(g.y.get(n).copied().unwrap_or(0));
            out[i] = Some(rgba5(yjk::to_rgb5(y, g.j, g.k)));
        }
        out
    };
    let mut candidates = vec![yjk_part(false), yjk_part(true)];
    if !palette.is_empty() {
        candidates.push(
            colors
                .iter()
                .map(|c| c.and_then(|c| nearest_palette(c, palette)))
                .collect(),
        );
    }
    let error = |cand: &[Option<Rgba8>]| -> u32 {
        cand.iter()
            .zip(colors)
            .map(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => dist(*a, *b),
                _ => 0,
            })
            .sum()
    };
    candidates
        .into_iter()
        .filter(|c| group_problem(c, palette).is_none())
        .min_by_key(|c| error(c))
        .unwrap_or_else(|| colors.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal() -> Vec<Rgba8> {
        palette_rgba_of(&[HwColor(0), HwColor(7 << 6), HwColor(0x1FF)])
    }

    #[test]
    fn recolor_follows_a_palette_entry() {
        use sprite_core::{Ink, Point, Size, Transparency};
        let p = pal();
        let mut s = Sprite::new("s", Size::new(2, 1), 0).unwrap();
        let f = &mut s.animations[0].frames[0];
        f.paint(
            Point::new(0, 0),
            Ink::Color(p[1].to_u32()),
            Transparency::Mask,
        );
        f.paint(
            Point::new(1, 0),
            Ink::Color(p[2].to_u32()),
            Transparency::Mask,
        );
        let r = recolor(&s, p[1], p[0]).unwrap();
        let px = |s: &Sprite, x| s.animations[0].frames[0].pixels.get(Point::new(x, 0));
        assert_eq!(px(&r, 0), Some(p[0].to_u32()));
        assert_eq!(px(&r, 1), Some(p[2].to_u32()));
        assert!(recolor(&s, rgba5((3, 3, 3)), p[0]).is_none());
    }

    #[test]
    fn groups_positive_and_negative() {
        let p = pal();
        let red = p[1];
        let yjk_a = rgba5(yjk::to_rgb5(20, -7, 5));
        let yjk_b = rgba5(yjk::to_rgb5(10, -7, 5));
        let other = rgba5(yjk::to_rgb5(10, 12, -9));
        // Palette + transparence : conforme, masque &07.
        let g = [Some(red), None, Some(p[2]), None];
        assert_eq!(group_problem(&g, &p), None);
        let e = encode_group(&g, &p).unwrap();
        assert_eq!(e[0], (0x07, 0x18));
        assert_eq!(e[1], (0xFF, 0x00));
        assert_eq!(e[2], (0x07, 0x28));
        // YJK + transparence : refusé.
        let g = [Some(yjk_a), None, Some(red), Some(red)];
        assert_eq!(group_problem(&g, &p), Some(GroupProblem::PartialMask));
        // YJK de même chrominance + palette : conforme, groupe opaque.
        let g = [Some(yjk_a), Some(red), Some(yjk_b), Some(p[0])];
        assert_eq!(group_problem(&g, &p), None);
        let e = encode_group(&g, &p).unwrap();
        assert!(e.iter().all(|&(m, _)| m == 0));
        let d = yjk::decode_yae(e.map(|(_, b)| b));
        assert_eq!(d[0], Ok(yjk::to_rgb5(20, -7, 5)));
        assert_eq!(d[1], Err(1));
        assert_eq!(d[3], Err(0));
        // Deux chrominances : refusé, puis approché en groupe conforme.
        let g = [Some(yjk_a), Some(other), Some(red), Some(red)];
        assert_eq!(group_problem(&g, &p), Some(GroupProblem::Colors));
        let a = approximate_group(&g, &p);
        assert_eq!(group_problem(&a, &p), None);
        assert_eq!(&a[2..], &[Some(red), Some(red)]);
        // Luminance impaire : refusée (exprimable en SCREEN 12 seulement).
        let odd = rgba5(yjk::to_rgb5(9, 0, 0));
        assert_eq!(
            group_problem(&[Some(odd); 4], &p),
            Some(GroupProblem::Colors)
        );
    }
}
