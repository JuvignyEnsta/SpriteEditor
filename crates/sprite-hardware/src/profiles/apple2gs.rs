//! Apple IIGS — sprites logiciels en super haute résolution 320×200.
//!
//! Règles (référence `iigs-shr`, voir `docs/hardware/verification.md`) :
//!
//! - écran super haute résolution (SHR) en **`$E1:2000`**, 200 lignes de
//!   **160 octets** ; en mode 320, **2 points par octet**, quartet de poids
//!   fort = point de gauche, valeur = index 0–15 dans une palette ;
//! - un octet de contrôle par ligne (**SCB**, `$E1:9D00 + ligne`) : bit 7 =
//!   mode 640, bit 6 = interruption, bit 5 = remplissage (« fill mode »),
//!   bits 3–0 = numéro de palette ;
//! - 16 palettes de 16 couleurs en `$E1:9E00` (32 octets par palette), une
//!   couleur = mot `$0RGB` en petit-boutiste (octet bas `GB`, octet haut
//!   `0R`) : 4096 couleurs ;
//! - le registre **NEWVIDEO** (`$C029`) active la SHR (bit 7) et la mémoire
//!   linéaire (bit 6) ; il doit être écrit **avant** l'image et les palettes
//!   (MAME range la mémoire autrement selon son état au moment de
//!   l'écriture, `auxram0000_w`).
//!
//! Le profil retient la palette 0 pour toutes les lignes, sans
//! remplissage : 16 couleurs parmi 4096 pour l'écran. Le mode 640 (4
//! couleurs par colonne de point) et les palettes par ligne restent prévus.
//!
//! Sources : *Apple IIGS Hardware Reference* (Apple, 1987), code de MAME
//! 0.264 (`src/mame/apple/apple2video.cpp`, `screen_update_GS` ;
//! `apple2gs.cpp`, `auxram0000_w`).

use crate::model::*;
use sprite_core::{Size, Transparency};

/// Palette physique : 12 bits, code `r << 8 | g << 4 | b` (valeur du mot de
/// palette `$0RGB`).
const RGB12: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 4,
    g_bits: 4,
    b_bits: 4,
};

/// Palette standard du mode 320 de QuickDraw II : noir, gris foncé, brun,
/// violet, bleu, vert foncé, orange, rouge, beige, jaune, vert, bleu clair,
/// lilas, pervenche, gris clair, blanc.
const SHR320_DEFAULT: &[u32] = &[
    0x000, 0x777, 0x841, 0x72C, 0x00F, 0x080, 0xF70, 0xD00, 0xFA9, 0xFF0, 0x0E0, 0x4DF, 0xDAF,
    0x78F, 0xCCC, 0xFFF,
];

/// Modes de l'Apple IIGS.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-shr320",
    name: "Logiciel, super haute résolution 320×200 (16 couleurs parmi 4096)",
    kind: SpriteKind::Software,
    screen: Some(Size::new(320, 200)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: RGB12,
        max_entries: 16,
        rule: PaletteRule::Free,
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Aligned {
        width_multiple: 2,
        max: Size::new(320, 200),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(2, 8),
    constraints: &[],
    limits: None,
    default_palette: SHR320_DEFAULT,
    support: SupportLevel::NativeExport,
    notes: "2 points par octet (quartet fort = gauche), 160 octets par ligne en $E1:2000 ; palette 0 \
            ($E1:9E00, mots $0RGB) pour toutes les lignes (SCB à 0) ; position à l'octet près \
            (2 points). Ratio de pixel approché.",
    references: &["iigs-shr"],
}];

/// Points par octet d'un mode du IIGS, `None` hors de ses modes.
pub fn pixels_per_byte(mode_id: &str) -> Option<u32> {
    (mode_id == "sw-shr320").then_some(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shr320_mode() {
        let m = &MODES[0];
        assert_eq!(m.screen, Some(Size::new(320, 200)));
        assert_eq!(m.default_palette.len(), 16);
        // 160 octets par ligne.
        assert_eq!(320 / pixels_per_byte("sw-shr320").unwrap(), 160);
    }
}
