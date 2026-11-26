//! Apple //e — sprites logiciels en haute résolution (HGR, 6 couleurs).
//!
//! Règles (référence `apple2-hgr`, voir `docs/hardware/verification.md`) :
//!
//! - page 1 en **`$2000–$3FFF`**, 192 lignes de **40 octets** dans un ordre
//!   entrelacé : adresse de la ligne `y` = `$2000 + (y mod 8) × $400 +
//!   ((y / 8) mod 8) × $80 + (y / 64) × 40` ;
//! - chaque octet affiche **7 points** (bit 0 = point de gauche) ; le
//!   **bit 7** retarde ces 7 points d'un demi-point et change leur couleur ;
//! - sur un moniteur couleur, la couleur naît du signal NTSC : un point
//!   isolé en colonne paire (absolue) est **violet** (bit 7 = 0) ou **bleu**
//!   (bit 7 = 1), en colonne impaire **vert** ou **orange** ; deux points
//!   allumés voisins donnent du **blanc**, deux points éteints du **noir** ;
//! - l'éditeur décrit l'image en **140 points logiques** de 2 points de
//!   l'écran (colonnes `2x` et `2x + 1`) : noir `00`, blanc `11`, violet ou
//!   bleu = point pair seul, vert ou orange = point impair seul ;
//! - **contrainte** (`Constraint::AppleHgrGroups`) : les points colorés d'un
//!   même octet appartiennent au même groupe (violet/vert si bit 7 = 0,
//!   bleu/orange si bit 7 = 1) ; noir et blanc vont avec les deux ;
//! - 2 octets = 14 points de l'écran = **7 points logiques** : un décalage
//!   d'un seul octet (7 points, nombre impair) échangerait violet et vert ;
//!   la largeur et la position d'un sprite sont donc des multiples de
//!   7 points logiques ;
//! - couleurs affichées : palette NTSC de MAME (`apple2_palette`, « Apple II
//!   Video Display Theory »). L'affichage réel présente des **franges** aux
//!   transitions de couleur, que l'éditeur ne montre pas.
//!
//! Sources : *Apple IIe Technical Reference Manual* (Apple, 1985),
//! *Understanding the Apple IIe* (J. Sather, 1985), code de MAME 0.264
//! (`src/mame/apple/apple2video.cpp`, `hgr_update`, `artifact_color_lut`).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};

const fn c(code: u32, name: &'static str, r: u8, g: u8, b: u8) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::rgb(r, g, b),
    }
}

/// Palette physique de la haute résolution : 6 couleurs (valeurs RVB de
/// MAME : noir, violet « Purple », vert « Light Green », bleu « Medium
/// Blue », orange, blanc).
pub const PALETTE: &[PaletteColor] = &[
    c(0, "noir", 0x00, 0x00, 0x00),
    c(1, "violet", 0xE6, 0x28, 0xFF),
    c(2, "vert", 0x19, 0xD7, 0x00),
    c(3, "bleu", 0x19, 0x90, 0xFF),
    c(4, "orange", 0xE6, 0x6F, 0x00),
    c(5, "blanc", 0xFF, 0xFF, 0xFF),
];

/// Codes des 6 couleurs (index = code).
const HGR_CODES: [u32; 6] = [0, 1, 2, 3, 4, 5];

/// Groupe et point allumé d'une couleur HGR : `None` pour le noir et le
/// blanc (compatibles avec les deux groupes), sinon `(bit 7, point
/// impair)` : violet `(false, false)`, vert `(false, true)`, bleu
/// `(true, false)`, orange `(true, true)`.
pub fn hgr_group(code: u32) -> Option<(bool, bool)> {
    match code {
        1 => Some((false, false)),
        2 => Some((false, true)),
        3 => Some((true, false)),
        4 => Some((true, true)),
        _ => None,
    }
}

/// Octet (relatif au début de la ligne du sprite) qui porte le point allumé
/// d'une couleur au point logique `x` : point de l'écran `2x` (pair) ou
/// `2x + 1` (impair), divisé par 7.
pub fn hgr_byte_of(x: u32, odd: bool) -> u32 {
    (2 * x + u32::from(odd)) / 7
}

/// Adresse de la ligne `y` (0–191) de la page 1.
pub fn hgr_line_address(y: u32) -> u32 {
    0x2000 + (y % 8) * 0x400 + (y / 8 % 8) * 0x80 + (y / 64) * 40
}

/// Modes de l'Apple //e.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-hgr",
    name: "Logiciel, haute résolution (140×192 points logiques, 6 couleurs)",
    kind: SpriteKind::Software,
    screen: Some(Size::new(140, 192)),
    pixel_aspect: PixelAspect::WIDE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Fixed(PALETTE),
        max_entries: 6,
        rule: PaletteRule::Fixed(&HGR_CODES),
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Aligned {
        width_multiple: 7,
        max: Size::new(140, 192),
    },
    default_size: Size::new(14, 16),
    grid: Size::new(7, 8),
    constraints: &[Constraint::AppleHgrGroups],
    limits: None,
    default_palette: &HGR_CODES,
    support: SupportLevel::NativeExport,
    notes: "Point logique = 2 points de l'écran ; noir, blanc, violet/vert (bit 7 = 0) ou bleu/orange \
            (bit 7 = 1) ; un seul groupe de couleurs par octet de 7 points ; largeur et position par \
            multiples de 7 points logiques (2 octets). Franges de couleur du NTSC non montrées. Ratio \
            approché.",
    references: &["apple2-hgr"],
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hgr_geometry() {
        // Adresses classiques : ligne 1 = $2400, ligne 8 = $2080, ligne 64 =
        // $2028, ligne 191 = $3FD0.
        assert_eq!(hgr_line_address(1), 0x2400);
        assert_eq!(hgr_line_address(8), 0x2080);
        assert_eq!(hgr_line_address(64), 0x2028);
        assert_eq!(hgr_line_address(191), 0x3FD0);
        // Point logique 3 : point pair 6 dans l'octet 0, point impair 7 dans
        // l'octet 1.
        assert_eq!(hgr_byte_of(3, false), 0);
        assert_eq!(hgr_byte_of(3, true), 1);
        assert_eq!(hgr_group(4), Some((true, true)));
        assert_eq!(hgr_group(5), None);
    }
}
