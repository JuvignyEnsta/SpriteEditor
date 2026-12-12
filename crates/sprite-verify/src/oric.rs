//! Vérification Oric : `oric-hires` + routine 6502 `oric_draw_masked` dans
//! l'émulateur **Oricutron** (Atmos).
//!
//! La cassette d'exemple ([`oric_example_tap`], produite directement par
//! vasm `vasm6502_oldstyle` avec son en-tête) est passée à Oricutron, qui
//! tape `CLOAD""` ; le programme démarre seul (`$C7`). Il remplit l'écran
//! HIRES d'un motif, place au début de chaque ligne un attribut d'encre et
//! un attribut de papier variables, passe en HIRES et affiche le sprite en
//! trois positions. L'écran attendu est calculé en décodant les 8000
//! octets modélisés selon les règles de l'ULA ([`decode_cell`] : attributs
//! série, bit 5 = pixel de gauche, inversion).
//!
//! Oricutron cherche ses ROM et sa configuration **à côté de son
//! exécutable** : `sprite-verify` en utilise une copie dans
//! `target/verify-cache/oric/` avec la ROM Atmos (`basic11b.rom`, trouvée
//! dans `roms/` d'Oricutron ou extraite du jar de JOric) ; l'installation
//! de l'utilisateur n'est pas modifiée. Rendu logiciel (`-R soft`) dans
//! l'affichage Xephyr isolé : fenêtre de 640×480, pixel (x, y) en
//! (80 + 2x, 14 + 2y).

use crate::capture::{capture_window, on_display};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{OricExample, oric_example_tap};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::oric::{PALETTE, decode_cell};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const FILL: u8 = 0x55;
const ATTRS: [(u8, u8); 2] = [(0, 1), (16, 3)];
const POSITIONS: [(u8, u8); 3] = [(0, 2), (77, 17), (184, 37)];
const SIZE: Size = Size::new(18, 16);

/// Oricutron : variable `ORICUTRON`, sinon `~/Emulations/Oric/oricutron/oricutron`.
pub(crate) fn find_oricutron() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ORICUTRON") {
        return Some(PathBuf::from(p));
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Emulations/Oric/oricutron/oricutron");
    p.exists().then_some(p)
}

/// vasm 6502 (syntaxe « oldstyle »).
pub(crate) fn find_vasm6502() -> Option<String> {
    if let Ok(p) = std::env::var("VASM6502") {
        return Some(p);
    }
    if crate::has("vasm6502_oldstyle") {
        return Some("vasm6502_oldstyle".into());
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Logiciels/vbcc/bin/vasm6502_oldstyle");
    p.exists().then(|| p.display().to_string())
}

/// Prépare la copie privée d'Oricutron (exécutable, `images/`, `roms/`
/// avec `basic11b.rom`).
pub(crate) fn prepare(exe: &Path, cache: &Path) -> Result<PathBuf, String> {
    let roms = cache.join("roms");
    std::fs::create_dir_all(&roms).map_err(|e| e.to_string())?;
    let src = exe.parent().ok_or("répertoire d'Oricutron")?;
    let copy = cache.join("oricutron");
    std::fs::copy(exe, &copy).map_err(|e| e.to_string())?;
    let images = cache.join("images");
    if !images.exists() {
        std::os::unix::fs::symlink(src.join("images"), &images).map_err(|e| e.to_string())?;
    }
    for ext in ["pch", "sym"] {
        let f = src.join(format!("roms/basic11b.{ext}"));
        if f.exists() {
            std::fs::copy(&f, roms.join(format!("basic11b.{ext}"))).map_err(|e| e.to_string())?;
        }
    }
    let rom = roms.join("basic11b.rom");
    if !rom.exists() {
        let own = src.join("roms/basic11b.rom");
        if own.exists() {
            std::fs::copy(own, &rom).map_err(|e| e.to_string())?;
        } else {
            // ROM Atmos 1.1b fournie avec JOric (dans ~/Emulations/Oric).
            let home = std::env::var("HOME").map_err(|e| e.to_string())?;
            let jar = std::fs::read_dir(Path::new(&home).join("Emulations/Oric"))
                .map_err(|e| e.to_string())?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|x| x == "jar"))
                .ok_or("ROM basic11b.rom introuvable (ni dans Oricutron ni dans un jar JOric)")?;
            let ok = Command::new("unzip")
                .args(["-o", "-j", "-q"])
                .arg(&jar)
                .args(["roms/basic11b.rom", "-d"])
                .arg(&roms)
                .status()
                .map_err(|e| e.to_string())?;
            if !ok.success() || !rom.exists() {
                return Err("extraction de basic11b.rom impossible".into());
            }
        }
    }
    Ok(copy)
}

/// Projet de test : encre, papier et pixels transparents.
pub(crate) fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("oric", "sw-hires").ok_or("profil absent")?;
    let mut p = Project::new(
        "verif-oric",
        "oric",
        "sw-hires",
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
            Ink::Color(((pt.x + pt.y) % 3 != 0) as u32),
            Transparency::Mask,
        );
        if (pt.x * 2 + pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Exécute la vérification Oric.
pub fn run() -> Result<Outcome, String> {
    let exe = find_oricutron().ok_or("Oricutron introuvable (variable ORICUTRON)")?;
    let vasm = find_vasm6502().ok_or("vasm6502_oldstyle introuvable (variable VASM6502)")?;
    let dir = work_dir("oric")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/oric");
    let copy = prepare(&exe, &cache)?;
    let project = test_project()?;
    let files =
        run_export(&project, "oric-hires", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".ohr"))
        .ok_or("pas de .ohr")?
        .bytes;
    std::fs::write(dir.join("sprite.ohr"), data).map_err(|e| e.to_string())?;
    let cells = (SIZE.width / 6) as usize;
    let src = oric_example_tap(&OricExample {
        data: "sprite.ohr",
        cells: cells as u8,
        height: SIZE.height as u8,
        fill: FILL,
        line_attrs: &ATTRS,
        positions: &POSITIONS,
        name: "VERIF",
    });
    std::fs::write(dir.join("verif.s"), src).map_err(|e| e.to_string())?;
    let out = Command::new(&vasm)
        .args(["-quiet", "-Fbin", "-o", "verif.tap", "verif.s"])
        .current_dir(&dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }

    // Modèle de l'écran HIRES.
    let mut mem = vec![FILL; 8000];
    for y in 0..200usize {
        for (k, &(base, step)) in ATTRS.iter().enumerate() {
            mem[y * 40 + k] = base + ((y as u32 * step as u32) % 8) as u8;
        }
    }
    for &(row, cell) in &POSITIONS {
        for r in 0..SIZE.height as usize {
            for c in 0..cells {
                let (m, d) = (data[r * 2 * cells + c], data[r * 2 * cells + cells + c]);
                let a = (row as usize + r) * 40 + cell as usize + c;
                mem[a] = (mem[a] & m) | d;
            }
        }
    }
    let mut screen = vec![0u8; 240 * 200];
    for y in 0..200usize {
        let (mut ink, mut paper) = (7u8, 0u8);
        for c in 0..40usize {
            let px = decode_cell(mem[y * 40 + c], &mut ink, &mut paper);
            screen[y * 240 + c * 6..y * 240 + c * 6 + 6].copy_from_slice(&px);
        }
    }

    // Oricutron (copie privée) dans l'affichage isolé.
    let tap = std::path::absolute(dir.join("verif.tap")).map_err(|e| e.to_string())?;
    let mut child = on_display(&copy)?
        .args([
            "--machine",
            "atmos",
            "--rendermode",
            "soft",
            "--statusbar",
            "none",
            "--scanlines",
            "off",
        ])
        .arg(&tap)
        .current_dir(&dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(8));
    let cap = dir.join("capture-oricutron.png");
    let captured = capture_window("oricutron", &cap);
    let _ = child.kill();
    let _ = child.wait();
    captured?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let (mut mismatches, mut first) = (0, None);
    for y in 0..200u32 {
        for x in 0..240u32 {
            let want = PALETTE[screen[(y * 240 + x) as usize] as usize].rgb;
            let got = img.get(80 + 2 * x, 14 + 2 * y).unwrap_or(Rgba8::BLACK);
            if want.distance2(got) > 3 * 8 * 8 {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "émulateur : Oricutron (copie de {}), Atmos, ROM basic11b",
            exe.display()
        ),
        format!(
            "sprite {}×{} masqué, positions (ligne, cellule) {POSITIONS:?}, attributs d'encre et de papier en début de ligne",
            SIZE.width, SIZE.height
        ),
        format!("  écran Oricutron ↔ attendu (240×200) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "oric",
        ok: mismatches == 0,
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
}
