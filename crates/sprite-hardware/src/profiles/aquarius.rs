//! Mattel Aquarius et Aquarius II — sprites logiciels en **blocs
//! semi-graphiques** (caractères en mosaïque de la ROM).
//!
//! L'Aquarius (Mattel Electronics, 1983) a un Z80 à 3,58 MHz (quartz de
//! 7,159 09 MHz divisé par 2), 4 Ko de RAM interne (`$3000`–`$3FFF`) dont
//! 2 Ko pour l'écran, et un BASIC Microsoft de 8 Ko en ROM (`$0000`–
//! `$1FFF`, versions S1 et S2). L'affichage est **uniquement textuel** :
//! 40 × 25 cellules de 8 × 8 points, un octet de caractère (`$3000` +
//! n) et un octet de couleur (`$3400` + n) par cellule, caractères pris
//! dans une ROM de 2 Ko (`aq2.u5`) **non modifiable** ; ni mode bitmap, ni
//! caractère redéfinissable, ni sprite matériel. Références : section
//! `[aquarius]` de `docs/hardware/verification.md` (MAME 0.264,
//! `src/mame/mattel/aquarius.cpp`, `aquarius_v.cpp`, `aquarius.h`,
//! `src/devices/video/tea1002.cpp`, `src/lib/formats/aquarius_caq.cpp`,
//! `src/devices/bus/aquarius/ram.cpp` ; ROM S1 et S2 désassemblées ; ROM de
//! caractères relevée ; sondes `sprite-verify aquarius`).
//!
//! ## Écran
//!
//! Cellule `n` (0 à 999) = rangée `n / 40`, colonne `n mod 40`. Octet de
//! couleur : **encre** (points à 1 du glyphe) dans les bits 7–4, **papier**
//! (points à 0) dans les bits 3–0 (MAME : `aquarius_pens`, paires
//! `(papier, encre)` = `(c & 15, c >> 4)`). La **cellule 0** (`$3000`,
//! `$3400`) donne aussi le caractère et les couleurs de la **bordure**
//! (MAME : tuiles de bord = `m_videoram[0]`, `m_colorram[0]`). Le BASIC
//! n'écrit du texte que dans les rangées 1 à 24 (colonnes 1 à 38) et
//! `PSET`/`PRESET` dans les rangées 1 à 24 (colonnes 0 à 39) : la
//! rangée 0 reste à la bordure. Les sprites occupent donc les **rangées 1
//! à 24** ; la rangée `r` d'un sprite (0 à 23) est la rangée `r + 1` de
//! l'écran.
//!
//! ## Blocs semi-graphiques
//!
//! Les caractères `$A0`–`$BF` et `$E0`–`$FF` de la ROM sont les 64 motifs
//! d'une cellule de **2 × 3 blocs** : colonnes de 4 points, rangées de **3,
//! 2 et 3** lignes ([`MOSAIC`]). Bits du code (relevés dans la ROM de
//! caractères et dans la table `$1ACA` de `PSET`, ROM S1 et S2) : bloc en
//! haut à gauche = bit 0, en haut à droite = bit 1, milieu = bits 2 et 3,
//! bas à gauche = bit 4, **bas à droite = bit 6** ; les bits 7 et 5 sont à
//! 1 ([`mosaic_code`]). C'est la grille de 80 × 72 blocs de `PSET` (bloc
//! `(x, y)` : cellule `$3028 + 40·(y / 3) + x / 2`). Chaque bloc est encre
//! ou papier : **2 couleurs par cellule**, comme un *color clash*.
//!
//! Les autres glyphes de la ROM (lettres, symboles, traits, cartes à
//! jouer…) ne sont **pas** proposés : les décrire imposerait de recopier la
//! ROM dans le dépôt (voir ADR-099).
//!
//! ## Couleurs
//!
//! 16 couleurs produites par l'encodeur PAL **TEA1002** (MAME :
//! `tea1002_device::color`, luminance, phase et amplitude par index, teinte
//! `m_tint` = −6°, conversion YUV → RVB tronquée). Valeurs RVB : celles que
//! MAME 0.264 calcule (vérifiées par capture) ; le signal réel n'a pas été
//! mesuré. Les codes 0 et 15 donnent le même noir dans MAME.
//!
//! ## Modèles
//!
//! L'**Aquarius II** (Radofin, 1984) a, dans MAME 0.264 (`aquarius2`), la
//! même vidéo (même configuration `aquarius`, même ROM de caractères
//! `aq2.u5`, CRC `e117f57c`), le BASIC S2 en `$0000` et un BASIC étendu de
//! 4 Ko en `$2000` (`aq2_2.rom`, CRC `c95117c6`), que la ROM S2 lance si
//! elle y trouve sa signature (`$0141`), en `$2010` par `$1FE8`. Les
//! sprites, la routine et la cassette sont les mêmes ; ce qui change
//! (désassemblage de `aq2_2.rom` et mesures dans MAME, 2026-12-14) :
//! l'extension garde `$3900`–`$3948` pour elle (sauts en `$390B`, `$390E`,
//! `$393E`, variables en `$3931`–`$3935`), si bien que **`TXTTAB` vaut
//! `$3949`** ([`basic::TXTTAB_II`], posé en `$2036`) ; elle accroche
//! l'interpréteur par le vecteur `$3806` et ajoute dix mots clés, jetons
//! `$CF` à `$D8` ([`basic::EXTENDED_KEYWORDS`]) ; le vecteur de `USR`
//! (`$3804`), les jetons `$80`–`$CA`, la mémoire de l'écran et le haut de
//! la mémoire sont ceux de la S2 (4 Ko sans carte dans MAME). L'Aquarius PAL (`aquariusp`) a la même
//! vidéo à 312 lignes ; l'Aquarius arabe (`aquarius_ar`) a une ROM de
//! caractères de 4 Ko dont la première moitié est identique à `aq2.u5` et
//! la seconde (réglage « Character ROM : (A)rabic ») remplace notamment les
//! mosaïques `$A0`–`$BF` : le mode n'est valable qu'avec le jeu
//! « (G)raphics », celui du démarrage.

use crate::model::*;
use crate::mosaic::MosaicLayout;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

const fn c(code: u32, name: &'static str, rgb: u32) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::from_rgb24(rgb),
    }
}

/// Les 16 couleurs du TEA1002, code = index (valeur des quartets d'encre et
/// de papier). RVB calculés comme MAME 0.264 (`tea1002.cpp`, teinte −6°).
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x000000),
    c(1, ts!("rouge"), 0xC3001B),
    c(2, ts!("vert"), 0x07BF00),
    c(3, ts!("jaune"), 0xC8B907),
    c(4, ts!("bleu"), 0x0006B7),
    c(5, ts!("violet"), 0xB700D1),
    c(6, ts!("bleu-vert clair"), 0x00C6A4),
    c(7, ts!("blanc"), 0xFFFFFF),
    c(8, ts!("gris clair"), 0xBFBFBF),
    c(9, ts!("bleu-vert"), 0x40A695),
    c(10, ts!("magenta"), 0x832790),
    c(11, ts!("bleu foncé"), 0x050D68),
    c(12, ts!("jaune clair"), 0xB9B156),
    c(13, ts!("vert clair"), 0x3B972E),
    c(14, ts!("rouge foncé"), 0x7E192A),
    c(15, ts!("noir (code 15)"), 0x000000),
];

/// Palette physique de l'Aquarius.
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Mémoire des caractères de l'écran (`$3000`–`$33E7`, 1 000 octets).
pub const SCREEN_RAM: u16 = 0x3000;
/// Mémoire des couleurs (`$3400`–`$37E7`) : encre bits 7–4, papier
/// bits 3–0.
pub const COLOR_RAM: u16 = 0x3400;
/// Colonnes de l'écran.
pub const COLUMNS: u32 = 40;
/// Rangées de l'écran (la rangée 0 porte la cellule de la bordure).
pub const ROWS: u32 = 25;
/// Rangées offertes aux sprites (rangées 1 à 24 de l'écran, comme `PSET`).
pub const SPRITE_ROWS: u32 = 24;
/// Première rangée de l'écran offerte aux sprites.
pub const FIRST_ROW: u32 = 1;
/// Adresse de la cellule (colonne 0, rangée 1) : origine des sprites.
pub const SPRITE_ORIGIN: u16 = SCREEN_RAM + 40;

/// Découpage des cellules semi-graphiques : 8 × 8 points, 2 colonnes de 4,
/// rangées de 3, 2 et 3 lignes.
pub const MOSAIC: MosaicLayout = MosaicLayout {
    cell: Size::new(8, 8),
    columns: &[4, 4],
    rows: &[3, 2, 3],
};

/// Bit du code de caractère de chaque bloc (ordre de
/// [`MosaicLayout::block_rects`] : haut gauche, haut droite, milieu gauche,
/// milieu droite, bas gauche, bas droite) ; table `$1ACA` de `PSET`.
pub const MOSAIC_BITS: [u8; 6] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x40];

/// Bits toujours à 1 d'un code semi-graphique (`$A0`).
pub const MOSAIC_BASE: u8 = 0xA0;

/// Code du caractère semi-graphique d'un motif (bit `k` = bloc `k` allumé,
/// voir [`MOSAIC_BITS`]).
///
/// ```
/// use sprite_hardware::profiles::aquarius::{mosaic_code, mosaic_pattern};
/// assert_eq!(mosaic_code(0), 0xA0);       // cellule vide
/// assert_eq!(mosaic_code(0b11_1111), 0xFF); // cellule pleine
/// assert_eq!(mosaic_code(0b10_0000), 0xE0); // bloc en bas à droite
/// assert_eq!(mosaic_pattern(0xB5), Some(0b01_0101));
/// assert_eq!(mosaic_pattern(0x41), None);   // lettre « A »
/// ```
pub const fn mosaic_code(pattern: u8) -> u8 {
    let mut code = MOSAIC_BASE;
    let mut k = 0;
    while k < 6 {
        if pattern & (1 << k) != 0 {
            code |= MOSAIC_BITS[k];
        }
        k += 1;
    }
    code
}

/// Motif d'un code semi-graphique (`None` si le code n'en est pas un).
pub const fn mosaic_pattern(code: u8) -> Option<u8> {
    if code & MOSAIC_BASE != MOSAIC_BASE {
        return None;
    }
    let mut pattern = 0;
    let mut k = 0;
    while k < 6 {
        if code & MOSAIC_BITS[k] != 0 {
            pattern |= 1 << k;
        }
        k += 1;
    }
    Some(pattern)
}

/// Octet de couleur d'une cellule : encre (0 à 15) dans les bits 7–4,
/// papier dans les bits 3–0.
pub const fn color_byte(ink: u8, paper: u8) -> u8 {
    ((ink & 15) << 4) | (paper & 15)
}

/// État et adresses du BASIC (ROM S1 et S2 désassemblées ; relevés dans
/// MAME par `sprite-verify aquarius`).
pub mod basic {
    /// Octet de couleur écrit par `CLS` (`$1E45`) : encre noire, papier
    /// bleu-vert clair (6).
    pub const CLS_COLOR: u8 = 0x06;
    /// Pointeur `TXTTAB` (début du programme BASIC), 2 octets.
    pub const TXTTAB_PTR: u16 = 0x384F;
    /// Pointeur `VARTAB` (fin du programme, début des variables).
    pub const VARTAB_PTR: u16 = 0x38D6;
    /// Haut de la mémoire trouvé au démarrage (dernier octet de RAM).
    pub const MEMSIZE_PTR: u16 = 0x38AD;
    /// `TXTTAB` de la ROM **S2** (`$0187` + `$4C` : initialisé à `$3901`).
    pub const TXTTAB_S2: u16 = 0x3901;
    /// `TXTTAB` de la ROM **S1** : `$38FA`.
    pub const TXTTAB_S1: u16 = 0x38FA;
    /// `TXTTAB` de l'**Aquarius II** : le BASIC étendu (`aq2_2.rom`, `$2036`)
    /// garde `$3900`–`$3948` pour ses variables et range un `$00` en `$3948`
    /// avant le programme ; mesuré dans MAME (`aquarius2`). C'est le plus haut
    /// des trois : il borne la taille des programmes chargés.
    pub const TXTTAB_II: u16 = 0x3949;
    /// Premier jeton des mots clés du BASIC étendu de l'Aquarius II.
    pub const EXTENDED_FIRST_TOKEN: u8 = 0xCF;
    /// Mots clés ajoutés par le BASIC étendu de l'Aquarius II (table en
    /// `$20B1` de `aq2_2.rom`) : le mot d'indice `k` devient le jeton
    /// [`EXTENDED_FIRST_TOKEN`] `+ k` (relevé dans MAME après la frappe d'une
    /// ligne qui les contient tous). Ils n'existent pas sur l'Aquarius S1/S2.
    pub const EXTENDED_KEYWORDS: [&str; 10] = [
        "XOR", "EDIT", "LOCATE", "MENU", "CLS", "LINE", "CIRCLE", "GET", "PUT", "DRAW",
    ];
    /// Saut de `USR` : `$3803` contient `JP adresse` (`USR` saute en
    /// `$3803`, table des fonctions en `$0215`) ; l'adresse est en `$3804`
    /// (14340) et `$3805` (14341).
    pub const USR_JUMP: u16 = 0x3803;
    /// Adresse de la routine de `USR` (poids faible, puis fort en +1).
    pub const USR_ADDRESS: u16 = 0x3804;
}

const NOTES_BLOCKS: &str = ts!(
    "Écran texte de 40×25 cellules de 8×8 points, caractères de la ROM non modifiables : un sprite est \
    fait de caractères semi-graphiques ($A0–$BF, $E0–$FF : 2×3 blocs, colonnes de 4 points, rangées de \
    3, 2 et 3 lignes), chaque bloc uni, encre ou papier (2 couleurs parmi 16 par cellule, octet de \
    couleur en $3400). Cellule entièrement opaque ou transparente ; positionnement à la cellule près, \
    rangées 1 à 24 (la cellule 0 donne la bordure). Couleurs calculées comme MAME (TEA1002), non \
    mesurées. Ratio des pixels : 12:7 (point de 1/7,159 µs en NTSC) ; ≈ 2:1 en PAL."
);

const RULES: &[Constraint] = &[
    Constraint::ColorsPerBlock {
        block: Size::new(8, 8),
        max: 2,
    },
    Constraint::UniformBlockMask {
        block: Size::new(8, 8),
    },
    Constraint::Mosaic(MOSAIC),
];

/// Palette proposée : les 16 couleurs dans l'ordre des codes.
const DEFAULT_PALETTE: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Écran offert aux sprites : 40 × 24 cellules.
pub const SPRITE_SCREEN: Size = Size::new(COLUMNS * 8, SPRITE_ROWS * 8);

/// Mode retenu : blocs semi-graphiques. Point de 1/7,159 09 µs (horloge de
/// MAME : `set_raw(7.15909_MHz_XTAL, …)`) ; en NTSC le point carré est à
/// 135/11 MHz, d'où le ratio exact 12:7.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-blocks",
    name: ts!(
        "Blocs semi-graphiques : logiciel, 320×192 (40×24 cellules de 2×3 blocs), 2 couleurs par cellule parmi 16"
    ),
    kind: SpriteKind::Software,
    screen: Some(SPRITE_SCREEN),
    pixel_aspect: PixelAspect { x: 12, y: 7 },
    color: ColorModel::Indexed {
        physical: PHYSICAL,
        max_entries: 16,
        rule: PaletteRule::Free,
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Cells {
        cell: Size::new(8, 8),
        max: SPRITE_SCREEN,
    },
    default_size: Size::new(16, 16),
    grid: Size::new(8, 8),
    constraints: RULES,
    limits: None,
    default_palette: DEFAULT_PALETTE,
    support: SupportLevel::NativeExport,
    notes: NOTES_BLOCKS,
    references: &["aquarius"],
    composition: None,
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mosaic_codes_cover_the_two_rom_ranges() {
        let mut codes: Vec<u8> = (0..64).map(mosaic_code).collect();
        codes.sort_unstable();
        let expected: Vec<u8> = (0xA0..=0xBF).chain(0xE0..=0xFF).collect();
        assert_eq!(codes, expected);
        for p in 0..64 {
            assert_eq!(mosaic_pattern(mosaic_code(p)), Some(p));
        }
        // Lettres, chiffres, graphismes $80–$9F et $C0–$DF : pas des mosaïques.
        for code in (0u8..0xA0).chain(0xC0..0xE0) {
            assert_eq!(mosaic_pattern(code), None, "{code:#04X}");
        }
    }

    #[test]
    fn colour_byte_and_layout() {
        assert_eq!(color_byte(0, 6), basic::CLS_COLOR);
        assert_eq!(color_byte(7, 1), 0x71);
        assert_eq!(SPRITE_ORIGIN, 0x3028);
        assert_eq!(PALETTE.len(), 16);
        assert!(MOSAIC.is_consistent());
        assert_eq!(MODES[0].screen, Some(Size::new(320, 192)));
    }
}
