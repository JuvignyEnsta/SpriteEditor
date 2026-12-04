//! Géométrie du sélecteur de couleur « roue » et aimantation sur la palette
//! physique.
//!
//! Le sélecteur se compose d'un **anneau de teinte** et, au centre, d'un
//! **carré saturation/valeur** (modèle TSV, [`Hsv`]). Ce module ne contient
//! que des fonctions pures, sans dépendance à l'interface : l'application
//! dessine la roue et lui transmet la position du pointeur, ce module
//! répond par une couleur TSV puis par le **code matériel exact** le plus
//! proche ([`PhysicalPalette::nearest`]).
//!
//! ## Repère
//!
//! Les positions sont exprimées dans un repère **normalisé** ([`WheelPoint`]) :
//! origine au centre de la roue, rayon extérieur de l'anneau égal à 1,
//! abscisse vers la droite et ordonnée **vers le bas** (comme à l'écran).
//!
//! - anneau : rayons de [`RING_INNER`] à 1 ; la teinte 0° (rouge) est à
//!   droite, et la teinte croît dans le sens trigonométrique (120° = vert
//!   en haut à gauche, 240° = bleu en bas à gauche) ;
//! - carré : demi-côté [`SQUARE_HALF`], inscrit dans le disque intérieur ;
//!   saturation de 0 (bord gauche) à 1 (bord droit), valeur de 0 (bas) à 1
//!   (haut).
//!
//! ## Aimantation
//!
//! La couleur demandée (continue) n'est jamais enregistrée telle quelle :
//! [`snap`] la ramène au code physique le plus proche, et la marque de la
//! roue se place sur ce code ([`marker`]). Chaque couleur d'une palette
//! [`PhysicalPalette::Rgb`] est atteignable, puisque la conversion TSV d'une
//! couleur 8 bits revient exactement à cette couleur (test
//! `every_amiga_colour_is_reachable`).
//!
//! La teinte d'un gris (saturation nulle) et la saturation du noir (valeur
//! nulle) n'ont pas de sens : [`marker`] garde alors celles de la couleur
//! demandée, pour que la marque ne saute pas vers le rouge ou vers le bord
//! gauche.

use crate::model::PhysicalPalette;
use sprite_core::color::Hsv;
use sprite_core::{HwColor, Rgba8};

/// Rayon intérieur de l'anneau de teinte (rayon extérieur : 1).
pub const RING_INNER: f32 = 0.8;

/// Demi-côté du carré saturation/valeur. Il reste inférieur à
/// `RING_INNER / √2` (≈ 0,566) pour que le carré et ses marques tiennent
/// dans le disque intérieur sans toucher l'anneau.
pub const SQUARE_HALF: f32 = 0.54;

/// Marge autour du carré qui compte encore comme le carré au clic : viser
/// le bord exact (saturation 1, valeur 0…) ne demande pas une précision au
/// pixel près ([`sv_at`] ramène la position sur le bord). Le coin du carré
/// agrandi reste dans le disque intérieur (`(0,54 + 0,02) × √2 < 0,8`).
pub const SQUARE_HIT_MARGIN: f32 = 0.02;

/// Nombre minimal de couleurs physiques à partir duquel la roue est
/// proposée (512 couleurs du MSX2 ; en deçà, la liste suffit).
pub const WHEEL_MIN_COLORS: u64 = 512;

/// Profondeur maximale d'une composante (en bits) pour laquelle la roue
/// peint chaque case avec sa couleur **aimantée** (aplats) ; au-delà, les
/// niveaux sont si serrés qu'un dégradé continu les représente fidèlement.
pub const POSTERIZE_MAX_BITS: u8 = 5;

/// Position dans le repère normalisé de la roue (voir la documentation du
/// module) : centre en `(0, 0)`, rayon extérieur 1, `y` vers le bas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelPoint {
    /// Abscisse, vers la droite.
    pub x: f32,
    /// Ordonnée, vers le bas.
    pub y: f32,
}

impl WheelPoint {
    /// Construit une position normalisée.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// Distance au centre de la roue.
    pub fn radius(self) -> f32 {
        self.x.hypot(self.y)
    }
}

/// Partie de la roue sous le pointeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelZone {
    /// Anneau de teinte.
    Ring,
    /// Carré saturation/valeur.
    Square,
    /// Hors de l'anneau et du carré (coins du disque intérieur, extérieur).
    Outside,
}

/// Zone de la roue qui contient `p` (bords compris ; le carré s'étend de
/// [`SQUARE_HIT_MARGIN`] au-delà de son bord dessiné).
///
/// ```
/// use sprite_hardware::color_wheel::{zone, WheelPoint, WheelZone};
/// assert_eq!(zone(WheelPoint::new(0.0, 0.0)), WheelZone::Square);
/// assert_eq!(zone(WheelPoint::new(0.9, 0.0)), WheelZone::Ring);
/// assert_eq!(zone(WheelPoint::new(1.1, 0.0)), WheelZone::Outside);
/// ```
pub fn zone(p: WheelPoint) -> WheelZone {
    let r = p.radius();
    if (RING_INNER..=1.0).contains(&r) {
        WheelZone::Ring
    } else if p.x.abs().max(p.y.abs()) <= SQUARE_HALF + SQUARE_HIT_MARGIN {
        WheelZone::Square
    } else {
        WheelZone::Outside
    }
}

/// Teinte (degrés, `[0, 360)`) indiquée par la direction de `p` depuis le
/// centre ; 0° au centre exact, où la direction n'est pas définie.
pub fn hue_at(p: WheelPoint) -> f32 {
    let h = (-p.y).atan2(p.x).to_degrees().rem_euclid(360.0);
    // `rem_euclid` d'un angle infime négatif peut arrondir à 360 en f32.
    if h >= 360.0 { 0.0 } else { h }
}

/// Position de la teinte `h` (degrés) au milieu de l'épaisseur de
/// l'anneau.
pub fn hue_point(h: f32) -> WheelPoint {
    let a = h.to_radians();
    let r = (RING_INNER + 1.0) / 2.0;
    WheelPoint::new(r * a.cos(), -r * a.sin())
}

/// Saturation et valeur (`[0, 1]` chacune) de la position `p` du carré.
/// Une position hors du carré est ramenée sur son bord : un glissement
/// commencé dans le carré peut en sortir sans perdre la couleur.
pub fn sv_at(p: WheelPoint) -> (f32, f32) {
    let side = 2.0 * SQUARE_HALF;
    (
        ((p.x + SQUARE_HALF) / side).clamp(0.0, 1.0),
        ((SQUARE_HALF - p.y) / side).clamp(0.0, 1.0),
    )
}

/// Position de la saturation `s` et de la valeur `v` dans le carré
/// (valeurs ramenées dans `[0, 1]`).
pub fn sv_point(s: f32, v: f32) -> WheelPoint {
    let side = 2.0 * SQUARE_HALF;
    WheelPoint::new(
        -SQUARE_HALF + side * s.clamp(0.0, 1.0),
        SQUARE_HALF - side * v.clamp(0.0, 1.0),
    )
}

/// Couleur demandée après une action du pointeur en `p` dans la zone
/// `zone` (celle où le clic ou le glissement a **commencé**) : l'anneau
/// change la teinte, le carré la saturation et la valeur ; hors des deux,
/// `hsv` est inchangée.
pub fn apply(hsv: Hsv, zone: WheelZone, p: WheelPoint) -> Hsv {
    match zone {
        WheelZone::Ring => Hsv {
            h: hue_at(p),
            ..hsv
        },
        WheelZone::Square => {
            let (s, v) = sv_at(p);
            Hsv { s, v, ..hsv }
        }
        WheelZone::Outside => hsv,
    }
}

/// Vrai si la roue est proposée pour cette palette physique : palette
/// [`PhysicalPalette::Rgb`] d'au moins [`WHEEL_MIN_COLORS`] couleurs
/// (Amiga OCS/ECS, Atari STE, CPC Plus, MSX2, Spectrum Next…). Une palette
/// fixe (même de 4096 couleurs, comme l'EF9369 des Thomson aux niveaux non
/// linéaires) garde la liste.
pub fn wheel_supported(physical: &PhysicalPalette) -> bool {
    matches!(physical, PhysicalPalette::Rgb { .. }) && physical.len() >= WHEEL_MIN_COLORS
}

/// Vrai si la roue doit peindre des aplats aimantés (toutes les composantes
/// sur au plus [`POSTERIZE_MAX_BITS`] bits), faux pour un dégradé continu.
pub fn posterized(physical: &PhysicalPalette) -> bool {
    physical
        .rgb_bits()
        .is_some_and(|bits| bits.iter().all(|&b| b <= POSTERIZE_MAX_BITS))
}

/// Code physique **exact** le plus proche de la couleur demandée `hsv`
/// (aimantation).
///
/// ```
/// use sprite_core::HwColor;
/// use sprite_core::color::Hsv;
/// use sprite_hardware::color_wheel::snap;
/// use sprite_hardware::model::PhysicalPalette;
/// let amiga = PhysicalPalette::Rgb { r_bits: 4, g_bits: 4, b_bits: 4 };
/// // Orange pur (30°) : rouge 15 ; vert 128 (sur 255), soit 7,5 niveaux sur 15, arrondi à 8.
/// assert_eq!(snap(&amiga, Hsv { h: 30.0, s: 1.0, v: 1.0 }), HwColor(0xF80));
/// ```
pub fn snap(physical: &PhysicalPalette, hsv: Hsv) -> HwColor {
    physical.nearest(hsv.to_rgba(255))
}

/// Couleur d'affichage du code aimanté de `hsv` (couleur d'une case de la
/// roue peinte en aplats).
pub fn snapped_rgba(physical: &PhysicalPalette, hsv: Hsv) -> Rgba8 {
    let wanted = hsv.to_rgba(255);
    physical.to_rgba(physical.nearest(wanted)).unwrap_or(wanted)
}

/// Couleur TSV d'une couleur d'affichage `c`, pour y placer la marque de
/// la roue : la teinte d'un gris et la saturation du noir, indéfinies,
/// sont reprises de `previous` (la couleur demandée).
///
/// ```
/// use sprite_core::Rgba8;
/// use sprite_core::color::Hsv;
/// use sprite_hardware::color_wheel::marker_of;
/// let wanted = Hsv { h: 200.0, s: 0.7, v: 0.1 };
/// let m = marker_of(Rgba8::BLACK, wanted);
/// assert_eq!((m.h, m.s, m.v), (200.0, 0.7, 0.0));
/// ```
pub fn marker_of(c: Rgba8, previous: Hsv) -> Hsv {
    let hsv = c.to_hsv();
    Hsv {
        h: if hsv.s == 0.0 { previous.h } else { hsv.h },
        s: if hsv.v == 0.0 { previous.s } else { hsv.s },
        v: hsv.v,
    }
}

/// Position de la marque du code `code` (voir [`marker_of`]) ; `None` si le
/// code n'existe pas dans la palette.
pub fn marker(physical: &PhysicalPalette, code: HwColor, previous: Hsv) -> Option<Hsv> {
    physical.to_rgba(code).map(|c| marker_of(c, previous))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AMIGA: PhysicalPalette = PhysicalPalette::Rgb {
        r_bits: 4,
        g_bits: 4,
        b_bits: 4,
    };
    const MSX2: PhysicalPalette = PhysicalPalette::Rgb {
        r_bits: 3,
        g_bits: 3,
        b_bits: 3,
    };
    const ENTERPRISE: PhysicalPalette = PhysicalPalette::Rgb {
        r_bits: 3,
        g_bits: 3,
        b_bits: 2,
    };
    const VGA: PhysicalPalette = PhysicalPalette::Rgb {
        r_bits: 6,
        g_bits: 6,
        b_bits: 6,
    };

    /// Passe par les positions de la roue (anneau puis carré) pour obtenir
    /// le code d'une couleur TSV, éventuellement arrondies au pixel d'une
    /// roue de rayon `radius` points.
    fn through_wheel(physical: &PhysicalPalette, hsv: Hsv, radius: Option<f32>) -> HwColor {
        let pixel = |p: WheelPoint| match radius {
            // Centre du pixel visé (le pointeur ne vise que des pixels).
            Some(r) => {
                WheelPoint::new(((p.x * r).floor() + 0.5) / r, ((p.y * r).floor() + 0.5) / r)
            }
            None => p,
        };
        let ring = pixel(hue_point(hsv.h));
        assert_eq!(zone(ring), WheelZone::Ring);
        let square = pixel(sv_point(hsv.s, hsv.v));
        assert_eq!(zone(square), WheelZone::Square);
        let start = Hsv {
            h: 0.0,
            s: 0.0,
            v: 0.0,
        };
        let picked = apply(
            apply(start, WheelZone::Ring, ring),
            WheelZone::Square,
            square,
        );
        snap(physical, picked)
    }

    #[test]
    fn every_amiga_colour_is_reachable() {
        let list = AMIGA.enumerate(4096).unwrap();
        assert_eq!(list.len(), 4096);
        for (code, rgb) in list {
            let hsv = rgb.to_hsv();
            assert_eq!(through_wheel(&AMIGA, hsv, None), code, "{rgb:?}");
            // Roue de 200 points de diamètre (taille du dialogue) : chaque
            // couleur reste atteignable en visant le pixel le plus proche.
            assert_eq!(through_wheel(&AMIGA, hsv, Some(100.0)), code, "{rgb:?}");
        }
    }

    #[test]
    fn every_colour_of_smaller_rgb_palettes_is_reachable() {
        for physical in [MSX2, ENTERPRISE] {
            for (code, rgb) in physical.enumerate(4096).unwrap() {
                let hsv = rgb.to_hsv();
                assert_eq!(through_wheel(&physical, hsv, Some(80.0)), code);
            }
        }
    }

    #[test]
    fn snapping_always_returns_an_enumerated_colour() {
        for physical in [AMIGA, MSX2] {
            let list = physical.enumerate(4096).unwrap();
            for h in (0..360).step_by(7) {
                for s in 0..=10 {
                    for v in 0..=10 {
                        let hsv = Hsv {
                            h: h as f32,
                            s: s as f32 / 10.0,
                            v: v as f32 / 10.0,
                        };
                        let code = snap(&physical, hsv);
                        let rgb = snapped_rgba(&physical, hsv);
                        assert!(list.contains(&(code, rgb)), "{hsv:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn zones_centre_and_edges() {
        assert_eq!(zone(WheelPoint::new(0.0, 0.0)), WheelZone::Square);
        // Bords du carré et de l'anneau inclus.
        assert_eq!(
            zone(WheelPoint::new(SQUARE_HALF, -SQUARE_HALF)),
            WheelZone::Square
        );
        assert_eq!(zone(WheelPoint::new(0.0, RING_INNER)), WheelZone::Ring);
        assert_eq!(zone(WheelPoint::new(-1.0, 0.0)), WheelZone::Ring);
        // Entre le carré et l'anneau, et au-delà de l'anneau.
        assert_eq!(zone(WheelPoint::new(0.5, 0.5)), WheelZone::Square);
        assert_eq!(
            zone(WheelPoint::new(SQUARE_HALF + SQUARE_HIT_MARGIN / 2.0, 0.0)),
            WheelZone::Square
        );
        assert_eq!(zone(WheelPoint::new(0.6, 0.45)), WheelZone::Outside);
        assert_eq!(zone(WheelPoint::new(0.0, 0.7)), WheelZone::Outside);
        assert_eq!(zone(WheelPoint::new(0.8, 0.8)), WheelZone::Outside);
        // Le carré, marge comprise, ne touche jamais l'anneau.
        let corner = SQUARE_HALF + SQUARE_HIT_MARGIN;
        assert!(WheelPoint::new(corner, corner).radius() < RING_INNER);
    }

    #[test]
    fn hue_orientation_and_roundtrip() {
        assert_eq!(hue_at(WheelPoint::new(1.0, 0.0)), 0.0);
        assert!((hue_at(WheelPoint::new(0.0, -1.0)) - 90.0).abs() < 1e-4);
        assert!((hue_at(WheelPoint::new(-1.0, 0.0)) - 180.0).abs() < 1e-4);
        assert!((hue_at(WheelPoint::new(0.0, 1.0)) - 270.0).abs() < 1e-4);
        assert_eq!(hue_at(WheelPoint::new(0.0, 0.0)), 0.0);
        assert_eq!(hue_at(WheelPoint::new(1.0, 1e-9)), 0.0);
        for h in 0..360 {
            let back = hue_at(hue_point(h as f32));
            assert!((back - h as f32).abs() < 1e-3, "{h} → {back}");
            assert!((0.0..360.0).contains(&back));
        }
    }

    #[test]
    fn square_roundtrip_and_clamping() {
        for s in 0..=20 {
            for v in 0..=20 {
                let (s, v) = (s as f32 / 20.0, v as f32 / 20.0);
                let (s2, v2) = sv_at(sv_point(s, v));
                assert!((s - s2).abs() < 1e-5 && (v - v2).abs() < 1e-5);
            }
        }
        // Coins : blanc en haut à gauche (s = 0, v = 1), couleur pure en
        // haut à droite, noir en bas.
        assert_eq!(
            sv_point(0.0, 1.0),
            WheelPoint::new(-SQUARE_HALF, -SQUARE_HALF)
        );
        assert_eq!(sv_at(WheelPoint::new(5.0, -5.0)), (1.0, 1.0));
        assert_eq!(sv_at(WheelPoint::new(-5.0, 5.0)), (0.0, 0.0));
        assert_eq!(sv_point(2.0, -1.0), sv_point(1.0, 0.0));
    }

    #[test]
    fn apply_follows_the_starting_zone() {
        let hsv = Hsv {
            h: 10.0,
            s: 0.5,
            v: 0.5,
        };
        // Glissement parti de l'anneau et arrivé au centre : seule la
        // teinte change.
        let ring = apply(hsv, WheelZone::Ring, WheelPoint::new(0.0, -0.3));
        assert!((ring.h - 90.0).abs() < 1e-4 && ring.s == 0.5 && ring.v == 0.5);
        let square = apply(hsv, WheelZone::Square, WheelPoint::new(SQUARE_HALF, 2.0));
        assert_eq!((square.h, square.s, square.v), (10.0, 1.0, 0.0));
        assert_eq!(
            apply(hsv, WheelZone::Outside, WheelPoint::new(0.0, 0.0)),
            hsv
        );
    }

    #[test]
    fn marker_keeps_undefined_components() {
        let wanted = Hsv {
            h: 123.0,
            s: 0.4,
            v: 0.9,
        };
        let grey = marker(&AMIGA, HwColor(0x888), wanted).unwrap();
        assert_eq!(grey.h, 123.0);
        assert_eq!(grey.s, 0.0);
        let black = marker(&AMIGA, HwColor(0), wanted).unwrap();
        assert_eq!((black.h, black.s, black.v), (123.0, 0.4, 0.0));
        let red = marker(&AMIGA, HwColor(0xF00), wanted).unwrap();
        assert_eq!((red.h, red.s, red.v), (0.0, 1.0, 1.0));
        assert_eq!(marker(&AMIGA, HwColor(0x1000), wanted), None);
        // Aller-retour : la marque d'un code aimanté redonne ce code.
        for (code, _) in AMIGA.enumerate(4096).unwrap() {
            let m = marker(&AMIGA, code, wanted).unwrap();
            assert_eq!(snap(&AMIGA, m), code);
        }
    }

    /// Valeurs de la figure « roue des couleurs » du manuel utilisateur
    /// (`docs/user-manual/figures/roue-couleurs.tex`).
    #[test]
    fn manual_figure_vector() {
        let wanted = Hsv {
            h: 30.0,
            s: 0.75,
            v: 0.8,
        };
        let code = snap(&AMIGA, wanted);
        assert_eq!(code, HwColor(0xC83));
        assert_eq!(AMIGA.levels(code), Some([12, 8, 3]));
        assert_eq!(snapped_rgba(&AMIGA, wanted), Rgba8::rgb(204, 136, 51));
        assert_eq!(AMIGA.describe(code), "$C83");
        let m = marker(&AMIGA, code, wanted).unwrap();
        assert!((m.h - 33.333).abs() < 0.01 && (m.s - 0.75).abs() < 1e-4);
        assert!((m.v - 0.8).abs() < 1e-4);
        // Premiers segments de l'anneau (24 segments de 15°, teinte au
        // milieu) et case en haut à droite du carré (teinte 30°).
        let ring = |h: f32| snapped_rgba(&AMIGA, Hsv { h, s: 1.0, v: 1.0 });
        assert_eq!(ring(7.5), Rgba8::rgb(255, 34, 0));
        assert_eq!(ring(22.5), Rgba8::rgb(255, 102, 0));
        assert_eq!(ring(127.5), Rgba8::rgb(0, 255, 34));
        let corner = Hsv {
            h: 30.0,
            s: 15.0 / 16.0,
            v: 15.0 / 16.0,
        };
        assert_eq!(snapped_rgba(&AMIGA, corner), Rgba8::rgb(238, 119, 17));
    }

    #[test]
    fn supported_palettes() {
        assert!(wheel_supported(&AMIGA));
        assert!(wheel_supported(&MSX2));
        assert!(wheel_supported(&VGA));
        assert!(!wheel_supported(&ENTERPRISE), "256 couleurs : la liste");
        assert!(!wheel_supported(&PhysicalPalette::Fixed(&[])));
        assert!(posterized(&AMIGA) && posterized(&MSX2));
        assert!(!posterized(&VGA));
        assert!(!posterized(&PhysicalPalette::Fixed(&[])));
    }

    #[test]
    fn catalogue_palettes_with_a_wheel() {
        // Les machines annoncées dans le manuel : au moins l'Amiga OCS, le
        // MSX2, le CPC Plus et l'Atari STE proposent la roue.
        let mut ids = Vec::new();
        for m in crate::machines() {
            for mode in m.modes {
                let physical = mode
                    .base_palette()
                    .map_or(mode.color.physical(), |(p, _)| p);
                if mode.color.is_indexed() && wheel_supported(&physical) {
                    ids.push(m.id);
                }
            }
        }
        for id in ["amiga-ocs", "msx2", "cpc-plus", "atari-ste"] {
            assert!(ids.contains(&id), "{id} : {ids:?}");
        }
    }
}
