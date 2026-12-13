//! Acorn Electron — sprites logiciels sur les écrans graphiques de l'ULA
//! (modes 0, 1, 2, 4 et 5 du système).
//!
//! L'Electron n'a **aucun sprite matériel** : les sprites sont dessinés par
//! logiciel dans la mémoire de l'écran, prise sur les 32 Ko de RAM. Règles
//! (référence `electron` : section `[electron]` de
//! `docs/hardware/verification.md` ; *The Advanced User Guide for the Acorn
//! Electron*, Dickens et Holmes, Adder, 1984, chapitre 14 « Inside the
//! Electron », figures 14.2 et 14.6 à 14.7c ; *Acorn Electron User Guide*,
//! chapitre 20 ; code de MAME 0.264 : `src/mame/acorn/electron.cpp`,
//! `electron_m.cpp`, `electron_v.cpp`) :
//!
//! ## Modes graphiques retenus
//!
//! | Mode | Écran | Couleurs | Bits par pixel | Pixels par octet | Octets par ligne | Mémoire | Début |
//! |---|---|---|---|---|---|---|---|
//! | 0 | 640×256 | 2 | 1 | 8 | 80 | 20 Ko | `&3000` |
//! | 1 | 320×256 | 4 | 2 | 4 | 80 | 20 Ko | `&3000` |
//! | 2 | 160×256 | 16 | 4 | 2 | 80 | 20 Ko | `&3000` |
//! | 4 | 320×256 | 2 | 1 | 8 | 40 | 10 Ko | `&5800` |
//! | 5 | 160×256 | 4 | 2 | 4 | 40 | 10 Ko | `&5800` |
//!
//! Mode écrit dans les bits 5 à 3 de `&FE07` (registre de contrôle de
//! l'ULA ; bits 1–2 : cassette ou son, bit 6 : moteur, bit 7 : voyant
//! CAPS LOCK). L'écran se termine toujours en `&7FFF` : il commence en
//! `&8000 − taille`, valeur câblée que l'ULA reprend quand l'adresse
//! affichée atteint `&8000` (défilement matériel par le registre d'adresse
//! `&FE02`/`&FE03`, au pas de 64 octets ; **non modélisé** : l'éditeur
//! suppose l'écran non défilé, début = adresse câblée).
//!
//! ## Disposition de la mémoire : cellules de caractère
//!
//! L'écran est découpé en **rangées de caractères de 8 lignes** ; dans une
//! rangée, les octets consécutifs sont les **8 lignes d'une même colonne
//! d'octets**, puis la colonne suivante : l'octet de la colonne `c` et de la
//! ligne `y` est en `début + (y / 8) × 8·C + 8·c + (y mod 8)`, avec `C`
//! octets par ligne (rangée de 640 octets en modes 0 à 2, de 320 en modes 4
//! et 5).
//!
//! Ordre des bits (pixel `p` = 0 à gauche dans l'octet) : 2 couleurs, bit
//! `7 − p` ; 4 couleurs, bit fort de la couleur logique en `7 − p`, bit
//! faible en `3 − p` ; 16 couleurs, bits 3, 2, 1, 0 de la couleur en
//! `7 − p`, `5 − p`, `3 − p`, `1 − p` (pixels **entrelacés**).
//!
//! ## Couleurs
//!
//! **8 couleurs physiques** (rouge, vert, bleu tout ou rien : code
//! `R + 2·V + 4·B`, numérotation du système et de `VDU 19`) ; pas de
//! demi-teinte. Les couleurs logiques d'un mode (2, 4 ou 16) sont prises
//! parmi elles par les **registres de palette de l'ULA** (`&FE08`–`&FE0F`,
//! logique négative : un bit à 1 éteint la composante) ; elles valent pour
//! tout l'écran. En mode 2, les 16 couleurs logiques ne montrent donc que
//! 8 couleurs distinctes au plus. Le **clignotement** (couleurs 8 à 15 du
//! système) et le curseur sont produits par **logiciel** (le système
//! réécrit les registres) : non modélisés. Bordure : toujours noire.
//!
//! ## Modes exclus
//!
//! Modes 3 (640×250, dont 200 lignes de pixels) et 6 (320×250) : modes
//! « texte » du BASIC, deux lignes **noires** toutes les 8 lignes (25
//! rangées de 10 lignes) ; un sprite y serait coupé par ces bandes. Le mode 7
//! n'existe pas sur l'Electron (l'ULA affiche alors le mode 4).
//!
//! Transparence : **masque binaire** (aucune couleur n'est transparente).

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

/// Les 8 couleurs physiques, code = numéro du système (`R + 2·V + 4·B`) ;
/// RVB : composantes à 0 ou 255, comme MAME 0.264 (`electron_colours`).
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x000000),
    c(1, ts!("rouge"), 0xFF0000),
    c(2, ts!("vert"), 0x00FF00),
    c(3, ts!("jaune"), 0xFFFF00),
    c(4, ts!("bleu"), 0x0000FF),
    c(5, ts!("magenta"), 0xFF00FF),
    c(6, ts!("cyan"), 0x00FFFF),
    c(7, ts!("blanc"), 0xFFFFFF),
];

/// Palette physique de l'Electron (8 couleurs).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Code du noir (couleur de la bordure et des lignes vides).
pub const BLACK: u32 = 0;

/// Géométrie d'un mode graphique de l'Electron.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Graphics {
    /// Numéro du mode du système (0, 1, 2, 4 ou 5).
    pub mode: u8,
    /// Pixels par octet (8, 4 ou 2).
    pub ppb: u32,
    /// Largeur en pixels (640, 320 ou 160).
    pub width: u32,
    /// Octets par ligne (80 ou 40) : nombre de colonnes d'octets.
    pub columns: u32,
}

impl Graphics {
    /// Lignes de l'écran (256 dans tous les modes retenus).
    pub const LINES: u32 = 256;

    /// Bits par pixel (1, 2 ou 4).
    pub const fn bpp(self) -> u32 {
        8 / self.ppb
    }

    /// Nombre de couleurs logiques (2, 4 ou 16).
    pub const fn colours(self) -> u32 {
        1 << self.bpp()
    }

    /// Octets d'une rangée de caractères de 8 lignes (640 ou 320).
    pub const fn row_bytes(self) -> u32 {
        8 * self.columns
    }

    /// Octets de l'écran (20 480 ou 10 240).
    pub const fn screen_bytes(self) -> u32 {
        self.row_bytes() * Self::LINES / 8
    }

    /// Adresse de début câblée de l'écran (`&8000 − taille` : `&3000` ou
    /// `&5800`).
    pub const fn base(self) -> u16 {
        (0x8000 - self.screen_bytes()) as u16
    }

    /// Bits 5 à 3 de `&FE07` (registre de contrôle de l'ULA) : `mode << 3`.
    pub const fn ula_mode_bits(self) -> u8 {
        self.mode << 3
    }

    /// Décalage de l'octet de la colonne `column` (0 à `columns − 1`) et de
    /// la ligne `y` (0 à 255) depuis le début de l'écran : cellules de
    /// caractère de 8 lignes.
    pub const fn offset(self, column: u32, y: u32) -> u32 {
        (y / 8) * self.row_bytes() + 8 * column + y % 8
    }

    /// Bits occupés dans son octet par le pixel de position `pos` dans
    /// la ligne (`pos mod P` = 0 à gauche) ; la couleur logique `v` s'y
    /// écrit par [`Graphics::pixel_bits`].
    pub const fn pixel_mask(self, pos: u32) -> u8 {
        self.pixel_bits(pos, self.colours() - 1)
    }

    /// Octet dont seuls les bits du pixel `pos mod P` sont posés, à la
    /// couleur logique `value` : bit `j` de la couleur (0 = poids faible) en
    /// `7 − p − (b − 1 − j)·P` (`b` bits par pixel, `p = pos mod P`).
    pub const fn pixel_bits(self, pos: u32, value: u32) -> u8 {
        let p = pos % self.ppb;
        let b = self.bpp();
        let mut out = 0u8;
        let mut j = 0;
        while j < b {
            if value & (1 << j) != 0 {
                out |= 1 << (7 - p - (b - 1 - j) * self.ppb);
            }
            j += 1;
        }
        out
    }

    /// Couleur logique du pixel `pos mod P` d'un octet de l'écran.
    pub const fn pixel_value(self, byte: u8, pos: u32) -> u32 {
        let p = pos % self.ppb;
        let b = self.bpp();
        let mut v = 0u32;
        let mut j = 0;
        while j < b {
            if byte & (1 << (7 - p - (b - 1 - j) * self.ppb)) != 0 {
                v |= 1 << j;
            }
            j += 1;
        }
        v
    }

    /// Couleur logique lue par l'ULA sous l'**index de palette** `index`
    /// (0 à 15, numérotation de la figure 14.7c du guide avancé : bits de
    /// l'index = bits 7, 5, 3, 1 d'un octet en mode 2) : en 2 couleurs,
    /// bit 3 de l'index ; en 4 couleurs, bits 3 (poids fort) et 1 ; en
    /// 16 couleurs, l'index lui-même. Les index 0 et 8 (2 couleurs) ou 0, 2,
    /// 8, 10 (4 couleurs) sont ceux que l'ULA emploie.
    pub const fn logical_of_index(self, index: u32) -> u32 {
        match self.bpp() {
            1 => (index >> 3) & 1,
            2 => ((index >> 2) & 2) | ((index >> 1) & 1),
            _ => index & 15,
        }
    }
}

/// Paire de registres de palette (`&FE08 + 2r`, `&FE09 + 2r`, `r` = 0 à 3)
/// → index de base `i` : la paire règle les index `i`, `i + 2`, `i + 8`,
/// `i + 10` (figure 14.7c ; MAME : `electron_palette_offset`).
pub const PALETTE_PAIR_BASE: [u32; 4] = [0, 4, 5, 1];

/// Valeurs des 8 registres de palette `&FE08`–`&FE0F` pour la palette
/// logique `codes` (codes physiques 0 à 7 dans l'ordre des couleurs
/// logiques ; une couleur logique absente vaut noir), d'après les figures
/// 14.7a à 14.7c du guide avancé (logique **négative** : bit à 1 =
/// composante éteinte ; bits marqués X écrits à 0).
///
/// Paire de base `i` : registre pair `B(i+10) B(i+8) B(i+2) B(i) G(i+10)
/// G(i+8) X X` (bits 7 à 0), registre impair `X X G(i+2) G(i) R(i+10)
/// R(i+8) R(i+2) R(i)`.
///
/// ```
/// use sprite_hardware::profiles::electron::{graphics_of, ula_palette};
/// // Mode 4 : 0 = noir, 1 = blanc (palette au démarrage).
/// let g = graphics_of("sw-mode4").unwrap();
/// let r = ula_palette(g, &[0, 7]);
/// // Couleur 1 blanche : B1 (bit 6) et G1 (bit 2) de &FE08, R1 (bit 2) de
/// // &FE09 à 0 ; couleur 0 noire : B0, G0, R0 à 1.
/// assert_eq!(r[0] & 0x54, 0x10);
/// assert_eq!(r[1] & 0x15, 0x11);
/// ```
pub fn ula_palette(g: Graphics, codes: &[u32]) -> [u8; 8] {
    let colour = |index: u32| -> u32 {
        codes
            .get(g.logical_of_index(index) as usize)
            .copied()
            .unwrap_or(BLACK)
            & 7
    };
    // Bit « éteint » de la composante `shift` (0 rouge, 1 vert, 2 bleu).
    let off = |index: u32, shift: u32| -> u8 { u8::from(colour(index) >> shift & 1 == 0) };
    let mut out = [0u8; 8];
    for (r, &i) in PALETTE_PAIR_BASE.iter().enumerate() {
        out[2 * r] = off(i + 10, 2) << 7
            | off(i + 8, 2) << 6
            | off(i + 2, 2) << 5
            | off(i, 2) << 4
            | off(i + 10, 1) << 3
            | off(i + 8, 1) << 2;
        out[2 * r + 1] = off(i + 2, 1) << 5
            | off(i, 1) << 4
            | off(i + 10, 0) << 3
            | off(i + 8, 0) << 2
            | off(i + 2, 0) << 1
            | off(i, 0);
    }
    out
}

/// Géométrie du mode `mode_id` (`sw-mode0`, `sw-mode1`, `sw-mode2`,
/// `sw-mode4`, `sw-mode5`) ; `None` pour un mode d'une autre machine.
///
/// ```
/// use sprite_hardware::profiles::electron::graphics_of;
/// let g = graphics_of("sw-mode2").unwrap();
/// assert_eq!((g.width, g.ppb, g.columns, g.base()), (160, 2, 80, 0x3000));
/// assert_eq!(graphics_of("sw-mode5").unwrap().base(), 0x5800);
/// assert_eq!(graphics_of("sw-mode3"), None);
/// ```
pub fn graphics_of(mode_id: &str) -> Option<Graphics> {
    let (mode, ppb, columns) = match mode_id {
        "sw-mode0" => (0, 8, 80),
        "sw-mode1" => (1, 4, 80),
        "sw-mode2" => (2, 2, 80),
        "sw-mode4" => (4, 8, 40),
        "sw-mode5" => (5, 4, 40),
        _ => return None,
    };
    Some(Graphics {
        mode,
        ppb,
        width: ppb * columns,
        columns,
    })
}

const NOTES0: &str = ts!(
    "Mode 0 de l'ULA : 1 bit par pixel, 8 pixels par octet (pixel de gauche dans le bit 7), cellules de \
    caractère de 8 lignes (octets consécutifs = lignes d'une colonne), 80 octets par ligne, 20 Ko en &3000. \
    Deux couleurs logiques choisies parmi 8 (registres de palette communs à l'écran). Sprite logiciel \
    masqué, positionné au pixel près (décalages précalculés). Ratio des pixels calculé, non mesuré."
);

const NOTES1: &str = ts!(
    "Mode 1 de l'ULA : 2 bits par pixel, 4 pixels par octet entrelacés (pixel p : bits 7 − p et 3 − p), \
    cellules de caractère de 8 lignes, 80 octets par ligne, 20 Ko en &3000. Quatre couleurs logiques \
    choisies parmi 8 (registres de palette communs à l'écran). Sprite logiciel masqué, positionné au \
    pixel près (décalages précalculés). Ratio des pixels calculé, non mesuré."
);

const NOTES2: &str = ts!(
    "Mode 2 de l'ULA : 4 bits par pixel, 2 pixels par octet entrelacés (pixel de gauche : bits 7, 5, 3, 1), \
    cellules de caractère de 8 lignes, 80 octets par ligne, 20 Ko en &3000. Seize couleurs logiques \
    prises parmi 8 couleurs physiques (pas de clignotement matériel). Sprite logiciel masqué, positionné \
    au pixel près (décalages précalculés). Ratio des pixels calculé, non mesuré."
);

const NOTES4: &str = ts!(
    "Mode 4 de l'ULA : 1 bit par pixel, 8 pixels par octet, cellules de caractère de 8 lignes, 40 octets \
    par ligne, 10 Ko en &5800. Deux couleurs logiques choisies parmi 8. Sprite logiciel masqué, \
    positionné au pixel près (décalages précalculés). Ratio des pixels calculé, non mesuré."
);

const NOTES5: &str = ts!(
    "Mode 5 de l'ULA : 2 bits par pixel, 4 pixels par octet entrelacés, cellules de caractère de 8 lignes, \
    40 octets par ligne, 10 Ko en &5800. Quatre couleurs logiques choisies parmi 8. Sprite logiciel \
    masqué, positionné au pixel près (décalages précalculés). Ratio des pixels calculé, non mesuré."
);

/// Palette au changement de mode (guide de l'utilisateur, chapitre 20 :
/// « blanc sur noir ») en 2 couleurs.
pub const DEFAULT2: &[u32] = &[0, 7];
/// Palette au changement de mode en 4 couleurs : noir, rouge, jaune, blanc.
pub const DEFAULT4: &[u32] = &[0, 1, 3, 7];
/// Palette au changement de mode en 16 couleurs : 0 à 7, puis pour 8 à 15
/// la **première** couleur des couleurs clignotantes du système (noir et
/// blanc, rouge et cyan…), le clignotement étant logiciel.
pub const DEFAULT16: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7];

const fn mode(
    id: &'static str,
    name: &'static str,
    width: u32,
    colours: usize,
    default_palette: &'static [u32],
    pixel_aspect: PixelAspect,
    notes: &'static str,
) -> ModeProfile {
    let screen = Size::new(width, Graphics::LINES);
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(screen),
        pixel_aspect,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: colours,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any { max: screen },
        default_size: Size::new(16, 16),
        // Une colonne d'octets × une cellule de caractère.
        grid: Size::new(8 / (colours.trailing_zeros()), 8),
        constraints: &[],
        limits: None,
        default_palette,
        support: SupportLevel::NativeExport,
        notes,
        references: &["electron"],
        composition: None,
    }
}

/// Modes de l'Electron retenus : 0, 1, 2, 4 et 5. Ratios des pixels
/// calculés pour un téléviseur PAL (ligne active de 52 µs pour une largeur
/// de 4/3 de la hauteur, 288 lignes par trame) : pixel du mode 1 ou 4 large
/// de 125 ns ≈ 0,92 fois sa hauteur (retenu carré), mode 0 deux fois plus
/// étroit, modes 2 et 5 deux fois plus larges ; non mesurés.
pub const MODES: &[ModeProfile] = &[
    mode(
        "sw-mode0",
        ts!("Mode 0 : logiciel, 640×256, 2 couleurs parmi 8"),
        640,
        2,
        DEFAULT2,
        PixelAspect::TALL,
        NOTES0,
    ),
    mode(
        "sw-mode1",
        ts!("Mode 1 : logiciel, 320×256, 4 couleurs parmi 8"),
        320,
        4,
        DEFAULT4,
        PixelAspect::SQUARE,
        NOTES1,
    ),
    mode(
        "sw-mode2",
        ts!("Mode 2 : logiciel, 160×256, 16 couleurs logiques (8 physiques)"),
        160,
        16,
        DEFAULT16,
        PixelAspect::WIDE,
        NOTES2,
    ),
    mode(
        "sw-mode4",
        ts!("Mode 4 : logiciel, 320×256, 2 couleurs parmi 8"),
        320,
        2,
        DEFAULT2,
        PixelAspect::SQUARE,
        NOTES4,
    ),
    mode(
        "sw-mode5",
        ts!("Mode 5 : logiciel, 160×256, 4 couleurs parmi 8"),
        160,
        4,
        DEFAULT4,
        PixelAspect::WIDE,
        NOTES5,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_match_their_geometry() {
        assert_eq!(MODES.len(), 5);
        for m in MODES {
            let g = graphics_of(m.id).unwrap();
            assert_eq!(m.screen, Some(Size::new(g.width, 256)), "{}", m.id);
            let ColorModel::Indexed { max_entries, .. } = m.color else {
                panic!("{}", m.id);
            };
            assert_eq!(max_entries as u32, g.colours(), "{}", m.id);
            assert_eq!(m.default_palette.len() as u32, g.colours(), "{}", m.id);
            assert_eq!(m.grid, Size::new(g.ppb, 8), "{}", m.id);
            assert_eq!(m.transparency, Transparency::Mask);
            assert_eq!(g.ula_mode_bits() >> 3, g.mode);
        }
        // Mémoire de l'écran (guide de l'utilisateur, chapitre 20) : 20 Ko
        // pour 0 à 2, 10 Ko pour 4 et 5 ; début câblé (guide avancé).
        let mem: Vec<(u32, u16)> = ["sw-mode0", "sw-mode1", "sw-mode2", "sw-mode4", "sw-mode5"]
            .iter()
            .map(|id| {
                let g = graphics_of(id).unwrap();
                (g.screen_bytes(), g.base())
            })
            .collect();
        assert_eq!(
            mem,
            vec![
                (20480, 0x3000),
                (20480, 0x3000),
                (20480, 0x3000),
                (10240, 0x5800),
                (10240, 0x5800)
            ]
        );
    }

    #[test]
    fn character_cells_hold_eight_consecutive_lines() {
        let g = graphics_of("sw-mode1").unwrap();
        // Lignes 0 à 7 de la colonne 0, puis la colonne 1.
        assert_eq!(
            (0..9).map(|y| g.offset(0, y)).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4, 5, 6, 7, 640]
        );
        assert_eq!(g.offset(1, 0), 8);
        assert_eq!(g.offset(79, 255), 31 * 640 + 79 * 8 + 7);
        let g4 = graphics_of("sw-mode4").unwrap();
        assert_eq!(g4.offset(0, 8), 320);
        assert_eq!(g4.offset(39, 255) + 1, g4.screen_bytes());
    }

    #[test]
    fn pixel_bits_are_interleaved_like_mame() {
        // Mode 1 : MAME `m_map4[pattern >> (3 − p)]` = bit 7 − p (fort),
        // bit 3 − p (faible).
        let g1 = graphics_of("sw-mode1").unwrap();
        assert_eq!(g1.pixel_bits(0, 3), 0x88);
        assert_eq!(g1.pixel_bits(1, 2), 0x40);
        assert_eq!(g1.pixel_bits(3, 1), 0x01);
        // Mode 2 : pixel de gauche dans les bits 7, 5, 3, 1.
        let g2 = graphics_of("sw-mode2").unwrap();
        assert_eq!(g2.pixel_bits(0, 0b1000), 0x80);
        assert_eq!(g2.pixel_bits(0, 0b0001), 0x02);
        assert_eq!(g2.pixel_bits(1, 0b1111), 0x55);
        assert_eq!(g2.pixel_mask(0), 0xAA);
        // Mode 0 : bit 7 − p.
        let g0 = graphics_of("sw-mode0").unwrap();
        assert_eq!(g0.pixel_bits(5, 1), 0x04);
        for g in [g0, g1, g2] {
            for pos in 0..g.ppb {
                for v in 0..g.colours() {
                    assert_eq!(g.pixel_value(g.pixel_bits(pos, v), pos), v);
                }
            }
            // Les masques des pixels d'un octet couvrent l'octet sans se
            // chevaucher.
            let all = (0..g.ppb).fold(0u8, |a, p| {
                assert_eq!(a & g.pixel_mask(p), 0);
                a | g.pixel_mask(p)
            });
            assert_eq!(all, 0xFF);
        }
    }

    #[test]
    fn palette_registers_follow_the_advanced_user_guide() {
        // 16 couleurs : couleur logique n = n mod 8 ; chaque bit d'un
        // registre est « éteint » si la composante est absente.
        let g2 = graphics_of("sw-mode2").unwrap();
        let r = ula_palette(g2, DEFAULT16);
        // &FE08 : B10 B8 B2 B0 G10 G8 X X. Couleur 10 = vert (2), 8 = noir,
        // 2 = vert, 0 = noir → bleus éteints ; G10 allumé, G8 éteint.
        assert_eq!(r[0], 0b1111_0100);
        // &FE09 : X X G2 G0 R10 R8 R2 R0 → G2 allumé, G0 éteint, tous les
        // rouges éteints.
        assert_eq!(r[1], 0b0001_1111);
        // Tout blanc : tous les bits utiles à 0 ; tout noir : à 1.
        assert_eq!(ula_palette(g2, &[7; 16]), [0; 8]);
        let black = ula_palette(g2, &[0; 16]);
        for k in 0..4 {
            assert_eq!(black[2 * k], 0xFC);
            assert_eq!(black[2 * k + 1], 0x3F);
        }
        // 4 couleurs (figure 14.7b) : &FE08 = B3 B2 B1 B0 G3 G2 X X ;
        // &FE09 = X X G1 G0 R3 R2 R1 R0. Palette rouge, vert, bleu, blanc.
        let g1 = graphics_of("sw-mode1").unwrap();
        let r = ula_palette(g1, &[1, 2, 4, 7]);
        assert_eq!(r[0], 0b0011_0100, "{:08b}", r[0]);
        assert_eq!(r[1], 0b0001_0110, "{:08b}", r[1]);
        // 2 couleurs (figure 14.7a) : B1 = bit 6, B0 = bit 4, G1 = bit 2 de
        // &FE08 ; G0 = bit 4, R1 = bit 2, R0 = bit 0 de &FE09.
        let g0 = graphics_of("sw-mode0").unwrap();
        let r = ula_palette(g0, &[4, 3]);
        assert_eq!(r[0] & 0x54, 0x40);
        assert_eq!(r[1] & 0x15, 0x11);
    }

    #[test]
    fn logical_colours_of_palette_indexes() {
        let g1 = graphics_of("sw-mode1").unwrap();
        assert_eq!([0, 2, 8, 10].map(|i| g1.logical_of_index(i)), [0, 1, 2, 3]);
        let g4 = graphics_of("sw-mode4").unwrap();
        assert_eq!([0, 8].map(|i| g4.logical_of_index(i)), [0, 1]);
    }
}
