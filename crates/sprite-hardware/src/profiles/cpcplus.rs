//! Amstrad CPC Plus / GX4000 — sprites matériels de l'ASIC et modes
//! logiciels 0, 1, 2 avec la palette de 4096 couleurs.
//!
//! Règles des sprites matériels (référence `cpc-asic`, voir
//! `docs/hardware/verification.md`) :
//!
//! - 16 sprites de 16×16 pixels, 4 bits par pixel, valeur 0 transparente ;
//! - 15 couleurs **partagées par tous les sprites** (registres de couleur des
//!   sprites 1–15) prises dans une palette de 4096 couleurs (12 bits) ;
//! - agrandissement par sprite et par axe (×1, ×2, ×4). Un pixel non agrandi
//!   a la largeur d'un pixel du mode 2 : les « modes de sprite » du cahier
//!   correspondent à l'agrandissement horizontal ×1 (pixel 1:2), ×2 (1:1),
//!   ×4 (2:1). Les données du sprite sont les mêmes ; seul le registre
//!   d'agrandissement change.
//!
//! Modes logiciels (`sw-mode0`, `sw-mode1`, `sw-mode2`) : mêmes écrans,
//! même mémoire vidéo et même codage des octets que les modes du CPC
//! (`profiles::cpc`, encodeur `sprite-formats::native::cpc`) ; seules les
//! encres changent : chacune des 16, 4 ou 2 encres prend l'une des 4096
//! couleurs de l'ASIC (registres `&6400 + 2n`, octets `RRRRBBBB`, `0000GGGG`,
//! accessibles après déverrouillage de l'ASIC et connexion de ses registres
//! en `&4000` par RMR2). Le cahier d'inception (« idem CPC, palette 4096
//! couleurs ») est conforme.
//!
//! Code matériel des couleurs : `r << 8 | g << 4 | b` (0–15 chacun).
//!
//! ## Méta-sprites (modes `hw-composite-x1`, `hw-composite-x2`, `hw-composite-x4`)
//!
//! ADR-060 ; règles dans `crate::compose` (`CompositionRule::Tiles`,
//! `TileTarget::CpcPlus`). Un objet de 16×16 à 256×256 pixels (pas de 16)
//! est découpé en tuiles 16×16, une par sprite de l'ASIC (16 au plus, tuiles
//! vides omissibles). Toutes les tuiles ont l'agrandissement du mode (X ×1,
//! ×2 ou ×4, Y ×1) et la palette commune des sprites : la technique
//! n'ajoute aucune couleur, elle agrandit l'objet. La tuile de la case
//! (c, l) est placée en `X + 16·agrandissement·c` (X en pixels du mode 2,
//! unité constatée dans cpcec) et `Y + 16·l` (Y en lignes) ; les tuiles ne
//! se recouvrent pas, la priorité « sprite 0 devant » ne joue donc pas.
//! Aucune limite de sprites par ligne n'est documentée (*Arnold V Specs
//! Revised*), et cpcec affiche les 16 sprites alignés sur les mêmes lignes
//! (`sprite-verify cpcplus-composite`).

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

const ROLES: &[SlotRole] = &[
    SlotRole::Transparent,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
];

const DEFAULT: &[u32] = &[
    0x000, 0x000, 0x00F, 0xF00, 0xF0F, 0x0F0, 0x0FF, 0xFF0, 0xFFF, 0x777, 0x007, 0x700, 0x070,
    0xF70, 0x7F7, 0xFCA,
];

const LIMITS: HardwareLimits = HardwareLimits {
    max_sprites: Some(16),
    max_per_line: None,
    uniform_size: false,
    or_combine: false,
    notes: ts!(
        "Aucune limite par ligne documentée (spécification Arnold V) ; agrandissement ×1/×2/×4 par axe et par sprite."
    ),
};

const fn mode(
    id: &'static str,
    name: &'static str,
    aspect: PixelAspect,
    screen_width: u32,
    notes: &'static str,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Hardware,
        // Largeur de l'écran exprimée en pixels de sprite pour cet
        // agrandissement (640 pixels « mode 2 » de large).
        screen: Some(Size::new(screen_width, 200)),
        pixel_aspect: aspect,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 4,
                g_bits: 4,
                b_bits: 4,
            },
            max_entries: 16,
            rule: PaletteRule::Roles(ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Fixed(Size::new(16, 16)),
        default_size: Size::new(16, 16),
        grid: Size::new(4, 4),
        constraints: &[],
        limits: Some(LIMITS),
        default_palette: DEFAULT,
        support: SupportLevel::NativeExport,
        notes,
        references: &["cpc-asic"],
        composition: None,
    }
}

/// Taille des méta-sprites : de 16×16 à 256×256 par pas de 16 (tuiles 16×16
/// entières ; 16 tuiles au plus, vérifié par `compose::stack_diagnostics`).
const COMPOSITE_SIZE: SizeRule = SizeRule::Grid {
    step: 16,
    min: 16,
    max: 256,
};

const COMPOSITE_LIMITS: HardwareLimits = HardwareLimits {
    notes: ts!(
        "16 sprites de l'ASIC : une tuile 16×16 par sprite, toutes au même agrandissement ; aucune limite par ligne documentée (16 sprites sur une même ligne affichés par cpcec) ; priorité sprite 0 > … > sprite 15."
    ),
    ..LIMITS
};

/// Méta-sprite (tuiles 16×16) à l'agrandissement horizontal `x_mag`.
const fn composite(
    id: &'static str,
    name: &'static str,
    aspect: PixelAspect,
    screen_width: u32,
    x_mag: u8,
    notes: &'static str,
) -> ModeProfile {
    let base = mode(id, name, aspect, screen_width, notes);
    ModeProfile {
        size_rule: COMPOSITE_SIZE,
        default_size: Size::new(32, 32),
        grid: Size::new(16, 16),
        limits: Some(COMPOSITE_LIMITS),
        composition: Some(CompositionRule::Tiles {
            target: TileTarget::CpcPlus { x_mag },
        }),
        ..base
    }
}

/// Palette 12 bits.
const RGB444: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 4,
    g_bits: 4,
    b_bits: 4,
};

/// Encres par défaut des modes logiciels : encres firmware par défaut du CPC
/// (1, 24, 20, 6, 26, 0, 2, 8, 10, 12, 14, 16, 18, 22, 1, 16) transposées en
/// 12 bits avec les niveaux 0, 8 et 15, ceux que donne la conversion d'un
/// projet CPC (`reduce_level(0x80, 4)` = 8). Simple point de départ : toutes
/// les encres sont libres.
const SW_DEFAULT_16: &[u32] = &[
    0x008, 0xFF0, 0x0FF, 0xF00, 0xFFF, 0x000, 0x00F, 0xF0F, 0x088, 0x880, 0x88F, 0xF88, 0x0F0,
    0x8F8, 0x008, 0xF88,
];

/// Mode logiciel `n` (0, 1 ou 2) : géométrie et codage des octets du mode
/// CPC correspondant (160, 320 ou 640 × 200 ; 2, 4 ou 8 pixels par octet).
const fn sw_mode(
    id: &'static str,
    n: u8,
    name: &'static str,
    default_palette: &'static [u32],
    notes: &'static str,
) -> ModeProfile {
    let (screen_width, aspect, inks, pixels_per_byte, default_size) = match n {
        0 => (160, PixelAspect::WIDE, 16, 2, Size::new(16, 16)),
        1 => (320, PixelAspect::SQUARE, 4, 4, Size::new(16, 16)),
        _ => (640, PixelAspect::TALL, 2, 8, Size::new(32, 16)),
    };
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(screen_width, 200)),
        pixel_aspect: aspect,
        color: ColorModel::Indexed {
            physical: RGB444,
            max_entries: inks,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: pixels_per_byte,
            max: Size::new(screen_width, 200),
        },
        default_size,
        grid: Size::new(pixels_per_byte, 8),
        constraints: &[],
        limits: None,
        default_palette,
        support: SupportLevel::NativeExport,
        notes,
        references: &["cpc-asic", "cpc-ga"],
        composition: None,
    }
}

/// Modes du CPC Plus : un par agrandissement horizontal des sprites
/// matériels (données identiques), puis les trois modes logiciels.
pub const MODES: &[ModeProfile] = &[
    mode(
        "hw-sprite-x1",
        ts!("Sprite ASIC 16×16, agrandissement ×1 (pixel « mode 2 »)"),
        PixelAspect::TALL,
        640,
        ts!(
            "Index 0 transparent, 15 couleurs partagées par les 16 sprites. Registre d'agrandissement : &05."
        ),
    ),
    mode(
        "hw-sprite-x2",
        ts!("Sprite ASIC 16×16, agrandissement ×2 (pixel « mode 1 »)"),
        PixelAspect::SQUARE,
        320,
        ts!(
            "Index 0 transparent, 15 couleurs partagées par les 16 sprites. Registre d'agrandissement : &09."
        ),
    ),
    mode(
        "hw-sprite-x4",
        ts!("Sprite ASIC 16×16, agrandissement ×4 (pixel « mode 0 »)"),
        PixelAspect::WIDE,
        160,
        ts!(
            "Index 0 transparent, 15 couleurs partagées par les 16 sprites. Registre d'agrandissement : &0D."
        ),
    ),
    composite(
        "hw-composite-x1",
        ts!("Méta-sprite ASIC (tuiles 16×16), agrandissement ×1"),
        PixelAspect::TALL,
        640,
        1,
        ts!(
            "Image de 16×16 à 256×256 (pas de 16) découpée en tuiles 16×16, un sprite de l'ASIC par tuile (16 au plus) ; index 0 transparent, 15 couleurs partagées. Registre d'agrandissement : &05 pour chaque tuile."
        ),
    ),
    composite(
        "hw-composite-x2",
        ts!("Méta-sprite ASIC (tuiles 16×16), agrandissement ×2"),
        PixelAspect::SQUARE,
        320,
        2,
        ts!(
            "Image de 16×16 à 256×256 (pas de 16) découpée en tuiles 16×16, un sprite de l'ASIC par tuile (16 au plus) ; index 0 transparent, 15 couleurs partagées. Registre d'agrandissement : &09 pour chaque tuile."
        ),
    ),
    composite(
        "hw-composite-x4",
        ts!("Méta-sprite ASIC (tuiles 16×16), agrandissement ×4"),
        PixelAspect::WIDE,
        160,
        4,
        ts!(
            "Image de 16×16 à 256×256 (pas de 16) découpée en tuiles 16×16, un sprite de l'ASIC par tuile (16 au plus) ; index 0 transparent, 15 couleurs partagées. Registre d'agrandissement : &0D pour chaque tuile."
        ),
    ),
    sw_mode(
        "sw-mode0",
        0,
        ts!("Logiciel, mode 0 (160×200, 16 encres parmi 4096)"),
        SW_DEFAULT_16,
        ts!(
            "Octets du mode 0 du CPC (2 pixels par octet : largeur paire) ; encres de l'ASIC en &6400."
        ),
    ),
    sw_mode(
        "sw-mode1",
        1,
        ts!("Logiciel, mode 1 (320×200, 4 encres parmi 4096)"),
        &[0x008, 0xFF0, 0x0FF, 0xF00],
        ts!(
            "Octets du mode 1 du CPC (4 pixels par octet : largeur multiple de 4) ; encres de l'ASIC en &6400."
        ),
    ),
    sw_mode(
        "sw-mode2",
        2,
        ts!("Logiciel, mode 2 (640×200, 2 encres parmi 4096)"),
        &[0x008, 0xFF0],
        ts!(
            "Octets du mode 2 du CPC (8 pixels par octet : largeur multiple de 8) ; encres de l'ASIC en &6400."
        ),
    ),
];

/// Vrai pour les modes logiciels (`sw-mode0` à `sw-mode2`), qui partagent
/// le codage des octets du CPC.
pub fn is_software_mode(mode_id: &str) -> bool {
    matches!(mode_id, "sw-mode0" | "sw-mode1" | "sw-mode2")
}

/// Valeur du registre d'agrandissement (X ×1/×2/×4, Y ×1) pour un mode à
/// sprites matériels, simple ou méta-sprite (`&6004 + 8n` : bits 3–2 X,
/// bits 1–0 Y ; `01` ×1, `10` ×2, `11` ×4).
pub fn magnification_register(mode_id: &str) -> Option<u8> {
    let x: u8 = match mode_id {
        "hw-sprite-x1" | "hw-composite-x1" => 1,
        "hw-sprite-x2" | "hw-composite-x2" => 2,
        "hw-sprite-x4" | "hw-composite-x4" => 3,
        _ => return None,
    };
    Some(x << 2 | 1)
}

/// Agrandissement horizontal (1, 2 ou 4) d'un mode à sprites matériels, en
/// pixels du mode 2 par pixel de sprite.
pub fn x_magnification(mode_id: &str) -> Option<u32> {
    magnification_register(mode_id).map(|r| 1 << ((r >> 2) - 1))
}

/// Vrai pour les modes de méta-sprites (`hw-composite-x1/x2/x4`).
pub fn is_composite_mode(mode_id: &str) -> bool {
    matches!(
        mode_id,
        "hw-composite-x1" | "hw-composite-x2" | "hw-composite-x4"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnification_of_simple_and_composite_modes() {
        assert_eq!(magnification_register("hw-sprite-x2"), Some(0x09));
        assert_eq!(magnification_register("hw-composite-x4"), Some(0x0D));
        assert_eq!(x_magnification("hw-composite-x1"), Some(1));
        assert_eq!(x_magnification("hw-sprite-x4"), Some(4));
        assert_eq!(x_magnification("sw-mode0"), None);
        let m = MODES.iter().find(|m| m.id == "hw-composite-x2").unwrap();
        assert!(m.size_rule.accepts(Size::new(256, 16)));
        assert!(!m.size_rule.accepts(Size::new(24, 16)));
        assert_eq!(
            m.composition,
            Some(CompositionRule::Tiles {
                target: TileTarget::CpcPlus { x_mag: 2 }
            })
        );
        assert!(is_composite_mode(m.id));
    }
}
