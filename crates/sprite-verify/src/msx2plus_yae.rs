//! Vérification SCREEN 10/11 (YJK + palette, R#25 = `&18`) : exporteurs
//! `msx2plus-yae` et `msx2plus-yae-asm` dans **openMSX**, sur MSX2+ (C-BIOS
//! MSX2+) et MSX turbo R (Panasonic FS-A1GT ou FS-A1ST, ROM système
//! requises).
//!
//! La cartouche d'exemple (`msx2_bmp_example_rom`, routine `msx2_bmp_draw`)
//! remplit l'écran d'un fond YJK de chrominance non nulle (octet `&52` :
//! A = 0, Y = 10, J = K = 18), puis dessine le sprite de test en trois
//! positions dont deux qui se chevauchent. Le sprite contient des groupes
//! YJK, des groupes mixtes (YJK + palette), des groupes de palette masqués
//! pixel par pixel (ils doivent conserver la chrominance de l'écran) et des
//! groupes transparents.
//!
//! **Étalonnage** : la ligne 0 du sprite, dessinée en (0, 0), contient les
//! entrées de palette 0 à 7 (gris de niveau 0 à 7), puis Y = 0, 2, …, 30
//! avec J = K = 0 (R = Y) et Y = 0, 2, …, 30 avec J = 1, K = 0 (R = Y + 1) :
//! la composante rouge capturée donne les 8 niveaux de la palette et les 32
//! niveaux YJK d'openMSX (conversion non linéaire). Chaque pixel de
//! l'écran est ensuite comparé **exactement** au modèle de la VRAM décodé
//! (`yjk::decode_yae`) et passé par ces tables. Le niveau 0 du YJK est lu
//! sur un pixel de palette noir (le noir YJK, Y = J = K = 0, est égal à
//! l'entrée 0 et l'éditeur l'encode comme pixel de palette).

use crate::msxemu::{openmsx_raw_with, openmsx_version};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{Msx2BmpExample, msx2_bmp_example_rom};
use sprite_formats::export::{ExportScope, run_export};
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::yae::{palette_rgba_of, rgba5};
use sprite_hardware::yjk::{self, to_rgb5};
use std::path::PathBuf;
use std::process::Command;

/// Origine de l'écran 256×212 dans la capture brute 320×240.
const ORIGIN: (u32, u32) = (36, 14);
/// Taille du sprite de test.
const SIZE: Size = Size::new(48, 16);
/// Positions (ligne, colonne d'octet, multiple de 4), dans l'ordre de dessin.
const POSITIONS: [(u8, u8); 3] = [(0, 0), (60, 64), (70, 80)];
/// Octet de fond : A = 0, Y = 10, chrominance 2 dans chaque octet.
const FILL: u8 = 0x52;

/// Codes de la palette de test : gris 0–7, puis 8 couleurs qui ont toutes
/// une composante intermédiaire.
fn test_palette() -> Vec<HwColor> {
    let mut codes: Vec<HwColor> = (0..8u32).map(|v| HwColor(v << 6 | v << 3 | v)).collect();
    for (r, g, b) in [
        (7, 3, 0),
        (0, 3, 7),
        (3, 7, 0),
        (7, 0, 3),
        (3, 0, 7),
        (0, 7, 3),
        (5, 5, 1),
        (2, 6, 4),
    ] {
        codes.push(HwColor(r << 6 | g << 3 | b));
    }
    codes
}

/// Projet de test SCREEN 10/11 pour `machine`.
pub fn test_project(machine: &str) -> Result<Project, String> {
    let (_, mode) = find_mode(machine, "sw-yae").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    pal.entries = test_palette();
    let colours = palette_rgba_of(&pal.entries);
    let mut p =
        Project::new("verif-yae", machine, "sw-yae", pal, SIZE, 0).map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let t = Transparency::Mask;
    let yjk_px = |y: i32, j: i32, k: i32| Ink::Color(rgba5(to_rgb5(y, j, k)).to_u32());
    let pal_px = |i: usize| Ink::Color(colours[i].to_u32());
    // Ligne 0 : étalonnage.
    for x in 0..SIZE.width as i32 {
        let ink = match x {
            0..8 => pal_px(x as usize),
            8..24 => yjk_px(2 * (x - 8), 0, 0),
            24..40 => yjk_px(2 * (x - 24), 1, 0),
            _ => Ink::Erase,
        };
        f.paint(Point::new(x, 0), Ink::Color(Rgba8::BLACK.to_u32()), t);
        f.paint(Point::new(x, 0), ink, t);
    }
    // Lignes 1 à 15 : quatre sortes de groupes.
    for y in 1..SIZE.height as i32 {
        for g in 0..(SIZE.width / 4) as i32 {
            let (j, k) = ((g * 5 + y * 3) % 32 - 16, (g * 7 + y) % 32 - 16);
            for i in 0..4 {
                let x = g * 4 + i;
                let luma = (2 * (g + y + i * 3)) % 32;
                let ink = match (g + y) % 4 {
                    0 => yjk_px(luma, j, k),
                    1 if (i + y) % 3 == 0 => Ink::Erase,
                    1 => pal_px(8 + ((i + g + y) % 8) as usize),
                    2 if i % 2 == 0 => yjk_px(luma, j, k),
                    2 => pal_px(((g + y + i) % 16) as usize),
                    _ => Ink::Erase,
                };
                // Valeur opaque sous les pixels effacés (pas d'alpha partiel).
                f.paint(Point::new(x, y), Ink::Color(Rgba8::BLACK.to_u32()), t);
                f.paint(Point::new(x, y), ink, t);
            }
        }
    }
    Ok(p)
}

/// Machine openMSX de `machine` : (nom, délai en secondes, ROM système).
fn emulated(machine: &str) -> Result<(String, u32, Option<PathBuf>), String> {
    match machine {
        "msx2plus" => Ok(("C-BIOS_MSX2+".into(), 6, None)),
        "msx-turbo-r" => {
            let (m, roms) = crate::msx2plus::turbo_r_machine()?;
            Ok((m, 15, Some(roms)))
        }
        other => Err(format!("machine sans SCREEN 10/11 : {other}")),
    }
}

/// Vérification SCREEN 10/11 sur `machine` (`msx2plus` ou `msx-turbo-r`),
/// fichiers dans `target/verify/<name>`.
///
/// # Erreurs
/// Outils ou ROM système manquants, échec de l'émulateur.
pub fn run_machine(machine: &str, name: &'static str) -> Result<Outcome, String> {
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    let (openmsx, secs, roms) = emulated(machine)?;
    let dir = work_dir(name)?;
    let project = test_project(machine)?;
    let files =
        run_export(&project, "msx2plus-yae", &ExportScope::Project).map_err(|e| e.to_string())?;
    let get = |ext: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(ext))
            .map(|f| f.bytes.clone())
            .ok_or(format!("pas de {ext}"))
    };
    let (data, pal) = (get(".yae")?, get(".pal")?);
    std::fs::write(dir.join("s.yae"), &data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("s.pal"), &pal).map_err(|e| e.to_string())?;
    let codes = test_palette();
    let asm = msx2_bmp_example_rom(&Msx2BmpExample {
        data: "s.yae",
        palette: Some(("s.pal", codes.len() as u8)),
        rom: "verif.rom",
        r0: 0x0E,
        bytes_per_line: 256,
        fill: FILL,
        width_bytes: SIZE.width as u8,
        height: SIZE.height as u8,
        positions: &POSITIONS,
        r25: Some(0x18),
    });
    std::fs::write(dir.join("verif.asm"), asm).map_err(|e| e.to_string())?;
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

    // Modèle de la VRAM après le programme.
    let mut mem = vec![FILL; 256 * 212];
    let frame_len = (SIZE.width * SIZE.height * 2) as usize;
    let frame = data.get(..frame_len).ok_or("données incomplètes")?;
    for &(y0, x0) in &POSITIONS {
        for (i, pair) in frame.chunks_exact(2).enumerate() {
            let (x, y) = (i as u32 % SIZE.width, i as u32 / SIZE.width);
            let a = ((u32::from(y0) + y) * 256 + u32::from(x0) + x) as usize;
            mem[a] = (mem[a] & pair[0]) | pair[1];
        }
    }

    let img = openmsx_raw_with(
        &dir,
        "verif.rom",
        &openmsx,
        &format!("openmsx-{name}"),
        secs,
        roms.as_deref(),
    )?;
    let at = |x: u32, y: u32| img.get(ORIGIN.0 + x, ORIGIN.1 + y);
    let red = |x: u32| at(x, 0).map_or(0, |c| c.r);
    // Niveaux : palette 0–7 (x = 0…7), YJK pairs (x = 8…23), impairs
    // (x = 24…39). Le YJK 0 est lu sur le noir de palette (x = 0).
    let pal_levels: Vec<u8> = (0..8).map(red).collect();
    let mut yjk_levels = vec![0u8; 32];
    for i in 0..16u32 {
        yjk_levels[2 * i as usize] = if i == 0 { red(0) } else { red(8 + i) };
        yjk_levels[2 * i as usize + 1] = red(24 + i);
    }
    let monotonic =
        pal_levels.windows(2).all(|w| w[0] < w[1]) && yjk_levels.windows(2).all(|w| w[0] < w[1]);
    let mut mismatches = 0;
    let mut first = None;
    let palette3: Vec<(u8, u8, u8)> = codes
        .iter()
        .map(|c| ((c.0 >> 6) as u8 & 7, (c.0 >> 3) as u8 & 7, c.0 as u8 & 7))
        .collect();
    for y in 0..212u32 {
        for gx in 0..64u32 {
            let a = (y * 256 + gx * 4) as usize;
            let bytes: [u8; 4] = std::array::from_fn(|i| mem[a + i]);
            for (i, px) in yjk::decode_yae(bytes).into_iter().enumerate() {
                let want = match px {
                    Ok((r, g, b)) => (
                        yjk_levels[r as usize],
                        yjk_levels[g as usize],
                        yjk_levels[b as usize],
                    ),
                    Err(index) => {
                        let (r, g, b) = palette3.get(index as usize).copied().unwrap_or((0, 0, 0));
                        (
                            pal_levels[r as usize],
                            pal_levels[g as usize],
                            pal_levels[b as usize],
                        )
                    }
                };
                let x = gx * 4 + i as u32;
                let got = at(x, y).map(|c| (c.r, c.g, c.b));
                if got != Some(want) {
                    mismatches += 1;
                    first.get_or_insert((x, y, bytes[i], want, got));
                }
            }
        }
    }
    let mut details = vec![
        format!(
            "sprite {}×{} SCREEN 10/11 (groupes YJK, mixtes, palette masquée, transparents), positions (ligne, octet) {POSITIONS:?}, fond &{FILL:02X} (YJK, chrominance non nulle)",
            SIZE.width, SIZE.height
        ),
        format!("émulateur : {}, machine {openmsx}", openmsx_version()),
        format!("  niveaux de palette 3 → 8 bits lus : {pal_levels:?}"),
        format!("  niveaux YJK 5 → 8 bits lus : {yjk_levels:?}"),
        format!(
            "  tables strictement croissantes : {}",
            if monotonic { "oui" } else { "non" }
        ),
        format!("  écran ↔ attendu (256×212) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, octet VRAM, attendu, capturé) : {f:?}"
        ));
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name,
        ok: monotonic && mismatches == 0,
        details,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_project_is_compliant() {
        for m in ["msx2plus", "msx-turbo-r"] {
            let p = super::test_project(m).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{m} : {r:?}");
        }
    }
}
