//! Tandy 1000 SL/TL/RL — mode « Video II » 640×200 en 16 couleurs.
//!
//! Règles (référence `tandy-1000`, voir `docs/hardware/verification.md`) :
//!
//! - **documentation** : le mode n'est **pas** décrit par le *Tandy 1000
//!   SL Technical Reference Manual* (circuit vidéo U26, 128 Ko de DRAM
//!   partagés, « 6845-equivalent design », palette de 16 registres) ; le
//!   BIOS des SL/TL/RL n'accepte que les modes 00h à 0Ah. Le mode n'était
//!   accessible qu'aux programmes qui le programment eux-mêmes (pilote
//!   `TANDY11` du tutoriel de classicdosgames : mode 11 via `INT 10h`
//!   intercepté). Les faits ci-dessous viennent de l'émulateur 86Box
//!   (`src/video/vid_tandy1k.c`, machine `tandy1000sl2`) et des essais du
//!   projet `oemdisplay-tandy` (pilote Windows 3.0 `TNDYV2.DRV`, 86Box
//!   avec les ROM d'un SL/2 : 128 000 pixels sur 128 000 exacts), **pas**
//!   d'une mesure sur matériel ; d'où le statut « validé par tests » ;
//! - **mise en route** (séquence de `TNDYV2.DRV`) : mode BIOS 0Ah
//!   (640×200, 4 couleurs : registre de mode `3D8h` bit 0 « haute
//!   définition » et bit 4 « 640 points »), registres de palette `10h` à
//!   `1Fh`, bordure (registre 2) à 0, 6845 à **une ligne de balayage par
//!   rangée** ([`CRTC_640X200`] : R9 = 0, 200 rangées affichées sur 256 +
//!   6 lignes, ce qui demande les registres de 8 bits du circuit des SL),
//!   puis **registre 5 du Video Array à 1** (index écrit en `3DAh`, valeur
//!   en `3DEh`) : adressage linéaire de 64 Ko, fenêtre processeur en
//!   `A000:0000`. L'éditeur écrit en plus le registre 3 (*mode control 2*)
//!   à [`MODE_CONTROL_2`] (bit 4 « 16 couleurs ») : sans effet dans 86Box
//!   quand le registre 5 vaut 1, indispensable dans DOSBox-X (ADR-071) ;
//! - **mémoire** : 320 octets par ligne, lignes consécutives (pas
//!   d'entrelacement), deux pixels par octet, pixel de **gauche** dans le
//!   **quartet haut** ; 64 000 octets. La fenêtre `A000h` montre les 64 Ko
//!   du haut de la mémoire vive : en physique `90000h` sur une machine de
//!   640 Ko dont le BIOS annonce 624 Ko ([`BIOS_MEMORY_KB`]), soit 48 Ko de
//!   mémoire DOS ordinaire (`9000h`–`9BFFh`) en plus des 16 Ko vidéo
//!   habituels ;
//! - **couleurs** : la valeur d'un pixel (0 à 15) désigne le registre de
//!   palette `10h + valeur`, qui contient un code RGBI `I R V B` (0 à 15) :
//!   palette **remappable** parmi les 16 couleurs RGBI de la CGA
//!   ([`super::cga::PHYSICAL`]), sans en ajouter ;
//! - aucun sprite matériel ; transparence par **masque logiciel** ;
//! - pixels de rapport 5:12 (640 points sur 200 lignes en 4:3), affichés
//!   1:2 (les rapports de l'éditeur sont des multiplicateurs entiers).
//!
//! Format et routine : `sprite_formats::native::tandy`.

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

/// Palette par défaut : registre `10h + i` = code RGBI `i` (identité, comme
/// après le changement de mode du BIOS).
const IDENTITY: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Registres du 6845 du 640×200 en 16 couleurs, (numéro, valeur), écrits
/// après le mode BIOS 0Ah : R4 = FFh (256 rangées), R5 = 6 (lignes
/// d'ajustement), R6 = C8h (200 rangées affichées), R7 = E0h (synchro
/// verticale), R9 = 0 (une ligne par rangée), R12 = R13 = 0 (début de
/// l'écran). Valeurs de `TNDYV2.DRV`, essayées dans 86Box (SL/2).
pub const CRTC_640X200: &[(u8, u8)] = &[
    (4, 0xFF),
    (5, 0x06),
    (6, 0xC8),
    (7, 0xE0),
    (9, 0x00),
    (12, 0x00),
    (13, 0x00),
];

/// Valeur du registre 3 du Video Array (*mode control 2*) : bit 4 = 16
/// couleurs, bit 2 = bordure active (le BIOS de DOSBox-X écrit 0Ch en mode
/// 0Ah ; valeur du BIOS du SL non relevée).
pub const MODE_CONTROL_2: u8 = 0x14;

/// Valeur du registre 5 du Video Array : bit 0 = adressage linéaire de
/// 64 Ko (Video II), fenêtre en `A000h`.
pub const EXTENDED_RAM: u8 = 0x01;

/// Mémoire annoncée par le BIOS (mot `0040:0013`, en Ko) sur une machine de
/// 640 Ko : la page Video II est alors en `90000h`.
pub const BIOS_MEMORY_KB: u16 = 624;

/// Premier paragraphe de la page Video II sur une machine de 640 Ko.
pub const PAGE_SEGMENT: u16 = 0x9000;

/// Modes du Tandy 1000 SL/TL/RL.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-640x200",
    name: ts!("Logiciel, Video II 640×200, 16 couleurs RGBI"),
    kind: SpriteKind::Software,
    screen: Some(Size::new(640, 200)),
    pixel_aspect: PixelAspect::TALL,
    color: ColorModel::Indexed {
        physical: super::cga::PHYSICAL,
        max_entries: 16,
        rule: PaletteRule::Free,
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Any {
        max: Size::new(640, 200),
    },
    default_size: Size::new(16, 16),
    grid: Size::new(8, 8),
    constraints: &[],
    limits: None,
    default_palette: IDENTITY,
    support: SupportLevel::NativeExport,
    notes: ts!(
        "Mode non documenté par Tandy, programmé sans le BIOS (mode 0Ah, 6845 à une ligne par rangée, registre 5 du Video Array). Mémoire linéaire en A000:0000, 320 octets par ligne, pixel de gauche dans le quartet haut ; 16 registres de palette remappables parmi les 16 couleurs RGBI. 640 Ko de mémoire et BIOS à 624 Ko requis. Règles relevées dans 86Box, non vérifiées sur matériel. Masque logiciel, position à l'octet (2 pixels)."
    ),
    references: &["tandy-1000"],
    composition: None,
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crtc_gives_200_single_line_rows() {
        let reg = |n: u8| CRTC_640X200.iter().find(|r| r.0 == n).map(|r| r.1);
        // Une ligne par rangée, 200 rangées affichées : 200 lignes.
        assert_eq!(reg(9), Some(0));
        assert_eq!(
            reg(6).map(|v| u32::from(v) * (u32::from(reg(9).unwrap()) + 1)),
            Some(200)
        );
        // Trame : (R4 + 1) × (R9 + 1) + R5 = 262 lignes (NTSC).
        let total = (u32::from(reg(4).unwrap()) + 1) + u32::from(reg(5).unwrap());
        assert_eq!(total, 262);
        // Synchro verticale entre la fin de l'affichage et la fin de trame.
        assert!(reg(7).unwrap() > reg(6).unwrap());
        assert_eq!(MODE_CONTROL_2 & 0x10, 0x10);
        assert_eq!(EXTENDED_RAM & 1, 1);
        // 640 Ko - 624 Ko = 16 Ko vidéo habituels ; page de 64 Ko en 9000h.
        assert_eq!(u32::from(PAGE_SEGMENT) * 16 + 0x10000, 640 * 1024);
        assert_eq!(u32::from(BIOS_MEMORY_KB) * 1024, 0x9C000);
    }
}
