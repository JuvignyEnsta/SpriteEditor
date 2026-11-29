//! Vérification du Picocomputer 6502 (`rp6502-xram`, `rp6502-asm`) dans
//! **RP6502-EMU v0.44**, l'émulateur officiel (installé dans
//! `~/Logiciels/rp6502-0.44`, ou variable `RP6502_EMU`).
//!
//! Pour chaque mode vérifié, un projet de deux sprites à deux frames (deux
//! palettes distinctes en mode 5, deux tailles en mode 5 personnalisé et en
//! mode 4, pixels transparents) est exporté par `rp6502-asm` ; la ROM
//! `exemple.rp6502` écrite par l'éditeur est lancée par l'émulateur, **sans
//! fenêtre** (`--screenshot`, mémoire initialisée à 0, horloge non
//! cadencée), et capturée après 100 images (frame 0) puis 400 images
//! (frame 1 : l'animation avance toutes les 240 images). Chaque capture est
//! comparée **pixel par pixel** au modèle : canevas noir de 320×240, sprites
//! aux positions du programme d'exemple dans l'ordre du tableau (le suivant
//! devant), couleurs RGB555 étendues sur 8 bits comme l'émulateur, par
//! réplication des bits (`(v << 3) | (v >> 2)`). Les données de `rp6502-xram`
//! sont identiques à l'image XRAM de la ROM (contrôle des fichiers).

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Palette, Point, Project, Rgba8, Size, Sprite, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::rp6502::example_positions;
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::expand_level;
use sprite_hardware::profiles::rp6502::bits_per_pixel;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Modes vérifiés et tailles des deux sprites.
const CASES: [(&str, [(u32, u32); 2]); 8] = [
    ("hw-m5-4bpp", [(16, 16), (16, 16)]),
    ("hw-m5-1bpp", [(16, 16), (16, 16)]),
    ("hw-m5-2bpp", [(32, 32), (32, 32)]),
    ("hw-m5-8bpp", [(16, 16), (16, 16)]),
    ("hw-m5c-4bpp", [(12, 20), (24, 8)]),
    ("hw-m5c-8bpp", [(64, 4), (4, 64)]),
    ("hw-m5c-1bpp", [(20, 12), (8, 36)]),
    ("hw-m4-16bpp", [(16, 16), (8, 8)]),
];

/// Images de capture et frame attendue.
const SHOTS: [(u32, usize); 2] = [(100, 0), (400, 1)];

/// Émulateur : variable `RP6502_EMU`, sinon `~/Logiciels/rp6502-0.44`.
pub(crate) fn emulator() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("RP6502_EMU") {
        return Ok(PathBuf::from(p));
    }
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let p = home.join("Logiciels/rp6502-0.44/rp6502-emu");
    p.exists()
        .then_some(p)
        .ok_or_else(|| "rp6502-emu introuvable (variable RP6502_EMU)".into())
}

/// Code RGB555 de l'éditeur, jamais noir (pour distinguer un pixel opaque
/// du canevas).
fn colour(seed: u32) -> u32 {
    let r = seed * 7 % 31 + 1;
    let g = seed * 13 % 31 + 1;
    let b = seed * 3 % 31 + 1;
    r << 10 | g << 5 | b
}

/// Valeur (index, ou couleur RGB555 en mode 4) du point `p` de la frame
/// `f` du sprite `k` ; `None` = transparent.
pub(crate) fn value(k: u32, f: u32, p: Point, bpp: u32) -> Option<u32> {
    let (x, y) = (p.x as u32, p.y as u32);
    if bpp == 16 {
        (!(x + y + f + k).is_multiple_of(4)).then(|| colour(x * 5 + y * 3 + f * 11 + k * 17))
    } else {
        let v = (x * 3 + y * 5 + f * 2 + k) % (1 << bpp);
        (v != 0).then_some(v)
    }
}

/// Projet de test d'un mode.
pub(crate) fn test_project(mode_id: &str, sizes: [(u32, u32); 2]) -> Result<Project, String> {
    let (_, mode) = find_mode("rp6502", mode_id).ok_or("profil absent")?;
    let bpp = bits_per_pixel(mode_id).ok_or("mode inconnu")?;
    let pal = |base: u32| {
        let n = if bpp == 16 { 0 } else { 1u32 << bpp };
        Palette::new(
            format!("palette {base}"),
            (0..n).map(|i| HwColor(colour(i * 5 + base))).collect(),
        )
    };
    let mut p = Project::new(
        "verif-rp6502",
        "rp6502",
        mode_id,
        pal(1),
        Size::new(sizes[0].0, sizes[0].1),
        0,
    )
    .map_err(|e| e.to_string())?;
    if bpp != 16 {
        p.palettes.push(pal(40));
    }
    let mut b =
        Sprite::new("b", Size::new(sizes[1].0, sizes[1].1), 0).map_err(|e| e.to_string())?;
    b.id = p.next_sprite_id();
    b.palette = usize::from(bpp != 16);
    p.sheets[0].sprites.push(b);
    let t = mode.transparency;
    for (k, s) in p.sheets[0].sprites.iter_mut().enumerate() {
        let anim = &mut s.animations[0];
        anim.fps = 0.25; // 240 images par frame
        let mut second = anim.frames[0].clone();
        for (f, frame) in [&mut anim.frames[0], &mut second].into_iter().enumerate() {
            if t == Transparency::Mask {
                frame.ensure_mask();
            }
            for pt in frame.size().rect().points() {
                match value(k as u32, f as u32, pt, bpp) {
                    Some(v) if bpp == 16 => {
                        let c = Rgba8::new(
                            expand_level(v >> 10 & 31, 5),
                            expand_level(v >> 5 & 31, 5),
                            expand_level(v & 31, 5),
                            255,
                        );
                        frame.paint(pt, Ink::Color(c.to_u32()), t);
                    }
                    Some(v) => {
                        frame.paint(pt, Ink::Color(v), t);
                    }
                    None => {
                        // Mode 4 : couleur opaque sous le masque (le
                        // validateur contrôle l'alpha de tous les pixels).
                        if bpp == 16 {
                            let c = Rgba8::new(expand_level(3, 5), 0, 0, 255);
                            frame.paint(pt, Ink::Color(c.to_u32()), t);
                        }
                        frame.paint(pt, Ink::Erase, t);
                    }
                }
            }
        }
        anim.frames.push(second);
    }
    Ok(p)
}

/// Composante 8 bits produite par l'émulateur pour un niveau de 5 bits :
/// **réplication des bits** `(v << 3) | (v >> 2)` (constaté : 28 → 231,
/// 3 → 24), et non l'arrondi `round(v × 255 / 31)` de l'éditeur.
fn level8(v: u32) -> u8 {
    ((v & 31) << 3 | (v & 31) >> 2) as u8
}

/// Couleur 8 bits affichée par l'émulateur pour un code RGB555.
pub(crate) fn rgb(code: u32) -> (u8, u8, u8) {
    (level8(code >> 10), level8(code >> 5), level8(code))
}

fn run_case(
    dir: &Path,
    emu: &Path,
    mode_id: &str,
    sizes: [(u32, u32); 2],
) -> Result<(bool, Vec<String>), String> {
    let bpp = bits_per_pixel(mode_id).ok_or("mode inconnu")?;
    let project = test_project(mode_id, sizes)?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!(
            "{mode_id} : projet de test non conforme ({report:?})"
        ));
    }
    let tag = mode_id.trim_start_matches("hw-");
    let out = dir.join(tag);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let files = run_export_with(
        &project,
        "rp6502-asm",
        &ExportScope::Project,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(out.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    let data = run_export_with(
        &project,
        "rp6502-xram",
        &ExportScope::Project,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    let xram_asm = files
        .iter()
        .find(|f| f.name == "xram.bin")
        .ok_or("xram.bin absent")?;
    let xram_data = data
        .iter()
        .find(|f| f.name.ends_with(".xram"))
        .ok_or(".xram absent")?;
    let same_data = xram_asm.bytes == xram_data.bytes;

    let palettes: Vec<Vec<u32>> = project
        .palettes
        .iter()
        .map(|p| p.entries.iter().map(|c| c.0).collect())
        .collect();
    let positions = example_positions(&sizes, (320, 240));
    let mut details = vec![format!(
        "{mode_id} : sprites {}×{} et {}×{}, positions {positions:?} ; données rp6502-xram {}",
        sizes[0].0,
        sizes[0].1,
        sizes[1].0,
        sizes[1].1,
        if same_data {
            "identiques à l'image XRAM de la ROM"
        } else {
            "DIFFÉRENTES de l'image XRAM de la ROM"
        }
    )];
    let mut ok = same_data;
    for (frames, f) in SHOTS {
        let png = out.join(format!("capture-{frames}.png"));
        let _ = std::fs::remove_file(&png); // capture précédente éventuelle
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
        let img = decode_png(
            &std::fs::read(&png).map_err(|e| format!("capture absente ({e}, {status})"))?,
        )
        .map_err(|e| e.to_string())?;
        if (img.size.width, img.size.height) != (320, 240) {
            return Err(format!(
                "capture de {}×{} au lieu de 320×240",
                img.size.width, img.size.height
            ));
        }
        // Modèle : canevas noir, sprites dans l'ordre du tableau.
        let mut model = vec![(0u8, 0u8, 0u8); 320 * 240];
        for (k, (&(w, h), &(x0, y0))) in sizes.iter().zip(&positions).enumerate() {
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = (i32::from(x0) + x as i32, i32::from(y0) + y as i32);
                    if !(0..320).contains(&sx) || !(0..240).contains(&sy) {
                        continue;
                    }
                    if let Some(v) = value(k as u32, f as u32, Point::new(x as i32, y as i32), bpp)
                    {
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
        details.push(format!(
            "  après {frames} images (frame {f}) : {bad} pixel(s) différent(s) sur 320×240{}",
            first
                .map(|v| format!(", premier (x, y, attendu, capturé) : {v:?}"))
                .unwrap_or_default()
        ));
        ok &= bad == 0;
    }
    Ok((ok, details))
}

/// Exécute la vérification RP6502.
pub fn run() -> Result<Outcome, String> {
    let emu = emulator()?;
    let dir = work_dir("rp6502")?;
    let version = crate::headless(&mut Command::new(&emu))
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut ok = true;
    let mut details = vec![format!("émulateur : {version} ({})", emu.display())];
    for (mode_id, sizes) in CASES {
        let (good, d) = run_case(&dir, &emu, mode_id, sizes)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "rp6502",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_projects_are_compliant() {
        for (m, sizes) in super::CASES {
            let p = super::test_project(m, sizes).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{m} : {r:?}");
        }
    }
}
