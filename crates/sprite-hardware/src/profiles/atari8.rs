//! Atari 600XL et 800XL (ANTIC + GTIA) — sprites matériels (joueurs du
//! *Player/Missile Graphics*) et sprites logiciels en mode bitmap.
//!
//! Machine `atari-xl` (à ne pas confondre avec l'Atari ST de
//! [`super::atari`]). Règles (référence `atari8` : section `[atari8]` de
//! `docs/hardware/verification.md` ; *Altirra Hardware Reference Manual*,
//! édition du 2026-01-02, ch. 4 et 6 ; code de MAME 0.264 :
//! `src/mame/atari/gtia.cpp`, `antic.cpp`, `atari400.cpp` ; *Mapping the
//! Atari* pour les registres fantômes de l'OS) :
//!
//! ## Couleurs
//!
//! Un registre de couleur du GTIA vaut `teinte × 16 + luminance` : 16 teintes
//! (bits 7–4) et 8 luminances (bits 3–1) ; le bit 0 n'est pas câblé dans les
//! modes CTIA (seuls les modes GTIA 9 à 11, non proposés, emploient 16
//! luminances). Palette physique : **128 couleurs**, code = valeur **paire**
//! du registre (0, 2, …, 254). Couleurs d'affichage : celles de MAME 0.264
//! (`atari_colors`, « Phase Shift 26.2 », NTSC ; le même tableau sert au
//! pilote PAL), prises aux index pairs. MAME emploie aussi les 128 valeurs
//! impaires (16 luminances partout) : l'éditeur ne les écrit jamais.
//!
//! ## Joueurs (sprites matériels)
//!
//! - 4 **joueurs** de 8 pixels de large, un octet par ligne (bit 7 = pixel
//!   de gauche, 1 = couleur du joueur, 0 = transparent), sur **toute la
//!   hauteur** de l'écran : la hauteur d'un sprite est libre jusqu'aux 240
//!   lignes où ANTIC lit les données (lignes 8 à 247) ;
//! - une couleur par joueur (`COLPM0`–`COLPM3`, `$D012`–`$D015` ; ombres
//!   de l'OS 704–707) ; position horizontale `HPOSP0`–`3` (`$D000`–`$D003`)
//!   en **horloges couleur** (le champ de jeu normal commence en 48) ;
//!   largeur `SIZEP0`–`3` (`$D008`–`$D00B`) : 00 = ×1, 01 = ×2, 11 = ×4 ;
//! - mémoire (`PMBASE`, `$D407`) : en résolution **simple ligne** (bit 4
//!   de `DMACTL` à 1), bloc de 2 Ko aligné, missiles en `+$300`, joueur
//!   `n` en `+$400 + $100·n`, l'octet `k` étant affiché sur la ligne de
//!   balayage `k` ; en **double ligne**, bloc de 1 Ko, missiles en `+$180`,
//!   joueur `n` en `+$200 + $80·n`, octet `k` sur les lignes `2k` et
//!   `2k + 1` (MAME `antic.cpp`, `RDPMGFXS`/`RDPMGFXD`) ;
//! - 4 **missiles** de 2 pixels (`GRAFM`, missile `n` dans les bits
//!   `2n + 1`–`2n`), de la couleur de leur joueur ; avec le bit 4 de
//!   `PRIOR` (`$D01B`, ombre 623), ils prennent la couleur `COLPF3` : placés
//!   côte à côte (M3 à gauche), ils forment un **cinquième joueur** dont
//!   l'octet a la même disposition qu'un joueur ;
//! - **multicolore** (bit 5 de `PRIOR`) : là où les joueurs 0 et 1 (ou 2
//!   et 3) se recouvrent, la couleur affichée est le **OU** de leurs deux
//!   registres (Altirra HRM, § 6.7) : une paire de joueurs
//!   superposés donne **3 couleurs** et le transparent. MAME 0.264 ne
//!   l'émule pas : il affiche une couleur fixe (`EOR`, stylo `$FF`) dans
//!   la zone commune (`antic.cpp`, `prio_init`) — désaccord consigné ;
//! - priorité entre joueurs fixe : le joueur 0 devant le 1, devant le 2,
//!   devant le 3, devant les missiles (bits 0–3 de `PRIOR` : rang des
//!   joueurs par rapport au champ de jeu).
//!
//! ## Modes bitmap (sprites logiciels)
//!
//! 40 octets par ligne, pixel de gauche dans les bits de poids fort :
//! ANTIC D (GRAPHICS 7) 160×96 et ANTIC E (GRAPHICS 15 de l'OS XL) 160×192,
//! 2 bits par pixel : 00 = `COLBK`, 01 = `COLPF0`, 10 = `COLPF1`, 11 =
//! `COLPF2` (ombres 712, 708, 709, 710), registres **communs à l'écran** ;
//! ANTIC F (GRAPHICS 8) 320×192, 1 bit par pixel : 0 = `COLPF2`, 1 = teinte
//! de `COLPF2` et **luminance** de `COLPF1`. Transparence : **masque
//! binaire** (aucune valeur n'est transparente).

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

const H0: &str = ts!("gris");
const H1: &str = ts!("or");
const H2: &str = ts!("orange");
const H3: &str = ts!("rouge orangé");
const H4: &str = ts!("rose");
const H5: &str = ts!("violet");
const H6: &str = ts!("bleu violet");
const H7: &str = ts!("bleu 1");
const H8: &str = ts!("bleu 2");
const H9: &str = ts!("bleu clair");
const H10: &str = ts!("turquoise");
const H11: &str = ts!("vert bleuté");
const H12: &str = ts!("vert");
const H13: &str = ts!("vert jaune");
const H14: &str = ts!("vert orangé");
const H15: &str = ts!("orange clair");

/// Les 128 couleurs du GTIA : code = valeur paire du registre (teinte × 16 +
/// luminance × 2), nom = teinte (noms des teintes de MAME), couleur
/// d'affichage = stylo de MAME 0.264 de même numéro.
pub const PALETTE: &[PaletteColor] = &[
    c(0x00, H0, 0x000000),
    c(0x02, H0, 0x222222),
    c(0x04, H0, 0x444444),
    c(0x06, H0, 0x666666),
    c(0x08, H0, 0x888888),
    c(0x0A, H0, 0xAAAAAA),
    c(0x0C, H0, 0xCCCCCC),
    c(0x0E, H0, 0xEEEEEE),
    c(0x10, H1, 0x1A0700),
    c(0x12, H1, 0x3C2900),
    c(0x14, H1, 0x5E4B00),
    c(0x16, H1, 0x806D00),
    c(0x18, H1, 0xA28F1A),
    c(0x1A, H1, 0xC4B13C),
    c(0x1C, H1, 0xE6D35E),
    c(0x1E, H1, 0xFFF583),
    c(0x20, H2, 0x310000),
    c(0x22, H2, 0x531700),
    c(0x24, H2, 0x753900),
    c(0x26, H2, 0x975B0B),
    c(0x28, H2, 0xB97D2D),
    c(0x2A, H2, 0xDB9F4F),
    c(0x2C, H2, 0xFDC171),
    c(0x2E, H2, 0xFFE39D),
    c(0x30, H3, 0x3E0000),
    c(0x32, H3, 0x600800),
    c(0x34, H3, 0x822A0F),
    c(0x36, H3, 0xA44C31),
    c(0x38, H3, 0xC66E53),
    c(0x3A, H3, 0xE89075),
    c(0x3C, H3, 0xFFB29A),
    c(0x3E, H3, 0xFFD4C6),
    c(0x40, H4, 0x3E0006),
    c(0x42, H4, 0x60001E),
    c(0x44, H4, 0x821F3F),
    c(0x46, H4, 0xA44161),
    c(0x48, H4, 0xC66383),
    c(0x4A, H4, 0xE885A5),
    c(0x4C, H4, 0xFFA7CB),
    c(0x4E, H4, 0xFFC9EF),
    c(0x50, H5, 0x320038),
    c(0x52, H5, 0x540050),
    c(0x54, H5, 0x761D70),
    c(0x56, H5, 0x983F92),
    c(0x58, H5, 0xBA61B4),
    c(0x5A, H5, 0xDC83D6),
    c(0x5C, H5, 0xFEA5E4),
    c(0x5E, H5, 0xFFC7EE),
    c(0x60, H6, 0x1B005F),
    c(0x62, H6, 0x3D0077),
    c(0x64, H6, 0x5F2299),
    c(0x66, H6, 0x8144BB),
    c(0x68, H6, 0xA366DD),
    c(0x6A, H6, 0xC588ED),
    c(0x6C, H6, 0xE7AAED),
    c(0x6E, H6, 0xFFCCF0),
    c(0x70, H7, 0x000072),
    c(0x72, H7, 0x210D8E),
    c(0x74, H7, 0x432FB0),
    c(0x76, H7, 0x6551D2),
    c(0x78, H7, 0x8773F4),
    c(0x7A, H7, 0xA995F9),
    c(0x7C, H7, 0xCBB7F9),
    c(0x7E, H7, 0xEDD9F9),
    c(0x80, H8, 0x000065),
    c(0x82, H8, 0x051D8E),
    c(0x84, H8, 0x273FB0),
    c(0x86, H8, 0x4961D2),
    c(0x88, H8, 0x6B83F4),
    c(0x8A, H8, 0x8DA5FF),
    c(0x8C, H8, 0xAFC7FF),
    c(0x8E, H8, 0xD1E9FF),
    c(0x90, H9, 0x000D48),
    c(0x92, H9, 0x002F74),
    c(0x94, H9, 0x11519B),
    c(0x96, H9, 0x3373BD),
    c(0x98, H9, 0x5595DF),
    c(0x9A, H9, 0x77B7FF),
    c(0x9C, H9, 0x99D9FF),
    c(0x9E, H9, 0xBBFBFF),
    c(0xA0, H10, 0x001C1C),
    c(0xA2, H10, 0x003E49),
    c(0xA4, H10, 0x056073),
    c(0xA6, H10, 0x278295),
    c(0xA8, H10, 0x49A4B7),
    c(0xAA, H10, 0x6BC6D9),
    c(0xAC, H10, 0x8DE8FB),
    c(0xAE, H10, 0xAFFFFF),
    c(0xB0, H11, 0x00250B),
    c(0xB2, H11, 0x004718),
    c(0xB4, H11, 0x076942),
    c(0xB6, H11, 0x298B64),
    c(0xB8, H11, 0x4BAD86),
    c(0xBA, H11, 0x6DCFA8),
    c(0xBC, H11, 0x8FF1CA),
    c(0xBE, H11, 0xB1FFE6),
    c(0xC0, H12, 0x00270C),
    c(0xC2, H12, 0x004916),
    c(0xC4, H12, 0x156B1A),
    c(0xC6, H12, 0x378D33),
    c(0xC8, H12, 0x59AF55),
    c(0xCA, H12, 0x7BD177),
    c(0xCC, H12, 0x9DF399),
    c(0xCE, H12, 0xBFFFB4),
    c(0xD0, H13, 0x00210A),
    c(0xD2, H13, 0x0A4311),
    c(0xD4, H13, 0x2C6511),
    c(0xD6, H13, 0x4E8711),
    c(0xD8, H13, 0x70A92F),
    c(0xDA, H13, 0x92CB51),
    c(0xDC, H13, 0xB4ED73),
    c(0xDE, H13, 0xD6FF90),
    c(0xE0, H14, 0x051304),
    c(0xE2, H14, 0x273504),
    c(0xE4, H14, 0x495704),
    c(0xE6, H14, 0x6B7904),
    c(0xE8, H14, 0x8D9B1A),
    c(0xEA, H14, 0xAFBD3C),
    c(0xEC, H14, 0xD1DF5E),
    c(0xEE, H14, 0xF3FF80),
    c(0xF0, H15, 0x210200),
    c(0xF2, H15, 0x432400),
    c(0xF4, H15, 0x654600),
    c(0xF6, H15, 0x876800),
    c(0xF8, H15, 0xA98A1D),
    c(0xFA, H15, 0xCBAC3F),
    c(0xFC, H15, 0xEDCE61),
    c(0xFE, H15, 0xFFF087),
];

/// Palette physique du GTIA (128 couleurs).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Codes des 128 couleurs (registre d'une couleur libre).
pub const ALL: &[u32] = &{
    let mut out = [0u32; 128];
    let mut i = 0;
    while i < 128 {
        out[i] = 2 * i as u32;
        i += 1;
    }
    out
};

/// Lignes de balayage où ANTIC lit les données des joueurs et des missiles
/// (8 à 247) : hauteur maximale d'un joueur en résolution simple ligne.
pub const PLAYER_LINES: u32 = 240;

/// Largeur d'un joueur en pixels (horloges couleur à la taille ×1).
pub const PLAYER_WIDTH: u32 = 8;

/// Première ligne de balayage du champ de jeu standard de l'OS (192 lignes
/// après les 24 lignes vides de la liste d'affichage).
pub const PLAYFIELD_FIRST_LINE: u32 = 32;

/// Position horizontale (`HPOS`) du bord gauche du champ de jeu normal.
pub const PLAYFIELD_LEFT_HPOS: u32 = 48;

/// Octets par ligne des modes bitmap (champ de jeu normal, 40 octets).
pub const BYTES_PER_LINE: u32 = 40;

/// Rôles des index d'un joueur : 0 transparent, 1 couleur du joueur
/// (`COLPMn`, propre à chaque sprite).
pub const PLAYER_ROLES: &[SlotRole] = &[SlotRole::Transparent, SlotRole::PerSprite];

/// Registres de couleur communs des modes bitmap à 4 couleurs (index = valeur
/// des 2 bits : `COLBK`, `COLPF0`, `COLPF1`, `COLPF2`), chacun libre parmi
/// les 128 couleurs.
pub const SLOTS4: &[&[u32]] = &[ALL, ALL, ALL, ALL];

/// Géométrie d'un mode bitmap : (pixels par octet, largeur, lignes,
/// instruction ANTIC) ; `None` pour un autre mode.
///
/// ```
/// use sprite_hardware::profiles::atari8::bitmap_of;
/// assert_eq!(bitmap_of("sw-gr15"), Some((4, 160, 192, 0x0E)));
/// assert_eq!(bitmap_of("sw-gr7"), Some((4, 160, 96, 0x0D)));
/// assert_eq!(bitmap_of("sw-gr8"), Some((8, 320, 192, 0x0F)));
/// assert_eq!(bitmap_of("hw-player"), None);
/// ```
pub fn bitmap_of(mode_id: &str) -> Option<(u32, u32, u32, u8)> {
    match mode_id {
        "sw-gr7" => Some((4, 160, 96, 0x0D)),
        "sw-gr15" => Some((4, 160, 192, 0x0E)),
        "sw-gr8" => Some((8, 320, 192, 0x0F)),
        _ => None,
    }
}

/// Vrai pour un mode de joueurs (`hw-player`, `hw-multicolor`).
pub fn is_player_mode(mode_id: &str) -> bool {
    matches!(mode_id, "hw-player" | "hw-multicolor")
}

const PLAYER_LIMITS: HardwareLimits = HardwareLimits {
    max_sprites: Some(4),
    max_per_line: None,
    uniform_size: false,
    or_combine: false,
    notes: ts!(
        "4 joueurs, chacun sur toute la hauteur de l'écran (pas de limite par ligne) ; un cinquième joueur peut \
            être formé des 4 missiles (couleur COLPF3, bit 4 de PRIOR). Largeur ×1, ×2 ou ×4 par joueur (SIZEPn)."
    ),
};

const PAIR_LIMITS: HardwareLimits = HardwareLimits {
    max_sprites: Some(2),
    max_per_line: None,
    uniform_size: false,
    or_combine: false,
    notes: ts!(
        "2 paires de joueurs superposés (0 et 1, 2 et 3) en multicolore (bit 5 de PRIOR, commun à l'écran)."
    ),
};

const fn bitmap_mode(
    id: &'static str,
    name: &'static str,
    screen: Size,
    pixel_aspect: PixelAspect,
    rule: PaletteRule,
    default_palette: &'static [u32],
    notes: &'static str,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(screen),
        pixel_aspect,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: if matches!(rule, PaletteRule::Gtia(_)) {
                2
            } else {
                4
            },
            rule,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any { max: screen },
        default_size: Size::new(16, 16),
        grid: Size::new(if screen.width == 320 { 8 } else { 4 }, 8),
        constraints: &[],
        limits: None,
        default_palette,
        support: SupportLevel::NativeExport,
        notes,
        references: &["atari8"],
        composition: None,
    }
}

/// Modes de l'Atari 600XL et 800XL.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "hw-player",
        name: ts!("Joueur (Player/Missile Graphics) : 8 pixels de large, 1 couleur"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(160, 192)),
        pixel_aspect: PixelAspect::WIDE,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: 2,
            rule: PaletteRule::Roles(PLAYER_ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Aligned {
            width_multiple: PLAYER_WIDTH,
            max: Size::new(PLAYER_WIDTH, PLAYER_LINES),
        },
        default_size: Size::new(8, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: Some(PLAYER_LIMITS),
        default_palette: &[0x00, 0x1A],
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Un octet par ligne (bit 7 = pixel de gauche) : index 0 transparent, index 1 = couleur du joueur (COLPMn, \
                propre au sprite). 8 pixels de large, 1 à 240 lignes (le joueur couvre toute la hauteur de l'écran). \
                Pixel = une horloge couleur × une ligne (affiché deux fois plus large que haut : approximation, non \
                mesurée). Agrandissement ×2/×4 (SIZEPn) et résolution double ligne réglés à l'export."
        ),
        references: &["atari8"],
        composition: None,
    },
    ModeProfile {
        id: "hw-multicolor",
        name: ts!("Paire de joueurs multicolore (OU des couleurs) : 8 pixels, 3 couleurs"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(160, 192)),
        pixel_aspect: PixelAspect::WIDE,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: 4,
            rule: PaletteRule::Gtia(GtiaPalette::PlayerOr),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Aligned {
            width_multiple: PLAYER_WIDTH,
            max: Size::new(PLAYER_WIDTH, PLAYER_LINES),
        },
        default_size: Size::new(8, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: Some(PAIR_LIMITS),
        default_palette: &[0x00, 0x46, 0x88, 0xCE],
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Deux joueurs superposés (0 et 1, ou 2 et 3) avec le bit 5 de PRIOR : index 0 transparent, 1 = joueur pair \
                seul (COLPM), 2 = joueur impair seul, 3 = les deux, couleur = OU des deux registres (calculée par le GTIA, \
                recalculée par l'éditeur). MAME 0.264 affiche une couleur fixe à la place du OU."
        ),
        references: &["atari8"],
        composition: None,
    },
    bitmap_mode(
        "sw-gr7",
        ts!("ANTIC D (GRAPHICS 7) : logiciel, 160×96, 4 couleurs"),
        Size::new(160, 96),
        PixelAspect::SQUARE,
        PaletteRule::Slots(SLOTS4),
        &[0x00, 0x28, 0xCA, 0x94],
        ts!(
            "2 bits par pixel, 40 octets par ligne, pixel de gauche dans les bits 7–6 ; chaque ligne est affichée sur \
                2 lignes de balayage. Index = valeur du pixel : 0 COLBK, 1 COLPF0, 2 COLPF1, 3 COLPF2, registres communs \
                à l'écran (palette par défaut = couleurs de l'OS). Pixel carré (approximation, non mesurée)."
        ),
    ),
    bitmap_mode(
        "sw-gr15",
        ts!("ANTIC E (GRAPHICS 15) : logiciel, 160×192, 4 couleurs"),
        Size::new(160, 192),
        PixelAspect::WIDE,
        PaletteRule::Slots(SLOTS4),
        &[0x00, 0x28, 0xCA, 0x94],
        ts!(
            "2 bits par pixel, 40 octets par ligne, pixel de gauche dans les bits 7–6. Index = valeur du pixel : 0 \
                COLBK, 1 COLPF0, 2 COLPF1, 3 COLPF2, registres communs à l'écran (palette par défaut = couleurs de \
                l'OS). Pixel deux fois plus large que haut (approximation, non mesurée)."
        ),
    ),
    bitmap_mode(
        "sw-gr8",
        ts!("ANTIC F (GRAPHICS 8) : logiciel, 320×192, fond et luminance"),
        Size::new(320, 192),
        PixelAspect::SQUARE,
        PaletteRule::Gtia(GtiaPalette::HiresLuma),
        &[0x94, 0x9A],
        ts!(
            "1 bit par pixel, 40 octets par ligne, bit 7 = pixel de gauche. Index 0 = COLPF2 (fond), index 1 = teinte \
                de COLPF2 et luminance de COLPF1 (calculée par le GTIA : seule la luminance de l'entrée 1 se choisit). \
                Registres communs à l'écran. Pixel carré (approximation, non mesurée ; pas d'artefacts NTSC simulés)."
        ),
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_is_the_even_register_values() {
        assert_eq!(PALETTE.len(), 128);
        for (i, p) in PALETTE.iter().enumerate() {
            assert_eq!(p.code, 2 * i as u32);
        }
        assert_eq!(ALL.len(), 128);
        assert_eq!(ALL[127], 254);
        // Gris : luminance 0 noire, luminance 7 ($0E) = stylo $0E de MAME.
        assert_eq!(PALETTE[0].rgb, Rgba8::rgb(0, 0, 0));
        assert_eq!(PALETTE[7].rgb, Rgba8::rgb(0xEE, 0xEE, 0xEE));
        // $1A, couleur relevée dans la capture de MAME (sonde du 13/12/2026).
        assert_eq!(PALETTE[0x0D].rgb, Rgba8::rgb(196, 177, 60));
    }

    #[test]
    fn modes_and_geometry() {
        assert_eq!(MODES.len(), 5);
        for m in MODES {
            match bitmap_of(m.id) {
                Some((ppb, w, h, _)) => {
                    assert_eq!(m.transparency, Transparency::Mask);
                    assert_eq!(m.screen, Some(Size::new(w, h)));
                    assert_eq!(w / ppb, BYTES_PER_LINE);
                }
                None => {
                    assert!(is_player_mode(m.id));
                    assert_eq!(m.transparency, Transparency::Index(0));
                    assert!(m.size_rule.accepts(Size::new(8, 240)));
                    assert!(!m.size_rule.accepts(Size::new(8, 241)));
                    assert!(!m.size_rule.accepts(Size::new(16, 8)));
                }
            }
        }
    }
}
