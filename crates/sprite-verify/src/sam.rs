//! Vérification SAM Coupé : `sam-linear` (masqué) + CLUT + routine Z80
//! `sam_draw_masked` dans l'émulateur **SimCoupe**.
//!
//! Le programme d'exemple ([`sam_example_sbt`], fichier `.sbt` chargé en
//! `&8000` et lancé par SimCoupe) écrit la CLUT, remplit l'écran MODE 4
//! (page 4) d'un octet de fond, affiche le sprite en deux positions puis
//! s'arrête (`DI : HALT`). SimCoupe est lancé avec un `HOME` jetable (la
//! configuration de l'utilisateur n'est jamais touchée) ; la touche F7
//! (`SaveSSX`) écrit l'**écran brut** (`simcNNNN.ssx` : 24 576 octets de
//! mémoire écran MODE 4 suivis des 16 valeurs de CLUT), comparé **octet par
//! octet** au modèle attendu. Aucune capture de fenêtre n'est nécessaire.

use crate::capture::send_keys;
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::sam_example_sbt;
use sprite_formats::export::{ExportScope, run_export};
use sprite_hardware::model::default_palette;
use sprite_hardware::{ColorContext, find_mode};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// Positions de test (ligne, colonne d'octet) : un coin, une position au
/// milieu et une près du bord droit.
const POSITIONS: [(u8, u8); 3] = [(0, 0), (77, 45), (170, 119)];
/// Octet de fond (pixels CLUT 3 et 12).
const FILL: u8 = 0x3C;
/// Taille du sprite.
const SIZE: Size = Size::new(16, 16);

/// Projet de test : motif utilisant les 16 entrées, avec des pixels
/// transparents.
fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("sam-coupe", "sw-mode4").ok_or("profil absent")?;
    let mut p = Project::new(
        "verif-sam",
        "sam-coupe",
        "sw-mode4",
        default_palette(mode),
        SIZE,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in SIZE.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x + pt.y * 5) % 16) as u32),
            Transparency::Mask,
        );
        if (pt.x * 3 + pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Écran attendu après le programme (24 576 octets).
fn expected_screen(data: &[u8], wb: usize, h: usize) -> Vec<u8> {
    let mut mem = vec![FILL; 24576];
    for &(y0, xb0) in &POSITIONS {
        let mut i = 0;
        for row in 0..h {
            for c in 0..wb {
                let (m, d) = (data[i], data[i + 1]);
                i += 2;
                let a = (y0 as usize + row) * 128 + xb0 as usize + c;
                mem[a] = (mem[a] & m) | d;
            }
        }
    }
    mem
}

/// Exécute la vérification SAM Coupé.
pub fn run() -> Result<Outcome, String> {
    for tool in ["simcoupe", "sjasmplus", "python3"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("sam")?;
    let project = test_project()?;
    let (_, mode) = find_mode("sam-coupe", "sw-mode4").ok_or("profil absent")?;
    let files =
        run_export(&project, "sam-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".sam4"))
        .ok_or("pas de .sam4")?
        .bytes;
    let clut = &files
        .iter()
        .find(|f| f.name.ends_with(".clut"))
        .ok_or("pas de .clut")?
        .bytes;
    let wb = (SIZE.width / 2) as usize;
    let h = SIZE.height as usize;
    std::fs::write(dir.join("sprite.sam4"), data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.clut"), clut).map_err(|e| e.to_string())?;
    let asm = sam_example_sbt(
        "sprite.sam4",
        "sprite.clut",
        "verif.sbt",
        FILL,
        wb as u8,
        h as u8,
        &POSITIONS,
    );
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

    // Contrôle « dessin = données » : l'écran attendu, décodé avec la CLUT,
    // redonne les couleurs du sprite à la première position.
    let screen = expected_screen(data, wb, h);
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let mut drawing = 0;
    for p in SIZE.rect().points() {
        let byte = screen[p.y as usize * 128 + p.x as usize / 2];
        let pen = if p.x % 2 == 0 { byte >> 4 } else { byte & 15 };
        let want = if frame.is_opaque(p, mode.transparency) {
            frame.pixels.get(p).unwrap_or(0) as u8
        } else if p.x % 2 == 0 {
            FILL >> 4
        } else {
            FILL & 15
        };
        let code_ok =
            ctx.codes.get(pen as usize).map(|c| c.0) == ctx.codes.get(want as usize).map(|c| c.0);
        if pen != want || !code_ok {
            drawing += 1;
        }
    }

    // SimCoupe avec un HOME jetable.
    let home = dir.join("home");
    let outdir = dir.join("out");
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&outdir).map_err(|e| e.to_string())?;
    let sbt = dir
        .join("verif.sbt")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let mut child = crate::capture::on_display("simcoupe")?
        .env("HOME", &home)
        .args([
            "-firstrun",
            "0",
            "-visiblearea",
            "0",
            "-smooth",
            "0",
            "-outpath",
        ])
        .arg(&outdir)
        .args(["-fkeys", "F7=SaveSSX,F10=ExitApp"])
        .arg(&sbt)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(9));
    let keys = send_keys(&dir, &["F7"]);
    sleep(Duration::from_secs(2));
    // Fermeture : F10, puis arrêt forcé si nécessaire.
    let _ = send_keys(&dir, &["F10"]);
    sleep(Duration::from_secs(1));
    let _ = child.kill();
    let _ = child.wait();
    keys?;
    // SimCoupe numérote toutes ses captures (simc0000.png, simc0001.ssx…).
    let ssx_path = std::fs::read_dir(&outdir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "ssx"))
        .ok_or("capture SSX absente : la fenêtre de SimCoupe avait-elle le focus ?")?;
    let ssx = std::fs::read(&ssx_path).map_err(|e| {
        format!("capture SSX absente ({e}) : la fenêtre de SimCoupe avait-elle le focus ?")
    })?;
    let mut want = screen.clone();
    want.extend_from_slice(clut);
    let diff =
        ssx.iter().zip(&want).filter(|(a, b)| a != b).count() + ssx.len().abs_diff(want.len());
    let first = ssx.iter().zip(&want).position(|(a, b)| a != b);
    let mut details = vec![
        format!("émulateur : SimCoupe (HOME jetable {})", home.display()),
        format!(
            "sprite {}×{} masqué, MODE 4, positions (ligne, octet) {POSITIONS:?}, fond &{FILL:02X}",
            SIZE.width, SIZE.height
        ),
        format!("  contrôle dessin ↔ données exportées : {drawing} écart(s)"),
        format!(
            "  écran SSX ({} octets) ↔ attendu ({} octets = écran + CLUT) : {diff} octet(s) différent(s)",
            ssx.len(),
            want.len()
        ),
    ];
    if let Some(i) = first {
        details.push(format!(
            "  premier écart à l'octet {i} : attendu {:02X}, lu {:02X}",
            want[i], ssx[i]
        ));
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "sam",
        ok: diff == 0 && drawing == 0,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_is_compliant() {
        let p = test_project().unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
    }

    #[test]
    fn positions_fit_on_screen() {
        for (y, xb) in POSITIONS {
            assert!(y as u32 + SIZE.height <= 192 && xb as u32 + SIZE.width / 2 <= 128);
        }
    }
}
