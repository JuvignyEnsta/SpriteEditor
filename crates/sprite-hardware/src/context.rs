//! Résolution des couleurs d'un sprite dans un mode donné.
//!
//! [`ColorContext`] relie les valeurs de pixels stockées ([`Px`]) aux
//! couleurs d'affichage, en tenant compte de la palette logique partagée et
//! des couleurs propres au sprite (registres individuels). Il fournit aussi la
//! **quantification** inverse (couleur calculée → valeur de pixel autorisée),
//! utilisée par les filtres, l'import PNG et la conversion.

use crate::model::{ColorModel, ModeProfile, PaletteRule, SlotRole, expand_level, reduce_level};
use sprite_core::{HwColor, Palette, Project, Px, Rgba8, Sprite, color::nearest_index};

/// Couleur affichée pour une valeur invalide (index hors palette, code
/// inconnu) : magenta vif, signalée par le validateur.
pub const INVALID_COLOR: Rgba8 = Rgba8::rgb(255, 0, 255);

/// Contexte de couleur d'un sprite.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorContext {
    /// Mode cible.
    pub mode: &'static ModeProfile,
    /// Couleur d'affichage de chaque index logique (modes indexés ; vide en
    /// mode direct).
    pub colors: Vec<Rgba8>,
    /// Code matériel effectif de chaque index logique.
    pub codes: Vec<HwColor>,
    /// Index logiques utilisables pour peindre (hors entrées transparentes ;
    /// dans un mode composé, seulement les index des couches du sprite).
    pub paintable: Vec<Px>,
    /// Entrées de la palette du sprite en mode **direct** ; seul le mode
    /// Hold-And-Modify s'en sert, comme registres de base (`COLOR00…15` en
    /// HAM6). Vide en mode indexé (les codes sont alors dans
    /// [`Self::codes`]).
    pub base: Vec<HwColor>,
}

impl ColorContext {
    /// Contexte pour un sprite d'un projet.
    pub fn for_sprite(mode: &'static ModeProfile, project: &Project, sprite: &Sprite) -> Self {
        let empty = Palette::new("", Vec::new());
        let palette = project.palettes.get(sprite.palette).unwrap_or(&empty);
        Self::new(mode, palette, Some(sprite))
    }

    /// Contexte à partir d'une palette et, optionnellement, des couleurs
    /// propres d'un sprite.
    pub fn new(mode: &'static ModeProfile, palette: &Palette, sprite: Option<&Sprite>) -> Self {
        match mode.color {
            ColorModel::Direct { .. } => Self {
                mode,
                colors: Vec::new(),
                codes: Vec::new(),
                paintable: Vec::new(),
                base: palette.entries.clone(),
            },
            ColorModel::Indexed { physical, rule, .. } => {
                let codes: Vec<HwColor> = palette
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(i, &c)| {
                        sprite
                            .and_then(|s| s.own_colors.get(&(i as u32)).copied())
                            .unwrap_or(c)
                    })
                    .collect();
                let colors = codes
                    .iter()
                    .map(|&c| physical.to_rgba(c).unwrap_or(INVALID_COLOR))
                    .collect();
                // Mode composé : seuls les index des couches du sprite se
                // peignent (un index sans couche ne serait pas affiché) ; sur
                // le V9938, les codes que les plans peuvent afficher.
                let stack = mode
                    .composition
                    .zip(sprite)
                    .map(|(rule, s)| (rule, crate::compose::effective_stack(rule, s).into_owned()));
                let paintable = (0..codes.len() as Px)
                    .filter(|&i| match rule {
                        PaletteRule::Roles(roles) => {
                            roles.get(i as usize) != Some(&SlotRole::Transparent)
                        }
                        _ => true,
                    })
                    .filter(|&i| {
                        stack
                            .as_ref()
                            .is_none_or(|(rule, s)| crate::compose::paintable(*rule, s, i))
                    })
                    .collect();
                Self {
                    mode,
                    colors,
                    codes,
                    paintable,
                    base: Vec::new(),
                }
            }
        }
    }

    /// Couleurs de palette admises comme valeurs de pixel d'un mode direct
    /// (SCREEN 10/11 du V9958) ; vide pour les autres modes. Les registres
    /// de base Hold-And-Modify n'en font pas partie : ils sont déjà sur la
    /// grille des couleurs directes.
    pub fn direct_palette(&self) -> Vec<Rgba8> {
        if self
            .mode
            .constraints
            .contains(&crate::model::Constraint::YjkPalette)
        {
            crate::yae::palette_rgba(self)
        } else {
            Vec::new()
        }
    }

    /// Vrai en mode couleur directe.
    pub fn is_direct(&self) -> bool {
        !self.mode.color.is_indexed()
    }

    /// Couleur d'affichage d'une valeur de pixel (sans tenir compte de la
    /// transparence par masque).
    pub fn rgba(&self, px: Px) -> Rgba8 {
        if self.is_direct() {
            Rgba8::from_u32(px)
        } else {
            self.colors
                .get(px as usize)
                .copied()
                .unwrap_or(INVALID_COLOR)
        }
    }

    /// Valeur de pixel autorisée la plus proche de `c`.
    pub fn quantize(&self, c: Rgba8) -> Px {
        match self.mode.color {
            ColorModel::Direct {
                r_bits,
                g_bits,
                b_bits,
                alpha,
            } => {
                let snapped = snap_direct(c, r_bits, g_bits, b_bits, alpha);
                // SCREEN 10/11 : les couleurs de la palette sont aussi des
                // valeurs de pixel (3 bits par composante, hors grille 5 bits).
                self.direct_palette()
                    .into_iter()
                    .filter(|p| p.to_rgb24() == c.to_rgb24())
                    .chain(std::iter::once(snapped))
                    .next()
                    .unwrap_or(snapped)
                    .to_u32()
            }
            ColorModel::Indexed { .. } => {
                let candidates: Vec<Rgba8> = self.paintable.iter().map(|&i| self.rgba(i)).collect();
                nearest_index(&candidates, c)
                    .and_then(|k| self.paintable.get(k).copied())
                    .unwrap_or(0)
            }
        }
    }
}

/// Arrondit chaque composante au niveau représentable le plus proche.
/// Sans alpha, le résultat est opaque.
pub fn snap_direct(c: Rgba8, r_bits: u8, g_bits: u8, b_bits: u8, alpha: bool) -> Rgba8 {
    let s = |v: u8, bits: u8| expand_level(reduce_level(v, bits), bits);
    Rgba8::new(
        s(c.r, r_bits),
        s(c.g, g_bits),
        s(c.b, b_bits),
        if alpha { c.a } else { 255 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::find_mode;
    use crate::model::default_palette;
    use sprite_core::Size;

    #[test]
    fn per_sprite_colour_overrides_shared_palette() {
        let (_, mode) = find_mode("c64", "hw-multicolor").unwrap();
        let pal = default_palette(mode);
        let mut s = Sprite::new("s", Size::new(12, 21), 0).unwrap();
        s.own_colors.insert(2, HwColor(2));
        let ctx = ColorContext::new(mode, &pal, Some(&s));
        assert_eq!(ctx.codes[2], HwColor(2));
        assert_eq!(ctx.paintable, vec![1, 2, 3]);
        assert_eq!(ctx.rgba(9), INVALID_COLOR);
        // La quantification n'utilise jamais l'index transparent.
        assert_ne!(ctx.quantize(Rgba8::BLACK), 0);
    }

    #[test]
    fn rgb565_snapping() {
        let c = snap_direct(Rgba8::new(13, 130, 250, 7), 5, 6, 5, false);
        assert_eq!(c.a, 255);
        assert_eq!(snap_direct(c, 5, 6, 5, false), c);
    }
}
