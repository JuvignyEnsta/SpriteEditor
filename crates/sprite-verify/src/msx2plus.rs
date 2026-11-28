//! Vérification MSX2+ SCREEN 12 (YJK) : `msx2plus-yjk` dans **openMSX**
//! (machine C-BIOS MSX2+), et la même vérification pour le **MSX turbo R**
//! (machine Panasonic FS-A1ST ou FS-A1GT, ROM système requises : voir
//! [`turbo_r_machine`]).
//!
//! La cartouche d'exemple (`yjk_example_rom`) remplit l'écran d'un groupe
//! de fond, écrit une **ligne d'étalonnage** (ligne 0 : Y = 0…31, J = K = 0,
//! donc R = V = Y) puis dessine le sprite à plusieurs positions qui se
//! chevauchent. Capture brute 320×240 : l'écran 256×212 commence en
//! (36, 14). openMSX convertit les niveaux 5 bits en 8 bits de façon non
//! linéaire : la table est lue sur la ligne d'étalonnage (composante
//! rouge), puis **chaque pixel** de l'écran est comparé au modèle (couleurs
//! 5 bits du dessin de l'éditeur, du fond et de l'étalonnage) passé par
//! cette table.

use crate::msxemu::{openmsx_raw_with, openmsx_version};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{YjkExample, yjk_example_rom};
use sprite_formats::export::{ExportScope, run_export};
use sprite_hardware::find_mode;
use sprite_hardware::model::{default_palette, expand_level};
use sprite_hardware::yjk::{self, Group};
use std::path::{Path, PathBuf};
use std::process::Command;

const ORIGIN: (u32, u32) = (36, 14);
const SIZE: Size = Size::new(32, 24);
/// (ligne, colonne de groupe), dans l'ordre de dessin.
const POSITIONS: [(u8, u8); 3] = [(60, 16), (70, 20), (180, 56)];

fn fill_group() -> Group {
    Group {
        j: 3,
        k: -4,
        y: vec![10, 12, 14, 16],
    }
}

/// Machine vérifiée : profil de l'éditeur et machine openMSX.
struct Target {
    /// Nom de la vérification (`sprite-verify <nom>`).
    name: &'static str,
    /// Identifiant de machine du catalogue.
    machine: &'static str,
    /// Machine openMSX.
    openmsx: String,
    /// Délai avant la capture (démarrage du BIOS), en secondes.
    secs: u32,
    /// ROM système à rendre visibles à openMSX.
    systemroms: Option<PathBuf>,
    /// Processeur attendu au moment de la capture (`z80` ou `r800`), relevé
    /// par openMSX ; avec `r800`, la cartouche bascule le turbo R en R800.
    cpu: &'static str,
}

/// ROM système des turbo R dans openMSX 19.1 (SHA-1 des fichiers
/// `Panasonic_FS-A1ST.xml` et `Panasonic_FS-A1GT.xml`) : machine, puis
/// microprogramme (deux révisions acceptées) et police kanji, tous requis.
const TURBO_R_ROMS: [(&str, &[&str], &str); 2] = [
    (
        "Panasonic_FS-A1ST",
        &[
            "c212b11fda13f83dafed688c54d098e7e47ab225",
            "4b84465c2faa802bfd5f772118c4d31f993f29d0",
        ],
        "5aff2d9b6efc723bc395b0f96f0adfa83cc54a49",
    ),
    (
        "Panasonic_FS-A1GT",
        &[
            "e779c338eb91a7dea3ff75f3fde76b8af22c4a3a",
            "5fa3aa79aeba2c0441f349e78e9a16d9d64422ea",
        ],
        "5aff2d9b6efc723bc395b0f96f0adfa83cc54a49",
    ),
];

/// SHA-1 des fichiers d'un répertoire (via `sha1sum`).
fn sha1_of_dir(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .collect();
    if files.is_empty() {
        return Vec::new();
    }
    Command::new("sha1sum")
        .args(&files)
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| l.split_whitespace().next().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Choisit la machine openMSX turbo R dont les ROM système sont présentes
/// dans `$OPENMSX_SYSTEMROMS` ou, à défaut, `~/.openMSX/share/systemroms`.
///
/// # Erreurs
/// Aucune ROM turbo R reconnue (message indiquant les SHA-1 attendus).
pub fn turbo_r_machine() -> Result<(String, PathBuf), String> {
    let dir = std::env::var_os("OPENMSX_SYSTEMROMS")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".openMSX/share/systemroms"))
        })
        .ok_or("répertoire des ROM système introuvable")?;
    let present = sha1_of_dir(&dir);
    let has = |h: &str| present.iter().any(|p| p == h);
    TURBO_R_ROMS
        .iter()
        .find(|(_, firmware, kanji)| firmware.iter().any(|h| has(h)) && has(kanji))
        .map(|(m, _, _)| ((*m).to_owned(), dir.clone()))
        .ok_or_else(|| {
            format!(
                "ROM système turbo R absentes de {} : il faut le microprogramme et la police \
                 kanji d'un Panasonic FS-A1ST ou FS-A1GT (SHA-1 dans \
                 /usr/share/openmsx/machines/Panasonic_FS-A1*.xml) ; autre répertoire : \
                 variable OPENMSX_SYSTEMROMS",
                dir.display()
            )
        })
}

/// Projet de test pour `machine` (`msx2plus` ou `msx-turbo-r`, même
/// mode) : 32×24, chrominance différente par groupe, groupes transparents.
pub(crate) fn test_project_for(machine: &str) -> Result<Project, String> {
    let (_, mode) = find_mode(machine, "sw-yjk").ok_or("profil absent")?;
    let mut p = Project::new(
        format!("verif-{machine}"),
        machine,
        "sw-yjk",
        default_palette(mode),
        SIZE,
        Rgba8::BLACK.to_u32(),
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for y in 0..SIZE.height as i32 {
        for g in 0..(SIZE.width / 4) as i32 {
            let transparent = (g + y) % 5 == 0;
            let j = (g * 7 + y * 3) % 64 - 32;
            let k = (g * 5 + y * 11) % 64 - 32;
            for i in 0..4 {
                let pt = Point::new(g * 4 + i, y);
                if transparent {
                    f.paint(pt, Ink::Erase, Transparency::Mask);
                    continue;
                }
                let (r, gr, b) = yjk::to_rgb5((g * 4 + i + y * 3) % 32, j, k);
                let c = Rgba8::rgb(
                    expand_level(r.into(), 5),
                    expand_level(gr.into(), 5),
                    expand_level(b.into(), 5),
                );
                f.paint(pt, Ink::Color(c.to_u32()), Transparency::Mask);
            }
        }
    }
    Ok(p)
}

/// Exécute la vérification MSX2+ (C-BIOS, aucune ROM requise) : SCREEN 12,
/// puis modes repris du MSX2 (voir [`with_msx2_modes`]).
pub fn run() -> Result<Outcome, String> {
    let yjk = run_on(Target {
        name: "msx2plus",
        machine: "msx2plus",
        openmsx: "C-BIOS_MSX2+".into(),
        secs: 6,
        systemroms: None,
        cpu: "z80",
    })?;
    with_msx2_modes(yjk, "msx2plus", "msx2plus")
}

/// Ajoute à `outcome` les vérifications des modes repris du MSX2 :
/// sprites matériels en mode 2 (cartouches de `sprite-verify msx2` et
/// `msx2-or`) et modes bitmap SCREEN 5 à 8 (`msx2-sw`), exécutées sur
/// `machine` ; fichiers dans `target/verify/<prefix>-hw`, `<prefix>-hw-or`
/// et `<prefix>-sw`.
fn with_msx2_modes(mut outcome: Outcome, machine: &str, prefix: &str) -> Result<Outcome, String> {
    let names: (&'static str, &'static str, &'static str, &'static str) = match prefix {
        "msx2plus" => (
            "msx2plus-hw",
            "msx2plus-hw-or",
            "msx2plus-sw",
            "msx2plus-yae",
        ),
        _ => ("turbor-hw", "turbor-hw-or", "turbor-sw", "turbor-yae"),
    };
    let sprites = crate::msx::msx2::run_machine(machine, names.0)?;
    let or = crate::msx::msx2::run_or_machine(machine, names.1)?;
    let bitmap = crate::msx2_sw::run_machine(machine, names.2)?;
    let yae = crate::msx2plus_yae::run_machine(machine, names.3)?;
    for (title, o) in [
        ("sprites matériels (mode 2) :", sprites),
        ("sprites matériels, combinaison OU (CC) :", or),
        ("modes bitmap SCREEN 5 à 8 (msx2-bitmap) :", bitmap),
        ("SCREEN 10/11 (msx2plus-yae) :", yae),
    ] {
        outcome.ok &= o.ok;
        outcome.details.push(title.into());
        outcome
            .details
            .extend(o.details.into_iter().map(|d| format!("  {d}")));
    }
    Ok(outcome)
}

/// Exécute la vérification MSX turbo R : même cartouche, machine
/// Panasonic (R800, V9958), deux fois : telle que le BIOS la lance (mode
/// Z80), puis après passage en mode R800 ROM par `CHGCPU` (accès au VDP
/// ralentis par le S1990, accès trop rapides à la VRAM émulés par openMSX).
///
/// # Erreurs
/// ROM système absentes (voir [`turbo_r_machine`]), outils manquants.
pub fn run_turbo_r() -> Result<Outcome, String> {
    let (openmsx, roms) = turbo_r_machine()?;
    let mut ok = true;
    let mut details = Vec::new();
    for (name, cpu) in [("turbor-z80", "z80"), ("turbor", "r800")] {
        let o = run_on(Target {
            name,
            machine: "msx-turbo-r",
            openmsx: openmsx.clone(),
            // Logo et initialisation du BIOS turbo R plus longs que C-BIOS.
            secs: 15,
            systemroms: Some(roms.clone()),
            cpu,
        })?;
        ok &= o.ok;
        details.push(format!("processeur {} :", cpu.to_uppercase()));
        details.extend(o.details.into_iter().map(|d| format!("  {d}")));
    }
    with_msx2_modes(
        Outcome {
            name: "turbor",
            ok,
            details,
        },
        "msx-turbo-r",
        "turbor",
    )
}

fn run_on(target: Target) -> Result<Outcome, String> {
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    if !crate::has("openmsx") {
        return Err("outil manquant : openmsx".into());
    }
    let dir = work_dir(target.name)?;
    let project = test_project_for(target.machine)?;
    let files =
        run_export(&project, "msx2plus-yjk", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = files
        .iter()
        .find(|f| f.name.ends_with(".yjk"))
        .ok_or("données absentes")?;
    std::fs::write(dir.join("s.yjk"), &data.bytes).map_err(|e| e.to_string())?;
    let fill = yjk::encode(&fill_group());
    std::fs::write(
        dir.join("verif.asm"),
        yjk_example_rom(&YjkExample {
            data: "s.yjk",
            rom: "verif.rom",
            groups: (SIZE.width / 4) as u8,
            height: SIZE.height as u8,
            fill,
            calibration: true,
            r800: target.cpu == "r800",
            positions: &POSITIONS,
        }),
    )
    .map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--nologo", "verif.asm"])
        .current_dir(&dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }

    // Écran attendu en niveaux 5 bits.
    let fill_rgb = yjk::decode(fill);
    let mut screen: Vec<(u8, u8, u8)> = (0..256 * 212).map(|i| fill_rgb[i % 4]).collect();
    for gx in 0..8usize {
        let rgb = yjk::decode(std::array::from_fn(|i| ((gx * 4 + i) as u8) << 3));
        screen[gx * 4..gx * 4 + 4].copy_from_slice(&rgb);
    }
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for &(row, col) in &POSITIONS {
        for p in SIZE.rect().points() {
            if frame.is_opaque(p, Transparency::Mask) {
                let c = Rgba8::from_u32(frame.pixels.get(p).unwrap_or(0));
                let (sx, sy) = (col as usize * 4 + p.x as usize, row as usize + p.y as usize);
                screen[sy * 256 + sx] = (c.r >> 3, c.g >> 3, c.b >> 3);
            }
        }
    }

    let img = openmsx_raw_with(
        &dir,
        "verif.rom",
        &target.openmsx,
        &format!("openmsx-{}", target.name),
        target.secs,
        target.systemroms.as_deref(),
    )?;
    // Processeur et réglage relevés par openMSX au moment de la capture.
    let info = std::fs::read_to_string(dir.join(format!("info-openmsx-{}.txt", target.name)))
        .unwrap_or_default();
    let field = |k: &str| {
        info.lines()
            .find_map(|l| l.strip_prefix(k).map(|v| v.trim().to_owned()))
            .unwrap_or_else(|| "?".into())
    };
    let (cpu, vram) = (field("cpu "), field("too_fast_vram_access "));
    let at = |x: u32, y: u32| img.get(ORIGIN.0 + x, ORIGIN.1 + y);
    let mut details = vec![
        format!(
            "sprite 32×24 YJK, positions (ligne, groupe) {POSITIONS:?}, fond J=3 K=−4, ligne 0 d'étalonnage"
        ),
        format!(
            "émulateur : {}, machine {}",
            openmsx_version(),
            target.openmsx
        ),
    ];
    // Table des niveaux : composante rouge de la ligne 0 (R = Y).
    let table: Vec<u8> = (0..32).map(|x| at(x, 0).map_or(0, |c| c.r)).collect();
    let monotonic = table.windows(2).all(|w| w[0] < w[1]);
    details.push(format!("  niveaux 5 → 8 bits lus (ligne 0) : {table:?}"));
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..212u32 {
        for x in 0..256u32 {
            let (r, g, b) = screen[(y * 256 + x) as usize];
            let want = Rgba8::rgb(table[r as usize], table[g as usize], table[b as usize]);
            let got = at(x, y);
            if got.map(|c| (c.r, c.g, c.b)) != Some((want.r, want.g, want.b)) {
                mismatches += 1;
                first.get_or_insert((x, y, (r, g, b), got.map(|c| (c.r, c.g, c.b))));
            }
        }
    }
    details.push(format!(
        "  table strictement croissante : {}",
        if monotonic { "oui" } else { "non" }
    ));
    details.push(format!(
        "  écran ↔ attendu (256×212) : {mismatches} pixel(s) différent(s)"
    ));
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, attendu 5 bits, capturé) : {f:?}"
        ));
    }
    details.push(format!(
        "  processeur actif à la capture : {cpu} (attendu {}) ; too_fast_vram_access = {vram}",
        target.cpu
    ));
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: target.name,
        ok: monotonic && mismatches == 0 && cpu == target.cpu,
        details,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_project_is_compliant() {
        for machine in ["msx2plus", "msx-turbo-r"] {
            let p = super::test_project_for(machine).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{machine} : {r:?}");
        }
    }
}
