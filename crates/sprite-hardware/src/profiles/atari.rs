//! Atari ST et STE — sprites logiciels en basse et moyenne résolution.
//!
//! Règles (référence `atari-st`, voir `docs/hardware/verification.md`) :
//!
//! - basse résolution : 320×200, 16 couleurs, **4 bitplans entrelacés par
//!   mots de 16 bits** (pour chaque groupe de 16 pixels : mot du plan 0,
//!   plan 1, plan 2, plan 3 ; bit 15 = pixel de gauche), 160 octets par
//!   ligne, 32 000 octets ;
//! - moyenne résolution : 640×200, 4 couleurs, 2 bitplans entrelacés, 160
//!   octets par ligne ; pixels deux fois plus hauts que larges ;
//! - palette : 16 registres en `$FF8240` ; ST : 3 bits par composante
//!   (`0000 0RRR 0GGG 0BBB`, 512 couleurs) ; STE : 4 bits par composante,
//!   chaque quartet stocké avec son bit de poids faible en tête
//!   (`b3 = bit 0`, `b2–b0 = bits 3–1`), 4096 couleurs ;
//! - aucun sprite matériel : affichage logiciel masqué, aucune contrainte
//!   de couleur locale.
//!
//! Le mode haute résolution (640×400 monochrome) reste prévu.

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

/// Palette par défaut de TOS en basse résolution (valeurs ST sur 3 bits).
const ST_LOW_DEFAULT_RGB: [(u32, u32, u32); 16] = [
    (7, 7, 7),
    (7, 0, 0),
    (0, 7, 0),
    (7, 7, 0),
    (0, 0, 7),
    (7, 0, 7),
    (0, 7, 7),
    (5, 5, 5),
    (3, 3, 3),
    (7, 3, 3),
    (3, 7, 3),
    (7, 7, 3),
    (3, 3, 7),
    (7, 3, 7),
    (3, 7, 7),
    (0, 0, 0),
];

const fn st_code((r, g, b): (u32, u32, u32)) -> u32 {
    r << 6 | g << 3 | b
}

/// Sur STE, la valeur ST `v` (3 bits) correspond au niveau 4 bits `2v`.
const fn ste_code((r, g, b): (u32, u32, u32)) -> u32 {
    (r * 2) << 8 | (g * 2) << 4 | (b * 2)
}

const fn build<const N: usize>(ste: bool) -> [u32; N] {
    let mut out = [0u32; N];
    let mut i = 0;
    while i < N {
        out[i] = if ste {
            ste_code(ST_LOW_DEFAULT_RGB[i])
        } else {
            st_code(ST_LOW_DEFAULT_RGB[i])
        };
        i += 1;
    }
    out
}

static ST_LOW_DEFAULT: [u32; 16] = build::<16>(false);
static ST_MED_DEFAULT: [u32; 4] = [
    st_code((7, 7, 7)),
    st_code((7, 0, 0)),
    st_code((0, 7, 0)),
    st_code((0, 0, 0)),
];
static STE_LOW_DEFAULT: [u32; 16] = build::<16>(true);
static STE_MED_DEFAULT: [u32; 4] = [
    ste_code((7, 7, 7)),
    ste_code((7, 0, 0)),
    ste_code((0, 7, 0)),
    ste_code((0, 0, 0)),
];

const ST_RGB: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 3,
    g_bits: 3,
    b_bits: 3,
};
const STE_RGB: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 4,
    g_bits: 4,
    b_bits: 4,
};

const fn mode(
    id: &'static str,
    name: &'static str,
    physical: PhysicalPalette,
    colours: usize,
    screen: Size,
    aspect: PixelAspect,
    default_palette: &'static [u32],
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
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 16,
            max: screen,
        },
        default_size: Size::new(16, 16),
        grid: Size::new(16, 8),
        constraints: &[],
        limits: None,
        default_palette,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Bitplans entrelacés par groupes de 16 pixels : largeur multiple de 16 (export aligné), \
                position libre au pixel près (la routine décale les données). Transparence par masque logiciel."
        ),
        references: &["atari-st"],
        composition: None,
    }
}

/// Modes de l'Atari ST (palette de 512 couleurs).
pub const ST_MODES: &[ModeProfile] = &[
    mode(
        "sw-low",
        ts!("Logiciel, basse résolution (320×200, 16 couleurs parmi 512)"),
        ST_RGB,
        16,
        Size::new(320, 200),
        PixelAspect::SQUARE,
        &ST_LOW_DEFAULT,
    ),
    mode(
        "sw-med",
        ts!("Logiciel, moyenne résolution (640×200, 4 couleurs parmi 512)"),
        ST_RGB,
        4,
        Size::new(640, 200),
        PixelAspect::TALL,
        &ST_MED_DEFAULT,
    ),
];

/// Modes de l'Atari STE (palette de 4096 couleurs).
pub const STE_MODES: &[ModeProfile] = &[
    mode(
        "sw-low",
        ts!("Logiciel, basse résolution (320×200, 16 couleurs parmi 4096)"),
        STE_RGB,
        16,
        Size::new(320, 200),
        PixelAspect::SQUARE,
        &STE_LOW_DEFAULT,
    ),
    mode(
        "sw-med",
        ts!("Logiciel, moyenne résolution (640×200, 4 couleurs parmi 4096)"),
        STE_RGB,
        4,
        Size::new(640, 200),
        PixelAspect::TALL,
        &STE_MED_DEFAULT,
    ),
];

/// Palette par défaut du Falcon en 256 couleurs : 16 couleurs de TOS puis
/// une rampe de gris (codes 6 bits `r << 12 | g << 6 | b`).
const fn build_falcon() -> [u32; 256] {
    let mut out = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        out[i] = if i < 16 {
            let (r, g, b) = ST_LOW_DEFAULT_RGB[i];
            // Valeur ST v (3 bits) → niveau 6 bits 9v (7 → 63).
            (r * 9) << 12 | (g * 9) << 6 | (b * 9)
        } else {
            let g = (i as u32 - 16) * 63 / 239;
            g << 12 | g << 6 | g
        };
        i += 1;
    }
    out
}

static FALCON_DEFAULT: [u32; 256] = build_falcon();

/// Modes de l'Atari Falcon 030 (Videl) : 320×240 sur moniteur VGA (lignes
/// doublées).
///
/// - `sw-256` : 256 couleurs parmi 262 144 (registres de 6 bits par
///   composante, `VsetRGB`), **8 bitplans entrelacés** comme sur l'ST,
///   320 octets par ligne ; mode `VsetScreen` `$113` ;
/// - `sw-tc` : couleur vraie 16 bits **RGB 565** (mot gros-boutiste,
///   `RRRRRGGG GGGBBBBB`), 640 octets par ligne ; mode `$114`.
pub const FALCON_MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "sw-256",
        name: ts!("Logiciel, 320×240, 256 couleurs parmi 262 144 (8 bitplans)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(320, 240)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 6,
                g_bits: 6,
                b_bits: 6,
            },
            max_entries: 256,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 16,
            max: Size::new(320, 240),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(16, 8),
        constraints: &[],
        limits: None,
        default_palette: &FALCON_DEFAULT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "8 bitplans entrelacés par groupes de 16 pixels (largeur multiple de 16), palette VsetRGB 6 bits par composante."
        ),
        references: &["atari-falcon"],
        composition: None,
    },
    ModeProfile {
        id: "sw-tc",
        name: ts!("Logiciel, 320×240, couleur vraie 16 bits (RGB 565)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(320, 240)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Direct {
            r_bits: 5,
            g_bits: 6,
            b_bits: 5,
            alpha: false,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(320, 240),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: &[],
        support: SupportLevel::NativeExport,
        notes: ts!("Un mot gros-boutiste RGB 565 par pixel, masque logiciel."),
        references: &["atari-falcon"],
        composition: None,
    },
];

/// Valeur `VsetRGB` (`$00RRGGBB`, composantes 8 bits) d'un code 6 bits.
pub fn falcon_vsetrgb(code: u32) -> u32 {
    (code >> 12 & 63) << 18 | (code >> 6 & 63) << 10 | (code & 63) << 2
}

/// Mot de palette matériel (`$FF8240 + 2n`) d'un code couleur du profil.
///
/// ST : code `r << 6 | g << 3 | b` (3 bits) → `0000 0RRR 0GGG 0BBB`.
/// STE : code `r << 8 | g << 4 | b` (4 bits) → chaque quartet réordonné
/// (`b3` = bit de poids faible, `b2–b0` = bits 3–1).
pub fn hardware_word(code: u32, ste: bool) -> u16 {
    if ste {
        let nib = |v: u32| ((v & 1) << 3 | (v >> 1) & 7) as u16;
        nib(code >> 8 & 15) << 8 | nib(code >> 4 & 15) << 4 | nib(code & 15)
    } else {
        ((code >> 6 & 7) << 8 | (code >> 3 & 7) << 4 | (code & 7)) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_words() {
        // Blanc ST $777, rouge $700.
        assert_eq!(hardware_word(ST_LOW_DEFAULT[0], false), 0x0777);
        assert_eq!(hardware_word(ST_LOW_DEFAULT[1], false), 0x0700);
        // STE : niveau 14 (= ST 7) → quartet 0111 ; niveau 15 → 1111 ;
        // niveau 1 → 1000.
        assert_eq!(hardware_word(STE_LOW_DEFAULT[0], true), 0x0777);
        assert_eq!(hardware_word(0xF01, true), 0x0F08);
        assert_eq!(hardware_word(0x8_4_2, true), 0x0421);
    }
}
