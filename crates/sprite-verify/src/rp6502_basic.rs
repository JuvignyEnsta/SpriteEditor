//! Vérification de l'export Microsoft BASIC du Picocomputer 6502
//! (`rp6502-basic`) dans **RP6502-EMU v0.44**, avec l'interpréteur officiel
//! `basic.rp6502` (picocomputer/msbasic v0.1, installé à côté de
//! l'émulateur ou variable `RP6502_BASIC`).
//!
//! Le programme exporté (sans exemple) est complété : son `END` devient un
//! saut vers des lignes qui déplacent le second sprite en (150, 100) par le
//! sous-programme *position*, montrent la frame 1 du premier par le
//! sous-programme *image*, puis écrivent `FIN`. Il est installé sur le
//! disque de l'émulateur (`--install`) et lancé par `RUN ":fichier.bas"`
//! depuis le BASIC ; un script attend `FIN` et capture le canevas, sans
//! fenêtre. La capture est comparée **pixel par pixel** au modèle (comme
//! `sprite-verify rp6502`). Le programme **avec** exemple est lancé aussi :
//! aucune erreur du BASIC, sprites affichés.

use crate::rp6502::{emulator, rgb, test_project, value};
use crate::{Outcome, work_dir};
use sprite_core::Point;
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::rp6502::example_positions;
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::rp6502::bits_per_pixel;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Cas : mode, tailles des deux sprites, DATA décimales.
type Case = (&'static str, [(u32, u32); 2], bool);

/// Modes vérifiés.
const CASES: [Case; 4] = [
    ("hw-m5-4bpp", [(16, 16), (16, 16)], false),
    ("hw-m5c-8bpp", [(12, 20), (24, 8)], false),
    ("hw-m4-16bpp", [(16, 16), (8, 8)], false),
    ("hw-m5-2bpp", [(16, 16), (16, 16)], true),
];

/// Interpréteur : variable `RP6502_BASIC`, sinon à côté de l'émulateur.
pub(crate) fn basic_rom(emu: &Path) -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("RP6502_BASIC") {
        return Ok(PathBuf::from(p));
    }
    let p = emu.with_file_name("basic.rp6502");
    p.exists()
        .then_some(p)
        .ok_or_else(|| "basic.rp6502 introuvable (variable RP6502_BASIC)".into())
}

/// Lance le BASIC, `RUN ":nom"`, attend `wait_for` et capture le canevas ;
/// rend la sortie de la console.
pub(crate) fn run_program(
    emu: &Path,
    basic: &Path,
    bas: &Path,
    png: &Path,
    wait_for: &str,
) -> Result<String, String> {
    let name = bas
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("nom de fichier")?;
    let script = bas.with_extension("script");
    std::fs::write(
        &script,
        format!(
            "wait console \"OK\" 600\ntype \"RUN \\\":{name}\\\"\\r\"\nwait console \"{wait_for}\" 60000\nrun 30\nshot \"{}\"\n",
            png.display()
        ),
    )
    .map_err(|e| e.to_string())?;
    let out = crate::headless(&mut Command::new("timeout"))
        .args(["-k", "5", "600"])
        .arg(emu)
        .arg(basic)
        .arg("--install")
        .arg(bas)
        .args(["--memfill", "00", "--phi2", "0", "--mute", "--script"])
        .arg(&script)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

fn run_case(
    dir: &Path,
    emu: &Path,
    basic: &Path,
    case: Case,
) -> Result<(bool, Vec<String>), String> {
    let (mode_id, sizes, decimal) = case;
    let bpp = bits_per_pixel(mode_id).ok_or("mode inconnu")?;
    let project = test_project(mode_id, sizes)?;
    let tag = format!(
        "{}{}",
        mode_id.trim_start_matches("hw-"),
        if decimal { "-dec" } else { "" }
    );
    let data = if decimal { "data=decimal" } else { "data=hex" };
    let options = ExportOptions::parse(vec!["exemple=non", data]).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, "rp6502-basic", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    let gosub = |what: &str| -> Result<u32, String> {
        text.lines()
            .find(|l| l.ends_with(&format!("-> {what}")))
            .and_then(|l| l.split("GOSUB ").nth(1))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .ok_or(format!("sous-programme {what} introuvable"))
    };
    let (pos, img) = (gosub("POSITION")?, gosub("IMAGE")?);
    let end_line = text
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some("END"))
        .ok_or("ligne END introuvable")?;
    let number = end_line.split_whitespace().next().unwrap_or("0");
    let last: u32 = text
        .lines()
        .last()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro")?;
    let n0 = last + 10;
    let mut prog = text.replacen(
        &format!("{end_line}\n"),
        &format!("{number} GOTO {n0}\n"),
        1,
    );
    for (i, l) in [
        format!("N=1:X=150:Y=100:GOSUB {pos}"),
        format!("N=0:F=1:GOSUB {img}"),
        "PRINT \"FIN\"".to_owned(),
        "END".to_owned(),
    ]
    .iter()
    .enumerate()
    {
        prog.push_str(&format!("{} {l}\n", n0 + 10 * i as u32));
    }
    let bas = dir.join(format!("{}.bas", tag.replace('-', "")));
    std::fs::write(&bas, prog.replace('\n', "\r\n")).map_err(|e| e.to_string())?;
    let png = dir.join(format!("{tag}.png"));
    let console = run_program(emu, basic, &bas, &png, "FIN")?;
    let errors: Vec<&str> = console
        .lines()
        .filter(|l| l.contains("ERROR") || l.contains("ERREUR") || l.contains("timed out"))
        .collect();
    let mut details = vec![format!(
        "{mode_id} : sprites {}×{} et {}×{} ; DATA {} ; position {pos}, image {img}",
        sizes[0].0,
        sizes[0].1,
        sizes[1].0,
        sizes[1].1,
        if decimal {
            "décimales"
        } else {
            "hexadécimales"
        }
    )];
    if !errors.is_empty() || !png.exists() {
        details.push(format!("  programme interrompu : {errors:?}"));
        return Ok((false, details));
    }
    // Modèle : sprite 0 à sa place, frame 1 ; sprite 1 en (150, 100), frame 0.
    let palettes: Vec<Vec<u32>> = project
        .palettes
        .iter()
        .map(|p| p.entries.iter().map(|c| c.0).collect())
        .collect();
    let mut positions = example_positions(&sizes, (320, 240));
    positions[1] = (150, 100);
    let frames = [1u32, 0];
    let mut model = vec![(0u8, 0u8, 0u8); 320 * 240];
    for (k, (&(w, h), &(x0, y0))) in sizes.iter().zip(&positions).enumerate() {
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = (i32::from(x0) + x as i32, i32::from(y0) + y as i32);
                if let Some(v) = value(k as u32, frames[k], Point::new(x as i32, y as i32), bpp) {
                    let code = if bpp == 16 {
                        v
                    } else {
                        palettes[k.min(palettes.len() - 1)][v as usize]
                    };
                    model[sy as usize * 320 + sx as usize] = rgb(code);
                }
            }
        }
    }
    let img_png =
        decode_png(&std::fs::read(&png).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut bad = 0;
    let mut first = None;
    for y in 0..240u32 {
        for x in 0..320u32 {
            let got = img_png.get(x, y).map(|c| (c.r, c.g, c.b));
            let want = model[(y * 320 + x) as usize];
            if got != Some(want) {
                bad += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    details.push(format!(
        "  après chargement, GOSUB position (sprite 1 en 150, 100) et image (frame 1 du sprite 0) : {bad} pixel(s) différent(s) sur 320×240{}",
        first
            .map(|v| format!(", premier (x, y, attendu, capturé) : {v:?}"))
            .unwrap_or_default()
    ));
    Ok((bad == 0, details))
}

/// Programme avec exemple : il tourne sans erreur et affiche les sprites.
fn run_example(dir: &Path, emu: &Path, basic: &Path) -> Result<(bool, Vec<String>), String> {
    let project = test_project("hw-m5-4bpp", [(16, 16), (16, 16)])?;
    let files = run_export_with(
        &project,
        "rp6502-basic",
        &ExportScope::Project,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    // Témoin : la boucle de l'exemple écrit « BOUCLE » à son premier tour.
    let first = text
        .lines()
        .find(|l| l.contains("F=Q-K(N)"))
        .and_then(|l| l.split_whitespace().next())
        .ok_or("exemple introuvable")?
        .to_owned();
    let prog = text.replacen(
        &format!("\n{first} "),
        &format!("\n{first} IF Q=1 THEN PRINT \"BOUCLE\"\n{first}5 "),
        1,
    );
    // Numéro intermédiaire : la ligne d'origine devient « first5 ».
    let prog = renumber_insert(&prog, &first);
    let bas = dir.join("exemple.bas");
    std::fs::write(&bas, prog.replace('\n', "\r\n")).map_err(|e| e.to_string())?;
    let png = dir.join("exemple.png");
    let console = run_program(emu, basic, &bas, &png, "BOUCLE")?;
    let errors: Vec<&str> = console
        .lines()
        .filter(|l| l.contains("ERROR") || l.contains("ERREUR") || l.contains("timed out"))
        .collect();
    let lit = decode_png(&std::fs::read(&png).map_err(|e| format!("capture absente ({e})"))?)
        .map_err(|e| e.to_string())?
        .pixels
        .iter()
        .filter(|c| (c.r, c.g, c.b) != (0, 0, 0))
        .count();
    let ok = errors.is_empty() && lit > 0;
    Ok((
        ok,
        vec![format!(
            "exemple (hw-m5-4bpp) : boucle atteinte, erreurs {errors:?}, {lit} pixel(s) allumé(s)"
        )],
    ))
}

/// Réécrit la ligne `first5` en un numéro libre entre `first` et la ligne
/// suivante (pas de 10 : `first + 5`) ; le `GOTO first` de la boucle passe
/// donc par le témoin à chaque tour.
fn renumber_insert(prog: &str, first: &str) -> String {
    let n: u32 = first.parse().unwrap_or(0);
    prog.replacen(&format!("\n{first}5 "), &format!("\n{} ", n + 5), 1)
}

/// Exécute la vérification de `rp6502-basic`.
pub fn run() -> Result<Outcome, String> {
    let emu = emulator()?;
    let basic = basic_rom(&emu)?;
    let dir = work_dir("rp6502-basic")?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : {} ; BASIC : {}",
        emu.display(),
        basic.display()
    )];
    for case in CASES {
        let (good, d) = run_case(&dir, &emu, &basic, case)?;
        ok &= good;
        details.extend(d);
    }
    let (good, d) = run_example(&dir, &emu, &basic)?;
    ok &= good;
    details.extend(d);
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "rp6502-basic",
        ok,
        details,
    })
}
