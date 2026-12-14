//! Processeur vidéo **Thomson EF9345** : cellules de caractère, jeux de
//! caractères redéfinis en mémoire vidéo, octets d'attributs.
//!
//! L'EF9345 n'a **aucun mode bitmap** : l'écran est une page de 25 rangées
//! (une rangée de service, puis 24 rangées « bulk ») de 40 ou 80 caractères.
//! Un sprite s'y dessine en **redéfinissant des caractères** (jeux « UDS »
//! rangés dans la mémoire vidéo privée de 16 Ko au plus) et en écrivant leurs
//! codes dans la page. Le microprocesseur n'accède pas directement à la
//! mémoire vidéo : il passe par les registres R0 à R7 du circuit (pointeurs
//! R4/R5 et R6/R7, données R1 à R3, commande et état R0).
//!
//! Références (section `[ef9345]` de `docs/hardware/verification.md`) :
//! fiche technique SGS-Thomson *EF9345 — HMOS2 single chip semi-graphic
//! display processor* (mars 1995, 38 pages : « Memory organization »,
//! figures 8 à 11, « 40 char/row character codes », figures 13 à 16,
//! « User defined character generator in memory : DOR register »,
//! figures 21 à 23, tableau 4 des commandes) ; code de MAME 0.264
//! (`src/devices/video/ef9345.cpp`, `bichrome40`, `quadrichrome40`,
//! `makechar_24x40`, `indexram`, `ef9345_exec`).
//!
//! ## Format retenu : 40 caractères par rangée, codes longs de 24 bits
//!
//! Chaque cellule de **8 points × 10 lignes** est décrite par trois octets
//! C (code), B (jeu et attributs) et A (couleurs), rangés dans trois blocs
//! successifs de la page (`TGS7 = TGS6 = PAT7 = 0`). Deux sortes de
//! caractères redéfinis s'y mélangent librement :
//!
//! - **bichromes** (jeux G'0, G'10, G'11 ; `B = 1000 U…`, `1010 0…`,
//!   `1011 0…`) : 10 tranches d'un octet, **bit 0 = point de gauche**
//!   (« slices are shifted LSB first ») ; un bit à 1 prend la couleur
//!   d'avant-plan C1 (bits 6–4 de A), à 0 celle de fond C0 (bits 2–0) ;
//!   **2 couleurs par cellule** parmi 8 ;
//! - **quadrichromes** (jeux Q0 à Q7 ; `B = 11 …`) : chaque tranche porte
//!   4 points **doubles** de 2 bits (bits 1–0 = point de gauche) ; l'octet A
//!   est un **masque des couleurs** (bit `n` = couleur `n`) : les 4 premières
//!   couleurs présentes, dans l'ordre des codes, forment le jeu C0 à C3 ;
//!   complété de blanc s'il en manque (« completed with implicit white
//!   value ») ; **4 couleurs par cellule** de 4 × 10 points doubles.
//!
//! Un jeu redéfini occupe **un bloc de 1 Ko** et compte **100 caractères**,
//! codes `$00`–`$03` et `$20`–`$7F` (« C byte value ranges from 00 to 03
//! and 20 to 7F ») : la tranche `NT` (0 à 9) du code `C` est à l'adresse
//! logique `Y = C / 4`, `X = 4·NT + C mod 4` du bloc (figures 21 et 23) ;
//! les lignes `Y` = 2 à 7 n'existent pas (« Y = 0, 1 ; 8 to 31 »).
//!
//! ## Modes exclus
//!
//! 80 caractères par rangée (aucun jeu redéfini : « user definable sets are
//! available only in 40 characters per row format ») ; codes courts (16 bits)
//! et variables (8/24 bits), sous-ensembles des codes longs ; quadrichromes
//! à demi-résolution verticale (attribut R) ; double hauteur, double
//! largeur, clignotement, inversion, soulignement, masquage et incrustation
//! (attributs non modélisés, laissés à 0) ; jeux de la ROM (G0, G10, G11,
//! G20, G21 : jeu de caractères de MAME marqué `BAD_DUMP`, voir
//! `[alice]`).
//!
//! ## Partagé par les machines à EF9345
//!
//! L'Alice 32/90 ([`crate::profiles::alice`]) et le Philips VG 5000
//! ([`crate::profiles::vg5000`]) laissent, après le démarrage de leur BASIC,
//! la même organisation : page en bloc 0 (`ROR` = `$08`), jeux redéfinis du
//! BASIC dans les blocs 2 et 3 (`DOR` = `$13`), **blocs 4 à 7 libres**
//! (relevés dans MAME, sections `[alice]` et `[vg5000]` de
//! `verification.md`). Ce module porte donc aussi ce qui ne dépend que du
//! circuit : palette ([`PALETTE`]), jeux des deux modes de sprites
//! ([`Sets`], [`BICHROME_UPPER`], [`QUADRICHROME_UPPER`]), règles et
//! construction des modes ([`sprite_mode`]). L'accès du processeur au
//! circuit, la mémoire et les formats de cassette restent dans les profils.

use crate::ColorContext;
use crate::model::{
    ColorModel, Constraint, ModeProfile, PaletteColor, PaletteRule, PhysicalPalette, PixelAspect,
    SizeRule, SpriteKind, SupportLevel,
};
use crate::validate::{Diagnostic, Location, Severity, diag};
use sprite_core::{Frame, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_i18n::{t, tr, ts};
use std::collections::HashSet;

/// Caractères par rangée (format 40 colonnes).
pub const COLUMNS: u32 = 40;
/// Rangées « bulk » (sous la rangée de service).
pub const BULK_ROWS: u32 = 24;
/// Tranches (lignes) d'une cellule.
pub const SLICES: usize = 10;
/// Caractères d'un jeu redéfini (codes 0 à 3 et 32 à 127).
pub const SET_SIZE: usize = 100;
/// Points (largeur à l'écran) d'une cellule de 40 colonnes.
pub const DOTS: u32 = 8;

/// Commande KRF, écriture de R1, R2, R3 (C, B, A) avec incrémentation de X
/// dans le pointeur principal (tableau 4 de la fiche : `0000 R/W 00 I`).
pub const KRF_WRITE_INC: u8 = 0x01;
/// Commande OCT, écriture de R1 à l'adresse du pointeur principal, sans
/// incrémentation (`0011 R/W p 0 I`).
pub const OCT_WRITE_MAIN: u8 = 0x30;
/// Commande IND, écriture de R1 dans le registre indirect `r` (`1000 R/W r`).
pub const IND_WRITE: u8 = 0x80;
/// Numéros `r` des registres indirects (figure 37).
pub const TGS: u8 = 1;
/// Registre indirect MAT (marge, curseur, double hauteur).
pub const MAT: u8 = 2;
/// Registre indirect PAT (rangée de service, bulk, insertion, format).
pub const PAT: u8 = 3;
/// Registre indirect DOR (adresses des jeux redéfinis).
pub const DOR: u8 = 4;
/// Registre indirect ROR (origine de la page, YOR).
pub const ROR: u8 = 7;

/// Sorte de cellule d'un mode de sprite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CellKind {
    /// Cellule de 8×10 points, 2 couleurs (jeux G'0, G'10, G'11).
    Bichrome,
    /// Cellule de 4×10 points doubles, 4 couleurs (jeux Q0 à Q7).
    Quadrichrome,
}

impl CellKind {
    /// Taille d'une cellule en pixels **logiques** du sprite : 8×10, ou 4×10
    /// en quadrichrome (points doubles).
    pub const fn cell(self) -> Size {
        match self {
            Self::Bichrome => Size::new(8, 10),
            Self::Quadrichrome => Size::new(4, 10),
        }
    }

    /// Couleurs au plus par cellule.
    pub const fn colours(self) -> usize {
        match self {
            Self::Bichrome => 2,
            Self::Quadrichrome => 4,
        }
    }

    /// Points de l'écran par pixel logique (1, ou 2 en quadrichrome).
    pub const fn dot_width(self) -> u32 {
        DOTS / self.cell().width
    }
}

/// Les 10 tranches d'un caractère (tranche 0 en haut).
pub type Slices = [u8; SLICES];

/// Code C du `j`-ième caractère (0 à 99) d'un jeu redéfini : 0 à 3, puis
/// 32 à 127.
///
/// ```
/// use sprite_hardware::ef9345::set_code;
/// assert_eq!([set_code(0), set_code(3), set_code(4), set_code(99)], [0, 3, 32, 127]);
/// ```
pub const fn set_code(j: usize) -> u8 {
    if j < 4 { j as u8 } else { (j + 28) as u8 }
}

/// Valeurs des registres R6 et R7 (pointeur principal) pour la tranche `nt`
/// (0 à 9) du code `code` d'un jeu rangé dans le bloc `z` (0 à 15) : `R6 =
/// d1 d'1 d0 Y` avec `Y = code / 4`, `R7 = b0 b1 X` avec `X = 4·nt + code
/// mod 4` ; `Z = d1 d0 b1 b0` (figures 9, 11 et 23 de la fiche ; MAME,
/// `indexram` : bit 7 de R7 → adresse 11, bit 6 → 12, bit 5 de R6 → 13).
///
/// ```
/// use sprite_hardware::ef9345::slice_pointer;
/// // Bloc 4 (d0 = 1), code $20 (Y = 8), tranche 2 : X = 8.
/// assert_eq!(slice_pointer(4, 0x20, 2), (0x28, 0x08));
/// // Bloc 7 (d0, b1, b0), code 3 (Y = 0), tranche 9 : X = 39.
/// assert_eq!(slice_pointer(7, 3, 9), (0x20, 0xC0 | 39));
/// ```
pub const fn slice_pointer(z: u8, code: u8, nt: u8) -> (u8, u8) {
    let r6 = ((z & 8) << 4) | ((z & 4) << 3) | ((code >> 2) & 0x1F);
    let r7 = ((z & 1) << 7) | ((z & 2) << 5) | ((nt << 2) + (code & 3));
    (r6, r7)
}

/// Octet B d'un caractère **quadrichrome** à pleine résolution du jeu rangé
/// dans le bloc `z` (`Z2 = B5`, `Z1 = B3`, `Z0 = B4`, `Z3` = bit 7 de DOR ;
/// figure 22) : `11 B5 B4 B3 0 0 0`.
///
/// ```
/// use sprite_hardware::ef9345::quadrichrome_b;
/// assert_eq!([4, 5, 6, 7].map(quadrichrome_b), [0xE0, 0xF0, 0xE8, 0xF8]);
/// ```
pub const fn quadrichrome_b(z: u8) -> u8 {
    0xC0 | ((z & 4) << 3) | ((z & 1) << 4) | ((z & 2) << 2)
}

/// Valeur du registre DOR qui range G'0 dans le bloc `g0`, la paire G'10 /
/// G'11 dans les blocs `g1` et `g1 + 1` (`g1` pair) et les jeux
/// quadrichromes dans la moitié `q` (0 : blocs 0 à 7) ; figure 22 :
/// `DOR = Q Z3 Z2 Z1 (G'1) Z3 Z2 Z1 Z0 (G'0)`.
///
/// ```
/// use sprite_hardware::ef9345::dor;
/// assert_eq!(dor(3, 2, 0), 0x13); // valeur du BASIC de l'Alice
/// assert_eq!(dor(4, 6, 0), 0x34);
/// ```
pub const fn dor(g0: u8, g1: u8, q: u8) -> u8 {
    ((q & 1) << 7) | (((g1 >> 1) & 7) << 4) | (g0 & 0x0F)
}

const fn colour(code: u32, name: &'static str, rgb: u32) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::from_rgb24(rgb),
    }
}

/// Les 8 couleurs de l'EF9345, code `R + 2·V + 4·B` (fiche : « the 3 bits
/// of the color … R, G, B ») ; RVB tout ou rien comme MAME 0.264
/// (`PALETTE(config, "palette").set_entries(8)` sans initialisation dans
/// `mc10.cpp` et `vg5k.cpp` : palette par défaut de MAME, bit 0 → rouge,
/// 1 → vert, 2 → bleu, composantes 0 ou 255).
pub const PALETTE: &[PaletteColor] = &[
    colour(0, ts!("noir"), 0x000000),
    colour(1, ts!("rouge"), 0xFF0000),
    colour(2, ts!("vert"), 0x00FF00),
    colour(3, ts!("jaune"), 0xFFFF00),
    colour(4, ts!("bleu"), 0x0000FF),
    colour(5, ts!("magenta"), 0xFF00FF),
    colour(6, ts!("cyan"), 0x00FFFF),
    colour(7, ts!("blanc"), 0xFFFFFF),
];

/// Palette physique fixe de l'EF9345 (8 couleurs).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Palette par défaut des modes de sprites : les 8 couleurs dans l'ordre
/// des codes.
pub const DEFAULT_PALETTE: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7];

/// Jeux redéfinis d'un mode : blocs `Z`, octets B (bits 7–4) et valeur de
/// `DOR`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sets {
    /// Sorte de cellule.
    pub kind: CellKind,
    /// Bloc `Z` de chaque jeu, dans l'ordre des caractères (jeu `s` =
    /// caractères `100·s` à `100·s + 99`).
    pub blocks: &'static [u8],
    /// Octet B de chaque jeu (sans attribut).
    pub b_bytes: &'static [u8],
    /// Valeur du registre `DOR`.
    pub dor: u8,
}

impl Sets {
    /// Nombre de caractères redéfinis disponibles (100 par jeu).
    pub const fn capacity(&self) -> usize {
        self.blocks.len() * SET_SIZE
    }

    /// Bloc, octet B et code C du caractère `j` ; `None` au-delà de
    /// [`Sets::capacity`].
    ///
    /// ```
    /// use sprite_hardware::ef9345::BICHROME_UPPER as s;
    /// assert_eq!(s.glyph(0), Some((4, 0x80, 0)));
    /// assert_eq!(s.glyph(104), Some((6, 0xA0, 32)));
    /// assert_eq!(s.glyph(299), Some((7, 0xB0, 127)));
    /// assert_eq!(s.glyph(300), None);
    /// ```
    pub fn glyph(&self, j: usize) -> Option<(u8, u8, u8)> {
        let s = j / SET_SIZE;
        let code = set_code(j % SET_SIZE);
        Some((*self.blocks.get(s)?, *self.b_bytes.get(s)?, code))
    }
}

/// Valeur de `DOR` laissée par le BASIC de l'Alice et par celui du VG 5000
/// (relevée dans MAME) : G'0 en bloc 3, G'10/G'11 en blocs 2 et 3, jeux
/// quadrichromes dans les blocs 0 à 7.
pub const BASIC_DOR: u8 = dor(3, 2, 0);

/// Jeux **bichromes** dans les blocs libres 4, 6 et 7 : G'0 (`B` = `1000
/// U…`, bloc 4), G'10 (`1010`, bloc 6), G'11 (`1011`, bloc 7) ; `DOR` =
/// `$34` ; 300 caractères (figure 22 de la fiche).
pub const BICHROME_UPPER: Sets = Sets {
    kind: CellKind::Bichrome,
    blocks: &[4, 6, 7],
    b_bytes: &[0x80, 0xA0, 0xB0],
    dor: dor(4, 6, 0),
};

/// Jeux **quadrichromes** Q4 à Q7 dans les blocs libres 4 à 7 ; `DOR` =
/// [`BASIC_DOR`] inchangé (bit 7 à 0 : jeux Q0–Q7 dans les blocs 0 à 7) ;
/// 400 caractères.
pub const QUADRICHROME_UPPER: Sets = Sets {
    kind: CellKind::Quadrichrome,
    blocks: &[4, 5, 6, 7],
    b_bytes: &[
        quadrichrome_b(4),
        quadrichrome_b(5),
        quadrichrome_b(6),
        quadrichrome_b(7),
    ],
    dor: BASIC_DOR,
};

/// Règles du mode bichrome : 2 couleurs et masque uniforme par cellule de
/// 8×10, 300 caractères.
pub const BICHROME_RULES: &[Constraint] = &[
    Constraint::ColorsPerBlock {
        block: Size::new(8, 10),
        max: 2,
    },
    Constraint::UniformBlockMask {
        block: Size::new(8, 10),
    },
    Constraint::Ef9345Characters {
        kind: CellKind::Bichrome,
        max: 300,
    },
];

/// Règles du mode quadrichrome : 4 couleurs et masque uniforme par cellule
/// de 4×10, 400 caractères.
pub const QUADRICHROME_RULES: &[Constraint] = &[
    Constraint::ColorsPerBlock {
        block: Size::new(4, 10),
        max: 4,
    },
    Constraint::UniformBlockMask {
        block: Size::new(4, 10),
    },
    Constraint::Ef9345Characters {
        kind: CellKind::Quadrichrome,
        max: 400,
    },
];

/// Mode de sprites logiciels en caractères redéfinis : écran de 40 × 24
/// cellules de `sets.kind`, palette fixe de 8 couleurs ([`PHYSICAL`]),
/// palette du projet libre de 8 entrées, masque par cellule entière,
/// tailles en cellules entières, règles [`BICHROME_RULES`] ou
/// [`QUADRICHROME_RULES`] (budget égal à [`Sets::capacity`] des jeux
/// [`BICHROME_UPPER`] et [`QUADRICHROME_UPPER`]).
pub const fn sprite_mode(
    id: &'static str,
    name: &'static str,
    sets: Sets,
    pixel_aspect: PixelAspect,
    notes: &'static str,
    references: &'static [&'static str],
) -> ModeProfile {
    let cell = sets.kind.cell();
    let screen = Size::new(COLUMNS * cell.width, BULK_ROWS * cell.height);
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(screen),
        pixel_aspect,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: 8,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Cells { cell, max: screen },
        default_size: Size::new(2 * cell.width, 2 * cell.height),
        grid: cell,
        constraints: match sets.kind {
            CellKind::Bichrome => BICHROME_RULES,
            CellKind::Quadrichrome => QUADRICHROME_RULES,
        },
        limits: None,
        default_palette: DEFAULT_PALETTE,
        support: SupportLevel::NativeExport,
        notes,
        references,
        composition: None,
    }
}

/// Cellule encodée : tranches du caractère et octet A.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellCode {
    /// Tranches du caractère redéfini.
    pub slices: Slices,
    /// Octet A : `0 C1 0 C0` en bichrome (avant-plan bits 6–4, fond bits
    /// 2–0), masque des couleurs en quadrichrome.
    pub attribute: u8,
}

/// Encode une cellule **bichrome** : `codes` = couleurs (0 à 7) des 80 points,
/// ligne par ligne. Forme canonique, pour partager un caractère entre un
/// motif et son inverse : le point en haut à gauche est en couleur de **fond**
/// (bit 0), l'autre couleur éventuelle en avant-plan ; une cellule unie a des
/// tranches nulles et `C1 = C0`. `None` si plus de 2 couleurs ou un code
/// au-delà de 7.
///
/// ```
/// use sprite_hardware::ef9345::bichrome_cell;
/// let mut codes = [2u8; 80];
/// codes[1] = 5; // ligne 0, point 1
/// let c = bichrome_cell(&codes).unwrap();
/// assert_eq!((c.slices[0], c.attribute), (0b10, 0x52));
/// ```
pub fn bichrome_cell(codes: &[u8; 80]) -> Option<CellCode> {
    let bg = codes[0];
    let fg = codes.iter().copied().find(|&c| c != bg).unwrap_or(bg);
    if codes.iter().any(|&c| c > 7 || (c != bg && c != fg)) {
        return None;
    }
    let mut slices = [0u8; SLICES];
    for (r, s) in slices.iter_mut().enumerate() {
        for x in 0..8 {
            if codes[r * 8 + x] != bg {
                *s |= 1 << x;
            }
        }
    }
    Some(CellCode {
        slices,
        attribute: (fg << 4) | bg,
    })
}

/// Encode une cellule **quadrichrome** : `codes` = couleurs (0 à 7) des
/// 40 points doubles, ligne par ligne. Octet A = masque des couleurs
/// présentes ; valeur d'un point = rang de sa couleur parmi elles (ordre des
/// codes croissants) ; point `p` de la tranche dans les bits `2p + 1, 2p`.
/// `None` si plus de 4 couleurs ou un code au-delà de 7.
///
/// ```
/// use sprite_hardware::ef9345::quadrichrome_cell;
/// let mut codes = [6u8; 40];
/// codes[0] = 1;
/// codes[3] = 3;
/// let c = quadrichrome_cell(&codes).unwrap();
/// // Jeu 1, 3, 6 → rangs 0, 1, 2 ; ligne 0 : points 1, 6, 6, 3.
/// assert_eq!(c.attribute, 0b0100_1010);
/// assert_eq!(c.slices[0], 0b01_10_10_00);
/// ```
pub fn quadrichrome_cell(codes: &[u8; 40]) -> Option<CellCode> {
    if codes.iter().any(|&c| c > 7) {
        return None;
    }
    let mask = codes.iter().fold(0u8, |m, &c| m | (1 << c));
    if mask.count_ones() > 4 {
        return None;
    }
    let rank = |c: u8| (mask & ((1u8 << c) - 1)).count_ones() as u8;
    let mut slices = [0u8; SLICES];
    for (r, s) in slices.iter_mut().enumerate() {
        for p in 0..4 {
            *s |= rank(codes[r * 4 + p]) << (2 * p);
        }
    }
    Some(CellCode {
        slices,
        attribute: mask,
    })
}

/// Jeu de 4 couleurs d'un octet A quadrichrome : les 4 premiers bits à 1
/// (codes croissants), complétés de blanc (7) ; MAME, `quadrichrome40`.
///
/// ```
/// use sprite_hardware::ef9345::quadrichrome_set;
/// assert_eq!(quadrichrome_set(0b0101_1010), [1, 3, 4, 6]);
/// assert_eq!(quadrichrome_set(0b0000_0100), [2, 7, 7, 7]);
/// assert_eq!(quadrichrome_set(0xFF), [0, 1, 2, 3]);
/// ```
pub const fn quadrichrome_set(a: u8) -> [u8; 4] {
    let mut out = [7u8; 4];
    let mut n = 0;
    let mut c = 0;
    while c < 8 && n < 4 {
        if a & (1 << c) != 0 {
            out[n] = c;
            n += 1;
        }
        c += 1;
    }
    out
}

/// Couleur du point `x` (0 à 7, à l'écran) d'une tranche `slice` avec
/// l'octet A `a`, pour une cellule de sorte `kind` (sans attribut
/// d'inversion, de clignotement ni de masquage).
///
/// ```
/// use sprite_hardware::ef9345::{dot_colour, CellKind};
/// assert_eq!(dot_colour(CellKind::Bichrome, 0b0000_0001, 0x52, 0), 5);
/// assert_eq!(dot_colour(CellKind::Bichrome, 0b0000_0001, 0x52, 1), 2);
/// // Quadrichrome : points doubles ; jeu 1, 3, 6, blanc.
/// assert_eq!(dot_colour(CellKind::Quadrichrome, 0b01_10_10_00, 0b0100_1010, 7), 3);
/// ```
pub const fn dot_colour(kind: CellKind, slice: u8, a: u8, x: u32) -> u8 {
    match kind {
        CellKind::Bichrome => {
            if slice >> x & 1 != 0 {
                (a >> 4) & 7
            } else {
                a & 7
            }
        }
        CellKind::Quadrichrome => {
            let set = quadrichrome_set(a);
            set[((slice >> (2 * (x / 2))) & 3) as usize]
        }
    }
}

/// Encode la cellule `(cx, cy)` (en cellules) d'une frame : `None` si elle
/// est entièrement transparente, `Some(None)` si elle n'est pas encodable
/// (masque partiel, trop de couleurs, code de couleur hors 0–7 : erreurs
/// signalées par les autres contraintes), `Some(Some(code))` sinon.
pub fn frame_cell(
    kind: CellKind,
    ctx: &ColorContext,
    frame: &Frame,
    t: Transparency,
    cx: u32,
    cy: u32,
) -> Option<Option<CellCode>> {
    let cell = kind.cell();
    let mut codes = Vec::with_capacity((cell.width * cell.height) as usize);
    let mut opaque = 0usize;
    for y in 0..cell.height {
        for x in 0..cell.width {
            let p = Point::new((cx * cell.width + x) as i32, (cy * cell.height + y) as i32);
            if frame.is_opaque(p, t) {
                opaque += 1;
                let code = frame
                    .pixels
                    .get(p)
                    .and_then(|v| ctx.codes.get(v as usize))
                    .map_or(u32::MAX, |c| c.0);
                codes.push(u8::try_from(code).unwrap_or(u8::MAX));
            } else {
                codes.push(u8::MAX);
            }
        }
    }
    if opaque == 0 {
        return None;
    }
    if opaque != codes.len() {
        return Some(None);
    }
    Some(match kind {
        CellKind::Bichrome => <[u8; 80]>::try_from(codes.as_slice())
            .ok()
            .and_then(|c| bichrome_cell(&c)),
        CellKind::Quadrichrome => <[u8; 40]>::try_from(codes.as_slice())
            .ok()
            .and_then(|c| quadrichrome_cell(&c)),
    })
}

/// Caractères distincts (tranches) nécessaires à un ensemble de frames : le
/// caractère **vide** (tranches nulles : cellules unies, fond) toujours en
/// premier, puis les autres dans l'ordre de première apparition (frames dans
/// l'ordre, cellules ligne par ligne) ; les cellules transparentes ou non
/// encodables n'en demandent pas.
pub fn glyphs<'a>(
    kind: CellKind,
    ctx: &ColorContext,
    t: Transparency,
    frames: impl IntoIterator<Item = &'a Frame>,
) -> Vec<Slices> {
    let cell = kind.cell();
    let blank = [0u8; SLICES];
    let mut seen = HashSet::from([blank]);
    let mut out = vec![blank];
    for frame in frames {
        let size = frame.size();
        for cy in 0..size.height / cell.height {
            for cx in 0..size.width / cell.width {
                if let Some(Some(code)) = frame_cell(kind, ctx, frame, t, cx, cy)
                    && seen.insert(code.slices)
                {
                    out.push(code.slices);
                }
            }
        }
    }
    out
}

/// Diagnostics propres à un sprite entier des modes à contrainte
/// [`Constraint::Ef9345Characters`] : nombre de caractères redéfinis
/// nécessaires pour **toutes** ses frames (les caractères sont définis une
/// fois, puis les frames ne font qu'écrire des codes dans la page).
pub fn sprite_diagnostics(
    mode: &'static ModeProfile,
    project: &Project,
    sref: SpriteRef,
) -> Vec<Diagnostic> {
    let Ok(sprite) = project.sprite(sref) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for c in mode.constraints {
        let Constraint::Ef9345Characters { kind, max } = *c else {
            continue;
        };
        let ctx = ColorContext::for_sprite(mode, project, sprite);
        let frames = sprite.animations.iter().flat_map(|a| a.frames.iter());
        let n = glyphs(kind, &ctx, mode.transparency, frames).len();
        if n > usize::from(max) {
            out.push(diag(
                Severity::Error,
                "ef9345.characters",
                tr!(
                    "{n} caractères redéfinis nécessaires (caractère vide compris) pour les cellules différentes de toutes les frames, {max} disponibles dans la mémoire vidéo"
                ),
                Some(t(
                    "réduire le nombre de cellules différentes (les cellules identiques partagent un caractère, et en bichrome un motif et son inverse)",
                )),
                Location {
                    sprite: Some(sref),
                    ..Location::default()
                },
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_codes_are_the_hundred_of_the_datasheet() {
        let codes: Vec<u8> = (0..SET_SIZE).map(set_code).collect();
        assert_eq!(codes.len(), 100);
        assert!(codes.iter().all(|&c| c < 4 || (32..128).contains(&c)));
        let mut d = codes.clone();
        d.dedup();
        assert_eq!(d.len(), 100);
    }

    #[test]
    fn slice_pointers_match_mame_indexram() {
        // MAME : adresse = X & 0x3F | (X & 0x40) << 6 | (X & 0x80) << 4 |
        // (Y & 0x1F) << 6 | (Y & 0x20) << 8 ; jeu G'0 lu en (DOR & 7) << 11
        // + (code / 4) · 0x40 + code mod 4 + 4·NT.
        let mame = |r6: u8, r7: u8| -> u32 {
            let (x, y) = (u32::from(r7), u32::from(r6));
            (x & 0x3F)
                | ((x & 0x40) << 6)
                | ((x & 0x80) << 4)
                | ((y & 0x1F) << 6)
                | ((y & 0x20) << 8)
        };
        for z in 0..8u8 {
            for j in 0..SET_SIZE {
                let code = set_code(j);
                for nt in 0..10u8 {
                    let (r6, r7) = slice_pointer(z, code, nt);
                    let want = (u32::from(z) << 11)
                        + u32::from(code >> 2) * 0x40
                        + u32::from(code & 3)
                        + 4 * u32::from(nt);
                    assert_eq!(mame(r6, r7), want, "z {z} code {code} nt {nt}");
                }
            }
        }
    }

    #[test]
    fn bichrome_inverse_patterns_share_slices() {
        let mut a = [1u8; 80];
        let mut b = [4u8; 80];
        for i in (0..80).step_by(3) {
            a[i] = 6;
            b[i] = 0;
        }
        // a : fond 6 au coin (i = 0) ; b : fond 0. Mêmes tranches.
        let (ca, cb) = (bichrome_cell(&a).unwrap(), bichrome_cell(&b).unwrap());
        assert_eq!(ca.slices, cb.slices);
        assert_eq!((ca.attribute, cb.attribute), (0x16, 0x40));
        for (i, &c) in a.iter().enumerate() {
            let (r, x) = (i / 8, i % 8);
            assert_eq!(
                dot_colour(CellKind::Bichrome, ca.slices[r], ca.attribute, x as u32),
                c
            );
        }
        let mut three = a;
        three[5] = 2;
        assert_eq!(bichrome_cell(&three), None);
        let mut bad = a;
        bad[0] = 8;
        assert_eq!(bichrome_cell(&bad), None);
    }

    #[test]
    fn quadrichrome_round_trip_and_limits() {
        let codes: [u8; 40] = std::array::from_fn(|i| [0u8, 2, 5, 7][(i * 7 + i / 4) % 4]);
        let c = quadrichrome_cell(&codes).unwrap();
        assert_eq!(c.attribute, 0b1010_0101);
        for (i, &want) in codes.iter().enumerate() {
            let (r, p) = (i / 4, (i % 4) as u32);
            for half in 0..2 {
                assert_eq!(
                    dot_colour(
                        CellKind::Quadrichrome,
                        c.slices[r],
                        c.attribute,
                        2 * p + half
                    ),
                    want
                );
            }
        }
        let mut five = codes;
        five[0] = 3;
        assert_eq!(quadrichrome_cell(&five), None);
        // Une seule couleur : tranches nulles.
        let one = quadrichrome_cell(&[4; 40]).unwrap();
        assert_eq!((one.slices, one.attribute), ([0; 10], 0x10));
    }

    #[test]
    fn shared_sets_select_free_blocks() {
        for s in [BICHROME_UPPER, QUADRICHROME_UPPER] {
            assert_eq!(s.blocks.len(), s.b_bytes.len());
            assert!(s.blocks.iter().all(|z| (4..8).contains(z)));
        }
        assert_eq!(BICHROME_UPPER.capacity(), 300);
        assert_eq!(QUADRICHROME_UPPER.capacity(), 400);
        assert_eq!((BICHROME_UPPER.dor, QUADRICHROME_UPPER.dor), (0x34, 0x13));
        // MAME, quadrichrome40 : B5 → 4, B3 → 2, B4 → 1.
        for (&z, &b) in QUADRICHROME_UPPER
            .blocks
            .iter()
            .zip(QUADRICHROME_UPPER.b_bytes)
        {
            let block = ((b >> 5) & 1) << 2 | ((b >> 3) & 1) << 1 | ((b >> 4) & 1);
            assert_eq!(block, z);
            assert_eq!(b & 0xC7, 0xC0);
        }
        // Bichrome : G'0 lu en (DOR & 7) << 11, G'10/G'11 en (DOR & 0x30)
        // << 8, + 0x800 pour G'11.
        assert_eq!(BICHROME_UPPER.dor & 7, 4);
        assert_eq!(u32::from(BICHROME_UPPER.dor & 0x30) << 8, 6 << 11);
    }

    #[test]
    fn register_values() {
        assert_eq!(dor(4, 6, 0), 0x34);
        assert_eq!(dor(3, 2, 0), 0x13);
        assert_eq!(dor(0, 0, 1), 0x80);
        assert_eq!(quadrichrome_b(0), 0xC0);
        assert_eq!(quadrichrome_b(3), 0xD8);
        assert_eq!(CellKind::Quadrichrome.dot_width(), 2);
        assert_eq!(CellKind::Bichrome.dot_width(), 1);
    }
}
