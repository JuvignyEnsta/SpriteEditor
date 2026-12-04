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
//! `sw-shr640` (référence `iigs-640`) : **mode 640** (SCB bit 7), 640×200,
//! 4 points par octet (bits 7–6 = point de gauche) ; la valeur 2 bits d'un
//! point choisit une entrée de la sous-palette de sa position dans
//! l'octet : point 0 → entrées 8–11, point 1 → 12–15, point 2 → 0–3,
//! point 3 → 4–7 ([`shr640_base`], *Apple IIGS Hardware Reference*,
//! table 4-21, suivie par KEGS et Clemens ; **MAME 0.264 attribue 0–3,
//! 4–7, 8–11, 12–15**, désaccord consigné). Le remplissage combiné aux
//! palettes par ligne n'est pas proposé.
//!
//! Sources : *Apple IIGS Hardware Reference* (Apple, 1987), code de MAME
//! 0.264 (`src/mame/apple/apple2video.cpp`, `screen_update_GS` ;
//! `apple2gs.cpp`, `auxram0000_w`).

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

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
pub const MODES: &[ModeProfile] = &[SHR320, SHR320_SCB, SHR320_FILL, SHR640];

/// Super haute résolution 320×200 en mode remplissage (palette 0).
const SHR320_FILL: ModeProfile = ModeProfile {
    id: "sw-shr320-fill",
    name: ts!(
        "Logiciel, super haute résolution 320×200, mode remplissage (index 0 = point de gauche)"
    ),
    constraints: &[Constraint::FillMode],
    notes: ts!(
        "Mode remplissage (SCB bit 5) : un point d'index 0 affiche la couleur du point de gauche, \
            les aplats ne coûtent que leur bord gauche ; l'entrée 0 de la palette n'est jamais \
            affichée. Le premier point opaque de chaque suite doit avoir une couleur (1 à 15). \
            L'export écrit SCB = $20 (remplissage, palette 0) sur les lignes du sprite : le décor de \
            ces lignes passe aussi en remplissage. 2 points par octet, 160 octets par ligne en \
            $E1:2000. Ratio de pixel approché."
    ),
    references: &["iigs-fill", "iigs-shr"],
    composition: None,
    ..SHR320
};

/// Super haute résolution 320×200, une palette par ligne (SCB).
const SHR320_SCB: ModeProfile = ModeProfile {
    id: "sw-shr320-scb",
    name: ts!(
        "Logiciel, super haute résolution 320×200, une palette par ligne (16 palettes, 256 couleurs)"
    ),
    color: ColorModel::Indexed {
        physical: RGB12,
        max_entries: 256,
        rule: PaletteRule::Free,
    },
    constraints: &[Constraint::LinePalette { bank: 16 }],
    default_palette: &SHR320_SCB_DEFAULT,
    notes: ts!(
        "Entrée = palette × 16 + couleur ; une seule palette par ligne (SCB en $E1:9D00 + ligne), \
            dans le sprite comme à l'écran. 2 points par octet, 160 octets par ligne en $E1:2000 ; \
            16 palettes de 16 mots $0RGB en $E1:9E00. L'export écrit le SCB des lignes non vides du \
            sprite. Position à l'octet près (2 points). Ratio de pixel approché."
    ),
    references: &["iigs-scb", "iigs-shr"],
    composition: None,
    ..SHR320
};

/// Super haute résolution 320×200, palette 0 pour toutes les lignes.
const SHR320: ModeProfile = ModeProfile {
    id: "sw-shr320",
    name: ts!("Logiciel, super haute résolution 320×200 (16 couleurs parmi 4096)"),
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
    notes: ts!(
        "2 points par octet (quartet fort = gauche), 160 octets par ligne en $E1:2000 ; palette 0 \
            ($E1:9E00, mots $0RGB) pour toutes les lignes (SCB à 0) ; position à l'octet près \
            (2 points). Ratio de pixel approché."
    ),
    references: &["iigs-shr"],
    composition: None,
};

/// Première entrée de la sous-palette d'un point du mode 640 selon sa
/// colonne (`x mod 4`, position dans l'octet) : 8, 12, 0, 4.
pub const fn shr640_base(x: u32) -> u32 {
    [8, 12, 0, 4][(x % 4) as usize]
}

/// Valeur 2 bits d'un point du mode 640 : position, dans la sous-palette de
/// sa colonne `x`, de la première entrée de même code que l'entrée `v` ;
/// `None` si la couleur manque à cette sous-palette.
pub fn shr640_value(codes: &[sprite_core::HwColor], v: u32, x: u32) -> Option<u32> {
    let code = codes.get(v as usize)?;
    let base = shr640_base(x);
    (0..4).find(|&k| codes.get((base + k) as usize) == Some(code))
}

/// Palette du mode 640 construite à partir des couleurs de chaque classe
/// de colonnes (`columns[k]` : couleurs des points de colonne `x mod 4 =
/// k`) : 4 couleurs par classe (coupe médiane), placées dans la
/// sous-palette de la classe ; une sous-palette sans couleur garde la
/// palette standard.
pub fn shr640_palette(columns: &[Vec<sprite_core::Rgba8>; 4]) -> Vec<sprite_core::HwColor> {
    let mut codes: Vec<sprite_core::HwColor> = SHR640_DEFAULT
        .iter()
        .map(|&c| sprite_core::HwColor(c))
        .collect();
    for (k, colours) in columns.iter().enumerate() {
        let mut counts: std::collections::BTreeMap<u32, (sprite_core::Rgba8, usize)> =
            std::collections::BTreeMap::new();
        for &c in colours {
            let q = RGB12.to_rgba(RGB12.nearest(c)).unwrap_or(c);
            counts.entry(q.to_rgb24()).or_insert((q, 0)).1 += 1;
        }
        let uniq: Vec<(sprite_core::Rgba8, usize)> = counts.into_values().collect();
        let base = shr640_base(k as u32) as usize;
        for (i, code) in crate::quantize::free_palette(RGB12, 4, None, &uniq)
            .into_iter()
            .enumerate()
        {
            codes[base + i] = code;
        }
    }
    codes
}

/// Palette standard du mode 640 de QuickDraw II : noir, bleu, jaune, blanc
/// (entrées 0–3 et 8–11), noir, rouge, vert, blanc (4–7 et 12–15) ; les
/// sous-palettes des points pairs (0 et 2 de l'octet) sont égales, comme
/// celles des points impairs.
const SHR640_DEFAULT: [u32; 16] = [
    0x000, 0x00F, 0xFF0, 0xFFF, 0x000, 0xD00, 0x0E0, 0xFFF, 0x000, 0x00F, 0xFF0, 0xFFF, 0x000,
    0xD00, 0x0E0, 0xFFF,
];

/// Super haute résolution 640×200 (SCB bit 7), palette 0.
const SHR640: ModeProfile = ModeProfile {
    id: "sw-shr640",
    name: ts!("Logiciel, super haute résolution 640×200 (4 couleurs par colonne, sous-palettes)"),
    screen: Some(Size::new(640, 200)),
    pixel_aspect: PixelAspect::TALL,
    size_rule: SizeRule::Aligned {
        width_multiple: 4,
        max: Size::new(640, 200),
    },
    grid: Size::new(4, 8),
    constraints: &[Constraint::Shr640Columns],
    default_palette: &SHR640_DEFAULT,
    notes: ts!(
        "Mode 640 (SCB bit 7) : 4 points par octet (bits 7–6 = gauche), 160 octets par ligne en \
            $E1:2000 ; le point de la colonne x emploie la sous-palette de sa position dans l'octet : \
            x mod 4 = 0 → entrées 8–11, 1 → 12–15, 2 → 0–3, 3 → 4–7 (documentation d'Apple ; MAME \
            attribue 0–3, 4–7, 8–11, 12–15) ; la couleur d'un point doit figurer dans la \
            sous-palette de sa colonne (avec la palette standard, noir et blanc partout, bleu et \
            jaune en colonnes paires, rouge et vert en impaires). Largeur et position multiples \
            de 4 points. L'export \
            écrit SCB = $80 sur les lignes du sprite. Ratio de pixel approché (1:2)."
    ),
    references: &["iigs-640", "iigs-shr"],
    composition: None,
    ..SHR320
};

/// Points par octet d'un mode du IIGS, `None` hors de ses modes.
pub fn pixels_per_byte(mode_id: &str) -> Option<u32> {
    match mode_id {
        "sw-shr320" | "sw-shr320-scb" | "sw-shr320-fill" => Some(2),
        "sw-shr640" => Some(4),
        _ => None,
    }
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
