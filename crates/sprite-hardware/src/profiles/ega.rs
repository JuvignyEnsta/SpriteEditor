//! PC EGA (IBM Enhanced Graphics Adapter) — sprites logiciels en 4 plans.
//!
//! Règles (référence `pc-ega`, voir `docs/hardware/verification.md`,
//! *IBM Enhanced Graphics Adapter*, Technical Reference, 2 août 1984) :
//!
//! - **mémoire** : quatre plans de bits (C0 à C3) à la même adresse
//!   `A000:0000` ; un pixel = un bit de chaque plan, valeur
//!   `C3 C2 C1 C0` (0 à 15), qui désigne l'un des 16 registres de palette
//!   de l'Attribute Controller. Dans chaque octet, le pixel de **gauche**
//!   est le bit 7. Le processeur choisit les plans écrits par le registre
//!   *Map Mask* (séquenceur, port `3C4h` index 2) et le plan lu par
//!   *Read Map Select* (contrôleur graphique, `3CEh` index 4) ;
//! - **registre de palette** : 6 bits `r g b R V B` (bit 0 bleu, 1 vert,
//!   2 rouge, 3 bleu secondaire, 4 vert secondaire/intensité, 5 rouge
//!   secondaire) ;
//! - **mode 0Dh, 320×200, 16 couleurs** : balayage de télévision (200
//!   lignes). Le moniteur IBM Color Display (5153), comme l'Enhanced Color
//!   Display (5154) dans ce balayage (« identical in color and resolution to
//!   the IBM Color Display »), ne lit que quatre signaux : rouge, vert, bleu
//!   primaires et la broche 6, vert secondaire **lu comme intensité**. Un
//!   registre de palette `v` donne donc la couleur RGBI
//!   `(v & 7) | (bit 4 de v) << 3` ([`rgbi_of_200_line_register`]) : les
//!   registres réordonnent les 16 couleurs de la CGA, sans en ajouter (bits
//!   3 et 5 ignorés). L'éditeur garde la palette du BIOS (registres 00h–07h,
//!   10h–17h : index = code RGBI), voir ADR-069 ;
//! - **mode 10h, 640×350, 16 couleurs parmi 64** : balayage haute
//!   résolution de l'Enhanced Color Display, qui lit les six signaux ; les
//!   16 registres sont libres parmi 64 couleurs (palette du BIOS :
//!   [`DEFAULT_10H`], marron = 14h). Il faut **128 Ko** de mémoire vidéo :
//!   avec la carte de base de 64 Ko, les plans 0/1 et 2/3 sont chaînés et
//!   le mode n'a que 4 couleurs (valeurs 0, 1, 4 et 5 ; table *Color
//!   Mapping* de l'IBM), cas non proposé par l'éditeur ;
//! - aucun sprite matériel ; transparence par **masque logiciel** ;
//! - pixels de rapport 5:6 en 0Dh (comme la CGA en 320×200) ; 1:1,37 en
//!   10h (640×350 en 4:3), affiché 3:4 (approximation : les rapports de
//!   l'éditeur sont des multiplicateurs entiers d'affichage).
//!
//! Format et routine : `sprite_formats::native::ega`.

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

/// Les 64 couleurs du mode 10h : code = valeur du registre de palette
/// `r g b R V B` ; composante = AAh × primaire + 55h × secondaire.
pub const PALETTE64: &[PaletteColor] = &[
    c(0, ts!("rgbRGB 000000"), 0x000000),
    c(1, ts!("rgbRGB 000001"), 0x0000AA),
    c(2, ts!("rgbRGB 000010"), 0x00AA00),
    c(3, ts!("rgbRGB 000011"), 0x00AAAA),
    c(4, ts!("rgbRGB 000100"), 0xAA0000),
    c(5, ts!("rgbRGB 000101"), 0xAA00AA),
    c(6, ts!("rgbRGB 000110"), 0xAAAA00),
    c(7, ts!("rgbRGB 000111"), 0xAAAAAA),
    c(8, ts!("rgbRGB 001000"), 0x000055),
    c(9, ts!("rgbRGB 001001"), 0x0000FF),
    c(10, ts!("rgbRGB 001010"), 0x00AA55),
    c(11, ts!("rgbRGB 001011"), 0x00AAFF),
    c(12, ts!("rgbRGB 001100"), 0xAA0055),
    c(13, ts!("rgbRGB 001101"), 0xAA00FF),
    c(14, ts!("rgbRGB 001110"), 0xAAAA55),
    c(15, ts!("rgbRGB 001111"), 0xAAAAFF),
    c(16, ts!("rgbRGB 010000"), 0x005500),
    c(17, ts!("rgbRGB 010001"), 0x0055AA),
    c(18, ts!("rgbRGB 010010"), 0x00FF00),
    c(19, ts!("rgbRGB 010011"), 0x00FFAA),
    c(20, ts!("rgbRGB 010100"), 0xAA5500),
    c(21, ts!("rgbRGB 010101"), 0xAA55AA),
    c(22, ts!("rgbRGB 010110"), 0xAAFF00),
    c(23, ts!("rgbRGB 010111"), 0xAAFFAA),
    c(24, ts!("rgbRGB 011000"), 0x005555),
    c(25, ts!("rgbRGB 011001"), 0x0055FF),
    c(26, ts!("rgbRGB 011010"), 0x00FF55),
    c(27, ts!("rgbRGB 011011"), 0x00FFFF),
    c(28, ts!("rgbRGB 011100"), 0xAA5555),
    c(29, ts!("rgbRGB 011101"), 0xAA55FF),
    c(30, ts!("rgbRGB 011110"), 0xAAFF55),
    c(31, ts!("rgbRGB 011111"), 0xAAFFFF),
    c(32, ts!("rgbRGB 100000"), 0x550000),
    c(33, ts!("rgbRGB 100001"), 0x5500AA),
    c(34, ts!("rgbRGB 100010"), 0x55AA00),
    c(35, ts!("rgbRGB 100011"), 0x55AAAA),
    c(36, ts!("rgbRGB 100100"), 0xFF0000),
    c(37, ts!("rgbRGB 100101"), 0xFF00AA),
    c(38, ts!("rgbRGB 100110"), 0xFFAA00),
    c(39, ts!("rgbRGB 100111"), 0xFFAAAA),
    c(40, ts!("rgbRGB 101000"), 0x550055),
    c(41, ts!("rgbRGB 101001"), 0x5500FF),
    c(42, ts!("rgbRGB 101010"), 0x55AA55),
    c(43, ts!("rgbRGB 101011"), 0x55AAFF),
    c(44, ts!("rgbRGB 101100"), 0xFF0055),
    c(45, ts!("rgbRGB 101101"), 0xFF00FF),
    c(46, ts!("rgbRGB 101110"), 0xFFAA55),
    c(47, ts!("rgbRGB 101111"), 0xFFAAFF),
    c(48, ts!("rgbRGB 110000"), 0x555500),
    c(49, ts!("rgbRGB 110001"), 0x5555AA),
    c(50, ts!("rgbRGB 110010"), 0x55FF00),
    c(51, ts!("rgbRGB 110011"), 0x55FFAA),
    c(52, ts!("rgbRGB 110100"), 0xFF5500),
    c(53, ts!("rgbRGB 110101"), 0xFF55AA),
    c(54, ts!("rgbRGB 110110"), 0xFFFF00),
    c(55, ts!("rgbRGB 110111"), 0xFFFFAA),
    c(56, ts!("rgbRGB 111000"), 0x555555),
    c(57, ts!("rgbRGB 111001"), 0x5555FF),
    c(58, ts!("rgbRGB 111010"), 0x55FF55),
    c(59, ts!("rgbRGB 111011"), 0x55FFFF),
    c(60, ts!("rgbRGB 111100"), 0xFF5555),
    c(61, ts!("rgbRGB 111101"), 0xFF55FF),
    c(62, ts!("rgbRGB 111110"), 0xFFFF55),
    c(63, ts!("rgbRGB 111111"), 0xFFFFFF),
];

/// Palette physique du mode 10h (64 couleurs).
pub const PHYSICAL64: PhysicalPalette = PhysicalPalette::Fixed(PALETTE64);

/// Palette imposée du mode 0Dh : l'index est le code RGBI (palette du BIOS).
const IDENTITY: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Registres de palette chargés par le BIOS en mode 0Dh (Technical
/// Reference, table des registres de l'Attribute Controller) : l'index
/// `i` y affiche la couleur RGBI `i`.
pub const DEFAULT_0DH: [u8; 16] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17,
];

/// Registres de palette chargés par le BIOS en mode 10h avec plus de
/// 64 Ko (même table) : les 16 couleurs de la CGA, marron compris (14h).
pub const DEFAULT_10H: &[u32] = &[
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x14, 0x07, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F,
];

/// Couleur RGBI (code de la CGA, 0 à 15) produite en balayage 200 lignes
/// par un registre de palette `v` : rouge, vert, bleu primaires (bits 2,
/// 1, 0) et intensité = vert secondaire (bit 4) ; bits 3 et 5 sans effet.
///
/// ```
/// use sprite_hardware::profiles::ega::rgbi_of_200_line_register;
/// assert_eq!(rgbi_of_200_line_register(0x14), 12); // rouge clair
/// assert_eq!(rgbi_of_200_line_register(0x3F), 15); // blanc
/// assert_eq!(rgbi_of_200_line_register(0x28), 0); // bits secondaires seuls : noir
/// ```
pub fn rgbi_of_200_line_register(v: u8) -> u32 {
    u32::from(v & 7) | u32::from(v >> 4 & 1) << 3
}

/// Modes du PC EGA.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "sw-mode0dh",
        name: ts!("Logiciel, mode 0Dh (320×200, 16 couleurs RGBI)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(320, 200)),
        pixel_aspect: PixelAspect { x: 5, y: 6 },
        color: ColorModel::Indexed {
            physical: super::cga::PHYSICAL,
            max_entries: 16,
            rule: PaletteRule::Fixed(IDENTITY),
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(320, 200),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: IDENTITY,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Quatre plans de bits en A000:0000, 40 octets par ligne et par plan, pixel de gauche dans le bit 7. Balayage 200 lignes : les 16 couleurs RGBI de la CGA (palette du BIOS). Masque logiciel, position à l'octet (8 pixels)."
        ),
        references: &["pc-ega"],
        composition: None,
    },
    ModeProfile {
        id: "sw-mode10h",
        name: ts!("Logiciel, mode 10h (640×350, 16 couleurs parmi 64)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(640, 350)),
        pixel_aspect: PixelAspect { x: 3, y: 4 },
        color: ColorModel::Indexed {
            physical: PHYSICAL64,
            max_entries: 16,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(640, 350),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: DEFAULT_10H,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Quatre plans de bits en A000:0000, 80 octets par ligne et par plan ; 16 registres de palette libres parmi 64 couleurs (rgbRGB), moniteur Enhanced Color Display. 128 Ko de mémoire vidéo requis (4 couleurs avec 64 Ko, non proposé). Pixels de 1:1,37 affichés 3:4. Masque logiciel, position à l'octet (8 pixels)."
        ),
        references: &["pc-ega"],
        composition: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::HwColor;

    #[test]
    fn palette64_levels_and_brown() {
        assert_eq!(PHYSICAL64.len(), 64);
        for (i, p) in PALETTE64.iter().enumerate() {
            let v = i as u32;
            assert_eq!(p.code, v);
            let level = |primary: u32, secondary: u32| {
                ((v >> primary & 1) * 0xAA + (v >> secondary & 1) * 0x55) as u8
            };
            assert_eq!(
                p.rgb,
                Rgba8::rgb(level(2, 5), level(1, 4), level(0, 3)),
                "{i}"
            );
        }
        // Marron de la palette du BIOS en 10h.
        assert_eq!(
            PHYSICAL64.to_rgba(HwColor(DEFAULT_10H[6])),
            Some(Rgba8::rgb(0xAA, 0x55, 0x00))
        );
        // Les 16 couleurs par défaut du 10h sont celles de la CGA.
        for (i, &code) in DEFAULT_10H.iter().enumerate() {
            assert_eq!(
                PHYSICAL64.to_rgba(HwColor(code)),
                super::super::cga::PHYSICAL.to_rgba(HwColor(i as u32)),
                "{i}"
            );
        }
    }

    #[test]
    fn bios_palette_of_0dh_is_identity_in_200_lines() {
        for (i, &v) in DEFAULT_0DH.iter().enumerate() {
            assert_eq!(rgbi_of_200_line_register(v), i as u32);
        }
        // Bits secondaires bleu et rouge ignorés, vert secondaire = intensité.
        assert_eq!(rgbi_of_200_line_register(0x08), 0);
        assert_eq!(rgbi_of_200_line_register(0x20), 0);
        assert_eq!(rgbi_of_200_line_register(0x10), 8);
        assert_eq!(rgbi_of_200_line_register(0x2C), 4);
        assert_eq!(rgbi_of_200_line_register(0x16), 14);
    }
}
