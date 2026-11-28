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
//! Deux modes : `sw-shr320`, palette 0 pour toutes les lignes (16 couleurs
//! parmi 4096) ; `sw-shr320-scb` (référence `iigs-scb`), **une palette par
//! ligne** : les 16 palettes forment une palette logique de 256 entrées
//! (`palette × 16 + couleur`) et chaque ligne n'emploie qu'une palette
//! (contrainte [`Constraint::LinePalette`], module
//! [`crate::line_palette`]) ; l'export écrit le SCB des lignes du sprite.
//! `sw-shr320-fill` (référence `iigs-fill`) : **mode remplissage** (bit 5
//! du SCB), palette 0 ; l'index 0 affiche la couleur du point de gauche
//! (contrainte [`Constraint::FillMode`], module [`crate::fill`]) ; l'export
//! écrit `SCB = $20` sur les lignes du sprite. Les images « 3200
//! couleurs », qui rechargent les palettes pendant le balayage, relèvent
//! d'une routine synchronisée sur le faisceau et ne sont pas modélisées.
//! Le mode 640 (4 couleurs par colonne de point) reste prévu ; le
//! remplissage combiné aux palettes par ligne n'est pas proposé.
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
const SHR320_DEFAULT: [u32; 16] = [
    0x000, 0x777, 0x841, 0x72C, 0x00F, 0x080, 0xF70, 0xD00, 0xFA9, 0xFF0, 0x0E0, 0x4DF, 0xDAF,
    0x78F, 0xCCC, 0xFFF,
];

/// Palette par défaut du mode à palette par ligne : la palette standard
/// répétée dans les 16 palettes.
const SHR320_SCB_DEFAULT: [u32; 256] = {
    let mut out = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        out[i] = SHR320_DEFAULT[i % 16];
        i += 1;
    }
    out
};

/// Modes de l'Apple IIGS.
pub const MODES: &[ModeProfile] = &[SHR320, SHR320_SCB, SHR320_FILL];

/// Super haute résolution 320×200 en mode remplissage (palette 0).
const SHR320_FILL: ModeProfile = ModeProfile {
    id: "sw-shr320-fill",
    name: "Logiciel, super haute résolution 320×200, mode remplissage (index 0 = point de gauche)",
    constraints: &[Constraint::FillMode],
    notes: "Mode remplissage (SCB bit 5) : un point d'index 0 affiche la couleur du point de gauche, \
            les aplats ne coûtent que leur bord gauche ; l'entrée 0 de la palette n'est jamais \
            affichée. Le premier point opaque de chaque suite doit avoir une couleur (1 à 15). \
            L'export écrit SCB = $20 (remplissage, palette 0) sur les lignes du sprite : le décor de \
            ces lignes passe aussi en remplissage. 2 points par octet, 160 octets par ligne en \
            $E1:2000. Ratio de pixel approché.",
    references: &["iigs-fill", "iigs-shr"],
    ..SHR320
};

/// Super haute résolution 320×200, une palette par ligne (SCB).
const SHR320_SCB: ModeProfile = ModeProfile {
    id: "sw-shr320-scb",
    name: "Logiciel, super haute résolution 320×200, une palette par ligne (16 palettes, 256 couleurs)",
    color: ColorModel::Indexed {
        physical: RGB12,
        max_entries: 256,
        rule: PaletteRule::Free,
    },
    constraints: &[Constraint::LinePalette { bank: 16 }],
    default_palette: &SHR320_SCB_DEFAULT,
    notes: "Entrée = palette × 16 + couleur ; une seule palette par ligne (SCB en $E1:9D00 + ligne), \
            dans le sprite comme à l'écran. 2 points par octet, 160 octets par ligne en $E1:2000 ; \
            16 palettes de 16 mots $0RGB en $E1:9E00. L'export écrit le SCB des lignes non vides du \
            sprite. Position à l'octet près (2 points). Ratio de pixel approché.",
    references: &["iigs-scb", "iigs-shr"],
    ..SHR320
};

/// Super haute résolution 320×200, palette 0 pour toutes les lignes.
const SHR320: ModeProfile = ModeProfile {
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
    default_palette: &SHR320_DEFAULT,
    support: SupportLevel::NativeExport,
    notes: "2 points par octet (quartet fort = gauche), 160 octets par ligne en $E1:2000 ; palette 0 \
            ($E1:9E00, mots $0RGB) pour toutes les lignes (SCB à 0) ; position à l'octet près \
            (2 points). Ratio de pixel approché.",
    references: &["iigs-shr"],
};

/// Points par octet d'un mode du IIGS, `None` hors de ses modes.
pub fn pixels_per_byte(mode_id: &str) -> Option<u32> {
    matches!(mode_id, "sw-shr320" | "sw-shr320-scb" | "sw-shr320-fill").then_some(2)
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
