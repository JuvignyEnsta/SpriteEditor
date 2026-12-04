//! MSX1 (VDP TMS9918A/TMS9928A/TMS9929A) — sprites matériels.
//!
//! Règles (référence `tms9918`, voir `docs/hardware/verification.md`) :
//!
//! - 32 plans de sprites, **au plus 4 sur une même ligne** (le 5ᵉ n'est pas
//!   affiché et positionne un drapeau d'état) ;
//! - taille 8×8 ou 16×16 (globale, registre 1), agrandissement ×2 optionnel ;
//! - **une seule couleur par sprite** (table d'attributs) ; le bit `0` du
//!   motif est transparent ;
//! - 15 couleurs + transparent (code 0).
//!
//! ## Mode composé (`hw-composite`, ADR-056)
//!
//! Un sprite multicolore s'obtient en superposant plusieurs plans
//! monochromes à la **même position** : chaque plan est un sprite matériel
//! d'une seule couleur, le plan de plus petit numéro est devant (« sprites
//! with the smallest numbers have the highest priority », MSX2 Technical
//! Handbook, ch. 4, § 5.2.1). L'image est dessinée dans une palette de 33
//! index :
//!
//! | index | couche | registre |
//! |---|---|---|
//! | 0 | — | transparent |
//! | k (1 ≤ k ≤ 32) | plan de rang k | octet 3 de la table d'attributs (couleur propre, bits 3–0) |
//!
//! Chaque pixel appartient à un seul plan : les autres plans y sont
//! transparents, si bien qu'aucun pixel n'est jamais caché par un autre
//! plan. Coût : N plans = N sprites sur **chaque** ligne de l'objet ; le VDP
//! n'en affiche que 4 par ligne, les plans 5 et suivants de la pile ne sont
//! donc jamais affichés (voir [`crate::compose`]). Taille (8×8 ou 16×16) et
//! agrandissement sont globaux (registre 1) : communs à tous les plans. Un
//! sprite sans couches (`layers` absent) est un plan unique d'index 1 : la
//! conversion depuis `hw-sprite` est sans perte. Le TI-99/4A partage ces
//! modes (même VDP, [`crate::profiles::ti99`]).
//!
//! Couleurs RGB : approximation courante des sorties du TMS9918A.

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

/// Palette physique du TMS9918A (code 0 = transparent).
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("transparent"), 0x000000),
    c(1, ts!("noir"), 0x000000),
    c(2, ts!("vert moyen"), 0x21C842),
    c(3, ts!("vert clair"), 0x5EDC78),
    c(4, ts!("bleu foncé"), 0x5455ED),
    c(5, ts!("bleu clair"), 0x7D76FC),
    c(6, ts!("rouge foncé"), 0xD4524D),
    c(7, ts!("cyan"), 0x42EBF5),
    c(8, ts!("rouge moyen"), 0xFC5554),
    c(9, ts!("rouge clair"), 0xFF7978),
    c(10, ts!("jaune foncé"), 0xD4C154),
    c(11, ts!("jaune clair"), 0xE6CE80),
    c(12, ts!("vert foncé"), 0x21B03B),
    c(13, ts!("magenta"), 0xC95BBA),
    c(14, ts!("gris"), 0xCCCCCC),
    c(15, ts!("blanc"), 0xFFFFFF),
];

const ROLES: &[SlotRole] = &[SlotRole::Transparent, SlotRole::PerSprite];

const SIZES: &[Size] = &[Size::new(8, 8), Size::new(16, 16)];

/// Nombre de plans de sprites du TMS9918A, donc de couches d'un sprite
/// composé.
pub const SPRITE_COUNT: u8 = 32;

/// Sprites affichés au plus sur une ligne par le TMS9918A.
pub const PER_LINE: u8 = 4;

/// Rôles des index du mode composé : 0 transparent, 1 à 32 couleur propre
/// du plan de même rang (octet 3 de la table d'attributs).
pub const COMPOSITE_ROLES: &[SlotRole] = &{
    let mut roles = [SlotRole::PerSprite; SPRITE_COUNT as usize + 1];
    roles[0] = SlotRole::Transparent;
    roles
};

const LIMITS: HardwareLimits = HardwareLimits {
    max_sprites: Some(32),
    max_per_line: Some(4),
    uniform_size: true,
    or_combine: false,
    notes: ts!("Taille 8×8 ou 16×16 commune à tous les sprites ; agrandissement ×2 global."),
};

/// Modes du MSX1.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "hw-sprite",
        name: ts!("Sprite matériel monochrome 8×8 / 16×16"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(256, 192)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: 2,
            rule: PaletteRule::Roles(ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::OneOf(SIZES),
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: Some(LIMITS),
        default_palette: &[0, 15],
        support: SupportLevel::NativeExport,
        notes: ts!("Index 0 = transparent ; index 1 = couleur du sprite (attribut, 1–15)."),
        references: &["tms9918"],
        composition: None,
    },
    ModeProfile {
        id: "hw-composite",
        name: ts!("Sprites matériels composés (plans monochromes superposés)"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(256, 192)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Fixed(PALETTE),
            max_entries: SPRITE_COUNT as usize + 1,
            rule: PaletteRule::Roles(COMPOSITE_ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::OneOf(SIZES),
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: Some(LIMITS),
        // Index k = plan k : quinze couleurs visibles, puis répétées.
        default_palette: &[
            0, 15, 8, 3, 10, 5, 13, 7, 11, 2, 9, 4, 14, 6, 12, 1, 15, 8, 3, 10, 5, 13, 7, 11, 2, 9,
            4, 14, 6, 12, 1, 15, 8,
        ],
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Index 0 transparent ; index k = plan k (couleur d'attribut propre, 1–15). Chaque plan \
                est un sprite matériel monochrome, le plus petit numéro devant ; même position, même \
                taille et même agrandissement pour tous les plans. Un objet de N plans occupe N \
                sprites sur chacune de ses lignes : le VDP n'en affiche que 4 par ligne."
        ),
        references: &["tms9918"],
        composition: Some(CompositionRule::PriorityOverlay {
            max_sprites: SPRITE_COUNT,
            per_line: PER_LINE,
        }),
    },
];
