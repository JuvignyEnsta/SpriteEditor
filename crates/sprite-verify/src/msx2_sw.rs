//! Vérification MSX2, modes bitmap SCREEN 5 à 8 : `msx2-bitmap` + routine
//! Z80 `msx2_bmp_draw` dans **openMSX** (machine C-BIOS MSX2, aucune ROM
//! système requise) ; la même vérification tourne sur MSX2+ (C-BIOS MSX2+)
//! et MSX turbo R (Panasonic FS-A1GT ou FS-A1ST, ROM système requises), qui
//! reprennent ces modes ([`run_machine`]).
//!
//! La cartouche ([`msx2_bmp_example_rom`]) programme le mode, la palette
//! (SCREEN 5 à 7), remplit la VRAM d'un octet de fond à motif, puis dessine
//! le sprite en deux positions (la routine relit la VRAM et applique le
//! masque). Capture brute double d'openMSX (`-doublesize`, 640×480) :
//! l'écran de la machine C-BIOS MSX2 commence en (64, 28) ; un pixel couvre
//! 2 colonnes en SCREEN 5 et 8, 1 en SCREEN 6 et 7, et chaque ligne 2
//! lignes de la capture.
//! openMSX convertit les niveaux de couleur de façon non linéaire : chaque
//! pixel capturé est classé parmi les couleurs que l'écran attendu
//! contient (choisies bien distinctes), puis comparé au modèle de la VRAM.

use crate::msxemu::{openmsx_raw_double, openmsx_version};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{Msx2BmpExample, msx2_bmp_example_rom};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::msx2_bitmap::screen8_color;
use sprite_hardware::model::{PhysicalPalette, default_palette, expand_level};
use sprite_hardware::profiles::msx2::bitmap_layout;
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Machine openMSX d'exécution.
struct Emulated {
    /// Machine du catalogue.
    machine: &'static str,
    /// Machine openMSX.
    openmsx: String,
    /// Délai avant la capture, en secondes.
    secs: u32,
    /// ROM système (turbo R).
    systemroms: Option<PathBuf>,
}

impl Emulated {
    /// Machine openMSX correspondant à `machine` du catalogue.
    fn for_machine(machine: &str) -> Result<Self, String> {
        Ok(match machine {
            "msx2" => Self {
                machine: "msx2",
                openmsx: "C-BIOS_MSX2".into(),
                secs: 6,
                systemroms: None,
            },
            "msx2plus" => Self {
                machine: "msx2plus",
                openmsx: "C-BIOS_MSX2+".into(),
                secs: 6,
                systemroms: None,
            },
            "msx-turbo-r" => {
                let (openmsx, roms) = crate::msx2plus::turbo_r_machine()?;
                Self {
                    machine: "msx-turbo-r",
                    openmsx,
                    secs: 15,
                    systemroms: Some(roms),
                }
            }
            other => return Err(format!("machine MSX inattendue : {other}")),
        })
    }
}

/// Positions de test (ligne, colonne d'octet).
const POSITIONS: [(u8, u8); 2] = [(20, 6), (101, 37)];
/// Octet de fond (motif de pixels différents).
const FILL: u8 = 0x5A;

/// Palette de test : 16 couleurs 3-3-3 bien distinctes (codes
/// `r << 6 | g << 3 | b`).
const INKS: [(u32, u32, u32); 16] = [
    (0, 0, 0),
    (7, 0, 0),
    (0, 7, 0),
    (0, 0, 7),
    (7, 7, 0),
    (0, 7, 7),
    (7, 0, 7),
    (7, 7, 7),
    (3, 3, 3),
    (7, 3, 0),
    (0, 3, 7),
    (3, 7, 0),
    (7, 0, 3),
    (3, 0, 7),
    (0, 7, 3),
    (5, 5, 1),
];

pub(crate) fn rgb333(c: u32) -> Rgba8 {
    PhysicalPalette::Rgb {
        r_bits: 3,
        g_bits: 3,
        b_bits: 3,
    }
    .to_rgba(HwColor(c))
    .unwrap_or(Rgba8::BLACK)
}

/// Projet de test d'un mode de `machine` (motif, pixels transparents).
pub(crate) fn test_project(machine: &str, mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
    let (ppb, _, _) = bitmap_layout(mode_id).ok_or("mode non bitmap")?;
    let size = if ppb == 4 || mode_id == "sw-screen7" {
        Size::new(32, 16)
    } else {
        Size::new(16, 16)
    };
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate() {
        let (r, g, b) = INKS[i];
        *e = HwColor(r << 6 | g << 3 | b);
    }
    let pens = pal.entries.len().max(1) as u32;
    let mut p =
        Project::new("verif-msx2-sw", machine, mode_id, pal, size, 0).map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let v = if ppb == 1 {
            // SCREEN 8 : couleurs 3-3-2 exactes, prises dans la palette de test.
            let (r, g, b) = INKS[((pt.x / 2 + pt.y * 3) % 16) as usize];
            Rgba8::rgb(
                expand_level(r, 3),
                expand_level(g, 3),
                expand_level(b.min(3), 2),
            )
            .to_u32()
        } else {
            ((pt.x / 2 + pt.y * 3) as u32) % pens
        };
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if (pt.x + pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

fn run_mode(dir: &Path, emu: &Emulated, mode_id: &str) -> Result<(bool, Vec<String>), String> {
    let (_, mode) = find_mode(emu.machine, mode_id).ok_or("profil absent")?;
    let (ppb, bpl, r0) = bitmap_layout(mode_id).ok_or("mode non bitmap")?;
    let project = test_project(emu.machine, mode_id)?;
    let size = project.sheets[0].sprites[0].size;
    let files =
        run_export(&project, "msx2-bitmap", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".m2b"))
        .ok_or("pas de .m2b")?
        .bytes;
    let wb = size.width / ppb;
    let frame_len = (wb * size.height * 2) as usize;
    let frame_data = data.get(..frame_len).ok_or("données incomplètes")?;
    let tag = mode_id.trim_start_matches("sw-");
    let data_name = format!("{tag}.m2b");
    std::fs::write(dir.join(&data_name), frame_data).map_err(|e| e.to_string())?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let pal_name = format!("{tag}.pal");
    let palette = match files.iter().find(|f| f.name.ends_with(".pal")) {
        Some(f) => {
            std::fs::write(dir.join(&pal_name), &f.bytes).map_err(|e| e.to_string())?;
            Some((pal_name.as_str(), ctx.codes.len() as u8))
        }
        None => None,
    };
    let rom = format!("verif-{tag}.rom");
    let asm = msx2_bmp_example_rom(&Msx2BmpExample {
        data: &data_name,
        palette,
        rom: &rom,
        r0,
        bytes_per_line: bpl as u16,
        fill: FILL,
        width_bytes: wb as u8,
        height: size.height as u8,
        positions: &POSITIONS,
        r25: None,
    });
    let asm_name = format!("verif-{tag}.asm");
    std::fs::write(dir.join(&asm_name), asm).map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--nologo", &asm_name])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }

    // Modèle de la VRAM (page 0) après le programme.
    let mut mem = vec![FILL; (212 * bpl) as usize];
    for &(y0, xb0) in &POSITIONS {
        let mut i = 0;
        for row in 0..size.height {
            for c in 0..wb {
                let (m, d) = (frame_data[i], frame_data[i + 1]);
                i += 2;
                let a = ((y0 as u32 + row) * bpl + xb0 as u32 + c) as usize;
                mem[a] = (mem[a] & m) | d;
            }
        }
    }
    let bits = 8 / ppb;
    let field = ((1u32 << bits) - 1) as u8;
    // Valeur d'un pixel : index de palette (SCREEN 5–7) ou octet GGGRRRBB.
    let value_at = |x: u32, y: u32| -> u32 {
        let byte = mem[(y * bpl + x / ppb) as usize];
        let shift = 8 - bits * (x % ppb + 1);
        u32::from((byte >> shift) & field)
    };
    let colour_of = |v: u32| -> Rgba8 {
        if ppb == 1 {
            screen8_color(v as u8)
        } else {
            rgb333(ctx.codes.get(v as usize).map_or(0, |c| c.0))
        }
    };

    // Contrôle « dessin = données » à la première position.
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let (y0, xb0) = POSITIONS[0];
    let mut drawing = 0;
    for p in size.rect().points() {
        if frame.is_opaque(p, mode.transparency) {
            let v = frame.pixels.get(p).unwrap_or(0);
            let want = if ppb == 1 {
                Rgba8::from_u32(v)
            } else {
                colour_of(v)
            };
            let got = colour_of(value_at(
                xb0 as u32 * ppb + p.x as u32,
                y0 as u32 + p.y as u32,
            ));
            if (got.r, got.g, got.b) != (want.r, want.g, want.b) {
                drawing += 1;
            }
        }
    }

    // Exécution, capture et classement des pixels parmi les valeurs
    // présentes dans l'écran attendu.
    let img = openmsx_raw_double(
        dir,
        &rom,
        &emu.openmsx,
        &format!("{}-{tag}", emu.machine),
        emu.secs,
        emu.systemroms.as_deref(),
    )?;
    let screen_w = mode.screen.map_or(256, |s| s.width);
    let origin = (64u32, 28u32);
    let step = 512 / screen_w;
    let mut values: Vec<u32> = (0..212)
        .flat_map(|y| (0..screen_w).map(move |x| (x, y)))
        .map(|(x, y)| value_at(x, y))
        .collect();
    values.sort_unstable();
    values.dedup();
    let classify = |c: Rgba8| {
        values
            .iter()
            .copied()
            .min_by_key(|&v| colour_of(v).distance2(c))
            .unwrap_or(0)
    };
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..212u32 {
        for x in 0..screen_w {
            let want = value_at(x, y);
            let got = img.get(origin.0 + x * step, origin.1 + y * 2).map(classify);
            if got != Some(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "{mode_id} : sprite {}×{} masqué, positions (ligne, octet) {POSITIONS:?}, capture {}×{}, {} valeur(s) distincte(s) à l'écran",
            size.width,
            size.height,
            img.size.width,
            img.size.height,
            values.len()
        ),
        format!("  contrôle dessin ↔ données exportées : {drawing} écart(s)"),
        format!("  écran openMSX ↔ attendu ({screen_w}×212) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0 && drawing == 0, details))
}

/// Exécute la vérification des modes bitmap MSX2 (SCREEN 5 à 8).
pub fn run() -> Result<Outcome, String> {
    run_machine("msx2", "msx2-sw")
}

/// Vérification des modes SCREEN 5 à 8 sur `machine` (`msx2`, `msx2plus`
/// ou `msx-turbo-r`), fichiers dans `target/verify/<name>`.
///
/// # Erreurs
/// Outils ou ROM système manquants, échec de l'émulateur.
pub fn run_machine(machine: &str, name: &'static str) -> Result<Outcome, String> {
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    if !crate::has("openmsx") {
        return Err("outil manquant : openmsx".into());
    }
    let emu = Emulated::for_machine(machine)?;
    let dir = work_dir(name)?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : {}, machine {}",
        openmsx_version(),
        emu.openmsx
    )];
    for mode_id in ["sw-screen5", "sw-screen6", "sw-screen7", "sw-screen8"] {
        let (good, d) = run_mode(&dir, &emu, mode_id)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome { name, ok, details })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_projects_are_compliant() {
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            for m in ["sw-screen5", "sw-screen6", "sw-screen7", "sw-screen8"] {
                let p = super::test_project(machine, m).unwrap();
                let r = sprite_hardware::validate::validate_project(&p);
                assert!(!r.has_errors(), "{machine} {m} : {r:?}");
            }
        }
    }
}
