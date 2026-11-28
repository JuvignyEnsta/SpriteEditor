//! Vérification Sinclair QL : `ql-linear` + routine 68008 `ql_draw_masked`
//! dans l'émulateur **sQLux** (ROM Minerva fournie avec l'émulateur), MODE 4
//! et MODE 8.
//!
//! Le programme d'exemple ([`ql_example`], code relogeable assemblé par
//! `vasmm68k_mot -m68008 -Fbin`) est placé dans un répertoire monté comme
//! `MDV1` (`qdos-like`) ; sQLux le charge par la commande de démarrage
//! `MODE n : a=RESPR(…) : LBYTES mdv1_verif_bin,a : CALL a`. Le programme
//! masque les interruptions, remplit l'écran d'un mot de fond (sans bit de
//! clignotement en MODE 8), affiche le sprite en trois positions et boucle.
//! sQLux tourne dans l'affichage Xephyr isolé, fenêtre de 512×256 à l'échelle
//! 1:1 (`-w 1x`, `--fixaspect 0`, `--filter 0`) ; chaque point de la capture
//! est comparé **exactement** au modèle de l'écran (couleurs à composantes
//! pures de sQLux ; un point du MODE 8 couvre 2 colonnes).

use crate::capture::{capture_window, close_windows, on_display};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{QlExample, ql_example};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::ql::decode_screen;
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::ql::{PALETTE, mc_stat, pixels_per_word};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread::sleep;
use std::time::Duration;

/// Modes vérifiés.
const MODES: [&str; 2] = ["sw-mode4", "sw-mode8"];
/// Positions de test (ligne, colonne de mot) : le sprite fait 4 mots.
const POSITIONS: [(u16, u16); 3] = [(20, 3), (101, 37), (230, 60)];

/// Mot de fond : motif de couleurs ; en MODE 8, aucun bit de clignotement
/// (bits 6, 4, 2, 0 de l'octet pair à 0).
fn fill(mode8: bool) -> u16 {
    if mode8 { 0xA8D2 } else { 0x5A3C }
}

/// sQLux : variable `SQLUX`, `PATH`, puis
/// `~/Emulations/sqlux-x86_64-ubuntu-/sqlux`.
pub(crate) fn find_sqlux() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("SQLUX") {
        return Some(PathBuf::from(p));
    }
    if crate::has("sqlux") {
        return Some(PathBuf::from("sqlux"));
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Emulations/sqlux-x86_64-ubuntu-/sqlux");
    p.exists().then_some(p)
}

/// Projet de test : toutes les couleurs du mode, points transparents.
pub(crate) fn test_project(mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode("sinclair-ql", mode_id).ok_or("profil absent")?;
    let per = pixels_per_word(mode_id).ok_or("mode inconnu")?;
    let size = Size::new(4 * per, 16);
    let pal = default_palette(mode);
    let n = pal.entries.len() as u32;
    let mut p = Project::new("verif-ql", "sinclair-ql", mode_id, pal, size, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x * 3 + pt.y * 5) as u32) % n),
            Transparency::Mask,
        );
        if (pt.x + 2 * pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

fn run_mode(
    dir: &Path,
    sqlux: &Path,
    vasm: &str,
    mode_id: &str,
) -> Result<(bool, Vec<String>), String> {
    let per = pixels_per_word(mode_id).ok_or("mode inconnu")?;
    let mode8 = per == 4;
    let project = test_project(mode_id)?;
    let size = project.sheets[0].sprites[0].size;
    let words = size.width / per;
    let files =
        run_export(&project, "ql-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".qls"))
        .ok_or("pas de .qls")?
        .bytes;
    let tag = mode_id.trim_start_matches("sw-");
    let mdv = std::path::absolute(dir.join(format!("mdv1-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&mdv).map_err(|e| e.to_string())?;
    let data_name = format!("{tag}.qls");
    std::fs::write(dir.join(&data_name), data).map_err(|e| e.to_string())?;
    let example = QlExample {
        data: &data_name,
        mc_stat: mc_stat(mode_id).ok_or("mode")?,
        fill: fill(mode8),
        words: words as u16,
        height: size.height as u16,
        positions: &POSITIONS,
    };
    let frame_len = example.frame_len() as usize;
    std::fs::write(dir.join(format!("verif-{tag}.s")), ql_example(&example))
        .map_err(|e| e.to_string())?;
    let out = std::process::Command::new(vasm)
        .args(["-quiet", "-m68008", "-Fbin", "-o"])
        .arg(mdv.join("verif_bin"))
        .arg(format!("verif-{tag}.s"))
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }

    // Modèle de l'écran (32 Ko en $20000).
    let f = fill(mode8);
    let mut mem: Vec<u8> = (0..32768)
        .map(|i| if i % 2 == 0 { (f >> 8) as u8 } else { f as u8 })
        .collect();
    let frame = data.get(..frame_len).ok_or("données incomplètes")?;
    for &(y0, col0) in &POSITIONS {
        for (i, w) in frame.chunks_exact(4).enumerate() {
            let (row, c) = (i as u32 / words, i as u32 % words);
            let a = ((u32::from(y0) + row) * 128 + (u32::from(col0) + c) * 2) as usize;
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
    let boot = format!(
        "MODE {}:a=RESPR({}):LBYTES mdv1_verif_bin,a:CALL a",
        if mode8 { 8 } else { 4 },
        1024 + frame_len
    );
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
        .args(["--boot_cmd", &boot])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(6));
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
    let mut details = vec![
        format!(
            "{mode_id} : sprite {}×{} masqué ({} couleurs), positions (ligne, mot) {POSITIONS:?}, fond ${:04X}",
            size.width,
            size.height,
            if mode8 { 8 } else { 4 },
            f
        ),
        format!("  écran sQLux ↔ attendu ({width}×256) : {mismatches} point(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification du Sinclair QL (MODE 4 et MODE 8).
pub fn run() -> Result<Outcome, String> {
    let sqlux = find_sqlux().ok_or("sQLux introuvable (variable SQLUX)")?;
    let vasm = crate::amiga::find_vasm().ok_or("vasmm68k_mot introuvable (variable VASM)")?;
    for tool in ["xkill", "xwininfo", "import"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("ql")?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : {} (ROM Minerva 1.98)",
        sqlux.display()
    )];
    for mode_id in MODES {
        let (good, d) = run_mode(&dir, &sqlux, &vasm, mode_id)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "ql",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_projects_are_compliant() {
        for m in super::MODES {
            let p = super::test_project(m).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{m} : {r:?}");
        }
    }
}
