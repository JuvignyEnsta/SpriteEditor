//! VDP TMS9918A / TMS9928A / TMS9929A : mode logiciel **Graphic II**
//! (« Screen 2 » du MSX), commun à toutes les machines qui emploient ce
//! circuit.
//!
//! Le mode est défini ici, hors de tout profil de machine, pour être
//! partagé : le Coleco ADAM ([`crate::profiles::adam`], ADR-078), le MSX1
//! (« SCREEN 2 », [`crate::profiles::msx1`]) et le TI-99/4A (« bitmap
//! mode », [`crate::profiles::ti99`]) le proposent tel quel depuis ADR-079 :
//! même mémoire vidéo, mêmes registres ; seuls les accès au VDP diffèrent
//! (ports `$BE`/`$BF` sur l'ADAM, `$98`/`$99` sur MSX, adresses `>8800`,
//! `>8C00` et `>8C02` en mémoire sur le TI-99/4A), et ils ne concernent que
//! les programmes exportés.
//!
//! **Variantes du circuit.** Le mode 2 n'existe que sur les révisions « A »
//! (TMS9918A, 9928A, 9929A) : MAME 0.264 (`tms9928a.cpp`) ne lit le bit M3
//! du registre 0 que si `is_reva` est vrai, faux pour les TMS9918 et 9929
//! d'origine (TI-99/4 sans « A » : « tms9918/9928 has no bitmap mode »,
//! `ti99_4x.cpp`). Le TMS9929A (versions PAL du MSX1 et du TI-99/4A,
//! pilote `ti99_4ae`) ne diffère du TMS9918A que par le balayage à 50 Hz
//! (313 lignes au lieu de 262, bordure du haut plus grande) : mêmes
//! paramètres de révision et de tables (`is_reva`, `is_99`), donc même
//! Graphic II. Le MSX2 Technical Handbook (ch. 4, § 3.5, « GRAPHIC 2 ») le
//! décrit pour le V9938 comme le mode « compatible to SCREEN 2 ».
//!
//! ## Règles (référence `[tms9918-graphic2]`, voir `docs/hardware/verification.md`)
//!
//! Sources : code de MAME 0.264 (`src/devices/video/tms9928a.cpp`, tracé
//! du mode 2 et calcul des masques des registres 3 et 4) ; *ColecoVision
//! Coding Guide* (D. Bienvenu, 2005), chapitre du VDP (registres, « Mode 2 -
//! Graphics II », temps d'accès à la VRAM), qui reprend l'*ADAM Technical
//! Reference Manual* et la fiche technique de TI (*TMS9918A/TMS9928A/TMS9929A
//! Video Display Processors Data Manual*, non relue directement : copie en
//! ligne inaccessible le 2026-12-12).
//!
//! - écran de **256×192** pixels, 32 × 24 cellules de 8×8 ; le mode est
//!   choisi par le bit M3 du registre 0 (bit 1) avec M1 = M2 = 0 dans le
//!   registre 1 ;
//! - la table des noms (768 octets) donne un numéro de motif par cellule ;
//!   le tiers d'écran (8 rangées de cellules) ajoute 256 à ce numéro : la
//!   table des motifs et la table des couleurs ont chacune **6144 octets**
//!   (3 × 256 motifs × 8 octets). MAME : `charcode = nom + ((y >> 6) << 8)`,
//!   motif en `base + (charcode << 3) + (y & 7)`, couleur à la même
//!   position dans la table des couleurs (registres 3 = `$FF` et 4 = `$03` :
//!   tables complètes, masques à `$3FF`) ;
//! - un **segment** est l'octet d'une ligne d'une cellule : **8×1 pixels**.
//!   Bit 7 = pixel de gauche ; un bit à 1 prend la couleur du **quartet
//!   haut** de l'octet de couleur du segment, un bit à 0 celle du **quartet
//!   bas** (MAME : `fg = colour >> 4`, `bg = colour & 15`). D'où **au plus
//!   2 couleurs par segment de 8×1** : c'est la contrainte du mode ;
//! - code de couleur **0 = transparent** : le pixel montre la couleur de
//!   fond (quartet bas du registre 7). Les 15 autres codes sont les couleurs
//!   du VDP ([`crate::profiles::msx1::PALETTE`]). « 16 couleurs » s'entend
//!   donc : 16 codes, dont le transparent, et 2 par segment de 8×1.
//!
//! Avec une table des noms remplie de 0 à 255 dans chaque tiers (ce que
//! font les cartouches d'exemple), le segment de la colonne de cellules `c`
//! (0–31) et de la ligne `y` (0–191) est à l'**offset**
//! `256 × (y / 8) + 8 × c + (y mod 8)` dans les deux tables ([`segment_offset`]).
//!
//! ## Modélisation (ADR-078)
//!
//! Sprite **logiciel** dessiné dans ces deux tables : palette fixe des codes
//! 1 à 15 (le code 0, qui dépend du registre 7, n'est pas proposé) ;
//! transparence par **masque** ; contrainte
//! [`Constraint::ColorsPerBlock`] de 8×1 et 2 couleurs, comme les modes à
//! attributs 8×1 des Thomson (validation, réparation et conversion
//! communes) ; largeur multiple de 8, position horizontale à l'octet près.

use crate::model::*;
use crate::profiles::msx1::PALETTE;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

/// Taille de l'écran en Graphic II.
pub const SCREEN: Size = Size::new(256, 192);

/// Segment de couleur : un octet de motif et un octet de couleur.
pub const SEGMENT: Size = Size::new(8, 1);

/// Octets de la table des motifs et de la table des couleurs du Graphic II
/// (3 tiers de 256 motifs de 8 octets).
pub const TABLE_BYTES: usize = 6144;

/// Couleurs opaques du VDP (codes 1 à 15) : palette physique du Graphic II.
pub const OPAQUE_PALETTE: &[PaletteColor] = PALETTE.split_at(1).1;

/// Codes 1 à 15, dans l'ordre : palette logique imposée.
pub const OPAQUE_CODES: [u32; 15] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

const SEGMENTS: &[Constraint] = &[Constraint::ColorsPerBlock {
    block: SEGMENT,
    max: 2,
}];

/// Offset d'un segment dans la table des motifs (et dans celle des
/// couleurs) quand la table des noms contient 0 à 255 dans chaque tiers :
/// colonne de cellules `column` (0–31), ligne d'écran `line` (0–191).
///
/// ```
/// use sprite_hardware::profiles::tms9918::segment_offset;
/// assert_eq!(segment_offset(0, 0), 0);
/// assert_eq!(segment_offset(1, 0), 8);
/// assert_eq!(segment_offset(0, 7), 7);
/// assert_eq!(segment_offset(0, 8), 256);
/// assert_eq!(segment_offset(31, 191), 6143);
/// ```
pub const fn segment_offset(column: u32, line: u32) -> usize {
    (256 * (line / 8) + 8 * column + line % 8) as usize
}

/// Octet de la table des couleurs : `fg` (bits à 1) dans le quartet haut,
/// `bg` (bits à 0) dans le quartet bas ; codes 0–15.
///
/// ```
/// use sprite_hardware::profiles::tms9918::colour_byte;
/// assert_eq!(colour_byte(15, 4), 0xF4);
/// ```
pub const fn colour_byte(fg: u8, bg: u8) -> u8 {
    (fg & 0x0F) << 4 | (bg & 0x0F)
}

/// Code affiché par un pixel du Graphic II : quartet haut de `colour` si le
/// bit du motif vaut 1, quartet bas sinon ; un quartet nul (transparent)
/// montre la couleur de fond `backdrop` (quartet bas du registre 7), comme
/// le tracé du mode 2 de MAME.
///
/// ```
/// use sprite_hardware::profiles::tms9918::pixel_code;
/// assert_eq!(pixel_code(0x80, 0xF4, 0, 1), 15);
/// assert_eq!(pixel_code(0x80, 0xF4, 1, 1), 4);
/// assert_eq!(pixel_code(0x00, 0x40, 3, 7), 7);
/// ```
pub const fn pixel_code(pattern: u8, colour: u8, bit: u32, backdrop: u8) -> u8 {
    let nibble = if pattern & (0x80 >> bit) != 0 {
        colour >> 4
    } else {
        colour & 0x0F
    };
    if nibble == 0 { backdrop & 0x0F } else { nibble }
}

/// Mode `sw-graphic2` : sprite logiciel masqué dans l'écran bitmap Graphic II
/// (256×192, 2 couleurs par segment de 8×1 parmi les 15 du VDP).
pub const GRAPHIC2: ModeProfile = ModeProfile {
    id: "sw-graphic2",
    name: ts!("Logiciel, Graphic II 256×192 (16 codes de couleur, 2 par segment de 8×1)"),
    kind: SpriteKind::Software,
    screen: Some(SCREEN),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Fixed(OPAQUE_PALETTE),
        max_entries: OPAQUE_CODES.len(),
        rule: PaletteRule::Fixed(&OPAQUE_CODES),
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Aligned {
        width_multiple: 8,
        max: SCREEN,
    },
    default_size: Size::new(16, 16),
    grid: SEGMENT,
    constraints: SEGMENTS,
    limits: None,
    default_palette: &OPAQUE_CODES,
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Codes 1 à 15 : couleurs du VDP ; le code 0 (transparent) montre la couleur de fond du \
        registre 7 et n'est pas proposé : la transparence du sprite est un masque. Au plus 2 couleurs \
        par segment de 8×1 pixels (un octet de la table des motifs, un de la table des couleurs : \
        quartet haut = bits à 1, quartet bas = bits à 0), vérifiées sur les pixels opaques. Sprite \
        affiché à une position multiple de 8 pixels horizontalement, à la ligne près verticalement. \
        Dans un segment recouvert en partie, les pixels conservés de l'écran prennent la couleur du \
        sprite s'ils emploient le quartet qu'il remplace (color clash)."
    ),
    references: &["tms9918-graphic2"],
    composition: None,
};

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{HwColor, Rgba8};

    #[test]
    fn opaque_palette_is_codes_1_to_15_of_the_vdp() {
        assert_eq!(OPAQUE_PALETTE.len(), 15);
        for (p, code) in OPAQUE_PALETTE.iter().zip(OPAQUE_CODES) {
            assert_eq!(p.code, code);
            assert_eq!(p.rgb, PALETTE[code as usize].rgb);
        }
        let physical = PhysicalPalette::Fixed(OPAQUE_PALETTE);
        assert!(!physical.contains(HwColor(0)), "code 0 transparent exclu");
        assert_eq!(
            physical.to_rgba(HwColor(15)),
            Some(Rgba8::rgb(255, 255, 255))
        );
        // Table de MAME (tms9928a.cpp, R. Nabet) : vert moyen et magenta.
        assert_eq!(physical.to_rgba(HwColor(2)), Some(Rgba8::rgb(33, 200, 66)));
        assert_eq!(
            physical.to_rgba(HwColor(13)),
            Some(Rgba8::rgb(201, 91, 186))
        );
    }

    #[test]
    fn segment_offsets_cover_the_tables_once() {
        let mut seen = vec![false; TABLE_BYTES];
        for line in 0..192 {
            for column in 0..32 {
                let o = segment_offset(column, line);
                assert!(!seen[o], "({column}, {line})");
                seen[o] = true;
            }
        }
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn transparent_nibble_shows_the_backdrop() {
        // Bit à 1 et quartet haut nul : fond ; bit à 0 et quartet bas nul :
        // fond.
        assert_eq!(pixel_code(0xFF, 0x05, 0, 9), 9);
        assert_eq!(pixel_code(0x00, 0x50, 7, 9), 9);
        assert_eq!(pixel_code(0x01, 0x5A, 7, 9), 5);
        assert_eq!(pixel_code(0x01, 0x5A, 6, 9), 10);
        assert_eq!(colour_byte(0x1F, 0x12), 0xF2, "quartets masqués");
    }
}
