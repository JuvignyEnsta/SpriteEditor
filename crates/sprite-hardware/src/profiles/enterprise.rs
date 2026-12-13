//! Enterprise 64/128 — sprites logiciels dans les modes PIXEL, LPIXEL et
//! ATTRIBUTE de la puce Nick.
//!
//! Règles (référence `enterprise-nick`, voir `docs/hardware/verification.md`) :
//!
//! - Nick affiche ce que décrit une table de paramètres de lignes (LPT) ; les
//!   profils retiennent un écran de 256 lignes en mode PIXEL, 40 créneaux de
//!   2 octets par ligne (marges 11 et 51) : **80 octets par ligne**, adresse
//!   Nick d'un octet `y × 80 + x / pixels_par_octet` ;
//! - 2, 4, 16 ou 256 couleurs : 640, 320, 160 ou 80 pixels par ligne ;
//! - un octet de couleur Nick vaut `G0 R0 B0 G1 R1 B1 G2 R2` du bit 7 au
//!   bit 0, où l'indice 2 est le poids fort (rouge et vert sur 3 bits, bleu
//!   sur 2). Le code matériel de l'éditeur est `r << 5 | g << 2 | b`
//!   (« RRRGGGBB »), converti vers l'octet Nick par l'encodeur ;
//! - les couleurs 0 à 7 (COL0–COL7) appartiennent à l'entrée de LPT ; en
//!   16 couleurs, les couleurs 8 à 15 valent `8 × FIXBIAS + (n − 8)` en
//!   octets Nick : un bloc de 8 couleurs **commun à tout l'écran** qui ne
//!   diffère que par les bits de poids fort de R, V et B
//!   ([`PaletteRule::NickFixBias`]) ;
//! - en 256 couleurs, l'octet de l'écran est la couleur : mode modélisé en
//!   couleur directe 3-3-2 ;
//! - **LPIXEL** (mode d'affichage 7) : un seul octet par créneau, chaque
//!   pixel deux fois plus large qu'en PIXEL ; même codage des octets,
//!   **40 octets par ligne** (320, 160, 80 ou 40 pixels) — MAME `nick.cpp`,
//!   `do_lpixel`, `write_pixels_lpixel` ;
//! - **ATTRIBUTE** (mode d'affichage 2) : par créneau, un octet d'attribut
//!   lu en LD1 (quartet fort = couleur de fond, quartet faible = couleur
//!   d'avant-plan, parmi les 16 couleurs COL0–7 et le bloc FIXBIAS) et un
//!   octet de motif lu en LD2 (8 points doublés, bit 7 = gauche, 1 =
//!   avant-plan) — MAME `do_attr` : 320×256, **2 couleurs par cellule 8×1**
//!   à condition que chaque entrée de LPT ne couvre qu'une ligne (MAME
//!   recharge LD1 à chaque ligne d'une même entrée : les attributs y
//!   seraient communs à toutes ses lignes). Le programme d'exemple utilise
//!   donc une entrée de LPT par ligne.
//!
//! Non géré pour l'instant : mode entrelacé 640×512, palettes différentes
//! selon les bandes de lignes, modes caractères.

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

/// Palette physique : 256 couleurs, rouge et vert sur 3 bits, bleu sur 2.
const RGB332: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 3,
    g_bits: 3,
    b_bits: 2,
};

/// Code éditeur `RRRGGGBB`.
const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r << 5 | g << 2 | b
}

/// Palette par défaut : noir, blanc, rouge, vert, bleu, jaune, cyan, magenta,
/// puis le bloc FIXBIAS 0 (octets Nick 0 à 7 : combinaisons des bits de
/// poids fort, niveaux 4 sur 7 en rouge et vert, 2 sur 3 en bleu). Simple
/// point de départ.
const DEFAULT_16: &[u32] = &[
    rgb(0, 0, 0),
    rgb(7, 7, 3),
    rgb(7, 0, 0),
    rgb(0, 7, 0),
    rgb(0, 0, 3),
    rgb(7, 7, 0),
    rgb(0, 7, 3),
    rgb(7, 0, 3),
    rgb(0, 0, 0),
    rgb(4, 0, 0),
    rgb(0, 4, 0),
    rgb(4, 4, 0),
    rgb(0, 0, 2),
    rgb(4, 0, 2),
    rgb(0, 4, 2),
    rgb(4, 4, 2),
];

/// Rapport largeur/hauteur des pixels selon la largeur de l'écran (640
/// pixels = demi-largeur, 320 = carrés).
const fn aspect_for(width: u32) -> PixelAspect {
    match width {
        640 => PixelAspect::TALL,
        320 => PixelAspect::SQUARE,
        160 => PixelAspect::WIDE,
        80 => PixelAspect { x: 4, y: 1 },
        _ => PixelAspect { x: 8, y: 1 },
    }
}

/// Mode PIXEL ou LPIXEL indexé : 8, 4 ou 2 pixels par octet (2, 4 ou
/// 16 couleurs) sur `bytes_per_line` octets par ligne (80 en PIXEL, 40 en
/// LPIXEL).
const fn pixel_mode(
    id: &'static str,
    name: &'static str,
    pixels_per_byte: u32,
    bytes_per_line: u32,
    rule: PaletteRule,
    notes: &'static str,
) -> ModeProfile {
    let width = bytes_per_line * pixels_per_byte;
    let inks = 1usize << (8 / pixels_per_byte);
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(width, 256)),
        pixel_aspect: aspect_for(width),
        color: ColorModel::Indexed {
            physical: RGB332,
            max_entries: inks,
            rule,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: pixels_per_byte,
            max: Size::new(width, 256),
        },
        default_size: if width == 640 {
            Size::new(32, 16)
        } else if width >= 160 {
            Size::new(16, 16)
        } else {
            Size::new(8, 16)
        },
        grid: Size::new(pixels_per_byte, 8),
        constraints: &[],
        limits: None,
        default_palette: DEFAULT_16.split_at(inks).0,
        support: SupportLevel::NativeExport,
        notes,
        references: &["enterprise-nick"],
        composition: None,
    }
}

/// Modes de l'Enterprise (modes PIXEL, LPIXEL et ATTRIBUTE de Nick, écran de
/// 256 lignes).
pub const MODES: &[ModeProfile] = &[
    pixel_mode(
        "sw-pixel2",
        ts!("Logiciel, PIXEL 2 couleurs (640×256)"),
        8,
        80,
        PaletteRule::Free,
        ts!(
            "8 pixels par octet (bit 7 = gauche), 80 octets par ligne ; couleurs COL0 et COL1 de la LPT."
        ),
    ),
    pixel_mode(
        "sw-pixel4",
        ts!("Logiciel, PIXEL 4 couleurs (320×256)"),
        4,
        80,
        PaletteRule::Free,
        ts!(
            "4 pixels par octet, bits entrelacés (pixel i : bits 3−i et 7−i), 80 octets par ligne ; COL0 à COL3."
        ),
    ),
    pixel_mode(
        "sw-pixel16",
        ts!("Logiciel, PIXEL 16 couleurs (160×256)"),
        2,
        80,
        PaletteRule::NickFixBias,
        ts!(
            "2 pixels par octet, bits entrelacés ; couleurs 0–7 libres, 8–15 = bloc FIXBIAS commun à l'écran."
        ),
    ),
    direct_mode(
        "sw-pixel256",
        ts!("Logiciel, PIXEL 256 couleurs (80×256)"),
        80,
        ts!("Un octet de couleur Nick par pixel (G0 R0 B0 G1 R1 B1 G2 R2), 80 octets par ligne."),
    ),
    pixel_mode(
        "sw-lpixel2",
        ts!("Logiciel, LPIXEL 2 couleurs (320×256)"),
        8,
        40,
        PaletteRule::Free,
        ts!(
            "LPIXEL : pixels deux fois plus larges qu'en PIXEL, 8 pixels par octet (bit 7 = gauche), 40 octets par \
         ligne ; COL0 et COL1 de la LPT."
        ),
    ),
    pixel_mode(
        "sw-lpixel4",
        ts!("Logiciel, LPIXEL 4 couleurs (160×256)"),
        4,
        40,
        PaletteRule::Free,
        ts!(
            "LPIXEL : 4 pixels par octet, bits entrelacés comme en PIXEL, 40 octets par ligne ; COL0 à COL3."
        ),
    ),
    pixel_mode(
        "sw-lpixel16",
        ts!("Logiciel, LPIXEL 16 couleurs (80×256)"),
        2,
        40,
        PaletteRule::NickFixBias,
        ts!(
            "LPIXEL : 2 pixels par octet, 40 octets par ligne ; couleurs 0–7 libres, 8–15 = bloc FIXBIAS commun à \
         l'écran."
        ),
    ),
    direct_mode(
        "sw-lpixel256",
        ts!("Logiciel, LPIXEL 256 couleurs (40×256)"),
        40,
        ts!("LPIXEL : un octet de couleur Nick par pixel, 40 octets par ligne."),
    ),
    ModeProfile {
        id: "sw-attr",
        name: ts!("Logiciel, ATTRIBUTE (320×256, 16 couleurs, 2 par cellule 8×1)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(320, 256)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: RGB332,
            max_entries: 16,
            rule: PaletteRule::NickFixBias,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 8,
            max: Size::new(320, 256),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 1),
        constraints: &[
            Constraint::ColorsPerBlock {
                block: Size::new(8, 1),
                max: 2,
            },
            Constraint::UniformBlockMask {
                block: Size::new(8, 1),
            },
        ],
        limits: None,
        default_palette: DEFAULT_16,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Par cellule de 8 points × 1 ligne : un octet de motif (bit 7 = gauche, 1 = avant-plan) et un octet \
                d'attribut (quartet fort = fond, quartet faible = avant-plan) : 2 couleurs par cellule parmi 16 \
                (0–7 libres, 8–15 = bloc FIXBIAS). Le sprite remplace des cellules entières (attribut compris) : \
                chaque cellule est entièrement opaque ou transparente, et le sprite se place à 8 points près. Une \
                entrée de LPT par ligne (cellules 8×1)."
        ),
        references: &["enterprise-nick"],
        composition: None,
    },
];

/// Mode PIXEL ou LPIXEL 256 couleurs : couleur directe 3-3-2, un octet par
/// pixel sur `width` octets par ligne.
const fn direct_mode(
    id: &'static str,
    name: &'static str,
    width: u32,
    notes: &'static str,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(width, 256)),
        pixel_aspect: aspect_for(width),
        color: ColorModel::Direct {
            r_bits: 3,
            g_bits: 3,
            b_bits: 2,
            alpha: false,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(width, 256),
        },
        default_size: Size::new(width / 10, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: &[],
        support: SupportLevel::NativeExport,
        notes,
        references: &["enterprise-nick"],
        composition: None,
    }
}

/// Mode d'affichage de Nick (bits 3–1 de l'octet de mode MB d'une entrée de
/// LPT).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NickDisplay {
    /// PIXEL (1) : deux octets par créneau.
    Pixel,
    /// ATTRIBUTE (2) : un attribut (LD1) et un motif (LD2) par créneau.
    Attribute,
    /// LPIXEL (7) : un octet par créneau, pixels doublés.
    LPixel,
}

impl NickDisplay {
    /// Valeur des bits 3–1 de MB.
    pub fn code(self) -> u8 {
        match self {
            NickDisplay::Pixel => 1,
            NickDisplay::Attribute => 2,
            NickDisplay::LPixel => 7,
        }
    }
}

/// Géométrie d'un mode logiciel de l'Enterprise (écran de 256 lignes, marges
/// de LPT 11 et 51 : 40 créneaux par ligne).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NickLayout {
    /// Mode d'affichage.
    pub display: NickDisplay,
    /// Pixels par octet de motif (8, 4, 2, 1).
    pub pixels_per_byte: u32,
    /// Octets de motif par ligne (80 en PIXEL, 40 en LPIXEL et ATTRIBUTE).
    pub bytes_per_line: u32,
    /// Bits de couleur de MB (0 = 2, 1 = 4, 2 = 16, 3 = 256 couleurs ; 0 en
    /// ATTRIBUTE, où MAME ne les lit pas).
    pub colour_mode: u8,
}

impl NickLayout {
    /// Octet de mode MB d'une entrée de LPT de l'image : bits de couleur
    /// (6–5), VRES (bit 4), mode d'affichage (3–1).
    pub fn mode_byte(self) -> u8 {
        self.colour_mode << 5 | 0x10 | self.display.code() << 1
    }

    /// Largeur de l'écran en pixels.
    pub fn width(self) -> u32 {
        self.bytes_per_line * self.pixels_per_byte
    }
}

/// Géométrie d'un mode, `None` hors des modes de l'Enterprise.
pub fn layout(mode_id: &str) -> Option<NickLayout> {
    let (display, ppb) = match mode_id {
        "sw-pixel2" => (NickDisplay::Pixel, 8),
        "sw-pixel4" => (NickDisplay::Pixel, 4),
        "sw-pixel16" => (NickDisplay::Pixel, 2),
        "sw-pixel256" => (NickDisplay::Pixel, 1),
        "sw-lpixel2" => (NickDisplay::LPixel, 8),
        "sw-lpixel4" => (NickDisplay::LPixel, 4),
        "sw-lpixel16" => (NickDisplay::LPixel, 2),
        "sw-lpixel256" => (NickDisplay::LPixel, 1),
        "sw-attr" => (NickDisplay::Attribute, 8),
        _ => return None,
    };
    let colour_mode = match (display, ppb) {
        (NickDisplay::Attribute, _) | (_, 8) => 0,
        (_, 4) => 1,
        (_, 2) => 2,
        _ => 3,
    };
    Some(NickLayout {
        display,
        pixels_per_byte: ppb,
        bytes_per_line: if display == NickDisplay::Pixel {
            80
        } else {
            40
        },
        colour_mode,
    })
}

/// Pixels par octet d'un mode PIXEL ou LPIXEL (même codage des octets),
/// `None` pour ATTRIBUTE et hors de l'Enterprise.
pub fn pixels_per_byte(mode_id: &str) -> Option<u32> {
    layout(mode_id)
        .filter(|l| l.display != NickDisplay::Attribute)
        .map(|l| l.pixels_per_byte)
}

/// Modèle d'Enterprise visé par un export : quantité de RAM interne.
///
/// Référence `[enterprise-ep64]` de `docs/hardware/verification.md` :
/// spécification d'EXOS 2.1, ch. 2 et 5 (segments `&FC`–`&FF` = 64 Ko
/// internes, `&F8`–`&FB` = second bloc de 64 Ko ; le segment de RAM de plus
/// petit numéro devient le « segment de la page zéro », qui reste en page 0
/// du Z80) et MAME 0.264 `ep64.cpp` (`dave_64k_mem` : seule la RAM vidéo
/// `&3F0000`–`&3FFFFF` ; `dave_128k_mem` ajoute `&3E0000`–`&3EFFFF`).
/// Nick n'adresse que `&FC`–`&FF` sur les deux modèles : sur l'Enterprise 64,
/// **toute la RAM est de la RAM vidéo**, y compris la page 0 d'un programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EpModel {
    /// Enterprise 64 : 4 segments de RAM, `&FC`–`&FF`.
    Ep64,
    /// Enterprise 128 : 8 segments de RAM, `&F8`–`&FF` (modèle par défaut
    /// des exports, vérifié le premier).
    #[default]
    Ep128,
}

impl EpModel {
    /// Premier segment de RAM interne (`&FC` ou `&F8`) ; le dernier est
    /// toujours `&FF`, segment système d'EXOS.
    pub fn first_ram_segment(self) -> u8 {
        match self {
            EpModel::Ep64 => 0xFC,
            EpModel::Ep128 => 0xF8,
        }
    }

    /// RAM interne en octets (65 536 ou 131 072).
    pub fn ram_bytes(self) -> u32 {
        (0x100 - u32::from(self.first_ram_segment())) * 0x4000
    }

    /// Segment de la page zéro (EXOS : segment de RAM de plus petit
    /// numéro), où une application de type 5 est chargée en `&0100`.
    pub fn page_zero_segment(self) -> u8 {
        self.first_ram_segment()
    }

    /// Vrai si le segment de la page zéro est un segment vidéo (adressé par
    /// Nick, `&FC`–`&FF`) : c'est le cas de l'Enterprise 64.
    pub fn page_zero_is_video(self) -> bool {
        self.page_zero_segment() >= 0xFC
    }

    /// Nom affiché du modèle.
    pub fn name(self) -> &'static str {
        match self {
            EpModel::Ep64 => "Enterprise 64",
            EpModel::Ep128 => "Enterprise 128",
        }
    }
}

/// Octet de couleur Nick d'un code éditeur `RRRGGGBB`.
///
/// Bits de l'octet Nick (7 → 0) : G0 R0 B0 G1 R1 B1 G2 R2, l'indice 2 étant
/// le poids fort (rouge et vert : bits 2, 1, 0 ; bleu : bits 1, 0, notés ici
/// B1 B0).
pub fn nick_color(code: u32) -> u8 {
    let (r, g, b) = (code >> 5 & 7, code >> 2 & 7, code & 3);
    let bit = |v: u32, k: u32| ((v >> k) & 1) as u8;
    bit(r, 2)
        | bit(g, 2) << 1
        | bit(b, 1) << 2
        | bit(r, 1) << 3
        | bit(g, 1) << 4
        | bit(b, 0) << 5
        | bit(r, 0) << 6
        | bit(g, 0) << 7
}

/// Code éditeur `RRRGGGBB` d'un octet de couleur Nick (inverse de
/// [`nick_color`]).
pub fn code_of_nick(byte: u8) -> u32 {
    let b = u32::from(byte);
    let bit = |k: u32| (b >> k) & 1;
    let r = bit(0) << 2 | bit(3) << 1 | bit(6);
    let g = bit(1) << 2 | bit(4) << 1 | bit(7);
    let bl = bit(2) << 1 | bit(5);
    rgb(r, g, bl)
}

/// FIXBIAS (0–31) d'une palette de 16 couleurs dont les entrées 8 à 15
/// forment un bloc valide, `None` sinon.
pub fn fixbias(codes: &[u32]) -> Option<u8> {
    let block = codes.get(8..16)?;
    let first = nick_color(*block.first()?);
    let bias = first >> 3;
    block
        .iter()
        .enumerate()
        .all(|(n, &c)| nick_color(c) == (bias << 3) | n as u8)
        .then_some(bias)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nick_color_bits() {
        // Vecteurs du dossier (code de MAME) : &49 = rouge vif, &92 = vert
        // vif, &24 = bleu vif, &01 = rouge de poids fort seul.
        assert_eq!(nick_color(rgb(7, 0, 0)), 0x49);
        assert_eq!(nick_color(rgb(0, 7, 0)), 0x92);
        assert_eq!(nick_color(rgb(0, 0, 3)), 0x24);
        assert_eq!(nick_color(rgb(4, 0, 0)), 0x01);
        for b in 0..=255u8 {
            assert_eq!(nick_color(code_of_nick(b)), b);
        }
        // Palette par défaut : bloc FIXBIAS 0.
        assert_eq!(fixbias(DEFAULT_16), Some(0));
        let mut bad = DEFAULT_16.to_vec();
        bad[9] = rgb(7, 7, 3);
        assert_eq!(fixbias(&bad), None);
    }

    #[test]
    fn models() {
        assert_eq!(EpModel::default(), EpModel::Ep128);
        assert_eq!(EpModel::Ep64.ram_bytes(), 65_536);
        assert_eq!(EpModel::Ep128.ram_bytes(), 131_072);
        assert_eq!(EpModel::Ep64.page_zero_segment(), 0xFC);
        assert_eq!(EpModel::Ep128.page_zero_segment(), 0xF8);
        assert!(EpModel::Ep64.page_zero_is_video());
        assert!(!EpModel::Ep128.page_zero_is_video());
    }

    #[test]
    fn layouts() {
        // PIXEL 16 couleurs : MB = &52 (valeur du programme d'exemple vérifié).
        let l = layout("sw-pixel16").unwrap();
        assert_eq!(
            (l.mode_byte(), l.width(), l.bytes_per_line),
            (0x52, 160, 80)
        );
        // LPIXEL (mode 7) : 40 octets, pixels doublés.
        let l = layout("sw-lpixel2").unwrap();
        assert_eq!(
            (l.mode_byte(), l.width(), l.bytes_per_line),
            (0x1E, 320, 40)
        );
        assert_eq!(layout("sw-lpixel256").unwrap().width(), 40);
        // ATTRIBUTE (mode 2) : 320 points, pas de pixels_per_byte « PIXEL ».
        let l = layout("sw-attr").unwrap();
        assert_eq!((l.mode_byte(), l.width()), (0x14, 320));
        assert_eq!(pixels_per_byte("sw-attr"), None);
        for m in MODES {
            let l = layout(m.id).unwrap();
            assert_eq!(m.screen, Some(Size::new(l.width(), 256)), "{}", m.id);
        }
    }
}
