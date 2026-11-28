//! Vérification des exports SuperBASIC du Sinclair QL (`ql-basic`, famille
//! A, et `ql-basic-ext`, famille B) dans **sQLux** (ROM Minerva 1.98).
//!
//! Le programme exporté (sans exemple) est complété de lignes qui
//! remplissent d'un mot de fond (`POKE_W`) un rectangle autour de chacune
//! des deux positions, affichent la frame 0 puis la frame 1
//! (`CALL a+4,…` ou `SPRITE …`), appellent la routine hors de l'écran,
//! hors table (sprite 5, frame 7) et avec des coordonnées négatives (zones
//! témoins remplies là où elle dessinerait) et bouclent
//! (`REPeat`). Le programme est placé dans le répertoire monté comme
//! `MDV1` et lancé par `LRUN mdv1_verif_bas`. La fenêtre de sQLux (512×256,
//! échelle 1:1) est comparée **exactement**, dans les rectangles, au modèle
//! `(fond AND masque) OR données` décodé comme l'écran du mode.

use crate::capture::{capture_window, close_windows, on_display};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::ql::{decode_screen, encode_frame};
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::ql::{PALETTE, pixels_per_word};
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::Stdio;
use std::thread::sleep;
use std::time::Duration;

/// Positions (ligne, colonne de mot) des frames 0 et 1.
const POSITIONS: [(u32, u32); 2] = [(20, 3), (101, 37)];
/// Zone du test des tampons de fond (ligne, colonne de mot) et écart
/// vertical entre ses deux affichages conservés.
const BG: (u32, u32) = (150, 45);
const BG_SPAN: u32 = 20;

/// Mot de fond (en MODE 8, sans bit de clignotement ; inférieur à 32 768
/// pour `POKE_W`).
fn fill(mode8: bool) -> u16 {
    if mode8 { 0x28D2 } else { 0x5A3C }
}

/// Un cas : exporteur et mode.
fn run_case(
    dir: &Path,
    sqlux: &Path,
    id: &str,
    mode_id: &str,
    decimal: bool,
) -> Result<(bool, Vec<String>), String> {
    let per = pixels_per_word(mode_id).ok_or("mode inconnu")?;
    let mode8 = per == 4;
    let tag = format!(
        "{}-{}",
        if id == "ql-basic" { "a" } else { "b" },
        mode_id.trim_start_matches("sw-")
    );
    let (_, mode) = find_mode("sinclair-ql", mode_id).ok_or("profil absent")?;
    let mut project = crate::ql::test_project(mode_id)?;
    let size = project.sheets[0].sprites[0].size;
    let words = size.width / per;
    let mut f1 = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?
        .clone();
    for pt in size.rect().points() {
        if (pt.x + pt.y) % 3 == 0 {
            f1.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    project.sheets[0].sprites[0].animations[0].frames.push(f1);
    let mut opts = vec!["exemple=non"];
    if decimal {
        opts.push("data=decimal");
    }
    let options = ExportOptions::parse(opts).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, id, &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(
        &files
            .iter()
            .find(|f| f.name.ends_with("_bas"))
            .ok_or("pas de _bas")?
            .bytes,
    )
    .into_owned();
    let last: u32 = text
        .lines()
        .last()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro de ligne")?;
    let h = size.height;
    // Rectangles (lignes, colonnes de mot) : positions, puis témoins des
    // deux appels hors écran (colonne 62 en ligne 60, ligne 250).
    let mut rects: Vec<(u32, u32, u32, u32)> = POSITIONS
        .iter()
        .map(|&(y, c)| (y - 2, y + h + 1, c - 1, c + words))
        .collect();
    rects.push((58, 60 + h + 1, 56, 63));
    rects.push((58, 60 + h + 1, 0, 3));
    rects.push((246, 255, 0, words + 3));
    // Témoin des appels hors table (sprite 5, frame 7) en ligne 180,
    // colonne de mot 20.
    rects.push((178, 180 + h + 1, 19, 20 + words));
    // Zone du test des tampons de fond.
    rects.push((BG.0 - 2, BG.0 + BG_SPAN + h + 1, BG.1 - 1, BG.1 + words));
    let fw = fill(mode8);
    let mut extra = Vec::new();
    let mut line = last + 10;
    let mut push = |extra: &mut Vec<String>, t: String| {
        extra.push(format!("{line} {t}"));
        line += 10;
    };
    for &(r0, r1, k0, k1) in &rects {
        push(&mut extra, format!("FOR y={r0} TO {r1}"));
        push(&mut extra, format!("  FOR x={k0} TO {k1}"));
        push(&mut extra, format!("    POKE_W 131072+128*y+2*x,{fw}"));
        push(&mut extra, "  END FOR x".into());
        push(&mut extra, "END FOR y".into());
    }
    let show = |x: u32, y: u32, f: u32| {
        if id == "ql-basic" {
            format!("CALL a+4,0,{x},{y},{f}")
        } else {
            format!("SPRITE 0,{x},{y},{f}")
        }
    };
    for (f, &(y, c)) in POSITIONS.iter().enumerate() {
        push(&mut extra, show(c * per, y, f as u32));
    }
    push(&mut extra, show((64 - words + 2) * per, 60, 0));
    push(&mut extra, show(0, 250, 0));
    // Hors table et coordonnées négatives : rien ne doit être dessiné (et
    // le programme doit continuer sans erreur).
    let (xs, ys) = (20 * per, 180);
    for call in [
        if id == "ql-basic" {
            format!("CALL a+4,5,{xs},{ys},0")
        } else {
            format!("SPRITE 5,{xs},{ys},0")
        },
        show(xs, ys, 7),
    ] {
        push(&mut extra, call);
    }
    push(
        &mut extra,
        if id == "ql-basic" {
            format!("CALL a+4,0,-8,{ys},0:CALL a+4,0,{xs},-5,0")
        } else {
            format!("SPRITE 0,-8,{ys},0:SPRITE 0,{xs},-5,0")
        },
    );
    // Fond : frame 0 en BG, frame 1 sauvée par-dessus (4 lignes plus bas)
    // puis restaurée deux fois, frame 1 sauvée BG_SPAN plus bas.
    let (by, bx) = (BG.0, BG.1 * per);
    let save = |x: u32, y: u32, f: u32| {
        if id == "ql-basic" {
            format!("CALL a+8,0,0,{x},{y},{f}")
        } else {
            format!("SPRITE 0,0,{x},{y},{f}")
        }
    };
    let restore = if id == "ql-basic" {
        "CALL a+12,0"
    } else {
        "EFFACE 0"
    };
    push(&mut extra, show(bx, by, 0));
    push(&mut extra, save(bx, by + 4, 1));
    push(&mut extra, restore.to_owned());
    push(&mut extra, restore.to_owned());
    push(&mut extra, save(bx, by + BG_SPAN, 1));
    push(&mut extra, "REPeat attente:END REPeat attente".into());
    let program = format!("{text}{}\n", extra.join("\n"));
    let mdv = std::path::absolute(dir.join(format!("mdv1-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&mdv).map_err(|e| e.to_string())?;
    std::fs::write(mdv.join("verif_bas"), &program).map_err(|e| e.to_string())?;

    // Modèle de l'écran (32 Ko) dans les rectangles.
    let codes = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]).codes;
    let frames: Vec<Vec<u8>> = project.sheets[0].sprites[0].animations[0]
        .frames
        .iter()
        .map(|f| encode_frame(f, mode8, &codes, mode.transparency))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let mut mem = vec![0u8; 32768];
    let mut inside = vec![false; 256 * 64];
    for &(r0, r1, k0, k1) in &rects {
        for y in r0..=r1 {
            for c in k0..=k1 {
                let a = (y * 128 + 2 * c) as usize;
                mem[a..a + 2].copy_from_slice(&fw.to_be_bytes());
                inside[(y * 64 + c) as usize] = true;
            }
        }
    }
    let placed = [
        (POSITIONS[0].0, POSITIONS[0].1, 0usize),
        (POSITIONS[1].0, POSITIONS[1].1, 1),
        (BG.0, BG.1, 0),
        (BG.0 + BG_SPAN, BG.1, 1),
    ];
    for &(y0, c0, f) in &placed {
        for (i, w) in frames[f].chunks_exact(4).enumerate() {
            let (row, c) = (i as u32 / words, i as u32 % words);
            let a = ((y0 + row) * 128 + (c0 + c) * 2) as usize;
            mem[a] = (mem[a] & w[0]) | w[2];
            mem[a + 1] = (mem[a + 1] & w[1]) | w[3];
        }
    }
    let screen = decode_screen(&mem, mode8);
    let width: u32 = if mode8 { 256 } else { 512 };

    // sQLux dans l'affichage isolé.
    let roms = sqlux
        .parent()
        .map(|d| d.join("roms"))
        .filter(|d| d.exists())
        .ok_or("répertoire roms de sQLux introuvable")?;
    close_windows("sqlux");
    let mut child = on_display(sqlux)?
        .current_dir(dir)
        .arg("--romdir")
        .arg(&roms)
        .args([
            "--sysrom",
            "Minerva_1.98a1.bin",
            "-w",
            "1x",
            "--fixaspect",
            "0",
            "--filter",
            "0",
            "--skip_boot",
            "1",
            "--sound",
            "0",
            "--fast_startup",
            "1",
            "--device",
        ])
        .arg(format!("MDV1,{}/,qdos-like", mdv.display()))
        .args(["--boot_cmd", "LRUN mdv1_verif_bas"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(20));
    let cap = dir.join(format!("capture-sqlux-{tag}.png"));
    let captured = capture_window("sqlux", &cap);
    close_windows("sqlux");
    // sQLux se termine avec sa fenêtre ; erreur ignorée s'il l'est déjà.
    let _ = child.kill();
    let _ = child.wait();
    captured?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (512, 256) {
        return Err(format!(
            "fenêtre sQLux de {}×{} (512×256 attendu)",
            img.size.width, img.size.height
        ));
    }
    let pw = 512 / width;
    let (mut mismatches, mut first) = (0, None);
    for y in 0..256u32 {
        for x in 0..width {
            if !inside[(y * 64 + x / per) as usize] {
                continue;
            }
            let want = PALETTE[screen[(y * width + x) as usize] as usize].rgb;
            let bad = (0..pw).any(|k| {
                img.get(x * pw + k, y).map(|c| (c.r, c.g, c.b)) != Some((want.r, want.g, want.b))
            });
            if bad {
                mismatches += 1;
                first.get_or_insert((x, y, want, img.get(x * pw, y)));
            }
        }
    }
    let mut details = vec![format!(
        "{id} {mode_id}{} : frames 0 et 1 en (ligne, mot) {POSITIONS:?}, fond ${fw:04X}, appels hors écran, hors table et négatifs, fond sauvé puis restauré en {BG:?} ; écran ↔ modèle (rectangles) : {mismatches} point(s) différent(s)",
        if decimal { " (DATA décimales)" } else { "" }
    )];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification des exports SuperBASIC du QL.
pub fn run() -> Result<Outcome, String> {
    let sqlux = crate::ql::find_sqlux().ok_or("sQLux introuvable (variable SQLUX)")?;
    for tool in ["xkill", "xwininfo", "import"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("ql-basic")?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : {} (ROM Minerva 1.98)",
        sqlux.display()
    )];
    let cases = [
        ("ql-basic", "sw-mode4", false),
        ("ql-basic", "sw-mode8", false),
        ("ql-basic-ext", "sw-mode4", false),
        ("ql-basic-ext", "sw-mode8", true),
    ];
    for (id, mode_id, decimal) in cases {
        match run_case(&dir, &sqlux, id, mode_id, decimal) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{id} {mode_id} : erreur : {e}"));
            }
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "ql-basic",
        ok,
        details,
    })
}
