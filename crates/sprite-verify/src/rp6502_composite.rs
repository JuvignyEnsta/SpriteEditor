//! Vérification des **méta-sprites du Picocomputer 6502** (tranche 7,
//! ADR-060) dans **RP6502-EMU v0.44**, sans fenêtre (`--screenshot`, voir
//! [`crate::rp6502`]).
//!
//! Un méta-sprite est découpé en tuiles de 64×64 au plus (réduites au bord
//! droit et au bord bas de l'image), chacune une entrée du tableau des
//! sprites du **mode 5 personnalisé**.
//!
//! - **ROM** (`rp6502-asm`, ROM `exemple.rp6502` écrite par l'éditeur) :
//!   pour chaque profondeur (1, 2, 4, 8 bits), un projet de deux objets —
//!   un méta-sprite dont une tuile vide est omise, avec des tuiles de bord
//!   réduites, et un second objet —, deux frames ; captures après 100 images
//!   (frame 0) et 400 images (frame 1), comparées pixel par pixel au modèle
//!   (canevas noir 320×240, objets aux positions du programme d'exemple,
//!   couleurs RGB555 étendues par réplication des bits).
//! - **BASIC** (`rp6502-basic` **avec** son exemple, interpréteur officiel
//!   `basic.rp6502`) : le premier tour de la boucle de l'exemple affiche la
//!   frame 0 et déplace **toutes** les tuiles du premier objet de 2 pixels
//!   (décalages `U()`, `O()`) ; un témoin `FIN` ajouté à la fin de la ligne
//!   de déplacement arrête le programme, puis le canevas est comparé au
//!   modèle.
//!
//! Le budget de cycles par ligne du VGA (documenté pour le RP6502-FPGA
//! seulement ; l'émulateur affiche tout) n'est pas vérifiable ici et reste
//! non modélisé.

use crate::rp6502::{emulator, rgb};
use crate::rp6502_basic::{basic_rom, run_program};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Palette, Point, Project, Size, Sprite, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with, write_outputs};
use sprite_formats::native::rp6502::example_positions;
use sprite_formats::png_io::decode_png;
use sprite_hardware::compose::tile_grid;
use sprite_hardware::find_mode;
use sprite_hardware::profiles::rp6502::bits_per_pixel;
use std::path::Path;
use std::process::{Command, Stdio};

/// Cas : mode, tailles des deux objets, tuiles omises du premier.
type Case = (&'static str, [(u32, u32); 2], &'static [(u8, u8)]);

/// Cas de la ROM.
const CASES: [Case; 4] = [
    ("hw-composite-4bpp", [(100, 72), (16, 16)], &[(1, 1)]),
    ("hw-composite-8bpp", [(128, 64), (24, 12)], &[]),
    ("hw-composite-2bpp", [(68, 68), (64, 64)], &[(0, 1)]),
    ("hw-composite-1bpp", [(192, 44), (8, 8)], &[(1, 0)]),
];

/// Cas du programme BASIC.
const BASIC_CASE: Case = ("hw-composite-4bpp", [(100, 72), (16, 16)], &[(1, 1)]);

/// Images de capture et frame attendue.
const SHOTS: [(u32, u32); 2] = [(100, 0), (400, 1)];

/// Code RGB555 jamais noir.
fn colour(seed: u32) -> u32 {
    let r = seed * 7 % 31 + 1;
    let g = seed * 13 % 31 + 1;
    let b = seed * 3 % 31 + 1;
    r << 10 | g << 5 | b
}

/// Index du point `p` (coordonnées de l'image composée) de la frame `f` de
/// l'objet `k` ; 0 = transparent. `x / 64` rend chaque tuile différente.
fn value(k: u32, f: u32, p: Point, bpp: u32) -> u32 {
    let (x, y) = (p.x as u32, p.y as u32);
    (x * 3 + y * 5 + f * 2 + k + x / 64) % (1 << bpp)
}

/// Case 64×64 du point `p`.
fn cell(p: Point) -> (u8, u8) {
    ((p.x / 64) as u8, (p.y / 64) as u8)
}

/// Projet de test : deux objets (palettes distinctes), deux frames (une
/// étape toutes les 240 images), grille complète du premier moins
/// `omitted` (pixels nuls dans ces cases).
fn test_project(case: Case) -> Result<Project, String> {
    let (mode_id, sizes, omitted) = case;
    let (_, mode) = find_mode("rp6502", mode_id).ok_or("profil absent")?;
    let rule = mode.composition.ok_or("mode sans composition")?;
    let bpp = bits_per_pixel(mode_id).ok_or("mode inconnu")?;
    let pal = |base: u32| {
        Palette::new(
            format!("palette {base}"),
            (0..1u32 << bpp)
                .map(|i| HwColor(colour(i * 5 + base)))
                .collect(),
        )
    };
    let size0 = Size::new(sizes[0].0, sizes[0].1);
    let mut p = Project::new("verif-rp6502-meta", "rp6502", mode_id, pal(1), size0, 0)
        .map_err(|e| e.to_string())?;
    p.palettes.push(pal(40));
    let mut b =
        Sprite::new("b", Size::new(sizes[1].0, sizes[1].1), 0).map_err(|e| e.to_string())?;
    b.id = p.next_sprite_id();
    b.palette = 1;
    p.sheets[0].sprites.push(b);
    for (k, s) in p.sheets[0].sprites.iter_mut().enumerate() {
        let mut stack = tile_grid(rule, s.size);
        if k == 0 {
            stack
                .layers
                .retain(|l| l.kind.tile().is_none_or(|t| !omitted.contains(&t)));
        }
        s.layers = Some(stack);
        let anim = &mut s.animations[0];
        anim.fps = 0.25;
        let mut second = anim.frames[0].clone();
        for (f, frame) in [&mut anim.frames[0], &mut second].into_iter().enumerate() {
            for pt in frame.size().rect().points() {
                let v = value(k as u32, f as u32, pt, bpp);
                if k == 0 && omitted.contains(&cell(pt)) || v == 0 {
                    continue;
                }
                frame.paint(pt, Ink::Color(v), Transparency::Index(0));
            }
        }
        anim.frames.push(second);
    }
    Ok(p)
}

/// Modèle du canevas : objets `k` en `positions[k]`, frame `f`.
fn model(
    project: &Project,
    case: Case,
    positions: &[(i16, i16)],
    f: u32,
) -> Result<Vec<(u8, u8, u8)>, String> {
    let (mode_id, sizes, omitted) = case;
    let bpp = bits_per_pixel(mode_id).ok_or("mode inconnu")?;
    let mut m = vec![(0u8, 0u8, 0u8); 320 * 240];
    for (k, (&(w, h), &(x0, y0))) in sizes.iter().zip(positions).enumerate() {
        let palette = &project.palettes[k.min(project.palettes.len() - 1)].entries;
        for y in 0..h {
            for x in 0..w {
                let p = Point::new(x as i32, y as i32);
                let v = value(k as u32, f, p, bpp);
                if v == 0 || k == 0 && omitted.contains(&cell(p)) {
                    continue;
                }
                let (sx, sy) = (i32::from(x0) + x as i32, i32::from(y0) + y as i32);
                if (0..320).contains(&sx) && (0..240).contains(&sy) {
                    m[sy as usize * 320 + sx as usize] = rgb(palette[v as usize].0);
                }
            }
        }
    }
    Ok(m)
}

/// Compare une capture au modèle : nombre d'écarts et premier écart.
fn compare(png: &Path, model: &[(u8, u8, u8)]) -> Result<(usize, String), String> {
    let img = decode_png(&std::fs::read(png).map_err(|e| format!("capture absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (320, 240) {
        return Err(format!(
            "capture de {}×{} au lieu de 320×240",
            img.size.width, img.size.height
        ));
    }
    let mut bad = 0;
    let mut first = None;
    for y in 0..240u32 {
        for x in 0..320u32 {
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            let want = model[(y * 320 + x) as usize];
            if got != Some(want) {
                bad += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    Ok((
        bad,
        first
            .map(|v| format!(", premier (x, y, attendu, capturé) : {v:?}"))
            .unwrap_or_default(),
    ))
}

fn run_case(dir: &Path, emu: &Path, case: Case) -> Result<(bool, Vec<String>), String> {
    let (mode_id, sizes, omitted) = case;
    let project = test_project(case)?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!(
            "{mode_id} : projet de test non conforme ({report:?})"
        ));
    }
    let out = dir.join(mode_id.trim_start_matches("hw-"));
    let files = run_export_with(
        &project,
        "rp6502-asm",
        &ExportScope::Project,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    write_outputs(&out, &files).map_err(|e| e.to_string())?;
    let entries = files
        .iter()
        .find(|f| f.name.ends_with(".txt"))
        .map_or(0, |f| {
            String::from_utf8_lossy(&f.bytes)
                .matches("→ entrée n+")
                .count()
        });
    let positions = example_positions(&sizes, (320, 240));
    let mut details = vec![format!(
        "{mode_id} : objets {}×{} (tuiles omises {omitted:?}) et {}×{}, positions {positions:?}, {entries} entrée(s) du tableau",
        sizes[0].0, sizes[0].1, sizes[1].0, sizes[1].1
    )];
    let mut ok = entries > 0;
    for (frames, f) in SHOTS {
        let png = out.join(format!("capture-{frames}.png"));
        let status = crate::headless(&mut Command::new("timeout"))
            .args(["-k", "5", "120"])
            .arg(emu)
            .arg(out.join("exemple.rp6502"))
            .args(["--memfill", "00", "--phi2", "0", "--mute", "--frames"])
            .arg(frames.to_string())
            .arg("--screenshot")
            .arg(&png)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        let m = model(&project, case, &positions, f)?;
        let (bad, first) = compare(&png, &m).map_err(|e| format!("{e} ({status})"))?;
        details.push(format!(
            "  après {frames} images (frame {f}) : {bad} pixel(s) différent(s) sur 320×240{first}"
        ));
        ok &= bad == 0;
    }
    Ok((ok, details))
}

/// Programme BASIC avec exemple, arrêté après le premier déplacement.
fn run_basic(dir: &Path, emu: &Path, basic: &Path) -> Result<(bool, Vec<String>), String> {
    let case = BASIC_CASE;
    let project = test_project(case)?;
    let files = run_export_with(
        &project,
        "rp6502-basic",
        &ExportScope::Project,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    let line = text
        .lines()
        .find(|l| l.contains("R=X:FOR N=0 TO"))
        .ok_or("ligne de déplacement des tuiles introuvable")?
        .to_owned();
    let prog = text.replacen(&line, &format!("{line}:PRINT \"FIN\":END"), 1);
    let bas = dir.join("meta.bas");
    std::fs::write(&bas, prog.replace('\n', "\r\n")).map_err(|e| e.to_string())?;
    let png = dir.join("meta-basic.png");
    let console = run_program(emu, basic, &bas, &png, "FIN")?;
    let errors: Vec<&str> = console
        .lines()
        .filter(|l| l.contains("ERROR") || l.contains("ERREUR") || l.contains("timed out"))
        .collect();
    let mut details = vec![format!(
        "rp6502-basic, {} : exemple arrêté après le premier tour ({line})",
        case.0
    )];
    if !errors.is_empty() || !png.exists() {
        details.push(format!("  programme interrompu : {errors:?}"));
        return Ok((false, details));
    }
    // Premier tour : frame 0 partout, premier objet déplacé de 2 pixels.
    let mut positions = example_positions(&case.1, (320, 240));
    positions[0].0 += 2;
    let m = model(&project, case, &positions, 0)?;
    let (bad, first) = compare(&png, &m)?;
    details.push(format!(
        "  tuiles du premier objet déplacées ensemble en {:?} : {bad} pixel(s) différent(s) sur 320×240{first}",
        positions[0]
    ));
    Ok((bad == 0, details))
}

/// Exécute la vérification des méta-sprites du RP6502.
pub fn run() -> Result<Outcome, String> {
    let emu = emulator()?;
    let dir = work_dir("rp6502-composite")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {}", emu.display())];
    for case in CASES {
        let (good, d) = run_case(&dir, &emu, case)?;
        ok &= good;
        details.extend(d);
    }
    match basic_rom(&emu) {
        Ok(basic) => {
            let (good, d) = run_basic(&dir, &emu, &basic)?;
            ok &= good;
            details.extend(d);
        }
        Err(e) => {
            ok = false;
            details.push(format!("rp6502-basic : {e}"));
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "rp6502-composite",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for case in CASES.into_iter().chain([BASIC_CASE]) {
            let p = test_project(case).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{} : {r:?}", case.0);
        }
    }
}
