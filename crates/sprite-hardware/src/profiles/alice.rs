//! Matra Alice 32 et Alice 90 — sprites logiciels en **caractères
//! redéfinis** du processeur vidéo Thomson EF9345.
//!
//! L'Alice 32 (1984) reprend le TRS-80 MC-10 de Tandy (CPU Motorola
//! MC6803, *Micro Color BASIC* de Microsoft) mais remplace son MC6847 par
//! un **EF9345** doté de **8 Ko de mémoire vidéo privée**. L'Alice 90 a la
//! même ROM (MAME 0.264 : `#define rom_alice90 rom_alice32`), 32 Ko de RAM
//! et un clavier complet. Références : section `[alice]` de
//! `docs/hardware/verification.md` (fiche technique de l'EF9345 ; MAME
//! 0.264, `src/mame/trs/mc10.cpp` et `src/devices/video/ef9345.cpp` ;
//! relevés faits dans MAME par `sprite-verify alice`).
//!
//! ## Ce que l'EF9345 permet
//!
//! Aucun mode bitmap : une page de 40 cellules × 24 rangées (plus la rangée
//! de service), cellule de 8 points × 10 lignes. Un sprite est fait de
//! **cellules de caractères redéfinis** (voir [`crate::ef9345`]) :
//!
//! - **bichrome** (`sw-bichrome`) : 320×240, cellule 8×10, **2 couleurs par
//!   cellule** parmi 8 (octet A : avant-plan, fond), jeux G'0, G'10, G'11 ;
//! - **quadrichrome** (`sw-quadrichrome`) : 160×240 en points doubles,
//!   cellule 4×10, **4 couleurs par cellule** parmi 8 (octet A = masque des
//!   couleurs), jeux Q4 à Q7.
//!
//! Une cellule est entièrement opaque ou entièrement transparente (elle
//! remplace la cellule de l'écran) : le sprite se place **à la cellule
//! près** (8 points, 10 lignes).
//!
//! ## Mémoire vidéo (8 Ko = blocs `Z` 0 à 7 de 1 Ko)
//!
//! Relevé dans MAME après le démarrage du BASIC (`TGS = $10`, `MAT = $28`,
//! `PAT = $67`, `DOR = $13`, `ROR = $08`) : page en codes longs dans les
//! blocs 0, 1, 2 (C, B, A), jeu semi-graphique redéfini G'11 en bloc 3.
//! L'éditeur range ses jeux dans les blocs **4 à 7**, libres :
//!
//! | Mode | Jeux | Blocs | DOR | Caractères |
//! |---|---|---|---|---|
//! | bichrome | G'0, G'10, G'11 | 4, 6, 7 | `$34` | 300 |
//! | quadrichrome | Q4, Q5, Q6, Q7 | 4 à 7 | `$13` (inchangé) | 400 |
//!
//! Le caractère 0 du premier jeu est **vide** (tranches nulles) : cellules
//! unies et fond de l'exemple.
//!
//! ## Couleurs
//!
//! 8 couleurs fixes, code `R + 2·V + 4·B` (fiche : « the 3 bits of the
//! color … R, G, B ») ; RVB tout ou rien comme MAME (`PALETTE(config,
//! "palette").set_entries(8)` sans initialisation : palette par défaut de
//! MAME, bit 0 → rouge, 1 → vert, 2 → bleu, composantes 0 ou 255).
//!
//! ## Modes exclus
//!
//! Voir [`crate::ef9345`] : 80 colonnes (pas de jeu redéfini), codes courts
//! et variables, demi-résolution, double taille, jeux de la ROM.

use crate::ef9345::CellKind;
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

/// Les 8 couleurs de l'EF9345, code `R + 2·V + 4·B` ; RVB : composantes à 0
/// ou 255, comme MAME 0.264.
pub const PALETTE: &[PaletteColor] = &[
    c(0, ts!("noir"), 0x000000),
    c(1, ts!("rouge"), 0xFF0000),
    c(2, ts!("vert"), 0x00FF00),
    c(3, ts!("jaune"), 0xFFFF00),
    c(4, ts!("bleu"), 0x0000FF),
    c(5, ts!("magenta"), 0xFF00FF),
    c(6, ts!("cyan"), 0x00FFFF),
    c(7, ts!("blanc"), 0xFFFFFF),
];

/// Palette physique de l'Alice (8 couleurs).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Registres de l'EF9345 vus par le 6803 : `$BF20 + r` (`r` = 0 à 7,
/// `XQR` = 0), `$BF28 + r` (`XQR` = 1 : lance la commande de R0) ; MAME :
/// `map(0xbf20, 0xbf29)`, fiche : bits A4–A7 de l'adresse = `0010`.
pub const EF9345_PORT: u16 = 0xBF20;

/// Valeurs relevées dans MAME après le démarrage du BASIC de l'Alice.
pub mod basic {
    /// `TGS` : 40 colonnes, codes longs, 312 lignes.
    pub const TGS: u8 = 0x10;
    /// `MAT` : marge noire, curseur éteint.
    pub const MAT: u8 = 0x28;
    /// `PAT` : rangée de service et bulk affichés, clignotement autorisé.
    pub const PAT: u8 = 0x67;
    /// `DOR` : G'0 en bloc 3, G'10/G'11 en blocs 2 et 3.
    pub const DOR: u8 = 0x13;
    /// `ROR` : page en bloc 0, `YOR` = 8.
    pub const ROR: u8 = 0x08;
}

/// Jeux redéfinis d'un mode : blocs `Z`, octets B (bits 7–4) et valeur de
/// `DOR`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sets {
    /// Sorte de cellule.
    pub kind: CellKind,
    /// Bloc `Z` de chaque jeu, dans l'ordre des caractères (jeu `s` =
    /// caractères `100·s` à `100·s + 99`).
    pub blocks: &'static [u8],
    /// Octet B de chaque jeu (sans attribut).
    pub b_bytes: &'static [u8],
    /// Valeur du registre `DOR`.
    pub dor: u8,
}

impl Sets {
    /// Nombre de caractères redéfinis disponibles (100 par jeu).
    pub const fn capacity(&self) -> usize {
        self.blocks.len() * crate::ef9345::SET_SIZE
    }

    /// Bloc, octet B et code C du caractère `j` ; `None` au-delà de
    /// [`Sets::capacity`].
    ///
    /// ```
    /// use sprite_hardware::profiles::alice::sets_of;
    /// let s = sets_of("sw-bichrome").unwrap();
    /// assert_eq!(s.glyph(0), Some((4, 0x80, 0)));
    /// assert_eq!(s.glyph(104), Some((6, 0xA0, 32)));
    /// assert_eq!(s.glyph(299), Some((7, 0xB0, 127)));
    /// assert_eq!(s.glyph(300), None);
    /// ```
    pub fn glyph(&self, j: usize) -> Option<(u8, u8, u8)> {
        let s = j / crate::ef9345::SET_SIZE;
        let code = crate::ef9345::set_code(j % crate::ef9345::SET_SIZE);
        Some((*self.blocks.get(s)?, *self.b_bytes.get(s)?, code))
    }
}

const BICHROME: Sets = Sets {
    kind: CellKind::Bichrome,
    blocks: &[4, 6, 7],
    // G'0 (1000, U = 0), G'10 (1010), G'11 (1011) ; figure 22.
    b_bytes: &[0x80, 0xA0, 0xB0],
    dor: crate::ef9345::dor(4, 6, 0),
};

const QUADRICHROME: Sets = Sets {
    kind: CellKind::Quadrichrome,
    blocks: &[4, 5, 6, 7],
    b_bytes: &[
        crate::ef9345::quadrichrome_b(4),
        crate::ef9345::quadrichrome_b(5),
        crate::ef9345::quadrichrome_b(6),
        crate::ef9345::quadrichrome_b(7),
    ],
    // Bit 7 (Q) à 0 : jeux Q0–Q7 dans les blocs 0 à 7 ; le reste comme le
    // BASIC.
    dor: basic::DOR,
};

/// Jeux du mode `mode_id` (`sw-bichrome`, `sw-quadrichrome`) ; `None` pour
/// un mode d'une autre machine.
pub fn sets_of(mode_id: &str) -> Option<Sets> {
    match mode_id {
        "sw-bichrome" => Some(BICHROME),
        "sw-quadrichrome" => Some(QUADRICHROME),
        _ => None,
    }
}

/// Palette par défaut : les 8 couleurs dans l'ordre des codes.
pub const DEFAULT_PALETTE: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7];

const NOTES_BICHROME: &str = ts!(
    "EF9345 en 40 colonnes, codes longs (C, B, A) : cellules de 8×10 points, caractères redéfinis \
    (jeux G'0, G'10, G'11 en mémoire vidéo, blocs 4, 6 et 7, DOR = $34), 2 couleurs par cellule parmi 8 \
    (octet A : avant-plan, fond). Cellule entièrement opaque ou transparente ; 300 caractères pour toutes \
    les frames du sprite. Positionnement à la cellule près. Ratio des pixels calculé (point de 125 ns), \
    non mesuré."
);

const NOTES_QUADRICHROME: &str = ts!(
    "EF9345 en 40 colonnes, codes longs, caractères quadrichromes (jeux Q4 à Q7 en mémoire vidéo, blocs \
    4 à 7) : cellules de 4×10 points doubles, 4 couleurs par cellule parmi 8 (octet A = masque des \
    couleurs, rang dans l'ordre des codes). Cellule entièrement opaque ou transparente ; 400 caractères \
    pour toutes les frames du sprite. Positionnement à la cellule près. Ratio des pixels calculé, non \
    mesuré."
);

/// Règles du mode bichrome : 2 couleurs et masque uniforme par cellule de
/// 8×10, 300 caractères.
const BICHROME_RULES: &[Constraint] = &[
    Constraint::ColorsPerBlock {
        block: Size::new(8, 10),
        max: 2,
    },
    Constraint::UniformBlockMask {
        block: Size::new(8, 10),
    },
    Constraint::Ef9345Characters {
        kind: CellKind::Bichrome,
        max: 300,
    },
];

/// Règles du mode quadrichrome : 4 couleurs et masque uniforme par cellule
/// de 4×10, 400 caractères.
const QUADRICHROME_RULES: &[Constraint] = &[
    Constraint::ColorsPerBlock {
        block: Size::new(4, 10),
        max: 4,
    },
    Constraint::UniformBlockMask {
        block: Size::new(4, 10),
    },
    Constraint::Ef9345Characters {
        kind: CellKind::Quadrichrome,
        max: 400,
    },
];

const fn mode(
    id: &'static str,
    name: &'static str,
    sets: Sets,
    pixel_aspect: PixelAspect,
    notes: &'static str,
) -> ModeProfile {
    let cell = sets.kind.cell();
    let screen = Size::new(
        crate::ef9345::COLUMNS * cell.width,
        crate::ef9345::BULK_ROWS * cell.height,
    );
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(screen),
        pixel_aspect,
        color: ColorModel::Indexed {
            physical: PHYSICAL,
            max_entries: 8,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Cells { cell, max: screen },
        default_size: Size::new(2 * cell.width, 2 * cell.height),
        grid: cell,
        constraints: match sets.kind {
            CellKind::Bichrome => BICHROME_RULES,
            CellKind::Quadrichrome => QUADRICHROME_RULES,
        },
        limits: None,
        default_palette: DEFAULT_PALETTE,
        support: SupportLevel::NativeExport,
        notes,
        references: &["alice", "ef9345"],
        composition: None,
    }
}

/// Modes de l'Alice retenus. Point de 125 ns (horloge de 8 MHz en
/// 40 colonnes, fiche) sur un téléviseur 625 lignes non entrelacé : environ
/// 0,92 fois sa hauteur, retenu carré ; points doubles en quadrichrome.
pub const MODES: &[ModeProfile] = &[
    mode(
        "sw-bichrome",
        ts!("Bichrome : logiciel, 320×240, cellules 8×10 de 2 couleurs parmi 8"),
        BICHROME,
        PixelAspect::SQUARE,
        NOTES_BICHROME,
    ),
    mode(
        "sw-quadrichrome",
        ts!("Quadrichrome : logiciel, 160×240, cellules 4×10 de 4 couleurs parmi 8"),
        QUADRICHROME,
        PixelAspect::WIDE,
        NOTES_QUADRICHROME,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_sets_agree() {
        assert_eq!(MODES.len(), 2);
        for m in MODES {
            let s = sets_of(m.id).unwrap();
            let budget = m.constraints.iter().find_map(|c| match c {
                Constraint::Ef9345Characters { kind, max } => Some((*kind, *max)),
                _ => None,
            });
            assert_eq!(budget, Some((s.kind, s.capacity() as u16)), "{}", m.id);
            assert_eq!(s.blocks.len(), s.b_bytes.len());
            // Blocs 4 à 7 seulement (0 à 3 : page et jeu du BASIC ; 8 Ko).
            assert!(s.blocks.iter().all(|z| (4..8).contains(z)));
            assert_eq!(m.grid, s.kind.cell());
        }
        assert_eq!(sets_of("sw-bichrome").unwrap().dor, 0x34);
        assert_eq!(sets_of("sw-mode1"), None);
    }

    #[test]
    fn quadrichrome_b_bytes_select_blocks_four_to_seven() {
        // MAME, quadrichrome40 : B5 → 4, B3 → 2, B4 → 1.
        let s = sets_of("sw-quadrichrome").unwrap();
        for (&z, &b) in s.blocks.iter().zip(s.b_bytes) {
            let block = ((b >> 5) & 1) << 2 | ((b >> 3) & 1) << 1 | ((b >> 4) & 1);
            assert_eq!(block, z);
            assert_eq!(b & 0xC7, 0xC0);
        }
        // Bichrome : G'0 lu en (DOR & 7) << 11, G'10/G'11 en (DOR & 0x30)
        // << 8, + 0x800 pour G'11.
        let b = sets_of("sw-bichrome").unwrap();
        assert_eq!(u32::from(b.dor & 7), 4);
        assert_eq!(u32::from(b.dor & 0x30) << 8, 6 << 11);
    }
}
