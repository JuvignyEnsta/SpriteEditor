//! Catalogue des machines.
//!
//! L'ordre du catalogue est celui de l'interface. Les machines dont aucun mode
//! n'est spécifié n'ont que des [`PlannedMode`](crate::model::PlannedMode).

use crate::model::{MachineProfile, ModeProfile};
use crate::profiles::{c64, cpc, msx1, pc, planned, spectrum};
use std::sync::OnceLock;

const IMPLEMENTED: &[MachineProfile] = &[
    MachineProfile {
        id: "pc-modern",
        name: "PC moderne",
        family: "PC",
        models: &["PC actuel"],
        modes: pc::MODES,
        planned: &[],
        notes: "Profil sans contrainte matérielle, référence du noyau.",
    },
    MachineProfile {
        id: "zx-spectrum",
        name: "ZX Spectrum",
        family: "Sinclair",
        models: &["16K", "48K", "128K", "+2", "+3"],
        modes: spectrum::MODES,
        planned: &[],
        notes: "Sprites logiciels uniquement.",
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
                    notes: "Prévue : non vérifiée, non éditable.",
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
                    }
                }
                if let SizeRule::Fixed(s) = mode.size_rule {
                    assert_eq!(s, mode.default_size);
                }
            }
        }
    }
}
