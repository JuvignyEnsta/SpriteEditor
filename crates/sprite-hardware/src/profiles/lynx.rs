//! Camputers Lynx 48K, 96K et 128K — sprites logiciels sur l'écran
//! graphique à trois plans de bits.
//!
//! Le Lynx n'a **aucun sprite matériel** : les sprites sont dessinés par
//! logiciel dans la mémoire vidéo. Règles (référence `lynx`, voir
//! `docs/hardware/verification.md`, section `[lynx]`) :
//!
//! - **trois plans de bits** (bleu, rouge, vert) d'un bit par pixel, le
//!   pixel de **gauche dans le bit 7** de l'octet ; la couleur d'un pixel est
//!   la combinaison de ses trois bits : **8 couleurs à la fois**, sans
//!   attribut ni bloc ; numéro de couleur du BASIC = bleu + 2 × rouge + 4 ×
//!   vert (0 noir, 1 bleu, 2 rouge, 3 magenta, 4 vert, 5 cyan, 6 jaune, 7
//!   blanc ; routine OUTB des ROM : bit 0 de l'encre → plan bleu, bit 1 →
//!   rouge, bit 2 → vert). Un quatrième plan, le « vert alternatif », peut
//!   être affiché **à la place** du vert (bit 4 du port `$80`) : ce n'est pas
//!   un quatrième bit de couleur ;
//! - **48K et 96K** : 252 lignes de **32 octets** (256 pixels) ; le 6845 est
//!   programmé par la table de la ROM en `$0056` (R1 = 32 caractères, R6 =
//!   63 rangées, R9 = 3 : 4 lignes par rangée) ; plans de 8 Ko, ligne `y` à
//!   `32 × y` ; le processeur écrit le bleu en `$8000`, le rouge et le vert
//!   en `$C000` (variables `$628E`, `$6290`, `$6292` de la ROM) selon le port
//!   `$7F` ;
//! - **128K** : 252 lignes de **64 octets** (512 pixels ; R1 = 64), plans de
//!   16 Ko, ligne `y` à `$100 + 64 × y` (R12:R13 = 64) ; rouge en `$0000`,
//!   bleu en `$4000`, vert en `$8000` (port `$82`) ;
//! - le processeur ne peut **pas lire** la mémoire vidéo depuis un programme
//!   en RAM (la lecture de la vidéo masque la RAM de l'utilisateur) : seule
//!   la ROM peut le faire, ce qui impose de passer par ses routines pour un
//!   sprite masqué (voir `sprite_formats::native::lynx`).
//!
//! Modèle de l'éditeur : palette **imposée** de 8 entrées, index = numéro
//! de couleur du BASIC (codes 0 à 7). La transparence est un **masque
//! binaire** : aucune couleur n'est transparente (le noir est une vraie
//! couleur).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

const fn c(code: u32, name: &'static str, rgb: u32) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::from_rgb24(rgb),
    }
}

/// Les 8 couleurs, code = numéro de couleur du BASIC du Lynx (bit 0 bleu,
/// bit 1 rouge, bit 2 vert). Couleurs d'affichage : celles de MAME
/// (`RGB_3BIT`, composantes 0 ou 255) ; le signal réel n'a pas été mesuré.
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x000000),
    c(1, ts!("bleu"), 0x0000FF),
    c(2, ts!("rouge"), 0xFF0000),
    c(3, ts!("magenta"), 0xFF00FF),
    c(4, ts!("vert"), 0x00FF00),
    c(5, ts!("cyan"), 0x00FFFF),
    c(6, ts!("jaune"), 0xFFFF00),
    c(7, ts!("blanc"), 0xFFFFFF),
];

/// Palette physique du Lynx (8 couleurs).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Palette logique imposée : index = numéro de couleur.
pub const CODES: [u32; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// Lignes affichées (48K, 96K et 128K : 63 rangées de 4 lignes).
pub const LINES: u32 = 252;

/// Octets par ligne du 48K et du 96K (256 pixels).
pub const BYTES_PER_LINE_48K: u32 = 32;

/// Octets par ligne du 128K (512 pixels).
pub const BYTES_PER_LINE_128K: u32 = 64;

/// Numéro du plan de chaque bit de couleur : bit 0 = bleu, bit 1 = rouge,
/// bit 2 = vert (ordre des plans dans le format `lynx-planar`).
pub const PLANES: [&str; 3] = [ts!("bleu"), ts!("rouge"), ts!("vert")];

/// Écran d'un mode du Lynx : (largeur en pixels, octets par ligne) ;
/// `None` pour un mode d'une autre machine.
///
/// ```
/// use sprite_hardware::profiles::lynx::screen_of;
/// assert_eq!(screen_of("sw-48k"), Some((256, 32)));
/// assert_eq!(screen_of("sw-128k"), Some((512, 64)));
/// assert_eq!(screen_of("sw-hr"), None);
/// ```
pub fn screen_of(mode_id: &str) -> Option<(u32, u32)> {
    match mode_id {
        "sw-48k" => Some((8 * BYTES_PER_LINE_48K, BYTES_PER_LINE_48K)),
        "sw-128k" => Some((8 * BYTES_PER_LINE_128K, BYTES_PER_LINE_128K)),
        _ => None,
    }
}

const fn mode(
    id: &'static str,
    name: &'static str,
    width: u32,
    pixel_aspect: PixelAspect,
    notes: &'static str,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(width, LINES)),
        pixel_aspect,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: 8,
            rule: PaletteRule::Fixed(&CODES),
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(width, LINES),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 4),
        constraints: &[],
        limits: None,
        default_palette: &CODES,
        support: SupportLevel::NativeExport,
        notes,
        references: &["lynx"],
        composition: None,
    }
}

/// Modes du Lynx : 48K et 96K (même écran), 128K.
pub const MODES: &[ModeProfile] = &[
    mode(
        "sw-48k",
        ts!("Lynx 48K et 96K : logiciel, 256×252, 8 couleurs (3 plans de bits)"),
        8 * BYTES_PER_LINE_48K,
        PixelAspect::SQUARE,
        ts!(
            "Trois plans de bits (bleu, rouge, vert), 32 octets par ligne, pixel de gauche dans le \
            bit 7 : chaque pixel prend l'une des 8 couleurs, sans attribut. Palette imposée : index = \
            numéro de couleur du BASIC. Position au pixel près ; la routine d'affichage masqué passe par \
            la ROM (seule à pouvoir lire la mémoire vidéo). Ratio de pixel non mesuré (affiché carré)."
        ),
    ),
    mode(
        "sw-128k",
        ts!("Lynx 128K : logiciel, 512×252, 8 couleurs (3 plans de bits)"),
        8 * BYTES_PER_LINE_128K,
        PixelAspect::TALL,
        ts!(
            "Trois plans de bits (bleu, rouge, vert) de 64 octets par ligne, pixel de gauche dans le \
            bit 7 : chaque pixel prend l'une des 8 couleurs, sans attribut. Palette imposée : index = \
            numéro de couleur du BASIC. Pixels deux fois moins larges que sur le 48K pour la même durée \
            de ligne (R0 du 6845 : 95 au lieu de 47) ; affichés deux fois plus hauts que larges \
            (approximation, non mesurée)."
        ),
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_codes_are_basic_colour_numbers() {
        assert_eq!(PALETTE.len(), 8);
        for p in PALETTE {
            // Bit 0 bleu, bit 1 rouge, bit 2 vert (OUTB : plans $628E,
            // $6290, $6292 dans cet ordre).
            let on = |bit: u32| if p.code & bit != 0 { 0xFF } else { 0 };
            assert_eq!(p.rgb, Rgba8::rgb(on(2), on(4), on(1)), "code {}", p.code);
        }
        assert_eq!(CODES.to_vec(), (0..8).collect::<Vec<u32>>());
    }

    #[test]
    fn screens_of_the_two_modes() {
        assert_eq!(MODES.len(), 2);
        for m in MODES {
            let (w, bpl) = screen_of(m.id).unwrap();
            assert_eq!(m.screen, Some(Size::new(w, LINES)));
            assert_eq!(w, 8 * bpl);
            assert_eq!(m.transparency, Transparency::Mask);
        }
        assert_eq!(LINES, 63 * 4);
    }
}
