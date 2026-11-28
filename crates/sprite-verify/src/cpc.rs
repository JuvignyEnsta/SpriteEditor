//! Vérification Amstrad CPC : `cpc-linear` + routine Z80 `cpc_draw_masked`
//! dans l'émulateur **cpcec** (modes 0, 1 et 2).
//!
//! Le programme d'exemple (sjasmplus, `SAVECPCSNA`) fixe le mode et les
//! encres, remplit l'écran d'un motif, puis affiche le sprite en deux
//! positions, dont une qui franchit une rangée de caractères (passage
//! `+&C050`). La fenêtre de cpcec (zoom 100 %, `-+`) est capturée : l'écran
//! occupe (64, 76)–(703, 475), un pixel mode 2 par pixel, chaque ligne sur
//! deux lignes de la fenêtre.

use crate::capture::run_and_capture;
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{CpcExample, cpc_example_program};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::cpc::{CpcMode, decode_byte};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::cpc::{GATE_ARRAY_CODES, PALETTE};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Positions de test (ligne, colonne d'octet).
pub(crate) const POSITIONS: [(u8, u8); 2] = [(10, 4), (101, 37)];
/// Octet de fond.
pub(crate) const FILL: u8 = 0x5A;
/// Origine de l'écran dans la fenêtre de cpcec (zoom 100 %).
pub(crate) const ORIGIN: (u32, u32) = (64, 76);

/// Recherche cpcec : variable `CPCEC`, puis `PATH`, puis
/// `~/Logiciels/cpcec/cpcec`.
pub fn find_cpcec(name: &str) -> Option<PathBuf> {
    let var = name.to_ascii_uppercase();
    if let Ok(p) = std::env::var(&var) {
        return Some(PathBuf::from(p));
    }
    if let Ok(o) = Command::new("sh")
        .args(["-c", &format!("command -v {name}")])
        .output()
        && o.status.success()
    {
        return Some(PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    }
    let home = std::env::var("HOME").ok()?;
    let p = Path::new(&home).join("Logiciels/cpcec").join(name);
    p.exists().then_some(p)
}

/// Adresse (relative à `&C000`) de l'octet `xb` de la ligne `y`.
pub(crate) fn screen_addr(y: u32, xb: u32) -> usize {
    (y / 8 * 80 + (y % 8) * 0x800 + xb) as usize
}

/// Projet de test pour un mode.
pub(crate) fn test_project(mode_id: &str, size: Size) -> Result<Project, String> {
    let (_, mode) = find_mode("cpc", mode_id).ok_or("profil absent")?;
    let mut p = Project::new("verif-cpc", "cpc", mode_id, default_palette(mode), size, 0)
        .map_err(|e| e.to_string())?;
    let pens = default_palette(mode).entries.len() as u32;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let v = ((pt.x / 2 + pt.y * 3) as u32) % pens;
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if (pt.x + pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

pub(crate) fn classify(c: Rgba8) -> u32 {
    PALETTE
        .iter()
        .min_by_key(|p| p.rgb.distance2(c))
        .map_or(0, |p| p.code)
}

fn run_mode(dir: &Path, cpcec: &Path, mode_num: u8) -> Result<(bool, Vec<String>), String> {
    let (mode_id, size, cmode) = match mode_num {
        0 => ("sw-mode0", Size::new(16, 16), CpcMode::Mode0),
        1 => ("sw-mode1", Size::new(16, 16), CpcMode::Mode1),
        _ => ("sw-mode2", Size::new(32, 16), CpcMode::Mode2),
    };
    let (_, mode) = find_mode("cpc", mode_id).ok_or("profil absent")?;
    let project = test_project(mode_id, size)?;
    let files =
        run_export(&project, "cpc-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".cpcs"))
        .ok_or("pas de .cpcs")?
        .bytes;
    let ppb = cmode.pixels_per_byte();
    let wb = size.width / ppb;
    let frame_len = (wb * size.height * 2) as usize;
    let frame_data = data.get(..frame_len).ok_or("données incomplètes")?;
    let data_name = format!("sprite-mode{mode_num}.cpcs");
    std::fs::write(dir.join(&data_name), frame_data).map_err(|e| e.to_string())?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let inks: Vec<u8> = ctx
        .codes
        .iter()
        .map(|c| GATE_ARRAY_CODES.get(c.0 as usize).copied().unwrap_or(0x54))
        .collect();
    let sna = format!("verif-mode{mode_num}.sna");
    let asm = cpc_example_program(&CpcExample {
        data: &data_name,
        sna: &sna,
        mode: mode_num,
        inks: &inks,
        fill: FILL,
        width_bytes: wb as u8,
        height: size.height as u8,
        positions: &POSITIONS,
    });
    let asm_name = format!("verif-mode{mode_num}.asm");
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

    // Modèle de la mémoire écran après le programme.
    let mut mem = vec![FILL; 0x4000];
    for &(y0, xb0) in &POSITIONS {
        let mut i = 0;
        for row in 0..size.height {
            for c in 0..wb {
                let (m, d) = (frame_data[i], frame_data[i + 1]);
                i += 2;
                let a = screen_addr(y0 as u32 + row, xb0 as u32 + c);
                mem[a] = (mem[a] & m) | d;
            }
        }
    }
    let pen_colour = |pen: u32| ctx.codes.get(pen as usize).map_or(0, |c| c.0);
    let expected = |x: u32, y: u32| -> u32 {
        let byte = mem[screen_addr(y, x / ppb)];
        pen_colour(decode_byte(cmode, byte)[(x % ppb) as usize])
    };

    // Contrôle « dessin = données » à la position alignée.
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let (y0, xb0) = POSITIONS[0];
    let mut drawing = 0;
    for p in size.rect().points() {
        if frame.is_opaque(p, mode.transparency) {
            let want = pen_colour(frame.pixels.get(p).unwrap_or(0));
            if expected(xb0 as u32 * ppb + p.x as u32, y0 as u32 + p.y as u32) != want {
                drawing += 1;
            }
        }
    }

    // Exécution et capture.
    let cap = dir.join(format!("capture-cpcec-mode{mode_num}.png"));
    let mut cmd = Command::new(cpcec);
    cmd.args(["-O", "-S", "-+"]).arg(dir.join(&sna));
    if let Some(parent) = cpcec.parent() {
        cmd.current_dir(parent);
    }
    run_and_capture(&mut cmd, "cpcec", 5, &cap)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let pw = 1u32 << (2 - mode_num.min(2));
    let width_px = 640 / pw;
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..200u32 {
        for x in 0..width_px {
            let want = expected(x, y);
            let got = img
                .get(ORIGIN.0 + x * pw + pw / 2, ORIGIN.1 + y * 2)
                .map(classify);
            if got != Some(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "mode {mode_num} : sprite {}×{} masqué, positions (ligne, octet) {POSITIONS:?}",
            size.width, size.height
        ),
        format!("  contrôle dessin ↔ données exportées : {drawing} écart(s)"),
        format!("  écran cpcec ↔ attendu ({width_px}×200) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0 && drawing == 0, details))
}

/// Exécute la vérification CPC (modes 0, 1 et 2).
pub fn run() -> Result<Outcome, String> {
    let cpcec = find_cpcec("cpcec")
        .ok_or("cpcec introuvable (variable CPCEC ou ~/Logiciels/cpcec/cpcec)")?;
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    let dir = work_dir("cpc")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {}", cpcec.display())];
    for m in 0..3u8 {
        let (good, d) = run_mode(&dir, &cpcec, m)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "cpc",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_addresses() {
        assert_eq!(screen_addr(0, 0), 0);
        assert_eq!(screen_addr(1, 0), 0x800);
        assert_eq!(screen_addr(8, 0), 80);
        assert_eq!(screen_addr(199, 79), 24 * 80 + 7 * 0x800 + 79);
    }

    #[test]
    fn test_projects_are_compliant() {
        for (m, s) in [
            ("sw-mode0", Size::new(16, 16)),
            ("sw-mode1", Size::new(16, 16)),
            ("sw-mode2", Size::new(32, 16)),
        ] {
            let p = test_project(m, s).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}"
            );
        }
    }
}
