//! MSX1 (VDP TMS9918A/TMS9928A/TMS9929A) — sprites matériels et Graphic II
//! logiciel.
//!
//! Le mode logiciel `sw-graphic2` (« SCREEN 2 ») est celui, partagé, de
//! [`crate::profiles::tms9918`] (ADR-078, ADR-079) ; ce module décrit les
//! sprites matériels.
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
//! ## Grille × couches (ADR-074)
//!
//! L'image d'un sprite composé peut mesurer un **multiple** de 8×8 pixels
//! (jusqu'à l'écran, 256×192). Elle est découpée en tuiles de la taille des
//! sprites du VDP : **16×16** si les deux dimensions sont multiples de 16,
//! **8×8** sinon (taille globale, bit SI du registre 1 ; l'agrandissement,
//! bit MAG, reste distinct et double tous les décalages). Chaque plan couvre
//! toute l'image ; chacune de ses tuiles non vides (dans au moins une frame)
//! est un sprite matériel de la couleur du plan, placé en `X + T·colonne`,
//! `Y + T·ligne` (T, côté de la tuile : 8 ou 16). Les numéros sont attribués plan par plan, de l'avant vers
//! l'arrière, puis tuile par tuile ligne par ligne. Budgets du TMS9918A :
//! 32 sprites en tout, et **4 par ligne** : les tuiles occupées d'une même
//! rangée, tous plans confondus, couvrent les mêmes lignes et ne doivent
//! pas dépasser 4 (MSX2 Technical Handbook, ch. 4, § 5.2.1 ; comptage sur
//! toute la hauteur constaté par `sprite-verify msx1-composite`).
//!
//! Pièges de coordonnées de la table d'attributs (MSX Red Book, ch. 2,
//! *Sprite Attribute Table* ; MSX2 Technical Handbook, ch. 4, § 5.2.2,
//! figure 4.61), à respecter pour **chaque** tuile : l'octet Y vaut la ligne
//! du haut − 1 (le sprite apparaît une ligne sous sa coordonnée ; −1 = &FF
//! pour la ligne 0) ; un Y de **208 (&D0)** arrête la lecture de la table
//! (les sprites suivants disparaissent) : une tuile dont la ligne du haut
//! serait 209 (ou −47) doit être cachée autrement (Y = 209, hors écran) ;
//! X tient sur 8 bits (0 à 255) : une tuile au-delà du bord droit n'est pas
//! représentable, une tuile à gauche de l'écran (−32 à −1) demande le bit EC
//! (octet 3, bit 7 : décalage de 32 pixels vers la gauche), propre à chaque
//! sprite.
//!
//! Couleurs RGB : table de R. Nabet reprise par MAME (`tms9928a.cpp`,
//! `set_palette`, identique pour les TMS9918A, 9928A et 9929A), calculée à
//! partir des tensions Y, R−Y et B−Y que la fiche technique de TI donne pour
//! le **TMS9928A** (« First 3 columns from TI datasheet (in volts) », selon
//! le commentaire de MAME) : `Y = 0,299 R + 0,587 G + 0,114 B`, zéro des
//! différences de couleur à 0,47 V. Le TMS9918A sort un signal composite NTSC, le
//! TMS9928A des signaux Y/R−Y/B−Y : la palette est un modèle de ces
//! signaux, pas une mesure d'un moniteur (voir `[tms9918]` dans
//! `docs/hardware/verification.md`).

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

/// Tuile d'une grille × couches dont les deux dimensions sont multiples de
/// 16 (ADR-074) : sprites 16×16 (bit SI du registre 1) ; sinon 8×8.
pub const GRID_TILE_LARGE: Size = Size::new(16, 16);

/// Valeur de l'octet Y de la table d'attributs qui **arrête** la lecture de
/// la table : les sprites de numéro supérieur ne sont pas affichés (MSX Red
/// Book, ch. 2, *Sprite Attribute Table* ; MSX2 Technical Handbook, ch. 4,
/// § 5.2.2 : « Setting this value in 208 (D0H) causes sprites after this
/// plane not to be displayed »).
pub const Y_TERMINATOR: u8 = 208;

/// Octet Y de la table d'attributs d'un sprite dont la ligne du haut à
/// l'écran est `top` : `top − 1` modulo 256 (le VDP affiche un sprite une
/// ligne sous sa coordonnée, « a sprite will always be one pixel lower on the
/// screen than the equivalent graphic point », MSX Red Book, ch. 2 ; la
/// ligne 0 correspond à &FF).
///
/// ```
/// use sprite_hardware::profiles::msx1::{attribute_y, Y_TERMINATOR};
/// assert_eq!(attribute_y(0), 255);
/// assert_eq!(attribute_y(100), 99);
/// assert_eq!(attribute_y(209), Y_TERMINATOR);
/// assert_eq!(attribute_y(-47), Y_TERMINATOR);
/// ```
pub const fn attribute_y(top: i32) -> u8 {
    (top - 1).rem_euclid(256) as u8
}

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

/// Modes de sprites matériels du TMS9918A : [`HW_SPRITE`] et
/// [`HW_COMPOSITE`].
pub const HW_MODES: &[ModeProfile] = &[HW_SPRITE, HW_COMPOSITE];

/// Modes du MSX1 : [`HW_SPRITE`], [`HW_COMPOSITE`] et le Graphic II logiciel
/// ([`crate::profiles::tms9918::GRAPHIC2`], « SCREEN 2 » du MSX-BASIC,
/// ADR-079), partagés par toutes les machines à TMS9918A/9928A/9929A
/// (TI-99/4A, Coleco ADAM) : même mémoire vidéo, mêmes registres.
pub const MODES: &[ModeProfile] = &[HW_SPRITE, HW_COMPOSITE, crate::profiles::tms9918::GRAPHIC2];

/// Mode `hw-sprite` : un sprite matériel monochrome de 8×8 ou 16×16.
pub const HW_SPRITE: ModeProfile = ModeProfile {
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
};

/// Mode `hw-composite` : sprites matériels composés de plans monochromes
/// superposés, en grille × couches (ADR-056, ADR-074).
pub const HW_COMPOSITE: ModeProfile = ModeProfile {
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
    size_rule: SizeRule::TileMultiple {
        tile: Size::new(8, 8),
        large_tile: Some(GRID_TILE_LARGE),
        max: Size::new(256, 192),
        max_tiles: SPRITE_COUNT as u32,
        max_per_row: PER_LINE as u32,
    },
    default_size: Size::new(16, 16),
    grid: Size::new(8, 8),
    constraints: &[],
    limits: Some(LIMITS),
    // Index k = plan k : quinze couleurs visibles, puis répétées.
    default_palette: &[
        0, 15, 8, 3, 10, 5, 13, 7, 11, 2, 9, 4, 14, 6, 12, 1, 15, 8, 3, 10, 5, 13, 7, 11, 2, 9, 4,
        14, 6, 12, 1, 15, 8,
    ],
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Index 0 transparent ; index k = plan k (couleur d'attribut propre, 1–15). Image de 8×8, \
                de 16×16 ou multiple de 8×8 (grille de tuiles de 16×16 si les deux dimensions sont \
                multiples de 16, sinon de 8×8 ; 256×192 au plus). Chaque plan couvre toute l'image ; \
                chacune de ses tuiles non vides est un sprite matériel monochrome de la couleur du plan, \
                placé à la position de l'objet + (T·colonne, T·ligne) où T est le côté de la tuile, numéroté plan par plan, le plus \
                petit numéro devant ; même taille et même agrandissement pour tous. 32 sprites en tout et \
                4 par ligne : les tuiles occupées d'une même rangée, tous plans confondus."
    ),
    references: &["tms9918"],
    composition: Some(CompositionRule::PriorityOverlay {
        max_sprites: SPRITE_COUNT,
        per_line: PER_LINE,
    }),
};
