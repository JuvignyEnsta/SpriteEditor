//! Catalogue des machines.
//!
//! L'ordre du catalogue est celui de l'interface. Les machines dont aucun mode
//! n'est spécifié n'ont que des [`PlannedMode`](crate::model::PlannedMode).

use crate::model::{MachineProfile, ModeProfile};
use crate::profiles::{
    adam, alice, amiga, apple2, apple2gs, aquarius, archimedes, atari, atari8, c64, cga, cpc,
    cpcplus, dai, dragon, ega, electron, enterprise, exl100, hector, lynx, msx1, msx2, msx2plus,
    next, oric, pc, planned, plus4, ql, rp6502, sam, spectrum, tandy, thomson, ti99, vg5000, vga,
};
use sprite_i18n::ts;
use std::sync::OnceLock;

const IMPLEMENTED: &[MachineProfile] = &[
    MachineProfile {
        id: "pc-modern",
        name: ts!("PC moderne"),
        family: "PC",
        models: &[ts!("PC actuel")],
        modes: pc::MODES,
        planned: &[],
        notes: ts!("Profil sans contrainte matérielle, référence du noyau."),
    },
    MachineProfile {
        id: "pc-vga",
        name: "PC MCGA / VGA",
        family: "IBM PC",
        models: &["IBM PS/2 (MCGA)", "VGA"],
        modes: vga::MODES,
        planned: planned::VGA,
        notes: ts!("Sprites logiciels ; palette DAC 18 bits."),
    },
    MachineProfile {
        id: "pc-cga",
        name: "PC CGA",
        family: "IBM PC",
        models: &[
            ts!("IBM PC 5150/5160 + carte IBM CGA"),
            ts!("moniteur IBM 5153 (RGBI)"),
        ],
        modes: cga::MODES,
        planned: &[],
        notes: ts!("Sprites logiciels ; 16 couleurs RGBI."),
    },
    MachineProfile {
        id: "pc-ega",
        name: "PC EGA",
        family: "IBM PC",
        models: &[
            ts!("IBM PC/XT/AT + carte IBM EGA (128 Ko de mémoire vidéo pour le mode 10h)"),
            ts!("moniteur IBM 5154 (Enhanced Color Display) ; 5153 pour le mode 0Dh"),
        ],
        modes: ega::MODES,
        planned: &[],
        notes: ts!(
            "Sprites logiciels ; 4 plans de bits ; 16 couleurs RGBI en 200 lignes, 16 parmi 64 en 350 lignes."
        ),
    },
    MachineProfile {
        id: "tandy-1000",
        name: "Tandy 1000",
        family: "Tandy",
        models: &[
            ts!(
                "160×200 et 320×200 en 16 couleurs : toute la famille Tandy 1000 (1000, A, SX, EX, HX, TX, SL, TL, RL)"
            ),
            ts!(
                "640×200 en 16 couleurs : Tandy 1000 SL, SL/2, TL, TL/2, TL/3, RL, RLX seulement (640 Ko de mémoire vive)"
            ),
            ts!("moniteur RGBI (Tandy CM-5, CM-11 ou compatible CGA)"),
        ],
        modes: tandy::MODES,
        planned: &[],
        notes: ts!(
            "Sprites logiciels ; modes BIOS 08h (160×200) et 09h (320×200) en 16 couleurs de toute la famille, et mode Video II 640×200 en 16 couleurs des seuls SL, TL et RL, non documenté par Tandy (règles relevées dans 86Box)."
        ),
    },
    MachineProfile {
        id: "zx-spectrum",
        name: "ZX Spectrum",
        family: "Sinclair",
        models: &["16K", "48K", "128K", "+2", "+3"],
        modes: spectrum::MODES,
        planned: &[],
        notes: ts!("Sprites logiciels uniquement."),
    },
    MachineProfile {
        id: "c64",
        name: "Commodore 64",
        family: "Commodore",
        models: &["C64 (VIC-II 6567/6569)", "C64C (8562/8565)"],
        modes: c64::MODES,
        planned: planned::C64,
        notes: "",
    },
    MachineProfile {
        id: "plus4",
        name: ts!("Commodore Plus/4, C16 et C116"),
        family: "Commodore",
        models: &[
            ts!("Commodore Plus/4 (64 Ko)"),
            ts!("Commodore 16 et 116 (16 Ko)"),
            "TED 7360 (NTSC) / 8360 (PAL)",
        ],
        modes: plus4::MODES,
        planned: &[],
        notes: ts!(
            "Sprites logiciels uniquement (le TED n'a pas de sprite matériel) ; 121 couleurs (16 teintes × 8 luminances, noir unique)."
        ),
    },
    MachineProfile {
        id: "cpc",
        name: "Amstrad CPC",
        family: "Amstrad",
        models: &["CPC 464", "CPC 664", "CPC 6128"],
        modes: cpc::MODES,
        planned: planned::CPC,
        notes: "",
    },
    MachineProfile {
        id: "msx1",
        name: "MSX1",
        family: "MSX",
        models: &["VDP TMS9918A/9928A/9929A"],
        modes: msx1::MODES,
        planned: planned::MSX1,
        notes: "",
    },
    MachineProfile {
        id: "spectrum-next",
        name: "ZX Spectrum Next",
        family: "Sinclair",
        models: &[ts!("ZX Spectrum Next (cœur 3.x)"), "N-Go"],
        modes: next::MODES,
        planned: planned::NEXT,
        notes: ts!("Sprites matériels ; ULA, Layer 2 et tilemap prévus."),
    },
    MachineProfile {
        id: "sinclair-ql",
        name: "Sinclair QL",
        family: "Sinclair",
        models: &["QL (ZX8301)"],
        modes: ql::MODES,
        planned: planned::QL,
        notes: ts!("Sprites logiciels en MODE 4 et MODE 8 ; écran de 32 Ko en $20000."),
    },
    MachineProfile {
        id: "oric",
        name: "Oric-1 / Atmos",
        family: "Tangerine",
        models: &["Oric-1 48K", "Oric Atmos"],
        modes: oric::MODES,
        planned: &[],
        notes: ts!("Sprites logiciels HIRES ; couleurs par attributs série de la ligne."),
    },
    MachineProfile {
        id: "thomson-to7",
        name: ts!("Thomson TO7 et TO7/70"),
        family: "Thomson",
        models: &[ts!("TO7 (8 couleurs)"), ts!("TO7/70 (16 couleurs)")],
        modes: thomson::TO7_MODES,
        planned: &[],
        notes: ts!("Sprites logiciels ; un mode par modèle (palette de 8 ou 16 couleurs)."),
    },
    MachineProfile {
        id: "thomson-mo5",
        name: "Thomson MO5",
        family: "Thomson",
        models: &["MO5", "MO5E"],
        modes: thomson::MO5_MODES,
        planned: &[],
        notes: ts!("Sprites logiciels."),
    },
    MachineProfile {
        id: "thomson-to8",
        name: "Thomson TO8",
        family: "Thomson",
        models: &["TO8", "TO8D"],
        modes: thomson::TO8_MODES,
        planned: planned::TO8,
        notes: ts!("Sprites logiciels ; palette EF9369 de 4096 couleurs."),
    },
    MachineProfile {
        id: "thomson-to9",
        name: "Thomson TO9",
        family: "Thomson",
        models: &["TO9", "TO9+"],
        modes: thomson::TO9_MODES,
        planned: planned::TO9,
        notes: ts!("Mode attributs et palette EF9369 comme le TO8 ; modes bitmap à établir."),
    },
    MachineProfile {
        id: "sam-coupe",
        name: "SAM Coupé",
        family: "MGT",
        models: &["SAM Coupé (ASIC, ROM 3.0)"],
        modes: sam::MODES,
        planned: &[],
        notes: "",
    },
    MachineProfile {
        id: "ti99",
        name: "TI-99/4A",
        family: "Texas Instruments",
        models: &["TI-99/4A (TMS9918A/9929A)"],
        modes: ti99::MODES,
        planned: &[],
        notes: ts!("Même VDP que le MSX1."),
    },
    MachineProfile {
        id: "coleco-adam",
        name: "Coleco ADAM",
        family: "Coleco",
        models: &[
            ts!("Coleco ADAM (VDP TMS9928A, 16 Ko de VRAM)"),
            ts!("ColecoVision (même VDP et même OS7 : cartouches d'exemple compatibles)"),
        ],
        modes: adam::MODES,
        planned: &[],
        notes: ts!(
            "Même VDP que le MSX1 (sortie Y, R−Y, B−Y du TMS9928A) ; ports $BE (données) et $BF (contrôle)."
        ),
    },
    MachineProfile {
        id: "msx2",
        name: "MSX2",
        family: "MSX",
        models: &["VDP V9938"],
        modes: msx2::MODES,
        planned: planned::MSX2,
        notes: "",
    },
    MachineProfile {
        id: "msx2plus",
        name: "MSX2+",
        family: "MSX",
        models: &["MSX2+ (V9958)"],
        modes: msx2plus::MODES,
        planned: &[],
        notes: ts!(
            "Sprites logiciels en SCREEN 12 (YJK) et SCREEN 10/11 (YJK + palette) ; modes du MSX2 : sprites matériels (mode 2) et SCREEN 5 à 8."
        ),
    },
    MachineProfile {
        id: "msx-turbo-r",
        name: "MSX turbo R",
        family: "MSX",
        models: &["Panasonic FS-A1ST", "Panasonic FS-A1GT"],
        // Même VDP V9958 (128 Ko de VRAM) que le MSX2+ : les modes
        // graphiques sont identiques, seuls le processeur (R800) et les
        // périphériques changent (référence `msx-turbo-r`).
        modes: msx2plus::MODES,
        planned: &[],
        notes: ts!(
            "Même VDP V9958 que le MSX2+ : sprites logiciels en SCREEN 12 (YJK), SCREEN 10/11 (YJK + palette) et modes du MSX2 (sprites matériels, SCREEN 5 à 8). Le cahier annonçait 512×512 en 256 couleurs : ce mode n'existe pas."
        ),
    },
    MachineProfile {
        id: "cpc-plus",
        name: "Amstrad CPC Plus / GX4000",
        family: "Amstrad",
        models: &["464 Plus", "6128 Plus", "GX4000"],
        modes: cpcplus::MODES,
        planned: planned::CPC_PLUS,
        notes: "",
    },
    MachineProfile {
        id: "amiga-ocs",
        name: "Amiga OCS/ECS",
        family: "Commodore",
        models: &["A500", "A1000", "A2000", "A600 (ECS)"],
        modes: amiga::MODES,
        planned: planned::AMIGA_OCS,
        notes: "",
    },
    MachineProfile {
        id: "amiga-aga",
        name: "Amiga AGA",
        family: "Commodore",
        models: &["A1200", "A4000", "CD32"],
        modes: amiga::aga::MODES,
        planned: planned::AMIGA_AGA,
        notes: ts!("Sprites matériels larges (FMODE) et palette 24 bits."),
    },
    MachineProfile {
        id: "dragon",
        name: ts!("Dragon 32 et Dragon 64"),
        family: "Dragon Data",
        models: &[
            ts!("Dragon 32 (32 Ko de RAM, BASIC Microsoft étendu en ROM)"),
            ts!("Dragon 64 (64 Ko de RAM, deuxième BASIC pour le mode 64K, port série ACIA 6551)"),
        ],
        modes: dragon::MODES,
        planned: &[],
        notes: ts!(
            "VDG MC6847 et SAM MC6883 : aucun sprite matériel ; sprites logiciels masqués dans les cinq modes PMODE du BASIC (2 ou 4 couleurs imposées par le bit CSS)."
        ),
    },
    MachineProfile {
        id: "electron",
        name: "Acorn Electron",
        family: "Acorn",
        models: &[ts!(
            "Acorn Electron (32 Ko de RAM partagée avec l'écran, BBC BASIC II en ROM ; extensions Plus 1 et Plus 3)"
        )],
        modes: electron::MODES,
        planned: &[],
        notes: ts!(
            "ULA de l'Electron : aucun sprite matériel ; sprites logiciels masqués dans les modes 0, 1, 2, 4 et 5 (2, 4 ou 16 couleurs logiques parmi 8, cellules de caractère de 8 lignes) ; modes 3 et 6 exclus."
        ),
    },
    MachineProfile {
        id: "alice",
        name: "Matra Alice 32 / Alice 90",
        family: "Matra-Hachette",
        models: &[
            ts!("Alice 32 (MC6803, 8 Ko de RAM, 8 Ko de mémoire vidéo, EF9345)"),
            ts!("Alice 90 (même ROM, 32 Ko de RAM, 8 Ko de mémoire vidéo)"),
        ],
        modes: alice::MODES,
        planned: &[],
        notes: ts!(
            "Processeur vidéo EF9345 sans mode bitmap : sprites logiciels en caractères redéfinis (cellules de 8×10, 2 couleurs, ou 4×10 points doubles, 4 couleurs), positionnés à la cellule près ; 80 colonnes, jeux de la ROM et double taille exclus."
        ),
    },
    MachineProfile {
        id: "vg5000",
        name: "Philips VG 5000",
        family: "Philips",
        models: &[
            ts!(
                "VG 5000 (Z80 à 4 MHz, 16 Ko de RAM, 8 Ko de mémoire vidéo, EF9345 ; BASIC 1.0 ou 1.1)"
            ),
            ts!("VG 5000 avec extension de 16 Ko ou de 32 Ko (32 ou 48 Ko de RAM)"),
        ],
        modes: vg5000::MODES,
        planned: &[],
        notes: ts!(
            "Processeur vidéo EF9345 sans mode bitmap : sprites logiciels en caractères redéfinis (cellules de 8×10, 2 couleurs, ou 4×10 points doubles, 4 couleurs), positionnés à la cellule près ; EF9345 passé en codes longs, recopie de l'écran par la ROM coupée ; 80 colonnes, codes courts, jeux de la ROM et double taille exclus."
        ),
    },
    MachineProfile {
        id: "exl100",
        name: "Exelvision EXL 100",
        family: "Exelvision",
        models: &[ts!(
            "EXL 100 (TMS7020 à 4,9 MHz, 2 Ko de RAM, 32 Ko de mémoire vidéo, TMS3556 ; cartouche ExelBASIC)"
        )],
        modes: exl100::MODES,
        planned: &[],
        notes: ts!(
            "Processeur vidéo TMS3556 : aucun sprite matériel ; sprites logiciels masqués dans le mode graphique (320×250, 8 couleurs par point, trois plans), positionnés par groupe de 8 points ; modes texte, mosaïque et mixte exclus."
        ),
    },
    MachineProfile {
        id: "aquarius",
        name: ts!("Mattel Aquarius et Aquarius II"),
        family: "Mattel",
        models: &[
            ts!(
                "Aquarius (Z80 à 3,58 MHz, 4 Ko de RAM dont 2 Ko pour l'écran, BASIC Microsoft S2 ou S1 ; extensions de 4, 16 ou 32 Ko) ; versions NTSC, PAL et arabe"
            ),
            ts!(
                "Aquarius II (Radofin : même vidéo et même ROM de caractères, ROM S2 et BASIC étendu de 4 Ko en $2000, programme BASIC en $3949)"
            ),
        ],
        modes: aquarius::MODES,
        planned: &[],
        notes: ts!(
            "Écran texte de 40×25 cellules sans caractère redéfinissable ni sprite matériel : sprites logiciels en blocs semi-graphiques de la ROM (2×3 blocs par cellule, 2 couleurs parmi 16), positionnés à la cellule près ; autres glyphes de la ROM exclus."
        ),
    },
    MachineProfile {
        id: "lynx",
        name: ts!("Camputers Lynx 48K, 96K et 128K"),
        family: "Camputers",
        models: &[
            ts!("Lynx 48K (ROM d'origine, jeux 1 et 2 de MAME)"),
            ts!("Lynx 96K (même écran que le 48K ; ROM d'origine)"),
            ts!("Lynx 128K (écran de 512 pixels par ligne)"),
        ],
        modes: lynx::MODES,
        planned: &[],
        notes: ts!(
            "Sprites logiciels uniquement (aucun sprite matériel) ; 8 couleurs à la fois sur trois plans de bits, sans attribut."
        ),
    },
    MachineProfile {
        id: "dai",
        name: "DAI Imagination Machine",
        family: "Indata",
        models: &["DAI Personal Computer 48K"],
        modes: dai::MODES,
        planned: planned::DAI,
        notes: ts!(
            "Sprites logiciels dans les modes graphiques du générateur graphique programmable (liste d'affichage en RAM)."
        ),
    },
    MachineProfile {
        id: "hector",
        name: ts!("Micronique Hector HRX, MX40c et MX80c"),
        family: "Micronique",
        models: &[
            ts!("Hector HRX (64 Ko de RAM, Forth en ROM ; avec Disc II ou mini-disque)"),
            ts!("Hector MX40c et MX80c (même mode haute résolution)"),
            ts!(
                "Hector 2HR et 2HR+ : même mode d'après MAME, mémoire vidéo sans banque ; leur ROM charge la cassette d'exemple sans la lancer"
            ),
        ],
        modes: hector::MODES,
        planned: &[],
        notes: ts!(
            "Sprites logiciels uniquement (aucun sprite matériel) ; 4 couleurs communes à l'écran parmi 8, demi-teinte possible sur la couleur 2."
        ),
    },
    MachineProfile {
        id: "enterprise",
        name: "Enterprise 64/128",
        family: "Enterprise / Elan",
        models: &["Enterprise 64", "Enterprise 128"],
        modes: enterprise::MODES,
        planned: planned::ENTERPRISE,
        notes: ts!(
            "Sprites logiciels dans le mode PIXEL de Nick (écran de 256 lignes, 80 octets par ligne)."
        ),
    },
    MachineProfile {
        id: "archimedes",
        name: "Acorn Archimedes",
        family: "Acorn",
        models: &["A305", "A310", "A410", "A3000 (VIDC1)"],
        modes: archimedes::MODES,
        planned: planned::ARCHIMEDES,
        notes: ts!("Sprites logiciels sous RISC OS (VIDC1)."),
    },
    MachineProfile {
        id: "atari-st",
        name: "Atari ST",
        family: "Atari",
        models: &["520 ST", "520 STF", "1040 STF", "Mega ST"],
        modes: atari::ST_MODES,
        planned: planned::ATARI_ST,
        notes: ts!("Sprites logiciels uniquement (pas de blitter sur le ST d'origine)."),
    },
    MachineProfile {
        id: "atari-ste",
        name: "Atari STE",
        family: "Atari",
        models: &["520 STE", "1040 STE", "Mega STE"],
        modes: atari::STE_MODES,
        planned: planned::ATARI_STE,
        notes: ts!("Palette de 4096 couleurs ; le blitter n'est pas utilisé par les exports."),
    },
    MachineProfile {
        id: "atari-falcon",
        name: "Atari Falcon 030",
        family: "Atari",
        models: &["Falcon 030 (Videl)"],
        modes: atari::FALCON_MODES,
        planned: planned::ATARI_FALCON,
        notes: ts!("Sprites logiciels ; 320×240 sur moniteur VGA."),
    },
    MachineProfile {
        id: "atari-xl",
        name: ts!("Atari 600XL et 800XL"),
        family: "Atari",
        models: &[
            ts!("Atari 600XL (16 Ko de RAM, OS XL révision 1, BASIC révision B intégré)"),
            ts!("Atari 800XL (64 Ko de RAM, OS XL révision 2, BASIC révision B intégré)"),
        ],
        modes: atari8::MODES,
        planned: &[],
        notes: ts!(
            "ANTIC et GTIA : 4 joueurs matériels de 8 pixels (plus les missiles), 128 couleurs ; sprites logiciels en GRAPHICS 7, 15 et 8."
        ),
    },
    MachineProfile {
        id: "apple2e",
        name: "Apple //e",
        family: "Apple",
        models: &["Apple //e", ts!("Apple //e améliorée")],
        modes: apple2::MODES,
        planned: &[],
        notes: ts!(
            "Sprites logiciels en haute résolution (6 couleurs NTSC), basse et double basse résolution (16 couleurs), double haute résolution (16 couleurs, carte 80 colonnes étendue)."
        ),
    },
    MachineProfile {
        id: "apple2gs",
        name: "Apple IIGS",
        family: "Apple",
        models: &["Apple IIGS (ROM 01)", "Apple IIGS (ROM 03)"],
        modes: apple2gs::MODES,
        planned: &[],
        notes: ts!(
            "Sprites logiciels en super haute résolution : 320×200 (palette 0, une palette par ligne, remplissage) et 640×200 (sous-palettes par colonne, répartition de la documentation d'Apple)."
        ),
    },
    MachineProfile {
        id: "rp6502",
        name: "Picocomputer 6502 (RP6502)",
        family: "Picocomputer",
        models: &["RP6502-PICO", "RP6502-FPGA", "RP6502-EMU"],
        modes: rp6502::MODES,
        planned: &[],
        notes: ts!(
            "Ordinateur moderne : W65C02S, RIA et VGA sur Raspberry Pi Pico (ou FPGA). Sprites matériels des modes 4 et 5 du VGA, en XRAM ; micrologiciel et documentation v0.44 (2026-11-26)."
        ),
    },
];

/// Toutes les machines du catalogue (implémentées puis prévues).
pub fn machines() -> &'static [MachineProfile] {
    static ALL: OnceLock<Vec<MachineProfile>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v = IMPLEMENTED.to_vec();
        v.extend(
            planned::MACHINES
                .iter()
                .map(|&(id, name, family, modes)| MachineProfile {
                    id,
                    name,
                    family,
                    models: &[],
                    modes: &[],
                    planned: modes,
                    notes: ts!("Prévue : non vérifiée, non éditable."),
                }),
        );
        v
    })
}

/// Recherche une machine par identifiant.
pub fn find_machine(id: &str) -> Option<&'static MachineProfile> {
    machines().iter().find(|m| m.id == id)
}

/// Recherche un mode par identifiants de machine et de mode.
pub fn find_mode(
    machine: &str,
    mode: &str,
) -> Option<(&'static MachineProfile, &'static ModeProfile)> {
    let m = find_machine(machine)?;
    Some((m, m.mode(mode)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ColorModel, PaletteRule, SizeRule};
    use std::collections::HashSet;

    #[test]
    fn attribute_blocks() {
        let (_, zx) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
        assert_eq!(zx.attribute_block(), Some(sprite_core::Size::new(8, 8)));
        let (_, pc) = find_mode("pc-modern", "rgba32").unwrap();
        assert_eq!(pc.attribute_block(), None);
    }

    #[test]
    fn identifiers_are_unique() {
        let mut ids = HashSet::new();
        for m in machines() {
            assert!(ids.insert(m.id), "machine en double {}", m.id);
            let mut modes = HashSet::new();
            for mode in m.modes {
                assert!(modes.insert(mode.id), "mode en double {}/{}", m.id, mode.id);
            }
        }
    }

    #[test]
    fn every_inception_family_is_listed() {
        for id in [
            "c64",
            "zx-spectrum",
            "sam-coupe",
            "spectrum-next",
            "oric",
            "thomson-to7",
            "thomson-mo5",
            "thomson-to8",
            "thomson-to9",
            "enterprise",
            "dai",
            "ti99",
            "cpc",
            "cpc-plus",
            "msx1",
            "msx2",
            "msx2plus",
            "msx-turbo-r",
            "amiga-ocs",
            "amiga-aga",
            "atari-st",
            "atari-ste",
            "atari-falcon",
            "archimedes",
            "pc-vga",
            "pc-modern",
        ] {
            assert!(find_machine(id).is_some(), "famille absente : {id}");
        }
    }

    #[test]
    fn default_palettes_are_consistent_with_modes() {
        for m in machines() {
            for mode in m.modes {
                assert!(
                    mode.size_rule.accepts(mode.default_size),
                    "{}/{}",
                    m.id,
                    mode.id
                );
                if let ColorModel::Indexed {
                    physical,
                    max_entries,
                    rule,
                } = mode.color
                {
                    assert!(mode.default_palette.len() <= max_entries);
                    for &c in mode.default_palette {
                        assert!(
                            physical.contains(sprite_core::HwColor(c)),
                            "{}/{} code {c}",
                            m.id,
                            mode.id
                        );
                    }
                    match rule {
                        PaletteRule::Fixed(f) => assert_eq!(f, mode.default_palette),
                        PaletteRule::Roles(r) => assert_eq!(r.len(), mode.default_palette.len()),
                        PaletteRule::Free => {}
                        PaletteRule::NickFixBias => assert!(
                            crate::profiles::enterprise::fixbias(mode.default_palette).is_some(),
                            "{}/{} : palette par défaut hors bloc FIXBIAS",
                            m.id,
                            mode.id
                        ),
                        PaletteRule::BackgroundAndSet(_) => {
                            let codes: Vec<_> = mode
                                .default_palette
                                .iter()
                                .map(|&c| sprite_core::HwColor(c))
                                .collect();
                            assert!(rule.color_set(&codes).is_some(), "{}/{}", m.id, mode.id);
                        }
                        PaletteRule::SharedThenFixed { shared, fixed } => {
                            let d = mode.default_palette;
                            assert_eq!(&d[usize::from(shared)..], fixed, "{}/{}", m.id, mode.id);
                        }
                        PaletteRule::Slots(slots) => {
                            let d = mode.default_palette;
                            assert_eq!(d.len(), slots.len(), "{}/{}", m.id, mode.id);
                            for (c, s) in d.iter().zip(slots) {
                                assert!(s.contains(c), "{}/{} code {c}", m.id, mode.id);
                            }
                        }
                        PaletteRule::Gtia(g) => {
                            let d = mode.default_palette;
                            assert_eq!(d.len(), g.len(), "{}/{}", m.id, mode.id);
                            assert_eq!(g.normalize(d), d, "{}/{}", m.id, mode.id);
                        }
                        PaletteRule::HalfBrite => {
                            let d = mode.default_palette;
                            assert_eq!(d.len(), 64, "{}/{}", m.id, mode.id);
                            for i in 0..32 {
                                assert_eq!(d[i + 32], crate::profiles::amiga::half_brite(d[i]));
                            }
                        }
                    }
                } else if let Some(ham) = mode.ham() {
                    assert!(mode.default_palette.len() <= ham.base_entries());
                    assert!(!mode.default_palette.is_empty());
                }
                if let SizeRule::Fixed(s) = mode.size_rule {
                    assert_eq!(s, mode.default_size);
                }
            }
        }
    }
}
