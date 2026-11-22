//! Couleurs.
//!
//! Deux notions sont volontairement séparées :
//!
//! - [`Rgba8`] : couleur d'**affichage** sur l'écran de l'ordinateur hôte ;
//! - [`HwColor`] : **code de couleur matériel** de la machine cible (numéro de
//!   couleur firmware du CPC, index de la palette fixe du Spectrum, valeur
//!   12 bits `0x0RGB` d'un Amiga, `0xRRGGBB` d'un PC…). Son interprétation est
//!   fournie par la *palette physique* du profil matériel (crate
//!   `sprite-hardware`). Le noyau le manipule comme une valeur opaque.

use serde::{Deserialize, Serialize};

/// Couleur RGBA 8 bits par composante, non prémultipliée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Rgba8 {
    /// Rouge.
    pub r: u8,
    /// Vert.
    pub g: u8,
    /// Bleu.
    pub b: u8,
    /// Opacité (0 = transparent, 255 = opaque).
    pub a: u8,
}

impl Rgba8 {
    /// Noir opaque.
    pub const BLACK: Rgba8 = Rgba8::rgb(0, 0, 0);
    /// Blanc opaque.
    pub const WHITE: Rgba8 = Rgba8::rgb(255, 255, 255);
    /// Transparent (noir d'alpha nul).
    pub const TRANSPARENT: Rgba8 = Rgba8::new(0, 0, 0, 0);

    /// Construit une couleur RGBA.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Construit une couleur opaque.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    /// Construit une couleur opaque à partir de `0xRRGGBB`.
    pub const fn from_rgb24(v: u32) -> Self {
        Self::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// Empaquette en `0xRRGGBBAA` (format de stockage des pixels en mode
    /// direct).
    ///
    /// ```
    /// use sprite_core::Rgba8;
    /// let c = Rgba8::new(0x12, 0x34, 0x56, 0x78);
    /// assert_eq!(c.to_u32(), 0x1234_5678);
    /// assert_eq!(Rgba8::from_u32(c.to_u32()), c);
    /// ```
    pub const fn to_u32(self) -> u32 {
        (self.r as u32) << 24 | (self.g as u32) << 16 | (self.b as u32) << 8 | self.a as u32
    }

    /// Inverse de [`Rgba8::to_u32`].
    pub const fn from_u32(v: u32) -> Self {
        Self::new((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// Valeur `0xRRGGBB` (alpha ignoré).
    pub const fn to_rgb24(self) -> u32 {
        (self.r as u32) << 16 | (self.g as u32) << 8 | self.b as u32
    }

    /// Distance perceptuelle approchée au carré (pondération « redmean »),
    /// utilisée pour la recherche de la couleur la plus proche. L'alpha est
    /// ignoré.
    pub fn distance2(self, other: Rgba8) -> u32 {
        let rmean = (self.r as i32 + other.r as i32) / 2;
        let dr = self.r as i32 - other.r as i32;
        let dg = self.g as i32 - other.g as i32;
        let db = self.b as i32 - other.b as i32;
        (((512 + rmean) * dr * dr) >> 8) as u32
            + (4 * dg * dg) as u32
            + (((767 - rmean) * db * db) >> 8) as u32
    }

    /// Mélange `self` (dessous) et `top` (dessus) avec une opacité
    /// supplémentaire `opacity` ∈ [0, 1] appliquée à `top`.
    pub fn blend(self, top: Rgba8, opacity: f32) -> Rgba8 {
        let a = (top.a as f32 / 255.0) * opacity.clamp(0.0, 1.0);
        let mix = |d: u8, t: u8| (d as f32 * (1.0 - a) + t as f32 * a).round() as u8;
        Rgba8::new(
            mix(self.r, top.r),
            mix(self.g, top.g),
            mix(self.b, top.b),
            self.a.max((a * 255.0) as u8),
        )
    }
}

/// Code de couleur matériel opaque, interprété par la palette physique du
/// profil cible (voir la documentation du module).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct HwColor(pub u32);

/// Retourne l'index de la couleur la plus proche de `target` dans `colors`
/// (`None` si la liste est vide). En cas d'égalité, le plus petit index gagne,
/// ce qui rend le résultat déterministe.
pub fn nearest_index(colors: &[Rgba8], target: Rgba8) -> Option<usize> {
    colors
        .iter()
        .enumerate()
        .min_by_key(|(i, c)| (c.distance2(target), *i))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_is_deterministic() {
        let pal = [Rgba8::BLACK, Rgba8::WHITE, Rgba8::BLACK];
        assert_eq!(nearest_index(&pal, Rgba8::rgb(10, 10, 10)), Some(0));
        assert_eq!(nearest_index(&pal, Rgba8::rgb(250, 250, 240)), Some(1));
        assert_eq!(nearest_index(&[], Rgba8::BLACK), None);
    }

    #[test]
    fn blend_extremes() {
        let red = Rgba8::rgb(255, 0, 0);
        assert_eq!(Rgba8::BLACK.blend(red, 1.0), red);
        assert_eq!(Rgba8::BLACK.blend(red, 0.0).r, 0);
    }
}
