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

/// Couleur dans le modèle **TSV** (teinte, saturation, valeur ; HSV en
/// anglais), pour les outils de construction de palette.
///
/// - `h` : teinte en **degrés**, dans `[0, 360)` (0 = rouge, 120 = vert,
///   240 = bleu) ; sans signification quand `s == 0` (gris) ;
/// - `s` : saturation dans `[0, 1]` ;
/// - `v` : valeur (luminosité du canal le plus fort) dans `[0, 1]`.
///
/// La conversion est celle d'Alvy Ray Smith (1978), sur les composantes
/// RGB **affichées** (8 bits) : elle ne connaît rien du matériel. Toute
/// couleur produite doit ensuite être ramenée à une couleur disponible sur
/// la machine (palette physique, profondeur du mode).
///
/// ```
/// use sprite_core::Rgba8;
/// use sprite_core::color::Hsv;
/// let orange = Rgba8::rgb(255, 128, 0);
/// let hsv = orange.to_hsv();
/// assert!((hsv.h - 30.1).abs() < 0.1 && hsv.s == 1.0 && hsv.v == 1.0);
/// assert_eq!(hsv.to_rgba(255), orange);
/// assert_eq!(Hsv { h: 240.0, s: 1.0, v: 0.5 }.to_rgba(255), Rgba8::rgb(0, 0, 128));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    /// Teinte en degrés, `[0, 360)`.
    pub h: f32,
    /// Saturation, `[0, 1]`.
    pub s: f32,
    /// Valeur, `[0, 1]`.
    pub v: f32,
}

impl Hsv {
    /// Couleur RGB d'affichage d'opacité `alpha`. Les valeurs hors bornes
    /// sont ramenées dans leur intervalle (teinte modulo 360°).
    pub fn to_rgba(self, alpha: u8) -> Rgba8 {
        let h = self.h.rem_euclid(360.0) / 60.0;
        let s = self.s.clamp(0.0, 1.0);
        let v = self.v.clamp(0.0, 1.0);
        let c = v * s;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = v - c;
        let q = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
        Rgba8::new(q(r), q(g), q(b), alpha)
    }

    /// Interpolation à la fraction `t` ∈ [0, 1] entre `self` et `other`. La
    /// teinte suit **le plus court des deux arcs** du cercle chromatique ;
    /// la teinte d'un gris (saturation nulle) prend celle de l'autre
    /// extrémité, pour qu'un dégradé vers le blanc ou le noir ne traverse
    /// pas d'autres teintes.
    pub fn lerp(self, other: Hsv, t: f32) -> Hsv {
        let t = t.clamp(0.0, 1.0);
        let (h0, h1) = match (self.s == 0.0, other.s == 0.0) {
            (true, false) => (other.h, other.h),
            (false, true) => (self.h, self.h),
            _ => (self.h, other.h),
        };
        let mut dh = (h1 - h0).rem_euclid(360.0);
        if dh > 180.0 {
            dh -= 360.0;
        }
        Hsv {
            h: (h0 + dh * t).rem_euclid(360.0),
            s: self.s + (other.s - self.s) * t,
            v: self.v + (other.v - self.v) * t,
        }
    }
}

impl Rgba8 {
    /// Couleur dans le modèle TSV (voir [`Hsv`]) ; l'alpha est ignoré.
    pub fn to_hsv(self) -> Hsv {
        let r = f32::from(self.r) / 255.0;
        let g = f32::from(self.g) / 255.0;
        let b = f32::from(self.b) / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        Hsv {
            h: h.rem_euclid(360.0),
            s: if max == 0.0 { 0.0 } else { d / max },
            v: max,
        }
    }

    /// Interpolation linéaire composante par composante (alpha compris) à la
    /// fraction `t` ∈ [0, 1], arrondie à l'entier le plus proche.
    ///
    /// ```
    /// use sprite_core::Rgba8;
    /// assert_eq!(Rgba8::BLACK.lerp(Rgba8::WHITE, 0.5), Rgba8::rgb(128, 128, 128));
    /// ```
    pub fn lerp(self, other: Rgba8, t: f32) -> Rgba8 {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Rgba8::new(
            m(self.r, other.r),
            m(self.g, other.g),
            m(self.b, other.b),
            m(self.a, other.a),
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

    #[test]
    fn hsv_roundtrip_on_every_level_of_a_cube() {
        // Toute couleur 8 bits revient identique après un aller-retour TSV
        // (sur une grille de 18 niveaux par composante).
        for r in (0..=255u8).step_by(15) {
            for g in (0..=255u8).step_by(15) {
                for b in (0..=255u8).step_by(15) {
                    let c = Rgba8::new(r, g, b, 77);
                    assert_eq!(c.to_hsv().to_rgba(77), c, "{c:?}");
                }
            }
        }
    }

    #[test]
    fn hsv_reference_values() {
        let h = Rgba8::rgb(0, 255, 0).to_hsv();
        assert_eq!((h.h, h.s, h.v), (120.0, 1.0, 1.0));
        let grey = Rgba8::rgb(128, 128, 128).to_hsv();
        assert_eq!(grey.s, 0.0);
        assert_eq!(Rgba8::BLACK.to_hsv().v, 0.0);
        // Teinte hors bornes : modulo 360°.
        let red = Hsv {
            h: 360.0,
            s: 1.0,
            v: 1.0,
        };
        assert_eq!(red.to_rgba(255), Rgba8::rgb(255, 0, 0));
    }

    #[test]
    fn hsv_lerp_takes_the_short_arc_and_keeps_grey_hue() {
        let a = Hsv {
            h: 350.0,
            s: 1.0,
            v: 1.0,
        };
        let b = Hsv {
            h: 10.0,
            s: 1.0,
            v: 1.0,
        };
        assert!(a.lerp(b, 0.5).h.abs() < 1e-3 || (a.lerp(b, 0.5).h - 360.0).abs() < 1e-3);
        let white = Rgba8::WHITE.to_hsv();
        let mid = Rgba8::rgb(0, 0, 255).to_hsv().lerp(white, 0.5);
        assert_eq!(mid.h, 240.0);
        assert_eq!(mid.to_rgba(255), Rgba8::rgb(128, 128, 255));
    }

    #[test]
    fn rgb_lerp_includes_alpha() {
        let a = Rgba8::new(0, 0, 0, 0);
        let b = Rgba8::new(200, 100, 50, 255);
        assert_eq!(a.lerp(b, 0.0), a);
        assert_eq!(a.lerp(b, 1.0), b);
        assert_eq!(a.lerp(b, 0.5), Rgba8::new(100, 50, 25, 128));
    }
}
