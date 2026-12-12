//! Commodore Plus/4, C16 et C116 (circuit TED 7360/8360) — sprites
//! logiciels sur l'écran bitmap.
//!
//! Le TED n'a **aucun sprite matériel** : les sprites sont dessinés par
//! logiciel dans la mémoire bitmap, comme sur le ZX Spectrum. Règles
//! (référence `ted`, voir `docs/hardware/verification.md`, section `[ted]`) :
//!
//! - **couleurs** : code de 7 bits `0 L2 L1 L0 C3 C2 C1 C0`, luminance 0 à 7
//!   (bits 6–4, 7 = la plus claire) et teinte 0 à 15 (bits 3–0), comme dans
//!   les registres `$FF15`–`$FF19` (« 8 intensities for each of the 16
//!   supported colors », *C= Hacking* n° 12). La teinte 0 est **noire à
//!   toutes les luminances** (VICE, `ted-color.c` : luminance 0 pour la
//!   couleur 0 ; FPGATED) : 15 × 8 + 1 = **121 couleurs distinctes**. La
//!   palette physique ne les expose qu'une fois chacune : le noir n'a que le
//!   code `$00` (les codes `$10`, `$20`… `$70` n'en font pas partie) ;
//! - **haute résolution bitmap** (`$FF06` bit 5 = 1, `$FF07` bit 4 = 0) :
//!   320×200, 1 bit par pixel, **2 couleurs par cellule de 8×8** choisies
//!   librement parmi les 121. Pour un bit à 1 : teinte = quartet **haut** de
//!   l'octet de la matrice de couleur (base `$FF14` + `$400`), luminance =
//!   bits 2–0 de l'octet de la matrice de luminance (base `$FF14`) ; pour un
//!   bit à 0 : quartet **bas** et bits 6–4 ;
//! - **multicolore bitmap** (`$FF06` bit 5 = 1, `$FF07` bit 4 = 1) :
//!   160×200, pixels deux fois plus larges, paires de bits (bits 7–6 = pixel
//!   de gauche). `00` = `$FF15` et `11` = `$FF16`, **communs à tout
//!   l'écran** ; `01` = couleur du « bit à 1 » de la haute résolution
//!   (quartet haut, luminance bits 2–0), `10` = couleur du « bit à 0 »
//!   (quartet bas, luminance bits 6–4) : **2 couleurs propres à chaque
//!   cellule de 4×8** pixels doubles. Attribution relevée dans VICE
//!   (`ted-draw.c`, `_draw_mc_bitmap`) et dans FPGATED (`ted.v`) ; l'article
//!   de *C= Hacking* n° 12 inverse `01` et `10` (désaccord consigné dans
//!   `verification.md`).
//!
//! Modèle de l'éditeur :
//!
//! - haute résolution : palette **imposée** des 121 couleurs (index = rang
//!   dans [`CODES`]), contrainte `ColorsPerBlock` 8×8 à 2 couleurs ;
//! - multicolore : entrées 0 et 1 = couleurs des registres `$FF15` et
//!   `$FF16` (libres, communes à tous les sprites de l'écran), entrées 2 à
//!   122 = les 121 couleurs imposées ; contrainte `SharedColorsPerBlock`
//!   4×8 : au plus 2 couleurs par cellule **en plus** de celles de `$FF15`
//!   et `$FF16`. Un pixel d'une couleur égale à celle d'un registre commun
//!   est codé `00` ou `11`, quelle que soit l'entrée qui le peint.
//!
//! La transparence est un **masque binaire** (aucune couleur n'est
//! transparente). Couleurs d'affichage : voir [`PALETTE`].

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

/// Luminances du modèle de couleur (niveaux 0 à 7), sur l'échelle 0–256 de
/// VICE (`ted-color.c`, valeurs « colodore » de P. Timmermann).
pub const LUMINANCES: [f64; 8] = [32.0, 48.0, 64.0, 80.0, 120.0, 144.0, 192.0, 256.0];

/// Angle de teinte (degrés, plan UV) et sens de chaque teinte 0 à 15
/// (`ted_colors_pal` de VICE) ; un sens nul donne un gris (noir, blanc).
pub const HUES: [(f64, f64); 16] = [
    (-45.0, 0.0),
    (157.5, 0.0),
    (112.5, 1.0),
    (112.5, -1.0),
    (-112.5, -1.0),
    (-112.5, 1.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (-45.0, -1.0),
    (157.5, 1.0),
    (-157.5, 1.0),
    (90.0, 1.0),
    (-90.0, 1.0),
    (-22.5, 1.0),
    (22.5, 1.0),
    (-135.0, 1.0),
];

/// Saturation commune (`TED_SATURATION` de VICE).
pub const SATURATION: f64 = 56.0;

/// Décalage de phase PAL en degrés (`TED_PHASE` de VICE).
pub const PHASE: f64 = -9.5;

/// Couleur d'affichage calculée d'une teinte `hue` (0–15) et d'une
/// luminance `lum` (0–7) : Y = [`LUMINANCES`]`[lum]` (0 pour la teinte 0),
/// U = sens × [`SATURATION`] × cos(angle + [`PHASE`]), V = sens ×
/// saturation × sin(angle + phase), puis conversion YUV → RGB de la
/// recommandation BT.601 (R = Y + 1,140 V ; G = Y − 0,396 U − 0,581 V ;
/// B = Y + 2,029 U), arrondie et bornée à 0–255, **sans** gamma ni
/// filtre CRT. C'est la formule qui a produit [`PALETTE`] (vérifié par un
/// test) : une approximation documentée du signal, comme toute palette
/// d'émulateur.
pub fn model_rgb(hue: u8, lum: u8) -> Rgba8 {
    let h = usize::from(hue & 15);
    if h == 0 {
        return Rgba8::BLACK;
    }
    let y = LUMINANCES[usize::from(lum & 7)];
    let (angle, dir) = HUES[h];
    let th = (angle + PHASE).to_radians();
    let (u, v) = (dir * SATURATION * th.cos(), dir * SATURATION * th.sin());
    let clamp = |x: f64| x.round().clamp(0.0, 255.0) as u8;
    Rgba8::rgb(
        clamp(y + 1.140 * v),
        clamp(y - 0.396 * u - 0.581 * v),
        clamp(y + 2.029 * u),
    )
}

/// Les 121 couleurs distinctes du TED, code `luminance × 16 + teinte` :
/// le noir (code `$00`), puis, pour chaque luminance de 0 à 7, les teintes
/// 1 à 15. Couleurs d'affichage calculées par [`model_rgb`].
pub const PALETTE: &[PaletteColor] = &[
    c(0x00, ts!("noir"), 0x000000),
    c(0x01, ts!("blanc, luminance 0"), 0x202020),
    c(0x02, ts!("rouge, luminance 0"), 0x5E0506),
    c(0x03, ts!("cyan, luminance 0"), 0x003B3A),
    c(0x04, ts!("violet, luminance 0"), 0x56005C),
    c(0x05, ts!("vert, luminance 0"), 0x004700),
    c(0x06, ts!("bleu, luminance 0"), 0x150F90),
    c(0x07, ts!("jaune, luminance 0"), 0x2B3100),
    c(0x08, ts!("orange, luminance 0"), 0x541200),
    c(0x09, ts!("marron, luminance 0"), 0x422200),
    c(0x0A, ts!("vert-jaune, luminance 0"), 0x123D00),
    c(0x0B, ts!("rose, luminance 0"), 0x5F0033),
    c(0x0C, ts!("bleu-vert, luminance 0"), 0x00440D),
    c(0x0D, ts!("bleu clair, luminance 0"), 0x001E80),
    c(0x0E, ts!("bleu foncé, luminance 0"), 0x2E038F),
    c(0x0F, ts!("vert clair, luminance 0"), 0x004500),
    c(0x11, ts!("blanc, luminance 1"), 0x303030),
    c(0x12, ts!("rouge, luminance 1"), 0x6E1516),
    c(0x13, ts!("cyan, luminance 1"), 0x004B4A),
    c(0x14, ts!("violet, luminance 1"), 0x66096C),
    c(0x15, ts!("vert, luminance 1"), 0x005700),
    c(0x16, ts!("bleu, luminance 1"), 0x251FA0),
    c(0x17, ts!("jaune, luminance 1"), 0x3B4100),
    c(0x18, ts!("orange, luminance 1"), 0x642200),
    c(0x19, ts!("marron, luminance 1"), 0x523200),
    c(0x1A, ts!("vert-jaune, luminance 1"), 0x224D00),
    c(0x1B, ts!("rose, luminance 1"), 0x6F0C43),
    c(0x1C, ts!("bleu-vert, luminance 1"), 0x00541D),
    c(0x1D, ts!("bleu clair, luminance 1"), 0x0E2E90),
    c(0x1E, ts!("bleu foncé, luminance 1"), 0x3E139F),
    c(0x1F, ts!("vert clair, luminance 1"), 0x0B5500),
    c(0x21, ts!("blanc, luminance 2"), 0x404040),
    c(0x22, ts!("rouge, luminance 2"), 0x7E2526),
    c(0x23, ts!("cyan, luminance 2"), 0x025B5A),
    c(0x24, ts!("violet, luminance 2"), 0x76197C),
    c(0x25, ts!("vert, luminance 2"), 0x0A6704),
    c(0x26, ts!("bleu, luminance 2"), 0x352FB0),
    c(0x27, ts!("jaune, luminance 2"), 0x4B5100),
    c(0x28, ts!("orange, luminance 2"), 0x743200),
    c(0x29, ts!("marron, luminance 2"), 0x624200),
    c(0x2A, ts!("vert-jaune, luminance 2"), 0x325D00),
    c(0x2B, ts!("rose, luminance 2"), 0x7F1C53),
    c(0x2C, ts!("bleu-vert, luminance 2"), 0x01642D),
    c(0x2D, ts!("bleu clair, luminance 2"), 0x1E3EA0),
    c(0x2E, ts!("bleu foncé, luminance 2"), 0x4E23AF),
    c(0x2F, ts!("vert clair, luminance 2"), 0x1B6500),
    c(0x31, ts!("blanc, luminance 3"), 0x505050),
    c(0x32, ts!("rouge, luminance 3"), 0x8E3536),
    c(0x33, ts!("cyan, luminance 3"), 0x126B6A),
    c(0x34, ts!("violet, luminance 3"), 0x86298C),
    c(0x35, ts!("vert, luminance 3"), 0x1A7714),
    c(0x36, ts!("bleu, luminance 3"), 0x453FC0),
    c(0x37, ts!("jaune, luminance 3"), 0x5B6100),
    c(0x38, ts!("orange, luminance 3"), 0x84420E),
    c(0x39, ts!("marron, luminance 3"), 0x725200),
    c(0x3A, ts!("vert-jaune, luminance 3"), 0x426D00),
    c(0x3B, ts!("rose, luminance 3"), 0x8F2C63),
    c(0x3C, ts!("bleu-vert, luminance 3"), 0x11743D),
    c(0x3D, ts!("bleu clair, luminance 3"), 0x2E4EB0),
    c(0x3E, ts!("bleu foncé, luminance 3"), 0x5E33BF),
    c(0x3F, ts!("vert clair, luminance 3"), 0x2B7500),
    c(0x41, ts!("blanc, luminance 4"), 0x787878),
    c(0x42, ts!("rouge, luminance 4"), 0xB65D5E),
    c(0x43, ts!("cyan, luminance 4"), 0x3A9392),
    c(0x44, ts!("violet, luminance 4"), 0xAE51B4),
    c(0x45, ts!("vert, luminance 4"), 0x429F3C),
    c(0x46, ts!("bleu, luminance 4"), 0x6D67E8),
    c(0x47, ts!("jaune, luminance 4"), 0x838908),
    c(0x48, ts!("orange, luminance 4"), 0xAC6A36),
    c(0x49, ts!("marron, luminance 4"), 0x9A7A18),
    c(0x4A, ts!("vert-jaune, luminance 4"), 0x6A9509),
    c(0x4B, ts!("rose, luminance 4"), 0xB7548B),
    c(0x4C, ts!("bleu-vert, luminance 4"), 0x399C65),
    c(0x4D, ts!("bleu clair, luminance 4"), 0x5676D8),
    c(0x4E, ts!("bleu foncé, luminance 4"), 0x865BE7),
    c(0x4F, ts!("vert clair, luminance 4"), 0x539D1B),
    c(0x51, ts!("blanc, luminance 5"), 0x909090),
    c(0x52, ts!("rouge, luminance 5"), 0xCE7576),
    c(0x53, ts!("cyan, luminance 5"), 0x52ABAA),
    c(0x54, ts!("violet, luminance 5"), 0xC669CC),
    c(0x55, ts!("vert, luminance 5"), 0x5AB754),
    c(0x56, ts!("bleu, luminance 5"), 0x857FFF),
    c(0x57, ts!("jaune, luminance 5"), 0x9BA120),
    c(0x58, ts!("orange, luminance 5"), 0xC4824E),
    c(0x59, ts!("marron, luminance 5"), 0xB29230),
    c(0x5A, ts!("vert-jaune, luminance 5"), 0x82AD21),
    c(0x5B, ts!("rose, luminance 5"), 0xCF6CA3),
    c(0x5C, ts!("bleu-vert, luminance 5"), 0x51B47D),
    c(0x5D, ts!("bleu clair, luminance 5"), 0x6E8EF0),
    c(0x5E, ts!("bleu foncé, luminance 5"), 0x9E73FF),
    c(0x5F, ts!("vert clair, luminance 5"), 0x6BB533),
    c(0x61, ts!("blanc, luminance 6"), 0xC0C0C0),
    c(0x62, ts!("rouge, luminance 6"), 0xFEA5A6),
    c(0x63, ts!("cyan, luminance 6"), 0x82DBDA),
    c(0x64, ts!("violet, luminance 6"), 0xF699FC),
    c(0x65, ts!("vert, luminance 6"), 0x8AE784),
    c(0x66, ts!("bleu, luminance 6"), 0xB5AFFF),
    c(0x67, ts!("jaune, luminance 6"), 0xCBD150),
    c(0x68, ts!("orange, luminance 6"), 0xF4B27E),
    c(0x69, ts!("marron, luminance 6"), 0xE2C260),
    c(0x6A, ts!("vert-jaune, luminance 6"), 0xB2DD51),
    c(0x6B, ts!("rose, luminance 6"), 0xFF9CD3),
    c(0x6C, ts!("bleu-vert, luminance 6"), 0x81E4AD),
    c(0x6D, ts!("bleu clair, luminance 6"), 0x9EBEFF),
    c(0x6E, ts!("bleu foncé, luminance 6"), 0xCEA3FF),
    c(0x6F, ts!("vert clair, luminance 6"), 0x9BE563),
    c(0x71, ts!("blanc, luminance 7"), 0xFFFFFF),
    c(0x72, ts!("rouge, luminance 7"), 0xFFE5E6),
    c(0x73, ts!("cyan, luminance 7"), 0xC2FFFF),
    c(0x74, ts!("violet, luminance 7"), 0xFFD9FF),
    c(0x75, ts!("vert, luminance 7"), 0xCAFFC4),
    c(0x76, ts!("bleu, luminance 7"), 0xF5EFFF),
    c(0x77, ts!("jaune, luminance 7"), 0xFFFF90),
    c(0x78, ts!("orange, luminance 7"), 0xFFF2BE),
    c(0x79, ts!("marron, luminance 7"), 0xFFFFA0),
    c(0x7A, ts!("vert-jaune, luminance 7"), 0xF2FF91),
    c(0x7B, ts!("rose, luminance 7"), 0xFFDCFF),
    c(0x7C, ts!("bleu-vert, luminance 7"), 0xC1FFED),
    c(0x7D, ts!("bleu clair, luminance 7"), 0xDEFEFF),
    c(0x7E, ts!("bleu foncé, luminance 7"), 0xFFE3FF),
    c(0x7F, ts!("vert clair, luminance 7"), 0xDBFFA3),
];

/// Palette physique du TED (121 couleurs).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Nombre de couleurs distinctes.
pub const COLOR_COUNT: usize = 121;

const fn ted_codes() -> [u32; COLOR_COUNT] {
    let mut out = [0u32; COLOR_COUNT];
    let mut i = 1;
    let mut lum = 0;
    while lum < 8 {
        let mut hue = 1;
        while hue < 16 {
            out[i] = lum * 16 + hue;
            i += 1;
            hue += 1;
        }
        lum += 1;
    }
    out
}

/// Codes des 121 couleurs, dans l'ordre de [`PALETTE`] (palette imposée de
/// la haute résolution).
pub const CODES: [u32; COLOR_COUNT] = ted_codes();

/// Registres communs du multicolore : entrée 0 = `$FF15` (paire `00`),
/// entrée 1 = `$FF16` (paire `11`).
pub const SHARED: u8 = 2;

/// Palette par défaut du multicolore : `$FF15` noir, `$FF16` blanc
/// (luminance 7), puis les 121 couleurs imposées.
const MULTI_DEFAULT: [u32; COLOR_COUNT + 2] = {
    let mut out = [0u32; COLOR_COUNT + 2];
    out[1] = 0x71;
    let mut i = 0;
    while i < COLOR_COUNT {
        out[i + 2] = CODES[i];
        i += 1;
    }
    out
};

/// Décompose un code TED en `(teinte 0–15, luminance 0–7)`.
///
/// ```
/// use sprite_hardware::profiles::plus4::split_code;
/// assert_eq!(split_code(0x32), (2, 3));
/// ```
pub fn split_code(code: u32) -> (u8, u8) {
    ((code & 0x0F) as u8, ((code >> 4) & 7) as u8)
}

/// Octet de registre de couleur (`$FF15`–`$FF19`) ou paire de quartets d'un
/// code : identique au code (bit 7 à 0). Le noir s'écrit `$00`.
pub fn register_byte(code: u32) -> u8 {
    (code & 0x7F) as u8
}

/// Modes du Plus/4, du C16 et du C116.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "sw-hires",
        name: ts!("Logiciel, bitmap haute résolution 320×200, 2 couleurs par cellule 8×8"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(320, 200)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: COLOR_COUNT,
            rule: PaletteRule::Fixed(&CODES),
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 8,
            max: Size::new(320, 200),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[Constraint::ColorsPerBlock {
            block: Size::new(8, 8),
            max: 2,
        }],
        limits: None,
        default_palette: &CODES,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Sprite affiché à une position multiple de 8 pixels (cellule) dans les deux sens. \
            Couleurs vérifiées sur les pixels opaques ; une cellule entièrement transparente ne \
            modifie ni la matrice de luminance ni celle de couleur. Le noir est le même à toutes \
            les luminances : 121 couleurs distinctes."
        ),
        references: &["ted"],
        composition: None,
    },
    ModeProfile {
        id: "sw-multicolor",
        name: ts!("Logiciel, bitmap multicolore 160×200, 2 couleurs communes + 2 par cellule 4×8"),
        kind: SpriteKind::Software,
        screen: Some(Size::new(160, 200)),
        pixel_aspect: PixelAspect::WIDE,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: COLOR_COUNT + SHARED as usize,
            rule: PaletteRule::SharedThenFixed {
                shared: SHARED,
                fixed: &CODES,
            },
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 4,
            max: Size::new(160, 200),
        },
        default_size: Size::new(8, 16),
        grid: Size::new(4, 8),
        constraints: &[Constraint::SharedColorsPerBlock {
            block: Size::new(4, 8),
            shared: SHARED,
            max: 2,
        }],
        limits: None,
        default_palette: &MULTI_DEFAULT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Entrées 0 et 1 : couleurs des registres $FF15 (paire 00) et $FF16 (paire 11), \
            communes à tout l'écran ; entrées suivantes : les 121 couleurs. Par cellule de 4×8 \
            pixels doubles, au plus 2 couleurs en plus de celles de $FF15 et $FF16. Sprite \
            affiché à une position multiple de 4 pixels doubles et de 8 lignes."
        ),
        references: &["ted"],
        composition: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::HwColor;

    #[test]
    fn palette_has_121_distinct_colours_and_a_single_black() {
        assert_eq!(PALETTE.len(), 121);
        let mut rgb: Vec<u32> = PALETTE.iter().map(|p| p.rgb.to_u32()).collect();
        rgb.sort_unstable();
        rgb.dedup();
        assert_eq!(rgb.len(), 121, "couleurs d'affichage toutes distinctes");
        // Le noir n'a qu'un code ; les codes $10…$70 (noir à une autre
        // luminance) n'existent pas dans la palette physique.
        assert!(PHYSICAL.contains(HwColor(0)));
        for lum in 1..8 {
            assert!(!PHYSICAL.contains(HwColor(lum * 16)), "{lum}");
        }
        assert_eq!(PHYSICAL.to_rgba(HwColor(0)), Some(Rgba8::BLACK));
        // Codes : bit 7 à 0, luminance × 16 + teinte.
        assert!(PALETTE.iter().all(|p| p.code < 0x80));
        let codes: Vec<u32> = PALETTE.iter().map(|p| p.code).collect();
        assert_eq!(codes, CODES.to_vec());
    }

    #[test]
    fn palette_follows_the_documented_model() {
        for p in PALETTE {
            let (hue, lum) = split_code(p.code);
            assert_eq!(p.rgb, model_rgb(hue, lum), "code ${:02X}", p.code);
        }
        // Le noir est noir à toutes les luminances.
        for lum in 0..8 {
            assert_eq!(model_rgb(0, lum), Rgba8::BLACK);
        }
        // Luminance croissante : le blanc (teinte 1) s'éclaircit.
        let greys: Vec<u8> = (0..8).map(|l| model_rgb(1, l).r).collect();
        assert!(greys.windows(2).all(|w| w[0] < w[1]), "{greys:?}");
        assert_eq!(model_rgb(1, 7), Rgba8::rgb(255, 255, 255));
    }

    #[test]
    fn split_and_register() {
        assert_eq!(split_code(0x71), (1, 7));
        assert_eq!(split_code(0x0E), (14, 0));
        assert_eq!(register_byte(0x71), 0x71);
        assert_eq!(MULTI_DEFAULT[..3], [0x00, 0x71, 0x00]);
        assert_eq!(MULTI_DEFAULT.len(), 123);
    }
}
