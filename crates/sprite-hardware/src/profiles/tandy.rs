//! Tandy 1000 — modes graphiques en 16 couleurs : 160×200 (mode BIOS 08h)
//! et 320×200 (mode BIOS 09h) de **toute la famille**, communs avec le
//! PCjr d'IBM, et « Video II » 640×200 des seuls **SL, TL et RL**.
//!
//! ## 160×200 et 320×200 (modes BIOS 08h et 09h, toute la famille)
//!
//! Règles (référence `tandy-1000`, voir `docs/hardware/verification.md` ;
//! MAME `src/mame/pc/pc_t1t.cpp`, BIOS et commentaires de DOSBox-X
//! `src/ints/int10_modes.cpp` et `src/ints/bios.cpp`) :
//!
//! - **mise en route** par le BIOS (`INT 10h`, `AH = 0`, modes 08h et
//!   09h) ; aucun registre à programmer à la main ;
//! - **mémoire** : quatre bits par pixel, pixel de **gauche** dans le
//!   **quartet haut** ; le 6845 balaie deux (08h) ou quatre (09h) lignes
//!   par rangée et la ligne de la rangée choisit une banque de 8 Ko :
//!   08h = 16 Ko, **deux** banques, 80 octets par ligne ; 09h = 32 Ko,
//!   **quatre** banques, 160 octets par ligne (registre de page `3DFh`,
//!   bits 6–7 : mode d'adressage 16 ou 32 Ko). La fenêtre processeur de
//!   32 Ko en `B800:0000` montre la page choisie par le BIOS ;
//! - **mémoire vive** : la mémoire vidéo est le haut de la mémoire vive ;
//!   le BIOS en réserve 16 Ko ([`BIOS_VIDEO_KB`]) et annonce le reste
//!   (624 Ko sur 640). Le 320×200, qui occupe 32 Ko, recouvre donc 16 Ko
//!   de mémoire DOS sous le sommet annoncé ; le 160×200 tient dans les
//!   16 Ko réservés ;
//! - **couleurs** : comme en 640×200, la valeur d'un pixel désigne le
//!   registre de palette `10h + valeur` (masque de palette, registre 1,
//!   à `0Fh`), qui contient un code RGBI : 16 couleurs **remappables**
//!   parmi les 16 RGBI ; palette d'identité après le changement de mode ;
//! - **pixels** : 320×200 sur un écran 4:3 donne des pixels de 5:6 ;
//!   160×200, des pixels de 5:3 (très larges).
//!
//! ## 640×200 « Video II » (SL, TL et RL seulement)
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

/// Mémoire vidéo réservée par le BIOS au sommet de la mémoire vive (Ko) :
/// le 320×200 (32 Ko) déborde de 16 Ko sous le sommet annoncé.
pub const BIOS_VIDEO_KB: u16 = 16;

/// Mode commun à toute la famille (160×200 ou 320×200).
const fn family_mode(
    id: &'static str,
    name: &'static str,
    width: u32,
    pixel_aspect: PixelAspect,
    notes: &'static str,
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Software,
        screen: Some(Size::new(width, 200)),
        pixel_aspect,
        color: ColorModel::Indexed {
            physical: super::cga::PHYSICAL,
            max_entries: 16,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::Any {
            max: Size::new(width, 200),
        },
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: None,
        default_palette: IDENTITY,
        support: SupportLevel::NativeExport,
        notes,
        references: &["tandy-1000"],
        composition: None,
    }
}

/// Modes du Tandy 1000 : 160×200 et 320×200 (toute la famille), puis
/// 640×200 (SL, TL et RL seulement).
pub const MODES: &[ModeProfile] = &[
    family_mode(
        "sw-160x200",
        ts!("Logiciel, 160×200, 16 couleurs RGBI (mode 08h, toute la famille Tandy 1000)"),
        160,
        PixelAspect { x: 5, y: 3 },
        ts!(
            "Mode BIOS 08h, commun à tous les Tandy 1000 (et au PCjr). Mémoire en B800:0000, deux banques de 8 Ko entrelacées (ligne paire, ligne impaire), 80 octets par ligne, pixel de gauche dans le quartet haut ; 16 registres de palette remappables parmi les 16 couleurs RGBI. Pixels de 5:3. Masque logiciel, position à l'octet (2 pixels)."
        ),
    ),
    family_mode(
        "sw-320x200",
        ts!("Logiciel, 320×200, 16 couleurs RGBI (mode 09h, toute la famille Tandy 1000)"),
        320,
        PixelAspect { x: 5, y: 6 },
        ts!(
            "Mode BIOS 09h, commun à tous les Tandy 1000 (et au PCjr). Mémoire en B800:0000, quatre banques de 8 Ko entrelacées (ligne modulo 4), 160 octets par ligne, pixel de gauche dans le quartet haut ; 16 registres de palette remappables parmi les 16 couleurs RGBI. 32 Ko de mémoire vidéo, dont 16 Ko pris sur la mémoire DOS sous le sommet annoncé par le BIOS. Masque logiciel, position à l'octet (2 pixels)."
        ),
    ),
    ModeProfile {
        id: "sw-640x200",
        name: ts!("Logiciel, Video II 640×200, 16 couleurs RGBI (SL, TL et RL seulement)"),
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
    },
];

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

    #[test]
    fn family_modes() {
        let ids: Vec<&str> = MODES.iter().map(|m| m.id).collect();
        assert_eq!(ids, ["sw-160x200", "sw-320x200", "sw-640x200"]);
        for m in MODES {
            assert_eq!(m.default_palette, IDENTITY);
            assert!(matches!(
                m.color,
                ColorModel::Indexed {
                    max_entries: 16,
                    rule: PaletteRule::Free,
                    ..
                }
            ));
        }
        // Pixels : 4:3 / (320 × 200) = 5:6, 4:3 / (160 × 200) = 5:3.
        assert_eq!(MODES[0].pixel_aspect, PixelAspect { x: 5, y: 3 });
        assert_eq!(MODES[1].pixel_aspect, PixelAspect { x: 5, y: 6 });
        // 32 Ko pour le 320×200, 16 réservés par le BIOS : 16 Ko de plus.
        assert_eq!(32 - BIOS_VIDEO_KB, 16);
        assert_eq!(BIOS_MEMORY_KB + BIOS_VIDEO_KB, 640);
    }
}
