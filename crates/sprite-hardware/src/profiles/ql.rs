//! Sinclair QL — sprites logiciels en MODE 4 et MODE 8 (ZX8301).
//!
//! Règles (référence `ql-screen`, voir `docs/hardware/verification.md`) :
//!
//! - écran de **32 Ko en `$20000`**, 256 lignes de **128 octets** ; le mode
//!   est choisi par le bit 3 du registre `MC_STAT` (`$18063`, écriture
//!   seule) : 0 = MODE 4, 1 = MODE 8 ;
//! - **MODE 4** : 512×256, 4 couleurs fixes (noir, rouge, vert, blanc) ;
//!   chaque mot de 16 bits porte **8 points** : octet pair (adresse paire) =
//!   bits **verts**, octet impair = bits **rouges**, bit 7 = point de
//!   gauche ; vert + rouge = blanc ;
//! - **MODE 8** : 256×256, 8 couleurs fixes ; chaque mot porte **4 points**
//!   par paires de bits : octet pair = (vert, clignotement), octet impair =
//!   (rouge, bleu), paire de poids fort = point de gauche ; couleur =
//!   `G × 4 + R × 2 + B` (noir, bleu, rouge, magenta, vert, cyan, jaune,
//!   blanc) ;
//! - le bit de **clignotement** (MODE 8) bascule l'état de clignotement pour
//!   la suite de la ligne : l'éditeur ne l'utilise pas (les points du sprite
//!   l'écrivent à 0) ;
//! - palette fixe : couleurs à composantes pures (sQLux, `QLcolors`).
//!
//! Sources : *QL Technical Guide* (Sinclair Research, 1984), code de sQLux
//! (`src/SDL2screen.c`, `emulatorUpdatePixelBufferQL` ; `QL_hardware.c`,
//! `SetDisplay`).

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

/// Palette physique : les 8 couleurs du QL, code `G × 4 + R × 2 + B`.
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x00, 0x00, 0x00),
    c(1, ts!("bleu"), 0x00, 0x00, 0xFF),
    c(2, ts!("rouge"), 0xFF, 0x00, 0x00),
    c(3, ts!("magenta"), 0xFF, 0x00, 0xFF),
    c(4, ts!("vert"), 0x00, 0xFF, 0x00),
    c(5, ts!("cyan"), 0x00, 0xFF, 0xFF),
    c(6, ts!("jaune"), 0xFF, 0xFF, 0x00),
    c(7, ts!("blanc"), 0xFF, 0xFF, 0xFF),
];

/// Couleurs du MODE 4 (index 0–3) : noir, rouge, vert, blanc.
const MODE4_CODES: [u32; 4] = [0, 2, 4, 7];
/// Couleurs du MODE 8 (index = code).
const MODE8_CODES: [u32; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// Mode logiciel : `width` = 512 (MODE 4) ou 256 (MODE 8).
const fn mode(id: &'static str, name: &'static str, mode8: bool) -> ModeProfile {
    let width = if mode8 { 256 } else { 512 };
    let codes: &'static [u32] = if mode8 { &MODE8_CODES } else { &MODE4_CODES };
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(width, 256)),
        pixel_aspect: if mode8 {
            PixelAspect::SQUARE
        } else {
            PixelAspect::TALL
        },
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: codes.len(),
            rule: PaletteRule::Fixed(codes),
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: if mode8 { 4 } else { 8 },
            max: Size::new(width, 256),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(if mode8 { 4 } else { 8 }, 8),
        constraints: &[],
        limits: None,
        default_palette: codes,
        support: SupportLevel::NativeExport,
        notes: if mode8 {
            ts!(
                "4 points par mot : octet pair = (vert, clignotement), octet impair = (rouge, bleu) ; 8 couleurs \
             fixes ; le clignotement n'est pas utilisé (écrit à 0) ; position au mot près (4 points). Ratio \
             de pixel approché."
            )
        } else {
            ts!(
                "8 points par mot : octet pair = vert, octet impair = rouge ; 4 couleurs fixes (noir, rouge, \
             vert, blanc) ; position au mot près (8 points). Ratio de pixel approché."
            )
        },
        references: &["ql-screen"],
        composition: None,
    }
}

/// Modes du Sinclair QL.
pub const MODES: &[ModeProfile] = &[
    mode(
        "sw-mode4",
        ts!("Logiciel, MODE 4 (512×256, 4 couleurs)"),
        false,
    ),
    mode(
        "sw-mode8",
        ts!("Logiciel, MODE 8 (256×256, 8 couleurs)"),
        true,
    ),
];

/// Points par mot de 16 bits (8 en MODE 4, 4 en MODE 8), `None` hors du QL.
pub fn pixels_per_word(mode_id: &str) -> Option<u32> {
    match mode_id {
        "sw-mode4" => Some(8),
        "sw-mode8" => Some(4),
        _ => None,
    }
}

/// Valeur du registre `MC_STAT` (`$18063`) d'un mode : bit 3 = MODE 8.
pub fn mc_stat(mode_id: &str) -> Option<u8> {
    match mode_id {
        "sw-mode4" => Some(0x00),
        "sw-mode8" => Some(0x08),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_palette() {
        assert_eq!(PALETTE.len(), 8);
        // Code G×4 + R×2 + B : 6 = jaune (vert + rouge).
        assert_eq!(PALETTE[6].rgb, Rgba8::rgb(255, 255, 0));
        assert_eq!(pixels_per_word("sw-mode4"), Some(8));
        assert_eq!(mc_stat("sw-mode8"), Some(8));
        for m in MODES {
            let w = m.screen.unwrap().width;
            assert_eq!(w / pixels_per_word(m.id).unwrap() * 2, 128, "{}", m.id);
        }
    }
}
