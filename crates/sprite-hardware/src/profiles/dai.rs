//! DAI Personal Computer (Indata) — sprites logiciels dans les modes
//! graphiques du générateur graphique programmable.
//!
//! Règles (référence `dai-pgg`, voir `docs/hardware/verification.md`) :
//!
//! - l'écran est une **liste d'affichage** en RAM, lue à adresses
//!   décroissantes depuis `&BFFF` (configuration 48 Ko) : chaque ligne
//!   commence par un octet de mode (bits 7–6 : 00 graphique 4 couleurs, 10
//!   graphique 16 couleurs ; bits 5–4 : 00 = 88, 01 = 176, 10 = 352 points ;
//!   bits 3–0 : répétition, la ligne dure 2 × (r + 1) balayages) et un octet
//!   de contrôle de couleur, puis un champ de 2 octets par groupe de
//!   8 points ;
//! - les profils retiennent 260, 130 ou 65 lignes de 352, 176 ou 88 points
//!   (r = 0, 1, 3 : pixels carrés, 520 balayages), et **240 lignes de
//!   528 points** (r = 0, 66 champs, 134 octets par ligne) : MAME dessine un
//!   point de 528 sur 2 unités au lieu de 3 en 352 (même largeur totale de
//!   1056 unités), d'où des pixels 2:3. 240 lignes est la hauteur que permet
//!   la mémoire : la liste d'affichage (lignes de service comprises) doit
//!   rester au-dessus de `&4000`, où le programme d'exemple est chargé ;
//! - **16 couleurs** : par champ de 8 points, un octet de motif (bit 7 =
//!   gauche, 1 = avant-plan) et un octet de couleurs (bits 7–4 avant-plan,
//!   bits 3–0 fond) : au plus **2 couleurs par champ 8×1** ;
//! - **4 couleurs** : 2 bits par point (octet haut = bit 1, octet bas =
//!   bit 0), index d'un des 4 registres de couleur ; les registres sont
//!   chargés par les octets de contrôle de couleur (un registre par ligne) :
//!   une palette de 4 parmi 16 pour l'écran ;
//! - palette fixe de 16 couleurs ; les valeurs RVB d'affichage sont celles
//!   de MAME (`dai_v.cpp`), approximation d'un signal vidéo analogique.
//!
//! Non géré : modes caractères, lignes « couleur unitaire », changement de
//! registre en cours d'écran, règle d'extension du fond en 16 couleurs (évitée par l'encodeur : l'avant-plan
//! est toujours la couleur du premier point du champ).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};
use sprite_i18n::ts;

const fn c(code: u32, name: &'static str, r: u8, g: u8, b: u8) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::rgb(r, g, b),
    }
}

/// Palette physique : les 16 couleurs du DAI (noms du PCRM ch. 3, valeurs RVB
/// de MAME `dai_v.cpp`, `s_palette`).
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x00, 0x00, 0x00),
    c(1, ts!("bleu foncé"), 0x00, 0x00, 0x8B),
    c(2, ts!("rouge pourpre"), 0xB1, 0x00, 0x95),
    c(3, ts!("rouge"), 0xFF, 0x00, 0x00),
    c(4, ts!("brun pourpre"), 0x75, 0x2E, 0x50),
    c(5, ts!("vert émeraude"), 0x00, 0xB2, 0x38),
    c(6, ts!("brun kaki"), 0x98, 0x62, 0x00),
    c(7, ts!("brun moutarde"), 0xAE, 0x7A, 0x00),
    c(8, ts!("gris"), 0x89, 0x89, 0x89),
    c(9, ts!("bleu moyen"), 0xA1, 0x6F, 0xFF),
    c(10, ts!("orange"), 0xFF, 0xA5, 0x00),
    c(11, ts!("rose"), 0xFF, 0x99, 0xFF),
    c(12, ts!("bleu clair"), 0x9E, 0xF4, 0xFF),
    c(13, ts!("vert clair"), 0xB3, 0xFF, 0xBB),
    c(14, ts!("jaune clair"), 0xFF, 0xFF, 0x28),
    c(15, ts!("blanc"), 0xFF, 0xFF, 0xFF),
];

const IDENTITY16: [u32; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Contraintes du mode 16 couleurs : 2 couleurs par champ 8×1, champ
/// entièrement opaque ou transparent.
const FIELDS: &[Constraint] = &[
    Constraint::ColorsPerBlock {
        block: Size::new(8, 1),
        max: 2,
    },
    Constraint::UniformBlockMask {
        block: Size::new(8, 1),
    },
];

/// Mode graphique : `width` = 352, 176 ou 88 points (pixels carrés, 260,
/// 130 ou 65 lignes) ou 528 points (pixels 2:3, 240 lignes), 16 ou
/// 4 couleurs.
const fn mode(id: &'static str, name: &'static str, width: u32, sixteen: bool) -> ModeProfile {
    let height = if width == 528 { 240 } else { width * 260 / 352 };
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(width, height)),
        pixel_aspect: if width == 528 {
            PixelAspect { x: 2, y: 3 }
        } else {
            PixelAspect::SQUARE
        },
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: if sixteen { 16 } else { 4 },
            rule: if sixteen {
                PaletteRule::Fixed(&IDENTITY16)
            } else {
                PaletteRule::Free
            },
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 8,
            max: Size::new(width, height),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 4),
        constraints: if sixteen { FIELDS } else { &[] },
        limits: None,
        default_palette: if sixteen {
            &IDENTITY16
        } else {
            // Couleurs de COLORG par défaut du BASIC (PCRM ch. 6).
            &[0, 5, 10, 15]
        },
        support: SupportLevel::NativeExport,
        notes: if sixteen {
            ts!(
                "Champs de 8×1 points : 2 couleurs (avant-plan, fond) parmi 16, masque par champ entier."
            )
        } else {
            ts!(
                "2 bits par point : 4 registres de couleur parmi 16 pour l'écran ; masque au point près."
            )
        },
        references: &["dai-pgg"],
        composition: None,
    }
}

/// Modes du DAI.
pub const MODES: &[ModeProfile] = &[
    mode(
        "sw-528-16",
        ts!("Logiciel, 528×240 en 16 couleurs (2 par champ 8×1)"),
        528,
        true,
    ),
    mode(
        "sw-528-4",
        ts!("Logiciel, 528×240 en 4 couleurs parmi 16"),
        528,
        false,
    ),
    mode(
        "sw-352-16",
        ts!("Logiciel, 352×260 en 16 couleurs (2 par champ 8×1)"),
        352,
        true,
    ),
    mode(
        "sw-352-4",
        ts!("Logiciel, 352×260 en 4 couleurs parmi 16"),
        352,
        false,
    ),
    mode(
        "sw-176-16",
        ts!("Logiciel, 176×130 en 16 couleurs (2 par champ 8×1)"),
        176,
        true,
    ),
    mode(
        "sw-176-4",
        ts!("Logiciel, 176×130 en 4 couleurs parmi 16"),
        176,
        false,
    ),
    mode(
        "sw-88-16",
        ts!("Logiciel, 88×65 en 16 couleurs (2 par champ 8×1)"),
        88,
        true,
    ),
    mode(
        "sw-88-4",
        ts!("Logiciel, 88×65 en 4 couleurs parmi 16"),
        88,
        false,
    ),
];

/// Géométrie d'un mode dans la liste d'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DaiLayout {
    /// Champs de 8 points par ligne (66, 44, 22, 11).
    pub fields: u32,
    /// Lignes de la liste d'affichage (240, 260, 130, 65).
    pub lines: u32,
    /// Répétition r (0, 1, 3) : la ligne dure 2 × (r + 1) balayages.
    pub repeat: u8,
    /// Mode 16 couleurs (sinon 4 couleurs).
    pub sixteen: bool,
}

impl DaiLayout {
    /// Octets d'une ligne : octet de mode, octet de couleur, 2 par champ.
    pub fn bytes_per_line(self) -> u32 {
        2 + 2 * self.fields
    }

    /// Octet de mode d'une ligne de l'image (bits 7–6 mode graphique, 5–4
    /// résolution, 3–0 répétition).
    pub fn mode_byte(self) -> u8 {
        let res = match self.fields {
            11 => 0,
            22 => 1,
            44 => 2,
            _ => 3,
        };
        (if self.sixteen { 0x80 } else { 0 }) | res << 4 | self.repeat
    }
}

/// Géométrie d'un mode, `None` hors des modes du DAI.
pub fn layout(mode_id: &str) -> Option<DaiLayout> {
    let (fields, lines, repeat) = match mode_id {
        "sw-528-16" | "sw-528-4" => (66, 240, 0),
        "sw-352-16" | "sw-352-4" => (44, 260, 0),
        "sw-176-16" | "sw-176-4" => (22, 130, 1),
        "sw-88-16" | "sw-88-4" => (11, 65, 3),
        _ => return None,
    };
    Some(DaiLayout {
        fields,
        lines,
        repeat,
        sixteen: mode_id.ends_with("-16"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts() {
        // Octets par ligne du PCRM / DAInamic : 24, 46, 90.
        let l = layout("sw-352-16").unwrap();
        assert_eq!((l.bytes_per_line(), l.mode_byte()), (90, 0xA0));
        let l = layout("sw-176-4").unwrap();
        assert_eq!((l.bytes_per_line(), l.mode_byte()), (46, 0x11));
        let l = layout("sw-88-16").unwrap();
        assert_eq!((l.bytes_per_line(), l.mode_byte()), (24, 0x83));
        // 528 points : 134 octets par ligne, bits 5–4 = 11.
        let l = layout("sw-528-16").unwrap();
        assert_eq!((l.bytes_per_line(), l.mode_byte()), (134, 0xB0));
        assert_eq!(layout("sw-528-4").unwrap().mode_byte(), 0x30);
        // 520 balayages d'image (480 en 528 points, limité par la mémoire).
        for m in MODES {
            let l = layout(m.id).unwrap();
            let scans = if l.fields == 66 { 480 } else { 520 };
            assert_eq!(l.lines * 2 * (u32::from(l.repeat) + 1), scans, "{}", m.id);
            assert_eq!(m.screen.unwrap().height, l.lines);
        }
    }
}
