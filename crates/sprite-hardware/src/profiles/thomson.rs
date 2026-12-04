//! Thomson MO5, TO7, TO7/70 et TO8 — sprites logiciels.
//!
//! Règles (référence `thomson-video`, voir `docs/hardware/verification.md`,
//! établies d'après le code de MAME et de theodore, le désassemblage des
//! moniteurs et des essais dans dcmoto) :
//!
//! - mémoire vidéo : deux banques de 8000 octets (« forme » et « couleur »),
//!   40 octets par ligne, 200 lignes, **bit 7 = pixel de gauche** ; MO5 en
//!   `$0000`, banque choisie par `$A7C0` bit 0 ; TO en `$4000`, banque
//!   choisie par `$E7C3` bit 0 (1 = forme, 0 = couleur) ;
//! - mode attributs (MO5, TO7, TO7/70, TO8 `$E7DC = $00`) : 320×200, un
//!   octet couleur par groupe de **8×1** pixels (couleur de forme pour les
//!   bits à 1, de fond pour les bits à 0) ; MO5 : quartet fort = forme ;
//!   TO7/70 et TO8 : `b7 = /P fond`, `b6 = /P forme`, `b5–b3 = B V R
//!   forme`, `b2–b0 = B V R fond` ; TO7 : 8 couleurs (bit P ignoré) ;
//! - index de couleur : bit 0 = R, bit 1 = V, bit 2 = B, bit 3 = P ;
//! - TO8 : palette EF9369 de 4096 couleurs (16 registres, niveaux non
//!   linéaires), modes « bitmap 4 » (`$21`, 320×200, pixel = 2 × bit
//!   forme plus bit couleur) et « bitmap 16 » (`$7B`, 160×200, quartets :
//!   forme fort, forme faible, couleur fort, couleur faible).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

const fn c(code: u32, name: &'static str, r: u8, g: u8, b: u8) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::rgb(r, g, b),
    }
}

/// Palette fixe des MO5 et TO7/70 (valeurs RVB de dcmoto, gamma par
/// défaut ; MAME publie d'autres valeurs : voir `verification.md`).
pub static PALETTE16: [PaletteColor; 16] = [
    c(0, ts!("noir"), 0x00, 0x00, 0x00),
    c(1, ts!("rouge"), 0xFF, 0x00, 0x00),
    c(2, ts!("vert"), 0x00, 0xFF, 0x00),
    c(3, ts!("jaune"), 0xFF, 0xFF, 0x00),
    c(4, ts!("bleu"), 0x2B, 0x2B, 0xFF),
    c(5, ts!("magenta"), 0xFF, 0x00, 0xFF),
    c(6, ts!("cyan"), 0x2B, 0xFF, 0xFF),
    c(7, ts!("blanc"), 0xFF, 0xFF, 0xFF),
    c(8, ts!("gris"), 0xAA, 0xAA, 0xAA),
    c(9, ts!("rose"), 0xFF, 0xAA, 0xAA),
    c(10, ts!("vert clair"), 0xAA, 0xFF, 0xAA),
    c(11, ts!("jaune clair"), 0xFF, 0xFF, 0xAA),
    c(12, ts!("bleu clair"), 0x2B, 0xAA, 0xFF),
    c(13, ts!("rose parme"), 0xFF, 0xAA, 0xFF),
    c(14, ts!("cyan clair"), 0xAA, 0xFF, 0xFF),
    c(15, ts!("orange"), 0xFF, 0xAA, 0x2B),
];

/// Niveaux de l'EF9369 tels que rendus par dcmoto (mesurés).
pub const EF9369_LEVELS: [u8; 16] = [
    0, 97, 122, 143, 158, 171, 184, 194, 204, 212, 219, 227, 235, 242, 250, 255,
];

const fn ef_colour(code: u32) -> PaletteColor {
    PaletteColor {
        code,
        name: ts!("couleur EF9369"),
        rgb: Rgba8::rgb(
            EF9369_LEVELS[(code & 15) as usize],
            EF9369_LEVELS[(code >> 4 & 15) as usize],
            EF9369_LEVELS[(code >> 8 & 15) as usize],
        ),
    }
}

const fn build_ef() -> [PaletteColor; 4096] {
    let mut out = [ef_colour(0); 4096];
    let mut i = 0;
    while i < 4096 {
        out[i] = ef_colour(i as u32);
        i += 1;
    }
    out
}

/// Palette physique du TO8 : code = `R | V << 4 | B << 8` (4 bits chacun),
/// c'est-à-dire les deux octets écrits dans `$E7DA` : `(V << 4) | R`, puis
/// `B`.
pub static EF9369: [PaletteColor; 4096] = build_ef();

/// Palette du TO8 au démarrage (BIOS), codes `R | V << 4 | B << 8`.
pub static TO8_DEFAULT: [u32; 16] = [
    rgb4(0, 0, 0),
    rgb4(15, 0, 0),
    rgb4(0, 15, 0),
    rgb4(15, 15, 0),
    rgb4(0, 0, 15),
    rgb4(15, 0, 15),
    rgb4(0, 15, 15),
    rgb4(15, 15, 15),
    rgb4(7, 7, 7),
    rgb4(10, 3, 3),
    rgb4(3, 10, 3),
    rgb4(10, 10, 3),
    rgb4(3, 3, 10),
    rgb4(10, 3, 10),
    rgb4(7, 14, 14),
    rgb4(11, 7, 0),
];

/// Code EF9369 à partir des niveaux R, V, B (0–15).
pub const fn rgb4(r: u32, g: u32, b: u32) -> u32 {
    r | g << 4 | b << 8
}

const IDENTITY16: [u32; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

const ATTR8X1: &[Constraint] = &[Constraint::ColorsPerBlock {
    block: Size::new(8, 1),
    max: 2,
}];

// Constructeur `const` des profils statiques de ce module (appelé localement
// six fois) : une structure intermédiaire n'apporterait pas de clarté.
#[allow(clippy::too_many_arguments)]
const fn soft(
    id: &'static str,
    name: &'static str,
    physical: PhysicalPalette,
    colours: usize,
    rule: PaletteRule,
    screen: Size,
    aspect: PixelAspect,
    width_multiple: u32,
    constraints: &'static [Constraint],
    default_palette: &'static [u32],
    notes: &'static str,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(screen),
        pixel_aspect: aspect,
        color: ColorModel::Indexed {
            physical,
            max_entries: colours,
            rule,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple,
            max: screen,
        },
        default_size: Size::new(16, 16),
        grid: if width_multiple == 8 {
            Size::new(8, 1)
        } else {
            Size::new(4, 8)
        },
        constraints,
        limits: None,
        default_palette,
        support: SupportLevel::NativeExport,
        notes,
        references: &["thomson-video"],
        composition: None,
    }
}

/// MO5 : attributs 8×1, 16 couleurs fixes.
pub const MO5_MODES: &[ModeProfile] = &[soft(
    "sw-attr8x1",
    ts!("Logiciel, 320×200, 2 couleurs par groupe de 8×1 (16 couleurs)"),
    PhysicalPalette::Fixed(&PALETTE16),
    16,
    PaletteRule::Fixed(&IDENTITY16),
    Size::new(320, 200),
    PixelAspect::SQUARE,
    8,
    ATTR8X1,
    &IDENTITY16,
    ts!(
        "Octet couleur : quartet fort = forme, quartet faible = fond. Position par octets (8 pixels)."
    ),
)];

/// TO7 (8 couleurs) et TO7/70 (16 couleurs).
pub const TO7_MODES: &[ModeProfile] = &[
    soft(
        "sw-attr8x1-to770",
        ts!("TO7/70 : logiciel, 320×200, 2 couleurs par groupe de 8×1 (16 couleurs)"),
        PhysicalPalette::Fixed(&PALETTE16),
        16,
        PaletteRule::Fixed(&IDENTITY16),
        Size::new(320, 200),
        PixelAspect::SQUARE,
        8,
        ATTR8X1,
        &IDENTITY16,
        ts!(
            "Octet couleur : b7 = /P fond, b6 = /P forme, b5–b3 = B V R forme, b2–b0 = B V R fond."
        ),
    ),
    soft(
        "sw-attr8x1-to7",
        ts!("TO7 : logiciel, 320×200, 2 couleurs par groupe de 8×1 (8 couleurs)"),
        PhysicalPalette::Fixed(PALETTE8),
        8,
        PaletteRule::Fixed(IDENTITY8),
        Size::new(320, 200),
        PixelAspect::SQUARE,
        8,
        ATTR8X1,
        IDENTITY8,
        ts!("Mémoire couleur de 6 bits : 8 couleurs saturées (le bit P n'existe pas)."),
    ),
];

const PALETTE8: &[PaletteColor] = PALETTE16.split_at(8).0;
const IDENTITY8: &[u32] = IDENTITY16.split_at(8).0;

/// TO8 : attributs 8×1, bitmap 4, bitmap 16 (palette de 4096 couleurs).
pub const TO8_MODES: &[ModeProfile] = &[
    soft(
        "sw-attr8x1",
        ts!("Logiciel, 320×200, 2 couleurs par groupe de 8×1 (16 couleurs parmi 4096)"),
        PhysicalPalette::Fixed(&EF9369),
        16,
        PaletteRule::Free,
        Size::new(320, 200),
        PixelAspect::SQUARE,
        8,
        ATTR8X1,
        &TO8_DEFAULT,
        ts!(
            "$E7DC = $00 ; octet couleur comme le TO7/70, index logique i → registre de palette i."
        ),
    ),
    soft(
        "sw-bitmap4",
        ts!("Logiciel, bitmap 4 (320×200, 4 couleurs parmi 4096)"),
        PhysicalPalette::Fixed(&EF9369),
        4,
        PaletteRule::Free,
        Size::new(320, 200),
        PixelAspect::SQUARE,
        8,
        &[],
        TO8_DEFAULT.split_at(4).0,
        ts!("$E7DC = $21 ; pixel = bit forme × 2 + bit couleur. Position par octets (8 pixels)."),
    ),
    soft(
        "sw-bitmap16",
        ts!("Logiciel, bitmap 16 (160×200, 16 couleurs parmi 4096)"),
        PhysicalPalette::Fixed(&EF9369),
        16,
        PaletteRule::Free,
        Size::new(160, 200),
        PixelAspect::WIDE,
        4,
        &[],
        &TO8_DEFAULT,
        ts!(
            "$E7DC = $7B ; 4 pixels par paire d'octets (forme : quartets fort et faible, puis couleur). Position par groupes de 4 pixels."
        ),
    ),
];

/// TO9 / TO9+ : seul le mode attributs (`$E7DC = $00`) est vérifié ; avec
/// les valeurs `$21` et `$7B` du TO8, dcmoto n'affiche pas les modes bitmap
/// attendus sur TO9 (codes du registre à établir).
pub const TO9_MODES: &[ModeProfile] = TO8_MODES.split_at(1).0;

/// Les deux octets EF9369 (`$E7DA`) d'un code `R | V << 4 | B << 8`.
pub fn ef9369_bytes(code: u32) -> [u8; 2] {
    [(code & 0xFF) as u8, (code >> 8 & 15) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes() {
        assert_eq!(EF9369[0xFFF].rgb, Rgba8::rgb(255, 255, 255));
        assert_eq!(EF9369[0x00F].rgb, Rgba8::rgb(255, 0, 0));
        assert_eq!(EF9369[0x070].rgb.g, 194);
        assert_eq!(ef9369_bytes(0xA3B), [0x3B, 0x0A]);
        assert_eq!(PALETTE8.len(), 8);
        assert_eq!(IDENTITY8, &[0, 1, 2, 3, 4, 5, 6, 7]);
        // Palette de démarrage : registre 9 = (R 10, V 3, B 3).
        assert_eq!(TO8_DEFAULT[9], 10 | 3 << 4 | 3 << 8);
    }
}
