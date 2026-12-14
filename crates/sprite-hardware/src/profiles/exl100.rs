//! Exelvision EXL 100 — sprites logiciels dans le mode graphique du
//! processeur vidéo TMS3556 (Texas Instruments).
//!
//! L'EXL 100 n'a **aucun sprite matériel** : les sprites sont dessinés par
//! logiciel dans la mémoire vidéo (32 Ko de VRAM séparée, accessible au
//! TMS7020 par les seuls registres du TMS3556). Règles (référence `exl100`,
//! section `[exl100]` de `docs/hardware/verification.md` ; fiche
//! préliminaire *TMS 3556 Video Display Processor*, Texas Instruments ;
//! code de MAME 0.264 `src/devices/video/tms3556.cpp` et
//! `src/mame/ti/exelv.cpp` ; routines de la ROM interne du TMS7020 et de la
//! cartouche ExelBASIC) :
//!
//! ## Mode retenu : le mode graphique (`sw-graphic`)
//!
//! - **320 × 250 points, chacun de l'une des 8 couleurs**, sans attribut ni
//!   bloc (fiche, § 3.2.2 : « each dot … is individually programmable in
//!   one of eight colours ») ;
//! - mémoire de page : **122 octets par ligne** (la cartouche ExelBASIC
//!   multiplie par `>7A`), soit 40 groupes de **3 octets** (un par plan,
//!   8 points chacun, point de **gauche dans le bit 7** : table `>80, >40, …`
//!   de la routine de tracé de la ROM interne en `>FB68`) suivis de **2
//!   octets de fin de ligne** dont les bits 7 à 5 du premier donnent la
//!   couleur de la marge (fiche : « the colour of the margin being defined
//!   in the page memory at the end of each line ») ; 250 lignes = 30 500
//!   octets ;
//! - ordre des plans dans le groupe : **bleu, vert, rouge** (la routine de
//!   tracé de la ROM écrit les trois octets pour les bits 4, 2 puis 1 de la
//!   couleur ; la couleur de marge du registre CM4 suit l'ordre `BM GM RM`
//!   de la fiche) ; code de couleur = 4 × bleu + 2 × vert + rouge.
//!
//! ## Modes exclus
//!
//! - **texte et mosaïque** (40 × 25 caractères de 8 × 10 de quatre
//!   générateurs redéfinissables) : le format des octets d'attribut n'est
//!   donné que par le « TMS3556 users manual », introuvable ; MAME le
//!   reconstitue et choisit le générateur 3 mosaïque par un bit de CM4 là où
//!   la fiche place `DC5` dans CM2 : rien de vérifiable hors de MAME ;
//! - **mixte** (rangées de texte et lignes graphiques alternées) : mêmes
//!   règles de couleur que le mode graphique, mais page de hauteur variable ;
//!   prévu avec l'export BASIC (seule façon d'avoir des points sous
//!   ExelBASIC, dont le programme occupe la VRAM) ;
//! - entrelacement (`BT1` de CM1) : non émulé par MAME.
//!
//! Modèle de l'éditeur : palette **imposée** de 8 entrées, index = code de
//! couleur (0 à 7). Transparence par **masque binaire** (aucune couleur
//! n'est transparente).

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

/// Les 8 couleurs du TMS3556, code = 4 × bleu + 2 × vert + rouge (ordre
/// `BM GM RM` du registre CM4 et des plans de la mémoire de page). Couleurs
/// d'affichage : sorties numériques R, V, B tout ou rien (celles de MAME,
/// `RGB_3BIT`) ; le signal réel n'a pas été mesuré.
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

/// Palette physique de l'EXL 100 (8 couleurs).
pub const PHYSICAL: PhysicalPalette = PhysicalPalette::Fixed(PALETTE);

/// Palette logique imposée : index = code de couleur.
pub const CODES: [u32; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// Points par ligne du mode graphique.
pub const WIDTH: u32 = 320;

/// Lignes du mode graphique.
pub const LINES: u32 = 250;

/// Groupes de 8 points par ligne.
pub const GROUPS: u32 = WIDTH / 8;

/// Octets d'un groupe de 8 points (un par plan : bleu, vert, rouge).
pub const GROUP_BYTES: u32 = 3;

/// Octets d'une ligne dans la mémoire de page : 40 groupes de 3 octets et
/// 2 octets de fin de ligne (couleur de marge).
pub const LINE_BYTES: u32 = GROUPS * GROUP_BYTES + 2;

/// Octets de la page graphique (30 500).
pub const PAGE_BYTES: u32 = LINE_BYTES * LINES;

/// Bit de couleur de chaque plan, dans l'ordre des octets d'un groupe :
/// bleu (4), vert (2), rouge (1).
pub const PLANE_BITS: [u32; 3] = [4, 2, 1];

/// Noms des plans dans l'ordre des octets d'un groupe.
pub const PLANES: [&str; 3] = [ts!("bleu"), ts!("vert"), ts!("rouge")];

/// Identifiant du mode graphique.
pub const GRAPHIC: &str = "sw-graphic";

/// Vrai si `mode_id` est le mode graphique de l'EXL 100.
///
/// ```
/// use sprite_hardware::profiles::exl100::is_graphic;
/// assert!(is_graphic("sw-graphic"));
/// assert!(!is_graphic("sw-48k"));
/// ```
pub fn is_graphic(mode_id: &str) -> bool {
    mode_id == GRAPHIC
}

/// Modes de l'EXL 100 : le mode graphique du TMS3556.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: GRAPHIC,
    name: ts!("Mode graphique du TMS3556 : logiciel, 320×250, 8 couleurs (3 plans)"),
    kind: SpriteKind::Software,
    screen: Some(Size::new(WIDTH, LINES)),
    pixel_aspect: PixelAspect::SQUARE,
    color: ColorModel::Indexed {
        physical: PHYSICAL,
        max_entries: 8,
        rule: PaletteRule::Fixed(&CODES),
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Any {
        max: Size::new(WIDTH, LINES),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(8, 10),
    constraints: &[],
    limits: None,
    default_palette: &CODES,
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Mode graphique du TMS3556 : 320×250 points, chacun de l'une des 8 couleurs (bleu, vert, rouge \
        tout ou rien), sans attribut ni bloc. Mémoire de page de 122 octets par ligne : 40 groupes de \
        3 octets (plans bleu, vert, rouge ; point de gauche dans le bit 7) et 2 octets de couleur de \
        marge. Palette imposée : index = code de couleur (4 × bleu + 2 × vert + rouge). Sprite logiciel \
        masqué, positionné par pas de 8 points en x (un groupe) et à la ligne près en y. La \
        page entière (30 500 octets) ne laisse pas de place en VRAM au programme ExelBASIC. Ratio des \
        pixels non mesuré (affiché carré)."
    ),
    references: &["exl100"],
    composition: None,
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_codes_follow_the_cm4_bit_order() {
        assert_eq!(PALETTE.len(), 8);
        for p in PALETTE {
            let on = |bit: u32| if p.code & bit != 0 { 0xFF } else { 0 };
            assert_eq!(p.rgb, Rgba8::rgb(on(1), on(2), on(4)), "code {}", p.code);
        }
        assert_eq!(PLANE_BITS, [4, 2, 1]);
    }

    #[test]
    fn page_geometry() {
        assert_eq!(LINE_BYTES, 0x7A);
        assert_eq!(PAGE_BYTES, 30_500);
        assert_eq!(MODES.len(), 1);
        assert!(is_graphic(MODES[0].id));
        assert_eq!(MODES[0].screen, Some(Size::new(320, 250)));
    }
}
