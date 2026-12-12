//! Micronique Hector HRX, MX40c et MX80c (Hector 2HR et 2HR+ : même mode) —
//! sprites logiciels sur l'écran haute résolution.
//!
//! L'Hector n'a **aucun sprite matériel** : les sprites sont dessinés par
//! logiciel dans la mémoire vidéo. Règles (référence `hector`, voir
//! `docs/hardware/verification.md`, section `[hector]`) :
//!
//! - **écran haute résolution** : 64 octets par ligne (256 pixels en
//!   mémoire), 4 pixels de 2 bits par octet, le pixel de **gauche** dans les
//!   bits **1–0** (puis 3–2, 5–4, 7–6) ; lignes consécutives à partir de
//!   `$C000`. MAME 0.264 (`hec2hrp_v.cpp`, `hector_hr`) affiche les colonnes
//!   0 à 243 et les lignes 0 à 227 ; la ROM du HRX efface exactement ces
//!   228 lignes (`$C000`–`$F8FF`, `LDIR` de `$3900` octets relu dans la ROM
//!   de l'utilisateur). Micronique annonçait 243 × 231 (désaccord consigné) ;
//! - **couleurs** : la valeur de pixel 0 à 3 désigne l'un des **quatre
//!   registres de couleur communs à tout l'écran**, écrits en mémoire :
//!   `$1000` bits 2–0 = couleur 0, bits 5–3 = couleur 2 ; `$1800` bits 2–0 =
//!   couleur 1, bits 5–3 = couleur 3, bit 6 = **demi-teinte de la couleur
//!   2** (instruction BRIGHT : « n'est active que sur la couleur numéro 2 »,
//!   *Auto-formation sur Hector HRX*, Micronique ; routine COLOR de la ROM du
//!   HRX en `$0BC9`, `$19E1` et `$065E` ; MAME `color_a_w`/`color_b_w`).
//!   Couleur sur 3 bits : bit 0 rouge, bit 1 vert, bit 2 bleu (0 noir, 1
//!   rouge, 2 vert, 3 jaune, 4 bleu, 5 magenta, 6 cyan, 7 blanc, le tableau
//!   du manuel). Les bits 7–6 de `$1000` pilotent la cassette (écriture,
//!   moteur) et le bit 7 de `$1800` le son : ils sont écrits à 0 ;
//! - **mémoire** : sur le HRX et le MX, `$C000`–`$FFFF` est une banque :
//!   écrire en `$0800` y place la mémoire vidéo, en `$0808` la RAM de
//!   programme (MAME `switch_bank_w`, ROM du HRX : `RST $18` encadre ses
//!   écritures à l'écran par ces deux accès). Sur le 2HR et le 2HR+, la
//!   mémoire vidéo y est en permanence.
//!
//! Modèle de l'éditeur : palette de **4 entrées = les 4 registres**, règle
//! [`PaletteRule::Slots`] : entrées 0, 1 et 3 parmi les 8 couleurs (codes 0
//! à 7), entrée 2 parmi les 8 couleurs et leurs 7 demi-teintes (codes 9 à
//! 15 = `8 + couleur` ; la demi-teinte du noir est le noir, code 0). Codes =
//! numéros de stylo de MAME (`init_palette`). La transparence est un
//! **masque binaire** : aucune valeur n'est transparente.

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

/// Les 8 couleurs et les 7 demi-teintes distinctes. Couleurs d'affichage :
/// celles de MAME (`init_palette` : composantes 255, demi-teintes 128) ;
/// le signal réel n'a pas été mesuré.
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x000000),
    c(1, ts!("rouge"), 0xFF0000),
    c(2, ts!("vert"), 0x00FF00),
    c(3, ts!("jaune"), 0xFFFF00),
    c(4, ts!("bleu"), 0x0000FF),
    c(5, ts!("magenta"), 0xFF00FF),
    c(6, ts!("cyan"), 0x00FFFF),
    c(7, ts!("blanc"), 0xFFFFFF),
    c(9, ts!("rouge demi-teinte"), 0x800000),
    c(10, ts!("vert demi-teinte"), 0x008000),
    c(11, ts!("jaune demi-teinte"), 0x808000),
    c(12, ts!("bleu demi-teinte"), 0x000080),
    c(13, ts!("magenta demi-teinte"), 0x800080),
    c(14, ts!("cyan demi-teinte"), 0x008080),
    c(15, ts!("blanc demi-teinte"), 0x808080),
];

/// Palette physique de l'Hector (15 couleurs distinctes).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Couleurs pleines (registres 0, 1 et 3).
pub const FULL: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7];

/// Couleurs du registre 2 : pleines ou demi-teintes (bit 6 de `$1800`).
pub const WITH_HALF: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15];

/// Couleurs possibles de chaque registre (entrées de la palette).
pub const SLOTS: &[&[u32]] = &[FULL, FULL, WITH_HALF, FULL];

/// Nombre de lignes de l'écran haute résolution.
pub const LINES: u32 = 228;

/// Colonnes affichées (MAME : 0 à 243).
pub const VISIBLE_WIDTH: u32 = 244;

/// Octets par ligne de la mémoire vidéo (256 pixels).
pub const BYTES_PER_LINE: u32 = 64;

/// Palette proposée : noir, rouge, blanc, jaune (valeurs initiales des
/// registres dans MAME, couleurs du menu de démarrage du HRX).
const DEFAULT: [u32; 4] = [0, 1, 7, 3];

/// Octets à écrire en `$1000` et en `$1800` pour les codes des registres
/// 0 à 3 (`codes`, palette de 4 entrées) : `$1000` = couleur 0 | couleur 2
/// << 3 ; `$1800` = couleur 1 | couleur 3 << 3 | demi-teinte de la couleur
/// 2 << 6. Les bits de la cassette et du son restent à 0. Un code absent
/// vaut 0 (noir).
///
/// ```
/// use sprite_core::HwColor;
/// use sprite_hardware::profiles::hector::registers;
/// let codes = [HwColor(4), HwColor(0), HwColor(13), HwColor(7)];
/// assert_eq!(registers(&codes), (0x2C, 0x78));
/// ```
pub fn registers(codes: &[sprite_core::HwColor]) -> (u8, u8) {
    let get = |i: usize| codes.get(i).map_or(0, |c| c.0 & 0x0F) as u8;
    let (c0, c1, c2, c3) = (get(0) & 7, get(1) & 7, get(2), get(3) & 7);
    let half = u8::from(c2 & 8 != 0);
    (c0 | (c2 & 7) << 3, c1 | c3 << 3 | half << 6)
}

/// Modes de l'Hector.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-hr",
    name: ts!("Logiciel, haute résolution 244×228, 4 couleurs communes parmi 8"),
    kind: SpriteKind::Software,
    screen: Some(Size::new(VISIBLE_WIDTH, LINES)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PHYSICAL,
        max_entries: 4,
        rule: PaletteRule::Slots(SLOTS),
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Any {
        max: Size::new(VISIBLE_WIDTH, LINES),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(4, 4),
    constraints: &[],
    limits: None,
    default_palette: &DEFAULT,
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Quatre registres de couleur communs à tout l'écran ($1000 : couleurs 0 et 2 ; $1800 : \
        couleurs 1 et 3, bit 6 = demi-teinte de la couleur 2) : la palette compte exactement 4 \
        entrées, l'entrée 2 seule peut être une demi-teinte. 256 pixels par ligne en mémoire, \
        244 affichés par MAME. Position au pixel près (4 décalages précalculés). Ratio de pixel \
        non mesuré (affiché carré)."
    ),
    references: &["hector"],
    composition: None,
}];

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::HwColor;

    #[test]
    fn palette_codes_and_colours() {
        assert_eq!(PALETTE.len(), 15);
        let mut rgb: Vec<u32> = PALETTE.iter().map(|p| p.rgb.to_u32()).collect();
        rgb.sort_unstable();
        rgb.dedup();
        assert_eq!(rgb.len(), 15, "couleurs toutes distinctes");
        // Bit 0 rouge, bit 1 vert, bit 2 bleu ; demi-teinte = 128.
        for p in PALETTE {
            let level = if p.code >= 8 { 0x80 } else { 0xFF };
            let on = |bit: u32| if p.code & bit != 0 { level } else { 0 };
            assert_eq!(p.rgb, Rgba8::rgb(on(1), on(2), on(4)), "code {}", p.code);
        }
        // Pas de « noir demi-teinte » (code 8) : un seul noir.
        assert!(!PHYSICAL.contains(HwColor(8)));
        assert_eq!(SLOTS.len(), 4);
        assert!(SLOTS[2].len() == 15 && SLOTS.iter().filter(|s| s.len() == 8).count() == 3);
    }

    #[test]
    fn register_bytes() {
        // Palette par défaut : noir, rouge, blanc, jaune.
        let d: Vec<HwColor> = DEFAULT.iter().map(|&c| HwColor(c)).collect();
        assert_eq!(registers(&d), (0x38, 0x19));
        // Demi-teinte de la couleur 2 : bit 6 de $1800.
        let h = [HwColor(0), HwColor(2), HwColor(9), HwColor(7)];
        assert_eq!(registers(&h), (0x08, 0x7A));
        assert_eq!(registers(&[]), (0, 0));
    }
}
