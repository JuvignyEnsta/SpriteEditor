//! Dragon 32 et Dragon 64 (Dragon Data) — sprites logiciels sur les écrans
//! graphiques du VDG MC6847 (adresses fournies par le SAM MC6883).
//!
//! Le Dragon n'a **aucun sprite matériel** : les sprites sont dessinés par
//! logiciel dans la mémoire de l'écran. Règles (référence `dragon` :
//! section `[dragon]` de `docs/hardware/verification.md` ; *Dragon 32 Information for Machine Code Users*, Dragon Data,
//! mars 1983 ; code de MAME 0.264 : `src/devices/video/mc6847.cpp`,
//! `src/devices/machine/6883sam.cpp`, `src/mame/trs/coco12_m.cpp`,
//! `src/mame/trs/dragon.cpp`) :
//!
//! ## Modes graphiques retenus (les cinq `PMODE` du BASIC)
//!
//! | `PMODE` | VDG | SAM `V2–V0` | Écran | Couleurs | Octets par ligne | Octets |
//! |---|---|---|---|---|---|---|
//! | 0 | RG2 (`GM` = 011) | 011 | 128×96 | 2 | 16 | 1 536 |
//! | 1 | CG3 (100) | 100 | 128×96 | 4 | 32 | 3 072 |
//! | 2 | RG3 (101) | 101 | 128×192 | 2 | 16 | 3 072 |
//! | 3 | CG6 (110) | 110 | 128×192 | 4 | 32 | 6 144 |
//! | 4 | RG6 (111) | 110 | 256×192 | 2 | 32 | 6 144 |
//!
//! Pixel de **gauche dans les bits de poids fort** : 4 couleurs = 2 bits par
//! pixel (pixel `x` dans les bits `7 − 2·(x mod 4)` et `6 − 2·(x mod 4)`),
//! 2 couleurs = 1 bit (bit `7 − x mod 8`) ; lignes consécutives en mémoire.
//! Les modes à 96 lignes affichent chaque ligne deux fois (diviseur
//! vertical du SAM et du VDG).
//!
//! ## Couleurs
//!
//! Le MC6847 n'a **pas de registre de palette** : le bit `CSS` (bit 3 du
//! port B du PIA 1, `$FF22`, commun à tout l'écran) choisit l'un de deux
//! jeux. 4 couleurs : `CSS` = 0 vert, jaune, bleu, rouge (valeurs 0 à 3) ;
//! `CSS` = 1 chamois, cyan, magenta, orange. 2 couleurs : `CSS` = 0 noir et
//! vert ; `CSS` = 1 noir et chamois. Bordure des modes graphiques : vert
//! (`CSS` = 0) ou chamois (`CSS` = 1). L'éditeur propose donc **un mode par
//! valeur de `CSS`** (palette imposée, `PaletteRule::Fixed`) ; changer de
//! jeu, c'est convertir vers l'autre mode.
//!
//! Codes de la palette physique (9 couleurs) : numéro de couleur du VDG tel
//! que l'emploie MAME (`s_palette` : 0 vert, 1 jaune, 2 bleu, 3 rouge,
//! 4 chamois, 5 cyan, 6 magenta, 7 orange, 8 noir), soit `4 × CSS +
//! valeur` en 4 couleurs. Couleurs d'affichage : celles de MAME 0.264 (le
//! noir y vaut `#263016`) ; le signal réel n'a pas été mesuré.
//!
//! Le Dragon est en **PAL** : les couleurs d'artefact des NTSC (CoCo,
//! `PMODE 4` noir et blanc vu en rouge et bleu) n'existent pas sur lui et ne
//! sont pas modélisées. MAME simule par défaut le mélange de chrominance
//! d'un décodeur PAL entre lignes paires et impaires (`process_artifacts_pal`,
//! modes 4 couleurs) : effet du téléviseur, non modélisé (coupé pour la
//! comparaison de `sprite-verify dragon`, mesuré une fois à titre indicatif).
//!
//! ## Modes exclus
//!
//! - modes VDG sans `PMODE` (CG1 64×64, RG1 128×64, CG2 128×64) : le BASIC
//!   ne les emploie pas ; même codage que les modes retenus ;
//! - semi-graphiques SG4, SG6 (et SG8, SG12, SG24 obtenus par le SAM) :
//!   cellules de caractère de 2×2 ou 2×3 blocs, une couleur par cellule
//!   (plus le noir) ; c'est un modèle à attributs par cellule, à résolution
//!   de 64×32 en SG4, que l'éditeur ne propose pas encore.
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

/// Les 9 couleurs du MC6847, code = index de `s_palette` de MAME 0.264
/// (`mc6847.cpp`) : `4 × CSS + valeur` pour les 8 couleurs des modes à
/// 4 couleurs, 8 = noir. RVB : celles de MAME.
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("vert"), 0x30D200),
    c(1, ts!("jaune"), 0xC1E500),
    c(2, ts!("bleu"), 0x4C3AB4),
    c(3, ts!("rouge"), 0x9A3236),
    c(4, ts!("chamois"), 0xBFC8AD),
    c(5, ts!("cyan"), 0x41AF71),
    c(6, ts!("magenta"), 0xC84EF0),
    c(7, ts!("orange"), 0xD47F00),
    c(8, ts!("noir"), 0x263016),
];

/// Palette physique du Dragon (9 couleurs du VDG).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Code du noir.
pub const BLACK: u32 = 8;

/// Jeux de 4 couleurs (`CSS` = 0, `CSS` = 1), dans l'ordre des valeurs de
/// pixel.
pub const SETS4: [[u32; 4]; 2] = [[0, 1, 2, 3], [4, 5, 6, 7]];

/// Jeux de 2 couleurs (`CSS` = 0 : noir, vert ; `CSS` = 1 : noir, chamois).
pub const SETS2: [[u32; 2]; 2] = [[BLACK, 0], [BLACK, 4]];

/// Code de la couleur de la bordure des modes graphiques selon `CSS`.
pub const fn border(css: u8) -> u32 {
    if css == 0 { 0 } else { 4 }
}

/// Géométrie d'un mode graphique du Dragon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Graphics {
    /// Numéro du mode du BASIC (`PMODE`, 0 à 4).
    pub pmode: u8,
    /// Jeu de couleurs (bit `CSS`, 0 ou 1).
    pub css: u8,
    /// Pixels par octet (4 ou 8).
    pub ppb: u32,
    /// Largeur en pixels (128 ou 256).
    pub width: u32,
    /// Lignes de l'écran (96 ou 192).
    pub lines: u32,
    /// Bits `GM2 GM1 GM0` du VDG (0 à 7).
    pub vdg_gm: u8,
    /// Mode `V2 V1 V0` du SAM (0 à 7).
    pub sam_v: u8,
}

impl Graphics {
    /// Octets par ligne (16 ou 32).
    pub const fn bytes_per_line(self) -> u32 {
        self.width / self.ppb
    }

    /// Octets de l'écran.
    pub const fn screen_bytes(self) -> u32 {
        self.bytes_per_line() * self.lines
    }

    /// Bits par pixel (2 ou 1).
    pub const fn bpp(self) -> u32 {
        8 / self.ppb
    }

    /// Valeur des bits 3 à 7 du port B du PIA 1 (`$FF22`) : `A/G` (bit 7),
    /// `GM2`–`GM0` (bits 6 à 4), `CSS` (bit 3) ; les bits 0 à 2 (imprimante,
    /// son, taille de RAM / ROM du Dragon 64) sont à conserver.
    pub const fn pia_bits(self) -> u8 {
        0x80 | (self.vdg_gm << 4) | (self.css << 3)
    }

    /// Codes de la palette imposée, dans l'ordre des valeurs de pixel.
    pub fn codes(self) -> &'static [u32] {
        let css = usize::from(self.css & 1);
        if self.ppb == 4 {
            &SETS4[css]
        } else {
            &SETS2[css]
        }
    }
}

/// Géométrie du mode `mode_id` (`sw-pmode0-css0` … `sw-pmode4-css1`) ;
/// `None` pour un mode d'une autre machine.
///
/// ```
/// use sprite_hardware::profiles::dragon::graphics_of;
/// let g = graphics_of("sw-pmode4-css1").unwrap();
/// assert_eq!((g.width, g.lines, g.bytes_per_line(), g.pia_bits()), (256, 192, 32, 0xF8));
/// assert_eq!(graphics_of("sw-pmode1-css0").unwrap().sam_v, 4);
/// assert_eq!(graphics_of("sw-48k"), None);
/// ```
pub fn graphics_of(mode_id: &str) -> Option<Graphics> {
    let rest = mode_id.strip_prefix("sw-pmode")?;
    let (pm, css) = rest.split_once("-css")?;
    let pmode: u8 = pm.parse().ok().filter(|&p| p <= 4)?;
    let css: u8 = css.parse().ok().filter(|&c| c <= 1)?;
    // (ppb, largeur, lignes, GM du VDG, V du SAM) : fiche du MC6847 et
    // diviseurs du SAM (MAME `6883sam.h`, `counter_carry_bit3/4`).
    let (ppb, width, lines, vdg_gm, sam_v) = match pmode {
        0 => (8, 128, 96, 0b011, 0b011),
        1 => (4, 128, 96, 0b100, 0b100),
        2 => (8, 128, 192, 0b101, 0b101),
        3 => (4, 128, 192, 0b110, 0b110),
        _ => (8, 256, 192, 0b111, 0b110),
    };
    Some(Graphics {
        pmode,
        css,
        ppb,
        width,
        lines,
        vdg_gm,
        sam_v,
    })
}

const NOTES4: &str = ts!(
    "Mode graphique à 4 couleurs du VDG MC6847 : 2 bits par pixel, 4 pixels par octet, pixel de gauche \
    dans les bits de poids fort, 32 octets par ligne. Palette imposée par le bit CSS (commun à l'écran) : \
    l'autre jeu est un autre mode. Aucun sprite matériel : sprite logiciel masqué, positionné au pixel \
    près (décalages précalculés). Ratio des pixels non mesuré."
);

const NOTES2: &str = ts!(
    "Mode graphique à 2 couleurs du VDG MC6847 : 1 bit par pixel, 8 pixels par octet, pixel de gauche dans \
    le bit 7. Palette imposée par le bit CSS (noir et vert, ou noir et chamois). Aucun sprite matériel : \
    sprite logiciel masqué, positionné au pixel près (décalages précalculés). Ratio des pixels non mesuré."
);

const fn mode(
    id: &'static str,
    name: &'static str,
    width: u32,
    lines: u32,
    colours: u32,
    codes: &'static [u32],
    pixel_aspect: PixelAspect,
) -> ModeProfile {
    let screen = Size::new(width, lines);
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(screen),
        pixel_aspect,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: colours as usize,
            rule: PaletteRule::Fixed(codes),
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any { max: screen },
        default_size: Size::new(16, 16),
        grid: Size::new(8 / (colours / 2), 8),
        constraints: &[],
        limits: None,
        default_palette: codes,
        support: SupportLevel::NativeExport,
        notes: if colours == 4 { NOTES4 } else { NOTES2 },
        references: &["dragon"],
        composition: None,
    }
}

/// Modes du Dragon : `PMODE` 0 à 4, chacun avec `CSS` = 0 et `CSS` = 1.
/// Les pixels des modes de 128 pixels sur 192 lignes sont deux fois plus
/// larges que hauts (même durée de ligne que le 256 pixels).
pub const MODES: &[ModeProfile] = &[
    mode(
        "sw-pmode4-css0",
        ts!("PMODE 4, CSS 0 : logiciel, 256×192, noir et vert"),
        256,
        192,
        2,
        &SETS2[0],
        PixelAspect::SQUARE,
    ),
    mode(
        "sw-pmode4-css1",
        ts!("PMODE 4, CSS 1 : logiciel, 256×192, noir et chamois"),
        256,
        192,
        2,
        &SETS2[1],
        PixelAspect::SQUARE,
    ),
    mode(
        "sw-pmode3-css0",
        ts!("PMODE 3, CSS 0 : logiciel, 128×192, vert, jaune, bleu, rouge"),
        128,
        192,
        4,
        &SETS4[0],
        PixelAspect::WIDE,
    ),
    mode(
        "sw-pmode3-css1",
        ts!("PMODE 3, CSS 1 : logiciel, 128×192, chamois, cyan, magenta, orange"),
        128,
        192,
        4,
        &SETS4[1],
        PixelAspect::WIDE,
    ),
    mode(
        "sw-pmode2-css0",
        ts!("PMODE 2, CSS 0 : logiciel, 128×192, noir et vert"),
        128,
        192,
        2,
        &SETS2[0],
        PixelAspect::WIDE,
    ),
    mode(
        "sw-pmode2-css1",
        ts!("PMODE 2, CSS 1 : logiciel, 128×192, noir et chamois"),
        128,
        192,
        2,
        &SETS2[1],
        PixelAspect::WIDE,
    ),
    mode(
        "sw-pmode1-css0",
        ts!("PMODE 1, CSS 0 : logiciel, 128×96, vert, jaune, bleu, rouge"),
        128,
        96,
        4,
        &SETS4[0],
        PixelAspect::SQUARE,
    ),
    mode(
        "sw-pmode1-css1",
        ts!("PMODE 1, CSS 1 : logiciel, 128×96, chamois, cyan, magenta, orange"),
        128,
        96,
        4,
        &SETS4[1],
        PixelAspect::SQUARE,
    ),
    mode(
        "sw-pmode0-css0",
        ts!("PMODE 0, CSS 0 : logiciel, 128×96, noir et vert"),
        128,
        96,
        2,
        &SETS2[0],
        PixelAspect::SQUARE,
    ),
    mode(
        "sw-pmode0-css1",
        ts!("PMODE 0, CSS 1 : logiciel, 128×96, noir et chamois"),
        128,
        96,
        2,
        &SETS2[1],
        PixelAspect::SQUARE,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_match_their_geometry() {
        assert_eq!(MODES.len(), 10);
        for m in MODES {
            let g = graphics_of(m.id).unwrap();
            assert_eq!(m.screen, Some(Size::new(g.width, g.lines)), "{}", m.id);
            assert_eq!(m.default_palette, g.codes(), "{}", m.id);
            assert_eq!(m.transparency, Transparency::Mask);
            let ColorModel::Indexed { max_entries, .. } = m.color else {
                panic!("{}", m.id);
            };
            assert_eq!(max_entries, 1 << g.bpp(), "{}", m.id);
            assert_eq!(m.grid.width, g.ppb, "{}", m.id);
        }
        // Tailles des écrans du BASIC : 1,5 Ko (PMODE 0), 3 Ko (1 et 2),
        // 6 Ko (3 et 4).
        let bytes: Vec<u32> = (0..5)
            .map(|p| {
                graphics_of(&format!("sw-pmode{p}-css0"))
                    .unwrap()
                    .screen_bytes()
            })
            .collect();
        assert_eq!(bytes, vec![1536, 3072, 3072, 6144, 6144]);
        assert!(graphics_of("sw-pmode5-css0").is_none());
        assert!(graphics_of("sw-pmode4-css2").is_none());
    }

    #[test]
    fn colour_sets_follow_the_vdg() {
        // 4 couleurs : numéro = 4 × CSS + valeur (MAME : color_base 0 ou 4).
        for css in 0..2u8 {
            for v in 0..4u32 {
                assert_eq!(SETS4[usize::from(css)][v as usize], 4 * u32::from(css) + v);
            }
        }
        // PIA : A/G, GM, CSS.
        let p0 = graphics_of("sw-pmode0-css0").unwrap();
        assert_eq!(p0.pia_bits(), 0xB0);
        assert_eq!(graphics_of("sw-pmode3-css1").unwrap().pia_bits(), 0xE8);
        assert_eq!((border(0), border(1)), (0, 4));
        assert_eq!(PALETTE.len(), 9);
        assert_eq!(PALETTE[BLACK as usize].rgb, Rgba8::rgb(0x26, 0x30, 0x16));
    }
}
