//! Commodore Amiga OCS/ECS — sprites matériels (DMA sprites).
//!
//! Règles (référence `amiga-hrm`, voir `docs/hardware/verification.md`) :
//!
//! - 8 sprites de **16 pixels de large**, hauteur libre ;
//! - 2 bits par pixel : `00` transparent, `01`/`10`/`11` = trois registres
//!   de couleur **partagés par une paire de sprites** (17–19 pour les
//!   sprites 0/1, 21–23 pour 2/3, etc.), palette de 4096 couleurs ;
//! - pixels basse résolution sur OCS (et par défaut sur ECS).
//!
//! Sprites **attachés** (mode `hw-sprite-attached`) : une paire de canaux
//! (pair + impair, bit ATTACH du sprite impair) forme un sprite de 4 bits
//! par pixel, 15 couleurs + transparent, registres 17–31 (paire 0/1).
//!
//! Sprites **composés** (mode `hw-composite`, ADR-061) : 1 à 4 colonnes
//! attachées juxtaposées, soit un objet de 16, 32, 48 ou 64 pixels de large
//! en 15 couleurs + transparent. La colonne `c` de l'image est la paire
//! attachée de rang `r` dans la pile (sprites `2r` et `2r + 1`), placée en
//! `HSTART + 16·c`, au même `VSTART` que les autres ; deux canaux DMA par
//! colonne, 8 en tout. Toutes les colonnes affichent la table 17–31,
//! commune à toutes les paires attachées (HRM, nœud 00C6). Règles dans
//! `crate::compose` (`CompositionRule::Tiles`, `TileTarget::AmigaAttached`).
//!
//! Non géré pour l'instant : réutilisation verticale d'un canal (HRM, nœud
//! 00C4), mode superhires ECS, superposition de sprites simples de paires
//! différentes et mélange de sprites simples et attachés dans un objet.
//!
//! Modes logiciels (bitplans, référence `amiga-planar`) : 320×256 en 16 ou
//! 32 couleurs, 640×256 en 16 couleurs, et les deux modes à 6 bitplans de
//! la basse résolution (référence `amiga-ham-ehb`) :
//!
//! - **Extra Half-Brite** (`sw-ehb`) : index 0–31 = registres
//!   `COLOR00…31`, index `32 + n` = registre `n` à demi-intensité
//!   ([`half_brite`]) ;
//! - **HAM6** (`sw-ham6`) : couleur directe 12 bits sous la contrainte
//!   Hold-And-Modify ([`crate::ham`]), 16 registres de base.
//!
//! Code matériel des couleurs : `r << 8 | g << 4 | b` (registres COLORxx).

use crate::ham::HamMode;
use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

const ROLES: &[SlotRole] = &[
    SlotRole::Transparent,
    SlotRole::Shared,
    SlotRole::Shared,
    SlotRole::Shared,
];

const ATTACHED_ROLES: &[SlotRole] = &[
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

const ATTACHED_DEFAULT: &[u32] = &[
    0x000, 0xFFF, 0xDDD, 0xBBB, 0x999, 0x777, 0x555, 0x333, 0xF00, 0x0F0, 0x00F, 0xFF0, 0x0FF,
    0xF0F, 0xF80, 0x8F0,
];

/// Modes de l'Amiga OCS/ECS.
pub const MODES: &[ModeProfile] = &[
    ModeProfile {
        id: "hw-sprite",
        name: ts!("Sprite matériel 16 pixels, 3 couleurs + transparent"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(320, 256)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 4,
                g_bits: 4,
                b_bits: 4,
            },
            max_entries: 4,
            rule: PaletteRule::Roles(ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Aligned {
            width_multiple: 16,
            max: Size::new(16, 256),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(16, 8),
        constraints: &[],
        limits: Some(HardwareLimits {
            max_sprites: Some(8),
            max_per_line: None,
            uniform_size: false,
            or_combine: false,
            notes: ts!(
                "Les 8 canaux peuvent partager une ligne ; une paire de sprites partage ses 3 couleurs."
            ),
        }),
        default_palette: &[0x000, 0xE44, 0x000, 0xEEC],
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Index 0 transparent ; index 1–3 = registres partagés par la paire de sprites (17–19 pour 0/1). Ratio de pixel approché (basse résolution PAL)."
        ),
        references: &["amiga-hrm"],
        composition: None,
    },
    ModeProfile {
        id: "hw-sprite-attached",
        name: ts!("Sprites attachés (paire de canaux) : 16 pixels, 15 couleurs + transparent"),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(320, 256)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 4,
                g_bits: 4,
                b_bits: 4,
            },
            max_entries: 16,
            rule: PaletteRule::Roles(ATTACHED_ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Aligned {
            width_multiple: 16,
            max: Size::new(16, 256),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(16, 8),
        constraints: &[],
        limits: Some(HardwareLimits {
            max_sprites: Some(4),
            max_per_line: None,
            uniform_size: false,
            or_combine: false,
            notes: ts!(
                "Chaque sprite attaché occupe deux canaux (pair + impair) : 4 sprites attachés au plus."
            ),
        }),
        default_palette: ATTACHED_DEFAULT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Index 0 transparent ; index 1–15 = registres 17–31 (paire 0/1). Bits 0–1 dans le sprite pair, bits 2–3 dans le sprite impair (ATTACH)."
        ),
        references: &["amiga-hrm"],
        composition: None,
    },
    ModeProfile {
        id: "hw-composite",
        name: ts!(
            "Paires attachées juxtaposées : 16 à 64 pixels (1 à 4 colonnes), 15 couleurs + transparent"
        ),
        kind: SpriteKind::Hardware,
        screen: Some(Size::new(320, 256)),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: PhysicalPalette::Rgb {
                r_bits: 4,
                g_bits: 4,
                b_bits: 4,
            },
            max_entries: 16,
            rule: PaletteRule::Roles(ATTACHED_ROLES),
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Aligned {
            width_multiple: 16,
            max: Size::new(64, 256),
        },
        default_size: Size::new(32, 16),
        grid: Size::new(16, 8),
        constraints: &[],
        limits: Some(HardwareLimits {
            max_sprites: Some(8),
            max_per_line: None,
            uniform_size: false,
            or_combine: false,
            notes: ts!(
                "8 canaux DMA : chaque colonne attachée en occupe deux (sprite pair + impair, paires 0/1, 2/3, 4/5, 6/7) ; 4 colonnes au plus en tout, réutilisation verticale non gérée. Table 17–31 commune à toutes les paires attachées."
            ),
        }),
        default_palette: ATTACHED_DEFAULT,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Image de 16 à 64 pixels de large (pas de 16) découpée en colonnes de 16 pixels, une paire attachée par colonne (bits 0–1 dans le sprite pair, bits 2–3 et ATTACH dans l'impair) ; colonne c en HSTART + 16·c, même VSTART ; index 0 transparent, index 1–15 = registres 17–31 communs à toutes les colonnes."
        ),
        references: &["amiga-hrm"],
        composition: Some(CompositionRule::Tiles {
            target: TileTarget::AmigaAttached {
                chipset: AmigaChipset::Ocs,
                width: 16,
            },
        }),
    },
    sw_mode(
        "sw-lores32",
        ts!("Logiciel, basse résolution (320×256, 5 bitplans, 32 couleurs parmi 4096)"),
        RGB12,
        32,
        false,
        LORES32_DEFAULT,
    ),
    sw_mode(
        "sw-lores16",
        ts!("Logiciel, basse résolution (320×256, 4 bitplans, 16 couleurs parmi 4096)"),
        RGB12,
        16,
        false,
        LORES16_DEFAULT,
    ),
    sw_mode(
        "sw-hires16",
        ts!("Logiciel, haute résolution (640×256, 4 bitplans, 16 couleurs parmi 4096)"),
        RGB12,
        16,
        true,
        LORES16_DEFAULT,
    ),
    ModeProfile {
        id: "sw-ehb",
        name: ts!(
            "Logiciel, Extra Half-Brite (320×256, 6 bitplans, 32 couleurs + 32 demi-teintes)"
        ),
        color: ColorModel::Indexed {
            physical: RGB12,
            max_entries: 64,
            rule: PaletteRule::HalfBrite,
        },
        default_palette: &EHB_DEFAULT,
        notes: ts!(
            "6 bitplans sans HAM : index 0–31 = registres COLOR00…31 (libres), index 32–63 = demi-teinte \
                du registre n − 32 ((code >> 1) & $777), calculée par Denise. Disposition des données comme \
                les autres modes logiciels (plans puis masque par ligne, ordre du BODY ILBM). ECS : bit \
                KILLEHB (BPLCON2, bit 9) laissé à 0. Ratio de pixel approché."
        ),
        references: &["amiga-planar", "amiga-ham-ehb"],
        composition: None,
        ..sw_mode("sw-ehb", "", RGB12, 64, false, &EHB_DEFAULT)
    },
    ModeProfile {
        id: "sw-ham6",
        name: ts!("Logiciel, Hold-And-Modify HAM6 (320×256, 6 bitplans, 4096 couleurs)"),
        color: ColorModel::Direct {
            r_bits: 4,
            g_bits: 4,
            b_bits: 4,
            alpha: false,
        },
        constraints: &[Constraint::HoldAndModify(HamMode::Ham6)],
        notes: ts!(
            "Couleur directe 12 bits : chaque pixel est un des 16 registres de base (palette du sprite) ou \
                la couleur du pixel de gauche avec une seule composante (R, V ou B) changée. Le premier pixel \
                opaque de chaque ligne et celui qui suit un pixel transparent doivent être des couleurs de \
                base (le décor à gauche est inconnu). Un pixel « modifier » du décor juste à droite du sprite \
                change de couleur : dessiner le décor en couleurs de base. Ratio de pixel approché."
        ),
        references: &["amiga-planar", "amiga-ham-ehb"],
        composition: None,
        ..sw_mode("sw-ham6", "", RGB12, 16, false, LORES16_DEFAULT)
    },
];

/// Couleur de demi-teinte Extra Half-Brite d'un code 12 bits : chaque
/// composante est divisée par deux (décalage à droite), comme le fait
/// Denise pour les index 32–63 (WinUAE : `(color_regs_ecs[pix - 32] >> 1)
/// & 0x777`).
pub const fn half_brite(code: u32) -> u32 {
    (code >> 1) & 0x777
}

/// Palette EHB par défaut : les 32 couleurs de [`LORES32_DEFAULT`] puis
/// leurs demi-teintes.
const EHB_DEFAULT: [u32; 64] = {
    let mut out = [0u32; 64];
    let mut i = 0;
    while i < 32 {
        out[i] = LORES32_DEFAULT[i];
        out[i + 32] = half_brite(LORES32_DEFAULT[i]);
        i += 1;
    }
    out
};

const RGB12: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 4,
    g_bits: 4,
    b_bits: 4,
};

/// Palette par défaut des modes logiciels OCS (codes 12 bits) : 16 couleurs
/// proches de celles du Workbench et des jeux, puis une rampe de gris.
const LORES32_DEFAULT: &[u32] = &[
    0x000, 0xFFF, 0xE44, 0x4C4, 0x44E, 0xEE4, 0x4EE, 0xE4E, 0x842, 0xA64, 0xFA0, 0x080, 0x08F,
    0x888, 0xBBB, 0x555, 0x111, 0x222, 0x333, 0x444, 0x666, 0x777, 0x999, 0xAAA, 0xCCC, 0xDDD,
    0xEEE, 0x300, 0x030, 0x003, 0x330, 0x033,
];

/// Les 16 premières entrées, pour les modes à 4 bitplans.
const LORES16_DEFAULT: &[u32] = LORES32_DEFAULT.split_at(16).0;

/// Mode logiciel en bitplans (OCS/ECS ou AGA) : PAL 256 lignes, transparence
/// par masque, largeur alignée sur 16 pixels (mots des bitplans).
const fn sw_mode(
    id: &'static str,
    name: &'static str,
    physical: PhysicalPalette,
    colours: usize,
    hires: bool,
    default_palette: &'static [u32],
) -> ModeProfile {
    let screen = if hires {
        Size::new(640, 256)
    } else {
        Size::new(320, 256)
    };
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(screen),
        pixel_aspect: if hires {
            PixelAspect::TALL
        } else {
            PixelAspect::SQUARE
        },
        color: ColorModel::Indexed {
            physical,
            max_entries: colours,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Aligned {
            width_multiple: 16,
            max: screen,
        },
        default_size: Size::new(16, 16),
        grid: Size::new(16, 8),
        constraints: &[],
        limits: None,
        default_palette,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Bitplans non entrelacés (un plan après l'autre), écran PAL 256 lignes ; données exportées \
                ligne par ligne, plans puis masque (ordre du BODY ILBM). Largeur multiple de 16, position \
                libre au pixel près (la routine 68000 décale les données). Ratio de pixel approché."
        ),
        references: &["amiga-planar"],
        composition: None,
    }
}

/// Nombre de bitplans d'un mode logiciel Amiga (`None` pour les sprites).
pub fn planes(mode: &str) -> Option<u32> {
    match mode {
        "sw-lores32" => Some(5),
        "sw-lores16" | "sw-hires16" => Some(4),
        "sw-ehb" | "sw-ham6" => Some(6),
        "sw-lores256" | "sw-ham8" => Some(8),
        _ => None,
    }
}

/// Nombre de registres de couleur `COLORxx` à charger pour un mode logiciel
/// Amiga : 2^plans, sauf en EHB (32 registres, les demi-teintes n'en ont
/// pas), en HAM6 (16 registres de base) et en HAM8 (64 registres de base ;
/// le fichier `.pal` AGA contient néanmoins les 256 registres). Écrire 64 registres déborderait
/// de `COLOR31` (`$DFF1BE`) sur les registres suivants.
pub fn palette_registers(mode: &str) -> Option<usize> {
    match mode {
        "sw-ehb" => Some(32),
        "sw-ham6" => Some(16),
        "sw-ham8" => Some(64),
        _ => planes(mode).map(|p| 1usize << p),
    }
}

/// Vrai pour le mode des colonnes attachées juxtaposées de l'OCS/ECS
/// (`hw-composite`) ; voir [`aga::composite_width`] pour l'AGA.
pub fn is_composite_mode(mode: &str) -> bool {
    mode == "hw-composite"
}

/// Mode logiciel haute résolution (640 pixels).
pub fn is_hires(mode: &str) -> bool {
    mode.starts_with("sw-hires")
}

/// Amiga AGA (A1200, A4000) : sprites de 16, 32 ou 64 pixels de large
/// (`FMODE` bits 3–2 = `00`, `01`, `11`), simples (3 couleurs) ou attachés
/// (15 couleurs), palette de 16,7 millions de couleurs (24 bits).
///
/// Sprites **composés** (modes `hw-composite-16/32/64`, ADR-063) : 1 à 4
/// colonnes attachées juxtaposées de la largeur `W` fixée par `FMODE`, soit
/// un objet de `W` à `4·W` pixels de large (256 au plus) en 15 couleurs +
/// transparent. La colonne `c` de l'image est la paire attachée de rang `r`
/// dans la pile (sprites `2r` et `2r + 1`), placée en `HSTART + W·c`
/// (pixels basse résolution ; `HSTART35 + 4·W·c` en unités de 35 ns), au
/// même `VSTART` que les autres ; deux canaux DMA par colonne, 8 en tout.
/// Toutes les colonnes affichent la banque OSPRM de `BPLCON4` (bits 3–0) :
/// registres `OSPRM × 16 + 1…15`, communs à toutes les paires attachées
/// (spécification AA, *BPLCON4* ; vérifié dans FS-UAE), 17–31 avec
/// `BPLCON4 = $0011`. Positionnement en pixels basse résolution
/// (`BPLCON3.SPRES = 00`) : les bits SH1/SH0 sont écrits mais l'éditeur ne
/// propose pas de position plus fine.
///
/// Référence `amiga-aga` (spécification « Advanced Amiga (AA) Chip Set »,
/// code de WinUAE, voir `docs/hardware/verification.md`).
pub mod aga {
    use super::{ATTACHED_ROLES, ROLES, sw_mode};
    use crate::ham::HamMode;
    use crate::model::*;
    use sprite_core::{Size, Transparency};
    use sprite_i18n::ts;

    const RGB24: PhysicalPalette = PhysicalPalette::Rgb {
        r_bits: 8,
        g_bits: 8,
        b_bits: 8,
    };

    /// Palette simple par défaut (24 bits) : transparent, rouge, noir, crème.
    const SIMPLE_DEFAULT: &[u32] = &[0x000000, 0xEE4444, 0x000000, 0xEEEECC];
    /// Palette attachée par défaut : niveaux de gris puis couleurs vives.
    const ATTACHED_DEFAULT: &[u32] = &[
        0x000000, 0xFFFFFF, 0xDDDDDD, 0xBBBBBB, 0x999999, 0x777777, 0x555555, 0x333333, 0xFF0000,
        0x00FF00, 0x0000FF, 0xFFFF00, 0x00FFFF, 0xFF00FF, 0xFF8800, 0x88FF00,
    ];

    const fn mode(id: &'static str, name: &'static str, width: u32, attached: bool) -> ModeProfile {
        ModeProfile {
            id,
            name,
            kind: SpriteKind::Hardware,
            screen: Some(Size::new(320, 256)),
            pixel_aspect: PixelAspect::SQUARE,
            color: ColorModel::Indexed {
                physical: RGB24,
                max_entries: if attached { 16 } else { 4 },
                rule: PaletteRule::Roles(if attached { ATTACHED_ROLES } else { ROLES }),
            },
            transparency: Transparency::Index(0),
            size_rule: SizeRule::Aligned {
                width_multiple: width,
                max: Size::new(width, 256),
            },
            default_size: Size::new(width, 16),
            grid: Size::new(16, 8),
            constraints: &[],
            limits: Some(HardwareLimits {
                max_sprites: Some(if attached { 4 } else { 8 }),
                max_per_line: None,
                uniform_size: true,
                or_combine: false,
                notes: ts!(
                    "8 canaux (4 paires attachées) ; la largeur (FMODE) est commune à tous les sprites."
                ),
            }),
            default_palette: if attached {
                ATTACHED_DEFAULT
            } else {
                SIMPLE_DEFAULT
            },
            support: SupportLevel::NativeExport,
            notes: if attached {
                ts!(
                    "Paire attachée : 15 couleurs + transparent, registres OSPRM × 16 + 1…15 (17–31 avec BPLCON4 = $0011). Couleurs 24 bits."
                )
            } else {
                ts!(
                    "Index 0 transparent ; 1–3 = registres ESPRM/OSPRM × 16 + paire × 4 + 1…3 (17–19 pour la paire 0 avec BPLCON4 = $0011). Couleurs 24 bits."
                )
            },
            references: &["amiga-aga"],
            composition: None,
        }
    }

    /// Mode des colonnes attachées juxtaposées de `width` pixels (ADR-063) :
    /// image de `width` à `4·width` pixels de large, pas de `width`.
    const fn composite(id: &'static str, name: &'static str, width: u32) -> ModeProfile {
        ModeProfile {
            id,
            name,
            kind: SpriteKind::Hardware,
            screen: Some(Size::new(320, 256)),
            pixel_aspect: PixelAspect::SQUARE,
            color: ColorModel::Indexed {
                physical: RGB24,
                max_entries: 16,
                rule: PaletteRule::Roles(ATTACHED_ROLES),
            },
            transparency: Transparency::Index(0),
            size_rule: SizeRule::Aligned {
                width_multiple: width,
                max: Size::new(4 * width, 256),
            },
            default_size: Size::new(2 * width, 16),
            grid: Size::new(16, 8),
            constraints: &[],
            limits: Some(HardwareLimits {
                max_sprites: Some(8),
                max_per_line: None,
                uniform_size: false,
                or_combine: false,
                notes: ts!(
                    "8 canaux DMA : chaque colonne attachée en occupe deux (sprite pair + impair, paires 0/1, 2/3, 4/5, 6/7) ; 4 colonnes au plus en tout, réutilisation verticale non gérée. Largeur des colonnes commune à tous les sprites (FMODE) ; banque OSPRM commune à toutes les paires attachées."
                ),
            }),
            default_palette: ATTACHED_DEFAULT,
            support: SupportLevel::NativeExport,
            notes: ts!(
                "Image découpée en colonnes de la largeur FMODE (16, 32 ou 64 pixels), une paire attachée par colonne (bits 0–1 dans le sprite pair, bits 2–3 et ATTACH dans l'impair) ; colonne c en HSTART + largeur·c, même VSTART ; index 0 transparent, index 1–15 = registres OSPRM × 16 + 1…15 (17–31 avec BPLCON4 = $0011), communs à toutes les colonnes. Couleurs 24 bits."
            ),
            references: &["amiga-aga", "amiga-hrm"],
            composition: Some(CompositionRule::Tiles {
                target: TileTarget::AmigaAttached {
                    chipset: AmigaChipset::Aga,
                    width: width as u8,
                },
            }),
        }
    }

    /// Modes AGA.
    pub const MODES: &[ModeProfile] = &[
        mode(
            "hw-sprite-16",
            ts!("Sprite matériel 16 pixels, 3 couleurs + transparent (24 bits)"),
            16,
            false,
        ),
        mode(
            "hw-sprite-32",
            ts!("Sprite matériel 32 pixels (FMODE $4), 3 couleurs + transparent"),
            32,
            false,
        ),
        mode(
            "hw-sprite-64",
            ts!("Sprite matériel 64 pixels (FMODE $C), 3 couleurs + transparent"),
            64,
            false,
        ),
        mode(
            "hw-sprite-attached-16",
            ts!("Sprites attachés 16 pixels, 15 couleurs + transparent"),
            16,
            true,
        ),
        mode(
            "hw-sprite-attached-32",
            ts!("Sprites attachés 32 pixels (FMODE $4), 15 couleurs + transparent"),
            32,
            true,
        ),
        mode(
            "hw-sprite-attached-64",
            ts!("Sprites attachés 64 pixels (FMODE $C), 15 couleurs + transparent"),
            64,
            true,
        ),
        composite(
            "hw-composite-16",
            ts!(
                "Paires attachées juxtaposées de 16 pixels : 16 à 64 pixels (1 à 4 colonnes), 15 couleurs + transparent (24 bits)"
            ),
            16,
        ),
        composite(
            "hw-composite-32",
            ts!(
                "Paires attachées juxtaposées de 32 pixels (FMODE $4) : 32 à 128 pixels (1 à 4 colonnes), 15 couleurs + transparent"
            ),
            32,
        ),
        composite(
            "hw-composite-64",
            ts!(
                "Paires attachées juxtaposées de 64 pixels (FMODE $C) : 64 à 256 pixels (1 à 4 colonnes), 15 couleurs + transparent"
            ),
            64,
        ),
        sw_mode(
            "sw-lores256",
            ts!(
                "Logiciel, basse résolution (320×256, 8 bitplans, 256 couleurs parmi 16,7 millions)"
            ),
            RGB24,
            256,
            false,
            &LORES256_DEFAULT,
        ),
        ModeProfile {
            id: "sw-ham8",
            name: ts!("Logiciel, Hold-And-Modify HAM8 (320×256, 8 bitplans, 262 144 couleurs)"),
            color: ColorModel::Direct {
                r_bits: 8,
                g_bits: 8,
                b_bits: 8,
                alpha: false,
            },
            constraints: &[Constraint::HoldAndModify(HamMode::Ham8)],
            notes: ts!(
                "Couleur directe 24 bits : chaque pixel est un des 64 registres de base (palette du sprite, \
                    24 bits) ou la couleur du pixel de gauche dont les 6 bits forts d'une seule composante \
                    (R, V ou B) sont modifiés, ses 2 bits faibles étant conservés. Le premier pixel opaque de \
                    chaque ligne et celui qui suit un pixel transparent doivent être des couleurs de base (le \
                    décor à gauche est inconnu). Un pixel « modifier » du décor juste à droite du sprite change \
                    de couleur : dessiner le décor en couleurs de base. BPLCON0 = $0A10 (HOMOD, BPU3), \
                    FMODE = 0. Ratio de pixel approché."
            ),
            references: &["amiga-planar", "amiga-ham-ehb"],
            composition: None,
            ..sw_mode("sw-ham8", "", RGB24, 64, false, &HAM8_DEFAULT)
        },
    ];

    /// Registres de base HAM8 par défaut : les 64 premières couleurs de
    /// [`LORES256_DEFAULT`] (16 couleurs vives puis le début du cube).
    const HAM8_DEFAULT: [u32; 64] = {
        let mut out = [0u32; 64];
        let mut i = 0;
        while i < 64 {
            out[i] = LORES256_DEFAULT[i];
            i += 1;
        }
        out
    };

    /// Palette AGA par défaut : 16 couleurs vives, puis cube 6×6×6, puis gris.
    const LORES256_DEFAULT: [u32; 256] = build_default();

    const fn build_default() -> [u32; 256] {
        const BASE: [u32; 16] = [
            0x000000, 0xFFFFFF, 0xEE4444, 0x44CC44, 0x4444EE, 0xEEEE44, 0x44EEEE, 0xEE44EE,
            0x884422, 0xAA6644, 0xFFAA00, 0x008800, 0x0088FF, 0x888888, 0xBBBBBB, 0x555555,
        ];
        let mut out = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            out[i] = if i < 16 {
                BASE[i]
            } else if i < 232 {
                let c = (i - 16) as u32;
                (c / 36 * 51) << 16 | (c / 6 % 6 * 51) << 8 | (c % 6 * 51)
            } else {
                let g = ((i - 232) as u32) * 10 + 8;
                g << 16 | g << 8 | g
            };
            i += 1;
        }
        out
    }

    /// Largeur (16, 32, 64) et mode attaché d'un mode AGA **simple**
    /// (`hw-sprite-W`, `hw-sprite-attached-W`) ; `None` pour les autres
    /// modes, dont les colonnes composées ([`composite_width`]).
    pub fn layout(mode: &str) -> Option<(u32, bool)> {
        let rest = mode.strip_prefix("hw-sprite-")?;
        let (attached, width) = match rest.strip_prefix("attached-") {
            Some(w) => (true, w),
            None => (false, rest),
        };
        let width = width.parse().ok()?;
        matches!(width, 16 | 32 | 64).then_some((width, attached))
    }

    /// Largeur des colonnes (16, 32 ou 64 pixels) d'un mode AGA de colonnes
    /// attachées juxtaposées (`hw-composite-W`, ADR-063) ; `None` sinon.
    ///
    /// ```
    /// use sprite_hardware::profiles::amiga::aga::composite_width;
    /// assert_eq!(composite_width("hw-composite-64"), Some(64));
    /// assert_eq!(composite_width("hw-sprite-attached-64"), None);
    /// ```
    pub fn composite_width(mode: &str) -> Option<u32> {
        let width = mode.strip_prefix("hw-composite-")?.parse().ok()?;
        matches!(width, 16 | 32 | 64).then_some(width)
    }

    /// Valeur des bits 3–2 de `FMODE` pour une largeur (le code `10` est
    /// évité : WinUAE n'y lit que le premier mot de chaque long mot).
    pub fn fmode_sprite_bits(width: u32) -> u16 {
        match width {
            32 => 0x0004,
            64 => 0x000C,
            _ => 0,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn layouts() {
            assert_eq!(layout("hw-sprite-64"), Some((64, false)));
            assert_eq!(layout("hw-sprite-attached-32"), Some((32, true)));
            assert_eq!(layout("hw-sprite"), None);
            assert_eq!(layout("hw-composite-32"), None);
            assert_eq!(fmode_sprite_bits(64), 0x000C);
        }

        /// Colonnes attachées AGA (ADR-063) : largeur FMODE, 4 colonnes au
        /// plus, palette 24 bits de 16 entrées, mode simple de chaque colonne.
        #[test]
        fn composite_modes() {
            for w in [16u32, 32, 64] {
                let id = format!("hw-composite-{w}");
                let m = MODES.iter().find(|m| m.id == id).unwrap();
                assert_eq!(composite_width(&id), Some(w));
                assert!(m.size_rule.accepts(Size::new(4 * w, 256)));
                assert!(!m.size_rule.accepts(Size::new(5 * w, 16)));
                assert!(!m.size_rule.accepts(Size::new(w + 16, 16)) || w == 16);
                let Some(CompositionRule::Tiles { target }) = m.composition else {
                    panic!("{id} sans colonnes");
                };
                assert_eq!(
                    target,
                    TileTarget::AmigaAttached {
                        chipset: AmigaChipset::Aga,
                        width: w as u8
                    }
                );
                let (machine, simple) = target.simple_mode();
                assert_eq!(machine, "amiga-aga");
                assert_eq!(layout(simple), Some((w, true)));
                assert!(MODES.iter().any(|m| m.id == simple));
                assert_eq!(m.color.physical(), RGB24);
            }
        }
    }
}
