//! PC CGA (IBM Color/Graphics Monitor Adapter) — sprites logiciels.
//!
//! Règles (référence `pc-cga`, voir `docs/hardware/verification.md`) :
//!
//! - **couleurs** : signal numérique RGBI, 16 couleurs ; code matériel
//!   `I R V B` (bit 3 intensité, bit 2 rouge, bit 1 vert, bit 0 bleu). Le
//!   code 6 (rouge + vert sans intensité) est affiché **marron** par le
//!   moniteur IBM 5153 et la plupart des moniteurs RGBI, qui réduisent le
//!   vert : d'environ un tiers selon une source, de moitié selon l'usage
//!   (`#AA5500`), valeur que DOSBox affiche (170, 85, 0) et que l'éditeur
//!   retient (désaccord consigné dans `verification.md`) ;
//! - **160×100 en 16 couleurs** : mode texte 80×25 modifié. Le 6845 est
//!   reprogrammé à 2 lignes de balayage par rangée (R9 = 1) et 100 rangées
//!   affichées (R6 = 64h ; R4 = 7Fh, R7 = 70h), le clignotement est coupé
//!   (bit 5 du registre de mode `3D8h` à 0 : valeur 09h) pour que le
//!   quartet haut de l'attribut donne 16 couleurs de fond, et chaque
//!   cellule contient le caractère `DEh` (moitié droite pleine). Chaque
//!   cellule affiche donc **deux pixels indépendants** : à gauche le fond
//!   (quartet haut de l'attribut), à droite l'encre (quartet bas). Aucune
//!   contrainte ne lie les deux pixels d'une cellule ;
//! - **320×200 en 4 couleurs** (modes BIOS 4 et 5) : valeur de pixel 0 =
//!   couleur de fond (bits 0–3 du registre `3D9h`, une des 16) ; valeurs 1
//!   à 3 = un des six jeux fixes ([`PALETTES`]) : palette 0 (vert, rouge,
//!   marron), palette 1 (cyan, magenta, gris clair) — bit 5 de `3D9h` — ou
//!   palette du mode 5 (cyan, rouge, gris clair : bit 2 de `3D8h`, salve de
//!   couleur coupée, non documentée par IBM, sur moniteur RGB), chacune
//!   avec ou sans intensité (bit 4 de `3D9h`, pour tout l'écran) ;
//! - aucun sprite matériel ; transparence par **masque logiciel** (la
//!   valeur 0 est la couleur de fond, elle n'est pas transparente) ;
//! - pixels de rapport 5:6 (largeur:hauteur) dans les deux modes : 640 ou
//!   320 points sur 200 lignes affichés en 4:3.
//!
//! Mémoire : voir `sprite_formats::native::cga` (entrelacement des lignes
//! paires et impaires du 320×200, attributs du 160×100).

use crate::model::*;
use sprite_core::{HwColor, Rgba8, Size, Transparency};
use sprite_i18n::ts;

const fn c(code: u32, name: &'static str, rgb: u32) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::from_rgb24(rgb),
    }
}

/// Les 16 couleurs RGBI (code `I R V B`), telles que DOSBox les affiche
/// (marron du moniteur 5153 compris).
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x000000),
    c(1, ts!("bleu"), 0x0000AA),
    c(2, ts!("vert"), 0x00AA00),
    c(3, ts!("cyan"), 0x00AAAA),
    c(4, ts!("rouge"), 0xAA0000),
    c(5, ts!("magenta"), 0xAA00AA),
    c(6, ts!("marron"), 0xAA5500),
    c(7, ts!("gris clair"), 0xAAAAAA),
    c(8, ts!("gris foncé"), 0x555555),
    c(9, ts!("bleu clair"), 0x5555FF),
    c(10, ts!("vert clair"), 0x55FF55),
    c(11, ts!("cyan clair"), 0x55FFFF),
    c(12, ts!("rouge clair"), 0xFF5555),
    c(13, ts!("magenta clair"), 0xFF55FF),
    c(14, ts!("jaune"), 0xFFFF55),
    c(15, ts!("blanc"), 0xFFFFFF),
];

/// Palette physique RGBI.
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Palette imposée du 160×100 : la valeur de pixel est le code RGBI.
const IDENTITY: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Les six jeux de couleurs du 320×200 (valeurs de pixel 1, 2, 3), dans
/// l'ordre de [`Mode4Palette::ALL`].
pub const PALETTES: &[ColorSet] = &[
    ColorSet {
        name: ts!("palette 0 (vert, rouge, marron)"),
        codes: &[2, 4, 6],
    },
    ColorSet {
        name: ts!("palette 0 intense (vert clair, rouge clair, jaune)"),
        codes: &[10, 12, 14],
    },
    ColorSet {
        name: ts!("palette 1 (cyan, magenta, gris clair)"),
        codes: &[3, 5, 7],
    },
    ColorSet {
        name: ts!("palette 1 intense (cyan clair, magenta clair, blanc)"),
        codes: &[11, 13, 15],
    },
    ColorSet {
        name: ts!("mode 5 (cyan, rouge, gris clair)"),
        codes: &[3, 4, 7],
    },
    ColorSet {
        name: ts!("mode 5 intense (cyan clair, rouge clair, blanc)"),
        codes: &[11, 12, 15],
    },
];

/// Jeu de couleurs fixes du 320×200.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode4Set {
    /// Mode 4, bit 5 de `3D9h` à 0 : vert, rouge, marron (jaune intense).
    Palette0,
    /// Mode 4, bit 5 de `3D9h` à 1 : cyan, magenta, gris clair (blanc).
    Palette1,
    /// Mode 5 (bit 2 de `3D8h`) : cyan, rouge, gris clair (blanc).
    Mode5,
}

/// Réglage complet du 320×200 : jeu, intensité et fond.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode4Palette {
    /// Jeu de couleurs fixes.
    pub set: Mode4Set,
    /// Bit d'intensité (bit 4 de `3D9h`) : couleurs 1 à 3 intenses.
    pub intense: bool,
    /// Couleur de fond (code RGBI 0–15, bits 0–3 de `3D9h`), valeur de
    /// pixel 0 ; c'est aussi la couleur de la bordure.
    pub background: u8,
}

impl Mode4Palette {
    /// Les six combinaisons jeu × intensité, dans l'ordre de [`PALETTES`].
    pub const ALL: [(Mode4Set, bool); 6] = [
        (Mode4Set::Palette0, false),
        (Mode4Set::Palette0, true),
        (Mode4Set::Palette1, false),
        (Mode4Set::Palette1, true),
        (Mode4Set::Mode5, false),
        (Mode4Set::Mode5, true),
    ];

    /// Réglage décrit par une palette logique de 4 entrées (fond puis un
    /// des [`PALETTES`]) ; `None` si la palette ne suit pas la règle.
    pub fn from_codes(codes: &[HwColor]) -> Option<Self> {
        let (i, _) = PaletteRule::BackgroundAndSet(PALETTES).color_set(codes)?;
        let background = codes.first()?.0;
        if background > 15 {
            return None;
        }
        let (set, intense) = Self::ALL[i];
        Some(Self {
            set,
            intense,
            background: background as u8,
        })
    }

    /// Mode BIOS à demander (`INT 10h`, `AH = 0`) : 5 pour le jeu du mode 5,
    /// 4 sinon.
    pub fn bios_mode(self) -> u8 {
        match self.set {
            Mode4Set::Mode5 => 5,
            Mode4Set::Palette0 | Mode4Set::Palette1 => 4,
        }
    }

    /// Valeur du registre de sélection de couleur `3D9h` : bits 0–3 fond,
    /// bit 4 intensité, bit 5 palette (1 pour la palette 1 ; ignoré en
    /// mode 5, où le bit 2 de `3D8h` l'emporte, et laissé à 0).
    ///
    /// ```
    /// use sprite_core::HwColor;
    /// use sprite_hardware::profiles::cga::Mode4Palette;
    /// let p = Mode4Palette::from_codes(&[1, 11, 13, 15].map(HwColor)).unwrap();
    /// assert_eq!((p.bios_mode(), p.color_select()), (4, 0x31));
    /// ```
    pub fn color_select(self) -> u8 {
        self.background
            | u8::from(self.intense) << 4
            | u8::from(self.set == Mode4Set::Palette1) << 5
    }
}

/// Valeurs du 6845 (index, valeur) qui transforment le texte 80×25 du
/// mode BIOS 3 en 160×100 : rangées de 2 lignes (R9 = 1), 128 rangées au
/// total (R4 = 7Fh, soit 256 lignes + R5 = 6 d'ajustement = 262 lignes,
/// comme le mode 80×25), 100 affichées (R6 = 64h), synchronisation
/// verticale en rangée 112 (R7 = 70h, ligne 224 comme la rangée 28 du
/// 80×25) et curseur masqué (R10 = 20h).
pub const CRTC_160X100: [(u8, u8); 5] = [(4, 0x7F), (6, 0x64), (7, 0x70), (9, 0x01), (10, 0x20)];

/// Registre de mode `3D8h` du 160×100 : texte 80 colonnes (bit 0), vidéo
/// active (bit 3), clignotement coupé (bit 5 à 0).
pub const MODE_CONTROL_160X100: u8 = 0x09;

/// Caractère de chaque cellule du 160×100 (moitié droite pleine : encre à
/// droite, fond à gauche).
pub const CELL_CHAR: u8 = 0xDE;

/// Palette du 320×200 la plus proche d'un ensemble de couleurs : les 6
/// jeux × 16 fonds sont essayés
/// ([`crate::quantize::background_and_set_palette`]). Entrées : fond, puis
/// le jeu.
pub fn best_mode4_palette(colors: &[Rgba8]) -> Vec<HwColor> {
    let weighted = crate::quantize::unique_colors(colors.iter().copied());
    crate::quantize::background_and_set_palette(PHYSICAL, PALETTES, &weighted)
}

/// Palette par défaut du 320×200 : fond noir, palette 1 intense.
const DEFAULT_MODE4: &[u32] = &[0, 11, 13, 15];

/// Modes du PC CGA.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "sw-160x100",
        name: ts!("Logiciel, 160×100 en 16 couleurs (texte 80×25 modifié)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(160, 100)),
        pixel_aspect: PixelAspect { x: 5, y: 6 },
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: 16,
            rule: PaletteRule::Fixed(IDENTITY),
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(160, 100),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: IDENTITY,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Texte 80×25 à rangées de 2 lignes, caractère DEh, clignotement coupé : deux pixels indépendants par cellule (fond à gauche, encre à droite). Masque logiciel. Neige sur la carte IBM d'origine : la routine n'accède à la mémoire que pendant les retours de balayage."
        ),
        references: &["pc-cga"],
        composition: None,
    },
    ModeProfile {
        id: "sw-320x200",
        name: ts!("Logiciel, 320×200 en 4 couleurs (modes 4 et 5)"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(320, 200)),
        pixel_aspect: PixelAspect { x: 5, y: 6 },
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: 4,
            rule: PaletteRule::BackgroundAndSet(PALETTES),
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(320, 200),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: DEFAULT_MODE4,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Valeur 0 = fond (une des 16 couleurs) ; valeurs 1 à 3 = palette 0, palette 1 ou palette du mode 5, avec ou sans intensité, pour tout l'écran. Lignes paires en B800:0000, impaires en B800:2000. Masque logiciel."
        ),
        references: &["pc-cga"],
        composition: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(c: &[u32]) -> Vec<HwColor> {
        c.iter().map(|&c| HwColor(c)).collect()
    }

    #[test]
    fn registers_of_every_palette() {
        let want = [
            (4, 0x02),
            (4, 0x12),
            (4, 0x22),
            (4, 0x32),
            (5, 0x02),
            (5, 0x12),
        ];
        for (set, w) in PALETTES.iter().zip(want) {
            let mut c = vec![2];
            c.extend(set.codes);
            let p = Mode4Palette::from_codes(&codes(&c)).unwrap();
            assert_eq!((p.bios_mode(), p.color_select()), w, "{}", set.name);
        }
        assert_eq!(
            Mode4Palette::from_codes(&codes(&[15, 3, 5, 7])).map(|p| p.color_select()),
            Some(0x2F)
        );
    }

    #[test]
    fn rejects_a_colour_outside_the_sets() {
        // Jaune non intense (6 = marron) avec la palette 1 : refusé.
        assert_eq!(Mode4Palette::from_codes(&codes(&[0, 3, 5, 6])), None);
        // Ordre des couleurs imposé (valeurs de pixel).
        assert_eq!(Mode4Palette::from_codes(&codes(&[0, 5, 3, 7])), None);
        // Trois entrées seulement.
        assert_eq!(Mode4Palette::from_codes(&codes(&[0, 3, 5])), None);
        // Fond hors des 16 couleurs.
        assert_eq!(Mode4Palette::from_codes(&codes(&[16, 3, 5, 7])), None);
    }

    #[test]
    fn brown_and_physical_palette() {
        assert_eq!(PHYSICAL.len(), 16);
        assert_eq!(
            PHYSICAL.to_rgba(HwColor(6)),
            Some(Rgba8::rgb(0xAA, 0x55, 0x00))
        );
        for (i, p) in PALETTE.iter().enumerate() {
            // Code I R V B : chaque composante vaut 0, AAh (+ 55h si I).
            let i = i as u32;
            let level = |bit: u32| {
                let on = i >> bit & 1 == 1;
                let intense = i & 8 != 0;
                (if on { 0xAA } else { 0 }) + if intense { 0x55 } else { 0 }
            };
            if i != 6 {
                assert_eq!(p.rgb, Rgba8::rgb(level(2), level(1), level(0)), "{i}");
            }
        }
    }

    #[test]
    fn best_palette_finds_exact_colours() {
        let rgb = |c: u32| PHYSICAL.to_rgba(HwColor(c)).unwrap();
        let got = best_mode4_palette(&[rgb(1), rgb(11), rgb(12), rgb(15)]);
        assert_eq!(got, codes(&[1, 11, 12, 15]));
        let got = best_mode4_palette(&[rgb(9), rgb(2), rgb(6)]);
        assert_eq!(got, codes(&[9, 2, 4, 6]));
    }
}
